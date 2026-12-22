//! `warden guard`: main's routing hook runs it before each Bash, PowerShell and Monitor command (Claude's
//! `PreToolUse`). It refuses a command that would start `codex` on the Codex app's folder: with no `CODEX_HOME` (Codex
//! then uses `~/.codex`), an empty one, or one that is that folder or a folder in it, however it is written.
//!
//! The command is read only for this check: never logged, kept, sent or repeated (the refusal names no part of it).
//! It is a safety net, not a shell. It reads the command as the tool's shell would ([`Dialect`]: Git Bash for Bash
//! and Monitor, PowerShell, and cmd inside `cmd /c`): its statements in order, skipping quoted text, comments,
//! heredoc bodies, PowerShell here-strings and redirections, and looking inside groups, command substitutions and
//! `bash -c`, `powershell -Command` and `cmd /c`. The `CODEX_HOME` a `codex` run gets is its own prefix assignment,
//! else the latest earlier `export` (Bash), `$env:` assignment (PowerShell) or `set` (cmd), or an `unset` or
//! `Remove-Item`, else the one the hook inherited. What runs in a process of its own (Bash's subshells and
//! substitutions, a pipeline's commands, Bash's background commands) keeps its changes to itself. Conditions are not
//! evaluated: every branch counts as run, in the order written. A value it cannot
//! expand (another variable, a command's output) is let through, and so is a script it cannot see into. A network path
//! is never opened: it is let through without being looked at.

use crate::detect::Env;
use crate::routing::Shell;
use std::path::Path;

/// The tools whose commands the guard reads (its hook group's matcher, joined with `|`).
pub const TOOLS: [&str; 3] = ["Bash", "PowerShell", "Monitor"];

/// The shell a command is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Git Bash: Claude Code's Bash and Monitor tools.
    Bash,
    /// Claude Code's PowerShell tool.
    PowerShell,
    /// `cmd /c` inside a command.
    Cmd,
}

impl Dialect {
    /// The shell a tool's command runs in: PowerShell for Claude Code's PowerShell tool, Git Bash for Bash and Monitor.
    pub fn of_tool(tool: &str) -> Dialect {
        if tool == "PowerShell" {
            Dialect::PowerShell
        } else {
            Dialect::Bash
        }
    }
}

/// Why a command is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `codex` with no `CODEX_HOME`, or an empty one: Codex uses the Codex app's folder.
    NoHome,
    /// `CODEX_HOME` set to the Codex app's folder or a folder in it.
    AppFolder,
}

/// The tool and its command from Claude's `PreToolUse` hook input; `None` for another tool or anything unreadable.
pub fn hook_command(input: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(input).ok()?;
    let tool = v.get("tool_name")?.as_str()?;
    if !TOOLS.contains(&tool) {
        return None;
    }
    let command = v.get("tool_input")?.get("command")?.as_str()?;
    Some((tool.to_owned(), command.to_owned()))
}

/// Whether `command`, read as `dialect`, starts `codex` on the Codex app's folder, and why. `inherited` is the hook's
/// own `CODEX_HOME` (the session's), which the command's runs get unless it changes it.
pub fn check(
    command: &str,
    dialect: Dialect,
    inherited: Option<&Path>,
    env: &Env,
) -> Option<Refusal> {
    // A quick look first: no `codex` once quotes, escapes and line continuations are taken out (`co\dex`, `co""dex`).
    let bare: String = command
        .chars()
        .filter(|c| !matches!(c, '\\' | '`' | '^' | '\'' | '"' | '\r' | '\n'))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if !bare.contains("codex") {
        return None;
    }
    let mut vars = Vars {
        env: inherited.map_or(Home::Unset, |p| classify(&p.to_string_lossy(), env)),
        shell: None,
    };
    let mut refusal = None;
    run(command, dialect, &mut vars, env, &mut refusal, 0);
    refusal
}

/// The refusal Claude Code reads (`permissionDecision: "deny"`), its reason saying how to run `codex` instead:
/// `account` is the Codex account Warden's advice gives a delegated Claude run (its label and folder), written for the
/// tool's shell.
pub fn refusal_output(
    refusal: Refusal,
    powershell: bool,
    account: Option<(&str, &Path)>,
) -> String {
    let why = match refusal {
        Refusal::NoHome => {
            "Warden stopped this command: it starts `codex` without `CODEX_HOME`, so Codex would use the Codex app's account (`~/.codex`), which delegated work never uses."
        }
        Refusal::AppFolder => {
            "Warden stopped this command: it sets `CODEX_HOME` to the Codex app's folder (`~/.codex`), the Codex app's account, which delegated work never uses."
        }
    };
    let fix = match account {
        Some((label, folder)) if powershell => format!(
            " Run `codex` on {label}, Warden's Codex account: set `$env:CODEX_HOME = {}` before it and put the old value back after it, as Warden's advice does.",
            Shell::PowerShell.literal(&folder.to_string_lossy())
        ),
        Some((label, folder)) => format!(
            " Run `codex` on {label}, Warden's Codex account, with `CODEX_HOME={}` in front of it, as in the commands Warden's advice gives.",
            Shell::Bash.literal(&folder.to_string_lossy())
        ),
        None => {
            " Warden has no Codex account that can take work now: ask the user which account to use."
                .to_owned()
        }
    };
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": format!("{why}{fix}"),
        }
    })
    .to_string()
}

/// What a `CODEX_HOME` value leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Home {
    /// Not set, or empty: the Codex app's folder.
    Unset,
    /// The Codex app's folder or a folder in it.
    App,
    /// Another folder, or a value the guard cannot expand.
    Other,
}

/// `CODEX_HOME` as the command sees it: in the environment its programs get, and as an unexported shell variable
/// (Bash), which `export CODEX_HOME` would hand on.
#[derive(Debug, Clone, Copy)]
struct Vars {
    env: Home,
    shell: Option<Home>,
}

/// A program that starts the program named after it: how many arguments come first (`timeout`'s duration), and its
/// flags that take the next word as their value (`start` and `Start-Process` in lower case: Windows and PowerShell
/// take them in any case). `env` has its own reading ([`env_option`]); `&` is PowerShell's call operator.
fn wrapper(name: &str) -> Option<(usize, &'static [&'static str])> {
    Some(match name {
        "env" | "nohup" | "command" | "call" | "." | "&" => (0, &[]),
        "exec" => (0, &["-a"]),
        "time" => (0, &["-f", "-o", "--format", "--output"]),
        "nice" => (0, &["-n", "--adjustment"]),
        "timeout" => (1, &["-s", "-k", "--signal", "--kill-after"]),
        "stdbuf" => (0, &["-i", "-o", "-e"]),
        "sudo" => (
            0,
            &["-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "-T"],
        ),
        "xargs" => (0, &["-I", "-L", "-n", "-P", "-s", "-d", "-E", "-a"]),
        "npx" => (0, &["-p", "--package"]),
        "start" => (0, &["/d"]),
        "start-process" => (
            0,
            &[
                "-argumentlist",
                "-workingdirectory",
                "-verb",
                "-windowstyle",
                "-redirectstandardinput",
                "-redirectstandardoutput",
                "-redirectstandarderror",
                "-credential",
            ],
        ),
        _ => return None,
    })
}

/// Words that come before a command without being one: Bash's `if`, `then`, `do`, ... (and cmd's `do` and `else`).
const KEYWORDS: [&str; 9] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "coproc",
];

/// How deep substitutions, subshells and nested shells are followed. Deeper text is not read (and let through).
const MAX_DEPTH: usize = 16;

fn run(
    text: &str,
    dialect: Dialect,
    vars: &mut Vars,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    let items = parse(text, dialect, depth);
    run_items(&items, dialect, vars, env, refusal, depth);
}

fn run_items(
    items: &[Item],
    dialect: Dialect,
    vars: &mut Vars,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    for item in items {
        match item {
            Item::Statement(words) => analyse(words, dialect, vars, env, refusal, depth),
            Item::Group {
                items: inner,
                isolated: true,
            } => {
                // A process of its own: its changes end with it.
                let mut inner_vars = *vars;
                run_items(inner, dialect, &mut inner_vars, env, refusal, depth + 1);
            }
            Item::Group {
                items: inner,
                isolated: false,
            } => run_items(inner, dialect, vars, env, refusal, depth + 1),
        }
    }
}

fn refuse(home: Home) -> Option<Refusal> {
    match home {
        Home::Unset => Some(Refusal::NoHome),
        Home::App => Some(Refusal::AppFolder),
        Home::Other => None,
    }
}

/// A program's name as a command names it: the last part of its path, in lower case, without `.exe`, `.cmd`, `.ps1`,
/// `.bat` or `.com`.
fn program_name(text: &str) -> String {
    let base = text
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(text)
        .to_lowercase();
    for ext in [".exe", ".cmd", ".ps1", ".bat", ".com"] {
        if let Some(stem) = base.strip_suffix(ext)
            && !stem.is_empty()
        {
            return stem.to_owned();
        }
    }
    base
}

fn is_codex_home(name: &str) -> bool {
    name.eq_ignore_ascii_case("CODEX_HOME")
}

fn valid_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A shell assignment `NAME=value` whose name and `=` are outside quotes: the name and the value.
fn assignment(w: &Word) -> Option<(&str, &str)> {
    let eq = w.text.find('=')?;
    let name = &w.text[..eq];
    let bare_bytes: usize = w.text.chars().take(w.bare).map(char::len_utf8).sum();
    (eq < bare_bytes && valid_name(name)).then(|| (name, &w.text[eq + 1..]))
}

/// cmd's `set NAME=value` or `set "NAME=value"`.
fn loose_assignment(w: &Word) -> Option<(&str, &str)> {
    let (name, value) = w.text.split_once('=')?;
    valid_name(name).then_some((name, value))
}

/// PowerShell's `$env:NAME` (or `${env:NAME}`) at the start of a word: the name and what follows it.
fn ps_env(text: &str) -> Option<(&str, &str)> {
    let (rest, braced) = if text
        .get(..6)
        .is_some_and(|s| s.eq_ignore_ascii_case("${env:"))
    {
        (&text[6..], true)
    } else if text
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("$env:"))
    {
        (&text[5..], false)
    } else {
        return None;
    };
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let (name, mut after) = rest.split_at(end);
    if braced {
        after = after.strip_prefix('}')?;
    }
    (!name.is_empty()).then_some((name, after))
}

/// How many words cmd's `if` condition takes (after `if`): `/i`, `not`, then `exist X`, `defined X`, `A==B` or
/// `A op B`.
fn cmd_condition(words: &[Word]) -> usize {
    let lower = |k: usize| words.get(k).map(|w| w.text.to_ascii_lowercase());
    let mut n = 0;
    if lower(n).as_deref() == Some("/i") {
        n += 1;
    }
    if lower(n).as_deref() == Some("not") {
        n += 1;
    }
    match lower(n).as_deref() {
        Some("exist" | "defined" | "errorlevel" | "cmdextversion") => n + 2,
        Some(w) if w.contains("==") => n + 1,
        _ if matches!(
            lower(n + 1).as_deref(),
            Some("==" | "equ" | "neq" | "lss" | "leq" | "gtr" | "geq")
        ) =>
        {
            n + 3
        }
        _ => n,
    }
}

/// The dialect of a shell a command starts, by its program name.
fn shell_dialect(name: &str) -> Option<Dialect> {
    match name {
        "bash" | "sh" | "zsh" | "dash" | "ksh" => Some(Dialect::Bash),
        "pwsh" | "powershell" => Some(Dialect::PowerShell),
        "cmd" => Some(Dialect::Cmd),
        _ => None,
    }
}

fn analyse(
    words: &[Word],
    dialect: Dialect,
    vars: &mut Vars,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    let mut i = 0;
    // Keywords before the command.
    while let Some(w) = words.get(i).filter(|w| !w.quoted) {
        let lower = w.text.to_ascii_lowercase();
        if dialect == Dialect::Cmd && lower == "if" {
            i += 1 + cmd_condition(&words[i + 1..]);
        } else if KEYWORDS.contains(&lower.as_str()) {
            i += 1;
        } else {
            break;
        }
    }
    // Bash's prefix assignments.
    let mut prefix: Option<Home> = None;
    let mut bare_set: Option<Home> = None;
    if dialect == Dialect::Bash {
        while let Some((name, value)) = words.get(i).and_then(assignment) {
            if is_codex_home(name) {
                let home = classify(value, env);
                prefix = Some(home);
                bare_set = Some(home);
            }
            i += 1;
        }
    }
    let Some(first) = words.get(i) else {
        // Assignments alone: a shell variable, in the environment only when it already was.
        if let Some(home) = bare_set {
            vars.shell = Some(home);
            if vars.env != Home::Unset {
                vars.env = home;
            }
        }
        return;
    };
    if dialect == Dialect::PowerShell {
        // `$result = command`: the command on the right runs first, on the environment as it was. For
        // `$env:CODEX_HOME = value` (`$env:CODEX_HOME='value'`), the value is then CODEX_HOME's. A quoted
        // `'$env:CODEX_HOME=x'` is only a string.
        let home = ps_env(&first.text).is_some_and(|(name, _)| is_codex_home(name));
        if let Some(rest) = ps_assignment(&words[i..]) {
            if depth + 1 < MAX_DEPTH {
                analyse(&rest, dialect, vars, env, refusal, depth + 1);
            }
            if home {
                vars.env = classify(rest.first().map_or("", |w| w.text.as_str()), env);
            }
            return;
        }
        if home {
            // Only read.
            return;
        }
    }
    program(&words[i..], prefix, dialect, vars, env, refusal, depth);
}

/// PowerShell's `$name = ...` (also `[type]$name`, `+=` and the like, `$name=...` in one word): what is on the right,
/// which PowerShell runs as a command.
fn ps_assignment(words: &[Word]) -> Option<Vec<Word>> {
    // The variable and the operator are outside quotes; the value may be quoted (`$x='y'`).
    let first = words.first()?;
    if first.bare == 0 || !(first.text.starts_with('$') || first.text.starts_with('[')) {
        return None;
    }
    for (k, w) in words.iter().enumerate().take(3) {
        if matches!(
            w.text.as_str(),
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "??="
        ) && !w.quoted
        {
            if words[..k].iter().any(|w| w.quoted) {
                return None;
            }
            return Some(words[k + 1..].to_vec());
        }
        if let Some(eq) = w.text.find('=') {
            let bare_bytes: usize = w.text.chars().take(w.bare).map(char::len_utf8).sum();
            if eq >= bare_bytes || !w.text[..eq].contains('$') {
                return None;
            }
            let right = &w.text[eq + 1..];
            let mut rest = Vec::with_capacity(words.len() - k);
            if !right.is_empty() {
                rest.push(Word {
                    text: right.to_owned(),
                    bare: w.bare.saturating_sub(w.text[..=eq].chars().count()),
                    quoted: w.quoted,
                });
            }
            rest.extend_from_slice(&words[k + 1..]);
            return Some(rest);
        }
    }
    None
}

/// What one of `env`'s arguments does.
enum EnvArg {
    /// An assignment or an option, taking this many words.
    Skip(usize),
    /// `-S`/`--split-string`: a command line to split into words, then the words after this many.
    Split(String, usize),
    /// The program `env` starts.
    Program,
}

/// `env`'s argument at `i`: its assignments (`NAME=value`), `-i`, `-u NAME` (also `-uNAME`, `--unset=NAME`), `-C`,
/// `-S` and their long forms. `env` reads its arguments after the shell took the quotes out, so `'NAME=value'` is an
/// assignment too.
fn env_option(words: &[Word], i: usize, prefix: &mut Option<Home>, env: &Env) -> EnvArg {
    let w = &words[i];
    if let Some((name, value)) = loose_assignment(w) {
        if is_codex_home(name) {
            *prefix = Some(classify(value, env));
        }
        return EnvArg::Skip(1);
    }
    let t = w.text.as_str();
    let next = || words.get(i + 1).map(|w| w.text.clone());
    match t {
        "-" => {
            *prefix = Some(Home::Unset);
            return EnvArg::Skip(1);
        }
        "--" => return EnvArg::Skip(1),
        _ => {}
    }
    if let Some(long) = t.strip_prefix("--") {
        let (flag, attached) = match long.split_once('=') {
            Some((f, v)) => (f, Some(v.to_owned())),
            None => (long, None),
        };
        let (value, n) = match attached {
            Some(v) => (Some(v), 1),
            None if matches!(flag, "unset" | "chdir" | "split-string") => (next(), 2),
            None => (None, 1),
        };
        match flag {
            "ignore-environment" => *prefix = Some(Home::Unset),
            "unset" if value.as_deref().is_some_and(is_codex_home) => *prefix = Some(Home::Unset),
            "split-string" => {
                if let Some(v) = value {
                    return EnvArg::Split(v, n);
                }
            }
            _ => {}
        }
        return EnvArg::Skip(n);
    }
    if let Some(cluster) = t.strip_prefix('-') {
        for (k, c) in cluster.char_indices() {
            match c {
                'i' => *prefix = Some(Home::Unset),
                'u' | 'C' | 'S' => {
                    let attached = &cluster[k + 1..];
                    let (value, n) = if attached.is_empty() {
                        (next(), 2)
                    } else {
                        (Some(attached.to_owned()), 1)
                    };
                    if c == 'u' && value.as_deref().is_some_and(is_codex_home) {
                        *prefix = Some(Home::Unset);
                    }
                    if c == 'S'
                        && let Some(v) = value
                    {
                        return EnvArg::Split(v, n);
                    }
                    return EnvArg::Skip(n);
                }
                _ => {}
            }
        }
        return EnvArg::Skip(1);
    }
    EnvArg::Program
}

/// The words of a command line's first statement, read as Bash reads it (`env -S`).
fn first_words(text: &str, depth: usize) -> Vec<Word> {
    parse(text, Dialect::Bash, depth + 1)
        .into_iter()
        .find_map(|item| match item {
            Item::Statement(words) => Some(words),
            Item::Group { .. } => None,
        })
        .unwrap_or_default()
}

/// A statement from its program on: wrappers, each with its flags, before the program they start, then what that
/// program does. `prefix` is the `CODEX_HOME` the statement's own assignments give it.
fn program(
    words: &[Word],
    mut prefix: Option<Home>,
    dialect: Dialect,
    vars: &mut Vars,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    let mut i = 0;
    let mut called = false;
    loop {
        let Some(w) = words.get(i) else {
            return;
        };
        let name = program_name(&w.text);
        // Bash finds a program whatever its quotes (`'env'`); in PowerShell a quoted word is a string unless `&`
        // calls it (`& 'env.exe'`), and in cmd a quoted name is not a built-in.
        let name = if dialect == Dialect::PowerShell && name == "start" {
            // PowerShell's alias for `Start-Process`.
            "start-process".to_owned()
        } else {
            name
        };
        let Some((positionals, takes_value)) = wrapper(&name).filter(|_| {
            dialect == Dialect::Bash || !w.quoted || (dialect == Dialect::PowerShell && called)
        }) else {
            break;
        };
        called = true;
        i += 1;
        if name == "start" && words.get(i).is_some_and(|w| w.quoted) {
            // cmd's `start "title" program`
            i += 1;
        }
        let lower = matches!(name.as_str(), "start" | "start-process");
        while let Some(w) = words.get(i) {
            if name == "env" {
                match env_option(words, i, &mut prefix, env) {
                    EnvArg::Skip(n) => {
                        i += n;
                        continue;
                    }
                    EnvArg::Split(text, n) => {
                        if depth + 1 >= MAX_DEPTH {
                            return;
                        }
                        // `env` goes on with the split words: assignments, options, then the program.
                        let mut rest = vec![Word {
                            text: "env".to_owned(),
                            bare: 3,
                            quoted: false,
                        }];
                        rest.extend(first_words(&text, depth));
                        rest.extend_from_slice(words.get(i + n..).unwrap_or(&[]));
                        return program(&rest, prefix, dialect, vars, env, refusal, depth + 1);
                    }
                    EnvArg::Program => break,
                }
            }
            let flag = if lower {
                w.text.to_ascii_lowercase()
            } else {
                w.text.clone()
            };
            if name == "command" && (flag == "-v" || flag == "-V") {
                // A lookup, not a run.
                return;
            }
            let cluster = flag.len() > 1 && flag.starts_with('-') && !flag.starts_with("--");
            if name == "exec" && cluster && flag.contains('c') {
                // `exec -c` starts the program with an empty environment.
                prefix = Some(Home::Unset);
            }
            if flag.starts_with('-')
                || (matches!(name.as_str(), "start" | "call") && flag.starts_with('/'))
            {
                let value = takes_value.contains(&flag.as_str())
                    || (name == "exec" && cluster && flag.ends_with('a'));
                i += if value { 2 } else { 1 };
            } else {
                break;
            }
        }
        i += positionals;
    }
    let Some(program) = words.get(i) else {
        return;
    };
    if dialect == Dialect::PowerShell && program.quoted && !called {
        // A string, not a command: PowerShell runs a quoted name only after `&` or `.`.
        return;
    }
    let effective = prefix.unwrap_or(vars.env);
    let name = program_name(&program.text);
    let args = &words[i + 1..];
    match (name.as_str(), dialect) {
        ("codex", _) => {
            if let Some(r) = refuse(effective)
                && refusal.is_none()
            {
                *refusal = Some(r);
            }
        }
        ("export" | "declare" | "typeset", Dialect::Bash) => {
            // `export`, `declare -x`: in the environment; `export -n`, `declare +x`: a shell variable only.
            let mut exports = name == "export";
            let mut unexports = false;
            for w in args {
                if let Some(flags) = w.text.strip_prefix('-').filter(|f| !f.is_empty()) {
                    exports |= flags.contains('x');
                    unexports |= name == "export" && flags.contains('n');
                } else if let Some(flags) = w.text.strip_prefix('+') {
                    unexports |= flags.contains('x');
                }
            }
            for w in args {
                if let Some((n, value)) = assignment(w) {
                    if is_codex_home(n) {
                        let home = classify(value, env);
                        vars.shell = Some(home);
                        if unexports {
                            vars.env = Home::Unset;
                        } else if exports {
                            vars.env = home;
                        }
                    }
                } else if is_codex_home(&w.text) {
                    if unexports {
                        if vars.shell.is_none() && vars.env != Home::Unset {
                            vars.shell = Some(vars.env);
                        }
                        vars.env = Home::Unset;
                    } else if exports && let Some(home) = vars.shell {
                        vars.env = home;
                    }
                }
            }
        }
        ("unset", Dialect::Bash) => {
            if args.iter().any(|w| is_codex_home(&w.text)) {
                vars.env = Home::Unset;
                vars.shell = None;
            }
        }
        ("set", Dialect::Cmd) => {
            // cmd's `set` takes the rest of the statement as one assignment: the name up to the first `=` (spaces
            // and all), the value after it. With `/a` or `/p` the value is worked out or typed in: not known.
            let flagged = args.first().is_some_and(|w| w.text.starts_with('/'));
            let text = args[usize::from(flagged)..]
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if let Some((n, value)) = text.split_once('=')
                && is_codex_home(n)
            {
                vars.env = if flagged {
                    Home::Other
                } else {
                    classify(value, env)
                };
            }
        }
        ("remove-item" | "ri" | "rm" | "del" | "erase" | "rd" | "rmdir", Dialect::PowerShell) => {
            let removes = args.iter().any(|w| {
                let t = w.text.to_ascii_lowercase().replace('/', "\\");
                t == "env:codex_home" || t == "env:\\codex_home"
            });
            if removes {
                vars.env = Home::Unset;
            }
        }
        _ => {
            if let Some(inner_dialect) = shell_dialect(&name)
                && depth + 1 < MAX_DEPTH
            {
                nested_shell(args, inner_dialect, effective, env, refusal, depth);
            }
        }
    }
}

/// A shell started with a command argument (`bash -c`, `powershell -Command`, `cmd /c`): that command read on its
/// own, with the `CODEX_HOME` the shell gets. Its changes end with it. Bash's script is the one argument after its
/// options (the rest are the script's positional parameters); PowerShell and cmd take the rest of the line.
fn nested_shell(
    args: &[Word],
    dialect: Dialect,
    home: Home,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    let flag = args.iter().position(|w| {
        let t = w.text.to_ascii_lowercase();
        match dialect {
            Dialect::Cmd => t == "/c" || t == "/k",
            Dialect::PowerShell => t == "-c" || t == "-command" || t == "/c",
            Dialect::Bash => {
                t.len() > 1
                    && t.starts_with('-')
                    && !t.starts_with("--")
                    && t[1..].chars().all(|c| c.is_ascii_alphabetic())
                    && t.contains('c')
            }
        }
    });
    let Some(at) = flag else {
        return;
    };
    let script = match dialect {
        Dialect::Bash => {
            let mut k = at + 1;
            while let Some(w) = args.get(k) {
                let t = w.text.as_str();
                if t == "--" {
                    k += 1;
                    break;
                }
                if !(t.starts_with('-') || t.starts_with('+')) || t.len() < 2 {
                    break;
                }
                k += if matches!(t, "-o" | "+o" | "-O" | "+O") {
                    2
                } else {
                    1
                };
            }
            match args.get(k) {
                Some(w) => w.text.clone(),
                None => return,
            }
        }
        Dialect::PowerShell | Dialect::Cmd => args[at + 1..]
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    };
    let mut vars = Vars {
        env: home,
        shell: None,
    };
    run(&script, dialect, &mut vars, env, refusal, depth + 1);
}

/// What a `CODEX_HOME` value leads to: empty (or `$null`) is unset, as Codex takes it; the home folder's variables,
/// `~` and Git Bash's `/c/...` are expanded; another variable or a command's output cannot be, and is let through.
fn classify(value: &str, env: &Env) -> Home {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("$null") {
        return Home::Unset;
    }
    let Some(expanded) = expand(v, env) else {
        return Home::Other;
    };
    let Some(local) = local_path(&from_git_bash(&expanded), env) else {
        return Home::Other;
    };
    if env.in_codex_app(Path::new(&local)) {
        Home::App
    } else {
        Home::Other
    }
}

fn has_drive(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// The path as a local folder the guard may look at, `\\?\<drive>:\...` and this computer's own
/// `\\localhost\<drive>$\...` written as `<drive>:\...`; `None`
/// for any other network or device path, or a drive other than the home folder's. Those are never opened: a network
/// path would make Windows connect to another computer, and the Codex app's folder is on the home folder's drive.
fn local_path(path: &str, env: &Env) -> Option<String> {
    // Cleaned as `detect::real_folder` cleans it before opening it: spaces and quotes around it dropped.
    let mut p = path.trim().trim_matches('"').trim().replace('/', "\\");
    for prefix in [r"\\?\", r"\\.\"] {
        if let Some(rest) = p.strip_prefix(prefix)
            && has_drive(rest)
        {
            p = rest.to_owned();
        }
    }
    for host in [r"\\localhost\", r"\\127.0.0.1\"] {
        if p.get(..host.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(host))
        {
            let rest = &p[host.len()..];
            let b = rest.as_bytes();
            if b.len() >= 2
                && b[0].is_ascii_alphabetic()
                && b[1] == b'$'
                && (b.len() == 2 || b[2] == b'\\')
            {
                p = format!("{}:{}", (b[0] as char).to_ascii_uppercase(), &rest[2..]);
            }
        }
    }
    // Network paths, and device and NT paths (`\\.\`, `\\?\UNC\`, `\??\`), are never opened.
    if p.starts_with(r"\\") || p.contains('?') {
        return None;
    }
    if has_drive(&p) {
        let home = env.home.as_ref()?.to_string_lossy().into_owned();
        if has_drive(&home) && !p[..1].eq_ignore_ascii_case(&home[..1]) {
            return None;
        }
    }
    Some(p)
}

/// The value with the home folder's variables and a leading `~` put in; `None` when another variable is left (or
/// there is no home folder).
fn expand(value: &str, env: &Env) -> Option<String> {
    let home = env.home.as_ref()?.to_string_lossy().into_owned();
    let v = if value == "~" || value.starts_with("~/") || value.starts_with("~\\") {
        format!("{home}{}", &value[1..])
    } else {
        value.to_owned()
    };
    // Longest first, so `$env:HOME` is not read as `$env` and `HOME`.
    const NAMES: [&str; 10] = [
        "${env:userprofile}",
        "${env:home}",
        "$env:userprofile",
        "$env:home",
        "${userprofile}",
        "${home}",
        "$userprofile",
        "$home",
        "%userprofile%",
        "%home%",
    ];
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    'scan: while i < v.len() {
        if matches!(v.as_bytes()[i], b'$' | b'%') {
            for name in NAMES {
                if v.get(i..i + name.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
                {
                    let after = &v[i + name.len()..];
                    // `$HOME` must end there (`$HOMEDRIVE` is another variable); braced and `%` forms end themselves.
                    let ends = name.ends_with('}')
                        || name.ends_with('%')
                        || !after
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                    if ends {
                        out.push_str(&home);
                        i += name.len();
                        continue 'scan;
                    }
                }
            }
        }
        let c = v[i..].chars().next()?;
        out.push(c);
        i += c.len_utf8();
    }
    // `$NAME`, `${...}` or `$(...)` left over (`c$` in a share's name, before `\` or the end, is not a variable).
    let dollar = out.char_indices().any(|(k, c)| {
        c == '$'
            && out[k + 1..]
                .chars()
                .next()
                .is_some_and(|n| n.is_ascii_alphanumeric() || matches!(n, '_' | '{' | '(' | ':'))
    });
    let another = dollar || {
        // `%NAME%` left over (a lone `%` is not a variable).
        let parts: Vec<&str> = out.split('%').collect();
        parts.len() > 2
            && parts[1..parts.len() - 1]
                .iter()
                .any(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    };
    (!another).then_some(out)
}

/// Git Bash's `/c/<folder>` as Windows writes it, `C:/<folder>`.
fn from_git_bash(path: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/')
    {
        format!(
            "{}:/{}",
            (b[1] as char).to_ascii_uppercase(),
            path.get(3..).unwrap_or("")
        )
    } else {
        path.to_owned()
    }
}

/// A word of a command, its quotes taken out.
#[derive(Debug, Default, Clone)]
struct Word {
    text: String,
    /// How many of its first characters were outside quotes (and not escaped).
    bare: usize,
    /// Whether any part of it was in quotes or escaped.
    quoted: bool,
}

/// A command's parts in the order they run: statements, and groups (`(...)`, `{ ...; }`, command substitutions, a
/// pipeline's commands). A substitution comes before the statement it is in.
#[derive(Debug)]
enum Item {
    Statement(Vec<Word>),
    /// `isolated` when the group runs in a process of its own, whose changes end with it.
    Group {
        items: Vec<Item>,
        isolated: bool,
    },
}

/// What ends a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sep {
    /// `;`, a new line, `&&`, `||`, cmd's `&`: the next statement runs after it, in the same shell.
    Seq,
    /// `|`: the next statement runs beside it.
    Pipe,
    /// Bash's `&`: it runs in the background.
    Background,
}

fn parse(text: &str, dialect: Dialect, depth: usize) -> Vec<Item> {
    let chars: Vec<char> = text.chars().collect();
    let mut s = Split {
        chars: &chars,
        i: 0,
        dialect,
        depth,
        items: Vec::new(),
        statement: Vec::new(),
        word: None,
        heredocs: Vec::new(),
        after_pipe: false,
        redirect: false,
    };
    s.run();
    s.end_statement(Sep::Seq);
    s.items
}

struct Split<'a> {
    chars: &'a [char],
    i: usize,
    dialect: Dialect,
    depth: usize,
    items: Vec<Item>,
    statement: Vec<Word>,
    word: Option<Word>,
    /// Heredocs whose bodies start on the next line: the delimiter, and whether leading tabs are dropped (`<<-`).
    heredocs: Vec<(String, bool)>,
    /// Whether the statement being read comes after a `|`.
    after_pipe: bool,
    /// Whether the next word is a redirection's target, not part of the command.
    redirect: bool,
}

impl Split<'_> {
    fn at(&self, k: usize) -> Option<char> {
        self.chars.get(self.i + k).copied()
    }

    fn push(&mut self, c: char, quoted: bool) {
        let w = self.word.get_or_insert_with(Word::default);
        if quoted {
            w.quoted = true;
        } else if !w.quoted {
            w.bare += 1;
        }
        w.text.push(c);
    }

    fn open_quote(&mut self) {
        self.word.get_or_insert_with(Word::default).quoted = true;
    }

    fn end_word(&mut self) {
        if let Some(w) = self.word.take() {
            if std::mem::take(&mut self.redirect) {
                // A redirection's target.
                return;
            }
            self.statement.push(w);
        }
    }

    /// Whether a PowerShell `&` here is the call operator, not the background operator: where a command starts, at the
    /// start of a statement or on the right of an assignment (`$x = & 'codex.exe'`, `$x=& ...`).
    fn ps_call_position(&self) -> bool {
        let is_op = |w: &Word| {
            !w.quoted
                && matches!(
                    w.text.as_str(),
                    "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "??="
                )
        };
        match &self.word {
            None => self.statement.last().is_none_or(is_op),
            Some(w) => {
                !w.quoted
                    && self.statement.is_empty()
                    && (w.text.starts_with('$') || w.text.starts_with('['))
                    && w.text.ends_with('=')
            }
        }
    }

    /// Whether what `sep` ends runs in a process of its own: in a pipeline (Bash, cmd) or in the background (Bash).
    fn isolates(&self, sep: Sep) -> bool {
        match self.dialect {
            Dialect::Bash => self.after_pipe || sep != Sep::Seq,
            Dialect::Cmd => self.after_pipe || sep == Sep::Pipe,
            Dialect::PowerShell => false,
        }
    }

    fn end_statement(&mut self, sep: Sep) {
        self.end_word();
        self.redirect = false;
        let isolated = self.isolates(sep);
        if self.statement.is_empty() {
            // `( ... ) | ...`, `{ ...; } &`: the group just read is what `sep` ends. An empty line keeps a pipeline
            // going (`a |` then `b` on the next line).
            if sep != Sep::Seq {
                if isolated && let Some(Item::Group { isolated: last, .. }) = self.items.last_mut()
                {
                    *last = true;
                }
                self.after_pipe = sep == Sep::Pipe;
            }
            return;
        }
        let statement = Item::Statement(std::mem::take(&mut self.statement));
        self.items.push(if isolated {
            Item::Group {
                items: vec![statement],
                isolated: true,
            }
        } else {
            statement
        });
        self.after_pipe = sep == Sep::Pipe;
    }

    /// The text up to the `close` that closes an `open` just read, skipping quoted text; the index after it.
    fn closing(&self, from: usize, open: char, close: char) -> (String, usize) {
        let quotes: &[char] = if self.dialect == Dialect::Cmd {
            &['"']
        } else {
            &['\'', '"']
        };
        let mut depth = 1;
        let mut quote: Option<char> = None;
        let mut j = from;
        while let Some(&c) = self.chars.get(j) {
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => {}
                None if quotes.contains(&c) => quote = Some(c),
                None if c == open => depth += 1,
                None if c == close => {
                    depth -= 1;
                    if depth == 0 {
                        return (self.chars[from..j].iter().collect(), j + 1);
                    }
                }
                None => {}
            }
            j += 1;
        }
        (self.chars[from..].iter().collect(), j)
    }

    /// Text that runs as a group; `None` past [`MAX_DEPTH`] (not read).
    fn nested(&self, inner: &str, isolated: bool) -> Option<Item> {
        (self.depth + 1 < MAX_DEPTH).then(|| Item::Group {
            items: parse(inner, self.dialect, self.depth + 1),
            isolated,
        })
    }

    /// A command substitution: it runs before the statement it is in (Bash's in a subshell, PowerShell's in the same
    /// session), and its output stands in the word as an unknown value.
    fn substitution(&mut self, inner: &str, quoted: bool) {
        if let Some(item) = self.nested(inner, self.dialect == Dialect::Bash) {
            self.items.push(item);
        }
        for c in "$()".chars() {
            self.push(c, quoted);
        }
    }

    /// `(...)`: a subshell (Bash, also `<(...)`), or a group run in the same shell (PowerShell, cmd unless piped).
    fn paren(&mut self) {
        self.redirect = false;
        self.end_word();
        if !self.statement.is_empty() {
            self.end_statement(Sep::Seq);
        }
        let (inner, next) = self.closing(self.i + 1, '(', ')');
        self.i = next;
        let isolated = match self.dialect {
            Dialect::Bash => true,
            Dialect::Cmd => self.after_pipe,
            Dialect::PowerShell => false,
        };
        if let Some(item) = self.nested(&inner, isolated) {
            self.items.push(item);
        }
        self.after_pipe = false;
    }

    /// `{ ...; }` where a statement starts (Bash, PowerShell): a group run in the same shell, unless piped (Bash).
    /// Elsewhere a brace only ends a statement.
    fn brace(&mut self) -> bool {
        if self.dialect == Dialect::Cmd || !self.statement.is_empty() || self.word.is_some() {
            return false;
        }
        if self.dialect == Dialect::Bash && !self.at(1).is_some_and(char::is_whitespace) {
            return false;
        }
        let (inner, next) = self.closing(self.i + 1, '{', '}');
        self.i = next;
        let isolated = self.dialect == Dialect::Bash && self.after_pipe;
        if let Some(item) = self.nested(&inner, isolated) {
            self.items.push(item);
        }
        self.after_pipe = false;
        true
    }

    /// `$`: a substitution `$(...)`, a braced variable `${...}` (kept whole), or a plain `$`.
    fn dollar(&mut self, quoted: bool) {
        match self.at(1) {
            Some('(') => {
                let (inner, next) = self.closing(self.i + 2, '(', ')');
                self.i = next;
                self.substitution(&inner, quoted);
            }
            Some('{') => {
                let end = self.chars[self.i..]
                    .iter()
                    .take(256)
                    .position(|&c| c == '}')
                    .map(|p| self.i + p + 1);
                match end {
                    Some(end) => {
                        for k in self.i..end {
                            self.push(self.chars[k], quoted);
                        }
                        self.i = end;
                    }
                    None => {
                        self.push('$', quoted);
                        self.i += 1;
                    }
                }
            }
            _ => {
                self.push('$', quoted);
                self.i += 1;
            }
        }
    }

    /// Bash's `` `...` `` command substitution, when it closes; otherwise a plain backtick.
    fn backtick(&mut self, quoted: bool) {
        match self.chars[self.i + 1..].iter().position(|&c| c == '`') {
            Some(p) => {
                let inner: String = self.chars[self.i + 1..self.i + 1 + p].iter().collect();
                self.i += p + 2;
                self.substitution(&inner, quoted);
            }
            None => {
                self.push('`', quoted);
                self.i += 1;
            }
        }
    }

    /// An escape character outside quotes (Bash's `\`, PowerShell's `` ` ``, cmd's `^`): a line continuation, or the
    /// next character as it is.
    fn escape(&mut self) {
        match (self.at(1), self.at(2)) {
            (Some('\n'), _) => self.i += 2,
            (Some('\r'), Some('\n')) => self.i += 3,
            (Some(n), _) => {
                self.push(n, true);
                self.i += 2;
            }
            (None, _) => {
                let c = self.chars[self.i];
                self.push(c, false);
                self.i += 1;
            }
        }
    }

    fn single_quoted(&mut self) {
        self.open_quote();
        self.i += 1;
        while let Some(c) = self.at(0) {
            self.i += 1;
            if c == '\'' {
                // PowerShell: `''` inside single quotes is one quote.
                if self.dialect == Dialect::PowerShell && self.at(0) == Some('\'') {
                    self.push('\'', true);
                    self.i += 1;
                    continue;
                }
                return;
            }
            self.push(c, true);
        }
    }

    fn double_quoted(&mut self) {
        self.open_quote();
        self.i += 1;
        while let Some(c) = self.at(0) {
            match (self.dialect, c) {
                (Dialect::PowerShell, '"') if self.at(1) == Some('"') => {
                    self.push('"', true);
                    self.i += 2;
                }
                (_, '"') => {
                    self.i += 1;
                    return;
                }
                (Dialect::Bash, '\\') if matches!(self.at(1), Some('"' | '\\' | '`' | '$')) => {
                    self.push(self.at(1).unwrap_or(c), true);
                    self.i += 2;
                }
                (Dialect::Bash, '\\') if self.at(1) == Some('\n') => self.i += 2,
                (Dialect::Bash, '`') => self.backtick(true),
                (Dialect::PowerShell, '`') if self.at(1).is_some() => {
                    self.push(self.at(1).unwrap_or(c), true);
                    self.i += 2;
                }
                (Dialect::Bash | Dialect::PowerShell, '$') => self.dollar(true),
                _ => {
                    self.push(c, true);
                    self.i += 1;
                }
            }
        }
    }

    /// PowerShell's here-string, `@'` or `@"` ending a line, up to `'@` or `"@` starting one: one quoted word.
    fn here_string(&mut self, quote: char) -> bool {
        let mut j = self.i + 2;
        while self
            .chars
            .get(j)
            .is_some_and(|&c| c == ' ' || c == '\t' || c == '\r')
        {
            j += 1;
        }
        if self.chars.get(j) != Some(&'\n') {
            return false;
        }
        self.open_quote();
        let mut k = j + 1;
        loop {
            let line_end = self.chars[k..]
                .iter()
                .position(|&c| c == '\n')
                .map_or(self.chars.len(), |p| k + p);
            let line: String = self.chars[k..line_end].iter().collect();
            if line.starts_with(quote) && line[quote.len_utf8()..].starts_with('@') {
                self.i = k + 2;
                return true;
            }
            for c in line.chars() {
                self.push(c, true);
            }
            if line_end >= self.chars.len() {
                self.i = line_end;
                return true;
            }
            self.push('\n', true);
            k = line_end + 1;
        }
    }

    /// `<<DELIM`, `<<-DELIM`, `<<'DELIM'`: the delimiter, whose body starts on the next line.
    fn heredoc(&mut self) {
        self.end_word();
        self.i += 2;
        let strip = self.at(0) == Some('-');
        if strip {
            self.i += 1;
        }
        while matches!(self.at(0), Some(' ' | '\t')) {
            self.i += 1;
        }
        let mut delim = String::new();
        while let Some(c) = self.at(0) {
            match c {
                '\'' | '"' | '\\' => {}
                c if c.is_whitespace() || matches!(c, ';' | '&' | '|' | '<' | '>' | '(' | ')') => {
                    break;
                }
                c => delim.push(c),
            }
            self.i += 1;
        }
        if !delim.is_empty() {
            self.heredocs.push((delim, strip));
        }
    }

    /// The bodies of the heredocs named on the line just ended, skipped.
    fn heredoc_bodies(&mut self) {
        for (delim, strip) in std::mem::take(&mut self.heredocs) {
            while self.i < self.chars.len() {
                let line_end = self.chars[self.i..]
                    .iter()
                    .position(|&c| c == '\n')
                    .map_or(self.chars.len(), |p| self.i + p);
                let line: String = self.chars[self.i..line_end].iter().collect();
                self.i = (line_end + 1).min(self.chars.len());
                let line = line.trim_end_matches('\r');
                let line = if strip {
                    line.trim_start_matches('\t')
                } else {
                    line
                };
                if line == delim {
                    break;
                }
            }
        }
    }

    fn skip_to_line_end(&mut self) {
        while self.at(0).is_some_and(|c| c != '\n') {
            self.i += 1;
        }
    }

    fn run(&mut self) {
        let d = self.dialect;
        while let Some(c) = self.at(0) {
            match c {
                '\n' => {
                    self.end_statement(Sep::Seq);
                    self.i += 1;
                    if d == Dialect::Bash {
                        self.heredoc_bodies();
                    }
                }
                ' ' | '\t' | '\r' => {
                    self.end_word();
                    self.i += 1;
                }
                '#' if self.word.is_none() && d != Dialect::Cmd => self.skip_to_line_end(),
                '<' if d == Dialect::PowerShell && self.at(1) == Some('#') => {
                    // A block comment, `<# ... #>`.
                    let close = self.chars[self.i + 2..]
                        .windows(2)
                        .position(|w| w == ['#', '>'])
                        .map_or(self.chars.len(), |p| self.i + 2 + p + 2);
                    self.i = close;
                }
                '<' if d == Dialect::Bash && self.at(1) == Some('<') && self.at(2) != Some('<') => {
                    self.heredoc()
                }
                '<' | '>' => {
                    // A redirection (`2>&1`, `<&`, `>|`, PowerShell's `*>`): neither its file descriptor nor its
                    // target is a word of the command.
                    if self.word.as_ref().is_some_and(|w| {
                        !w.quoted && (w.text == "*" || w.text.chars().all(|c| c.is_ascii_digit()))
                    }) {
                        self.word = None;
                    }
                    self.end_word();
                    self.i += 1;
                    if c == '>' && self.at(0) == Some('|') {
                        self.i += 1;
                    }
                    while matches!(self.at(0), Some('>' | '<' | '&')) {
                        self.i += 1;
                    }
                    self.redirect = true;
                }
                '&' if d == Dialect::Bash && self.at(1) == Some('>') => {
                    self.end_word();
                    self.i += 2;
                    if self.at(0) == Some('>') {
                        self.i += 1;
                    }
                    self.redirect = true;
                }
                '(' => self.paren(),
                '{' => {
                    if !self.brace() {
                        self.end_statement(Sep::Seq);
                        self.i += 1;
                    }
                }
                ';' | ')' | '}' => {
                    self.end_statement(Sep::Seq);
                    self.i += 1;
                }
                '|' if self.at(1) == Some('|') => {
                    self.end_statement(Sep::Seq);
                    self.i += 2;
                }
                '|' => {
                    // `|&` (Bash) pipes standard error too.
                    let n = if self.at(1) == Some('&') { 2 } else { 1 };
                    self.end_statement(Sep::Pipe);
                    self.i += n;
                }
                '&' if self.at(1) == Some('&') => {
                    self.end_statement(Sep::Seq);
                    self.i += 2;
                }
                '&' if d == Dialect::PowerShell && self.ps_call_position() => {
                    // The call operator: the next word is a command, even quoted.
                    self.end_word();
                    self.push('&', false);
                    self.end_word();
                    self.i += 1;
                }
                '&' => {
                    self.end_statement(if d == Dialect::Bash {
                        Sep::Background
                    } else {
                        Sep::Seq
                    });
                    self.i += 1;
                }
                '\'' if d != Dialect::Cmd => self.single_quoted(),
                '"' => self.double_quoted(),
                '@' if d == Dialect::PowerShell
                    && self.word.is_none()
                    && matches!(self.at(1), Some('\'' | '"')) =>
                {
                    let quote = self.at(1).unwrap_or('"');
                    if !self.here_string(quote) {
                        self.push('@', false);
                        self.i += 1;
                    }
                }
                '$' if d != Dialect::Cmd => self.dollar(false),
                '`' if d == Dialect::Bash => self.backtick(false),
                '\\' if d == Dialect::Bash => self.escape(),
                '`' if d == Dialect::PowerShell => self.escape(),
                '^' if d == Dialect::Cmd => self.escape(),
                c => {
                    self.push(c, false);
                    self.i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
