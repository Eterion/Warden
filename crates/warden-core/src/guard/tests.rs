use super::*;
use crate::testdir::Dir;
use std::path::PathBuf;

struct Fx {
    _dir: Dir,
    env: Env,
    home: PathBuf,
    /// A Warden Codex account's folder.
    warden: String,
}

fn fx(tag: &str) -> Fx {
    let dir = Dir::new(tag);
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".codex").join("sessions")).expect("mkdir");
    let warden = home.join(".warden").join("codex-account");
    std::fs::create_dir_all(&warden).expect("mkdir");
    let env = Env {
        home: Some(home.clone()),
        ..Env::default()
    };
    Fx {
        _dir: dir,
        env,
        home,
        warden: warden.to_string_lossy().into_owned(),
    }
}

impl Fx {
    fn check(&self, command: &str, inherited: Option<&str>) -> Option<Refusal> {
        check(command, inherited.map(Path::new), &self.env)
    }

    fn app(&self) -> String {
        self.home.join(".codex").to_string_lossy().into_owned()
    }
}

const NO_HOME: Option<Refusal> = Some(Refusal::NoHome);
const APP: Option<Refusal> = Some(Refusal::AppFolder);

#[test]
fn a_bare_codex_run_is_refused_and_one_with_a_warden_folder_is_not() {
    let f = fx("guard-bare");
    let w = &f.warden;
    let cases: Vec<(String, Option<Refusal>)> = vec![
        ("codex exec hi".into(), NO_HOME),
        ("ls; codex exec hi".into(), NO_HOME),
        ("ls && codex".into(), NO_HOME),
        ("codex --version".into(), NO_HOME),
        (format!("CODEX_HOME='{w}' codex exec hi"), None),
        (
            format!(
                "CODEX_HOME=\"{w}\" WARDEN_PARENT_SESSION='s1' codex exec --approve-for-me \"x\""
            ),
            None,
        ),
        (
            format!("CODEX_HOME='{w}' codex exec a; codex exec b"),
            NO_HOME,
        ),
        (
            "%USERPROFILE%/AppData/Roaming/npm/codex.cmd exec".into(),
            NO_HOME,
        ),
        ("./node_modules/.bin/codex exec".into(), NO_HOME),
        ("nohup codex exec hi > out.log 2>&1 &".into(), NO_HOME),
        ("npx @openai/codex exec".into(), NO_HOME),
        ("time codex exec".into(), NO_HOME),
        ("start \"\" codex".into(), NO_HOME),
        ("CODEX_HOME= codex exec".into(), NO_HOME),
    ];
    for (command, want) in cases {
        assert_eq!(f.check(&command, None), want, "{command}");
    }
}

#[test]
fn the_codex_apps_folder_is_refused_however_it_is_written() {
    let f = fx("guard-app");
    let app = f.app();
    let mut cases = vec![
        "CODEX_HOME=~/.codex codex exec".to_owned(),
        "CODEX_HOME=~\\.codex codex exec".to_owned(),
        "CODEX_HOME=\"$USERPROFILE/.codex\" codex".to_owned(),
        "CODEX_HOME=${HOME}/.codex/ codex".to_owned(),
        "CODEX_HOME=$HOME/.codex codex".to_owned(),
        "CODEX_HOME=%USERPROFILE%\\.codex codex".to_owned(),
        format!("CODEX_HOME='{app}' codex"),
        format!("CODEX_HOME='{}' codex", app.to_uppercase()),
        format!("CODEX_HOME='{app}\\..\\.codex' codex"),
        format!("CODEX_HOME='{app}\\sessions' codex"),
        format!("export CODEX_HOME='{app}'; codex exec"),
        "$env:CODEX_HOME = \"$env:USERPROFILE\\.codex\"; codex exec".to_owned(),
        "${env:CODEX_HOME} = \"$HOME\\.codex\"; codex exec".to_owned(),
    ];
    // Git Bash's way of writing a drive path.
    let text = f.home.to_string_lossy().replace('\\', "/");
    if let Some((drive, rest)) = text.split_once(":/") {
        cases.push(format!(
            "CODEX_HOME=/{}/{rest}/.codex codex",
            drive.to_lowercase()
        ));
    }
    for command in cases {
        assert_eq!(f.check(&command, None), APP, "{command}");
    }
}

#[test]
fn a_value_it_cannot_expand_is_let_through() {
    let f = fx("guard-unknown");
    for command in [
        "CODEX_HOME=$OTHER codex",
        "CODEX_HOME=$HOMEDRIVE/x codex",
        "CODEX_HOME=%APPDATA%\\x codex",
        "CODEX_HOME=$(cygpath -w ~/.codex) codex",
        "CODEX_HOME=`pwd` codex",
    ] {
        assert_eq!(f.check(command, None), None, "{command}");
    }
}

#[test]
fn earlier_exports_and_the_inherited_folder_count_in_order() {
    let f = fx("guard-order");
    let w = &f.warden;
    let app = f.app();
    let cases: Vec<(String, Option<&str>, Option<Refusal>)> = vec![
        (format!("export CODEX_HOME='{w}'; codex exec"), None, None),
        (format!("export CODEX_HOME='{w}'\ncodex exec"), None, None),
        (
            format!("export A=1 CODEX_HOME='{w}' && codex exec"),
            None,
            None,
        ),
        (
            format!("CODEX_HOME='{w}'; export CODEX_HOME; codex exec"),
            None,
            None,
        ),
        (
            format!("declare -x CODEX_HOME='{w}'; codex exec"),
            None,
            None,
        ),
        // A shell variable that is not exported does not reach codex...
        (format!("CODEX_HOME='{w}'; codex exec"), None, NO_HOME),
        // ...unless it already was.
        (
            format!("CODEX_HOME='{w}'; codex exec"),
            Some(w.as_str()),
            None,
        ),
        ("codex exec".into(), Some(w.as_str()), None),
        ("codex exec".into(), Some(app.as_str()), APP),
        (
            format!("CODEX_HOME='{w}' codex exec"),
            Some(app.as_str()),
            None,
        ),
        ("unset CODEX_HOME; codex".into(), Some(w.as_str()), NO_HOME),
        (
            "Remove-Item Env:CODEX_HOME; codex".into(),
            Some(w.as_str()),
            NO_HOME,
        ),
        (
            "$env:CODEX_HOME = $null; codex".into(),
            Some(w.as_str()),
            NO_HOME,
        ),
        (
            "$env:CODEX_HOME = ''; codex".into(),
            Some(w.as_str()),
            NO_HOME,
        ),
        (format!("env CODEX_HOME='{w}' codex exec"), None, None),
        ("env -u CODEX_HOME codex".into(), Some(w.as_str()), NO_HOME),
        ("env -i codex".into(), Some(w.as_str()), NO_HOME),
        (
            format!("codex exec; export CODEX_HOME='{w}'"),
            None,
            NO_HOME,
        ),
    ];
    for (command, inherited, want) in cases {
        assert_eq!(
            f.check(&command, inherited),
            want,
            "{command} (inherited {inherited:?})"
        );
    }
}

#[test]
fn powershell_and_cmd_forms_are_read() {
    let f = fx("guard-ps");
    let w = &f.warden;
    let cases: Vec<(String, Option<Refusal>)> = vec![
        (format!("$env:CODEX_HOME = '{w}'; codex exec hi"), None),
        (format!("$env:CODEX_HOME='{w}'; codex exec hi"), None),
        (
            format!(
                "& {{ $was = $env:CODEX_HOME; try {{ $env:CODEX_HOME = '{w}'; codex exec hi }} finally {{ $env:CODEX_HOME = $was }} }}"
            ),
            None,
        ),
        (
            "& \"C:\\Users\\<name>\\tools\\codex.cmd\" exec".into(),
            NO_HOME,
        ),
        (
            "& 'C:\\Users\\<name>\\tools\\codex.exe' exec".into(),
            NO_HOME,
        ),
        ("if ($false) { codex --version }".into(), NO_HOME),
        (
            "Get-ChildItem | ForEach-Object { codex exec $_ }".into(),
            NO_HOME,
        ),
        (format!("set \"CODEX_HOME={w}\" && codex exec"), None),
        (format!("set CODEX_HOME={w}&& codex exec"), None),
        ("$was = $env:CODEX_HOME; codex exec".into(), NO_HOME),
    ];
    for (command, want) in cases {
        assert_eq!(f.check(&command, None), want, "{command}");
    }
}

#[test]
fn nested_shells_and_substitutions_are_read() {
    let f = fx("guard-nested");
    let w = &f.warden;
    let cases: Vec<(String, Option<Refusal>)> = vec![
        ("bash -c \"codex exec hi\"".into(), NO_HOME),
        ("bash -lc 'codex exec hi'".into(), NO_HOME),
        (format!("bash -lc 'CODEX_HOME={w} codex exec'"), None),
        (
            format!("export CODEX_HOME='{w}'; bash -c 'codex exec'"),
            None,
        ),
        (format!("CODEX_HOME='{w}' bash -c 'codex exec'"), None),
        ("cmd /c \"codex exec\"".into(), NO_HOME),
        ("cmd.exe /c codex exec x".into(), NO_HOME),
        (format!("cmd /c \"set CODEX_HOME={w}&& codex exec\""), None),
        (
            "powershell -NoProfile -Command \"codex exec\"".into(),
            NO_HOME,
        ),
        (
            format!("pwsh -c \"$env:CODEX_HOME = '{w}'; codex exec\""),
            None,
        ),
        ("echo $(codex exec hi)".into(), NO_HOME),
        ("echo \"$(codex exec hi)\"".into(), NO_HOME),
        ("X=`codex exec`".into(), NO_HOME),
        ("bash run-review.sh".into(), None),
    ];
    for (command, want) in cases {
        assert_eq!(f.check(&command, None), want, "{command}");
    }
}

#[test]
fn text_that_only_mentions_codex_is_let_through() {
    let f = fx("guard-text");
    for command in [
        "echo \"codex exec runs\"",
        "git commit -m 'codex exec without a home'",
        "node -e 'console.log(\"codex exec runs\")'",
        "rg -n \"codex exec\" crates",
        "# codex exec later\nls",
        "ls # then codex exec",
        "cat <<'EOF' > run.sh\ncodex exec hi\nEOF\nls",
        "cat <<-EOF > run.sh\n\tcodex exec hi\n\tEOF\nls",
        "@'\ncodex exec hi\n'@ | Set-Content run.ps1",
        "@\"\ncodex exec hi\n\"@ | Set-Content run.ps1",
        "npm run review:codex -- auto",
        "./codex-review.sh",
        "which codex && where codex && Get-Command codex",
        "command -v codex",
        "cd codex && ls",
        "ls ~/.codex",
    ] {
        assert_eq!(f.check(command, None), None, "{command}");
    }
    // After a heredoc's body, the next line is a command again.
    assert_eq!(
        f.check("cat <<EOF > run.sh\ncodex exec hi\nEOF\ncodex exec", None),
        NO_HOME
    );
}

#[test]
fn the_hook_input_gives_the_tool_and_its_command() {
    let input = serde_json::json!({
        "session_id": "s1",
        "hook_event_name": "PreToolUse",
        "tool_name": "PowerShell",
        "tool_input": { "command": "codex exec", "description": "x" },
    })
    .to_string();
    assert_eq!(
        hook_command(&input),
        Some(("PowerShell".into(), "codex exec".into()))
    );
    let other = input.replace("PowerShell", "Write");
    assert_eq!(hook_command(&other), None);
    assert_eq!(hook_command("not json"), None);
    assert_eq!(hook_command("{\"tool_name\":\"Bash\"}"), None);
}

#[test]
fn the_refusal_names_the_account_for_the_tools_shell_and_never_the_command() {
    let folder = Path::new("C:/Users/<name>/.warden/codex-account");
    let bash = refusal_output(Refusal::NoHome, false, Some(("Codex", folder)));
    let v: serde_json::Value = serde_json::from_str(&bash).expect("json");
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    let reason = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .expect("reason");
    assert!(reason.contains("without `CODEX_HOME`"), "{reason}");
    assert!(
        reason.contains("`CODEX_HOME='C:/Users/<name>/.warden/codex-account'`"),
        "{reason}"
    );
    let ps = refusal_output(Refusal::AppFolder, true, Some(("Codex", folder)));
    assert!(
        ps.contains("$env:CODEX_HOME = 'C:/Users/<name>/.warden/codex-account'"),
        "{ps}"
    );
    assert!(ps.contains("the Codex app's folder"), "{ps}");
    let none = refusal_output(Refusal::NoHome, false, None);
    assert!(none.contains("ask the user"), "{none}");
}

#[test]
fn program_names_drop_paths_and_extensions() {
    assert_eq!(program_name("C:\\Users\\<name>\\npm\\codex.CMD"), "codex");
    assert_eq!(program_name("@openai/codex"), "codex");
    assert_eq!(program_name("codex-review.sh"), "codex-review.sh");
    assert_eq!(program_name(".exe"), ".exe");
}
