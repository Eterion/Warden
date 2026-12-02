use super::*;
use crate::store::{self, ServerLock};
use crate::testdir::Dir;
use std::collections::BTreeMap;

/// The lock is let go before the folder holding it is removed (fields drop in order).
struct Fx {
    lock: ServerLock,
    env: Env,
    home: PathBuf,
    main: PathBuf,
    _dir: Dir,
}

fn fx(tag: &str) -> Fx {
    let dir = Dir::new(tag);
    let home = dir.path().join("home");
    let main = home.join(".claude");
    fs::create_dir_all(&main).expect("main");
    let lock = store::hold_server_lock(&dir.path().join("data")).expect("lock");
    let env = Env {
        home: Some(home.clone()),
        local_app_data: Some(home.join("AppData/Local")),
        ..Env::default()
    };
    Fx {
        lock,
        env,
        home,
        main,
        _dir: dir,
    }
}

impl Fx {
    /// A Warden account folder in `~/.warden`.
    fn account(&self, name: &str) -> PathBuf {
        let folder = self.home.join(".warden").join(name);
        fs::create_dir_all(&folder).expect("account");
        folder
    }

    fn turn(&self) -> Turn {
        server_turn(&self.lock).expect("turn").expect("not stopped")
    }

    fn sync(&self, provider: Provider, account: &Path) -> Report {
        sync(
            &self.lock,
            &self.turn(),
            &self.env,
            provider,
            account,
            Some(&self.home),
        )
    }

    fn remove(&self, provider: Provider, account: &Path) -> Report {
        remove(&self.turn(), &self.env, provider, account)
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, text).expect("write");
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("read")
}

/// Every file and folder below `root` (folders as `None`), as they are on disk; links are not followed.
fn tree(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(root: &Path, rel: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        let Ok(entries) = fs::read_dir(root.join(rel)) else {
            return;
        };
        for e in entries.flatten() {
            let rel = rel.join(e.file_name());
            let path = root.join(&rel);
            let meta = fs::symlink_metadata(&path).expect("meta");
            if is_link(&meta) {
                out.insert(rel, Some(b"link".to_vec()));
            } else if meta.is_dir() {
                out.insert(rel.clone(), None);
                visit(root, &rel, out);
            } else {
                out.insert(rel, fs::read(&path).ok());
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, Path::new(""), &mut out);
    out
}

fn block(import: &str) -> String {
    format!("{CLAUDE_START}\n{import}\n{END}\n")
}

#[test]
fn a_claude_account_gets_the_import_in_a_new_file_that_goes_with_main_s() {
    let f = fx("instep-claude");
    write(
        &f.main.join("CLAUDE.md"),
        "# Mine\n- Never save to memory.\n",
    );
    let acct = f.account("claude-2");
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.instructions, None);
    assert_eq!(report.changed, ["CLAUDE.md block added"]);
    assert_eq!(read(&acct.join("CLAUDE.md")), block("@~/.claude/CLAUDE.md"));
    // In step: nothing written again.
    assert_eq!(f.sync(Provider::Claude, &acct), Report::default());
    // Main has none any more: the file, which held only the block, goes.
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.changed, ["CLAUDE.md removed"]);
    assert!(!acct.join("CLAUDE.md").exists());
    assert_eq!(f.sync(Provider::Claude, &acct), Report::default());
}

#[test]
fn the_import_names_main_by_its_full_path_when_tilde_is_another_home() {
    let dir = Dir::new("instep-import");
    let main = dir.path().join("a home").join(".claude").join("CLAUDE.md");
    let full = format!(
        "@{}",
        main.to_string_lossy()
            .replace('\\', "/")
            .replace(' ', "\\ ")
    );
    assert_eq!(import_line(&main, None), full);
    assert_eq!(import_line(&main, Some(dir.path())), full);
    assert!(!full.contains('\\') || full.contains("a\\ home"));
    assert_eq!(
        import_line(&main, Some(&dir.path().join("a home"))),
        "@~/.claude/CLAUDE.md"
    );
    // The home case as Windows writes it.
    assert_eq!(
        import_line(
            &dir.path().join("A HOME").join(".CLAUDE").join("claude.md"),
            Some(&dir.path().join("a home"))
        ),
        "@~/.claude/CLAUDE.md"
    );
}

#[test]
fn the_block_goes_first_and_everything_else_stays_as_it_was() {
    let f = fx("instep-keep");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let acct = f.account("claude-own");
    let own = "\u{feff}# My own\r\nKeep this.\r\n";
    write(&acct.join("CLAUDE.md"), own);
    assert_eq!(f.sync(Provider::Claude, &acct).instructions, None);
    let with = read(&acct.join("CLAUDE.md"));
    assert_eq!(
        with,
        format!(
            "\u{feff}{CLAUDE_START}\r\n@~/.claude/CLAUDE.md\r\n{END}\r\n# My own\r\nKeep this.\r\n"
        )
    );
    // The user moves the block below their text and adds lines, a blank one too: all kept as they are.
    let moved =
        format!("# My own\r\nKeep this.\r\n{CLAUDE_START}\r\n@old\r\n{END}\r\n\r\nAnd this.\r\n");
    write(&acct.join("CLAUDE.md"), &moved);
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.changed, ["CLAUDE.md block updated"]);
    assert_eq!(
        read(&acct.join("CLAUDE.md")),
        format!(
            "# My own\r\nKeep this.\r\n{CLAUDE_START}\r\n@~/.claude/CLAUDE.md\r\n{END}\r\n\r\nAnd this.\r\n"
        )
    );
    // Taken out where it stands: the blank line after it is the user's and stays.
    let report = f.remove(Provider::Claude, &acct);
    assert_eq!(report.changed, ["CLAUDE.md block removed"]);
    assert_eq!(
        read(&acct.join("CLAUDE.md")),
        "# My own\r\nKeep this.\r\n\r\nAnd this.\r\n"
    );
    // From the top: back to the user's own text alone.
    write(&acct.join("CLAUDE.md"), &with);
    f.remove(Provider::Claude, &acct);
    assert_eq!(read(&acct.join("CLAUDE.md")), own);
    assert_eq!(f.remove(Provider::Claude, &acct), Report::default());
}

#[test]
fn every_byte_outside_the_block_survives_a_round_trip() {
    let f = fx("instep-round-trip");
    write(&f.main.join("CLAUDE.md"), "# Rules\n- One.\n");
    let acct = f.account("codex-round-trip");
    for (provider, name) in [
        (Provider::Claude, "CLAUDE.md"),
        (Provider::Codex, "AGENTS.md"),
    ] {
        for own in [
            "x",
            "\n",
            " \n\t",
            "\n\nAfter two blank lines.\n",
            "Ends without a line end",
            "\r\n\r\nCRLF\r\n\r\n",
            "\u{feff}\nWith a byte order mark.\n\n",
            "Mixed\r\nline\nends\r\n",
            "<!-- an HTML comment of the user's -->\n<!-- /Warden is not the end line -->\n",
        ] {
            write(&acct.join(name), own);
            let report = f.sync(provider, &acct);
            assert_eq!(report.instructions, None, "{own:?}");
            let with = fs::read(acct.join(name)).expect("with");
            assert!(with.len() > own.len(), "{own:?}");
            let report = f.remove(provider, &acct);
            assert_eq!(report.instructions, None, "{own:?}");
            assert_eq!(
                fs::read(acct.join(name)).expect("back"),
                own.as_bytes(),
                "{own:?}"
            );
        }
        fs::remove_file(acct.join(name)).expect("remove");
    }
}

#[test]
fn anything_ambiguous_about_the_block_is_refused_and_left_as_it_is() {
    let f = fx("instep-ambiguous");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let acct = f.account("claude-ambiguous");
    let whole = format!("{CLAUDE_START}\n@~/.claude/CLAUDE.md\n{END}\n");
    for (text, why) in [
        // A start without its end, with the user's text after it.
        (
            format!("{CLAUDE_START}\n@~/.claude/CLAUDE.md\nMy own line.\n"),
            "not whole",
        ),
        // A damaged block followed by a second, whole one.
        (
            format!("{CLAUDE_START}\nMy own line.\n{whole}"),
            "not whole",
        ),
        // Two whole blocks.
        (format!("{whole}Mine.\n{whole}"), "not whole"),
        // An end line alone, or before the start.
        (format!("Mine.\n{END}\n"), "not whole"),
        (format!("{END}\nMine.\n{whole}"), "not whole"),
        // A comment that starts like Warden's but is not its start line, alone or before a whole block.
        (
            "<!-- Warden: the user's own note -->\nMine.\n".into(),
            "starts like",
        ),
        (format!("<!-- Warden: a note -->\n{whole}"), "starts like"),
        (format!(" {CLAUDE_START}\n@x\n{END}\n"), "starts like"),
    ] {
        write(&acct.join("CLAUDE.md"), &text);
        let report = f.sync(Provider::Claude, &acct);
        assert!(
            report
                .instructions
                .as_deref()
                .is_some_and(|w| w.contains(why)),
            "{text:?}: {report:?}"
        );
        assert!(
            f.remove(Provider::Claude, &acct).instructions.is_some(),
            "{text:?}"
        );
        assert_eq!(read(&acct.join("CLAUDE.md")), text);
    }
}

#[test]
fn a_codex_account_gets_a_copy_written_again_when_main_s_changes() {
    let f = fx("instep-codex");
    write(
        &f.main.join("CLAUDE.md"),
        "\u{feff}# Rules\r\n- One.\r\n\r\n",
    );
    let acct = f.account("codex-1");
    write(&acct.join("AGENTS.md"), "Codex's own.\n");
    let report = f.sync(Provider::Codex, &acct);
    assert_eq!(
        report,
        Report {
            changed: vec!["AGENTS.md block added".into()],
            ..Report::default()
        }
    );
    assert_eq!(
        read(&acct.join("AGENTS.md")),
        format!("{CODEX_START}\n# Rules\n- One.\n{END}\nCodex's own.\n")
    );
    write(&f.main.join("CLAUDE.md"), "# Rules\n- One.\n- Two.\n");
    assert_eq!(
        f.sync(Provider::Codex, &acct).changed,
        ["AGENTS.md block updated"]
    );
    assert_eq!(
        read(&acct.join("AGENTS.md")),
        format!("{CODEX_START}\n# Rules\n- One.\n- Two.\n{END}\nCodex's own.\n")
    );
    // Main's text holding Warden's own marker line cannot be copied: the copy stays as it was.
    let before = read(&acct.join("AGENTS.md"));
    write(&f.main.join("CLAUDE.md"), &format!("# Rules\n{END}\n"));
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .instructions
            .is_some_and(|w| w.contains("cannot be copied"))
    );
    assert_eq!(read(&acct.join("AGENTS.md")), before);
    // Main has none: the block goes, the account's own text stays.
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    assert_eq!(
        f.sync(Provider::Codex, &acct).changed,
        ["AGENTS.md block removed"]
    );
    assert_eq!(read(&acct.join("AGENTS.md")), "Codex's own.\n");
}

#[test]
fn a_codex_override_that_keeps_main_s_instructions_out_is_reported() {
    let f = fx("instep-override");
    write(&f.main.join("CLAUDE.md"), "# Rules\n");
    let acct = f.account("codex-override");
    write(
        &acct.join("AGENTS.override.md"),
        "Codex reads this instead.\n",
    );
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("Codex reads AGENTS.override.md")),
        "{report:?}"
    );
    // The block is there all the same, for when the override goes.
    assert!(read(&acct.join("AGENTS.md")).starts_with(CODEX_START));
    // An empty one is not read in its place.
    write(&acct.join("AGENTS.override.md"), " \r\n");
    assert_eq!(f.sync(Provider::Codex, &acct).instructions, None);
    // A Claude account has no such file.
    write(&acct.join("AGENTS.override.md"), "x\n");
    let claude = f.account("claude-override");
    write(&claude.join("AGENTS.override.md"), "x\n");
    assert_eq!(f.sync(Provider::Claude, &claude).instructions, None);
    // Without main's instructions there is nothing for it to keep out.
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    assert_eq!(f.sync(Provider::Codex, &acct).instructions, None);
}

#[test]
fn skills_are_copied_with_their_marker_kept_in_step_and_removed() {
    let f = fx("instep-skills");
    let skills = f.main.join("skills");
    // A SKILL.md Codex reads as it is: copied byte for byte.
    write(
        &skills.join("timelog/SKILL.md"),
        "---\nname: timelog\ndescription: Logs time.\n---\n",
    );
    write(&skills.join("timelog/scripts/collect.js"), "// collect\n");
    // The app's own and hidden folders are never copied.
    write(&skills.join("synced/x/SKILL.md"), "app\n");
    write(&skills.join(".hidden/SKILL.md"), "hidden\n");
    // A file beside the skills is not a skill.
    write(&skills.join("notes.txt"), "notes\n");
    let acct = f.account("codex-skills");
    let report = f.sync(Provider::Codex, &acct);
    assert_eq!(
        report,
        Report {
            changed: vec!["skill timelog copied".into()],
            ..Report::default()
        }
    );
    let copy = acct.join("skills/timelog");
    assert_eq!(
        read(&copy.join("SKILL.md")),
        "---\nname: timelog\ndescription: Logs time.\n---\n"
    );
    assert_eq!(read(&copy.join("scripts/collect.js")), "// collect\n");
    assert_eq!(read(&copy.join(MARKER)), MARKER_TEXT);
    // The skills folder Warden made says so.
    assert_eq!(
        read(&acct.join("skills").join(FOLDER_MARKER)),
        FOLDER_MARKER_TEXT
    );
    let names: Vec<_> = tree(&acct.join("skills")).into_keys().collect();
    assert_eq!(
        names,
        [
            PathBuf::from(FOLDER_MARKER),
            PathBuf::from("timelog"),
            PathBuf::from("timelog").join(MARKER),
            PathBuf::from("timelog/SKILL.md"),
            PathBuf::from("timelog/scripts"),
            PathBuf::from("timelog/scripts/collect.js"),
        ]
    );
    assert_eq!(f.sync(Provider::Codex, &acct), Report::default());
    // A change, a new file and a file gone in main's skill: the copy follows.
    write(
        &skills.join("timelog/SKILL.md"),
        "---\nname: timelog\ndescription: Logs time.\n---\nMore.\n",
    );
    write(&skills.join("timelog/config.json"), "{}\n");
    fs::remove_file(skills.join("timelog/scripts/collect.js")).expect("remove");
    assert_eq!(
        f.sync(Provider::Codex, &acct).changed,
        ["skill timelog updated"]
    );
    assert_eq!(
        read(&copy.join("SKILL.md")),
        "---\nname: timelog\ndescription: Logs time.\n---\nMore.\n"
    );
    assert_eq!(read(&copy.join("config.json")), "{}\n");
    assert!(!copy.join("scripts/collect.js").exists());
    assert!(copy.join(MARKER).is_file());
    // Gone from main: its copy goes, and the skills folder Warden made with it.
    fs::remove_dir_all(skills.join("timelog")).expect("remove");
    assert_eq!(
        f.sync(Provider::Codex, &acct).changed,
        ["skill timelog removed"]
    );
    assert!(!acct.join("skills").exists());
}

#[test]
fn a_skills_folder_the_account_had_stays_even_when_empty() {
    let f = fx("instep-own-folder");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-empty-skills");
    fs::create_dir_all(acct.join("skills")).expect("its own, empty");
    assert_eq!(
        f.sync(Provider::Claude, &acct).changed,
        ["skill timelog copied"]
    );
    assert!(!acct.join("skills").join(FOLDER_MARKER).exists());
    // The copy goes when its skill goes from main, and when the account is switched off; the folder stays.
    fs::remove_dir_all(f.main.join("skills/timelog")).expect("remove");
    assert_eq!(
        f.sync(Provider::Claude, &acct).changed,
        ["skill timelog removed"]
    );
    assert!(acct.join("skills").is_dir());
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    f.sync(Provider::Claude, &acct);
    assert_eq!(
        f.remove(Provider::Claude, &acct).changed,
        ["skill timelog removed"]
    );
    assert!(acct.join("skills").is_dir());
    assert!(tree(&acct.join("skills")).is_empty());
    // A folder Warden made, holding something of the account's own by now, stays too.
    let other = f.account("claude-made-skills");
    f.sync(Provider::Claude, &other);
    write(&other.join("skills/mine/SKILL.md"), "mine\n");
    f.remove(Provider::Claude, &other);
    assert!(other.join("skills/mine/SKILL.md").is_file());
}

#[test]
fn the_account_s_own_skills_and_folders_are_left_alone() {
    let f = fx("instep-own");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    write(&f.main.join("skills/review/SKILL.md"), "main's review\n");
    let acct = f.account("claude-own-skills");
    // Its own skill of the same name (another case too), the app's synced folder and Codex's hidden system skills.
    write(&acct.join("skills/TimeLog/SKILL.md"), "its own\n");
    write(&acct.join("skills/synced/x/SKILL.md"), "app\n");
    write(&acct.join("skills/.system/y/SKILL.md"), "system\n");
    write(&acct.join("skills/mine/SKILL.md"), "mine\n");
    let own = tree(&acct.join("skills"));
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.changed, ["skill review copied"]);
    assert_eq!(
        report.skills.as_deref(),
        Some("The account has its own skill named TimeLog; Warden left it alone.")
    );
    let mut after = tree(&acct.join("skills"));
    after.retain(|p, _| !p.starts_with("review"));
    assert_eq!(after, own);
    // Taken out: only Warden's copy goes; the account's own and the folder stay.
    let report = f.remove(Provider::Claude, &acct);
    assert_eq!(
        report,
        Report {
            changed: vec!["skill review removed".into()],
            ..Report::default()
        }
    );
    assert_eq!(tree(&acct.join("skills")), own);
}

#[test]
fn what_an_interrupted_sync_left_is_cleaned_up() {
    let f = fx("instep-leftovers");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-left");
    // Warden's half-built and half-removed copies; a hidden folder of the account's own stays.
    write(
        &acct.join(format!("skills/{NEW_PREFIX}1-2/{MARKER}")),
        MARKER_TEXT,
    );
    write(
        &acct.join(format!("skills/{OLD_PREFIX}1-3/{MARKER}")),
        MARKER_TEXT,
    );
    write(
        &acct.join(format!("skills/{NEW_PREFIX}own/SKILL.md")),
        "own\n",
    );
    f.sync(Provider::Claude, &acct);
    let mut names: Vec<_> = fs::read_dir(acct.join("skills"))
        .expect("list")
        .map(|e| e.expect("entry").file_name().into_string().expect("name"))
        .collect();
    names.sort();
    assert_eq!(names, [format!("{NEW_PREFIX}own"), "timelog".into()]);
}

#[test]
fn main_and_the_codex_app_are_never_written() {
    let f = fx("instep-protected");
    write(&f.main.join("CLAUDE.md"), "main\n");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let codex = f.home.join(".codex");
    write(&codex.join("AGENTS.md"), "app\n");
    fs::create_dir_all(codex.join("inner")).expect("inner");
    fs::create_dir_all(f.main.join("inner")).expect("inner");
    let before = (tree(&f.main), tree(&codex));
    for (provider, folder) in [
        (Provider::Claude, f.main.clone()),
        (Provider::Codex, f.main.join("inner")),
        (Provider::Codex, codex.clone()),
        (Provider::Claude, codex.join("inner")),
        (Provider::Codex, f.home.join(r".warden\..\.codex")),
        (Provider::Claude, f.home.join(".CLAUDE")),
    ] {
        let report = f.sync(provider, &folder);
        assert!(report.instructions.is_some(), "{folder:?}");
        assert!(report.changed.is_empty(), "{folder:?}");
        assert_eq!(f.remove(provider, &folder), Report::default());
    }
    assert_eq!((tree(&f.main), tree(&codex)), before);
}

#[cfg(windows)]
#[test]
fn nothing_is_written_or_read_through_a_link() {
    let f = fx("instep-links");
    write(&f.main.join("CLAUDE.md"), "main\n");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("note.md"), "elsewhere\n");
    fs::create_dir_all(elsewhere.join("claude-behind")).expect("behind");
    let untouched = tree(&elsewhere);
    // The account folder itself a junction.
    let linked = f.home.join(".warden").join("claude-linked");
    fs::create_dir_all(f.home.join(".warden")).expect("parent");
    junction::create(&elsewhere, &linked).expect("junction");
    let report = f.sync(Provider::Claude, &linked);
    assert!(
        report
            .instructions
            .is_some_and(|w| w.contains("account folder is a link"))
    );
    assert_eq!(f.remove(Provider::Claude, &linked), Report::default());
    // A junction on the way to it: a plain folder behind a linked parent.
    junction::create(&elsewhere, f.home.join("linked-parent")).expect("junction");
    let behind = f.home.join("linked-parent").join("claude-behind");
    let report = f.sync(Provider::Claude, &behind);
    assert!(
        report
            .instructions
            .is_some_and(|w| w.contains("reached through a link"))
    );
    assert_eq!(f.remove(Provider::Claude, &behind), Report::default());
    // Its skills folder a junction: the instructions are written, the skills refused.
    let acct = f.account("claude-skills-linked");
    junction::create(&elsewhere, acct.join("skills")).expect("junction");
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.instructions, None);
    assert!(
        report
            .skills
            .is_some_and(|w| w.contains("skills folder is a link"))
    );
    assert_eq!(f.remove(Provider::Claude, &acct).skills, None);
    // One skill folder in it a junction.
    let acct = f.account("claude-skill-linked");
    fs::create_dir_all(acct.join("skills")).expect("skills");
    junction::create(&elsewhere, acct.join("skills/timelog")).expect("junction");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .skills
            .is_some_and(|w| w.contains("timelog is a link"))
    );
    // Main's skill a junction, or with one inside: not copied.
    let acct = f.account("claude-main-linked");
    junction::create(&elsewhere, f.main.join("skills/review")).expect("junction");
    fs::create_dir_all(f.main.join("skills/deep")).expect("deep");
    write(&f.main.join("skills/deep/SKILL.md"), "deep\n");
    junction::create(&elsewhere, f.main.join("skills/deep/inside")).expect("junction");
    let report = f.sync(Provider::Claude, &acct);
    let why = report.skills.expect("refused");
    assert!(why.contains("Main's skill review is a link"), "{why}");
    assert!(
        why.contains("Main's skill deep cannot be copied: it holds a link"),
        "{why}"
    );
    assert_eq!(
        report.changed,
        ["CLAUDE.md block added", "skill timelog copied"]
    );
    assert!(!acct.join("skills/review").exists() && !acct.join("skills/deep").exists());
    // Main's CLAUDE.md a link (a junction in its place here; a file link needs Developer Mode): refused for both
    // providers and reported. A Claude account's import would lead Claude Code through it, so its block goes; a Codex
    // account's copy holds nothing of it live and stays as it was.
    let claude = f.account("claude-main-file-linked");
    let codex = f.account("codex-main-file-linked");
    write(&claude.join("CLAUDE.md"), "# Claude's own\n");
    f.sync(Provider::Claude, &claude);
    f.sync(Provider::Codex, &codex);
    let codex_before = tree(&codex);
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    junction::create(&elsewhere, f.main.join("CLAUDE.md")).expect("junction");
    for (provider, folder) in [(Provider::Claude, &claude), (Provider::Codex, &codex)] {
        let report = f.sync(provider, folder);
        assert!(
            report
                .instructions
                .as_deref()
                .is_some_and(|w| w.contains("Main's CLAUDE.md is a link")),
            "{provider:?}: {report:?}"
        );
    }
    assert_eq!(read(&claude.join("CLAUDE.md")), "# Claude's own\n");
    assert_eq!(tree(&codex), codex_before);
    // Nor is an account's own instructions file written through a link: the link stays.
    let acct = f.account("claude-file-linked");
    junction::create(&elsewhere, acct.join("CLAUDE.md")).expect("junction");
    junction::delete(f.main.join("CLAUDE.md")).expect("unjunction");
    fs::remove_dir(f.main.join("CLAUDE.md")).expect("remove junction");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .instructions
            .is_some_and(|w| w.contains("CLAUDE.md is a link"))
    );
    assert!(
        is_link(&fs::symlink_metadata(acct.join("CLAUDE.md")).expect("meta")),
        "the link stays"
    );
    assert_eq!(tree(&elsewhere), untouched);
}

/// What was checked cannot be swapped for a link before it is used: the account's folder, the folders on the way to it
/// and main's are held while the sync works in them, so renaming them fails; a source skill folder is held while it is
/// copied, and a source file replaced by a link meanwhile is refused when it is read; a copy replaced by a link after
/// it was checked is put back, not removed or written through.
#[cfg(windows)]
#[test]
fn nothing_checked_can_be_swapped_for_a_link_before_it_is_used() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let f = fx("instep-swap");
    write(&f.main.join("CLAUDE.md"), "main\n");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("SKILL.md"), "elsewhere\n");
    let untouched = tree(&elsewhere);
    let acct = f.account("claude-swap");
    let tried = Rc::new(RefCell::new(Vec::<(String, bool)>::new()));
    // Held: the account folder, `.warden` above it and main's folder cannot be renamed aside (to put a junction there).
    {
        let tried = Rc::clone(&tried);
        let (acct, main, home) = (acct.clone(), f.main.clone(), f.home.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "held" {
                    return;
                }
                for (what, from) in [
                    ("the account folder", acct.clone()),
                    (".warden", home.join(".warden")),
                    ("main's folder", main.clone()),
                ] {
                    let moved = fs::rename(&from, home.join("aside")).is_ok();
                    tried.borrow_mut().push((what.into(), moved));
                }
            }));
        });
    }
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(
        *tried.borrow(),
        [
            ("the account folder".into(), false),
            (".warden".into(), false),
            ("main's folder".into(), false),
        ]
    );
    assert_eq!(report.instructions, None);
    assert!(read(&acct.join("CLAUDE.md")).starts_with(CLAUDE_START));
    // Walked: main's skill folder is held while it is copied; its file swapped for a junction is refused when read.
    tried.borrow_mut().clear();
    fs::remove_dir_all(acct.join("skills/timelog")).expect("remove the copy");
    {
        let tried = Rc::clone(&tried);
        let (src, home, elsewhere) = (
            f.main.join("skills/timelog"),
            f.home.clone(),
            elsewhere.clone(),
        );
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "walked" {
                    return;
                }
                let moved = fs::rename(&src, home.join("aside")).is_ok();
                tried
                    .borrow_mut()
                    .push(("main's skill folder".into(), moved));
                fs::remove_file(src.join("SKILL.md")).expect("the file is not held");
                junction::create(&elsewhere, src.join("SKILL.md")).expect("junction");
            }));
        });
    }
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(*tried.borrow(), [("main's skill folder".into(), false)]);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w.contains("could not copy the skill timelog (it holds a link)")),
        "{report:?}"
    );
    assert!(!acct.join("skills/timelog").exists());
    // Checked: a copy swapped for a junction after it was checked is put back where it was, not removed.
    BETWEEN.with(|b| *b.borrow_mut() = None);
    junction::delete(f.main.join("skills/timelog/SKILL.md")).expect("unjunction");
    fs::remove_dir(f.main.join("skills/timelog/SKILL.md")).expect("remove junction");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    f.sync(Provider::Claude, &acct);
    assert!(acct.join("skills/timelog").join(MARKER).is_file());
    write(&f.main.join("skills/timelog/SKILL.md"), "main's, changed\n");
    {
        let (copy, home, elsewhere) = (
            acct.join("skills/timelog"),
            f.home.clone(),
            elsewhere.clone(),
        );
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "checked" {
                    return;
                }
                fs::rename(&copy, home.join("copy-aside"))
                    .expect("a copy is not held once checked");
                junction::create(&elsewhere, &copy).expect("junction");
            }));
        });
    }
    let report = f.sync(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w.contains("could not update its copy of the skill timelog")),
        "{report:?}"
    );
    assert!(is_link(
        &fs::symlink_metadata(acct.join("skills/timelog")).expect("meta")
    ));
    assert_eq!(tree(&elsewhere), untouched);
}

/// A link inside one of Warden's own copies: the copy is left as it is, link and all, and reported, when main's skill
/// changed and when the copy would be removed.
#[cfg(windows)]
#[test]
fn a_copy_holding_a_link_is_left_alone_and_reported() {
    let f = fx("instep-copy-link");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("note.md"), "elsewhere\n");
    let untouched = tree(&elsewhere);
    let acct = f.account("codex-copy-link");
    f.sync(Provider::Codex, &acct);
    junction::create(&elsewhere, acct.join("skills/timelog/inside")).expect("junction");
    let copy = tree(&acct.join("skills"));
    write(&f.main.join("skills/timelog/SKILL.md"), "main's, changed\n");
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w
                .contains("Warden's copy of the skill timelog cannot be checked: it holds a link")),
        "{report:?}"
    );
    assert_eq!(tree(&acct.join("skills")), copy);
    // Gone from main, or the account switched off: the copy stays, link and all.
    fs::remove_dir_all(f.main.join("skills/timelog")).expect("remove");
    for report in [
        f.sync(Provider::Codex, &acct),
        f.remove(Provider::Codex, &acct),
    ] {
        assert!(
            report.skills.as_deref().is_some_and(|w| w
                .contains("Warden's copy of the skill timelog cannot be removed: it holds a link")),
            "{report:?}"
        );
        assert_eq!(tree(&acct.join("skills")), copy);
    }
    assert_eq!(tree(&elsewhere), untouched);
}

/// Warden never writes an instructions file larger than it reads back: the largest it writes can still be cleaned
/// up, and one byte more is refused, the file left as it was.
#[test]
fn an_instructions_file_is_never_written_past_what_warden_reads_back() {
    let f = fx("instep-size");
    let acct = f.account("codex-size");
    let room = MAX_TEXT as usize - (CODEX_START.len() + END.len() + 3);
    // Main's text one line: the copy is exactly the most Warden reads.
    write(&f.main.join("CLAUDE.md"), &"x".repeat(room));
    let report = f.sync(Provider::Codex, &acct);
    assert_eq!(report.instructions, None);
    assert_eq!(
        fs::metadata(acct.join("AGENTS.md")).expect("meta").len(),
        MAX_TEXT
    );
    assert_eq!(
        f.remove(Provider::Codex, &acct).changed,
        ["AGENTS.md removed"]
    );
    // One byte more: refused, and nothing is left behind to take out.
    write(&f.main.join("CLAUDE.md"), &"x".repeat(room + 1));
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("would be larger than 4 MB")),
        "{report:?}"
    );
    assert!(!acct.join("AGENTS.md").exists());
    // The account's own text with the block past it: left as it was.
    write(&f.main.join("CLAUDE.md"), "main\n");
    let own = "y".repeat(MAX_TEXT as usize - 10);
    write(&acct.join("AGENTS.md"), &own);
    assert!(f.sync(Provider::Codex, &acct).instructions.is_some());
    assert_eq!(read(&acct.join("AGENTS.md")), own);
}

/// Copies go only once their skill is known to be gone from main: a skill or skills folder that is refused or
/// cannot be read keeps them, as does main's whole folder being a link.
#[cfg(windows)]
#[test]
fn copies_stay_until_main_s_skill_is_known_to_be_gone() {
    let f = fx("instep-discovery");
    write(&f.main.join("CLAUDE.md"), "main\n");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    write(&f.main.join("skills/review/SKILL.md"), "review\n");
    let acct = f.account("codex-discovery");
    f.sync(Provider::Codex, &acct);
    let synced = tree(&acct);
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("timelog/SKILL.md"), "elsewhere\n");
    // One skill replaced by a link: refused, and its copy stays.
    fs::remove_dir_all(f.main.join("skills/timelog")).expect("remove");
    junction::create(elsewhere.join("timelog"), f.main.join("skills/timelog")).expect("junction");
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .skills
            .is_some_and(|w| w.contains("Main's skill timelog is a link"))
    );
    assert_eq!(tree(&acct), synced);
    // The whole skills folder a link: every copy stays.
    let skills_elsewhere = f.home.join("skills-elsewhere");
    fs::rename(f.main.join("skills"), &skills_elsewhere).expect("move");
    junction::create(&skills_elsewhere, f.main.join("skills")).expect("junction");
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .skills
            .is_some_and(|w| w.contains("Main's skills folder is a link"))
    );
    assert_eq!(tree(&acct), synced);
    // Main's folder itself a link: nothing of main's is read, and the block and copies all stay.
    junction::delete(f.main.join("skills")).expect("unjunction");
    fs::remove_dir(f.main.join("skills")).expect("remove junction");
    let main_elsewhere = f.home.join("main-elsewhere");
    fs::rename(&f.main, &main_elsewhere).expect("move");
    junction::create(&main_elsewhere, &f.main).expect("junction");
    let report = f.sync(Provider::Codex, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("Main's folder is a link"))
    );
    assert_eq!(report.instructions, report.skills);
    assert_eq!(tree(&acct), synced);
    // Main's folder gone: known to have nothing, so the block and copies go.
    junction::delete(&f.main).expect("unjunction");
    fs::remove_dir(&f.main).expect("remove junction");
    let report = f.sync(Provider::Codex, &acct);
    assert_eq!(report.instructions, None);
    assert_eq!(report.skills, None);
    assert!(tree(&acct).is_empty(), "{:?}", tree(&acct));
}

#[test]
fn a_skill_too_large_to_copy_is_refused() {
    let f = fx("instep-large");
    for i in 0..=MAX_SKILL_FILES {
        write(&f.main.join(format!("skills/huge/f{i}.txt")), "x");
    }
    let acct = f.account("claude-large");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .skills
            .is_some_and(|w| w.contains("Main's skill huge cannot be copied: it holds more than"))
    );
    assert!(!acct.join("skills").exists());
}

#[test]
fn an_uninstall_stops_the_running_warden_s_syncs_until_it_starts_again() {
    let f = fx("instep-turns");
    let data = f.lock.data_dir().to_owned();
    assert!(server_turn(&f.lock).expect("turn").is_some());
    // While the uninstall holds the turn, and after it let go, the running Warden writes nothing.
    let turn = uninstall_turn(&data).expect("uninstall");
    assert!(server_turn(&f.lock).expect("turn").is_none());
    drop(turn);
    assert!(server_turn(&f.lock).expect("turn").is_none());
    // A sync under way holds the uninstall up until it finishes.
    clear_stop(&f.lock).expect("cleared");
    let syncing = f.turn();
    let waiting = std::thread::spawn(move || {
        let started = Instant::now();
        uninstall_turn(&data).expect("uninstall");
        started.elapsed()
    });
    std::thread::sleep(Duration::from_millis(300));
    drop(syncing);
    assert!(waiting.join().expect("joined") >= Duration::from_millis(250));
    // Warden started again: the stop no longer applies.
    clear_stop(&f.lock).expect("cleared");
    assert!(server_turn(&f.lock).expect("turn").is_some());
    // No data folder: nothing to stop, nothing made.
    let none = f.home.join("no-data-folder");
    uninstall_turn(&none).expect("nothing to stop");
    assert!(!none.exists());
}

#[test]
fn with_block_keeps_a_text_without_a_final_line_end() {
    let lines = [CLAUDE_START.to_owned(), "@x".into(), END.to_owned()];
    let with = with_block("last line", Some(&lines), "CLAUDE.md")
        .expect("ok")
        .expect("text");
    assert_eq!(with, format!("{CLAUDE_START}\n@x\n{END}\nlast line"));
    assert_eq!(
        with_block(&with, None, "CLAUDE.md").expect("ok").as_deref(),
        Some("last line")
    );
    // Only the block: nothing is left. Blank lines after it are the user's and stay.
    assert_eq!(
        with_block(&format!("{CLAUDE_START}\n@x\n{END}\n"), None, "CLAUDE.md").expect("ok"),
        None
    );
    assert_eq!(
        with_block(&format!("{CLAUDE_START}\n@x\n{END}\n\n"), None, "CLAUDE.md")
            .expect("ok")
            .as_deref(),
        Some("\n")
    );
    // No block and none wanted: the text as it is.
    assert_eq!(
        with_block(" \n", None, "CLAUDE.md").expect("ok").as_deref(),
        Some(" \n")
    );
}

/// Taking Warden's copies out of an account folder that cannot be opened is reported, never taken for done; one that
/// is missing, or a link, holds nothing of Warden's.
#[cfg(windows)]
#[test]
fn a_removal_that_cannot_open_the_account_folder_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = fx("instep-remove-io");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let acct = f.account("claude-busy");
    f.sync(Provider::Claude, &acct);
    // Another program holds the folder open, sharing nothing.
    let busy = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .share_mode(0)
        .open(&acct)
        .expect("held");
    let report = f.remove(Provider::Claude, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("could not open the account folder")),
        "{report:?}"
    );
    drop(busy);
    assert!(read(&acct.join("CLAUDE.md")).starts_with(CLAUDE_START));
    assert_eq!(
        f.remove(Provider::Claude, &f.home.join(".warden/claude-gone")),
        Report::default()
    );
}

/// A Claude account's import is taken out while main's CLAUDE.md, or main's folder, is a link (Claude Code would
/// read through it), and the problem said; once main's file is plain again, the import comes back and the problem goes.
#[cfg(windows)]
#[test]
fn a_claude_import_is_withdrawn_while_main_s_file_is_a_link_and_back_after() {
    let f = fx("instep-withdraw");
    write(&f.main.join("CLAUDE.md"), "main\n");
    write(
        &f.main.join("skills/timelog/SKILL.md"),
        "---\nname: timelog\ndescription: Logs.\n---\n",
    );
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("note.md"), "elsewhere\n");
    let acct = f.account("claude-withdraw");
    write(&acct.join("CLAUDE.md"), "# Its own\n");
    let in_step = |f: &Fx| {
        let report = f.sync(Provider::Claude, &acct);
        assert_eq!(report.instructions, None, "{report:?}");
        assert!(read(&acct.join("CLAUDE.md")).starts_with(CLAUDE_START));
    };
    in_step(&f);
    // Main's CLAUDE.md a link: the import goes, the problem is said.
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    junction::create(&elsewhere, f.main.join("CLAUDE.md")).expect("junction");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("Main's CLAUDE.md is a link"))
    );
    assert_eq!(report.changed, ["CLAUDE.md block removed"]);
    assert_eq!(read(&acct.join("CLAUDE.md")), "# Its own\n");
    // Plain again: back in step.
    junction::delete(f.main.join("CLAUDE.md")).expect("unjunction");
    fs::remove_dir(f.main.join("CLAUDE.md")).expect("remove junction");
    write(&f.main.join("CLAUDE.md"), "main\n");
    in_step(&f);
    // Main's whole folder a link: the import goes too; the skill copy, which holds nothing of main's live, stays.
    let main_real = f.home.join("main-real");
    fs::rename(&f.main, &main_real).expect("aside");
    junction::create(&main_real, &f.main).expect("junction");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("Main's folder is a link"))
    );
    assert_eq!(read(&acct.join("CLAUDE.md")), "# Its own\n");
    assert!(acct.join("skills/timelog").join(MARKER).is_file());
    junction::delete(&f.main).expect("unjunction");
    fs::remove_dir(&f.main).expect("remove junction");
    fs::rename(&main_real, &f.main).expect("back");
    in_step(&f);
}

/// A copy's marker is looked for in the very folder Warden checked: the folder, held meanwhile, cannot be swapped for
/// another, neither when the account's skills are listed nor when a copy moved aside is checked again.
#[cfg(windows)]
#[test]
fn a_marker_is_looked_for_in_the_very_folder_checked() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let f = fx("instep-marker-held");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-marker-held");
    f.sync(Provider::Claude, &acct);
    let moved = Rc::new(RefCell::new(Vec::<(String, bool)>::new()));
    {
        let moved = Rc::clone(&moved);
        let skills = acct.join("skills");
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                let target = match point {
                    "listed" => skills.join("timelog"),
                    "rechecked" => {
                        let old = fs::read_dir(&skills)
                            .expect("list")
                            .flatten()
                            .find(|e| e.file_name().to_string_lossy().starts_with(OLD_PREFIX));
                        match old {
                            Some(e) => e.path(),
                            None => return,
                        }
                    }
                    _ => return,
                };
                let ok = fs::rename(&target, skills.join("swapped")).is_ok();
                moved.borrow_mut().push((point.into(), ok));
            }));
        });
    }
    // Gone from main: listed, moved aside, checked again, removed.
    fs::remove_dir_all(f.main.join("skills/timelog")).expect("remove");
    let report = f.sync(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert_eq!(report.changed, ["skill timelog removed"]);
    assert_eq!(
        *moved.borrow(),
        [("listed".into(), false), ("rechecked".into(), false)]
    );
}

/// A change made to an instructions file after Warden read it and before its new text is put in place is never
/// overwritten: a change once is kept and the block written around it; a file that keeps changing is left as it is,
/// with the last change, and said.
#[test]
fn a_change_made_while_warden_writes_is_kept() {
    use std::cell::Cell;
    use std::rc::Rc;
    let f = fx("instep-commit");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let acct = f.account("claude-commit");
    write(&acct.join("CLAUDE.md"), "# Before\n");
    // Once.
    {
        let file = acct.join("CLAUDE.md");
        let once = Rc::new(Cell::new(true));
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point == "staged" && once.replace(false) {
                    fs::write(&file, "# Edited meanwhile\n").expect("edit");
                }
            }));
        });
    }
    let report = f.sync(Provider::Claude, &acct);
    assert_eq!(report.instructions, None);
    assert_eq!(
        read(&acct.join("CLAUDE.md")),
        format!("{CLAUDE_START}\n@~/.claude/CLAUDE.md\n{END}\n# Edited meanwhile\n")
    );
    // Every time, while the block is being taken out: left with the last change, and said.
    fs::remove_file(f.main.join("CLAUDE.md")).expect("remove");
    {
        let file = acct.join("CLAUDE.md");
        let n = Rc::new(Cell::new(0));
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point == "staged" {
                    n.set(n.get() + 1);
                    let text = format!("{CLAUDE_START}\n@x\n{END}\n# Edit {}\n", n.get());
                    fs::write(&file, text).expect("edit");
                }
            }));
        });
    }
    let report = f.sync(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert!(
        report
            .instructions
            .as_deref()
            .is_some_and(|w| w.contains("kept changing")),
        "{report:?}"
    );
    assert_eq!(
        read(&acct.join("CLAUDE.md")),
        format!("{CLAUDE_START}\n@x\n{END}\n# Edit 3\n")
    );
    // Nothing staged is left behind.
    let names: Vec<_> = fs::read_dir(&acct)
        .expect("list")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, ["CLAUDE.md"]);
}

/// A copy that cannot be removed yet (a file in it in use) is reported and stays marked as Warden's, so a later try
/// finishes the job: when the account is switched off, and when an unfinished copy is left over.
#[cfg(windows)]
#[test]
fn a_copy_that_cannot_be_removed_yet_stays_marked_and_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = fx("instep-busy-copy");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-busy-copy");
    f.sync(Provider::Claude, &acct);
    let lock = |path: &Path| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .expect("in use")
    };
    let busy = lock(&acct.join("skills/timelog/SKILL.md"));
    let report = f.remove(Provider::Claude, &acct);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w.contains("copy of the skill timelog") && w.contains("it is in use")),
        "{report:?}"
    );
    assert!(acct.join("skills/timelog").join(MARKER).is_file());
    drop(busy);
    assert_eq!(
        f.remove(Provider::Claude, &acct).changed,
        ["skill timelog removed"]
    );
    assert!(!acct.join("skills").exists());
    // An unfinished copy left over, a file in it in use: said, and finished once it is free.
    let left = acct.join(format!("skills/{OLD_PREFIX}9-9"));
    write(&left.join(MARKER), MARKER_TEXT);
    write(&left.join("SKILL.md"), "old\n");
    let busy = lock(&left.join("SKILL.md"));
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w.contains("unfinished copy") && w.contains("it is in use")),
        "{report:?}"
    );
    assert!(left.join(MARKER).is_file());
    drop(busy);
    assert_eq!(f.sync(Provider::Claude, &acct).skills, None);
    assert!(!left.exists());
    // One in use for reading only: the rest goes, the marker last, so what is left stays Warden's.
    write(&left.join(MARKER), MARKER_TEXT);
    write(&left.join("a.md"), "free\n");
    write(&left.join("b.md"), "in use\n");
    let reading = fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(left.join("b.md"))
        .expect("in use");
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w.contains("could not finish removing its unfinished copy")),
        "{report:?}"
    );
    assert!(left.join(MARKER).is_file() && !left.join("a.md").exists());
    drop(reading);
    assert_eq!(f.sync(Provider::Claude, &acct).skills, None);
    assert!(!left.exists());
}

/// A file that held only a byte order mark keeps it when the block goes.
#[test]
fn a_file_holding_only_a_byte_order_mark_keeps_it() {
    let f = fx("instep-bom-only");
    write(&f.main.join("CLAUDE.md"), "main\n");
    let acct = f.account("claude-bom-only");
    write(&acct.join("CLAUDE.md"), "\u{feff}");
    f.sync(Provider::Claude, &acct);
    assert!(read(&acct.join("CLAUDE.md")).starts_with(&format!("\u{feff}{CLAUDE_START}")));
    f.remove(Provider::Claude, &acct);
    assert_eq!(
        fs::read(acct.join("CLAUDE.md")).expect("kept"),
        "\u{feff}".as_bytes()
    );
}

/// Whether Codex reads a SKILL.md, by the rules of its reader: frontmatter on the very first line (`---` to `---`,
/// at least one line between) that serde_yaml 0.9, the YAML reader Codex uses, takes with a string name of at most 64
/// characters (the folder's when none) and a non-empty string description, each run together on one line.
fn codex_reads(text: &str, folder: &str) -> Option<(String, String)> {
    // Every field Codex's own reader types, as it types them.
    #[derive(serde::Deserialize)]
    struct Front {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        #[allow(dead_code)]
        metadata: Metadata,
    }
    #[derive(Default, serde::Deserialize)]
    struct Metadata {
        #[serde(default, rename = "short-description")]
        #[allow(dead_code)]
        short_description: Option<String>,
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.first()?.trim() != "---" {
        return None;
    }
    let close = lines[1..].iter().position(|l| l.trim() == "---")? + 1;
    if close == 1 {
        return None;
    }
    let front: Front = serde_yaml::from_str(&lines[1..close].concat()).ok()?;
    let one_line = |v: String| v.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = front
        .name
        .map(one_line)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| folder.to_owned());
    let description = front.description.map(one_line).filter(|d| !d.is_empty())?;
    (name.chars().count() <= 64).then_some((name, description))
}

#[test]
fn a_codex_copy_gains_what_codex_needs_and_nothing_else() {
    let f = fx("instep-codex-skill");
    let skills = f.main.join("skills");
    // Body only: both added, the body as it was after them.
    let body_only = "Logs the day's time.\nFrom Teams and git.\n\n## How\n\nSteps.\n";
    write(&skills.join("timelog/SKILL.md"), body_only);
    // Frontmatter lacking the description: only that added, every other line kept.
    let partial = "---\nname: review\nallowed-tools: Read\n---\n# Review\n\nReviews a change.\n";
    write(&skills.join("review/SKILL.md"), partial);
    // Already read by Codex: byte for byte.
    let whole = "---\r\nname: deploy\r\ndescription: Deploys.\r\n---\r\nBody.\r\n";
    write(&skills.join("deploy/SKILL.md"), whole);
    let codex = f.account("codex-skills-adapted");
    let claude = f.account("claude-skills-same");
    let report = f.sync(Provider::Codex, &codex);
    assert_eq!(report.skills, None, "{report:?}");
    let timelog = read(&codex.join("skills/timelog/SKILL.md"));
    assert_eq!(
        timelog,
        format!(
            "---\nname: \"timelog\"\ndescription: \"Logs the day's time. From Teams and git.\"\n---\n{body_only}"
        )
    );
    assert_eq!(
        codex_reads(&timelog, "timelog"),
        Some((
            "timelog".into(),
            "Logs the day's time. From Teams and git.".into()
        ))
    );
    let review = read(&codex.join("skills/review/SKILL.md"));
    assert_eq!(
        review,
        "---\nname: review\nallowed-tools: Read\ndescription: \"# Review\"\n---\n# Review\n\nReviews a change.\n"
    );
    assert_eq!(
        codex_reads(&review, "review"),
        Some(("review".into(), "# Review".into()))
    );
    assert_eq!(read(&codex.join("skills/deploy/SKILL.md")), whole);
    // Claude reads all three as they are: its copies are main's files, byte for byte.
    assert_eq!(f.sync(Provider::Claude, &claude).skills, None);
    for (skill, text) in [
        ("timelog", body_only),
        ("review", partial),
        ("deploy", whole),
    ] {
        assert_eq!(
            read(&claude.join("skills").join(skill).join("SKILL.md")),
            text
        );
    }
    // Again, and again: nothing copied anew.
    for _ in 0..2 {
        assert_eq!(f.sync(Provider::Codex, &codex), Report::default());
        assert_eq!(f.sync(Provider::Claude, &claude), Report::default());
    }
    // Main's skill changed: the Codex copy follows, adapted again.
    write(&skills.join("timelog/SKILL.md"), "Logs time, now weekly.\n");
    assert_eq!(
        f.sync(Provider::Codex, &codex).changed,
        ["skill timelog updated"]
    );
    assert_eq!(
        codex_reads(&read(&codex.join("skills/timelog/SKILL.md")), "timelog"),
        Some(("timelog".into(), "Logs time, now weekly.".into()))
    );
}

#[test]
fn a_skill_codex_cannot_read_is_reported_and_not_copied_to_codex() {
    let f = fx("instep-codex-unreadable");
    let skills = f.main.join("skills");
    // No description, and no text to take one from.
    write(&skills.join("empty/SKILL.md"), "---\nname: empty\n---\n\n");
    // A folder name too long for Codex's name, and no name given.
    let long = "x".repeat(65);
    write(&skills.join(&long).join("SKILL.md"), "Does things.\n");
    let codex = f.account("codex-unreadable");
    let report = f.sync(Provider::Codex, &codex);
    let why = report.skills.expect("reported");
    assert!(
        why.contains(
            "Main's skill empty cannot be given to a Codex account: its SKILL.md has no description"
        ),
        "{why}"
    );
    assert!(
        why.contains(&format!(
            "Main's skill {long} cannot be given to a Codex account: its folder name"
        )),
        "{why}"
    );
    assert!(!codex.join("skills").exists());
    // A Claude account gets both as they are.
    let claude = f.account("claude-gets-both");
    assert_eq!(f.sync(Provider::Claude, &claude).skills, None);
    assert!(claude.join("skills/empty/SKILL.md").is_file());
}

#[test]
fn what_codex_needs_is_added_as_valid_yaml() {
    // Quotes, backslashes and control characters escaped; CRLF kept; a byte order mark dropped, so Codex finds the
    // frontmatter on the first line.
    let adapted = adapt_for_codex("say \"hi\"", "\u{feff}A \\path\\ and a\ttab.\r\n")
        .expect("ok")
        .expect("adapted");
    assert_eq!(
        adapted,
        "---\r\nname: \"say \\\"hi\\\"\"\r\ndescription: \"A \\\\path\\\\ and a tab.\"\r\n---\r\nA \\path\\ and a\ttab.\r\n"
    );
    assert_eq!(
        codex_reads(&adapted, "x"),
        Some(("say \"hi\"".into(), "A \\path\\ and a tab.".into()))
    );
    // An empty key there already takes the value on its own line, so it is never there twice.
    let adapted = adapt_for_codex("s", "---\nname: s\ndescription:\n---\nText.\n")
        .expect("ok")
        .expect("adapted");
    assert_eq!(
        adapted,
        "---\nname: s\ndescription: \"Text.\"\n---\nText.\n"
    );
    // Frontmatter that suits Codex, but behind a byte order mark: only the mark goes.
    assert_eq!(
        adapt_for_codex("s", "\u{feff}---\nname: s\ndescription: d\n---\n")
            .expect("ok")
            .as_deref(),
        Some("---\nname: s\ndescription: d\n---\n")
    );
    // A block description is a description.
    assert_eq!(
        adapt_for_codex("s", "---\nname: s\ndescription: |\n  Long text.\n---\n").expect("ok"),
        None
    );
}

/// Every SKILL.md a Codex account gets, adapted or main's own as it is, is one Codex's YAML reader (serde_yaml 0.9)
/// takes with a string name and description; a frontmatter in any form Warden does not read is refused instead.
#[test]
fn every_skill_md_a_codex_account_gets_is_read_by_codex_s_yaml_reader() {
    let given = [
        "Body only.\n",
        "---\nname: s\n---\nBody.\n",
        "---\ndescription: d\n---\n",
        "---\n---\nText.\n",
        "---\nname: true\ndescription: 123\n---\n",
        "---\nname: ~\ndescription: null\n---\nText.\n",
        "---\nname: s\ndescription: \"\"\n---\nText.\n",
        "---\nname: s\ndescription: '  '\n---\nText.\n",
        "---\nname: s\ndescription: # none yet\n---\nText.\n",
        "---\nname: s\ndescription:\n  # none yet\n---\nText.\n",
        "---\nname: 'it''s'\ndescription: \"tab\\there \\u00e9 \\x41\"\n---\n",
        "---\nname: C#\ndescription: x # a comment\n---\n",
        "---\nname: s\ndescription: \"a\"#b\n---\n",
        "---\nname: s\ndescription: a:b, [x] {y} -z ?w :v\n---\n",
        "---\nname: s\ndescription: >-2\n  folded\n  text\n---\n",
        "---\nname: s\ndescription: |+1 # kept\n  x\n---\n",
        "---\nname: s\ndescription: |\n\n    after a blank line\n---\n",
        "---\n# A comment\nname : s\nallowed-tools: [Read, Grep]\nmetadata:\n  owner: me\ndescription: d\n---\n",
        "---\nname: s\nother: |\n  description: not the key\n---\nText.\n",
        "---\r\nname: s\r\n---\r\nText.\r\n",
        "\u{feff}---\nname: s\ndescription: d\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n---\n",
        "---\nname: s\nmetadata: # none\n  # none yet\n---\nText.\n",
        "---\nname: s\nmetadata:\n  short-description: Short.\n  owner: me\n---\nText.\n",
        "---\nname: s\nmetadata:\n    other:\n      deep: [1, 2]\n    short-description: |2-\n        indented\n---\nText.\n",
        "---\nname: s\nmetadata:\n  short-description: ~\n---\nText.\n",
        "---\nname: \"nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn\"\n---\nText.\n",
    ];
    for text in given {
        let adapted =
            adapt_for_codex("skill", text).unwrap_or_else(|why| panic!("{text:?}: {why}"));
        let gets = adapted.as_deref().unwrap_or(text);
        assert!(
            codex_reads(gets, "skill").is_some(),
            "{text:?} gave {gets:?}"
        );
    }
    let refused = [
        "---\nname: a: b\ndescription: d\n---\n",
        "---\nname: s\ndescription: ends with:\n---\n",
        "---\nname: s\ndescription: d\nname: t\n---\n",
        "---\nname: s\ndescription: \"x\\qy\"\n---\n",
        "---\nname: s\ndescription: \"\\u12\"\n---\n",
        "---\nname: s\ndescription: \"a\" b\n---\n",
        "---\nname: s\ndescription: \"opened\n  and closed\"\n---\n",
        "---\nname: s\ndescription: 'opened\n  and closed'\n---\n",
        "---\nname: s\ndescription: Logs the\n  day's time.\n---\n",
        "---\nname: s\ndescription: |\n    deeper\n  shallower\n---\n",
        "---\nname: s\ndescription: |\n      \n    after a wider blank line\n---\n",
        "---\nname: s\ndescription: |\n\ttab\n---\n",
        "---\nname: s\ndescription: |x\n  x\n---\n",
        "---\nname: s\ndescription: |\n---\n",
        "---\nname: s\ndescription: [a]\n---\n",
        "---\nname: s\ndescription: {a: b}\n---\n",
        "---\nname: s\ndescription:\n  - a\n---\n",
        "---\nname: s\ndescription:\n  key: v\n---\n",
        "---\nname: s\ndescription: &a x\n---\n",
        "---\nname: s\ndescription: *a\n---\n",
        "---\nname: s\ndescription: !!str x\n---\n",
        "---\nname: s\ndescription: %x\n---\n",
        "---\nname: s\ndescription: - x\n---\n",
        "---\nname: s\ndescription: x\n\"name\": y\n---\n",
        "---\n? name\n: s\n---\n",
        "---\n{name: s, description: d}\n---\n",
        "---\nname:s\n---\nText.\n",
        "---\nname: s\ndescription: \u{1}x\n---\n",
        // A name longer than Codex takes, however written.
        "---\nname: Sixty-five characters long, one more than Codex takes for a name..\ndescription: d\n---\n",
        "---\nname: |\n  Sixty-five characters long, one more than Codex takes for a name..\ndescription: d\n---\n",
        // Metadata Codex would not read as its mapping.
        "---\nname: s\ndescription: d\nmetadata: text\n---\n",
        "---\nname: s\ndescription: d\nmetadata: \"text\"\n---\n",
        "---\nname: s\ndescription: d\nmetadata: ~\n---\n",
        "---\nname: s\ndescription: d\nmetadata: {}\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n  - a\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n  short-description: [a]\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n  short-description: a\n  short-description: b\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n    deeper: a\n  shallower: b\n---\n",
        "---\nname: s\ndescription: d\nmetadata:\n  short-description: a\nmetadata:\n  owner: b\n---\n",
    ];
    for text in refused {
        assert!(adapt_for_codex("skill", text).is_err(), "{text:?}");
    }
}

/// A frontmatter Warden does not read keeps the skill from a Codex account, said; a Claude account still gets it.
#[test]
fn a_skill_whose_frontmatter_warden_does_not_read_is_reported_for_codex() {
    let f = fx("instep-codex-form");
    write(
        &f.main.join("skills/multi/SKILL.md"),
        "---\nname: multi\ndescription: Logs the\n  day's time.\n---\nBody.\n",
    );
    let codex = f.account("codex-form");
    let why = f.sync(Provider::Codex, &codex).skills.expect("reported");
    assert!(
        why.contains("Main's skill multi cannot be given to a Codex account: its SKILL.md's frontmatter is not in a form Warden reads: its description is not a plain or quoted value on one line, or a | or > block."),
        "{why}"
    );
    assert!(!codex.join("skills").exists());
    let claude = f.account("claude-form");
    assert_eq!(f.sync(Provider::Claude, &claude).skills, None);
    assert!(claude.join("skills/multi/SKILL.md").is_file());
}

/// The limit holds for a Codex copy as Codex gets it, its frontmatter added. A copy of Warden's over the limit still
/// goes once its skill is gone from main, and on switch-off: checked only for its marker and links.
#[test]
fn a_codex_copy_over_the_limit_with_its_frontmatter_is_refused_and_big_copies_still_go() {
    let f = fx("instep-codex-size");
    let src = f.main.join("skills/big");
    write(&src.join("SKILL.md"), "Big.\n");
    let rest = usize::try_from(MAX_SKILL_BYTES).expect("size") - "Big.\n".len();
    fs::write(src.join("data.bin"), vec![b'x'; rest]).expect("data");
    let codex = f.account("codex-size");
    let why = f.sync(Provider::Codex, &codex).skills.expect("reported");
    assert!(
        why.contains("Main's skill big cannot be given to a Codex account: with the frontmatter Codex needs it would hold more than 16 MB."),
        "{why}"
    );
    assert!(!codex.join("skills").exists());
    // At the limit as it is: a Claude account gets it.
    let claude = f.account("claude-size");
    assert_eq!(f.sync(Provider::Claude, &claude).skills, None);
    assert!(claude.join("skills/big/data.bin").is_file());
    // Copies of Warden's over the limit, their skills gone from main.
    let over = vec![b'x'; rest + 1024];
    for account in [&codex, &claude] {
        write(&account.join("skills/huge").join(MARKER), MARKER_TEXT);
        fs::write(account.join("skills/huge/data.bin"), &over).expect("data");
    }
    let report = f.sync(Provider::Codex, &codex);
    assert_eq!(report.changed, ["skill huge removed"], "{report:?}");
    assert!(!codex.join("skills/huge").exists());
    let report = f.remove(Provider::Claude, &claude);
    assert_eq!(report.skills, None, "{report:?}");
    assert_eq!(report.changed, ["skill big removed", "skill huge removed"]);
    assert!(!claude.join("skills/huge").exists() && !claude.join("skills/big").exists());
}

/// Whether a folder is Warden's copy is never guessed: one whose marker, or the folder itself, cannot be looked at is
/// left alone and said, and switching off says such a copy may still be there, until it can be looked at again.
#[cfg(windows)]
#[test]
fn a_copy_whose_owner_cannot_be_told_is_left_and_the_cleanup_said_unfinished() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = fx("instep-owner-unknown");
    write(&f.main.join("skills/review/SKILL.md"), "main's\n");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-owner-unknown");
    assert_eq!(f.sync(Provider::Claude, &acct).skills, None);
    let in_use = |path: &Path, flags: u32| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .custom_flags(flags)
            .open(path)
            .expect("in use")
    };
    // The folder itself in use, and a marker in use: neither taken for "not Warden's".
    let folder = in_use(&acct.join("skills/review"), 0x0200_0000);
    let marker = in_use(&acct.join("skills/timelog").join(MARKER), 0);
    write(&f.main.join("skills/timelog/SKILL.md"), "main's, changed\n");
    let why = f.sync(Provider::Claude, &acct).skills.expect("reported");
    for name in ["review", "timelog"] {
        assert!(
            why.contains(&format!("Warden could not check whether the account's skill folder {name} is its copy (it is in use); Warden left it alone.")),
            "{why}"
        );
    }
    assert_eq!(read(&acct.join("skills/timelog/SKILL.md")), "main's\n");
    let report = f.remove(Provider::Claude, &acct);
    let why = report.skills.clone().expect("not finished");
    for name in ["review", "timelog"] {
        assert!(
            why.contains(&format!("Warden could not check whether the account's skill folder {name} is its copy (it is in use), so it may still be there; it tries again next time.")),
            "{why}"
        );
    }
    assert!(report.changed.is_empty(), "{report:?}");
    drop((folder, marker));
    assert!(acct.join("skills/review").join(MARKER).is_file());
    assert!(acct.join("skills/timelog").join(MARKER).is_file());
    let report = f.remove(Provider::Claude, &acct);
    assert_eq!(report.skills, None, "{report:?}");
    assert_eq!(
        report.changed,
        ["skill review removed", "skill timelog removed"]
    );
    assert!(!acct.join("skills").exists());
}

/// A copy being removed is held while it is emptied, each folder in it as well, so none can be renamed or swapped;
/// a folder in it swapped for a junction meanwhile stops the removal, and nothing through it is touched.
#[cfg(windows)]
#[test]
fn a_copy_being_emptied_is_held_and_nothing_in_it_is_followed() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let f = fx("instep-emptying");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    write(&f.main.join("skills/timelog/sub/a.md"), "a\n");
    let elsewhere = f.home.join("elsewhere");
    write(&elsewhere.join("victim.md"), "keep\n");
    let untouched = tree(&elsewhere);
    let acct = f.account("claude-emptying");
    f.sync(Provider::Claude, &acct);
    let skills = acct.join("skills");
    let aside = |skills: &Path| {
        fs::read_dir(skills)
            .expect("list")
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(OLD_PREFIX))
            })
            .expect("the copy taken aside")
    };
    // Renaming the copy while it is emptied, then its folder while that one is.
    let tried = Rc::new(RefCell::new(Vec::new()));
    {
        let (tried, skills, home) = (Rc::clone(&tried), skills.clone(), f.home.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "emptying" {
                    return;
                }
                let copy = aside(&skills);
                let what = if tried.borrow().is_empty() {
                    copy
                } else {
                    copy.join("sub")
                };
                let moved = fs::rename(&what, home.join("moved")).is_ok();
                tried.borrow_mut().push(moved);
            }));
        });
    }
    let report = f.remove(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert_eq!(*tried.borrow(), [false, false]);
    assert_eq!(report.changed, ["skill timelog removed"], "{report:?}");
    assert!(!skills.exists() && !f.home.join("moved").exists());
    // Its folder swapped for a junction once the copy is held: refused, and nothing elsewhere is touched.
    f.sync(Provider::Claude, &acct);
    {
        let (skills, elsewhere) = (skills.clone(), elsewhere.clone());
        let once = Rc::new(std::cell::Cell::new(true));
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point == "emptying" && once.replace(false) {
                    let sub = aside(&skills).join("sub");
                    fs::remove_dir_all(&sub).expect("not held yet");
                    junction::create(&elsewhere, &sub).expect("junction");
                }
            }));
        });
    }
    let report = f.remove(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert!(
        report.skills.as_deref().is_some_and(
            |w| w.contains("could not remove its copy of the skill timelog (it holds a link)")
        ),
        "{report:?}"
    );
    assert_eq!(tree(&elsewhere), untouched);
    assert!(aside(&skills).join(MARKER).is_file());
}

/// A staging name already taken is passed over for a fresh one, and what is there is left as it was; with no free
/// name nothing is written and nothing removed.
#[test]
fn staging_passes_over_names_already_taken() {
    let dir = Dir::new("instep-stage");
    let path = dir.path().join("CLAUDE.md");
    let name = |n: u32| {
        dir.path()
            .join(format!("CLAUDE.md.warden-{}-{n}.tmp", std::process::id()))
    };
    let take = |from: u32, count: u32| {
        for n in from..from + count {
            fs::write(name(n), "theirs").expect("taken");
        }
    };
    let kept = |from: u32, count: u32| {
        (from..from + count).all(|n| fs::read(name(n)).is_ok_and(|b| b == b"theirs"))
    };
    // The next 32 names taken: other tests stage meanwhile, but never that many at once.
    let next = STAGED.load(Ordering::Relaxed);
    take(next, 32);
    let staged = stage(&path, b"ours").expect("staged");
    assert_eq!(fs::read(&staged).expect("ours"), b"ours");
    assert!(kept(next, 32));
    fs::remove_file(&staged).expect("remove");
    // Every name it tries taken: refused, and nothing written or removed.
    let next = STAGED.load(Ordering::Relaxed);
    take(next, 256);
    let refused = stage(&path, b"ours").expect_err("no free name");
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert!(kept(next, 256));
    assert!(!path.exists());
}

/// The name and the metadata are checked as Codex types them: a skill whose frontmatter Codex would not read is reported
/// and not given to a Codex account, and a copy it already has stays as it is.
#[test]
fn a_frontmatter_codex_would_refuse_keeps_the_copy_as_it_is() {
    let f = fx("instep-codex-refuse");
    let md = f.main.join("skills/timelog/SKILL.md");
    write(
        &md,
        "---\nname: timelog\ndescription: Logs time.\n---\nBody.\n",
    );
    let codex = f.account("codex-refuse");
    assert_eq!(f.sync(Provider::Codex, &codex).skills, None);
    let copy = codex.join("skills/timelog");
    let before = tree(&copy);
    for (text, why) in [
        (
            format!(
                "---\nname: {}\ndescription: Logs time.\n---\nBody.\n",
                "n".repeat(65)
            ),
            "its SKILL.md's name is longer than 64 characters, which Codex does not take",
        ),
        (
            "---\nname: timelog\ndescription: Logs time.\nmetadata: \"text\"\n---\nBody.\n".into(),
            "its SKILL.md's frontmatter is not in a form Warden reads: its metadata is not a mapping of keys on the lines below it",
        ),
    ] {
        write(&md, &text);
        let report = f.sync(Provider::Codex, &codex);
        assert!(
            report
                .skills
                .as_deref()
                .is_some_and(|w| w.contains(&format!(
                    "Main's skill timelog cannot be given to a Codex account: {why}."
                ))),
            "{report:?}"
        );
        assert!(report.changed.is_empty(), "{report:?}");
        assert_eq!(tree(&copy), before);
        assert!(codex_reads(&text, "timelog").is_none(), "{text}");
    }
}

/// A copy removed is the very folder checked as Warden's: held from that check until it is emptied, so an unmarked
/// folder cannot be swapped in for it meanwhile, and nothing in one is touched.
#[cfg(windows)]
#[test]
fn a_copy_is_emptied_only_as_the_folder_checked() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let f = fx("instep-owned");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-owned");
    f.sync(Provider::Claude, &acct);
    let decoy = f.home.join("decoy");
    write(&decoy.join("keep.md"), "keep\n");
    let untouched = tree(&decoy);
    let skills = acct.join("skills");
    let swapped = Rc::new(RefCell::new(Vec::new()));
    {
        let (swapped, skills, decoy, home) = (
            Rc::clone(&swapped),
            skills.clone(),
            decoy.clone(),
            f.home.clone(),
        );
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "owned" {
                    return;
                }
                let old = fs::read_dir(&skills)
                    .expect("list")
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with(OLD_PREFIX))
                    })
                    .expect("the copy taken aside");
                let moved = fs::rename(&old, home.join("moved")).is_ok();
                if moved {
                    fs::rename(&decoy, &old).expect("swapped in");
                }
                swapped.borrow_mut().push(moved);
            }));
        });
    }
    let report = f.remove(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert_eq!(*swapped.borrow(), [false]);
    assert_eq!(report.changed, ["skill timelog removed"], "{report:?}");
    assert_eq!(tree(&decoy), untouched);
}

/// A copy emptied but not removable yet (the folder held open elsewhere) stays Warden's under its leftover name, said,
/// and goes next time; so does the skills folder Warden made, its marker put back.
#[cfg(windows)]
#[test]
fn what_cannot_be_removed_yet_stays_warden_s_until_it_goes() {
    use std::cell::RefCell;
    use std::os::windows::fs::OpenOptionsExt;
    use std::rc::Rc;
    let f = fx("instep-held-open");
    write(&f.main.join("skills/timelog/SKILL.md"), "main's\n");
    let acct = f.account("claude-held-open");
    f.sync(Provider::Claude, &acct);
    let skills = acct.join("skills");
    // Opened elsewhere, sharing reading and writing but not deleting.
    let open_elsewhere = |path: &Path| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2)
            .custom_flags(0x0200_0000)
            .open(path)
            .expect("held open")
    };
    let held = Rc::new(RefCell::new(None));
    {
        let (held, skills) = (Rc::clone(&held), skills.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "owned" || held.borrow().is_some() {
                    return;
                }
                let old = fs::read_dir(&skills)
                    .expect("list")
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with(OLD_PREFIX))
                    })
                    .expect("the copy taken aside");
                *held.borrow_mut() = Some(open_elsewhere(&old));
            }));
        });
    }
    let report = f.remove(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert!(
        report
            .skills
            .as_deref()
            .is_some_and(|w| w
                .contains("Warden could not remove its copy of the skill timelog (it is in use).")),
        "{report:?}"
    );
    let left: Vec<_> = fs::read_dir(&skills)
        .expect("list")
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    held.borrow_mut().take();
    let report = f.remove(Provider::Claude, &acct);
    assert_eq!(report.skills, None, "{report:?}");
    assert!(!skills.exists());
    // The skills folder Warden made, held open as its last copy goes: said, its marker back, and gone next time.
    f.sync(Provider::Claude, &acct);
    let folder = open_elsewhere(&skills);
    let report = f.remove(Provider::Claude, &acct);
    assert!(
        report.skills.as_deref().is_some_and(
            |w| w.contains("Warden could not remove the skills folder it made (it is in use)")
        ),
        "{report:?}"
    );
    assert!(skills.join(FOLDER_MARKER).is_file());
    drop(folder);
    assert_eq!(f.remove(Provider::Claude, &acct).skills, None);
    assert!(!skills.exists());
}

/// The 16 MB limit counts the bytes actually staged: a skill grown past it since it was looked at is dropped before it
/// is published, new or replacing a copy, and said.
#[test]
fn a_skill_grown_past_the_limit_while_copied_is_dropped_before_it_is_published() {
    use std::cell::Cell;
    use std::rc::Rc;
    let f = fx("instep-grown");
    let src = f.main.join("skills/big");
    write(&src.join("SKILL.md"), "Big.\n");
    write(&src.join("data.bin"), "small\n");
    let acct = f.account("claude-grown");
    let grow = |at: Rc<Cell<bool>>| {
        let data = src.join("data.bin");
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point == "walked" && at.replace(false) {
                    fs::write(
                        &data,
                        vec![b'x'; usize::try_from(MAX_SKILL_BYTES).expect("size")],
                    )
                    .expect("grown");
                }
            }));
        });
    };
    grow(Rc::new(Cell::new(true)));
    let report = f.sync(Provider::Claude, &acct);
    assert!(
        report.skills.as_deref().is_some_and(
            |w| w.contains("Warden could not copy the skill big (it holds more than 16 MB).")
        ),
        "{report:?}"
    );
    assert!(!acct.join("skills").exists());
    // Replacing a copy: the old one stays as it was.
    write(&src.join("data.bin"), "small\n");
    assert_eq!(
        f.sync(Provider::Claude, &acct).changed,
        ["skill big copied"]
    );
    let before = tree(&acct.join("skills"));
    write(&src.join("data.bin"), "small, changed\n");
    grow(Rc::new(Cell::new(true)));
    let report = f.sync(Provider::Claude, &acct);
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert!(
        report.skills.as_deref().is_some_and(|w| w.contains(
            "Warden could not update its copy of the skill big (it holds more than 16 MB)."
        )),
        "{report:?}"
    );
    assert_eq!(tree(&acct.join("skills")), before);
}

/// A Warden account's hooks are written and taken out with its folder and every folder above it held, as a sync holds
/// them: none can be renamed (or swapped for a link) meanwhile. One through a link is refused, nothing written.
#[cfg(windows)]
#[test]
fn hooks_are_written_with_the_account_folder_held() {
    use crate::hooks::{self, HookTool, Want};
    use std::cell::RefCell;
    use std::rc::Rc;
    let f = fx("instep-hooks-held");
    let acct = f.account("claude-hooks");
    let data = f.home.join("warden-data");
    let want = |on: bool| Want {
        tool: Some(HookTool {
            exe: data.join("warden.exe"),
            data_dir: data.clone(),
            #[cfg(debug_assertions)]
            home: None,
        }),
        route: false,
        status: on,
    };
    let tried = Rc::new(RefCell::new(Vec::new()));
    {
        let (tried, acct, home) = (Rc::clone(&tried), acct.clone(), f.home.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move |point| {
                if point != "hooks" {
                    return;
                }
                for from in [acct.clone(), home.join(".warden")] {
                    tried
                        .borrow_mut()
                        .push(fs::rename(&from, home.join("aside")).is_ok());
                }
            }));
        });
    }
    for on in [true, false] {
        let held = hold_account(&f.env, &acct).unwrap_or_else(|refused| panic!("{}", refused.why));
        hooks::sync(Provider::Claude, &acct, "a1", &data, &want(on)).expect("written");
        drop(held);
        let hooks = fs::read_to_string(acct.join("settings.json")).unwrap_or_default();
        assert_eq!(hooks.contains("warden"), on);
    }
    BETWEEN.with(|b| *b.borrow_mut() = None);
    assert_eq!(*tried.borrow(), [false; 4]);
    // Through a junction: refused before anything is written.
    let real = f.home.join("real");
    fs::create_dir_all(real.join("claude-linked")).expect("real");
    junction::create(&real, f.home.join("via")).expect("junction");
    let linked = f.home.join("via/claude-linked");
    let refused = match hold_account(&f.env, &linked) {
        Ok(_) => panic!("not refused"),
        Err(refused) => refused,
    };
    assert!(refused.nothing_of_ours, "{}", refused.why);
    assert!(tree(&real).keys().all(|p| p == Path::new("claude-linked")));
}
