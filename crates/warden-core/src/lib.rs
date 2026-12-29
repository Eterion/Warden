//! Warden's core library, shared by the local server and the `warden` CLI.
//!
//! Accounts and their identity, Claude usage from the usage endpoint, Codex usage from the session logs, and
//! Warden's saved settings and readings, the routing rules and the hooks that carry them.

pub mod claude;
pub mod codex;
pub mod codex_resets;
pub mod detect;
pub mod devops;
pub mod fallback;
pub mod guard;
pub mod hooks;
pub mod identity;
pub mod in_step;
pub mod logfile;
pub mod mainlogin;
pub mod memory;
pub mod model;
pub mod news;
pub mod pipe;
pub mod policy;
pub mod refresh;
pub mod routing;
pub mod secret;
pub mod sessions;
pub mod skills;
pub mod store;
#[doc(hidden)]
pub mod testdir;
pub mod time;
pub mod titles;
pub mod worked;
