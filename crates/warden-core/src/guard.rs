//! `warden guard`: main's routing hook runs it before each Bash, PowerShell and Monitor command (Claude's
//! `PreToolUse`). It refuses a command that would start `codex` on the Codex app's folder: with no `CODEX_HOME` (Codex
//! then uses `~/.codex`), an empty one, or one that is that folder or a folder in it, however it is written.
//!
//! The command is read only for this check: never logged, kept, sent or repeated (the refusal names no part of it).
//! It is a safety net, not a shell. It reads the command's statements in order, skipping quoted text, comments,
//! heredoc bodies and PowerShell here-strings, and looks inside command substitutions and `bash -c`,
//! `powershell -Command` and `cmd /c`. The `CODEX_HOME` a `codex` run gets is its own prefix assignment, else the
//! latest earlier `export`, `set` or `$env:` assignment (or `unset`, `Remove-Item`), else the one the hook inherited.
//! A value it cannot expand (another variable, a command's output) is let through, and so is a script it cannot see
//! into.

use crate::detect::Env;
use crate::routing::Shell;
use std::path::Path;

/// The tools whose commands the guard reads (its hook group's matcher, joined with `|`).
pub const TOOLS: [&str; 3] = ["Bash", "PowerShell", "Monitor"];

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

/// Whether `command` starts `codex` on the Codex app's folder, and why. `inherited` is the hook's own `CODEX_HOME`
/// (the session's), which the command's runs get unless it changes it.
pub fn check(command: &str, inherited: Option<&Path>, env: &Env) -> Option<Refusal> {
    if !command.to_ascii_lowercase().contains("codex") {
        return None;
    }
    let mut vars = Vars {
        env: inherited.map_or(Home::Unset, |p| classify(&p.to_string_lossy(), env)),
        shell: None,
    };
    let mut refusal = None;
    run(command, &mut vars, env, &mut refusal, 0);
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
        None => " Warden has no Codex account that can take work now: ask the user which account to use.".to_owned(),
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
/// (bash), which `export CODEX_HOME` would hand on.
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

/// Shells whose command argument is read as a command of its own.
const SHELLS: [&str; 8] = [
    "bash",
    "sh",
    "zsh",
    "dash",
    "ksh",
    "pwsh",
    "powershell",
    "cmd",
];

/// How deep nested shells are followed.
const MAX_DEPTH: usize = 4;

fn run(text: &str, vars: &mut Vars, env: &Env, refusal: &mut Option<Refusal>, depth: usize) {
    for statement in statements(text) {
        analyse(&statement, vars, env, refusal, depth);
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

/// A shell assignment `NAME=value` whose name and `=` are outside quotes: the name and the value.
fn assignment(w: &Word) -> Option<(&str, &str)> {
    let eq = w.text.find('=')?;
    let name = &w.text[..eq];
    let bare_bytes: usize = w.text.chars().take(w.bare).map(char::len_utf8).sum();
    let valid = !name.is_empty()
        && eq < bare_bytes
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| (name, &w.text[eq + 1..]))
}

/// `NAME=value`, quoted or not.
fn loose_assignment(w: &Word) -> Option<(&str, &str)> {
    let (name, value) = w.text.split_once('=')?;
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some((name, value))
}

/// PowerShell's `$env:NAME` (or `${env:NAME}`) at the start of a word: the name and what follows it.
fn ps_env(text: &str) -> Option<(&str, &str)> {
    let lower = text.to_ascii_lowercase();
    let (rest, braced) = if lower.starts_with("${env:") {
        (&text[6..], true)
    } else if lower.starts_with("$env:") {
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

fn analyse(
    words: &[Word],
    vars: &mut Vars,
    env: &Env,
    refusal: &mut Option<Refusal>,
    depth: usize,
) {
    let mut i = 0;
    let mut prefix: Option<Home> = None;
    let mut bare_set: Option<Home> = None;
    while let Some((name, value)) = words.get(i).and_then(assignment) {
        if is_codex_home(name) {
            let home = classify(value, env);
            prefix = Some(home);
            bare_set = Some(home);
        }
        i += 1;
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
    if let Some((name, after)) = ps_env(&first.text) {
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
    match name.as_str() {
        "codex" => {
            if let Some(r) = refuse(effective)
                && refusal.is_none()
            {
                *refusal = Some(r);
            }
        }
        "export" | "set" | "declare" | "typeset" => {
            let exports = name != "declare" && name != "typeset"
                || args
                    .iter()
                    .any(|w| w.text.starts_with('-') && w.text.contains('x'));
            for w in args {
                // cmd's `set "NAME=value"` has its name in quotes too.
                let parsed = if name == "set" {
                    loose_assignment(w)
                } else {
                    assignment(w)
                };
                if let Some((n, value)) = parsed {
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
        "unset" => {
            if args.iter().any(|w| is_codex_home(&w.text)) {
                vars.env = Home::Unset;
                vars.shell = None;
            }
        }
        "remove-item" | "ri" | "rm" | "del" | "erase" | "rd" | "rmdir" => {
            let removes = args.iter().any(|w| {
                let t = w.text.to_ascii_lowercase();
                t == "env:codex_home" || t == "env:\\codex_home" || t == "env:/codex_home"
            });
            if removes {
                vars.env = Home::Unset;
            }
        }
        _ if SHELLS.contains(&name.as_str()) && depth < MAX_DEPTH => {
            let flag = args.iter().position(|w| {
                let t = w.text.to_ascii_lowercase();
                match name.as_str() {
                    "cmd" => t == "/c" || t == "/k",
                    "pwsh" | "powershell" => t == "-c" || t == "-command" || t == "/c",
                    _ => {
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
                let mut inner_vars = Vars {
                    env: effective,
                    shell: None,
                };
                run(&inner.join(" "), &mut inner_vars, env, refusal, depth + 1);
            }
        }
        _ => {}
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
    if env.in_codex_app(Path::new(&from_git_bash(&expanded))) {
        Home::App
    } else {
        Home::Other
    }
}

/// The value with the home folder's variables and a leading `~` put in; `None` when another variable is left (or
/// there is no home folder).
fn expand(value: &str, env: &Env) -> Option<String> {
    let home = env.home.as_ref()?.to_string_lossy().into_owned();
    let mut v = value.to_owned();
    if v == "~" || v.starts_with("~/") || v.starts_with("~\\") {
        v = format!("{home}{}", &v[1..]);
    }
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
    let mut rest = v.as_str();
    'scan: while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        for name in NAMES {
            if lower.starts_with(name) {
                let after = &rest[name.len()..];
                // `$HOME` must end there (`$HOMEDRIVE` is another variable); braced and `%` forms end themselves.
                let ends = name.ends_with('}')
                    || name.ends_with('%')
                    || !after
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                if ends {
                    out.push_str(&home);
                    rest = after;
                    continue 'scan;
                }
            }
        }
        let c = rest.chars().next()?;
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    let another = out.contains('$') || {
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
    /// How many of its first characters were outside quotes.
    bare: usize,
    /// Whether any part of it was in quotes.
    quoted: bool,
}

/// The command's statements in the order they run, each as its words. A command substitution's statements come before
/// the statement it is in.
fn statements(text: &str) -> Vec<Vec<Word>> {
    let chars: Vec<char> = text.chars().collect();
    let mut s = Split {
        chars: &chars,
        i: 0,
        out: Vec::new(),
        statement: Vec::new(),
        word: None,
        heredocs: Vec::new(),
    };
    s.run();
    s.end_statement();
    s.out
}

struct Split<'a> {
    chars: &'a [char],
    i: usize,
    out: Vec<Vec<Word>>,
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
            self.out.push(std::mem::take(&mut self.statement));
        }
    }

    /// The text up to the `)` that closes a `(` just read, skipping quoted text; the index after it.
    fn closing_paren(&self, from: usize) -> (String, usize) {
        let mut depth = 1;
        let mut quote: Option<char> = None;
        let mut j = from;
        while let Some(&c) = self.chars.get(j) {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        return (self.chars[from..j].iter().collect(), j + 1);
                    }
                }
                _ => {}
            }
            j += 1;
        }
        (self.chars[from..].iter().collect(), j)
    }

    /// A command substitution's statements, run before the statement it is in; its output stands in the word as an
    /// unknown value.
    fn substitution(&mut self, inner: &str, quoted: bool) {
        self.out.extend(statements(inner));
        for c in "$()".chars() {
            self.push(c, quoted);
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
                    .position(|&c| c == '}')
                    .map_or(self.chars.len(), |p| self.i + p + 1);
                for k in self.i..end {
                    self.push(self.chars[k], quoted);
                }
                self.i = end;
            }
            _ => {
                self.push('$', quoted);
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
                return;
            }
            self.push(c, true);
        }
    }

    fn double_quoted(&mut self) {
        self.open_quote();
        self.i += 1;
        while let Some(c) = self.at(0) {
            match c {
                '"' => {
                    self.i += 1;
                    return;
                }
                '\\' | '`' if matches!(self.at(1), Some('"' | '\\' | '`' | '$')) => {
                    self.push(self.at(1).unwrap_or(c), true);
                    self.i += 2;
                }
                '$' => self.dollar(true),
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

    fn run(&mut self) {
        while let Some(c) = self.at(0) {
            match c {
                '\n' => {
                    self.end_statement();
                    self.i += 1;
                    self.heredoc_bodies();
                }
                ' ' | '\t' | '\r' => {
                    self.end_word();
                    self.i += 1;
                }
                '#' if self.word.is_none() => {
                    while self.at(0).is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                '<' if self.at(1) == Some('<') && self.at(2) != Some('<') => self.heredoc(),
                '<' | '>' => {
                    // A redirection: `2>&1` and `<&` are not statement ends.
                    self.end_word();
                    self.i += 1;
                    while matches!(self.at(0), Some('>' | '<' | '&')) {
                        self.i += 1;
                    }
                }
                '&' if self.at(1) == Some('>') => {
                    self.end_word();
                    self.i += 2;
                }
                ';' | '&' | '|' | '(' | ')' | '{' | '}' => {
                    self.end_statement();
                    self.i += 1;
                }
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '@' if self.word.is_none() && matches!(self.at(1), Some('\'' | '"')) => {
                    let quote = self.at(1).unwrap_or('"');
                    if !self.here_string(quote) {
                        self.push('@', false);
                        self.i += 1;
                    }
                }
                '$' => self.dollar(false),
                '\\' | '`' if matches!(self.at(1), Some('\n')) => self.i += 2,
                '\\' | '`' if self.at(1) == Some('\r') && self.at(2) == Some('\n') => self.i += 3,
                '`' => {
                    // Bash's command substitution, when it closes; otherwise PowerShell's escape character.
                    match self.chars[self.i + 1..].iter().position(|&c| c == '`') {
                        Some(p) => {
                            let inner: String =
                                self.chars[self.i + 1..self.i + 1 + p].iter().collect();
                            self.i += p + 2;
                            self.substitution(&inner, false);
                        }
                        None => {
                            self.push('`', false);
                            self.i += 1;
                        }
                    }
                }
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
