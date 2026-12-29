//! The languages of the keyboard: what each is called in a few letters, and what an input method says of itself.

/// One the user can choose, as Windows lists them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The lower half says the language, the upper half which keyboard.
    pub id: isize,
    /// `en`, and `GB`.
    pub language: String,
    pub region: String,
    /// The language in words.
    pub name: String,
    /// The keyboard in words, such as "French (AZERTY)". Empty for an input method.
    pub keys: String,
    /// The key of the keyboard in the registry, such as `0002040c`.
    pub code: String,
    /// What the bar shows; see `label`.
    pub short: String,
}

impl Layout {
    /// The keyboard in words, unless it only says the language once more.
    pub fn keyboard(&self) -> &str {
        if self.keys.eq_ignore_ascii_case(&self.name) {
            ""
        } else {
            &self.keys
        }
    }
}

/// Keyboards that people know by a name of their own, and that name.
fn famous(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "0002040c" => "BÉPO",
        "00010409" | "00030409" | "00040409" => "DVORAK",
        "00020409" => "INTL",
        "00060409" => "COLEMAK",
        "00000452" => "EXT",
        "00020407" | "00030407" => "E1",
        "00010415" => "214",
        _ => return None,
    })
}

/// Give each a short label. The language says it all until there are two of one language. Then their regions do, `US` and `UK`, or
/// the name of the keyboard, or a small number.
pub fn label(all: &mut [Layout]) {
    let base = |l: &Layout| match l.language.as_str() {
        // As people who write it would.
        "zh" => "中".to_string(),
        "ja" => "あ".to_string(),
        "ko" => "한".to_string(),
        other => other.to_uppercase(),
    };
    let region = |l: &Layout| if l.region == "GB" { "UK".to_string() } else { l.region.clone() };
    let mut labels: Vec<String> = vec![];
    for (i, l) in all.iter().enumerate() {
        let same: Vec<&Layout> = all.iter().filter(|o| o.language == l.language).collect();
        // `CA` is Canada, but next to Catalan it would be anybody's guess.
        let clear = |k: &&Layout| {
            let r = region(k);
            !r.is_empty() && same.iter().filter(|s| region(s) == r).count() == 1 && !all.iter().any(|o| o.language != l.language && base(o) == r)
        };
        let mut says = match famous(&l.code) {
            _ if same.len() == 1 => base(l),
            _ if same.iter().all(clear) => region(l),
            Some(name) => format!("{} {name}", base(l)),
            None => base(l),
        };
        if labels.contains(&says) {
            let n = all[..i].iter().filter(|o| o.language == l.language).count();
            says = format!("{}{}", base(l), ['²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'].get(n.max(1) - 1).unwrap_or(&'⁺'));
        }
        labels.push(says);
    }
    for (l, short) in all.iter_mut().zip(labels) {
        l.short = short;
    }
}

/// Japanese, Chinese and Korean are written with an input method, which also has a way of writing Latin letters.
pub fn writes_two_ways(id: isize) -> bool {
    matches!(id & 0x3FF, 0x04 | 0x11 | 0x12)
}
/// The sign for what an input method writes now, from what it tells: whether it is on, and the bits of its mode.
pub fn sign(id: isize, on: bool, mode: u32) -> Option<&'static str> {
    let (own, katakana) = (on && mode & 1 != 0, mode & 2 != 0);
    Some(match id & 0x3FF {
        0x04 if own => "中",
        0x04 => "英",
        0x11 if own && katakana => "ア",
        0x11 if own => "あ",
        0x12 if own => "가",
        0x11 | 0x12 => "A",
        _ => return None,
    })
}

/// Where something of Windows has to go so that it does not lie on the bar. All are left, top, right, bottom in pixels. `None`: it does
/// not. It goes straight up from a bar below, and down from one above.
pub fn off_the_bar(it: [i32; 4], bar: [i32; 4], screen: [i32; 4]) -> Option<(i32, i32)> {
    const AIR: i32 = 8;
    let over = it[0] < bar[2] && it[2] > bar[0] && it[1] < bar[3] && it[3] > bar[1];
    let below = bar[1] + bar[3] > screen[1] + screen[3];
    let y = if below { bar[1] - AIR - (it[3] - it[1]) } else { bar[3] + AIR };
    // One that is as tall as the screen is no small display, and there is no place for it.
    (over && y >= screen[1] && y + it[3] - it[1] <= screen[3]).then_some((it[0], y))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn labels(all: &[(&str, &str, &str)]) -> Vec<String> {
        let mut v: Vec<Layout> = all.iter().map(|(l, r, k)| Layout { language: l.to_string(), region: r.to_string(), code: k.to_string(), ..Default::default() }).collect();
        label(&mut v);
        v.into_iter().map(|l| l.short).collect()
    }
    #[test]
    fn two_keyboards_never_share_a_label() {
        assert_eq!(labels(&[("fr", "FR", "0000040c"), ("en", "US", "00000409")]), ["FR", "EN"]);
        assert_eq!(labels(&[("en", "US", ""), ("de", "DE", ""), ("en", "GB", "")]), ["US", "DE", "UK"]);
        assert_eq!(labels(&[("en", "US", ""), ("en", "US", ""), ("en", "GB", "")]), ["EN", "EN²", "EN³"], "a region that says nothing");
        assert_eq!(labels(&[("fr", "FR", ""), ("ca", "ES", ""), ("fr", "CA", "")]), ["FR", "CA", "FR²"], "not two languages under one name");
        assert_eq!(labels(&[("fr", "FR", "0000040c"), ("fr", "FR", "0002040c")]), ["FR", "FR BÉPO"]);
        assert_eq!(labels(&[("en", "US", "00000409"), ("en", "US", "00020409"), ("en", "US", "00010409"), ("en", "US", "00030409")]), ["EN", "EN INTL", "EN DVORAK", "EN⁴"]);
        assert_eq!(labels(&[("sr", "", ""), ("sr", "RS", "")]), ["SR", "SR²"]);
        assert_eq!(labels(&[("fil", "PH", "")]), ["FIL"]);
        assert_eq!(labels(&[("zh", "CN", ""), ("en", "US", "")]), ["中", "EN"]);
        assert_eq!(labels(&[("zh", "CN", ""), ("zh", "TW", "")]), ["CN", "TW"]);
    }
    #[test]
    fn what_an_input_method_writes() {
        let (zh, ja, ko, pl) = (0x0804_0804, 0x0411_0411, 0x0412_0412, 0x0415_0415);
        assert_eq!([sign(zh, true, 1), sign(zh, true, 0), sign(zh, false, 1)], [Some("中"), Some("英"), Some("英")]);
        assert_eq!([sign(ja, true, 9), sign(ja, true, 11), sign(ja, false, 9)], [Some("あ"), Some("ア"), Some("A")]);
        assert_eq!([sign(ko, true, 1), sign(ko, true, 0), sign(pl, true, 1)], [Some("가"), Some("A"), None]);
        // Taiwan and Hong Kong write Chinese too. The numbers of keyboards are negative now and then.
        assert!(writes_two_ways(0x0404_0404) && writes_two_ways(0xE020_0411u32 as i32 as isize) && !writes_two_ways(pl));
    }
    #[test]
    fn the_display_of_windows_makes_room_for_the_bar() {
        let screen = [0, 0, 2560, 1440];
        let (below, above) = ([0, 1392, 2560, 1440], [0, 0, 2560, 48]);
        assert_eq!(off_the_bar([2200, 1100, 2540, 1420], below, screen), Some((2200, 1064)));
        assert_eq!(off_the_bar([2200, 1000, 2540, 1380], below, screen), None, "it is above it already");
        assert_eq!(off_the_bar([2200, 10, 2540, 300], above, screen), Some((2200, 56)));
        assert_eq!(off_the_bar([0, 0, 2560, 1440], below, screen), None, "that is no small display");
        // A dock in the middle leaves the corner free.
        assert_eq!(off_the_bar([2200, 1100, 2540, 1420], [700, 1380, 1860, 1430], screen), None);
        assert_eq!(off_the_bar([-300, 1100, -20, 1420], [-2560, 1392, 0, 1440], [-2560, 0, 0, 1440]), Some((-300, 1064)));
    }
}
