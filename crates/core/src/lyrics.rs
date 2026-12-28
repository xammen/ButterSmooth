//! The words of a song: when each line of them is sung, and what is shown at any moment.
//!
//! They come from strangers over the internet, so everything that is read here is cut to a size and may be nonsense.
//! Reading the LRC format, asking for several stamps in front of a line, and taking the recording that is as long as what
//! plays follow a contribution of VitorAf0nso to Smooth (fursonek/smooth, pull request 299).
pub mod ask;
pub mod clock;
pub mod keep;

/// No song has more lines than this, and no line more letters.
const LINES: usize = 1200;
const LETTERS: usize = 240;
/// A text longer than this is no song.
const TEXT: usize = 256 << 10;
/// Nobody sings for at least this long: that is a break, and shown as one. In seconds.
const BREAK: f64 = 5.0;

/// A line as it is written down: when it begins, in seconds, and what is sung. Empty: nobody sings.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub text: String,
}
/// A line, or a break without words, and until when.
#[derive(Clone, Debug, PartialEq)]
pub struct Verse {
    pub at: f64,
    pub end: f64,
    /// Empty for a break.
    pub text: String,
}
impl Verse {
    pub fn is_break(&self) -> bool {
        self.text.is_empty()
    }
}

/// What there is for a song.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Words {
    /// Nobody has written them down, as far as we know.
    #[default]
    None,
    /// There is nothing to sing.
    Instrumental,
    /// Nobody knows when they are sung. An empty line parts two verses.
    Plain(Vec<String>),
    Timed(Vec<Line>),
}

/// How long somebody sings a line of this length at most, in seconds.
fn sung(text: &str) -> f64 {
    let n: f64 = text.chars().map(|c| if whole(c) { 2.5 } else { 1.0 }).sum();
    (1.5 + n * 0.12).clamp(3.0, 9.0)
}
/// The lines in order, each until the next one, and breaks where nobody sings for a while. After the last one there is
/// nothing.
pub fn verses(lines: &[Line]) -> Vec<Verse> {
    let mut out: Vec<Verse> = vec![];
    let next = |i: usize| lines[i + 1..].iter().find(|l| !l.text.is_empty()).map(|l| l.at);
    if let Some(first) = lines.iter().find(|l| !l.text.is_empty()).filter(|l| l.at >= BREAK) {
        out.push(Verse { at: 0.0, end: first.at, text: String::new() });
    }
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| !l.text.is_empty()) {
        let over = lines.get(i + 1).filter(|n| n.text.is_empty()).map(|n| n.at);
        let whole = l.at + sung(&l.text);
        let Some(next) = next(i) else {
            out.push(Verse { at: l.at, end: over.unwrap_or(whole).max(l.at + 1.0), text: l.text.clone() });
            continue;
        };
        // Somebody has written down where it ends, or it goes on for longer than anybody sings.
        let end = over.or((next - whole >= BREAK).then_some(whole)).filter(|e| next - e >= BREAK).unwrap_or(next);
        out.push(Verse { at: l.at, end, text: l.text.clone() });
        if end < next {
            out.push(Verse { at: end, end: next, text: String::new() });
        }
    }
    out
}
/// What is sung at `t`. Nothing before the first line and after the last.
pub fn at(verses: &[Verse], t: f64) -> Option<usize> {
    let i = verses.partition_point(|v| v.at <= t).checked_sub(1)?;
    (t < verses[i].end).then_some(i)
}
/// When that is something else.
pub fn next(verses: &[Verse], t: f64) -> Option<f64> {
    let i = verses.partition_point(|v| v.at <= t);
    let end = i.checked_sub(1).map(|i| verses[i].end).filter(|e| *e > t);
    [end, verses.get(i).map(|v| v.at)].into_iter().flatten().reduce(f64::min)
}

/// Written without spaces, so a line may end after any of them.
fn whole(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xff60 | 0x20000..=0x3ffff)
}
/// A line must not begin with one of these.
fn closes(c: char) -> bool {
    "、。，．,.!?！？…:;：；)]}）］｝」』】〉》’”ーぁぃぅぇぉっゃゅょァィゥェォッャュョ".contains(c)
}
/// Where a line may be broken: the end of what is before it.
fn seams(s: &str) -> Vec<usize> {
    let mut out = vec![];
    let mut before = None;
    for (i, c) in s.char_indices() {
        if let Some(b) = before {
            if c == ' ' || (whole(b) || whole(c)) && b != ' ' && !closes(c) {
                out.push(i);
            }
        }
        before = Some(c);
    }
    out
}
/// `s` in two rows, as equal as can be, if both are no wider than `room`.
pub fn rows<'a>(s: &'a str, room: f32, wide: &dyn Fn(&str) -> f32) -> Option<[&'a str; 2]> {
    let all = seams(s).into_iter().map(|i| [s[..i].trim_end(), s[i..].trim_start()]).filter(|[a, b]| !a.is_empty() && !b.is_empty());
    let most = |r: &[&str; 2]| wide(r[0]).max(wide(r[1]));
    all.map(|r| (most(&r), r)).filter(|r| r.0 <= room).min_by(|a, b| a.0.total_cmp(&b.0)).map(|r| r.1)
}
/// A line that is too long for its place, in as few pieces as fit, one to be shown after the other. They are about as
/// long as each other, and rather end where a comma is.
pub fn pieces<'a>(s: &'a str, fits: &dyn Fn(&str) -> bool) -> Vec<&'a str> {
    if fits(s) {
        return vec![s];
    }
    let mut cuts = seams(s);
    if cuts.is_empty() {
        cuts = s.char_indices().skip(1).map(|c| c.0).collect();
    }
    for n in 2..=8usize {
        let (mut out, mut from) = (vec![], 0);
        for k in 1..n {
            let want = from + (s.len() - from) / (n - k + 1);
            let score = |i: usize| {
                let comma = s[..i].trim_end().ends_with([',', ';', '.', '!', '?', ':', '、', '，', '。']);
                i.abs_diff(want) as f32 - if comma { s.len() as f32 * 0.12 } else { 0.0 }
            };
            let Some(i) = cuts.iter().copied().filter(|i| *i > from).min_by(|a, b| score(*a).total_cmp(&score(*b))) else { break };
            out.push(s[from..i].trim());
            from = i;
        }
        out.push(s[from..].trim());
        out.retain(|p| !p.is_empty());
        if out.iter().all(|p| fits(p)) {
            return out;
        }
    }
    // Words longer than the place. What is left over fades out at the end.
    vec![s]
}
/// Which piece of `v` is sung at `t`, and when the next one begins. Each takes as long as it is.
pub fn piece(v: &Verse, pieces: &[&str], t: f64) -> (usize, Option<f64>) {
    let all: f64 = pieces.iter().map(|p| p.chars().count().max(1) as f64).sum();
    // Nobody stretches a line over a whole break.
    let time = (v.end - v.at).min(sung(&v.text) * 1.25);
    let mut at = v.at;
    for (i, p) in pieces.iter().enumerate() {
        at += time * p.chars().count().max(1) as f64 / all;
        if i + 1 == pieces.len() {
            break;
        }
        if t < at {
            return (i, Some(at));
        }
    }
    (pieces.len().saturating_sub(1), None)
}

/// What somebody typed, without anything that is no text, and not too long.
fn clean(s: &str) -> String {
    let bad = |c: char| {
        c.is_control() && !c.is_whitespace()
            || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fffd}' | '\u{e000}'..='\u{f8ff}')
    };
    let mut out = String::new();
    let mut n = 0;
    for w in s.split_whitespace() {
        let w: String = w.chars().filter(|c| !bad(*c)).collect();
        if w.is_empty() {
            continue;
        }
        n += w.chars().count() + 1;
        if n > LETTERS {
            // One word may be all there is.
            if out.is_empty() {
                out = w.chars().take(LETTERS).collect();
            }
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out += &w;
    }
    out
}
fn cut(s: &str) -> &str {
    let mut n = s.len().min(TEXT);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}
/// Words nobody has timed: no more than one empty line between two others, and none at the ends.
pub fn plain(text: &str) -> Words {
    let mut out: Vec<String> = vec![];
    for l in cut(text).lines().take(LINES).map(clean) {
        if !l.is_empty() || out.last().is_some_and(|b| !b.is_empty()) {
            out.push(l);
        }
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    if out.is_empty() {
        Words::None
    } else {
        Words::Plain(out)
    }
}

/// Seconds in `mm:ss`, `mm:ss.xx` or `mm:ss:xx`.
fn time(s: &str) -> Option<f64> {
    let (m, rest) = s.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit());
    let (s, part) = rest.trim().split_once(['.', ':']).unwrap_or((rest.trim(), "0"));
    if !digits(m.trim()) || !digits(s) || !digits(part) {
        return None;
    }
    let (m, s, part): (f64, f64, f64) = (m.trim().parse().ok()?, s.parse().ok()?, format!("0.{part}").parse().ok()?);
    (s < 60.0 && m < 600.0).then_some(m * 60.0 + s + part)
}
/// `[00:12.34]` in front of a line, and what comes after it.
fn tag(s: &str) -> Option<(&str, &str)> {
    s.strip_prefix('[')?.split_once(']')
}
/// Without the times of single words, `<00:12.34>`.
fn unstamped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out += &rest[..i];
        rest = &rest[i..];
        match rest[1..].split_once('>').filter(|(t, _)| time(t).is_some()) {
            Some((_, after)) => rest = after,
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}
/// Text in the LRC format: `[01:02.50] words`, with several times in front if they are sung again. Two lines at the same
/// time, such as one and what it means, are one. Without at least two different times nobody knows when anything is sung.
pub fn lrc(text: &str) -> Words {
    let (mut out, mut offset) = (Vec::<Line>::new(), 0.0);
    for l in cut(text).lines().take(LINES * 2) {
        let (mut rest, mut times) = (l.trim(), vec![]);
        while let Some((t, after)) = tag(rest) {
            if let Some(t) = time(t) {
                times.push(t);
            } else if let Some(ms) = t.strip_prefix("offset:").and_then(|o| o.trim().parse::<i32>().ok()) {
                offset = (ms as f64 / 1000.0).clamp(-30.0, 30.0);
            } else {
                break;
            }
            rest = after.trim_start();
        }
        let text = if times.is_empty() { String::new() } else { clean(&unstamped(rest)) };
        out.extend(times.into_iter().take(40).map(|at| Line { at, text: text.clone() }));
        if out.len() > LINES {
            break;
        }
    }
    out.truncate(LINES);
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    // A positive one means that the words come sooner.
    out.iter_mut().for_each(|l| l.at = (l.at - offset).max(0.0));
    let mut all: Vec<Line> = vec![];
    for l in out {
        match all.last_mut().filter(|b| l.at - b.at < 0.02) {
            Some(b) if b.text.is_empty() => b.text = l.text,
            Some(b) if !l.text.is_empty() && l.text != b.text && !b.text.contains('\n') => b.text += &format!("\n{}", l.text),
            Some(_) => {}
            None => all.push(l),
        }
    }
    let words = all.iter().filter(|l| !l.text.is_empty()).count();
    match words {
        0 => Words::None,
        1 => plain(&all.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")),
        _ => Words::Timed(all),
    }
}
impl Words {
    /// The same, if nobody can say when they are sung in what plays.
    pub fn untimed(self) -> Words {
        match self {
            Words::Timed(l) => plain(&l.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")),
            w => w,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn timed(s: &str) -> Vec<Line> {
        match lrc(s) {
            Words::Timed(l) => l,
            w => panic!("{w:?}"),
        }
    }
    fn line(at: f64, text: &str) -> Line {
        Line { at, text: text.into() }
    }

    #[test]
    fn reads_lines_in_order() {
        let l = timed("[ar:Somebody]\n[00:12.50] Paper boats\n[01:02.00][00:30:25] Again \n[00:20.00]\nno time\n[99] [00:61.0] odd\n[00:01.5");
        assert_eq!(l, [line(12.5, "Paper boats"), line(20.0, ""), line(30.25, "Again"), line(62.0, "Again")]);
        assert_eq!(timed("[offset:500]\n[00:02.00]a\n[00:00.10]b").iter().map(|l| l.at).collect::<Vec<_>>(), [0.0, 1.5]);
        // The times of single words, and an angle that is none of them.
        assert_eq!(timed("[00:01.00]<00:01.00>One <00:01.50>two\n[00:03.00]I <3 lamps")[..], [line(1.0, "One two"), line(3.0, "I <3 lamps")]);
        // A line and what it means.
        assert_eq!(timed("[00:01.00]Uno\n[00:01.00]One\n[00:03.00]Dos")[0].text, "Uno\nOne");
    }
    #[test]
    fn nonsense_breaks_nothing() {
        for s in [
            "",
            "[",
            "[]",
            "[:]",
            "[00:00]",
            "[-1:-1]x\n[1:x]y",
            "\u{0}\u{1}\u{202e}",
            "[999999999999:00.0]a",
            "[00:NaN]a\n[inf:01]b",
            "[00:1e9]a",
            "<",
            "[00:01.0]<<<>>>",
            "[offset:99999999999]\n[00:01]a",
        ] {
            assert!(matches!(lrc(s), Words::None | Words::Plain(_)), "{s:?}: {:?}", lrc(s));
        }
        // A cheap random walk through everything that means something here.
        let bits = ["[", "]", ":", ".", "<", ">", "0", "59", "07", "\n", " ", "é", "字", "offset:", "-", "\u{202e}", "x", "\r", "\u{fffd}", "🎈"];
        let mut n = 7u64;
        for _ in 0..4000 {
            let mut s = String::new();
            for _ in 0..40 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s += bits[(n >> 33) as usize % bits.len()];
            }
            if let Words::Timed(l) = lrc(&s) {
                let v = verses(&l);
                assert!(v.windows(2).all(|w| w[0].at <= w[1].at && w[0].end <= w[1].at + 1e-9), "{s:?}");
                assert!(l.iter().all(|l| l.at.is_finite() && l.at >= 0.0));
            }
            pieces(&s, &|p| p.len() < 9);
            rows(&s, 9.0, &|p| p.len() as f32);
        }
    }
    #[test]
    fn nothing_is_too_long() {
        let long = "la ".repeat(500);
        let l = timed(&(0..9000).map(|i| format!("[{}:{:02}.0]{long}\n", i / 60, i % 60)).collect::<String>());
        assert!(l.len() <= LINES && l.iter().all(|l| l.text.chars().count() <= LETTERS));
        assert_eq!(clean(&"a".repeat(1000)).len(), LETTERS);
        assert_eq!(clean("  a\u{202e}b \u{7} \t c "), "ab c");
        let Words::Plain(p) = plain(&format!("\n\n{}\n\n\n\nend\n\n", "x\n".repeat(9))) else { panic!() };
        assert_eq!((p.len(), p[9].as_str(), p[10].as_str()), (11, "", "end"));
        assert_eq!(plain(" \n\u{200b}\n"), Words::None);
    }
    #[test]
    fn a_break_is_one_only_if_it_is_long() {
        let l = [line(9.0, "Lamps along the harbour"), line(12.0, ""), line(13.0, "Swaying in the rain"), line(16.0, ""), line(30.0, "Somebody is humming"), line(60.0, "Waiting for a train")];
        let v = verses(&l);
        let is: Vec<_> = v.iter().map(|v| (v.at, !v.is_break())).collect();
        assert_eq!(is[..5], [(0.0, false), (9.0, true), (13.0, true), (16.0, false), (30.0, true)]);
        // Nobody wrote down where that one ends.
        assert!(v[5].is_break() && v[5].at > 33.0 && v[5].end == 60.0);
        assert_eq!((v[1].end, v[2].end), (13.0, 16.0));
        assert_eq!([0.0, 8.9, 9.0, 12.5, 20.0, 60.5, 500.0].map(|t| at(&v, t)), [Some(0), Some(0), Some(1), Some(1), Some(3), Some(6), None]);
        assert_eq!([0.0, 9.0, 13.5, 1e6].map(|t| next(&v, t)), [Some(9.0), Some(13.0), Some(16.0), None]);
        // It begins at once.
        assert_eq!((at(&verses(&l[2..]), 1.0), verses(&[line(2.0, "a"), line(4.0, "b")]).len()), (Some(0), 2));
        assert!(verses(&[]).is_empty() && next(&[], 0.0).is_none());
    }
    #[test]
    fn a_long_line_comes_in_pieces() {
        let wide = |s: &str| s.chars().map(|c| if whole(c) { 2.0 } else { 1.0 }).sum::<f32>();
        let fits = |s: &str| wide(s) <= 20.0;
        assert_eq!(pieces("Lamps along the pier", &fits), ["Lamps along the pier"]);
        assert_eq!(pieces("Lamps along the harbour, swaying in the rain", &|s| wide(s) <= 26.0), ["Lamps along the harbour,", "swaying in the rain"]);
        let all = pieces("Lamps along the harbour are swaying in the rain and nobody has come to see them", &fits);
        assert!(all.len() >= 4 && all.iter().all(|p| fits(p)), "{all:?}");
        assert_eq!(all.join(" "), "Lamps along the harbour are swaying in the rain and nobody has come to see them");
        // Without a space, and with one word that is longer than the place.
        let all = pieces("港の灯りが雨の中で揺れている、誰も来ない", &fits);
        assert!(all.len() >= 2 && all.iter().all(|p| fits(p) && !p.starts_with('、')), "{all:?}");
        assert!(pieces(&"a".repeat(50), &fits).iter().all(|p| fits(p)));
        assert_eq!(rows("Lamps along the harbour", 14.0, &wide), Some(["Lamps along", "the harbour"]));
        assert_eq!(rows("Lamps along the harbour", 9.0, &wide), None);
        assert_eq!(rows("Lamps", 9.0, &wide), None);
    }
    #[test]
    fn pieces_take_as_long_as_they_are() {
        let v = Verse { at: 10.0, end: 14.0, text: "aaaa bbbb".into() };
        let p = ["aaaa", "bbbb"];
        assert_eq!((piece(&v, &p, 10.0), piece(&v, &p, 12.1)), ((0, Some(11.875)), (1, None)));
        assert_eq!(piece(&v, &["x"], 99.0), (0, None));
        assert_eq!(piece(&v, &[], 99.0), (0, None));
    }
}
