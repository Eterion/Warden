//! Security policy the rule tests hold the code to (see `AGENTS.md`, Rules).

use std::net::{IpAddr, Ipv4Addr};

/// The only address the local server may listen on.
pub const BIND_IP: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The only hosts Warden may call over the network: Anthropic's usage endpoint and sign-in server, ChatGPT's backend
/// for Codex accounts' banked resets, the GitHub hosts the installed app's updates come from (the release manifest
/// and installer on `github.com`, which sends the download on to GitHub's release asset hosts), and the sites of the
/// official changelogs News reads (Claude's and Codex's; Claude Code's releases are on `github.com`), and Azure DevOps, only read
/// and only once the user connected it.
pub const ALLOWED_OUTBOUND_HOSTS: &[&str] = &[
    "api.anthropic.com",
    "platform.claude.com",
    "chatgpt.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "claude.com",
    "learn.chatgpt.com",
    "dev.azure.com",
];

/// The host of a plain `https://` address: `None` for any other scheme, or one with a user, a port or any character
/// outside a plain address, which could read as another host elsewhere (or as more than an address on a command line).
pub fn https_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~/?#=%:+".contains(&b);
    let name = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
    (!host.is_empty() && host.bytes().all(name) && rest.bytes().all(plain)).then_some(host)
}

/// The link that opens one chat in the Claude app: the only one Warden opens that is no page. It is the app's own, not
/// in its documentation. `None` for anything but the app's own id of a chat.
pub fn chat_link(app_session_id: &str) -> Option<String> {
    crate::pipe::valid_app_session_id(app_session_id)
        .then(|| format!("claude://claude.ai/epitaxy/{app_session_id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_to_loopback() {
        assert!(BIND_IP.is_loopback());
    }

    #[test]
    fn only_a_plain_https_address_has_a_host() {
        assert_eq!(
            https_host("https://claude.com/changelog"),
            Some("claude.com")
        );
        assert_eq!(
            https_host("https://learn.chatgpt.com/docs/changelog#codex-1"),
            Some("learn.chatgpt.com")
        );
        for bad in [
            "http://claude.com/changelog",
            "https://",
            "https:///changelog",
            "https://claude.com@example.com/",
            "https://example.com\\@claude.com/",
            "https://claude.com:8443/",
            "https://claude.com/a b",
            "https://claude.com/\"&calc",
            "claude.com",
        ] {
            assert_eq!(https_host(bad), None, "{bad}");
        }
    }
}
