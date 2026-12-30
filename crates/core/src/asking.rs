// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the package from the Microsoft Store asks before it touches anything of Windows, and what an answer means. The store wants a
//! program to ask before it changes how Windows works, and to do no more than it was allowed.
//!
//! What somebody has said is in a file of its own and not among the settings: those may come from the version beside this one, and nobody has
//! said yes to this one by saying it there.
use crate::config::{AltTab, Config, Edge, Hide};
use serde::{Deserialize, Serialize};

/// Where the bar is to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Where the taskbar of Windows is, and that is hidden.
    Instead,
    /// At the other edge. The taskbar stays, and so do its keys.
    Beside,
}
/// Which of the keys it asks about stay with Windows, each for itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stay {
    pub win: bool,
    pub tab: bool,
}
/// It counts at once, and everything of it can be changed in the settings later on.
pub fn settle(c: &mut Config, place: Place, stay: Stay) {
    let g = &mut c.general;
    match place {
        Place::Instead => {
            g.replace_taskbar = true;
            g.win_key &= !stay.win;
            if stay.tab {
                g.alt_tab = AltTab::Windows;
            }
        }
        Place::Beside => {
            (g.replace_taskbar, g.win_key, g.media_keys, g.clips_key, g.alt_tab) = (false, false, false, false, AltTab::Windows);
            // Room is kept only in the place of the taskbar. A window that needs all of the screen gets it.
            (c.bar.edge, c.bar.hide) = (Edge::Top, Hide::Covered);
        }
    }
}

/// What a package cannot do is off, whatever a file from the version beside it says: Windows renews it, and it fetches no other program and puts
/// nothing into a browser.
pub fn fit(c: &mut Config) {
    c.general.updates = false;
    (c.music.tube, c.music.tube_offer) = (false, false);
    c.chat.codex = false;
}

/// What has been said so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    /// It may change what it asked about.
    pub agreed: bool,
    /// Where the version beside this one runs as well, this one is wanted.
    pub instead: bool,
    /// What the other one kept is to be brought over, by the next start.
    pub brings: bool,
    /// Where the bar is to be then.
    pub place: Option<Place>,
    pub stay: Stay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// May it take the place of the taskbar?
    May,
    /// The other version runs. Which of the two is it to be?
    Which,
}
/// What a start has to do first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    Ask(Question),
    /// End the other one, and look again.
    End,
    /// Bring over what it kept, and look again.
    Bring,
    Go,
}
impl Said {
    /// `runs`: the other version is there, and has the taskbar.
    pub fn first(&self, runs: bool) -> First {
        match () {
            _ if runs && !self.instead => First::Ask(Question::Which),
            _ if runs => First::End,
            _ if self.brings => First::Bring,
            _ if !self.agreed => First::Ask(Question::May),
            _ => First::Go,
        }
    }
    /// Yes, and there. `brings`: with what the other one kept.
    pub fn allow(&mut self, place: Place, stay: Stay, brings: bool) {
        (self.agreed, self.brings, self.place, self.stay) = (true, brings, Some(place), stay);
    }
    /// This one, and not the other. That one has the taskbar now, and this one is asked to do as it did. Whoever has used this one before has
    /// settings here, and they stay.
    pub fn prefer(&mut self, other_kept: bool) {
        self.brings = other_kept && !self.agreed;
        (self.agreed, self.instead) = (true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use First::*;

    #[test]
    fn nothing_happens_before_somebody_has_said_yes() {
        let mut s = Said::default();
        assert_eq!((s.first(false), s.first(true)), (Ask(Question::May), Ask(Question::Which)));
        s.allow(Place::Instead, Stay::default(), false);
        assert_eq!(s.first(false), Go);
        // Yes to the taskbar is no yes to ending something else.
        assert_eq!(s.first(true), Ask(Question::Which));
    }
    #[test]
    fn the_other_one_ends_before_anything_of_it_is_brought_over() {
        let mut s = Said::default();
        s.prefer(true);
        assert_eq!((s.first(true), s.first(false)), (End, Bring));
        s.brings = false;
        assert_eq!((s.first(true), s.first(false)), (End, Go), "from then on it does not ask again");
        // Somebody has used this one for a while: its settings are not replaced.
        let mut s = Said::default();
        s.allow(Place::Beside, Stay::default(), false);
        s.prefer(true);
        assert!(!s.brings && s.instead);
    }
    #[test]
    fn beside_leaves_windows_what_it_has() {
        let mut c = Config::default();
        settle(&mut c, Place::Beside, Stay::default());
        let g = &c.general;
        assert!(!g.replace_taskbar && !g.win_key && !g.media_keys && !g.clips_key && g.alt_tab == AltTab::Windows);
        assert_eq!((c.bar.edge, c.bar.hide), (Edge::Top, Hide::Covered));
        let mut c = Config::default();
        c.general.replace_taskbar = false;
        settle(&mut c, Place::Instead, Stay::default());
        assert_eq!(c, Config::default(), "yes means as it always is");
        // Each of the two keys goes its own way.
        for (stay, keys) in [(Stay { win: true, tab: false }, (false, AltTab::Bar)), (Stay { win: false, tab: true }, (true, AltTab::Windows))] {
            let mut c = Config::default();
            settle(&mut c, Place::Instead, stay);
            assert_eq!((c.general.win_key, c.general.alt_tab), keys);
        }
    }
    #[test]
    fn what_a_package_cannot_do_is_off() {
        let mut c = Config::default();
        (c.music.tube, c.chat.codex, c.general.updates) = (true, true, true);
        fit(&mut c);
        assert!(!c.music.tube && !c.music.tube_offer && !c.chat.codex && !c.general.updates);
        // Everything else stays as somebody has set it.
        let mut d = Config::default();
        fit(&mut d);
        assert_eq!(c, d);
    }
    #[test]
    fn it_is_written_down_and_read_again() {
        let mut s = Said::default();
        s.allow(Place::Beside, Stay::default(), true);
        let t = serde_json::to_string(&s).unwrap();
        assert!(t.contains("\"beside\"") && serde_json::from_str::<Said>(&t).unwrap() == s);
        assert_eq!(serde_json::from_str::<Said>("{}").unwrap(), Said::default());
    }
}
