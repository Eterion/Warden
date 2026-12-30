//! Rule: outbound calls go only to Anthropic's usage and sign-in servers, ChatGPT's backend for Codex accounts' banked
//! resets, GitHub for the installed app's updates (the release manifest and installer, and the asset hosts GitHub
//! sends the download on to), the sites of the official changelogs News reads (GitHub's among them), and Azure DevOps,
//! where every request only reads.

/// The usage endpoint's host.
pub const USAGE_ENDPOINT_HOST: &str = "api.anthropic.com";
pub const SIGN_IN_HOST: &str = "platform.claude.com";
/// Where Codex accounts' banked resets are read.
pub const RESETS_HOST: &str = "chatgpt.com";
/// Where the installed app's updates come from.
pub const UPDATE_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Where Claude's and Codex's own changelogs are read (Claude Code's releases are on `github.com`).
pub const NEWS_HOSTS: &[&str] = &["claude.com", "learn.chatgpt.com"];

/// Where work items are read.
pub const DEVOPS_HOST: &str = "dev.azure.com";

/// Panics unless `allowed` holds exactly the usage, sign-in, resets and DevOps hosts, the update hosts and the
/// changelogs' hosts, each once.
pub fn assert_only_known_hosts(allowed: &[&str]) {
    let mut expected = vec![USAGE_ENDPOINT_HOST, SIGN_IN_HOST, RESETS_HOST, DEVOPS_HOST];
    expected.extend(UPDATE_HOSTS);
    expected.extend(NEWS_HOSTS);
    expected.sort_unstable();
    let mut got = allowed.to_vec();
    got.sort_unstable();
    assert!(
        got == expected,
        "rule broken: allowed outbound hosts are {allowed:?}, expected only the usage, sign-in, resets and DevOps servers, the update hosts {UPDATE_HOSTS:?} and the changelogs' {NEWS_HOSTS:?}"
    );
}

/// The host of an `https://` URL, or `None` for any other scheme.
///
/// URLs with a backslash or user info are refused outright: parsers disagree on where their host ends
/// (`https://evil.example\@api.anthropic.com/` connects to `evil.example` in a WHATWG parser).
fn https_host(url: &str) -> Option<&str> {
    if url.contains('\\') {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    authority.split(':').next()
}

/// Panics if `url` goes anywhere other than an allowed host over HTTPS.
///
/// Later steps call this for every URL the HTTP client is asked to fetch (for example from a recording test client).
pub fn assert_request_allowed(url: &str, allowed: &[&str]) {
    assert!(
        https_host(url).is_some_and(|h| allowed.contains(&h)),
        "rule broken: request to {url} is not an HTTPS call to an allowed host"
    );
}

/// Panics unless a request to Azure DevOps only reads: a `GET` without a body, or a `POST` to one of the two
/// addresses that take their question in a body (a work item query, a batch of work items by id).
pub fn assert_only_reads_devops(method: &str, url: &str, has_body: bool) {
    let path = url
        .strip_prefix("https://dev.azure.com/")
        .and_then(|rest| rest.split(['?', '#']).next());
    let reads = match (method, path) {
        ("GET", Some(_)) => !has_body,
        ("POST", Some(path)) => {
            path.ends_with("/_apis/wit/wiql") || path.ends_with("/_apis/wit/workitemsbatch")
        }
        _ => false,
    };
    assert!(
        reads,
        "rule broken: {method} {url} could change something in Azure DevOps"
    );
}

/// Panics unless `link` opens one chat in the Claude app: the only link Warden opens that is no page. The id is the
/// app's own, `local_` and a UUID, so nothing of anybody else's can be in it.
pub fn assert_opens_one_chat(link: &str) {
    let uuid = link.strip_prefix("claude://claude.ai/epitaxy/local_");
    let parts: Vec<&str> = uuid.unwrap_or_default().split('-').collect();
    let hex = |p: &&str| p.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    assert!(
        parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(hex),
        "rule broken: {link} is not a chat's own link"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Vec<&'static str> {
        let mut all = vec![SIGN_IN_HOST, RESETS_HOST, DEVOPS_HOST];
        all.extend(UPDATE_HOSTS.iter().rev());
        all.extend(NEWS_HOSTS);
        all.push(USAGE_ENDPOINT_HOST);
        all
    }

    #[test]
    fn only_a_chats_own_link_passes() {
        let link = "claude://claude.ai/epitaxy/local_0a1b2c3d-0000-4000-8000-00000000000f";
        assert_opens_one_chat(link);
        for bad in [
            &link[..link.len() - 1],
            &format!("{link}?q=x"),
            &format!("{link}/.."),
            &link.replace("epitaxy", "new"),
            &link.replace("local_", ""),
            &link.replace("claude://", "https://"),
            &link.replace("0a1b", "%41b"),
        ] {
            assert!(
                std::panic::catch_unwind(|| assert_opens_one_chat(bad)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn exactly_the_known_hosts_pass_in_any_order() {
        assert_only_known_hosts(&known());
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn extra_host_is_caught() {
        let mut hosts = known();
        hosts.push("telemetry.example.com");
        assert_only_known_hosts(&hosts);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn missing_sign_in_host_is_caught() {
        assert_only_known_hosts(&[USAGE_ENDPOINT_HOST]);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn missing_resets_host_is_caught() {
        let hosts: Vec<&str> = known().into_iter().filter(|h| *h != RESETS_HOST).collect();
        assert_only_known_hosts(&hosts);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn another_chatgpt_host_is_caught() {
        let mut hosts = known();
        hosts[1] = "api.chatgpt.com";
        assert_only_known_hosts(&hosts);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn a_missing_changelog_host_is_caught() {
        let hosts: Vec<&str> = known().into_iter().filter(|h| *h != "claude.com").collect();
        assert_only_known_hosts(&hosts);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn another_news_site_is_caught() {
        let mut hosts = known();
        hosts.push("news.example.com");
        assert_only_known_hosts(&hosts);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn a_missing_devops_host_is_caught() {
        let hosts: Vec<&str> = known().into_iter().filter(|h| *h != DEVOPS_HOST).collect();
        assert_only_known_hosts(&hosts);
    }

    #[test]
    fn reading_devops_passes() {
        assert_only_reads_devops(
            "GET",
            "https://dev.azure.com/example/Example/_apis/wit/workitemtypes?api-version=7.1",
            false,
        );
        assert_only_reads_devops(
            "POST",
            "https://dev.azure.com/example/Example/_apis/wit/wiql?api-version=7.1",
            true,
        );
        assert_only_reads_devops(
            "POST",
            "https://dev.azure.com/example/_apis/wit/workitemsbatch?api-version=7.1",
            true,
        );
    }

    #[test]
    fn changing_devops_is_caught() {
        for (method, url) in [
            // A comment, a new item, a state change, a deletion, a pull request's vote.
            (
                "POST",
                "https://dev.azure.com/example/Example/_apis/wit/workItems/1/comments",
            ),
            (
                "POST",
                "https://dev.azure.com/example/Example/_apis/wit/workitems/$Task",
            ),
            (
                "PATCH",
                "https://dev.azure.com/example/_apis/wit/workitems/1",
            ),
            (
                "DELETE",
                "https://dev.azure.com/example/_apis/wit/workitems/1",
            ),
            (
                "PUT",
                "https://dev.azure.com/example/_apis/git/repositories/r/pullRequests/1/reviewers/me",
            ),
            // The query's address only as a parameter, and another host.
            (
                "POST",
                "https://dev.azure.com/example/_apis/wit/workitems/1?next=/_apis/wit/wiql",
            ),
            ("POST", "https://example.com/_apis/wit/wiql?api-version=7.1"),
        ] {
            let caught = std::panic::catch_unwind(|| assert_only_reads_devops(method, url, true));
            assert!(caught.is_err(), "{method} {url}");
        }
        let body = std::panic::catch_unwind(|| {
            assert_only_reads_devops("GET", "https://dev.azure.com/example/_apis/x", true)
        });
        assert!(body.is_err());
    }

    #[test]
    fn resets_request_passes() {
        assert_request_allowed(
            "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits",
            &known(),
        );
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn a_host_swapped_for_another_is_caught() {
        let mut hosts = known();
        hosts[1] = "gist.github.com";
        assert_only_known_hosts(&hosts);
    }

    #[test]
    fn the_update_manifest_request_passes() {
        assert_request_allowed(
            "https://github.com/Eterion/Warden/releases/latest/download/latest.json",
            &known(),
        );
    }

    #[test]
    fn sign_in_request_passes() {
        assert_request_allowed(
            "https://platform.claude.com/v1/oauth/token",
            &[USAGE_ENDPOINT_HOST, SIGN_IN_HOST],
        );
    }

    #[test]
    fn usage_request_passes() {
        assert_request_allowed(
            "https://api.anthropic.com/api/oauth/usage",
            &[USAGE_ENDPOINT_HOST],
        );
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn other_host_is_caught() {
        assert_request_allowed("https://example.com/collect", &[USAGE_ENDPOINT_HOST]);
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn userinfo_trick_is_caught() {
        assert_request_allowed(
            "https://api.anthropic.com@example.com/",
            &[USAGE_ENDPOINT_HOST],
        );
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn backslash_trick_is_caught() {
        assert_request_allowed(
            "https://evil.example\\@api.anthropic.com/",
            &[USAGE_ENDPOINT_HOST],
        );
    }

    #[test]
    #[should_panic(expected = "rule broken")]
    fn plain_http_is_caught() {
        assert_request_allowed(
            "http://api.anthropic.com/api/oauth/usage",
            &[USAGE_ENDPOINT_HOST],
        );
    }
}
