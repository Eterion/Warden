//! Rule: the status hook's prompts and tool inputs are never kept.
//!
//! Put [`canary_text`] in an event's prompt and tool input, and in every detail of a turn's background tasks
//! ([`background_tasks`]), send the events, then pass everything Warden gives back or writes (API responses, the log,
//! saved files) to [`assert_not_kept`].

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// A made-up prompt or tool input with a random marker, so it never matches real data.
pub fn canary_text(tag: &str) -> String {
    let mut h = RandomState::new().build_hasher();
    h.write(tag.as_bytes());
    format!("private {tag} canary {:016x}", h.finish())
}

/// Panics if `haystack` holds the canary's marker (the random part), whole or cut down to its first 8 digits.
///
/// `place` names where the text came from ("GET /api/state", "server log"), for the failure message.
pub fn assert_not_kept(place: &str, haystack: &str, canary: &str) {
    let marker = canary.rsplit(' ').next().unwrap_or(canary);
    let piece: String = marker.chars().take(8).collect();
    assert!(
        !haystack.contains(&piece),
        "rule broken: a prompt or tool input from the status hook appears in {place}"
    );
}

/// Claude's `background_tasks` as a turn's end (`Stop`) lists them, with `canary` in every detail of every task (its
/// id, description, command, agent type, server, tool and name) and as the type of one: only how many still run of
/// each type may be kept. Running: a shell, a subagent, an MCP task and the task of the canary's type; finished: a
/// monitor.
pub fn background_tasks(canary: &str) -> serde_json::Value {
    let task = |kind: &str, status: &str| {
        serde_json::json!({
            "id": canary,
            "type": kind,
            "status": status,
            "description": canary,
            "command": canary,
            "agent_type": canary,
            "server": canary,
            "tool": canary,
            "name": canary,
        })
    };
    serde_json::json!([
        task("shell", "running"),
        task("subagent", "running"),
        task("MCP task", "running"),
        task(canary, "running"),
        task("monitor", "completed"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_passes() {
        let canary = canary_text("prompt");
        assert_not_kept("state", r#"{"doing":"Running commands"}"#, &canary);
    }

    #[test]
    #[should_panic(expected = "rule broken: a prompt or tool input")]
    fn a_kept_prompt_is_caught() {
        let canary = canary_text("prompt");
        assert_not_kept("state", &format!(r#"{{"doing":"{canary}"}}"#), &canary);
    }

    #[test]
    #[should_panic(expected = "rule broken: a prompt or tool input")]
    fn a_shortened_one_is_caught() {
        let canary = canary_text("tool input");
        let marker = canary.rsplit(' ').next().expect("marker");
        assert_not_kept("log", &format!("ran {}…", &marker[..10]), &canary);
    }

    #[test]
    fn counts_of_background_tasks_pass() {
        let canary = canary_text("background task");
        assert_not_kept(
            "state",
            r#"{"doing":"Background: 1 shell, 1 subagent, 1 MCP task, 1 other task","background":{"shell":1,"subagent":1,"mcpTask":1,"other":1}}"#,
            &canary,
        );
    }

    #[test]
    fn every_detail_of_every_task_carries_the_canary() {
        let canary = canary_text("background task");
        let tasks = background_tasks(&canary);
        let list = tasks.as_array().expect("a list");
        for task in list {
            for field in [
                "id",
                "description",
                "command",
                "agent_type",
                "server",
                "tool",
                "name",
            ] {
                assert_eq!(task[field], canary.as_str(), "{field}");
            }
        }
        assert!(list.iter().any(|t| t["type"] == canary.as_str()));
    }

    #[test]
    #[should_panic(expected = "rule broken: a prompt or tool input")]
    fn a_kept_task_description_is_caught() {
        let canary = canary_text("background task");
        let tasks = background_tasks(&canary);
        let kept = serde_json::json!({ "background": [{ "type": "shell", "description": tasks[0]["description"] }] });
        assert_not_kept("what the hook sent", &kept.to_string(), &canary);
    }

    #[test]
    #[should_panic(expected = "rule broken: a prompt or tool input")]
    fn a_kept_task_type_is_caught() {
        let canary = canary_text("background task");
        let kept = format!("Background: 1 {canary}");
        assert_not_kept("GET /api/state", &kept, &canary);
    }
}
