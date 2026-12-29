// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The link of a meeting in what a calendar says about an event. Calendars are written by others, and anybody can send an
//! invitation: so only the services known here count, by their exact hosts, and only what leads into a meeting there.

/// No link of theirs is anywhere near as long.
const FAR: usize = 2000;
const BEGIN: &str = "https://";

/// The first meeting a text leads to.
pub fn link(text: &str) -> Option<String> {
    // Letters keep their length this way, so a place in the one is the same in the other.
    let small = text.to_ascii_lowercase();
    small.match_indices(BEGIN).find_map(|(at, _)| {
        let rest = &text[at..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "-._~:/?#@!$&*+,;=%".contains(c))).unwrap_or(rest.len());
        // Some write their descriptions as web pages.
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_']).replace("&amp;", "&");
        // One that goes on with a sign no link has is not what it seems to be.
        let cut = rest[end..].starts_with(|c: char| c == '\\' || !c.is_ascii());
        (!cut && leads(&url)).then_some(url)
    })
}

/// Whether this leads into a meeting of one of them.
fn leads(url: &str) -> bool {
    let Some((head, rest)) = url.split_at_checked(BEGIN.len()).filter(|u| u.0.eq_ignore_ascii_case(BEGIN) && url.len() <= FAR) else { return false };
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    debug_assert_eq!(head.len(), BEGIN.len());
    // No name before it, no port, and nothing a browser would read in another way.
    if host.split('.').any(|l| l.is_empty() || l.starts_with('-') || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
        return false;
    }
    let host = host.to_ascii_lowercase();
    let of = |name: &str| host == name || host.strip_suffix(name).is_some_and(|h| h.ends_with('.'));
    let steps: Vec<&str> = path.split(['?', '#']).next().unwrap_or("").split('/').filter(|s| !s.is_empty()).collect();
    // Upwards from there it could be any other page.
    let Some(first) = steps.first().filter(|_| path.starts_with('/') && !steps.iter().any(|s| s.starts_with('.') || s.to_ascii_lowercase().starts_with("%2e"))) else { return false };
    let one = |all: &[&str]| all.contains(first);
    match host.as_str() {
        "meet.google.com" => *first == "lookup" && steps.len() == 2 || first.len() == 12 && first.split('-').map(str::len).eq([3, 4, 3]),
        "teams.microsoft.com" => steps.len() > 1 && (one(&["meet"]) || steps.starts_with(&["l", "meetup-join"])),
        "teams.live.com" => steps.len() > 1 && one(&["meet"]),
        "meet.jit.si" => true,
        // The numbers to call and the pages about how it works have other words there.
        _ if of("zoom.us") => steps.len() > 1 && one(&["j", "my", "w", "s", "wc"]),
        // A company has its own name there, so the bare host has no meetings.
        _ if of("webex.com") && host != "webex.com" => steps.last() == Some(&"j.php") || steps.len() > 1 && one(&["meet", "join", "wbxmjs"]),
        _ if of("whereby.com") => steps.len() == 1 && !one(&["information", "blog", "user", "org"]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meetings_of_those_we_know() {
        for url in [
            "https://meet.google.com/abc-defg-hij",
            "https://meet.google.com/abc-defg-hij?authuser=0&hs=122",
            "https://meet.google.com/lookup/abcdefg",
            "HTTPS://Meet.Google.com/abc-defg-hij",
            "https://zoom.us/j/123456789",
            "https://us02web.zoom.us/j/123456789?pwd=QWErty.1",
            "https://some-company.zoom.us/my/someone",
            "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=%7b%22Tid%22%3a%22a%22%7d",
            "https://teams.microsoft.com/l/meetup-join/19:meeting_abc@thread.v2/0",
            "https://teams.microsoft.com/meet/123456?p=abc",
            "https://teams.live.com/meet/123456",
            "https://company.webex.com/company/j.php?MTID=m123",
            "https://company.webex.com/meet/someone",
            "https://whereby.com/a-room",
            "https://company.whereby.com/a-room",
            "https://meet.jit.si/ARoomOfOurOwn",
        ] {
            assert_eq!(link(url).as_deref(), Some(url));
            assert_eq!(link(&format!("Come ({url}), please.")).as_deref(), Some(url));
        }
    }
    #[test]
    fn nobody_who_only_looks_like_them() {
        for url in [
            "http://meet.google.com/abc-defg-hij",
            "https://meet.google.com.evil.tld/abc-defg-hij",
            "https://evil.tld/meet.google.com/abc-defg-hij",
            "https://evil.tld?meet.google.com/abc-defg-hij",
            "https://evil.tld#@meet.google.com/abc-defg-hij",
            "https://meet.google.com@evil.tld/abc-defg-hij",
            "https://evil.tld@meet.google.com/abc-defg-hij",
            "https://meet.google.com:8443/abc-defg-hij",
            "https://meet.google.com./abc-defg-hij",
            "https://meet.google.com\\@evil.tld/abc-defg-hij",
            "https://meet.google.com%2eevil.tld/abc-defg-hij",
            "https://meet.google.com%2f.evil.tld/abc-defg-hij",
            "https://meet-google.com/abc-defg-hij",
            "https://xmeet.google.com/abc-defg-hij",
            "https://sub.meet.google.com/abc-defg-hij",
            "https://m\u{435}et.google.com/abc-defg-hij",
            "https://meet.google.com\u{2024}evil.tld/abc-defg-hij",
            "https://meet.google.com/abc-defg-hij\u{202e}",
            "https:/meet.google.com/abc-defg-hij",
            "https:///meet.google.com/abc-defg-hij",
            "https://evilzoom.us/j/1",
            "https://zoom.us.evil.tld/j/1",
            "https://.zoom.us/j/1",
            "https://-.zoom.us/j/1",
            "https://zoom.us:443/j/1",
            "https://notwebex.com/meet/a",
            "https://evilwhereby.com/room",
            "https://meet.jit.si.evil.tld/room",
            "https://sub.teams.microsoft.com/meet/1",
            "https://teams.microsoft.com.evil.tld/meet/1",
            "javascript:https://evil.tld",
            "zoommtg://zoom.us/join?confno=1",
        ] {
            assert_eq!(link(url), None, "{url}");
        }
        assert_eq!(link(&format!("https://meet.jit.si/{}", "a".repeat(FAR))), None);
    }
    #[test]
    fn pages_that_are_no_meeting() {
        for url in [
            "https://meet.google.com",
            "https://meet.google.com/",
            "https://meet.google.com/landing",
            "https://zoom.us/u/abc",
            "https://support.zoom.us/hc/en-us",
            "https://zoom.us/j",
            "https://zoom.us/j/../signin",
            "https://zoom.us/j/%2E%2e/signin",
            "https://teams.microsoft.com/meetingOptions/?organizerId=1",
            "https://teams.microsoft.com/l/chat/1",
            "https://webex.com/meet/a",
            "https://company.webex.com/company/globalcallin.php?MTID=1",
            "https://whereby.com/information/about",
            "https://meet.jit.si",
        ] {
            assert_eq!(link(url), None, "{url}");
        }
    }
    #[test]
    fn the_first_one_that_is() {
        let text = "Agenda: https://example.com/a. Join: <a href=\"https://us02web.zoom.us/j/1?pwd=a&amp;uname=b\">here</a> or https://meet.jit.si/b";
        assert_eq!(link(text).as_deref(), Some("https://us02web.zoom.us/j/1?pwd=a&uname=b"));
        assert_eq!(link("é https:// ’ https://"), None);
    }
}
