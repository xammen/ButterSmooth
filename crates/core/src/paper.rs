// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What is new in a version, as it is written in `CHANGELOG.md`: that text goes into the release, and into the program itself, so
//! that after an update nobody has to be asked for it.
//!
//! ```text
//! ## 0.7.0 · 2027-01-10
//!
//! <!-- lead: clock -->
//! ### One novelty leads
//! Its text.
//!
//! ### New
//! - **Another one.** Its text. <!-- scene: themes -->
//! - Something small
//!
//! <details lang="fr"><summary>En français</summary>
//!
//! The same in French.
//!
//! </details>
//! ```
//!
//! All of the marks may be missing. What comes from the network is only ever text: a scene is a word by which the program may know a
//! picture of its own, and nothing else in there leads anywhere.
use crate::date::Date;
use crate::i18n;
use crate::release::Version;

/// All that was ever written about versions, up to this one.
#[cfg(not(test))]
const OWN: &str = include_str!("../../../CHANGELOG.md");
/// There is only one version of ours so far. Those of the program it was made from show how it goes with several.
#[cfg(test)]
const OWN: &str = concat!(include_str!("../../../CHANGELOG.md"), "\n", include_str!("../../../docs/HISTORY-OF-SMOOTH.md"));
/// More than this is no text for somebody who wants to know what is new.
const LINES: usize = 60;
const LETTERS: usize = 600;
/// So much is told of each version but the newest, and of so many versions.
const MOST: usize = 3;
const VERSIONS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
    /// One that has a picture.
    Story(Story),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Story {
    pub title: String,
    pub text: String,
    /// The word for its picture. One the program does not know has none.
    pub scene: String,
}
/// The notes of one version in one language.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paper {
    pub version: Version,
    pub day: Option<Date>,
    /// The one that matters most.
    pub lead: Option<Story>,
    pub notes: Vec<Note>,
}
impl Paper {
    pub fn is_empty(&self) -> bool {
        self.lead.is_none() && self.notes.is_empty()
    }
}

/// The text of a release or of a version, in this language if it is written in it, or else in English.
pub fn read(version: Version, day: Option<Date>, md: &str, language: &str) -> Paper {
    let (mut english, mut own) = (vec![], vec![]);
    // Which language the lines are in, if they are in one of the folded parts.
    let mut inside: Option<bool> = None;
    for l in md.lines().map(str::trim) {
        if let Some(rest) = l.strip_prefix("<details") {
            inside = Some(rest.contains(&format!("lang=\"{language}\"")));
        } else if l.starts_with("</details") {
            inside = None;
        } else if !l.starts_with("<summary") {
            match inside {
                None => english.push(l),
                Some(true) => own.push(l),
                Some(false) => {}
            }
        }
    }
    let p = lines(&own);
    let (lead, notes) = if p.0.is_none() && p.1.is_empty() { lines(&english) } else { p };
    Paper { version, day, lead, notes }
}

/// The versions after `from` up to `to`, the newest first, from the program's own list.
pub fn since(from: Version, to: Version, language: &str) -> Vec<Paper> {
    between(OWN, from, to, language)
}
/// What this version brought, however one came to it.
pub fn of(version: Version, language: &str) -> Vec<Paper> {
    let mut all = between(OWN, Version::default(), version, language);
    all.retain(|p| p.version == version);
    all
}
fn between(all: &str, from: Version, to: Version, language: &str) -> Vec<Paper> {
    let mut parts: Vec<(Version, Option<Date>, String)> = vec![];
    let mut on = false;
    for l in all.lines() {
        if let Some(t) = l.strip_prefix("## ") {
            let mut words = t.split_whitespace();
            let v = words.next().and_then(Version::parse).filter(|v| *v > from && *v <= to);
            on = v.is_some();
            parts.extend(v.map(|v| (v, words.last().and_then(Date::parse), String::new())));
        } else if let (true, Some(p)) = (on, parts.last_mut()) {
            p.2 += l;
            p.2.push('\n');
        }
    }
    let mut v: Vec<Paper> = parts.iter().map(|(v, day, md)| read(*v, *day, md, language)).filter(|p| !p.is_empty()).collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.version));
    v
}
/// Whoever has left out many versions wants to know what they have now, and not read a book: the newest is there as it was
/// written, and of each before it what mattered most.
pub fn thinned(mut all: Vec<Paper>) -> Vec<Paper> {
    for p in all.iter_mut().skip(1) {
        let told = p.lead.is_some() || p.notes.iter().any(|n| matches!(n, Note::Story(_)));
        let mut left = MOST - p.lead.is_some() as usize;
        p.notes.retain(|n| {
            let keep = left > 0 && if told { matches!(n, Note::Story(_)) } else { matches!(n, Note::Item(_)) };
            left -= keep as usize;
            keep
        });
    }
    // One that only had something to say about itself.
    all.retain(|p| !p.is_empty());
    all.truncate(VERSIONS);
    all
}
/// More scenes than this nobody goes through.
const SCENES: usize = 6;
/// What there is to see of the versions, one thing after the other, and on the last page what is left to read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exhibit {
    pub scenes: Vec<Story>,
    pub rest: Vec<Note>,
}
/// `None`: there is no scene the program knows, so all of it is to be read. The papers are the newest first.
pub fn exhibit(papers: &[Paper], known: impl Fn(&str) -> bool) -> Option<Exhibit> {
    let mut e = Exhibit::default();
    for (i, p) in papers.iter().enumerate() {
        let mut left: Vec<Note> = vec![];
        for n in p.lead.iter().cloned().map(Note::Story).chain(p.notes.iter().cloned()) {
            match n {
                // An older version may have shown the same: what it is like now is what counts.
                Note::Story(s) if e.scenes.len() < SCENES && known(&s.scene) && !e.scenes.iter().any(|o| o.scene == s.scene) => e.scenes.push(s),
                n => left.push(n),
            }
        }
        // A headline whose notes all have a scene has nothing under it any more.
        let empty = |i: usize| matches!(left[i], Note::Head(_)) && left.get(i + 1).is_none_or(|n| matches!(n, Note::Head(_)));
        let keep: Vec<bool> = (0..left.len()).map(|i| !empty(i)).collect();
        let mut left: Vec<Note> = left.into_iter().zip(keep).filter_map(|(n, k)| k.then_some(n)).collect();
        if i > 0 && !left.is_empty() {
            left.insert(0, Note::Head(p.version.short()));
        }
        e.rest.append(&mut left);
    }
    (!e.scenes.is_empty()).then_some(e)
}
/// All of it to be read, one below the other.
pub fn reading(papers: &[Paper]) -> Vec<Note> {
    let head = |p: &Paper| (papers.len() > 1).then(|| Note::Head(p.version.short()));
    papers.iter().flat_map(|p| head(p).into_iter().chain(p.lead.clone().map(Note::Story)).chain(p.notes.clone())).collect()
}
/// Where the second column begins so that both are about as high, if there is enough for two. With several headlines only at one.
pub fn halves(notes: &[Note], high: impl Fn(&[Note]) -> f32) -> Option<usize> {
    let heads: Vec<usize> = (1..notes.len()).filter(|i| matches!(notes[*i], Note::Head(_))).collect();
    let cuts = if heads.is_empty() && notes.len() > 4 { (2..notes.len()).collect() } else { heads };
    let worst = |i: &usize| high(&notes[..*i]).max(high(&notes[*i..]));
    cuts.into_iter().min_by(|a, b| worst(a).total_cmp(&worst(b)))
}
/// The code of the language on the screen, as the texts name it.
pub fn language() -> &'static str {
    i18n::language_code()
}

/// `<!-- name: word -->`, and what is left of the line without it.
fn mark<'a>(l: &'a str, name: &str) -> Option<(&'a str, String)> {
    let a = l.find("<!--")?;
    let b = a + l[a..].find("-->")?;
    let word = l[a + 4..b].trim().strip_prefix(name)?.strip_prefix(':')?.trim();
    let fine = (1..=24).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    fine.then(|| (l[..a].trim_end(), word.into()))
}

/// Markdown as plain lines.
fn lines(all: &[&str]) -> (Option<Story>, Vec<Note>) {
    let mut lead: Option<Story> = None;
    // The next headline is the one that leads.
    let mut leads: Option<String> = None;
    let mut v: Vec<Note> = vec![];
    #[derive(PartialEq)]
    enum On {
        Nothing,
        Lead,
        Note,
    }
    // Whom the next line still belongs to.
    let mut on = On::Nothing;
    let mut leading = false;
    for l in all.iter().copied() {
        if let Some((_, scene)) = mark(l, "lead").filter(|_| lead.is_none()) {
            leads = Some(scene);
            on = On::Nothing;
        } else if l.is_empty() || l.starts_with("<!--") {
            on = On::Nothing;
        } else if l.starts_with('#') {
            let title = plain(l.trim_start_matches('#'));
            leading = leads.is_some();
            match leads.take() {
                Some(scene) => lead = Some(Story { title, text: String::new(), scene }),
                None => v.push(Note::Head(title)),
            }
            on = On::Nothing;
        } else if let Some(t) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
            leading = false;
            v.push(Note::Item(t.into()));
            on = On::Note;
        } else if let (On::Note, Some(Note::Item(t) | Note::Text(t))) = (&on, v.last_mut()) {
            t.push(' ');
            t.push_str(l);
        } else if let (true, Some(s)) = (leading, &mut lead) {
            // Paragraphs stay apart.
            if !s.text.is_empty() {
                s.text.push(if on == On::Lead { ' ' } else { '\n' });
            }
            s.text += l;
            on = On::Lead;
        } else {
            v.push(Note::Text(l.into()));
            on = On::Note;
        }
    }
    let v = v.into_iter().map(|n| match n {
        Note::Item(t) => match mark(&t, "scene") {
            Some((t, scene)) => {
                let (title, text) = t.strip_prefix("**").and_then(|t| t.split_once("**")).unwrap_or((t, ""));
                Note::Story(Story { title: plain(title).trim_end_matches('.').into(), text: plain(text), scene })
            }
            None => Note::Item(plain(&t)),
        },
        Note::Text(t) => Note::Text(plain(&t)),
        n => n,
    });
    let said = |n: &Note| match n {
        Note::Head(t) | Note::Item(t) | Note::Text(t) => !t.is_empty(),
        Note::Story(s) => !s.title.is_empty(),
    };
    let v = v.filter(said).take(LINES).collect();
    let lead = lead.map(|s| Story { text: s.text.split('\n').map(plain).collect::<Vec<_>>().join("\n"), ..s }).filter(|s| !s.title.is_empty());
    (lead, v)
}
/// Without the signs that make words bold, with links reduced to their words, and without what could turn a line around.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find("<!--") {
        out += &rest[..a];
        rest = rest[a..].find("-->").map_or("", |b| &rest[a + b + 3..]);
    }
    let whole = out + rest;
    let (mut out, mut rest) = (String::new(), whole.as_str());
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let out = out.replace("**", "").replace('`', "").replace(hidden, "");
    // In French there is a space inside the quotation marks and before these signs, where no line may end.
    let mut out: String = out.trim().replace("« ", "«\u{a0}");
    for c in ['»', '?', '!', ':', ';', '%'] {
        out = out.replace(&format!(" {c}"), &format!("\u{a0}{c}"));
    }
    if out.chars().count() <= LETTERS {
        return out;
    }
    // Not in the middle of a word.
    let short: String = out.chars().take(LETTERS).collect();
    format!("{}…", short.rsplit_once(' ').map_or(short.as_str(), |s| s.0).trim_end_matches([',', '.', ':', ';']))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = r#"
<!-- lead: clock -->
### A clock worth a look
It glides,
all day.

And it opens.

### New
- **Nine looks.** For the bar and
  the panels. <!-- scene: themes -->
- Something [small](https://x.y/z)

### Fixed
- `One` thing

<details lang="fr"><summary>En français</summary>

<!-- lead: clock -->
### Une horloge à regarder
Elle glisse.

### Nouveau
- **Neuf styles.** Pour la barre. <!-- scene: themes -->

</details>
"#;
    fn at(v: &str) -> Version {
        Version::parse(v).unwrap()
    }
    fn story(title: &str, text: &str, scene: &str) -> Story {
        Story { title: title.into(), text: text.into(), scene: scene.into() }
    }

    #[test]
    fn one_leads_and_the_rest_follows() {
        let p = read(at("0.7.0"), None, WHOLE, "en");
        assert_eq!(p.lead, Some(story("A clock worth a look", "It glides, all day.\nAnd it opens.", "clock")));
        let expected = [
            Note::Head("New".into()),
            Note::Story(story("Nine looks", "For the bar and the panels.", "themes")),
            Note::Item("Something small".into()),
            Note::Head("Fixed".into()),
            Note::Item("One thing".into()),
        ];
        assert_eq!(p.notes, expected);
    }
    #[test]
    fn in_the_language_on_the_screen_or_in_english() {
        let p = read(at("0.7.0"), None, WHOLE, "fr");
        assert_eq!(p.lead, Some(story("Une horloge à regarder", "Elle glisse.", "clock")));
        assert_eq!(p.notes, [Note::Head("Nouveau".into()), Note::Story(story("Neuf styles", "Pour la barre.", "themes"))]);
        assert_eq!(read(at("0.7.0"), None, WHOLE, "pl"), read(at("0.7.0"), None, WHOLE, "en"));
        // Announced, and then nothing in it.
        let p = read(at("0.7.0"), None, "- One\n<details lang=\"fr\">\n<summary>En français</summary>\n\n</details>", "fr");
        assert_eq!(p.notes, [Note::Item("One".into())]);
    }
    /// All that was written before there were marks.
    #[test]
    fn plain_notes_stay_plain() {
        let p = read(at("0.3.0"), None, "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n", "fr");
        assert_eq!(p.lead, None);
        assert_eq!(p.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
        assert!(read(at("0.3.0"), None, "", "fr").is_empty());
    }
    #[test]
    fn only_ever_text() {
        let p = read(at("1.0.0"), None, "<!-- lead: ../../x -->\n### A\u{202e}b\u{7}\n- c <!-- scene: C:\\x.png --> d\n- **e** <!-- scene: https://x.y -->", "en");
        assert_eq!(p.lead, None, "that is no word for a picture");
        assert_eq!(p.notes, [Note::Head("Ab".into()), Note::Item("c  d".into()), Note::Item("e".into())]);
        let long = read(at("1.0.0"), None, &format!("- {}", "word ".repeat(400)), "en");
        assert!(matches!(&long.notes[0], Note::Item(t) if t.ends_with("word…") && t.chars().count() <= LETTERS));
        assert_eq!(read(at("1.0.0"), None, &"- a\n".repeat(500), "en").notes.len(), LINES);
        // Broken off anywhere.
        for i in (0..WHOLE.len()).filter(|i| WHOLE.is_char_boundary(*i)) {
            read(at("1.0.0"), None, &WHOLE[..i], "fr");
        }
    }
    #[test]
    fn all_versions_in_between() {
        let all = "# Changes\n\n## Next\n- not yet\n\n## 0.8.0 · 2027-02-03\n- c\n\n## 0.7.0\n- b\n\n## 0.6.1\n\n## 0.6.0\n- a\n";
        let v = |from, to| between(all, at(from), at(to), "en").iter().map(|p| p.version.to_string()).collect::<Vec<_>>();
        assert_eq!(v("0.6.0", "0.8.0"), ["0.8.0", "0.7.0"], "the one without a word about it is left out");
        assert_eq!(v("0.5.0", "0.7.0"), ["0.7.0", "0.6.0"]);
        assert!(v("0.8.0", "0.8.0").is_empty() && v("0.9.0", "0.8.0").is_empty());
        assert_eq!(between(all, at("0.7.0"), at("0.8.0"), "en")[0].day, Some(Date::new(2027, 2, 3)));
    }
    /// The list that is really in the program.
    #[test]
    fn our_own_list() {
        assert_eq!(of(at("0.1.0"), "fr").len(), 1);
        assert_eq!(since(at("0.0.0"), at("0.1.0"), "fr"), of(at("0.1.0"), "fr"));
        assert!(since(at("0.2.0"), at("0.6.0"), "en").len() >= 5);
        let ours = include_str!("../../../CHANGELOG.md");
        let newer = between(ours, at("0.1.0"), at("9.0.0"), "en");
        // What has no day yet is still being made.
        assert!(newer.iter().all(|p| p.day.is_none() || p.version <= at(env!("CARGO_PKG_VERSION"))), "what was before is told elsewhere");
        assert!(newer.iter().skip(1).all(|p| p.day.is_some()));
    }
    #[test]
    fn scenes_first_and_the_rest_to_read() {
        let known = |s: &str| ["clock", "themes"].contains(&s);
        let p = read(at("0.7.0"), None, WHOLE, "en");
        let e = exhibit(std::slice::from_ref(&p), known).unwrap();
        assert_eq!(e.scenes.iter().map(|s| s.scene.as_str()).collect::<Vec<_>>(), ["clock", "themes"], "the one that leads is the first");
        assert_eq!(e.rest, [Note::Head("New".into()), Note::Item("Something small".into()), Note::Head("Fixed".into()), Note::Item("One thing".into())]);
        // A scene of a later version, which this program cannot show, is still told.
        let e = exhibit(std::slice::from_ref(&p), |s| s == "clock").unwrap();
        assert!(e.scenes.len() == 1 && matches!(&e.rest[1], Note::Story(s) if s.title == "Nine looks"));
        // Without any there is nothing to show, only to read, and nothing of it is lost.
        assert_eq!(exhibit(std::slice::from_ref(&p), |_| false), None);
        assert!(exhibit(&[], known).is_none() && reading(&[]).is_empty());
        assert_eq!(reading(std::slice::from_ref(&p)).len(), 1 + p.notes.len());
        // All that was under a headline has a scene: the headline goes too.
        let all = read(at("0.7.0"), None, "### New\n- **A.** a <!-- scene: themes -->\n### Fixed\n- b", "en");
        assert_eq!(exhibit(&[all], known).unwrap().rest, [Note::Head("Fixed".into()), Note::Item("b".into())]);
    }
    #[test]
    fn scenes_of_several_versions() {
        let known = |_: &str| true;
        let mut old = read(at("0.7.0"), None, WHOLE, "en");
        let new = Paper { version: at("0.8.0"), ..old.clone() };
        old.notes.push(Note::Story(story("Another", "", "calls")));
        let e = exhibit(&[new, old], known).unwrap();
        assert_eq!(e.scenes.iter().map(|s| s.scene.as_str()).collect::<Vec<_>>(), ["clock", "themes", "calls"], "each only once");
        let heads: Vec<&str> = e.rest.iter().filter_map(|n| if let Note::Head(t) = n { Some(t.as_str()) } else { None }).collect();
        assert_eq!(heads, ["New", "Fixed", "0.7", "New", "Fixed"]);
        let many = (0..9).map(|i| format!("- **{i}.** x <!-- scene: s{} -->\n", "x".repeat(i + 1))).collect::<String>();
        let e = exhibit(&[read(at("0.7.0"), None, &many, "en")], known).unwrap();
        assert_eq!((e.scenes.len(), e.rest.len()), (SCENES, 9 - SCENES));
    }
    #[test]
    fn two_columns_of_the_same_height() {
        let high = |n: &[Note]| n.len() as f32;
        let (h, i) = (|| Note::Head("h".into()), || Note::Item("i".into()));
        assert_eq!(halves(&[h(), i(), i(), h(), i()], high), Some(3));
        assert_eq!(halves(&[h(), i(), h(), i(), h(), i(), h(), i()], high), Some(4));
        assert_eq!(halves(&[h(), i(), i(), i(), i(), i()], high), Some(3), "one long list is cut in the middle");
        assert_eq!(halves(&[h(), i(), i()], high), None);
        assert_eq!(halves(&[], high), None);
    }
    /// From 0.7 straight to 1.2.
    #[test]
    fn many_versions_at_once() {
        let mut md = String::from("## Next\n- Not yet\n");
        for v in ["1.2.0", "1.1.0", "1.0.0", "0.9.0", "0.8.0", "0.7.0"] {
            md += &format!(
                "## {v}\n<!-- lead: clock -->\n### Lead of {v}\nIts text.\n### New\n- **A.** a <!-- scene: a -->\n- **B.** b <!-- scene: b -->\n- **C.** c <!-- scene: c -->\n- small\n- smaller\n"
            );
        }
        md += "## 0.6.9\n- old\n";
        let all = between(&md, Version(0, 7, 0), Version(1, 2, 0), "en");
        assert_eq!(all.iter().map(|p| p.version.to_string()).collect::<Vec<_>>(), ["1.2.0", "1.1.0", "1.0.0", "0.9.0", "0.8.0"], "the newest first, without the one that was there");
        let thin = thinned(all.clone());
        assert_eq!(thin[0], all[0], "whole");
        for p in &thin[1..] {
            assert_eq!(p.lead.as_ref().unwrap().title, format!("Lead of {}", p.version));
            assert!(p.notes.len() == 2 && p.notes.iter().all(|n| matches!(n, Note::Story(_))));
        }
        // Without a mark anywhere there are the first few lines of each.
        let plain = thinned(between("## 0.9.0\n- a\n## 0.8.0\n### New\n- a\n- b\n- c\n- d\n", Version(0, 7, 0), Version(0, 9, 0), "en"));
        assert_eq!(plain[1].notes.len(), 3);
        assert_eq!(thinned(vec![all[0].clone(); 30]).len(), VERSIONS);
    }
}
