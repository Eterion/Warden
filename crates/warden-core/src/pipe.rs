//! The per-user connection between the hooks and the core: a named pipe only the current Windows user can open.
//!
//! The core creates the pipe with a security descriptor that lets only the user it runs as connect (no one else, and
//! no one else can add an instance of it), under a name made fresh on every start, and writes that name and its own
//! process id to [`CONNECTION_FILE`] in its data folder (in the user's profile, which other users cannot read). The
//! hook's `warden event` reads that file, connects, checks that the process at the other end is the one the file
//! names (so a pipe someone else made under the same name later is never sent anything), and sends one
//! [`Message`]: the account and the hook event, cut down to [`HookEvent`]'s fields. The core answers with one byte
//! once it has taken the event, so `warden.exe` (whose parent chain leads to the session's CLI) is still running while
//! the core looks at it. Nothing is listening on a network port.
//!
//! The fields kept are the shared contract with the sessions code: the hook event's name, the session id, the working
//! folder, the transcript path (a path only; the file is never sent), tool names, subagent ids and types, the
//! notification kind, and at a Claude turn's end how many background tasks still run, by type ([`Background`]).
//! Prompts, tool inputs, tool outputs, messages and every detail of a background task (its id, description, command,
//! agent type, server, tool and name) never leave the hook: they are skipped while `warden event` parses its input, and
//! the core refuses a message with any other field.

use serde::de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The file in the data folder naming the core's pipe and the core's process id, while it runs.
pub const CONNECTION_FILE: &str = "pipe.json";
/// The largest message the core reads.
pub const MAX_MESSAGE: u64 = 64 * 1024;
/// The most of a hook's input `warden event` reads (a huge tool input is skipped as it is read, never kept).
pub const MAX_HOOK_INPUT: u64 = 64 * 1024 * 1024;
/// How long `warden event` waits for the core, all told, before giving up (and exiting 0 all the same).
pub const SEND_TIMEOUT: Duration = Duration::from_secs(1);
/// The longest id or name kept (session ids, tool and subagent names and types, the event's name).
const MAX_NAME: usize = 200;
/// The longest path kept (the working folder, the transcript path).
const MAX_PATH: usize = 1024;

/// A hook event as it travels to the core: only these fields, each as the CLI sent it (trimmed to a sane length), the
/// background tasks counted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookEvent {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "parent_id"
    )]
    pub parent_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_event_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// A path only: the transcript itself is never read by the hook nor sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    /// Claude's `Notification` kind (`permission_prompt`, `idle_prompt`, ...), never its message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_type: Option<String>,
    /// At a Claude turn's end (`Stop`): how many of its `background_tasks` still run, by type. Nothing else of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

/// How many background tasks of each type a Claude session has running at its turn's end: the tasks Claude Code lists
/// as `running`, never a task's id, description, command, agent type, server, tool or name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Background {
    #[serde(default)]
    pub shell: u32,
    #[serde(default)]
    pub subagent: u32,
    #[serde(default)]
    pub monitor: u32,
    #[serde(default)]
    pub workflow: u32,
    #[serde(default)]
    pub teammate: u32,
    #[serde(default)]
    pub cloud_session: u32,
    #[serde(default)]
    pub mcp_task: u32,
    /// A type of task this Warden does not know: counted, never named.
    #[serde(default)]
    pub other: u32,
}

impl Background {
    /// Whether nothing runs.
    pub fn is_empty(&self) -> bool {
        *self == Background::default()
    }

    /// Counts one running task of Claude Code's type `kind` (`shell`, `subagent`, `cloud session`, `MCP task`, ...).
    fn count(&mut self, kind: &str) {
        let key: String = kind
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let n = match key.as_str() {
            "shell" => &mut self.shell,
            "subagent" => &mut self.subagent,
            "monitor" => &mut self.monitor,
            "workflow" => &mut self.workflow,
            "teammate" => &mut self.teammate,
            "cloudsession" => &mut self.cloud_session,
            "mcptask" => &mut self.mcp_task,
            _ => &mut self.other,
        };
        *n = n.saturating_add(1);
    }
}

/// Only these session ids may be put in a delegation command or accepted as a parent link.
pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn parent_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(d)?;
    Ok(value.and_then(|v| {
        v.as_str()
            .filter(|s| valid_session_id(s))
            .map(str::to_owned)
    }))
}

/// The same fields read from a hook's raw input, where every other field (the prompt, the tool input and output,
/// messages) is skipped by the parser without being kept.
#[derive(Deserialize)]
struct RawHook {
    hook_event_name: Option<serde_json::Value>,
    session_id: Option<serde_json::Value>,
    cwd: Option<serde_json::Value>,
    transcript_path: Option<serde_json::Value>,
    tool_name: Option<serde_json::Value>,
    agent_id: Option<serde_json::Value>,
    agent_type: Option<serde_json::Value>,
    notification_type: Option<serde_json::Value>,
    #[serde(default)]
    background_tasks: RunningTasks,
}

/// Claude's `background_tasks`, read only for each task's `type` and `status`: every other field of a task is skipped
/// unread. Anything but a list counts nothing.
#[derive(Default)]
struct RunningTasks(Option<Background>);

impl<'de> Deserialize<'de> for RunningTasks {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(TasksVisitor).map(RunningTasks)
    }
}

struct TasksVisitor;

impl<'de> Visitor<'de> for TasksVisitor {
    type Value = Option<Background>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of background tasks")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut counts = Background::default();
        while let Some(task) = seq.next_element::<Task>()? {
            // A running task whose type cannot be read still runs.
            if task.running {
                counts.count(task.kind.as_deref().unwrap_or_default());
            }
        }
        Ok(Some(counts))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        skip_map(map).map(|()| None)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
}

/// One background task as far as Warden reads it: its type, and whether its status is `running`.
#[derive(Default)]
struct Task {
    kind: Option<String>,
    running: bool,
}

impl<'de> Deserialize<'de> for Task {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(TaskVisitor)
    }
}

struct TaskVisitor;

impl<'de> Visitor<'de> for TaskVisitor {
    type Value = Task;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a background task")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Task, A::Error> {
        let mut task = Task::default();
        while let Some(key) = map.next_key::<Key>()? {
            match key {
                Key::Type => task.kind = map.next_value::<Text>()?.0,
                Key::Status => {
                    task.running = map.next_value::<Text>()?.0.as_deref() == Some("running")
                }
                Key::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(task)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Task, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Task::default())
    }

    fn visit_unit<E: de::Error>(self) -> Result<Task, E> {
        Ok(Task::default())
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Task, E> {
        Ok(Task::default())
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Task, E> {
        Ok(Task::default())
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Task, E> {
        Ok(Task::default())
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Task, E> {
        Ok(Task::default())
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<Task, E> {
        Ok(Task::default())
    }
}

/// A task's field name: only `type` and `status` are read; any other is skipped with its value.
enum Key {
    Type,
    Status,
    Other,
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct KeyVisitor;
        impl Visitor<'_> for KeyVisitor {
            type Value = Key;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a field name")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Key, E> {
                Ok(match v {
                    "type" => Key::Type,
                    "status" => Key::Status,
                    _ => Key::Other,
                })
            }
        }
        d.deserialize_identifier(KeyVisitor)
    }
}

/// A short string value (a task's type or status), or `None` for anything else, which is skipped.
struct Text(Option<String>);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct TextVisitor;
        impl<'de> Visitor<'de> for TextVisitor {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Text, E> {
                Ok(Text((v.len() <= MAX_NAME).then(|| v.to_owned())))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Text, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Text(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Text, A::Error> {
                skip_map(map).map(|()| Text(None))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Text, E> {
                Ok(Text(None))
            }
        }
        d.deserialize_any(TextVisitor)
    }
}

fn skip_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// A string field, without control characters, cut to `max` characters; anything else is dropped.
fn text(v: Option<serde_json::Value>, max: usize) -> Option<String> {
    let s: String = v?
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

impl HookEvent {
    /// Reads a hook's input (the JSON the CLI writes to the hook's standard input) and keeps only the contract's
    /// fields. `None` for input that is not a JSON object.
    pub fn from_hook_input(input: impl Read) -> Option<HookEvent> {
        let reader = io::BufReader::new(input.take(MAX_HOOK_INPUT));
        let raw: RawHook = serde_json::from_reader(reader).ok()?;
        let hook_event_name = text(raw.hook_event_name, MAX_NAME);
        // The background tasks only at a turn's end (a subagent's stop lists its parent's, with itself still running).
        let stop = hook_event_name.as_deref() == Some("Stop");
        Some(HookEvent {
            // This field comes only from warden event's environment, never from the CLI's raw input.
            parent_session_id: None,
            session_id: text(raw.session_id, MAX_NAME),
            cwd: text(raw.cwd, MAX_PATH),
            transcript_path: text(raw.transcript_path, MAX_PATH),
            tool_name: text(raw.tool_name, MAX_NAME),
            agent_id: text(raw.agent_id, MAX_NAME),
            agent_type: text(raw.agent_type, MAX_NAME),
            notification_type: text(raw.notification_type, MAX_NAME),
            background: raw.background_tasks.0.filter(|_| stop),
            hook_event_name,
        })
    }
}

/// One message from a hook to the core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// The account whose hook sent it (`--account`).
    pub account: String,
    pub event: HookEvent,
}

impl Message {
    /// Reads one message as the core receives it: a JSON line of at most [`MAX_MESSAGE`] bytes, with exactly the
    /// fields above. `Err` for anything else.
    pub fn read(from: impl Read) -> Result<Message, String> {
        let mut line = Vec::new();
        for b in io::BufReader::new(from.take(MAX_MESSAGE)).bytes() {
            match b {
                Ok(b'\n') => break,
                Ok(b) => line.push(b),
                Err(_) => return Err("the message could not be read".into()),
            }
        }
        serde_json::from_slice(&line).map_err(|_| "not a hook message".to_owned())
    }

    /// The message as it is sent: one JSON line.
    pub fn to_line(&self) -> Vec<u8> {
        let mut line = serde_json::to_vec(self).unwrap_or_default();
        line.push(b'\n');
        line
    }
}

/// What [`CONNECTION_FILE`] holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    /// The pipe's full name, `\\.\pipe\warden-...`.
    pub pipe: String,
    /// The core's process id: the process at the other end of the pipe must be this one.
    pub pid: u32,
}

impl ConnectionInfo {
    pub fn load(data_dir: &Path) -> Option<ConnectionInfo> {
        let bytes = std::fs::read(data_dir.join(CONNECTION_FILE)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

/// The security descriptor (in Windows' string form) that lets only `user_sid` use the pipe: a protected DACL with
/// one entry, so nothing is inherited and nobody else (not even another user's process asking for read access, nor
/// one wanting to add an instance of the pipe) gets in.
pub fn user_only_sddl(user_sid: &str) -> String {
    format!("D:P(A;;GA;;;{user_sid})")
}

/// A fresh pipe name: the core's process id and 64 random bits, so it is never one a stale or squatted pipe has.
fn fresh_name() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    format!(
        r"\\.\pipe\warden-{}-{:016x}",
        std::process::id(),
        h.finish()
    )
}

#[cfg(windows)]
mod imp {
    use super::*;
    use interprocess::ConnectWaitMode;
    use interprocess::os::windows::named_pipe::{
        DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode,
    };
    use interprocess::os::windows::security_descriptor::SecurityDescriptor;
    use std::io::Write;

    type Stream = DuplexPipeStream<pipe_mode::Bytes>;

    /// The core's end: the pipe, and the connection file naming it (taken away when the listener goes).
    pub struct Listener {
        listener: PipeListener<pipe_mode::Bytes, pipe_mode::Bytes>,
        pipe: String,
        file: PathBuf,
    }

    /// One hook's connection, as the core sees it.
    pub struct Connection {
        stream: Stream,
    }

    impl Listener {
        /// Creates the pipe for `user_sid` alone and writes the connection file into `data_dir`. The first
        /// instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so this fails rather than share a name someone
        /// else made first.
        pub fn create(data_dir: &Path, user_sid: &str) -> io::Result<Listener> {
            let sddl = widestring::U16CString::from_str(user_only_sddl(user_sid))
                .map_err(io::Error::other)?;
            let sd = SecurityDescriptor::deserialize(&sddl)?;
            let pipe = fresh_name();
            let listener = PipeListenerOptions::new()
                .path(pipe.as_str())
                .security_descriptor(Some(sd))
                .create_duplex::<pipe_mode::Bytes>()?;
            let file = data_dir.join(CONNECTION_FILE);
            let info = ConnectionInfo {
                pipe: pipe.clone(),
                pid: std::process::id(),
            };
            crate::store::write_atomic(
                &file,
                &serde_json::to_vec(&info).map_err(io::Error::other)?,
            )?;
            Ok(Listener {
                listener,
                pipe,
                file,
            })
        }

        /// Waits for the next hook to connect.
        pub fn accept(&self) -> io::Result<Connection> {
            self.listener.accept().map(|stream| Connection { stream })
        }

        /// Connects once and hangs up, so a thread waiting in [`accept`](Self::accept) returns (to stop).
        pub fn wake(&self) {
            let _ = Stream::connect_by_path_with_wait_mode(
                self.pipe.as_str(),
                ConnectWaitMode::Timeout(Duration::from_millis(200)),
            );
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // Only our own file: a newer core may have written its own since.
            if ConnectionInfo::load(self.file.parent().unwrap_or(Path::new(".")))
                .is_some_and(|i| i.pipe == self.pipe)
            {
                let _ = std::fs::remove_file(&self.file);
            }
        }
    }

    impl Connection {
        /// The process id of the program that connected (the hook's `warden.exe`), as Windows reports it.
        pub fn client_pid(&self) -> Option<u32> {
            self.stream.client_process_id().ok()
        }

        /// Reads the hook's message.
        pub fn read(&mut self) -> Result<Message, String> {
            Message::read(&mut self.stream)
        }

        /// Tells the hook its message was taken, so it can exit.
        pub fn answer(mut self) {
            let _ = self.stream.write_all(b"1");
            let _ = self.stream.flush();
        }
    }

    /// Sends one message to the core whose connection file is in `data_dir`, and waits for its answer. Fails when
    /// no core runs there, or the process at the other end is not the one the file names.
    pub fn send(data_dir: &Path, message: &Message) -> io::Result<()> {
        let info = ConnectionInfo::load(data_dir)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Warden is not running"))?;
        let mut stream = Stream::connect_by_path_with_wait_mode(
            info.pipe.as_str(),
            ConnectWaitMode::Timeout(SEND_TIMEOUT),
        )?;
        if stream.server_process_id()? != info.pid {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the pipe is not Warden's",
            ));
        }
        stream.write_all(&message.to_line())?;
        stream.flush()?;
        let mut answer = [0_u8; 1];
        stream.read_exact(&mut answer)?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Warden's pipe is Windows only",
        ))
    }

    pub struct Listener;
    pub struct Connection;

    impl Listener {
        pub fn create(_data_dir: &Path, _user_sid: &str) -> io::Result<Listener> {
            unsupported()
        }
        pub fn accept(&self) -> io::Result<Connection> {
            unsupported()
        }
        pub fn wake(&self) {}
    }

    impl Connection {
        pub fn client_pid(&self) -> Option<u32> {
            None
        }
        pub fn read(&mut self) -> Result<Message, String> {
            Err("unsupported".into())
        }
        pub fn answer(self) {}
    }

    pub fn send(_data_dir: &Path, _message: &Message) -> io::Result<()> {
        unsupported()
    }
}

pub use imp::{Connection, Listener, send};

/// Sends a message on a thread of its own and gives up after [`SEND_TIMEOUT`], however the core behaves. What
/// `warden event` does; tests use it too.
pub fn send_with_timeout(data_dir: &Path, message: Message) -> io::Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = data_dir.to_owned();
    std::thread::spawn(move || {
        let _ = tx.send(send(&dir, &message));
    });
    rx.recv_timeout(SEND_TIMEOUT).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Warden did not answer",
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_contracts_fields_are_kept_from_a_hook_input() {
        let input = serde_json::json!({
            "session_id": "s1",
            "hook_event_name": "PreToolUse",
            "cwd": "%USERPROFILE%/work/shop",
            "transcript_path": "%USERPROFILE%/work/t.jsonl",
            "tool_name": "Bash",
            "tool_input": { "command": "secret" },
            "prompt": "secret prompt",
            "tool_response": "secret output",
            "message": "secret message",
            "last_assistant_message": "secret reply",
            "agent_id": "a1",
            "agent_type": "Explore",
            "notification_type": "permission_prompt",
            "permission_mode": "default",
        })
        .to_string();
        let e = HookEvent::from_hook_input(input.as_bytes()).expect("an event");
        let sent = String::from_utf8(
            Message {
                account: "a1".into(),
                event: e.clone(),
            }
            .to_line(),
        )
        .expect("utf-8");
        assert!(!sent.contains("secret"), "{sent}");
        assert_eq!(e.session_id.as_deref(), Some("s1"));
        assert_eq!(
            e.transcript_path.as_deref(),
            Some("%USERPROFILE%/work/t.jsonl")
        );
        assert_eq!(e.notification_type.as_deref(), Some("permission_prompt"));
        assert_eq!(e.agent_type.as_deref(), Some("Explore"));
    }

    #[test]
    fn odd_values_are_dropped_or_cut_and_non_objects_refused() {
        let long = "x".repeat(5000);
        let input = serde_json::json!({ "session_id": 5, "tool_name": "Ba\u{7}sh", "cwd": long })
            .to_string();
        let e = HookEvent::from_hook_input(input.as_bytes()).expect("an event");
        assert_eq!(e.session_id, None);
        assert_eq!(e.tool_name.as_deref(), Some("Bash"));
        assert_eq!(e.cwd.map(|c| c.len()), Some(MAX_PATH));
        assert_eq!(HookEvent::from_hook_input(&b"[1]"[..]), None);
        assert_eq!(HookEvent::from_hook_input(&b"not json"[..]), None);
    }

    #[test]
    fn the_core_refuses_a_message_with_any_other_field() {
        let ok = br#"{"account":"a1","event":{"session_id":"s1","hook_event_name":"Stop"}}"#;
        assert_eq!(Message::read(&ok[..]).expect("a message").account, "a1");
        let extra = br#"{"account":"a1","event":{"session_id":"s1","prompt":"hi"}}"#;
        assert!(Message::read(&extra[..]).is_err());
        let top = br#"{"account":"a1","event":{},"tool_input":{}}"#;
        assert!(Message::read(&top[..]).is_err());
        // One line only: what follows the line break is not read.
        let two = b"{\"account\":\"a1\",\"event\":{}}\n{\"x\":1}";
        assert!(Message::read(&two[..]).is_ok());
    }

    #[test]
    fn only_a_valid_parent_id_is_accepted_and_raw_input_cannot_supply_it() {
        for id in ["", "bad id", "../x", "$(cmd)", "é", &"a".repeat(129)] {
            assert!(!valid_session_id(id));
            let wire =
                serde_json::json!({"account":"a1","event":{"parent_session_id":id}}).to_string();
            assert_eq!(
                Message::read(wire.as_bytes())
                    .expect("message")
                    .event
                    .parent_session_id,
                None
            );
        }
        for id in ["abc-123_X", &"a".repeat(128)] {
            assert!(valid_session_id(id));
            let wire =
                serde_json::json!({"account":"a1","event":{"parent_session_id":id}}).to_string();
            assert_eq!(
                Message::read(wire.as_bytes())
                    .expect("message")
                    .event
                    .parent_session_id
                    .as_deref(),
                Some(id)
            );
            let input = serde_json::json!({"parent_session_id":id}).to_string();
            assert_eq!(
                HookEvent::from_hook_input(input.as_bytes())
                    .expect("input")
                    .parent_session_id,
                None
            );
        }
    }

    #[test]
    fn a_stops_background_tasks_are_cut_down_to_counts_of_the_running_ones() {
        let input = serde_json::json!({
            "session_id": "s1",
            "hook_event_name": "Stop",
            "background_tasks": [
                { "id": "secret-id", "type": "shell", "status": "running", "description": "secret", "command": "secret" },
                { "id": "secret-id", "type": "subagent", "status": "running", "description": "secret", "agent_type": "secret" },
                { "type": "MCP task", "status": "running", "server": "secret", "tool": "secret", "name": "secret" },
                { "type": "cloud session", "status": "running" },
                { "type": "monitor", "status": "completed", "description": "secret" },
                { "type": "secret type", "status": "running" },
                { "type": { "nested": "secret" }, "status": "running" },
                "secret string",
                42,
                null,
            ],
            "session_crons": [{ "id": "secret", "prompt": "secret" }],
        })
        .to_string();
        let e = HookEvent::from_hook_input(input.as_bytes()).expect("an event");
        assert_eq!(
            e.background,
            Some(Background {
                shell: 1,
                subagent: 1,
                mcp_task: 1,
                cloud_session: 1,
                other: 2,
                ..Background::default()
            })
        );
        let sent = String::from_utf8(
            Message {
                account: "a1".into(),
                event: e,
            }
            .to_line(),
        )
        .expect("utf-8");
        assert!(!sent.contains("secret"), "{sent}");
        // The core reads it back as sent.
        assert!(Message::read(sent.as_bytes()).is_ok());

        // Not a list: nothing counted, and the event still goes.
        for odd in [
            serde_json::json!("x"),
            serde_json::json!({ "type": "shell" }),
            serde_json::json!(3),
        ] {
            let input = serde_json::json!({ "session_id": "s1", "hook_event_name": "Stop", "background_tasks": odd })
                .to_string();
            let e = HookEvent::from_hook_input(input.as_bytes()).expect("an event");
            assert_eq!(e.background, None);
        }
        // An empty list says nothing runs; none at all says nothing.
        let empty = br#"{"session_id":"s1","hook_event_name":"Stop","background_tasks":[]}"#;
        let e = HookEvent::from_hook_input(&empty[..]).expect("an event");
        assert_eq!(e.background, Some(Background::default()));
        let none = br#"{"session_id":"s1","hook_event_name":"Stop"}"#;
        assert_eq!(
            HookEvent::from_hook_input(&none[..])
                .expect("an event")
                .background,
            None
        );
        // A subagent's stop lists its parent's tasks: not kept.
        let sub = br#"{"session_id":"s1","hook_event_name":"SubagentStop","background_tasks":[{"type":"shell","status":"running"}]}"#;
        assert_eq!(
            HookEvent::from_hook_input(&sub[..])
                .expect("an event")
                .background,
            None
        );
    }

    #[test]
    fn the_core_refuses_background_counts_with_any_other_field() {
        let ok = br#"{"account":"a1","event":{"session_id":"s1","hook_event_name":"Stop","background":{"shell":2}}}"#;
        assert_eq!(
            Message::read(&ok[..]).expect("a message").event.background,
            Some(Background {
                shell: 2,
                ..Background::default()
            })
        );
        let extra = br#"{"account":"a1","event":{"session_id":"s1","background":{"shell":1,"description":"x"}}}"#;
        assert!(Message::read(&extra[..]).is_err());
        let named =
            br#"{"account":"a1","event":{"session_id":"s1","background":{"shell":"npm ci"}}}"#;
        assert!(Message::read(&named[..]).is_err());
        // A tool call's id is not kept, and not taken.
        let tool = br#"{"account":"a1","event":{"session_id":"s1","tool_use_id":"toolu_1"}}"#;
        assert!(Message::read(&tool[..]).is_err());
    }

    #[test]
    fn the_pipe_is_for_the_user_alone() {
        assert_eq!(
            user_only_sddl("S-1-5-21-1-2-3-1001"),
            "D:P(A;;GA;;;S-1-5-21-1-2-3-1001)"
        );
        let a = fresh_name();
        assert!(a.starts_with(r"\\.\pipe\warden-"));
        assert_ne!(a, fresh_name());
    }

    #[test]
    fn sending_with_no_core_fails_at_once() {
        let dir = crate::testdir::Dir::new("pipe-none");
        let started = std::time::Instant::now();
        let m = Message {
            account: "a1".into(),
            event: HookEvent::default(),
        };
        assert!(send_with_timeout(dir.path(), m.clone()).is_err());
        // A stale file naming a pipe that is gone.
        std::fs::write(
            dir.path().join(CONNECTION_FILE),
            r#"{"pipe":"\\\\.\\pipe\\warden-0-gone","pid":1}"#,
        )
        .expect("write");
        assert!(send_with_timeout(dir.path(), m).is_err());
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
