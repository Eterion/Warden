//! `warden guard`: main's routing hook runs it before each Bash, PowerShell and Monitor command (Claude's
//! `PreToolUse`). It refuses a command that would start `codex` on the Codex app's folder: with no `CODEX_HOME` (Codex
//! then uses `~/.codex`), an empty one, or one that is that folder or a folder in it, however it is written.
//!
//! The command is read only for this check: never logged, kept, sent or repeated (the refusal names no part of it).
//! It is a safety net, not a shell. It reads the command as the tool's shell would ([`Dialect`]: Git Bash for Bash
//! and Monitor, PowerShell, and cmd inside `cmd /c`): its statements in order, skipping quoted text, comments,
//! heredoc bodies and PowerShell here-strings, and looking inside command substitutions, subshells and
//! `bash -c`, `powershell -Command` and `cmd /c`. The `CODEX_HOME` a `codex` run gets is its own prefix assignment,
//! else the latest earlier `export` (Bash), `$env:` assignment (PowerShell) or `set` (cmd), or an `unset` or
//! `Remove-Item`, else the one the hook inherited. A subshell's assignments stay inside it. A value it cannot expand
//! (another variable, a command's output) is let through, and so is a script it cannot see into. A network path is
//! never opened: it is let through without being looked at.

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

/// Programs that start the program named after them (and their flags).
const WRAPPERS: [&str; 13] = [
    "env",
    "exec",
    "nohup",
    "time",
    "command",
    "npx",
    "start",
    "call",
    "sudo",
    "nice",
    "xargs",
    "start-process",
    ".",
];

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
            Item::Subshell(inner) => {
                let mut inner_vars = *vars;
                run_items(inner, dialect, &mut inner_vars, env, refusal, depth + 1);
                // A subshell's changes stay inside it, except one that leaves no safe folder: PowerShell's
                // subexpressions share the environment, so a `Remove-Item` there is not missed.
                if vars.env == Home::Other && inner_vars.env != Home::Other {
                    vars.env = inner_vars.env;
                }
            }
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
    // PowerShell: `$env:CODEX_HOME = value`, `$env:CODEX_HOME='value'`.
    if dialect == Dialect::PowerShell
        && let Some((name, after)) = ps_env(&first.text)
    {
        if is_codex_home(name) {
            let value = match after.strip_prefix('=') {
                Some(v) if !v.is_empty() || words.get(i + 1).is_none() => Some(v.to_owned()),
                Some(_) => words.get(i + 1).map(|w| w.text.clone()),
                None if after.is_empty() && words.get(i + 1).is_some_and(|w| w.text == "=") => {
                    Some(
                        words
                            .get(i + 2)
                            .map_or_else(String::new, |w| w.text.clone()),
                    )
                }
                None => None,
            };
            if let Some(value) = value {
                vars.env = classify(&value, env);
            }
        }
        return;
    }
    // Wrappers, each with its flags, before the program they start.
    loop {
        let Some(w) = words.get(i) else {
            return;
        };
        let name = program_name(&w.text);
        if w.quoted || !WRAPPERS.contains(&name.as_str()) {
            break;
        }
        i += 1;
        if name == "start" && words.get(i).is_some_and(|w| w.quoted) {
            // `start "title" program`
            i += 1;
        }
        while let Some(w) = words.get(i) {
            if name == "env"
                && let Some((n, value)) = assignment(w)
            {
                if is_codex_home(n) {
                    prefix = Some(classify(value, env));
                }
                i += 1;
            } else if name == "env" && (w.text == "-u" || w.text == "--unset") {
                if words.get(i + 1).is_some_and(|w| is_codex_home(&w.text)) {
                    prefix = Some(Home::Unset);
                }
                i += 2;
            } else if name == "env"
                && (w.text == "-i" || w.text == "-" || w.text == "--ignore-environment")
            {
                prefix = Some(Home::Unset);
                i += 1;
            } else if name == "command" && (w.text == "-v" || w.text == "-V") {
                // A lookup, not a run.
                return;
            } else if w.text.starts_with('-')
                || (matches!(name.as_str(), "start" | "call") && w.text.starts_with('/'))
            {
                i += 1;
            } else {
                break;
            }
        }
    }
    let Some(program) = words.get(i) else {
        return;
    };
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
            let exports = name == "export"
                || args
                    .iter()
                    .any(|w| w.text.starts_with('-') && w.text.contains('x'));
            for w in args {
                if let Some((n, value)) = assignment(w) {
                    if is_codex_home(n) {
                        let home = classify(value, env);
                        vars.shell = Some(home);
                        if exports {
                            vars.env = home;
                        }
                    }
                } else if name == "export"
                    && is_codex_home(&w.text)
                    && let Some(home) = vars.shell
                {
                    vars.env = home;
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
            for (n, value) in args.iter().filter_map(loose_assignment) {
                if is_codex_home(n) {
                    vars.env = classify(value, env);
                }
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
/// own, with the `CODEX_HOME` the shell gets. Its changes end with it.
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
    if let Some(at) = flag {
        let inner: Vec<&str> = args[at + 1..].iter().map(|w| w.text.as_str()).collect();
        let mut vars = Vars {
            env: home,
            shell: None,
        };
        run(
            &inner.join(" "),
            dialect,
            &mut vars,
            env,
            refusal,
            depth + 1,
        );
    }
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

/// The path as a local folder the guard may look at, `\\?\C:\...` and `\\localhost\c$\...` written as `C:\...`; `None`
/// for any other network or device path, or a drive other than the home folder's. Those are never opened: a network
/// path would make Windows connect to another computer, and the Codex app's folder is on the home folder's drive.
fn local_path(path: &str, env: &Env) -> Option<String> {
    let mut p = path.replace('/', "\\");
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
    if p.starts_with(r"\\") {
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

/// A command's parts in the order they run: statements, and subshells (`(...)`, command substitutions) whose changes
/// stay inside them. A substitution comes before the statement it is in.
#[derive(Debug)]
enum Item {
    Statement(Vec<Word>),
    Subshell(Vec<Item>),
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
    };
    s.run();
    s.end_statement();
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
            self.statement.push(w);
        }
    }

    fn end_statement(&mut self) {
        self.end_word();
        if !self.statement.is_empty() {
            self.items
                .push(Item::Statement(std::mem::take(&mut self.statement)));
        }
    }

    /// The text up to the `)` that closes a `(` just read, skipping quoted text; the index after it.
    fn closing_paren(&self, from: usize) -> (String, usize) {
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
                None if c == '(' => depth += 1,
                None if c == ')' => {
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

    /// Text that runs as a subshell of its own; `None` past [`MAX_DEPTH`] (not read).
    fn nested(&self, inner: &str) -> Option<Item> {
        (self.depth + 1 < MAX_DEPTH)
            .then(|| Item::Subshell(parse(inner, self.dialect, self.depth + 1)))
    }

    /// A command substitution: it runs before the statement it is in, and its output stands in the word as an unknown
    /// value.
    fn substitution(&mut self, inner: &str, quoted: bool) {
        if let Some(item) = self.nested(inner) {
            self.items.push(item);
        }
        for c in "$()".chars() {
            self.push(c, quoted);
        }
    }

    /// `(...)` where a statement starts: a subshell (Bash) or a group (PowerShell, cmd).
    fn paren(&mut self) {
        self.end_statement();
        let (inner, next) = self.closing_paren(self.i + 1);
        self.i = next;
        if let Some(item) = self.nested(&inner) {
            self.items.push(item);
        }
    }

    /// `$`: a substitution `$(...)`, a braced variable `${...}` (kept whole), or a plain `$`.
    fn dollar(&mut self, quoted: bool) {
        match self.at(1) {
            Some('(') => {
                let (inner, next) = self.closing_paren(self.i + 2);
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
                    self.end_statement();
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
                    // A redirection: `2>&1` and `<&` are not statement ends.
                    self.end_word();
                    self.i += 1;
                    while matches!(self.at(0), Some('>' | '<' | '&')) {
                        self.i += 1;
                    }
                }
                '&' if d == Dialect::Bash && self.at(1) == Some('>') => {
                    self.end_word();
                    self.i += 2;
                }
                '(' => self.paren(),
                ';' | '&' | '|' | ')' | '{' | '}' => {
                    self.end_statement();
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
