//! How long Claude and Codex worked on each work item, for the DevOps page to show next to DevOps' own estimate.
//!
//! A chat counts while it works ([`crate::sessions::Sessions::at_work`]), under the numbers its name or branch gives:
//! which of them are items is known only once the DevOps page was read, so that is worked out when an item is shown
//! ([`Worked::tell`]). Kept are those numbers and the seconds worked in each five minutes, nothing else: which of an
//! item's tasks was open at the time says whose step the time is.

use crate::devops::{OpenedItem, Progress, Step};
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io;
use std::path::Path;

pub const WORKED_FILE: &str = "worked.json";
/// The length of one mark.
const MARK_MS: i64 = 5 * 60_000;
/// The most one beat counts for: a computer that slept did not work.
const MAX_BEAT_S: i64 = 60;
/// The numbers of different names kept at most, and their marks together (about 1 MB).
pub const MAX_NAMES: usize = 500;
pub const MAX_MARKS: usize = 50_000;
/// Work can go on this long before its task is made in DevOps: one made so soon after the count began may have some
/// from before it.
const HEAD_START_MS: i64 = 60 * 60_000;
/// What a crash can lose at most.
const SAVE_EVERY_MS: i64 = 5 * 60_000;

/// The numbers one name gives, and when work was done under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    numbers: Vec<u32>,
    /// Five-minute marks since 1970 and the seconds worked in each, in order.
    at: Vec<(i64, u32)>,
    /// Of several numbers, the item each was found to be in ([`Worked::learn`]): one that is done leaves the list, and
    /// its share of the time stays its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    items: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    /// The numbers mean something only in this DevOps organisation.
    organization: String,
    /// Since when time is counted, and all of it is still here (ms).
    since: i64,
    worked: Vec<Entry>,
}

/// The time worked so far.
#[derive(Debug, Default)]
pub struct Worked {
    saved: Saved,
    /// Up to when time was counted.
    counted_to: Option<i64>,
    written_at: i64,
    changed: bool,
    /// The file is there but could not be read: it is left as it is, and this run counts for itself.
    unread: bool,
    /// The last write failed.
    failing: bool,
}

/// How much time something was to take, and took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Time {
    /// DevOps' Original Estimate, in minutes.
    pub estimate: Option<u32>,
    /// The minutes chats worked on it, for an item without those on its steps; `None` when there are none.
    pub worked: Option<u32>,
    /// It was made before Warden began to count, or just after, so some of the time can be missing.
    pub partial: bool,
}

impl Worked {
    /// What the last run saved.
    pub fn load(data_dir: &Path) -> (Worked, io::Result<()>) {
        match store::load(data_dir, WORKED_FILE) {
            Ok(saved) => {
                let mut worked = Worked {
                    saved,
                    ..Worked::default()
                };
                for entry in &mut worked.saved.worked {
                    entry.at.sort_unstable();
                }
                worked.keep_small();
                (worked, Ok(()))
            }
            Err(e) => {
                let worked = Worked {
                    unread: true,
                    ..Worked::default()
                };
                (worked, Err(e))
            }
        }
    }

    /// Counts for this organisation from now on: goes on where it was, or starts over for another one.
    pub fn count_for(&mut self, organization: &str, now: i64) {
        if !self.is_for(organization) {
            self.saved = Saved {
                organization: organization.to_owned(),
                since: now,
                worked: Vec::new(),
            };
            self.counted_to = None;
            self.written_at = 0;
            self.changed = true;
        }
    }

    fn is_for(&self, organization: &str) -> bool {
        self.saved.organization.eq_ignore_ascii_case(organization)
    }

    /// Since when time is counted; `None` while it is not.
    pub fn since(&self) -> Option<i64> {
        (!self.saved.organization.is_empty()).then_some(self.saved.since)
    }

    /// Adds the time since the last beat to each chat at work, given as the numbers its name gives.
    pub fn beat(&mut self, organization: &str, at_work: Vec<Vec<u32>>, now: i64) {
        if !self.is_for(organization) {
            return;
        }
        // A clock set back starts from there.
        let from = self.counted_to.unwrap_or(now).min(now);
        let seconds = (now - from) / 1000;
        self.counted_to = Some(from + seconds * 1000);
        let Some(seconds) = u32::try_from(seconds.min(MAX_BEAT_S))
            .ok()
            .filter(|s| *s > 0)
        else {
            return;
        };
        let mark = now.div_euclid(MARK_MS);
        for mut numbers in at_work {
            numbers.sort_unstable();
            numbers.dedup();
            if numbers.is_empty() {
                continue;
            }
            self.changed = true;
            let worked = &mut self.saved.worked;
            let i = worked
                .iter()
                .position(|e| e.numbers == numbers)
                .unwrap_or_else(|| {
                    worked.push(Entry {
                        numbers,
                        at: Vec::new(),
                        items: Vec::new(),
                    });
                    worked.len() - 1
                });
            let at = &mut worked[i].at;
            match at.binary_search_by_key(&mark, |(m, _)| *m) {
                Ok(i) => at[i].1 = at[i].1.saturating_add(seconds),
                Err(i) => at.insert(i, (mark, seconds)),
            }
        }
        self.keep_small();
    }

    /// Keeps which items the numbers of a shared name are in, as far as this reading knows.
    pub fn learn(&mut self, item_of: impl Fn(u32) -> Option<u32>) {
        for entry in &mut self.saved.worked {
            if entry.numbers.len() < 2 {
                continue;
            }
            for &number in &entry.numbers {
                let Some(item) = item_of(number) else {
                    continue;
                };
                match entry.items.iter_mut().find(|(n, _)| *n == number) {
                    Some((_, known)) if *known == item => continue,
                    Some((_, known)) => *known = item,
                    None => entry.items.push((number, item)),
                }
                self.changed = true;
            }
        }
    }

    /// Lets go of what was left alone longest. What was made before then may have lost some, so the time is complete
    /// only from there on.
    fn keep_small(&mut self) {
        let worked = &mut self.saved.worked;
        let mut marks: usize = worked.iter().map(|e| e.at.len()).sum();
        while worked.len() > MAX_NAMES || marks > MAX_MARKS {
            let oldest = worked
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.at.last().map(|(m, _)| *m))
                .map(|(i, _)| i);
            let Some(i) = oldest else { return };
            let gone = worked.swap_remove(i).at;
            marks -= gone.len();
            if let Some((last, _)) = gone.last() {
                self.saved.since = self.saved.since.max((last + 1) * MARK_MS);
            }
        }
    }

    /// Writes the file when there is something new and the last write is a while ago, or `now_or_never`. A failure is
    /// given once, until a write works again.
    pub fn save(&mut self, data_dir: &Path, now: i64, now_or_never: bool) -> io::Result<()> {
        let early = (self.written_at..self.written_at + SAVE_EVERY_MS).contains(&now);
        if self.unread || !self.changed || early && !now_or_never {
            return Ok(());
        }
        // One that fails is not tried again at every beat.
        self.written_at = now;
        let written = serde_json::to_vec(&self.saved)
            .map_err(io::Error::other)
            .and_then(|json| store::write_atomic(&data_dir.join(WORKED_FILE), &json));
        self.changed = written.is_err();
        let told = std::mem::replace(&mut self.failing, written.is_err());
        if told { Ok(()) } else { written }
    }

    /// Counts for nobody any more, and removes the file.
    pub fn forget(&mut self, data_dir: &Path) -> io::Result<()> {
        *self = Worked::default();
        match std::fs::remove_file(data_dir.join(WORKED_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Says how long chats worked on an opened item and on each of its steps. `item_of`: the item another number
    /// stands for, as far as the last reading knows, else an earlier one; time under the names of several items is
    /// shared evenly.
    pub fn tell(&self, item: &mut OpenedItem, item_of: impl Fn(u32) -> Option<u32>) {
        let mut itself = 0.0;
        let mut of_steps = vec![0.0; item.steps.len()];
        for entry in &self.saved.worked {
            let step_of = |n: u32| item.steps.iter().position(|s| s.id == n);
            let item_of = |n: u32| {
                item_of(n).or_else(|| entry.items.iter().find(|(m, _)| *m == n).map(|(_, i)| *i))
            };
            let (mut here, mut named, mut others) = (false, BTreeSet::new(), BTreeSet::new());
            for &n in &entry.numbers {
                let whole = item_of(n).unwrap_or(n);
                if let Some(step) = step_of(n).or_else(|| step_of(whole)) {
                    named.insert(step);
                } else if n == item.id || whole == item.id {
                    here = true;
                } else if item_of(n).is_some() {
                    others.insert(whole);
                }
            }
            if !here && named.is_empty() {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let share = |of: usize| 1.0 / of as f64;
            let ours = share(1 + others.len());
            for &(mark, seconds) in &entry.at {
                let seconds = f64::from(seconds) * ours;
                if named.is_empty() {
                    match open_at(&item.steps, mark * MARK_MS + MARK_MS / 2) {
                        Some(step) => of_steps[step] += seconds,
                        None => itself += seconds,
                    }
                } else {
                    for &step in &named {
                        of_steps[step] += seconds * share(named.len());
                    }
                }
            }
        }
        let partial =
            |made: Option<i64>| made.is_none_or(|at| at < self.saved.since + HEAD_START_MS);
        item.time.worked = minutes(itself);
        item.time.partial = partial(item.made);
        for (step, seconds) in item.steps.iter_mut().zip(of_steps) {
            step.time.worked = minutes(seconds);
            step.time.partial = partial(step.span.made);
        }
    }
}

/// Whole minutes, one at least for any time at all.
fn minutes(seconds: f64) -> Option<u32> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (seconds > 0.0).then(|| ((seconds / 60.0).round() as u32).max(1))
}

/// The step that was worked on then: of those the user had open, the one finished first, then the one begun first. When
/// none was open, one begun later, picked the same way: a step's task is often made, or set under way, only once its
/// work goes on or is done.
fn open_at(steps: &[Step], at: i64) -> Option<usize> {
    steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.mine || s.assignee.is_none())
        .filter(|(_, s)| s.progress != Progress::Todo)
        .filter(|(_, s)| s.span.ended.is_none_or(|ended| at < ended))
        .min_by_key(|(_, s)| {
            let begun = s.span.begun.unwrap_or(i64::MAX);
            (at < begun, s.span.ended.unwrap_or(i64::MAX), begun)
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devops::{ItemKind, Span, Stage};
    use crate::testdir::Dir;

    const MIN: i64 = 60_000;
    /// The start of a mark, long after 1970.
    const T0: i64 = 1_800_000_000_000 / MARK_MS * MARK_MS;

    fn counting(since: i64) -> Worked {
        let mut w = Worked::default();
        w.count_for("example", since);
        w
    }

    /// Works from one time to another, on a beat every 10 s.
    fn work(w: &mut Worked, numbers: &[&[u32]], from: i64, to: i64) {
        w.beat("example", Vec::new(), from);
        let mut now = from;
        while now < to {
            now = to.min(now + 10_000);
            w.beat("example", numbers.iter().map(|n| n.to_vec()).collect(), now);
        }
    }

    fn step(id: u32, made: i64, begun: i64, ended: Option<i64>) -> Step {
        Step {
            id,
            kind: ItemKind::Task,
            type_name: "Task".into(),
            name: "Fix".into(),
            title: "Fix".into(),
            stage: Stage::Build,
            progress: if ended.is_some() {
                Progress::Done
            } else {
                Progress::Now
            },
            state: "Active".into(),
            assignee: Some("Ann".into()),
            mine: true,
            time: Time::default(),
            span: Span {
                made: Some(made),
                begun: Some(begun),
                ended,
            },
        }
    }

    fn item(id: u32, steps: Vec<Step>) -> OpenedItem {
        OpenedItem {
            id,
            kind: ItemKind::Bug,
            type_name: "Bug".into(),
            title: "The bill is wrong".into(),
            state: "Active".into(),
            stage: Stage::Build,
            assignee: None,
            mine: true,
            since: None,
            steps,
            pull_requests: Vec::new(),
            more_pull_requests: 0,
            pull_requests_refused: false,
            activity: Vec::new(),
            time: Time::default(),
            made: Some(T0),
        }
    }

    /// The minutes on the item itself, then on each of its steps.
    fn told(
        w: &Worked,
        item: &mut OpenedItem,
        item_of: impl Fn(u32) -> Option<u32>,
    ) -> Vec<Option<u32>> {
        w.tell(item, item_of);
        std::iter::once(item.time.worked)
            .chain(item.steps.iter().map(|s| s.time.worked))
            .collect()
    }

    #[test]
    fn time_adds_up_while_chats_work_and_not_while_the_computer_sleeps() {
        let mut w = counting(T0);
        work(&mut w, &[&[5011]], T0, T0 + 42 * MIN);
        // Two chats side by side both count.
        work(&mut w, &[&[5011], &[5011]], T0 + 60 * MIN, T0 + 70 * MIN);
        assert_eq!(told(&w, &mut item(5011, vec![]), |_| None), [Some(62)]);
        assert_eq!(told(&w, &mut item(5012, vec![]), |_| None), [None]);
        // Eight hours without a beat are one minute at most, and a clock set back is none.
        w.beat("example", vec![vec![5011]], T0 + 550 * MIN);
        assert_eq!(told(&w, &mut item(5011, vec![]), |_| None), [Some(63)]);
        w.beat("example", vec![vec![5011]], T0);
        w.beat("example", vec![vec![5011]], T0 + 30_000);
        w.beat("example", vec![vec![5011]], T0 + 60_000);
        assert_eq!(told(&w, &mut item(5011, vec![]), |_| None), [Some(64)]);
        // Odd beats lose nothing.
        let mut w = counting(T0);
        for beat in 0..=100 {
            w.beat("example", vec![vec![5011]], T0 + beat * 10_900);
        }
        assert_eq!(told(&w, &mut item(5011, vec![]), |_| None), [Some(18)]);
    }

    #[test]
    fn time_goes_to_the_task_that_was_open() {
        let mut w = counting(T0);
        work(&mut w, &[&[1]], T0, T0 + 120 * MIN);
        // The analysis' task is made once its work is done; the fix and the test are open at once.
        let analysis = step(2, T0 + 20 * MIN, T0 + 20 * MIN, Some(T0 + 20 * MIN));
        let fix = step(3, T0 + 20 * MIN, T0 + 20 * MIN, Some(T0 + 90 * MIN));
        let test = step(4, T0 + 20 * MIN, T0 + 21 * MIN, None);
        let steps = vec![test.clone(), analysis.clone(), fix.clone()];
        assert_eq!(
            told(&w, &mut item(1, steps), |_| None),
            [None, Some(30), Some(20), Some(70)]
        );
        // Not yet begun, or somebody else's: the time is the item's own once the rest is done.
        let todo = Step {
            progress: Progress::Todo,
            ..test.clone()
        };
        let hers = Step {
            mine: false,
            ..test
        };
        for last in [todo, hers] {
            let steps = vec![analysis.clone(), fix.clone(), last];
            assert_eq!(
                told(&w, &mut item(1, steps), |_| None),
                [Some(30), Some(20), Some(70), None]
            );
        }
        // Work before the task was set under way is still the task's.
        let late = step(5, T0, T0 + 60 * MIN, None);
        assert_eq!(
            told(&w, &mut item(1, vec![late]), |_| None),
            [None, Some(120)]
        );
    }

    #[test]
    fn a_name_says_whose_time_it_is() {
        let mut w = counting(T0);
        work(&mut w, &[&[3]], T0, T0 + 10 * MIN);
        work(&mut w, &[&[9, 1]], T0 + 20 * MIN, T0 + 40 * MIN);
        work(&mut w, &[&[1, 777]], T0 + 40 * MIN, T0 + 45 * MIN);
        work(&mut w, &[&[31]], T0 + 50 * MIN, T0 + 56 * MIN);
        let steps = || vec![step(2, T0, T0, None), step(3, T0, T0 + MIN, None)];
        // 9 is another item, 777 nothing DevOps knows, 31 a task in the third.
        let item_of = |n| match n {
            1 | 2 => Some(1),
            9 => Some(9),
            3 | 31 => Some(3),
            _ => None,
        };
        // A task named is that task's; one name for two items is half of each.
        assert_eq!(
            told(&w, &mut item(1, steps()), item_of),
            [None, Some(15), Some(16)]
        );
        assert_eq!(told(&w, &mut item(9, vec![]), item_of), [Some(10)]);
        // Once the other item is done and gone from the list, its half is still its own.
        let mut later = counting(T0);
        later.saved.worked = w.saved.worked.clone();
        later.learn(item_of);
        let gone = |n| item_of(n).filter(|i| *i != 9);
        assert_eq!(
            told(&later, &mut item(1, steps()), gone),
            [None, Some(15), Some(16)]
        );
        later.changed = false;
        later.learn(gone);
        assert!(!later.changed, "nothing new");
        // Two tasks in one name share it.
        let mut w = counting(T0);
        work(&mut w, &[&[1, 2, 3]], T0, T0 + 10 * MIN);
        assert_eq!(
            told(&w, &mut item(1, steps()), item_of),
            [None, Some(5), Some(5)]
        );
    }

    #[test]
    fn what_was_there_before_the_count_is_said_to_be_partial() {
        let w = counting(T0 + MIN);
        let mut old = item(
            1,
            vec![
                step(2, T0, T0, None),
                step(3, T0 + 62 * MIN, T0 + 62 * MIN, None),
            ],
        );
        w.tell(&mut old, |_| None);
        assert!(old.time.partial && old.steps[0].time.partial);
        assert!(!old.steps[1].time.partial);
        assert_eq!(w.since(), Some(T0 + MIN));
        assert_eq!(Worked::default().since(), None);
    }

    #[test]
    fn the_count_outlives_a_restart_for_its_organisation_only() {
        let dir = Dir::new("worked");
        let mut w = counting(T0);
        work(&mut w, &[&[1]], T0, T0 + 10 * MIN);
        w.save(dir.path(), T0 + 10 * MIN, false).expect("save");
        // Not again so soon, but when it stops.
        work(&mut w, &[&[1]], T0 + 10 * MIN, T0 + 12 * MIN);
        w.save(dir.path(), T0 + 12 * MIN, false).expect("save");
        let minutes = |w: &Worked| told(w, &mut item(1, vec![]), |_| None);
        assert_eq!(minutes(&Worked::load(dir.path()).0), [Some(10)]);
        w.save(dir.path(), T0 + 12 * MIN, true).expect("save");

        let (mut again, loaded) = Worked::load(dir.path());
        loaded.expect("load");
        again.count_for("Example", T0 + 60 * MIN);
        assert_eq!((minutes(&again), again.since()), (vec![Some(12)], Some(T0)));
        // A beat that comes late, for a connection that is gone, counts for nobody.
        again.beat("another", vec![vec![1]], T0 + 61 * MIN);
        again.beat("another", vec![vec![1]], T0 + 62 * MIN);
        assert_eq!(minutes(&again), [Some(12)]);
        again.count_for("another", T0 + 62 * MIN);
        assert_eq!(
            (minutes(&again), again.since()),
            (vec![None], Some(T0 + 62 * MIN))
        );

        again.forget(dir.path()).expect("forget");
        assert!(!dir.path().join(WORKED_FILE).exists());
        again.save(dir.path(), T0 + 99 * MIN, true).expect("save");
        assert!(!dir.path().join(WORKED_FILE).exists());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let dir = Dir::new("worked-unread");
        // A folder in its place: neither read nor replaced.
        std::fs::create_dir(dir.path().join(WORKED_FILE)).expect("folder");
        let (mut w, loaded) = Worked::load(dir.path());
        assert!(loaded.is_err());
        w.count_for("example", T0);
        work(&mut w, &[&[1]], T0, T0 + 10 * MIN);
        w.save(dir.path(), T0 + 10 * MIN, true).expect("no write");
        assert_eq!(told(&w, &mut item(1, vec![]), |_| None), [Some(10)]);
        // One that cannot be written is said once.
        let mut w = counting(T0);
        assert!(w.save(dir.path(), T0, true).is_err());
        assert!(w.save(dir.path(), T0, true).is_ok());
    }

    #[test]
    fn what_was_left_alone_longest_goes_first() {
        let mut w = counting(T0);
        let many = u32::try_from(MAX_NAMES).expect("fits");
        for n in 0..=many {
            let at = T0 + i64::from(n) * MARK_MS;
            work(&mut w, &[&[10_000 + n]], at, at + 10_000);
        }
        assert_eq!(w.saved.worked.len(), MAX_NAMES);
        assert!(w.saved.worked.iter().all(|e| e.numbers != [10_000]));
        // What was there before then may miss some of its time now.
        assert_eq!(w.since(), Some(T0 + MARK_MS));
        let mut again = item(10_000, vec![]);
        again.made = Some(T0 + MIN);
        w.tell(&mut again, |_| None);
        assert!(again.time.partial);

        let long = |numbers: u32, from: i64, marks: usize| Entry {
            numbers: vec![numbers],
            at: (from..).take(marks).map(|m| (m, 300)).collect(),
            items: Vec::new(),
        };
        w.saved.worked = vec![long(1, 100, MAX_MARKS / 2), long(2, 0, MAX_MARKS / 2 + 1)];
        w.keep_small();
        assert_eq!(w.saved.worked, [long(1, 100, MAX_MARKS / 2)]);
        // About a megabyte at its largest.
        w.saved.worked = vec![long(1, T0 / MARK_MS, MAX_MARKS)];
        w.keep_small();
        let json = serde_json::to_vec(&w.saved).expect("json");
        assert!((500_000..1_100_000).contains(&json.len()), "{}", json.len());
    }
}
