use super::*;
use crate::testdir::Dir;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use Dialect::{Bash, Cmd, PowerShell};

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
    fn check(&self, dialect: Dialect, command: &str, inherited: Option<&str>) -> Option<Refusal> {
        check(command, dialect, inherited.map(Path::new), &self.env)
    }

    fn app(&self) -> String {
        self.home.join(".codex").to_string_lossy().into_owned()
    }

    fn all(&self, cases: &[(Dialect, String, Option<Refusal>)]) {
        for (dialect, command, want) in cases {
            assert_eq!(
                self.check(*dialect, command, None),
                *want,
                "{dialect:?}: {command}"
            );
        }
    }
}

const NO_HOME: Option<Refusal> = Some(Refusal::NoHome);
const APP: Option<Refusal> = Some(Refusal::AppFolder);

fn s(text: &str) -> String {
    text.to_owned()
}

#[test]
fn a_bare_codex_run_is_refused_and_one_with_a_warden_folder_is_not() {
    let f = fx("guard-bare");
    let w = &f.warden;
    f.all(&[
        (Bash, s("codex exec hi"), NO_HOME),
        (Bash, s("ls; codex exec hi"), NO_HOME),
        (Bash, s("ls && codex"), NO_HOME),
        (Bash, s("codex --version"), NO_HOME),
        (Bash, format!("CODEX_HOME='{w}' codex exec hi"), None),
        (
            Bash,
            format!(
                "CODEX_HOME=\"{w}\" WARDEN_PARENT_SESSION='s1' codex exec --approve-for-me \"x\""
            ),
            None,
        ),
        (
            Bash,
            format!("CODEX_HOME='{w}' codex exec a; codex exec b"),
            NO_HOME,
        ),
        (
            Bash,
            s("%USERPROFILE%/AppData/Roaming/npm/codex.cmd exec"),
            NO_HOME,
        ),
        (Bash, s("./node_modules/.bin/codex exec"), NO_HOME),
        (Bash, s("nohup codex exec hi > out.log 2>&1 &"), NO_HOME),
        (Bash, s("npx @openai/codex exec"), NO_HOME),
        (Bash, s("time codex exec"), NO_HOME),
        (Bash, s("co\\dex exec"), NO_HOME),
        (Bash, s("CODEX_HOME= codex exec"), NO_HOME),
        (Cmd, s("start \"\" codex"), NO_HOME),
        (PowerShell, s("codex exec hi"), NO_HOME),
    ]);
}

#[test]
fn the_codex_apps_folder_is_refused_however_it_is_written() {
    let f = fx("guard-app");
    let app = f.app();
    let mut cases = vec![
        (Bash, s("CODEX_HOME=~/.codex codex exec"), APP),
        (Bash, s("CODEX_HOME=\"$USERPROFILE/.codex\" codex"), APP),
        (Bash, s("CODEX_HOME=${HOME}/.codex/ codex"), APP),
        (Bash, s("CODEX_HOME=$HOME/.codex codex"), APP),
        (Bash, format!("CODEX_HOME='{app}' codex"), APP),
        (
            Bash,
            format!("CODEX_HOME='{}' codex", app.to_uppercase()),
            APP,
        ),
        (Bash, format!("CODEX_HOME='{app}\\..\\.codex' codex"), APP),
        (Bash, format!("CODEX_HOME='{app}\\sessions' codex"), APP),
        (Bash, format!("export CODEX_HOME='{app}'; codex exec"), APP),
        (
            Bash,
            s("cmd /c \"set CODEX_HOME=%USERPROFILE%\\.codex&& codex exec\""),
            APP,
        ),
        (
            PowerShell,
            s("$env:CODEX_HOME = \"$env:USERPROFILE\\.codex\"; codex exec"),
            APP,
        ),
        (
            PowerShell,
            s("${env:CODEX_HOME} = \"$HOME\\.codex\"; codex exec"),
            APP,
        ),
        (Cmd, s("set CODEX_HOME=%USERPROFILE%\\.codex&& codex"), APP),
    ];
    let text = f.home.to_string_lossy().replace('\\', "/");
    if let Some((drive, rest)) = text.split_once(":/") {
        // Git Bash's way of writing a drive path, and the same drive as a network share on this computer.
        cases.push((
            Bash,
            format!("CODEX_HOME=/{}/{rest}/.codex codex", drive.to_lowercase()),
            APP,
        ));
        cases.push((
            Bash,
            format!(
                "CODEX_HOME='//localhost/{}$/{rest}/.codex' codex",
                drive.to_lowercase()
            ),
            APP,
        ));
    }
    f.all(&cases);
}

#[test]
fn a_value_it_cannot_expand_is_let_through() {
    let f = fx("guard-unknown");
    f.all(&[
        (Bash, s("CODEX_HOME=$OTHER codex"), None),
        (Bash, s("CODEX_HOME=$HOMEDRIVE/x codex"), None),
        (Bash, s("CODEX_HOME=%APPDATA%\\x codex"), None),
        (Bash, s("CODEX_HOME=$(cygpath -w ~/.codex) codex"), None),
        (Bash, s("CODEX_HOME=`pwd` codex"), None),
    ]);
}

#[test]
fn network_paths_are_never_opened() {
    let f = fx("guard-network");
    for path in [
        r"\\<server>\share\.codex",
        r#""\\<server>\share\folder""#,
        r" \\<server>\share ",
        r"\??\UNC\<server>\share",
        "//example.com/share/.codex",
        r"\\?\UNC\example.com\share",
        r"\\.\pipe\codex",
    ] {
        assert_eq!(local_path(path, &f.env), None, "{path}");
        assert_eq!(
            f.check(Bash, &format!("CODEX_HOME='{path}' codex"), None),
            None,
            "{path}"
        );
    }
    let home = f.home.to_string_lossy().into_owned();
    if has_drive(&home) {
        let other = if home[..1].eq_ignore_ascii_case("q") {
            "R"
        } else {
            "Q"
        };
        assert_eq!(local_path(&format!(r"{other}:\x\.codex"), &f.env), None);
        assert_eq!(
            local_path(&format!(r"\\?\{home}\.codex"), &f.env),
            Some(format!(r"{home}\.codex"))
        );
    }
}

#[test]
fn earlier_assignments_and_the_inherited_folder_count_in_order() {
    let f = fx("guard-order");
    let w = f.warden.as_str();
    let app = f.app();
    let cases: Vec<(Dialect, String, Option<&str>, Option<Refusal>)> = vec![
        (
            Bash,
            format!("export CODEX_HOME='{w}'; codex exec"),
            None,
            None,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}'\ncodex exec"),
            None,
            None,
        ),
        (
            Bash,
            format!("export A=1 CODEX_HOME='{w}' && codex exec"),
            None,
            None,
        ),
        (
            Bash,
            format!("CODEX_HOME='{w}'; export CODEX_HOME; codex exec"),
            None,
            None,
        ),
        (
            Bash,
            format!("declare -x CODEX_HOME='{w}'; codex exec"),
            None,
            None,
        ),
        // A shell variable that is not exported does not reach codex...
        (Bash, format!("CODEX_HOME='{w}'; codex exec"), None, NO_HOME),
        (
            Bash,
            format!("declare CODEX_HOME='{w}'; codex exec"),
            None,
            NO_HOME,
        ),
        // ...unless it already was.
        (Bash, format!("CODEX_HOME='{w}'; codex exec"), Some(w), None),
        // Bash's `set` sets its arguments, not a variable.
        (
            Bash,
            format!("set CODEX_HOME='{w}'; codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            Cmd,
            format!("set \"CODEX_HOME={w}\" && codex exec"),
            None,
            None,
        ),
        (Cmd, format!("set CODEX_HOME={w}&& codex exec"), None, None),
        (Cmd, s("set CODEX_HOME=&& codex exec"), Some(w), NO_HOME),
        (Bash, s("codex exec"), Some(w), None),
        (Bash, s("codex exec"), Some(app.as_str()), APP),
        (
            Bash,
            format!("CODEX_HOME='{w}' codex exec"),
            Some(app.as_str()),
            None,
        ),
        (Bash, s("unset CODEX_HOME; codex"), Some(w), NO_HOME),
        (Bash, format!("env CODEX_HOME='{w}' codex exec"), None, None),
        (Bash, s("env -u CODEX_HOME codex"), Some(w), NO_HOME),
        (Bash, s("env -i codex"), Some(w), NO_HOME),
        (
            Bash,
            format!("codex exec; export CODEX_HOME='{w}'"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            s("Remove-Item Env:CODEX_HOME; codex"),
            Some(w),
            NO_HOME,
        ),
        (
            PowerShell,
            s("$env:CODEX_HOME = $null; codex"),
            Some(w),
            NO_HOME,
        ),
        (
            PowerShell,
            s("$env:CODEX_HOME = ''; codex"),
            Some(w),
            NO_HOME,
        ),
        // PowerShell has no prefix assignment, and Bash no `$env:`.
        (
            Bash,
            format!("$env:CODEX_HOME = '{w}'; codex exec"),
            None,
            NO_HOME,
        ),
    ];
    for (dialect, command, inherited, want) in cases {
        assert_eq!(
            f.check(dialect, &command, inherited),
            want,
            "{dialect:?}: {command} (inherited {inherited:?})"
        );
    }
}

#[test]
fn a_subshell_s_assignments_stay_inside_it() {
    let f = fx("guard-subshell");
    let w = &f.warden;
    f.all(&[
        (
            Bash,
            format!("echo \"$(export CODEX_HOME='{w}')\"; codex exec hi"),
            NO_HOME,
        ),
        (
            Bash,
            format!("(export CODEX_HOME='{w}'); codex exec hi"),
            NO_HOME,
        ),
        (
            Bash,
            format!("(export CODEX_HOME='{w}'; codex exec hi)"),
            None,
        ),
        (Bash, format!("x=`export CODEX_HOME='{w}'`; codex"), NO_HOME),
        (
            Bash,
            format!("export CODEX_HOME='{w}'; (codex exec hi)"),
            None,
        ),
    ]);
    // One that clears it is taken: PowerShell's subexpressions share the environment.
    assert_eq!(
        f.check(PowerShell, "$(Remove-Item Env:CODEX_HOME); codex", Some(w)),
        NO_HOME
    );
}

#[test]
fn commands_after_keywords_are_read() {
    let f = fx("guard-keywords");
    f.all(&[
        (Bash, s("if true; then codex exec hi; fi"), NO_HOME),
        (Bash, s("if false; then :; else codex exec; fi"), NO_HOME),
        (Bash, s("if codex exec x; then :; fi"), NO_HOME),
        (Bash, s("for f in a b; do codex exec $f; done"), NO_HOME),
        (Bash, s("while false; do codex; done"), NO_HOME),
        (Bash, s("until true; do codex; done"), NO_HOME),
        (Bash, s("! codex exec"), NO_HOME),
        (Bash, s("case x in a) codex exec;; esac"), NO_HOME),
        (Bash, s("f() { codex exec; }"), NO_HOME),
        (Cmd, s("if exist x codex exec"), NO_HOME),
        (Cmd, s("if not \"%A%\"==\"1\" codex exec"), NO_HOME),
        (Cmd, s("for %i in (a) do codex exec %i"), NO_HOME),
    ]);
}

#[test]
fn powershell_and_cmd_forms_are_read() {
    let f = fx("guard-ps");
    let w = &f.warden;
    f.all(&[
        (PowerShell, format!("$env:CODEX_HOME = '{w}'; codex exec hi"), None),
        (PowerShell, format!("$env:CODEX_HOME='{w}'; codex exec hi"), None),
        (
            PowerShell,
            format!(
                "& {{ $was = $env:CODEX_HOME; try {{ $env:CODEX_HOME = '{w}'; codex exec hi }} finally {{ $env:CODEX_HOME = $was }} }}"
            ),
            None,
        ),
        (PowerShell, s("& \"C:\\Users\\<name>\\tools\\codex.cmd\" exec"), NO_HOME),
        (PowerShell, s("& 'C:\\Users\\<name>\\tools\\codex.exe' exec"), NO_HOME),
        (PowerShell, s("if ($false) { codex --version }"), NO_HOME),
        (PowerShell, s("Get-ChildItem | ForEach-Object { codex exec $_ }"), NO_HOME),
        (PowerShell, s("$x = @(codex exec hi)"), NO_HOME),
        (PowerShell, s("$was = $env:CODEX_HOME; codex exec"), NO_HOME),
        (PowerShell, s("Write-Host \"it`\"s codex exec\""), None),
        (PowerShell, s("Write-Host 'it''s codex exec'"), None),
        (PowerShell, s("<# codex exec #> Get-Date"), None),
    ]);
}

#[test]
fn nested_shells_and_substitutions_are_read() {
    let f = fx("guard-nested");
    let w = &f.warden;
    f.all(&[
        (Bash, s("bash -c \"codex exec hi\""), NO_HOME),
        (Bash, s("bash -lc 'codex exec hi'"), NO_HOME),
        (Bash, format!("bash -lc 'CODEX_HOME={w} codex exec'"), None),
        (
            Bash,
            format!("export CODEX_HOME='{w}'; bash -c 'codex exec'"),
            None,
        ),
        (Bash, format!("CODEX_HOME='{w}' bash -c 'codex exec'"), None),
        (Bash, s("cmd /c \"codex exec\""), NO_HOME),
        (Bash, s("cmd.exe /c codex exec x"), NO_HOME),
        (
            Bash,
            format!("cmd /c \"set CODEX_HOME={w}&& codex exec\""),
            None,
        ),
        (
            Bash,
            s("powershell -NoProfile -Command \"codex exec\""),
            NO_HOME,
        ),
        (
            Bash,
            format!("pwsh -c \"\\$env:CODEX_HOME = '{w}'; codex exec\""),
            None,
        ),
        (Bash, s("echo $(codex exec hi)"), NO_HOME),
        (Bash, s("echo \"$(codex exec hi)\""), NO_HOME),
        (Bash, s("X=`codex exec`"), NO_HOME),
        (Bash, s("echo \"`codex exec hi`\""), NO_HOME),
        (Bash, s("bash run-review.sh"), None),
    ]);
}

#[test]
fn text_that_only_mentions_codex_is_let_through() {
    let f = fx("guard-text");
    for command in [
        "echo \"codex exec runs\"",
        "echo 'codex exec runs'",
        "git commit -m 'codex exec without a home'",
        "node -e 'console.log(\"codex exec runs\")'",
        "rg -n \"codex exec\" crates",
        "# codex exec later\nls",
        "ls # then codex exec",
        "cat <<'EOF' > run.sh\ncodex exec hi\nEOF\nls",
        "cat <<-EOF > run.sh\n\tcodex exec hi\n\tEOF\nls",
        "cat <<'EOF' > x.rs\nfs::create_dir_all(&codex)\nEOF",
        "npm run review:codex -- auto",
        "./codex-review.sh",
        "which codex && where codex",
        "command -v codex",
        "cd codex && ls",
        "ls ~/.codex",
    ] {
        assert_eq!(f.check(Bash, command, None), None, "{command}");
    }
    for command in [
        "@'\ncodex exec hi\n'@ | Set-Content run.ps1",
        "@\"\ncodex exec hi\n\"@ | Set-Content run.ps1",
        "Get-Command codex",
    ] {
        assert_eq!(f.check(PowerShell, command, None), None, "{command}");
    }
    // After a heredoc's body, the next line is a command again.
    assert_eq!(
        f.check(
            Bash,
            "cat <<EOF > run.sh\ncodex exec hi\nEOF\ncodex exec",
            None
        ),
        NO_HOME
    );
}

#[test]
fn pipelines_and_background_commands_keep_their_changes() {
    let f = fx("guard-pipes");
    let w = &f.warden;
    f.all(&[
        (
            Bash,
            format!("export CODEX_HOME='{w}' | cat; codex exec hi"),
            NO_HOME,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}' & codex exec hi"),
            NO_HOME,
        ),
        (
            Bash,
            format!("{{ export CODEX_HOME='{w}'; }} | cat; codex exec"),
            NO_HOME,
        ),
        (
            Bash,
            format!("{{ export CODEX_HOME='{w}'; }}; codex exec"),
            None,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}'; echo x | codex exec"),
            None,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}' &&\ncodex exec"),
            None,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}' || true; codex exec"),
            None,
        ),
        (
            Bash,
            format!("cat x |\nexport CODEX_HOME='{w}'; codex exec"),
            NO_HOME,
        ),
        (Bash, s("echo x | codex exec"), NO_HOME),
        (Bash, s("echo x |& codex exec"), NO_HOME),
        (
            Cmd,
            format!("set CODEX_HOME={w}| more & codex exec"),
            NO_HOME,
        ),
        (Cmd, format!("(set CODEX_HOME={w}) && codex exec"), None),
        (
            PowerShell,
            format!("($env:CODEX_HOME = '{w}'); codex exec"),
            None,
        ),
        (
            PowerShell,
            format!("$env:CODEX_HOME = '{w}'; 'x' | codex exec"),
            None,
        ),
    ]);
    // A Bash subshell's changes stay inside it, a clear too.
    assert_eq!(
        f.check(
            Bash,
            &format!("export CODEX_HOME='{w}'; (unset CODEX_HOME); codex exec hi"),
            None
        ),
        None
    );
    assert_eq!(
        f.check(
            Bash,
            &format!("export CODEX_HOME='{w}'; (unset CODEX_HOME; codex exec hi)"),
            None
        ),
        NO_HOME
    );
}

#[test]
fn redirections_are_not_part_of_the_command() {
    let f = fx("guard-redirect");
    let w = &f.warden;
    f.all(&[
        (Bash, s(">output.log codex exec hi"), NO_HOME),
        (Bash, s("2>err.log codex exec"), NO_HOME),
        (Bash, s("< in.txt codex exec"), NO_HOME),
        (Bash, s("&>all.log codex exec"), NO_HOME),
        (Bash, s("codex exec > out.log 2>&1"), NO_HOME),
        (Bash, format!("CODEX_HOME='{w}' >out.log codex exec"), None),
        (Bash, s("echo hi > codex"), None),
        (Bash, s("echo hi >| codex"), None),
        (Bash, s("cat < codex"), None),
        (Bash, s("diff <(codex exec a) b"), NO_HOME),
        (PowerShell, s("codex exec *> all.log"), NO_HOME),
        (PowerShell, s("2>$null codex exec"), NO_HOME),
        (PowerShell, s("Get-Date > codex"), None),
        (Cmd, s("2>nul codex exec"), NO_HOME),
    ]);
}

#[test]
fn powershell_runs_what_an_assignment_s_right_side_names() {
    let f = fx("guard-ps-assign");
    let w = &f.warden;
    f.all(&[
        (PowerShell, s("$result = codex exec hi"), NO_HOME),
        (PowerShell, s("$result=codex exec hi"), NO_HOME),
        (PowerShell, s("[string]$out = codex exec"), NO_HOME),
        (PowerShell, s("$log += codex exec"), NO_HOME),
        (PowerShell, s("$env:OTHER = codex exec"), NO_HOME),
        (PowerShell, s("$x = $y = codex exec"), NO_HOME),
        (PowerShell, s("$x = 'codex'"), None),
        (PowerShell, s("\"codex\" | Out-File names.txt"), None),
        (PowerShell, s("& 'codex' exec"), NO_HOME),
        (
            PowerShell,
            format!("$env:CODEX_HOME = '{w}'; $out = codex exec"),
            None,
        ),
    ]);
}

#[test]
fn env_and_wrapper_options_are_read() {
    let f = fx("guard-env");
    let w = f.warden.as_str();
    let cases: Vec<(String, Option<&str>, Option<Refusal>)> = vec![
        (s("env --unset=CODEX_HOME codex exec"), Some(w), NO_HOME),
        (s("env -uCODEX_HOME codex exec"), Some(w), NO_HOME),
        (s("env --unset CODEX_HOME codex exec"), Some(w), NO_HOME),
        (s("env -iu OTHER codex exec"), Some(w), NO_HOME),
        (s("env -u OTHER codex exec"), Some(w), None),
        (s("env -C /tmp codex exec"), None, NO_HOME),
        (
            format!("env --chdir=/tmp CODEX_HOME='{w}' codex exec"),
            None,
            None,
        ),
        (s("env -S 'codex exec hi'"), None, NO_HOME),
        (
            format!("env -S \"CODEX_HOME='{w}' codex exec\""),
            None,
            None,
        ),
        (
            s("env --split-string='-u CODEX_HOME codex'"),
            Some(w),
            NO_HOME,
        ),
        (s("env -- codex exec"), None, NO_HOME),
        (s("nice -n 10 codex exec"), None, NO_HOME),
        (s("timeout 60 codex exec"), None, NO_HOME),
        (s("timeout -s KILL 60 codex exec"), None, NO_HOME),
        (s("sudo -u someone codex exec"), None, NO_HOME),
        (s("exec -a name codex exec"), None, NO_HOME),
    ];
    for (command, inherited, want) in cases {
        assert_eq!(
            f.check(Bash, &command, inherited),
            want,
            "{command} (inherited {inherited:?})"
        );
    }
    assert_eq!(
        f.check(PowerShell, "Start-Process -WorkingDirectory . codex", None),
        NO_HOME
    );
}

#[test]
fn bash_c_reads_only_its_script() {
    let f = fx("guard-bash-c");
    f.all(&[
        (Bash, s("bash -c 'echo \"$1\"' _ '; codex exec hi'"), None),
        (Bash, s("bash -c 'codex exec' name arg"), NO_HOME),
        (Bash, s("bash -o pipefail -c 'codex exec'"), NO_HOME),
        (Bash, s("bash -c -- 'codex exec'"), NO_HOME),
        (Bash, s("bash -c -e 'codex exec'"), NO_HOME),
        (Bash, s("powershell -Command codex exec hi"), NO_HOME),
    ]);
}

#[test]
fn quoting_follows_each_shell_s_rules() {
    let f = fx("guard-quoting");
    let w = f.warden.as_str();
    let cases: Vec<(Dialect, String, Option<&str>, Option<Refusal>)> = vec![
        // A quoted PowerShell assignment is only a string.
        (
            PowerShell,
            format!("'$env:CODEX_HOME={w}'; codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            format!("\"$env:CODEX_HOME = {w}\"; codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            format!("$env:CODEX_HOME='{w}'; codex exec hi"),
            None,
            None,
        ),
        // PowerShell's call operator on an assignment's right.
        (
            PowerShell,
            s("$result = & 'codex.exe' exec hi"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            s("$result = & \"C:\\Users\\<name>\\tools\\codex.cmd\" exec"),
            None,
            NO_HOME,
        ),
        (PowerShell, s("$result=& 'codex' exec"), None, NO_HOME),
        (PowerShell, s("Get-Date &"), None, None),
        // `env` reads assignments with their quotes taken out.
        (Bash, s("env 'CODEX_HOME=' codex exec hi"), Some(w), NO_HOME),
        (
            Bash,
            s("env \"CODEX_HOME=$HOME/.codex\" codex exec"),
            Some(w),
            APP,
        ),
        (Bash, format!("env 'CODEX_HOME={w}' codex exec"), None, None),
        // `exec -c` empties the environment.
        (Bash, s("exec -c codex exec hi"), Some(w), NO_HOME),
        (Bash, s("exec -cl codex exec hi"), Some(w), NO_HOME),
        (Bash, s("exec -ca name codex exec"), Some(w), NO_HOME),
        (Bash, s("exec -a name codex exec"), Some(w), None),
        // Bash finds a quoted wrapper; PowerShell and cmd do not.
        (
            Bash,
            s("'env' -u CODEX_HOME codex exec hi"),
            Some(w),
            NO_HOME,
        ),
        (
            Bash,
            s("\"/usr/bin/env\" -u CODEX_HOME codex exec"),
            Some(w),
            NO_HOME,
        ),
        (Bash, s("'nohup' codex exec"), None, NO_HOME),
        (PowerShell, s("'env' codex exec"), None, None),
        // `start`: cmd's takes a quoted title first, PowerShell's is `Start-Process`.
        (PowerShell, s("start 'codex.exe'"), None, NO_HOME),
        (
            PowerShell,
            s("start -WorkingDirectory . codex"),
            None,
            NO_HOME,
        ),
        (Cmd, s("start \"title\" codex exec"), None, NO_HOME),
        (Bash, s("start \"\" codex exec"), None, NO_HOME),
    ];
    for (dialect, command, inherited, want) in cases {
        assert_eq!(
            f.check(dialect, &command, inherited),
            want,
            "{dialect:?}: {command} (inherited {inherited:?})"
        );
    }
}

#[test]
fn assignments_and_exports_are_read_as_each_shell_reads_them() {
    let f = fx("guard-assign");
    let w = f.warden.as_str();
    let spaced = f.home.join(".warden").join("codex work");
    std::fs::create_dir_all(&spaced).expect("mkdir");
    let spaced = spaced.to_string_lossy().into_owned();
    let cases: Vec<(Dialect, String, Option<&str>, Option<Refusal>)> = vec![
        // PowerShell runs the command on an assignment's right, CODEX_HOME's too.
        (
            PowerShell,
            s("$env:CODEX_HOME = codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            s("$env:CODEX_HOME = & 'codex.exe' exec"),
            None,
            NO_HOME,
        ),
        (PowerShell, s("$env:CODEX_HOME=codex exec"), Some(w), None),
        (
            PowerShell,
            format!("$env:CODEX_HOME = '{w}'; codex exec"),
            None,
            None,
        ),
        (PowerShell, s("$env:CODEX_HOME; codex exec"), None, NO_HOME),
        // Bash's `export -n` and `declare +x` keep a shell variable only.
        (
            Bash,
            format!("export CODEX_HOME='{w}'; export -n CODEX_HOME; codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            Bash,
            format!("export CODEX_HOME='{w}'; export -n CODEX_HOME; export CODEX_HOME; codex exec"),
            None,
            None,
        ),
        (
            Bash,
            s("export -n CODEX_HOME; codex exec"),
            Some(w),
            NO_HOME,
        ),
        (
            Bash,
            s("export -n CODEX_HOME; export CODEX_HOME; codex exec"),
            Some(w),
            None,
        ),
        (
            Bash,
            s("declare +x CODEX_HOME; codex exec"),
            Some(w),
            NO_HOME,
        ),
        (
            Bash,
            format!("export -n CODEX_HOME='{w}'; codex exec"),
            None,
            NO_HOME,
        ),
        (
            Bash,
            s("export -n CODEX_HOME; CODEX_HOME=x; codex exec"),
            Some(w),
            NO_HOME,
        ),
        // cmd's `set` takes the rest of the statement as one assignment.
        (
            Cmd,
            format!("set OTHER=x CODEX_HOME={w}& codex exec hi"),
            None,
            NO_HOME,
        ),
        (
            Cmd,
            format!("set CODEX_HOME={spaced}&& codex exec"),
            None,
            None,
        ),
        (
            Cmd,
            format!("set \"CODEX_HOME={spaced}\" && codex exec"),
            None,
            None,
        ),
        (Cmd, s("set CODEX_HOME =x&& codex exec"), Some(w), None),
        (
            Cmd,
            s("set /p CODEX_HOME=Folder? && codex exec"),
            None,
            None,
        ),
        (
            Bash,
            format!("cmd /c \"set OTHER=x CODEX_HOME={w}& codex exec hi\""),
            None,
            NO_HOME,
        ),
        // PowerShell's `&` calls a quoted wrapper or shell.
        (PowerShell, s("& 'env.exe' codex exec hi"), None, NO_HOME),
        (
            PowerShell,
            s("& 'bash.exe' -c 'codex exec hi'"),
            None,
            NO_HOME,
        ),
        (
            PowerShell,
            format!("& 'env.exe' 'CODEX_HOME={w}' codex exec"),
            None,
            None,
        ),
    ];
    for (dialect, command, inherited, want) in cases {
        assert_eq!(
            f.check(dialect, &command, inherited),
            want,
            "{dialect:?}: {command} (inherited {inherited:?})"
        );
    }
}

#[test]
fn deep_nesting_and_long_input_end_quickly_without_failing() {
    let f = fx("guard-limits");
    let deep = format!("{}codex exec{}", "$(".repeat(100_000), ")".repeat(100_000));
    let start = Instant::now();
    // Deeper than the guard follows: not read, so let through.
    assert_eq!(f.check(Bash, &deep, None), None);
    let parens = format!("{}codex exec", "(".repeat(100_000));
    assert_eq!(f.check(Bash, &parens, None), None);
    let long = format!("CODEX_HOME={} codex exec", "a$b%".repeat(250_000));
    assert_eq!(f.check(Bash, &long, None), None);
    let braces = format!("{} codex exec", "${".repeat(250_000));
    assert_eq!(f.check(Bash, &braces, None), NO_HOME);
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "took {:?}",
        start.elapsed()
    );
    // Within the limit, nesting is read.
    let shallow = format!("{}codex exec{}", "$(".repeat(8), ")".repeat(8));
    assert_eq!(f.check(Bash, &shallow, None), NO_HOME);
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
    assert_eq!(Dialect::of_tool("PowerShell"), PowerShell);
    assert_eq!(Dialect::of_tool("Bash"), Bash);
    assert_eq!(Dialect::of_tool("Monitor"), Bash);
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
