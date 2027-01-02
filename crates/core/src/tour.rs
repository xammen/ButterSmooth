// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The few questions after the very first opening: which of them there are for whom, and what an answer changes. Every answer
//! counts at once, so what is asked is seen on the bar itself.
use crate::config::{Bar, Island, Others};
use crate::screens::Plug;

/// What is asked, one after the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moment {
    #[default]
    Style,
    Clock,
    Widgets,
    Music,
    /// The mail and BetterTrumpet.
    Extras,
    /// The keys, the start with Windows, and the other screens if there are any.
    Ready,
    /// Only for a copy that lies wherever it was downloaded to, and right after it has been installed. It comes first.
    Install,
}
/// For whom it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// This copy is a download, and none is installed.
    pub adrift: bool,
    /// It was one a moment ago.
    pub fresh: bool,
}
impl Moment {
    /// In the order they are asked in.
    pub const ALL: [Moment; 7] = [Moment::Install, Moment::Style, Moment::Clock, Moment::Widgets, Moment::Music, Moment::Extras, Moment::Ready];
    pub fn applies(self, here: Here) -> bool {
        self != Moment::Install || here.adrift || here.fresh
    }
    fn place(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }
    /// Those that are asked here.
    pub fn asked(here: Here) -> impl DoubleEndedIterator<Item = Moment> {
        Self::ALL.into_iter().filter(move |m| m.applies(here))
    }
    pub fn next(self, here: Here) -> Option<Moment> {
        Self::asked(here).find(|m| m.place() > self.place())
    }
    pub fn back(self, here: Here) -> Option<Moment> {
        Self::asked(here).rev().find(|m| m.place() < self.place())
    }
    pub fn from(n: u8) -> Moment {
        Self::ALL.into_iter().find(|m| *m as u8 == n).unwrap_or(Moment::Ready)
    }
}

/// Where the copy that has just been installed goes on, and what it was installed from.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Left {
    pub at: u8,
    pub download: Option<Download>,
    /// Whether it is to start with Windows, once somebody has said so.
    pub boot: Option<bool>,
}
/// Whether it starts with Windows unless somebody says otherwise. `said`: what they have said until now, `on`: it does already,
/// `can`: it is installed, `off`: it was switched off in Windows itself.
pub fn boots(said: Option<bool>, on: bool, can: bool, off: bool) -> bool {
    !off && said.unwrap_or(on || can)
}
/// A program somebody has downloaded, and what tells it from another file that may lie in its place one day.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Download {
    pub path: std::path::PathBuf,
    /// Its disk, and its number there.
    pub number: (u32, u64),
    pub size: u64,
    /// SHA-256.
    pub sum: String,
}

/// Whoever only tries it is reminded once that it can be installed, so many seconds after the welcome.
pub const REMINDS: i64 = 3 * 86400;

/// The widgets to choose from, in the order they come to stand in on the bar.
pub const SHELF: [Island; 16] = {
    use Island::*;
    [Music, Mail, Chat, Clips, Toolbox, Discord, Ai, Github, Cpu, Memory, Disk, Network, ScreenTime, Spaces, Wallpaper, ShowDesktop]
};
/// Those that are seen first. The last one is for whoever has Discord, or else the screen time.
pub fn first(discord: bool) -> [Island; 5] {
    use Island::*;
    [Mail, Clips, Cpu, Memory, if discord { Discord } else { ScreenTime }]
}
/// All of them, those first.
pub fn widgets(discord: bool) -> Vec<Island> {
    let first = first(discord);
    first.into_iter().chain(SHELF.into_iter().filter(|i| !first.contains(i) && (*i != Island::Discord || discord))).collect()
}
/// Puts one of them on the bar, or takes it off again. They stand before the network and the clock, in the order of the shelf.
pub fn put(bar: &mut Bar, i: Island, on: bool) {
    if i == Island::Discord {
        // Without a call there would be nothing to see of it.
        bar.discord_stays = on;
    }
    if !on {
        return bar.row.take_off(i);
    }
    if bar.row.has(i) {
        return;
    }
    let later = SHELF.iter().skip_while(|o| **o != i).skip(1).copied().chain([Island::System, Island::Status]);
    let next = later.into_iter().find(|o| bar.row.has(*o));
    bar.row.add(i);
    // The one for the desktop is at the very end, where the corner of the screen is.
    if i != Island::ShowDesktop {
        bar.row.put_before(i, next);
    }
}

/// Which of the three places for music that are offered is the one in the settings, if it is one of them. `spotify`: its app, if it is here.
pub fn source(set: &str, spotify: Option<&str>) -> Option<u8> {
    match set {
        "" => Some(2),
        crate::sites::TUBE => Some(0),
        s => (Some(s) == spotify).then_some(1),
    }
}

/// What the other screens have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// All that the main one has.
    Same,
    /// The apps and the clock.
    Light,
    /// No bar.
    Nothing,
}
impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Same, Choice::Light, Choice::Nothing];
    pub fn step(self, right: bool) -> Choice {
        let n = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        Self::ALL[if right { (n + 1).min(2) } else { n.saturating_sub(1) }]
    }
}
/// What this screen has, if it is one of the three.
pub fn on_screen(bar: &Bar, plugs: &[Plug], monitor: isize) -> Option<Choice> {
    match () {
        _ if !bar.on(plugs, monitor) => Some(Choice::Nothing),
        _ if bar.follows(plugs, monitor) => Some(Choice::Same),
        _ if bar.light(plugs, monitor) => Some(Choice::Light),
        _ => None,
    }
}
/// What all of the others have, if that is the same.
pub fn others(bar: &Bar, plugs: &[Plug]) -> Option<Choice> {
    let mut all = plugs.iter().filter(|p| !p.main).map(|p| on_screen(bar, plugs, p.monitor));
    let first = all.next()??;
    all.all(|c| c == Some(first)).then_some(first)
}
/// The same for all of them, also for those that are still to come.
pub fn choose(bar: &mut Bar, plugs: &[Plug], to: Choice) {
    bar.others_offered = true;
    if to == Choice::Nothing {
        bar.all_screens = false;
        return;
    }
    bar.all_screens = true;
    for p in plugs.iter().filter(|p| !p.main) {
        bar.switch(plugs, p.monitor, true);
        if to == Choice::Same {
            bar.follow(plugs, p.monitor);
        }
    }
    if to == Choice::Same {
        bar.others = Others::Same;
    } else {
        bar.lighten(plugs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use Choice::*;
    use Island::*;

    /// Whoever goes through it again finds the music they have. What is not among the three is not taken for one of them.
    #[test]
    fn the_music_they_have_is_the_one_chosen() {
        assert_eq!([source("", None), source(crate::sites::TUBE, None), source("Spotify.id", Some("Spotify.id"))], [Some(2), Some(0), Some(1)]);
        assert_eq!([source("Tidal.exe", Some("Spotify.id")), source("Spotify.id", None)], [None, None]);
    }

    fn desk(n: isize) -> Vec<Plug> {
        (1..=n).map(|m| Plug { monitor: m, id: format!(r"\\?\DISPLAY#M{m}#5&1&0&UID{m}#{{e6f07b5f}}"), main: m == 1 }).collect()
    }
    #[test]
    fn the_questions_come_one_after_the_other() {
        use Moment::*;
        let here = Here::default();
        assert_eq!(Moment::asked(here).collect::<Vec<_>>(), [Style, Clock, Widgets, Music, Extras, Ready]);
        assert_eq!((Widgets.next(here), Ready.next(here), Style.back(here), Ready.back(here)), (Some(Music), None, None, Some(Extras)));
        assert!(Moment::ALL.iter().all(|m| Moment::from(*m as u8) == *m));
    }
    #[test]
    fn only_a_download_is_asked_about_installing_and_that_first() {
        use Moment::*;
        for here in [Here { adrift: true, fresh: false }, Here { adrift: false, fresh: true }] {
            assert_eq!(Moment::asked(here).next(), Some(Install));
            assert_eq!((Install.next(here), Style.back(here), Install.back(here)), (Some(Style), Some(Install), None));
        }
        let here = Here::default();
        assert_eq!((Install.applies(here), Install.next(here), Style.back(here)), (false, Some(Style), None));
    }
    #[test]
    fn a_no_to_starting_with_windows_stays_one() {
        assert!(boots(None, false, true, false) && boots(None, true, false, false) && !boots(None, false, false, false));
        for (on, can) in [(false, true), (true, true), (true, false)] {
            assert!(!boots(Some(false), on, can, false) && boots(Some(true), on, can, false));
        }
        // Windows has the last word.
        assert!([None, Some(true), Some(false)].into_iter().all(|said| !boots(said, false, true, true)));
        let left = |t: &str| serde_json::from_str::<Left>(t).unwrap().boot;
        assert_eq!((left(r#"{ "at": 5 }"#), left(r#"{ "at": 5, "boot": false }"#)), (None, Some(false)));
    }
    #[test]
    fn a_few_are_seen_first_and_none_is_missing_then() {
        for discord in [true, false] {
            let all = widgets(discord);
            assert_eq!((all.len(), &all[..5]), (15 + discord as usize, &first(discord)[..]));
            assert!(all.iter().all(|i| all.iter().filter(|o| *o == i).count() == 1));
        }
    }
    #[test]
    fn widgets_stand_in_the_same_order_however_they_are_chosen() {
        let mut c = Config::default();
        for i in [Memory, Mail, ScreenTime, Clips, Mail] {
            put(&mut c.bar, i, true);
        }
        assert_eq!(c.bar.order, [Apps, Music, Mail, Clips, Memory, ScreenTime, System, Status]);
        put(&mut c.bar, ShowDesktop, true);
        assert_eq!(c.bar.order.last(), Some(&ShowDesktop));
        put(&mut c.bar, ShowDesktop, false);
        put(&mut c.bar, Music, false);
        assert!(!c.bar.has(Music));
        put(&mut c.bar, Music, true);
        put(&mut c.bar, Clips, false);
        put(&mut c.bar, Clips, false);
        put(&mut c.bar, Chat, true);
        assert_eq!(c.bar.order, [Apps, Music, Mail, Chat, Memory, ScreenTime, System, Status]);
    }
    #[test]
    fn discord_is_offered_to_whoever_has_it_and_can_be_seen_without_a_call() {
        assert!(!widgets(false).contains(&Discord) && widgets(true).contains(&Discord));
        let mut c = Config::default();
        put(&mut c.bar, Discord, true);
        assert!(c.bar.has(Discord) && c.bar.discord_stays);
        put(&mut c.bar, Discord, false);
        assert_eq!(c.bar, Config::default().bar);
    }
    #[test]
    fn the_other_screens_do_as_they_are_told_and_all_of_it_can_be_taken_back() {
        let p = desk(3);
        let mut b = Config::default().bar;
        assert_eq!(others(&b, &p), Some(Same));
        for to in [Light, Nothing, Same, Nothing, Light, Same, Light] {
            choose(&mut b, &p, to);
            assert_eq!((others(&b, &p), b.on(&p, 1), b.row_on(&p, 1).has(Music)), (Some(to), true, true), "{to:?}");
            // One that is plugged in later gets the same.
            let four = desk(4);
            assert_eq!(on_screen(&b, &four, 4), Some(to), "{to:?}");
        }
        assert!(b.others_offered);
    }
    #[test]
    fn a_single_screen_can_go_its_own_way() {
        let p = desk(3);
        let mut b = Config::default().bar;
        b.lighten_one(&p, 3);
        assert_eq!((on_screen(&b, &p, 2), on_screen(&b, &p, 3), others(&b, &p)), (Some(Same), Some(Light), None));
        // One with a bar of its own is none of the three, until all of them get the same.
        b.arrange(&p, 2, crate::screens::Reach::Here, |r| r.take_off(Music));
        assert_eq!(on_screen(&b, &p, 2), None);
        choose(&mut b, &p, Same);
        assert_eq!(others(&b, &p), Some(Same));
    }
}
