// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A mail to look at: who wrote it and about what for the list, and its text for reading. Pictures are never fetched, since
//! asking for one tells the sender that somebody looked; where a link really leads is kept with it.
use crate::date::Date;
use crate::kinds::Kind;
use crate::mime;
pub use crate::mime::READER;
use crate::pass::{self, Pass};

/// How much of a message is fetched for reading. The text comes before what is attached.
pub const LIMIT: usize = 256 * 1024;
/// More of it than this is for a browser.
const BLOCKS: usize = 400;
const LONGEST: usize = 4000;
const FILES: usize = 30;

/// One line of the inbox.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub uid: u32,
    /// Who wrote it, as they call themselves, or the address if they do not say.
    pub name: String,
    pub address: String,
    pub subject: String,
    /// When it arrived, in seconds of UTC.
    pub at: i64,
    pub seen: bool,
    /// What the message is called in all of the world, without the brackets.
    pub id: String,
    pub kind: Kind,
    /// The server is just being asked how it has sorted this one, and until then `kind` is a guess.
    pub waits: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Block {
    Title(String),
    Text(String),
    Item(String),
    /// What somebody else wrote before.
    Quote(String),
    Link {
        text: String,
        to: String,
    },
}

/// A link may be as good as a password, so only its house is ever written out.
impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (name, s) = match self {
            Block::Title(s) => ("Title", s.as_str()),
            Block::Text(s) => ("Text", s.as_str()),
            Block::Item(s) => ("Item", s.as_str()),
            Block::Quote(s) => ("Quote", s.as_str()),
            Block::Link { to, .. } => ("Link", host(to)),
        };
        // In plain mails it stands in the words, too.
        let words: Vec<&str> = s.split(' ').map(|w| if w.contains("://") { "(link)" } else { w }).collect();
        write!(f, "{name}({:?})", words.join(" "))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Letter {
    pub blocks: Vec<Block>,
    pub code: Option<String>,
    /// The one link it was sent for, if it was. With a code there is none: that is what somebody waits for.
    pub pass: Option<Pass>,
    /// The names of what is attached.
    pub files: Vec<String>,
    /// There is more of it than was fetched or can be shown.
    pub cut: bool,
}

/// Letters that show nothing: filling, and those that turn the writing around, so that `exe.pdf` can be the end of a program.
/// The two that join letters are not among them, some languages and pictures need them.
pub fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{fff9}'..='\u{fffc}' | '\u{e0000}'..='\u{e007f}')
}
fn clean(s: &str) -> String {
    let s: String = s.chars().filter(|c| !unseen(*c)).collect();
    s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// The same, and no longer than anybody reads: strangers choose these words, and each of them is laid out in the list.
fn brief(s: &str, most: usize) -> String {
    let s = clean(s);
    match s.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", s[..at].trim_end()),
        None => s,
    }
}

/// The name and the address in `From`.
pub fn sender(from: &str) -> (String, String) {
    let from = from.trim();
    let (name, address) = match from.rsplit_once('<').and_then(|(name, rest)| Some((name, rest.split_once('>')?.0))) {
        Some((name, address)) => (name.trim().trim_matches('"').replace("\\\"", "\""), address),
        // An older way to write it: address (Name)
        None => match from.split_once('(') {
            Some((address, name)) => (name.trim_end_matches(')').to_string(), address.trim()),
            None => (String::new(), from),
        },
    };
    let (name, address) = (brief(&mime::subject(&name), 120), brief(address, 254));
    (if name.is_empty() { brief(&address, 120) } else { name }, address)
}

impl Head {
    pub fn read(uid: u32, at: i64, seen: bool, message: &[u8]) -> Head {
        let (headers, _) = mime::headers(message);
        let (name, address) = sender(mime::header(&headers, "from"));
        let subject = brief(&mime::subject(mime::header(&headers, "subject")), 300);
        // It is only good to look for if it is whole.
        let id = Some(clean(mime::header(&headers, "message-id").trim_matches(['<', '>']))).filter(|id| id.len() <= 500).unwrap_or_default();
        Head { uid, name, address, subject, at, seen, id, ..Default::default() }
    }
    /// The letter for the circle.
    pub fn initial(&self) -> String {
        self.name.chars().find(|c| c.is_alphanumeric()).map_or("?".into(), |c| c.to_uppercase().to_string())
    }
    /// A number that is always the same for the same sender, for a colour of their own.
    pub fn hue(&self) -> f32 {
        // Whoever writes from one house has one colour, whatever they are called today.
        let of = if self.address.is_empty() { &self.name } else { &self.address };
        let sum = of.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        ((sum ^ sum >> 29) % 360) as f32
    }
}

/// `17-Jul-2026 02:44:25 -0700`, the way servers write when something arrived.
pub fn arrival(s: &str) -> Option<i64> {
    let mut words = s.split_ascii_whitespace();
    let mut day = words.next()?.split('-');
    let (d, m, y) = (day.next()?.parse().ok()?, day.next()?, day.next()?.parse().ok()?);
    let m = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|x| m.eq_ignore_ascii_case(x))? as u8 + 1;
    let mut time = words.next()?.split(':').map(|n| n.parse::<i64>().ok());
    let (h, min, s) = (time.next()??, time.next()??, time.next()??);
    let zone = words.next().unwrap_or("+0000");
    let away: i64 = zone.trim_start_matches(['+', '-']).parse().ok()?;
    if !(0..24).contains(&h) || !(0..60).contains(&min) || !(0..=60).contains(&s) || !(0..=1500).contains(&away) {
        return None;
    }
    let away = (away / 100 * 60 + away % 100) * if zone.starts_with('-') { -60 } else { 60 };
    if !(1..=31).contains(&d) || !(1900..3000).contains(&y) {
        return None;
    }
    Some(Date::new(y, m, d).days() * 86_400 + h * 3600 + min * 60 + s - away)
}

/// The house a link leads to, without the tricks: what stands before an @ is only a name.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or_else(|| url.split_once(':').map_or(url, |x| x.1), |x| x.1);
    let all = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    if url.starts_with("mailto:") {
        return all;
    }
    let all = all.rsplit_once('@').map_or(all, |x| x.1);
    all.strip_prefix("www.").unwrap_or(all).split(':').next().unwrap_or("")
}
/// The words of a link name one house and it leads to another.
pub fn pretends(text: &str, to: &str) -> bool {
    let text = text.trim();
    let named = match text.split_once("://") {
        Some(_) => host(text),
        None if !text.contains(char::is_whitespace) && text.contains('.') && !text.contains('@') => host(text),
        None => return false,
    };
    let (named, real) = (named.to_lowercase(), host(to).to_lowercase());
    let within = |a: &str, b: &str| a == b || a.ends_with(&format!(".{b}"));
    named.contains('.') && named.split('.').all(|x| !x.is_empty()) && !within(&named, &real) && !within(&real, &named)
}
/// Only what a browser or a mail program opens. A link in a mail starts no programs.
fn leads(to: &str) -> Option<String> {
    let to: String = to.trim().chars().filter(|c| !c.is_whitespace() && !c.is_control() && !unseen(*c) && !matches!(c, '\u{200c}' | '\u{200d}')).collect();
    // It is handed to another program: nothing in it may end it there.
    let to = to.replace('"', "%22").replace('<', "%3C").replace('>', "%3E");
    let low = to.to_ascii_lowercase();
    let ok = ["https://", "http://", "mailto:"].iter().any(|s| low.starts_with(s)) && !host(&to).is_empty() && to.len() < 4096;
    ok.then_some(to)
}

/// What is written so far.
#[derive(Default)]
struct Page {
    blocks: Vec<Block>,
    line: String,
    /// The links in the line, and where in it their words are.
    links: Vec<(String, String)>,
    /// The link that is open: where its words begin, and where it leads.
    link: Option<(usize, String)>,
    /// What a picture in it says, in case there is nothing else.
    alt: String,
    title: bool,
    item: bool,
    quote: usize,
    cut: bool,
    known: Vec<String>,
    /// Every link outside of what others wrote before, also the same one twice: how many blocks stand before it, its words, and where it leads.
    all: Vec<(usize, String, String)>,
}
impl Page {
    fn say(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                // Filling that nobody sees.
                '\u{200c}' | '\u{200d}' => {}
                c if unseen(c) => {}
                c if c.is_whitespace() || c.is_control() => {
                    if !self.line.is_empty() && !self.line.ends_with([' ', '\n']) {
                        self.line.push(' ');
                    }
                }
                c => self.line.push(c),
            }
        }
    }
    fn open(&mut self, to: &str) {
        self.shut();
        self.alt.clear();
        self.link = leads(to).map(|to| (self.line.len(), to));
    }
    fn shut(&mut self) {
        let Some((from, to)) = self.link.take() else { return };
        let text = clean(self.line.get(from.min(self.line.len())..).unwrap_or(""));
        let text = if text.is_empty() { clean(&std::mem::take(&mut self.alt)) } else { text };
        if !text.is_empty() {
            self.links.push((text, to));
        }
    }
    /// What comes now begins below.
    fn end(&mut self) {
        // A link around several blocks goes on in the next one.
        let on = self.link.as_ref().map(|l| l.1.clone());
        self.shut();
        let line = std::mem::take(&mut self.line).split('\n').map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string();
        let links = std::mem::take(&mut self.links);
        let words: String = links.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join(" ");
        let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        // A line that is nothing but links needs no words besides.
        if !line.is_empty() && bare(&line) != bare(&words) {
            let line = shorten(&line, LONGEST);
            let quoted = self.quote > 0;
            self.push(match () {
                _ if quoted => Block::Quote(line),
                _ if self.title => Block::Title(line),
                _ if self.item => Block::Item(line),
                _ => Block::Text(line),
            });
        }
        for (text, to) in links {
            if self.quote == 0 && self.all.len() < BLOCKS {
                let before = self.blocks.iter().rposition(|b| !matches!(b, Block::Link { .. })).map_or(0, |i| i + 1);
                self.all.push((before, shorten(&text, 200), to.clone()));
            }
            // The picture, the headline and the button of one article all lead there.
            if self.known.len() > BLOCKS {
                self.cut = true;
            } else if !self.known.contains(&to) {
                self.known.push(to.clone());
                self.push(Block::Link { text: shorten(&text, 200), to });
            }
        }
        self.link = on.map(|to| (0, to));
        self.item = false;
    }
    fn push(&mut self, b: Block) {
        if self.blocks.len() >= BLOCKS {
            self.cut = true;
        } else if self.blocks.last() != Some(&b) {
            self.blocks.push(b);
        }
    }
}
fn shorten(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.into();
    }
    format!("{}…", mime::prefix(s, max).trim_end())
}

/// The value of an attribute, with its signs written out.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    loop {
        let at = from + low[from..].find(name)?;
        from = at + name.len();
        let alone = low.as_bytes().get(at.wrapping_sub(1)).is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'"' | b'\''));
        let Some(rest) = tag[from..].trim_start().strip_prefix('=').filter(|_| alone) else { continue };
        let rest = rest.trim_start();
        let value = match rest.chars().next()? {
            q @ ('"' | '\'') => rest[1..].split(q).next()?,
            _ => rest.split_ascii_whitespace().next()?,
        };
        return Some(plain(value));
    }
}
/// Text with `&amp;` and its like written out.
fn plain(mut s: &str) -> String {
    let mut out = String::new();
    while let Some(at) = s.find('&') {
        out.push_str(&s[..at]);
        s = &s[at + 1..];
        match mime::prefix(s, 12).split_once(';').and_then(|(name, _)| Some((name.len(), mime::entity(name)?))) {
            Some((n, c)) => {
                out.push(c);
                s = &s[n + 1..];
            }
            None => out.push('&'),
        }
    }
    out + s
}
/// Where a tag ends. What stands in quotes does not count.
fn close(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (None, b'>') => return Some(i),
            (None, b'"' | b'\'') if s[..i].trim_end().ends_with('=') => quote = Some(b),
            (Some(q), b) if q == b => quote = None,
            _ => {}
        }
    }
    s.find('>')
}
/// What a page hides from those who look at it, such as the line that only lists of mails show.
fn hidden(tag: &str) -> bool {
    let Some(style) = attribute(tag, "style") else { return false };
    let style: String = style.to_ascii_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    style.split(';').any(|s| matches!(s.trim_end_matches("!important"), "display:none" | "visibility:hidden" | "opacity:0" | "max-height:0" | "max-height:0px"))
}
/// Whether the letters in it have no size, if it says so. That is not the end of it: many pages take the size away from a frame, so that no
/// gaps are left between its columns, and give it back to the words inside.
fn sizeless(name: &str, tag: &str) -> Option<bool> {
    if name == "font" && attribute(tag, "size").is_some() {
        return Some(false);
    }
    let style = attribute(tag, "style")?.to_ascii_lowercase();
    let size = style.split(';').rev().find_map(|s| s.split_once(':').filter(|s| s.0.trim() == "font-size"))?.1;
    let size = size.trim().trim_end_matches("!important").trim_end();
    let unit = size.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let number = &size[..size.len() - unit.len()];
    match number.parse::<f32>() {
        Ok(0.0) => Some(true),
        // A share of what is around it.
        Ok(_) if matches!(unit.trim(), "em" | "%" | "ex" | "ch") => None,
        Err(_) if matches!(size, "inherit" | "unset" | "smaller" | "larger" | "") => None,
        _ => Some(false),
    }
}
/// What is open, and whether its letters have no size.
#[derive(Default)]
struct Nest(Vec<(String, bool)>);
impl Nest {
    const DEEPEST: usize = 500;
    fn sizeless(&self) -> bool {
        self.0.last().is_some_and(|x| x.1)
    }
    fn open(&mut self, name: &str, tag: &str) {
        // These end by themselves where the next one begins.
        let (ends, within): (&[&str], &[&str]) = match name {
            "td" | "th" => (&["td", "th"], &["table"]),
            "tr" => (&["tr"], &["table"]),
            "li" => (&["li"], &["ul", "ol"]),
            "p" => (&["p"], &["table", "td", "div"]),
            _ => (&[], &[]),
        };
        if !ends.is_empty() {
            let last = self.0.iter().rposition(|x| ends.contains(&x.0.as_str()) || within.contains(&x.0.as_str()));
            if let Some(at) = last.filter(|at| ends.contains(&self.0[*at].0.as_str())) {
                self.0.truncate(at);
            }
        }
        if self.0.len() < Self::DEEPEST {
            let sizeless = sizeless(name, tag).unwrap_or(self.sizeless());
            self.0.push((name.into(), sizeless));
        }
    }
    fn shut(&mut self, name: &str) {
        if let Some(at) = self.0.iter().rposition(|x| x.0 == name) {
            self.0.truncate(at);
        }
    }
}
const ALONE: [&str; 9] = ["br", "img", "hr", "meta", "link", "input", "wbr", "col", "area"];

/// `all`: what the page hides as well.
fn page(mut rest: &str, all: bool, out: &mut Page) {
    let mut nest = Nest::default();
    // How deep in something that is not shown: its name, and how many of the same name are open.
    let mut under: Option<(String, usize)> = None;
    while !rest.is_empty() {
        let at = rest.find('<').unwrap_or(rest.len());
        if under.is_none() && (all || !nest.sizeless()) {
            out.say(&plain(&rest[..at]));
        }
        let Some(tail) = rest.get(at + 1..) else { break };
        rest = tail;
        if rest.starts_with("!--") {
            // "<!-->" is a whole comment.
            let Some(end) = rest[1..].find("-->") else { break };
            rest = &rest[end + 4..];
            continue;
        }
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            if under.is_none() && (all || !nest.sizeless()) {
                out.say("<");
            }
            continue;
        }
        let Some(end) = close(rest) else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        let (off, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let name = tag.split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
        if let Some((of, n)) = &mut under {
            if *of == name {
                *n = if off { *n - 1 } else { *n + 1 };
                if *n == 0 {
                    under = None;
                }
            }
            continue;
        }
        if !off && !(all && name == "head") && matches!(name.as_str(), "style" | "script" | "head" | "title" | "template" | "svg" | "select") {
            let end = format!("</{name}");
            let Some(pos) = rest.as_bytes().windows(end.len()).position(|w| w.eq_ignore_ascii_case(end.as_bytes())) else { break };
            rest = &rest[pos..];
            continue;
        }
        if off {
            nest.shut(&name);
        } else if !ALONE.contains(&name.as_str()) && !tag.ends_with('/') {
            if !all && hidden(tag) {
                under = Some((name, 1));
                continue;
            }
            nest.open(&name, tag);
        }
        match name.as_str() {
            "a" if off => out.shut(),
            "a" => match attribute(tag, "href") {
                Some(to) => out.open(&to),
                None => out.shut(),
            },
            "img" => {
                if let Some(alt) = attribute(tag, "alt") {
                    out.alt.push(' ');
                    out.alt.push_str(&alt);
                }
            }
            "br" => {
                if !out.line.is_empty() {
                    let kept = out.line.trim_end_matches(' ').len();
                    out.line.truncate(kept);
                    // Two of them are the end of a paragraph.
                    if out.line.ends_with('\n') {
                        out.end();
                    } else {
                        out.line.push('\n');
                    }
                }
            }
            "td" | "th" => out.say(" "),
            "span" | "b" | "i" | "u" | "s" | "strong" | "em" | "font" | "small" | "big" | "mark" | "code" | "tt" | "wbr" | "sup" | "sub" | "abbr" | "label" | "tbody" | "thead" | "col"
            | "colgroup" | "o:p" | "!doctype" => {}
            _ => {
                out.end();
                match name.as_str() {
                    "h1" | "h2" | "h3" => out.title = !off,
                    "li" => out.item = !off,
                    "blockquote" => out.quote = if off { out.quote.saturating_sub(1) } else { out.quote + 1 },
                    _ => {}
                }
            }
        }
    }
    out.end();
}

/// Text without any markup. Paragraphs are parted by empty lines, and lines that were broken only to be short are whole again.
fn lines(text: &str, out: &mut Page) {
    let mut long = false;
    for line in text.lines() {
        // Below this is only who they are.
        let line = line.trim_end();
        let depth = line.chars().take_while(|c| matches!(c, '>' | ' ')).filter(|c| *c == '>').count();
        let words = if depth > 0 { line.trim_start_matches(['>', ' ']) } else { line.trim() };
        let item = words.strip_prefix("- ").or_else(|| words.strip_prefix("* ")).or_else(|| words.strip_prefix("• "));
        if words.is_empty() || depth != out.quote || item.is_some() {
            out.end();
        }
        (out.quote, out.item) = (depth, item.is_some() || out.item && !out.line.is_empty());
        if words.is_empty() || words.chars().all(|c| matches!(c, '-' | '=' | '_' | '*')) {
            out.end();
            continue;
        }
        if !out.line.is_empty() {
            out.line.push(if long { ' ' } else { '\n' });
        }
        long = line.chars().count() > 58;
        let mut rest = item.unwrap_or(words);
        while let Some(at) = [rest.find("https://"), rest.find("http://")].into_iter().flatten().min() {
            let end = rest[at..].find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | ')' | ']')).map_or(rest.len(), |n| at + n);
            let url = rest[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            out.say(rest[..at].trim_end_matches('<'));
            out.open(url);
            // The whole address is in the link; long ones say nothing.
            out.say(&shorten(url, 60));
            out.shut();
            rest = rest[at + url.len()..].trim_start_matches('>');
        }
        out.say(rest);
    }
    out.end();
}

/// The parts that can be read, and what is attached.
/// `cut`: the end of it is missing. Comes back true if that is so for one of the parts to read.
fn gather(bytes: &[u8], depth: usize, cut: bool, letter: &mut Letter, pages: &mut Vec<(bool, String)>) -> bool {
    if depth > 6 || bytes.is_empty() {
        return false;
    }
    let (headers, body) = mime::headers(bytes);
    let header = |name: &str| mime::header(&headers, name);
    let (content, place) = (header("content-type"), header("content-disposition"));
    let kind = mime::kind(content);
    let name = [mime::file_name(place, "filename"), mime::file_name(content, "name")].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
    let attached = place.to_ascii_lowercase().starts_with("attachment");
    let mut torn = false;
    let text = matches!(kind.as_str(), "" | "text/plain" | "text/html");
    if kind.starts_with("multipart/") && !attached {
        let from = pages.len();
        for (inner, ends) in mime::parts(body, mime::parameter(content, "boundary")) {
            torn |= gather(inner, depth + 1, cut && !ends, letter, pages);
        }
        // The same thing said several times: the page says most, if there is anything in it.
        if kind == "multipart/alternative" && pages.len() > from + 1 {
            let best = (from..pages.len()).rev().find(|i| pages[*i].0 && has_words(&pages[*i].1));
            // Some send words that are empty beside a page that only seems to be.
            let best = best.or_else(|| (from..pages.len()).find(|i| !pages[*i].0 && !clean(&pages[*i].1).is_empty())).unwrap_or(pages.len() - 1);
            let best = pages.swap_remove(best);
            pages.truncate(from);
            pages.push(best);
        }
    } else if text && !attached && !(name.len() > 1 && kind != "text/html" && depth > 0 && !pages.is_empty()) {
        let decoded = mime::decode(body, &header("content-transfer-encoding").to_ascii_lowercase());
        torn = cut;
        pages.push((kind == "text/html", mime::text(&decoded, mime::parameter(content, "charset")).into_owned()));
    } else if attached || !name.is_empty() && !header("content-id").contains('<') {
        if letter.files.len() < FILES {
            letter.files.push(brief(&name, 100));
        } else {
            letter.cut = true;
        }
    }
    torn
}
fn has_words(html: &str) -> bool {
    let mut p = Page::default();
    page(html, false, &mut p);
    !p.blocks.is_empty()
}

impl Letter {
    pub fn read(bytes: &[u8]) -> Letter {
        Self::read_to(bytes, LIMIT)
    }
    /// The same when no more than `limit` of it was fetched.
    pub fn read_to(bytes: &[u8], limit: usize) -> Letter {
        let mut letter = Letter { code: mime::code(bytes), cut: bytes.len() >= limit, ..Default::default() };
        let mut pages = vec![];
        let torn = gather(bytes, 0, letter.cut, &mut letter, &mut pages);
        let mut out = Page::default();
        for (html, text) in &pages {
            if *html {
                page(text, false, &mut out);
            } else {
                lines(text, &mut out);
            }
            (out.title, out.item, out.quote) = (false, false, 0);
        }
        // Rather what was meant to be hidden than a sheet with nothing on it.
        if out.blocks.is_empty() {
            for (_, text) in pages.iter().filter(|p| p.0) {
                out = Page::default();
                page(text, true, &mut out);
                if !out.blocks.is_empty() {
                    break;
                }
            }
        }
        letter.cut |= out.cut;
        letter.blocks = out.blocks;
        // What is missing may have a second link in it.
        if letter.code.is_none() && !torn && !out.cut && !out.all.is_empty() {
            let (headers, _) = mime::headers(bytes);
            let (name, address) = sender(mime::header(&headers, "from"));
            let subject = brief(&mime::subject(mime::header(&headers, "subject")), 300);
            if !forged(&headers) {
                letter.pass = pass::find(&pass::Mail { subject: &subject, name: &name, address: &address, blocks: &letter.blocks, links: &out.all });
            }
        }
        letter
    }
}

/// The server of the mailbox has found that it does not come from whom it says.
fn forged(headers: &str) -> bool {
    let fails = |v: &str| v.to_ascii_lowercase().split(|c: char| c == ';' || c.is_whitespace()).any(|w| w == "dmarc=fail");
    headers.lines().filter_map(|l| l.split_once(':')).any(|(k, v)| k.eq_ignore_ascii_case("authentication-results") && fails(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    fn html(body: &str) -> Vec<Block> {
        Letter::read(format!("Subject: x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{body}").as_bytes()).blocks
    }
    fn text(body: &str) -> Vec<Block> {
        Letter::read(format!("Subject: x\r\n\r\n{body}").as_bytes()).blocks
    }
    fn link(text: &str, to: &str) -> Block {
        Link { text: text.into(), to: to.into() }
    }

    #[test]
    fn who_wrote_it() {
        let of = |s: &str| {
            let (a, b) = sender(s);
            format!("{a}|{b}")
        };
        assert_eq!(of("\"Dupont, Anne-Charlotte\" <anne@exemple.fr>"), "Dupont, Anne-Charlotte|anne@exemple.fr");
        assert_eq!(of("=?utf-8?B?w4lsb8Ovc2UgUsOpZ25pZXI=?= <e@x.fr>"), "Éloïse Régnier|e@x.fr");
        assert_eq!(of("bob@x.fr"), "bob@x.fr|bob@x.fr");
        assert_eq!(of("bob@x.fr (Bob)"), "Bob|bob@x.fr");
        assert_eq!(of("<bob@x.fr>"), "bob@x.fr|bob@x.fr");
        assert_eq!(of(""), "|");
        let h = Head::read(7, 0, false, b"From: =?utf-8?q?=C3=A9ric?= <Eric@x.fr>\r\nSubject: =?utf-8?q?Re=3A?=\r\n d\xc3\xa9jeuner\r\nMessage-ID: <a.b@x.fr>\r\n\r\n");
        assert_eq!((h.initial().as_str(), h.subject.as_str(), h.id.as_str()), ("É", "Re: déjeuner", "a.b@x.fr"));
        assert_eq!(h.hue(), Head { address: "eric@x.fr".into(), ..Default::default() }.hue());
        assert_eq!(Head::default().initial(), "?");
    }
    #[test]
    fn when_it_arrived() {
        assert_eq!(arrival("01-Jan-1970 00:00:10 +0000"), Some(10));
        assert_eq!(arrival(" 1-Jan-1970 02:00:00 +0200"), Some(0));
        assert_eq!(arrival("31-Dec-1969 19:30:00 -0430"), Some(0));
        for bad in ["", "yesterday", "40-Jan-2026 00:00:00 +0000", "1-Foo-2026 00:00:00 +0000"] {
            assert_eq!(arrival(bad), None);
        }
    }
    #[test]
    fn a_page_becomes_text() {
        assert_eq!(
            html("<head><title>no</title></head><body><h1>Votre&nbsp;commande</h1><p>Bonjour <b>Anne</b>,<br>merci &amp; à bientôt.</p><ul><li>Un</li><li>Deux</li></ul><blockquote><p>Avant</p></blockquote></body>"),
            [Title("Votre commande".into()), Text("Bonjour Anne,\nmerci & à bientôt.".into()), Item("Un".into()), Item("Deux".into()), Quote("Avant".into())]
        );
        assert_eq!(html("<table><tr><td>Total</td><td>12&euro;</td></tr></table>"), [Text("Total 12€".into())]);
        // What only the list of mails shows, and the filling behind it.
        assert_eq!(html("<div style=\"display: none; max-height:0\">Vite<div>encore</div></div><span style='font-size:0px'>x</span><p>A&zwnj;&#847;b 1 < 2</p>"), [Text("Ab 1 < 2".into())]);
        assert_eq!(html("<!-- > --><style>p{}</style><p title=\"a>b\">Oui</p>"), [Text("Oui".into())]);
        assert!(html("<img src=\"https://x.fr/spy.gif\" alt=\"Logo\">").is_empty());
    }
    #[test]
    fn a_frame_without_size_hides_no_words() {
        // The way a mail for signing in is often built.
        let mail = "<!doctype html><html><head><title></title><style>p{margin:0}</style></head><body style=\"word-spacing:normal\"><div style=\"display:none;font-size:1px\">Vite</div><div><!--[if mso]><table><tr><td><![endif]--><table role=\"presentation\"><tbody><tr><td style=\"direction:ltr;font-size:0px;padding:20px 0\"><div style=\"font-size:0px;display:inline-block\"><table><tbody><tr><td align=\"left\" style=\"font-size:0px;padding:10px 25px\"><div style=\"font-family:Inter;font-size:24px\">Hey! Welcome back!</div></td></tr><tr><td style=\"font-size:0px\"><div style=\"font-size:16px\">You can <b>safely</b> ignore it.</div>&nbsp;x</td></tr><tr><td style=\"font-size:0px\"><table><tr><td><a href=\"https://x.fr/in\" style=\"font-size: 15px !important\">Sign in now</a></td></tr></table></td></tr></tbody></table></div></td></tr></tbody></table></div></body></html>";
        let want = [Text("Hey! Welcome back!".into()), Text("You can safely ignore it.".into()), link("Sign in now", "https://x.fr/in")];
        assert_eq!(html(mail), want);
        // Beside it words that are empty.
        let both = format!("Content-Type: multipart/alternative; boundary=B\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\n \r\n--B\r\nContent-Type: text/html\r\n\r\n{mail}\r\n--B--\r\n");
        assert_eq!(Letter::read(both.as_bytes()).blocks, want);
        // A share of nothing is nothing, and a cell nobody has closed ends where the next one begins.
        assert_eq!(html("<div style='font-size:0'><p style='font-size:2em'>a</p></div><p>b</p>"), [Text("b".into())]);
        assert_eq!(html("<table><tr><td style='font-size:0'>a<td>b</table>"), [Text("b".into())]);
        // Nothing else is there: then what is hidden, and a head without an end.
        assert_eq!(html("<div style='display:none'>Votre colis est là"), [Text("Votre colis est là".into())]);
        assert_eq!(html("<head><body><p>Oui</p>"), [Text("Oui".into())]);
    }
    #[test]
    fn links_are_kept_with_where_they_lead() {
        let url = "https://x.fr/?a=1&b=2";
        assert_eq!(html("<p><a href=\"https://x.fr/?a=1&amp;b=2\">Suivre le colis</a></p>"), [link("Suivre le colis", url)]);
        assert_eq!(html("<p>Voir <a href='https://x.fr/?a=1&amp;b=2'>ici</a>.</p>"), [Text("Voir ici.".into()), link("ici", url)]);
        // A picture says what it is, and the same place is named once.
        assert_eq!(html("<a href=\"https://x.fr/a\"><img alt=\"Offre\"></a><p><a href=\"https://x.fr/a\">Offre</a></p>").first(), Some(&link("Offre", "https://x.fr/a")));
        // Around a whole block.
        assert_eq!(html("<a href=\"https://x.fr/a\"><div>Lire</div></a>"), [link("Lire", "https://x.fr/a")]);
        for bad in ["javascript:alert(1)", "file:///c:/x.exe", "ms-settings:", "#top", "", "https://"] {
            assert_eq!(html(&format!("<p><a href=\"{bad}\">Clic</a></p>")), [Text("Clic".into())], "{bad}");
        }
        assert_eq!(host("https://www.banque.fr@evil.example:8443/x"), "evil.example");
        assert_eq!(host("mailto:a@b.fr?subject=x"), "a@b.fr");
        assert!(pretends("www.banque.fr", "https://evil.example/banque.fr") && pretends("https://banque.fr/x", "https://banque.fr.evil.example"));
        assert!(!pretends("banque.fr", "https://www.banque.fr/x") && !pretends("Ma banque", "https://evil.example") && !pretends("banque.fr", "https://click.banque.fr/x"));
    }
    #[test]
    fn plain_text_keeps_its_paragraphs() {
        let long = "Une ligne qui a été coupée par le programme parce que trop longue";
        assert_eq!(
            text(&format!("Bonjour,\r\n\r\n{long}\r\npour lui.\r\n\r\n- un\r\n- deux\r\n\r\nAnne\r\nParis\r\n> avant\r\n")),
            [Text("Bonjour,".into()), Text(format!("{long} pour lui.")), Item("un".into()), Item("deux".into()), Text("Anne\nParis".into()), Quote("avant".into())]
        );
        assert_eq!(text("Voir https://x.fr/a.\r\n"), [Text("Voir https://x.fr/a.".into()), link("https://x.fr/a", "https://x.fr/a")]);
        assert_eq!(text("https://x.fr/a\r\n"), [link("https://x.fr/a", "https://x.fr/a")]);
    }
    #[test]
    fn one_way_of_saying_it_and_what_is_attached() {
        let m = b"Subject: x\r\nContent-Type: multipart/mixed; boundary=A\r\n\r\n--A\r\nContent-Type: multipart/alternative; boundary=B\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\nplain\r\n--B\r\nContent-Type: text/html; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<p>Votre code : 482913</p><p>=E9t=E9</p>\r\n--B--\r\n--A\r\nContent-Type: application/pdf; name=\"facture mai.pdf\"\r\nContent-Disposition: attachment; filename=\"facture mai.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nAAAA\r\n--A\r\nContent-Type: image/png; name=logo.png\r\nContent-ID: <logo>\r\n\r\nAA\r\n--A--\r\n";
        let l = Letter::read(m);
        assert_eq!(l.blocks, [Text("Votre code : 482913".into()), Text("été".into())]);
        assert_eq!((l.code.as_deref(), l.files.as_slice(), l.cut), (Some("482913"), &["facture mai.pdf".to_string()][..], false));
        // A page with nothing in it is no better than the words.
        let m = b"Content-Type: multipart/alternative; boundary=B\r\n\r\n--B\r\n\r\nplain\r\n--B\r\nContent-Type: text/html\r\n\r\n<img src=x>\r\n--B--\r\n";
        assert_eq!(Letter::read(m).blocks, [Text("plain".into())]);
    }
    #[test]
    fn broken_pages_do_no_harm() {
        for s in ["<", "<a", "<a href=", "<a href=\"", "&", "&;", "<p style=\"display:none\">x", "</p></blockquote></a>", "<!--", "<style>", "\u{e9}<é>é", "<a href=\"https://x.fr\">é<br><br>é"] {
            html(s);
            text(s);
        }
        let many = "<p>a</p><p>b</p>".repeat(400);
        assert_eq!(html(&many).len(), BLOCKS);
        assert!(Letter::read(format!("Content-Type: text/html\r\n\r\n{many}").as_bytes()).cut);
    }
}
