//! What was found is kept on this computer for a while, so nobody is asked twice, and only so much of it: these words
//! belong to somebody. The files do not say which song they are about.
use super::{clean, plain, Line, Words, LINES};
use serde_json::{json, Value};

/// So many songs, and so many bytes for all of them.
pub const SONGS: usize = 200;
pub const BYTES: u64 = 3 << 20;
/// No file of ours is larger.
pub const LARGEST: u64 = 512 << 10;
const DAY: i64 = 86_400;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    /// When it was found, in seconds since 1970.
    pub at: i64,
    pub words: Words,
    /// How much later than written the words come, in milliseconds.
    pub shift: i32,
}

/// Songs are known by their names and how long they are. The number has nothing to do with the version of the program.
pub fn name(title: &str, artist: &str, duration: f64) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in format!("{title}\n{artist}\n{}", duration.round() as i64).bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}.json")
}
/// Goes up when more songs get their times than before, so that those without are looked for again.
const RULES: u32 = 2;
impl Kept {
    /// Somebody may have written down in the meantime what was not there, or when it is sung.
    pub fn fresh(&self, now: i64) -> bool {
        let days = match self.words {
            Words::None => 5,
            Words::Plain(_) => 30,
            Words::Instrumental => 90,
            Words::Timed(_) => 180,
        };
        (0..days * DAY).contains(&(now - self.at))
    }
    pub fn write(&self) -> String {
        let mut v = json!({ "at": self.at, "shift": self.shift });
        match &self.words {
            Words::None => {}
            Words::Instrumental => v["instrumental"] = true.into(),
            Words::Plain(l) => (v["plain"], v["by"]) = (l.join("\n").into(), RULES.into()),
            Words::Timed(l) => v["timed"] = l.iter().map(|l| json!([(l.at * 1000.0).round() as i64, l.text])).collect(),
        }
        v.to_string()
    }
    /// The file may have been touched by anybody.
    pub fn read(s: &str) -> Option<Kept> {
        let v: Value = serde_json::from_str(s).ok()?;
        let line = |x: &Value| {
            let text = x.get(1)?.as_str()?.splitn(2, '\n').map(clean).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
            Some(Line { at: x.get(0)?.as_i64().filter(|t| (0..=36_000_000).contains(t))? as f64 / 1000.0, text })
        };
        let words = if let Some(l) = v["timed"].as_array() {
            let mut l: Vec<Line> = l.iter().take(LINES).filter_map(line).collect();
            l.sort_by(|a, b| a.at.total_cmp(&b.at));
            Some(l).filter(|l| l.len() > 1).map(Words::Timed)?
        } else if let Some(t) = v["plain"].as_str() {
            plain(t)
        } else if v["instrumental"] == true {
            Words::Instrumental
        } else {
            Words::None
        };
        let shift = v["shift"].as_i64().unwrap_or(0).clamp(-super::clock::SHIFT as i64, super::clock::SHIFT as i64) as i32;
        let mut at = v["at"].as_i64()?;
        if matches!(words, Words::Plain(_)) && v["by"] != RULES {
            // Older versions gave up times that they could have had. What they kept will do until there is something better.
            at = 0;
        }
        Some(Kept { at, words, shift })
    }
}

/// Which files have to go: `all` are their names, how large they are, and when they were last wanted.
pub fn too_many(mut all: Vec<(String, u64, u64)>) -> Vec<String> {
    all.sort_by_key(|f| std::cmp::Reverse(f.2));
    let mut bytes = 0;
    all.into_iter()
        .enumerate()
        .filter(|(i, f)| {
            bytes += f.1;
            *i >= SONGS || bytes > BYTES
        })
        .map(|(_, f)| f.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_kept_comes_back() {
        let l = |at, text: &str| Line { at, text: text.into() };
        for words in [Words::None, Words::Instrumental, Words::Plain(vec!["Paper".into(), "".into(), "Boats".into()]), Words::Timed(vec![l(1.25, "Paper\nPapier"), l(2.0, ""), l(3.5, "“Boats”")])]
        {
            let k = Kept { at: 1_800_000_000, words, shift: -500 };
            assert_eq!(Kept::read(&k.write()), Some(k));
        }
    }
    #[test]
    fn a_broken_file_is_no_file() {
        for s in ["", "{", "[]", "null", "7", r#"{"at":"x"}"#, r#"{"at":1,"timed":[]}"#, r#"{"at":1,"timed":[[1],["a","b"],[-5,"x"],[1e300,"x"],null]}"#] {
            assert_eq!(Kept::read(s), None, "{s}");
        }
        let k = Kept::read(r#"{"at":1,"shift":99999999999,"timed":[[2000,"b\u0007"],[1000,"a"],[1500,{}]]}"#).unwrap();
        assert_eq!((k.shift, k.words), (super::super::clock::SHIFT, Words::Timed(vec![Line { at: 1.0, text: "a".into() }, Line { at: 2.0, text: "b".into() }])));
    }
    #[test]
    fn what_was_not_there_is_looked_for_again() {
        let k = |words| Kept { at: 100 * DAY, words, shift: 0 };
        assert!(k(Words::None).fresh(104 * DAY) && !k(Words::None).fresh(106 * DAY));
        assert!(k(Words::Timed(vec![])).fresh(200 * DAY) && !k(Words::Timed(vec![])).fresh(400 * DAY));
        // An older version may have given up times that were there.
        let old = Kept::read(r#"{"at":8640000,"shift":250,"plain":"a\nb"}"#).unwrap();
        assert!(!old.fresh(101 * DAY) && old.shift == 250 && matches!(old.words, Words::Plain(_)));
        let new = Kept::read(&k(Words::Plain(vec!["a".into(), "b".into()])).write()).unwrap();
        assert!(new.fresh(101 * DAY));
        // The clock of the computer was wrong.
        assert!(!k(Words::None).fresh(99 * DAY));
    }
    #[test]
    fn the_oldest_go_first() {
        let all: Vec<_> = (0..SONGS as u64 + 3).map(|i| (format!("{i}"), 10, 1000 - i)).collect();
        assert_eq!(too_many(all), ["200", "201", "202"]);
        assert_eq!(too_many(vec![("a".into(), BYTES, 1), ("b".into(), 5, 2)]), ["a"]);
        assert_eq!(name("Paper Boats", "The Quiet Hours", 200.4), name("Paper Boats", "The Quiet Hours", 199.6));
        assert_ne!(name("a", "b", 1.0), name("a", "b", 2.0));
        assert!(name("../x", "", 0.0).len() == 21);
    }
}
