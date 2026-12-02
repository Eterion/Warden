//! Warden's accounts kept in step with main's instructions and skills, through the running server: added accounts,
//! main's changes seen from file-change notifications, the switch, removal, and a sync problem with its Retry.

mod common;

use common::{Fixture, call, eventually, write};
use serde_json::json;
use std::path::Path;
use warden_core::in_step::{CLAUDE_START, CODEX_START, END, MARKER};

fn add(addr: std::net::SocketAddr, provider: &str, folder: &Path, label: &str) {
    let reply = call(
        addr,
        "POST",
        "/api/accounts",
        Some(&json!({ "provider": provider, "folder": folder, "label": label }).to_string()),
    );
    assert_eq!(reply.status, 200, "{}", reply.body);
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn account(addr: std::net::SocketAddr, id: &str) -> serde_json::Value {
    let state = call(addr, "GET", "/api/state", None).json();
    state["accounts"]
        .as_array()
        .expect("accounts")
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_default()
}

#[test]
fn main_s_instructions_and_skills_follow_into_the_accounts_until_they_are_switched_off() {
    let f = Fixture::new();
    let main = f.home.path().join(".claude");
    write(&main.join("CLAUDE.md"), "# Main's rules\n- One.\n");
    // A body-only SKILL.md, as Claude Code takes it: Codex needs frontmatter to read it.
    write(
        &main.join("skills/timelog/SKILL.md"),
        "Logs the day's time.\n\n## Steps\n",
    );
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    write(&claude.join("CLAUDE.md"), "# Work's own\n");
    let codex = f.codex_folder(".codex-work", "codex@example.com", "fixture-codex");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    add(server.addr, "codex", &codex, "Codex");
    // Added: in step at once.
    let claude_md = read(&claude.join("CLAUDE.md"));
    assert!(claude_md.starts_with(CLAUDE_START), "{claude_md}");
    assert!(claude_md.ends_with(&format!("\n{END}\n# Work's own\n")));
    assert_eq!(
        read(&codex.join("AGENTS.md")),
        format!("{CODEX_START}\n# Main's rules\n- One.\n{END}\n")
    );
    for folder in [&claude, &codex] {
        assert!(folder.join("skills/timelog").join(MARKER).is_file());
    }
    // Claude's copy is main's file; Codex's has the frontmatter Codex's parser needs: the first line `---`, a name and
    // a description (Claude Code's own defaults: the folder's name, the first paragraph), the text after it as it was.
    assert_eq!(
        read(&claude.join("skills/timelog/SKILL.md")),
        "Logs the day's time.\n\n## Steps\n"
    );
    assert_eq!(
        read(&codex.join("skills/timelog/SKILL.md")),
        "---\nname: \"timelog\"\ndescription: \"Logs the day's time.\"\n---\nLogs the day's time.\n\n## Steps\n"
    );
    assert!(account(server.addr, "a1")["syncProblem"].is_null());
    assert!(account(server.addr, "a2")["syncProblem"].is_null());
    // Main's changes reach them without a refresh: its text into the Codex copy, a new skill, a skill gone.
    write(&main.join("CLAUDE.md"), "# Main's rules\n- One.\n- Two.\n");
    write(&main.join("skills/review/SKILL.md"), "review\n");
    eventually("main's change in the Codex copy", || {
        read(&codex.join("AGENTS.md")).contains("- Two.")
    });
    eventually("main's new skill copied", || {
        [&claude, &codex]
            .iter()
            .all(|f| f.join("skills/review/SKILL.md").is_file())
    });
    std::fs::remove_dir_all(main.join("skills/timelog")).expect("remove");
    eventually("the skill gone from main gone from the accounts", || {
        [&claude, &codex]
            .iter()
            .all(|f| !f.join("skills/timelog").exists())
    });
    // The app's own skills are never copied.
    write(&main.join("skills/synced/x/SKILL.md"), "app\n");
    // Switched off: taken out; on again: back.
    let off = call(
        server.addr,
        "PATCH",
        "/api/accounts/a2",
        Some(r#"{"enabled":false}"#),
    );
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(!codex.join("AGENTS.md").exists() && !codex.join("skills").exists());
    let on = call(
        server.addr,
        "PATCH",
        "/api/accounts/a2",
        Some(r#"{"enabled":true}"#),
    );
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(codex.join("AGENTS.md").is_file() && codex.join("skills/review").is_dir());
    // Removed: the Claude account's own text is all that is left of its CLAUDE.md.
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert_eq!(read(&claude.join("CLAUDE.md")), "# Work's own\n");
    assert!(!claude.join("skills").exists());
    assert!(!codex.join("skills/synced").exists());
    server.stop();
    assert!(
        f.log_text()
            .contains("Work: in step with main (CLAUDE.md block added")
    );
    assert!(!f.log_text().contains("Main's rules"));
}

#[test]
fn a_sync_problem_shows_on_the_account_until_retry_finds_it_fixed() {
    let f = Fixture::new();
    let main = f.home.path().join(".claude");
    write(&main.join("CLAUDE.md"), "# Main's rules\n");
    write(&main.join("skills/timelog/SKILL.md"), "main's\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    // A block that lost its end line, and a skill of its own with main's skill's name.
    let broken = format!("{CLAUDE_START}\n@~/.claude/CLAUDE.md\n# Work's own\n");
    write(&claude.join("CLAUDE.md"), &broken);
    write(&claude.join("skills/timelog/SKILL.md"), "its own\n");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    let problem = account(server.addr, "a1")["syncProblem"].clone();
    assert!(
        problem["instructions"]
            .as_str()
            .is_some_and(|w| w.contains("is not whole")),
        "{problem}"
    );
    assert_eq!(
        problem["skills"],
        "The account has its own skill named timelog; Warden left it alone."
    );
    assert_eq!(read(&claude.join("CLAUDE.md")), broken);
    assert_eq!(read(&claude.join("skills/timelog/SKILL.md")), "its own\n");
    // Fixed by hand, then Retry: in step, and the problem gone.
    write(&claude.join("CLAUDE.md"), "# Work's own\n");
    std::fs::remove_dir_all(claude.join("skills/timelog")).expect("remove");
    let retry = call(server.addr, "POST", "/api/accounts/a1/sync", None);
    assert_eq!(retry.status, 200, "{}", retry.body);
    let a1 = retry.json()["accounts"][0].clone();
    assert!(a1["syncProblem"].is_null(), "{a1}");
    assert!(read(&claude.join("CLAUDE.md")).starts_with(CLAUDE_START));
    assert_eq!(a1["syncProblem"], serde_json::Value::Null);
    // Switched off with its block broken by hand: the copies could not be taken out, said as such; Retry tries the
    // removal again, and once the file is put right it goes through.
    let in_step = read(&claude.join("CLAUDE.md"));
    write(
        &claude.join("CLAUDE.md"),
        &format!("{in_step}{CLAUDE_START}\n"),
    );
    let off = call(
        server.addr,
        "PATCH",
        "/api/accounts/a1",
        Some(r#"{"enabled":false}"#),
    );
    assert_eq!(off.status, 200, "{}", off.body);
    let problem = account(server.addr, "a1")["syncProblem"].clone();
    assert_eq!(problem["removal"], true, "{problem}");
    assert!(problem["instructions"].is_string() && problem["skills"].is_null());
    assert!(!claude.join("skills/timelog").exists());
    let retry = call(server.addr, "POST", "/api/accounts/a1/sync", None);
    assert_eq!(retry.json()["accounts"][0]["syncProblem"], problem);
    write(&claude.join("CLAUDE.md"), &in_step);
    let retry = call(server.addr, "POST", "/api/accounts/a1/sync", None);
    assert!(retry.json()["accounts"][0]["syncProblem"].is_null());
    assert_eq!(read(&claude.join("CLAUDE.md")), "# Work's own\n");
    // Main is never written; an unknown account is not found.
    assert_eq!(
        call(server.addr, "POST", "/api/accounts/main/sync", None).status,
        400
    );
    assert_eq!(
        call(server.addr, "POST", "/api/accounts/a9/sync", None).status,
        404
    );
    server.stop();
    let log = f.log_text();
    assert!(
        log.contains("Work: couldn't sync main's instructions:"),
        "{log}"
    );
    assert!(log.contains("Work: couldn't sync main's skills:"), "{log}");
    assert!(log.contains("Work: in step with main again"), "{log}");
}

/// Main's folder renamed aside and made again: the watch moves to the new folder, and the accounts follow its text.
#[test]
fn main_s_folder_replaced_is_followed_to_the_new_one() {
    let f = Fixture::new();
    let main = f.home.path().join(".claude");
    write(&main.join("CLAUDE.md"), "# Old rules\n");
    let codex = f.codex_folder(".codex-work", "codex@example.com", "fixture-codex");
    let server = f.start();
    add(server.addr, "codex", &codex, "Codex");
    assert!(read(&codex.join("AGENTS.md")).contains("# Old rules"));
    std::fs::rename(&main, f.home.path().join(".claude-old")).expect("renamed aside");
    // Made again only once the watch has moved on without it: Windows may say so only as a change in the home.
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::create_dir(&main).expect("made again");
    write(&main.join("CLAUDE.md"), "# New rules\n");
    eventually("the new folder's text in the copy", || {
        read(&codex.join("AGENTS.md")).contains("# New rules")
    });
    // Watched now: a change in the new folder reaches the account too.
    write(&main.join("CLAUDE.md"), "# New rules\n- Changed.\n");
    eventually("the new folder's change in the copy", || {
        read(&codex.join("AGENTS.md")).contains("- Changed.")
    });
    // The old folder is not watched any more.
    write(
        &f.home.path().join(".claude-old/CLAUDE.md"),
        "# Old rules, changed\n",
    );
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!read(&codex.join("AGENTS.md")).contains("Old rules"));
    server.stop();
}

/// Removing an account whose hook cannot be taken out: the account stays, as it was, in step with main.
#[test]
fn an_account_that_stays_after_its_hook_could_not_be_removed_stays_in_step() {
    let f = Fixture::new();
    let main = f.home.path().join(".claude");
    write(&main.join("CLAUDE.md"), "# Main's rules\n");
    write(&main.join("skills/timelog/SKILL.md"), "main's\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    let in_step = read(&claude.join("CLAUDE.md"));
    assert!(in_step.starts_with(CLAUDE_START));
    // The settings file the hook is in, changed by hand into something Warden cannot read: the hook cannot come out.
    write(&claude.join("settings.json"), "{ not json");
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 500, "{}", removed.body);
    let a1 = account(server.addr, "a1");
    assert_eq!(a1["enabled"], true);
    assert!(a1["syncProblem"].is_null(), "{a1}");
    assert_eq!(read(&claude.join("CLAUDE.md")), in_step);
    assert!(claude.join("skills/timelog").join(MARKER).is_file());
    server.stop();
}

/// Removing an account whose copies are only partly taken out (its block went, a skill copy holding a link could not):
/// the account stays, switched on and back in step, and says the removal failed.
#[test]
fn a_partly_failed_removal_leaves_the_account_in_step_and_says_so() {
    let f = Fixture::new();
    let main = f.home.path().join(".claude");
    write(&main.join("CLAUDE.md"), "# Main's rules\n");
    write(&main.join("skills/timelog/SKILL.md"), "main's\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    let elsewhere = f.home.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("elsewhere");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    let in_step = read(&claude.join("CLAUDE.md"));
    junction::create(&elsewhere, claude.join("skills/timelog/inside")).expect("junction");
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 500, "{}", removed.body);
    let a1 = account(server.addr, "a1");
    assert_eq!(a1["enabled"], true);
    assert_eq!(a1["syncProblem"]["removal"], true, "{a1}");
    assert!(
        a1["syncProblem"]["skills"]
            .as_str()
            .is_some_and(|w| w.contains("holds a link")),
        "{a1}"
    );
    assert_eq!(read(&claude.join("CLAUDE.md")), in_step);
    // Retry meanwhile keeps it in step but leaves the failed removal said.
    let retry = call(server.addr, "POST", "/api/accounts/a1/sync", None);
    assert_eq!(retry.status, 200, "{}", retry.body);
    assert_eq!(
        retry.json()["accounts"][0]["syncProblem"],
        a1["syncProblem"]
    );
    // Once the removal can go through, it does.
    junction::delete(claude.join("skills/timelog/inside")).expect("unjunction");
    std::fs::remove_dir(claude.join("skills/timelog/inside")).expect("remove junction");
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert!(
        removed.json()["accounts"]
            .as_array()
            .expect("accounts")
            .is_empty()
    );
    server.stop();
    assert!(
        f.log_text()
            .contains("Work: couldn't remove Warden's copies of main's skills:")
    );
}

/// The turn to write cannot be taken at all: removing the account is refused, the account stays and says why.
#[test]
fn a_removal_without_its_turn_keeps_the_account_and_says_why() {
    let f = Fixture::new();
    write(&f.home.path().join(".claude/CLAUDE.md"), "# Main's rules\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    // The turn's file cannot be opened: a folder stands in its place.
    std::fs::create_dir_all(f.data.path().join(warden_core::in_step::LOCK_FILE))
        .expect("in the way");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 500, "{}", removed.body);
    let a1 = account(server.addr, "a1");
    assert_eq!(a1["syncProblem"]["removal"], true, "{a1}");
    assert!(
        a1["syncProblem"]["instructions"]
            .as_str()
            .is_some_and(|w| w.contains("could not take its turn")),
        "{a1}"
    );
    server.stop();
}

/// While an uninstall has stopped the syncs, it takes the copies out from the account list it reads: an account is
/// not removed meanwhile, so its copies go with the others.
#[test]
fn an_account_stays_while_an_uninstall_takes_the_copies_out() {
    let f = Fixture::new();
    write(&f.home.path().join(".claude/CLAUDE.md"), "# Main's rules\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    let server = f.start();
    add(server.addr, "claude", &claude, "Work");
    // The uninstall's stop, as `warden unhook` leaves it before it reads the account list.
    write(
        &f.data.path().join(warden_core::in_step::STOP_FILE),
        "uninstalling\n",
    );
    let removed = call(server.addr, "DELETE", "/api/accounts/a1", None);
    assert_eq!(removed.status, 409, "{}", removed.body);
    assert!(
        removed.body.contains("being uninstalled"),
        "{}",
        removed.body
    );
    assert_eq!(account(server.addr, "a1")["id"], "a1");
    let saved = warden_core::store::load::<warden_core::store::Settings>(
        f.data.path(),
        warden_core::store::SETTINGS_FILE,
    )
    .expect("settings");
    assert!(saved.accounts.iter().any(|a| a.id == "a1"));
    assert!(read(&claude.join("CLAUDE.md")).starts_with(CLAUDE_START));
    server.stop();
}

/// The turn to write cannot be taken when Warden starts: each account says so, with Retry, instead of nothing.
#[test]
fn a_sync_that_could_not_run_at_start_shows_on_the_accounts() {
    let f = Fixture::new();
    write(&f.home.path().join(".claude/CLAUDE.md"), "# Main's rules\n");
    let claude = f.claude_folder(".claude-work", "work@example.com", "fixture-claude");
    let settings = warden_core::store::Settings {
        setup_done: true,
        next_id: 2,
        accounts: vec![warden_core::store::AccountConfig {
            id: "a1".into(),
            label: "Work".into(),
            provider: warden_core::model::Provider::Claude,
            folder: claude.clone(),
            enabled: true,
            identity: None,
        }],
        ..Default::default()
    };
    warden_core::store::save(f.data.path(), warden_core::store::SETTINGS_FILE, &settings)
        .expect("settings");
    // The turn's file cannot be opened: a folder stands in its place.
    std::fs::create_dir_all(f.data.path().join(warden_core::in_step::LOCK_FILE))
        .expect("in the way");
    let server = f.start();
    eventually("the start's sync problem on the account", || {
        account(server.addr, "a1")["syncProblem"]["instructions"]
            .as_str()
            .is_some_and(|w| w.contains("could not take its turn"))
    });
    assert_eq!(account(server.addr, "a1")["syncProblem"]["removal"], false);
    server.stop();
}
