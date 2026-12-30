//! Warden's own rules as tests (`warden-plan.md`, Review, layer 1), using the `warden-rules` harness, applied to the
//! real server started in this process with fixture account folders and a stand-in usage endpoint. Never delete or
//! weaken one of these tests to make the suite pass.

mod common;

use common::{Fixture, call, codex_token_count, cookie, eventually, raw};
use std::net::SocketAddr;
use warden_core::policy::{ALLOWED_OUTBOUND_HOSTS, BIND_IP};
use warden_rules::hook_data::{assert_not_kept, canary_text};
use warden_rules::secrets::{assert_no_token, canary_refresh_token, canary_token};
use warden_rules::{hosts, memory_history, net};

#[test]
fn the_codex_apps_folder_is_left_alone() {
    use std::sync::Arc;
    use warden_core::model::Provider;
    use warden_server::app::App;
    let f = Fixture::new();
    let codex = f.codex_folder(
        ".codex",
        "private@example.com",
        &canary_token("private-codex"),
    );
    common::write(
        &codex.join("sessions/nested/session.jsonl"),
        "private fixture session\n",
    );
    common::write(&codex.join("hooks.json"), r#"{"hooks":{"Stop":[]}}"#);
    common::write(&codex.join("config.toml"), "model = 'private'\n");
    let before = common::folder_bytes(&codex);
    let work = f.claude_folder(".claude-work", "work@example.com", "work-fixture");
    // Even a hand-edited v2 file cannot smuggle a protected folder into readers or watchers.
    let mut settings = warden_core::store::Settings {
        setup_done: true,
        ..Default::default()
    };
    settings.accounts.push(warden_core::store::AccountConfig {
        id: "private".into(),
        label: "Private".into(),
        provider: Provider::Codex,
        folder: codex.clone(),
        enabled: true,
        identity: None,
    });
    warden_core::store::save(f.data.path(), warden_core::store::SETTINGS_FILE, &settings)
        .expect("settings");
    let mut env = f.env();
    env.codex_home = Some(codex.clone());
    let found = warden_core::detect::account_folders(&env);
    assert!(found.iter().all(|(_, folder)| !env.in_codex_app(folder)));
    let app = App::new(
        f.data.path().to_owned(),
        env,
        (
            f.endpoint.clone(),
            f.sign_in_server.clone(),
            f.resets.clone(),
        ),
        Arc::new(|_, _, _, _| panic!("no sign-in")),
        Arc::new(|_| {}),
        Some(f.route_exe.clone()),
        None,
    )
    .expect("app");
    for path in [
        codex.clone(),
        codex.join("sessions"),
        f.home.path().join(".codex-work/../.codex"),
    ] {
        for provider in [Provider::Claude, Provider::Codex] {
            assert_eq!(
                app.add_existing(provider, &path.to_string_lossy(), "Private")
                    .expect_err("refused")
                    .0,
                400
            );
        }
    }
    app.finish_setup(
        &[(
            Provider::Claude,
            work.to_string_lossy().into_owned(),
            "Work".into(),
        )],
        false,
    )
    .expect("setup");
    app.read_claude_usage();
    app.repair_account_hooks("a1").expect("status hook");
    app.repair_account_hooks("main").expect("repair");
    // `~/.warden` as a junction to the Codex app's folder (or main's): never scanned, and no new account is made in it.
    common::write(&f.home.path().join("bin/codex.cmd"), "@echo off");
    let warden = f.home.path().join(".warden");
    let decoy = f.claude_folder(".claude/claude-decoy", "decoy@example.com", "decoy");
    for target in [codex.clone(), f.home.path().join(".claude")] {
        junction::create(&target, &warden).expect("junction");
        let found = warden_core::detect::account_folders(&f.env());
        assert!(
            found
                .iter()
                .all(|(_, folder)| !folder.starts_with(&warden) && folder != &decoy),
            "{target:?}: {found:?}"
        );
        let refused = app.add_new(Provider::Codex, "Spare").expect_err("refused");
        assert!(matches!(refused.0, 400 | 409), "{target:?}: {}", refused.1);
        junction::delete(&warden).expect("unjunction");
        std::fs::remove_dir(&warden).expect("remove junction");
    }
    assert!(!f.home.path().join(".claude/codex-spare").exists());
    assert_eq!(common::folder_bytes(&codex), before);
}

#[test]
fn only_the_usage_endpoint_the_sign_in_server_codex_resets_github_releases_the_changelogs_and_devops_are_allowed()
 {
    hosts::assert_only_known_hosts(ALLOWED_OUTBOUND_HOSTS);
    hosts::assert_request_allowed(
        "https://github.com/Eterion/Warden/releases/latest/download/latest.json",
        ALLOWED_OUTBOUND_HOSTS,
    );
    hosts::assert_request_allowed(
        "https://platform.claude.com/v1/oauth/token",
        ALLOWED_OUTBOUND_HOSTS,
    );
    hosts::assert_request_allowed(warden_core::claude::USAGE_URL, ALLOWED_OUTBOUND_HOSTS);
    hosts::assert_request_allowed(
        warden_core::codex_resets::RESETS_URL,
        ALLOWED_OUTBOUND_HOSTS,
    );
    // Using a limit reset: Claude's claim and Codex's redeem go to the same hosts.
    hosts::assert_request_allowed(
        &warden_core::claude::reset_url("org-acme"),
        ALLOWED_OUTBOUND_HOSTS,
    );
    hosts::assert_request_allowed(
        warden_core::codex_resets::REDEEM_URL,
        ALLOWED_OUTBOUND_HOSTS,
    );
    // News: the changelogs' feeds.
    for feed in warden_core::news::FEEDS {
        hosts::assert_request_allowed(feed.url, ALLOWED_OUTBOUND_HOSTS);
    }
}

/// The policy constant only; `server_listens_on_loopback_only` checks the address the server really listens on.
#[test]
fn server_binds_to_loopback_only() {
    net::assert_loopback_v4(SocketAddr::new(BIND_IP, 0));
}

#[test]
fn server_listens_on_loopback_only() {
    let f = Fixture::new();
    let server = f.start();
    net::assert_loopback_v4(server.addr);
    server.stop();
}

#[test]
fn server_checks_the_host_header() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    let cookie = cookie(&server);
    net::assert_host_header_checked(addr.port(), |host| {
        let mut headers: Vec<(&str, &str)> = host.map(|h| vec![("Host", h)]).unwrap_or_default();
        headers.push(("Cookie", &cookie));
        raw(addr, "GET", "/api/state", &headers, None).status == 200
    });
    server.stop();
}

#[test]
fn server_checks_the_origin() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    let host = format!("127.0.0.1:{}", addr.port());
    let cookie = cookie(&server);
    net::assert_origin_checked(addr.port(), &[], |origin| {
        let mut headers = vec![("Host", host.as_str()), ("Cookie", &cookie)];
        if let Some(o) = origin {
            headers.push(("Origin", o));
        }
        // A request that changes something, as another web page would send it.
        raw(
            addr,
            "PUT",
            "/api/settings",
            &headers,
            Some(r#"{"theme":"dark"}"#),
        )
        .status
            == 200
    });
    server.stop();
}

/// A web page's GET without an Origin (an image or a script pointed at the server) is refused by its
/// `Sec-Fetch-Site`, the long poll among them, so no other page can hold the request workers.
#[test]
fn server_checks_the_fetch_site() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    let host = format!("127.0.0.1:{}", addr.port());
    let cookie = cookie(&server);
    let get = |path: &str, site: Option<&str>| {
        let mut headers = vec![("Host", host.as_str()), ("Cookie", cookie.as_str())];
        if let Some(s) = site {
            headers.push(("Sec-Fetch-Site", s));
        }
        raw(addr, "GET", path, &headers, None).status == 200
    };
    net::assert_fetch_site_checked(|site| get("/api/state", site));
    // The long poll: only the refusals, which answer at once (an accepted one would wait out its 50 seconds).
    for (site, accepted) in net::fetch_site_cases() {
        if !accepted {
            assert!(
                !get("/api/state/wait?since=999999999", site),
                "rule broken: the long poll answered Sec-Fetch-Site {site:?}"
            );
        }
    }
    server.stop();
}

/// Only requests with this run's token in their cookie are answered: the API, the long poll and the page alike.
#[test]
fn server_checks_the_token() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    let host = format!("127.0.0.1:{}", addr.port());
    let send = |method: &str, path: &str, cookie: Option<&str>, body: Option<&str>| {
        let mut headers = vec![("Host", host.as_str())];
        if let Some(c) = cookie {
            headers.push(("Cookie", c));
        }
        raw(addr, method, path, &headers, body).status
    };
    let (name, value) = (server.token.cookie_name(), server.token.value());
    net::assert_token_checked(name, value, |c| send("GET", "/api/state", c, None) == 200);
    net::assert_token_checked(name, value, |c| {
        send("PUT", "/api/settings", c, Some(r#"{"theme":"dark"}"#)) == 200
    });
    // The page and the long poll: only the refusals (the page is not built here; the long poll would wait).
    for (cookie, accepted) in net::token_cases(name, value) {
        if !accepted {
            for (method, path) in [("GET", "/"), ("GET", "/api/state/wait?since=999999999")] {
                assert_eq!(
                    send(method, path, cookie.as_deref(), None),
                    403,
                    "rule broken: {method} {path} answered Cookie {cookie:?}"
                );
            }
        }
    }
    // The token in the address works only for the page, and only as itself.
    for path in [
        format!("/api/state?token={value}"),
        "/?token=wrong".to_owned(),
        "/?token=".to_owned(),
    ] {
        assert_eq!(send("GET", &path, None, None), 403, "{path}");
    }
    server.stop();
}

/// The address the server prints trades the token for a cookie and takes it out of the address bar.
#[test]
fn the_printed_address_trades_the_token_for_a_cookie() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    assert_eq!(
        server.url(),
        format!("http://{addr}/?token={}", server.token.value())
    );
    let host = format!("127.0.0.1:{}", addr.port());
    let path = format!("/settings?x=1&token={}", server.token.value());
    let reply = raw(addr, "GET", &path, &[("Host", &host)], None);
    assert_eq!(reply.status, 303);
    assert_eq!(reply.header("Location"), Some("/settings?x=1"));
    assert_eq!(
        reply.header("Set-Cookie"),
        Some(format!("{}; Path=/; HttpOnly; SameSite=Strict", cookie(&server)).as_str())
    );
    // Opened again with the cookie already set: the token still leaves the address bar.
    let again = raw(
        addr,
        "GET",
        &path,
        &[("Host", &host), ("Cookie", &cookie(&server))],
        None,
    );
    assert_eq!(again.status, 303);
    assert_eq!(again.header("Location"), Some("/settings?x=1"));
    server.stop();
}

/// Every answer carries the strict Content-Security-Policy, and the server's log never shows the token.
#[test]
fn server_sends_a_strict_csp() {
    let f = Fixture::new();
    let server = f.start();
    let addr = server.addr;
    let host = format!("127.0.0.1:{}", addr.port());
    let replies = [
        ("GET /api/state", call(addr, "GET", "/api/state", None)),
        ("GET /api/nothing", call(addr, "GET", "/api/nothing", None)),
        ("GET /", call(addr, "GET", "/", None)),
        // Refused: no token, another page, the hooks' old route.
        (
            "no token",
            raw(addr, "GET", "/api/state", &[("Host", &host)], None),
        ),
        (
            "another Origin",
            raw(
                addr,
                "GET",
                "/api/state",
                &[("Host", &host), ("Origin", "https://example.com")],
                None,
            ),
        ),
        (
            "POST /api/events",
            call(addr, "POST", "/api/events?account=nobody", Some("{}")),
        ),
    ];
    for (what, reply) in replies {
        let csp = reply.header("Content-Security-Policy").expect(what);
        warden_rules::csp::assert_strict(csp, &[]);
    }
    let token = server.token.value().to_owned();
    server.stop();
    assert!(!f.log_text().contains(&token), "the log shows the token");
}

/// The token the user pastes goes to Azure DevOps and the store, and nowhere else: no answer, log line or file of
/// Warden's data folder has it, whether DevOps takes it or not.
#[test]
fn the_devops_token_stays_in_the_credential_store() {
    use warden_core::devops::{Refused, TokenStore};
    let f = Fixture::new();
    f.devops
        .items
        .lock()
        .expect("lock")
        .push((1, "Bug", "New", "One", "Ann", 0));
    let (refused, kept) = (canary_token("devops-refused"), canary_token("devops-kept"));
    let server = f.start_with(Some(std::sync::Arc::new(common::FakeDesktop::default())));
    let addr = server.addr;
    let connect = |token: &str| {
        let body =
            serde_json::json!({ "organization": "example", "project": "Example", "token": token });
        call(addr, "PUT", "/api/devops", Some(&body.to_string()))
    };
    let mut answers = Vec::new();
    *f.devops.refuse.lock().expect("lock") = Some(Refused::Token);
    answers.push(("a refused token", connect(&refused)));
    assert_eq!(answers[0].1.status, 409, "{}", answers[0].1.body);
    assert!(f.devops_token.get().expect("store").is_none());
    *f.devops.refuse.lock().expect("lock") = None;
    answers.push(("a token DevOps takes", connect(&kept)));
    assert_eq!(answers[1].1.status, 200, "{}", answers[1].1.body);
    for (what, method, path, body) in [
        ("the items", "GET", "/api/devops", None),
        ("a reading", "POST", "/api/devops/read", None),
        ("the state", "GET", "/api/state", None),
        (
            "an opened item",
            "POST",
            "/api/devops/open",
            Some(r#"{"item": 1}"#),
        ),
        // Not in the expected shape: the answer never repeats what it was given.
        (
            "a broken request",
            "PUT",
            "/api/devops",
            Some(r#"{"token": ["#),
        ),
    ] {
        answers.push((what, call(addr, method, path, body)));
    }
    server.stop();
    // The rolling log is a file of the data folder too.
    for (path, bytes) in common::folder_bytes(f.data.path()) {
        let text = String::from_utf8_lossy(&bytes);
        for token in [&refused, &kept] {
            assert_no_token(&path.to_string_lossy(), &text, token);
        }
    }
    for token in [&refused, &kept] {
        for (what, reply) in &answers {
            assert_no_token(what, &reply.head, token);
            assert_no_token(what, &reply.body, token);
        }
        assert_no_token("the log", &f.log_text(), token);
    }
    // It did reach DevOps, and the store has it until the user disconnects.
    let sent = f.devops.sent.lock().expect("lock").clone();
    assert!(sent.iter().any(|(_, _, token)| *token == kept));
    let stored = f.devops_token.get().expect("store").expect("kept");
    assert_eq!(stored.expose(), kept);
    let server = f.start();
    assert_eq!(call(server.addr, "DELETE", "/api/devops", None).status, 200);
    assert!(f.devops_token.get().expect("store").is_none());
    server.stop();
}

/// The time worked is kept as numbers alone: no title, prompt, tool input, folder, branch, session id or account of
/// the chats it comes from.
#[test]
fn the_time_worked_keeps_only_numbers() {
    let f = Fixture::new();
    f.devops
        .items
        .lock()
        .expect("lock")
        .push((5011, "Bug", "Active", "Wrong totals", "Ann", 0));
    let folder = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    let transcript = folder.join("projects").join("p").join("s1.jsonl");
    let title = serde_json::json!({ "type": "custom-title", "customTitle": "5011 Wrong totals", "sessionId": "session-one" });
    common::write(&transcript, &format!("{title}\n"));
    let server = f.start();
    let addr = server.addr;
    let body = serde_json::json!({ "provider": "claude", "folder": folder, "label": "Work" });
    let added = call(addr, "POST", "/api/accounts", Some(&body.to_string())).json();
    let account = added["accounts"][0]["id"].as_str().expect("id").to_owned();
    let connect = r#"{"organization": "example", "project": "Example Project", "token": "made-up-token-made-up-token"}"#;
    assert_eq!(call(addr, "PUT", "/api/devops", Some(connect)).status, 200);
    for name in ["UserPromptSubmit", "PreToolUse"] {
        let event = serde_json::json!({
            "session_id": "session-one", "hook_event_name": name, "cwd": f.home.path().join("shop"),
            "transcript_path": transcript, "prompt": canary_text("prompt"),
            "tool_name": "Bash", "tool_input": { "command": canary_text("tool input") },
        });
        assert!(common::hook_event(f.data.path(), &account, &event));
    }
    server.app.count_work();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    server.app.count_work();
    server.stop();
    let text = std::fs::read_to_string(f.data.path().join("worked.json")).expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&text).expect("json");
    let keys = |v: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<_> = v.as_object().expect("object").keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&saved), ["organization", "since", "worked"]);
    assert_eq!(saved["organization"], "example");
    let worked = saved["worked"].as_array().expect("worked");
    assert_eq!(worked.len(), 1, "{text}");
    assert_eq!(keys(&worked[0]), ["at", "numbers"]);
    assert_eq!(worked[0]["numbers"], serde_json::json!([5011]));
    for mark in worked[0]["at"].as_array().expect("marks") {
        let mark = mark.as_array().expect("a mark");
        assert!(
            mark.len() == 2 && mark.iter().all(serde_json::Value::is_i64),
            "{text}"
        );
    }
}

/// Whatever the page is asked for, every request that leaves for Azure DevOps only reads.
#[test]
fn warden_never_changes_anything_in_devops() {
    let check = |at: &warden_core::devops::Connection, request: &warden_core::devops::Request| {
        let url = request.url(at);
        hosts::assert_request_allowed(&url, ALLOWED_OUTBOUND_HOSTS);
        hosts::assert_only_reads_devops(request.method(), &url, request.body().is_some());
    };
    let f = Fixture::new();
    *f.devops.items.lock().expect("lock") = vec![
        (1, "Bug", "Ready for test", "One", "Tess", 0),
        (2, "Task", "Active", "Two", "Ann", 1),
        (3, "Task", "Active", "Three", "Ann", 9),
        (4, "Bug", "Ready for test", "Four", "Tess", 0),
    ];
    *f.devops.older.lock().expect("lock") = vec![4];
    *f.devops.pulls.lock().expect("lock") = vec![(70, 1, false)];
    let server = f.start_with(Some(std::sync::Arc::new(common::FakeDesktop::default())));
    let addr = server.addr;
    let connect = r#"{"organization": "example", "project": "Example Project", "token": "made-up-token-made-up-token"}"#;
    for (method, path, body) in [
        ("PUT", "/api/devops", Some(connect)),
        ("GET", "/api/devops", None),
        ("POST", "/api/devops/read", None),
        ("POST", "/api/devops/older", None),
        ("GET", "/api/devops", None),
        ("GET", "/api/devops/items/1", None),
        ("POST", "/api/devops/open", Some(r#"{"item": 1}"#)),
        ("POST", "/api/devops/open", Some(r#"{"pullRequest": 70}"#)),
        ("DELETE", "/api/devops", None),
    ] {
        let reply = call(addr, method, path, body);
        assert_eq!(reply.status, 200, "{method} {path}: {}", reply.body);
    }
    server.stop();
    let sent = f.devops.sent.lock().expect("lock").clone();
    // Types, categories, two queries, the items, the user's pull requests, what one is linked to and a parent; twice,
    // for the connection and the asked reading. Then the search for older items, and a reading with them (its types are
    // known). Last an item, its steps, its history and its pull request.
    assert_eq!(sent.len(), 27, "{sent:?}");
    for (at, request, _) in &sent {
        check(at, request);
    }
    // And everything else the reader could ever send.
    let at = warden_core::devops::Connection::new("example", "Example Project").expect("names");
    for request in warden_core::devops::Request::one_of_each() {
        check(&at, &request);
    }
}

#[test]
fn tokens_never_reach_logs_or_responses() {
    let f = Fixture::new();
    let old_access = canary_token("own-old");
    let old_refresh = canary_refresh_token("own-old");
    let new_access = canary_token("own-new");
    let new_refresh = canary_refresh_token("own-new");
    f.claude_folder(".claude", "main@example.com", "main-app-never-sent");
    let own = f.main_sign_in("main@example.com", &old_access, &old_refresh, 0);
    f.sign_in_server
        .answers
        .lock()
        .expect("lock")
        .push_back(Ok(warden_core::mainlogin::Renewed {
            access_token: new_access.clone().into(),
            refresh_token: Some(new_refresh.clone().into()),
            expires_in: 28_800,
        }));
    let claude_token = canary_token("claude");
    let codex_token = canary_token("codex");
    let claude = f.claude_folder(".claude-work", "ann@acme.example", &claude_token);
    let codex = f.codex_folder(".codex-work", "ann@acme.example", &codex_token);
    common::write(
        &codex.join("sessions/2026/11/07/rollout-1.jsonl"),
        &format!(
            "{}\n",
            codex_token_count("2026-11-07T10:00:00Z", 12.0, 31.0)
        ),
    );
    *f.resets.answer.lock().expect("lock") = Some((200, common::RESETS_ANSWER.to_owned()));
    // The Claude accounts' answer lists a limit reset, so one can be used.
    let mut claude_answer: serde_json::Value =
        serde_json::from_str(common::CLAUDE_ANSWER).expect("answer");
    claude_answer["cedar_ember"] = serde_json::json!({"eligible": true, "grants": [
        {"id": "grant-r", "resets_left": 1, "ends_at": null, "clears": ["five_hour", "seven_day"]}
    ]});
    *f.endpoint.answer.lock().expect("lock") = Some((200, claude_answer.to_string()));
    let server = f.start();
    let addr = server.addr;

    let mut answers = Vec::new();
    answers.push((
        "GET /api/setup/candidates",
        call(addr, "GET", "/api/setup/candidates", None),
    ));
    let add = |provider: &str, folder: &std::path::Path, label: &str| {
        let body = serde_json::json!({ "provider": provider, "folder": folder, "label": label })
            .to_string();
        call(addr, "POST", "/api/accounts", Some(&body))
    };
    answers.push((
        "POST /api/accounts (Claude)",
        add("claude", &claude, "Work"),
    ));
    answers.push(("POST /api/accounts (Codex)", add("codex", &codex, "Codex")));
    answers.push((
        "POST /api/usage/refresh",
        call(addr, "POST", "/api/usage/refresh", None),
    ));
    eventually("the Codex reading", || {
        call(addr, "GET", "/api/state", None).json()["accounts"][1]["usage"].is_object()
    });
    eventually("the Codex account's resets", || {
        call(addr, "GET", "/api/state", None).json()["accounts"][1]["resets"][0].is_object()
    });
    // Using a reset of each: each login goes only to its own provider's stand-in.
    let use_reset = |account: &str, reset: &str| {
        call(
            addr,
            "POST",
            &format!("/api/accounts/{account}/resets/use"),
            Some(&serde_json::json!({ "resetId": reset }).to_string()),
        )
    };
    answers.push(("use main's reset", use_reset("main", "grant-r")));
    answers.push(("use the Claude account's reset", use_reset("a1", "grant-r")));
    answers.push(("use the Codex account's reset", use_reset("a2", "credit-1")));
    // And refused: the provider says no.
    *f.endpoint.claim_answer.lock().expect("lock") = Some((401, claude_token.clone()));
    let refused = use_reset("a1", "grant-r");
    assert_eq!(refused.status, 409, "{}", refused.body);
    assert_no_token("refused use of a reset", &refused.body, &claude_token);
    answers.push(("GET /api/state", call(addr, "GET", "/api/state", None)));
    server.stop();

    let claims: Vec<(String, String)> = f
        .endpoint
        .claims
        .lock()
        .expect("lock")
        .iter()
        .map(|(token, organization, ..)| (token.clone(), organization.clone()))
        .collect();
    assert_eq!(
        claims,
        vec![
            (new_access.clone(), "org-acme".to_owned()),
            (claude_token.clone(), "org-acme".to_owned()),
            (claude_token.clone(), "org-acme".to_owned()),
        ],
        "main's reset goes with Warden's own sign-in, the account's with its own login"
    );
    let redeemed = f.resets.redeemed.lock().expect("lock").clone();
    assert_eq!(redeemed.len(), 1);
    assert_eq!(
        (
            redeemed[0].0.as_str(),
            redeemed[0].1.as_str(),
            redeemed[0].2.as_str()
        ),
        (codex_token.as_str(), "ws-1", "credit-1")
    );
    assert!(f.log_text().contains("Work: reset used (Full reset)"));
    assert!(
        f.log_text()
            .contains("Codex: reset used (Full reset (Weekly + 5 hr))")
    );
    assert!(
        f.log_text()
            .contains("Work: reset refused (HTTP 401: the login has expired)")
    );

    assert_eq!(
        *f.sign_in_server.tokens_seen.lock().expect("lock"),
        vec![old_refresh.clone()]
    );
    let own_saved = std::fs::read_to_string(own.join(".credentials.json")).expect("own login");
    assert!(own_saved.contains(&new_access) && own_saved.contains(&new_refresh));
    // The token was read, and sent only to the usage endpoint.
    assert!(
        f.endpoint
            .tokens_seen
            .lock()
            .expect("lock")
            .iter()
            .any(|t| t == &claude_token),
        "the usage endpoint was called with the account's token"
    );
    // The Codex access token was read, and sent only to ChatGPT's backend with its account id.
    let resets_seen = f.resets.seen.lock().expect("lock").clone();
    assert!(!resets_seen.is_empty());
    assert!(
        resets_seen
            .iter()
            .all(|(token, account)| token == &codex_token && account == "ws-1"),
        "only the Codex account's own access token goes to the resets endpoint"
    );
    assert!(
        !f.endpoint
            .tokens_seen
            .lock()
            .expect("lock")
            .contains(&codex_token)
    );
    let state = answers.last().expect("state").1.json();
    assert_eq!(
        state["accounts"][1]["resets"][0]["title"],
        "Full reset (Weekly + 5 hr)"
    );
    assert_eq!(
        state["accounts"][0]["usage"]["fiveHour"]["usedPercent"],
        61.0
    );
    assert_eq!(
        state["accounts"][1]["identity"]["email"],
        "ann@acme.example"
    );

    for token in [
        &claude_token,
        &codex_token,
        &old_access,
        &old_refresh,
        &new_access,
        &new_refresh,
    ] {
        // The renewal is logged (when it holds until), never the login.
        assert!(
            f.log_text()
                .contains("renewed Warden's sign-in to main; it holds until "),
            "{}",
            f.log_text()
        );
        assert_no_token("server log", &f.log_text(), token);
        assert_no_token("log file", &log_files(&f), token);
        for (place, reply) in &answers {
            assert_eq!(reply.status, 200, "{place}: {}", reply.body);
            assert_no_token(place, &reply.body, token);
        }
        for (file, bytes) in common::folder_bytes(f.data.path()) {
            if file == std::path::Path::new("main-sign-in/.credentials.json") {
                continue;
            }
            assert_no_token(
                &file.to_string_lossy(),
                &String::from_utf8_lossy(&bytes),
                token,
            );
        }
        for file in ["settings.json", "readings.json"] {
            let saved = std::fs::read_to_string(f.data.path().join(file)).expect("saved file");
            assert_no_token(file, &saved, token);
        }
    }
}

#[test]
fn account_logins_are_never_written() {
    use std::sync::Arc;
    use warden_core::model::Provider;
    use warden_server::app::App;
    let f = Fixture::new();
    let app_token = canary_token("app");
    let expired_token = canary_token("expired");
    let own_refresh = canary_refresh_token("own");
    let main = f.claude_folder(".claude", "main@example.com", &app_token);
    // Main's instructions and a skill: adding the accounts keeps them in step with main, and no login is written.
    common::write(&main.join("CLAUDE.md"), "# Main's rules\n");
    common::write(&main.join("skills/timelog/SKILL.md"), "main's skill\n");
    let fresh = f.claude_folder(".claude-fresh", "fresh@example.com", &canary_token("fresh"));
    let expired = f.claude_folder(".claude-expired", "expired@example.com", &expired_token);
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(expired.join(".credentials.json")).expect("login"))
            .expect("json");
    value["claudeAiOauth"]["expiresAt"] = 0.into();
    common::write(&expired.join(".credentials.json"), &value.to_string());
    let before: Vec<_> = [&main, &fresh, &expired]
        .iter()
        .map(|folder| std::fs::read(folder.join(".credentials.json")).expect("before"))
        .collect();
    f.main_sign_in("main@example.com", &canary_token("own"), &own_refresh, 0);
    f.sign_in_server
        .answers
        .lock()
        .expect("lock")
        .push_back(Ok(warden_core::mainlogin::Renewed {
            access_token: canary_token("own-new").into(),
            refresh_token: Some(canary_refresh_token("own-new").into()),
            expires_in: 28_800,
        }));
    let app = App::new(
        f.data.path().to_owned(),
        f.env(),
        (
            f.endpoint.clone(),
            f.sign_in_server.clone(),
            f.resets.clone(),
        ),
        Arc::new(|_, _, _, _| panic!("no sign-in")),
        Arc::new(|_| {}),
        Some(f.route_exe.clone()),
        None,
    )
    .expect("app");
    for (folder, label) in [(&fresh, "Fresh"), (&expired, "Expired")] {
        app.add_existing(Provider::Claude, &folder.to_string_lossy(), label)
            .expect("account");
    }
    app.read_claude_usage();
    app.read_claude_usage();
    for folder in [&fresh, &expired] {
        assert!(folder.join("CLAUDE.md").is_file() && folder.join("skills/timelog").is_dir());
    }
    for (folder, bytes) in [&main, &fresh, &expired].iter().zip(before) {
        assert_eq!(
            std::fs::read(folder.join(".credentials.json")).expect("after"),
            bytes
        );
    }
    assert_eq!(
        *f.sign_in_server.tokens_seen.lock().expect("lock"),
        vec![own_refresh]
    );
    assert!(
        !f.endpoint
            .tokens_seen
            .lock()
            .expect("lock")
            .contains(&app_token)
    );
    assert!(
        !f.endpoint
            .tokens_seen
            .lock()
            .expect("lock")
            .contains(&expired_token)
    );
}

/// Keeping the Warden accounts in step with main, on a test home, through every path that does it (the sync when
/// Warden starts, main's changes, a switch off and on, Retry, removal): each writes only the accounts' `CLAUDE.md` or
/// `AGENTS.md` and Warden's marked skill copies. Never a login file, `settings.json`, `.claude.json`, `config.toml`,
/// main's folder or the Codex app's, and nothing through a link. No `warden.exe` is given, so no hook is written.
#[test]
fn keeping_accounts_in_step_writes_only_their_instructions_and_skill_copies() {
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use warden_core::in_step::{CLAUDE_START, CODEX_START, FOLDER_MARKER, MARKER};
    use warden_core::model::Provider;
    use warden_rules::account_writes::{self, Markers, assert_only_sync_writes, snapshot};
    use warden_server::app::App;
    let f = Fixture::new();
    let home = f.home.path();
    let main = home.join(".claude");
    common::write(
        &main.join("CLAUDE.md"),
        "# Main's rules\n- Never save to memory.\n",
    );
    common::write(&main.join("skills/timelog/SKILL.md"), "main's skill\n");
    common::write(&main.join("skills/synced/app/SKILL.md"), "the app's\n");
    let app_codex = f.codex_folder(".codex", "private@example.com", &canary_token("app"));
    common::write(&app_codex.join("AGENTS.md"), "the Codex app's own\n");
    let two = f.claude_folder(
        ".warden/claude-two",
        "two@example.com",
        &canary_token("two"),
    );
    common::write(&two.join("settings.json"), "{\"model\":\"fixture\"}\n");
    common::write(&two.join("CLAUDE.md"), "# Its own\n");
    let one = f.codex_folder(".warden/codex-one", "one@example.com", &canary_token("one"));
    common::write(&one.join("config.toml"), "model = 'fixture'\n");
    // One account's skills folder is a junction to a folder outside it; another account's folder itself is one.
    let elsewhere = home.join("elsewhere");
    common::write(&elsewhere.join("note.md"), "elsewhere\n");
    let linked = f.claude_folder(
        ".warden/claude-linked",
        "linked@example.com",
        &canary_token("linked"),
    );
    junction::create(&elsewhere, linked.join("skills")).expect("junction");
    let through = home.join(".warden/claude-through");
    junction::create(&elsewhere, &through).expect("junction");
    // And one reached through a junction on the way to it: a plain folder in a linked parent.
    f.claude_folder(
        "behind-real/claude-behind",
        "behind@example.com",
        &canary_token("behind"),
    );
    junction::create(home.join("behind-real"), home.join(".warden-linked")).expect("junction");
    let behind = home.join(".warden-linked/claude-behind");
    let accounts = [
        ("a1", Provider::Claude, &two),
        ("a2", Provider::Codex, &one),
        ("a3", Provider::Claude, &linked),
        ("a4", Provider::Claude, &through),
        ("a5", Provider::Claude, &behind),
    ];
    let settings = warden_core::store::Settings {
        setup_done: true,
        next_id: 6,
        accounts: accounts
            .iter()
            .map(|(id, provider, folder)| warden_core::store::AccountConfig {
                id: (*id).into(),
                label: (*id).into(),
                provider: *provider,
                folder: (*folder).clone(),
                enabled: true,
                identity: None,
            })
            .collect(),
        ..Default::default()
    };
    warden_core::store::save(f.data.path(), warden_core::store::SETTINGS_FILE, &settings)
        .expect("settings");
    let log = Arc::new(Mutex::new(String::new()));
    let lines = Arc::clone(&log);
    let app = App::new(
        f.data.path().to_owned(),
        f.env(),
        (
            f.endpoint.clone(),
            f.sign_in_server.clone(),
            f.resets.clone(),
        ),
        Arc::new(|_, _, _, _| panic!("no sign-in")),
        Arc::new(move |line| {
            let mut l = lines.lock().expect("lock");
            l.push_str(line);
            l.push('\n');
        }),
        None,
        None,
    )
    .expect("app");
    let relative: Vec<(std::path::PathBuf, account_writes::Provider)> = accounts
        .iter()
        .map(|(_, provider, folder)| {
            (
                folder.strip_prefix(home).expect("in the home").to_owned(),
                match provider {
                    Provider::Claude => account_writes::Provider::Claude,
                    Provider::Codex => account_writes::Provider::Codex,
                },
            )
        })
        .collect();
    let relative: Vec<(&Path, account_writes::Provider)> =
        relative.iter().map(|(p, k)| (p.as_path(), *k)).collect();
    let protected = |s: &warden_rules::account_writes::Snapshot| {
        s.iter()
            .filter(|(path, _)| {
                [
                    ".claude",
                    ".codex",
                    "elsewhere",
                    "behind-real",
                    "added-real",
                ]
                .iter()
                .any(|p| path.starts_with(p))
                    || path.file_name().is_some_and(|n| {
                        [
                            ".credentials.json",
                            "auth.json",
                            "settings.json",
                            ".claude.json",
                            "config.toml",
                        ]
                        .iter()
                        .any(|name| n == *name)
                    })
            })
            .map(|(p, e)| (p.clone(), e.clone()))
            .collect::<Vec<_>>()
    };
    let start = snapshot(home);
    let step = |what: &str, act: &dyn Fn()| {
        let before = snapshot(home);
        act();
        let after = snapshot(home);
        let markers = Markers {
            copy: MARKER,
            folder: FOLDER_MARKER,
        };
        assert_only_sync_writes(&before, &after, &relative, markers);
        assert_ne!(before, after, "{what} kept nothing in step");
    };
    let account = |id: &str| {
        let state = serde_json::to_value(app.state()).expect("state");
        state["accounts"]
            .as_array()
            .expect("accounts")
            .iter()
            .find(|a| a["id"] == id)
            .cloned()
            .unwrap_or_default()
    };
    let problem = |id: &str| account(id)["syncProblem"].clone();

    step("the sync at start", &|| app.sync_with_main(true));
    let claude_md = std::fs::read_to_string(two.join("CLAUDE.md")).expect("CLAUDE.md");
    assert!(claude_md.starts_with(CLAUDE_START) && claude_md.ends_with("# Its own\n"));
    let agents = std::fs::read_to_string(one.join("AGENTS.md")).expect("AGENTS.md");
    assert!(agents.starts_with(CODEX_START) && agents.contains("- Never save to memory."));
    for folder in [&two, &one] {
        assert!(folder.join("skills/timelog").join(MARKER).is_file());
        assert!(!folder.join("skills/synced").exists());
    }
    assert!(linked.join("CLAUDE.md").is_file());
    assert!(problem("a1").is_null() && problem("a2").is_null());
    assert!(
        problem("a3")["skills"]
            .as_str()
            .is_some_and(|w| w.contains("link"))
    );
    assert!(
        problem("a4")["instructions"]
            .as_str()
            .is_some_and(|w| w.contains("account folder is a link"))
    );
    assert!(
        problem("a5")["instructions"]
            .as_str()
            .is_some_and(|w| w.contains("reached through a link"))
    );
    // Added through a junction: refused before anything is written, and nothing is written through it.
    f.claude_folder(
        "added-real/claude-added",
        "added@example.com",
        &canary_token("added"),
    );
    junction::create(home.join("added-real"), home.join("via-junction")).expect("junction");
    let before = snapshot(home);
    let chosen = home.join("via-junction").join("claude-added");
    let refused = app
        .add_existing(Provider::Claude, &chosen.to_string_lossy(), "Added")
        .expect_err("refused");
    assert_eq!(
        (refused.0, refused.1.as_str()),
        (
            400,
            "That folder is a link or junction, or reached through one; Warden writes nothing through one."
        )
    );
    assert_eq!(snapshot(home), before);
    assert!(account("a6").is_null());

    // Main changes (the user's own edit), then the sync that follows it.
    common::write(&main.join("CLAUDE.md"), "# Main's rules\n- Two.\n");
    common::write(&main.join("skills/review/SKILL.md"), "review\n");
    step("main's change", &|| app.sync_with_main(false));
    assert!(
        std::fs::read_to_string(one.join("AGENTS.md"))
            .expect("AGENTS.md")
            .contains("- Two.")
    );
    step("a switch off", &|| {
        app.update_account("a2", None, Some(false)).expect("off");
    });
    assert!(!one.join("AGENTS.md").exists() && !one.join("skills").exists());
    step("a switch on", &|| {
        // No warden.exe: the status hook is refused, and the account is in step all the same.
        let _ = app.update_account("a2", None, Some(true));
    });
    assert!(one.join("AGENTS.md").is_file());
    // A copy taken out by hand comes back with Retry.
    std::fs::remove_dir_all(two.join("skills/review")).expect("remove");
    step("Retry", &|| app.sync_account("a1").expect("retry"));
    step("removal", &|| app.remove_account("a1").expect("removed"));
    assert_eq!(
        std::fs::read_to_string(two.join("CLAUDE.md")).expect("CLAUDE.md"),
        "# Its own\n"
    );
    assert!(!two.join("skills").exists());
    // Main itself is never written, and Retry on it is refused.
    assert_eq!(app.sync_account("main").expect_err("refused").0, 400);
    // Main's own changes aside, its folder, the Codex app's, what the links point to and every login and settings file
    // are as they were.
    let now = snapshot(home);
    let unchanged = |s: &warden_rules::account_writes::Snapshot| {
        protected(s)
            .into_iter()
            // Made by the test after the first snapshot; every step after it is checked by the rule.
            .filter(|(p, _)| !p.starts_with(".claude") && !p.starts_with("added-real"))
            .collect::<Vec<_>>()
    };
    assert_eq!(unchanged(&now), unchanged(&start));
    // The log says what was synced or why not, never the text.
    let log = log.lock().expect("lock").clone();
    assert!(
        log.contains("a1: in step with main (CLAUDE.md block added, skill timelog copied)"),
        "{log}"
    );
    assert!(log.contains("a3: couldn't sync main's skills:"), "{log}");
    assert!(
        !log.contains("Never save to memory") && !log.contains("- Two."),
        "{log}"
    );
}

/// Main's own folder a junction: nothing of main's is read through it for the accounts, nothing is written in any of
/// them, and each says why, through the sync at start and an account added.
#[test]
fn main_s_folder_as_a_link_is_never_read_for_the_accounts() {
    use std::sync::Arc;
    use warden_core::model::Provider;
    use warden_rules::account_writes::snapshot;
    use warden_server::app::App;
    let f = Fixture::new();
    let home = f.home.path();
    let real = home.join("main-real");
    std::fs::rename(home.join(".claude"), &real).expect("moved aside");
    common::write(&real.join("CLAUDE.md"), "# Main's rules\n");
    common::write(&real.join("skills/timelog/SKILL.md"), "main's skill\n");
    junction::create(&real, home.join(".claude")).expect("junction");
    let two = f.claude_folder(
        ".warden/claude-two",
        "two@example.com",
        &canary_token("two"),
    );
    let three = f.claude_folder(
        ".warden/claude-three",
        "three@example.com",
        &canary_token("three"),
    );
    let settings = warden_core::store::Settings {
        setup_done: true,
        next_id: 2,
        accounts: vec![warden_core::store::AccountConfig {
            id: "a1".into(),
            label: "Two".into(),
            provider: Provider::Claude,
            folder: two.clone(),
            enabled: true,
            identity: None,
        }],
        ..Default::default()
    };
    warden_core::store::save(f.data.path(), warden_core::store::SETTINGS_FILE, &settings)
        .expect("settings");
    let app = App::new(
        f.data.path().to_owned(),
        f.env(),
        (
            f.endpoint.clone(),
            f.sign_in_server.clone(),
            f.resets.clone(),
        ),
        Arc::new(|_, _, _, _| panic!("no sign-in")),
        Arc::new(|_| {}),
        None,
        None,
    )
    .expect("app");
    let before = snapshot(home);
    app.sync_with_main(true);
    app.add_existing(Provider::Claude, &three.to_string_lossy(), "Three")
        .expect("added");
    assert_eq!(snapshot(home), before);
    let state = serde_json::to_value(app.state()).expect("state");
    for a in state["accounts"].as_array().expect("accounts") {
        for part in ["instructions", "skills"] {
            assert!(
                a["syncProblem"][part]
                    .as_str()
                    .is_some_and(|w| w.contains("Main's folder is a link")),
                "{a}"
            );
        }
    }
}

/// With hooks on, nothing is written through a link or junction to an account folder: one added through it is refused
/// up front (Add account and first-run setup); one stored through it earlier gets no hook (at start, Repair, switching
/// it on), and switching it off and removing it write nothing there.
#[test]
fn an_account_folder_through_a_link_gets_nothing_written_with_hooks_on() {
    use std::sync::Arc;
    use warden_core::model::Provider;
    use warden_rules::account_writes::snapshot;
    use warden_server::app::App;
    let f = Fixture::new();
    let home = f.home.path();
    common::write(&home.join(".claude/CLAUDE.md"), "# Main's rules\n");
    common::write(
        &home.join(".claude/skills/timelog/SKILL.md"),
        "main's skill\n",
    );
    f.claude_folder(
        "stored-real/claude-stored",
        "stored@example.com",
        &canary_token("stored"),
    );
    junction::create(home.join("stored-real"), home.join("via-stored")).expect("junction");
    f.claude_folder(
        "added-real/claude-added",
        "added@example.com",
        &canary_token("added"),
    );
    junction::create(home.join("added-real"), home.join("via-added")).expect("junction");
    let settings = warden_core::store::Settings {
        setup_done: true,
        next_id: 2,
        accounts: vec![warden_core::store::AccountConfig {
            id: "a1".into(),
            label: "Stored".into(),
            provider: Provider::Claude,
            folder: home.join("via-stored/claude-stored"),
            enabled: true,
            identity: None,
        }],
        ..Default::default()
    };
    warden_core::store::save(f.data.path(), warden_core::store::SETTINGS_FILE, &settings)
        .expect("settings");
    let targets = || {
        (
            snapshot(&home.join("stored-real")),
            snapshot(&home.join("added-real")),
        )
    };
    let before = targets();
    let app = App::new(
        f.data.path().to_owned(),
        f.env(),
        (
            f.endpoint.clone(),
            f.sign_in_server.clone(),
            f.resets.clone(),
        ),
        Arc::new(|_, _, _, _| panic!("no sign-in")),
        Arc::new(|_| {}),
        Some(f.route_exe.clone()),
        None,
    )
    .expect("app");
    // Hooks are on: a plain account added gets its status hook.
    let plain = f.claude_folder(
        ".warden/claude-plain",
        "plain@example.com",
        &canary_token("plain"),
    );
    app.add_existing(Provider::Claude, &plain.to_string_lossy(), "Plain")
        .expect("added");
    assert!(
        std::fs::read_to_string(plain.join("settings.json"))
            .expect("hooks")
            .contains("warden")
    );
    let through = home.join("via-added/claude-added");
    let refused = app
        .add_existing(Provider::Claude, &through.to_string_lossy(), "Added")
        .expect_err("refused");
    assert_eq!(refused.0, 400, "{}", refused.1);
    app.restart_setup().expect("setup again");
    let refused = app
        .finish_setup(
            &[(
                Provider::Claude,
                through.to_string_lossy().into_owned(),
                "Added".into(),
            )],
            false,
        )
        .expect_err("refused");
    assert!(refused.1.contains("link or junction"), "{}", refused.1);
    app.sync_with_main(true);
    app.repair_hooks();
    let repair = app.repair_account_hooks("a1").expect_err("refused");
    assert_eq!(repair.0, 409, "{}", repair.1);
    app.update_account("a1", None, Some(false))
        .expect("switched off");
    let on = app
        .update_account("a1", None, Some(true))
        .expect_err("no hook");
    assert_eq!(on.0, 409, "{}", on.1);
    app.remove_account("a1").expect("removed");
    assert_eq!(targets(), before);
}

/// Everything in the data folder's rolling log files; there is at least one, holding the server's lines.
fn log_files(f: &Fixture) -> String {
    let dir = f.data.path().join("logs");
    let mut text = String::new();
    for e in std::fs::read_dir(&dir).expect("the log folder") {
        text.push_str(&std::fs::read_to_string(e.expect("entry").path()).expect("a log file"));
    }
    assert!(
        text.contains("Warden "),
        "the log file holds the server's lines"
    );
    text
}

#[test]
fn prompts_and_tool_inputs_never_kept() {
    let f = Fixture::new();
    let claude = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    let server = f.start();
    let addr = server.addr;
    let body =
        serde_json::json!({ "provider": "claude", "folder": claude, "label": "Work" }).to_string();
    assert_eq!(call(addr, "POST", "/api/accounts", Some(&body)).status, 200);
    let id = call(addr, "GET", "/api/state", None).json()["accounts"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();

    let prompt = canary_text("prompt");
    let input = canary_text("tool input");
    let events = [
        serde_json::json!({ "session_id": "s1", "hook_event_name": "SessionStart", "cwd": f.home.path() }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "UserPromptSubmit", "prompt": prompt }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": input } }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": input } }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": prompt }),
    ];
    let mut answers = Vec::new();
    for e in events {
        // What the hook sends: `warden event` keeps only the contract's fields.
        let mut kept = warden_core::pipe::HookEvent::from_hook_input(e.to_string().as_bytes())
            .expect("an event");
        kept.parent_session_id = Some("main-session".into());
        kept.app_session_id = Some(APP_CHAT.into());
        let message = warden_core::pipe::Message {
            account: id.clone(),
            event: kept,
        };
        let sent = String::from_utf8(message.to_line()).expect("utf-8");
        assert_eq!(
            warden_core::pipe::Message::read(sent.as_bytes())
                .expect("allowed fields")
                .event
                .parent_session_id
                .as_deref(),
            Some("main-session")
        );
        // The app's id is one of the fields; what else could stand in for it is dropped.
        assert!(sent.contains(APP_CHAT));
        let forged = sent.replace(APP_CHAT, &prompt);
        let forged = warden_core::pipe::Message::read(forged.as_bytes()).expect("dropped");
        assert_eq!(forged.event.app_session_id, None);
        answers.push(sent);
        assert!(warden_core::pipe::send(f.data.path(), &message).is_ok());
    }
    // And the server refuses a message that carries more, even from the user's own process.
    let leaky = format!(
        r#"{{"account":"{id}","event":{{"session_id":"s2","hook_event_name":"UserPromptSubmit","parent_session_id":"main-session","prompt":"{prompt}"}}}}"#
    );
    assert!(warden_core::pipe::Message::read(leaky.as_bytes()).is_err());
    let state = call(addr, "GET", "/api/state", None);
    assert_eq!(
        state.json()["sessions"][0]["doing"],
        "Asks to run a command"
    );
    answers.push(state.body);
    server.stop();

    for canary in [&prompt, &input] {
        assert_not_kept("server log", &f.log_text(), canary);
        assert_not_kept("log file", &log_files(&f), canary);
        for answer in &answers {
            assert_not_kept("what the hook sent, or an API answer", answer, canary);
        }
        for file in ["settings.json", "readings.json"] {
            let saved = std::fs::read_to_string(f.data.path().join(file)).expect("saved file");
            assert_not_kept(file, &saved, canary);
        }
    }
}

/// The app's own id of a chat.
const APP_CHAT: &str = "local_0a1b2c3d-0000-4000-8000-00000000000f";

/// Beside pages Warden opens one kind of link: a chat's own in the Claude app, only for a chat it shows, by the id the
/// app gave it. That id stays in memory.
#[test]
fn only_a_shown_chats_own_link_is_opened_in_the_claude_app() {
    let f = Fixture::new();
    f.main_sign_in(
        "main@example.com",
        "own-access",
        "own-refresh",
        9_999_999_999_999,
    );
    let work = f.claude_folder(".claude-work", "work@example.com", "work-token");
    let desktop = std::sync::Arc::new(common::FakeDesktop::default());
    let server = f.start_with(Some(desktop.clone()));
    let addr = server.addr;
    let body = serde_json::json!({ "provider": "claude", "folder": work, "label": "Work" });
    assert_eq!(
        call(addr, "POST", "/api/accounts", Some(&body.to_string())).status,
        200
    );
    let state = || call(addr, "GET", "/api/state", None);
    let account = state().json()["accounts"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let hear = |account: &str, id: &str, app: Option<&str>, parent: Option<&str>| {
        let event = warden_core::pipe::HookEvent {
            session_id: Some(id.into()),
            hook_event_name: Some("UserPromptSubmit".into()),
            app_session_id: app.map(str::to_owned),
            parent_session_id: parent.map(str::to_owned),
            ..Default::default()
        };
        let account = account.to_owned();
        let message = warden_core::pipe::Message { account, event };
        warden_core::pipe::send(f.data.path(), &message).expect("sent");
    };
    let open = |id: &str| {
        let body = serde_json::json!({ "id": id }).to_string();
        call(addr, "POST", "/api/sessions/open", Some(&body))
    };
    hear("main", "chat", Some(APP_CHAT), None);
    hear("main", "terminal", None, None);
    // Started from a chat, these have its id: on another account, or on main's own, by a chat Warden knows or not.
    hear(&account, "delegated", Some(APP_CHAT), Some("chat"));
    hear("main", "inner", Some(APP_CHAT), Some("chat"));
    hear("main", "orphan", Some(APP_CHAT), Some("gone"));
    for (id, status) in [
        ("chat", 200),
        ("terminal", 404),
        ("delegated", 404),
        ("inner", 404),
        ("orphan", 404),
        (APP_CHAT, 404),
    ] {
        assert_eq!(open(id).status, status, "{id}");
        let sessions = state().json()["sessions"].clone();
        let shown = sessions.as_array().expect("sessions").iter();
        let in_app = shown.filter(|s| s["id"] == id).any(|s| s["inApp"] == true);
        assert_eq!(in_app, status == 200, "{id}");
    }
    // It goes on in a terminal: no chat of the app any more.
    hear("main", "chat", None, None);
    assert_eq!(open("chat").status, 404);
    hear("main", "chat", Some(APP_CHAT), None);
    let shown = state().body;
    server.stop();

    let opened = desktop.opened.lock().expect("lock").clone();
    assert_eq!(opened.len(), 1, "{opened:?}");
    hosts::assert_opens_one_chat(&opened[0]);
    assert!(opened[0].ends_with(APP_CHAT));
    assert_not_kept("the state", &shown, APP_CHAT);
    for (path, bytes) in common::folder_bytes(f.data.path()) {
        let text = String::from_utf8_lossy(&bytes);
        assert_not_kept(&path.to_string_lossy(), &text, APP_CHAT);
    }

    // Without the desktop app there is nothing to open it with.
    let f = Fixture::new();
    let server = f.start();
    let event = warden_core::pipe::HookEvent {
        session_id: Some("chat".into()),
        hook_event_name: Some("UserPromptSubmit".into()),
        app_session_id: Some(APP_CHAT.into()),
        ..Default::default()
    };
    let account = "main".to_owned();
    let message = warden_core::pipe::Message { account, event };
    warden_core::pipe::send(f.data.path(), &message).expect("sent");
    let body = Some(r#"{"id": "chat"}"#);
    let reply = call(server.addr, "POST", "/api/sessions/open", body);
    assert_eq!(reply.status, 400, "{}", reply.body);
    server.stop();
}

/// The daily pick of News is given the changelogs' entries, versions and the skills' names and lines: nothing about a
/// project, session, account or folder. News asks only the changelogs' own hosts, and only what is allowed.
#[test]
fn the_daily_pick_gets_nothing_private() {
    let f = Fixture::new();
    f.news.claude_entry("a", "A public entry", "What it is.");
    common::write(&f.home.path().join("bin/claude.cmd"), "@echo off");
    let (label, project, prompt) = (
        canary_text("label"),
        canary_text("project"),
        canary_text("prompt"),
    );
    let email = "private-person@example.com";
    let folder = f.claude_folder(".claude-private-folder", email, "private-token");
    common::write(&f.home.path().join(".claude/CLAUDE.md"), &prompt);
    common::write(
        &f.home.path().join(".claude/skills/take/SKILL.md"),
        &format!("---\ndescription: Take it. {prompt}\n---\n{prompt}\n"),
    );
    let server = f.start();
    let addr = server.addr;
    let body = serde_json::json!({ "provider": "claude", "folder": folder, "label": label });
    assert_eq!(
        call(addr, "POST", "/api/accounts", Some(&body.to_string())).status,
        200
    );
    let id = call(addr, "GET", "/api/state", None).json()["accounts"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let cwd = f.home.path().join(&project);
    let event = serde_json::json!({ "session_id": "private-session", "hook_event_name": "UserPromptSubmit", "prompt": prompt, "cwd": cwd });
    assert!(common::hook_event(f.data.path(), &id, &event));
    assert_eq!(call(addr, "POST", "/api/news/check", None).status, 200);
    eventually("a pick", || !f.news.picks.lock().expect("lock").is_empty());
    server.stop();

    let picks = f.news.picks.lock().expect("lock");
    let message = &picks[0].3;
    assert!(message.contains("A public entry") && message.contains("/take (Take it)"));
    for canary in [&label, &project, &prompt] {
        assert_not_kept("the daily pick's message", message, canary);
    }
    for private in [email, "private-", f.home.path().to_str().expect("path")] {
        assert!(
            !message.contains(private),
            "rule broken: the daily pick is given {private}"
        );
    }
    for (url, _) in f.news.asked.lock().expect("lock").iter() {
        hosts::assert_request_allowed(url, ALLOWED_OUTBOUND_HOSTS);
        hosts::assert_request_allowed(url, &["claude.com", "learn.chatgpt.com", "github.com"]);
    }
    // It has no tool to act with, and none of the user's setup.
    let args = warden_core::fallback::pick_args();
    let tools = args.iter().position(|a| *a == "--tools").expect("--tools");
    assert_eq!(args[tools + 1], "", "rule broken: the daily pick has tools");
    assert!(args.contains(&"--safe-mode") && args.contains(&"--strict-mcp-config"));
}

#[test]
fn transcripts_read_only_for_their_title() {
    let f = Fixture::new();
    let claude = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    let server = f.start();
    let addr = server.addr;
    let body =
        serde_json::json!({ "provider": "claude", "folder": claude, "label": "Work" }).to_string();
    assert_eq!(call(addr, "POST", "/api/accounts", Some(&body)).status, 200);
    let id = call(addr, "GET", "/api/state", None).json()["accounts"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // A transcript holds the conversation; only its title record may be read from it.
    let message = canary_text("transcript message");
    let projects = claude.join("projects").join("p");
    std::fs::create_dir_all(&projects).expect("mkdir");
    let transcript = projects.join("s1.jsonl");
    let lines = [
        serde_json::json!({ "type": "user", "message": { "role": "user", "content": message } }),
        serde_json::json!({ "type": "custom-title", "customTitle": "Payroll export", "sessionId": "s1" }),
        serde_json::json!({ "type": "assistant", "message": { "content": message } }),
        // Claude Code's generated title never replaces the session's own.
        serde_json::json!({ "type": "ai-title", "aiTitle": "Generated name", "sessionId": "s1" }),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&transcript, text).expect("transcript");
    // Without a custom title, the generated one names the session; nothing else in its record or the transcript is
    // kept.
    let generated = projects.join("s3.jsonl");
    let lines = [
        serde_json::json!({ "type": "user", "message": { "role": "user", "content": message } }),
        serde_json::json!({ "type": "ai-title", "aiTitle": "Fix the login", "sessionId": "s3", "note": message }),
        serde_json::json!({ "type": "assistant", "message": { "content": message } }),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&generated, text).expect("transcript");
    // A transcript path outside the account's folder is not read at all.
    let outside = f.home.path().join("s2.jsonl");
    std::fs::write(
        &outside,
        "{\"type\":\"custom-title\",\"customTitle\":\"Outside\"}\n",
    )
    .expect("outside");

    let events = [
        serde_json::json!({ "session_id": "s1", "hook_event_name": "SessionStart", "cwd": f.home.path(), "transcript_path": transcript }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "Stop", "transcript_path": transcript }),
        serde_json::json!({ "session_id": "s2", "hook_event_name": "SessionStart", "cwd": f.home.path(), "transcript_path": outside }),
        serde_json::json!({ "session_id": "s3", "hook_event_name": "SessionStart", "cwd": f.home.path(), "transcript_path": generated }),
    ];
    let mut answers = Vec::new();
    for e in events {
        // As the status hook sends it, over the pipe.
        assert!(common::hook_event(f.data.path(), &id, &e));
    }
    let state = call(addr, "GET", "/api/state", None);
    let name = |sid: &str| {
        state.json()["sessions"]
            .as_array()
            .expect("sessions")
            .iter()
            .find(|s| s["id"] == sid)
            .map(|s| s["name"].clone())
            .expect("session")
    };
    assert_eq!(name("s1"), "Payroll export");
    assert_eq!(name("s3"), "Fix the login");
    assert_ne!(name("s2"), "Outside");
    answers.push(state.body.clone());
    server.stop();

    assert_not_kept("server log", &f.log_text(), &message);
    for answer in &answers {
        assert_not_kept("an API answer", answer, &message);
    }
    for file in ["settings.json", "readings.json"] {
        let saved = std::fs::read_to_string(f.data.path().join(file)).expect("saved file");
        assert_not_kept(file, &saved, &message);
    }
}

/// The part the copies of this binary play in a stand-in tree (`memory_history_keeps_only_what_is_allowed`).
#[test]
fn memory_helper() {
    common::memory_helper();
}

/// Every file in the data folder's memory folder, by name.
fn memory_files(data: &std::path::Path) -> Vec<(String, String)> {
    std::fs::read_dir(data.join("memory"))
        .expect("the memory folder")
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(e.path()).expect("a memory file"),
            )
        })
        .collect()
}

#[test]
fn memory_history_keeps_only_what_is_allowed() {
    let f = Fixture::new();
    let claude = f.claude_folder(".claude-work", "ann@acme.example", "t1");
    let server = f.start();
    let addr = server.addr;
    let body =
        serde_json::json!({ "provider": "claude", "folder": claude, "label": "Work" }).to_string();
    assert_eq!(call(addr, "POST", "/api/accounts", Some(&body)).status, 200);
    let id = call(addr, "GET", "/api/state", None).json()["accounts"][0]["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // Secrets where a process's command line, environment and path would be read, and where the hook's prompt and
    // tool input arrive.
    let command_line = canary_text("command line");
    let environment = canary_text("environment");
    let path = canary_text("path");
    let prompt = canary_text("prompt");
    let input = canary_text("tool input");
    let marker = path.rsplit(' ').next().expect("marker").to_owned();
    let project = f.home.path().join("Warden");
    std::fs::create_dir_all(&project).expect("project");
    // The session's own title names a folder: the history keeps the title, never the path in it.
    let titled = claude.join("projects").join("p").join("s1.jsonl");
    common::write(
        &titled,
        &format!(
            "{}\n",
            serde_json::json!({ "type": "custom-title", "customTitle": format!("Investigate {} now", project.display()), "sessionId": "s1" })
        ),
    );
    let tree = common::StandIn::start(&common::StandInSpec {
        folder: &f.home.path().join(format!("programs {marker}")),
        data_dir: f.data.path(),
        account: &id,
        session_id: "s1",
        cwd: &project,
        mib: 8,
        extra_arg: &command_line,
        extra_env: &environment,
        transcript: Some(&titled),
    });
    for e in [
        serde_json::json!({ "session_id": "s1", "hook_event_name": "UserPromptSubmit", "prompt": prompt }),
        serde_json::json!({ "session_id": "s1", "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": input } }),
    ] {
        assert!(common::hook_event(f.data.path(), &id, &e));
    }
    let mut answers = Vec::new();
    eventually("the session's memory", || {
        let day = common::memory_today(addr);
        let found = common::memory_now(&day, "session", "s1").is_some();
        answers.push(day.to_string());
        found
    });
    server.stop();
    drop(tree);

    let files = memory_files(f.data.path());
    assert!(
        files
            .iter()
            .any(|(name, _)| name == warden_core::memory::LINK_FILE)
    );
    assert!(files.iter().any(|(name, _)| name.ends_with(".jsonl")));
    let home = f.home.path().to_string_lossy().into_owned();
    for (name, text) in &files {
        if name == warden_core::memory::LINK_FILE {
            memory_history::assert_linked_only_allowed(name, text);
        } else {
            memory_history::assert_only_allowed(name, text);
        }
        assert!(text.contains("\"project\":\"Warden\""), "{name}: {text}");
        assert!(
            text.contains("\"name\":\"Investigate … now\""),
            "{name}: {text}"
        );
        for kept in [text].into_iter().chain(answers.iter()) {
            for canary in [&command_line, &environment, &path, &prompt, &input] {
                assert_not_kept(name, kept, canary);
            }
            assert!(
                !kept.contains(&home) && !kept.contains(&home.replace('\\', "\\\\")),
                "rule broken: the memory history in {name} keeps a path"
            );
            assert!(
                !kept.to_ascii_lowercase().contains(".exe"),
                "rule broken: the memory history in {name} keeps a process name"
            );
        }
    }
}

#[test]
fn memory_history_is_capped() {
    use warden_core::memory::{
        self, LINK_FILE, MAX_LEFT, MAX_LINK_BYTES, MAX_MINUTES, MAX_SERIES, MAX_TOTAL_BYTES,
        Reading, Recorder,
    };
    let f = Fixture::new();
    let mem = f.data.path().join(memory::DIR);
    let today = memory::today(warden_core::time::now_ms());
    let today_n = warden_core::time::parse_date(&today).expect("today");
    // Forty full days (about 1.3 MB each), far over the days and the total kept.
    let pairs: Vec<String> = (1..=100).map(|n| format!("[{n},1]")).collect();
    let day: String = (0..MAX_MINUTES)
        .map(|m| {
            format!(
                "{{\"m\":{m},\"total\":1,\"used\":1,\"sum\":1,\"s\":[{}]}}\n",
                pairs.join(",")
            )
        })
        .collect();
    for back in 1..40 {
        let date = warden_core::time::date_text(today_n - back);
        common::write(&memory::day_file(&mem, &date), &day);
    }
    // Warden starts: the days past their time and over the total go.
    let server = f.start();
    server.stop();
    let caps = memory_history::Caps {
        oldest: &warden_core::time::date_text(today_n - (memory::KEEP_DAYS - 1)),
        max_total_bytes: MAX_TOTAL_BYTES,
        max_series: MAX_SERIES,
        max_minutes: MAX_MINUTES,
    };
    memory_history::assert_capped(&mem, &caps);

    // A day with more series and minutes than it may hold, recorded as the server records.
    let other = f.data.path().join("busy");
    let start = 1_795_000_000_000 - 1_795_000_000_000 % 86_400_000;
    let mut recorder = Recorder::new_in(&other, start, 0);
    let info = |n: i64| memory::SeriesInfo {
        kind: memory::Kind::Session,
        provider: Some(warden_core::model::Provider::Codex),
        account_id: Some("a1".into()),
        account: Some("Work".into()),
        session_id: Some(format!("session-{n}")),
        parent_session_id: None,
        name: Some(format!("Session {n}")),
        project: Some("Warden".into()),
    };
    for minute in 0..(MAX_MINUTES as i64 + 60) {
        let values = (0..3).map(|k| (info(minute * 3 + k), 1 << 20)).collect();
        let reading = Reading {
            at_ms: start + minute * 60_000 % 86_400_000,
            total: 1 << 35,
            available: 1 << 34,
            values,
        };
        recorder.record_in(&reading, 0).expect("record");
    }
    // The process link file has its own cap even when more processes are in a session's tree.
    let processes: Vec<_> = (10..=10 + MAX_LEFT as u32)
        .map(|pid| memory::Proc {
            pid,
            parent: (pid != 10).then_some(10),
            started: 1,
            private: None,
        })
        .collect();
    let live = memory::Live {
        provider: warden_core::model::Provider::Codex,
        session_id: "session-0".into(),
        parent_session_id: None,
        account_id: "a1".into(),
        account_label: Some("Work".into()),
        other_sign_in: false,
        name: Some("Session 0".into()),
        project: Some("Warden".into()),
        cli: 10,
        last_event_at: start,
    };
    let mut left = memory::LeftRunning::default();
    left.update(&memory::plan(&processes, &[live], 1, &left, start as u64));
    recorder
        .prepare_links(&left)
        .expect("prepare links")
        .expect("pending links")
        .write()
        .expect("write links");
    recorder.finish().expect("finish");
    let caps = memory_history::Caps {
        oldest: "1970-01-01",
        ..caps
    };
    memory_history::assert_capped(&other.join(memory::DIR), &caps);
    let links = std::fs::read_to_string(other.join(memory::DIR).join(LINK_FILE)).expect("links");
    memory_history::assert_linked_only_allowed(LINK_FILE, &links);
    memory_history::assert_linked_capped(LINK_FILE, &links, MAX_LINK_BYTES, MAX_LEFT);
    for (name, text) in memory_files(&other) {
        if name != LINK_FILE {
            memory_history::assert_only_allowed(&name, &text);
        }
    }
}
