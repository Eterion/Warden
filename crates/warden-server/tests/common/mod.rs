//! Shared by the server's integration tests: fixture account folders, a stand-in usage endpoint, a captured log, and
//! a plain HTTP client. Nothing here touches a real account or the network.

#![allow(
    dead_code,
    reason = "each test file uses a different part of this module"
)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use warden_core::claude::UsageEndpoint;
use warden_core::detect::Env;
use warden_core::model::Provider;
use warden_core::secret::Secret;
use warden_core::testdir::Dir;
use warden_server::app::Desktop;
use warden_server::{Config, Running, start};

/// How often the servers the tests start sample memory: often, so a test sees a sample within moments.
pub const MEMORY_EVERY: Duration = Duration::from_millis(500);

pub fn folder_bytes(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, at: &Path, files: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(at).expect("directory") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if entry.file_type().expect("type").is_dir() {
                walk(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root).expect("relative").to_owned(),
                    std::fs::read(path).expect("file"),
                );
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    walk(root, root, &mut files);
    files
}

pub const CLAUDE_ANSWER: &str = r#"{
    "five_hour": {"utilization": 61.0, "resets_at": "2026-11-07T12:10:00+00:00"},
    "seven_day": {"utilization": 11.0, "resets_at": "2026-11-13T05:00:00+00:00"},
    "extra_usage": {"is_enabled": false, "monthly_limit": null, "used_credits": null, "utilization": null}
}"#;

/// The desktop app's own parts, stood in for: only the addresses it was asked to open.
#[derive(Default)]
pub struct FakeDesktop {
    pub opened: Mutex<Vec<String>>,
}

impl Desktop for FakeDesktop {
    fn start_with_windows(&self) -> bool {
        false
    }
    fn set_start_with_windows(&self, _on: bool) -> std::io::Result<()> {
        Ok(())
    }
    fn open_folder(&self, _folder: &Path) -> std::io::Result<()> {
        Ok(())
    }
    fn open_link(&self, url: &str) -> std::io::Result<()> {
        self.opened.lock().expect("lock").push(url.to_owned());
        Ok(())
    }
    fn open_chat(&self, app_session_id: &str) -> std::io::Result<()> {
        let link = warden_core::policy::chat_link(app_session_id).expect("the app's own id");
        self.opened.lock().expect("lock").push(link);
        Ok(())
    }
    fn install_update(&self) -> std::io::Result<()> {
        Ok(())
    }
    fn check_for_update(&self) -> std::io::Result<()> {
        Ok(())
    }
}

/// One made-up work item: id, type, state, title, assignee, parent (0: none).
pub type FakeItem = (
    u32,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u32,
);

/// Ids as DevOps gives them: Ann, the user; Tess, a tester; and a project and its repository.
const ANN_ID: &str = "00000000-0000-0000-0000-0000000000a1";
const TESS_ID: &str = "00000000-0000-0000-0000-0000000000b2";
const CODE_ID: &str = "00000000-0000-0000-0000-0000000000c3";

/// Stands in for Azure DevOps: made-up items in its own form, every request sent and the token it came with. `refuse`
/// answers every request that way until it is taken back.
#[derive(Default)]
pub struct FakeDevOps {
    pub items: Mutex<Vec<FakeItem>>,
    pub sent: Mutex<
        Vec<(
            warden_core::devops::Connection,
            warden_core::devops::Request,
            String,
        )>,
    >,
    pub refuse: Mutex<Option<warden_core::devops::Refused>>,
    /// The user's pull requests: number, the item it is linked to, and whether it is merged.
    pub pulls: Mutex<Vec<(u32, u32, bool)>>,
    /// The token may not read pull requests.
    pub no_code: std::sync::atomic::AtomicBool,
    /// What holds the reading of an item's history up while a test has it locked.
    pub hold_item: Mutex<()>,
    /// The ids only the search for older items finds, and what holds that search up while a test has it locked.
    pub older: Mutex<Vec<u32>>,
    pub hold: Mutex<()>,
    /// How long it asks to be left alone in the last answer of a reading (the user's pull requests), once.
    pub wait_s: std::sync::atomic::AtomicU64,
}

impl warden_core::devops::DevOpsEndpoint for FakeDevOps {
    fn send(
        &self,
        at: &warden_core::devops::Connection,
        request: &warden_core::devops::Request,
        token: &Secret,
    ) -> Result<String, warden_core::devops::Refused> {
        use warden_core::devops::Request;
        self.sent.lock().expect("lock").push((
            at.clone(),
            request.clone(),
            token.expose().to_owned(),
        ));
        if let Some(refused) = self.refuse.lock().expect("lock").clone() {
            return Err(refused);
        }
        let pulls = self.pulls.lock().expect("lock").clone();
        let code = matches!(
            request,
            Request::PullRequest { .. } | Request::PullRequests { .. } | Request::ItemsOf { .. }
        );
        if code && self.no_code.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(warden_core::devops::Refused::Forbidden);
        }
        let items = self.items.lock().expect("lock").clone();
        let older = self.older.lock().expect("lock").clone();
        let states = serde_json::json!([
            { "name": "New", "category": "Proposed" },
            { "name": "Active", "category": "InProgress" },
            { "name": "Ready for test", "category": "Proposed" },
            { "name": "Closed", "category": "Completed" },
        ]);
        let answer = match request {
            Request::Types => serde_json::json!({ "value": [
                { "name": "Bug", "states": states },
                { "name": "Task", "states": states },
            ]}),
            Request::Categories => serde_json::json!({ "value": [
                { "referenceName": "Microsoft.TaskCategory", "workItemTypes": [{ "name": "Task" }] },
            ]}),
            Request::OldQuery { .. } => {
                drop(self.hold.lock().expect("lock"));
                let ids: Vec<_> = older
                    .iter()
                    .map(|id| serde_json::json!({ "id": id }))
                    .collect();
                serde_json::json!({ "workItems": ids })
            }
            Request::Query { wiql } => {
                let ids: Vec<_> = items
                    .iter()
                    .filter(|i| !older.contains(&i.0))
                    .filter(|i| i.4 == "Ann" || wiql.contains("EVER"))
                    .map(|i| serde_json::json!({ "id": i.0 }))
                    .collect();
                serde_json::json!({ "workItems": ids })
            }
            Request::Items { ids } | Request::Linked { ids } => {
                let found: Vec<_> = items
                    .iter()
                    .filter(|i| ids.contains(&i.0))
                    .map(|&(id, kind, state, title, who, parent)| {
                        let mut fields = serde_json::json!({
                            "System.TeamProject": "Example",
                            "System.WorkItemType": kind,
                            "System.State": state,
                            "System.Title": title,
                            "System.AssignedTo": { "displayName": who, "id": if who == "Ann" { ANN_ID } else { TESS_ID } },
                            "System.ChangedDate": "2026-12-28T10:00:00Z",
                            "Microsoft.VSTS.Common.StateChangeDate": "2026-12-20T10:00:00Z",
                        });
                        if parent != 0 {
                            fields["System.Parent"] = parent.into();
                        }
                        let mut links: Vec<_> = items
                            .iter()
                            .filter(|child| child.5 == id)
                            .map(|child| serde_json::json!({
                                "rel": "System.LinkTypes.Hierarchy-Forward",
                                "url": format!("https://dev.azure.com/example/_apis/wit/workItems/{}", child.0),
                            }))
                            .collect();
                        links.extend(pulls.iter().filter(|p| p.1 == id).map(|p| serde_json::json!({
                            "rel": "ArtifactLink",
                            "url": format!("vstfs:///Git/PullRequestId/{CODE_ID}%2F{CODE_ID}%2F{}", p.0),
                        })));
                        serde_json::json!({ "id": id, "rev": 2, "fields": fields, "relations": links })
                    })
                    .collect();
                serde_json::json!({ "value": found })
            }
            Request::Updates { .. } => {
                drop(self.hold_item.lock().expect("lock"));
                serde_json::json!({ "value": [{
                    "revisedBy": { "displayName": "Ann", "id": ANN_ID },
                    "fields": {
                        "System.ChangedDate": { "newValue": "2026-12-20T10:00:00Z" },
                        "System.State": { "oldValue": "Active", "newValue": "Ready for test" },
                    },
                }] })
            }
            Request::PullRequests { creator } => {
                assert_eq!(creator, ANN_ID);
                let open: Vec<_> = pulls
                    .iter()
                    .filter(|p| !p.2)
                    .map(|p| {
                        serde_json::json!({
                            "pullRequestId": p.0,
                            "repository": { "id": CODE_ID, "project": { "id": CODE_ID } },
                        })
                    })
                    .collect();
                serde_json::json!({ "value": open })
            }
            Request::ItemsOf { id, .. } => {
                let linked: Vec<_> = pulls
                    .iter()
                    .filter(|p| p.0 == *id)
                    .map(|p| serde_json::json!({ "id": p.1.to_string() }))
                    .collect();
                serde_json::json!({ "value": linked })
            }
            Request::PullRequest { id, .. } => {
                let merged = pulls.iter().any(|p| p.0 == *id && p.2);
                serde_json::json!({
                    "pullRequestId": id,
                    "title": "Split the bill",
                    "status": if merged { "completed" } else { "active" },
                    "creationDate": "2026-12-20T10:00:00Z",
                    "closedDate": merged.then_some("2026-12-21T10:00:00Z"),
                    "createdBy": { "displayName": "Ann", "id": ANN_ID },
                    "targetRefName": "refs/heads/main",
                    "repository": { "name": "Shop front", "project": { "name": "Example" } },
                })
            }
        };
        Ok(answer.to_string())
    }

    fn asked_to_wait(&self) -> u64 {
        let sent = self.sent.lock().expect("lock");
        match sent.last() {
            Some((_, warden_core::devops::Request::PullRequests { .. }, _)) => {
                self.wait_s.swap(0, std::sync::atomic::Ordering::Relaxed)
            }
            _ => 0,
        }
    }
}

/// Stands in for Anthropic's usage endpoint and remembers the tokens it was sent and whether each request asked for the
/// limit resets. As the endpoint, it answers the `cedar_ember` block only when asked.
#[derive(Default)]
pub struct FakeEndpoint {
    pub tokens_seen: Mutex<Vec<String>>,
    pub resets_asked: Mutex<Vec<bool>>,
    pub answer: Mutex<Option<(u16, String)>>,
    /// Each claim of a limit reset: the token, organization id, grant id and request id.
    pub claims: Mutex<Vec<(String, String, String, String)>>,
    /// The claim's answer as Anthropic's status and body; `None`: `{"result": "reset"}`.
    pub claim_answer: Mutex<Option<(u16, String)>>,
    /// Runs once while the next request is in flight.
    #[allow(clippy::type_complexity)]
    pub during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl UsageEndpoint for FakeEndpoint {
    fn fetch(
        &self,
        token: &Secret,
        resets: bool,
    ) -> Result<warden_core::model::Usage, warden_core::model::UsageError> {
        self.tokens_seen
            .lock()
            .expect("lock")
            .push(token.expose().to_owned());
        self.resets_asked.lock().expect("lock").push(resets);
        let during = self.during.lock().expect("lock").take();
        if let Some(during) = during {
            during();
        }
        let (status, body) = self
            .answer
            .lock()
            .expect("lock")
            .clone()
            .unwrap_or((200, CLAUDE_ANSWER.to_owned()));
        let body = if resets { body } else { without_resets(&body) };
        warden_core::claude::read_response(status, body.as_bytes())
    }

    fn use_reset(
        &self,
        token: &Secret,
        organization_id: &str,
        grant_id: &str,
        request_id: &str,
    ) -> Result<(), warden_core::codex_resets::UseRefused> {
        self.claims.lock().expect("lock").push((
            token.expose().to_owned(),
            organization_id.to_owned(),
            grant_id.to_owned(),
            request_id.to_owned(),
        ));
        let (status, body) = self.claim_answer.lock().expect("lock").clone().unwrap_or((
            200,
            r#"{"result": "reset", "resets_left": 0, "cleared": ["five_hour", "seven_day"]}"#
                .to_owned(),
        ));
        warden_core::claude::read_claim_response(status, body.as_bytes())
    }
}

/// The usage answer as it comes without `?cedar_ember=1`: the same, without the limit resets block. A body that is not
/// a JSON object stays as it is.
pub fn without_resets(body: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(serde_json::Value::Object(mut answer)) => {
            answer.remove("cedar_ember");
            serde_json::Value::Object(answer).to_string()
        }
        _ => body.to_owned(),
    }
}

pub struct FakeSignInServer {
    data: PathBuf,
    pub tokens_seen: Mutex<Vec<String>>,
    pub answers: Mutex<
        std::collections::VecDeque<
            Result<warden_core::mainlogin::Renewed, warden_core::mainlogin::RenewalError>,
        >,
    >,
}

impl warden_core::mainlogin::SignInServer for FakeSignInServer {
    fn renew(
        &self,
        token: &Secret,
    ) -> Result<warden_core::mainlogin::Renewed, warden_core::mainlogin::RenewalError> {
        assert!(
            warden_core::store::server_running(&self.data),
            "the renewer must hold the lock"
        );
        self.tokens_seen
            .lock()
            .expect("lock")
            .push(token.expose().to_owned());
        self.answers
            .lock()
            .expect("lock")
            .pop_front()
            .expect("a fake renewal answer must be queued")
    }
}

/// Stands in for ChatGPT's backend: records what each resets request was sent and answers the backend's own body.
#[derive(Default)]
pub struct FakeResetsEndpoint {
    pub seen: Mutex<Vec<(String, String)>>,
    pub answer: Mutex<Option<(u16, String)>>,
    /// Each redeem: the token, account id, credit id and request id.
    pub redeemed: Mutex<Vec<(String, String, String, String)>>,
    /// The redeem's answer as the backend's status and body; `None`: `{"code": "reset"}`.
    pub redeem_answer: Mutex<Option<(u16, String)>>,
    /// Runs once while the next request is in flight.
    #[allow(clippy::type_complexity)]
    pub during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

/// The backend's answer for one available reset.
pub const RESETS_ANSWER: &str = r#"{"credits": [{"id": "credit-1", "reset_type": "codex_rate_limits", "status": "available", "granted_at": "2026-11-01T00:00:00Z", "expires_at": "2099-12-10T22:00:00Z", "title": "Full reset (Weekly + 5 hr)", "description": "Ready to redeem"}], "available_count": 1}"#;

impl warden_core::codex_resets::ResetsEndpoint for FakeResetsEndpoint {
    fn fetch(
        &self,
        token: &Secret,
        account_id: &str,
    ) -> Result<Vec<warden_core::codex_resets::Reset>, String> {
        self.seen
            .lock()
            .expect("lock")
            .push((token.expose().to_owned(), account_id.to_owned()));
        let during = self.during.lock().expect("lock").take();
        if let Some(during) = during {
            during();
        }
        let (status, body) = self
            .answer
            .lock()
            .expect("lock")
            .clone()
            .unwrap_or((200, r#"{"credits": [], "available_count": 0}"#.to_owned()));
        warden_core::codex_resets::read_response(status, body.as_bytes())
    }

    fn redeem(
        &self,
        token: &Secret,
        account_id: &str,
        credit_id: &str,
        request_id: &str,
    ) -> Result<(), warden_core::codex_resets::UseRefused> {
        self.redeemed.lock().expect("lock").push((
            token.expose().to_owned(),
            account_id.to_owned(),
            credit_id.to_owned(),
            request_id.to_owned(),
        ));
        let (status, body) = self
            .redeem_answer
            .lock()
            .expect("lock")
            .clone()
            .unwrap_or((200, r#"{"code": "reset", "windows_reset": 2}"#.to_owned()));
        warden_core::codex_resets::read_redeem_response(status, body.as_bytes())
    }
}

/// Stands in for the changelogs News reads and for the run that picks from them.
pub struct FakeNews {
    /// Each request: its address and the `ETag` sent.
    pub asked: Mutex<Vec<(String, Option<String>)>>,
    /// Each address's text; one that is not here answers `HTTP 404`.
    pub pages: Mutex<std::collections::HashMap<String, String>>,
    /// Each picking run: the CLI, the account's folder, the folder it ran in and its message.
    pub picks: Mutex<Vec<(PathBuf, PathBuf, PathBuf, String)>>,
    pub answer: Mutex<Result<String, String>>,
}

impl Default for FakeNews {
    fn default() -> FakeNews {
        FakeNews {
            asked: Mutex::default(),
            pages: Mutex::default(),
            picks: Mutex::default(),
            answer: Mutex::new(Ok(r#"{"picks":[]}"#.into())),
        }
    }
}

impl FakeNews {
    pub fn page(&self, url: &str, text: &str) {
        self.pages
            .lock()
            .expect("lock")
            .insert(url.to_owned(), text.to_owned());
    }

    /// Claude's changelog with one entry published now, and its page with a summary.
    pub fn claude_entry(&self, name: &str, title: &str, summary: &str) {
        let day = warden_core::time::now_ms().div_euclid(86_400_000);
        let (y, m, d) = warden_core::time::civil_from_days(day);
        let month = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][usize::try_from(m - 1).expect("month")];
        let link = format!("https://claude.com/changelog/{name}");
        self.page(
            warden_core::news::FEEDS[0].url,
            &format!("<rss><channel><item><title>{title}</title><link>{link}</link><pubDate>{d} {month} {y} 00:00:00 GMT</pubDate></item></channel></rss>"),
        );
        self.page(
            &link,
            &format!("<meta name=\"description\" content=\"{summary}\"/>"),
        );
    }
}

impl warden_core::news::NewsSource for FakeNews {
    fn get(
        &self,
        url: &str,
        etag: Option<&str>,
        _max: u64,
    ) -> Result<warden_core::news::Got, String> {
        self.asked
            .lock()
            .expect("lock")
            .push((url.to_owned(), etag.map(str::to_owned)));
        if etag == Some("same") {
            return Ok(warden_core::news::Got::Same);
        }
        let text = self.pages.lock().expect("lock").get(url).cloned();
        Ok(warden_core::news::Got::Text {
            text: text.ok_or("HTTP 404")?,
            etag: Some("same".into()),
        })
    }
}

pub struct Fixture {
    pub home: Dir,
    pub data: Dir,
    pub endpoint: Arc<FakeEndpoint>,
    pub sign_in_server: Arc<FakeSignInServer>,
    pub resets: Arc<FakeResetsEndpoint>,
    pub news: Arc<FakeNews>,
    pub devops: Arc<FakeDevOps>,
    /// Where the DevOps token is kept, apart from Windows' own store.
    pub devops_token: Arc<warden_core::devops::InMemory>,
    pub log: Arc<Mutex<String>>,
    pub sign_ins: Arc<Mutex<Vec<(Provider, PathBuf, PathBuf)>>>,
    /// The `warden` binary the routing hook is written to run; it need not exist unless a test runs the hook.
    pub route_exe: PathBuf,
    /// The Git Bash Claude Code would run hooks in (`CLAUDE_CODE_GIT_BASH_PATH`); `None`: none, so PowerShell.
    pub claude_git_bash: Option<PathBuf>,
}

impl Fixture {
    pub fn new() -> Fixture {
        let data = Dir::new("data");
        let sign_in_server = Arc::new(FakeSignInServer {
            data: data.path().to_owned(),
            tokens_seen: Mutex::new(Vec::new()),
            answers: Mutex::new(std::collections::VecDeque::new()),
        });
        let home = Dir::new("home");
        std::fs::create_dir_all(home.path().join(".claude")).expect("main");
        std::fs::create_dir_all(home.path().join("AppData/Local/AnthropicClaude/app-1.0"))
            .expect("app");
        set_claude_identity(&home.path().join(".claude"), "fixture-main@example.com");
        Fixture {
            route_exe: data.path().join("bin").join("warden.exe"),
            home,
            data,
            endpoint: Arc::new(FakeEndpoint::default()),
            resets: Arc::new(FakeResetsEndpoint::default()),
            news: Arc::new(FakeNews::default()),
            devops: Arc::default(),
            devops_token: Arc::default(),
            sign_in_server,
            log: Arc::new(Mutex::new(String::new())),
            sign_ins: Arc::new(Mutex::new(Vec::new())),
            claude_git_bash: None,
        }
    }

    pub fn env(&self) -> Env {
        let bin = self.home.path().join("bin");
        Env {
            #[cfg(debug_assertions)]
            no_hooks: false,
            home: Some(self.home.path().to_owned()),
            local_app_data: Some(self.home.path().join("AppData/Local")),
            path: vec![bin],
            claude_config_dir: None,
            codex_home: None,
            claude_git_bash: self.claude_git_bash.clone(),
            program_files: Vec::new(),
        }
    }

    pub fn start(&self) -> Running {
        self.start_with(None)
    }

    /// Starts the server as the desktop app does, with its own parts stood in for.
    pub fn start_with(&self, desktop: Option<Arc<dyn Desktop>>) -> Running {
        self.start_with_memory(
            desktop,
            Arc::new(warden_server::procs::SystemMemory::every(MEMORY_EVERY)),
        )
    }

    pub fn start_with_memory(
        &self,
        desktop: Option<Arc<dyn Desktop>>,
        memory: Arc<dyn warden_server::procs::MemorySource>,
    ) -> Running {
        let log = Arc::clone(&self.log);
        let sign_ins = Arc::clone(&self.sign_ins);
        let news = Arc::clone(&self.news);
        let running = start(
            Config {
                data_dir: self.data.path().to_owned(),
                ui_dir: None,
                env: self.env(),
                endpoint: self.endpoint.clone(),
                sign_in_server: self.sign_in_server.clone(),
                resets: self.resets.clone(),
                route_exe: Some(self.route_exe.clone()),
                sign_in: Arc::new(move |p, cli, folder, _done| {
                    sign_ins
                        .lock()
                        .expect("lock")
                        .push((p, cli.to_owned(), folder.to_owned()));
                    Ok(())
                }),
                log: Arc::new(move |line| {
                    let mut l = log.lock().expect("lock");
                    l.push_str(line);
                    l.push('\n');
                }),
                desktop,
                memory,
                news: (
                    self.news.clone(),
                    Arc::new(move |cli, folder, cwd, message, _stopped| {
                        news.picks.lock().expect("lock").push((
                            cli.to_owned(),
                            folder.to_owned(),
                            cwd.to_owned(),
                            message.to_owned(),
                        ));
                        let text = news.answer.lock().expect("lock").clone()?;
                        Ok(warden_core::fallback::PickAnswer {
                            text,
                            tokens: (2_000, 700),
                        })
                    }),
                ),
                devops: (self.devops.clone(), self.devops_token.clone()),
            },
            0,
        )
        .expect("server starts");
        TOKENS
            .lock()
            .expect("lock")
            .insert(running.addr, cookie(&running));
        running
    }

    /// A Claude account folder signed in as `email`, with this access token.
    pub fn claude_folder(&self, name: &str, email: &str, token: &str) -> PathBuf {
        let folder = self.home.path().join(name);
        std::fs::create_dir_all(&folder).expect("mkdir");
        write(
            &folder.join(".credentials.json"),
            &format!(
                r#"{{"claudeAiOauth": {{"accessToken": "{token}", "refreshToken": "{token}-refresh", "expiresAt": 9999999999999, "scopes": ["user:inference"], "subscriptionType": "team"}}}}"#
            ),
        );
        set_claude_identity(&folder, email);
        folder
    }

    /// Warden's own made-up main sign-in. Never an account folder.
    pub fn main_sign_in(&self, email: &str, access: &str, refresh: &str, expires: i64) -> PathBuf {
        let folder = warden_core::mainlogin::folder(self.data.path());
        std::fs::create_dir_all(&folder).expect("own folder");
        set_claude_identity(&folder, email);
        write(
            &folder.join(".credentials.json"),
            &serde_json::json!({"claudeAiOauth": {
                "accessToken": access, "refreshToken": refresh, "expiresAt": expires
            }})
            .to_string(),
        );
        folder
    }

    /// A Codex account folder signed in as `email`, with this access token in its login file.
    pub fn codex_folder(&self, name: &str, email: &str, token: &str) -> PathBuf {
        let folder = self.home.path().join(name);
        std::fs::create_dir_all(folder.join("sessions")).expect("mkdir");
        set_codex_identity(&folder, email, token);
        folder
    }

    pub fn log_text(&self) -> String {
        self.log.lock().expect("lock").clone()
    }
}

/// Sends a hook event as `warden event` does: its JSON cut down to what the hook keeps, over the pipe to the server
/// whose data folder this is. Whether the server took it (it answers once the event is applied, known account or
/// not).
pub fn hook_event(data_dir: &Path, account: &str, event: &serde_json::Value) -> bool {
    let Some(event) = warden_core::pipe::HookEvent::from_hook_input(event.to_string().as_bytes())
    else {
        return false;
    };
    warden_core::pipe::send(
        data_dir,
        &warden_core::pipe::Message {
            account: account.to_owned(),
            event,
        },
    )
    .is_ok()
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, text).expect("write");
}

pub fn claude_identity_file(folder: &Path) -> PathBuf {
    // Fixture homes own their .claude default folder; all other names use CLAUDE_CONFIG_DIR.
    let home = folder.parent().expect("fixture home");
    warden_core::claude::settings_file(folder, Some(home))
}

pub fn set_claude_identity(folder: &Path, email: &str) {
    write(
        &claude_identity_file(folder),
        &format!(
            r#"{{"numStartups": 4, "oauthAccount": {{"accountUuid": "acc-{email}", "emailAddress": "{email}", "organizationUuid": "org-acme", "organizationName": "Acme", "displayName": "Someone"}}}}"#
        ),
    );
}

fn b64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | (u32::from(b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
        }
    }
    out
}

pub fn set_codex_identity(folder: &Path, email: &str, token: &str) {
    set_codex_plan(folder, email, token, None);
}

pub fn set_codex_plan(folder: &Path, email: &str, token: &str, plan: Option<&str>) {
    let plan = serde_json::to_string(&plan).expect("fixture plan");
    let claims = format!(
        r#"{{"email": "{email}", "https://api.openai.com/auth": {{"chatgpt_account_id": "ws-{email}", "chatgpt_plan_type": {plan}, "organizations": [{{"id": "org-1", "title": "Acme", "is_default": true}}]}}}}"#
    );
    let jwt = format!(
        "{}.{}.signature",
        b64(br#"{"alg":"RS256"}"#),
        b64(claims.as_bytes())
    );
    write(
        &folder.join("auth.json"),
        &format!(
            r#"{{"OPENAI_API_KEY": null, "tokens": {{"id_token": "{jwt}", "access_token": "{token}", "refresh_token": "{token}-refresh", "account_id": "ws-1"}}, "last_refresh": "2026-11-01T00:00:00Z"}}"#
        ),
    );
}

/// A `token_count` event as Codex writes it to its session log.
pub fn codex_token_count(ts: &str, five: f64, week: f64) -> String {
    format!(
        r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":null,"rate_limits":{{"primary":{{"used_percent":{five},"window_minutes":300,"resets_at":1794060000}},"secondary":{{"used_percent":{week},"window_minutes":10080,"resets_at":1794400000}}}}}}}}"#
    )
}

pub struct Reply {
    pub status: u16,
    /// The status line and headers, as sent.
    pub head: String,
    pub body: String,
}

impl Reply {
    /// A header's value (the first one with this name, case ignored).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
        })
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("JSON body")
    }
}

/// Sends one HTTP request with exactly these headers (no Host unless given) and reads the whole answer.
pub fn raw(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Reply {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        ));
    }
    req.push_str("\r\n");
    if let Some(b) = body {
        req.push_str(b);
    }
    stream.write_all(req.as_bytes()).expect("send");
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .map(|(h, b)| (h.to_owned(), b.to_owned()))
        .unwrap_or_default();
    Reply { status, head, body }
}

/// Each running test server's `Cookie` header with its token, so [`call`] can send it.
static TOKENS: Mutex<std::collections::BTreeMap<SocketAddr, String>> =
    Mutex::new(std::collections::BTreeMap::new());

/// The `Cookie` header the app's own page sends once it has traded the server's token for its cookie.
pub fn cookie(running: &Running) -> String {
    format!("{}={}", running.token.cookie_name(), running.token.value())
}

/// A request as the app's own page sends it, with the token's cookie.
pub fn call(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> Reply {
    let host = format!("127.0.0.1:{}", addr.port());
    let cookie = TOKENS
        .lock()
        .expect("lock")
        .get(&addr)
        .cloned()
        .expect("a server this test started");
    raw(
        addr,
        method,
        path,
        &[("Host", &host), ("Cookie", &cookie)],
        body,
    )
}

/// Polls `f` until it holds (for the file watcher and the background threads). The limit is on the clock, not the
/// number of tries, and generous, so a machine busy with a parallel build only makes the wait longer.
pub fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl FakeEndpoint {
    /// Waits until the background usage reads (adding an account wakes the usage loop) are done and none is asked
    /// for, then returns how many calls the endpoint has seen, so a test can count only the calls that follow.
    pub fn settled_calls(&self, server: &Running) -> usize {
        eventually("the background usage reads to finish", || {
            server.app.usage_idle()
        });
        self.tokens_seen.lock().expect("lock").len()
    }

    /// The tokens the endpoint was sent after the first `from` calls.
    pub fn tokens_since(&self, from: usize) -> Vec<String> {
        self.tokens_seen.lock().expect("lock")[from..].to_vec()
    }
}

/// Which part a copy of the test binary plays in a stand-in CLI tree (the environment variable naming it).
const HELPER_ROLE: &str = "WARDEN_TEST_HELPER";
/// The test the copies run: each test file that starts a stand-in tree has `#[test] fn memory_helper()` calling
/// [`memory_helper`].
const HELPER_TEST: &str = "memory_helper";

/// A stand-in session's CLI tree, made of copies of this test binary: `<dir>/claude.exe` (the CLI), and under it
/// `<dir>/helper.exe`, which holds a known amount of memory and sends the session's `SessionStart` over the pipe as a
/// hook would (so Warden finds the CLI above it). The CLI exits when told ([`StandIn::end_cli`]); the helper outlives
/// it until told ([`StandIn::end_helper`]) or after two minutes.
pub struct StandIn {
    dir: PathBuf,
    cli: std::process::Child,
    pub helper_pid: u32,
}

pub struct StandInSpec<'a> {
    pub folder: &'a Path,
    pub data_dir: &'a Path,
    pub account: &'a str,
    pub session_id: &'a str,
    pub cwd: &'a Path,
    pub mib: u64,
    /// More words on the processes' command line, and one more variable in their environment (canaries).
    pub extra_arg: &'a str,
    pub extra_env: &'a str,
    /// The session's transcript, sent with its SessionStart.
    pub transcript: Option<&'a Path>,
}

impl StandIn {
    pub fn start(spec: &StandInSpec) -> StandIn {
        let me = std::env::current_exe().expect("the test binary");
        std::fs::create_dir_all(spec.folder).expect("mkdir");
        let cli = spec.folder.join("claude.exe");
        let helper = spec.folder.join("helper.exe");
        std::fs::copy(&me, &cli).expect("copy the CLI");
        std::fs::copy(&me, &helper).expect("copy the helper");
        let child = std::process::Command::new(&cli)
            .args([HELPER_TEST, "--exact", "--nocapture", "--test-threads=1"])
            .args((!spec.extra_arg.is_empty()).then_some(spec.extra_arg))
            .env(HELPER_ROLE, "cli")
            .env("WARDEN_TEST_HELPER_EXE", &helper)
            .env("WARDEN_TEST_DIR", spec.folder)
            .env("WARDEN_TEST_DATA", spec.data_dir)
            .env("WARDEN_TEST_ACCOUNT", spec.account)
            .env("WARDEN_TEST_SESSION", spec.session_id)
            .env("WARDEN_TEST_CWD", spec.cwd)
            .env("WARDEN_TEST_MIB", spec.mib.to_string())
            .env("WARDEN_TEST_CANARY", spec.extra_env)
            .env(
                "WARDEN_TEST_TRANSCRIPT",
                spec.transcript.unwrap_or(Path::new("")),
            )
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the stand-in CLI starts");
        let held = spec.folder.join("held");
        let mut helper_pid = 0;
        eventually("the helper to hold its memory and report", || {
            helper_pid = std::fs::read_to_string(&held)
                .ok()
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0);
            helper_pid != 0
        });
        StandIn {
            dir: spec.folder.to_owned(),
            cli: child,
            helper_pid,
        }
    }

    pub fn cli_pid(&self) -> u32 {
        self.cli.id()
    }

    /// The CLI exits; the helper keeps running.
    pub fn end_cli(&mut self) {
        write(&self.dir.join("stop-cli"), "");
        let _ = self.cli.wait();
    }

    pub fn end_helper(&self) {
        write(&self.dir.join("stop-helper"), "");
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.end_helper();
        write(&self.dir.join("stop-cli"), "");
        let _ = self.cli.wait();
    }
}

/// Waits until `<dir>/<name>` exists, at most two minutes.
fn wait_for_file(dir: &Path, name: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while !dir.join(name).exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The part a copy of the test binary plays in a [`StandIn`] tree; nothing in a normal test run.
pub fn memory_helper() {
    let Ok(role) = std::env::var(HELPER_ROLE) else {
        return;
    };
    let var = |name: &str| std::env::var(name).expect(name);
    let dir = PathBuf::from(var("WARDEN_TEST_DIR"));
    match role.as_str() {
        "cli" => {
            let mut helper = std::process::Command::new(var("WARDEN_TEST_HELPER_EXE"));
            helper
                .args(std::env::args_os().skip(1))
                .env(HELPER_ROLE, "helper")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            // Never waited for: the helper is meant to outlive this stand-in CLI (Windows keeps no zombies).
            let helper = helper.spawn().expect("the helper starts");
            wait_for_file(&dir, "stop-cli");
            drop(helper);
        }
        "helper" => {
            let mib: usize = var("WARDEN_TEST_MIB").parse().expect("MiB");
            // Committed but never touched: it counts in private memory (what Warden reads), not in the working set,
            // so a reading of the working set would fall short.
            let held: Vec<u8> = Vec::with_capacity(mib * 1024 * 1024);
            std::hint::black_box(&held);
            let event = serde_json::json!({
                "session_id": var("WARDEN_TEST_SESSION"),
                "hook_event_name": "SessionStart",
                "cwd": var("WARDEN_TEST_CWD"),
                "transcript_path": std::env::var("WARDEN_TEST_TRANSCRIPT").ok().filter(|t| !t.is_empty()),
            });
            assert!(hook_event(
                Path::new(&var("WARDEN_TEST_DATA")),
                &var("WARDEN_TEST_ACCOUNT"),
                &event
            ));
            write(&dir.join("held"), &std::process::id().to_string());
            wait_for_file(&dir, "stop-helper");
            std::hint::black_box(&held);
        }
        other => panic!("unknown helper role {other}"),
    }
}

/// Today's memory, as the API answers it.
pub fn memory_today(addr: SocketAddr) -> serde_json::Value {
    let today = warden_core::memory::today(warden_core::time::now_ms());
    let reply = call(addr, "GET", &format!("/api/memory/day?date={today}"), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()
}

/// A series' value in the latest minute of a day's answer (KiB), found by its kind and session.
pub fn memory_now(day: &serde_json::Value, kind: &str, session: &str) -> Option<u64> {
    let n = day["series"]
        .as_array()?
        .iter()
        .find(|s| s["kind"] == kind && s["sessionId"] == session)?["series"]
        .as_u64()?;
    day["minutes"].as_array()?.last()?["s"]
        .as_array()?
        .iter()
        .find(|p| p[0].as_u64() == Some(n))?[1]
        .as_u64()
}
