//! The DevOps page in the running core (`warden_core::devops`): read only when the open page asks, and kept in memory
//! alone. The token lives in Windows Credential Manager and is taken out only for the length of a reading.

use crate::app::{ApiError, ApiResult, App};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use warden_core::devops::{
    self, Connection, DevOpsEndpoint, Reading, Refused, Request, TokenStore, Types, WorkItem,
};
use warden_core::secret::Secret;
use warden_core::time::now_ms;

/// The page asks every two minutes; a reading younger than this answers it, so a second window or a quick return to
/// the page reads nothing again.
const FRESH_MS: i64 = 100 * 1000;
/// The project's types and states change rarely.
const TYPES_FRESH_MS: i64 = 12 * 60 * 60 * 1000;

#[derive(Default)]
struct State {
    types: Option<(i64, Types)>,
    /// The last reading that worked, and when.
    reading: Option<(i64, Reading)>,
    /// When DevOps was last asked, whatever came of it.
    tried_at: Option<i64>,
    /// DevOps asked to be left alone until then.
    not_before: i64,
    problem: Option<ProblemView>,
}

/// What the core keeps for the DevOps page.
#[derive(Default)]
pub struct Desk {
    source: Option<(Arc<dyn DevOpsEndpoint>, Arc<dyn TokenStore>)>,
    state: Mutex<State>,
    /// One reading or change of the connection at a time.
    turn: Mutex<()>,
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
    /// There were more items than a reading takes.
    cut: bool,
    items: Vec<WorkItem>,
}

const NO_TOKEN: ProblemView = ProblemView {
    kind: ProblemKind::Token,
    message: "Warden has no DevOps token any more. Connect again with a new one.",
};
const STORE_REFUSED: ProblemView = ProblemView {
    kind: ProblemKind::Waiting,
    message: "Windows Credential Manager did not give Warden the token.",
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
        Refused::Failed(why) => why.clone(),
    }
}

/// Counts what a first reading asks, so the log says what the page costs.
struct Counted<'a>(&'a dyn DevOpsEndpoint, AtomicU32);

impl DevOpsEndpoint for Counted<'_> {
    fn send(&self, at: &Connection, request: &Request, token: &Secret) -> Result<String, Refused> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.send(at, request, token)
    }

    fn asked_to_wait(&self) -> u64 {
        self.0.asked_to_wait()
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

    /// Leaves DevOps alone for as long as it asked in an answer (`refused` when it gave none), whoever asks next.
    fn keep_waiting(&self, endpoint: &dyn DevOpsEndpoint, refused: Option<&Refused>) {
        let seconds = match refused {
            Some(Refused::Busy { seconds }) => *seconds,
            _ => 0,
        };
        let seconds = i64::try_from(seconds.max(endpoint.asked_to_wait())).unwrap_or(0);
        let mut s = self.lock();
        s.not_before = s.not_before.max(now_ms() + seconds * 1000);
    }

    fn view(&self) -> DevOpsView {
        let s = self.lock();
        let (read_at, reading) = s.reading.as_ref().map(|(at, r)| (*at, r)).unzip();
        DevOpsView {
            read_at,
            problem: s.problem.clone(),
            cut: reading.is_some_and(|r| r.cut),
            items: reading.map(|r| r.items.clone()).unwrap_or_default(),
        }
    }
}

const NOT_CONNECTED: &str = "Connect Warden to Azure DevOps in Settings first.";

impl App {
    /// The items as the page shows them, read first when the last reading is no longer fresh, or when the user asks
    /// for one (`now`). A reading that fails leaves the last items, and says why.
    pub fn devops(&self, now: bool) -> ApiResult<DevOpsView> {
        let desk = &self.devops;
        let (endpoint, tokens) = desk.source()?;
        let _turn = desk.turn();
        let Some(at) = self.devops_connection() else {
            return Err(ApiError(409, NOT_CONNECTED.into()));
        };
        let started = now_ms();
        let types = {
            let s = desk.lock();
            let fresh = |at: i64, for_ms: i64| (at..at + for_ms).contains(&started);
            let fresh_reading = s.tried_at.is_some_and(|at| fresh(at, FRESH_MS));
            if (fresh_reading && !now) || started < s.not_before {
                drop(s);
                return Ok(desk.view());
            }
            // The user's own ask also reads the project's states again.
            s.types
                .as_ref()
                .filter(|(at, _)| !now && fresh(*at, TYPES_FRESH_MS))
                .cloned()
        };
        let read = match tokens.get() {
            Ok(Some(token)) => {
                let read = read(endpoint, &at, &token, types);
                desk.keep_waiting(endpoint, read.as_ref().err());
                read.map_err(|refused| (problem(&refused), reason(&refused)))
            }
            Ok(None) => Err((NO_TOKEN, "there is no token".into())),
            Err(why) => Err((STORE_REFUSED, why)),
        };
        let changed = {
            let mut s = desk.lock();
            let before = s.problem.take();
            let after = now_ms();
            s.tried_at = Some(after);
            match read {
                Ok((types, reading)) => {
                    s.types = Some(types);
                    s.reading = Some((after, reading));
                }
                Err((problem, why)) => {
                    // Once for each problem, not at every try.
                    if before.as_ref() != Some(&problem) {
                        (self.log)(&format!("could not read Azure DevOps: {why}"));
                    }
                    s.problem = Some(problem);
                }
            }
            s.problem != before
        };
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
        let (started, counted) = (Instant::now(), Counted(endpoint, AtomicU32::new(0)));
        let first = read(&counted, &at, token, None);
        desk.keep_waiting(endpoint, first.as_ref().err());
        let (types, reading) = first.map_err(|refused| {
            (self.log)(&format!(
                "could not connect to Azure DevOps: {}",
                reason(&refused)
            ));
            ApiError(409, problem(&refused).message.into())
        })?;
        (self.log)(&format!(
            "connected to Azure DevOps: the first reading took {} requests and {} ms",
            counted.1.load(Ordering::Relaxed),
            started.elapsed().as_millis()
        ));
        if let Some(token) = &given {
            tokens.set(token).map_err(|why| self.store_refused(&why))?;
        }
        if let Err(e) = self.keep_devops(Some(at)) {
            self.put_back(tokens, kept.as_ref());
            return Err(e);
        }
        let now = now_ms();
        let mut s = desk.lock();
        *s = State {
            types: Some(types),
            reading: Some((now, reading)),
            tried_at: Some(now),
            not_before: s.not_before,
            problem: None,
        };
        drop(s);
        self.desk_changed();
        Ok(())
    }

    /// Forgets the connection, its items and its token.
    pub fn disconnect_devops(&self) -> ApiResult<()> {
        let desk = &self.devops;
        let (_, tokens) = desk.source()?;
        let _turn = desk.turn();
        let kept = tokens.get().map_err(|why| self.store_refused(&why))?;
        tokens.remove().map_err(|why| self.store_refused(&why))?;
        if let Err(e) = self.keep_devops(None) {
            self.put_back(tokens, kept.as_ref());
            return Err(e);
        }
        let mut s = desk.lock();
        *s = State {
            not_before: s.not_before,
            ..State::default()
        };
        drop(s);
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

    /// Opens one of the shown items in the user's browser, at an address Warden builds.
    pub fn open_work_item(&self, id: u32) -> ApiResult<()> {
        let shown = {
            let s = self.devops.lock();
            s.reading
                .as_ref()
                .is_some_and(|(_, r)| r.items.iter().any(|i| i.id == id))
        };
        let url = self
            .devops_connection()
            .filter(|_| shown)
            .map(|at| at.item_url(id))
            .ok_or_else(|| ApiError(404, "The DevOps page has no such item.".into()))?;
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
) -> Result<((i64, Types), Reading), Refused> {
    let types = match types {
        Some(types) => types,
        None => (now_ms(), devops::read_types(endpoint, at, token)?),
    };
    let reading = devops::read_items(endpoint, at, token, &types.1)?;
    Ok((types, reading))
}
