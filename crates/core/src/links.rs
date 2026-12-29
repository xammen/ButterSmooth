// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The ways out of this computer beside its network: the VPNs that are set up in Windows, the connection it shares, and all of
//! its radios at once. What there is, and what is being done about it.

/// How far a connection is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Off,
    Coming,
    On,
    Leaving,
}

/// Why a VPN did not connect, as far as it is of use to somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// A password, a certificate or a second step is wanted. That is between Windows and whoever sits there.
    Ask,
    Offline,
    NoAnswer,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub phase: Phase,
    pub trouble: Option<Trouble>,
}
impl Vpn {
    /// Where its switch stands: already there while it is on its way.
    pub fn on(&self) -> bool {
        matches!(self.phase, Phase::On | Phase::Coming)
    }
}

/// Why the connection is not shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WifiOff,
    Offline,
    Other,
}

/// The connection of this computer, shared by radio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    pub phase: Phase,
    /// What others find it under. Its password is not in here: that is asked for on its own, when somebody wants to see it.
    pub name: String,
    pub guests: u32,
    pub trouble: Option<Refusal>,
}
impl Share {
    pub fn on(&self) -> bool {
        matches!(self.phase, Phase::On | Phase::Coming)
    }
}

/// All radios together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// The airplane mode of Windows itself is on, by its own switch or by a key of the computer.
    pub flight: bool,
    /// None of them sends.
    pub silent: bool,
    /// Windows did not let us.
    pub refused: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    pub vpns: Vec<Vpn>,
    /// `None`: this computer cannot do that.
    pub share: Option<Share>,
    /// `None`: it has no radio.
    pub air: Option<Air>,
}

/// Every radio by its name, and whether it sends.
pub type Radios = [(String, bool)];

/// The radios that we switched off, so that only those come back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rest(Vec<String>);
impl Rest {
    pub fn read(text: &str) -> Rest {
        Rest(text.lines().filter(|l| !l.is_empty()).map(String::from).collect())
    }
    pub fn write(&self) -> String {
        self.0.join("\n")
    }
    /// The ones to switch now.
    pub fn change(&self, all: &Radios, silent: bool) -> Vec<String> {
        let other: Vec<String> = all.iter().filter(|r| r.1 == silent).map(|r| r.0.clone()).collect();
        if silent {
            return other;
        }
        let ours: Vec<String> = other.iter().filter(|r| self.0.contains(r)).cloned().collect();
        // They were switched off one by one, by somebody else. Then all of them are meant.
        if ours.is_empty() {
            other
        } else {
            ours
        }
    }
    /// These have been switched off by us.
    pub fn keep(&mut self, done: Vec<String>) {
        for r in done {
            if !self.0.contains(&r) {
                self.0.push(r);
            }
        }
    }
    /// Once one of them sends, somebody has decided otherwise, and what was before is over.
    pub fn look(&mut self, all: &Radios) {
        if all.iter().any(|r| r.1) {
            self.0.clear();
        }
    }
}
/// `None` without a radio.
pub fn air(all: &Radios, flight: bool, refused: bool) -> Option<Air> {
    (!all.is_empty()).then(|| Air { flight, silent: all.iter().all(|r| !r.1), refused })
}

/// What can be done about a paired Bluetooth device from here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// It comes and goes by itself.
    #[default]
    None,
    /// Whatever makes sound: its driver connects it and lets it go.
    Sound,
    /// The link can be cut, and only the device can begin another one.
    Cut,
}
impl Way {
    /// What its switch does now: `true` connects.
    pub fn offer(self, connected: bool) -> Option<bool> {
        match self {
            Way::Sound => Some(!connected),
            Way::Cut => connected.then_some(false),
            Way::None => None,
        }
    }
}

/// Of the id of a paired device, such as `Bluetooth#Bluetooth00:1a:7d:da:71:13-94:db:56:a9:d5:f1`, its own address. The first
/// one is that of the radio.
pub fn address(id: &str) -> Option<u64> {
    let hex: String = id.rsplit_once('-')?.1.split(':').collect();
    (hex.len() == 12).then(|| u64::from_str_radix(&hex, 16).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(v: &[(&str, bool)]) -> Vec<(String, bool)> {
        v.iter().map(|(n, on)| (n.to_string(), *on)).collect()
    }
    #[test]
    fn only_what_was_on_comes_back() {
        let mut r = Rest::default();
        let before = all(&[("Wi-Fi", true), ("Bluetooth", false)]);
        let off = r.change(&before, true);
        assert_eq!(off, ["Wi-Fi"]);
        r.keep(off);
        let silent = all(&[("Wi-Fi", false), ("Bluetooth", false)]);
        r.look(&silent);
        // Through a restart of the bar too.
        assert_eq!(Rest::read(&r.write()).change(&silent, false), ["Wi-Fi"]);
        // Somebody switched one on by hand: from here on it counts what is.
        r.look(&all(&[("Wi-Fi", false), ("Bluetooth", true)]));
        assert_eq!(r, Rest::default());
        assert_eq!(r.change(&silent, false), ["Wi-Fi", "Bluetooth"], "switched off by somebody else");
        assert!(Rest::read("").change(&[], false).is_empty());
    }
    #[test]
    fn silent_only_when_none_sends() {
        assert_eq!(air(&[], true, false), None);
        assert!(!air(&all(&[("a", false), ("b", true)]), false, false).unwrap().silent);
        // Windows lets Wi-Fi be on in its airplane mode.
        let a = air(&all(&[("a", false), ("b", true)]), true, false).unwrap();
        assert!(a.flight && !a.silent);
        assert!(air(&all(&[("a", false)]), false, false).unwrap().silent);
    }
    #[test]
    fn only_what_windows_can_do_is_offered() {
        assert_eq!((Way::Sound.offer(false), Way::Sound.offer(true)), (Some(true), Some(false)));
        assert_eq!((Way::Cut.offer(false), Way::Cut.offer(true)), (None, Some(false)));
        assert_eq!((Way::None.offer(false), Way::None.offer(true)), (None, None));
    }
    #[test]
    fn addresses() {
        assert_eq!(address("Bluetooth#Bluetooth00:1a:7d:da:71:13-94:db:56:a9:d5:f1"), Some(0x94db56a9d5f1));
        for wrong in ["", "Bluetooth", "Bluetooth#Bluetooth00:1a:7d:da:71:13", "a-b", "a-94:db:56:a9:d5", "a-94:db:56:a9:d5:zz"] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
    }
}
