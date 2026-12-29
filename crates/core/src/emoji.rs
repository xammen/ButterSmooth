// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The emojis: which there are, what they are called and what else finds them, in which order they lie, and how the keys go
//! from one to another. What is known about them is made by `tools/emoji.mjs`.
use crate::search::fold;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// The kinds, in their order. What was used lately comes before them, and has the number 0.
pub const KINDS: u8 = 8;
/// So many of the last ones are remembered.
const LATELY: usize = 60;
const TONES: [char; 5] = ['\u{1f3fb}', '\u{1f3fc}', '\u{1f3fd}', '\u{1f3fe}', '\u{1f3ff}'];
const JOINER: char = '\u{200d}';
const COLOURED: char = '\u{fe0f}';

/// What somebody has done with them, as it is written down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    /// The last one first, in the skin tone it was used in.
    pub lately: Vec<String>,
    /// From the lightest, 1, to the darkest. 0: the yellow of all of them.
    pub tone: u8,
}
impl Used {
    pub fn add(&mut self, s: &str) {
        self.lately.retain(|x| x != s);
        self.lately.insert(0, s.into());
        self.lately.truncate(LATELY);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Emoji {
    pub sign: String,
    pub name: String,
    /// From 1.
    pub kind: u8,
    tones: bool,
    /// A man or a woman of the one before it: whoever looks through all of them finds that one, and a search this one too.
    variant: bool,
    /// It came with a later version of Unicode, so the typeface may not have it.
    pub late: bool,
    /// Its name, and then what else finds it, as they are compared.
    names: Vec<String>,
    words: Vec<String>,
}
impl Emoji {
    pub fn toned(&self, tone: u8) -> String {
        match TONES.get((tone as usize).wrapping_sub(1)) {
            Some(t) if self.tones => toned(&self.sign, *t),
            _ => self.sign.clone(),
        }
    }
}
/// The tone comes after the first sign, and after every further person. `tools/emoji.mjs` marks only those that Unicode knows
/// made like that.
fn toned(sign: &str, tone: char) -> String {
    let mut out = String::with_capacity(sign.len() + 8);
    for (n, part) in sign.split(JOINER).enumerate() {
        if n > 0 {
            out.push(JOINER);
        }
        let first = part.chars().next();
        if n == 0 || matches!(first, Some('👨' | '👩' | '🧑')) {
            out.extend(first);
            out.push(tone);
            // It stands where the sign for colours did.
            out.extend(part.chars().skip(1).filter(|c| *c != COLOURED));
        } else {
            out.push_str(part);
        }
    }
    out
}
/// The same without a tone.
fn bare(s: &str) -> String {
    s.chars().filter(|c| !TONES.contains(c) && *c != COLOURED).collect()
}
fn low(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            // Nobody has a key for these.
            'œ' | 'Œ' => out.push_str("oe"),
            'æ' | 'Æ' => out.push_str("ae"),
            // Hardly anybody types its dots.
            'ё' | 'Ё' => out.push('е'),
            c => out.push(fold(c)),
        }
    }
    out
}
fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// All of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book(Vec<Emoji>);

impl Book {
    /// `own`: what they are called in the language of the program, if that is not English. The words of both find them.
    pub fn read(text: &str, own: Option<&str>) -> Book {
        let (mut kind, mut all) = (0, vec![]);
        let mut own = own.map(str::lines);
        for l in text.lines() {
            if l == "#" {
                kind += 1;
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            let &[sign, marks, en, en_more] = f.as_slice() else { continue };
            let here = own.as_mut().and_then(|o| o.next()?.split_once('\t')).filter(|o| !o.0.is_empty());
            let said = [here, Some((en, en_more))].into_iter().flatten();
            all.push(Emoji {
                sign: sign.into(),
                name: here.map_or(en, |o| o.0).into(),
                kind,
                tones: marks.contains('t'),
                variant: marks.contains('v'),
                late: marks.contains(|c: char| c.is_ascii_digit()),
                names: said.clone().flat_map(|s| split(s.0)).map(low).collect(),
                words: said.flat_map(|s| s.1.split('|')).filter(|w| !w.is_empty()).map(low).collect(),
            });
        }
        Book(all)
    }
    pub fn all(&self) -> &[Emoji] {
        &self.0
    }
    /// Leave out what the typeface does not have.
    pub fn keep(&mut self, there: impl Fn(&Emoji) -> bool) {
        self.0.retain(there);
    }
    /// What the panel shows: what was used lately, then kind by kind, or what is found, the best first.
    pub fn cells(&self, typed: &str, used: &Used, most: usize) -> Vec<Cell> {
        let cell = |e: &Emoji, kind| Cell { sign: e.toned(used.tone), name: e.name.clone(), kind };
        if typed.trim().is_empty() {
            let lately = used.lately.iter().filter_map(|s| {
                let of = bare(s);
                let e = self.0.iter().find(|e| bare(&e.sign) == of)?;
                Some(Cell { sign: s.clone(), name: e.name.clone(), kind: 0 })
            });
            return lately.take(most).chain(self.0.iter().filter(|e| !e.variant).map(|e| cell(e, e.kind))).collect();
        }
        let typed = low(typed);
        let asked: Vec<&str> = split(&typed).collect();
        let mut found: Vec<(u32, &Emoji)> = self.0.iter().filter_map(|e| Some((score(e, &asked)?, e))).collect();
        // Those that are found alike stay in their order.
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found.into_iter().map(|(_, e)| cell(e, 0)).collect()
    }
}
/// How well it fits, if every word fits something of it. The last one may still be on its way.
fn score(e: &Emoji, asked: &[&str]) -> Option<u32> {
    if asked.is_empty() {
        return None;
    }
    let mut sum = 0;
    for q in asked {
        // Chinese has no gaps between words, so there the middle of one counts as well.
        let within = |w: &str| q.contains(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) && w.contains(q);
        let named = e.names.iter().enumerate().filter_map(|(n, w)| {
            // "dog" is more a dog than a hot dog, and a name with fewer words more about each of them.
            let first = 20u32.saturating_sub(n as u32 * 4);
            match w {
                w if w == q => Some(200 + first),
                w if w.starts_with(q) => Some(100 + first),
                w if within(w) => Some(70),
                _ => None,
            }
        });
        let called = e.words.iter().filter_map(|w| match w {
            w if w == q => Some(150),
            w if split(w).any(|x| x == *q) => Some(90),
            w if split(w).any(|x| x.starts_with(q)) => Some(60),
            w if within(w) => Some(40),
            _ => None,
        });
        sum += named.chain(called).max()?;
    }
    Some(sum.saturating_sub(e.variant as u32 * 15))
}

/// One of them on the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub sign: String,
    pub name: String,
    pub kind: u8,
}

/// One line of the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// The name of a kind.
    Head(u8),
    /// These of the cells.
    Row(Range<usize>),
}
/// Where all of them are: lines of `cols`, and before each kind its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub cols: usize,
    /// And how far down each begins.
    pub lines: Vec<(f32, Line)>,
    pub total: f32,
}
impl Plan {
    /// `heads`: how high a name is, if there are any. `row`: how high a line of them is.
    pub fn new(cells: &[Cell], cols: usize, heads: Option<f32>, row: f32) -> Plan {
        let (mut p, mut at) = (Plan { cols: cols.max(1), ..Default::default() }, 0);
        while at < cells.len() {
            let kind = cells[at].kind;
            let end = at + cells[at..].iter().take_while(|c| c.kind == kind).count();
            if let Some(h) = heads {
                p.lines.push((p.total, Line::Head(kind)));
                p.total += h;
            }
            while at < end {
                let to = (at + p.cols).min(end);
                p.lines.push((p.total, Line::Row(at..to)));
                p.total += row;
                at = to;
            }
        }
        p
    }
    fn rows(&self) -> Vec<Range<usize>> {
        self.lines.iter().filter_map(|l| if let Line::Row(r) = &l.1 { Some(r.clone()) } else { None }).collect()
    }
    /// The one so many lines further down or up, as nearly under it as there is one. At the ends it stays.
    pub fn down(&self, at: usize, by: isize) -> usize {
        let rows = self.rows();
        let Some(n) = rows.iter().position(|r| r.contains(&at)) else { return 0 };
        let to = &rows[n.saturating_add_signed(by).min(rows.len() - 1)];
        (to.start + at - rows[n].start).min(to.end - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &str = "#\n😀\t\tgrinning face\thappy|smile\n🫩\t16\tface with bags under eyes\ttired\n#\n👋\tt\twaving hand\thello|bye\n\
        🤷\tt\tperson shrugging\tdunno\n🤷‍♂️\ttv\tman shrugging\tdunno\n#\n🐕\t\tdog\tpet\n🌭\t\thot dog\tsausage\n❤️\t\tred heart\tlove\n";
    const FRENCH: &str = "visage rieur\tcontent|sourire\nvisage fatigué\tépuisé\nsigne de la main\tcoucou|au revoir\npersonne qui hausse les épaules\taucune idée\n\
        homme qui hausse les épaules\taucune idée\nchien\tanimal\nhot dog\tsaucisse\ncœur rouge\tamour\n";
    fn found(french: bool, typed: &str) -> Vec<String> {
        Book::read(TEXT, french.then_some(FRENCH)).cells(typed, &Used::default(), 9).into_iter().map(|c| c.sign).collect()
    }
    #[test]
    fn they_are_found_in_both_languages() {
        assert_eq!(found(true, "epaules hausse"), ["🤷", "🤷‍♂️"], "without accents, in any order, and the men and women too");
        assert_eq!(found(true, "dog"), ["🐕", "🌭"], "in English as well, and what is called just that comes first");
        assert_eq!(found(true, "au rev"), ["👋"]);
        assert_eq!((found(true, "coeur"), found(true, "Cœu")), (vec!["❤️".into()], vec!["❤️".into()]));
        assert!(found(false, "chien").is_empty() && found(true, "zzz").is_empty() && found(true, " ,").is_empty());
        assert_eq!(Book::read(TEXT, Some(FRENCH)).0[0].name, "visage rieur");
        assert_eq!(Book::read(TEXT, None).0[0].name, "grinning face");
        // Too short, or without a name: then it is the English one.
        let b = Book::read(TEXT, Some("\tcontent\nvisage fatigué\t"));
        assert_eq!([0, 1, 2].map(|i| b.0[i].name.as_str()), ["grinning face", "visage fatigué", "waving hand"]);
    }
    #[test]
    fn words_without_gaps_and_dots_nobody_types() {
        let b = Book::read("#\n😄\t\ta\t\n🐕\t\tb\t\n", Some("眼睛含笑的笑脸\t高兴\nпёс\tщенок\n"));
        let found = |t: &str| b.cells(t, &Used::default(), 9).into_iter().map(|c| c.sign).collect::<String>();
        assert_eq!((found("笑脸"), found("兴"), found("пес"), found("Пёс"), found("ес")), ("😄".into(), "😄".into(), "🐕".into(), "🐕".into(), String::new()));
    }
    #[test]
    fn what_was_used_lately_comes_first() {
        let b = Book::read(TEXT, Some(FRENCH));
        let mut u = Used { tone: 3, ..Default::default() };
        ["👋🏿", "gone", "🐕", "👋🏿"].iter().for_each(|s| u.add(s));
        let c = b.cells("", &u, 9);
        assert_eq!(c.iter().map(|c| (c.sign.as_str(), c.kind)).take(4).collect::<Vec<_>>(), [("👋🏿", 0), ("🐕", 0), ("😀", 1), ("🫩", 1)], "as it was used, and without what nobody knows");
        assert!(c.iter().any(|c| c.sign == "👋🏽") && !c.iter().any(|c| c.sign.contains('♂')));
        (0..200).for_each(|n| u.add(&n.to_string()));
        assert_eq!(u.lately.len(), LATELY);
    }
    #[test]
    fn a_tone_goes_where_unicode_puts_it() {
        for (s, want) in [("👋", "👋🏽"), ("✌️", "✌🏽"), ("🤷‍♂️", "🤷🏽‍♂️"), ("🕵️‍♀️", "🕵🏽‍♀️"), ("👩‍❤️‍👨", "👩🏽‍❤️‍👨🏽"), ("🧑‍🤝‍🧑", "🧑🏽‍🤝‍🧑🏽"), ("👩‍⚕️", "👩🏽‍⚕️")]
        {
            assert_eq!(toned(s, TONES[2]), want);
            assert_eq!(bare(want), bare(s));
        }
        let b = Book::read(TEXT, None);
        assert_eq!((b.0[2].toned(5).as_str(), b.0[2].toned(0).as_str(), b.0[0].toned(5).as_str(), b.0[2].toned(9).as_str()), ("👋🏿", "👋", "😀", "👋"));
    }
    #[test]
    fn the_keys_go_from_line_to_line() {
        let cell = |kind| Cell { sign: String::new(), name: String::new(), kind };
        let cells: Vec<Cell> = [0, 0, 0, 0, 0, 1, 1, 2].map(cell).to_vec();
        let p = Plan::new(&cells, 3, Some(20.0), 40.0);
        assert_eq!(
            p.lines,
            [(0.0, Line::Head(0)), (20.0, Line::Row(0..3)), (60.0, Line::Row(3..5)), (100.0, Line::Head(1)), (120.0, Line::Row(5..7)), (160.0, Line::Head(2)), (180.0, Line::Row(7..8))]
        );
        assert_eq!(p.total, 220.0);
        assert_eq!((p.down(2, 1), p.down(1, 1), p.down(4, 1), p.down(6, 1), p.down(7, 1)), (4, 4, 6, 7, 7));
        assert_eq!((p.down(7, -1), p.down(1, -1), p.down(0, 99), p.down(7, -99), p.down(99, 1)), (5, 1, 7, 0, 0));
        let none = Plan::new(&[], 0, None, 40.0);
        assert_eq!((none.total, none.down(0, 1)), (0.0, 0));
    }
}
