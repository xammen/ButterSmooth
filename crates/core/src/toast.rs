//! What a notification says and shows, taken from its original text (XML).

/// The words in it, one entry for each piece of text that is not empty.
pub fn lines(xml: &str) -> Vec<String> {
    let mut out = vec![];
    // Buttons and fields come after the visible part.
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if rest.starts_with("/visual") {
            break;
        }
        let Some(tag) = rest.strip_prefix("text") else { continue };
        rest = tag;
        let Some(end) = end_of_tag(rest) else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        if tag.ends_with('/') || !tag.is_empty() && !tag.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((text, tail)) = text_content(after) else { break };
        rest = tail;
        let words = text.trim();
        if !words.is_empty() {
            // However a file ends its lines, XML has only one way.
            out.push(words.replace("\r\n", "\n"));
        }
    }
    out
}
/// What a piece of text says, and what follows it. In CDATA everything is meant as it stands, also what looks like a tag.
fn text_content(mut s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    loop {
        let (words, tag) = s.split_once('<')?;
        out.push_str(&plain(words));
        if let Some(tail) = tag.strip_prefix("/text") {
            return Some((out, tail));
        }
        s = if let Some(comment) = tag.strip_prefix("!--") {
            comment.split_once("-->")?.1
        } else if let Some(literal) = tag.strip_prefix("![CDATA[") {
            let (literal, tail) = literal.split_once("]]>")?;
            out.push_str(literal);
            tail
        } else {
            &tag[end_of_tag(tag)? + 1..]
        };
    }
}

/// A `>` inside of quotes does not end a tag.
fn end_of_tag(s: &str) -> Option<usize> {
    let mut quote = None;
    s.char_indices().find_map(|(i, c)| {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
        None
    })
}

/// A picture shown beside the words, usually whoever wrote them.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub path: String,
    pub round: bool,
}

/// The picture that stands in for the app's icon, if it is a file on this PC.
pub fn face(xml: &str) -> Option<Face> {
    let mut rest = xml;
    while let Some(i) = rest.find("<image") {
        rest = &rest[i + 6..];
        let tag = &rest[..end_of_tag(rest)?];
        if attr(tag, "placement").is_some_and(|p| p.eq_ignore_ascii_case("appLogoOverride")) {
            let path = file(&attr(tag, "src")?)?;
            return Some(Face { path, round: attr(tag, "hint-crop").is_some_and(|c| c.eq_ignore_ascii_case("circle")) });
        }
    }
    None
}

/// Where a click on it leads, if that is an address anybody can open. Everything else in `launch` is
/// for the program that sent it.
pub fn link(xml: &str) -> Option<String> {
    let rest = &xml[xml.find("<toast")? + 6..];
    let tag = &rest[..end_of_tag(rest)?];
    if !tag.starts_with(char::is_whitespace) || !attr(tag, "activationType")?.eq_ignore_ascii_case("protocol") {
        return None;
    }
    attr(tag, "launch").filter(|l| is_link(l))
}
/// `ms-settings:…` or `https://…`, but no file and nothing that starts a program by its path. What belongs to a program that somebody has
/// installed only opens that program. Windows and Office have addresses of their own that do more: `search-ms:` shows folders of another
/// computer, `ms-msdt:` runs what it is told. Nobody has a whole list of those, so of theirs only the ones known to be harmless count.
/// For all others a click brings the window of the sender, as if the notification had said nothing.
fn is_link(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else { return false };
    // One letter is a drive.
    let named = scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    // A quote could end the argument of whoever opens it and begin another one. No address has one.
    if !named || s.contains(|c: char| c == '"' || c.is_control()) {
        return false;
    }
    let scheme = scheme.to_ascii_lowercase();
    match scheme.strip_prefix("ms-") {
        Some(of) => MS.contains(&of) || of.starts_with("settings-") || of.starts_with("xbl-"),
        None => !NEVER.contains(&scheme.as_str()),
    }
}
/// Those that begin with `ms-` and only show something: settings, the Store, a picture, a chat.
const MS: [&str; 17] = [
    "settings",
    "windows-store",
    "teams",
    "outlook",
    "todo",
    "photos",
    "screenclip",
    "screensketch",
    "clock",
    "calendar",
    "people",
    "chat",
    "phone",
    "actioncenter",
    "gamebar",
    "gamingoverlay",
    "get-started",
];
const NEVER: [&str; 20] =
    ["file", "shell", "search", "search-ms", "javascript", "vbscript", "data", "about", "res", "mk", "its", "mhtml", "hcp", "jar", "blob", "view-source", "ldap", "ldaps", "telnet", "rlogin"];

/// What the sender wants to hear when it is clicked. Only that program understands it, so it is for nobody else. `None`: nothing is
/// said about it, or a click is no business of the program.
pub fn launch(xml: &str) -> Option<String> {
    let rest = &xml[xml.find("<toast")? + 6..];
    let tag = &rest[..end_of_tag(rest)?];
    let kind = attr(tag, "activationType");
    let told = tag.starts_with(char::is_whitespace) && kind.is_none_or(|k| ["foreground", "background"].iter().any(|n| k.eq_ignore_ascii_case(n)));
    attr(tag, "launch").filter(|l| told && !l.is_empty())
}
/// What its program is told when it is clicked.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    /// The words it has written into the notification for that, see `launch`.
    Tell(String),
    /// It has said nothing about clicks, but the notification has this name. Programs made with Electron remember by it which one leads
    /// where. To all others it means nothing.
    Named(String),
}
impl Click {
    /// As the program gets it. Electron takes the words apart at `&` and `=`.
    pub fn words(&self) -> String {
        match self {
            Click::Tell(words) => words.clone(),
            Click::Named(name) => format!("type=click&tag={name}"),
        }
    }
}
/// `tag`: the name its program has given it, if any.
pub fn click(xml: &str, tag: &str) -> Option<Click> {
    launch(xml).map(Click::Tell).or_else(|| {
        let rest = &xml[xml.find("<toast")? + 6..];
        let head = &rest[..end_of_tag(rest)?];
        let silent = (head.is_empty() || head.starts_with(|c: char| c == '/' || c.is_whitespace())) && attr(head, "activationType").is_none();
        // A name with one of these signs would not arrive whole, or as something else.
        (silent && !tag.is_empty() && !tag.contains(['&', '='])).then(|| Click::Named(tag.into()))
    })
}
/// The class a packaged program wants to be told by when its notification is clicked, from the manifest of the package. A package may
/// hold several programs.
pub fn activator(manifest: &str, app: &str) -> Option<String> {
    let mut rest = manifest;
    while let Some(i) = rest.find("<Application") {
        rest = &rest[i + 12..];
        let end = end_of_tag(rest)?;
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        if !tag.starts_with(char::is_whitespace) || attr(tag, "Id").as_deref() != Some(app) {
            continue;
        }
        let of_it = &after[..after.find("</Application>")?];
        let at = &of_it[of_it.find("<desktop:ToastNotificationActivation")?..];
        return attr(&at[..end_of_tag(at)?], "ToastActivatorCLSID");
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let mut at = 0;
    loop {
        let i = at + tag[at..].find(name)?;
        at = i + name.len();
        let Some(v) = tag[at..].trim_start().strip_prefix('=').map(str::trim_start) else { continue };
        if !tag[..i].ends_with(char::is_whitespace) {
            continue;
        }
        let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let v = &v[1..];
        return Some(plain(&v[..v.find(q)?]));
    }
}
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').unwrap_or(0);
        let c = match rest.get(1..end).unwrap_or("") {
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            n => n.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        // Whatever it is instead stays as it is.
        out.push(c.unwrap_or('&'));
        rest = &rest[if c.is_some() { end + 1 } else { 1 }..];
    }
    out + rest
}
/// `C:\…` or `file:///C:/…`. Whatever would have to be fetched is left alone.
fn file(src: &str) -> Option<String> {
    let p = match src.get(..5) {
        Some(f) if f.eq_ignore_ascii_case("file:") => decode(src[5..].trim_start_matches('/')),
        _ => src.to_string(),
    };
    let p = p.replace('/', "\\");
    let b = p.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\').then_some(p)
}
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_words() {
        let xml = &r#"<toast launch="a>b"><visual><binding template="ToastGeneric"><text hint-maxLines="1"> Ola &amp; Jan </text><text/><text></text>
            <image src="x"/><group><subgroup><text id='2' lang="a>b">1 &lt; 2 &#380;&#x142;&nbsp;</text></subgroup></group><text><![CDATA[a & b]]></text><text>c{end}d</text></binding></visual>
            <actions><input id="r" type="text"/><action content="x"/><text>no</text></actions></toast>"#
            .replace("{end}", "\r\n");
        assert_eq!(lines(xml), ["Ola & Jan", "1 < 2 żł&nbsp;", "a & b", "c\nd"]);
        for x in ["", "<text", "<text>", "<text>ą", "<texts>a</texts>", "<text a=\"", "<toast><visual/></toast>", "&", "<text>&</text"] {
            assert!(lines(x).iter().all(|l| l == "&"), "{x}");
        }
    }
    #[test]
    fn literal_tags_do_not_end_a_notification() {
        let xml = "<visual><text>A &amp; <![CDATA[</text> &amp; </visual>]]> B</text><text>Next</text></visual><text>Action</text>";
        assert_eq!(lines(xml), ["A & </text> &amp; </visual> B", "Next"]);
        assert_eq!(lines("<text>One<!-- two --> three</text>"), ["One three"]);
        assert_eq!(lines("<text>One <b>two</b></text><text>Next</text>"), ["One two", "Next"]);
        assert!(lines("<text><![CDATA[unfinished</text>").is_empty());
    }
    #[test]
    fn finds_who_wrote() {
        let f = |p: &str, round| Some(Face { path: p.into(), round });
        assert_eq!(face(r#"<toast><image placement="hero" src="C:\a.png"/><image placement="appLogoOverride" hint-crop="circle" src="C:\b &amp; c.png"/></toast>"#), f(r"C:\b & c.png", true));
        assert_eq!(face("<image src='file:///C%3A%5CTemp%5Cz%C4%85b.png' placement = 'appLogoOverride'/>"), f(r"C:\Temp\ząb.png", false));
        assert_eq!(face(r#"<image id="1" placement="appLogoOverride" src="C:\Temp/x"/>"#), f(r"C:\Temp\x", false));
        assert_eq!(face(r#"<image alt="Ola > Jan" placement="appLogoOverride" src="C:\x.png"/>"#), f(r"C:\x.png", false));
    }
    #[test]
    fn finds_where_a_click_leads() {
        let to = |l: &str| Some(l.to_string());
        assert_eq!(link(r#"<toast activationType="protocol" launch="ms-settings:printers"><visual/></toast>"#), to("ms-settings:printers"));
        assert_eq!(link("<?xml version='1.0'?><toast launch='https://example.com/?a=1&amp;b=>' scenario='reminder' activationType = 'Protocol'/>"), to("https://example.com/?a=1&b=>"));
        for x in [
            "",
            "<toast",
            "<toast>",
            "<toasts activationType=\"protocol\" launch=\"a-b:c\"/>",
            // Only the program itself knows what this means.
            r#"<toast launch="ms-settings:printers"/>"#,
            r#"<toast activationType="foreground" launch="ms-settings:printers"/>"#,
            r#"<toast activationType="protocol"/>"#,
            // A button leads somewhere else than the notification.
            r#"<toast><actions><action activationType="protocol" launch="ms-settings:printers"/></actions></toast>"#,
            // Nothing that would start a program or open a file.
            r#"<toast activationType="protocol" launch=""/>"#,
            r#"<toast activationType="protocol" launch="calc.exe"/>"#,
            r#"<toast activationType="protocol" launch="C:\Windows\notepad.exe"/>"#,
            r#"<toast activationType="protocol" launch="\\server\a.exe"/>"#,
            r#"<toast activationType="protocol" launch="File:///C:/Windows/notepad.exe"/>"#,
            r#"<toast activationType="protocol" launch="shell:AppsFolder\x"/>"#,
            r#"<toast activationType="protocol" launch=" ms-settings:printers"/>"#,
            r#"<toast activationType="protocol" launch="1a:b"/>"#,
        ] {
            assert_eq!(link(x), None, "{x}");
        }
    }
    #[test]
    fn a_click_opens_nothing_that_runs_what_it_is_told() {
        let to = |l: &str| link(&format!(r#"<toast activationType="protocol" launch="{}"/>"#, l.replace('&', "&amp;").replace('"', "&quot;")));
        for l in [
            "search-ms:query=a&crumb=location:\\\\server\\b",
            "Search-MS:query=a",
            "search:query=a",
            "ms-msdt:/id PCWDiagnostic /skip force",
            "MS-MSDT:-id PCWDiagnostic",
            "ms-officecmd:{}",
            "ms-appinstaller:?source=https://example.com/a.msix",
            "ms-word:ofe|u|https://example.com/a.docm",
            "ms-its:a.chm::/b.htm",
            "ms-something-new:a",
            "javascript:alert(1)",
            "vbscript:a",
            "data:text/html,a",
            "about:blank",
            "res://a.dll/b",
            "mhtml:https://example.com",
            "ldap://example.com",
            "telnet://example.com",
            // Out of its quotes and into the arguments of whoever opens it.
            "chat://a\" --run b",
            "https://example.com/\"a",
            "https://example.com/\na",
        ] {
            assert_eq!(to(l), None, "{l}");
        }
        for l in [
            "https://example.com/?a=1&b=2#c",
            "http://example.com",
            "mailto:ola@example.com",
            "tel:123",
            "ms-settings:printers",
            "MS-Settings:windowsupdate",
            "ms-settings-bluetooth:",
            "ms-windows-store://pdp/?ProductId=9",
            "ms-screenclip:edit?a=b",
            "ms-gamingoverlay://a",
            "ms-xbl-3d8b930f:a",
            "msteams:/l/chat/0/0?users=a",
            "ms-teams:a",
            "microsoft-edge:https://example.com",
            "windowsdefender://threat",
            "discord://-/channels/1/2",
            "slack://channel?team=A&id=B",
            "spotify:track:1",
            "steam://open/friends",
            "tg://resolve?domain=a",
            "whatsapp://send?phone=1",
            "outlookcal:a",
            "claude://code/continue?session=a",
            "com.example.app:/a b",
        ] {
            assert_eq!(to(l).as_deref(), Some(l));
        }
    }
    #[test]
    fn finds_what_only_the_sender_understands() {
        let to = |l: &str| Some(l.to_string());
        assert_eq!(launch(r#"<toast launch="chat=7&amp;at=&quot;a b&quot;"><visual/></toast>"#), to("chat=7&at=\"a b\""));
        assert_eq!(launch(r#"<toast activationType="Background" launch="x"/>"#), to("x"));
        for x in [
            "",
            "<toast",
            "<toast/>",
            r#"<toast launch=""/>"#,
            r#"<toasts launch="x"/>"#,
            // That is an address, see `link`.
            r#"<toast activationType="protocol" launch="ms-settings:printers"/>"#,
            r#"<toast activationType="system" launch="dismiss"/>"#,
            // Those of a button are only for the button.
            r#"<toast><actions><action launch="x" arguments="y"/></actions></toast>"#,
        ] {
            assert_eq!(launch(x), None, "{x}");
        }
    }
    #[test]
    fn a_name_will_do_when_nothing_is_said_about_clicks() {
        let (named, told) = (|t: &str| Some(Click::Named(t.into())), |t: &str| Some(Click::Tell(t.into())));
        assert_eq!(click("<toast><visual/></toast>", "7c1e-4b"), named("7c1e-4b"));
        assert_eq!(click(r#"<toast launch=""/>"#, "a"), named("a"));
        assert_eq!(click("<toast scenario='reminder'/>", "a"), named("a"));
        assert_eq!(click(r#"<toast launch="chat=7"/>"#, "a"), told("chat=7"), "its own words come first");
        for (xml, tag) in [
            ("<toast/>", ""),
            // These would arrive as something else than a name.
            ("<toast/>", "a&type=reply"),
            ("<toast/>", "a=b"),
            ("", "a"),
            ("<toasts/>", "a"),
            // It does say something about clicks.
            (r#"<toast activationType="protocol" launch="calc.exe"/>"#, "a"),
            (r#"<toast activationType="protocol" launch="https://example.com"/>"#, "a"),
            (r#"<toast activationType="system"/>"#, "a"),
        ] {
            assert_eq!(click(xml, tag), None, "{xml} {tag}");
        }
        assert_eq!(Click::Named("n#https://a.b#07".into()).words(), "type=click&tag=n#https://a.b#07");
        assert_eq!(Click::Tell("a=b".into()).words(), "a=b");
    }
    #[test]
    fn finds_who_is_told_in_a_package() {
        let xml = r#"<Package><Applications><Application Id="One" Executable="a.exe"><Extensions/></Application>
            <Application Id="Two"><Extensions><desktop:Extension Category="windows.toastNotificationActivation"><desktop:ToastNotificationActivation ToastActivatorCLSID="849D26BE" /></desktop:Extension></Extensions></Application></Applications></Package>"#;
        assert_eq!(activator(xml, "Two").as_deref(), Some("849D26BE"));
        for (x, app) in [(xml, "One"), (xml, "Three"), (xml, ""), ("", "Two"), ("<Application Id=\"Two\">", "Two"), ("<Application Id=\"Two", "Two")] {
            assert_eq!(activator(x, app), None);
        }
    }
    #[test]
    fn leaves_the_rest_alone() {
        for x in [
            "",
            "<image",
            "<image >",
            r#"<image src="C:\a.png"/>"#,
            r#"<image placement="appLogoOverride" src="https://example.com/a.png"/>"#,
            r#"<image placement="appLogoOverride" src="ms-appx:///a.png"/>"#,
            r#"<image placement="appLogoOverride" src="\\server\a.png"/>"#,
            r#"<image placement="appLogoOverride" xsrc="C:\a.png"/>"#,
            "<image placement=\"appLogoOverride\" src=\"ą",
        ] {
            assert_eq!(face(x), None, "{x}");
        }
    }
}
