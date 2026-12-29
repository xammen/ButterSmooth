// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What a program puts into the menu of its button on the taskbar: its tasks and its files (a "jump list"), as Windows keeps it.
//!
//! There are two files for each program, in `Recent\CustomDestinations` and `Recent\AutomaticDestinations`, named after its id. The first is what
//! the program has registered: groups of shortcuts, one after the other. The second is what Windows has noticed: a file with streams in it
//! ([MS-CFB]), of which `DestList` has all that is asked for here. Shortcuts are described in [MS-SHLLINK]; the two around them
//! are not documented, and what is said here was compared with those of a real computer.
//!
//! All of it is written by others. So nothing here trusts a size, a number or a chain: whatever does not fit ends the reading, and what was read
//! until then counts.

/// No file of either kind that is larger is read.
pub const MOST: u64 = 8 << 20;
/// So many entries of one group, and so many groups. Windows itself shows ten.
const ENTRIES: usize = 64;
const GROUPS: usize = 16;
/// No name, path or argument is longer.
const LETTERS: usize = 4096;

/// How Windows names the files of a program: a sum over its id in capitals.
pub fn name(id: &str) -> String {
    const POLY: u64 = 0x92C6_4265_D321_39A4;
    let mut sum = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        sum ^= b as u64;
        for _ in 0..8 {
            sum = if sum & 1 == 1 { sum >> 1 ^ POLY } else { sum >> 1 };
        }
    }
    format!("{sum:x}")
}

/// A shortcut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    /// What it is called: the title it was given, or what it says of itself. It may be `@file,-number`, which only Windows can read.
    pub title: String,
    /// The program or the file, with variables in it perhaps. Empty if only Windows can tell from `raw`.
    pub target: String,
    pub args: String,
    pub dir: String,
    pub icon: (String, i32),
    /// For a packaged app: which one, and what it is to be told.
    pub app: String,
    pub context: String,
    /// A line between two tasks.
    pub line: bool,
    /// All of it, as it was found.
    pub raw: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// What the program calls it.
    Own(String),
    /// Here belongs what Windows has noticed.
    Recent,
    Frequent,
    Tasks,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: Kind,
    pub links: Vec<Link>,
}

/// Something of which only so much is there.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    /// So many letters of UTF-16.
    fn text(&mut self, n: usize) -> Option<String> {
        Some(utf16(self.take(n.checked_mul(2)?)?))
    }
}
/// Up to the first zero, and never without end.
fn utf16(b: &[u8]) -> String {
    let all = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).take(LETTERS);
    char::decode_utf16(all).map(|c| c.unwrap_or('\u{fffd}')).collect()
}
fn at(b: &[u8], from: usize) -> Option<Bytes<'_>> {
    b.get(from..).map(Bytes)
}

/// `{00021401-0000-0000-C000-000000000046}`, which is before every shortcut.
const SHORTCUT: [u8; 16] = [0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
/// What every group ends with.
const END: u32 = 0xbabf_fbab;

/// The groups a program has registered, in its order.
pub fn custom(file: &[u8]) -> Vec<Group> {
    let mut all = vec![];
    let mut b = Bytes(file);
    let Some((2, n, _)) = (|| Some((b.u32()?, b.u32()?, b.u32()?)))() else { return all };
    for _ in 0..(n as usize).min(GROUPS) {
        let Some((group, whole)) = group(&mut b) else { break };
        all.push(group);
        if !whole {
            break;
        }
    }
    all
}
/// And whether what follows it can be found.
fn group(b: &mut Bytes) -> Option<(Group, bool)> {
    let kind = match b.u32()? {
        0 => {
            let n = b.u16()? as usize;
            Kind::Own(b.text(n)?)
        }
        1 => {
            let kind = match b.u32()? {
                1 => Kind::Frequent,
                2 => Kind::Recent,
                // Neither of them.
                u32::MAX => Kind::Own(String::new()),
                _ => return None,
            };
            let whole = b.u32() == Some(END);
            return Some((Group { kind, links: vec![] }, whole));
        }
        2 => Kind::Tasks,
        _ => return None,
    };
    let n = b.u32()? as usize;
    let mut links = vec![];
    for _ in 0..n.min(ENTRIES) {
        // Something else than a shortcut has no length of its own: nobody can tell where the next one begins.
        let next = (b.take(16) == Some(&SHORTCUT)).then(|| link(b)).flatten();
        let Some(l) = next else { return Some((Group { kind, links }, false)) };
        links.push(l);
    }
    let whole = n <= ENTRIES && b.u32() == Some(END);
    Some((Group { kind, links }, whole))
}

/// A shortcut, and `b` is behind it then.
pub fn read(raw: &[u8]) -> Option<Link> {
    link(&mut Bytes(raw))
}
fn link(b: &mut Bytes) -> Option<Link> {
    let all = b.0;
    let mut head = Bytes(b.take(76)?);
    if head.u32()? != 76 || head.take(16)? != SHORTCUT {
        return None;
    }
    let flags = head.u32()?;
    let is = |n: u32| flags & 1 << n != 0;
    let mut l = Link { icon: (String::new(), at(all, 56)?.u32()? as i32), ..Default::default() };
    if is(0) {
        let n = b.u16()? as usize;
        b.take(n)?;
    }
    if is(1) {
        let n = b.0.get(..4).map(|n| u32::from_le_bytes(n.try_into().unwrap()))? as usize;
        l.target = local(b.take(n.max(4))?).unwrap_or_default();
    }
    // What it says of itself, a relative path, the folder, the arguments, the file with the icon.
    let mut words: [String; 5] = Default::default();
    for (_, w) in words.iter_mut().enumerate().filter(|(n, _)| is(2 + *n as u32)) {
        let long = b.u16()? as usize;
        if long > LETTERS {
            // Half of the arguments would start something else.
            return None;
        }
        *w = if is(7) { b.text(long)? } else { ansi(b.take(long)?) };
    }
    let [about, _, dir, args, icon] = words;
    (l.title, l.dir, l.args, l.icon.0) = (about, dir, args, icon);
    // Blocks, each with its length, until one that has none.
    loop {
        let n = b.u32()? as usize;
        if n < 4 {
            break;
        }
        let mut block = Bytes(b.take(n - 4)?);
        match block.u32() {
            // The path with variables in it: it counts more than the one of the computer it was made on.
            Some(0xa000_0001) => {
                let path = block.0.get(260..).map(utf16).unwrap_or_default();
                if is(9) && !path.is_empty() {
                    l.target = path;
                }
            }
            Some(0xa000_0007) => {
                let path = block.0.get(260..).map(utf16).unwrap_or_default();
                if is(14) && !path.is_empty() {
                    l.icon.0 = path;
                }
            }
            Some(0xa000_0009) => properties(block.0, &mut l),
            _ => {}
        }
    }
    l.raw = all[..all.len() - b.0.len()].to_vec();
    Some(l)
}
/// Letters of the code page of whoever wrote it. Those are not known here, and new shortcuts have none.
fn ansi(b: &[u8]) -> String {
    b.iter().take_while(|c| **c != 0).take(LETTERS).map(|c| if c.is_ascii() { *c as char } else { '\u{fffd}' }).collect()
}
/// The path in what a shortcut knows about the place of its target. Nothing for one in the network: Windows is asked for that when it is clicked.
fn local(b: &[u8]) -> Option<String> {
    let number = |n: usize| at(b, n)?.u32().map(|v| v as usize);
    if number(8)? & 1 == 0 {
        return None;
    }
    let long = number(4)? >= 0x24;
    let part = |wide: usize, plain: usize| -> Option<String> {
        if long {
            let n = number(wide)?;
            if n != 0 {
                return b.get(n..).map(utf16);
            }
        }
        let s = ansi(b.get(number(plain)?..)?);
        // Better none than a wrong one.
        (!s.contains('\u{fffd}')).then_some(s)
    };
    let (base, rest) = (part(0x1c, 0x10)?, part(0x20, 0x18).unwrap_or_default());
    Some(if rest.is_empty() || base.ends_with('\\') { base + &rest } else { base + "\\" + &rest })
}
/// The few properties that matter here, from a store that has been written down ([MS-PROPSTORE]).
fn properties(b: &[u8], l: &mut Link) {
    // Title; and what the shell knows of apps.
    const TITLE: [u8; 16] = [0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9];
    const APPS: [u8; 16] = [0x55, 0x28, 0x4c, 0x9f, 0x79, 0x9f, 0x39, 0x4b, 0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3];
    let mut b = Bytes(b);
    while let Some(n) = b.u32().filter(|n| *n >= 28) {
        let Some(store) = b.take(n as usize - 4) else { return };
        let mut s = Bytes(store);
        let (Some(0x5350_5331), Some(kind)) = (s.u32(), s.take(16)) else { continue };
        while let Some(n) = s.u32().filter(|n| *n >= 13) {
            let Some(value) = s.take(n as usize - 4) else { break };
            let mut v = Bytes(value);
            let (Some(id), Some(_), Some(of)) = (v.u32(), v.take(1), v.u32()) else { break };
            let words = |mut v: Bytes| {
                let n = v.u32()? as usize;
                v.take(n.checked_mul(2)?).map(utf16)
            };
            // Some programs keep their titles as the other kind of text, which counts bytes.
            let bytes = |mut v: Bytes| {
                let n = v.u32()? as usize;
                v.take(n).map(utf16)
            };
            // A text, or yes and no.
            match (kind, id, of) {
                (k, 2, 8 | 31) if k == TITLE => l.title = if of == 8 { bytes(v) } else { words(v) }.filter(|t| !t.is_empty()).unwrap_or(std::mem::take(&mut l.title)),
                (k, 5, 31) if k == APPS => l.app = words(v).unwrap_or_default(),
                (k, 20, 31) if k == APPS => l.context = words(v).unwrap_or_default(),
                (k, 6, 11) if k == APPS => l.line = v.u16().is_some_and(|y| y != 0),
                _ => {}
            }
        }
    }
}

/// A file or a folder that Windows has seen with a program.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// A path, `knownfolder:{…}` or an address.
    pub path: String,
    /// Its place among those that somebody has pinned.
    pub pin: Option<u32>,
    /// When it was used last, in the time of Windows files, and how often.
    pub at: u64,
    pub uses: f32,
}
/// All of them: the pinned ones in their order, then the newest first.
pub fn automatic(file: &[u8]) -> Vec<Doc> {
    let mut all = stream(file, "DestList").map(|b| list(&b)).unwrap_or_default();
    all.sort_by_key(|d| (d.pin.unwrap_or(u32::MAX), std::cmp::Reverse(d.at)));
    all
}
fn list(b: &[u8]) -> Vec<Doc> {
    let mut all = vec![];
    let mut b = Bytes(b);
    let (Some(version), Some(n)) = (b.u32(), b.u32()) else { return all };
    // Of Windows 7 and 8, and of 10 and 11: there the path is further back, with something behind it.
    let (head, tail) = match version {
        1 | 2 => (112, 0),
        3..=6 => (128, 4),
        _ => return all,
    };
    if b.take(24).is_none() {
        return all;
    }
    for _ in 0..n.min(4096) {
        let Some(entry) = b.take(head) else { break };
        let Some(path) = b.u16().and_then(|n| b.text(n as usize)) else { break };
        if b.take(tail).is_none() {
            break;
        }
        let (Some(mut uses), Some(mut when), Some(mut pin)) = (at(entry, 96), at(entry, 100), at(entry, 108)) else { break };
        let time = when.take(8).map_or(0, |t| u64::from_le_bytes(t.try_into().unwrap()));
        let uses = uses.u32().map_or(0.0, f32::from_bits);
        let pin = pin.u32().filter(|p| *p < i32::MAX as u32);
        if !path.is_empty() {
            all.push(Doc { path, pin, at: time, uses: if uses.is_finite() { uses } else { 0.0 } });
        }
    }
    all
}

/// One of the streams of a file that has streams in it. No chain is followed for longer than there are sectors, so one that bites its
/// own tail ends as well.
fn stream(file: &[u8], name: &str) -> Option<Vec<u8>> {
    if file.get(..8)? != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] {
        return None;
    }
    let number = |n: usize| at(file, n)?.u32();
    let shift = at(file, 30)?.u16()?;
    if !matches!(shift, 9 | 12) || at(file, 32)?.u16()? != 6 {
        return None;
    }
    let size = 1usize << shift;
    let most = file.len() / size + 1;
    // The first sector is behind the head, which fills one itself.
    let sector = |n: u32| file.get((n as usize).checked_add(1)?.checked_mul(size)?..).map(|b| &b[..size.min(b.len())]);
    let numbers = |b: &[u8]| b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect::<Vec<_>>();
    // Which sectors say what follows on what: 109 in the head, and more of them in a chain.
    let mut maps = numbers(file.get(76..512)?);
    let mut more = number(68)?;
    for _ in 0..most {
        let Some(b) = Some(more).filter(|n| *n < NONE).and_then(sector) else { break };
        let mut all = numbers(b);
        more = all.pop()?;
        maps.extend(all);
    }
    let mut next = vec![];
    for n in maps.into_iter().filter(|n| *n < NONE).take(most) {
        next.extend(numbers(sector(n)?));
    }
    let chain = |from: u32, next: &[u32], most: usize| {
        let mut all = vec![];
        let mut n = from;
        while n < NONE && all.len() < most {
            all.push(n);
            n = next.get(n as usize).copied().unwrap_or(NONE);
        }
        all
    };
    let whole = |from: u32| -> Vec<u8> { chain(from, &next, most).into_iter().map_while(sector).flatten().copied().collect() };
    let names = whole(number(48)?);
    let find = |f: &dyn Fn(&[u8]) -> bool| {
        names.as_chunks::<128>().0.iter().find(|e| f(*e)).map(|e| (u32::from_le_bytes(e[116..120].try_into().unwrap()), u32::from_le_bytes(e[120..124].try_into().unwrap()) as usize))
    };
    let (from, long) = find(&|e| e[66] == 2 && utf16(&e[..64]) == name)?;
    let mut out = if long < number(56)? as usize {
        // Small ones share the sectors of the first entry, in pieces of 64.
        let (root, _) = find(&|e| e[66] == 5)?;
        let (shared, small) = (whole(root), numbers(&whole(number(60)?)));
        let pieces = chain(from, &small, shared.len() / 64 + 1);
        pieces.into_iter().map_while(|n| shared.get(n as usize * 64..)).flat_map(|b| &b[..64.min(b.len())]).copied().collect()
    } else {
        whole(from)
    };
    out.truncate(long);
    Some(out)
}
/// From here on a number of a sector is none.
const NONE: u32 = 0xffff_fffa;

/// Whether a path leads to another computer, as far as its letters tell. Windows knows of drives that do.
pub fn far(path: &str) -> bool {
    path.starts_with("\\\\") && !path.starts_with(r"\\?\") || path.starts_with(r"\\?\UNC\") || path.starts_with("//")
}
/// What a file or a folder is called in a list.
pub fn called(path: &str) -> &str {
    let short = path.trim_end_matches(['\\', '/']);
    let last = short.rsplit(['\\', '/']).next().unwrap_or(short);
    if last.is_empty() || last.ends_with(':') {
        path
    } else {
        last
    }
}
/// `text` with its middle left out where it has more than `most` letters: names of files differ at both ends.
pub fn shorten(text: &str, most: usize) -> String {
    let all: Vec<char> = text.chars().collect();
    if all.len() <= most || most < 5 {
        return text.into();
    }
    let end = (most - 1) * 2 / 5;
    let begin: String = all[..most - 1 - end].iter().collect();
    let rest: String = all[all.len() - end..].iter().collect();
    format!("{}…{}", begin.trim_end(), rest.trim_start())
}

#[cfg(test)]
mod tests;
