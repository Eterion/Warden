//! The demo server: the real local server on a throwaway data folder and home folder, with a stand-in for
//! Anthropic's usage endpoint that answers from files. `npm run demo` (checks/demo.ts) builds and starts it, makes the
//! made-up accounts and feeds it activity. An example, so it is never part of a normal start or a release.
//!
//! ```text
//! demo --port <port> --data-dir <folder> --home <folder> --usage-dir <folder> --ui-dir <folder> [--route-exe <file>]
//!      [--real-memory-every-ms <ms>]
//! ```
//!
//! The stand-in endpoint answers a token's request with `<usage-dir>/<token>.json` (as Anthropic's body, its limit
//! resets block only when the request asks for it), or 401 when there is no such file; the stand-in for ChatGPT's
//! backend answers a Codex account's banked resets with `<usage-dir>/<token>.resets.json` (as the backend's body), or
//! none. Using a limit reset in the app answers success after about a second (Claude's claim and Codex's redeem alike),
//! and the stand-ins remember it until the demo stops: a used reset no longer comes back in their answers, and starting
//! the demo again brings it back. News comes from made-up changelogs and a made-up pick, checked once at start. Nothing
//! leaves this computer, and no program is started: the CLIs on the demo's PATH (the home's `bin`) are stand-ins the
//! driver writes, and the sign-in only prints.
//!
//! Memory comes from made-up processes (each hooked session a made-up CLI of its own with three processes under it,
//! one beside the demo for its window), and a few made-up past days are written to the data folder at start: no real
//! process is read. Only the budgets pass
//! `--real-memory-every-ms`, to measure what sampling this computer costs with a stand-in tree they start themselves.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use warden_core::claude::UsageEndpoint;
use warden_core::detect::Env;
use warden_core::memory;
use warden_core::secret::Secret;
use warden_core::time::now_ms;
use warden_server::{Config, start};

/// How long the stand-ins take to answer a use of a reset, so the app's busy state shows.
const USE_TAKES: Duration = Duration::from_millis(1000);

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

/// Between 0 and 1, going up and down once every `period` (in the same unit as `t`).
fn wave(t: f64, period: f64, phase: f64) -> f64 {
    ((t / period + phase) * std::f64::consts::TAU).sin() * 0.5 + 0.5
}

/// Stands in for this computer's processes, so the demo reads no real one: each session's CLI gets three made-up
/// processes under it and Warden one made-up window process, each holding memory that rises and falls over a few
/// minutes; the computer has 32 GB.
struct MadeUpMemory {
    started: std::time::Instant,
}

impl MadeUpMemory {
    fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// A made-up process id under a real one, apart from the small ids Windows gives.
    fn child(root: u32, k: u32) -> u32 {
        0x8000_0000 | (root.wrapping_mul(8).wrapping_add(k) & 0x7FFF_FFFF)
    }

    fn private(&self, pid: u32) -> u64 {
        let base = 40 + u64::from(pid.wrapping_mul(2_654_435_761) >> 24);
        let phase = f64::from(pid % 97) / 97.0;
        let swing = wave(self.seconds(), 240.0, phase) * 200.0;
        (base + swing as u64) * MIB
    }
}

impl warden_server::procs::MemorySource for MadeUpMemory {
    /// Every made-up session gets its own made-up CLI: the demo driver sends all their events from one process.
    fn stand_in_cli(
        &self,
        provider: warden_core::model::Provider,
        session_id: &str,
    ) -> Option<u32> {
        let mut hash: u32 = 2_166_136_261;
        for b in format!("{provider:?}/{session_id}").bytes() {
            hash = (hash ^ u32::from(b)).wrapping_mul(16_777_619);
        }
        Some(0x4000_0000 | (hash & 0x3FFF_FFFF))
    }

    fn computer(&self) -> Option<(u64, u64)> {
        let used = 14 * GIB + (wave(self.seconds(), 600.0, 0.0) * 4.0 * GIB as f64) as u64;
        Some((32 * GIB, 32 * GIB - used))
    }

    fn processes(
        &self,
        roots: &[u32],
        own: u32,
        pick: &mut dyn FnMut(&[memory::Proc]) -> Vec<u32>,
    ) -> Vec<memory::Proc> {
        let proc = |pid, parent| memory::Proc {
            pid,
            parent,
            started: if parent.is_some() { 2 } else { 1 },
            private: None,
        };
        let mut list = Vec::new();
        for &root in roots {
            list.push(proc(root, None));
            for k in 0..3 {
                list.push(proc(MadeUpMemory::child(root, k), Some(root)));
            }
        }
        list.push(proc(own, None));
        list.push(proc(MadeUpMemory::child(own, 0), Some(own)));
        let wanted: std::collections::HashSet<u32> = pick(&list).into_iter().collect();
        for p in &mut list {
            if wanted.contains(&p.pid) {
                p.private = Some(self.private(p.pid));
            }
        }
        list
    }
}

/// A few made-up past days of memory (yesterday, the day before, and four days ago), so the Memory page has days to
/// show. Each a working day from 08:00 to 17:30 with Warden closed over lunch. A day already there is left as it is.
fn made_up_days(data_dir: &std::path::Path) {
    use memory::{Day, Kind, Minute, Series, SeriesInfo};
    let today = warden_core::time::parse_date(&memory::today(now_ms())).unwrap_or(0);
    let series = |n: u16,
                  kind: Kind,
                  provider,
                  account: Option<(&str, &str)>,
                  session: Option<(&str, &str)>| Series {
        series: n,
        info: SeriesInfo {
            kind,
            provider,
            account_id: account.map(|a| a.0.to_owned()),
            account: account.map(|a| a.1.to_owned()),
            session_id: session.map(|s| s.0.to_owned()),
            parent_session_id: (n == 3).then(|| "demo-past-main-1".to_owned()),
            name: session.map(|s| s.1.to_owned()),
            project: session.map(|_| "Warden".to_owned()),
        },
    };
    let claude = Some(warden_core::model::Provider::Claude);
    let codex = Some(warden_core::model::Provider::Codex);
    let all = [
        series(
            1,
            Kind::Session,
            claude,
            Some(("main", "Main")),
            Some(("demo-past-main-1", "Fix the login page")),
        ),
        series(
            2,
            Kind::Session,
            claude,
            Some(("main", "Main")),
            Some(("demo-past-main-2", "Memory monitoring")),
        ),
        series(
            3,
            Kind::Session,
            claude,
            Some(("a2", "Second")),
            Some(("demo-past-run-1", "Review the API")),
        ),
        series(
            4,
            Kind::Session,
            claude,
            Some(("a1", "Work")),
            Some(("demo-past-work-1", "Payroll export")),
        ),
        series(
            5,
            Kind::Session,
            codex,
            Some(("a3", "Codex")),
            Some(("demo-past-codex-1", "Tidy the checks")),
        ),
        series(
            6,
            Kind::Left,
            claude,
            Some(("a1", "Work")),
            Some(("demo-past-work-1", "Payroll export")),
        ),
        series(7, Kind::Warden, None, None, None),
        series(
            8,
            Kind::OtherSignIn,
            codex,
            None,
            Some(("demo-past-other-1", "Check the build")),
        ),
    ];
    let dir = data_dir.join(memory::DIR);
    for back in [1, 2, 4] {
        let mut minutes = Vec::new();
        for m in (8 * 60)..(17 * 60 + 30) {
            if (12 * 60..12 * 60 + 40).contains(&m) {
                continue;
            }
            let t = f64::from(m) + f64::from(back) * 37.0;
            // Each series runs part of the day, its memory going up and down.
            let runs: [(u16, u16, u16, f64); 8] = [
                (1, 8 * 60, 11 * 60, 900.0),
                (2, 10 * 60 + 15, 17 * 60 + 30, 1400.0),
                (3, 9 * 60 + 30, 10 * 60 + 45, 700.0),
                (4, 10 * 60, 16 * 60, 600.0),
                (5, 14 * 60, 15 * 60 + 20, 500.0),
                (6, 16 * 60, 17 * 60 + 30, 350.0),
                (7, 8 * 60, 17 * 60 + 30, 12.0),
                (8, 13 * 60 + 30, 15 * 60, 550.0),
            ];
            let mut s = Vec::new();
            for (n, from, to, peak) in runs {
                if (from..to).contains(&m) {
                    let mib = peak
                        * (0.35 + 0.65 * wave(t, 47.0 + f64::from(n) * 11.0, f64::from(n) / 7.0));
                    s.push((n, (mib * 1024.0) as u32));
                }
            }
            let sum = s.iter().filter(|(n, _)| *n != 7).map(|(_, kib)| kib).sum();
            let used = 13.0 + 3.0 * wave(t, 180.0, 0.2) + f64::from(sum) / 1024.0 / 1024.0;
            minutes.push(Minute {
                m,
                total: 32 * 1024 * 1024,
                used: (used * 1024.0 * 1024.0) as u32,
                sum,
                s,
            });
        }
        let used: std::collections::HashSet<u16> = minutes
            .iter()
            .flat_map(|m| m.s.iter().map(|(n, _)| *n))
            .collect();
        let day = Day {
            series: all
                .iter()
                .filter(|s| used.contains(&s.series))
                .cloned()
                .collect(),
            minutes,
        };
        let date = warden_core::time::date_text(today - i64::from(back));
        if let Err(e) = memory::write_day(&dir, &date, &day)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            eprintln!("demo: could not write the made-up memory day {date}: {e}");
        }
    }
}

/// The answer file's name for a token: its plain characters only.
fn file_name(token: &Secret) -> String {
    token
        .expose()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

/// Stands in for Anthropic's usage endpoint: the answer for each token is a file the demo driver writes. Each claimed
/// limit reset is remembered per token and grant, and taken off that grant's resets left in later answers.
struct DemoUsageEndpoint {
    dir: PathBuf,
    claimed: Mutex<HashMap<(String, String), u64>>,
}

/// Stands in for ChatGPT's backend: a Codex account's banked resets are a file the demo driver writes. Each redeemed
/// credit is remembered per token and shows as redeemed in later answers.
struct DemoResetsEndpoint {
    dir: PathBuf,
    redeemed: Mutex<Vec<(String, String)>>,
}

impl warden_core::codex_resets::ResetsEndpoint for DemoResetsEndpoint {
    fn fetch(
        &self,
        token: &Secret,
        _account_id: &str,
    ) -> Result<Vec<warden_core::codex_resets::Reset>, String> {
        let name = file_name(token);
        let body = std::fs::read_to_string(self.dir.join(format!("{name}.resets.json")))
            .unwrap_or_else(|_| r#"{"credits": []}"#.to_owned());
        // Redeemed in this run: no longer available.
        let redeemed = self.redeemed.lock().expect("lock").clone();
        let body = match serde_json::from_str::<serde_json::Value>(&body) {
            Ok(mut answer) => {
                if let Some(credits) = answer["credits"].as_array_mut() {
                    for credit in credits {
                        let id = credit["id"].as_str().unwrap_or_default().to_owned();
                        if redeemed.contains(&(name.clone(), id)) {
                            credit["status"] = "redeemed".into();
                        }
                    }
                }
                answer.to_string()
            }
            Err(_) => body,
        };
        warden_core::codex_resets::read_response(200, body.as_bytes())
    }

    fn redeem(
        &self,
        token: &Secret,
        _account_id: &str,
        credit_id: &str,
        request_id: &str,
    ) -> Result<(), warden_core::codex_resets::UseRefused> {
        warden_core::codex_resets::check_redeem_ids(credit_id, request_id)?;
        std::thread::sleep(USE_TAKES);
        self.redeemed
            .lock()
            .expect("lock")
            .push((file_name(token), credit_id.to_owned()));
        warden_core::codex_resets::read_redeem_response(
            200,
            r#"{"code": "reset", "windows_reset": 2}"#.as_bytes(),
        )
    }
}

struct DemoSignInServer;
impl warden_core::mainlogin::SignInServer for DemoSignInServer {
    fn renew(
        &self,
        token: &Secret,
    ) -> Result<warden_core::mainlogin::Renewed, warden_core::mainlogin::RenewalError> {
        Ok(warden_core::mainlogin::Renewed {
            access_token: token
                .expose()
                .trim_end_matches("-refresh")
                .to_owned()
                .into(),
            refresh_token: None,
            expires_in: 28_800,
        })
    }
}

impl UsageEndpoint for DemoUsageEndpoint {
    fn fetch(
        &self,
        token: &Secret,
        resets: bool,
    ) -> Result<warden_core::model::Usage, warden_core::model::UsageError> {
        let name = file_name(token);
        match std::fs::read_to_string(self.dir.join(format!("{name}.json"))) {
            Ok(body) => {
                // As the endpoint: the limit resets block only when the request asks for it, each grant's resets
                // left less those claimed in this run.
                let claimed = self.claimed.lock().expect("lock").clone();
                let body = match serde_json::from_str::<serde_json::Value>(&body) {
                    Ok(serde_json::Value::Object(mut answer)) if !resets => {
                        answer.remove("cedar_ember");
                        serde_json::Value::Object(answer).to_string()
                    }
                    Ok(mut answer) => {
                        if let Some(grants) = answer["cedar_ember"]["grants"].as_array_mut() {
                            for grant in grants {
                                let id = grant["id"].as_str().unwrap_or_default().to_owned();
                                let used = claimed.get(&(name.clone(), id)).copied().unwrap_or(0);
                                let left = grant["resets_left"].as_u64().unwrap_or(0);
                                grant["resets_left"] = left.saturating_sub(used).into();
                            }
                        }
                        answer.to_string()
                    }
                    Err(_) => body,
                };
                warden_core::claude::read_response(200, body.as_bytes())
            }
            Err(_) => warden_core::claude::read_response(401, std::io::empty()),
        }
    }

    fn use_reset(
        &self,
        token: &Secret,
        organization_id: &str,
        grant_id: &str,
        request_id: &str,
    ) -> Result<(), warden_core::codex_resets::UseRefused> {
        warden_core::claude::check_claim_ids(organization_id, grant_id, request_id)?;
        std::thread::sleep(USE_TAKES);
        *self
            .claimed
            .lock()
            .expect("lock")
            .entry((file_name(token), grant_id.to_owned()))
            .or_default() += 1;
        warden_core::claude::read_claim_response(
            200,
            r#"{"result": "reset", "reason": null, "resets_left": 0, "cleared": ["five_hour", "seven_day"]}"#
                .as_bytes(),
        )
    }
}

struct Args {
    port: u16,
    data_dir: PathBuf,
    home: PathBuf,
    usage_dir: PathBuf,
    ui_dir: PathBuf,
    route_exe: Option<PathBuf>,
    /// Sample this computer's memory at this interval (ms) in place of the made-up processes: the budgets only.
    real_memory_every_ms: Option<u64>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut port = None;
    let mut real_memory_every_ms = None;
    let (mut data_dir, mut home, mut usage_dir, mut ui_dir, mut route_exe) =
        (None, None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = it.next().cloned().ok_or(format!("{a} needs a value"))?;
        match a.as_str() {
            "--port" => port = Some(value.parse().map_err(|_| "--port needs a number")?),
            "--data-dir" => data_dir = Some(PathBuf::from(value)),
            "--home" => home = Some(PathBuf::from(value)),
            "--usage-dir" => usage_dir = Some(PathBuf::from(value)),
            "--ui-dir" => ui_dir = Some(PathBuf::from(value)),
            "--route-exe" => route_exe = Some(PathBuf::from(value)),
            "--real-memory-every-ms" => {
                real_memory_every_ms = Some(
                    value
                        .parse()
                        .map_err(|_| "--real-memory-every-ms needs a number")?,
                );
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let need = |v: Option<PathBuf>, name: &str| v.ok_or(format!("{name} is needed"));
    Ok(Args {
        port: port.ok_or("--port is needed")?,
        data_dir: need(data_dir, "--data-dir")?,
        home: need(home, "--home")?,
        usage_dir: need(usage_dir, "--usage-dir")?,
        ui_dir: need(ui_dir, "--ui-dir")?,
        route_exe,
        real_memory_every_ms,
    })
}

/// Stands in for the changelogs News reads: a few made-up entries of the last days, each on its own changelog.
struct DemoChangelogs;

/// A made-up entry: its changelog, its name there, how many days ago, its title and its text.
const DEMO_NEWS: [(&str, &str, i64, &str, &str); 8] = [
    (
        "codex-cli",
        "rust-v1.4.0",
        0,
        "1.4.0",
        "In Codex's own changelog too.",
    ),
    (
        "codex",
        "github-release-1",
        0,
        "Codex CLI Release: 1.4.0",
        "<h2>New Features</h2><ul><li>Set the effort of a single run with <code>--effort low</code>, <code>medium</code> or <code>high</code> in <code>codex exec</code> and <code>codex review</code>, so that a quick check costs less than a full review.</li><li>Open settings while a turn is running.</li></ul>",
    ),
    (
        "claude",
        "effort-starts-over",
        1,
        "Your effort level starts over on the new models",
        "The new models start at medium effort, whatever you set for the ones before.",
    ),
    (
        "claude",
        "auto-mode-needs-an-update",
        2,
        "Auto mode soon needs a newer Claude Code",
        "In 30 days auto mode stops in versions older than 3.2.0, in the CLI and in scripts.",
    ),
    (
        "claude-code",
        "v3.2.1",
        2,
        "v3.2.1",
        "<ul><li>Added <code>/changelog</code>, which lists what changed since your last update</li><li>Changed how many subagents a session can run at once from 20 to 64; set <code>CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS</code> for your own limit</li><li>Fixed a crash</li></ul>",
    ),
    (
        "claude",
        "projects-message-each-other",
        3,
        "Projects can message each other",
        "One project can now send a message to another of yours.",
    ),
    (
        "claude",
        "api-keys-in-the-console",
        4,
        "API keys move in the Console",
        "Keys are now under Settings.",
    ),
    (
        "codex",
        "one-allowance",
        6,
        "One allowance for chat and Codex",
        "<p>Messages in the app now use up the same limit as Codex.</p>",
    ),
];

impl warden_core::news::NewsSource for DemoChangelogs {
    fn get(
        &self,
        url: &str,
        _etag: Option<&str>,
        _max: u64,
    ) -> Result<warden_core::news::Got, String> {
        // A moment, so the page's busy state shows.
        std::thread::sleep(Duration::from_millis(300));
        let text = match warden_core::news::FEEDS.iter().find(|f| f.url == url) {
            Some(feed) => DEMO_NEWS
                .iter()
                .filter(|e| e.0 == feed.id)
                .map(|&(_, name, ago, title, text)| demo_entry(feed.id, name, ago, title, text))
                .collect(),
            None => DEMO_NEWS
                .iter()
                .find(|e| url.ends_with(e.1))
                .map(|e| format!("<meta name=\"description\" content=\"{}\"/>", e.4))
                .ok_or("HTTP 404")?,
        };
        Ok(warden_core::news::Got::Text { text, etag: None })
    }
}

/// A made-up entry as its feed has it.
fn demo_entry(feed: &str, name: &str, ago: i64, title: &str, text: &str) -> String {
    let day = warden_core::time::parse_date(&memory::today(now_ms())).unwrap_or(0) - ago;
    let (y, m, d) = warden_core::time::civil_from_days(day);
    if feed == "claude-code" || feed == "codex-cli" {
        let text = text.replace('<', "&lt;").replace('>', "&gt;");
        return format!(
            "<entry><title>{title}</title><updated>{y}-{m:02}-{d:02}T00:00:00Z</updated><link href=\"/{name}\"/><content type=\"html\">{text}</content></entry>"
        );
    }
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][usize::try_from(m - 1).unwrap_or(0)];
    let content = if feed == "codex" {
        format!("<content:encoded><![CDATA[{text}]]></content:encoded>")
    } else {
        String::new()
    };
    format!(
        "<item><title>{title}</title><link>/#/{name}</link><pubDate>{d} {month} {y} 00:00:00 GMT</pubDate>{content}</item>"
    )
}

/// Stands in for the run that picks News: a made-up answer about the made-up entries, numbered as its message has them.
fn demo_pick(message: &str) -> String {
    let n = |title: &str| {
        message
            .lines()
            .find(|l| l.starts_with('[') && l.ends_with(title))
            .and_then(|l| l[1..].split(']').next()?.parse::<usize>().ok())
            .unwrap_or(0)
    };
    let by = memory::today(now_ms() + 28 * 24 * 60 * 60 * 1000);
    let (codex, effort, auto, code, projects, one) = (
        n("Codex CLI 1.4.0"),
        n("on the new models"),
        n("a newer Claude Code"),
        n("Claude Code 3.2.1"),
        n("message each other"),
        n("chat and Codex"),
    );
    serde_json::json!({
        "picks": [
            { "n": auto, "title": "Update Claude Code to keep auto mode", "text": "Auto mode stops in versions older than 3.2.0, in delegated runs too.", "by": by },
            { "n": codex, "title": "Set the effort for a single Codex run", "text": "codex exec and codex review now take the effort as an option, so a quick check can cost less than a full review.", "command": "codex exec --effort low" },
            { "n": effort, "title": "Your saved effort level starts over", "text": "The new models start at medium. The level you saved before does not carry over, so set it again." },
            { "n": code, "title": "One session can now run 64 subagents at once", "text": "The limit was 20. Set your own if big fan-outs fill the memory.", "command": "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS" }
        ],
        "also": [
            { "n": projects, "title": "Projects can now message each other" },
            { "n": one, "title": "Chat and Codex share one allowance" }
        ],
        "tips": [
            { "n": code, "title": "/changelog", "text": "Lists what changed in Claude Code since your last update.", "command": "/changelog" },
            { "n": codex, "title": "Settings while a turn is running", "text": "Codex opens them without stopping the turn." }
        ]
    })
    .to_string()
}

/// Handed on long ago, and not changed for more than half a year.
const DEMO_OLDER: u32 = 4031;

/// Made-up work items: id, type, state, title, assignee ("Ada" is the demo's user), parent, and how many hours ago its
/// state and anything in it last changed.
type DemoItem = (
    u32,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u32,
    i64,
    i64,
);
const DEMO_ITEMS: &[DemoItem] = &[
    (
        DEMO_OLDER,
        "Bug",
        "Ready for test",
        "The clock on the receipt is an hour off",
        "Tess Lund",
        0,
        24 * 230,
        24 * 215,
    ),
    // What others planned: it holds the user's items, and nobody hands it on.
    (
        4090,
        "Release",
        "New",
        "January maintenance release",
        "Milan Ode",
        0,
        300,
        90,
    ),
    (
        4091,
        "Release",
        "Active",
        "December maintenance release",
        "Milan Ode",
        0,
        700,
        60,
    ),
    (
        4095,
        "Feature",
        "Active",
        "A clearer order screen for waiters",
        "Milan Ode",
        0,
        600,
        200,
    ),
    (
        4118,
        "Task",
        "Active",
        "Write the release notes",
        "Ada Berg",
        4090,
        70,
        70,
    ),
    (
        4104,
        "User Story",
        "Development in Progress",
        "Take the deposit with the booking form",
        "Ada Berg",
        4101,
        26,
        26,
    ),
    (
        41041,
        "Task",
        "Active",
        "Card field and its messages",
        "Ada Berg",
        4104,
        26,
        26,
    ),
    (
        41042,
        "Task",
        "New",
        "Test on a phone",
        "Ada Berg",
        4104,
        40,
        40,
    ),
    (
        4105,
        "User Story",
        "Ready for test",
        "Give the deposit back when a guest cancels in time",
        "Tess Lund",
        4101,
        50,
        50,
    ),
    (
        4106,
        "User Story",
        "New",
        "Say in the email that the deposit is paid",
        "Ada Berg",
        4101,
        90,
        90,
    ),
    (
        4119,
        "Support",
        "Active",
        "Move the old bookings of the riverside restaurant",
        "Ada Berg",
        0,
        8,
        8,
    ),
    (
        4101,
        "Feature",
        "In Discovery",
        "Let guests pay a deposit when they book a table",
        "Ada Berg",
        4090,
        50,
        3,
    ),
    (
        4102,
        "Feature",
        "Ready for Development",
        "Show the kitchen how long each order has waited",
        "Milan Ode",
        0,
        130,
        20,
    ),
    (
        4103,
        "Task",
        "Active",
        "Agree the wording of the waiting times",
        "Ada Berg",
        4102,
        30,
        30,
    ),
    (
        4110,
        "Bug",
        "Active",
        "The bill is wrong when two people split a bottle of wine",
        "Ada Berg",
        4095,
        5,
        1,
    ),
    (4111, "Task", "Active", "Fix", "Ada Berg", 4110, 5, 5),
    (4113, "Task", "New", "Test", "Tess Lund", 4110, 26, 26),
    (4112, "Task", "Closed", "Analysis", "Ada Berg", 4110, 26, 26),
    (
        4115,
        "User Story",
        "Development in Progress",
        "Waiters see allergies on the order before they send it to the kitchen",
        "Ada Berg",
        4095,
        250,
        7,
    ),
    (
        4116,
        "Bug",
        "Implemented",
        "The menu forgets its language after a restart",
        "Ada Berg",
        0,
        22,
        22,
    ),
    (
        4120,
        "Bug",
        "Ready for test",
        "Opening hours on holidays show the day before",
        "Tess Lund",
        4090,
        270,
        100,
    ),
    (
        4123, "Task", "Closed", "Analysis", "Ada Berg", 4120, 400, 400,
    ),
    (
        4124,
        "Task",
        "Implemented",
        "Fix: Opening hours on holidays show the day before",
        "Ada Berg",
        4120,
        290,
        290,
    ),
    (4125, "Task", "Closed", "Test", "Tess Lund", 4120, 40, 40),
    (
        4128,
        "Glitch",
        "Active",
        "The allergy icon is missing on a split order",
        "Ada Berg",
        4115,
        28,
        28,
    ),
    (
        4126,
        "Task",
        "Active",
        "TEST - Check a holiday that falls on a Monday, in both restaurants",
        "Tess Lund",
        4120,
        4,
        4,
    ),
    (
        4127,
        "Task",
        "New",
        "TEST - Check the printed menu",
        "",
        4120,
        40,
        40,
    ),
    (
        4121,
        "Bug",
        "Testing in progress",
        "A table booked twice within a second shows only once",
        "Tess Lund",
        4090,
        2,
        2,
    ),
    (
        4122,
        "User Story",
        "Ready for test",
        "Print the day's bookings on one page",
        "",
        0,
        60,
        60,
    ),
    (
        4130,
        "Bug",
        "New",
        "Search does not find dishes with an accent in their name",
        "Ada Berg",
        0,
        40,
        40,
    ),
    (
        4131,
        "User Story",
        "New",
        "Remember a guest's favourite table",
        "Ada Berg",
        4095,
        200,
        200,
    ),
    (
        4132,
        "Support",
        "New",
        "Export last year's bookings for the accountant",
        "Ada Berg",
        0,
        18,
        18,
    ),
    (
        4140,
        "Bug",
        "Ready for Release",
        "The tip is missing from the printed bill",
        "Ada Berg",
        4091,
        28,
        10,
    ),
    (
        4141,
        "Feature",
        "Ready for Release",
        "Book a table from the restaurant's map",
        "Milan Ode",
        0,
        400,
        90,
    ),
    (
        4142,
        "Task",
        "Implemented",
        "Add the map to the booking page",
        "Ada Berg",
        4141,
        400,
        400,
    ),
    (
        4143,
        "Bug",
        "Tested",
        "Cancelling a booking sends the email twice",
        "Ada Berg",
        4091,
        70,
        70,
    ),
    (
        4150,
        "User Story",
        "Postponed",
        "Let guests rate their visit",
        "Ada Berg",
        0,
        3000,
        1700,
    ),
    (
        4151,
        "Bug",
        "Active",
        "The clock in the kitchen drifts by a minute a day",
        "Tess Lund",
        0,
        1500,
        1400,
    ),
    (
        4160,
        "Bug",
        "Closed",
        "The login page flickers",
        "Ada Berg",
        4091,
        9,
        9,
    ),
];

/// The hours some of them were to take.
const DEMO_ESTIMATES: &[(u32, f64)] = &[
    (4111, 2.0),
    (4112, 1.0),
    (4113, 0.5),
    (4123, 1.0),
    (4124, 2.0),
    (4126, 1.5),
];

/// The time chats worked on some of them, as an earlier run would have left it: the number in the chats' names, from
/// how many hours ago, and for how many minutes.
const DEMO_WORKED: &[(u32, i64, i64)] = &[
    (4110, 40, 42),
    (4110, 4, 65),
    (4116, 30, 84),
    (4120, 410, 42),
    (4120, 300, 171),
];

fn made_up_work(data_dir: &std::path::Path) {
    const MARK_MS: i64 = 5 * 60_000;
    let now = now_ms();
    let worked: Vec<_> = DEMO_WORKED
        .iter()
        .map(|&(number, hours, minutes)| {
            let first = (now - hours * 3_600_000) / MARK_MS;
            let at: Vec<_> = (0..minutes)
                .step_by(5)
                .map(|m| (first + m / 5, (minutes - m).min(5) * 60))
                .collect();
            serde_json::json!({ "numbers": [number], "at": at })
        })
        .collect();
    let since = now - 60 * 86_400_000;
    let file = serde_json::json!({ "organization": "example", "since": since, "worked": worked });
    let path = data_dir.join(warden_core::worked::WORKED_FILE);
    if !path.exists() {
        let _ = std::fs::write(path, file.to_string());
    }
}

/// Made-up pull requests: id, the item it is linked to, title, how it stands, where it goes, and how many hours ago it was
/// opened and merged. All are Ada's.
type DemoPull = (u32, u32, &'static str, &'static str, &'static str, i64, i64);
const DEMO_PULLS: &[DemoPull] = &[
    (
        709,
        4120,
        "Opening hours: say why a day is closed",
        "draft",
        "main",
        2,
        0,
    ),
    (
        708,
        4120,
        "Opening hours: take the holiday of the restaurant, not of the country (Staging)",
        "review",
        "Staging",
        20,
        0,
    ),
    (
        707,
        4120,
        "Opening hours: take the holiday of the restaurant, not of the country",
        "merged",
        "main",
        31,
        21,
    ),
    (
        706,
        4120,
        "Opening hours in the booking emails",
        "changes",
        "main",
        52,
        0,
    ),
    (
        705,
        4124,
        "Opening hours: read them for the day shown",
        "merged",
        "main",
        300,
        280,
    ),
    (
        711,
        4160,
        "Login page: load the font first",
        "review",
        "main",
        12,
        0,
    ),
    (
        712,
        4160,
        "Login page: load the font first (release/12.4)",
        "review",
        "release/12.4",
        11,
        0,
    ),
    (713, 4140, "Print the tip", "merged", "main", 40, 29),
];
/// The made-up project's and its only repository's id.
const DEMO_PROJECT: &str = "11111111-1111-1111-1111-111111111111";
const DEMO_REPOSITORY: &str = "22222222-2222-2222-2222-222222222222";

/// Somebody as DevOps names them.
fn demo_person(name: &str) -> serde_json::Value {
    let id = if name == "Ada Berg" { 'a' } else { 'b' };
    let id = "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx".replace('x', &id.to_string());
    serde_json::json!({ "displayName": name, "id": id })
}

/// A time as DevOps writes it.
fn demo_time(ms: i64) -> String {
    let (day, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000) / 1000);
    let (y, m, d) = warden_core::time::civil_from_days(day);
    format!(
        "{y}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// Stands in for Azure DevOps: [`DEMO_ITEMS`], answered in DevOps' own form.
struct DemoDevOps {
    started: i64,
}

impl warden_core::devops::DevOpsEndpoint for DemoDevOps {
    fn send(
        &self,
        _: &warden_core::devops::Connection,
        request: &warden_core::devops::Request,
        token: &Secret,
    ) -> Result<String, warden_core::devops::Refused> {
        use warden_core::devops::{Refused, Request};
        // A moment, so the busy states show; a token that ends in "expired" is refused.
        std::thread::sleep(Duration::from_millis(150));
        if token.expose().ends_with("expired") {
            return Err(Refused::Token);
        }
        let states = |all: &[(&str, &str)]| -> Vec<serde_json::Value> {
            all.iter()
                .map(|(name, category)| serde_json::json!({ "name": name, "category": category }))
                .collect()
        };
        let types = [
            "Bug",
            "Glitch",
            "Feature",
            "User Story",
            "Support",
            "Task",
            "Release",
        ]
        .map(|name| {
            serde_json::json!({ "name": name, "states": states(&[
                ("New", "Proposed"),
                ("Postponed", "Proposed"),
                ("Ready for Development", "Proposed"),
                ("Ready for test", "Proposed"),
                ("In Discovery", "InProgress"),
                ("Active", "InProgress"),
                ("Development in Progress", "InProgress"),
                ("Testing in progress", "InProgress"),
                ("Implemented", "Resolved"),
                ("Tested", "Resolved"),
                ("Ready for Release", "Resolved"),
                ("Closed", "Completed"),
            ])})
        });
        let mine = |i: &&DemoItem| i.4 == "Ada Berg";
        let open = |i: &&DemoItem| i.2 != "Closed";
        let at = |hours: i64| demo_time(self.started - hours * 60 * 60 * 1000);
        let answer = match request {
            Request::Types => serde_json::json!({ "value": types }),
            Request::Categories => serde_json::json!({ "value": [
                { "referenceName": "Microsoft.TaskCategory", "workItemTypes": [{ "name": "Task" }] },
            ]}),
            // Found only by the slow search, some seconds later.
            Request::OldQuery { .. } => {
                std::thread::sleep(Duration::from_secs(4));
                serde_json::json!({ "workItems": [{ "id": DEMO_OLDER }] })
            }
            // The user's own, and with `EVER` also those handed to somebody since.
            Request::Query { wiql } => {
                let ever = wiql.contains("EVER");
                let ids: Vec<_> = DEMO_ITEMS
                    .iter()
                    .filter(open)
                    .filter(|i| {
                        let others = [DEMO_OLDER, 4090, 4091, 4095, 4102, 4141];
                        let handed_on = i.1 != "Task" && !others.contains(&i.0);
                        mine(i) || (ever && handed_on)
                    })
                    .map(|i| serde_json::json!({ "id": i.0 }))
                    .collect();
                serde_json::json!({ "workItems": ids })
            }
            Request::Items { ids } | Request::Linked { ids } => {
                let found: Vec<_> = DEMO_ITEMS
                    .iter()
                    .filter(|i| ids.contains(&i.0))
                    .map(|&(id, kind, state, title, who, parent, since, changed)| {
                        let mut fields = serde_json::json!({
                            "System.TeamProject": "Example",
                            "System.WorkItemType": kind,
                            "System.State": state,
                            "System.Title": title,
                            "System.ChangedDate": at(changed),
                            "Microsoft.VSTS.Common.StateChangeDate": at(since),
                        });
                        if !who.is_empty() {
                            fields["System.AssignedTo"] = demo_person(who);
                        }
                        // As its history says: made, begun, then as it is now.
                        fields["System.CreatedDate"] = at(since + 120).into();
                        if state != "New" {
                            fields["Microsoft.VSTS.Common.ActivatedDate"] = at(since + 70).into();
                        }
                        if ["Implemented", "Closed"].contains(&state) {
                            fields["Microsoft.VSTS.Common.ResolvedDate"] = at(since).into();
                        }
                        if let Some((_, hours)) = DEMO_ESTIMATES.iter().find(|e| e.0 == id) {
                            fields["Microsoft.VSTS.Scheduling.OriginalEstimate"] = (*hours).into();
                        }
                        if parent != 0 {
                            fields["System.Parent"] = parent.into();
                        }
                        let children = DEMO_ITEMS.iter().filter(|c| c.5 == id).map(|c| {
                            serde_json::json!({
                                "rel": "System.LinkTypes.Hierarchy-Forward",
                                "url": format!("https://dev.azure.com/example/_apis/wit/workItems/{}", c.0),
                            })
                        });
                        let pulls = DEMO_PULLS.iter().filter(|p| p.1 == id).map(|p| {
                            serde_json::json!({
                                "rel": "ArtifactLink",
                                "url": format!(
                                    "vstfs:///Git/PullRequestId/{DEMO_PROJECT}%2F{DEMO_REPOSITORY}%2F{}",
                                    p.0
                                ),
                            })
                        });
                        let links: Vec<_> = children.chain(pulls).collect();
                        serde_json::json!({ "id": id, "rev": 3, "fields": fields, "relations": links })
                    })
                    .collect();
                serde_json::json!({ "value": found })
            }
            // Made, begun, then as it is now, handed to whoever has it.
            Request::Updates { id, .. } => {
                let Some(item) = DEMO_ITEMS.iter().find(|i| i.0 == *id) else {
                    return Err(Refused::NotFound);
                };
                let change = |hours: i64, from: &str, to: &str, who: &str| {
                    let mut fields = serde_json::json!({
                        "System.ChangedDate": { "newValue": at(hours) },
                        "System.State": { "newValue": to },
                    });
                    if from.is_empty() {
                        fields["System.CreatedDate"] = serde_json::json!({ "newValue": at(hours) });
                    } else {
                        fields["System.State"]["oldValue"] = from.into();
                    }
                    if who != "Ada Berg" && !from.is_empty() && !who.is_empty() {
                        fields["System.AssignedTo"] = serde_json::json!({
                            "oldValue": demo_person("Ada Berg"),
                            "newValue": demo_person(who),
                        });
                    }
                    serde_json::json!({ "revisedBy": demo_person("Ada Berg"), "fields": fields })
                };
                let mut all = vec![change(item.6 + 120, "", "New", "")];
                if item.2 != "New" {
                    all.push(change(item.6 + 70, "New", "Active", ""));
                }
                if !["New", "Active"].contains(&item.2) {
                    all.push(change(item.6, "Active", item.2, item.4));
                }
                serde_json::json!({ "value": all })
            }
            Request::PullRequests { .. } => {
                let open: Vec<_> = DEMO_PULLS
                    .iter()
                    .filter(|p| p.3 != "merged")
                    .map(|p| {
                        serde_json::json!({
                            "pullRequestId": p.0,
                            "repository": { "id": DEMO_REPOSITORY, "project": { "id": DEMO_PROJECT } },
                        })
                    })
                    .collect();
                serde_json::json!({ "value": open })
            }
            Request::ItemsOf { id, .. } => {
                let linked: Vec<_> = DEMO_PULLS
                    .iter()
                    .filter(|p| p.0 == *id)
                    .map(|p| serde_json::json!({ "id": p.1.to_string() }))
                    .collect();
                serde_json::json!({ "value": linked })
            }
            Request::PullRequest { id, .. } => {
                let Some(&(id, _, title, state, target, opened, merged)) =
                    DEMO_PULLS.iter().find(|p| p.0 == *id)
                else {
                    return Err(Refused::NotFound);
                };
                let vote = match state {
                    "approved" => 10,
                    "changes" => -5,
                    _ => 0,
                };
                serde_json::json!({
                    "pullRequestId": id,
                    "title": title,
                    "status": if state == "merged" { "completed" } else { "active" },
                    "isDraft": state == "draft",
                    "creationDate": at(opened),
                    "closedDate": (state == "merged").then(|| at(merged)),
                    "createdBy": demo_person("Ada Berg"),
                    "closedBy": (state == "merged").then(|| demo_person("Milan Ode")),
                    "reviewers": [{ "vote": vote, "isRequired": vote > 0 }],
                    "targetRefName": format!("refs/heads/{target}"),
                    "repository": { "name": "Shop front", "project": { "name": "Example" } },
                })
            }
        };
        Ok(answer.to_string())
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("demo: {e}");
            return ExitCode::from(2);
        }
    };
    // Made-up processes and past days, unless the budgets ask for this computer's own memory.
    let memory: Arc<dyn warden_server::procs::MemorySource> = match args.real_memory_every_ms {
        Some(ms) => Arc::new(warden_server::procs::SystemMemory::every(
            Duration::from_millis(ms),
        )),
        None => {
            made_up_days(&args.data_dir);
            made_up_work(&args.data_dir);
            Arc::new(MadeUpMemory {
                started: std::time::Instant::now(),
            })
        }
    };
    let config = Config {
        sign_in_server: Arc::new(DemoSignInServer),
        data_dir: args.data_dir,
        ui_dir: Some(args.ui_dir),
        // Only the throwaway home: the real account folders, CLIs and desktop apps are never seen.
        env: Env {
            #[cfg(debug_assertions)]
            no_hooks: false,
            home: Some(args.home.clone()),
            local_app_data: Some(args.home.join("AppData").join("Local")),
            path: vec![args.home.join("bin")],
            claude_config_dir: None,
            codex_home: None,
            claude_git_bash: None,
            program_files: Vec::new(),
        },
        resets: Arc::new(DemoResetsEndpoint {
            dir: args.usage_dir.clone(),
            redeemed: Mutex::new(Vec::new()),
        }),
        endpoint: Arc::new(DemoUsageEndpoint {
            dir: args.usage_dir,
            claimed: Mutex::new(HashMap::new()),
        }),
        sign_in: Arc::new(|provider, _cli, folder, _done| {
            eprintln!(
                "demo: the official {provider:?} sign-in would open for {}",
                folder.display()
            );
            Ok(())
        }),
        log: Arc::new(|line| eprintln!("{} warden: {line}", now_ms())),
        route_exe: args.route_exe,
        desktop: None,
        memory,
        news: (
            Arc::new(DemoChangelogs),
            Arc::new(|_cli, _folder, _cwd, message, _stopped| {
                std::thread::sleep(USE_TAKES);
                Ok(warden_core::fallback::PickAnswer {
                    text: demo_pick(message),
                    tokens: (0, 0),
                })
            }),
        ),
        devops: (
            Arc::new(DemoDevOps { started: now_ms() }),
            Arc::new(warden_core::devops::InMemory::default()),
        ),
    };
    match start(config, args.port) {
        Ok(running) => {
            // checks/demo.ts reads this line for the token.
            eprintln!("demo: open {}", running.url());
            running.app.check_news();
            // Connected from the start; Disconnect in Settings shows Warden without it.
            let token = Secret::from("made-up-token-for-the-demo".to_owned());
            if let Err(e) = running
                .app
                .connect_devops("example", "Example", Some(token))
            {
                eprintln!("demo: DevOps is not connected: {}", e.1);
            }
            running.wait();
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("demo: could not start the server: {e}");
            ExitCode::FAILURE
        }
    }
}
