//! News in the running core (`warden_core::news`): kept in the data folder, brought up to date once a day and when the
//! user asks, on a thread of its own ([`run`]).

use crate::app::{ApiError, ApiResult, App};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use warden_core::detect;
use warden_core::fallback::{self, PickAnswer};
use warden_core::model::Provider;
use warden_core::news::{self, Entry, FEEDS, Got, Item, NEWS_FILE, News, NewsSource};
use warden_core::skills::cut;
use warden_core::store;
use warden_core::time::now_ms;

/// Runs `claude` once to pick News (in the real app, [`fallback::pick_news`]): the CLI, the account's folder, the empty
/// folder it runs in, its message, and whether Warden stops.
pub type Picker = Arc<
    dyn Fn(&Path, &Path, &Path, &str, &dyn Fn() -> bool) -> Result<PickAnswer, String>
        + Send
        + Sync,
>;

/// The first look after Warden starts, once the start itself is over, and how often the loop looks at the clock then:
/// what is due once a day is due soon after the computer wakes, a network comes back or an account has room again.
const FIRST_LOOK: Duration = Duration::from_secs(3 * 60);
const EVERY_LOOK: Duration = Duration::from_secs(30 * 60);

struct State {
    news: News,
    /// The feeds are being read, or a pick runs.
    checking: bool,
    /// The user asked for a check.
    wanted: bool,
    /// The user opened News: what is due is looked at now.
    opened: bool,
    /// Why the last check gave no feeds or no picks, in plain words.
    problem: Option<String>,
    /// There was something new to pick from, and the last check could not.
    pick_failed: bool,
    stop: bool,
}

/// What the core keeps of News.
pub struct Desk {
    data_dir: PathBuf,
    state: Mutex<State>,
    /// Wakes the loop.
    wake: Condvar,
}

/// What the state says of News, for the sidebar and for an open News page to know when to read it again.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsSummary {
    unseen: usize,
    checking: bool,
    checked_at: Option<i64>,
    picked_at: Option<i64>,
}

/// `GET /api/news`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsView {
    checked_at: Option<i64>,
    seen_at: Option<i64>,
    problem: Option<String>,
    pick_failed: bool,
    picks: Vec<Item>,
    also: Vec<Item>,
    tips: Vec<Item>,
    entries: Vec<EntryView>,
    versions: Vec<VersionView>,
}

/// One changelog entry, without the text a pick gets.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    id: String,
    provider: Provider,
    at: i64,
    title: String,
    /// The start of what it says; `null` when it says nothing.
    summary: Option<String>,
}

/// An installed CLI's version and the newest one its changelog names.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    provider: Provider,
    installed: Option<String>,
    /// `installed` is the version of the last run, from its session log: an update since then does not show yet.
    last_run: bool,
    newest: Option<String>,
}

impl EntryView {
    fn of(e: &Entry) -> EntryView {
        // A heading says nothing on its own: the first point below it does.
        let line = e
            .notes
            .lines()
            .find_map(|l| l.strip_prefix("- "))
            .or(e.notes.lines().next())
            .map(|l| cut(&l.replace('`', ""), 200))
            .filter(|l| !l.is_empty());
        EntryView {
            id: e.id.clone(),
            provider: e.provider,
            at: e.at,
            title: e.title.clone(),
            summary: line,
        }
    }
}

/// The newest release of each CLI that its changelogs name.
fn newest(news: &News) -> [(Provider, Option<String>); 2] {
    [Provider::Claude, Provider::Codex].map(|p| (p, news.newest_release(p).map(str::to_owned)))
}

impl Desk {
    pub fn new(data_dir: &Path) -> std::io::Result<Desk> {
        let news: News = store::load(data_dir, NEWS_FILE)?;
        Ok(Desk {
            data_dir: data_dir.to_owned(),
            state: Mutex::new(State {
                // One that failed before this start still counts.
                pick_failed: news.tried_at > news.picked_at,
                news,
                checking: false,
                wanted: false,
                opened: false,
                problem: None,
                stop: false,
            }),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn summary(&self) -> NewsSummary {
        let s = self.lock();
        NewsSummary {
            unseen: s.news.unseen(),
            checking: s.checking || s.wanted,
            checked_at: s.news.checked_at,
            picked_at: s.news.picked_at,
        }
    }

    pub fn stop(&self) {
        self.lock().stop = true;
        self.wake.notify_all();
    }

    fn stopped(&self) -> bool {
        self.lock().stop
    }

    /// Waits for a look at the clock, or for the user to open News or ask: whether they asked, or `None` once Warden
    /// stops.
    fn wait(&self, timeout: Duration) -> Option<bool> {
        let state = self.lock();
        let (mut state, _) = self
            .wake
            .wait_timeout_while(state, timeout, |s| !s.wanted && !s.opened && !s.stop)
            .unwrap_or_else(PoisonError::into_inner);
        state.opened = false;
        (!state.stop).then(|| std::mem::take(&mut state.wanted))
    }

    /// Changes News and saves it: whether it was saved.
    fn change(&self, app: &App, change: impl FnOnce(&mut State)) -> bool {
        let saved = {
            let mut state = self.lock();
            change(&mut state);
            store::save(&self.data_dir, NEWS_FILE, &state.news)
        };
        if let Err(e) = &saved {
            (app.log)(&format!("could not save News: {}", e.kind()));
        }
        app.news_changed();
        saved.is_ok()
    }
}

impl App {
    /// News as the page shows it.
    pub fn news(&self) -> NewsView {
        let state = self.news.lock();
        let news = &state.news;
        let view = NewsView {
            checked_at: news.checked_at,
            seen_at: news.seen_at,
            problem: state.problem.clone(),
            pick_failed: state.pick_failed,
            picks: news.picks.clone(),
            also: news.also.clone(),
            tips: news.tips.clone(),
            entries: news.entries.iter().map(EntryView::of).collect(),
            versions: Vec::new(),
        };
        let newest = newest(news);
        drop(state);
        NewsView {
            versions: self.versions(newest),
            ..view
        }
    }

    /// The installed CLIs' versions, each with the newest its changelog names.
    fn versions(&self, newest: [(Provider, Option<String>); 2]) -> Vec<VersionView> {
        newest
            .into_iter()
            .filter_map(|(provider, newest)| {
                let cli = detect::cli_path(&self.env, provider)?;
                let beside = detect::cli_version(provider, &cli);
                // Codex's own installer leaves no version beside its CLI: the newest session on a Codex account says it.
                let last_run = beside.is_none() && provider == Provider::Codex;
                let installed = if last_run {
                    self.codex_folders()
                        .1
                        .iter()
                        .filter_map(|(_, folder)| fallback::codex_log_version(folder))
                        .max()
                        .map(|(_, version)| version)
                } else {
                    beside
                };
                Some(VersionView {
                    provider,
                    last_run: last_run && installed.is_some(),
                    installed,
                    newest,
                })
            })
            .collect()
    }

    /// The user opened News: nothing in it is new any more, and what is due today is looked at now.
    pub fn news_seen(&self) {
        self.news.change(self, |s| {
            s.news.seen_at = Some(now_ms());
            s.opened = true;
        });
        self.news.wake.notify_all();
    }

    /// The user asks for a check now.
    pub fn check_news(&self) {
        self.news.lock().wanted = true;
        self.news.wake.notify_all();
        self.news_changed();
    }

    /// Opens a changelog entry in the user's browser, by its id: only one News shows, at an address Warden builds.
    pub fn open_news(&self, id: &str) -> ApiResult<()> {
        let link = news::link(id)
            .filter(|_| self.news.lock().news.knows(id))
            .ok_or_else(|| ApiError(404, "News has no such entry.".into()))?;
        let Some(desktop) = self.desktop() else {
            return Err(ApiError::bad("Only the desktop app opens links."));
        };
        desktop.open_link(&link).map_err(|e| {
            (self.log)(&format!("could not open a changelog entry: {e}"));
            ApiError(500, "Warden could not open the browser.".into())
        })
    }
}

/// Keeps News up to date until Warden stops: the feeds once a day, a pick at most once a day and only when there is
/// something new, both also when the user asks. A `--no-hooks` run does neither on its own.
pub fn run(app: &Arc<App>, source: &dyn NewsSource, pick: &Picker) {
    let mut wait = FIRST_LOOK;
    while let Some(asked) = app.news.wait(wait) {
        wait = EVERY_LOOK;
        let now = now_ms();
        if !asked && (app.env.hooks_off() || !app.setup_done() || !News::day_begun(now)) {
            continue;
        }
        let (feeds, picks) = {
            let mut s = app.news.lock();
            let news = &s.news;
            let feeds = asked || News::due(news.checked_at, now);
            // The user's own ask tries again after a run that gave nothing; one that did is not repeated that day.
            let failed = news.tried_at > news.picked_at;
            let picks = News::due(news.tried_at, now) || (asked && failed);
            let work = feeds || (picks && !news.to_read(now).is_empty());
            s.checking = work;
            if !work {
                continue;
            }
            (feeds, picks)
        };
        app.news_changed();
        let unread = if feeds { read_feeds(app, source) } else { None };
        // Another day's pick, or one the user's ask does not repeat, leaves what the last one gave as it is.
        let unpicked = (picks && !app.news.stopped()).then(|| pick_news(app, pick).err());
        app.news.change(app, |s| {
            s.checking = false;
            if let Some(why) = &unpicked {
                s.pick_failed = why.is_some();
            }
            s.problem = unpicked.flatten().or(unread);
        });
    }
}

/// Asks each feed for what is new, and Claude's changelog for its new entries' summaries: what went wrong, in plain
/// words, if anything did. When none could be read (no network, usually) the feeds stay due, for the next look.
fn read_feeds(app: &Arc<App>, source: &dyn NewsSource) -> Option<String> {
    let mut failed = Vec::new();
    for feed in &FEEDS {
        let etag = app.news.lock().news.etags.get(feed.id).cloned();
        match source.get(feed.url, etag.as_deref(), feed.max) {
            Ok(Got::Same) => {}
            Ok(Got::Text { text, etag }) => {
                let (entries, newest) = news::read_feed(feed, &text);
                if entries.is_empty() {
                    failed.push((feed.id, "it is not in the expected form".to_owned()));
                    continue;
                }
                app.news.change(app, |s| {
                    let id = feed.id.to_owned();
                    match etag {
                        Some(etag) => s.news.etags.insert(id.clone(), etag),
                        None => s.news.etags.remove(&id),
                    };
                    if let Some(newest) = newest {
                        s.news.newest.insert(id, newest);
                    }
                    s.news.add_entries(entries, now_ms());
                });
            }
            Err(why) => failed.push((feed.id, why)),
        }
        if app.news.stopped() {
            return None;
        }
    }
    for (feed, why) in &failed {
        (app.log)(&format!("could not read the {feed} changelog: {why}"));
    }
    let without = app.news.lock().news.without_summary();
    let mut summaries = Vec::new();
    for entry in without {
        if app.news.stopped() {
            return None;
        }
        // One that cannot be read is given by its title alone.
        if let Some(summary) = news::fetch_summary(source, &entry) {
            summaries.push((entry.id, summary));
        }
    }
    let all = failed.len() == FEEDS.len();
    app.news.change(app, |s| {
        for (id, summary) in summaries {
            s.news.set_summary(&id, summary);
        }
        if !all {
            s.news.checked_at = Some(now_ms());
        }
        // Also when nothing changed: a day has passed.
        s.news.tidy(now_ms());
    });
    match failed.first() {
        Some((_, why)) if all => Some(format!("Warden could not read the changelogs: {why}.")),
        Some(_) => Some("Warden could not read one of the changelogs.".into()),
        None => None,
    }
}

/// One picking run over what is new, on the first Claude account of Warden's that has room. `Err`: why there are no new
/// picks, in plain words.
fn pick_news(app: &Arc<App>, pick: &Picker) -> Result<(), String> {
    let entries = app.news.lock().news.to_read(now_ms());
    if entries.is_empty() {
        return Ok(());
    }
    let (label, folder) = app.account_for_news()?;
    let cli = detect::cli_path(&app.env, Provider::Claude)
        .ok_or("Claude Code is not installed, so nothing is picked.")?;
    let cwd = app.data_dir.join("news");
    std::fs::create_dir_all(&cwd)
        .map_err(|_| "Warden could not make the folder a pick runs in.")?;
    let newest = newest(&app.news.lock().news);
    let versions: Vec<_> = app
        .versions(newest)
        .into_iter()
        .map(|v| {
            let name = match v.provider {
                Provider::Claude => "Claude Code",
                Provider::Codex => "Codex CLI",
            };
            (name, v.installed, v.newest)
        })
        .collect();
    // Read first: News's own lock is never held while the app's is taken.
    let skills = app.own_skills();
    let message = {
        let state = app.news.lock();
        news::prompt(&state.news, &entries, &versions, &skills, now_ms())
    };
    // Counted, on disk too, before it starts, so one that fails, or Warden closing, never makes it two a day.
    let before = app.news.lock().news.tried_at;
    if !app.news.change(app, |s| s.news.tried_at = Some(now_ms())) {
        app.news.lock().news.tried_at = before;
        return Err("Warden could not save News, so nothing is picked.".into());
    }
    let answer = pick(&cli, &folder, &cwd, &message, &|| app.news.stopped());
    let picked = answer.and_then(|a| {
        news::read_answer(&a.text, &entries, now_ms()).map(|picked| (picked, a.tokens))
    });
    match picked {
        Ok((picked, (tokens_in, tokens_out))) => {
            (app.log)(&format!(
                "News: {} picked from {} new entries on {label} ({tokens_in} tokens in, {tokens_out} out)",
                picked.picks.len() + picked.also.len() + picked.tips.len(),
                entries.len(),
            ));
            app.news
                .change(app, |s| s.news.take(picked, &entries, now_ms()));
            Ok(())
        }
        Err(why) => {
            (app.log)(&format!("News: nothing picked on {label}: {why}"));
            Err(format!("Today's picks did not work out on {label}: {why}."))
        }
    }
}
