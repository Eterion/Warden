//! The DevOps page's API: connecting, reading and forgetting Azure DevOps, on made-up items.

mod common;

use common::{FakeDesktop, Fixture, Reply, call};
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
    // Types, categories, two queries and the items; asked again at once, the reading is still fresh.
    assert_eq!(first, 5);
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
