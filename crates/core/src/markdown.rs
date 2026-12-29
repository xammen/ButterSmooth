// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Reads the Markdown that assistants write, as far as they use it, and finds the colours of code.
//!
//! An answer is read again whenever a few more words of it have come. While it is `open` its end is taken for what it will
//! most likely become: a word that is being made bold is bold at once, and no star is ever seen that is gone a moment later.

/// How a stretch of words looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    /// Where it leads to, in `Line::links`.
    pub link: Option<u16>,
}

/// `len` counts as Windows does, in UTF-16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub len: u32,
    pub look: Look,
}

/// Words without their signs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Line {
    pub text: String,
    pub spans: Vec<Span>,
    pub links: Vec<String>,
}
impl Line {
    pub fn plain(s: &str) -> Line {
        let mut l = Line::default();
        l.push(s, Look::default());
        l
    }
    fn push(&mut self, s: &str, look: Look) {
        let len = s.encode_utf16().count() as u32;
        if len == 0 {
            return;
        }
        self.text.push_str(s);
        match self.spans.last_mut() {
            Some(l) if l.look == look => l.len += len,
            _ => self.spans.push(Span { len, look }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Dot,
    Number(u32),
    Box(bool),
    /// Another paragraph of the item above.
    None,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Left,
    Center,
    Right,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Text,
    Head(u8),
    Item(Mark),
    /// The language it says it is in.
    Code(String),
    /// The first row is the heading.
    Table(Vec<Side>, Vec<Vec<Line>>),
    Rule,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Block {
    pub kind: Kind,
    /// How far it is moved in: the depth of the list it is in.
    pub depth: u8,
    /// How many quotes it is in.
    pub quote: u8,
    pub line: Line,
}

/// Deeper than this nobody can follow, and there would be no room.
const DEEPEST: usize = 5;
/// A table with more columns than this is none, and after so many cells it goes on as another one, or as words.
const WIDEST: usize = 40;
const CELLS: usize = 8000;
/// The most letters an address may have.
const FAR: usize = 4096;

fn fence(s: &str) -> Option<(char, usize, &str)> {
    let t = s.trim_start();
    let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.chars().take_while(|x| *x == c).count();
    let rest = t[n..].trim();
    (n >= 3 && (c == '~' || !rest.contains('`'))).then_some((c, n, rest))
}
fn rule(s: &str) -> bool {
    let mut c = s.chars().filter(|c| !c.is_whitespace());
    let Some(first) = c.next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    let mut n = 1;
    c.all(|x| {
        n += 1;
        x == first
    }) && n >= 3
}
fn heading(s: &str) -> Option<(u8, &str)> {
    let n = s.bytes().take_while(|c| *c == b'#').count();
    let rest = &s[n..];
    if !(1..=6).contains(&n) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let t = rest.trim();
    let bare = t.trim_end_matches('#');
    Some((n as u8, if bare.is_empty() || bare.ends_with(' ') { bare.trim_end() } else { t }))
}
/// The sign in front of an item, how far its words are from the left, and the words.
fn item(s: &str) -> Option<(Mark, usize, &str)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let (mark, n) = if (1..=9).contains(&digits) && matches!(s.as_bytes().get(digits), Some(b'.' | b')')) {
        (Mark::Number(s[..digits].parse().ok()?), digits + 1)
    } else if s.starts_with(['-', '*', '+', '•']) {
        (Mark::Dot, s.chars().next()?.len_utf8())
    } else {
        return None;
    };
    let rest = &s[n..];
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let words = rest.trim_start();
    for (sign, on) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(w) = words.strip_prefix(sign).filter(|w| w.starts_with(' ') && mark == Mark::Dot) {
            return Some((Mark::Box(on), n + 1, w.trim_start()));
        }
    }
    Some((mark, n + 1, words))
}
/// The cells of a row. A bar inside of code, or with a stroke before it, belongs to the words.
fn cells(s: &str) -> Vec<String> {
    let t = s.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let (mut out, mut now, mut code, mut esc) = (vec![], String::new(), false, false);
    for c in t.chars() {
        match c {
            '|' if esc => {
                now.pop();
                now.push('|');
            }
            '|' if !code => out.push(std::mem::take(&mut now).trim().to_string()),
            _ => {
                code ^= c == '`';
                now.push(c);
            }
        }
        esc = c == '\\' && !esc;
    }
    if !now.trim().is_empty() {
        out.push(now.trim().to_string());
    }
    out
}
fn sides(s: &str) -> Option<Vec<Side>> {
    if !s.contains('-') || !s.contains('|') && !s.contains(':') {
        return None;
    }
    let of = |c: &String| {
        let bare = c.trim_matches(':');
        (!bare.is_empty() && bare.bytes().all(|b| b == b'-')).then(|| match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Side::Center,
            (false, true) => Side::Right,
            _ => Side::Left,
        })
    };
    let v = cells(s);
    (!v.is_empty()).then(|| v.iter().map(of).collect())?
}

/// `open`: more of it is still to come.
pub fn parse(text: &str, open: bool) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    let lines: Vec<&str> = text.lines().collect();
    // Whether the last line is all there.
    let whole = !open || text.ends_with('\n');
    // Where the words of the items around this line begin.
    let mut lists: Vec<usize> = vec![];
    // The paragraph that goes on in the next line.
    let mut words: Option<(Kind, u8, u8, String)> = None;
    let mut blank = false;
    let mut i = 0;
    macro_rules! done {
        ($last:expr) => {
            if let Some((kind, depth, quote, s)) = words.take() {
                let line = inline(s.trim_end(), open && $last);
                // A sign that has only just come has nothing to say yet.
                if !line.text.is_empty() || matches!(kind, Kind::Item(m) if m != Mark::None) {
                    out.push(Block { kind, depth, quote, line });
                }
            }
        };
    }
    while i < lines.len() {
        let (mut s, last) = (lines[i], i + 1 == lines.len());
        i += 1;
        let mut quote = 0;
        while let Some(rest) = s.trim_start().strip_prefix('>').filter(|_| s.len() - s.trim_start().len() < 4) {
            s = rest.strip_prefix(' ').unwrap_or(rest);
            quote = (quote + 1).min(DEEPEST as u8);
        }
        let t = s.trim_start();
        let wide = |s: &str| s.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>();
        let indent = wide(&s[..s.len() - t.len()]);
        if t.is_empty() {
            done!(false);
            blank = true;
            continue;
        }
        let gap = std::mem::take(&mut blank);
        if words.as_ref().is_some_and(|w| w.2 != quote) {
            done!(false);
        }
        // After a gap whatever stands further left than the words of an item has left it.
        if gap || item(t).is_some() {
            while lists.last().is_some_and(|l| indent + 1 < *l) {
                lists.pop();
            }
        }
        let depth = |l: &Vec<usize>| l.len().min(DEEPEST) as u8;
        if let Some((sign, n, lang)) = fence(s) {
            done!(false);
            let inside = depth(&lists);
            let mut code = String::new();
            let mut closed = false;
            while i < lines.len() {
                let l = lines[i];
                i += 1;
                if fence(l).is_some_and(|f| f.0 == sign && f.1 >= n && f.2.is_empty()) {
                    closed = true;
                    break;
                }
                // Less what the whole block is moved in.
                let cut = l.bytes().take(indent).take_while(|b| *b == b' ').count();
                code.push_str(&l[cut..]);
                code.push('\n');
            }
            if !closed && !whole {
                // The first strokes of the end are no code.
                let body = code.trim_end_matches('\n');
                let last = body.rfind('\n').map_or(0, |i| i + 1);
                if body[last..].trim_start().chars().all(|c| c == sign) {
                    code.truncate(last);
                }
            }
            let code = code.trim_end_matches('\n').replace('\t', "    ");
            // The rest of its name may still be on the way.
            let lang = if last && !whole { "" } else { lang.split([' ', ',', '{']).next().unwrap_or("") };
            out.push(Block { kind: Kind::Code(lang.to_lowercase()), depth: inside, quote, line: Line::plain(&code) });
            continue;
        }
        if let Some((n, h)) = heading(t).filter(|_| indent < 4) {
            done!(false);
            lists.clear();
            if !h.is_empty() {
                out.push(Block { kind: Kind::Head(n), depth: 0, quote, line: inline(h, open && last) });
            }
            continue;
        }
        if rule(t) {
            // Three of them could still be the beginning of something else.
            done!(false);
            if !(last && !whole) {
                lists.clear();
                out.push(Block { kind: Kind::Rule, depth: 0, quote, line: Line::default() });
            }
            continue;
        }
        if t.contains('|') && words.as_ref().is_none_or(|w| w.0 == Kind::Text) {
            let next = lines.get(i).map(|l| l.trim_start_matches(['>', ' ']));
            let cols = next.and_then(sides);
            let head = cells(t);
            // Before its second line has come, what begins with a bar is a table all the same.
            let soon = open && t.starts_with('|') && next.is_none_or(|n| i + 1 == lines.len() && !whole && (n.is_empty() || n.bytes().all(|b| b"|-: ".contains(&b))));
            if (soon || cols.as_ref().is_some_and(|c| c.len() == head.len())) && head.len() <= WIDEST {
                done!(false);
                let count = head.len();
                let mut rows = vec![];
                if next.is_some() || whole {
                    rows.push(head);
                }
                i = (i + 1).min(lines.len());
                while cols.is_some() && i < lines.len() {
                    let l = lines[i].trim_start_matches(['>', ' ']);
                    if l.trim().is_empty() || !l.contains('|') && !(i + 1 == lines.len() && !whole) {
                        break;
                    }
                    i += 1;
                    if i < lines.len() || whole {
                        let mut c = cells(l);
                        c.resize(count, String::new());
                        rows.push(c);
                    }
                    if rows.len() * count >= CELLS {
                        break;
                    }
                }
                if !rows.is_empty() {
                    let rows = rows.iter().map(|r| r.iter().map(|c| inline(&c.replace("<br>", "\n").replace("<br/>", "\n"), false)).collect()).collect();
                    let cols = cols.filter(|c| c.len() == count).unwrap_or(vec![Side::Left; count]);
                    out.push(Block { kind: Kind::Table(cols, rows), depth: depth(&lists), quote, line: Line::default() });
                }
                continue;
            }
        }
        if let Some((mark, n, w)) = item(t) {
            done!(false);
            let d = depth(&lists);
            lists.push(indent + n);
            words = Some((Kind::Item(mark), d, quote, w.to_string()));
        } else if open && last && !whole && (t.bytes().all(|b| b"-*+#_`~>".contains(&b)) || t.len() < 10 && t.trim_end_matches(['.', ')']).bytes().all(|b| b.is_ascii_digit())) {
            // It may become an item, a heading or a fence.
            done!(false);
        } else if let Some(w) = &mut words {
            w.3.push('\n');
            w.3.push_str(t);
        } else {
            let inside = !lists.is_empty() && (gap || indent > 0) && indent + 1 >= lists[0];
            if !inside {
                lists.clear();
            }
            let kind = if inside { Kind::Item(Mark::None) } else { Kind::Text };
            words = Some((kind, depth(&lists).saturating_sub(inside as u8), quote, t.to_string()));
        }
        if last {
            done!(true);
        }
    }
    done!(true);
    out
}

/// Where an answer may lead to. Everything else that looks like a link is only words.
pub fn leads(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    (["https://", "http://"].iter().any(|p| l.strip_prefix(p).is_some_and(|h| h.starts_with(|c: char| c.is_alphanumeric() || c == '['))) || l.starts_with("mailto:"))
        && url.len() <= FAR
        && !url.contains(|c: char| c.is_control() || c.is_whitespace() || crate::letter::unseen(c) || matches!(c, '"' | '<' | '>' | '\u{200c}' | '\u{200d}'))
}

struct Node {
    text: String,
    look: Look,
}
struct Delim {
    node: usize,
    sign: char,
    count: usize,
    opens: bool,
    closes: bool,
}

/// More signs than this in one paragraph are no emphasis but a joke, and looking for pairs would take for ever.
const SIGNS: usize = 400;

/// The words of a paragraph, and how they look.
pub fn inline(s: &str, open: bool) -> Line {
    words(s, open, false)
}
/// `within`: these are the words of a link, and there are no links in links.
fn words(s: &str, open: bool, within: bool) -> Line {
    let c: Vec<char> = s.chars().collect();
    // Looked for once and not again from each of them: somebody may write thousands that are never closed.
    let (ends, rounds) = if within { Default::default() } else { (partners(&c, '[', ']', None), partners(&c, '(', ')', Some('\n'))) };
    // Up to here there is nothing that could end an address.
    let mut edge = 0;
    // So many strokes one after the other come no more, so nobody has to look for them again.
    let mut never: Vec<usize> = vec![];
    let mut nodes: Vec<Node> = vec![];
    let mut delims: Vec<Delim> = vec![];
    let mut links: Vec<String> = vec![];
    let mut now = String::new();
    let mut i = 0;
    macro_rules! flush {
        () => {
            if !now.is_empty() {
                nodes.push(Node { text: std::mem::take(&mut now), look: Look::default() });
            }
        };
    }
    let mut keep = |url: String| -> Option<u16> {
        if !leads(&url) || links.len() > 999 {
            return None;
        }
        Some(links.iter().position(|l| *l == url).unwrap_or_else(|| {
            links.push(url);
            links.len() - 1
        }) as u16)
    };
    while i < c.len() {
        let site = match c[i] {
            '<' => angle(&c[i..]).unwrap_or(0),
            'h' if i == 0 || !c[i - 1].is_alphanumeric() => bare(&c, i, &mut edge),
            _ => 0,
        };
        match c[i] {
            '\\' if c.get(i + 1).is_some_and(|n| n.is_ascii_punctuation()) => {
                now.push(c[i + 1]);
                i += 2;
            }
            '`' => {
                let n = c[i..].iter().take_while(|x| **x == '`').count();
                let mut j = i + n;
                let end = loop {
                    if never.contains(&n) {
                        break None;
                    }
                    let Some(k) = c[j..].iter().position(|x| *x == '`').map(|k| k + j) else { break None };
                    let m = c[k..].iter().take_while(|x| **x == '`').count();
                    if m == n {
                        break Some(k);
                    }
                    j = k + m;
                };
                let (to, next) = match end {
                    Some(k) => (k, k + n),
                    None if open => (c.len(), c.len()),
                    None => {
                        never.push(n);
                        now.extend(&c[i..i + n]);
                        i += n;
                        continue;
                    }
                };
                flush!();
                let mut t: String = c[i + n..to].iter().map(|c| if *c == '\n' { ' ' } else { *c }).collect();
                if t.len() > 2 && t.starts_with(' ') && t.ends_with(' ') && !t.trim().is_empty() {
                    t = t[1..t.len() - 1].into();
                }
                if !t.is_empty() {
                    nodes.push(Node { text: t, look: Look { code: true, ..Look::default() } });
                }
                i = next;
            }
            '!' if c.get(i + 1) == Some(&'[') => i += 1,
            '[' if !within => match bracket(&c, i, ends[i], &rounds, open) {
                Some((text, url, next)) => {
                    flush!();
                    let inner = words(&text, false, true);
                    // Words that name another house than the one they lead to do not stand there alone.
                    let real = url.as_ref().filter(|u| leads(u) && crate::letter::pretends(&inner.text, u)).map(|u| crate::letter::host(u).to_string());
                    let link = url.and_then(&mut keep);
                    let mut at = 0;
                    let units: Vec<u16> = inner.text.encode_utf16().collect();
                    for s in &inner.spans {
                        let t = String::from_utf16_lossy(&units[at..at + s.len as usize]);
                        at += s.len as usize;
                        nodes.push(Node { text: t, look: Look { link, ..s.look } });
                    }
                    nodes.extend(real.map(|r| Node { text: format!(" ({r})"), look: Look { link, ..Look::default() } }));
                    i = next;
                }
                None => {
                    now.push('[');
                    i += 1;
                }
            },
            '<' if site > 0 => {
                let url: String = c[i + 1..i + site].iter().collect();
                flush!();
                let link = keep(url.clone());
                nodes.push(Node { text: url.trim_start_matches("mailto:").into(), look: Look { link, ..Look::default() } });
                i += site + 1;
            }
            'h' if site > 0 => {
                let url: String = c[i..i + site].iter().collect();
                flush!();
                let link = keep(url.clone());
                nodes.push(Node { text: url, look: Look { link, ..Look::default() } });
                i += site;
            }
            sign @ ('*' | '_' | '~') => {
                let n = c[i..].iter().take_while(|x| **x == sign).count();
                let (before, after) = (i.checked_sub(1).map_or(' ', |i| c[i]), c.get(i + n).copied().unwrap_or(' '));
                let punct = |c: char| c.is_ascii_punctuation() || matches!(c, '«' | '»' | '“' | '”' | '’' | '…' | '—' | '–');
                let left = !after.is_whitespace() && (!punct(after) || before.is_whitespace() || punct(before));
                let right = !before.is_whitespace() && (!punct(before) || after.is_whitespace() || punct(after));
                let (mut opens, mut closes) = (left, right);
                if sign == '_' {
                    (opens, closes) = (left && (!right || punct(before)), right && (!left || punct(after)));
                }
                if sign == '~' && n != 2 {
                    (opens, closes) = (false, false);
                }
                flush!();
                if open && i + n == c.len() {
                    // Whatever this becomes: what it could close is closed at the end anyway, and what it could open is empty.
                    break;
                }
                nodes.push(Node { text: std::iter::repeat_n(sign, n).collect(), look: Look::default() });
                if (opens || closes) && delims.len() < SIGNS {
                    delims.push(Delim { node: nodes.len() - 1, sign, count: n, opens, closes });
                }
                i += n;
            }
            x => {
                now.push(x);
                i += 1;
            }
        }
    }
    flush!();
    pairs(&mut nodes, &mut delims, open);
    let mut line = Line { links, ..Line::default() };
    for n in &nodes {
        let (text, spans) = (&n.text, n.look);
        line.push(text, spans);
    }
    line
}

fn dress(nodes: &mut [Node], sign: char, n: usize) {
    for x in nodes {
        match (sign, n) {
            ('~', _) => x.look.strike = true,
            (_, 2) => x.look.bold = true,
            _ => x.look.italic = true,
        }
    }
}
/// Find what belongs together, from the inside out.
fn pairs(nodes: &mut [Node], d: &mut [Delim], open: bool) {
    let mut close = 0;
    while close < d.len() {
        if !d[close].closes || d[close].count == 0 {
            close += 1;
            continue;
        }
        let fits = |o: &Delim, c: &Delim| {
            o.sign == c.sign && o.opens && o.count > 0 && !((o.closes || c.opens) && (o.count + c.count).is_multiple_of(3) && !(o.count.is_multiple_of(3) && c.count.is_multiple_of(3)))
        };
        let Some(from) = (0..close).rev().find(|o| fits(&d[*o], &d[close])) else {
            close += 1;
            continue;
        };
        let n = if d[from].count >= 2 && d[close].count >= 2 { 2 } else { 1 };
        dress(&mut nodes[d[from].node + 1..d[close].node], d[close].sign, n);
        for i in [from, close] {
            d[i].count -= n;
            let sign = d[i].sign;
            nodes[d[i].node].text = std::iter::repeat_n(sign, d[i].count).collect();
        }
        d[from + 1..close].iter_mut().for_each(|x| x.count = 0);
    }
    if open {
        // What is still waiting for its other half gets it at the end.
        for o in d.iter().filter(|o| o.opens && !o.closes && o.count > 0) {
            let mut left = o.count;
            while left > 0 {
                let n = left.min(2);
                dress(&mut nodes[o.node + 1..], o.sign, n);
                left -= n;
            }
            nodes[o.node].text.clear();
        }
    }
}
/// For each bracket the one that closes it. None reaches over a `wall`.
fn partners(c: &[char], opens: char, closes: char, wall: Option<char>) -> Vec<Option<usize>> {
    let mut ends = vec![None; c.len()];
    let mut wait = vec![];
    for (j, x) in c.iter().enumerate() {
        if *x == opens {
            wait.push(j);
        } else if *x == closes {
            if let Some(at) = wait.pop() {
                ends[at] = Some(j);
            }
        } else if Some(*x) == wall {
            wait.clear();
        }
    }
    ends
}
/// Where `<address>` ends.
fn angle(c: &[char]) -> Option<usize> {
    let n = 1 + c.iter().skip(1).take(FAR + 1).position(|x| *x == '>' || *x == '<' || x.is_whitespace())?;
    (c[n] == '>' && leads(&c[1..n].iter().collect::<String>())).then_some(n)
}
/// `[words](address "title")`: the words, the address, and what comes after. While it is open the address is not shown.
fn bracket(c: &[char], at: usize, end: Option<usize>, rounds: &[Option<usize>], open: bool) -> Option<(String, Option<String>, usize)> {
    // Its other half may still come.
    let Some(end) = end else { return open.then(|| (c[at + 1..].iter().collect(), None, c.len())) };
    let text = || c[at + 1..end].iter().collect::<String>();
    if open && end + 1 == c.len() {
        return Some((text(), None, c.len()));
    }
    if c.get(end + 1) != Some(&'(') {
        return None;
    }
    if let Some(j) = rounds[end + 1].filter(|j| j - end <= FAR + 300) {
        let inside: String = c[end + 2..j].iter().collect();
        let url = inside.trim().split([' ', '\t']).next().unwrap_or("").trim_matches(['<', '>']).to_string();
        return Some((text(), Some(url), j + 1));
    }
    (open && c.len() - end <= FAR && !c[end..].contains(&'\n')).then(|| (text(), None, c.len()))
}
/// How long an address is that somebody has simply written down at that place. A full stop after it is not part of it. `edge`:
/// where the next sign stands that ends one, if that was looked for already.
fn bare(all: &[char], at: usize, edge: &mut usize) -> usize {
    let c = &all[at..];
    let starts = |p: &str| c.len() > p.len() && p.chars().zip(c).all(|(a, b)| a == *b);
    if !starts("https://") && !starts("http://") {
        return 0;
    }
    if *edge <= at {
        *edge = at + c.iter().take_while(|x| !x.is_whitespace() && !matches!(x, '<' | '>' | '"' | '`' | '*' | '|' | '«' | '»' | '“' | '”')).count();
    }
    let mut n = (*edge - at).min(FAR + 1);
    let after = |x: char| matches!(x, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '’' | ']' | '_');
    if n > FAR && c[n - 1] != ')' && !after(c[n - 1]) {
        // Too long, and nothing of it can be left out.
        return 0;
    }
    let many = |s: char| c[..n].iter().filter(|x| **x == s).count();
    let (starts, mut closes) = (many('('), many(')'));
    while n > 0 {
        let last = c[n - 1];
        let odd = last == ')' && closes > starts;
        if !after(last) && !odd {
            break;
        }
        closes -= (last == ')') as usize;
        n -= 1;
    }
    if leads(&c[..n].iter().collect::<String>()) {
        n
    } else {
        0
    }
}

/// What a piece of code is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ink {
    #[default]
    Plain,
    Word,
    Text,
    Number,
    Note,
    Name,
}
/// What goes on from one line into the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Carry {
    #[default]
    None,
    Note,
    Text(char),
}

struct Tongue {
    names: &'static str,
    /// What begins a note that ends with the line, and what holds a longer one.
    line: &'static [&'static str],
    long: Option<(&'static str, &'static str)>,
    /// What texts stand in. Those in the second go on over the end of a line.
    quotes: &'static str,
    wide: &'static str,
    words: &'static str,
}
const TONGUES: &[Tongue] = &[
    Tongue {
        names: "python py python3 gdscript",
        line: &["#"],
        long: None,
        quotes: "\"'",
        wide: "",
        words: "False None True and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return self try while with yield",
    },
    Tongue {
        names: "rust rs",
        line: &["//"],
        long: Some(("/*", "*/")),
        quotes: "\"",
        wide: "\"",
        words: "Self as async await box break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while",
    },
    Tongue {
        names: "javascript js jsx typescript ts tsx mjs vue svelte",
        line: &["//"],
        long: Some(("/*", "*/")),
        quotes: "\"'`",
        wide: "`",
        words: "abstract any as async await boolean break case catch class const continue debugger default delete do else enum export extends false finally for from function get if implements import in instanceof interface keyof let new null number of private protected public readonly return set static string super switch this throw true try type typeof undefined var void while yield",
    },
    Tongue {
        names: "c h cpp c++ cc hpp cs csharp c# java kotlin kt swift go golang dart scala php zig glsl hlsl wgsl objc arduino ino",
        line: &["//"],
        long: Some(("/*", "*/")),
        quotes: "\"'",
        wide: "",
        words: "abstract alignas auto async await base bool boolean break byte case catch chan char class companion const constexpr continue data default defer delegate delete do double else enum event explicit export extends extension extern false final finally fixed float for foreach friend fun func function go goto guard if implements import in include init inline int interface internal is let lock long map namespace native new nil null nullptr object operator out override package params private protected protocol public range readonly record ref return sbyte sealed select self short signed sizeof static string struct super switch synchronized template this throw throws true try type typedef typename uint ulong union unsafe unsigned using val var virtual void volatile when where while yield",
    },
    Tongue {
        names: "bash sh shell zsh console fish dockerfile docker makefile make",
        line: &["#"],
        long: None,
        quotes: "\"'",
        wide: "\"'",
        words: "ADD ARG CMD COPY ENTRYPOINT ENV EXPOSE FROM RUN USER VOLUME WORKDIR alias break case cd continue do done echo elif else esac exit export fi for function if in local read return select set source sudo then unset until while",
    },
    Tongue {
        names: "powershell ps1 pwsh ps",
        line: &["#"],
        long: Some(("<#", "#>")),
        quotes: "\"'",
        wide: "",
        words: "begin break catch class continue do else elseif end exit filter finally for foreach function if in param process return switch throw trap try until using while",
    },
    Tongue {
        names: "sql mysql postgres postgresql sqlite plsql tsql",
        line: &["--"],
        long: Some(("/*", "*/")),
        quotes: "'\"",
        wide: "'",
        words: "ADD ALL ALTER AND AS ASC BEGIN BETWEEN BY CASE CHECK COLUMN COMMIT CONSTRAINT COPY CREATE CROSS DATABASE DEFAULT DELETE DESC DISTINCT DROP ELSE END EXISTS FOREIGN FROM FULL FUNCTION GROUP HAVING IF IN INDEX INNER INSERT INTO IS JOIN KEY LEFT LIKE LIMIT NOT NULL OFFSET ON OR ORDER OUTER OVER PARTITION PRIMARY REFERENCES RETURNING RIGHT ROLLBACK SELECT SET TABLE THEN TO UNION UNIQUE UPDATE USING VALUES VIEW WHEN WHERE WITH",
    },
    Tongue { names: "lua", line: &["--"], long: Some(("--[[", "]]")), quotes: "\"'", wide: "", words: "and break do else elseif end false for function goto if in local nil not or repeat return then true until while" },
    Tongue {
        names: "ruby rb elixir ex r julia jl perl pl nix",
        line: &["#"],
        long: None,
        quotes: "\"'",
        wide: "",
        words: "BEGIN END FALSE NULL TRUE alias and begin break case catch class def defmodule do else elsif end ensure false fn for function if import in inherit let library local loop module my next nil not or package print puts raise repeat require rescue return self struct sub super then true undef unless until use using when while with yield",
    },
    Tongue { names: "json json5 jsonc", line: &["//"], long: Some(("/*", "*/")), quotes: "\"", wide: "", words: "false null true" },
    Tongue { names: "yaml yml toml ini conf cfg env properties", line: &["#", ";"], long: None, quotes: "\"'", wide: "", words: "false no null off on true yes" },
    Tongue {
        names: "css scss sass less",
        line: &["//"],
        long: Some(("/*", "*/")),
        quotes: "\"'",
        wide: "",
        words: "@import @keyframes @layer @media @mixin @include @supports @use absolute auto block fixed flex grid hidden important inherit inline none relative solid sticky",
    },
    Tongue { names: "html xml svg xhtml htm", line: &[], long: Some(("<!--", "-->")), quotes: "\"'", wide: "\"'", words: "" },
];
/// Anything else: texts and numbers, but no words, as nobody knows which those are.
const ANY: Tongue = Tongue { names: "", line: &[], long: None, quotes: "\"", wide: "", words: "" };

/// The colours of a few lines of code: how many UTF-16 units of which. `carry`: what the lines before left open.
pub fn colours(lang: &str, code: &str, carry: &mut Carry) -> Vec<(u32, Ink)> {
    let known = TONGUES.iter().find(|t| !lang.is_empty() && t.names.split(' ').any(|n| n == lang));
    let t = known.unwrap_or(&ANY);
    let c: Vec<char> = code.chars().collect();
    let mut out: Vec<(u32, Ink)> = vec![];
    if known.is_none() && !lang.is_empty() || matches!(lang, "" | "text" | "txt" | "plaintext" | "diff" | "markdown" | "md") {
        return vec![(code.encode_utf16().count() as u32, Ink::Plain)];
    }
    let mut put = |from: usize, to: usize, ink: Ink| {
        let len: usize = c[from..to].iter().map(|c| c.len_utf16()).sum();
        match out.last_mut() {
            Some(l) if l.1 == ink => l.0 += len as u32,
            _ if len > 0 => out.push((len as u32, ink)),
            _ => {}
        }
    };
    let starts = |at: usize, s: &str| s.chars().enumerate().all(|(n, x)| c.get(at + n) == Some(&x));
    // Where a text ends that has begun, and whether it does.
    let text_end = |mut i: usize, q: char, wide: bool| {
        while i < c.len() {
            match c[i] {
                '\\' if !matches!(t.names, "sql mysql postgres postgresql sqlite plsql tsql") => i += 1,
                x if x == q => return (i + 1, true),
                '\n' if !wide => return (i, true),
                _ => {}
            }
            i += 1;
        }
        (c.len(), !wide)
    };
    let mut i = 0;
    match *carry {
        Carry::None => {}
        Carry::Note => {
            let end = t.long.map_or("", |l| l.1);
            i = (0..c.len()).find(|i| starts(*i, end)).map_or(c.len(), |i| i + end.chars().count());
            put(0, i, Ink::Note);
            *carry = if i == c.len() && !c.is_empty() && !code.ends_with(end) { Carry::Note } else { Carry::None };
        }
        Carry::Text(q) => {
            let (to, whole) = text_end(0, q, true);
            put(0, to, Ink::Text);
            (i, *carry) = (to, if whole { Carry::None } else { Carry::Text(q) });
        }
    }
    let markup = t.names.starts_with("html");
    let mut tag = false;
    while i < c.len() {
        let x = c[i];
        if let Some((a, b)) = t.long.filter(|l| starts(i, l.0)) {
            let from = i + a.chars().count();
            let end = (from..c.len()).find(|i| starts(*i, b)).map(|i| i + b.chars().count());
            put(i, end.unwrap_or(c.len()), Ink::Note);
            if end.is_none() {
                *carry = Carry::Note;
            }
            i = end.unwrap_or(c.len());
        } else if t.line.iter().any(|l| starts(i, l)) && (i == 0 || !matches!(c[i - 1], ':' | '$' | '\\') && (x != '#' && x != ';' || c[i - 1].is_whitespace())) {
            let end = c[i..].iter().position(|c| *c == '\n').map_or(c.len(), |n| i + n);
            put(i, end, Ink::Note);
            i = end;
        } else if t.quotes.contains(x) && (!markup || tag) {
            // The other marks of a word such as `don't`, or of a lifetime, hold no text.
            let (to, whole) = text_end(i + 1, x, t.wide.contains(x));
            put(i, to, Ink::Text);
            if !whole {
                *carry = Carry::Text(x);
            }
            i = to;
        } else if markup {
            let name = tag && i > 0 && matches!(c[i - 1], '<' | '/') && x.is_alphabetic();
            if name {
                let to = c[i..].iter().position(|c| !c.is_alphanumeric() && *c != '-' && *c != ':').map_or(c.len(), |n| i + n);
                put(i, to, Ink::Word);
                i = to;
                continue;
            }
            tag = (tag || x == '<') && x != '>';
            put(i, i + 1, Ink::Plain);
            i += 1;
        } else if x.is_ascii_digit() {
            let to = c[i..].iter().position(|c| !c.is_ascii_alphanumeric() && *c != '.' && *c != '_').map_or(c.len(), |n| i + n);
            put(i, to, Ink::Number);
            i = to;
        } else if x.is_alphabetic() || matches!(x, '_' | '@' | '$') {
            let to = c[i + 1..].iter().position(|c| !c.is_alphanumeric() && *c != '_').map_or(c.len(), |n| i + 1 + n);
            let word: String = c[i..to].iter().collect();
            let sql = t.names.starts_with("sql");
            let is = t.words.split(' ').any(|w| w == word || sql && w.eq_ignore_ascii_case(&word));
            let called = c.get(to) == Some(&'(') || c.get(to) == Some(&'!') && t.names.starts_with("rust");
            let big = word.chars().next().is_some_and(char::is_uppercase) && word.chars().any(char::is_lowercase);
            put(
                i,
                to,
                if is {
                    Ink::Word
                } else if (called || big) && !t.words.is_empty() {
                    Ink::Name
                } else {
                    Ink::Plain
                },
            );
            i = to;
        } else {
            put(i, i + 1, Ink::Plain);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(s: &str) -> Vec<(Kind, u8, String)> {
        parse(s, false).into_iter().map(|b| (b.kind, b.depth, b.line.text)).collect()
    }
    /// The words that look so.
    fn those(l: &Line, f: fn(&Look) -> bool) -> Vec<String> {
        let units: Vec<u16> = l.text.encode_utf16().collect();
        let mut at = 0;
        let mut out = vec![];
        for s in &l.spans {
            if f(&s.look) {
                out.push(String::from_utf16_lossy(&units[at..at + s.len as usize]));
            }
            at += s.len as usize;
        }
        assert_eq!(at, units.len());
        out
    }

    #[test]
    fn blocks() {
        let s = "# Voyage ##\nUn mot\net un autre\n\n---\n> cité\n> encore\n\n1. un\n2) deux\n   suite\n\n   autre paragraphe\n   - dedans\n- [x] fait\n- [ ] à faire\n\nfin";
        assert_eq!(
            kinds(s),
            [
                (Kind::Head(1), 0, "Voyage"),
                (Kind::Text, 0, "Un mot\net un autre"),
                (Kind::Rule, 0, ""),
                (Kind::Text, 0, "cité\nencore"),
                (Kind::Item(Mark::Number(1)), 0, "un"),
                (Kind::Item(Mark::Number(2)), 0, "deux\nsuite"),
                (Kind::Item(Mark::None), 0, "autre paragraphe"),
                (Kind::Item(Mark::Dot), 1, "dedans"),
                (Kind::Item(Mark::Box(true)), 0, "fait"),
                (Kind::Item(Mark::Box(false)), 0, "à faire"),
                (Kind::Text, 0, "fin"),
            ]
            .map(|(k, d, s)| (k, d, s.to_string()))
        );
        assert_eq!(parse("> a\n> > b", false).iter().map(|b| b.quote).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(kinds("2024. C’est l’année")[0].0, Kind::Item(Mark::Number(2024)));
        assert_eq!(kinds("#hashtag")[0].0, Kind::Text);
        assert_eq!(kinds("- a\n  - b\n    - c\n  - d\n- e").iter().map(|k| k.1).collect::<Vec<_>>(), [0, 1, 2, 1, 0]);
    }
    #[test]
    fn code_keeps_every_sign() {
        let s = "- voici\n  ```Rust ignore\n  fn a() {\n  \tb*c*d\n\n  }\n  ```\nsuite";
        let k = kinds(s);
        assert_eq!(k[1], (Kind::Code("rust".into()), 1, "fn a() {\n    b*c*d\n\n}".into()));
        assert_eq!(k[2].2, "suite");
        // A fence in another one, and one that never ends.
        assert_eq!(kinds("````md\n```js\nx\n```\n````")[0].2, "```js\nx\n```");
        assert_eq!(kinds("```\n<b>*a*</b>")[0].2, "<b>*a*</b>");
    }
    #[test]
    fn tables() {
        let s = "Voici :\n| Nom | Prix |\n|:--|--:|\n| Train `a|b` | **12** |\n| Bus \\| car |\n\naprès";
        let b = parse(s, false);
        let Kind::Table(cols, rows) = &b[1].kind else { panic!("{b:?}") };
        assert_eq!(cols, &[Side::Left, Side::Right]);
        let text: Vec<Vec<&str>> = rows.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect()).collect();
        assert_eq!(text, [vec!["Nom", "Prix"], vec!["Train a|b", "12"], vec!["Bus | car", ""]]);
        assert!(rows[1][1].spans[0].look.bold);
        assert_eq!((b.len(), b[2].line.text.as_str()), (3, "après"));
        assert_eq!(kinds("a | b\nc")[0].2, "a | b\nc");
    }
    #[test]
    fn emphasis() {
        let l = inline("un **mot *très* fort**, _ici_, a*b, snake_case_name, 2 * 3 * 4, ~~non~~ et `**x**`", false);
        assert_eq!(l.text, "un mot très fort, ici, a*b, snake_case_name, 2 * 3 * 4, non et **x**");
        assert_eq!(those(&l, |k| k.bold), ["mot ", "très", " fort"]);
        assert_eq!(those(&l, |k| k.italic), ["très", "ici"]);
        assert_eq!((those(&l, |k| k.strike), those(&l, |k| k.code)), (vec!["non".to_string()], vec!["**x**".to_string()]));
        let l = inline("***tout*** \\*rien\\* **«a»** é", false);
        assert_eq!(l.text, "tout *rien* «a» é");
        assert!(l.spans[0].look.bold && l.spans[0].look.italic);
        assert_eq!(inline("**sans fin", false).text, "**sans fin");
    }
    #[test]
    fn links_lead_only_to_the_web() {
        let l = inline(
            "Voir [le **site**](https://a.org/x_(y) \"titre\"), https://b.org/a_b_c. ou <mailto:a@b.org> ; [non](javascript:alert(1)) [ni](file:///c:/x.exe) ![img](https://c.org/i.png)",
            false,
        );
        assert_eq!(l.links, ["https://a.org/x_(y)", "https://b.org/a_b_c", "mailto:a@b.org", "https://c.org/i.png"]);
        assert_eq!(those(&l, |k| k.link.is_some()), ["le ", "site", "https://b.org/a_b_c", "a@b.org", "img"]);
        assert!(l.text.contains("non ni") && !l.text.contains("javascript"));
        for bad in ["ms-settings:", "https:// x", "http://", "\\\\server\\x", "C:\\a.exe", "https://a\"b", "https://a.org/\u{7}"] {
            assert!(!leads(bad), "{bad}");
        }
        assert_eq!(inline("tableau[0] et [note]", false).text, "tableau[0] et [note]");
    }
    /// Whatever has come so far, no sign shows that is gone a moment later, and what is there stays there.
    #[test]
    fn an_open_end_shows_no_signs() {
        let l = inline("un **mot", true);
        assert_eq!((l.text.as_str(), those(&l, |k| k.bold)), ("un mot", vec!["mot".to_string()]));
        for s in ["un *", "un **", "un `", "un ~~", "un **mot*", "un [lien](https://a", "un **mot**"] {
            let t = inline(s, true).text;
            assert!(!t.contains(['*', '`', '~', '(']), "{s}: {t}");
        }
        for s in ["a\n\n#", "a\n\n-", "a\n\n12.", "a\n\n``", "a\n\n---", "a\n\n| Nom | P", "a\n\n>"] {
            assert_eq!(parse(s, true).len(), 1, "{s}: {:?}", parse(s, true));
        }
        assert!(matches!(&parse("| a | b |\n|--", true)[0].kind, Kind::Table(_, r) if r.len() == 1));
        assert!(matches!(&parse("| a | b |\n|--|--|\n| 1 | 2 |\n| 3 |", true)[0].kind, Kind::Table(_, r) if r.len() == 2));
        let code = parse("```rust\nlet a;\n``", true);
        assert_eq!((code.len(), code[0].line.text.as_str()), (1, "let a;"));
    }
    #[test]
    fn an_answer_only_grows() {
        let s =
            "## Plan\n\nLe **train** part à *8 h*, voir [ici](https://a.org).\n\n1. Un `mot`\n2. Deux\n   - trois **quatre**\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```py\nprint(\"a\")\n```\n\nFin.";
        let mut last: Vec<Block> = vec![];
        for i in s.char_indices().map(|c| c.0).chain([s.len()]) {
            let now = parse(&s[..i], true);
            assert!(now.len() >= last.len(), "{:?}\n{last:?}\n{now:?}", &s[..i]);
            for (a, b) in last.iter().zip(&now) {
                assert!(b.line.text.starts_with(a.line.text.trim_end()), "{:?}: {:?} became {:?}", &s[..i], a.line.text, b.line.text);
            }
            last = now;
        }
        assert_eq!(last, parse(s, false));
    }
    #[test]
    fn nothing_takes_for_ever() {
        let t = std::time::Instant::now();
        for s in ["*a ".repeat(40_000), "[".repeat(3_000), "`a".repeat(3_000), "> ".repeat(9_000), "| a ".repeat(20_000), "- ".repeat(20_000)] {
            parse(&s, true);
            parse(&s, false);
        }
        assert!(t.elapsed().as_secs() < 8, "{:?}", t.elapsed());
    }
    #[test]
    fn code_gets_its_colours() {
        let of = |lang: &str, s: &str| {
            let (mut at, mut out) = (0, vec![]);
            for (n, ink) in colours(lang, s, &mut Carry::None) {
                let text: String = s.chars().skip(at).take(n as usize).collect();
                at += n as usize;
                if ink != Ink::Plain {
                    out.push((text, ink));
                }
            }
            out
        };
        let is = |v: &[(&str, Ink)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
        assert_eq!(of("rust", "let a = foo(\"x // y\", 12); // fin"), is(&[("let", Ink::Word), ("foo", Ink::Name), ("\"x // y\"", Ink::Text), ("12", Ink::Number), ("// fin", Ink::Note)]));
        assert_eq!(of("python", "def a(): return 'l\\'eau' # b"), is(&[("def", Ink::Word), ("a", Ink::Name), ("return", Ink::Word), ("'l\\'eau'", Ink::Text), ("# b", Ink::Note)]));
        assert_eq!(of("sql", "select 1 from t"), is(&[("select", Ink::Word), ("1", Ink::Number), ("from", Ink::Word)]));
        assert_eq!(of("html", "<a href=\"x\">l'eau</a>"), is(&[("a", Ink::Word), ("\"x\"", Ink::Text), ("a", Ink::Word)]));
        assert_eq!(of("bash", "curl https://a.org#b"), []);
        assert_eq!(of("brainf", "let a = 1"), []);
        let mut c = Carry::None;
        colours("js", "a /* b", &mut c);
        assert_eq!((c, colours("js", "c */ let", &mut c)), (Carry::Note, vec![(4, Ink::Note), (1, Ink::Plain), (3, Ink::Word)]));
        assert_eq!(c, Carry::None);
        colours("js", "`a\nb", &mut c);
        assert_eq!(c, Carry::Text('`'));
    }
}
