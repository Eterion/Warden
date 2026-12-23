//! Keeping Warden's accounts in step with main: main's `CLAUDE.md` and main's own skills, so delegated work runs with
//! the user's instructions.
//!
//! - **Instructions.** A Claude account's `CLAUDE.md` holds Warden's block: the start line [`CLAUDE_START`], one import
//!   of main's file (`@~/.claude/CLAUDE.md`, or main's full path when `~` is not the home main is in), and the end line
//!   [`END`], so the account reads main's current text with nothing copied. A Codex account's `AGENTS.md` holds the
//!   block between [`CODEX_START`] and [`END`] with a copy of main's text instead (Codex has no imports), written again
//!   whenever main's changes; a non-empty `AGENTS.override.md` beside it, which Codex reads instead, is reported. The
//!   block goes first in a file that had none and is replaced where it stands; nothing else is added, and every byte
//!   outside it stays as it was. A file the block would take past [`MAX_TEXT`], more than Warden reads back, is left
//!   as it is. A missing file is created with the block only. Without a main `CLAUDE.md` the block goes, and a file left
//!   empty goes with it. Only the exact marker lines count, once each: anything else that looks like Warden's (a second
//!   start, a missing or stray end, another `<!-- Warden:` line) is refused, not guessed at. While main's `CLAUDE.md`
//!   (or main's folder) is a link, a Claude account's block is taken out, since its import would lead through the link.
//! - **Skills.** Each folder in main's `skills` (not the ones the Claude app manages itself, such as `synced`, and not
//!   hidden ones) is copied whole to the account's `skills/<name>`, with [`MARKER`] inside saying Warden made it; a
//!   Codex account's `SKILL.md` alone may differ, getting the frontmatter Codex needs when main's lacks it
//!   ([`adapt_for_codex`]). Only
//!   folders carrying the marker are ever updated or removed: a folder of the same name the account has of its own is
//!   left alone and reported, and so is one of Warden's copies that holds a link or cannot be read. A copy goes only
//!   once its skill is known to be gone from main: while main's `skills` cannot be read, or a skill there is refused (a
//!   link) or cannot be copied, the copies stay. A `skills` folder Warden made carries [`FOLDER_MARKER`], and only such
//!   a folder goes once nothing else is in it. A copy is removed with its marker last, so one that cannot go yet stays
//!   Warden's, and is reported.
//!
//! Nothing else in an account folder is ever written: no login, settings, `.claude.json`, `config.toml` or MCP
//! servers. Main's folder is only read; nothing is written in the Codex app's folder (`~/.codex`), however its path is
//! written. Nothing is read or written through a link or junction: every folder and file is opened as it is on disk
//! (never what a link leads to) and checked by its own handle, and the folders are held open from the root down for as
//! long as Warden works in them (the account's and main's, their `skills`, each skill folder while it is read or
//! built), so none can be renamed, removed or replaced with a link meanwhile. A link anywhere is refused and reported.
//! A file is replaced atomically: the new text staged and flushed first, then the file held so nobody else writes it,
//! read a last time and replaced only if it still holds what was read; a skill copy is
//! built beside its place and renamed into it, and a copy moved aside to go is checked again before it is removed.
//! Writing takes a turn ([`Turn`], the data folder's [`LOCK_FILE`]), so `warden unhook` can stop the running Warden's
//! syncs before it cleans up. What a sync changed and why it could not are said in plain words, never with any of the
//! text.

use crate::detect::{self, Env};
use crate::model::Provider;
use crate::store::{self, ServerLock};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The block's first line in a Claude account's `CLAUDE.md`.
pub const CLAUDE_START: &str =
    "<!-- Warden: kept in step with main's CLAUDE.md; edit main's, not this block -->";
/// The block's first line in a Codex account's `AGENTS.md`.
pub const CODEX_START: &str = "<!-- Warden: a copy of main's CLAUDE.md, kept in step with it; edit main's, not this block -->";
/// What every line that looks like the start of Warden's block begins with.
const START_PREFIX: &str = "<!-- Warden:";
/// The block's last line.
pub const END: &str = "<!-- /Warden -->";
/// The file inside each skill copy that says Warden made it. Only folders with it are updated or removed.
pub const MARKER: &str = ".warden-copy";
const MARKER_TEXT: &str = "Warden copied this skill from main's skills folder and keeps it in step: edit main's skill, not this copy. Warden replaces or removes this folder only while this file is in it.\n";
/// The file inside an account's `skills` folder that Warden made for its copies. Only such a folder is ever removed,
/// once nothing else is in it.
pub const FOLDER_MARKER: &str = ".warden-folder";
const FOLDER_MARKER_TEXT: &str = "Warden made this skills folder for its copies of main's skills. It removes the folder only while this file is the only thing in it.\n";
/// Codex reads this file in place of `AGENTS.md` when it is there and not empty.
const CODEX_OVERRIDE: &str = "AGENTS.override.md";
const SKILLS: &str = "skills";
const MAIN_INSTRUCTIONS: &str = "CLAUDE.md";
/// Folders in main's `skills` that the Claude app manages itself: never copied.
const APP_MANAGED: [&str; 1] = ["synced"];
/// The names of a skill copy being built, and of one on its way out, beside the copies.
const NEW_PREFIX: &str = ".warden-new-";
const OLD_PREFIX: &str = ".warden-old-";
/// The most an instructions file may hold, main's or an account's, read or written (Claude Code skips larger ones).
pub const MAX_TEXT: u64 = 4 * 1024 * 1024;
/// The most a skill may hold to be copied.
const MAX_SKILL_FILES: usize = 1_000;
const MAX_SKILL_BYTES: u64 = 16 * 1024 * 1024;

/// In the data folder: held, unshared, while a block or skill copies are written, by the server for each sync and by
/// `warden unhook` while it cleans up.
pub const LOCK_FILE: &str = "in-step.lock";
/// In the data folder: left by `warden unhook`, so the running Warden writes nothing more in an account folder.
/// Cleared when Warden starts again.
pub const STOP_FILE: &str = "in-step.stop";
/// How long `warden unhook`, and Warden at start, wait for a turn the other holds.
const TURN_WAIT: Duration = Duration::from_secs(30);

/// What one sync did: the changes, for the log (names only, never text), and why main's instructions or skills could
/// not be brought in step (`None`: in step).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub changed: Vec<String>,
    pub instructions: Option<String>,
    pub skills: Option<String>,
}

impl Report {
    /// The same reason for both, when nothing could be done at all.
    pub fn refused(why: &str) -> Report {
        Report {
            changed: Vec::new(),
            instructions: Some(why.to_owned()),
            skills: Some(why.to_owned()),
        }
    }

    pub fn in_step(&self) -> bool {
        self.instructions.is_none() && self.skills.is_none()
    }
}

/// The instructions file a provider's account reads from its folder.
pub fn file_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "CLAUDE.md",
        Provider::Codex => "AGENTS.md",
    }
}

/// The home Claude Code expands `~` to in an import: the user profile folder of the processes it runs in.
pub fn tilde_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

// ---- Turns ----------------------------------------------------------------------------------------------------------

/// A turn to write in the accounts' folders: the data folder's [`LOCK_FILE`], held unshared until this is dropped.
pub struct Turn {
    _file: Option<fs::File>,
}

fn open_turn(data_dir: &Path) -> io::Result<Turn> {
    let mut o = fs::OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    Ok(Turn {
        _file: Some(o.open(data_dir.join(LOCK_FILE))?),
    })
}

fn wait_for_turn(data_dir: &Path) -> io::Result<Turn> {
    let deadline = Instant::now() + TURN_WAIT;
    loop {
        match open_turn(data_dir) {
            Err(e) if store::is_held(&e) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// The running Warden's turn to sync: `None` while `warden unhook` holds the turn, or once it has stopped this
/// Warden's syncs; an error when the turn could not be taken at all.
pub fn server_turn(lock: &ServerLock) -> io::Result<Option<Turn>> {
    match open_turn(lock.data_dir()) {
        Ok(turn) => match fs::symlink_metadata(lock.data_dir().join(STOP_FILE)) {
            Ok(_) => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some(turn)),
            Err(e) => Err(e),
        },
        Err(e) if store::is_held(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// When Warden starts: a stop an earlier uninstall left behind no longer applies. Waits for an uninstall cleaning up
/// meanwhile.
pub fn clear_stop(lock: &ServerLock) -> io::Result<()> {
    let _turn = wait_for_turn(lock.data_dir())?;
    match fs::remove_file(lock.data_dir().join(STOP_FILE)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// For `warden unhook`: stops the running Warden's syncs for as long as it runs, then waits for one under way to
/// finish, so nothing is written back behind the uninstall. A data folder that is not there has no Warden to stop.
pub fn uninstall_turn(data_dir: &Path) -> io::Result<Turn> {
    if !data_dir.is_dir() {
        return Ok(Turn { _file: None });
    }
    store::write_atomic(
        &data_dir.join(STOP_FILE),
        b"Warden is being uninstalled: the running Warden keeps no account in step with main any more.\n",
    )?;
    wait_for_turn(data_dir)
}

/// Brings one Warden account in step with main: its instructions file's block and its skill copies. Only the process
/// holding the data folder's server lock syncs, in its turn.
pub fn sync(
    _lock: &ServerLock,
    _turn: &Turn,
    env: &Env,
    provider: Provider,
    account: &Path,
    tilde_home: Option<&Path>,
) -> Report {
    // Held until the sync is done: neither the account's folder nor main's can be swapped for a link meanwhile.
    let _account = match check_account(env, account) {
        Ok(held) => held,
        Err(refused) => return Report::refused(&refused.why),
    };
    let main = match hold_main(env) {
        Ok(main) => main,
        // Main's folder a link: a Claude account's import would lead Claude Code through it, so its block is taken
        // out, as when main has no CLAUDE.md; skill copies, which hold nothing of main's live, stay.
        Err(refused) if refused.link && provider == Provider::Claude => {
            let mut report = Report::refused(&refused.why);
            report.instructions = Some(withdraw(
                account,
                provider,
                &refused.why,
                &mut report.changed,
            ));
            return report;
        }
        // Nothing of main's can be known: everything in the account stays as it is.
        Err(refused) => return Report::refused(&refused.why),
    };
    between("held");
    let main_folder = main.as_ref().map(|(folder, _)| folder.as_path());
    let mut report = Report::default();
    report.instructions = match wanted_block(provider, main_folder, tilde_home) {
        Wanted::Block(block) => {
            write_instructions(account, provider, Some(block), &mut report.changed)
                // Only main's instructions in the block can be kept out by the override.
                .and_then(|()| override_check(provider, account))
                .err()
        }
        Wanted::Nothing => write_instructions(account, provider, None, &mut report.changed).err(),
        Wanted::Keep(why) => Some(why),
        Wanted::Withdraw(why) => Some(withdraw(account, provider, &why, &mut report.changed)),
    };
    let wanted = match main_folder {
        Some(main) => main_skills(main),
        None => MainSkills::none(),
    };
    report.skills = sync_skills(account, provider, wanted, &mut report.changed).err();
    report
}

/// Takes Warden's block and skill copies out of an account (switched off, removed, or Warden uninstalled). An account
/// folder that is missing, a link or reached through one, not a folder, main's or the Codex app's holds nothing of
/// Warden's, and nothing is written there; one that cannot be opened is reported.
pub fn remove(_turn: &Turn, env: &Env, provider: Provider, account: &Path) -> Report {
    let _account = match check_account(env, account) {
        Ok(held) => held,
        Err(refused) if refused.nothing_of_ours => return Report::default(),
        Err(refused) => return Report::refused(&refused.why),
    };
    let mut report = Report::default();
    report.instructions = write_instructions(account, provider, None, &mut report.changed).err();
    report.skills = sync_skills(account, provider, MainSkills::none(), &mut report.changed).err();
    report
}

// ---- Files and folders, as they are on disk -------------------------------------------------------------------------

#[cfg(windows)]
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 0x1;
#[cfg(windows)]
const FILE_SHARE_WRITE: u32 = 0x2;
#[cfg(windows)]
const FILE_SHARE_DELETE: u32 = 0x4;

/// Why an entry could not be opened as what it was expected to be.
#[derive(Debug)]
pub(crate) enum Open {
    Missing,
    /// A link, a junction or any other reparse point: the entry itself was opened, never what it leads to.
    Link,
    /// A folder where a file was expected, or the other way round.
    Other,
    Io(io::Error),
}

impl Open {
    /// As a reason, in plain words.
    fn said(&self) -> String {
        match self {
            Open::Missing => "it is not there".into(),
            Open::Link => "it holds a link".into(),
            Open::Other => "it is not what it was".into(),
            Open::Io(e) => said(e),
        }
    }

    fn into_io(self) -> io::Error {
        match self {
            Open::Io(e) => e,
            other => io::Error::other(other.said()),
        }
    }
}

/// Whether an entry, as its own handle (or the entry itself) sees it, is a link, a junction or another reparse point.
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

/// Opens an entry as it is on disk, never what a link leads to, and checks it by its own handle: a folder (`folder`) is
/// held, so while the handle is open nobody can rename, remove or replace it, nor a folder above it; a file is opened
/// to be read through the same handle.
pub(crate) fn open_entry(path: &Path, folder: bool) -> Result<fs::File, Open> {
    open_shared(path, folder, !folder)
}

/// Opens a file Warden is about to replace or delete, as [`open_entry`] does, shared for reading and deleting only:
/// while it is open nobody else can write it, so what is read through it last is what is replaced.
fn open_guarded(path: &Path) -> Result<fs::File, Open> {
    open_shared(path, false, false)
}

/// [`open_entry`] and [`open_guarded`]: a folder is shared for reading and writing what is in it, never for deleting
/// (so it stays); a file for reading and deleting, and for writing too unless it is guarded.
fn open_shared(path: &Path, folder: bool, others_write: bool) -> Result<fs::File, Open> {
    let mut o = fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        o.share_mode(match (folder, others_write) {
            (true, _) => FILE_SHARE_READ | FILE_SHARE_WRITE,
            (false, true) => FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            (false, false) => FILE_SHARE_READ | FILE_SHARE_DELETE,
        });
    }
    #[cfg(not(windows))]
    let _ = others_write;
    #[cfg(not(windows))]
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => return Err(Open::Link),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Open::Missing),
        _ => {}
    }
    let file = o.open(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Open::Missing
        } else {
            Open::Io(e)
        }
    })?;
    let meta = file.metadata().map_err(Open::Io)?;
    if is_link(&meta) {
        return Err(Open::Link);
    }
    if meta.is_dir() != folder {
        return Err(Open::Other);
    }
    Ok(file)
}

/// Folders held open (see [`open_entry`]) for as long as this lives.
pub(crate) struct Held {
    _folders: Vec<fs::File>,
}

/// Holds every folder on the way to `path`, `path` itself included, from the root down. Fails at the first that is
/// missing, a link or junction, not a folder, or cannot be opened.
fn hold_path(path: &Path) -> Result<Held, (PathBuf, Open)> {
    let mut ways: Vec<&Path> = path
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    ways.reverse();
    let mut held = Vec::with_capacity(ways.len());
    for at in ways {
        held.push(open_entry(at, true).map_err(|e| (at.to_owned(), e))?);
    }
    Ok(Held { _folders: held })
}

/// Reads a file through its own handle: `Ok(None)` when it holds more than `max` bytes.
pub(crate) fn read_entry(path: &Path, max: u64) -> Result<Option<Vec<u8>>, Open> {
    let file = open_entry(path, false)?;
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(Open::Io)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

/// Whether a marker file is there, a plain file; an error, its reason, when that could not be looked at (unreadable, or
/// a link where the marker would be), which is never taken for "not there".
fn marked(path: &Path) -> Result<bool, String> {
    match open_entry(path, false) {
        Ok(_) => Ok(true),
        Err(Open::Missing | Open::Other) => Ok(false),
        Err(e) => Err(e.said()),
    }
}

/// An error as the reason given: its kind in Rust's plain words ("permission denied"), or Warden's own sentence.
fn said(e: &io::Error) -> String {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_LOCK_VIOLATION: i32 = 33;
    match e.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => "it is in use".into(),
        None if e.kind() == io::ErrorKind::Other => e.to_string(),
        _ => e.kind().to_string(),
    }
}

/// A test's own step, run between Warden checking what is on disk and using it, to change it underneath.
#[cfg(test)]
pub(crate) type Step = Box<dyn FnMut(&str)>;

#[cfg(test)]
thread_local! {
    pub(crate) static BETWEEN: std::cell::RefCell<Option<Step>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn between(point: &str) {
    #[cfg(test)]
    BETWEEN.with(|step| {
        if let Some(step) = step.borrow_mut().as_mut() {
            step(point);
        }
    });
    #[cfg(not(test))]
    let _ = point;
}

/// Why an account folder is not written in, and whether that means nothing of Warden's can be there (it never writes
/// through a link, in a folder that is not there, or in main's or the Codex app's).
pub struct Refused {
    pub nothing_of_ours: bool,
    pub why: String,
}

/// A Warden account's folder and every folder above it, held open from the root down for as long as this lives.
pub struct AccountHeld {
    _held: Held,
}

/// Holds a Warden account's folder and every folder above it open from the root down, as a sync holds them, while
/// Warden writes or takes out its hooks: none can be renamed or swapped for a link meanwhile. Refused for a folder a sync
/// refuses: a link or junction or reached through one, missing, not a folder, main's or the Codex app's
/// (`nothing_of_ours`), or one that cannot be opened.
pub fn hold_account(env: &Env, account: &Path) -> Result<AccountHeld, Refused> {
    let held = check_account(env, account)?;
    between("hooks");
    Ok(AccountHeld { _held: held })
}

/// The account folder Warden may write in, held from the root down: no link or junction on the way to it, nor the
/// folder itself one; a folder; neither main's (or inside it) nor the Codex app's (or inside it), however written.
fn check_account(env: &Env, account: &Path) -> Result<Held, Refused> {
    let refused = |nothing_of_ours: bool, why: String| Refused {
        nothing_of_ours,
        why,
    };
    let held = hold_path(account).map_err(|(at, e)| match e {
        Open::Missing => refused(true, "The account folder is missing.".into()),
        Open::Link if at == account => refused(
            true,
            "The account folder is a link or junction; Warden writes nothing through one.".into(),
        ),
        Open::Link => refused(
            true,
            "The account folder is reached through a link or junction; Warden writes nothing through one."
                .into(),
        ),
        Open::Other => refused(true, "The account folder is not a folder.".into()),
        Open::Io(e) => refused(
            false,
            format!("Warden could not open the account folder ({}).", said(&e)),
        ),
    })?;
    if env.in_codex_app(account) {
        return Err(refused(
            true,
            "That is the Codex app's folder; Warden never writes in it.".into(),
        ));
    }
    if let Some(main) = env.default_folder(Provider::Claude) {
        let main = detect::real_folder(&main);
        if detect::real_folder(account)
            .ancestors()
            .any(|p| detect::same_path(p, &main))
        {
            return Err(refused(
                true,
                "That is main's folder; Warden only reads it.".into(),
            ));
        }
    }
    Ok(held)
}

/// Why main's folder is not read, and whether that is a link on the way to it.
pub(crate) struct MainRefused {
    link: bool,
    why: String,
}

/// Main's folder, held from the root down while it is read: `None` when it is known not to be there; refused when it
/// is a link or junction or reached through one, or cannot be opened.
pub(crate) fn hold_main(env: &Env) -> Result<Option<(PathBuf, Held)>, MainRefused> {
    let main = env.default_folder(Provider::Claude).ok_or(MainRefused {
        link: false,
        why: "Warden could not find main's folder.".into(),
    })?;
    match hold_path(&main) {
        Ok(held) => Ok(Some((main, held))),
        Err((_, Open::Missing | Open::Other)) => Ok(None),
        Err((_, Open::Link)) => Err(MainRefused {
            link: true,
            why: "Main's folder is a link or junction, or reached through one; Warden reads nothing through one, nor points an account at it.".into(),
        }),
        Err((_, Open::Io(e))) => Err(MainRefused {
            link: false,
            why: format!("Warden could not read main's folder ({}).", said(&e)),
        }),
    }
}

/// Takes Warden's block out of an account whose import would lead through a link, keeping why, and why that failed
/// too if it did.
fn withdraw(account: &Path, provider: Provider, why: &str, changed: &mut Vec<String>) -> String {
    match write_instructions(account, provider, None, changed) {
        Ok(()) => why.to_owned(),
        Err(also) => format!("{why} {also}"),
    }
}

// ---- Instructions -------------------------------------------------------------------------------------------------

/// The import line for main's `CLAUDE.md`: `@~/.claude/CLAUDE.md` when main is the `.claude` folder in the home `~`
/// stands for, otherwise main's full path, with forward slashes and each space escaped as Claude Code reads imports.
pub fn import_line(main_file: &Path, tilde_home: Option<&Path>) -> String {
    if tilde_home
        .is_some_and(|h| detect::same_path(&h.join(".claude").join(MAIN_INSTRUCTIONS), main_file))
    {
        return "@~/.claude/CLAUDE.md".into();
    }
    format!(
        "@{}",
        main_file
            .to_string_lossy()
            .replace('\\', "/")
            .replace(' ', "\\ ")
    )
}

/// Whether a line, its line ending left out, is exactly this marker.
fn is_line(line: &str, marker: &str) -> bool {
    line.trim_end_matches(['\r', '\n']) == marker
}

/// What an account's instructions file should hold of main's.
enum Wanted {
    /// The block, its lines without line endings.
    Block(Vec<String>),
    /// No block: main is known to have no `CLAUDE.md`.
    Nothing,
    /// Main's file cannot be used now (unreadable, too large, not copyable): the block stays as it is, for this reason.
    Keep(String),
    /// Main's file is a link a Claude account's import would follow: the block goes, for this reason.
    Withdraw(String),
}

/// What the account's instructions file should hold, from main's `CLAUDE.md` as it is on disk.
fn wanted_block(provider: Provider, main: Option<&Path>, tilde_home: Option<&Path>) -> Wanted {
    let Some(main) = main else {
        return Wanted::Nothing;
    };
    let file = main.join(MAIN_INSTRUCTIONS);
    let bytes = match read_entry(&file, MAX_TEXT) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Wanted::Keep("Main's CLAUDE.md is larger than 4 MB.".into()),
        Err(Open::Missing | Open::Other) => return Wanted::Nothing,
        Err(Open::Link) => {
            let why = "Main's CLAUDE.md is a link; Warden reads nothing through one, nor points an account at it.";
            // A copy holds nothing of it live; an import would read through it.
            return match provider {
                Provider::Claude => Wanted::Withdraw(why.into()),
                Provider::Codex => Wanted::Keep(why.into()),
            };
        }
        Err(Open::Io(e)) => {
            return Wanted::Keep(format!(
                "Warden could not read main's CLAUDE.md ({}).",
                said(&e)
            ));
        }
    };
    if provider == Provider::Claude {
        // Claude Code reads main's file itself, through the import.
        return Wanted::Block(vec![
            CLAUDE_START.to_owned(),
            import_line(&file, tilde_home),
            END.to_owned(),
        ]);
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Wanted::Keep("Main's CLAUDE.md is not text.".into());
    };
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let lines: Vec<&str> = text.trim_end().lines().collect();
    if lines
        .iter()
        .any(|l| is_line(l, END) || l.trim_start().starts_with(START_PREFIX))
    {
        return Wanted::Keep(
            "Main's CLAUDE.md holds one of the lines Warden marks its block with, so it cannot be copied."
                .into(),
        );
    }
    let mut block = vec![CODEX_START.to_owned()];
    block.extend(lines.iter().map(|l| (*l).to_owned()));
    block.push(END.to_owned());
    Wanted::Block(block)
}

/// A file's text with Warden's block in place of the one it had (first in the file when it had none), or without it
/// (`block` `None`); every byte outside the block, the byte order mark and line endings included, stays as it was.
/// `Ok(None)`: nothing would be left, so the file goes. Refused when the file holds anything ambiguous: a line that
/// starts like Warden's but is not one of its start lines, more than one start or end line, or an end without a start
/// before it, so nothing of the user's is ever taken with the block.
pub fn with_block(
    current: &str,
    block: Option<&[String]>,
    name: &str,
) -> Result<Option<String>, String> {
    let (bom, body) = match current.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", current),
    };
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_start().starts_with(START_PREFIX))
        .collect();
    let ends: Vec<usize> = (0..lines.len())
        .filter(|&i| is_line(lines[i], END))
        .collect();
    if starts
        .iter()
        .any(|&i| !is_line(lines[i], CLAUDE_START) && !is_line(lines[i], CODEX_START))
    {
        return Err(format!(
            "{name} has a line that starts like Warden's block but is not one; take it out or put it right by hand."
        ));
    }
    let span = match (starts.as_slice(), ends.as_slice()) {
        ([], []) => None,
        ([s], [e]) if e > s => Some((*s, *e)),
        _ => {
            return Err(format!(
                "Warden's block in {name} is not whole (one start line, then one end line, {END}); put it right or take it out by hand."
            ));
        }
    };
    let text: Option<String> = block.map(|b| b.iter().map(|l| format!("{l}{eol}")).collect());
    let out = match (span, text) {
        (Some((s, e)), text) => format!(
            "{}{}{}",
            lines[..s].concat(),
            text.unwrap_or_default(),
            lines[e + 1..].concat()
        ),
        (None, Some(text)) => format!("{text}{body}"),
        (None, None) => return Ok(Some(current.to_owned())),
    };
    // The byte order mark is the user's too: a file left holding only it stays.
    let out = format!("{bom}{out}");
    if out.is_empty() {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Writes the block into the account's instructions file (or takes it out), reading the file through its own handle
/// and again just before replacing it, so a change made in between is not overwritten. The caller holds the account
/// folder.
fn write_instructions(
    account: &Path,
    provider: Provider,
    block: Option<Vec<String>>,
    changed: &mut Vec<String>,
) -> Result<(), String> {
    let name = file_name(provider);
    let path = account.join(name);
    for _ in 0..3 {
        let current = match read_entry(&path, MAX_TEXT) {
            Ok(Some(bytes)) => {
                Some(String::from_utf8(bytes).map_err(|_| format!("{name} is not text."))?)
            }
            Ok(None) => return Err(format!("{name} is larger than 4 MB.")),
            Err(Open::Missing) => None,
            // Warden never wrote through one, so nothing of its is there to take out.
            Err(Open::Link | Open::Other) if block.is_none() => return Ok(()),
            Err(Open::Link) => {
                return Err(format!(
                    "{name} is a link; Warden writes nothing through one."
                ));
            }
            Err(Open::Other) => return Err(format!("{name} is a folder.")),
            Err(Open::Io(e)) => {
                return Err(format!("Warden could not read {name} ({}).", said(&e)));
            }
        };
        let next = match (&current, &block) {
            (None, None) => return Ok(()),
            (None, Some(b)) => with_block("", Some(b), name)?,
            (Some(cur), b) => with_block(cur, b.as_deref(), name)?,
        };
        if next == current {
            return Ok(());
        }
        // Never more than Warden reads back: it could not take its block out again.
        if next.as_ref().is_some_and(|n| n.len() as u64 > MAX_TEXT) {
            return Err(format!(
                "With Warden's block, {name} would be larger than 4 MB, more than Warden reads back; Warden left it as it is."
            ));
        }
        let had = current.as_deref().is_some_and(|c| {
            c.trim_start_matches('\u{feff}')
                .lines()
                .any(|l| is_line(l, CLAUDE_START) || is_line(l, CODEX_START))
        });
        match replace(&path, current.as_deref(), next.as_deref()) {
            Ok(()) => {
                changed.push(match (had, &next) {
                    (_, None) => format!("{name} removed"),
                    (false, Some(_)) => format!("{name} block added"),
                    (true, Some(_)) if block.is_some() => format!("{name} block updated"),
                    (true, Some(_)) => format!("{name} block removed"),
                });
                return Ok(());
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("Warden could not write {name} ({}).", said(&e))),
        }
    }
    Err(format!("{name} kept changing while Warden wrote it."))
}

/// A Codex account whose `AGENTS.override.md` is there and not empty reads it in place of `AGENTS.md`, so main's
/// instructions in Warden's block do not reach it.
fn override_check(provider: Provider, account: &Path) -> Result<(), String> {
    if provider != Provider::Codex {
        return Ok(());
    }
    let in_use = match read_entry(&account.join(CODEX_OVERRIDE), MAX_TEXT) {
        Err(Open::Missing | Open::Other) => false,
        Ok(Some(text)) => !String::from_utf8_lossy(&text)
            .trim_start_matches('\u{feff}')
            .trim()
            .is_empty(),
        Ok(None) | Err(Open::Link | Open::Io(_)) => true,
    };
    if in_use {
        return Err(format!(
            "Codex reads {CODEX_OVERRIDE} in this account instead of AGENTS.md, so main's instructions in Warden's block do not reach it; empty or remove {CODEX_OVERRIDE} to use them."
        ));
    }
    Ok(())
}

/// Replaces the file (or, with `None`, deletes it) only if it is still a plain file holding `read`, or still missing.
/// The new text goes to a new file renamed over it, so a link put there meanwhile is replaced, never written through.
fn replace(path: &Path, read: Option<&str>, new: Option<&str>) -> io::Result<()> {
    // The new text staged first, beside the file, written in full and flushed.
    let staged = new.map(|text| stage(path, text.as_bytes())).transpose()?;
    between("staged");
    let committed = commit(path, read, staged.as_deref());
    // The staged name goes again only while it is still this call's own: when the commit did not happen, or when the
    // file was made by a second name for it. Renamed into place, it is not there any more to remove.
    if let Some(staged) = &staged
        && !matches!(committed, Ok(Moved::Renamed))
    {
        let _ = fs::remove_file(staged);
    }
    committed.map(|_| ())
}

/// How a commit put the staged file in place.
enum Moved {
    /// Renamed over the file: the staged name is gone.
    Renamed,
    /// Made by a second name (the file was missing), or nothing staged: the staged name is still there.
    Linked,
}

/// Puts the staged file in place of the file (or, with none staged, deletes the file), only if the file still holds
/// `read`, or is still missing. Held so nobody else can write it while it is read a last time and replaced; a missing
/// one is made by a new name for the staged file, which fails if a file came there meanwhile.
fn commit(path: &Path, read: Option<&str>, staged: Option<&Path>) -> io::Result<Moved> {
    let changed = || {
        io::Error::new(
            io::ErrorKind::Interrupted,
            "the file changed while Warden was writing it",
        )
    };
    let Some(read) = read else {
        let Some(staged) = staged else {
            return Ok(Moved::Linked);
        };
        return match fs::hard_link(staged, path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(changed()),
            result => result.map(|()| Moved::Linked),
        };
    };
    let guard = match open_guarded(path) {
        Ok(guard) => guard,
        // Written by someone else right now, gone, or not a plain file any more: changed.
        Err(Open::Io(e)) if store::is_held(&e) => return Err(changed()),
        Err(Open::Io(e)) => return Err(e),
        Err(_) => return Err(changed()),
    };
    let mut now = Vec::new();
    (&guard).take(MAX_TEXT + 1).read_to_end(&mut now)?;
    if now != read.as_bytes() {
        return Err(changed());
    }
    // Accepted gap (the brief, Decisions): the rename or delete acts on the path, since std can bind neither to the
    // handle without unsafe code, which the workspace forbids. The guard shares deleting, so a program running as the
    // user could move the checked file aside and save another in these microseconds; that one would be replaced.
    let done = match staged {
        Some(staged) => fs::rename(staged, path).map(|()| Moved::Renamed),
        None => fs::remove_file(path).map(|()| Moved::Linked),
    };
    drop(guard);
    done
}

/// Writes `bytes` to a new file beside `path` (never one already there, nor through a link) and flushes it to disk. A
/// name already taken is passed over for a fresh one; only a file this call made is ever removed again.
fn stage(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    for _ in 0..64 {
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(format!(
            ".warden-{}-{}.tmp",
            std::process::id(),
            STAGED.fetch_add(1, Ordering::Relaxed)
        ));
        let staged = path.with_file_name(name);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        // From here on the file is this call's own.
        return match file.write_all(bytes).and_then(|()| file.sync_all()) {
            Ok(()) => Ok(staged),
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&staged);
                Err(e)
            }
        };
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name to stage the new text under",
    ))
}

/// Numbers the files staged by this process.
static STAGED: AtomicU32 = AtomicU32::new(0);

// ---- Skills -------------------------------------------------------------------------------------------------------

/// One entry of a skill folder, relative to it: a folder, or a file and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Dir(PathBuf),
    File(PathBuf, u64),
}

/// Everything in a skill folder, folders before what is in them, in name order; [`MARKER`] at its top left out, and
/// the folders held, so they stay as they are while the caller keeps what is returned. Only plain files and folders,
/// each checked by its own handle: a link anywhere refuses the whole folder, as does, `capped` (main's skills), more
/// than a skill may hold. Warden's own copies are walked without that limit, so one is never refused for its size.
fn walk(root: &Path, capped: bool) -> Result<(Vec<Item>, Held), String> {
    fn visit(
        root: &Path,
        rel: &Path,
        capped: bool,
        out: &mut Vec<Item>,
        bytes: &mut u64,
        held: &mut Vec<fs::File>,
    ) -> Result<(), String> {
        let dir = root.join(rel);
        held.push(open_entry(&dir, true).map_err(|e| e.said())?);
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| said(&e))?
            .collect::<io::Result<Vec<_>>>()
            .map_err(|e| said(&e))?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name();
            if rel.as_os_str().is_empty() && name == MARKER {
                continue;
            }
            let rel = rel.join(&name);
            match open_entry(&root.join(&rel), false) {
                Ok(file) => {
                    let size = file.metadata().map_err(|e| said(&e))?.len();
                    *bytes += size;
                    out.push(Item::File(rel, size));
                }
                Err(Open::Other) => {
                    out.push(Item::Dir(rel.clone()));
                    visit(root, &rel, capped, out, bytes, held)?;
                }
                Err(Open::Missing) => {}
                Err(e) => return Err(e.said()),
            }
            if capped && (out.len() > MAX_SKILL_FILES || *bytes > MAX_SKILL_BYTES) {
                return Err("it holds more than 1,000 files or 16 MB".into());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    let mut held = Vec::new();
    visit(root, Path::new(""), capped, &mut out, &mut 0, &mut held)?;
    Ok((out, Held { _folders: held }))
}

/// Which side of a comparison could not be read.
enum Fault {
    Main(String),
    Copy(String),
}

/// Whether a copy holds exactly what main's skill holds, file for file, each read through its own handle.
fn same_tree(
    src: &Path,
    items: &[Item],
    copy: &Path,
    adapted: Option<&[u8]>,
) -> Result<bool, Fault> {
    let (theirs, _held) = walk(copy, false).map_err(Fault::Copy)?;
    // A Codex copy's `SKILL.md` is compared with the text Warden gives it, not main's.
    let expected: Vec<Item> = items
        .iter()
        .map(|item| match (item, adapted) {
            (Item::File(rel, _), Some(text)) if is_skill_md(rel) => {
                Item::File(rel.clone(), text.len() as u64)
            }
            _ => item.clone(),
        })
        .collect();
    if theirs != expected {
        return Ok(false);
    }
    for item in items {
        if let Item::File(rel, _) = item {
            let a = match adapted {
                Some(text) if is_skill_md(rel) => Some(text.to_vec()),
                _ => read_entry(&src.join(rel), MAX_SKILL_BYTES)
                    .map_err(|e| Fault::Main(e.said()))?,
            };
            let b =
                read_entry(&copy.join(rel), MAX_SKILL_BYTES).map_err(|e| Fault::Copy(e.said()))?;
            if a != b {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether an entry of a skill folder is the skill's own `SKILL.md`, at its top.
fn is_skill_md(rel: &Path) -> bool {
    rel.components().count() == 1
        && rel
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(SKILL_MD))
}

// ---- A Codex account's SKILL.md ---------------------------------------------------------------------------------

/// The file that makes a folder a skill, for Claude Code and Codex alike.
pub(crate) const SKILL_MD: &str = "SKILL.md";
/// The longest name Codex takes for a skill.
const CODEX_MAX_NAME: usize = 64;

/// What a Codex account's copy of a skill holds in place of main's `SKILL.md`: `Ok(None)` when main's file already
/// suits Codex (or there is none), and the copy is byte for byte; `Ok(Some(text))` when it lacks what Codex needs,
/// added as Claude Code itself would read the skill; an error, its reason, when that cannot be done.
///
/// Codex reads a skill only with YAML frontmatter on its very first line (`---` to `---`, at least one line between,
/// no byte order mark before it) holding a `name` (at most 64 characters, the folder's name when none) and a
/// non-empty `description`. Claude Code takes the folder's name and the first paragraph of the text for those two, so
/// those are what is added: a missing frontmatter is put first, a frontmatter lacking one gets only that one, every
/// other line kept as it is, each value quoted and escaped as YAML.
fn codex_skill_md(name: &str, src: &Path) -> Result<Option<Vec<u8>>, String> {
    let bytes = match read_entry(&src.join(SKILL_MD), MAX_SKILL_BYTES) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Err("its SKILL.md is larger than 16 MB".into()),
        Err(Open::Missing | Open::Other) => return Ok(None),
        Err(e) => return Err(format!("its SKILL.md cannot be read ({})", e.said())),
    };
    let text = String::from_utf8(bytes).map_err(|_| "its SKILL.md is not text")?;
    adapt_for_codex(name, &text).map(|adapted| adapted.map(String::into_bytes))
}

/// [`codex_skill_md`] on the text itself.
pub fn adapt_for_codex(name: &str, text: &str) -> Result<Option<String>, String> {
    let bom = text.starts_with('\u{feff}');
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    // The frontmatter as Codex finds it: the first line `---`, up to the next `---`.
    let close = lines
        .first()
        .filter(|l| l.trim() == "---")
        .and_then(|_| lines[1..].iter().position(|l| l.trim() == "---"))
        .map(|i| i + 1);
    let Some(close) = close else {
        // None: one put first, the text after it as it was.
        let name = codex_name(name)?;
        let description = first_paragraph(text)?;
        return Ok(Some(format!(
            "---{eol}name: {}{eol}description: {}{eol}---{eol}{text}",
            yaml_quoted(&name),
            yaml_quoted(&description)
        )));
    };
    let front = &lines[1..close];
    let (name_at, description_at) = frontmatter_keys(front)?;
    if matches!(name_at, Key::Set(_)) && matches!(description_at, Key::Set(_)) && !bom {
        return Ok(None);
    }
    let body: String = lines[close + 1..].concat();
    let mut out: Vec<String> = vec![lines[0].to_owned()];
    let mut added = String::new();
    let name_line = match name_at {
        Key::Set(_) => None,
        _ => Some(format!("name: {}{eol}", yaml_quoted(&codex_name(name)?))),
    };
    let description_line = match description_at {
        Key::Set(_) => None,
        _ => Some(format!(
            "description: {}{eol}",
            yaml_quoted(&first_paragraph(&body)?)
        )),
    };
    for (i, line) in front.iter().enumerate() {
        // A key there but empty: its own line takes the value, so the key is never there twice.
        match (&name_at, &description_at) {
            (Key::Empty(at), _) if *at == i => out.push(name_line.clone().unwrap_or_default()),
            (_, Key::Empty(at)) if *at == i => {
                out.push(description_line.clone().unwrap_or_default())
            }
            _ => out.push((*line).to_owned()),
        }
    }
    if matches!(name_at, Key::Missing) {
        added.push_str(name_line.as_deref().unwrap_or_default());
    }
    if matches!(description_at, Key::Missing) {
        added.push_str(description_line.as_deref().unwrap_or_default());
    }
    out.push(added);
    out.extend(lines[close..].iter().map(|l| (*l).to_owned()));
    Ok(Some(out.concat()))
}

/// Where a frontmatter key stands.
#[derive(Debug)]
pub(crate) enum Key {
    Missing,
    /// There with nothing in it (`name:`, `''`, `~`), at this line.
    Empty(usize),
    /// There, its text as Codex takes it (run together on one line).
    Set(String),
}

/// The `name` and `description` of a frontmatter's lines as Codex's YAML reader takes them, checked against every field
/// Codex types (`name`, `description`, `metadata` and its `short-description`), in the forms Warden reads: a block
/// mapping of plain keys, each of those at most once; `name` and `description` (and `short-description`) a plain or
/// quoted scalar on the key's own line or a block scalar (`|`, `>`) indented below it, a `name` at most 64 characters;
/// `metadata` nothing on its line and, if anything, a mapping of plain keys below it. Anything else (a value going on over
/// more lines, a list or mapping where text goes, an anchor, alias or tag, a key there twice, a line that is not a plain
/// key, a control character) is refused, its reason returned, rather than guessed at.
fn frontmatter_keys(front: &[&str]) -> Result<(Key, Key), String> {
    let lines: Vec<&str> = front
        .iter()
        .map(|l| l.trim_end_matches(['\r', '\n']))
        .collect();
    let control = |c: char| (c.is_control() && c != '\t') || c == '\u{feff}';
    if lines.iter().any(|l| l.chars().any(control)) {
        return Err(unread("it holds a control character"));
    }
    let (mut name, mut description) = (Key::Missing, Key::Missing);
    let mut has_metadata = false;
    for (at, line) in lines.iter().enumerate() {
        // Blank lines, comments, and the indented lines that belong to the key above them.
        if line.trim().is_empty() || line.starts_with(['#', ' ', '\t']) {
            continue;
        }
        let Some((key, value)) = plain_key(line) else {
            return Err(unread("a line in it is not a plain key"));
        };
        let below: Vec<&str> = lines[at + 1..]
            .iter()
            .take_while(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
            .copied()
            .collect();
        let slot = match key {
            "name" => &mut name,
            "description" => &mut description,
            "metadata" if has_metadata => return Err(unread("metadata is there twice")),
            "metadata" => {
                has_metadata = true;
                metadata(value, &below)?;
                continue;
            }
            _ => continue,
        };
        if !matches!(slot, Key::Missing) {
            return Err(unread(&format!("{key} is there twice")));
        }
        *slot = scalar(key, value, &below, at, 0)?;
    }
    if let Key::Set(text) = &name
        && text.chars().count() > CODEX_MAX_NAME
    {
        return Err(format!(
            "its SKILL.md's name is longer than {CODEX_MAX_NAME} characters, which Codex does not take"
        ));
    }
    Ok((name, description))
}

/// Codex's `metadata`, which it reads as a mapping: nothing on its line (a comment at most; `~` is not taken) and, if
/// anything, a mapping of plain keys indented below it, its `short-description` (text to Codex) at most once and in a
/// form [`scalar`] reads. The other keys in it Codex leaves alone, and so does Warden.
fn metadata(value: &str, below: &[&str]) -> Result<(), String> {
    metadata_form(value, below)?.map_or(Ok(()), |what| Err(unread(&format!("its metadata {what}"))))
}

/// What is wrong with `metadata`'s form, if anything; an error, its reason, from its `short-description`.
fn metadata_form(value: &str, below: &[&str]) -> Result<Option<&'static str>, String> {
    let v = value.trim_start_matches([' ', '\t']);
    if !(v.is_empty() || v.starts_with('#')) {
        return Ok(Some("is not a mapping of keys on the lines below it"));
    }
    let lead = |l: &str| l.len() - l.trim_start().len();
    let content = |l: &str| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with('#')
    };
    if below.iter().any(|l| l[..lead(l)].contains('\t')) {
        return Ok(Some("is indented with a tab"));
    }
    let Some(n) = below.iter().find(|l| content(l)).map(|l| lead(l)) else {
        return Ok(None);
    };
    let mut short = false;
    for (i, line) in below.iter().enumerate() {
        if !content(line) || lead(line) > n {
            continue;
        }
        if lead(line) < n {
            return Ok(Some("is not indented as YAML needs"));
        }
        let Some((key, value)) = plain_key(&line[n..]) else {
            return Ok(Some("has a line that is not a plain key"));
        };
        if key != "short-description" {
            continue;
        }
        if short {
            return Ok(Some("has its short-description twice"));
        }
        short = true;
        let inner: Vec<&str> = below[i + 1..]
            .iter()
            .take_while(|l| l.trim().is_empty() || lead(l) > n)
            .copied()
            .collect();
        scalar("metadata's short-description", value, &inner, i, n)?;
    }
    Ok(None)
}

/// Why a frontmatter is refused.
fn unread(what: &str) -> String {
    format!("its SKILL.md's frontmatter is not in a form Warden reads: {what}")
}

/// A line `key: value` with a plain key (no quotes, no indicator first), split at its colon.
pub(crate) fn plain_key(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let colon = (0..bytes.len())
        .find(|&i| bytes[i] == b':' && matches!(bytes.get(i + 1), None | Some(b' ' | b'\t')))?;
    let key = line[..colon].trim_end_matches([' ', '\t']);
    let comment = key.contains(" #") || key.contains("\t#");
    (plain_start(key) && !comment).then_some((key, &line[colon + 1..]))
}

/// Whether a plain scalar can start with this text: not with an indicator, nor with `-`, `?` or `:` before a space.
fn plain_start(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        None => false,
        Some('-' | '?' | ':') => !matches!(chars.next(), None | Some(' ' | '\t')),
        Some(c) => !"[]{},#&*!|>'\"%@`".contains(c),
    }
}

/// What a key's value is: on the key's line (`value`, after the colon), the lines indented below it in `below`, the key
/// itself indented by `base`.
pub(crate) fn scalar(
    key: &str,
    value: &str,
    below: &[&str],
    at: usize,
    base: usize,
) -> Result<Key, String> {
    let v = value.trim_start_matches([' ', '\t']);
    // After a closing quote, only a comment.
    let ends = |(text, rest): (String, &str)| {
        let rest = rest.trim_start_matches([' ', '\t']);
        (rest.is_empty() || rest.starts_with('#')).then_some(text)
    };
    // The value's text when it is on the key's line, in a form Warden reads.
    let text = match v.chars().next() {
        None | Some('#') => Some(String::new()),
        Some('|' | '>') => return block(key, &v[1..], below, base).ok_or_else(|| form(key))?,
        Some('"') => double_quoted(&v[1..]).and_then(ends),
        Some('\'') => single_quoted(&v[1..]).and_then(ends),
        Some(_) => plain(v),
    };
    // Lines below holding more than a comment: the value goes on there, which Warden does not read.
    let more = below.iter().any(|l| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with('#')
    });
    match text.filter(|_| !more).map(|text| one_line(&text)) {
        None => Err(form(key)),
        Some(text) if text.is_empty() => Ok(Key::Empty(at)),
        Some(text) => Ok(Key::Set(text)),
    }
}

/// Why a key's value is not read.
fn form(key: &str) -> String {
    unread(&format!(
        "its {key} is not a plain or quoted value on one line, or a | or > block"
    ))
}

/// A plain value on its key's line, up to a comment (` #`): its text (none for `~` and `null`), or `None` when it is
/// not one (an indicator first, or a colon before a space, which would make it a key).
fn plain(v: &str) -> Option<String> {
    let cut = v
        .char_indices()
        .find(|&(i, c)| c == '#' && v[..i].ends_with([' ', '\t']))
        .map_or(v, |(i, _)| &v[..i]);
    let text = cut.trim_end_matches([' ', '\t']);
    if !plain_start(text) || text.contains(": ") || text.contains(":\t") || text.ends_with(':') {
        return None;
    }
    Some(if matches!(text, "~" | "null" | "Null" | "NULL") {
        String::new()
    } else {
        text.to_owned()
    })
}

/// A block scalar's header after its `|` or `>` (at most one chomping and one indentation indicator, then a comment
/// at most) and its lines, indented with spaces as YAML needs (deeper than its key's `base`): `None` when it is not one
/// Warden reads, else its text, which must not be empty.
fn block(key: &str, header: &str, below: &[&str], base: usize) -> Option<Result<Key, String>> {
    let mut rest = header;
    let (mut chomping, mut indent) = (false, None);
    for _ in 0..2 {
        match rest.chars().next() {
            Some('+' | '-') if !chomping => chomping = true,
            Some(c @ '1'..='9') if indent.is_none() => {
                indent = c.to_digit(10).map(|d| base + d as usize);
            }
            _ => break,
        }
        rest = &rest[1..];
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    if !rest.is_empty() && !rest.starts_with('#') {
        return None;
    }
    let mut width = indent;
    let (mut widest_blank, mut text) = (0, false);
    for line in below {
        let lead = &line[..line.len() - line.trim_start().len()];
        if lead.contains('\t') {
            return None;
        }
        if line.trim().is_empty() {
            widest_blank = widest_blank.max(lead.len());
            continue;
        }
        match width {
            // The first line with text sets the indentation, never less than a blank line's before it.
            None if lead.len() < widest_blank => return None,
            None => width = Some(lead.len()),
            Some(w) if lead.len() < w => return None,
            Some(_) => {}
        }
        text = true;
    }
    let lines: String = below.join(" ");
    Some(if text {
        Ok(Key::Set(one_line(&lines)))
    } else {
        Err(format!("its SKILL.md has an empty {key} block"))
    })
}

/// A value as Codex takes it: its whitespace run together, on one line.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A double-quoted scalar after its opening quote, ending on the same line: its text, escapes undone, and what follows
/// the closing quote; `None` without a closing quote or with an escape YAML does not know.
fn double_quoted(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &s[i + 1..])),
            '\\' => {
                let (_, escape) = chars.next()?;
                let mut hex = |n: usize| {
                    let digits: String = chars.by_ref().take(n).map(|(_, c)| c).collect();
                    let valid = digits.len() == n && digits.chars().all(|c| c.is_ascii_hexdigit());
                    valid
                        .then(|| {
                            u32::from_str_radix(&digits, 16)
                                .ok()
                                .and_then(char::from_u32)
                        })
                        .flatten()
                };
                out.push(match escape {
                    '0' => '\0',
                    'a' => '\u{7}',
                    'b' => '\u{8}',
                    't' | '\t' => '\t',
                    'n' => '\n',
                    'v' => '\u{b}',
                    'f' => '\u{c}',
                    'r' => '\r',
                    'e' => '\u{1b}',
                    ' ' | '"' | '/' | '\\' => escape,
                    'N' => '\u{85}',
                    '_' => '\u{a0}',
                    'L' => '\u{2028}',
                    'P' => '\u{2029}',
                    'x' => hex(2)?,
                    'u' => hex(4)?,
                    'U' => hex(8)?,
                    _ => return None,
                });
            }
            c => out.push(c),
        }
    }
    None
}

/// A single-quoted scalar after its opening quote, ending on the same line: its text (`''` a quote) and what follows
/// the closing quote; `None` without one.
fn single_quoted(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '\'' {
            out.push(c);
        } else if chars.next_if(|&(_, n)| n == '\'').is_some() {
            out.push('\'');
        } else {
            return Some((out, &s[i + 1..]));
        }
    }
    None
}

/// A skill's folder name as Codex would take it: its whitespace run together, at most 64 characters.
fn codex_name(folder: &str) -> Result<String, String> {
    let name = folder.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > CODEX_MAX_NAME {
        return Err(format!(
            "its folder name, which Codex would take as its name, is longer than {CODEX_MAX_NAME} characters"
        ));
    }
    Ok(name)
}

/// The first paragraph of a skill's text, as Claude Code takes it for a missing description: the first lines holding
/// text, up to a blank one, run together on one line as Codex reads it.
pub(crate) fn first_paragraph(body: &str) -> Result<String, String> {
    let paragraph: Vec<&str> = body
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| !l.trim().is_empty())
        .collect();
    let text = paragraph
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return Err("its SKILL.md has no description, and no text to take one from".into());
    }
    Ok(text)
}

/// A YAML double-quoted scalar: backslashes, quotes and control characters escaped.
fn yaml_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() || c == '\u{feff}' => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A name for a folder Warden builds or takes out beside the copies, new to this process and write.
fn temp_name(prefix: &str) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "{prefix}{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Writes a file that must be new: nothing already there, a planted link included, is ever opened.
fn new_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
}

/// Builds a copy of main's skill in a new folder beside the copies, its marker first, each folder it makes held while it
/// is built and each of main's files read through its own handle: nothing is ever written into a folder or file that
/// was already there, nor read through a link. The bytes staged (an added frontmatter included) are counted as they are
/// read, against one total: a skill that grew past 16 MB since it was looked at is dropped, never published. Returns the
/// new folder; on failure nothing of it is left.
fn build_copy(
    src: &Path,
    items: &[Item],
    skills: &Path,
    adapted: Option<&[u8]>,
) -> io::Result<PathBuf> {
    let tmp = skills.join(temp_name(NEW_PREFIX));
    fs::create_dir(&tmp)?;
    let built = (|| {
        let too_big = || io::Error::other("it holds more than 16 MB");
        let mut total: u64 = 0;
        let mut held = vec![open_entry(&tmp, true).map_err(Open::into_io)?];
        new_file(&tmp.join(MARKER), MARKER_TEXT.as_bytes())?;
        for item in items {
            match item {
                Item::Dir(rel) => {
                    fs::create_dir(tmp.join(rel))?;
                    held.push(open_entry(&tmp.join(rel), true).map_err(Open::into_io)?);
                }
                // A Codex account's SKILL.md, with what Codex needs added.
                Item::File(rel, _) if is_skill_md(rel) && adapted.is_some() => {
                    let text = adapted.unwrap_or_default();
                    total += text.len() as u64;
                    if total > MAX_SKILL_BYTES {
                        return Err(too_big());
                    }
                    new_file(&tmp.join(rel), text)?;
                }
                Item::File(rel, _) => {
                    let bytes = read_entry(&src.join(rel), MAX_SKILL_BYTES - total)
                        .map_err(Open::into_io)?
                        .ok_or_else(too_big)?;
                    total += bytes.len() as u64;
                    new_file(&tmp.join(rel), &bytes)?;
                }
            }
        }
        Ok(())
    })();
    match built {
        Ok(()) => Ok(tmp),
        Err(e) => {
            discard(&tmp);
            Err(e)
        }
    }
}

/// Drops a copy Warden was building. What cannot go yet stays under its leftover name, Warden's, for the next sync.
fn discard(tmp: &Path) {
    match Owned::check(tmp) {
        Ok(owned) => {
            let _ = owned.remove();
        }
        // Not marked yet: only an empty folder goes.
        Err(_) => {
            let _ = fs::remove_dir(tmp);
        }
    }
}

/// One of Warden's folders, checked as its own and held from that check until it is emptied: the folder emptied is the
/// very folder checked, and it cannot be renamed or swapped for another meanwhile.
struct Owned {
    folder: PathBuf,
    held: fs::File,
}

impl Owned {
    /// Opens the folder once and checks it through that hold: a plain folder with Warden's marker in it and no link
    /// anywhere in it. Its reason when it is not, or cannot be told.
    fn check(folder: &Path) -> Result<Owned, String> {
        let held = open_entry(folder, true).map_err(|e| e.said())?;
        // Every folder in it looked at for links, then let go (a folder held open cannot be removed).
        walk(folder, false)?;
        between("rechecked");
        match marked(&folder.join(MARKER)) {
            Ok(true) => Ok(Owned {
                folder: folder.to_owned(),
                held,
            }),
            Ok(false) => Err("it is not Warden's copy any more".into()),
            Err(why) => Err(why),
        }
    }

    /// Removes it: what is in it deleted while it is still held, each folder in it held while it is emptied and each
    /// entry opened as itself (a link stops the removal), its marker last; then the folder itself, by its path once let
    /// go, which fails on a folder that is not empty. What cannot go yet stays Warden's for the next sync, a Retry or
    /// the uninstall: a file in use keeps the marker, and an emptied folder that cannot be removed (held open elsewhere)
    /// keeps the leftover name it is removed under, which only Warden's folders have and by which only an empty folder
    /// is ever removed. The error is returned.
    fn remove(self) -> io::Result<()> {
        between("owned");
        empty_folder(&self.folder, true)?;
        let Owned { folder, held } = self;
        drop(held);
        fs::remove_dir(&folder)
    }
}

/// Takes one of Warden's folders out: renamed aside to a leftover name first, so the skill is gone at once, checked
/// again there (what was moved is put back if it is not Warden's own copy), then removed as the folder checked.
fn take_out(skills: &Path, folder: &Path) -> io::Result<()> {
    let old = skills.join(temp_name(OLD_PREFIX));
    fs::rename(folder, &old)?;
    match Owned::check(&old) {
        Ok(owned) => owned.remove(),
        Err(why) => {
            let _ = fs::rename(&old, folder);
            Err(io::Error::other(why))
        }
    }
}

/// Deletes what is in a folder held meanwhile (at the top of a copy, its marker last).
fn empty_folder(folder: &Path, top: bool) -> io::Result<()> {
    let held = open_entry(folder, true).map_err(Open::into_io)?;
    between("emptying");
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if top && entry.file_name() == MARKER {
            continue;
        }
        let path = entry.path();
        match open_entry(&path, false) {
            Ok(file) => {
                drop(file);
                fs::remove_file(&path)?;
            }
            Err(Open::Other) => {
                empty_folder(&path, false)?;
                fs::remove_dir(&path)?;
            }
            Err(Open::Missing) => {}
            Err(e) => return Err(e.into_io()),
        }
    }
    if top {
        match fs::remove_file(folder.join(MARKER)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    drop(held);
    Ok(())
}

/// What an entry of the account's skills folder is, as it is on disk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Folder,
    File,
    Link,
    Unreadable,
}

/// Whether an entry of the account's skills folder is one of Warden's copies: a plain folder with Warden's marker in
/// it. `Unknown` when that could not be looked at, which is never taken for "not Warden's".
#[derive(Clone, PartialEq, Eq)]
enum Owner {
    Warden,
    Other,
    Unknown(String),
}

/// One entry of the account's skills folder.
struct Entry {
    name: String,
    path: PathBuf,
    kind: EntryKind,
    owner: Owner,
}

impl Entry {
    fn ours(&self) -> bool {
        self.owner == Owner::Warden
    }
}

fn entries(skills: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(skills)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = entry.path();
        // The folder held while its marker is looked for, so the marker is the one in this very folder.
        let (kind, owner) = match open_entry(&path, true) {
            Ok(_held) => {
                between("listed");
                let owner = match marked(&path.join(MARKER)) {
                    Ok(true) => Owner::Warden,
                    Ok(false) => Owner::Other,
                    Err(why) => Owner::Unknown(why),
                };
                (EntryKind::Folder, owner)
            }
            // Warden never writes through a link, so none is its copy.
            Err(Open::Link) => (EntryKind::Link, Owner::Other),
            Err(Open::Other) => (EntryKind::File, Owner::Other),
            Err(Open::Missing) => continue,
            Err(Open::Io(e)) => (EntryKind::Unreadable, Owner::Unknown(said(&e))),
        };
        out.push(Entry {
            name,
            path,
            kind,
            owner,
        });
    }
    Ok(out)
}

/// What main's `skills` holds, as far as it could be read.
pub(crate) struct MainSkills {
    /// The plain skill folders to copy, by name.
    pub(crate) copy: Vec<(String, PathBuf)>,
    /// Skills there that cannot be copied now (a link, or unreadable): their copies stay as they are.
    kept: Vec<String>,
    /// Whether main's `skills` was read whole (or is known not to be there): only then does a copy whose skill is not
    /// listed go.
    whole: bool,
    /// Why some of it could not be read.
    problems: Vec<String>,
    /// Main's `skills` folder, held while the skills are copied.
    _held: Option<fs::File>,
}

impl MainSkills {
    /// Nothing to copy, known: every copy goes.
    fn none() -> MainSkills {
        MainSkills {
            copy: Vec::new(),
            kept: Vec::new(),
            whole: true,
            problems: Vec::new(),
            _held: None,
        }
    }

    fn not_read(why: String) -> MainSkills {
        MainSkills {
            whole: false,
            problems: vec![why],
            ..MainSkills::none()
        }
    }
}

/// The skills to copy from main: each plain folder in its `skills`, by name, less the app's and hidden ones. A link,
/// or anything that cannot be read, is reported and keeps what the account has.
pub(crate) fn main_skills(main: &Path) -> MainSkills {
    let dir = main.join(SKILLS);
    let held = match open_entry(&dir, true) {
        Ok(held) => held,
        Err(Open::Missing | Open::Other) => return MainSkills::none(),
        Err(Open::Link) => {
            return MainSkills::not_read(
                "Main's skills folder is a link; Warden copies nothing through one.".into(),
            );
        }
        Err(Open::Io(e)) => {
            return MainSkills::not_read(format!(
                "Warden could not read main's skills folder ({}).",
                said(&e)
            ));
        }
    };
    let listed = match fs::read_dir(&dir).and_then(|r| r.collect::<io::Result<Vec<_>>>()) {
        Ok(l) => l,
        Err(e) => {
            return MainSkills::not_read(format!(
                "Warden could not read main's skills folder ({}).",
                said(&e)
            ));
        }
    };
    let mut found = MainSkills {
        _held: Some(held),
        ..MainSkills::none()
    };
    for entry in listed {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') || APP_MANAGED.iter().any(|a| name.eq_ignore_ascii_case(a)) {
            continue;
        }
        match open_entry(&entry.path(), true) {
            Ok(_) => found.copy.push((name, entry.path())),
            Err(Open::Link) => {
                found.problems.push(format!(
                    "Main's skill {name} is a link; Warden copies nothing through one."
                ));
                found.kept.push(name);
            }
            Err(Open::Missing | Open::Other) => {}
            Err(Open::Io(e)) => {
                found.problems.push(format!(
                    "Warden could not read main's skill {name} ({}).",
                    said(&e)
                ));
                found.kept.push(name);
            }
        }
    }
    found.copy.sort();
    found
}

/// Brings the account's skill copies in step with what main has (`MainSkills::none()`: takes every copy out). The
/// caller holds the account folder.
fn sync_skills(
    account: &Path,
    provider: Provider,
    mut wanted: MainSkills,
    changed: &mut Vec<String>,
) -> Result<(), String> {
    let mut problems = std::mem::take(&mut wanted.problems);
    let skills = account.join(SKILLS);
    if let Err(why) = sync_skills_in(&skills, provider, &wanted, changed, &mut problems) {
        problems.push(why);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join(" "))
    }
}

fn sync_skills_in(
    skills: &Path,
    provider: Provider,
    wanted: &MainSkills,
    changed: &mut Vec<String>,
    problems: &mut Vec<String>,
) -> Result<(), String> {
    let cannot = |e: io::Error| {
        format!(
            "Warden could not read the account's skills folder ({}).",
            said(&e)
        )
    };
    // Held while the copies are changed: it cannot be swapped for a link meanwhile.
    let held = match open_entry(skills, true) {
        Ok(held) => held,
        Err(Open::Missing) if wanted.copy.is_empty() => return Ok(()),
        Err(Open::Missing) => make_skills_folder(skills).map_err(|e| {
            format!(
                "Warden could not create the account's skills folder ({}).",
                said(&e)
            )
        })?,
        // Warden never wrote through one, so nothing of its is there to take out.
        Err(Open::Link | Open::Other) if wanted.copy.is_empty() => return Ok(()),
        Err(Open::Link) => {
            return Err(
                "The account's skills folder is a link or junction; Warden writes nothing through one."
                    .into(),
            );
        }
        Err(Open::Other) => return Err("The account's skills is a file, not a folder.".into()),
        Err(Open::Io(e)) => return Err(cannot(e)),
    };
    let found = entries(skills).map_err(cannot)?;
    // What an interrupted sync left: Warden's folders being built or taken out, when they are still its own.
    for e in &found {
        let temporary = e.name.starts_with(NEW_PREFIX) || e.name.starts_with(OLD_PREFIX);
        if !temporary {
            continue;
        }
        let unfinished = |err: &io::Error| {
            format!(
                "Warden could not finish removing its unfinished copy {} ({}); it tries again next time.",
                e.name,
                said(err)
            )
        };
        match &e.owner {
            Owner::Unknown(why) => problems.push(format!(
                "Warden could not check whether {} is its unfinished copy ({why}); it tries again next time.",
                e.name
            )),
            // What cannot go yet stays Warden's, for the next sync, a Retry or the uninstall.
            Owner::Warden => match Owned::check(&e.path) {
                Ok(owned) => {
                    if let Err(err) = owned.remove() {
                        problems.push(unfinished(&err));
                    }
                }
                Err(why) => problems.push(format!(
                    "Warden's unfinished copy {} cannot be removed: {why}; Warden left it alone.",
                    e.name
                )),
            },
            // One emptied whose own removal failed: removed only while empty, so nothing in it can be lost.
            Owner::Other if e.kind == EntryKind::Folder => match fs::remove_dir(&e.path) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => {}
                Err(err) => problems.push(unfinished(&err)),
            },
            Owner::Other => {}
        }
    }
    let mut kept: Vec<&str> = wanted.kept.iter().map(String::as_str).collect();
    for (name, src) in &wanted.copy {
        let (items, _src_held) = match walk(src, true) {
            Ok(walked) => walked,
            Err(why) => {
                problems.push(format!("Main's skill {name} cannot be copied: {why}."));
                kept.push(name);
                continue;
            }
        };
        between("walked");
        // A Codex account's SKILL.md gets what Codex needs to read it, when main's lacks it; a Claude account's is
        // always main's own.
        let adapted = match provider {
            Provider::Claude => None,
            Provider::Codex => {
                match codex_skill_md(name, src).and_then(|a| within_limit(&items, a)) {
                    Ok(adapted) => adapted,
                    Err(why) => {
                        problems.push(format!(
                            "Main's skill {name} cannot be given to a Codex account: {why}."
                        ));
                        kept.push(name);
                        continue;
                    }
                }
            }
        };
        let adapted = adapted.as_deref();
        match found.iter().find(|e| e.name.eq_ignore_ascii_case(name)) {
            None => match build_copy(src, &items, skills, adapted).and_then(|tmp| {
                fs::rename(&tmp, skills.join(name)).inspect_err(|_| discard(&tmp))
            }) {
                Ok(()) => changed.push(format!("skill {name} copied")),
                Err(e) => problems.push(format!(
                    "Warden could not copy the skill {name} ({}).",
                    said(&e)
                )),
            },
            Some(e) if e.kind == EntryKind::Link => problems.push(format!(
                "The account's skill folder {} is a link; Warden left it alone.",
                e.name
            )),
            Some(Entry {
                owner: Owner::Unknown(why),
                name: own,
                ..
            }) => problems.push(format!(
                "Warden could not check whether the account's skill folder {own} is its copy ({why}); Warden left it alone."
            )),
            Some(e) if !e.ours() => problems.push(format!(
                "The account has its own skill named {}; Warden left it alone.",
                e.name
            )),
            Some(e) => match same_tree(src, &items, &e.path, adapted) {
                Ok(true) => {}
                Ok(false) => {
                    between("checked");
                    match swap(src, &items, skills, &e.path, adapted) {
                        Ok(left) => {
                            changed.push(format!("skill {name} updated"));
                            if let Some(err) = left {
                                problems.push(format!(
                                    "Warden could not finish removing its old copy of the skill {name} ({}); it tries again next time.",
                                    said(&err)
                                ));
                            }
                        }
                        Err(err) => problems.push(format!(
                            "Warden could not update its copy of the skill {name} ({}).",
                            said(&err)
                        )),
                    }
                }
                Err(Fault::Main(why)) => {
                    problems.push(format!("Main's skill {name} cannot be copied: {why}."));
                    kept.push(name);
                }
                Err(Fault::Copy(why)) => problems.push(format!(
                    "Warden's copy of the skill {} cannot be checked: {why}; Warden left it alone.",
                    e.name
                )),
            },
        }
    }
    // A copy goes only once its skill is known to be gone from main, and only when it is still all Warden's own.
    if wanted.whole {
        for e in &found {
            let temporary = e.name.starts_with(NEW_PREFIX) || e.name.starts_with(OLD_PREFIX);
            let listed = wanted
                .copy
                .iter()
                .map(|(n, _)| n.as_str())
                .chain(kept.iter().copied())
                .any(|n| n.eq_ignore_ascii_case(&e.name));
            if temporary || listed {
                continue;
            }
            // Whether it is Warden's copy cannot be told now: it may stay behind, so the cleanup is not done.
            if let Owner::Unknown(why) = &e.owner {
                problems.push(format!(
                    "Warden could not check whether the account's skill folder {} is its copy ({why}), so it may still be there; it tries again next time.",
                    e.name
                ));
                continue;
            }
            if !e.ours() {
                continue;
            }
            if let Err(why) = walk(&e.path, false) {
                problems.push(format!(
                    "Warden's copy of the skill {} cannot be removed: {why}; Warden left it alone.",
                    e.name
                ));
                continue;
            }
            between("checked");
            match take_out(skills, &e.path) {
                Ok(()) => changed.push(format!("skill {} removed", e.name)),
                Err(err) => problems.push(format!(
                    "Warden could not remove its copy of the skill {} ({}).",
                    e.name,
                    said(&err)
                )),
            }
        }
    }
    // A skills folder Warden made goes once its marker is the only thing left in it; any other stays. Let go first, then
    // looked at again as it is now.
    drop(held);
    if let Ok(held) = open_entry(skills, true) {
        let names = fs::read_dir(skills)
            .map(|r| r.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
            .unwrap_or_default();
        if names == [FOLDER_MARKER] && marked(&skills.join(FOLDER_MARKER)) == Ok(true) {
            let removed = fs::remove_file(skills.join(FOLDER_MARKER));
            drop(held);
            // One that cannot go yet gets its marker back, so it is still the folder Warden made next time.
            let gone = removed.and_then(|()| {
                fs::remove_dir(skills).inspect_err(|_| {
                    let _ = new_file(&skills.join(FOLDER_MARKER), FOLDER_MARKER_TEXT.as_bytes());
                })
            });
            if let Err(e) = gone {
                problems.push(format!(
                    "Warden could not remove the skills folder it made ({}); it tries again next time.",
                    said(&e)
                ));
            }
        }
    }
    Ok(())
}

/// The copy as Codex gets it, with the frontmatter added, held to the same limit as main's skill.
fn within_limit(items: &[Item], adapted: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, String> {
    let Some(text) = &adapted else {
        return Ok(adapted);
    };
    let size: u64 = items
        .iter()
        .map(|item| match item {
            Item::File(rel, _) if is_skill_md(rel) => text.len() as u64,
            Item::File(_, size) => *size,
            Item::Dir(_) => 0,
        })
        .sum();
    if size > MAX_SKILL_BYTES {
        return Err("with the frontmatter Codex needs it would hold more than 16 MB".into());
    }
    Ok(adapted)
}

/// Makes the account's skills folder for the copies, held, and marked so: only a folder Warden made ever goes.
fn make_skills_folder(skills: &Path) -> io::Result<fs::File> {
    fs::create_dir(skills)?;
    let held = open_entry(skills, true).map_err(Open::into_io)?;
    if let Err(e) = new_file(&skills.join(FOLDER_MARKER), FOLDER_MARKER_TEXT.as_bytes()) {
        drop(held);
        let _ = fs::remove_dir(skills);
        return Err(e);
    }
    Ok(held)
}

/// Replaces one of Warden's copies with a new one: the new one built beside it, the old one renamed aside and checked
/// again (put back, and the new one dropped, if it is not Warden's own copy any more), the new one renamed into its
/// place, then the old one removed.
fn swap(
    src: &Path,
    items: &[Item],
    skills: &Path,
    copy: &Path,
    adapted: Option<&[u8]>,
) -> io::Result<Option<io::Error>> {
    let tmp = build_copy(src, items, skills, adapted)?;
    let old = skills.join(temp_name(OLD_PREFIX));
    if let Err(e) = fs::rename(copy, &old) {
        discard(&tmp);
        return Err(e);
    }
    // Held from this check until it is emptied.
    let owned = match Owned::check(&old) {
        Ok(owned) => owned,
        Err(why) => {
            let _ = fs::rename(&old, copy);
            discard(&tmp);
            return Err(io::Error::other(why));
        }
    };
    if let Err(e) = fs::rename(&tmp, copy) {
        drop(owned);
        let _ = fs::rename(&old, copy);
        discard(&tmp);
        return Err(e);
    }
    // The new copy is in place; an old one that cannot go yet stays Warden's, for the next sync to finish.
    Ok(owned.remove().err())
}

#[cfg(test)]
mod tests;
