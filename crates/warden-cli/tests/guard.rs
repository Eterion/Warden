//! `warden guard` run as main's routing hook runs it: the built binary, Claude's `PreToolUse` JSON on stdin, a fixture
//! home (its `.codex` is the Codex app's folder) and a fixture data folder with one Warden Codex account.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use warden_core::model::{Identity, Provider};
use warden_core::store::{self, AccountConfig, READINGS_FILE, Readings, SETTINGS_FILE, Settings};
use warden_core::testdir::Dir;
use warden_rules::hook_data::{assert_not_kept, canary_text};

struct Fx {
    _dir: Dir,
    home: PathBuf,
    data: PathBuf,
    codex: PathBuf,
}

fn fx(tag: &str) -> Fx {
    let dir = Dir::new(tag);
    let home = dir.path().join("home");
    let data = dir.path().join("data");
    let codex = home.join(".warden").join("codex-work");
    for d in [home.join(".codex"), codex.clone(), home.join(".claude")] {
        std::fs::create_dir_all(d).expect("mkdir");
    }
    let settings = Settings {
        accounts: vec![AccountConfig {
            id: "a2".into(),
            label: "Codex work".into(),
            provider: Provider::Codex,
            folder: codex.clone(),
            enabled: true,
            identity: Some(Identity {
                email: "codex@example.com".into(),
                organization: None,
                organization_id: None,
            }),
        }],
        ..Settings::default()
    };
    store::save(&data, SETTINGS_FILE, &settings).expect("save");
    store::save(&data, READINGS_FILE, &Readings::default()).expect("save");
    Fx {
        _dir: dir,
        home,
        data,
        codex,
    }
}

impl Fx {
    fn guard(&self, tool: &str, command: &str, inherited: Option<&Path>) -> Output {
        let input = serde_json::json!({
            "session_id": "s1",
            "hook_event_name": "PreToolUse",
            "tool_name": tool,
            "tool_input": { "command": command },
        })
        .to_string();
        self.run(&input, inherited)
    }

    fn run(&self, input: &str, inherited: Option<&Path>) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_warden"));
        cmd.args(["guard", "--account", "main", "--data-dir"])
            .arg(&self.data)
            .env("USERPROFILE", &self.home)
            .env("HOME", &self.home)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(folder) = inherited {
            cmd.env("CODEX_HOME", folder);
        }
        let mut child = cmd.spawn().expect("warden starts");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.as_bytes())
            .expect("write");
        child.wait_with_output().expect("warden ends")
    }
}

/// The refusal's reason, or `None` when the command is let through (nothing printed).
fn refusal(out: &Output) -> Option<String> {
    assert!(out.status.success(), "the guard always exits 0");
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if out.stdout.is_empty() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    Some(
        v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .expect("reason")
            .to_owned(),
    )
}

#[test]
fn a_bare_codex_run_is_refused_with_warden_s_codex_account() {
    let f = fx("guard-bare");
    let reason = refusal(&f.guard("Bash", "codex exec \"review this\"", None)).expect("refused");
    assert!(reason.contains("without `CODEX_HOME`"), "{reason}");
    assert!(reason.contains("Codex work"), "{reason}");
    let folder = f.codex.to_string_lossy();
    assert!(
        reason.contains(&format!("`CODEX_HOME='{folder}'`")),
        "{reason}"
    );

    let ps = refusal(&f.guard("PowerShell", "codex exec x", None)).expect("refused");
    assert!(
        ps.contains(&format!("$env:CODEX_HOME = '{folder}'")),
        "{ps}"
    );
}

#[test]
fn a_run_on_a_warden_folder_is_let_through() {
    let f = fx("guard-allowed");
    let folder = f.codex.to_string_lossy().into_owned();
    for (tool, command) in [
        ("Bash", format!("CODEX_HOME='{folder}' codex exec x")),
        (
            "Monitor",
            format!("export CODEX_HOME='{folder}'; codex exec x"),
        ),
        (
            "PowerShell",
            format!("$env:CODEX_HOME = '{folder}'; codex exec x"),
        ),
        ("Bash", "npm test && git status".to_owned()),
        ("Bash", "echo \"codex exec\"".to_owned()),
    ] {
        assert_eq!(refusal(&f.guard(tool, &command, None)), None, "{command}");
    }
    // The session's own CODEX_HOME (a delegated run's) counts.
    assert_eq!(
        refusal(&f.guard("Bash", "codex exec x", Some(&f.codex))),
        None
    );
}

#[test]
fn the_codex_apps_folder_is_refused() {
    let f = fx("guard-app");
    for command in [
        "CODEX_HOME=~/.codex codex exec x",
        "CODEX_HOME=\"$USERPROFILE/.codex\" codex exec x",
        "cmd /c \"set CODEX_HOME=%USERPROFILE%\\.CODEX&& codex exec x\"",
    ] {
        let reason = refusal(&f.guard("Bash", command, None)).expect(command);
        assert!(reason.contains("the Codex app's folder"), "{reason}");
    }
    let inherited = f.home.join(".codex");
    assert!(refusal(&f.guard("Bash", "codex exec x", Some(&inherited))).is_some());
}

#[test]
fn without_a_codex_account_it_says_to_ask() {
    let f = fx("guard-no-account");
    store::save(&f.data, SETTINGS_FILE, &Settings::default()).expect("save");
    let reason = refusal(&f.guard("Bash", "codex exec x", None)).expect("refused");
    assert!(reason.contains("ask the user"), "{reason}");
    // No data folder at all: it still refuses.
    std::fs::remove_dir_all(&f.data).expect("rm");
    assert!(refusal(&f.guard("Bash", "codex exec x", None)).is_some());
}

#[test]
fn anything_it_cannot_read_is_let_through() {
    let f = fx("guard-unreadable");
    for input in [
        "",
        "not json",
        "{\"tool_name\":\"Bash\"}",
        "{\"tool_name\":\"Write\",\"tool_input\":{\"command\":\"codex exec x\"}}",
    ] {
        assert_eq!(refusal(&f.run(input, None)), None, "{input}");
    }
}

#[test]
fn deep_nesting_a_network_path_and_long_input_end_quickly() {
    let f = fx("guard-limits");
    let start = std::time::Instant::now();
    // Deeper than the guard follows: let through, without failing.
    let deep = format!("{}x{}", "$(".repeat(50_000), ")".repeat(50_000)).replace('x', "codex exec");
    assert_eq!(refusal(&f.guard("Bash", &deep, None)), None);
    let long = format!("CODEX_HOME={} codex exec", "a$b%".repeat(100_000));
    assert_eq!(refusal(&f.guard("Bash", &long, None)), None);
    // A network path is never opened: let through.
    assert_eq!(
        refusal(&f.guard(
            "Bash",
            "CODEX_HOME='//example.com/share/x' codex exec",
            None
        )),
        None
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(20),
        "took {:?}",
        start.elapsed()
    );
    // A subshell's export stays inside it.
    let folder = f.codex.to_string_lossy();
    let sub = format!("(export CODEX_HOME='{folder}'); codex exec x");
    assert!(refusal(&f.guard("Bash", &sub, None)).is_some());
}

/// Every file in a folder and its bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("read dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), std::fs::read(&p).expect("read"));
            }
        }
    }
    out
}

/// Rule: the guard reads a command only to look for `codex` runs. It never prints, logs or keeps any of it, and writes
/// nothing, whether it lets the command through or refuses it.
#[test]
fn the_guard_keeps_no_command() {
    let f = fx("guard-keeps-nothing");
    let data_before = snapshot(&f.data);
    let home_before = snapshot(&f.home);
    let canary = canary_text("command");
    let folder = f.codex.to_string_lossy().into_owned();
    for (tool, command) in [
        ("Bash", format!("codex exec \"{canary}\"")),
        ("Bash", format!("CODEX_HOME=~/.codex codex exec '{canary}'")),
        ("PowerShell", format!("codex exec '{canary}'")),
        (
            "Bash",
            format!("CODEX_HOME='{folder}' codex exec '{canary}'"),
        ),
        ("Bash", format!("echo '{canary}'")),
    ] {
        let out = f.guard(tool, &command, None);
        assert_not_kept(
            "warden guard's output",
            &String::from_utf8_lossy(&out.stdout),
            &canary,
        );
        assert_not_kept(
            "warden guard's errors",
            &String::from_utf8_lossy(&out.stderr),
            &canary,
        );
    }
    assert_eq!(
        snapshot(&f.data),
        data_before,
        "the guard wrote in the data folder"
    );
    assert_eq!(
        snapshot(&f.home),
        home_before,
        "the guard wrote in the home folder"
    );
}
