// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
use super::*;

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}
fn counted(s: &str) -> Vec<u8> {
    [(s.encode_utf16().count() as u16).to_le_bytes().to_vec(), wide(s)].concat()
}
fn number(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}
/// A property store with a title, and perhaps the mark of a line.
fn store(title: &str, line: bool) -> Vec<u8> {
    let one = |kind: u128, id: u32, value: Vec<u8>| {
        let value = [number(id), vec![0], value].concat();
        let value = [number(value.len() as u32 + 4), value, number(0)].concat();
        let kind = [kind.to_le_bytes().as_slice()].concat();
        // The first three parts of such a number are written the other way round.
        let kind = [&kind[12..16], &kind[10..12], &kind[8..10], &kind[..8].iter().rev().copied().collect::<Vec<_>>()].concat();
        let all = [number(0x5350_5331), kind, value].concat();
        [number(all.len() as u32 + 4), all].concat()
    };
    let words = |s: &str| [number(31), number(s.encode_utf16().count() as u32 + 1), wide(s), vec![0; 2]].concat();
    let mut all = one(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9, 2, words(title));
    if line {
        all.extend(one(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3, 6, [number(11), vec![0xff, 0xff, 0, 0]].concat()));
    }
    let all = [all, number(0)].concat();
    [number(all.len() as u32 + 8), number(0xa000_0009), all].concat()
}
fn shortcut(target: &str, args: &str, title: &str, line: bool) -> Vec<u8> {
    let mut b = vec![0; 76];
    b[0] = 76;
    b[4..20].copy_from_slice(&SHORTCUT);
    // Ids, a place, a name, arguments, an icon, UTF-16.
    b[20..24].copy_from_slice(&(1u32 | 2 | 4 | 32 | 64 | 128).to_le_bytes());
    b[56..60].copy_from_slice(&3u32.to_le_bytes());
    b.extend([4, 0, 2, 0, 0, 0]);
    let mut place = [0u32, 0x24, 1, 0, 0, 0, 0, 0x24, 0].map(u32::to_le_bytes).concat();
    place.extend([wide(target), vec![0; 2]].concat());
    // The rest of the path is empty.
    let end = place.len() as u32 - 2;
    place[32..36].copy_from_slice(&end.to_le_bytes());
    let n = place.len() as u32;
    place[..4].copy_from_slice(&n.to_le_bytes());
    b.extend(place);
    b.extend([counted("about it"), counted(args), counted(r"C:\Program Files\Notes\notes.exe")].concat());
    b.extend(store(title, line));
    b.extend(number(0));
    b
}
fn file(groups: &[Vec<u8>]) -> Vec<u8> {
    [number(2), number(groups.len() as u32), number(0), groups.concat()].concat()
}
fn entries(all: &[Vec<u8>]) -> Vec<u8> {
    [number(all.len() as u32), all.iter().map(|l| [SHORTCUT.to_vec(), l.clone()].concat()).collect::<Vec<_>>().concat(), number(END)].concat()
}
fn sample() -> Vec<u8> {
    let exe = r"C:\Program Files\Notes\notes.exe";
    let tasks = [shortcut(exe, "--new \"a b\"", "Nouvelle fenêtre", false), shortcut("", "", "", true), shortcut(exe, "--private", "Fenêtre privée", false)];
    file(&[
        [number(0), counted("Récemment fermés"), entries(&[shortcut(exe, "https://example.org", "Un exemple", false)])].concat(),
        [number(1), number(2), number(END)].concat(),
        [number(2), entries(&tasks)].concat(),
    ])
}

#[test]
fn files_are_named_after_the_program() {
    // Known from every computer: the Explorer.
    assert_eq!(name("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
    assert_eq!(name("microsoft.windows.explorer"), name("Microsoft.Windows.Explorer"));
}

#[test]
fn groups_and_their_shortcuts_are_read() {
    let all = custom(&sample());
    assert_eq!(all.iter().map(|g| (&g.kind, g.links.len())).collect::<Vec<_>>(), [(&Kind::Own("Récemment fermés".into()), 1), (&Kind::Recent, 0), (&Kind::Tasks, 3)]);
    let t = &all[2].links;
    assert_eq!((t[0].title.as_str(), t[0].args.as_str(), t[0].target.as_str()), ("Nouvelle fenêtre", "--new \"a b\"", r"C:\Program Files\Notes\notes.exe"));
    assert_eq!(t[0].icon, (r"C:\Program Files\Notes\notes.exe".into(), 3));
    assert!(t[1].line && !t[0].line && !t[2].line);
    assert_eq!(t[2].raw, shortcut(r"C:\Program Files\Notes\notes.exe", "--private", "Fenêtre privée", false), "exactly what was there");
    assert_eq!(read(&t[2].raw).as_ref(), Some(&t[2]));
}

/// What cannot be understood ends the reading, and what was before it stays.
#[test]
fn what_is_strange_costs_only_the_rest() {
    let odd = [number(2), number(2), [SHORTCUT.to_vec(), shortcut("C:\\a.exe", "", "A", false)].concat(), vec![7; 60], number(END)].concat();
    let all = custom(&file(&[odd, [number(1), number(2), number(END)].concat()]));
    assert_eq!((all.len(), all[0].links.len()), (1, 1));
    assert!(custom(&[]).is_empty() && custom(&[2, 0, 0, 0]).is_empty() && custom(&[3; 400]).is_empty());
    // A number of entries, of letters and of bytes that nobody has.
    assert_eq!(custom(&file(&[[number(2), number(u32::MAX)].concat()])), [Group { kind: Kind::Tasks, links: vec![] }]);
    assert!(custom(&file(&[[number(0), vec![0xff, 0xff]].concat()])).is_empty());
    let mut long = shortcut("C:\\a.exe", "", "A", false);
    long[76..78].copy_from_slice(&[0xff, 0xff]);
    assert_eq!(read(&long), None);
}

/// A file with streams: `DestList` in sectors of its own, or as a small one among others.
fn compound(list: &[u8], small: bool) -> Vec<u8> {
    const S: usize = 512;
    let pad = |mut b: Vec<u8>| {
        b.resize(b.len().next_multiple_of(S), 0);
        b
    };
    let data = pad(list.to_vec());
    let n = data.len() / S;
    // Sector 0 says what follows, 1 has the names, 2 what follows in the small ones, then the data.
    let mut next = vec![0xffff_fffd, 0xffff_fffe, 0xffff_fffe];
    next.extend((0..n as u32).map(|i| if i as usize + 1 == n { 0xffff_fffe } else { 4 + i }));
    next.resize(S / 4, u32::MAX);
    let pieces = list.len().div_ceil(64) as u32;
    let mut little: Vec<u32> = (0..pieces).map(|i| if i + 1 == pieces { 0xffff_fffe } else { i + 1 }).collect();
    little.resize(S / 4, u32::MAX);
    let entry = |name: &str, kind: u8, from: u32, long: usize| {
        let mut e = wide(name);
        e.resize(128, 0);
        e[66] = kind;
        e[116..120].copy_from_slice(&from.to_le_bytes());
        e[120..124].copy_from_slice(&(long as u32).to_le_bytes());
        e
    };
    let names = [entry("Root Entry", 5, if small { 3 } else { 0xffff_fffe }, data.len()), entry("1", 2, 0, 0), entry("DestList", 2, if small { 0 } else { 3 }, list.len())].concat();
    let mut head = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    head.resize(S, 0xff);
    head[30..34].copy_from_slice(&[9, 0, 6, 0]);
    for (at, v) in [(48, 1), (56, 4096), (60, 2), (68, 0xffff_fffe), (76, 0)] {
        head[at..at + 4].copy_from_slice(&u32::to_le_bytes(v));
    }
    let words = |v: Vec<u32>| v.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
    [head, words(next), pad(names), words(little), data].concat()
}
fn seen(all: &[(&str, i32, u64)]) -> Vec<u8> {
    let mut b = [number(4), number(all.len() as u32), vec![0; 24]].concat();
    for (path, pin, at) in all {
        let mut e = vec![0; 128];
        e[96..100].copy_from_slice(&2.5f32.to_le_bytes());
        e[100..108].copy_from_slice(&at.to_le_bytes());
        e[108..112].copy_from_slice(&pin.to_le_bytes());
        b.extend([e, counted(path), vec![0; 4]].concat());
    }
    b
}

#[test]
fn files_are_pinned_first_then_the_newest() {
    let few = [("C:\\old.txt", -1, 5), ("C:\\second.txt", 1, 1), (r"\\server\share\new.txt", -1, 9), ("C:\\first.txt", 0, 2)];
    let paths = |b: &[u8]| automatic(b).into_iter().map(|d| (d.path, d.pin)).collect::<Vec<_>>();
    let want = [("C:\\first.txt", Some(0)), ("C:\\second.txt", Some(1)), (r"\\server\share\new.txt", None), ("C:\\old.txt", None)].map(|(p, n)| (p.to_string(), n));
    assert_eq!(paths(&compound(&seen(&few), true)), want);
    // More than fits into the small ones.
    let long: Vec<(String, i32, u64)> = (0..60).map(|i| (format!("C:\\{i}.txt"), -1, i)).collect();
    let long: Vec<_> = long.iter().map(|l| (l.0.as_str(), l.1, l.2)).collect();
    let all = automatic(&compound(&seen(&long), false));
    assert_eq!((all.len(), all[0].path.as_str(), all[59].path.as_str(), all[0].uses), (60, "C:\\59.txt", "C:\\0.txt", 2.5));
    // A version nobody knows yet.
    let mut new = seen(&few);
    new[0] = 9;
    assert!(automatic(&compound(&new, true)).is_empty());
}

/// Cut off anywhere, with any byte another one, and with chains that lead back to themselves: it ends, and soon.
#[test]
fn broken_files_do_no_harm() {
    let many: Vec<(String, i32, u64)> = (0..40).map(|i| (format!("C:\\folder\\{i}.txt"), i % 3 - 1, i as u64)).collect();
    let many: Vec<_> = many.iter().map(|l| (l.0.as_str(), l.1, l.2)).collect();
    let (list, large, small) = (sample(), compound(&seen(&many), false), compound(&seen(&many[..5]), true));
    let try_it = |b: &[u8]| {
        for g in custom(b) {
            assert!(g.links.len() <= ENTRIES && g.links.iter().all(|l| l.raw.len() <= b.len()));
        }
        assert!(automatic(b).len() <= 4096);
        let _ = read(b);
    };
    for whole in [&list, &large, &small] {
        (0..whole.len()).step_by(if whole.len() > 6000 { 7 } else { 1 }).for_each(|n| try_it(&whole[..n]));
        let mut dice = 0x9e37_79b9_7f4a_7c15u64;
        let mut roll = || {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            dice as usize
        };
        for _ in 0..6000 {
            let mut b = whole.clone();
            for _ in 0..1 + roll() % 4 {
                let n = roll() % b.len();
                b[n] = [0, 0xff, 0x7f, 1, roll() as u8][roll() % 5];
            }
            try_it(&b);
        }
    }
    // Every sector says that it follows itself.
    let mut round = large.clone();
    for (n, c) in round[512..1024].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *c = (n as u32).to_le_bytes();
    }
    try_it(&round);
    round[68..72].copy_from_slice(&0u32.to_le_bytes());
    try_it(&round);
}

#[test]
fn paths_are_told_apart_by_their_letters() {
    assert!(far(r"\\server\share\a.txt") && far(r"\\?\UNC\server\a") && far("//server/a"));
    assert!(!far(r"C:\a.txt") && !far(r"\\?\C:\a.txt") && !far("https://example.org"));
    assert_eq!((called(r"C:\a\b.txt"), called(r"C:\a\b\"), called(r"D:\"), called("")), ("b.txt", "b", r"D:\", ""));
}
#[test]
fn a_long_name_keeps_both_ends() {
    assert_eq!(shorten("court.txt", 20), "court.txt");
    let s = shorten("Compte rendu de la réunion du comité de pilotage - version 12 finale.docx", 34);
    assert!(s.chars().count() <= 34 && s.starts_with("Compte rendu") && s.ends_with("finale.docx"), "{s}");
}
