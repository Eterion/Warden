//! The DevOps page's API: connecting, reading and forgetting Azure DevOps, on made-up items.

mod common;

use common::{FakeDesktop, Fixture, Reply, call, hook_event, write};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use warden_core::devops::{Refused, Request, TokenStore};

const TOKEN: &str = "made-up-token-made-up-token";

fn items(f: &Fixture) {
    *f.devops.items.lock().expect("lock") = vec![
        (11, "Bug", "Ready for test", "Handed over", "Tess", 0),
        (12, "Task", "Active", "Its fix", "Ann", 11),
        (13, "Bug", "New", "Mine", "Ann", 0),
        (14, "Bug", "Closed", "Done", "Ann", 0),
    ];
}

fn connect(addr: SocketAddr, organization: &str, project: &str, token: Option<&str>) -> Reply {
    let mut body = serde_json::json!({ "organization": organization, "project": project });
    if let Some(token) = token {
        body["token"] = token.into();
    }
    call(addr, "PUT", "/api/devops", Some(&body.to_string()))
}

fn error(reply: &Reply) -> String {
    reply.json()["error"].as_str().expect("error").to_owned()
}

fn requests(f: &Fixture) -> usize {
    f.devops.sent.lock().expect("lock").len()
}

#[test]
fn a_connection_is_tried_kept_and_forgotten() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    let state = || call(addr, "GET", "/api/state", None).json();
    assert!(state()["devops"].is_null());
    let refused = call(addr, "GET", "/api/devops", None);
    assert_eq!(refused.status, 409);
    assert!(error(&refused).contains("Settings"), "{}", refused.body);

    // Refused before anything is sent.
    for (organization, project, token) in [
        ("a/b", "Example", Some(TOKEN)),
        ("example", "a/b", Some(TOKEN)),
        ("example", "Example", None),
        ("example", "Example", Some("short")),
    ] {
        let reply = connect(addr, organization, project, token);
        assert_eq!(
            reply.status, 400,
            "{organization} {project}: {}",
            reply.body
        );
    }
    assert_eq!(requests(&f), 0);

    // Refused by DevOps: nothing is kept.
    for (refusal, says) in [
        (Refused::Token, "does not take the token"),
        (Refused::Forbidden, "Work Items: Read"),
        (Refused::NotFound, "no such organisation or project"),
        (Refused::Failed("no network".into()), "just now"),
        (Refused::Slow, "too long"),
    ] {
        *f.devops.refuse.lock().expect("lock") = Some(refusal);
        let reply = connect(addr, "example", "Example", Some(TOKEN));
        assert_eq!(reply.status, 409);
        assert!(error(&reply).contains(says), "{}", reply.body);
    }
    assert!(state()["devops"].is_null());
    assert!(f.devops_token.get().expect("store").is_none());

    *f.devops.refuse.lock().expect("lock") = None;
    let reply = connect(addr, " example ", "Example", Some(&format!("  {TOKEN}\n")));
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(
        reply.json()["devops"],
        serde_json::json!({ "organization": "example", "project": "Example", "problem": null })
    );
    assert_eq!(
        f.devops_token.get().expect("store").expect("kept").expose(),
        TOKEN
    );
    let view = call(addr, "GET", "/api/devops", None).json();
    let shown: Vec<_> = view["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| (i["id"].as_u64(), i["mine"].as_bool(), i["tasks"].as_u64()))
        .collect();
    assert_eq!(
        shown,
        [
            (Some(11), Some(false), Some(1)),
            (Some(13), Some(true), Some(0))
        ]
    );
    let first = &view["items"][0];
    assert_eq!(first["assignee"], "Tess");
    assert_eq!(first["stage"], "test");
    assert_eq!(first["kind"], "bug");
    assert_eq!(first["typeName"], "Bug");

    // Another project of the same organisation keeps the token; another organisation needs its own.
    assert_eq!(connect(addr, "Example", "Other", None).status, 200);
    let other = connect(addr, "another", "Example", None);
    assert_eq!(other.status, 400);
    assert!(error(&other).contains("token of its own"), "{}", other.body);
    assert_eq!(state()["devops"]["project"], "Other");

    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 200);
    assert!(state()["devops"].is_null());
    assert!(f.devops_token.get().expect("store").is_none());
    assert_eq!(call(addr, "GET", "/api/devops", None).status, 409);
    server.stop();
}

#[test]
fn an_item_comes_with_what_it_is_in_and_the_user_s_tasks_in_it() {
    let f = Fixture::new();
    items(&f);
    f.devops.items.lock().expect("lock").extend([
        (20, "Feature", "Active", "Somebody else's", "Tess", 0),
        (21, "Bug", "Active", "Mine in it", "Ann", 20),
        (22, "Task", "Active", "The fix", "Ann", 21),
        (23, "Bug", "Active", "Not mine and not over mine", "Tess", 0),
    ]);
    // Never the user's: no list of theirs names them.
    *f.devops.older.lock().expect("lock") = vec![20, 23];
    let server = f.start();
    let addr = server.addr;
    assert_eq!(connect(addr, "example", "Example", Some(TOKEN)).status, 200);
    let view = call(addr, "GET", "/api/devops", None).json();
    let of = |list: &str| -> Vec<_> {
        let list = view[list].as_array().expect("list").iter();
        list.map(|i| (i["id"].as_u64(), i["parent"].as_u64()))
            .collect()
    };
    let at = |id, parent| (Some(id), parent);
    assert_eq!(of("items"), [at(11, None), at(13, None), at(21, Some(20))]);
    assert_eq!(of("parents"), [at(20, None)]);
    assert_eq!(of("tasks"), [at(12, Some(11)), at(22, Some(21))]);
    // All of them open, and nothing else does.
    for id in [21, 20, 22] {
        let opened = item(addr, id);
        assert_eq!(opened.status, 200, "{id}: {}", opened.body);
        assert_eq!(opened.json()["item"]["id"], id);
    }
    assert_eq!(item(addr, 23).status, 404);
    server.stop();
}

#[test]
fn a_chat_belongs_to_the_item_its_branch_names() {
    let f = Fixture::new();
    items(&f);
    f.devops.items.lock().expect("lock").extend([
        (5011, "Bug", "Active", "The list is slow", "Ann", 0),
        // Closed and somebody else's: no reading brings it.
        (5012, "Task", "Closed", "Analysis", "Tess", 5011),
    ]);
    let folder = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    let head = f.home.path().join("shop/.git/HEAD");
    write(&head, "ref: refs/heads/main\n");
    let server = f.start();
    let addr = server.addr;
    let body = serde_json::json!({ "provider": "claude", "folder": folder, "label": "Work" });
    let added = call(addr, "POST", "/api/accounts", Some(&body.to_string())).json();
    let account = added["accounts"][0]["id"].as_str().expect("id").to_owned();
    assert_eq!(connect(addr, "example", "Example", Some(TOKEN)).status, 200);
    let send = |name: &str| {
        let event = serde_json::json!({
            "session_id": "s1", "hook_event_name": name, "cwd": f.home.path().join("shop/src"),
        });
        assert!(hook_event(f.data.path(), &account, &event));
        call(addr, "GET", "/api/state", None).json()["sessions"][0].clone()
    };
    assert_eq!(send("SessionStart")["workItems"], serde_json::json!([]));
    // It makes its branch, and says so with its next turn. Until DevOps is asked nobody knows whose number it is.
    write(&head, "ref: refs/heads/fix/5012-slow-list\n");
    assert_eq!(send("UserPromptSubmit")["workItems"], serde_json::json!([]));

    f.devops.sent.lock().expect("lock").clear();
    let before = call(addr, "GET", "/api/state", None).json()["revision"].clone();
    call(addr, "POST", "/api/devops/read", None);
    let asked = Request::Items { ids: vec![5012] };
    let sent = f.devops.sent.lock().expect("lock").clone();
    assert_eq!(sent.iter().filter(|(_, r, _)| *r == asked).count(), 1);
    // The window hears of it.
    let waited = format!("/api/state/wait?since={before}");
    let state = call(addr, "GET", &waited, None).json();
    assert_ne!(state["revision"], before);
    assert_eq!(state["sessions"][0]["workItems"], serde_json::json!([5011]));

    let waits = send("PermissionRequest");
    assert_eq!(waits["state"], "waiting");
    assert!(waits["waitingSince"].is_i64());
    assert_eq!(waits["workItems"], serde_json::json!([5011]));
    write(&head, "ref: refs/heads/main\n");
    assert_eq!(send("Stop")["workItems"], serde_json::json!([]));
    write(&head, "ref: refs/heads/fix/5011\n");
    assert_eq!(
        send("UserPromptSubmit")["workItems"],
        serde_json::json!([5011])
    );
    // Without a connection there are no items to belong to.
    call(addr, "DELETE", "/api/devops", None);
    let state = call(addr, "GET", "/api/state", None).json();
    assert_eq!(state["sessions"][0]["workItems"], serde_json::json!([]));
    server.stop();
}

#[test]
fn an_opened_item_says_how_long_chats_worked_on_it() {
    let f = Fixture::new();
    items(&f);
    f.devops.items.lock().expect("lock").extend([
        (5011, "Bug", "Active", "The list is slow", "Ann", 0),
        (5012, "Task", "Active", "Fix", "Ann", 5011),
        (5013, "Bug", "Active", "So is the search", "Ann", 0),
    ]);
    let folder = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    write(
        &f.home.path().join("shop/.git/HEAD"),
        "ref: refs/heads/fix/5011-5013-slow-list\n",
    );
    let server = f.start();
    let addr = server.addr;
    let body = serde_json::json!({ "provider": "claude", "folder": folder, "label": "Work" });
    let added = call(addr, "POST", "/api/accounts", Some(&body.to_string())).json();
    let account = added["accounts"][0]["id"].as_str().expect("id").to_owned();
    let send = |name: &str| {
        let event = serde_json::json!({
            "session_id": "s1", "hook_event_name": name, "cwd": f.home.path().join("shop"),
        });
        assert!(hook_event(f.data.path(), &account, &event));
    };
    let beats = || {
        for _ in 0..3 {
            server.app.count_work();
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        server.app.count_work();
    };
    let file = f.data.path().join("worked.json");
    // Nothing is counted while Warden is not connected.
    send("UserPromptSubmit");
    beats();
    server.app.finish_work();
    assert!(!file.exists());

    assert_eq!(connect(addr, "example", "Example", Some(TOKEN)).status, 200);
    let opened = || item(addr, 5011).json();
    let before = opened();
    assert!(before["countedSince"].is_i64());
    assert!(before["item"]["time"]["worked"].is_null());
    beats();
    // The next reading finds both items of the branch, and that is kept: one may be gone before the other.
    call(addr, "POST", "/api/devops/read", None);
    let after = opened();
    // The one task the user had open has it. Both were made nobody knows when.
    assert_eq!(after["item"]["steps"][0]["time"]["worked"], 1);
    assert!(after["item"]["time"]["worked"].is_null());
    assert_eq!(after["item"]["time"]["partial"], true);
    send("Stop");
    server.stop();
    let saved = std::fs::read_to_string(&file).expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("json");
    assert_eq!(
        saved["worked"][0]["items"],
        serde_json::json!([[5011, 5011], [5013, 5013]])
    );

    let server = f.start();
    let addr = server.addr;
    call(addr, "GET", "/api/devops", None);
    let kept = item(addr, 5011).json();
    assert_eq!(kept["item"]["steps"][0]["time"]["worked"], 1);
    assert_eq!(kept["countedSince"], before["countedSince"]);
    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 200);
    assert!(!file.exists());
    server.stop();
    assert!(!file.exists());
}

#[test]
fn the_connection_outlives_a_restart_and_reads_only_when_asked() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    assert_eq!(
        connect(server.addr, "example", "Example", Some(TOKEN)).status,
        200
    );
    server.stop();
    let saved = std::fs::read_to_string(f.data.path().join("settings.json")).expect("settings");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("json");
    assert_eq!(
        saved["devops"],
        serde_json::json!({ "organization": "example", "project": "Example" })
    );

    f.devops.sent.lock().expect("lock").clear();
    let server = f.start();
    let addr = server.addr;
    assert_eq!(
        call(addr, "GET", "/api/state", None).json()["devops"]["organization"],
        "example"
    );
    assert_eq!(requests(&f), 0, "nothing is read until the page asks");
    let view = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(view["items"].as_array().expect("items").len(), 2);
    assert!(view["readAt"].is_i64());
    let first = requests(&f);
    // Types, categories, two queries, the items and the user's pull requests; asked again at once, the reading is still
    // fresh.
    assert_eq!(first, 6);
    call(addr, "GET", "/api/devops", None);
    assert_eq!(requests(&f), first);
    call(addr, "POST", "/api/devops/read", None);
    assert_eq!(requests(&f), first * 2);
    server.stop();
}

#[test]
fn a_failed_reading_keeps_the_items_and_says_why() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let read = || call(addr, "POST", "/api/devops/read", None).json();
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Token);
    let view = read();
    assert_eq!(view["items"].as_array().expect("items").len(), 2);
    assert_eq!(view["problem"]["kind"], "token");
    assert_eq!(
        call(addr, "GET", "/api/state", None).json()["devops"]["problem"]["kind"],
        "token"
    );
    read();
    let lines = f.log_text().matches("could not read Azure DevOps").count();
    assert_eq!(lines, 1, "said once: {}", f.log_text());

    // Working again, the problem goes.
    *f.devops.refuse.lock().expect("lock") = None;
    assert!(read()["problem"].is_null());
    assert!(call(addr, "GET", "/api/state", None).json()["devops"]["problem"].is_null());

    // The token gone from Windows' store.
    f.devops_token.remove().expect("remove");
    assert_eq!(read()["problem"]["kind"], "token");
    f.devops_token.set(&TOKEN.to_owned().into()).expect("set");

    // Asked to wait: not even the user's own ask goes out meanwhile.
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Busy { seconds: 60 });
    assert_eq!(read()["problem"]["kind"], "waiting");
    let sent = requests(&f);
    *f.devops.refuse.lock().expect("lock") = None;
    assert_eq!(read()["problem"]["kind"], "waiting");
    // Nor a new connection, also after the old one is gone.
    for _ in 0..2 {
        let reply = connect(addr, "another", "Example", Some(TOKEN));
        assert_eq!(reply.status, 409);
        assert!(error(&reply).contains("asked Warden to wait"));
        call(addr, "DELETE", "/api/devops", None);
    }
    assert_eq!(requests(&f), sent);
    server.stop();
}

#[test]
fn a_wait_asked_for_while_connecting_or_in_a_good_answer_is_kept_to() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    f.devops.wait_s.store(600, Ordering::Relaxed);
    assert_eq!(connect(addr, "example", "Example", Some(TOKEN)).status, 200);
    let sent = requests(&f);
    let view = call(addr, "POST", "/api/devops/read", None).json();
    assert_eq!(requests(&f), sent, "left alone");
    assert_eq!(view["items"].as_array().expect("items").len(), 2);
    assert!(view["problem"].is_null());
    server.stop();

    let f = Fixture::new();
    let server = f.start();
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Busy { seconds: 600 });
    let first = connect(server.addr, "example", "Example", Some(TOKEN));
    assert_eq!(first.status, 409);
    let sent = requests(&f);
    *f.devops.refuse.lock().expect("lock") = None;
    let again = connect(server.addr, "example", "Example", Some(TOKEN));
    assert_eq!(again.status, 409);
    assert_eq!(requests(&f), sent);
    server.stop();
}

/// Settings that cannot be saved leave the connection and its token as they were, together.
#[cfg(windows)]
#[test]
fn a_change_that_cannot_be_saved_changes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    let token = || {
        f.devops_token
            .get()
            .expect("store")
            .map(|t| t.expose().to_owned())
    };
    let project = || {
        call(addr, "GET", "/api/state", None).json()["devops"]["project"]
            .as_str()
            .map(str::to_owned)
    };
    assert_eq!(connect(addr, "example", "Example", Some(TOKEN)).status, 200);
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(f.data.path().join("settings.json"))
        .expect("hold the settings");
    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 500);
    assert_eq!(token().as_deref(), Some(TOKEN));
    let other = "another-made-up-token-another";
    assert_eq!(connect(addr, "example", "Other", Some(other)).status, 500);
    assert_eq!(token().as_deref(), Some(TOKEN));
    assert_eq!(project().as_deref(), Some("Example"));
    drop(held);
    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 200);
    assert_eq!(token(), None);
    server.stop();
}

#[test]
fn only_a_shown_item_and_an_organisations_token_page_open() {
    let f = Fixture::new();
    items(&f);
    let desktop = Arc::new(FakeDesktop::default());
    let server = f.start_with(Some(desktop.clone()));
    let addr = server.addr;
    let open = |body: &str| call(addr, "POST", "/api/devops/open", Some(body)).status;
    // Before it is connected: the page where the token is made.
    assert_eq!(open(r#"{"tokensOf": "example"}"#), 200);
    assert_eq!(open(r#"{"tokensOf": "example.com/x?"}"#), 400);
    assert_eq!(open(r#"{"item": 11}"#), 404);
    connect(addr, "example", "Example Project", Some(TOKEN));
    assert_eq!(open(r#"{"item": 11}"#), 200);
    // Closed, so not on the page; both at once; neither; an address.
    assert_eq!(open(r#"{"item": 14}"#), 404);
    assert_eq!(open(r#"{"item": 11, "tokensOf": "example"}"#), 400);
    assert_eq!(open("{}"), 400);
    assert_eq!(open(r#"{"url": "https://example.com"}"#), 400);
    assert_eq!(
        *desktop.opened.lock().expect("lock"),
        [
            "https://dev.azure.com/example/_usersSettings/tokens",
            "https://dev.azure.com/example/Example%20Project/_workitems/edit/11"
        ]
    );
    server.stop();
    // The demo in a browser opens nothing.
    let server = f.start();
    let body = r#"{"tokensOf": "example"}"#;
    assert_eq!(
        call(server.addr, "POST", "/api/devops/open", Some(body)).status,
        400
    );
    server.stop();
}

fn old_searches(f: &Fixture) -> usize {
    let sent = f.devops.sent.lock().expect("lock");
    sent.iter()
        .filter(|(_, r, _)| matches!(r, Request::OldQuery { .. }))
        .count()
}

fn with_an_older_item(f: &Fixture) {
    items(f);
    let old = (15, "Bug", "Ready for test", "Long ago", "Tess", 0);
    f.devops.items.lock().expect("lock").push(old);
    *f.devops.older.lock().expect("lock") = vec![14, 15];
}

fn ids(view: &serde_json::Value) -> Vec<u64> {
    let items = view["items"].as_array().expect("items");
    items.iter().filter_map(|i| i["id"].as_u64()).collect()
}

#[test]
fn older_items_are_looked_for_apart_and_once() {
    let f = Fixture::new();
    with_an_older_item(&f);
    let server = f.start();
    let addr = server.addr;
    let older = || call(addr, "POST", "/api/devops/older", None);
    assert_eq!(older().status, 409, "not connected");
    connect(addr, "example", "Example", Some(TOKEN));
    let first = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(first["older"], "wanted");
    assert_eq!(ids(&first), [11, 13]);
    assert_eq!(old_searches(&f), 0, "only when the page asks");

    let sent = requests(&f);
    assert_eq!(older().json()["older"], "ready");
    assert_eq!(requests(&f), sent + 1, "the page may be gone: it reads on");
    let whole = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(whole["older"], "ready");
    // 14 is closed since.
    assert_eq!(ids(&whole), [11, 13, 15]);
    let sent = requests(&f);
    assert_eq!(ids(&older().json()), [11, 13, 15]);
    assert_eq!(requests(&f), sent, "found already");
    let again = call(addr, "POST", "/api/devops/read", None).json();
    assert_eq!(ids(&again), [11, 13, 15], "every later reading has them");
    assert_eq!(old_searches(&f), 1);

    // Another connection starts over.
    connect(addr, "example", "Other", None);
    let other = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(other["older"], "wanted");
    assert_eq!(ids(&other), [11, 13]);
    server.stop();
}

#[test]
fn a_search_for_older_items_that_fails_leaves_the_others() {
    let f = Fixture::new();
    with_an_older_item(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Slow);
    let older = || call(addr, "POST", "/api/devops/older", None).json();
    let view = older();
    assert_eq!(view["older"], "failed");
    assert!(view["problem"].is_null(), "{view}");
    assert_eq!(ids(&view), [11, 13]);
    *f.devops.refuse.lock().expect("lock") = None;
    assert_eq!(older()["older"], "failed", "not again at once");
    assert_eq!(old_searches(&f), 1);
    assert!(f.log_text().contains("older items"), "{}", f.log_text());

    // What the user has to fix is said at once.
    connect(addr, "example", "Example", Some(TOKEN));
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Token);
    assert_eq!(older()["problem"]["kind"], "token");
    let state = call(addr, "GET", "/api/state", None).json();
    assert_eq!(state["devops"]["problem"]["kind"], "token");

    // Asked to wait, it was not a failure: it is asked again after that.
    *f.devops.refuse.lock().expect("lock") = None;
    connect(addr, "example", "Example", Some(TOKEN));
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Busy { seconds: 60 });
    let view = older();
    assert_eq!(view["older"], "wanted");
    assert!(view["problem"].is_null(), "{view}");
    server.stop();
}

/// A wait asked for in the answer to either of two that run side by side holds for both.
#[test]
fn a_wait_holds_for_a_reading_and_the_search_beside_it() {
    let f = Fixture::new();
    with_an_older_item(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let held = f.devops.hold.lock().expect("lock");
    let search = std::thread::spawn(move || call(addr, "POST", "/api/devops/older", None));
    common::eventually("the search to start", || old_searches(&f) == 1);
    // The reading is asked to wait while the search runs.
    f.devops.wait_s.store(600, Ordering::Relaxed);
    call(addr, "POST", "/api/devops/read", None);
    drop(held);
    let sent = requests(&f);
    assert_eq!(search.join().expect("search").json()["older"], "ready");
    call(addr, "GET", "/api/devops", None);
    call(addr, "POST", "/api/devops/read", None);
    assert_eq!(requests(&f), sent, "left alone");
    server.stop();
}

/// The search can take a minute: the page reads on and the connection can go meanwhile, and what it finds then is
/// nobody's.
#[test]
fn the_search_for_older_items_holds_nothing_up() {
    let f = Fixture::new();
    with_an_older_item(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let held = f.devops.hold.lock().expect("lock");
    let search = std::thread::spawn(move || call(addr, "POST", "/api/devops/older", None));
    common::eventually("the search to start", || old_searches(&f) == 1);
    let read = call(addr, "POST", "/api/devops/read", None).json();
    assert_eq!(ids(&read), [11, 13]);
    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 200);
    drop(held);
    assert_eq!(search.join().expect("search").status, 409);
    connect(addr, "example", "Example", Some(TOKEN));
    let fresh = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(fresh["older"], "wanted");
    server.stop();
}

#[test]
fn the_items_of_the_users_tasks_are_asked_for_too() {
    let f = Fixture::new();
    items(&f);
    // The parent was never the user's, so no query finds it.
    f.devops.items.lock().expect("lock")[1].5 = 13;
    let server = f.start();
    connect(server.addr, "example", "Example", Some(TOKEN));
    let sent = f.devops.sent.lock().expect("lock").clone();
    let batches: Vec<_> = sent
        .iter()
        .filter_map(|(_, r, _)| match r {
            Request::Items { ids } => Some(ids.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(batches, [vec![11, 12, 13, 14]]);
    server.stop();
}

fn item(addr: SocketAddr, id: u32) -> Reply {
    call(addr, "GET", &format!("/api/devops/items/{id}"), None)
}

#[test]
fn an_opened_item_is_read_once_while_it_is_fresh() {
    let f = Fixture::new();
    items(&f);
    let test = (15, "Task", "New", "Its test", "Tess", 11);
    f.devops.items.lock().expect("lock").push(test);
    // Never the user's, so no list of theirs names it.
    f.devops.older.lock().expect("lock").push(15);
    *f.devops.pulls.lock().expect("lock") = vec![(70, 11, true), (71, 12, false)];
    let desktop = Arc::new(FakeDesktop::default());
    let server = f.start_with(Some(desktop.clone()));
    let addr = server.addr;
    assert_eq!(item(addr, 11).status, 409, "not connected");
    connect(addr, "example", "Example", Some(TOKEN));
    // Closed or unknown, so not on the page; not a number.
    assert_eq!(item(addr, 14).status, 404);
    assert_eq!(call(addr, "GET", "/api/devops/items/x", None).status, 400);

    let sent = requests(&f);
    let view = item(addr, 11).json();
    assert!(
        view["problem"].is_null() && view["readAt"].is_i64(),
        "{view}"
    );
    let opened = &view["item"];
    assert_eq!(opened["title"], "Handed over");
    let step = &opened["steps"][0];
    assert_eq!((&step["id"], &step["mine"]), (&12.into(), &true.into()));
    assert_eq!(step["progress"], "now");
    let pulls: Vec<_> = opened["pullRequests"]
        .as_array()
        .expect("pull requests")
        .iter()
        .map(|p| (p["id"].as_u64(), p["state"].as_str()))
        .collect();
    assert_eq!(
        pulls,
        [(Some(71), Some("review")), (Some(70), Some("merged"))]
    );
    assert!(
        opened["pullRequests"][0]["url"].is_null(),
        "Warden opens it"
    );
    let activity = opened["activity"].as_array().expect("activity");
    assert_eq!(activity[0]["kind"], "pullMerged");
    // The item, its steps, its history and two pull requests; asked again, it is still fresh.
    assert_eq!(requests(&f), sent + 5);
    item(addr, 11);
    assert_eq!(requests(&f), sent + 5);

    // The user's own ask for everything makes the open item old too.
    call(addr, "POST", "/api/devops/read", None);
    let sent = requests(&f);
    item(addr, 11);
    assert_eq!(requests(&f), sent + 5);

    // Its steps and pull requests open in the browser; those of another item do not, but for the user's own tasks, which
    // are in the list.
    let open = |body: &str| call(addr, "POST", "/api/devops/open", Some(body)).status;
    assert_eq!(open(r#"{"item": 15}"#), 200);
    assert_eq!(open(r#"{"pullRequest": 70}"#), 200);
    assert_eq!(open(r#"{"pullRequest": 72}"#), 404);
    assert_eq!(open(r#"{"item": 12, "pullRequest": 70}"#), 400);
    item(addr, 13);
    assert_eq!(open(r#"{"item": 15}"#), 404);
    assert_eq!(open(r#"{"item": 12}"#), 200);
    assert_eq!(open(r#"{"pullRequest": 70}"#), 404);
    assert_eq!(
        *desktop.opened.lock().expect("lock"),
        [
            "https://dev.azure.com/example/Example/_workitems/edit/15",
            "https://dev.azure.com/example/Example/_git/Shop%20front/pullrequest/70",
            "https://dev.azure.com/example/Example/_workitems/edit/12"
        ]
    );
    server.stop();
}

#[test]
fn an_item_that_cannot_be_read_keeps_its_last_reading() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let refuse = |refusal| *f.devops.refuse.lock().expect("lock") = refusal;
    // Never read: only why.
    refuse(Some(Refused::Slow));
    let view = item(addr, 13).json();
    assert!(view["item"].is_null() && view["readAt"].is_null());
    assert_eq!(view["problem"]["kind"], "waiting");
    assert!(f.log_text().contains("could not read an item"));

    let again = || {
        // The list may be refused as well: it is the item that counts here.
        call(addr, "POST", "/api/devops/read", None);
        item(addr, 13).json()
    };
    refuse(None);
    assert!(again()["problem"].is_null());
    refuse(Some(Refused::NotFound));
    let gone = again();
    assert_eq!(gone["item"]["title"], "Mine");
    assert_eq!(gone["problem"]["kind"], "waiting", "nothing to change");

    // A refused token is said above the list too.
    refuse(None);
    again();
    connect(addr, "example", "Example", Some(TOKEN));
    refuse(Some(Refused::Token));
    assert_eq!(item(addr, 13).json()["problem"]["kind"], "token");
    let state = call(addr, "GET", "/api/state", None).json();
    assert_eq!(state["devops"]["problem"]["kind"], "token");

    // Asked to wait, it waits, and says so.
    refuse(None);
    connect(addr, "example", "Example", Some(TOKEN));
    f.devops.wait_s.store(600, Ordering::Relaxed);
    call(addr, "POST", "/api/devops/read", None);
    let sent = requests(&f);
    let view = item(addr, 13).json();
    assert_eq!(requests(&f), sent);
    assert!(view["item"].is_null());
    assert_eq!(view["problem"]["kind"], "waiting");
    server.stop();
}

/// Clicking through the list reads what was clicked last, not everything on the way; and what is read for a connection
/// that is gone is nobody's.
#[test]
fn only_the_item_opened_last_is_read() {
    let f = Fixture::new();
    items(&f);
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let histories = |id: u32| {
        let sent = f.devops.sent.lock().expect("lock");
        sent.iter()
            .filter(|(_, r, _)| matches!(r, Request::Updates { id: of, .. } if *of == id))
            .count()
    };
    let held = f.devops.hold_item.lock().expect("lock");
    let first = std::thread::spawn(move || item(addr, 11));
    common::eventually("the first to be read", || histories(11) == 1);
    let second = std::thread::spawn(move || item(addr, 13));
    std::thread::sleep(std::time::Duration::from_millis(100));
    let third = std::thread::spawn(move || item(addr, 11));
    std::thread::sleep(std::time::Duration::from_millis(100));
    // The list is read meanwhile.
    assert_eq!(call(addr, "POST", "/api/devops/read", None).status, 200);
    drop(held);
    assert_eq!(first.join().expect("first").status, 200);
    assert_eq!(second.join().expect("second").status, 409);
    assert_eq!(third.join().expect("third").status, 200);
    assert_eq!(histories(13), 0);

    let held = f.devops.hold_item.lock().expect("lock");
    let late = std::thread::spawn(move || item(addr, 13));
    common::eventually("the last to be read", || histories(13) == 1);
    assert_eq!(call(addr, "DELETE", "/api/devops", None).status, 200);
    drop(held);
    assert_eq!(late.join().expect("late").status, 409);
    server.stop();
}

#[test]
fn a_closed_item_stays_while_a_pull_request_waits() {
    let f = Fixture::new();
    items(&f);
    *f.devops.pulls.lock().expect("lock") = vec![(70, 14, false), (71, 14, true)];
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let view = call(addr, "GET", "/api/devops", None).json();
    assert_eq!(ids(&view), [11, 13, 14]);
    let closed = &view["items"][2];
    assert_eq!(closed["stage"], "release");
    assert_eq!(closed["pullsWaiting"], 1);
    assert_eq!(item(addr, 14).status, 200);
    // Merged, it is done. The open page keeps what it shows.
    f.devops.pulls.lock().expect("lock")[0].2 = true;
    let view = call(addr, "POST", "/api/devops/read", None).json();
    assert_eq!(ids(&view), [11, 13]);
    assert_eq!(item(addr, 14).status, 200);
    server.stop();
}

/// A release holds the work and is none, so a closed task in one is not hidden behind it, even behind the user's own.
#[test]
fn a_closed_task_in_a_release_stays_while_its_pull_request_waits() {
    let f = Fixture::new();
    *f.devops.items.lock().expect("lock") = vec![
        (11, "Bug", "Active", "Mine", "Ann", 0),
        (12, "Task", "Closed", "Its fix", "Ann", 11),
        (15, "Release", "Active", "January", "Ann", 0),
        (16, "Task", "Closed", "The notes", "Ann", 15),
    ];
    *f.devops.pulls.lock().expect("lock") = vec![(70, 12, false), (71, 16, false)];
    let server = f.start();
    let addr = server.addr;
    connect(addr, "example", "Example", Some(TOKEN));
    let view = call(addr, "GET", "/api/devops", None).json();
    let rows: Vec<_> = view["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| {
            (
                i["id"].as_u64(),
                i["parent"].as_u64(),
                i["pullsWaiting"].as_u64(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (Some(11), None, Some(0)),
            (Some(15), None, Some(0)),
            (Some(16), Some(15), Some(1)),
        ]
    );
    server.stop();
}

#[test]
fn a_token_without_the_right_to_read_code_says_so_and_keeps_the_items() {
    let f = Fixture::new();
    items(&f);
    *f.devops.pulls.lock().expect("lock") = vec![(70, 11, false)];
    f.devops.no_code.store(true, Ordering::Relaxed);
    let server = f.start();
    let addr = server.addr;
    let reply = connect(addr, "example", "Example", Some(TOKEN));
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["devops"]["problem"]["kind"], "token");
    let view = call(addr, "POST", "/api/devops/read", None).json();
    assert_eq!(ids(&view), [11, 13]);
    let says = view["problem"]["message"].as_str().expect("a problem");
    assert!(says.contains("Code: Read"), "{says}");
    let opened = item(addr, 11).json();
    assert_eq!(opened["item"]["pullRequestsRefused"], true);
    assert!(opened["problem"].is_null());
    server.stop();
}
