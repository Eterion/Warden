//! The DevOps page in the running core (`warden_core::devops`): read only when the open page asks, and kept in memory
//! alone. The token lives in Windows Credential Manager and is taken out only for the length of a reading.

use crate::app::{ApiError, ApiResult, App};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use warden_core::devops::{
    self, Connection, DevOpsEndpoint, Learned, OpenedItem, Reading, Refused, Request, TokenStore,
    Types, WorkItem,
};
use warden_core::secret::Secret;
use warden_core::sessions::{self, Session};
use warden_core::time::now_ms;
use warden_core::worked::Worked;

/// The page asks every two minutes; a reading younger than this answers it, so a second window or a quick return to
/// the page reads nothing again.
const FRESH_MS: i64 = 100 * 1000;
/// An item that took longer than this to read is worth a line in the log.
const SLOW_ITEM: Duration = Duration::from_secs(10);
/// The project's types and states change rarely.
const TYPES_FRESH_MS: i64 = 12 * 60 * 60 * 1000;
/// The search for older items takes DevOps long and its answer changes by the day: once in so long is enough, and one
/// that failed is not tried again at once.
const OLDER_FRESH_MS: i64 = 12 * 60 * 60 * 1000;
const OLDER_AGAIN_MS: i64 = 60 * 60 * 1000;

/// Whether `now` is within `for_ms` of `at`; a clock set back since says no.
fn fresh(at: Option<i64>, now: i64, for_ms: i64) -> bool {
    at.is_some_and(|at| (at..at + for_ms).contains(&now))
}

#[derive(Default)]
struct State {
    types: Option<(i64, Types)>,
    /// The last reading that worked, and when.
    reading: Option<(i64, Reading)>,
    learned: Learned,
    /// The item each number a chat can be named by stands for, as of that reading.
    numbers: HashMap<u32, u32>,
    /// The item the page has open, or had last.
    opened: Option<Opened>,
    /// The older items' ids, and when they were found.
    older: Option<(i64, Vec<u32>)>,
    /// When the search for them last failed.
    older_failed_at: Option<i64>,
    /// How many times the connection has changed: what was asked for an earlier one is dropped.
    connection: u64,
    /// When DevOps was last asked, whatever came of it.
    tried_at: Option<i64>,
    /// DevOps asked to be left alone until then.
    not_before: i64,
    problem: Option<ProblemView>,
}

/// The one item kept with its steps, pull requests and history.
struct Opened {
    id: u32,
    /// The last reading of it that worked, and when.
    item: Option<(i64, OpenedItem)>,
    /// When it was last asked for, whatever came of it; `None` once the user asked for everything again.
    tried_at: Option<i64>,
    problem: Option<ProblemView>,
}

impl State {
    fn older(&self, now: i64) -> Older {
        if fresh(self.older.as_ref().map(|(at, _)| *at), now, OLDER_FRESH_MS) {
            Older::Ready
        } else if !fresh(self.older_failed_at, now, OLDER_AGAIN_MS) {
            Older::Wanted
        } else if self.older.is_some() {
            Older::Ready
        } else {
            Older::Failed
        }
    }

    /// Whether the page shows this item: in a list, over or under one that is, or open since before it left.
    fn shows(&self, id: u32) -> bool {
        let listed = |(_, r): &(i64, Reading)| {
            let mut all = r.items.iter().chain(&r.parents).chain(&r.tasks);
            all.any(|i| i.id == id)
        };
        self.reading.as_ref().is_some_and(listed)
            || self
                .opened
                .as_ref()
                .is_some_and(|o| o.id == id && o.item.is_some())
    }

    fn opened_item(&self) -> Option<&OpenedItem> {
        Some(&self.opened.as_ref()?.item.as_ref()?.1)
    }

    /// Takes a reading that worked. Returns whether a chat may be for another item now.
    fn take(&mut self, at: i64, reading: Reading, learned: Learned) -> bool {
        let numbers = reading.numbers(&learned);
        self.reading = Some((at, reading));
        self.learned = learned;
        std::mem::replace(&mut self.numbers, numbers) != self.numbers
    }

    /// A new connection, or none: nothing of the one before stays but the wait DevOps asked for.
    fn start_over(&mut self) {
        *self = State {
            not_before: self.not_before,
            connection: self.connection + 1,
            ..State::default()
        };
    }
}

/// What the core keeps for the DevOps page.
#[derive(Default)]
pub struct Desk {
    source: Option<(Arc<dyn DevOpsEndpoint>, Arc<dyn TokenStore>)>,
    state: Mutex<State>,
    /// One reading or change of the connection at a time.
    turn: Mutex<()>,
    /// One search for older items at a time, beside the readings: it can take a minute.
    older_turn: Mutex<()>,
    /// One item at a time, beside the readings: a click does not wait for one.
    item_turn: Mutex<()>,
    /// The item the page asked for last; an earlier one still waiting its turn is not read any more.
    wanted: AtomicU32,
    /// Held while a connection takes the place of another, so that nobody takes the one's token for the other.
    change: Mutex<()>,
}

/// Why the page has nothing new, as the user can act on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    /// It needs another token: DevOps takes the one it has no more, or there is none.
    Token,
    /// The organisation or project has to be changed.
    Names,
    /// Nothing to do: Warden reads again on its own.
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemView {
    kind: ProblemKind,
    message: &'static str,
}

/// What the state says of DevOps: `null` there while it is not connected.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevOpsSummary {
    organization: String,
    project: String,
    problem: Option<ProblemView>,
}

/// `GET /api/devops`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevOpsView {
    read_at: Option<i64>,
    problem: Option<ProblemView>,
    items: Vec<WorkItem>,
    parents: Vec<WorkItem>,
    tasks: Vec<WorkItem>,
    older: Older,
}

/// `GET /api/devops/items/{id}`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    read_at: Option<i64>,
    problem: Option<ProblemView>,
    item: Option<OpenedItem>,
    /// Since when the time in it is counted.
    counted_since: Option<i64>,
}

/// Whether the items include those the user handed on that nobody has changed for half a year. DevOps takes long to
/// find them, so the page asks for them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Older {
    Ready,
    /// The page should ask for them.
    Wanted,
    /// DevOps did not find them; Warden tries again in an hour.
    Failed,
}

const NO_TOKEN: ProblemView = ProblemView {
    kind: ProblemKind::Token,
    message: "Warden has no DevOps token any more. Connect again with a new one.",
};
const STORE_REFUSED: ProblemView = ProblemView {
    kind: ProblemKind::Waiting,
    message: "Windows Credential Manager did not give Warden the token.",
};

const NO_PULL_REQUESTS: ProblemView = ProblemView {
    kind: ProblemKind::Token,
    message: "The token may not read pull requests. Make one with Code: Read as well.",
};
const ITEM_GONE: ProblemView = ProblemView {
    kind: ProblemKind::Waiting,
    message: "DevOps has no such item any more, or you do not have access to it.",
};

fn problem(refused: &Refused) -> ProblemView {
    let (kind, message) = match refused {
        Refused::Token => (
            ProblemKind::Token,
            "DevOps does not take the token. It may be wrong, expired or made for another organisation.",
        ),
        Refused::Forbidden => (
            ProblemKind::Token,
            "The token may not read work items. Make one with Work Items: Read.",
        ),
        Refused::NotFound => (
            ProblemKind::Names,
            "DevOps has no such organisation or project, or you do not have access to it.",
        ),
        Refused::Busy { .. } => (
            ProblemKind::Waiting,
            "DevOps asked Warden to wait before it reads again.",
        ),
        Refused::Slow => (ProblemKind::Waiting, "DevOps took too long to answer."),
        Refused::Failed(_) => (
            ProblemKind::Waiting,
            "Warden could not read DevOps just now.",
        ),
    };
    ProblemView { kind, message }
}

/// For the log: never a name, a title or a token.
fn reason(refused: &Refused) -> String {
    match refused {
        Refused::Token => "the token was refused".into(),
        Refused::Forbidden => "the token may not read work items".into(),
        Refused::NotFound => "no such organisation or project".into(),
        Refused::Busy { seconds } => format!("it asks to wait {seconds} s"),
        Refused::Slow => "no answer in time".into(),
        Refused::Failed(why) => why.clone(),
    }
}

/// Every request goes through this. A wait DevOps asks for in any answer is the desk's, so a reading and the search for
/// older items beside it both keep to it. It also notes what is asked, so the log says what the page costs and what failed.
struct Watched<'a> {
    desk: &'a Desk,
    endpoint: &'a dyn DevOpsEndpoint,
    asked: Mutex<Asked>,
}

#[derive(Default, Clone, Copy)]
struct Asked {
    requests: u32,
    last: &'static str,
    slowest: (Duration, &'static str),
}

impl<'a> Watched<'a> {
    fn new(desk: &'a Desk, endpoint: &'a dyn DevOpsEndpoint) -> Self {
        Self {
            desk,
            endpoint,
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> Asked {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why it failed, and on what.
    fn reason(&self, refused: &Refused) -> String {
        format!("{} ({})", reason(refused), self.asked().last)
    }
}

impl DevOpsEndpoint for Watched<'_> {
    fn send(&self, at: &Connection, request: &Request, token: &Secret) -> Result<String, Refused> {
        let started = Instant::now();
        let answer = self.endpoint.send(at, request, token);
        let refused = match &answer {
            Err(Refused::Busy { seconds }) => *seconds,
            _ => 0,
        };
        let wait = refused.max(self.endpoint.asked_to_wait());
        if wait > 0 {
            self.desk.keep_waiting(wait);
        }
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.requests += 1;
        asked.last = request.name();
        asked.slowest = asked.slowest.max((started.elapsed(), request.name()));
        answer
    }

    /// What is left of the wait, in whole seconds.
    fn asked_to_wait(&self) -> u64 {
        let left = self.desk.lock().not_before.saturating_sub(now_ms());
        u64::try_from(left).unwrap_or(0).div_ceil(1000)
    }
}

impl Desk {
    pub fn new(source: Arc<dyn DevOpsEndpoint>, tokens: Arc<dyn TokenStore>) -> Desk {
        Desk {
            source: Some((source, tokens)),
            ..Desk::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn source(&self) -> ApiResult<(&dyn DevOpsEndpoint, &dyn TokenStore)> {
        self.source
            .as_ref()
            .map(|(e, t)| (&**e, &**t))
            .ok_or_else(|| ApiError::bad("This Warden cannot read Azure DevOps."))
    }

    pub fn summary(&self, at: &Connection) -> DevOpsSummary {
        DevOpsSummary {
            organization: at.organization().to_owned(),
            project: at.project().to_owned(),
            problem: self.lock().problem.clone(),
        }
    }

    /// Says of each session which of the items it is for, as far as the last reading knows.
    pub fn link(&self, list: &mut [Session]) {
        let s = self.lock();
        sessions::link_items(list, |number| s.numbers.get(&number).copied());
    }

    /// Leaves DevOps alone for so long, whoever asks next.
    fn keep_waiting(&self, seconds: u64) {
        let ms = i64::try_from(seconds)
            .unwrap_or(i64::MAX)
            .saturating_mul(1000);
        let mut s = self.lock();
        s.not_before = s.not_before.max(now_ms().saturating_add(ms));
    }

    fn view(&self) -> DevOpsView {
        let s = self.lock();
        let (read_at, reading) = s.reading.clone().unzip();
        let reading = reading.unwrap_or_default();
        DevOpsView {
            read_at,
            problem: s.problem.clone(),
            items: reading.items,
            parents: reading.parents,
            tasks: reading.tasks,
            older: s.older(now_ms()),
        }
    }
}

const NOT_CONNECTED: &str = "Connect Warden to Azure DevOps in Settings first.";
const NO_SUCH_ITEM: &str = "The DevOps page has no such item.";

/// The item asked for last, as far as it is known, with the time chats worked on it. Waits for no other lock while the
/// state's is held.
fn item_view(s: MutexGuard<'_, State>, worked: &Mutex<Worked>) -> ItemView {
    let mut view = bare_item_view(&s);
    let numbers = s.numbers.clone();
    drop(s);
    let worked = worked.lock().unwrap_or_else(PoisonError::into_inner);
    view.counted_since = worked.since();
    if let Some(item) = &mut view.item {
        worked.tell(item, |number| numbers.get(&number).copied());
    }
    view
}

fn bare_item_view(s: &State) -> ItemView {
    let opened = s.opened.as_ref();
    let (read_at, item) = opened.and_then(|o| o.item.clone()).unzip();
    let waiting = item
        .is_none()
        .then(|| problem(&Refused::Busy { seconds: 0 }));
    ItemView {
        read_at,
        problem: opened.and_then(|o| o.problem.clone()).or(waiting),
        item,
        counted_since: None,
    }
}

impl App {
    /// The items as the page shows them, read first when the last reading is no longer fresh, or when the user asks
    /// for one (`now`). A reading that fails leaves the last items, and says why.
    pub fn devops(&self, now: bool) -> ApiResult<DevOpsView> {
        if now && let Some(opened) = &mut self.devops.lock().opened {
            opened.tried_at = None;
        }
        // The user's own ask also reads the project's states again.
        self.read_devops(now, now)
    }

    /// One item of the list with its steps, pull requests and history, read when the last reading of it is no longer
    /// fresh. A reading that fails leaves the last one, and says why.
    pub fn devops_item(&self, id: u32) -> ApiResult<ItemView> {
        let desk = &self.devops;
        let (endpoint, tokens) = desk.source()?;
        desk.wanted.store(id, Ordering::Relaxed);
        let _item = desk
            .item_turn
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if desk.wanted.load(Ordering::Relaxed) != id {
            return Err(ApiError(409, "Another item was opened since.".into()));
        }
        let (at, types, me, connection, token) = {
            let _change = desk.change.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(at) = self.devops_connection() else {
                return Err(ApiError(409, NOT_CONNECTED.into()));
            };
            let mut s = desk.lock();
            let types = s.types.as_ref().map(|(_, types)| types.clone());
            let Some(types) = types.filter(|_| s.shows(id)) else {
                return Err(ApiError(404, NO_SUCH_ITEM.into()));
            };
            if s.opened.as_ref().is_none_or(|o| o.id != id) {
                s.opened = Some(Opened {
                    id,
                    item: None,
                    tried_at: None,
                    problem: None,
                });
            }
            let now = now_ms();
            let tried_at = s.opened.as_ref().and_then(|o| o.tried_at);
            if fresh(tried_at, now, FRESH_MS) || now < s.not_before {
                return Ok(item_view(s, &self.worked));
            }
            let (me, connection) = (s.learned.me.clone(), s.connection);
            drop(s);
            (at, types, me, connection, tokens.get())
        };
        let (started, watched) = (Instant::now(), Watched::new(desk, endpoint));
        let read = match token {
            Ok(Some(token)) => devops::read_item(&watched, &at, &token, &types, me.as_deref(), id)
                .map_err(|r| {
                    let problem = match r {
                        Refused::NotFound => ITEM_GONE,
                        _ => problem(&r),
                    };
                    (problem, watched.reason(&r))
                }),
            Ok(None) => Err((NO_TOKEN, "there is no token".into())),
            Err(why) => Err((STORE_REFUSED, why)),
        };
        if started.elapsed() > SLOW_ITEM {
            let asked = watched.asked();
            (self.log)(&format!(
                "reading an item took {} requests and {} ms, the longest {} ms for {}",
                asked.requests,
                started.elapsed().as_millis(),
                asked.slowest.0.as_millis(),
                asked.slowest.1
            ));
        }
        let mut s = desk.lock();
        let now = now_ms();
        let opened = match &mut s.opened {
            // It is dropped when the connection changes.
            Some(opened) if opened.id == id => opened,
            _ => return Err(ApiError(409, NOT_CONNECTED.into())),
        };
        let mut told = None;
        opened.tried_at = Some(now);
        match read {
            Ok(item) => {
                opened.item = Some((now, item));
                opened.problem = None;
            }
            Err((problem, why)) => {
                // Once for each problem, not at every try.
                if opened.problem.as_ref() != Some(&problem) {
                    (self.log)(&format!("could not read an item from Azure DevOps: {why}"));
                }
                // What the user has to fix is said above the list too.
                if problem.kind != ProblemKind::Waiting {
                    told = Some(problem.clone());
                }
                opened.problem = Some(problem);
            }
        }
        if s.connection != connection {
            return Err(ApiError(409, NOT_CONNECTED.into()));
        }
        let changed = told.is_some() && s.problem != told;
        if changed {
            s.problem = told;
        }
        let view = item_view(s, &self.worked);
        if changed {
            self.desk_changed();
        }
        Ok(view)
    }

    fn worked(&self) -> MutexGuard<'_, Worked> {
        self.worked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save_worked(&self, worked: &mut Worked, now: i64, now_or_never: bool) {
        if let Err(e) = worked.save(&self.data_dir, now, now_or_never) {
            (self.log)(&format!("could not save the time worked: {e}"));
        }
    }

    /// One beat of the time the chats work, for their items. Only while Warden is connected.
    pub fn count_work(&self) {
        let now = now_ms();
        if let Some((organization, at_work)) = self.chats_at_work(now) {
            let mut worked = self.worked();
            worked.beat(&organization, at_work, now);
            self.save_worked(&mut worked, now, false);
        }
    }

    /// Writes what was counted since the last write (the server stops).
    pub fn finish_work(&self) {
        self.save_worked(&mut self.worked(), now_ms(), true);
    }

    /// Looks for the older items, when it is time to: the page's next reading then has them. Meanwhile the readings go
    /// on, and the connection can be changed. It reads nothing more itself: the page may be gone by the time it ends.
    pub fn devops_older(&self) -> ApiResult<DevOpsView> {
        let desk = &self.devops;
        let (endpoint, tokens) = desk.source()?;
        let _older = desk
            .older_turn
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (at, types, connection, token) = {
            let _turn = desk.turn();
            let Some(at) = self.devops_connection() else {
                return Err(ApiError(409, NOT_CONNECTED.into()));
            };
            let s = desk.lock();
            let now = now_ms();
            let types = s
                .types
                .as_ref()
                .filter(|_| s.older(now) == Older::Wanted && now >= s.not_before);
            let Some((_, types)) = types.cloned() else {
                drop(s);
                return Ok(desk.view());
            };
            let connection = s.connection;
            drop(s);
            // Without a token the next reading says so.
            let Ok(Some(token)) = tokens.get() else {
                return Ok(desk.view());
            };
            (at, types, connection, token)
        };
        let found = devops::read_older(&Watched::new(desk, endpoint), &at, &token, &types);
        drop(token);
        let mut changed = false;
        let mut s = desk.lock();
        if s.connection == connection {
            let now = now_ms();
            match found {
                Ok(ids) => {
                    s.older = Some((now, ids));
                    s.older_failed_at = None;
                    s.tried_at = None;
                }
                // It is asked again once the wait is over.
                Err(Refused::Busy { .. }) => {}
                Err(refused) => {
                    s.older_failed_at = Some(now);
                    (self.log)(&format!(
                        "could not look for older items in Azure DevOps: {}",
                        reason(&refused)
                    ));
                    // What the user has to fix is said at once, not at the next reading.
                    let problem = problem(&refused);
                    if problem.kind != ProblemKind::Waiting {
                        changed = s.problem.as_ref() != Some(&problem);
                        s.problem = Some(problem);
                    }
                }
            }
        }
        drop(s);
        if changed {
            self.desk_changed();
        }
        if self.devops_connection().is_none() {
            return Err(ApiError(409, NOT_CONNECTED.into()));
        }
        Ok(desk.view())
    }

    /// `now`: also when the last reading is still fresh. `types_too`: the project's states as well.
    fn read_devops(&self, now: bool, types_too: bool) -> ApiResult<DevOpsView> {
        let desk = &self.devops;
        let (endpoint, tokens) = desk.source()?;
        let _turn = desk.turn();
        let Some(at) = self.devops_connection() else {
            return Err(ApiError(409, NOT_CONNECTED.into()));
        };
        let started = now_ms();
        let chats = self.chat_numbers();
        let (types, older, mut learned) = {
            let s = desk.lock();
            if (fresh(s.tried_at, started, FRESH_MS) && !now) || started < s.not_before {
                drop(s);
                return Ok(desk.view());
            }
            let types = s
                .types
                .as_ref()
                .filter(|(at, _)| !types_too && fresh(Some(*at), started, TYPES_FRESH_MS))
                .cloned();
            let older = s.older.as_ref().map(|(_, ids)| ids.clone());
            (types, older.unwrap_or_default(), s.learned.clone())
        };
        if types_too {
            learned.ask_chats_again();
        }
        let watched = Watched::new(desk, endpoint);
        let read = match tokens.get() {
            Ok(Some(token)) => read(&watched, &at, &token, types, &older, &mut learned)
                .map_err(|refused| (problem(&refused), watched.reason(&refused)))
                .inspect(|(types, reading)| {
                    // Without an answer those chats stay apart, and the next reading asks again.
                    if let Err(refused) = devops::find_chats(
                        &watched,
                        &at,
                        &token,
                        &types.1,
                        reading,
                        &chats,
                        &mut learned,
                    ) {
                        (self.log)(&format!(
                            "could not ask Azure DevOps which items the chats are for: {}",
                            watched.reason(&refused)
                        ));
                    }
                }),
            Ok(None) => Err((NO_TOKEN, "there is no token".into())),
            Err(why) => Err((STORE_REFUSED, why)),
        };
        let changed = {
            let mut s = desk.lock();
            let before = s.problem.take();
            let after = now_ms();
            s.tried_at = Some(after);
            let mut moved = false;
            match read {
                Ok((types, reading)) => {
                    if reading.pulls_refused && before.as_ref() != Some(&NO_PULL_REQUESTS) {
                        (self.log)("the Azure DevOps token may not read pull requests");
                    }
                    s.problem = reading.pulls_refused.then_some(NO_PULL_REQUESTS);
                    s.types = Some(types);
                    moved = s.take(after, reading, learned);
                }
                Err((problem, why)) => {
                    s.learned = learned;
                    // Once for each problem, not at every try.
                    if before.as_ref() != Some(&problem) {
                        (self.log)(&format!("could not read Azure DevOps: {why}"));
                    }
                    s.problem = Some(problem);
                }
            }
            s.problem != before || moved
        };
        let numbers = desk.lock().numbers.clone();
        self.worked().learn(|number| numbers.get(&number).copied());
        if changed {
            self.desk_changed();
        }
        Ok(desk.view())
    }

    /// Connects the page to a project: DevOps is asked first, and only a connection that works is kept. Without a
    /// token the one Warden has is used, within the same organisation only.
    pub fn connect_devops(
        &self,
        organization: &str,
        project: &str,
        token: Option<Secret>,
    ) -> ApiResult<()> {
        let desk = &self.devops;
        let (endpoint, tokens) = desk.source()?;
        let at = Connection::new(organization, project).map_err(ApiError::bad)?;
        let _turn = desk.turn();
        let before = self.devops_connection();
        let kept = tokens.get().map_err(|why| self.store_refused(&why))?;
        let given = match token {
            Some(token) => {
                let token = Secret::from(token.expose().trim().to_owned());
                if !devops::looks_like_a_token(token.expose()) {
                    return Err(ApiError::bad(
                        "That does not look like a token. Copy the whole token from DevOps.",
                    ));
                }
                Some(token)
            }
            None => None,
        };
        // Organisations are named without regard to case.
        let same = before
            .as_ref()
            .is_some_and(|b| b.organization().eq_ignore_ascii_case(at.organization()));
        let token = match (&given, &kept) {
            (Some(token), _) => token,
            (None, Some(token)) if same => token,
            (None, Some(_)) if before.is_some() => {
                return Err(ApiError::bad(
                    "Another organisation needs a token of its own.",
                ));
            }
            _ => return Err(ApiError::bad("Paste a token to connect.")),
        };
        // Asked to wait, Warden does, whatever connection it is asked for.
        if now_ms() < desk.lock().not_before {
            let busy = problem(&Refused::Busy { seconds: 0 });
            return Err(ApiError(409, busy.message.into()));
        }
        let (started, watched) = (Instant::now(), Watched::new(desk, endpoint));
        let mut learned = Learned::default();
        let first = read(&watched, &at, token, None, &[], &mut learned);
        let (types, reading) = first.map_err(|refused| {
            (self.log)(&format!(
                "could not connect to Azure DevOps: {}",
                watched.reason(&refused)
            ));
            ApiError(409, problem(&refused).message.into())
        })?;
        let asked = watched.asked();
        (self.log)(&format!(
            "connected to Azure DevOps: the first reading took {} requests and {} ms, the longest {} ms for {}",
            asked.requests,
            started.elapsed().as_millis(),
            asked.slowest.0.as_millis(),
            asked.slowest.1
        ));
        let change = desk.change.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(token) = &given {
            tokens.set(token).map_err(|why| self.store_refused(&why))?;
        }
        let connected_to = at.organization().to_owned();
        if let Err(e) = self.keep_devops(Some(at)) {
            self.put_back(tokens, kept.as_ref());
            return Err(e);
        }
        let now = now_ms();
        {
            let mut worked = self.worked();
            worked.count_for(&connected_to, now);
            self.save_worked(&mut worked, now, true);
        }
        let mut s = desk.lock();
        s.start_over();
        s.types = Some(types);
        s.problem = reading.pulls_refused.then_some(NO_PULL_REQUESTS);
        s.take(now, reading, learned);
        s.tried_at = Some(now);
        drop(s);
        drop(change);
        self.desk_changed();
        Ok(())
    }

    /// Forgets the connection, its items, its token and the time worked on them.
    pub fn disconnect_devops(&self) -> ApiResult<()> {
        let desk = &self.devops;
        let (_, tokens) = desk.source()?;
        let _turn = desk.turn();
        let kept = tokens.get().map_err(|why| self.store_refused(&why))?;
        let change = desk.change.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.remove().map_err(|why| self.store_refused(&why))?;
        if let Err(e) = self.keep_devops(None) {
            self.put_back(tokens, kept.as_ref());
            return Err(e);
        }
        desk.lock().start_over();
        if let Err(e) = self.worked().forget(&self.data_dir) {
            (self.log)(&format!("could not remove the time worked: {e}"));
        }
        drop(change);
        (self.log)("disconnected from Azure DevOps");
        self.desk_changed();
        Ok(())
    }

    /// Nothing half done: the settings could not be saved, so the token is again the one from before, or none.
    fn put_back(&self, tokens: &dyn TokenStore, kept: Option<&Secret>) {
        let back = match kept {
            Some(token) => tokens.set(token),
            None => tokens.remove(),
        };
        if let Err(why) = back {
            (self.log)(&format!("could not put the DevOps token back: {why}"));
        }
    }

    fn store_refused(&self, why: &str) -> ApiError {
        (self.log)(&format!("could not use the DevOps token's store: {why}"));
        ApiError(
            500,
            "Windows Credential Manager did not let Warden keep or remove the token.".into(),
        )
    }

    /// Opens one of the shown items, or a step of the opened one, in the user's browser, at an address Warden builds.
    pub fn open_work_item(&self, id: u32) -> ApiResult<()> {
        let shown = {
            let s = self.devops.lock();
            let step = |i: &OpenedItem| i.steps.iter().any(|step| step.id == id);
            s.shows(id) || s.opened_item().is_some_and(step)
        };
        let url = self
            .devops_connection()
            .filter(|_| shown)
            .map(|at| at.item_url(id))
            .ok_or_else(|| ApiError(404, NO_SUCH_ITEM.into()))?;
        self.open_devops(&url)
    }

    /// Opens one of the opened item's pull requests.
    pub fn open_pull_request(&self, id: u32) -> ApiResult<()> {
        let url = {
            let s = self.devops.lock();
            let pulls = s.opened_item().map(|i| i.pull_requests.as_slice());
            pulls
                .unwrap_or_default()
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.url.clone())
        };
        let url =
            url.ok_or_else(|| ApiError(404, "The open item has no such pull request.".into()))?;
        self.open_devops(&url)
    }

    /// Opens DevOps' own page where the user makes a token.
    pub fn open_token_page(&self, organization: &str) -> ApiResult<()> {
        let url = devops::tokens_url(organization).ok_or_else(|| {
            ApiError::bad("Write the organisation's name first: the page belongs to it.")
        })?;
        self.open_devops(&url)
    }

    fn open_devops(&self, url: &str) -> ApiResult<()> {
        let Some(desktop) = self.desktop() else {
            return Err(ApiError::bad("Only the desktop app opens links."));
        };
        desktop.open_link(url).map_err(|e| {
            (self.log)(&format!("could not open Azure DevOps: {}", e.kind()));
            ApiError(500, "Warden could not open the browser.".into())
        })
    }
}

/// One whole reading; `types` when the project's are still known.
fn read(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    types: Option<(i64, Types)>,
    older: &[u32],
    learned: &mut Learned,
) -> Result<((i64, Types), Reading), Refused> {
    let types = match types {
        Some(types) => types,
        None => (now_ms(), devops::read_types(endpoint, at, token)?),
    };
    let reading = devops::read_items(endpoint, at, token, &types.1, older, learned)?;
    Ok((types, reading))
}
