//! Finding files through the index Windows already keeps. Nothing is indexed here.
use crate::util::take;
use smooth_core::search::{Name, Query};
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Something at hand without asking the index, and how much sooner it comes than others that fit as well.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub hit: Hit,
    pub lift: i32,
    /// One of the folders everybody has, not something that was opened.
    pub place: bool,
}
/// What the index found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub query: String,
    pub hits: Vec<Hit>,
    /// There was nothing else.
    pub all: bool,
}

/// Downloads, documents and so on, by the names Windows shows, and then what was opened lately.
pub fn near(recent: bool) -> Vec<Near> {
    let places = [&FOLDERID_Downloads, &FOLDERID_Documents, &FOLDERID_Desktop, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos].into_iter().filter_map(|id| unsafe {
        let i: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None).ok()?;
        let hit = Hit { name: i.GetDisplayName(SIGDN_NORMALDISPLAY).map(take).ok()?, path: i.GetDisplayName(SIGDN_FILESYSPATH).map(take).ok()?, folder: true };
        Some(Near { hit, lift: 60, place: true })
    });
    let lately = if recent { crate::apps::recent(40) } else { vec![] };
    let lately = lately.into_iter().enumerate().map(|(i, (name, path))| Near { hit: Hit { name, path, folder: false }, lift: 40 - i as i32 / 2, place: false });
    places.chain(lately).collect()
}

/// Files and folders under the user's profile whose name contains every word of `query`, the newest first, and whether that is all.
pub fn search(query: &str, max: usize) -> Result<(Vec<Hit>, bool)> {
    let Some((home, names)) = home().zip(names(query, Ask::Typed)) else { return Ok((vec![], true)) };
    find(&home, &names, max)
}
/// Those that have accents where none was typed. The index takes an "e" for something else than an "é".
pub fn accented(query: &str, max: usize) -> (Vec<Hit>, bool) {
    let Some((home, names)) = home().zip(names(query, Ask::Accents)) else { return (vec![], true) };
    let q = Query::new(query);
    let (mut v, all) = find(&home, &names, 5 * max).unwrap_or_default();
    v.retain(|h| !h.name.is_ascii() && q.score(&Name::new(&h.name)).is_some());
    v.truncate(max);
    (v, all)
}
/// Those with a name like that: two letters the wrong way round or one too many, and else those that begin or end alike.
pub fn alike(query: &str, max: usize) -> Vec<Hit> {
    let Some(home) = home() else { return vec![] };
    let q = Query::new(query);
    for how in [Ask::Turned, Ask::Parts] {
        let Some(names) = names(query, how) else { return vec![] };
        let mut v = find(&home, &names, 5 * max).unwrap_or_default().0;
        v.retain(|h| q.score(&Name::new(&h.name)).is_some());
        v.truncate(max);
        if !v.is_empty() {
            return v;
        }
    }
    vec![]
}
/// The same everywhere else, for those who let Windows index more than their own folders. A disk it does not index has
/// nothing to say, and says so at once.
pub fn elsewhere(query: &str, max: usize) -> (Vec<Hit>, bool) {
    let Some((home, names)) = home().zip(names(query, Ask::Typed)) else { return (vec![], true) };
    let filter = format!("{names} AND NOT System.ItemPathDisplay:~<\"{home}\\\"");
    let (mut out, mut all) = (vec![], true);
    for disk in crate::stats::fixed() {
        if out.len() < max {
            let (v, whole) = find(&format!("{disk}:\\"), &filter, max - out.len()).unwrap_or_default();
            out.extend(v);
            all &= whole;
        } else {
            all = false;
        }
    }
    (out, all)
}

/// What programs keep for themselves, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 2] = [r"\AppData\", r"\Start Menu\"];

fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty())
}
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Typed,
    /// Any letter where one with an accent could be.
    Accents,
    /// Without one of the letters, or with two of them the other way round.
    Turned,
    /// Only the first or the second half.
    Parts,
}
/// The question to the index: every word somewhere in the name, in one of these ways.
fn names(query: &str, how: Ask) -> Option<String> {
    let words = |small: bool| {
        let words = query.split(|c: char| c.is_whitespace() || "'’".contains(c)).map(|w| w.replace(['"', '*', '(', ')', ':'], ""));
        words.filter(|w| !w.is_empty() && small != !smooth_core::search::small(w)).collect::<Vec<_>>()
    };
    let mut asked = words(false);
    if asked.is_empty() {
        asked = words(true);
    }
    let open = |c: &char| "aceiou".contains(*c);
    // With nearly nothing left of it, a word would be in half of all names.
    let accents = |w: &String| {
        let c: Vec<char> = w.chars().map(smooth_core::search::fold).collect();
        (c.iter().any(open) && c.iter().filter(|c| !open(c)).count() > 1).then_some(c)
    };
    if how == Ask::Accents {
        if !asked.iter().any(|w| accents(w).is_some()) {
            return None;
        }
        let one = |w: &String| match accents(w) {
            Some(c) => format!("System.FileName:~\"*{}*\"", c.iter().map(|c| if open(c) { '?' } else { *c }).collect::<String>()),
            None => format!("System.FileName:~=\"{w}\""),
        };
        return Some(asked.iter().map(one).collect::<Vec<_>>().join(" AND "));
    }
    if how != Ask::Typed && !asked.iter().any(|w| w.chars().count() > 4) {
        return None;
    }
    let one = |w: &String| {
        let c: Vec<char> = w.chars().collect();
        let mut ways: Vec<String> = match how {
            Ask::Turned if c.len() > 4 => {
                let turned = (1..c.len()).map(|i| [&c[..i - 1], &[c[i], c[i - 1]], &c[i + 1..]].concat());
                turned.chain((0..c.len()).map(|i| [&c[..i], &c[i + 1..]].concat())).map(String::from_iter).collect()
            }
            Ask::Parts if c.len() > 4 => vec![c[..c.len() / 2].iter().collect(), c[c.len() / 2..].iter().collect()],
            _ => vec![w.clone()],
        };
        ways.extend(ways.clone().iter().map(|w: &String| w.chars().map(smooth_core::search::fold).collect()));
        ways.sort();
        ways.dedup_by_key(|w| w.to_lowercase());
        format!("({})", ways.iter().map(|w| format!("System.FileName:~=\"{w}\"")).collect::<Vec<_>>().join(" OR "))
    };
    (!asked.is_empty()).then(|| asked.iter().map(one).collect::<Vec<_>>().join(" AND "))
}
fn find(dir: &str, filter: &str, max: usize) -> Result<(Vec<Hit>, bool)> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?.join()?;
    let items = dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?.join()?;
    let all = (items.Size()? as usize) < max;
    let hits = items
        .into_iter()
        .filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) }))
        .filter(|h| !h.path.is_empty() && !OF_NO_USE.iter().any(|p| h.path.contains(p)))
        .collect();
    Ok((hits, all))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_asked_of_the_index() {
        let is = |w: &str| format!("System.FileName:~=\"{w}\"");
        assert_eq!(names("facture de l'eau", Ask::Typed), Some(format!("({}) AND ({})", is("facture"), is("eau"))));
        assert_eq!(names("Résumé", Ask::Typed), Some(format!("({} OR {})", is("Résumé"), is("resume"))));
        assert_eq!((names("de la", Ask::Typed), names("\"*(", Ask::Typed)), (Some(format!("({}) AND ({})", is("de"), is("la"))), None));
        assert_eq!(names("fatcure 2025", Ask::Parts), Some(format!("({} OR {}) AND ({})", is("cure"), is("fat"), is("2025"))));
        assert_eq!(names("2025", Ask::Parts), None);
        assert_eq!(names("resume eau", Ask::Accents), Some(format!("System.FileName:~\"*r?s?m?*\" AND {}", is("eau"))));
        assert_eq!(names("eau", Ask::Accents), None);
        let turned = names("fatcure", Ask::Turned).unwrap();
        assert!(turned.contains(&is("facture")) && turned.contains(&is("facure")) && !turned.contains(&is("fatcure")));
    }
    #[test]
    #[ignore = "asks the index of this Windows"]
    fn what_the_index_says() {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::util::thread("files", move || {
            // How many and how long, never which: they are somebody's.
            let time = |what: &str, f: &dyn Fn() -> usize| {
                let t = std::time::Instant::now();
                println!("{what}: {} in {:?}", f(), t.elapsed());
            };
            time("near", &|| near(true).len());
            time("near again", &|| near(true).len());
            for q in ["facture", "fatcure", "photo", "resume", "zzzzqqq"] {
                time(q, &|| search(q, 40).unwrap().0.len());
                time(&format!("{q}, elsewhere"), &|| elsewhere(q, 40).0.len());
                time(&format!("{q}, accented"), &|| accented(q, 40).0.len());
                time(&format!("{q}, alike"), &|| alike(q, 40).len());
            }
            // Whether the index is blind to accents, with files it knows.
            let words = |h: &Hit| h.name.split(|c: char| !c.is_alphabetic()).filter(|w| w.contains('é') && w.chars().count() > 4).map(String::from).collect::<Vec<_>>();
            let (mut known, mut plain, mut now) = (0, 0, 0);
            for w in find(&home().unwrap(), "System.FileName:~\"*é*\"", 400).unwrap().0.iter().flat_map(words).take(8) {
                let low: String = w.chars().map(smooth_core::search::fold).collect();
                let has = |v: Vec<Hit>| v.iter().any(|h| h.name.contains(&w)) as u32;
                known += has(search(&w, 200).unwrap().0);
                plain += has(search(&low, 200).unwrap().0);
                now += has(accented(&low, 200).0);
            }
            println!("typed with accents {known}, without them {plain}, and now {now}");
            tx.send(()).unwrap();
        });
        rx.recv().unwrap();
    }
}
