//! Updates from the repository's releases, for the installed app in a release build: Warden looks as it starts, then
//! every five minutes while its window is in sight and every half hour while it is not, when the window gets the focus
//! back, and when the user asks (one small request each). It downloads a newer version on its own, and installs it only
//! on "Install and restart" (confirmed) or when the user quits Warden; never in the middle of work, and never when
//! Windows ends the session.
//!
//! The downloaded installer waits in the data folder (`update/installer`), not in memory.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use warden_core::time::now_ms;
use warden_server::app::{UpdateCheckView, UpdateProblem, UpdateView};

/// How often Warden looks, each counted from the start of the last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// While the window is in sight: open and not minimized.
    pub in_sight: Duration,
    /// While it is closed to the tray or minimized.
    pub away: Duration,
    /// The window getting the focus looks at once, unless the last look is more recent than this.
    pub focus: Duration,
}

pub const PACE: Pace = Pace {
    in_sight: Duration::from_secs(5 * 60),
    away: Duration::from_secs(30 * 60),
    focus: Duration::from_secs(60),
};

const INSTALLER: &str = "installer";
/// Left by "Install and restart", so the restarted Warden opens its window even when Windows started the old one into
/// the tray.
const OPEN_WINDOW: &str = "open-window";

/// Whether this build looks for updates: development builds never do.
pub const fn enabled() -> bool {
    !cfg!(debug_assertions)
}

/// Whether the last "Install and restart" asked for the window, forgetting it.
pub fn take_open_window_mark(dir: &Path) -> bool {
    std::fs::remove_file(dir.join(OPEN_WINDOW)).is_ok()
}

/// What Warden needs from an updater: Tauri's in the app, a fake in the tests. Errors are short words, never the
/// response's own text.
pub trait Source: Send + Sync + 'static {
    /// A newer version found by `check`, kept until it is installed.
    type Found: Send + 'static;
    /// A version newer than this one, with its number, or `None`.
    fn check(&self) -> Result<Option<(String, Self::Found)>, String>;
    /// Downloads it (its signature checked), telling the bytes so far and the total when known.
    fn download(
        &self,
        found: &Self::Found,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String>;
    /// Runs the installer, which starts Warden again when `restart`. Warden closes for it, so this returns only when
    /// the installer could not start.
    fn install(&self, found: &Self::Found, bytes: &[u8], restart: bool) -> Result<(), String>;
}

enum Phase<F> {
    Idle,
    Downloading,
    Ready { version: String, found: F },
    Installing,
}

/// When to look next.
#[derive(Debug, Default)]
struct Plan {
    /// When the last look started; none yet right after the start, so the first one is due at once.
    last: Option<Instant>,
    in_sight: bool,
    /// The window got the focus back.
    focused: bool,
    /// The user asked ("Check for updates").
    asked: bool,
    stopped: bool,
}

impl Plan {
    /// How long until the next look; zero when it is due.
    fn wait(&self, pace: &Pace, now: Instant) -> Duration {
        let Some(last) = self.last else {
            return Duration::ZERO;
        };
        if self.asked || self.focused {
            return Duration::ZERO;
        }
        let every = if self.in_sight {
            pace.in_sight
        } else {
            pace.away
        };
        every.saturating_sub(now.saturating_duration_since(last))
    }

    /// The window got the focus: look now, unless the last look is recent or the first one is still to come.
    fn focus(&mut self, pace: &Pace, now: Instant) {
        self.focused = self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) >= pace.focus);
    }

    /// A look starts now. Whether the user asked for it.
    fn start(&mut self, now: Instant) -> bool {
        self.last = Some(now);
        self.focused = false;
        std::mem::take(&mut self.asked)
    }
}

type Report = Box<dyn Fn(Option<UpdateView>) + Send + Sync>;
type ReportCheck = Box<dyn Fn(UpdateCheckView) + Send + Sync>;
type Log = Box<dyn Fn(&str) + Send + Sync>;

pub struct Updates<S: Source> {
    source: S,
    /// Where the downloaded installer waits.
    dir: PathBuf,
    pace: Pace,
    /// Tells the core what the window and the tray show.
    report: Report,
    /// Tells the core how the looking goes, for Settings.
    report_check: ReportCheck,
    check: Mutex<UpdateCheckView>,
    log: Log,
    phase: Mutex<Phase<S::Found>>,
    /// The last look failed: a failure is logged once, until a look works again.
    failed: AtomicBool,
    /// A version whose download failed (its signature, say): not downloaded again until another one is offered.
    skipped: Mutex<Option<String>>,
    /// The user asked Warden to quit (Quit, or closing the window with the tray off), so its exit may install.
    quitting: AtomicBool,
    plan: Mutex<Plan>,
    wake: Condvar,
}

/// The download's progress in steps of 5 percent, so the window is not woken for every chunk; `None` while the size
/// is not known.
pub fn percent_step(done: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|t| *t > 0)?;
    let percent = u8::try_from(done.min(total) * 100 / total).unwrap_or(100);
    Some(percent / 5 * 5)
}

/// Whether `found` is newer than `current` (semantic versions; a pre-release counts below its release).
pub fn is_newer(current: &semver::Version, found: &semver::Version) -> bool {
    found > current
}

impl<S: Source> Updates<S> {
    /// `dir` holds the downloaded installer; one left from an earlier run is removed.
    pub fn new(
        source: S,
        dir: PathBuf,
        pace: Pace,
        report: impl Fn(Option<UpdateView>) + Send + Sync + 'static,
        report_check: impl Fn(UpdateCheckView) + Send + Sync + 'static,
        log: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        let _ = std::fs::remove_file(dir.join(INSTALLER));
        Self {
            source,
            dir,
            pace,
            report: Box::new(report),
            report_check: Box::new(report_check),
            check: Mutex::new(UpdateCheckView::default()),
            log: Box::new(log),
            phase: Mutex::new(Phase::Idle),
            failed: AtomicBool::new(false),
            skipped: Mutex::new(None),
            quitting: AtomicBool::new(false),
            plan: Mutex::new(Plan::default()),
            wake: Condvar::new(),
        }
    }

    fn phase(&self) -> MutexGuard<'_, Phase<S::Found>> {
        self.phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn skipped(&self) -> MutexGuard<'_, Option<String>> {
        self.skipped
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn plan(&self) -> MutexGuard<'_, Plan> {
        self.plan
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Changes how the looking goes and tells the core, one change after another.
    fn note(&self, change: impl FnOnce(&mut UpdateCheckView)) {
        let mut check = self
            .check
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        change(&mut check);
        (self.report_check)(check.clone());
    }

    /// One look: when a newer version is found, it is downloaded at once and then ready. Nothing is looked for while
    /// one downloads, is ready or installs. `asked`: by the user, which also tries a version again whose download
    /// failed.
    fn look(&self, asked: bool) {
        let idle = {
            let mut phase = self.phase();
            let idle = matches!(*phase, Phase::Idle);
            if idle {
                *phase = Phase::Downloading;
            }
            idle
        };
        if !idle {
            self.note(|c| c.checking = false);
            return;
        }
        if asked {
            *self.skipped() = None;
        }
        self.note(|c| c.checking = true);
        let found = match self.source.check() {
            Ok(found) => {
                self.failed.store(false, Ordering::Relaxed);
                found
            }
            Err(e) => {
                if !self.failed.swap(true, Ordering::Relaxed) {
                    (self.log)(&format!("could not look for an update ({e})"));
                }
                *self.phase() = Phase::Idle;
                self.note(|c| {
                    c.checking = false;
                    c.problem = Some(UpdateProblem::Look);
                });
                return;
            }
        };
        let newer = found.is_some();
        let found = found.filter(|(version, _)| self.skipped().as_ref() != Some(version));
        let Some((version, found)) = found else {
            *self.phase() = Phase::Idle;
            self.note(|c| {
                c.checking = false;
                c.checked_at = Some(now_ms());
                // A newer version is there, but its download failed.
                c.problem = newer.then_some(UpdateProblem::Download);
            });
            return;
        };
        (self.log)(&format!("update {version} found"));
        let view = |downloaded, ready| UpdateView {
            version: version.clone(),
            downloaded,
            ready,
        };
        (self.report)(Some(view(None, false)));
        self.note(|c| {
            *c = UpdateCheckView {
                checking: false,
                checked_at: Some(now_ms()),
                problem: None,
            }
        });
        let mut shown = None;
        let downloaded = self
            .source
            .download(&found, &mut |done, total| {
                let step = percent_step(done, total);
                if step != shown {
                    shown = step;
                    (self.report)(Some(view(step, false)));
                }
            })
            .and_then(|bytes| {
                std::fs::create_dir_all(&self.dir)
                    .and_then(|()| std::fs::write(self.dir.join(INSTALLER), bytes))
                    .map_err(|e| format!("could not keep it: {}", e.kind()))
            });
        match downloaded {
            Ok(()) => {
                (self.log)(&format!("update {version} downloaded"));
                *self.phase() = Phase::Ready {
                    version: version.clone(),
                    found,
                };
                (self.report)(Some(view(Some(100), true)));
            }
            Err(e) => {
                (self.log)(&format!(
                    "could not download update {version} ({e}); it is not tried again until another version is offered"
                ));
                *self.skipped() = Some(version);
                *self.phase() = Phase::Idle;
                self.note(|c| c.problem = Some(UpdateProblem::Download));
                (self.report)(None);
            }
        }
    }

    /// Whether an update is downloaded and ready to install.
    pub fn ready(&self) -> bool {
        matches!(*self.phase(), Phase::Ready { .. })
    }

    /// Installs the downloaded update: "Install and restart" (`restart`, which also asks the restarted Warden to open
    /// its window) or the user quitting. In the app Warden closes on success; an error says why it could not start,
    /// and the update stays ready.
    pub fn install(&self, restart: bool) -> Result<(), String> {
        let (version, found) = {
            let mut phase = self.phase();
            match std::mem::replace(&mut *phase, Phase::Installing) {
                Phase::Ready { version, found } => (version, found),
                other => {
                    *phase = other;
                    return Err("no update is ready".into());
                }
            }
        };
        (self.log)(&format!("installing update {version}"));
        let mark = self.dir.join(OPEN_WINDOW);
        let started = std::fs::read(self.dir.join(INSTALLER))
            .map_err(|e| format!("could not read it: {}", e.kind()))
            .and_then(|bytes| {
                if restart {
                    let _ = std::fs::write(&mark, b"");
                }
                self.source.install(&found, &bytes, restart)
            });
        if let Err(e) = &started {
            (self.log)(&format!("could not install update {version} ({e})"));
            let _ = std::fs::remove_file(&mark);
            *self.phase() = Phase::Ready { version, found };
        }
        started
    }

    /// The user asked Warden to quit, so its exit installs a ready update.
    pub fn quit_requested(&self) {
        self.quitting.store(true, Ordering::Relaxed);
    }

    /// Warden exits: a ready update installs (without a restart) only when the user asked to quit, never when
    /// Windows ends the session. Whether the installer started.
    pub fn on_exit(&self) -> bool {
        self.stop();
        self.quitting.load(Ordering::Relaxed) && self.ready() && self.install(false).is_ok()
    }

    /// Looks whenever a look is due (`Pace`), until stopped.
    pub fn run(&self) {
        while let Some(asked) = self.next_look() {
            self.look(asked);
        }
    }

    /// Waits until a look is due and says whether the user asked for it; `None` once stopped.
    fn next_look(&self) -> Option<bool> {
        let mut plan = self.plan();
        loop {
            if plan.stopped {
                return None;
            }
            let now = Instant::now();
            let wait = plan.wait(&self.pace, now);
            if wait.is_zero() {
                return Some(plan.start(now));
            }
            plan = self
                .wake
                .wait_timeout(plan, wait)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// The user asked for a look: at once, whenever the last one was. It shows as under way from now on.
    pub fn ask(&self) {
        if matches!(*self.phase(), Phase::Idle) {
            self.note(|c| c.checking = true);
        }
        self.plan().asked = true;
        self.wake.notify_all();
    }

    /// The window came in sight (open and not minimized) or went out of it.
    pub fn set_in_sight(&self, in_sight: bool) {
        let mut plan = self.plan();
        if plan.in_sight != in_sight {
            plan.in_sight = in_sight;
            self.wake.notify_all();
        }
    }

    /// The window got the focus.
    pub fn focused(&self) {
        self.plan().focus(&self.pace, Instant::now());
        self.wake.notify_all();
    }

    pub fn stop(&self) {
        self.plan().stopped = true;
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use warden_core::testdir::Dir;

    /// An updater that offers `offer` (or fails), downloads in chunks and records installs.
    #[derive(Default)]
    struct Fake {
        offer: Mutex<Option<String>>,
        check_fails: AtomicBool,
        download_fails: AtomicBool,
        install_fails: AtomicBool,
        checks: AtomicUsize,
        downloads: AtomicUsize,
        installs: Mutex<Vec<(String, usize, bool)>>,
    }

    impl Source for Arc<Fake> {
        type Found = String;
        fn check(&self) -> Result<Option<(String, String)>, String> {
            self.checks.fetch_add(1, Ordering::SeqCst);
            if self.check_fails.load(Ordering::SeqCst) {
                return Err("offline".into());
            }
            Ok(self
                .offer
                .lock()
                .expect("lock")
                .clone()
                .map(|v| (v.clone(), v)))
        }
        fn download(
            &self,
            _: &String,
            progress: &mut dyn FnMut(u64, Option<u64>),
        ) -> Result<Vec<u8>, String> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            for done in [0, 10, 11, 52, 99, 100] {
                progress(done, Some(100));
            }
            if self.download_fails.load(Ordering::SeqCst) {
                return Err("bad signature".into());
            }
            Ok(vec![7; 100])
        }
        fn install(&self, found: &String, bytes: &[u8], restart: bool) -> Result<(), String> {
            if self.install_fails.load(Ordering::SeqCst) {
                return Err("refused".into());
            }
            self.installs
                .lock()
                .expect("lock")
                .push((found.clone(), bytes.len(), restart));
            Ok(())
        }
    }

    struct Seen {
        reports: Arc<Mutex<Vec<Option<UpdateView>>>>,
        checks: Arc<Mutex<Vec<UpdateCheckView>>>,
        log: Arc<Mutex<Vec<String>>>,
        dir: Dir,
    }

    impl Seen {
        /// How the looking went last: whether it looks, whether a look ever got its answer, and what went wrong.
        fn check(&self) -> (bool, bool, Option<UpdateProblem>) {
            let checks = self.checks.lock().expect("lock");
            let c = checks.last().expect("a report");
            (c.checking, c.checked_at.is_some(), c.problem)
        }
    }

    fn updates(fake: &Arc<Fake>) -> (Arc<Updates<Arc<Fake>>>, Seen) {
        paced(fake, PACE)
    }

    fn paced(fake: &Arc<Fake>, pace: Pace) -> (Arc<Updates<Arc<Fake>>>, Seen) {
        let reports = Arc::new(Mutex::new(Vec::new()));
        let checks = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let dir = Dir::new("updates");
        let (r, c, l) = (Arc::clone(&reports), Arc::clone(&checks), Arc::clone(&log));
        let u = Updates::new(
            Arc::clone(fake),
            dir.path().join("update"),
            pace,
            move |v| r.lock().expect("lock").push(v),
            move |v| c.lock().expect("lock").push(v),
            move |line| l.lock().expect("lock").push(line.to_owned()),
        );
        let seen = Seen {
            reports,
            checks,
            log,
            dir,
        };
        (Arc::new(u), seen)
    }

    fn offer(fake: &Fake, version: &str) {
        *fake.offer.lock().expect("lock") = Some(version.into());
    }

    fn view(downloaded: Option<u8>, ready: bool) -> Option<UpdateView> {
        Some(UpdateView {
            version: "0.2.0".into(),
            downloaded,
            ready,
        })
    }

    #[test]
    fn looks_at_the_start_then_more_often_while_in_sight() {
        let secs = Duration::from_secs;
        #[cfg(debug_assertions)]
        assert!(!enabled(), "development builds never look");
        let start = Instant::now();
        let mut plan = Plan::default();
        assert_eq!(plan.wait(&PACE, start), Duration::ZERO, "at the start");
        // The window getting the focus as it opens adds no second look.
        plan.focus(&PACE, start);
        assert!(!plan.focused);
        assert!(!plan.start(start), "not asked for by the user");
        // Out of sight: every half hour. In sight: every five minutes, counted from the same look.
        assert_eq!(plan.wait(&PACE, start), secs(30 * 60));
        assert_eq!(plan.wait(&PACE, start + secs(600)), secs(20 * 60));
        plan.in_sight = true;
        assert_eq!(plan.wait(&PACE, start + secs(60)), secs(4 * 60));
        assert_eq!(plan.wait(&PACE, start + secs(600)), Duration::ZERO);
    }

    #[test]
    fn the_focus_looks_at_once_but_not_twice_within_a_minute() {
        let secs = Duration::from_secs;
        let start = Instant::now();
        let mut plan = Plan {
            in_sight: true,
            ..Plan::default()
        };
        plan.start(start);
        plan.focus(&PACE, start + secs(59));
        assert_eq!(plan.wait(&PACE, start + secs(59)), secs(4 * 60 + 1));
        plan.focus(&PACE, start + secs(60));
        assert_eq!(plan.wait(&PACE, start + secs(60)), Duration::ZERO);
        plan.start(start + secs(60));
        assert_eq!(plan.wait(&PACE, start + secs(60)), secs(5 * 60));
        // Asked for by the user: at once, however recent the last look is.
        plan.asked = true;
        assert_eq!(plan.wait(&PACE, start + secs(61)), Duration::ZERO);
        assert!(plan.start(start + secs(61)));
        assert!(!plan.asked, "once");
    }

    #[test]
    fn progress_moves_in_steps_of_five_percent() {
        assert_eq!(percent_step(0, None), None);
        assert_eq!(percent_step(10, Some(0)), None);
        assert_eq!(percent_step(0, Some(200)), Some(0));
        assert_eq!(percent_step(9, Some(100)), Some(5));
        assert_eq!(percent_step(99, Some(100)), Some(95));
        assert_eq!(percent_step(100, Some(100)), Some(100));
        assert_eq!(percent_step(250, Some(100)), Some(100));
    }

    #[test]
    fn only_a_newer_version_counts() {
        let v = |s: &str| semver::Version::parse(s).expect("version");
        assert!(is_newer(&v("0.1.0"), &v("0.2.0")));
        assert!(is_newer(&v("0.2.0"), &v("0.2.1")));
        assert!(is_newer(&v("0.9.0"), &v("0.10.0")));
        assert!(!is_newer(&v("0.2.0"), &v("0.2.0")));
        assert!(!is_newer(&v("0.2.1"), &v("0.2.0")));
        assert!(!is_newer(&v("0.2.0"), &v("0.2.0-rc.1")));
    }

    #[test]
    fn a_found_update_downloads_with_progress_then_waits_ready_on_disk() {
        let fake = Arc::new(Fake::default());
        let (u, seen) = updates(&fake);
        u.look(false);
        assert!(
            seen.reports.lock().expect("lock").is_empty(),
            "nothing newer"
        );
        offer(&fake, "0.2.0");
        u.look(false);
        assert_eq!(
            *seen.reports.lock().expect("lock"),
            vec![
                view(None, false),
                view(Some(0), false),
                view(Some(10), false),
                view(Some(50), false),
                view(Some(95), false),
                view(Some(100), false),
                view(Some(100), true),
            ],
            "11% is still the 10% step: no report"
        );
        assert!(u.ready());
        let installer = seen.dir.path().join("update").join(INSTALLER);
        assert_eq!(std::fs::read(&installer).expect("kept").len(), 100);
        // Ready: no more looks until it is installed.
        let checks = fake.checks.load(Ordering::SeqCst);
        u.look(false);
        assert_eq!(fake.checks.load(Ordering::SeqCst), checks);
        assert!(
            fake.installs.lock().expect("lock").is_empty(),
            "never on its own"
        );
        assert_eq!(
            *seen.log.lock().expect("lock"),
            ["update 0.2.0 found", "update 0.2.0 downloaded"]
        );
        // A new start removes an installer left from before.
        let _again = Updates::new(
            Arc::clone(&fake),
            seen.dir.path().join("update"),
            PACE,
            |_| {},
            |_| {},
            |_| {},
        );
        assert!(!installer.exists());
    }

    #[test]
    fn the_button_installs_and_restarts_into_the_window() {
        let fake = Arc::new(Fake::default());
        let (u, seen) = updates(&fake);
        let dir = seen.dir.path().join("update");
        assert_eq!(u.install(true), Err("no update is ready".into()));
        offer(&fake, "0.2.0");
        u.look(false);
        // The installer cannot start: why, and the update stays ready, with no window asked for.
        fake.install_fails.store(true, Ordering::SeqCst);
        assert_eq!(u.install(true), Err("refused".into()));
        assert!(u.ready());
        assert!(!take_open_window_mark(&dir));
        fake.install_fails.store(false, Ordering::SeqCst);
        assert_eq!(u.install(true), Ok(()));
        assert_eq!(
            *fake.installs.lock().expect("lock"),
            [("0.2.0".to_owned(), 100, true)]
        );
        assert!(!u.ready());
        assert!(u.install(false).is_err(), "installing already");
        // The restarted Warden opens its window once.
        assert!(take_open_window_mark(&dir));
        assert!(!take_open_window_mark(&dir));
        assert!(
            seen.log
                .lock()
                .expect("lock")
                .contains(&"installing update 0.2.0".to_owned())
        );
    }

    #[test]
    fn only_quitting_installs_on_exit_without_a_restart() {
        let fake = Arc::new(Fake::default());
        // Windows ends the session: Warden exits without the user's Quit, and nothing installs.
        let (u, _seen) = updates(&fake);
        offer(&fake, "0.2.0");
        u.look(false);
        assert!(!u.on_exit());
        assert!(fake.installs.lock().expect("lock").is_empty());
        // The user quits: the update installs, and Warden does not start again.
        let (u, seen) = updates(&fake);
        u.look(false);
        u.quit_requested();
        assert!(u.on_exit());
        assert_eq!(
            *fake.installs.lock().expect("lock"),
            [("0.2.0".to_owned(), 100, false)]
        );
        assert!(!take_open_window_mark(&seen.dir.path().join("update")));
        // Quitting with nothing ready installs nothing.
        let (u, _) = updates(&Arc::new(Fake::default()));
        u.quit_requested();
        assert!(!u.on_exit());
    }

    #[test]
    fn a_failed_look_is_logged_once_and_a_failed_download_not_repeated() {
        let fake = Arc::new(Fake::default());
        let (u, seen) = updates(&fake);
        fake.check_fails.store(true, Ordering::SeqCst);
        u.look(false);
        u.look(false);
        assert_eq!(
            *seen.log.lock().expect("lock"),
            ["could not look for an update (offline)"]
        );
        assert_eq!(seen.check(), (false, false, Some(UpdateProblem::Look)));
        fake.check_fails.store(false, Ordering::SeqCst);
        offer(&fake, "0.2.0");
        fake.download_fails.store(true, Ordering::SeqCst);
        u.look(false);
        assert!(!u.ready());
        assert_eq!(seen.reports.lock().expect("lock").last(), Some(&None));
        assert_eq!(seen.check(), (false, true, Some(UpdateProblem::Download)));
        // The same version is not downloaded again, every few minutes, forever.
        u.look(false);
        u.look(false);
        assert_eq!(fake.downloads.load(Ordering::SeqCst), 1);
        assert_eq!(seen.check(), (false, true, Some(UpdateProblem::Download)));
        // Another version is.
        fake.download_fails.store(false, Ordering::SeqCst);
        offer(&fake, "0.2.1");
        u.look(false);
        assert!(u.ready());
        assert_eq!(fake.downloads.load(Ordering::SeqCst), 2);
    }

    /// Waits for `done`, up to ten seconds.
    fn eventually(what: &str, done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn looks_on_each_interval_until_stopped() {
        let fake = Arc::new(Fake::default());
        let pace = Pace {
            in_sight: Duration::from_millis(60),
            away: Duration::from_secs(3600),
            focus: Duration::from_secs(3600),
        };
        let (u, _seen) = paced(&fake, pace);
        let checks = || fake.checks.load(Ordering::SeqCst);
        let running = Arc::clone(&u);
        let started = Instant::now();
        let thread = std::thread::spawn(move || running.run());
        eventually("the first look, at once", || checks() == 1);
        // In sight the next one is due sooner than the hour it waits for.
        u.set_in_sight(true);
        eventually("two more looks", || checks() >= 3);
        assert!(started.elapsed() >= Duration::from_millis(120));
        u.stop();
        thread.join().expect("stops");
        let stopped = checks();
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(checks(), stopped, "no look after stop");
    }

    #[test]
    fn the_user_and_the_focus_wake_it() {
        let fake = Arc::new(Fake::default());
        let hour = Duration::from_secs(3600);
        let pace = Pace {
            in_sight: hour,
            away: hour,
            focus: Duration::ZERO,
        };
        let (u, seen) = paced(&fake, pace);
        let checks = || fake.checks.load(Ordering::SeqCst);
        let running = Arc::clone(&u);
        let thread = std::thread::spawn(move || running.run());
        let looked = |n: usize| {
            eventually("a look", || {
                checks() == n && seen.checks.lock().expect("lock").len() >= 2 && !seen.check().0
            });
        };
        looked(1);
        assert_eq!(seen.check(), (false, true, None));
        u.focused();
        looked(2);
        // Asking shows as under way before the look itself starts, and tries a failed download again.
        fake.download_fails.store(true, Ordering::SeqCst);
        offer(&fake, "0.2.0");
        u.ask();
        eventually("the failed download", || {
            seen.check() == (false, true, Some(UpdateProblem::Download))
        });
        fake.download_fails.store(false, Ordering::SeqCst);
        u.focused();
        looked(4);
        assert!(!u.ready(), "a look of its own does not try it again");
        u.ask();
        eventually("the update", || u.ready());
        assert_eq!(seen.check(), (false, true, None));
        assert_eq!(fake.downloads.load(Ordering::SeqCst), 2);
        // Asked again while it is ready: nothing to look for, and nothing left turning.
        u.ask();
        eventually("the asking taken", || !u.plan().asked);
        eventually("nothing under way", || !seen.check().0);
        assert_eq!(checks(), 5);
        u.stop();
        thread.join().expect("stops");
    }
}
