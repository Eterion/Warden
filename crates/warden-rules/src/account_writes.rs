//! Rule: keeping Warden's accounts in step with main writes only what it may. In a Warden account's folder, only its
//! own instructions file (`CLAUDE.md` for a Claude account, `AGENTS.md` for a Codex one), and in its `skills` folder
//! only Warden's own: a skill folder that already carried Warden's copy marker before the sync (or a new one that
//! carries it after), a `skills` folder made new as a folder carrying Warden's folder marker, and one removed only if
//! it carried that marker. Never a login file, `settings.json`, `.claude.json`, `config.toml` or anything else, never
//! the other provider's instructions file, never main's folder or the Codex app's (`~/.codex`), never an existing
//! skill or `skills` folder of the account's own claimed by planting a marker in it, and nothing through a link or
//! junction: a link stays the link it was, and what it points to is unchanged.
//!
//! Take a [`snapshot`] of the whole test home before and after the sync, then pass both to [`assert_only_sync_writes`]
//! with the Warden account folders (relative to the home) and their [`Provider`], and the [`Markers`]' file names.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// One entry of a folder as it is on disk, not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Dir,
    File(Vec<u8>),
    /// A link, a junction or another reparse point, with where it points when that can be read.
    Link(Option<PathBuf>),
}

/// Every entry below a folder, by its path relative to it. Never steps through a link or junction.
pub type Snapshot = BTreeMap<PathBuf, Entry>;

fn is_link(meta: &std::fs::Metadata) -> bool {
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

/// Everything below `root`, links recorded as links and never followed.
pub fn snapshot(root: &Path) -> Snapshot {
    fn visit(root: &Path, rel: &Path, out: &mut Snapshot) {
        let Ok(entries) = std::fs::read_dir(root.join(rel)) else {
            return;
        };
        for entry in entries.flatten() {
            let rel = rel.join(entry.file_name());
            let path = root.join(&rel);
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if is_link(&meta) {
                out.insert(rel, Entry::Link(std::fs::read_link(&path).ok()));
            } else if meta.is_dir() {
                out.insert(rel.clone(), Entry::Dir);
                visit(root, &rel, out);
            } else {
                out.insert(rel, Entry::File(std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Snapshot::new();
    visit(root, Path::new(""), &mut out);
    out
}

/// The file names that hold a login or an account's settings, never written by a sync.
const LOGIN_AND_SETTINGS: [&str; 6] = [
    ".credentials.json",
    "auth.json",
    "settings.json",
    ".claude.json",
    "config.toml",
    "hooks.json",
];

/// The kind of a Warden account, which decides its instructions file: `CLAUDE.md` for Claude, `AGENTS.md` for Codex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    fn instructions(self) -> &'static str {
        match self {
            Provider::Claude => "CLAUDE.md",
            Provider::Codex => "AGENTS.md",
        }
    }
}

/// The file names of Warden's marker in a skill copy and in a `skills` folder it made.
#[derive(Debug, Clone, Copy)]
pub struct Markers<'a> {
    pub copy: &'a str,
    pub folder: &'a str,
}

fn name_is(part: Option<Component<'_>>, name: &str) -> bool {
    part.is_some_and(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(name))
}

/// Why a change at `path` (relative to the home) is not one a sync may make; `None` when it may.
fn not_allowed(
    path: &Path,
    before: &Snapshot,
    after: &Snapshot,
    accounts: &[(&Path, Provider)],
    markers: Markers<'_>,
) -> Option<String> {
    let shown = path.display();
    if let Some(Entry::Link(_)) = before.get(path) {
        return Some(format!("replaced or changed the link {shown}"));
    }
    let first = path.components().next();
    if name_is(first, ".claude") {
        return Some(format!("wrote in main's folder: {shown}"));
    }
    if name_is(first, ".codex") {
        return Some(format!("wrote in the Codex app's folder: {shown}"));
    }
    let Some((account, provider, rel)) = accounts
        .iter()
        .find_map(|(a, p)| path.strip_prefix(a).ok().map(|rel| (*a, *p, rel)))
    else {
        return Some(format!("wrote outside a Warden account's folder: {shown}"));
    };
    let mut parts = rel.components();
    let top = parts.next();
    let skill = parts.next();
    let in_file = |name: &str| rel.components().count() == 1 && name_is(top, name);
    // Its own instructions file only: a Claude account's `CLAUDE.md`, a Codex account's `AGENTS.md`.
    if in_file(provider.instructions()) {
        return None;
    }
    let skills = account.join("skills");
    let is_file = |s: &Snapshot, at: &Path| matches!(s.get(at), Some(Entry::File(_)));
    let folder_mark = skills.join(markers.folder);
    if name_is(top, "skills") && skill.is_none() {
        // The skills folder itself: made new as a folder carrying Warden's marker, or removed only when Warden had
        // made it.
        return match (before.get(path), after.get(path)) {
            (None, Some(Entry::Dir)) if is_file(after, &folder_mark) => None,
            (None, _) => Some(format!(
                "made a skills folder that is not a folder carrying Warden's marker: {shown}"
            )),
            (Some(Entry::Dir), None) if is_file(before, &folder_mark) => None,
            _ => Some(format!(
                "removed or replaced a skills folder Warden did not make: {shown}"
            )),
        };
    }
    if name_is(top, "skills")
        && let Some(skill) = skill
    {
        let entry = skills.join(skill.as_os_str());
        if entry == folder_mark && rel.components().count() == 2 {
            // Warden's folder marker: only in a skills folder it makes now, or with the folder it made going.
            return if before.get(&skills).is_none() || is_file(before, &folder_mark) {
                None
            } else {
                Some(format!(
                    "claimed a skills folder of the account's own with a marker: {shown}"
                ))
            };
        }
        let mark = entry.join(markers.copy);
        // A skill folder that was there counts as Warden's only if it carried the marker already; a new one only if
        // it carries it now.
        let ours = if before.contains_key(&entry) {
            is_file(before, &mark)
        } else {
            is_file(after, &mark)
        };
        if ours {
            return None;
        }
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if LOGIN_AND_SETTINGS.contains(&name.as_str()) {
        return Some(format!("wrote a login or settings file: {shown}"));
    }
    Some(format!(
        "wrote a file in a Warden account that is neither its instructions nor a marked skill copy: {shown}"
    ))
}

/// Panics unless every difference between the two snapshots of the test home is one a sync may make. `accounts` are
/// the Warden account folders, relative to the home, with their kind; `.claude` (main) and `.codex` (the Codex app)
/// are in the home.
pub fn assert_only_sync_writes(
    before: &Snapshot,
    after: &Snapshot,
    accounts: &[(&Path, Provider)],
    markers: Markers<'_>,
) {
    let paths: std::collections::BTreeSet<&PathBuf> = before.keys().chain(after.keys()).collect();
    for path in paths {
        if before.get(path) == after.get(path) {
            continue;
        }
        if let Some(why) = not_allowed(path, before, after, accounts, markers) {
            panic!("rule broken: keeping the accounts in step with main {why}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKS: Markers<'static> = Markers {
        copy: ".warden-copy",
        folder: ".warden-folder",
    };

    fn home() -> Snapshot {
        let mut s = Snapshot::new();
        for (path, entry) in [
            (".claude", Entry::Dir),
            (".claude/CLAUDE.md", Entry::File(b"main".to_vec())),
            (".codex", Entry::Dir),
            (".codex/AGENTS.md", Entry::File(b"app".to_vec())),
            (".warden", Entry::Dir),
            (".warden/claude-2", Entry::Dir),
            (
                ".warden/claude-2/.credentials.json",
                Entry::File(b"login".to_vec()),
            ),
            (
                ".warden/claude-2/settings.json",
                Entry::File(b"{}".to_vec()),
            ),
            (".warden/claude-2/skills", Entry::Dir),
            (".warden/claude-2/skills/own", Entry::Dir),
            (
                ".warden/claude-2/skills/own/SKILL.md",
                Entry::File(b"own".to_vec()),
            ),
            (
                ".warden/claude-2/skills/linked",
                Entry::Link(Some("elsewhere".into())),
            ),
            ("elsewhere", Entry::Dir),
            ("elsewhere/x.md", Entry::File(b"x".to_vec())),
        ] {
            s.insert(PathBuf::from(path), entry);
        }
        s
    }

    fn with(mut s: Snapshot, changes: &[(&str, Option<Entry>)]) -> Snapshot {
        for (path, entry) in changes {
            match entry {
                Some(e) => s.insert(PathBuf::from(path), e.clone()),
                None => s.remove(Path::new(path)),
            };
        }
        s
    }

    fn check(after: &Snapshot) {
        assert_only_sync_writes(
            &home(),
            after,
            &[(Path::new(".warden/claude-2"), Provider::Claude)],
            MARKS,
        );
    }

    #[test]
    fn the_instructions_and_marked_skill_copies_may_change() {
        check(&with(
            home(),
            &[
                (
                    ".warden/claude-2/CLAUDE.md",
                    Some(Entry::File(b"block".to_vec())),
                ),
                (".warden/claude-2/skills/timelog", Some(Entry::Dir)),
                (
                    ".warden/claude-2/skills/timelog/.warden-copy",
                    Some(Entry::File(b"m".to_vec())),
                ),
                (
                    ".warden/claude-2/skills/timelog/SKILL.md",
                    Some(Entry::File(b"s".to_vec())),
                ),
            ],
        ));
        // A copy taken out, the marker with it, and a skills folder that goes.
        let mut before = home();
        before.insert(".warden/claude-2/skills/old".into(), Entry::Dir);
        before.insert(
            ".warden/claude-2/skills/old/.warden-copy".into(),
            Entry::File(b"m".to_vec()),
        );
        let after = with(
            before.clone(),
            &[
                (".warden/claude-2/skills/old", None),
                (".warden/claude-2/skills/old/.warden-copy", None),
            ],
        );
        assert_only_sync_writes(
            &before,
            &after,
            &[(Path::new(".warden/claude-2"), Provider::Claude)],
            MARKS,
        );
    }

    #[test]
    #[should_panic(
        expected = "rule broken: keeping the accounts in step with main wrote a login or settings file"
    )]
    fn a_settings_file_is_caught() {
        check(&with(
            home(),
            &[(
                ".warden/claude-2/settings.json",
                Some(Entry::File(b"{\"x\":1}".to_vec())),
            )],
        ));
    }

    #[test]
    #[should_panic(
        expected = "rule broken: keeping the accounts in step with main wrote a login or settings file"
    )]
    fn a_login_file_is_caught() {
        check(&with(
            home(),
            &[(".warden/claude-2/.credentials.json", None)],
        ));
    }

    #[test]
    #[should_panic(expected = "wrote in main's folder")]
    fn main_s_folder_is_caught() {
        check(&with(
            home(),
            &[(".claude/CLAUDE.md", Some(Entry::File(b"changed".to_vec())))],
        ));
    }

    #[test]
    #[should_panic(expected = "wrote in the Codex app's folder")]
    fn the_codex_app_s_folder_is_caught() {
        check(&with(home(), &[(".codex/skills", Some(Entry::Dir))]));
    }

    #[test]
    #[should_panic(expected = "neither its instructions nor a marked skill copy")]
    fn the_account_s_own_skill_is_caught() {
        check(&with(
            home(),
            &[(
                ".warden/claude-2/skills/own/SKILL.md",
                Some(Entry::File(b"x".to_vec())),
            )],
        ));
    }

    #[test]
    #[should_panic(expected = "replaced or changed the link")]
    fn a_link_replaced_is_caught() {
        check(&with(
            home(),
            &[(".warden/claude-2/skills/linked", Some(Entry::Dir))],
        ));
    }

    #[test]
    #[should_panic(expected = "wrote outside a Warden account's folder: elsewhere")]
    fn a_write_through_a_link_is_caught() {
        check(&with(
            home(),
            &[("elsewhere/x.md", Some(Entry::File(b"y".to_vec())))],
        ));
    }

    /// A home whose Warden account has no skills folder yet.
    fn bare() -> Snapshot {
        let mut s = home();
        s.retain(|p, _| !p.starts_with(".warden/claude-2/skills"));
        s
    }

    #[test]
    fn a_skills_folder_warden_makes_may_come_and_go_with_its_marker() {
        let made = with(
            bare(),
            &[
                (".warden/claude-2/skills", Some(Entry::Dir)),
                (
                    ".warden/claude-2/skills/.warden-folder",
                    Some(Entry::File(b"f".to_vec())),
                ),
                (".warden/claude-2/skills/timelog", Some(Entry::Dir)),
                (
                    ".warden/claude-2/skills/timelog/.warden-copy",
                    Some(Entry::File(b"m".to_vec())),
                ),
            ],
        );
        let accounts = [(Path::new(".warden/claude-2"), Provider::Claude)];
        assert_only_sync_writes(&bare(), &made, &accounts, MARKS);
        assert_only_sync_writes(&made, &bare(), &accounts, MARKS);
    }

    #[test]
    #[should_panic(expected = "neither its instructions nor a marked skill copy")]
    fn a_marker_added_while_overwriting_an_unmarked_skill_is_caught() {
        check(&with(
            home(),
            &[
                (
                    ".warden/claude-2/skills/own/.warden-copy",
                    Some(Entry::File(b"m".to_vec())),
                ),
                (
                    ".warden/claude-2/skills/own/SKILL.md",
                    Some(Entry::File(b"main's".to_vec())),
                ),
            ],
        ));
    }

    #[test]
    #[should_panic(expected = "neither its instructions nor a marked skill copy: .warden")]
    fn the_other_provider_s_instructions_file_is_caught() {
        // A Claude account reads CLAUDE.md: an AGENTS.md written in it is not its instructions.
        check(&with(
            home(),
            &[(
                ".warden/claude-2/AGENTS.md",
                Some(Entry::File(b"block".to_vec())),
            )],
        ));
    }

    #[test]
    fn a_codex_account_s_instructions_are_its_agents_md() {
        let after = with(
            home(),
            &[(
                ".warden/claude-2/AGENTS.md",
                Some(Entry::File(b"block".to_vec())),
            )],
        );
        assert_only_sync_writes(
            &home(),
            &after,
            &[(Path::new(".warden/claude-2"), Provider::Codex)],
            MARKS,
        );
    }

    #[test]
    #[should_panic(expected = "made a skills folder that is not a folder carrying Warden's marker")]
    fn a_skills_folder_made_without_the_marker_is_caught() {
        let made = with(
            bare(),
            &[
                (".warden/claude-2/skills", Some(Entry::Dir)),
                (".warden/claude-2/skills/timelog", Some(Entry::Dir)),
                (
                    ".warden/claude-2/skills/timelog/.warden-copy",
                    Some(Entry::File(b"m".to_vec())),
                ),
            ],
        );
        assert_only_sync_writes(
            &bare(),
            &made,
            &[(Path::new(".warden/claude-2"), Provider::Claude)],
            MARKS,
        );
    }

    #[test]
    #[should_panic(expected = "made a skills folder that is not a folder carrying Warden's marker")]
    fn a_skills_file_made_is_caught() {
        let made = with(
            bare(),
            &[(".warden/claude-2/skills", Some(Entry::File(b"x".to_vec())))],
        );
        assert_only_sync_writes(
            &bare(),
            &made,
            &[(Path::new(".warden/claude-2"), Provider::Claude)],
            MARKS,
        );
    }

    #[test]
    #[should_panic(expected = "removed or replaced a skills folder Warden did not make")]
    fn a_skills_folder_of_the_account_s_own_removed_is_caught() {
        let mut before = bare();
        before.insert(".warden/claude-2/skills".into(), Entry::Dir);
        assert_only_sync_writes(
            &before,
            &bare(),
            &[(Path::new(".warden/claude-2"), Provider::Claude)],
            MARKS,
        );
    }

    #[test]
    #[should_panic(expected = "claimed a skills folder of the account's own with a marker")]
    fn a_folder_marker_planted_in_the_account_s_own_skills_folder_is_caught() {
        check(&with(
            home(),
            &[(
                ".warden/claude-2/skills/.warden-folder",
                Some(Entry::File(b"f".to_vec())),
            )],
        ));
    }

    #[test]
    fn a_snapshot_records_links_without_following_them() {
        let root =
            std::env::temp_dir().join(format!("warden-rules-snapshot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a")).expect("mkdir");
        std::fs::write(root.join("a/f.txt"), "f").expect("write");
        let s = snapshot(&root);
        assert_eq!(s.get(Path::new("a")), Some(&Entry::Dir));
        assert_eq!(
            s.get(&Path::new("a").join("f.txt")),
            Some(&Entry::File(b"f".to_vec()))
        );
        #[cfg(windows)]
        if std::os::windows::fs::symlink_dir(root.join("a"), root.join("l")).is_ok() {
            let s = snapshot(&root);
            assert!(matches!(s.get(Path::new("l")), Some(Entry::Link(_))));
            assert!(!s.contains_key(&Path::new("l").join("f.txt")));
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
