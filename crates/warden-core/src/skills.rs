//! The user's own skills as the Overview's Skills widget lists them: each one's slash name (its folder's name, as
//! Claude Code takes it), one line of what it is, and its whole description.
//!
//! The line is the `short-description` under `metadata` in the skill's `SKILL.md`, as Codex's own skills have it, else
//! the first sentence of its description, else of its text. Only main's own skills are listed, never the ones the
//! Claude app keeps itself, hidden ones, or ones the user cannot start (`user-invocable: false`). They are only read,
//! never through a link, as when Warden keeps the accounts in step ([`crate::in_step`]).

use crate::detect::Env;
use crate::in_step::{
    Key, MAX_TEXT, SKILL_MD, between, first_paragraph, hold_main, main_skills, one_line,
    open_entry, plain_key, read_entry, scalar,
};
use serde::Serialize;

/// The most skills listed, and the longest texts kept of each, in characters.
const MAX_SKILLS: usize = 100;
const MAX_LINE: usize = 120;
const MAX_DESCRIPTION: usize = 600;

/// One of the user's own skills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    /// Its slash name, without the slash.
    pub name: String,
    /// One line of what it is; empty when its `SKILL.md` says nothing Warden can read.
    pub line: String,
    /// Its whole description.
    pub description: String,
}

/// Main's own skills, by name. Empty while main's folder cannot be read.
pub fn own_skills(env: &Env) -> Vec<Skill> {
    let Ok(Some((main, _held))) = hold_main(env) else {
        return Vec::new();
    };
    // Holds main's skills folder open until all are read.
    let found = main_skills(&main);
    found
        .copy
        .iter()
        .filter_map(|(name, folder)| {
            between("found");
            // The skill's own folder too, checked again: it cannot be swapped for a link while its text is read.
            let _held = open_entry(folder, true).ok()?;
            between("reading");
            let bytes = read_entry(&folder.join(SKILL_MD), MAX_TEXT).ok()??;
            skill(name.clone(), &String::from_utf8_lossy(&bytes))
        })
        .take(MAX_SKILLS)
        .collect()
}

/// A skill as its `SKILL.md`'s text describes it; `None` for one the user cannot start.
fn skill(name: String, text: &str) -> Option<Skill> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    let fence = |l: &&str| l.trim_end() == "---";
    let end = lines
        .first()
        .filter(|l| fence(l))
        .and_then(|_| lines.iter().skip(1).position(fence));
    let (front, body) = match end {
        Some(n) => (&lines[1..=n], &lines[n + 2..]),
        None => (&lines[..0], &lines[..]),
    };
    if value(front, "user-invocable").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
        return None;
    }
    let short = nested(front, "metadata", "short-description");
    let description = value(front, "description")
        .or_else(|| first_paragraph(&body.join("\n")).ok())
        .unwrap_or_default();
    let line = short.unwrap_or_else(|| first_sentence(&description));
    Some(Skill {
        name,
        line: cut(line.strip_suffix('.').unwrap_or(&line), MAX_LINE),
        description: cut(&description, MAX_DESCRIPTION),
    })
}

/// The lines indented below line `at`.
fn below<'a>(lines: &[&'a str], at: usize) -> Vec<&'a str> {
    lines[at + 1..]
        .iter()
        .take_while(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
        .copied()
        .collect()
}

/// A top-level key's text in a frontmatter. A value in a form [`scalar`] does not read (a colon in plain text, say,
/// which Claude Code takes all the same) is its line as written.
fn value(front: &[&str], key: &str) -> Option<String> {
    let at = front
        .iter()
        .position(|l| plain_key(l).is_some_and(|(k, _)| k == key))?;
    let (_, value) = plain_key(front[at])?;
    let text = match scalar(key, value, &below(front, at), at, 0) {
        Ok(Key::Set(text)) => text,
        Ok(Key::Missing | Key::Empty(_)) => return None,
        Err(_) => one_line(value).trim_matches(['"', '\'']).to_owned(),
    };
    (!text.is_empty()).then_some(text)
}

/// The text of `key` in the mapping below the top-level key `parent`.
fn nested(front: &[&str], parent: &str, key: &str) -> Option<String> {
    let at = front
        .iter()
        .position(|l| plain_key(l).is_some_and(|(k, _)| k == parent))?;
    let inner = below(front, at);
    let indent = inner
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())?;
    // Deeper lines keep the rest of their indentation, so only the mapping's own keys are at the top.
    let inner: Vec<&str> = inner
        .iter()
        .map(|l| l.get(indent..).unwrap_or(""))
        .collect();
    value(&inner, key)
}

/// The first sentence of a text: up to a full stop, question or exclamation mark before a space.
fn first_sentence(text: &str) -> String {
    let end = text
        .char_indices()
        .find(|&(i, c)| ".!?".contains(c) && text[i + 1..].starts_with(' '))
        .map_or(text.len(), |(i, _)| i + 1);
    text[..end].to_owned()
}

/// A text without control characters, at most `max` characters, cut at a word.
pub fn cut(text: &str, max: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text;
    };
    let end = text[..end].rfind(' ').unwrap_or(end);
    format!(
        "{}…",
        text[..end].trim_end_matches([' ', ',', '.', ';', ':', '-'])
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::in_step::BETWEEN;
    use crate::testdir::Dir;
    use std::path::Path;

    fn read(text: &str) -> Skill {
        skill("take".into(), text).expect("listed")
    }

    #[test]
    fn the_short_description_is_the_line() {
        let s = read(
            "---\nname: take\ndescription: Take a work item. Use when asked.\nmetadata:\n  author: someone\n  short-description: From analysis to pull request\n---\n# Take\n",
        );
        assert_eq!(s.line, "From analysis to pull request");
        assert_eq!(s.description, "Take a work item. Use when asked.");
    }

    #[test]
    fn without_one_the_first_sentence_is() {
        let s = read("---\ndescription: Log v1.2 of your day. Use for time.\n---\nText\n");
        assert_eq!(s.line, "Log v1.2 of your day");
        // No description: the first paragraph, as Claude Code takes it.
        assert_eq!(
            read("\nDeploys the site.\nSlowly.\n\nMore").line,
            "Deploys the site"
        );
        assert_eq!(read("---\nname: x\n---\nShips it! Now.").line, "Ships it!");
        // Nothing to say, but still a skill of the user's.
        assert_eq!(read("").line, "");
    }

    #[test]
    fn a_description_in_any_form_is_read() {
        assert_eq!(
            read("---\ndescription: \"Say \\\"hi\\\". Now.\"\n---\n").line,
            "Say \"hi\""
        );
        assert_eq!(
            read("---\ndescription: >\n  Folded\n  text. More.\n---\n").line,
            "Folded text"
        );
        // Not YAML, but Claude Code takes it.
        assert_eq!(
            read("---\ndescription: Two stops: before and after\n---\n").line,
            "Two stops: before and after"
        );
        assert_eq!(
            read("\u{feff}---\r\ndescription: Windows lines\r\n---\r\n").line,
            "Windows lines"
        );
    }

    #[test]
    fn long_texts_are_cut_at_a_word() {
        let s = read(&format!("---\ndescription: {}\n---\n", "word ".repeat(300)));
        assert!(s.line.ends_with("word…") && s.line.chars().count() <= MAX_LINE + 1);
        assert!(s.description.chars().count() <= MAX_DESCRIPTION + 1);
    }

    #[test]
    fn only_the_users_own_skills_are_listed() {
        let dir = Dir::new("own-skills");
        let env = Env {
            home: Some(dir.path().to_owned()),
            ..Default::default()
        };
        assert_eq!(own_skills(&env), []);
        let skills = dir.path().join(".claude/skills");
        let add = |at: &str, text: &str| {
            let folder = skills.join(at);
            std::fs::create_dir_all(&folder).expect("skill");
            std::fs::write(folder.join("SKILL.md"), text).expect("text");
        };
        add("timelog", "---\ndescription: Log your day.\n---\n");
        add("deploy", "---\ndescription: Ship it.\n---\n");
        add("synced/docs", "---\ndescription: The app's own.\n---\n");
        add(".trash/old", "---\ndescription: Hidden.\n---\n");
        add(
            "helper",
            "---\ndescription: Only Claude's.\nuser-invocable: false\n---\n",
        );
        std::fs::create_dir_all(skills.join("empty")).expect("no SKILL.md");
        let names: Vec<String> = own_skills(&env).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["deploy", "timelog"]);
        // Never through a link.
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).expect("elsewhere");
        std::fs::write(elsewhere.join("SKILL.md"), "Linked.").expect("text");
        junction::create::<&Path, &Path>(&elsewhere, &skills.join("linked")).expect("junction");
        assert_eq!(own_skills(&env).len(), 2);
    }

    #[test]
    fn a_skill_swapped_for_a_link_is_never_read_through_it() {
        for (at, listed) in [("found", 0), ("reading", 1)] {
            let dir = Dir::new("swapped-skill");
            let env = Env {
                home: Some(dir.path().to_owned()),
                ..Default::default()
            };
            let folder = dir.path().join(".claude/skills/take");
            let elsewhere = dir.path().join("elsewhere");
            for (folder, text) in [(&folder, "The user's."), (&elsewhere, "Somebody else's.")] {
                std::fs::create_dir_all(folder).expect("folder");
                std::fs::write(folder.join("SKILL.md"), text).expect("text");
            }
            let aside = dir.path().join("aside");
            BETWEEN.with(|b| {
                *b.borrow_mut() = Some(Box::new(move |point| {
                    if point != at {
                        return;
                    }
                    let moved = std::fs::rename(&folder, &aside);
                    // Held while it is read: nobody can move it.
                    assert_eq!(moved.is_ok(), at == "found", "{moved:?}");
                    if moved.is_ok() {
                        junction::create::<&Path, &Path>(&elsewhere, &folder).expect("junction");
                    }
                }));
            });
            let skills = own_skills(&env);
            BETWEEN.with(|b| *b.borrow_mut() = None);
            assert_eq!(skills.len(), listed, "{at}: {skills:?}");
            assert!(skills.iter().all(|s| s.line == "The user's"), "{skills:?}");
        }
    }
}
