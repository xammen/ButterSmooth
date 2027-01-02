//! A key of somebody's own for a tool: how it is written down, and what it takes from other programs.
use crate::i18n::tr;

/// Keys that are pressed together. `vk` is the number Windows has for the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u16,
}

const NAMED: &[(u16, &str)] = &[
    (0x13, "Pause"),
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2C, "PrintScreen"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x91, "ScrollLock"),
];

impl Combo {
    /// As it is in the file of the settings: `Ctrl+Shift+T`. A key without a name of its own is there by its number.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (on, name) in [(self.win, "Win+"), (self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                out += name;
            }
        }
        out + &match self.vk {
            v @ (0x30..=0x39 | 0x41..=0x5A) => (v as u8 as char).to_string(),
            v @ 0x70..=0x87 => format!("F{}", v - 0x6F),
            v => NAMED.iter().find(|n| n.0 == v).map_or(format!("#{v:X}"), |n| n.1.into()),
        }
    }
    pub fn read(s: &str) -> Option<Combo> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, win: false, vk: 0 };
        let mut parts = s.split('+').map(str::trim).peekable();
        while let Some(p) = parts.next() {
            if parts.peek().is_some() {
                match p {
                    "Ctrl" => c.ctrl = true,
                    "Alt" => c.alt = true,
                    "Shift" => c.shift = true,
                    "Win" => c.win = true,
                    _ => return None,
                }
                continue;
            }
            c.vk = match p.as_bytes() {
                [b @ (b'0'..=b'9' | b'A'..=b'Z')] => *b as u16,
                [b'#', ..] => u16::from_str_radix(&p[1..], 16).ok()?,
                [b'F', ..] => p[1..].parse::<u16>().ok().filter(|n| (1..=24).contains(n))? + 0x6F,
                _ => NAMED.iter().find(|n| n.1 == p)?.0,
            };
        }
        c.usable().then_some(c)
    }
    /// Whether it may be a key for a tool at all. A letter on its own, or with Shift, is for writing; Ctrl, Alt and the like are no keys
    /// on their own; and Escape, Enter, Tab and Backspace are needed everywhere.
    pub fn usable(&self) -> bool {
        if self.vk == 0 || self.vk > 0xFE || matches!(self.vk, 0x01..=0x0D | 0x10..=0x12 | 0x14 | 0x1B | 0x5B | 0x5C | 0x90 | 0xA0..=0xA5) {
            return false;
        }
        let alone = matches!(self.vk, 0x70..=0x87 | 0x2C | 0x13 | 0x91);
        // The one between Shift and W on European keyboards types `>`, but some would give that away: it is told and not forbidden.
        self.ctrl || self.alt || self.win || alone || self.shift && self.vk == 0xE2
    }
}

/// What somebody loses with this key, in one sentence, if it is known for something. `types`: what the keyboard writes with it.
pub fn takes(c: Combo, types: Option<char>) -> Option<String> {
    let only = |ctrl, alt, shift, win| (c.ctrl, c.alt, c.shift, c.win) == (ctrl, alt, shift, win);
    let letter = char::from_u32(c.vk as u32).filter(|l| l.is_ascii_uppercase());
    if let Some(t) = types.filter(|t| !t.is_control() && !c.win && (c.ctrl == c.alt)) {
        return Some(tr("You will no longer be able to type “{}” with it.").replace("{}", &t.to_string()));
    }
    let known = match (letter, c.vk) {
        (Some('T'), _) if only(true, false, true, false) => tr("In browsers, it reopens the tab you just closed."),
        (Some('N'), _) if only(true, false, true, false) => tr("In browsers, it opens a private window."),
        (Some('S'), _) if only(false, false, true, true) => tr("This is the screenshot key of Windows."),
        (Some('T'), _) if only(false, false, true, true) => tr("This is the key of PowerToys that reads text."),
        (Some('C' | 'X' | 'V'), _) if only(true, false, false, false) => tr("This is the key for copying and pasting everywhere."),
        (Some('Z' | 'Y'), _) if only(true, false, false, false) => tr("This is the key for undoing everywhere."),
        (Some('V'), _) if only(true, false, true, false) => tr("In many apps, it pastes without the formatting."),
        (Some(_), _) if only(true, false, false, false) => tr("Most apps already use this key for something."),
        (_, 0x2C) if only(false, false, false, false) => tr("This is the screenshot key of Windows."),
        (_, 0x73) if only(false, true, false, false) => tr("This is the key that closes windows."),
        (_, 0x74) if only(false, false, false, false) => tr("In browsers, it reloads the page."),
        (_, 0x70..=0x87) if only(false, false, false, false) => tr("Most apps already use this key for something."),
        _ if c.win => tr("Windows keeps many keys with Win for itself. If this one is taken, we will tell you."),
        _ => return None,
    };
    Some(known.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(s: &str) -> Combo {
        Combo::read(s).unwrap_or_else(|| panic!("{s}"))
    }
    #[test]
    fn a_key_is_read_as_it_was_written() {
        for s in ["Ctrl+Shift+T", "Alt+F4", "PrintScreen", "F9", "Win+Shift+S", "Ctrl+#BC", "Shift+#E2", "Ctrl+Alt+0"] {
            assert_eq!(c(s).write(), s);
        }
        for s in ["", "T", "Shift+T", "Ctrl", "Ctrl+", "Escape", "Ctrl+#1B", "Hyper+T", "F0", "F25", "Ctrl+Nothing", "#"] {
            assert_eq!(Combo::read(s), None, "{s}");
        }
    }
    #[test]
    fn it_says_what_a_key_takes_away() {
        assert!(takes(c("Ctrl+Shift+T"), None).unwrap().contains("reopens the tab"));
        // As a French keyboard writes it, and AltGr is Ctrl and Alt.
        assert!(takes(c("Shift+#E2"), Some('>')).unwrap().contains("“>”"));
        assert!(takes(c("Ctrl+Alt+E"), Some('€')).unwrap().contains("“€”"));
        assert!(takes(c("PrintScreen"), None).unwrap().contains("Windows"));
        assert_eq!(takes(c("Ctrl+Alt+F9"), None), None);
    }
}
