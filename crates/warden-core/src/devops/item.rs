//! One work item as the DevOps page opens it: its steps (its child items), its pull requests and what happened to it.

use super::*;
use crate::worked::Time;

/// Pull requests asked for, the newest: each is a request of its own.
const MAX_PULLS: usize = 20;
const MAX_EVENTS: usize = 30;
/// How many updates DevOps gives at once, and how many such pages are read at most.
pub(super) const UPDATES: usize = 200;
const MAX_PAGES: usize = 5;
/// Pull requests refused before the first that may be read: it is what the token may do, not what one repository allows.
const REFUSALS: usize = 3;
/// Items asked for at once with all their fields: descriptions can be long.
const LINKED_BATCH: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedItem {
    pub id: u32,
    pub kind: ItemKind,
    pub type_name: String,
    pub title: String,
    pub state: String,
    pub stage: Stage,
    pub assignee: Option<String>,
    pub mine: bool,
    pub since: Option<i64>,
    /// Its child items, but for the removed ones, in the order they were made.
    pub steps: Vec<Step>,
    /// Those linked to it or to one of its steps, the newest first, without the abandoned ones.
    pub pull_requests: Vec<PullRequest>,
    /// How many older ones were not asked for.
    pub more_pull_requests: usize,
    /// The token may not read pull requests.
    pub pull_requests_refused: bool,
    /// The newest first.
    pub activity: Vec<Event>,
    pub time: Time,
    /// When it was made in DevOps.
    #[serde(skip)]
    pub made: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: u32,
    pub kind: ItemKind,
    pub type_name: String,
    /// What it is called under its stage: without the stage's word and what repeats the item's own title.
    pub name: String,
    /// Its whole title in DevOps.
    pub title: String,
    pub stage: Stage,
    pub progress: Progress,
    pub state: String,
    pub assignee: Option<String>,
    pub mine: bool,
    pub time: Time,
    #[serde(skip)]
    pub span: Span,
}

/// When a step was made, begun and finished in DevOps (ms).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    pub made: Option<i64>,
    pub begun: Option<i64>,
    pub ended: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Progress {
    Done,
    Now,
    Todo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub id: u32,
    pub title: String,
    pub state: PullState,
    pub repository: String,
    /// The branch it goes into.
    pub target: String,
    /// When it was merged, else opened (ms).
    pub at: Option<i64>,
    /// Its page in DevOps, for the server to open.
    #[serde(skip)]
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PullState {
    Draft,
    Review,
    /// Somebody approved it, and nobody it must have says otherwise or is still to look.
    Approved,
    /// A reviewer waits for the author, or rejected it.
    Changes,
    Merged,
}

/// Somebody in the activity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Who {
    pub name: Option<String>,
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub at: i64,
    pub kind: EventKind,
    /// Who did it; `null` when DevOps does not say.
    pub by: Option<Who>,
    /// The state it, or the step, changed to.
    pub state: Option<String>,
    /// The stage that state means; for a step, the one it is under.
    pub stage: Option<Stage>,
    /// How far the step is.
    pub progress: Option<Progress>,
    /// Who it was handed to.
    pub handed_to: Option<Who>,
    /// The step's name.
    pub step: Option<String>,
    pub pull_request: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EventKind {
    Created,
    Changed,
    Step,
    PullOpened,
    PullMerged,
}

/// A pull request as an item's link names it.
struct PullLink {
    project: String,
    id: u32,
}

const PULL_URI: &str = "vstfs:///Git/PullRequestId/";

impl PullLink {
    /// From a link's address; DevOps writes its slashes as `%2F` in some and `%2f` in others.
    fn parse(uri: &str) -> Option<PullLink> {
        let rest = uri.strip_prefix(PULL_URI)?.replace("%2f", "%2F");
        let mut parts = rest.split("%2F");
        let (project, repository, id) = (parts.next()?, parts.next()?, parts.next()?);
        (parts.next().is_none() && is_guid(project) && is_guid(repository)).then_some(())?;
        Some(PullLink {
            project: project.to_owned(),
            id: id.parse().ok()?,
        })
    }
}

/// A GUID as DevOps writes it. Checked before one goes into an address.
pub(super) fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// An item with its links.
struct Linked {
    raw: Raw,
    created_at: Option<i64>,
    begun_at: Option<i64>,
    ended_at: Option<i64>,
    /// In minutes.
    estimate: Option<u32>,
    rev: usize,
    activity: String,
    children: Vec<u32>,
    pulls: Vec<PullLink>,
}

fn fetch_linked(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    ids: &[u32],
) -> Result<Vec<Linked>, Refused> {
    #[derive(Deserialize)]
    struct Relation {
        #[serde(default)]
        rel: String,
        #[serde(default)]
        url: String,
    }
    #[derive(Deserialize)]
    struct Item {
        id: u32,
        #[serde(default)]
        rev: usize,
        fields: Fields,
        relations: Option<Vec<Relation>>,
    }
    let when = |s: &Option<String>| s.as_deref().and_then(parse_rfc3339_ms);
    let mut out = Vec::with_capacity(ids.len());
    for ids in ids.chunks(LINKED_BATCH) {
        let request = Request::Linked { ids: ids.to_vec() };
        let list: List<Option<Item>> =
            serde_json::from_str(&ask(endpoint, at, &request, token)?).map_err(|_| unexpected())?;
        for item in list.value.into_iter().flatten() {
            let links = item.relations.unwrap_or_default();
            out.push(Linked {
                rev: item.rev,
                created_at: when(&item.fields.created),
                begun_at: when(&item.fields.begun),
                // Closing comes after the work: a task is resolved when it is done.
                ended_at: when(&item.fields.resolved).or_else(|| when(&item.fields.closed)),
                estimate: item.fields.estimate.and_then(estimate),
                activity: item.fields.activity.clone().unwrap_or_default(),
                children: links
                    .iter()
                    .filter(|l| l.rel == "System.LinkTypes.Hierarchy-Forward")
                    .filter_map(|l| l.url.rsplit('/').next()?.parse().ok())
                    .collect(),
                pulls: links
                    .iter()
                    .filter(|l| l.rel == "ArtifactLink")
                    .filter_map(|l| PullLink::parse(&l.url))
                    .collect(),
                raw: Raw::new(item.id, item.fields),
            });
        }
    }
    Ok(out)
}

/// DevOps' hours as minutes; none for what is no estimate.
fn estimate(hours: f64) -> Option<u32> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = (hours * 60.0).round() as u32;
    (hours <= 100_000.0 && minutes > 0).then_some(minutes)
}

/// Reads one item: itself, its children, its history, then each pull request. `me` is the user's id in DevOps.
pub fn read_item(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    types: &Types,
    me: Option<&str>,
    id: u32,
) -> Result<OpenedItem, Refused> {
    let item = fetch_linked(endpoint, at, token, &[id])?
        .pop()
        .ok_or(Refused::NotFound)?;
    let mut children = if item.children.is_empty() {
        Vec::new()
    } else {
        fetch_linked(endpoint, at, token, &item.children)?
    };
    children.retain(|c| types.category(&c.raw.type_name, &c.raw.state) != Some(Category::Removed));
    children.sort_by_key(|c| c.raw.id);
    let mut activity = history(endpoint, at, token, me, id, item.rev)?;

    let mut links: Vec<&PullLink> = std::iter::once(&item)
        .chain(&children)
        .flat_map(|i| &i.pulls)
        .collect();
    links.sort_by_key(|l| std::cmp::Reverse(l.id));
    links.dedup_by_key(|l| l.id);
    let more_pull_requests = links.len().saturating_sub(MAX_PULLS);
    let mut pull_requests = Vec::new();
    // Whether any could be read, an abandoned one too, and how many could not.
    let (mut may_read, mut refusals) = (false, 0);
    for link in links.into_iter().take(MAX_PULLS) {
        match pull_request(endpoint, at, token, me, link) {
            Ok(found) => {
                may_read = true;
                if let Some((pull, events)) = found {
                    pull_requests.push(pull);
                    activity.extend(events);
                }
            }
            Err(Refused::NotFound) => {}
            // The items could be read, so the token is good: it may not read code, or this one is in a repository the
            // user may not see.
            Err(Refused::Token | Refused::Forbidden) => {
                refusals += 1;
                if !may_read && refusals == REFUSALS {
                    break;
                }
            }
            Err(refused) => return Err(refused),
        }
    }

    let is_me = |who: &Option<String>| who.is_some() && who.as_deref() == me;
    let pull_requests_refused = refusals > 0 && !may_read;
    let steps = steps(&children, &item.raw.title, types, is_me);
    for (step, child) in steps.iter().zip(&children) {
        // One still to do says something only when it was begun before.
        let moved = step.progress != Progress::Todo
            || child
                .created_at
                .is_some_and(|made| child.raw.since > Some(made + 60_000));
        if let (Some(at), true) = (child.raw.since, moved) {
            activity.push(Event {
                state: Some(step.state.clone()),
                stage: Some(step.stage),
                progress: Some(step.progress),
                step: Some(step.name.clone()),
                ..Event::new(at, EventKind::Step, None)
            });
        }
    }
    activity.sort_by_key(|e| std::cmp::Reverse(e.at));
    activity.truncate(MAX_EVENTS);
    let raw = item.raw;
    for event in &mut activity {
        if let (EventKind::Changed, Some(state)) = (event.kind, &event.state) {
            event.stage = Some(stage_in(&raw.type_name, state, types));
        }
    }
    Ok(OpenedItem {
        id: raw.id,
        kind: kind_of(&raw.type_name, types),
        stage: stage_of(&raw, types),
        mine: is_me(&raw.assignee_id),
        type_name: raw.type_name,
        title: raw.title,
        state: raw.state,
        assignee: raw.assignee,
        since: raw.since,
        steps,
        pull_requests,
        more_pull_requests,
        pull_requests_refused,
        activity,
        time: Time {
            estimate: item.estimate,
            ..Time::default()
        },
        made: item.created_at,
    })
}

// ---- Steps ----

/// The stage a word stands for, as teams start their tasks' titles: "Analysis", "[TEST]", "Fix".
fn stage_word(word: &str) -> Option<Stage> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    Some(match word.to_lowercase().as_str() {
        "analysis" | "analyse" | "analyze" | "design" | "discovery" | "research" | "spec"
        | "specification" | "plan" | "planning" => Stage::Plan,
        "fix" | "bugfix" | "dev" | "develop" | "development" | "implement" | "implementation"
        | "build" => Stage::Build,
        "test" | "tests" | "testing" | "qa" | "verify" | "verification" => Stage::Test,
        "release" | "deploy" | "deployment" => Stage::Release,
        _ => return None,
    })
}

/// A step's title taken apart: the stage it names, the words that name it where they stand apart ("Fix"), and what the
/// step is called under it.
struct Named {
    stage: Option<Stage>,
    word: Option<String>,
    name: String,
}

fn step_name(title: &str, item: &str) -> Named {
    const BETWEEN: [&str; 4] = [" — ", " – ", " - ", ": "];
    let first = BETWEEN
        .iter()
        .filter_map(|s| title.find(s).map(|i| (i, i + s.len())))
        .min();
    let last = BETWEEN
        .iter()
        .filter_map(|s| title.rfind(s).map(|i| (i, i + s.len())))
        .max();
    // The stage comes first ("Fix — …"), or last ("… - Testing").
    let ends = [
        first.map(|(a, b)| (title[..a].trim(), title[b..].trim(), 3)),
        last.map(|(a, b)| (title[b..].trim(), title[..a].trim(), 1)),
    ];
    for (word, rest, most) in ends.into_iter().flatten() {
        let words: Vec<&str> = word.split_whitespace().collect();
        let stage = words.iter().find_map(|w| stage_word(w));
        if stage.is_some() && words.len() <= most && !rest.is_empty() {
            let word = calm(word);
            let name = if rest.to_lowercase() == item.to_lowercase() {
                word.clone()
            } else {
                rest.to_owned()
            };
            let word = Some(word);
            return Named { stage, word, name };
        }
    }
    let first = title.split_whitespace().next().unwrap_or_default();
    Named {
        stage: stage_word(first),
        word: None,
        name: title.to_owned(),
    }
}

/// An item's steps. Where two are called the same under different stages, the word of the stage tells them apart.
fn steps(
    children: &[Linked],
    item: &str,
    types: &Types,
    is_me: impl Fn(&Option<String>) -> bool,
) -> Vec<Step> {
    let (mut steps, words): (Vec<Step>, Vec<Option<String>>) = children
        .iter()
        .map(|c| step(c, item, types, is_me(&c.raw.assignee_id)))
        .unzip();
    let names: Vec<String> = steps.iter().map(|s| s.name.to_lowercase()).collect();
    for (i, (step, word)) in steps.iter_mut().zip(words).enumerate() {
        let same = names
            .iter()
            .enumerate()
            .any(|(j, n)| i != j && *n == names[i]);
        if let (true, Some(word)) = (same, word) {
            step.name = word;
        }
    }
    steps
}

/// "TEST" as "Test"; a short one ("QA") stays.
fn calm(word: &str) -> String {
    if word.chars().count() < 3 || word != word.to_uppercase() {
        return word.to_owned();
    }
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_string() + &chars.as_str().to_lowercase())
        .unwrap_or_default()
}

/// One step, and the words of its title that name its stage.
fn step(child: &Linked, item: &str, types: &Types, mine: bool) -> (Step, Option<String>) {
    let raw = &child.raw;
    let kind = kind_of(&raw.type_name, types);
    let (stage, word, name) = if kind == ItemKind::Task {
        let named = step_name(&raw.title, item);
        // DevOps' own word for the kind of work, where the title says nothing.
        let stage = named.stage.unwrap_or(match child.activity.as_str() {
            "Requirements" | "Design" => Stage::Plan,
            "Testing" => Stage::Test,
            "Deployment" => Stage::Release,
            _ => Stage::Build,
        });
        (stage, named.word, named.name)
    } else {
        (Stage::Build, None, raw.title.clone())
    };
    let progress = match types.category(&raw.type_name, &raw.state) {
        Some(Category::Completed | Category::Resolved) => Progress::Done,
        Some(Category::Proposed) => Progress::Todo,
        _ => Progress::Now,
    };
    let step = Step {
        id: raw.id,
        kind,
        type_name: raw.type_name.clone(),
        name,
        title: raw.title.clone(),
        stage,
        progress,
        state: raw.state.clone(),
        assignee: raw.assignee.clone(),
        mine,
        time: Time {
            estimate: child.estimate,
            ..Time::default()
        },
        span: Span {
            made: child.created_at,
            begun: child.begun_at.or(match progress {
                Progress::Now => raw.since,
                _ => child.created_at,
            }),
            ended: (progress == Progress::Done)
                .then(|| child.ended_at.or(raw.since))
                .flatten(),
        },
    };
    (step, word)
}

// ---- What happened ----

impl Event {
    fn new(at: i64, kind: EventKind, by: Option<Who>) -> Event {
        Event {
            at,
            kind,
            by,
            state: None,
            stage: None,
            progress: None,
            handed_to: None,
            step: None,
            pull_request: None,
        }
    }
}

/// The item's own changes of state and of who has it, read from near the end of its history.
fn history(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    me: Option<&str>,
    id: u32,
    rev: usize,
) -> Result<Vec<Event>, Refused> {
    #[derive(Deserialize)]
    struct Change {
        #[serde(default, rename = "oldValue")]
        old: serde_json::Value,
        #[serde(default, rename = "newValue")]
        new: serde_json::Value,
    }
    #[derive(Deserialize)]
    struct Fields {
        #[serde(rename = "System.State")]
        state: Option<Change>,
        #[serde(rename = "System.AssignedTo")]
        assignee: Option<Change>,
        #[serde(rename = "System.ChangedDate")]
        changed: Option<Change>,
        #[serde(rename = "System.CreatedDate")]
        created: Option<Change>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Update {
        #[serde(default)]
        revised_by: serde_json::Value,
        fields: Option<Fields>,
    }
    let who = |v: &serde_json::Value| -> Who {
        let name = v["displayName"].as_str().or_else(|| {
            // An older form: "Ann Lee <ann@example.com>".
            v.as_str().map(|s| s.split('<').next().unwrap_or(s))
        });
        Who {
            name: name.map(short).filter(|n| !n.is_empty()),
            mine: me.is_some() && v["id"].as_str() == me,
        }
    };
    let mut events = Vec::new();
    // There are at least as many updates as revisions.
    let mut skip = if rev > UPDATES { rev - UPDATES / 2 } else { 0 };
    for _ in 0..MAX_PAGES {
        let request = Request::Updates { id, skip };
        let page: List<Update> =
            serde_json::from_str(&ask(endpoint, at, &request, token)?).map_err(|_| unexpected())?;
        let full = page.value.len() >= UPDATES;
        for update in page.value {
            let Some(fields) = update.fields else {
                continue;
            };
            let when = fields.changed.as_ref().or(fields.created.as_ref());
            let Some(at) = when.and_then(|c| c.new.as_str()).and_then(parse_rfc3339_ms) else {
                continue;
            };
            let by = Some(who(&update.revised_by)).filter(|w| w.name.is_some());
            if fields.created.is_some_and(|c| c.old.is_null()) {
                events.push(Event::new(at, EventKind::Created, by));
                continue;
            }
            let state = fields
                .state
                .filter(|c| c.old != c.new)
                .and_then(|c| c.new.as_str().map(short));
            let handed_to = fields
                .assignee
                .map(|c| (who(&c.old), who(&c.new)))
                .filter(|(old, new)| old != new)
                .map(|(_, new)| new);
            if state.is_some() || handed_to.is_some() {
                events.push(Event {
                    state,
                    handed_to,
                    ..Event::new(at, EventKind::Changed, by)
                });
            }
        }
        if !full {
            break;
        }
        skip += UPDATES;
    }
    Ok(events)
}

// ---- Pull requests ----

/// One pull request and when it was opened and merged; `None` for an abandoned one.
fn pull_request(
    endpoint: &dyn DevOpsEndpoint,
    at: &Connection,
    token: &Secret,
    me: Option<&str>,
    link: &PullLink,
) -> Result<Option<(PullRequest, Vec<Event>)>, Refused> {
    #[derive(Deserialize)]
    struct Named {
        #[serde(default)]
        name: String,
    }
    #[derive(Deserialize)]
    struct Repository {
        #[serde(default)]
        name: String,
        project: Option<Named>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Reviewer {
        #[serde(default)]
        vote: i32,
        #[serde(default)]
        is_required: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        #[serde(default)]
        status: String,
        #[serde(default)]
        is_draft: bool,
        #[serde(default)]
        title: String,
        #[serde(default)]
        target_ref_name: String,
        creation_date: Option<String>,
        closed_date: Option<String>,
        created_by: Option<Person>,
        closed_by: Option<Person>,
        reviewers: Option<Vec<Reviewer>>,
        repository: Repository,
    }
    let request = Request::PullRequest {
        project: link.project.clone(),
        id: link.id,
    };
    let found: Found =
        serde_json::from_str(&ask(endpoint, at, &request, token)?).map_err(|_| unexpected())?;
    let reviewers = found.reviewers.unwrap_or_default();
    let state = match found.status.as_str() {
        "completed" => PullState::Merged,
        "abandoned" => return Ok(None),
        _ if found.is_draft => PullState::Draft,
        _ if reviewers.iter().any(|r| r.vote < 0) => PullState::Changes,
        _ if reviewers.iter().any(|r| r.vote > 0)
            && !reviewers.iter().any(|r| r.is_required && r.vote == 0) =>
        {
            PullState::Approved
        }
        _ => PullState::Review,
    };
    let when = |s: Option<String>| s.as_deref().and_then(parse_rfc3339_ms);
    let (opened, closed) = (when(found.creation_date), when(found.closed_date));
    let merged = closed.filter(|_| state == PullState::Merged);
    let who = |p: Option<Person>| {
        p.map(|p| Who {
            name: Some(short(&p.name)).filter(|n| !n.is_empty()),
            mine: me.is_some() && p.id.as_deref() == me,
        })
        .filter(|w| w.name.is_some())
    };
    let event = |at: Option<i64>, kind, by| {
        at.map(|at| Event {
            pull_request: Some(link.id),
            ..Event::new(at, kind, by)
        })
    };
    let events = [
        event(opened, EventKind::PullOpened, who(found.created_by)),
        event(merged, EventKind::PullMerged, who(found.closed_by)),
    ];
    let project = found.repository.project.map(|p| p.name);
    let pull = PullRequest {
        id: link.id,
        title: short(&found.title),
        state,
        url: at.pull_request_url(
            project.as_deref().unwrap_or(&link.project),
            &found.repository.name,
            link.id,
        ),
        repository: short(&found.repository.name),
        target: short(
            found
                .target_ref_name
                .strip_prefix("refs/heads/")
                .unwrap_or(&found.target_ref_name),
        ),
        at: merged.or(opened),
    };
    Ok(Some((pull, events.into_iter().flatten().collect())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::Mutex;

    const PROJECT: &str = "11111111-1111-1111-1111-111111111111";
    const REPOSITORY: &str = "22222222-2222-2222-2222-222222222222";
    const ANN: &str = "33333333-3333-3333-3333-333333333333";
    const TESS: &str = "44444444-4444-4444-4444-444444444444";

    fn at() -> Connection {
        Connection::new("example", "Example Project").expect("names")
    }

    fn person(name: &str, id: &str) -> Value {
        json!({ "displayName": name, "id": id, "uniqueName": "someone@example.com" })
    }

    /// Answers from a function, and keeps what was asked.
    struct Canned<F>(F, Mutex<Vec<Request>>);

    impl<F: Fn(&Request) -> Result<Value, Refused> + Send + Sync> DevOpsEndpoint for Canned<F> {
        fn send(&self, _: &Connection, request: &Request, _: &Secret) -> Result<String, Refused> {
            self.1.lock().expect("sent").push(request.clone());
            match request {
                Request::Types => Ok(json!({ "value": [
                    { "name": "Bug", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Ready for test", "category": "InProgress" },
                        { "name": "Closed", "category": "Completed" },
                    ]},
                    { "name": "Task", "states": [
                        { "name": "New", "category": "Proposed" },
                        { "name": "Active", "category": "InProgress" },
                        { "name": "Implemented", "category": "Resolved" },
                        { "name": "Closed", "category": "Completed" },
                        { "name": "Removed", "category": "Removed" },
                    ]},
                ]})
                .to_string()),
                Request::Categories => Ok(json!({ "value": [
                    { "referenceName": "Microsoft.TaskCategory", "workItemTypes": [{ "name": "Task" }] },
                ]})
                .to_string()),
                _ => (self.0)(request).map(|v| v.to_string()),
            }
        }
    }

    fn work(id: u32, kind: &str, state: &str, title: &str, who: Option<Value>) -> Value {
        json!({ "id": id, "rev": 3, "fields": {
            "System.TeamProject": "Example Project",
            "System.WorkItemType": kind,
            "System.State": state,
            "System.Title": title,
            "System.AssignedTo": who,
            "System.ChangedDate": "2026-12-28T10:00:00Z",
            "Microsoft.VSTS.Common.StateChangeDate": "2026-12-20T10:00:00Z",
        }})
    }

    fn pull_url(id: u32, slash: &str) -> String {
        format!("vstfs:///Git/PullRequestId/{PROJECT}{slash}{REPOSITORY}{slash}{id}")
    }

    fn pull(id: u32, status: &str, draft: bool, votes: &[(i32, bool)]) -> Value {
        let reviewers: Vec<_> = votes
            .iter()
            .map(|(vote, required)| json!({ "vote": vote, "isRequired": required }))
            .collect();
        json!({
            "pullRequestId": id, "status": status, "isDraft": draft, "title": format!("Pull {id}"),
            "creationDate": "2026-12-21T08:00:00Z",
            "closedDate": (status != "active").then_some("2026-12-22T09:00:00Z"),
            "createdBy": person("Ann Lee", ANN),
            "closedBy": person("Tess Lund", TESS),
            "reviewers": reviewers,
            "targetRefName": "refs/heads/release/1.2",
            "repository": { "name": "Shop front", "project": { "name": "Example Project" } },
        })
    }

    fn read<F: Fn(&Request) -> Result<Value, Refused> + Send + Sync>(
        fake: &Canned<F>,
    ) -> Result<OpenedItem, Refused> {
        let token = Secret::from("t".to_owned());
        let types = read_types(fake, &at(), &token).expect("types");
        read_item(fake, &at(), &token, &types, Some(ANN), 1)
    }

    #[test]
    fn a_step_goes_under_the_stage_its_title_names() {
        let named = |title| step_name(title, "The bill is wrong");
        for (title, stage, name) in [
            (
                "Analysis — The bill is wrong",
                Some(Stage::Plan),
                "Analysis",
            ),
            ("Fix - the bill is wrong", Some(Stage::Build), "Fix"),
            ("TEST - the bill is wrong", Some(Stage::Test), "Test"),
            (
                "[TEST] - Tips on a split bill",
                Some(Stage::Test),
                "Tips on a split bill",
            ),
            ("E2E tests: split bill", Some(Stage::Test), "split bill"),
            ("QA: The bill is wrong", Some(Stage::Test), "QA"),
            ("Deploy – to staging", Some(Stage::Release), "to staging"),
            (
                "Test the bill with a tip",
                Some(Stage::Test),
                "Test the bill with a tip",
            ),
            ("The bill is wrong - Testing", Some(Stage::Test), "Testing"),
            ("Tips: totals – QA", Some(Stage::Test), "Tips: totals"),
            // A stage's word further on is about something else.
            ("Latest prices", None, "Latest prices"),
            (
                "Show who can see the test results: totals",
                None,
                "Show who can see the test results: totals",
            ),
            ("", None, ""),
        ] {
            let got = named(title);
            assert_eq!((got.stage, got.name.as_str()), (stage, name), "{title}");
        }
    }

    #[test]
    fn steps_of_one_name_are_told_apart_and_a_reopened_one_is_said() {
        let fake = Canned(
            |r: &Request| {
                Ok(match r {
                    Request::Linked { ids } if ids == &[1] => {
                        let mut item = work(1, "Bug", "New", "The bill is wrong", None);
                        let child = |id: u32| json!({ "rel": "System.LinkTypes.Hierarchy-Forward", "url": format!("https://dev.azure.com/example/_apis/wit/workItems/{id}") });
                        item["relations"] = json!([child(2), child(3), child(4), child(5)]);
                        json!({ "value": [item] })
                    }
                    Request::Linked { .. } => {
                        let mut reopened = work(4, "Task", "New", "Test: tips", None);
                        reopened["fields"]["System.CreatedDate"] = "2026-12-01T10:00:00Z".into();
                        let mut new = work(5, "Task", "New", "Test: totals", None);
                        new["fields"]["System.CreatedDate"] = "2026-12-20T10:00:00Z".into();
                        json!({ "value": [
                            work(2, "Task", "New", "Analysis: Split bills", None),
                            work(3, "Task", "New", "Development: split bills", None),
                            reopened,
                            new,
                        ]})
                    }
                    _ => json!({ "value": [] }),
                })
            },
            Mutex::default(),
        );
        let item = read(&fake).expect("item");
        let names: Vec<_> = item.steps.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Analysis", "Development", "tips", "totals"]);
        let moved: Vec<_> = item.activity.iter().map(|e| e.step.as_deref()).collect();
        assert_eq!(moved, [Some("tips")]);
    }

    #[test]
    fn an_opened_item_has_its_steps_pull_requests_and_history() {
        let fake = Canned(
            |r: &Request| {
                Ok(match r {
                    Request::Linked { ids } if ids == &[1] => {
                        let mut item = work(
                            1,
                            "Bug",
                            "Ready for test",
                            "The bill is wrong",
                            Some(person("Tess Lund", TESS)),
                        );
                        item["relations"] = json!([
                            { "rel": "System.LinkTypes.Hierarchy-Forward", "url": "https://dev.azure.com/example/_apis/wit/workItems/5" },
                            { "rel": "System.LinkTypes.Hierarchy-Forward", "url": "https://dev.azure.com/example/_apis/wit/workItems/2" },
                            { "rel": "System.LinkTypes.Hierarchy-Forward", "url": "https://dev.azure.com/example/_apis/wit/workItems/3" },
                            { "rel": "System.LinkTypes.Hierarchy-Forward", "url": "https://dev.azure.com/example/_apis/wit/workItems/4" },
                            { "rel": "System.LinkTypes.Related", "url": "https://dev.azure.com/example/_apis/wit/workItems/99" },
                            { "rel": "ArtifactLink", "url": pull_url(70, "%2F") },
                            { "rel": "ArtifactLink", "url": pull_url(71, "%2f") },
                            { "rel": "ArtifactLink", "url": pull_url(72, "%2F") },
                            { "rel": "ArtifactLink", "url": pull_url(74, "%2F") },
                            { "rel": "ArtifactLink", "url": "vstfs:///Git/Commit/a%2fb%2fc" },
                            // Not from DevOps as it writes them: never put into an address.
                            { "rel": "ArtifactLink", "url": "vstfs:///Git/PullRequestId/..%2F..%2F9" },
                        ]);
                        json!({ "value": [item] })
                    }
                    Request::Linked { ids } => {
                        assert_eq!(ids, &[5, 2, 3, 4]);
                        let mut fix = work(
                            3,
                            "Task",
                            "Implemented",
                            "Fix — The bill is wrong",
                            Some(person("Ann Lee", ANN)),
                        );
                        for (field, value) in [
                            ("System.CreatedDate", json!("2026-12-02T08:00:00Z")),
                            (
                                "Microsoft.VSTS.Common.ActivatedDate",
                                json!("2026-12-02T09:00:00Z"),
                            ),
                            (
                                "Microsoft.VSTS.Common.ResolvedDate",
                                json!("2026-12-02T10:00:00Z"),
                            ),
                            (
                                "Microsoft.VSTS.Common.ClosedDate",
                                json!("2026-12-20T10:00:00Z"),
                            ),
                            ("Microsoft.VSTS.Scheduling.OriginalEstimate", json!(1.5)),
                        ] {
                            fix["fields"][field] = value;
                        }
                        fix["relations"] = json!([
                            { "rel": "ArtifactLink", "url": pull_url(70, "%2f") },
                            { "rel": "ArtifactLink", "url": pull_url(73, "%2F") },
                        ]);
                        let mut tips = work(5, "Task", "New", "Tips on a split bill", None);
                        tips["fields"]["Microsoft.VSTS.Common.Activity"] = "Testing".into();
                        tips["fields"]["Microsoft.VSTS.Scheduling.OriginalEstimate"] = json!(0);
                        json!({ "value": [
                            tips,
                            work(2, "Task", "Closed", "Analysis — The bill is wrong", Some(person("Ann Lee", ANN))),
                            fix,
                            work(4, "Task", "Removed", "Fix the other bill", None),
                        ]})
                    }
                    Request::Updates { id: 1, skip: 0 } => json!({ "value": [
                        { "revisedBy": person("Ann Lee", ANN), "fields": {
                            "System.CreatedDate": { "newValue": "2026-12-01T08:00:00Z" },
                            "System.ChangedDate": { "newValue": "2026-12-01T08:00:00Z" },
                            "System.State": { "newValue": "New" },
                        }},
                        { "revisedBy": person("Ann Lee", ANN), "relations": { "added": [] } },
                        { "revisedBy": person("Ann Lee", ANN), "fields": {
                            "System.ChangedDate": { "newValue": "2026-12-02T08:00:00Z" },
                            "System.Description": { "newValue": "Private words" },
                        }},
                        { "revisedBy": person("Ann Lee", ANN), "fields": {
                            "System.ChangedDate": { "newValue": "2026-12-23T08:00:00Z" },
                            "System.State": { "oldValue": "New", "newValue": "Ready for test" },
                            "System.AssignedTo": { "oldValue": person("Ann Lee", ANN), "newValue": person("Tess Lund", TESS) },
                        }},
                    ]}),
                    Request::PullRequest { project, id } => {
                        assert_eq!(project, PROJECT);
                        match id {
                            70 => pull(70, "completed", false, &[]),
                            71 => pull(71, "active", true, &[(10, true)]),
                            72 => pull(72, "active", false, &[(10, false), (0, true)]),
                            73 => pull(73, "abandoned", false, &[]),
                            _ => return Err(Refused::NotFound),
                        }
                    }
                    other => panic!("not needed: {other:?}"),
                })
            },
            Mutex::default(),
        );
        let item = read(&fake).expect("item");
        assert_eq!((item.stage, item.mine), (Stage::Test, false));
        let day = 1_796_169_600_000; // 2026-12-02
        let fix = item.steps.iter().find(|s| s.id == 3).expect("the fix");
        let hour = |h: i64| Some(day + h * 60 * 60 * 1000);
        assert_eq!(fix.time.estimate, Some(90));
        // Its work was done when it was resolved, not when it was closed after the release.
        assert_eq!(
            fix.span,
            Span {
                made: hour(8),
                begun: hour(9),
                ended: hour(10)
            }
        );
        assert_eq!(item.time.estimate, None);
        assert!(
            item.steps
                .iter()
                .all(|s| s.id == 3 || s.time.estimate.is_none())
        );
        let steps: Vec<_> = item
            .steps
            .iter()
            .map(|s| (s.id, s.name.as_str(), s.stage, s.progress, s.mine))
            .collect();
        assert_eq!(
            steps,
            [
                (2, "Analysis", Stage::Plan, Progress::Done, true),
                (3, "Fix", Stage::Build, Progress::Done, true),
                (
                    5,
                    "Tips on a split bill",
                    Stage::Test,
                    Progress::Todo,
                    false
                ),
            ]
        );
        let pulls: Vec<_> = item.pull_requests.iter().map(|p| (p.id, p.state)).collect();
        assert_eq!(
            pulls,
            [
                (72, PullState::Review),
                (71, PullState::Draft),
                (70, PullState::Merged)
            ]
        );
        assert_eq!(item.pull_requests[2].target, "release/1.2");
        assert_eq!(
            item.pull_requests[2].url,
            "https://dev.azure.com/example/Example%20Project/_git/Shop%20front/pullrequest/70"
        );
        let first = &item.activity[0];
        assert_eq!(first.state.as_deref(), Some("Ready for test"));
        assert_eq!(
            first.handed_to.as_ref().and_then(|w| w.name.as_deref()),
            Some("Tess Lund")
        );
        assert!(first.by.as_ref().is_some_and(|w| w.mine));
        assert_eq!((first.stage, first.progress), (Some(Stage::Test), None));
        let fix = item
            .activity
            .iter()
            .find(|e| e.step.as_deref() == Some("Fix"))
            .expect("the fix");
        assert_eq!(
            (fix.stage, fix.progress),
            (Some(Stage::Build), Some(Progress::Done))
        );
        let kinds: Vec<_> = item.activity.iter().map(|e| e.kind).collect();
        assert_eq!(kinds.last(), Some(&EventKind::Created));
        assert!(kinds.contains(&EventKind::PullMerged) && kinds.contains(&EventKind::Step));
        // Of a description that changed, nothing is kept.
        assert!(
            !serde_json::to_string(&item)
                .expect("json")
                .contains("Private")
        );
    }

    #[test]
    fn votes_say_where_a_pull_request_stands() {
        for (votes, state) in [
            (&[][..], PullState::Review),
            (&[(10, false)], PullState::Approved),
            (&[(5, true), (0, false)], PullState::Approved),
            (&[(10, false), (0, true)], PullState::Review),
            (&[(10, true), (-5, false)], PullState::Changes),
            (&[(-10, true)], PullState::Changes),
        ] {
            let fake = Canned(
                |r: &Request| match r {
                    Request::Linked { .. } => {
                        let mut item = work(1, "Bug", "New", "One", None);
                        item["relations"] =
                            json!([{ "rel": "ArtifactLink", "url": pull_url(70, "%2F") }]);
                        Ok(json!({ "value": [item] }))
                    }
                    Request::PullRequest { .. } => Ok(pull(70, "active", false, votes)),
                    _ => Ok(json!({ "value": [] })),
                },
                Mutex::default(),
            );
            let item = read(&fake).expect("item");
            assert_eq!(item.pull_requests[0].state, state, "{votes:?}");
        }
    }

    #[test]
    fn a_token_that_may_not_read_code_still_opens_the_item() {
        let fake = Canned(
            |r: &Request| match r {
                Request::Linked { .. } => {
                    let mut item = work(1, "Bug", "New", "One", None);
                    let links: Vec<_> = (70..80)
                        .map(|id| json!({ "rel": "ArtifactLink", "url": pull_url(id, "%2F") }))
                        .collect();
                    item["relations"] = links.into();
                    Ok(json!({ "value": [item] }))
                }
                Request::PullRequest { .. } => Err(Refused::Forbidden),
                _ => Ok(json!({ "value": [] })),
            },
            Mutex::default(),
        );
        let item = read(&fake).expect("item");
        assert!(item.pull_requests_refused && item.pull_requests.is_empty());
        let asked = fake.1.lock().expect("sent");
        let pulls = asked
            .iter()
            .filter(|r| matches!(r, Request::PullRequest { .. }));
        assert_eq!(pulls.count(), REFUSALS, "a few say it for all");
        drop(asked);

        // Some are in a repository the user may not see: the others still show.
        let mixed = Canned(
            |r: &Request| match r {
                Request::Linked { .. } => {
                    let mut item = work(1, "Bug", "New", "One", None);
                    let links: Vec<_> = (70..80)
                        .map(|id| json!({ "rel": "ArtifactLink", "url": pull_url(id, "%2F") }))
                        .collect();
                    item["relations"] = links.into();
                    Ok(json!({ "value": [item] }))
                }
                Request::PullRequest { id, .. } if id % 2 == 0 => {
                    Ok(pull(*id, "active", false, &[]))
                }
                Request::PullRequest { .. } => Err(Refused::Forbidden),
                _ => Ok(json!({ "value": [] })),
            },
            Mutex::default(),
        );
        let item = read(&mixed).expect("item");
        assert!(!item.pull_requests_refused);
        let shown: Vec<_> = item.pull_requests.iter().map(|p| p.id).collect();
        assert_eq!(shown, [78, 76, 74, 72, 70]);

        // An item that is gone.
        let gone = Canned(
            |_: &Request| Ok(json!({ "value": [null] })),
            Mutex::default(),
        );
        assert_eq!(read(&gone), Err(Refused::NotFound));
    }

    #[test]
    fn a_long_history_is_read_from_near_its_end() {
        let fake = Canned(
            |r: &Request| match r {
                Request::Linked { .. } => {
                    let mut item = work(1, "Bug", "New", "One", None);
                    item["rev"] = 450.into();
                    Ok(json!({ "value": [item] }))
                }
                Request::Updates { skip, .. } => {
                    let update = json!({ "fields": {
                        "System.ChangedDate": { "newValue": "2026-12-02T08:00:00Z" },
                        "System.State": { "oldValue": "New", "newValue": "Ready for test" },
                    }});
                    let n = if *skip < 500 { UPDATES } else { 3 };
                    Ok(json!({ "value": vec![update; n] }))
                }
                _ => Ok(json!({ "value": [] })),
            },
            Mutex::default(),
        );
        assert_eq!(read(&fake).expect("item").activity.len(), MAX_EVENTS);
        let asked = fake.1.lock().expect("sent");
        let skips: Vec<usize> = asked
            .iter()
            .filter_map(|r| match r {
                Request::Updates { skip, .. } => Some(*skip),
                _ => None,
            })
            .collect();
        assert_eq!(skips, [350, 550]);
    }

    /// The list: Ann's open bug 1, and what her open pull requests are linked to.
    fn list(
        pulls: Result<&[(u32, u32)], Refused>,
        others: Vec<Value>,
        learned: &mut Learned,
    ) -> (Result<Reading, Refused>, Vec<u32>) {
        let fake = Canned(
            |r: &Request| {
                Ok(match r {
                    Request::Query { .. } => json!({ "workItems": [{ "id": 1 }] }),
                    Request::Items { ids } => {
                        let mut all = others.clone();
                        if !all.iter().any(|i| i["id"] == 1) {
                            all.push(work(1, "Bug", "New", "One", Some(person("Ann Lee", ANN))));
                        }
                        let wanted = |i: &Value| ids.iter().any(|id| i["id"] == *id);
                        let found: Vec<_> = all.into_iter().filter(wanted).collect();
                        json!({ "value": found })
                    }
                    Request::PullRequests { creator } => {
                        assert_eq!(creator, ANN);
                        let pulls = pulls.clone()?;
                        let found: Vec<_> = pulls
                            .iter()
                            .map(|(id, _)| json!({ "pullRequestId": id, "repository": { "id": REPOSITORY, "project": { "id": PROJECT } } }))
                            .collect();
                        json!({ "value": found })
                    }
                    Request::ItemsOf {
                        project,
                        repository,
                        id,
                    } => {
                        assert_eq!(
                            (project.as_str(), repository.as_str()),
                            (PROJECT, REPOSITORY)
                        );
                        let found: Vec<_> = pulls
                            .clone()?
                            .iter()
                            .filter(|(pull, _)| pull == id)
                            .map(|(_, item)| json!({ "id": item.to_string() }))
                            .collect();
                        json!({ "value": found })
                    }
                    other => panic!("not needed: {other:?}"),
                })
            },
            Mutex::default(),
        );
        let token = Secret::from("t".to_owned());
        let types = read_types(&fake, &at(), &token).expect("types");
        let reading = read_items(&fake, &at(), &token, &types, &[], learned);
        let asked = fake.1.into_inner().expect("sent");
        let links = asked.into_iter().filter_map(|r| match r {
            Request::ItemsOf { id, .. } => Some(id),
            _ => None,
        });
        (reading, links.collect())
    }

    #[test]
    fn a_closed_item_stays_while_a_pull_request_of_the_users_waits() {
        let task = |id, state, parent: u32| {
            let mut task = work(id, "Task", state, "A task", None);
            task["fields"]["System.Parent"] = parent.into();
            task
        };
        let others = vec![
            work(2, "Bug", "Closed", "Two", Some(person("Ann Lee", ANN))),
            work(3, "Bug", "Closed", "Three", None),
            work(4, "Bug", "New", "Somebody else's", None),
            // Its pull request waits on 3, and that of 6 on an item that is in the list anyway.
            task(5, "Closed", 3),
            task(6, "Closed", 1),
            task(7, "Removed", 3),
        ];
        let mut learned = Learned::default();
        let (reading, asked) = list(
            Ok(&[
                (70, 2),
                (71, 2),
                (72, 1),
                (73, 4),
                (74, 5),
                (75, 6),
                (76, 7),
            ]),
            others.clone(),
            &mut learned,
        );
        let reading = reading.expect("reading");
        let rows: Vec<_> = reading
            .items
            .iter()
            .map(|i| (i.id, i.stage, i.pulls_waiting, i.mine))
            .collect();
        assert_eq!(
            rows,
            [
                (1, Stage::NotStarted, 0, true),
                (3, Stage::Release, 1, false),
                (2, Stage::Release, 2, true),
            ]
        );
        assert!(!reading.pulls_refused);
        assert_eq!(learned.me.as_deref(), Some(ANN));
        assert_eq!(asked, [76, 75, 74, 73, 72, 71, 70]);

        // The next reading asks only for a new one, and again for the three asked for longest ago. 71 was merged.
        let pulls = [
            (70, 2),
            (72, 1),
            (73, 4),
            (74, 5),
            (75, 6),
            (76, 7),
            (77, 2),
        ];
        let (reading, asked) = list(Ok(&pulls), others.clone(), &mut learned);
        assert_eq!(asked, [77, 76, 75, 74]);
        let two = reading.expect("reading").items.pop().expect("an item");
        assert_eq!((two.id, two.pulls_waiting), (2, 2));

        // The last open item was closed too: the ones a pull request waits on stay.
        let mut closed = others;
        closed.push(work(
            1,
            "Bug",
            "Closed",
            "One",
            Some(person("Ann Lee", ANN)),
        ));
        let (reading, _) = list(Ok(&pulls), closed, &mut learned);
        let mut left: Vec<_> = reading
            .expect("reading")
            .items
            .iter()
            .map(|i| i.id)
            .collect();
        left.sort_unstable();
        assert_eq!(left, [1, 2, 3]);
    }

    #[test]
    fn a_chats_number_can_be_a_closed_tasks() {
        let task = |id, state, parent: u32| {
            let mut task = work(id, "Task", state, "A task", None);
            task["fields"]["System.Parent"] = parent.into();
            task
        };
        let mut elsewhere = task(9, "Closed", 1);
        elsewhere["fields"]["System.TeamProject"] = "Another".into();
        let others = [
            // In the user's item, closed; in one that is not in the list; a bug of somebody else's inside the item.
            task(5, "Closed", 1),
            task(6, "New", 4),
            task(7, "Closed", 8),
            {
                let mut bug = work(8, "Bug", "New", "Eight", None);
                bug["fields"]["System.Parent"] = 1.into();
                bug
            },
            elsewhere,
        ];
        let mut learned = Learned::default();
        let (reading, _) = list(Ok(&[]), Vec::new(), &mut learned);
        let reading = reading.expect("reading");
        let fake = Canned(
            |r: &Request| {
                let Request::Items { ids } = r else {
                    panic!("not needed: {r:?}")
                };
                let found: Vec<_> = ids
                    .iter()
                    .map(|id| others.iter().find(|i| i["id"] == *id))
                    .collect();
                Ok(json!({ "value": found }))
            },
            Mutex::default(),
        );
        let token = Secret::from("t".to_owned());
        let types = read_types(&fake, &at(), &token).expect("types");
        let mut ask = |numbers: &[u32]| {
            fake.1.lock().expect("sent").clear();
            let done = find_chats(
                &fake,
                &at(),
                &token,
                &types,
                &reading,
                numbers,
                &mut learned,
            );
            assert_eq!(done, Ok(()));
            let mut known: Vec<_> = reading.numbers(&learned).into_iter().collect();
            known.sort_unstable();
            let asked = fake.1.lock().expect("sent").clone();
            (known, asked)
        };
        let items = |ids: &[u32]| vec![Request::Items { ids: ids.to_vec() }];
        // 1 is in the list, 99 does not exist.
        let (known, asked) = ask(&[1, 5, 6, 7, 8, 9, 99]);
        assert_eq!(known, [(1, 1), (5, 1)]);
        assert_eq!(asked, items(&[5, 6, 7, 8, 9, 99]));
        // Each is asked for once, and forgotten with its chat.
        assert_eq!(ask(&[1, 5, 99]), (vec![(1, 1), (5, 1)], vec![]));
        assert_eq!(ask(&[5, 6]).1, items(&[6]));
        assert_eq!(ask(&[]), (vec![(1, 1)], vec![]));

        // Asked for again when the user wants it, and what they were stays while DevOps does not answer.
        ask(&[1, 5]);
        learned.ask_chats_again();
        let refuses = Canned(|_: &Request| Err(Refused::Slow), Mutex::default());
        let refused = find_chats(
            &refuses,
            &at(),
            &token,
            &types,
            &reading,
            &[1, 5],
            &mut learned,
        );
        assert_eq!(refused, Err(Refused::Slow));
        assert_eq!(reading.numbers(&learned).get(&5), Some(&1));
        let mut again = || {
            fake.1.lock().expect("sent").clear();
            find_chats(
                &fake,
                &at(),
                &token,
                &types,
                &reading,
                &[1, 5],
                &mut learned,
            )
            .expect("answered");
            fake.1.lock().expect("sent").clone()
        };
        assert_eq!(again(), items(&[5]));
        assert_eq!(again(), []);
        assert_eq!(reading.numbers(&learned).get(&5), Some(&1));
    }

    #[test]
    fn the_list_needs_no_right_to_read_code() {
        for refused in [Refused::Token, Refused::Forbidden] {
            let (reading, _) = list(Err(refused), Vec::new(), &mut Learned::default());
            let reading = reading.expect("reading");
            assert!(reading.pulls_refused);
            assert_eq!(reading.items.len(), 1);
        }
        // Anything else is a reading that failed: the last one stays.
        let (slow, _) = list(Err(Refused::Slow), Vec::new(), &mut Learned::default());
        assert_eq!(slow.err(), Some(Refused::Slow));
    }
}
