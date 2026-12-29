// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pins of Start in their order, and the folders among them. The list of pins in the settings stays what it was, one id
//! after the other, with those of a folder side by side: whoever reads only that has all pins and loses none. Which of them lie
//! in a folder, and what it is called, is in a file of its own.
use crate::Rect;
use serde::{Deserialize, Serialize};

/// A folder as it is written down. What is in it and not among the pins any more is not in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub id: u32,
    /// Empty: nobody has named it, and it has the name of what is in it.
    pub name: String,
    pub apps: Vec<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folders {
    pub all: Vec<Folder>,
    /// The pins of the Start of Windows have been offered, whatever the answer was.
    pub offered: bool,
}

/// What stands in the grid.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    App(String),
    Folder(u32),
}
/// A place in the grid, or in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Top(usize),
    In(u32, usize),
}
/// What happens to something that is let go here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drop {
    At(Place),
    /// It makes a folder with that one, or goes into it.
    Onto(Key),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    App(String),
    Folder(Folder),
}
impl Entry {
    pub fn key(&self) -> Key {
        match self {
            Entry::App(id) => Key::App(id.clone()),
            Entry::Folder(f) => Key::Folder(f.id),
        }
    }
    pub fn app(&self) -> Option<&str> {
        if let Entry::App(id) = self {
            Some(id)
        } else {
            None
        }
    }
    /// All that is in it, or itself.
    pub fn apps(&self) -> &[String] {
        match self {
            Entry::App(id) => std::slice::from_ref(id),
            Entry::Folder(f) => &f.apps,
        }
    }
}

/// The grid: what is in it, in its order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board(pub Vec<Entry>);

impl Board {
    /// A folder stands where its first app does. One with a single app left is none.
    pub fn new(pins: &[String], folders: &Folders) -> Board {
        let mut out: Vec<Entry> = vec![];
        let mut seen: Vec<&String> = vec![];
        for p in pins {
            if seen.contains(&p) {
                continue;
            }
            seen.push(p);
            let Some(f) = folders.all.iter().find(|f| f.apps.contains(p)) else {
                out.push(Entry::App(p.clone()));
                continue;
            };
            match out.iter_mut().find_map(|e| if let Entry::Folder(o) = e { Some(o).filter(|o| o.id == f.id) } else { None }) {
                Some(o) => o.apps.push(p.clone()),
                None => out.push(Entry::Folder(Folder { apps: vec![p.clone()], ..f.clone() })),
            }
        }
        let mut b = Board(out);
        b.tidy();
        b
    }
    /// What is written down: all pins, and what lies in which folder.
    pub fn parts(&self) -> (Vec<String>, Vec<Folder>) {
        let pins = self.0.iter().flat_map(|e| e.apps().to_vec()).collect();
        (pins, self.0.iter().filter_map(|e| if let Entry::Folder(f) = e { Some(f.clone()) } else { None }).collect())
    }
    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.0.iter().find_map(|e| if let Entry::Folder(f) = e { Some(f).filter(|f| f.id == id) } else { None })
    }
    fn folder_mut(&mut self, id: u32) -> Option<&mut Folder> {
        self.0.iter_mut().find_map(|e| if let Entry::Folder(f) = e { Some(f).filter(|f| f.id == id) } else { None })
    }
    pub fn place(&self, k: &Key) -> Option<Place> {
        self.0.iter().enumerate().find_map(|(i, e)| match (e, k) {
            _ if e.key() == *k => Some(Place::Top(i)),
            (Entry::Folder(f), Key::App(id)) => f.apps.iter().position(|a| a == id).map(|n| Place::In(f.id, n)),
            _ => None,
        })
    }
    /// The folder an app lies in.
    pub fn home(&self, id: &str) -> Option<u32> {
        match self.place(&Key::App(id.into()))? {
            Place::In(f, _) => Some(f),
            Place::Top(_) => None,
        }
    }
    /// The number of the folder that is made next.
    pub fn next(&self) -> u32 {
        let last = self.0.iter().filter_map(|e| if let Entry::Folder(f) = e { Some(f.id) } else { None }).max().unwrap_or(0);
        // After the highest number of all, which only a damaged file has, the first free one.
        last.checked_add(1).or_else(|| (1..).find(|n| self.folder(*n).is_none())).unwrap_or(1)
    }
    /// Take something out. Its folder stays, however little is left in it: `tidy` when it has been put down.
    pub fn take(&mut self, k: &Key) -> Option<Entry> {
        match self.place(k)? {
            Place::Top(i) => Some(self.0.remove(i)),
            Place::In(f, n) => Some(Entry::App(self.folder_mut(f)?.apps.remove(n))),
        }
    }
    /// Put something in front of what is there. A folder does not go into a folder, and stands after it instead.
    pub fn put(&mut self, e: Entry, at: Place) {
        let end = self.0.len();
        match (e, at) {
            (Entry::App(id), Place::In(f, n)) => match self.folder_mut(f) {
                Some(f) => f.apps.insert(n.min(f.apps.len()), id),
                None => self.0.push(Entry::App(id)),
            },
            (e, Place::In(f, _)) => {
                let i = self.0.iter().position(|x| x.key() == Key::Folder(f)).map_or(end, |i| i + 1);
                self.0.insert(i, e);
            }
            (e, Place::Top(i)) => self.0.insert(i.min(end), e),
        }
    }
    /// Let go of something. What was in no place yet is new. Returns the folder that has come of it.
    pub fn drop(&mut self, k: &Key, to: &Drop) -> Option<u32> {
        if *to == Drop::Onto(k.clone()) {
            return None;
        }
        let e = self.take(k).or(if let Key::App(id) = k { Some(Entry::App(id.clone())) } else { None })?;
        let new = match (to, e) {
            (Drop::At(p), e) => {
                self.put(e, *p);
                None
            }
            (Drop::Onto(Key::Folder(f)), e) => {
                self.put(e, Place::In(*f, usize::MAX));
                None
            }
            (Drop::Onto(on), Entry::App(id)) => match self.place(on) {
                Some(Place::Top(i)) => {
                    let Entry::App(first) = self.0[i].clone() else { return None };
                    let f = self.next();
                    self.0[i] = Entry::Folder(Folder { id: f, name: String::new(), apps: vec![first, id] });
                    Some(f)
                }
                Some(Place::In(f, n)) => {
                    self.put(Entry::App(id), Place::In(f, n + 1));
                    None
                }
                None => {
                    self.0.push(Entry::App(id));
                    None
                }
            },
            (_, e) => {
                self.0.push(e);
                None
            }
        };
        self.tidy();
        new
    }
    /// Folders with one app left are that app, and those with none are gone.
    pub fn tidy(&mut self) {
        self.0.retain(|e| !matches!(e, Entry::Folder(f) if f.apps.is_empty()));
        for e in &mut self.0 {
            if let Entry::Folder(f) = e {
                if f.apps.len() == 1 {
                    *e = Entry::App(f.apps.remove(0));
                }
            }
        }
    }
    /// What was in it stands in its place.
    pub fn dissolve(&mut self, id: u32) {
        let Some(Place::Top(i)) = self.place(&Key::Folder(id)) else { return };
        if let Entry::Folder(f) = self.0.remove(i) {
            self.0.splice(i..i, f.apps.into_iter().map(Entry::App));
        }
    }
    pub fn rename(&mut self, id: u32, name: &str) {
        if let Some(f) = self.folder_mut(id) {
            f.name = name.trim().into();
        }
    }
    /// Out of its folder, and right behind it.
    pub fn take_out(&mut self, id: &str) {
        let k = Key::App(id.into());
        let Some(Place::Top(i)) = self.home(id).and_then(|f| self.place(&Key::Folder(f))) else { return };
        self.drop(&k, &Drop::At(Place::Top(i + 1)));
    }

    /// Where the arrow keys take something, with so many in a row. Over the first and the last row of a folder it leaves that.
    pub fn step(&self, k: &Key, way: Way, cols: usize) -> Option<Place> {
        let (i, n, f) = match self.place(k)? {
            Place::Top(i) => (i, self.0.len(), None),
            Place::In(f, i) => (i, self.folder(f)?.apps.len(), Some(f)),
        };
        let to = match way {
            Way::Left => i.checked_sub(1),
            Way::Right => Some(i + 1).filter(|i| *i < n),
            Way::Up => i.checked_sub(cols),
            // In a row that is shorter it is the last one.
            Way::Down => Some((i + cols).min(n - 1)).filter(|t| t / cols > i / cols),
        };
        match (to, f) {
            (Some(t), Some(f)) => Some(Place::In(f, t)),
            (Some(t), None) => Some(Place::Top(t)),
            (None, Some(f)) => {
                let Place::Top(at) = self.place(&Key::Folder(f))? else { return None };
                Some(Place::Top(if matches!(way, Way::Left | Way::Up) { at } else { at + 1 }))
            }
            (None, None) => None,
        }
    }
    /// What lies beside something in the grid, to be put together with it.
    pub fn beside(&self, k: &Key, way: Way, cols: usize) -> Option<Key> {
        let Place::Top(i) = self.place(k)? else { return None };
        match self.step(k, way, cols)? {
            Place::Top(t) if t != i => Some(self.0[t].key()),
            _ => None,
        }
    }
}

impl Folders {
    /// Some ids stand for others now, see `tasks::mend`: `new` is what became of each of `old`.
    pub fn follow(&mut self, old: &[String], new: impl Fn(&str) -> String) -> bool {
        let was = self.all.clone();
        for a in self.all.iter_mut().flat_map(|f| &mut f.apps).filter(|a| old.contains(a)) {
            *a = new(a);
        }
        was != self.all
    }
}

// Under the pointer.

/// Something the grid shows, and where: the place of a tile, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub r: Rect,
    /// Where something is that is put in front of it, with the held one left out.
    pub at: Place,
    /// `None`: the gap for what is held.
    pub key: Option<Key>,
}
/// How much of a tile, from its middle, means the tile itself and not the place beside it.
const MIDDLE: f32 = 0.29;

/// What would happen to `held` with its middle at `p`. `card`: where the open folder lies. `now` is what would happen until now,
/// and stays where nothing says otherwise.
pub fn aim(cells: &[Cell], card: Option<(u32, Rect)>, grid: Rect, held: &Key, p: (f32, f32), now: Option<&Drop>) -> Option<Drop> {
    let folder = matches!(held, Key::Folder(_));
    let inside = card.filter(|c| c.1.contains(p.0, p.1));
    if inside.is_some() && folder {
        return now.cloned();
    }
    let mine = |c: &&Cell| match (c.at, inside) {
        (Place::In(f, _), Some((o, _))) => f == o,
        (Place::Top(_), None) => true,
        _ => false,
    };
    if let Some(c) = cells.iter().filter(mine).find(|c| c.r.contains(p.0, p.1)) {
        let Some(k) = &c.key else { return Some(Drop::At(c.at)) };
        let (dx, dy) = ((p.0 - c.r.cx()).abs() / c.r.w, (p.1 - c.r.cy()).abs() / c.r.h);
        // Folders do not lie in folders, and what is in one is already together.
        if dx < MIDDLE && dy < 0.4 && !folder && inside.is_none() {
            return Some(Drop::Onto(k.clone()));
        }
        let after = p.0 > c.r.cx();
        return Some(Drop::At(match c.at {
            Place::Top(i) => Place::Top(i + after as usize),
            Place::In(f, i) => Place::In(f, i + after as usize),
        }));
    }
    // Behind the last one there is room as well.
    let last = cells.iter().filter(mine).rfind(|c| c.r.y <= p.1);
    match (inside, last) {
        (Some(_), Some(c)) | (None, Some(c)) if inside.is_some() || grid.contains(p.0, p.1) => Some(Drop::At(match c.at {
            Place::Top(i) => Place::Top(i + c.key.is_some() as usize),
            Place::In(f, i) => Place::In(f, i + c.key.is_some() as usize),
        })),
        _ => now.cloned(),
    }
}

// Names.

/// What the apps of a folder have in common, as a word for `tr`.
const KINDS: [(&str, &[&str]); 9] = [
    (
        "Games",
        &[
            "steam",
            "epic games",
            "gog galaxy",
            "ubisoft",
            "battle.net",
            "riot",
            "league of legends",
            "valorant",
            "minecraft",
            "roblox",
            "xbox",
            "ea app",
            "fortnite",
            "solitaire",
            "geforce now",
            "playnite",
        ],
    ),
    ("Internet", &["chrome", "firefox", "edge", "opera", "brave", "vivaldi", "zen browser", "arc", "tor browser", "librewolf"]),
    ("Office", &["word", "excel", "powerpoint", "outlook", "onenote", "access", "publisher", "libreoffice", "writer", "calc", "impress", "acrobat", "notion", "teams"]),
    (
        "Development",
        &[
            "visual studio",
            "visual studio code",
            "cursor",
            "git",
            "github",
            "docker",
            "terminal",
            "powershell",
            "intellij",
            "pycharm",
            "webstorm",
            "rider",
            "android studio",
            "sublime text",
            "notepad++",
            "postman",
            "python",
            "wsl",
            "ubuntu",
            "claude",
            "codex",
        ],
    ),
    ("Pictures", &["photoshop", "lightroom", "illustrator", "gimp", "paint", "krita", "inkscape", "figma", "affinity", "photos", "blender", "darktable", "canva"]),
    ("Music", &["spotify", "deezer", "tidal", "apple music", "itunes", "foobar2000", "musicbee", "winamp", "audacity", "ableton", "fl studio", "media player"]),
    ("Videos", &["vlc", "netflix", "obs", "obs studio", "premiere", "davinci resolve", "capcut", "plex", "mpv", "youtube", "prime video", "disney+", "clipchamp", "handbrake"]),
    ("Messages", &["discord", "whatsapp", "telegram", "signal", "slack", "messenger", "skype", "zoom", "thunderbird", "element"]),
    (
        "Tools",
        &[
            "calculator",
            "calculatrice",
            "rechner",
            "7-zip",
            "winrar",
            "everything",
            "powertoys",
            "snipping tool",
            "task manager",
            "registry editor",
            "control panel",
            "file explorer",
            "notepad",
            "bloc-notes",
            "crystaldiskinfo",
            "cpu-z",
            "hwinfo",
            "revo uninstaller",
        ],
    ),
];
fn kind(id: &str, name: &str) -> Option<&'static str> {
    if id.starts_with("steam:") {
        return Some("Games");
    }
    let name = name.to_lowercase();
    // The longest name that is in it says most: Visual Studio is no office.
    let is = |w: &str| {
        name.match_indices(w).any(|(i, _)| {
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            edge(name[..i].chars().next_back()) && edge(name[i + w.len()..].chars().next())
        })
    };
    KINDS.iter().flat_map(|(k, all)| all.iter().map(move |w| (*k, *w))).filter(|(_, w)| is(w)).max_by_key(|(_, w)| w.len()).map(|(k, _)| k)
}
/// What a folder with these apps, each with its id and name, may be called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suggestion {
    /// To be translated.
    Kind(&'static str),
    /// Whoever has made all of them.
    Word(String),
}
pub fn suggest(apps: &[(String, String)]) -> Suggestion {
    let mut kinds = apps.iter().map(|(id, name)| kind(id, name));
    if let Some(k) = kinds.next().flatten().filter(|k| kinds.all(|o| o == Some(k))) {
        return Suggestion::Kind(k);
    }
    let word = |n: &str| n.split_whitespace().next().unwrap_or_default().to_string();
    let first = apps.first().map(|a| word(&a.1)).unwrap_or_default();
    if apps.len() > 1 && first.chars().count() > 2 && apps.iter().all(|a| word(&a.1).eq_ignore_ascii_case(&first)) {
        return Suggestion::Word(first);
    }
    Suggestion::Kind("Folder")
}

// The Start of Windows.

/// What `Export-StartLayout` has written: the pins in their order, each an app or the file of a shortcut. What there is besides
/// (tiles of the web, folders of a kind nobody has described) is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pinned {
    App(String),
    /// With `%NAMES%` of the environment in it.
    Link(String),
}
pub fn exported(json: &str) -> Vec<Pinned> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json.trim_start_matches('\u{feff}')) else { return vec![] };
    let text = |e: &serde_json::Value, k: &str| e.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    let one = |e: &serde_json::Value| text(e, "packagedAppId").or_else(|| text(e, "desktopAppId")).map(Pinned::App).or_else(|| text(e, "desktopAppLink").map(Pinned::Link));
    v.get("pinnedList").and_then(|l| l.as_array()).map_or(vec![], |l| l.iter().filter_map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn app(id: &str) -> Key {
        Key::App(id.into())
    }
    fn folders(all: &[(u32, &str, &[&str])]) -> Folders {
        Folders { all: all.iter().map(|(id, name, apps)| Folder { id: *id, name: name.to_string(), apps: s(apps) }).collect(), offered: false }
    }
    fn board(pins: &[&str], all: &[(u32, &str, &[&str])]) -> Board {
        Board::new(&s(pins), &folders(all))
    }
    /// `a [b c] d`
    fn says(b: &Board) -> String {
        let all: Vec<String> = b.0.iter().map(|e| if let Entry::Folder(f) = e { format!("[{}]", f.apps.join(" ")) } else { e.app().unwrap().into() }).collect();
        all.join(" ")
    }

    #[test]
    fn what_is_written_comes_back() {
        let b = board(&["a", "b", "c", "d"], &[(3, "Jeux", &["c", "b"])]);
        assert_eq!(says(&b), "a [b c] d");
        let (pins, all) = b.parts();
        assert_eq!(pins, s(&["a", "b", "c", "d"]));
        assert_eq!(Board::new(&pins, &Folders { all, offered: true }), b);
    }
    #[test]
    fn an_older_version_loses_nothing() {
        // It has unpinned one, pinned another, and knows nothing of folders.
        let f = [(1, "Jeux", &["b", "c", "d"][..]), (2, "", &["x", "y"][..])];
        assert_eq!(says(&board(&["a", "b", "d", "e"], &f)), "a [b d] e");
        // Those of a folder that were pulled apart are together again, where the first one is.
        assert_eq!(says(&board(&["b", "a", "d", "c"], &f)), "[b d c] a");
        assert_eq!(says(&board(&["a", "b"], &f)), "a b", "one is no folder");
        assert_eq!(says(&board(&["a", "b", "a", "b", "c"], &f)), "a [b c]");
        assert_eq!(says(&board(&[], &f)), "");
        let old: Folders = serde_json::from_str("{}").unwrap();
        assert_eq!(old, Folders::default());
    }
    #[test]
    fn put_together_and_apart() {
        let mut b = board(&["a", "b", "c", "d"], &[]);
        let f = b.drop(&app("d"), &Drop::Onto(app("b"))).unwrap();
        assert_eq!(says(&b), "a [b d] c");
        assert_eq!(b.drop(&app("a"), &Drop::Onto(Key::Folder(f))), None);
        assert_eq!(says(&b), "[b d a] c");
        assert_eq!(b.home("a"), Some(f));
        b.rename(f, "  Jeux ");
        assert_eq!(b.folder(f).unwrap().name, "Jeux");
        b.drop(&app("d"), &Drop::At(Place::Top(0)));
        assert_eq!(says(&b), "d [b a] c");
        b.take_out("b");
        assert_eq!(says(&b), "d a b c", "with one left it dissolves");
        assert_eq!(b.place(&Key::Folder(f)), None);
    }
    #[test]
    fn there_is_always_a_number_left() {
        let mut b = board(&["a", "b", "c", "d"], &[(u32::MAX, "", &["a", "b"])]);
        assert_eq!(b.drop(&app("d"), &Drop::Onto(app("c"))), Some(1));
        assert_eq!(says(&b), "[a b] [c d]");
    }
    #[test]
    fn one_from_the_list_of_all_apps() {
        let mut b = board(&["a", "b"], &[]);
        b.drop(&app("new"), &Drop::At(Place::Top(1)));
        assert_eq!(says(&b), "a new b");
        b.drop(&app("more"), &Drop::Onto(app("b")));
        assert_eq!(says(&b), "a new [b more]");
        assert_eq!(b.drop(&app("a"), &Drop::Onto(app("a"))), None);
        assert_eq!(says(&b), "a new [b more]");
    }
    #[test]
    fn folders_stay_out_of_folders() {
        let mut b = board(&["a", "b", "c", "d", "e"], &[(1, "", &["a", "b"]), (2, "", &["c", "d"])]);
        b.drop(&Key::Folder(1), &Drop::Onto(Key::Folder(2)));
        assert_eq!(says(&b), "[c d] [a b] e");
        b.drop(&Key::Folder(1), &Drop::Onto(app("e")));
        assert_eq!(b.parts().0.len(), 5, "nothing is lost");
        b.dissolve(1);
        assert_eq!(b.parts().0.len(), 5);
        assert!(b.folder(1).is_none() && b.folder(2).is_some());
        // The next one has a number of its own.
        assert_eq!(b.drop(&app("a"), &Drop::Onto(app("e"))), Some(3));
    }
    #[test]
    fn the_arrows() {
        let b = board(&["a", "b", "c", "d", "e", "f", "g"], &[(1, "", &["c", "d", "e"])]);
        // a b [c d e]
        // f g
        let go = |k: &str, w: Way| b.step(&app(k), w, 3);
        assert_eq!((go("a", Way::Left), go("a", Way::Right)), (None, Some(Place::Top(1))));
        assert_eq!((go("b", Way::Down), go("f", Way::Up), go("f", Way::Down)), (Some(Place::Top(4)), Some(Place::Top(0)), None));
        assert_eq!(b.step(&Key::Folder(1), Way::Down, 3), Some(Place::Top(4)), "to the end of a shorter row");
        assert_eq!((go("c", Way::Right), go("c", Way::Up), go("e", Way::Down)), (Some(Place::In(1, 1)), Some(Place::Top(2)), Some(Place::Top(3))));
        assert_eq!(b.beside(&app("b"), Way::Right, 3), Some(Key::Folder(1)));
        assert_eq!((b.beside(&app("a"), Way::Left, 3), b.beside(&app("c"), Way::Right, 3)), (None, None));
    }
    #[test]
    fn under_the_pointer() {
        // Three in a row, the second place is the gap, and an open folder under them.
        let cell = |x: f32, y: f32, at: Place, key: Option<Key>| Cell { r: rect(x, y, 100.0, 100.0), at, key };
        let cells = [
            cell(0.0, 0.0, Place::Top(0), Some(app("a"))),
            cell(100.0, 0.0, Place::Top(1), None),
            cell(200.0, 0.0, Place::Top(1), Some(Key::Folder(7))),
            cell(0.0, 120.0, Place::In(7, 0), Some(app("x"))),
            cell(100.0, 120.0, Place::In(7, 1), Some(app("y"))),
        ];
        let (card, grid) = (Some((7, rect(0.0, 100.0, 400.0, 130.0))), rect(0.0, 0.0, 400.0, 100.0));
        let at = |x, y| aim(&cells, card, grid, &app("h"), (x, y), None);
        assert_eq!(at(50.0, 50.0), Some(Drop::Onto(app("a"))));
        assert_eq!((at(5.0, 50.0), at(95.0, 50.0), at(150.0, 50.0)), (Some(Drop::At(Place::Top(0))), Some(Drop::At(Place::Top(1))), Some(Drop::At(Place::Top(1)))));
        assert_eq!((at(205.0, 50.0), at(250.0, 50.0), at(290.0, 50.0)), (Some(Drop::At(Place::Top(1))), Some(Drop::Onto(Key::Folder(7))), Some(Drop::At(Place::Top(2)))));
        assert_eq!(at(350.0, 50.0), Some(Drop::At(Place::Top(2))), "behind the last one");
        assert_eq!((at(50.0, 170.0), at(60.0, 170.0)), (Some(Drop::At(Place::In(7, 0))), Some(Drop::At(Place::In(7, 1)))), "nothing goes onto what is in a folder");
        assert_eq!(at(350.0, 170.0), Some(Drop::At(Place::In(7, 2))));
        assert_eq!(at(50.0, 900.0), None);
        let was = Drop::At(Place::Top(2));
        assert_eq!(aim(&cells, card, grid, &app("h"), (50.0, 900.0), Some(&was)), Some(was.clone()));
        // A folder goes beside, wherever it is.
        let folder = |x, y| aim(&cells, card, grid, &Key::Folder(9), (x, y), Some(&was));
        assert_eq!((folder(40.0, 50.0), folder(60.0, 50.0), folder(50.0, 170.0)), (Some(Drop::At(Place::Top(0))), Some(Drop::At(Place::Top(1))), Some(was.clone())));
    }
    #[test]
    fn names_that_make_sense() {
        let of = |v: &[(&str, &str)]| suggest(&v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
        assert_eq!(of(&[("steam://rungameid/1", "Hades"), ("x", "Epic Games Launcher")]), Suggestion::Kind("Games"));
        assert_eq!(of(&[("x", "Google Chrome"), ("y", "Mozilla Firefox")]), Suggestion::Kind("Internet"));
        assert_eq!(of(&[("x", "Visual Studio Code"), ("y", "Windows Terminal")]), Suggestion::Kind("Development"));
        assert_eq!(of(&[("x", "Adobe Photoshop 2026"), ("y", "Adobe Acrobat")]), Suggestion::Word("Adobe".into()));
        assert_eq!(of(&[("x", "Spotify"), ("y", "Excel")]), Suggestion::Kind("Folder"));
        assert_eq!(of(&[("x", "WordPad Classic"), ("y", "Passwords")]), Suggestion::Kind("Folder"), "only whole words count");
        assert_eq!(of(&[]), Suggestion::Kind("Folder"));
    }
    #[test]
    fn ids_that_changed() {
        let mut f = folders(&[(1, "", &["old", "b"])]);
        assert!(f.follow(&s(&["old", "b"]), |a| if a == "old" { "new".into() } else { a.into() }));
        assert_eq!(f.all[0].apps, s(&["new", "b"]));
        assert!(!f.follow(&s(&["b"]), |a| a.into()));
    }
    #[test]
    fn what_windows_has_pinned() {
        let json = "\u{feff}{\"pinnedList\":[{\"desktopAppLink\":\"%APPDATA%\\\\a.lnk\"},{\"packagedAppId\":\"P_1!App\"},{\"secondaryTile\":{\"tileId\":\"x\"}},{\"desktopAppId\":\"MSEdge\"}]}";
        assert_eq!(exported(json), [Pinned::Link("%APPDATA%\\a.lnk".into()), Pinned::App("P_1!App".into()), Pinned::App("MSEdge".into())]);
        assert_eq!((exported("{}"), exported("nonsense")), (vec![], vec![]));
    }
}
