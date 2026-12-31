//! Azure DevOps, only ever read: the user's open work items, with a personal access token they make themself.
//!
//! Every request Warden can send is one variant of [`Request`], and none of them changes anything. The token is kept
//! in Windows Credential Manager ([`CredentialManager`]), read for the length of a reading and sent only to
//! [`DEVOPS_HOST`]. Titles, states and people are never written to disk.

use crate::claude::{describe_transport_error, tls_config};
use crate::policy::{ALLOWED_OUTBOUND_HOSTS, https_host};
use crate::secret::Secret;
use crate::time::parse_rfc3339_ms;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use zeroize::Zeroizing;

mod item;
pub use item::*;

pub const DEVOPS_HOST: &str = "dev.azure.com";

/// The most items one request may ask for by id (Azure DevOps' own limit).
const BATCH: usize = 200;
/// The longest answer read. The work item types come with their forms, so they are by far the largest.
const MAX_TYPES: u64 = 24 * 1024 * 1024;
const MAX_ANSWER: u64 = 8 * 1024 * 1024;
/// Titles, states and names longer than this are cut (Azure DevOps' own limit for a title is 255).
const MAX_TEXT: usize = 255;
/// How long one request may take, and the one search DevOps needs long for ([`Request::OldQuery`]).
const PATIENCE: Duration = Duration::from_secs(30);
const LONG_PATIENCE: Duration = Duration::from_secs(150);
/// DevOps finds the user's former items in seconds among those changed within so many days. Among all it takes a
/// minute in a large project, so the older ones have a search of their own.
const RECENT_DAYS: u32 = 180;
/// How long to leave DevOps alone when it asks for it without saying how long.
const WAIT_S: u64 = 60;
/// A wait this short is waited out in the middle of a reading; a longer one ends it.
const SHORT_WAIT_S: u64 = 5;

/// Which organisation's project the page shows. Only names: the token is never beside them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "Names")]
pub struct Connection {
    organization: String,
    project: String,
}

#[derive(Deserialize)]
struct Names {
    organization: String,
    project: String,
}

impl TryFrom<Names> for Connection {
    type Error = &'static str;
    fn try_from(n: Names) -> Result<Self, Self::Error> {
        Connection::new(&n.organization, &n.project)
    }
}

/// Whether `name` can be an organisation's: 1 to 50 letters, digits and hyphens, starting and ending with a letter or
/// digit.
fn valid_organization(name: &str) -> bool {
    (1..=50).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

/// Whether `name` can be a project's: 1 to 64 characters, none of those Azure DevOps refuses.
fn valid_project(name: &str) -> bool {
    (1..=64).contains(&name.chars().count())
        && !name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"'<>;#$&{},+=[]|".contains(c))
        && !name.starts_with(['_', '.'])
        && !name.ends_with('.')
}

impl Connection {
    /// The names as the user wrote them, checked, or what is wrong with them in plain words.
    pub fn new(organization: &str, project: &str) -> Result<Connection, &'static str> {
        let (organization, project) = (organization.trim(), project.trim());
        if !valid_organization(organization) {
            return Err(
                "Write the organisation's name as it is in its address, after dev.azure.com/.",
            );
        }
        if !valid_project(project) {
            return Err("Write the project's name as Azure DevOps shows it.");
        }
        Ok(Connection {
            organization: organization.to_owned(),
            project: project.to_owned(),
        })
    }

    pub fn organization(&self) -> &str {
        &self.organization
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// A pull request's own page.
    fn pull_request_url(&self, project: &str, repository: &str, id: u32) -> String {
        format!(
            "https://{DEVOPS_HOST}/{}/{}/_git/{}/pullrequest/{id}",
            self.organization,
            in_a_path(project),
            in_a_path(repository)
        )
    }

    /// A work item's own page.
    pub fn item_url(&self, id: u32) -> String {
        format!(
            "https://{DEVOPS_HOST}/{}/{}/_workitems/edit/{id}",
            self.organization,
            in_a_path(&self.project)
        )
    }
}

/// The page where the user makes a token for an organisation; `None` for a name no organisation can have.
pub fn tokens_url(organization: &str) -> Option<String> {
    let organization = organization.trim();
    valid_organization(organization)
        .then(|| format!("https://{DEVOPS_HOST}/{organization}/_usersSettings/tokens"))
}

/// Percent-encodes one segment of a path.
fn in_a_path(segment: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Everything Warden can ask Azure DevOps. Each only reads: those sent as a `POST` carry a question too long for an
/// address (`the_only_requests_read`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The project's work item types, each with its states and their categories.
    Types,
    /// The project's categories of types, which say which types are tasks.
    Categories,
    /// The ids a query finds.
    Query { wiql: String },
    /// As `Query`, for the search that takes DevOps long.
    OldQuery { wiql: String },
    /// Items' fields, by id.
    Items { ids: Vec<u32> },
    /// Items by id with all their fields and links.
    Linked { ids: Vec<u32> },
    /// What changed in an item, oldest first, after the first `skip` changes.
    Updates { id: u32, skip: usize },
    /// One pull request, in the project with this id.
    PullRequest { project: String, id: u32 },
    /// The project's open pull requests by one person, by their id.
    PullRequests { creator: String },
    /// Which items a pull request is linked to, in the project and the repository with these ids.
    ItemsOf {
        project: String,
        repository: String,
        id: u32,
    },
}

/// The fields a reading asks for.
const FIELDS: [&str; 8] = [
    "System.TeamProject",
    "System.WorkItemType",
    "System.State",
    "System.Title",
    "System.AssignedTo",
    "System.Parent",
    "System.ChangedDate",
    "Microsoft.VSTS.Common.StateChangeDate",
];

impl Request {
    /// One of each, for the tests that go through everything Warden can send.
    pub fn one_of_each() -> Vec<Request> {
        // A new variant fails to compile here until it is in the list below too.
        fn listed(r: &Request) {
            match r {
                Request::Types
                | Request::Categories
                | Request::Query { .. }
                | Request::OldQuery { .. }
                | Request::Items { .. }
                | Request::Linked { .. }
                | Request::Updates { .. }
                | Request::PullRequest { .. }
                | Request::PullRequests { .. }
                | Request::ItemsOf { .. } => {}
            }
        }
        let all = vec![
            Request::Types,
            Request::Categories,
            Request::Query {
                wiql: "SELECT [System.Id] FROM WorkItems".into(),
            },
            Request::OldQuery {
                wiql: "SELECT [System.Id] FROM WorkItems".into(),
            },
            Request::Items { ids: vec![1] },
            Request::Linked { ids: vec![1] },
            Request::Updates { id: 1, skip: 0 },
            Request::PullRequest {
                project: "00000000-0000-0000-0000-000000000001".into(),
                id: 1,
            },
            Request::PullRequests {
                creator: "00000000-0000-0000-0000-000000000002".into(),
            },
            Request::ItemsOf {
                project: "00000000-0000-0000-0000-000000000001".into(),
                repository: "00000000-0000-0000-0000-000000000003".into(),
                id: 1,
            },
        ];
        all.iter().for_each(listed);
        all
    }

    pub fn method(&self) -> &'static str {
        match self {
            Request::Types
            | Request::Categories
            | Request::Updates { .. }
            | Request::PullRequest { .. }
            | Request::PullRequests { .. }
            | Request::ItemsOf { .. } => "GET",
            Request::Query { .. }
            | Request::OldQuery { .. }
            | Request::Items { .. }
            | Request::Linked { .. } => "POST",
        }
    }

    /// What it asks for, for the log.
    pub fn name(&self) -> &'static str {
        match self {
            Request::Types => "the item types",
            Request::Categories => "the type categories",
            Request::Query { .. } => "the user's items",
            Request::OldQuery { .. } => "the older items",
            Request::Items { .. } => "the items' fields",
            Request::Linked { .. } => "an item and its links",
            Request::Updates { .. } => "an item's history",
            Request::PullRequest { .. } => "a pull request",
            Request::PullRequests { .. } => "the user's pull requests",
            Request::ItemsOf { .. } => "a pull request's items",
        }
    }

    fn patience(&self) -> Duration {
        match self {
            Request::OldQuery { .. } => LONG_PATIENCE,
            _ => PATIENCE,
        }
    }

    pub fn url(&self, at: &Connection) -> String {
        let organization = format!("https://{DEVOPS_HOST}/{}", at.organization);
        let project = format!("{organization}/{}", in_a_path(&at.project));
        match self {
            Request::Types => format!("{project}/_apis/wit/workitemtypes?api-version=7.1"),
            Request::Categories => {
                format!("{project}/_apis/wit/workitemtypecategories?api-version=7.1")
            }
            Request::Query { .. } | Request::OldQuery { .. } => {
                format!("{project}/_apis/wit/wiql?api-version=7.1")
            }
            // Of the organisation: an item's parent can be in another project.
            Request::Items { .. } | Request::Linked { .. } => {
                format!("{organization}/_apis/wit/workitemsbatch?api-version=7.1")
            }
            Request::Updates { id, .. } => {
                format!("{project}/_apis/wit/workItems/{id}/updates?api-version=7.1")
            }
            Request::PullRequest { project, id } => format!(
                "{organization}/{}/_apis/git/pullrequests/{id}?api-version=7.1",
                in_a_path(project)
            ),
            Request::PullRequests { .. } => {
                format!("{project}/_apis/git/pullrequests?api-version=7.1")
            }
            Request::ItemsOf {
                project,
                repository,
                id,
            } => format!(
                "{organization}/{}/_apis/git/repositories/{}/pullRequests/{id}/workitems?api-version=7.1",
                in_a_path(project),
                in_a_path(repository)
            ),
        }
    }

    /// What the address asks for beside its version, for the HTTP client to encode.
    fn query(&self) -> Vec<(&'static str, String)> {
        match self {
            Request::Updates { skip, .. } => {
                vec![("$top", UPDATES.to_string()), ("$skip", skip.to_string())]
            }
            Request::PullRequests { creator } => vec![
                ("searchCriteria.creatorId", creator.clone()),
                ("searchCriteria.status", "active".into()),
                ("$top", "100".into()),
            ],
            _ => Vec::new(),
        }
    }

    pub fn body(&self) -> Option<Vec<u8>> {
        let body = match self {
            Request::Types
            | Request::Categories
            | Request::Updates { .. }
            | Request::PullRequest { .. }
            | Request::PullRequests { .. }
            | Request::ItemsOf { .. } => return None,
            Request::Query { wiql } | Request::OldQuery { wiql } => {
                serde_json::json!({ "query": wiql })
            }
            Request::Items { ids } => serde_json::json!({
                "ids": ids,
                "fields": FIELDS,
                "errorPolicy": "omit",
            }),
            Request::Linked { ids } => serde_json::json!({
                "ids": ids,
                "$expand": "Relations",
                "errorPolicy": "omit",
            }),
        };
        Some(serde_json::to_vec(&body).expect("serialising strings and numbers"))
    }

    fn max_answer(&self) -> u64 {
        match self {
            Request::Types => MAX_TYPES,
            _ => MAX_ANSWER,
        }
    }
}

/// Why DevOps gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// It does not take the token: a wrong, expired or revoked one, or another organisation's.
    Token,
    /// The token may not read work items, or the organisation does not let it in from here.
    Forbidden,
    /// There is no such organisation or project, or this user does not see it.
    NotFound,
    /// It asks to be left alone for so many seconds.
    Busy { seconds: u64 },
    /// It did not answer in time.
    Slow,
    /// It could not be reached, or answered something unexpected: a short reason for the log.
    Failed(String),
}

/// Sends one request. A trait so tests and the demo can stand in for Azure DevOps.
pub trait DevOpsEndpoint: Send + Sync {
    /// The answer's body, or why there is none.
    fn send(&self, at: &Connection, request: &Request, token: &Secret) -> Result<String, Refused>;

    /// For how many seconds DevOps asked to be left alone in an answer it did give, as it does when it starts to slow a
    /// user down; 0 when it did not. [`AzureDevOps`] says it once: the next call says what came since.
    fn asked_to_wait(&self) -> u64 {
        0
    }
}

/// Azure DevOps itself, over HTTPS with Windows' own TLS.
pub struct AzureDevOps {
    agent: ureq::Agent,
    wait_s: AtomicU64,
}

impl AzureDevOps {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(tls_config())
            // A redirect is DevOps sending a person to its sign-in page: never followed.
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
            wait_s: AtomicU64::new(0),
        }
    }
}

impl Default for AzureDevOps {
    fn default() -> Self {
        Self::new()
    }
}

/// The `Authorization` header a personal access token goes in: Basic, with no user name.
fn authorization(token: &Secret) -> Zeroizing<String> {
    let pair = Zeroizing::new(format!(":{}", token.expose()));
    let mut out = Zeroizing::new(String::with_capacity(6 + pair.len().div_ceil(3) * 4));
    out.push_str("Basic ");
    base64_into(pair.as_bytes(), &mut out);
    out
}

/// Standard base64 with padding, written into a string that is wiped.
fn base64_into(bytes: &[u8], out: &mut String) {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(ALPHABET[(n >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
}

impl DevOpsEndpoint for AzureDevOps {
    fn send(&self, at: &Connection, request: &Request, token: &Secret) -> Result<String, Refused> {
        let url = request.url(at);
        if https_host(&url) != Some(DEVOPS_HOST) || !ALLOWED_OUTBOUND_HOSTS.contains(&DEVOPS_HOST) {
            return Err(Refused::Failed("not Azure DevOps' address".into()));
        }
        let auth = authorization(token);
        // Without the last header a refused token gets a sign-in page instead of a plain 401.
        let answer = match request.body() {
            None => self
                .agent
                .get(&url)
                .config()
                .timeout_global(Some(request.patience()))
                .build()
                .query_pairs(request.query())
                .header("Authorization", auth.as_str())
                .header("Accept", "application/json")
                .header("X-TFS-FedAuthRedirect", "Suppress")
                .call(),
            Some(body) => self
                .agent
                .post(&url)
                .config()
                .timeout_global(Some(request.patience()))
                .build()
                .header("Authorization", auth.as_str())
                .header("Accept", "application/json")
                .header("X-TFS-FedAuthRedirect", "Suppress")
                .header("Content-Type", "application/json")
                .send(body.as_slice()),
        };
        let mut answer = answer.map_err(|e| match e {
            ureq::Error::Timeout(_) => Refused::Slow,
            e => Refused::Failed(describe_transport_error(&e)),
        })?;
        let retry_after = answer
            .headers()
            .get("Retry-After")
            .and_then(|v| v.to_str().ok())
            .and_then(wait_of);
        if let Some(seconds) = retry_after {
            self.wait_s.fetch_max(seconds, Ordering::Relaxed);
        }
        read_answer(
            answer.status().as_u16(),
            retry_after,
            answer.body_mut().as_reader(),
            request.max_answer(),
        )
    }

    fn asked_to_wait(&self) -> u64 {
        self.wait_s.swap(0, Ordering::Relaxed)
    }
}

/// The seconds a `Retry-After` header asks for (DevOps sends a number, never a date).
fn wait_of(header: &str) -> Option<u64> {
    header.trim().parse().ok()
}

/// An answer's body, decided from its status before it is touched. A sign-in page counts as a refused token whatever
/// its status.
pub fn read_answer(
    status: u16,
    retry_after: Option<u64>,
    reader: impl Read,
    max: u64,
) -> Result<String, Refused> {
    match status {
        200 => {}
        203 | 300..=399 | 401 => return Err(Refused::Token),
        403 => return Err(Refused::Forbidden),
        404 => return Err(Refused::NotFound),
        429 | 503 => {
            return Err(Refused::Busy {
                seconds: retry_after.unwrap_or(WAIT_S).max(1),
            });
        }
        _ => return Err(Refused::Failed(format!("unexpected answer ({status})"))),
    }
    let mut bytes = Vec::new();
    reader.take(max + 1).read_to_end(&mut bytes).map_err(|e| {
        if too_slow(&e) {
            Refused::Slow
        } else {
            Refused::Failed("the answer could not be read".into())
        }
    })?;
    if bytes.len() as u64 > max {
        return Err(Refused::Failed("answer too large".into()));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| Refused::Failed("unexpected answer (not text)".into()))?;
    if text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        return Err(Refused::Token);
    }
    Ok(text)
}

/// Whether reading an answer ran out of time.
fn too_slow(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::TimedOut
        || e.get_ref()
            .and_then(|e| e.downcast_ref::<ureq::Error>())
            .is_some_and(|e| matches!(e, ureq::Error::Timeout(_)))
}

/// A state's category: Azure DevOps gives every state of every process one of these, whatever it is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Category {
    Proposed,
    InProgress,
    Resolved,
    Completed,
    Removed,
}

/// What the project's process says of its types: their states' categories, and which types are tasks.
#[derive(Debug, Default, Clone)]
pub struct Types {
    /// By type and state, both in lower case.
    states: HashMap<(String, String), Category>,
    tasks: HashSet<String>,
}

impl Types {
    /// `None` for a state this process does not have (another project's item, or one added since).
    fn category(&self, kind: &str, state: &str) -> Option<Category> {
        self.states
            .get(&(kind.to_lowercase(), state.to_lowercase()))
            .copied()
    }

    /// Whether an item in this state is done with.
    fn closed(&self, kind: &str, state: &str) -> bool {
        matches!(
            self.category(kind, state),
            Some(Category::Completed | Category::Removed)
        )
    }

    fn is_task(&self, kind: &str) -> bool {
        self.tasks.contains(&kind.to_lowercase())
    }

    /// The states that mean closed in every type that has them.
    fn closed_everywhere(&self) -> Vec<&str> {
        let mut closed: HashMap<&str, bool> = HashMap::new();
        for ((_, state), category) in &self.states {
            let done = matches!(category, Category::Completed | Category::Removed);
            closed
                .entry(state)
                .and_modify(|all| *all &= done)
                .or_insert(done);
        }
        let mut names: Vec<&str> = closed
            .into_iter()
            .filter_map(|(state, all)| all.then_some(state))
            .collect();
        names.sort_unstable();
        names
    }

    /// The states that mean closed in some types and open in others, by the types they are closed in.
    fn closed_in_some(&self) -> BTreeMap<&str, Vec<&str>> {
        let everywhere = self.closed_everywhere();
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for ((kind, state), category) in &self.states {
            if matches!(category, Category::Completed | Category::Removed)
                && !everywhere.contains(&state.as_str())
            {
                out.entry(kind).or_default().push(state);
            }
        }
        out.values_mut().for_each(|states| states.sort_unstable());
        out
    }
}

/// Sends one of a reading's requests, first keeping to a wait DevOps asked for in the answer before it.
fn ask(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    request: &Request,
    token: &Secret,
) -> Result<String, Refused> {
    loop {
        match endpoint.asked_to_wait() {
            0 => return endpoint.send(at, request, token),
            seconds @ 1..=SHORT_WAIT_S => std::thread::sleep(Duration::from_secs(seconds)),
            seconds => return Err(Refused::Busy { seconds }),
        }
    }
}

fn unexpected() -> Refused {
    Refused::Failed("an answer was not in the expected form".into())
}

#[derive(Deserialize)]
struct List<T> {
    value: Vec<T>,
}

/// Reads the project's types: two requests, needed once in a while only.
pub fn read_types(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
) -> Result<Types, Refused> {
    #[derive(Deserialize)]
    struct State {
        name: String,
        category: Option<String>,
    }
    #[derive(Deserialize)]
    struct Type {
        name: String,
        #[serde(default)]
        states: Vec<State>,
    }
    #[derive(Deserialize)]
    struct Named {
        name: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct TypeCategory {
        reference_name: String,
        #[serde(default)]
        work_item_types: Vec<Named>,
    }
    let types: List<Type> = serde_json::from_str(&ask(endpoint, at, &Request::Types, token)?)
        .map_err(|_| unexpected())?;
    let categories: List<TypeCategory> =
        serde_json::from_str(&ask(endpoint, at, &Request::Categories, token)?)
            .map_err(|_| unexpected())?;
    let mut out = Types::default();
    for t in types.value {
        for s in t.states {
            // A category this Warden does not know leaves the state open: nothing is hidden by mistake.
            let category = match s.category.as_deref() {
                Some("Proposed") => Category::Proposed,
                Some("Resolved") => Category::Resolved,
                Some("Completed") => Category::Completed,
                Some("Removed") => Category::Removed,
                _ => Category::InProgress,
            };
            out.states
                .insert((t.name.to_lowercase(), s.name.to_lowercase()), category);
        }
    }
    if out.states.is_empty() {
        return Err(unexpected());
    }
    out.tasks = categories
        .value
        .into_iter()
        .filter(|c| c.reference_name == "Microsoft.TaskCategory")
        .flat_map(|c| c.work_item_types)
        .map(|t| t.name.to_lowercase())
        .collect();
    Ok(out)
}

/// Where an item stands on its way to the users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    NotStarted,
    Plan,
    Build,
    Test,
    /// Tested, and waiting to be released.
    Release,
}

/// The stage a state means, from the words teams use for it and, where they say nothing, its category.
pub fn stage(state: &str, category: Option<Category>) -> Stage {
    let state = state.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| state.contains(w));
    if says(&[
        "release",
        "tested",
        "testing completed",
        "test completed",
        "deploy",
    ]) {
        Stage::Release
    } else if says(&["test", "verif"]) {
        Stage::Test
    } else if says(&["fix"]) {
        Stage::Build
    } else if says(&[
        "discovery",
        "analysis",
        "design",
        "planning",
        "refine",
        "ready for dev",
    ]) {
        Stage::Plan
    } else if category == Some(Category::Proposed) {
        Stage::NotStarted
    } else {
        Stage::Build
    }
}

/// An item's stage; a closed one is past its test, whatever its state is called.
fn stage_of(raw: &Raw, types: &Types) -> Stage {
    stage_in(&raw.type_name, &raw.state, types)
}

/// The same for any state of a type.
fn stage_in(type_name: &str, state: &str, types: &Types) -> Stage {
    match types.category(type_name, state) {
        Some(Category::Completed) => Stage::Release,
        category => stage(state, category),
    }
}

/// What kind of work an item is, for its icon and colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Bug,
    /// A defect in work that is not released yet, where a team has a type of its own for it.
    Glitch,
    Feature,
    Story,
    Task,
    /// What is released together: it holds the work, and is none itself.
    Release,
    Support,
    Other,
}

fn kind_of(name: &str, types: &Types) -> ItemKind {
    let lower = name.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if says(&["glitch"]) {
        ItemKind::Glitch
    } else if says(&["bug", "defect"]) || lower == "fix" {
        ItemKind::Bug
    } else if says(&["feature", "epic"]) {
        ItemKind::Feature
    } else if says(&["story", "backlog item", "requirement"]) {
        ItemKind::Story
    } else if types.is_task(name) || says(&["task"]) {
        ItemKind::Task
    } else if says(&["release"]) {
        ItemKind::Release
    } else if says(&["support"]) {
        ItemKind::Support
    } else {
        ItemKind::Other
    }
}

/// One row of the DevOps page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItem {
    pub id: u32,
    pub kind: ItemKind,
    /// The type's own name in DevOps ("Bug", "User Story").
    pub type_name: String,
    pub title: String,
    /// The state's own name in DevOps.
    pub state: String,
    pub stage: Stage,
    /// Who it is assigned to; `null` for no one.
    pub assignee: Option<String>,
    /// It is assigned to the user themself.
    pub mine: bool,
    /// Since when it has been in this state (ms); `null` when DevOps does not say.
    pub since: Option<i64>,
    /// When anything in it last changed (ms).
    pub changed_at: Option<i64>,
    /// What it is in, when the reading has it: among the items, the parents or the tasks.
    pub parent: Option<u32>,
    /// How many of the user's own tasks in it are still to do, a resolved one not among them; none is an item of its own.
    pub tasks: usize,
    /// How many of the user's pull requests still wait on this closed item, which is here only for them; 0 for an open
    /// one.
    pub pulls_waiting: usize,
}

impl WorkItem {
    fn new(raw: &Raw, types: &Types, mine: bool, parent: Option<u32>) -> WorkItem {
        WorkItem {
            id: raw.id,
            kind: kind_of(&raw.type_name, types),
            type_name: raw.type_name.clone(),
            title: raw.title.clone(),
            state: raw.state.clone(),
            stage: stage_of(raw, types),
            assignee: raw.assignee.clone(),
            mine,
            since: raw.since,
            changed_at: raw.changed_at,
            parent,
            tasks: 0,
            pulls_waiting: 0,
        }
    }
}

/// What earlier readings learned, so that not every one has to ask for it again.
#[derive(Debug, Clone, Default)]
pub struct Learned {
    /// The user's id in DevOps, as an item assigned to them gives it.
    pub me: Option<String>,
    /// The project's own name for itself, which an item gives: a closed one is only of interest from this project, also
    /// once nothing is open.
    project: Option<String>,
    /// The items each of their open pull requests is linked to, the one asked for longest ago first.
    links: VecDeque<(u32, Vec<u32>)>,
    /// What the numbers in the chats' names turned out to be that no reading explains: the item a task is in, or
    /// nothing of interest.
    chats: HashMap<u32, Option<u32>>,
    /// The next reading asks for those numbers again: a task may have moved since.
    chats_again: bool,
}

impl Learned {
    /// Asks for the chats' numbers again with the next reading. Until DevOps answers, what they were stays.
    pub fn ask_chats_again(&mut self) {
        self.chats_again = true;
    }
}

/// The user's items, and what could not be read beside them.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub items: Vec<WorkItem>,
    /// What those are in, and that in turn, as far as it is not among them: a release, somebody else's feature.
    pub parents: Vec<WorkItem>,
    /// The user's own tasks still to do in the items, those the items count, in the order they were made.
    pub tasks: Vec<WorkItem>,
    /// The token may not read pull requests, so a closed item one of them waits on is missing.
    pub pulls_refused: bool,
    /// The tasks met on the way, and the item each shows as.
    shows_as: HashMap<u32, u32>,
}

impl Reading {
    /// The items by every number that stands for one: its own, and those of its tasks as far as they are known.
    pub fn numbers(&self, learned: &Learned) -> HashMap<u32, u32> {
        let mut all: HashMap<u32, u32> = self.items.iter().map(|i| (i.id, i.id)).collect();
        let of_tasks = |n: &u32| self.shows_as.get(n).copied();
        for (task, item) in &self.shows_as {
            if all.get(item) == Some(item) {
                all.entry(*task).or_insert(*item);
            }
        }
        for (number, parent) in &learned.chats {
            let Some(parent) = parent else { continue };
            let item = of_tasks(parent).unwrap_or(*parent);
            if all.get(&item) == Some(&item) {
                all.entry(*number).or_insert(item);
            }
        }
        all
    }
}

/// Asks what the numbers in the chats' names are that the reading does not explain: often a task that is closed or
/// somebody else's, and the chat is then for the item it is in. Each is asked for once, in one request, and again
/// after [`Learned::ask_chats_again`].
pub fn find_chats(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    types: &Types,
    reading: &Reading,
    numbers: &[u32],
    learned: &mut Learned,
) -> Result<(), Refused> {
    learned.chats.retain(|n, _| numbers.contains(n));
    let nothing = Learned::default();
    let told = if learned.chats_again {
        &nothing
    } else {
        &*learned
    };
    let known = reading.numbers(told);
    let unknown: Vec<u32> = numbers
        .iter()
        .copied()
        .filter(|n| !known.contains_key(n) && !told.chats.contains_key(n))
        .take(BATCH)
        .collect();
    let found = if unknown.is_empty() {
        Vec::new()
    } else {
        fetch(endpoint, at, token, &unknown)?
    };
    learned.chats_again = false;
    learned.chats.extend(unknown.into_iter().map(|n| (n, None)));
    for raw in found {
        if types.is_task(&raw.type_name) && Some(&raw.project) == learned.project.as_ref() {
            learned.chats.insert(raw.id, raw.parent);
        }
    }
    Ok(())
}

/// One item as DevOps gives it.
struct Raw {
    id: u32,
    type_name: String,
    title: String,
    state: String,
    assignee: Option<String>,
    assignee_id: Option<String>,
    parent: Option<u32>,
    project: String,
    since: Option<i64>,
    changed_at: Option<i64>,
}

#[derive(Deserialize)]
struct Person {
    #[serde(rename = "displayName", default)]
    name: String,
    id: Option<String>,
}

#[derive(Deserialize)]
struct Fields {
    #[serde(rename = "System.WorkItemType")]
    type_name: String,
    #[serde(rename = "System.State")]
    state: String,
    #[serde(rename = "System.Title", default)]
    title: String,
    #[serde(rename = "System.AssignedTo")]
    assignee: Option<Person>,
    #[serde(rename = "System.TeamProject", default)]
    project: String,
    #[serde(rename = "System.Parent")]
    parent: Option<u32>,
    #[serde(rename = "System.CreatedDate")]
    created: Option<String>,
    #[serde(rename = "System.ChangedDate")]
    changed: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Common.StateChangeDate")]
    since: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Common.Activity")]
    activity: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Common.ActivatedDate")]
    begun: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Common.ResolvedDate")]
    resolved: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Common.ClosedDate")]
    closed: Option<String>,
    #[serde(rename = "Microsoft.VSTS.Scheduling.OriginalEstimate")]
    estimate: Option<f64>,
}

impl Raw {
    fn new(id: u32, fields: Fields) -> Raw {
        let when = |s: Option<String>| s.as_deref().and_then(parse_rfc3339_ms);
        let (name, assignee_id) = fields.assignee.map(|p| (short(&p.name), p.id)).unzip();
        Raw {
            id,
            type_name: short(&fields.type_name),
            title: short(&fields.title),
            state: short(&fields.state),
            assignee: name.filter(|n| !n.is_empty()),
            assignee_id: assignee_id.flatten(),
            parent: fields.parent,
            project: fields.project,
            since: when(fields.since),
            changed_at: when(fields.changed),
        }
    }
}

/// The query for the user's items: `who` is whom they belong to. Open ones of this project only, so no
/// closed one is asked for by id, changed last first.
fn query(who: &str, types: &Types) -> String {
    let quoted = |name: &str| format!("'{}'", name.replace('\'', "''"));
    let listed = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| quoted(n)).collect();
        names.join(", ")
    };
    let everywhere = types.closed_everywhere();
    let mut open = String::new();
    if !everywhere.is_empty() {
        let _ = write!(open, " AND [System.State] NOT IN ({})", listed(&everywhere));
    }
    // "Done" can be the end of a task but not of a bug.
    for (kind, states) in types.closed_in_some() {
        let _ = write!(
            open,
            " AND ([System.WorkItemType] <> {} OR [System.State] NOT IN ({}))",
            quoted(kind),
            listed(&states)
        );
    }
    format!(
        "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @project AND {who}{open} ORDER BY [System.ChangedDate] DESC"
    )
}

const MINE_NOW: &str = "[System.AssignedTo] = @me";

/// Items that are or ever were assigned to the user: one handed to a tester stays theirs to follow. Those changed
/// lately, or (`old`) the others; a day belongs to both, so an item is never between them.
fn ever_mine(old: bool) -> String {
    let changed = if old {
        format!("< @today - {}", RECENT_DAYS - 1)
    } else {
        format!(">= @today - {RECENT_DAYS}")
    };
    format!("[System.ChangedDate] {changed} AND EVER [System.AssignedTo] = @me")
}

/// The ids a query finds.
fn ids(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    request: &Request,
) -> Result<Vec<u32>, Refused> {
    #[derive(Deserialize)]
    struct Id {
        id: u32,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        work_items: Vec<Id>,
    }
    let found: Found =
        serde_json::from_str(&ask(endpoint, at, request, token)?).map_err(|_| unexpected())?;
    Ok(found.work_items.into_iter().map(|w| w.id).collect())
}

/// Looks for the open items that once were the user's and that nobody has changed for [`RECENT_DAYS`]: one request,
/// which can take DevOps a minute. It is needed once in a while only: an item that changes is found among the recent
/// ones, and one assigned to the user now is always found.
pub fn read_older(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    types: &Types,
) -> Result<Vec<u32>, Refused> {
    let wiql = query(&ever_mine(true), types);
    ids(endpoint, at, token, &Request::OldQuery { wiql })
}

/// Pull requests whose links are asked for in one reading: the new ones, and again those asked for longest ago.
const NEW_LINKS: usize = 25;
const LINKS_AGAIN: usize = 3;
/// How far up from an item what it is in is looked for: a release, a feature, a story and a task are four.
const MAX_LEVELS: usize = 8;

/// The user's open pull requests by the item they are linked to. DevOps gives the links of one at a time, so `links`
/// keeps them between readings.
fn pulls_by_item(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    me: &str,
    links: &mut VecDeque<(u32, Vec<u32>)>,
) -> Result<HashMap<u32, HashSet<u32>>, Refused> {
    #[derive(Deserialize)]
    struct Id {
        id: String,
    }
    #[derive(Deserialize)]
    struct Repository {
        id: String,
        project: Id,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Pull {
        pull_request_id: u32,
        repository: Repository,
    }
    #[derive(Deserialize)]
    struct Item {
        // A number as text.
        id: String,
    }
    let request = Request::PullRequests { creator: me.into() };
    let pulls: List<Pull> =
        serde_json::from_str(&ask(endpoint, at, &request, token)?).map_err(|_| unexpected())?;
    let pulls: HashMap<u32, Repository> = pulls
        .value
        .into_iter()
        .filter(|p| is_guid(&p.repository.id) && is_guid(&p.repository.project.id))
        .map(|p| (p.pull_request_id, p.repository))
        .collect();
    links.retain(|(id, _)| pulls.contains_key(id));
    let again: Vec<u32> = links.iter().take(LINKS_AGAIN).map(|(id, _)| *id).collect();
    let mut new: Vec<u32> = pulls
        .keys()
        .filter(|id| !links.iter().any(|(known, _)| known == *id))
        .copied()
        .collect();
    new.sort_unstable_by_key(|id| std::cmp::Reverse(*id));
    new.truncate(NEW_LINKS);
    for id in new.into_iter().chain(again) {
        let repository = &pulls[&id];
        let request = Request::ItemsOf {
            project: repository.project.id.clone(),
            repository: repository.id.clone(),
            id,
        };
        let items: List<Item> = match ask(endpoint, at, &request, token) {
            Ok(body) => serde_json::from_str(&body).map_err(|_| unexpected())?,
            // Gone since the list of them was read.
            Err(Refused::NotFound) => List { value: Vec::new() },
            Err(refused) => return Err(refused),
        };
        let items = items.value.iter().filter_map(|i| i.id.parse().ok());
        links.retain(|(known, _)| *known != id);
        links.push_back((id, items.collect()));
    }
    let mut out: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (pull, items) in links {
        for item in items {
            out.entry(*item).or_default().insert(*pull);
        }
    }
    Ok(out)
}

/// The item a task shows as: the one it belongs to, all the way up from a task inside a task, as far as `raws` has them.
/// A release holds the work rather than being it, so a task directly in one is an item of its own.
fn row_of(raws: &HashMap<u32, Raw>, types: &Types, id: u32) -> u32 {
    let mut at = id;
    for _ in 0..MAX_LEVELS {
        let up = raws
            .get(&at)
            .filter(|raw| types.is_task(&raw.type_name))
            .and_then(|raw| raws.get(&raw.parent?))
            .filter(|raw| kind_of(&raw.type_name, types) != ItemKind::Release);
        match up {
            Some(parent) if parent.id != id => at = parent.id,
            _ => break,
        }
    }
    at
}

/// Reads the user's open items, all of them, changed last first: two queries, the items' fields, the user's open pull
/// requests and what those not in `learned` are linked to, then the fields of the parents of the user's tasks and of the
/// closed items a pull request still waits on, which come last, and of what all of them are in, one request for each
/// level. `older` is what [`read_older`] found; the ones closed
/// since are left out.
pub fn read_items(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    types: &Types,
    older: &[u32],
    learned: &mut Learned,
) -> Result<Reading, Refused> {
    let find = |who: &str| {
        let wiql = query(who, types);
        ids(endpoint, at, token, &Request::Query { wiql })
    };
    let mut ever = find(&ever_mine(false))?;
    let now = find(MINE_NOW)?;
    ever.extend(now.iter().chain(older));
    let mut seen: HashSet<u32> = HashSet::new();
    ever.retain(|id| seen.insert(*id));
    let mine: HashSet<u32> = now.into_iter().collect();
    let open = |raw: &Raw| !types.closed(&raw.type_name, &raw.state);
    let mut all: HashMap<u32, Raw> = HashMap::new();
    // What is no item of the user's, but can still be what one is in: it is not asked for again.
    let mut aside: Vec<Raw> = Vec::new();
    for raw in fetch(endpoint, at, token, &ever)? {
        if open(&raw) {
            all.insert(raw.id, raw);
        } else {
            aside.push(raw);
        }
    }
    let mut own: Vec<u32> = ever.into_iter().filter(|id| all.contains_key(id)).collect();
    own.sort_by_key(|id| std::cmp::Reverse(all.get(id).and_then(|raw| raw.changed_at)));
    let project = own
        .iter()
        .find_map(|id| all.get(id))
        .map(|raw| raw.project.clone())
        .or(learned.project.take());
    learned.project.clone_from(&project);
    let found = mine
        .iter()
        .find_map(|id| all.get(id)?.assignee_id.clone())
        .filter(|id| is_guid(id));
    learned.me = found.or(learned.me.take());
    let me = learned.me.clone();
    let mut pulls_refused = false;
    let mut waiting = match &me {
        None => HashMap::new(),
        Some(me) => match pulls_by_item(endpoint, at, token, me, &mut learned.links) {
            Ok(found) => found,
            // The items could be read, so it is what the token may do: they are worth showing without this.
            Err(Refused::Token | Refused::Forbidden) => {
                pulls_refused = true;
                HashMap::new()
            }
            // A project without repositories.
            Err(Refused::NotFound) => HashMap::new(),
            Err(refused) => return Err(refused),
        },
    };
    waiting.retain(|id, _| !all.contains_key(id));
    let mut wanted: Vec<u32> = own
        .iter()
        .filter_map(|id| all.get(id))
        .filter(|raw| types.is_task(&raw.type_name))
        .filter_map(|raw| raw.parent)
        .filter(|p| !all.contains_key(p))
        .chain(waiting.keys().copied())
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let done = |raw: &Raw| types.category(&raw.type_name, &raw.state) == Some(Category::Completed);
    let mut closed: HashMap<u32, Raw> = HashMap::new();
    for raw in fetch(endpoint, at, token, &wanted)? {
        // Another project's states can mean something else: only a parent known to be open takes the task's row, so a
        // task is never hidden under one that is closed.
        let known = Some(&raw.project) == project.as_ref()
            && types.category(&raw.type_name, &raw.state).is_some();
        if known && open(&raw) {
            all.insert(raw.id, raw);
        } else if known && done(&raw) {
            closed.insert(raw.id, raw);
        } else {
            aside.push(raw);
        }
    }
    // A closed task's pull request waits on the item it belongs to.
    let task_of = |raw: &Raw| raw.parent.filter(|_| types.is_task(&raw.type_name));
    let mut above: Vec<u32> = closed
        .values()
        .filter(|raw| waiting.contains_key(&raw.id))
        .filter_map(task_of)
        .filter(|p| !all.contains_key(p) && !closed.contains_key(p))
        .collect();
    above.sort_unstable();
    above.dedup();
    if !above.is_empty() {
        for raw in fetch(endpoint, at, token, &above)? {
            if Some(&raw.project) == project.as_ref() && done(&raw) {
                closed.insert(raw.id, raw);
            } else {
                aside.push(raw);
            }
        }
    }
    seen.extend(wanted.iter().chain(&above));
    let mut order: Vec<u32> = Vec::new();
    let mut listed: HashSet<u32> = HashSet::new();
    let mut to_do: Vec<u32> = Vec::new();
    let mut shows_as: HashMap<u32, u32> = HashMap::new();
    for id in own {
        let row = row_of(&all, types, id);
        if row != id {
            shows_as.insert(id, row);
        }
        if listed.insert(row) {
            order.push(row);
        }
        // One that is resolved waits for nobody, and its step shows as done.
        let resolved = all.get(&id).is_some_and(|raw| {
            types.category(&raw.type_name, &raw.state) == Some(Category::Resolved)
        });
        if row != id && !resolved {
            to_do.push(id);
        }
    }
    let mut waits: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (id, pulls) in waiting {
        let up = closed.get(&id).and_then(task_of);
        let row = up
            .filter(|p| {
                let known = all.get(p).filter(|_| listed.contains(p));
                known
                    .or(closed.get(p))
                    .is_some_and(|raw| kind_of(&raw.type_name, types) != ItemKind::Release)
            })
            .unwrap_or(id);
        if row != id {
            shows_as.insert(id, row);
        }
        waits.entry(row).or_default().extend(pulls);
    }
    let mut waited_on: Vec<&Raw> = closed
        .values()
        .filter(|raw| waits.contains_key(&raw.id))
        .collect();
    waited_on.sort_by_key(|raw| std::cmp::Reverse((raw.changed_at, raw.id)));
    let open_ones = order.len();
    order.extend(waited_on.into_iter().map(|raw| raw.id));
    let holds = |raw: &Raw| {
        Some(&raw.project) == project.as_ref()
            && types.category(&raw.type_name, &raw.state) != Some(Category::Removed)
    };
    let mut raws = all;
    raws.extend(closed);
    raws.extend(aside.into_iter().filter(holds).map(|raw| (raw.id, raw)));

    // What they are in, one level at a time, each asked for once. It can be one of the tasks.
    let mut shown: HashSet<u32> = order.iter().chain(&to_do).copied().collect();
    let mut above: Vec<u32> = Vec::new();
    let mut level = order.clone();
    for _ in 0..MAX_LEVELS {
        let mut next: Vec<u32> = level
            .iter()
            .filter_map(|id| raws.get(id)?.parent)
            .filter(|p| !shown.contains(p))
            .collect();
        next.sort_unstable();
        next.dedup();
        let missing: Vec<u32> = next
            .iter()
            .copied()
            .filter(|p| !raws.contains_key(p) && seen.insert(*p))
            .collect();
        if !missing.is_empty() {
            let found = fetch(endpoint, at, token, &missing)?;
            raws.extend(found.into_iter().filter(holds).map(|raw| (raw.id, raw)));
        }
        next.retain(|p| raws.contains_key(p));
        if next.is_empty() {
            break;
        }
        shown.extend(&next);
        above.extend(&next);
        level = next;
    }

    let view = |raw: &Raw, parent: Option<u32>| {
        let is_mine = mine.contains(&raw.id) || (me.is_some() && raw.assignee_id == me);
        WorkItem::new(raw, types, is_mine, parent)
    };
    let in_the_tree = |id: &u32| {
        let raw = raws.get(id)?;
        Some(view(raw, raw.parent.filter(|p| shown.contains(p))))
    };
    let mut items: Vec<WorkItem> = order.iter().filter_map(in_the_tree).collect();
    for (n, item) in items.iter_mut().enumerate() {
        item.tasks = to_do
            .iter()
            .filter(|t| shows_as.get(t) == Some(&item.id))
            .count();
        if n >= open_ones {
            item.pulls_waiting = waits.get(&item.id).map_or(0, HashSet::len);
        }
    }
    to_do.sort_unstable();
    let tasks = to_do
        .iter()
        .filter_map(|id| raws.get(id))
        .map(|raw| {
            // The nearest of what the page has: a task in between that is done, or somebody else's, is there only when
            // an item is in it too.
            let row = shows_as.get(&raw.id).copied();
            let mut up = raw.parent;
            for _ in 0..MAX_LEVELS {
                match up {
                    Some(p) if up != row && !shown.contains(&p) => {
                        up = raws.get(&p).and_then(|raw| raw.parent);
                    }
                    _ => break,
                }
            }
            view(raw, up.filter(|p| shown.contains(p)).or(row))
        })
        .collect();
    Ok(Reading {
        items,
        parents: above.iter().filter_map(in_the_tree).collect(),
        tasks,
        pulls_refused,
        shows_as,
    })
}

/// The items with these ids, in no order; one that is gone, or that the user may not see, is left out.
fn fetch(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    ids: &[u32],
) -> Result<Vec<Raw>, Refused> {
    #[derive(Deserialize)]
    struct Item {
        id: u32,
        fields: Fields,
    }
    let mut out = Vec::with_capacity(ids.len());
    for ids in ids.chunks(BATCH) {
        let request = Request::Items { ids: ids.to_vec() };
        let list: List<Option<Item>> =
            serde_json::from_str(&ask(endpoint, at, &request, token)?).map_err(|_| unexpected())?;
        out.extend(
            list.value
                .into_iter()
                .flatten()
                .map(|item| Raw::new(item.id, item.fields)),
        );
    }
    Ok(out)
}

/// Text from DevOps as one line of at most [`MAX_TEXT`] characters.
fn short(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

/// Whether `token` can be a personal access token: letters, digits and a few signs, as long as Azure DevOps makes
/// them (52 or 84 characters). Checked before it is stored or sent.
pub fn looks_like_a_token(token: &str) -> bool {
    (20..=200).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
}

/// Keeps the one token. A trait so tests and the demo never touch Windows Credential Manager.
pub trait TokenStore: Send + Sync {
    /// The token, `None` when none is kept, or a short, token-free reason.
    fn get(&self) -> Result<Option<Secret>, String>;
    fn set(&self, token: &Secret) -> Result<(), String>;
    /// Forgets it; fine when none is kept.
    fn remove(&self) -> Result<(), String>;
}

/// Windows Credential Manager, as the user's own entry "Warden: Azure DevOps token".
#[cfg(windows)]
pub struct CredentialManager {
    target: String,
}

#[cfg(windows)]
impl CredentialManager {
    const TARGET: &str = "Warden: Azure DevOps token";

    /// The entry of the Warden on this data folder: a run on another one (`--data-dir`) has its own, named after it.
    /// However the folder is written, it is the same entry.
    pub fn new(data_dir: &Path) -> Self {
        let folder = one_name(data_dir);
        let usual = crate::store::default_data_dir().map(|d| one_name(&d));
        Self {
            target: if usual.as_ref() == Some(&folder) {
                Self::TARGET.to_owned()
            } else {
                format!("{} ({folder})", Self::TARGET)
            },
        }
    }

    fn entry(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new_with_target(&self.target, "Warden", "Azure DevOps")
            .map_err(|e| failure(&e))
    }
}

/// One name for a folder, whether it is written in full or from the working folder, in any case, in short names or
/// through a link, and whether it is there yet: the part that is there as Windows resolves it, then the rest.
#[cfg(windows)]
fn one_name(folder: &Path) -> String {
    let full = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    let real = full.ancestors().find_map(|up| {
        let real = crate::detect::without_verbatim_prefix(std::fs::canonicalize(up).ok()?);
        let rest = full.strip_prefix(up).ok()?;
        // Joining nothing would add a separator.
        Some(if rest.as_os_str().is_empty() {
            real
        } else {
            real.join(rest)
        })
    });
    real.unwrap_or(full).display().to_string().to_lowercase()
}

/// Never the library's own text: one of its errors carries what was stored.
#[cfg(windows)]
fn failure(e: &keyring::Error) -> String {
    match e {
        keyring::Error::NoStorageAccess(_) => "Windows Credential Manager is locked",
        keyring::Error::NoEntry => "there is no such entry",
        _ => "Windows Credential Manager refused",
    }
    .to_owned()
}

#[cfg(windows)]
impl TokenStore for CredentialManager {
    fn get(&self) -> Result<Option<Secret>, String> {
        match self.entry()?.get_password() {
            Ok(token) => Ok(Some(Secret::from(token)).filter(|t| !t.is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(failure(&e)),
        }
    }

    fn set(&self, token: &Secret) -> Result<(), String> {
        self.entry()?
            .set_password(token.expose())
            .map_err(|e| failure(&e))
    }

    fn remove(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(failure(&e)),
        }
    }
}

/// A store that forgets everything when Warden closes: the tests' and the demo's.
#[doc(hidden)]
#[derive(Default)]
pub struct InMemory(std::sync::Mutex<Option<Zeroizing<String>>>);

impl TokenStore for InMemory {
    fn get(&self) -> Result<Option<Secret>, String> {
        let kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Ok(kept.as_ref().map(|t| Secret::from(t.to_string())))
    }

    fn set(&self, token: &Secret) -> Result<(), String> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Zeroizing::new(token.expose().to_owned()));
        Ok(())
    }

    fn remove(&self) -> Result<(), String> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn at() -> Connection {
        Connection::new("example", "Example Project").expect("names")
    }

    #[test]
    fn only_plain_names_make_a_connection() {
        assert_eq!(
            Connection::new(" example ", " Example ")
                .expect("trimmed")
                .organization(),
            "example"
        );
        for (organization, project) in [
            ("", "Example"),
            ("example", ""),
            ("example/other", "Example"),
            ("https://dev.azure.com/example", "Example"),
            ("example.com", "Example"),
            ("-example", "Example"),
            ("example", "a/b"),
            ("example", "a?b"),
            ("example", ".."),
            ("example", "_apis"),
            ("example", &"x".repeat(65)),
            (&"x".repeat(51), "Example"),
        ] {
            assert!(
                Connection::new(organization, project).is_err(),
                "{organization} {project}"
            );
        }
        // Saved settings go through the same check.
        assert!(
            serde_json::from_str::<Connection>(r#"{"organization":"a/b","project":"Example"}"#)
                .is_err()
        );
        let saved = serde_json::to_string(&at()).expect("json");
        assert_eq!(
            saved,
            r#"{"organization":"example","project":"Example Project"}"#
        );
        assert_eq!(serde_json::from_str::<Connection>(&saved).ok(), Some(at()));
    }

    #[test]
    fn a_project_name_is_encoded_in_every_address() {
        for request in Request::one_of_each() {
            let url = request.url(&at());
            assert_eq!(https_host(&url), Some(DEVOPS_HOST), "{url}");
            assert!(!url.contains(' '), "{url}");
        }
        assert_eq!(
            at().item_url(123),
            "https://dev.azure.com/example/Example%20Project/_workitems/edit/123"
        );
        assert_eq!(https_host(&at().item_url(123)), Some(DEVOPS_HOST));
        assert_eq!(
            tokens_url("example").as_deref(),
            Some("https://dev.azure.com/example/_usersSettings/tokens")
        );
        assert_eq!(tokens_url("a b"), None);
        assert_eq!(in_a_path("Škoda 1"), "%C5%A0koda%201");
    }

    #[test]
    fn the_only_requests_read() {
        for request in Request::one_of_each() {
            warden_rules::hosts::assert_only_reads_devops(
                request.method(),
                &request.url(&at()),
                request.body().is_some(),
            );
        }
    }

    #[test]
    fn the_token_goes_in_a_basic_header_without_a_user() {
        for (token, header) in [
            ("a", "Basic OmE="),
            ("ab", "Basic OmFi"),
            ("abc", "Basic OmFiYw=="),
            ("Zz09-_~+/", "Basic Olp6MDktX34rLw=="),
        ] {
            assert_eq!(
                authorization(&Secret::from(token.to_owned())).as_str(),
                header
            );
        }
    }

    #[test]
    fn an_answer_says_what_went_wrong() {
        let read = |status, retry: Option<&str>, body: &str| {
            read_answer(status, retry.and_then(wait_of), body.as_bytes(), 1000)
        };
        assert_eq!(read(200, None, "{}"), Ok("{}".into()));
        for status in [203, 302, 401] {
            assert_eq!(read(status, None, "{}"), Err(Refused::Token), "{status}");
        }
        assert_eq!(
            read(200, None, "\u{feff} <!DOCTYPE html><title>Sign in"),
            Err(Refused::Token)
        );
        assert_eq!(read(403, None, ""), Err(Refused::Forbidden));
        assert_eq!(read(404, None, "<html>"), Err(Refused::NotFound));
        assert_eq!(
            read(429, Some("30"), ""),
            Err(Refused::Busy { seconds: 30 })
        );
        assert_eq!(read(503, None, ""), Err(Refused::Busy { seconds: WAIT_S }));
        assert_eq!(
            read(429, Some(" 7200 "), ""),
            Err(Refused::Busy { seconds: 7200 }),
            "as long as it says"
        );
        assert_eq!(read(503, Some("0"), ""), Err(Refused::Busy { seconds: 1 }));
        assert_eq!(
            read(429, Some("999999"), ""),
            Err(Refused::Busy { seconds: 999_999 })
        );
        assert!(
            matches!(read(500, None, "secret"), Err(Refused::Failed(why)) if !why.contains("secret"))
        );
        assert!(matches!(
            read(200, None, &"x".repeat(1001)),
            Err(Refused::Failed(_))
        ));
    }

    #[test]
    fn kinds_follow_the_type_s_name() {
        let types = Types {
            tasks: HashSet::from(["chore".to_owned()]),
            ..Types::default()
        };
        for (name, expected) in [
            ("Bug", ItemKind::Bug),
            ("Fix", ItemKind::Bug),
            ("Glitch", ItemKind::Glitch),
            ("Epic", ItemKind::Feature),
            ("Product Backlog Item", ItemKind::Story),
            ("Chore", ItemKind::Task),
            ("Release", ItemKind::Release),
            ("Support", ItemKind::Support),
            ("Decision", ItemKind::Other),
        ] {
            assert_eq!(kind_of(name, &types), expected, "{name}");
        }
    }

    #[test]
    fn stages_follow_the_state_s_words_then_its_category() {
        use Category::*;
        for (state, category, expected) in [
            ("New", Proposed, Stage::NotStarted),
            ("Postponed", Proposed, Stage::NotStarted),
            ("To Do", Proposed, Stage::NotStarted),
            ("Ready for Development", Proposed, Stage::Plan),
            ("In Discovery", InProgress, Stage::Plan),
            ("Analysis Completed", InProgress, Stage::Plan),
            ("Active", InProgress, Stage::Build),
            ("Doing", InProgress, Stage::Build),
            ("Development Completed", Resolved, Stage::Build),
            ("Implemented", Resolved, Stage::Build),
            ("Waiting for fix", Proposed, Stage::Build),
            ("Not Fixed", Resolved, Stage::Build),
            ("Ready for test", Proposed, Stage::Test),
            ("Testing in progress", InProgress, Stage::Test),
            ("Tested", Resolved, Stage::Release),
            ("Testing Completed", Resolved, Stage::Release),
            ("Ready for Release", Resolved, Stage::Release),
        ] {
            assert_eq!(stage(state, Some(category)), expected, "{state}");
        }
        assert_eq!(stage("Something else", None), Stage::Build);
    }

    /// Stands in for DevOps: made-up items, answered as DevOps does, and every request kept.
    struct Fake {
        items: Vec<serde_json::Value>,
        ever: Vec<u32>,
        mine: Vec<u32>,
        sent: Mutex<Vec<Request>>,
        /// The wait asked for in the first answer.
        wait_s: AtomicU64,
    }

    fn item(
        id: u32,
        kind: &str,
        state: &str,
        who: Option<&str>,
        parent: Option<u32>,
    ) -> serde_json::Value {
        let mut fields = serde_json::json!({
            "System.TeamProject": "Example Project",
            "System.WorkItemType": kind,
            "System.State": state,
            "System.Title": format!("  Item\n {id} "),
            "System.ChangedDate": "2026-12-28T10:00:00Z",
            "Microsoft.VSTS.Common.StateChangeDate": "2026-12-20T10:00:00.5Z",
        });
        if let Some(who) = who {
            fields["System.AssignedTo"] =
                serde_json::json!({ "displayName": who, "uniqueName": "ann@example.com" });
        }
        if let Some(parent) = parent {
            fields["System.Parent"] = parent.into();
        }
        serde_json::json!({ "id": id, "rev": 1, "fields": fields })
    }

    impl DevOpsEndpoint for Fake {
        fn send(&self, _: &Connection, request: &Request, _: &Secret) -> Result<String, Refused> {
            self.sent.lock().expect("sent").push(request.clone());
            Ok(match request {
                Request::Types => serde_json::json!({ "value": [
                    { "name": "Bug", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Ready for test", "category": "Proposed" },
                        { "name": "Won't do", "category": "Removed" },
                        { "name": "Done", "category": "Resolved" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                    { "name": "Task", "states": [
                        { "name": "Active", "category": "InProgress" },
                        { "name": "Resolved", "category": "Resolved" },
                        { "name": "Done", "category": "Completed" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                    { "name": "Test Plan" },
                    { "name": "User Story", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                    { "name": "Feature", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Won't do", "category": "Removed" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                    { "name": "Release", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                ]}),
                Request::Categories => serde_json::json!({ "value": [
                    { "referenceName": "Microsoft.BugCategory", "workItemTypes": [{ "name": "Bug" }] },
                    { "referenceName": "Microsoft.TaskCategory", "workItemTypes": [{ "name": "Task" }] },
                ]}),
                Request::Query { wiql } | Request::OldQuery { wiql } => {
                    let ids = if wiql.contains("EVER") {
                        &self.ever
                    } else {
                        &self.mine
                    };
                    let ids: Vec<_> = ids.iter().map(|id| serde_json::json!({ "id": id })).collect();
                    serde_json::json!({ "workItems": ids })
                }
                Request::Items { ids } => {
                    let found: Vec<serde_json::Value> = ids
                        .iter()
                        .map(|id| {
                            self.items
                                .iter()
                                .find(|i| i["id"] == *id)
                                .cloned()
                                .unwrap_or(serde_json::Value::Null)
                        })
                        .collect();
                    serde_json::json!({ "value": found })
                }
                // Its own tests are in `item`.
                _ => serde_json::json!({ "value": [] }),
            }
            .to_string())
        }

        fn asked_to_wait(&self) -> u64 {
            if self.sent.lock().expect("sent").is_empty() {
                0
            } else {
                self.wait_s.swap(0, Ordering::Relaxed)
            }
        }
    }

    fn read(fake: &Fake) -> Vec<WorkItem> {
        read_all(fake).items
    }

    fn read_all(fake: &Fake) -> Reading {
        let token = Secret::from("t".to_owned());
        let types = read_types(fake, &at(), &token).expect("types");
        read_items(fake, &at(), &token, &types, &[], &mut Learned::default()).expect("items")
    }

    /// Each with what it is in.
    fn within(items: &[WorkItem]) -> Vec<(u32, Option<u32>)> {
        items.iter().map(|i| (i.id, i.parent)).collect()
    }

    #[test]
    fn what_the_items_are_in_is_read_level_by_level() {
        let ann = Some("Ann");
        let tess = Some("Tess Tester");
        let mut elsewhere = item(30, "Feature", "New", None, None);
        elsewhere["fields"]["System.TeamProject"] = "Another".into();
        let fake = Fake {
            items: vec![
                item(1, "Release", "New", tess, None),
                item(2, "Feature", "New", tess, Some(1)),
                item(3, "User Story", "New", ann, Some(2)),
                item(4, "Task", "Active", ann, Some(3)),
                item(5, "Task", "Active", ann, Some(4)),
                // Directly in the release: an item of its own, and the release is still nobody's work.
                item(6, "Task", "Active", ann, Some(1)),
                item(7, "Bug", "New", ann, Some(1)),
                // Closed, but a story still open is in it.
                item(8, "Feature", "Closed", tess, None),
                item(9, "User Story", "New", ann, Some(8)),
                // In a task of the user's.
                item(10, "Bug", "New", ann, Some(4)),
                item(11, "Bug", "New", ann, None),
                // Removed, another project's, and one the user may not see.
                item(20, "Feature", "Won't do", None, None),
                item(21, "Bug", "New", ann, Some(20)),
                elsewhere,
                item(31, "Bug", "New", ann, Some(30)),
                item(41, "Bug", "New", ann, Some(40)),
                // In a task that is done: it hangs on the story.
                item(12, "Task", "Resolved", ann, Some(3)),
                item(13, "Task", "Active", ann, Some(12)),
                // In somebody else's task, itself in the story.
                item(14, "Task", "Active", tess, Some(3)),
                item(15, "Bug", "New", ann, Some(14)),
                // Beside that bug, so in the same task.
                item(16, "Task", "Active", ann, Some(14)),
            ],
            ever: vec![3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 15, 16, 21, 31, 41],
            mine: vec![3],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let reading = read_all(&fake);
        assert_eq!(
            within(&reading.items),
            [
                (3, Some(2)),
                (6, Some(1)),
                (7, Some(1)),
                (9, Some(8)),
                (10, Some(4)),
                (11, None),
                (15, Some(14)),
                (21, None),
                (31, None),
                (41, None),
            ]
        );
        assert_eq!(
            within(&reading.parents),
            [(1, None), (2, Some(1)), (8, None), (14, Some(3))]
        );
        assert_eq!(reading.parents[0].kind, ItemKind::Release);
        assert_eq!(
            within(&reading.tasks),
            [(4, Some(3)), (5, Some(4)), (13, Some(3)), (16, Some(14))]
        );
        assert_eq!(reading.items[0].tasks, 4);
        // Four in all: the user's own, their tasks' parents, then one for each level above.
        let sent = fake.sent.lock().expect("sent");
        let batches = sent
            .iter()
            .filter(|r| matches!(r, Request::Items { .. }))
            .count();
        assert!(batches <= 4, "{sent:?}");
        // And none twice, not even one that is removed, in another project or not to be seen.
        let mut asked: Vec<u32> = sent
            .iter()
            .filter_map(|r| match r {
                Request::Items { ids } => Some(ids.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        let all = asked.len();
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked.len(), all, "{sent:?}");
        // A chat about the task in the release is about that task.
        let numbers = reading.numbers(&Learned::default());
        assert_eq!(numbers.get(&6), Some(&6));
        assert_eq!(numbers.get(&5), Some(&3));
        assert_eq!(numbers.get(&1), None);
    }

    #[test]
    fn items_in_a_circle_are_read_once() {
        let fake = Fake {
            items: vec![
                item(1, "Bug", "New", Some("Ann"), Some(2)),
                item(2, "Feature", "New", None, Some(3)),
                item(3, "Feature", "New", None, Some(2)),
            ],
            ever: vec![1],
            mine: vec![1],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let reading = read_all(&fake);
        assert_eq!(within(&reading.items), [(1, Some(2))]);
        assert_eq!(within(&reading.parents), [(2, Some(3)), (3, Some(2))]);
    }

    #[test]
    fn a_task_shows_as_the_open_item_it_belongs_to() {
        let fake = Fake {
            items: vec![
                item(1, "Bug", "Ready for test", Some("Tess Tester"), None),
                item(2, "Task", "Active", Some("Ann"), Some(1)),
                item(3, "Task", "Active", Some("Ann"), Some(9)),
                item(4, "Task", "Active", Some("Ann"), Some(5)),
                // Somebody else's item, never the user's: there for their task alone.
                item(5, "Bug", "New", None, None),
                item(6, "Task", "Active", Some("Ann"), Some(2)),
                item(7, "Bug", "Done", Some("Ann"), None),
                // Resolved: in it, but nothing left to do.
                item(11, "Task", "Resolved", Some("Ann"), Some(1)),
                item(8, "Task", "Done", Some("Ann"), Some(1)),
                item(9, "Bug", "Closed", Some("Ann"), None),
            ],
            ever: vec![6, 7, 1, 2, 3, 4, 8, 10, 11],
            mine: vec![2, 3, 4, 6, 7, 8, 11],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let items = read(&fake);
        let rows: Vec<_> = items
            .iter()
            .map(|i| (i.id, i.mine, i.tasks, i.assignee.as_deref()))
            .collect();
        assert_eq!(
            rows,
            [
                // A task in a task in it, and the task itself.
                (1, false, 2, Some("Tess Tester")),
                (7, true, 0, Some("Ann")),
                // Its parent is closed: a row of its own.
                (3, true, 0, Some("Ann")),
                (5, false, 1, None),
            ]
        );
        let first = &items[0];
        assert_eq!(first.title, "Item 1");
        assert_eq!((first.kind, first.stage), (ItemKind::Bug, Stage::Test));
        assert_eq!(first.since, parse_rfc3339_ms("2026-12-20T10:00:00.5Z"));
        assert_eq!(first.changed_at, parse_rfc3339_ms("2026-12-28T10:00:00Z"));
    }

    #[test]
    fn former_items_are_looked_for_in_two_parts_with_nothing_between() {
        let mut old = item(3, "Bug", "Ready for test", Some("Tess Tester"), None);
        old["fields"]["System.ChangedDate"] = "2026-03-01T10:00:00Z".into();
        let mut newest = item(2, "Bug", "New", Some("Ann"), None);
        newest["fields"]["System.ChangedDate"] = "2026-12-29T10:00:00Z".into();
        let fake = Fake {
            items: vec![
                item(1, "Bug", "New", Some("Tess Tester"), None),
                newest,
                old,
                item(4, "Bug", "Closed", None, None),
            ],
            ever: vec![1],
            // Untouched for long, but still the user's, so found without the slow search.
            mine: vec![2],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let token = Secret::from("t".to_owned());
        let types = read_types(&fake, &at(), &token).expect("types");
        let items = read_items(
            &fake,
            &at(),
            &token,
            &types,
            &[3, 4, 1],
            &mut Learned::default(),
        )
        .expect("items")
        .items;
        // Changed last first; the one closed since is gone.
        assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [2, 1, 3]);
        read_older(&fake, &at(), &token, &types).expect("older");
        let sent = fake.sent.lock().expect("sent");
        let recent = sent.iter().find_map(|r| match r {
            Request::Query { wiql } if wiql.contains("EVER") => Some(wiql.as_str()),
            _ => None,
        });
        let old = sent.iter().find_map(|r| match r {
            Request::OldQuery { wiql } => Some(wiql.as_str()),
            _ => None,
        });
        let (recent, old) = (recent.expect("recent"), old.expect("old"));
        assert!(recent.contains("[System.ChangedDate] >= @today - 180 AND EVER"));
        assert!(old.contains("[System.ChangedDate] < @today - 179 AND EVER"));
        // Only the search that needs it may take long.
        for request in Request::one_of_each() {
            let long = matches!(request, Request::OldQuery { .. });
            assert_eq!(request.patience() == LONG_PATIENCE, long, "{request:?}");
        }
    }

    #[test]
    fn a_task_keeps_its_row_unless_its_parent_is_known_to_be_open() {
        let mut elsewhere = item(1, "Bug", "New", None, None);
        elsewhere["fields"]["System.TeamProject"] = "Another".into();
        let mut no_date = item(6, "Task", "Active", Some("Ann"), Some(5));
        no_date["fields"]
            .as_object_mut()
            .expect("fields")
            .remove("Microsoft.VSTS.Common.StateChangeDate");
        let fake = Fake {
            items: vec![
                elsewhere,
                item(2, "Task", "Active", Some("Ann"), Some(1)),
                item(3, "Bug", "Shipped", None, None),
                item(4, "Task", "Active", Some("Ann"), Some(3)),
                // Nobody may see 5, so it is not in the answer.
                no_date,
            ],
            ever: vec![2, 4, 6],
            mine: vec![2, 4, 6],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let items = read(&fake);
        assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [2, 4, 6]);
        // Not known, rather than when it last changed.
        assert_eq!(items[2].since, None);
        assert!(items[2].changed_at.is_some());
    }

    #[test]
    fn a_query_asks_for_open_items_only() {
        let fake = Fake {
            items: vec![],
            ever: vec![],
            mine: vec![],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        assert!(read(&fake).is_empty());
        let sent = fake.sent.lock().expect("sent");
        let Request::Query { wiql } = &sent[2] else {
            panic!("{sent:?}");
        };
        assert!(
            wiql.contains(
                "AND [System.State] NOT IN ('closed', 'won''t do') AND ([System.WorkItemType] <> 'task' OR [System.State] NOT IN ('done')) ORDER"
            ),
            "\"Done\" is open for a bug, not for a task: {wiql}"
        );
        // Nothing found: no items are asked for.
        assert_eq!(sent.len(), 4);
    }

    #[test]
    fn every_open_item_is_read_in_batches() {
        // The task changed longest ago, so it comes last; it still counts on the item changed last.
        let ids: Vec<u32> = (1..=2_501).collect();
        let mut items: Vec<_> = ids
            .iter()
            .map(|id| item(*id, "Bug", "New", None, None))
            .collect();
        items[2_500] = item(2_501, "Task", "Active", Some("Ann"), Some(1));
        let fake = Fake {
            items,
            ever: ids,
            mine: vec![2_501],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(0),
        };
        let items = read(&fake);
        assert_eq!(items.len(), 2_500);
        assert_eq!((items[0].id, items[0].tasks), (1, 1));
        let sent = fake.sent.lock().expect("sent");
        let batches: Vec<usize> = sent
            .iter()
            .filter_map(|r| match r {
                Request::Items { ids } => Some(ids.len()),
                _ => None,
            })
            .collect();
        assert_eq!(batches.len(), 13);
        assert!(batches.iter().all(|n| *n <= BATCH));
    }

    #[test]
    fn a_wait_asked_for_in_an_answer_holds_before_the_next_request() {
        let fake = |wait_s| Fake {
            items: vec![],
            ever: vec![],
            mine: vec![],
            sent: Mutex::default(),
            wait_s: AtomicU64::new(wait_s),
        };
        let token = Secret::from("t".to_owned());
        // A long one ends the reading there and then.
        let long = fake(600);
        assert!(matches!(
            read_types(&long, &at(), &token),
            Err(Refused::Busy { seconds: 600 })
        ));
        assert_eq!(long.sent.lock().expect("sent").len(), 1);
        // A short one is waited out.
        let short = fake(1);
        let started = std::time::Instant::now();
        assert!(read_types(&short, &at(), &token).is_ok());
        assert!(started.elapsed() >= Duration::from_secs(1));
    }

    #[test]
    fn a_broken_answer_fails_the_reading_not_warden() {
        struct Broken;
        impl DevOpsEndpoint for Broken {
            fn send(&self, _: &Connection, _: &Request, _: &Secret) -> Result<String, Refused> {
                Ok("{\"value\": 1}".into())
            }
        }
        let token = Secret::from("t".to_owned());
        assert!(matches!(
            read_types(&Broken, &at(), &token),
            Err(Refused::Failed(_))
        ));
        assert!(matches!(
            read_items(
                &Broken,
                &at(),
                &token,
                &Types::default(),
                &[],
                &mut Learned::default()
            ),
            Err(Refused::Failed(_))
        ));
    }

    #[test]
    fn a_token_is_letters_digits_and_a_few_signs() {
        assert!(looks_like_a_token(&"a1".repeat(26)));
        assert!(looks_like_a_token(&"A9".repeat(42)));
        for bad in [
            "",
            "short",
            &"a".repeat(201),
            &format!("{}\r\nHost: x", "a".repeat(52)),
        ] {
            assert!(!looks_like_a_token(bad));
        }
    }

    /// The real store, on an entry of its own that the test removes again.
    #[cfg(windows)]
    #[test]
    fn windows_credential_manager_keeps_a_token_per_data_folder() {
        let dir = crate::testdir::Dir::new("devops-token");
        let store = CredentialManager::new(dir.path());
        let other = CredentialManager::new(&dir.path().join("other"));
        assert!(store.target.contains("devops-token"), "{}", store.target);
        assert!(store.get().expect("read").is_none());
        store
            .set(&Secret::from("made-up-token".to_owned()))
            .expect("set");
        let kept = store.get().expect("read").expect("kept");
        let elsewhere = other.get().expect("read").is_none();
        store.remove().expect("remove");
        assert_eq!(kept.expose(), "made-up-token");
        assert!(elsewhere);
        let target = |p: &Path| CredentialManager::new(p).target;
        // The same folder however it is written, and before it is there.
        let shouted = dir.path().to_string_lossy().to_uppercase();
        assert_eq!(target(Path::new(&shouted)), store.target);
        assert_eq!(target(&dir.path().join("a").join("..")), store.target);
        let later = target(&dir.path().join("later"));
        std::fs::create_dir(dir.path().join("later")).expect("folder");
        assert_eq!(target(&dir.path().join("later")), later);
        // From the working folder: named in full, so two folders called the same stay apart.
        let here = std::env::current_dir().expect("working folder");
        assert_eq!(target(Path::new("test")), target(&here.join("test")));
        assert!(store.get().expect("read").is_none());
        store.remove().expect("removing twice is fine");
    }
}
