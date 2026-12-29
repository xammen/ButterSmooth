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
    Widgets,
    /// Only for whoever has more than one screen.
    Screens,
    Ready,
}
impl Moment {
    pub const ALL: [Moment; 4] = [Moment::Style, Moment::Widgets, Moment::Screens, Moment::Ready];
    pub fn applies(self, screens: usize) -> bool {
        self != Moment::Screens || screens > 1
    }
    /// Those that are asked with so many screens.
    pub fn asked(screens: usize) -> impl DoubleEndedIterator<Item = Moment> {
        Self::ALL.into_iter().filter(move |m| m.applies(screens))
    }
    pub fn next(self, screens: usize) -> Option<Moment> {
        Self::asked(screens).find(|m| *m as u8 > self as u8)
    }
    pub fn back(self, screens: usize) -> Option<Moment> {
        Self::asked(screens).rev().find(|m| (*m as u8) < self as u8)
    }
    pub fn from(n: u8) -> Moment {
        Self::ALL.get(n as usize).copied().unwrap_or(Moment::Ready)
    }
}

/// The themes to choose from. The others are in the settings.
pub const STYLES: [&str; 4] = ["butter", "graphite", "paper", "echo"];

/// The widgets to choose from, in the order they come to stand in. `discord`: it is installed.
pub fn widgets(discord: bool) -> Vec<Island> {
    use Island::*;
    [Mail, Chat, Clips, Discord, Cpu, Memory, ScreenTime].into_iter().filter(|i| *i != Discord || discord).collect()
}
/// Puts one of them on the bar, or takes it off again. They stand before the network and the clock, in the order they are offered in.
pub fn put(bar: &mut Bar, i: Island, on: bool) {
    if i == Island::Discord {
        // Without a call there would be nothing to see of it.
        bar.discord_stays = on;
    }
    if !on {
        return bar.row.remove(i);
    }
    if bar.row.has(i) {
        return;
    }
    let all = widgets(true);
    let later = all.iter().skip_while(|o| **o != i).skip(1).copied().chain([Island::System, Island::Status]);
    let next = later.into_iter().find(|o| bar.row.has(*o));
    bar.row.add(i);
    bar.row.put_before(i, next);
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
/// Another one of the three for this screen alone.
pub fn turn(bar: &mut Bar, plugs: &[Plug], monitor: isize) {
    bar.others_offered = true;
    match on_screen(bar, plugs, monitor) {
        Some(Choice::Same) => bar.lighten_one(plugs, monitor),
        Some(Choice::Light) => bar.switch(plugs, monitor, false),
        _ => {
            bar.switch(plugs, monitor, true);
            bar.follow(plugs, monitor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use Choice::*;
    use Island::*;

    fn desk(n: isize) -> Vec<Plug> {
        (1..=n).map(|m| Plug { monitor: m, id: format!(r"\\?\DISPLAY#M{m}#5&1&0&UID{m}#{{e6f07b5f}}"), main: m == 1 }).collect()
    }
    #[test]
    fn with_one_screen_nobody_is_asked_about_others() {
        use Moment::*;
        assert_eq!(Moment::asked(1).collect::<Vec<_>>(), [Style, Widgets, Ready]);
        assert_eq!(Moment::asked(3).count(), 4);
        assert_eq!((Widgets.next(1), Widgets.next(2), Ready.next(3)), (Some(Ready), Some(Screens), None));
        assert_eq!((Ready.back(1), Ready.back(2), Style.back(3)), (Some(Widgets), Some(Screens), None));
        // The second screen was unplugged while it was asked about.
        assert_eq!((Screens.next(1), Screens.applies(1)), (Some(Ready), false));
        assert!(Moment::ALL.iter().enumerate().all(|(n, m)| *m as usize == n && Moment::from(n as u8) == *m));
    }
    #[test]
    fn the_styles_are_there() {
        assert!(STYLES.iter().all(|s| crate::theme::find(s).id == *s));
    }
    #[test]
    fn widgets_stand_in_the_same_order_however_they_are_chosen() {
        let mut c = Config::default();
        for i in [Memory, Mail, ScreenTime, Clips, Mail] {
            put(&mut c.bar, i, true);
        }
        assert_eq!(c.bar.order, [Apps, Music, Mail, Clips, Memory, ScreenTime, System, Status]);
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
    fn a_single_screen_goes_its_own_way() {
        let p = desk(3);
        let mut b = Config::default().bar;
        let all = |b: &Bar| (on_screen(b, &p, 2), on_screen(b, &p, 3));
        turn(&mut b, &p, 3);
        assert_eq!((all(&b), others(&b, &p)), ((Some(Same), Some(Light)), None));
        turn(&mut b, &p, 3);
        assert_eq!(all(&b), (Some(Same), Some(Nothing)));
        turn(&mut b, &p, 3);
        assert_eq!((all(&b), others(&b, &p)), ((Some(Same), Some(Same)), Some(Same)));
        // From none at all, only that one comes back.
        choose(&mut b, &p, Nothing);
        turn(&mut b, &p, 2);
        assert_eq!(all(&b), (Some(Same), Some(Nothing)));
        // One with a bar of its own is none of the three, and the first click makes it like the main one.
        b.arrange(&p, 2, crate::screens::Reach::Here, |r| r.take_off(Music));
        assert_eq!(all(&b).0, None);
        turn(&mut b, &p, 2);
        assert_eq!(all(&b).0, Some(Same));
        assert_eq!((Same.step(false), Same.step(true), Nothing.step(true)), (Same, Light, Nothing));
    }
}
