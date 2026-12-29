// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Mute and deafen in Discord: which program it is, which of its switches they are, and what may be said about them.
//! When in doubt nothing is found, for a wrong guess would open a microphone.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    Mute,
    Deafen,
}

/// What the two switches say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    pub muted: bool,
    pub deafened: bool,
}
impl Voice {
    pub fn on(self, s: Switch) -> bool {
        match s {
            Switch::Mute => self.muted,
            Switch::Deafen => self.deafened,
        }
    }
}

/// Why nothing can be said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silent {
    /// It does not answer, or does not have them at the moment.
    NoAnswer,
    /// It is minimised, and what it says then may be old.
    Minimised,
}

/// What is known of a Discord whose preview is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// The window that has the switches.
    Voice(isize, Voice),
    Nothing(Silent),
}

/// Is this the desktop client, or one of its two early versions?
pub fn is_client(exe: &str) -> bool {
    let name = exe.rsplit('\\').next().unwrap_or("");
    ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// The same among the programs of Start, by the name Windows knows it by or the one it has there.
pub fn is_discord(id: &str, name: &str) -> bool {
    is_client(id) || id.starts_with("com.squirrel.Discord") || ["Discord", "Discord PTB", "Discord Canary"].contains(&name)
}

/// What Discord 2 calls them itself, in every language.
pub const IDS: [&str; 2] = ["user-panel-mute", "user-panel-deafen"];

/// Its button for leaving a call. It is there as long as there is one.
pub const LEAVE: &str = "rtc-disconnect";

/// By the ids of all switches of a window: which are mute and deafen.
pub fn by_id<S: AsRef<str>>(ids: &[S]) -> Option<(usize, usize)> {
    let one = |id: &str| {
        let mut all = ids.iter().enumerate().filter(|(_, s)| s.as_ref() == id).map(|(i, _)| i);
        all.next().filter(|_| all.next().is_none())
    };
    Some((one(IDS[0])?, one(IDS[1])?))
}
/// By their classes, for the Discord that is a browser inside. It has no ids for them, but the class begins with a name from
/// its source, and mute comes first. Anything else than exactly two means that Discord has changed.
pub fn by_class<S: AsRef<str>>(classes: &[S]) -> Option<(usize, usize)> {
    let mut own = classes.iter().enumerate().filter(|(_, c)| c.as_ref().split(' ').any(|t| t.starts_with("audioButton"))).map(|(i, _)| i);
    let (Some(mute), Some(deafen), None) = (own.next(), own.next(), own.next()) else { return None };
    Some((mute, deafen))
}

/// What the two are called where we know it, off and on. Only ever used against a find, never to make one: most
/// languages are not in here.
const NAMES: [[&[&str]; 2]; 2] = [
    [&["Mute", "Couper le micro", "Rendre muet", "Stummschalten"], &["Unmute", "Réactiver le micro", "Rétablir le micro", "Stummschaltung aufheben"]],
    [&["Deafen", "Mettre en sourdine", "Ein- und Ausgabe deaktivieren"], &["Undeafen", "Désactiver la sourdine", "Ein- und Ausgabe aktivieren"]],
];
fn named(name: &str) -> Option<Switch> {
    let is = |s: usize| NAMES[s].iter().flat_map(|n| n.iter()).any(|n| n.eq_ignore_ascii_case(name.trim()));
    [Switch::Mute, Switch::Deafen].into_iter().find(|s| is(*s as usize))
}
/// Whether the names say that these are something else.
pub fn denied(mute: &str, deafen: &str) -> bool {
    named(mute) == Some(Switch::Deafen) || named(deafen) == Some(Switch::Mute)
}

/// What is looked at again and again, and when that may be said.
#[derive(Debug, Default)]
pub struct Watch {
    misses: u32,
    /// The last that was read, and whether the window was minimised then.
    last: Option<(isize, Voice, bool)>,
    /// It has been seen to change while minimised, so it goes on telling the truth there.
    pub lively: bool,
    said: Option<Says>,
}
/// So many looks in vain before it is said: a program sets up what screen readers see only once somebody asks.
pub const PATIENCE: u32 = 10;

impl Watch {
    pub fn new(lively: bool) -> Watch {
        Watch { lively, ..Default::default() }
    }
    /// Another look: what was read from which window, and whether what is read there can be old. Returns what is news.
    pub fn look(&mut self, read: Option<(isize, Voice)>, stale: bool) -> Option<Says> {
        let says = match read {
            Some(now) => {
                self.misses = 0;
                // Both looks have to be at the minimised window: the first of them may bring what was missed just before.
                self.lively |= stale && self.last.is_some_and(|l| l.2 && l.0 == now.0 && l.1 != now.1);
                self.last = Some((now.0, now.1, stale));
                if stale && !self.lively {
                    Says::Nothing(Silent::Minimised)
                } else {
                    Says::Voice(now.0, now.1)
                }
            }
            None => {
                self.misses += 1;
                self.last = None;
                if self.misses < PATIENCE && !matches!(self.said, Some(Says::Nothing(_))) {
                    // What was said a moment ago stands until it is clear that nobody answers any more.
                    return None;
                }
                Says::Nothing(Silent::NoAnswer)
            }
        };
        (self.said != Some(says)).then(|| {
            self.said = Some(says);
            says
        })
    }
    /// It did not answer the last time, but it may only be slow.
    pub fn waits(&self) -> bool {
        (1..PATIENCE).contains(&self.misses)
    }
    /// Milliseconds until the next look.
    pub fn pause(&self) -> u64 {
        match self.misses {
            0 => 350,
            1..PATIENCE => 150,
            _ => 1000,
        }
    }
}

/// Bring a switch where it was asked to be. `read` says where it is, `press` uses it once. It is never tried twice, for that
/// could turn it back, and never without knowing how it is.
pub fn set(mut read: impl FnMut() -> Option<Voice>, press: impl FnOnce() -> bool, s: Switch, on: bool) -> bool {
    match read() {
        None => false,
        Some(v) if v.on(s) == on => true,
        Some(_) => press() && (0..8).any(|_| read().is_some_and(|v| v.on(s) == on)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discord_is_known_among_the_programs() {
        assert!(is_discord("com.squirrel.Discord.Discord", "Discord") && is_discord("x", "Discord Canary") && is_discord(r"C:\D\app-1\Discord.exe", ""));
        assert!(!is_discord("com.squirrel.slack.slack", "Slack") && !is_discord("x", "Discord Rich Presence Maker"));
    }
    const OPEN: Voice = Voice { muted: false, deafened: false };
    const MUTED: Voice = Voice { muted: true, deafened: false };

    #[test]
    fn only_the_desktop_client_counts() {
        for exe in [r"C:\L\Discord\app-1.0.9275\Discord.exe", r"C:\L\DiscordPhoenix\app\Discord.exe", r"C:\L\DISCORDPTB.EXE", "DiscordCanary.exe"] {
            assert!(is_client(exe), "{exe}");
        }
        for exe in ["", "msedge.exe", "NotDiscord.exe", "DiscordSystemHelper.exe", r"C:\Discord.exe\Update.exe"] {
            assert!(!is_client(exe), "{exe}");
        }
    }

    #[test]
    fn they_are_known_by_id_whatever_is_around_them() {
        // As Discord 2 has them in a call: the camera and the stream are switches too.
        assert_eq!(by_id(&["rtc-camera", "rtc-stream", IDS[0], IDS[1]]), Some((2, 3)));
        // The order does not matter, the id does.
        assert_eq!(by_id(&[IDS[1], IDS[0]]), Some((1, 0)));
        for ids in [&["rtc-camera", "rtc-stream"][..], &[IDS[0]], &[IDS[0], IDS[0], IDS[1]], &["user-panel-mute-menu", IDS[1]], &[]] {
            assert_eq!(by_id(ids), None, "{ids:?}");
        }
    }

    #[test]
    fn the_older_client_has_classes_or_nothing_is_found() {
        const AUDIO: &str = "button_Y-8oZW audioButtonWithMenu_gKpIZP enabled_Y-8oZW";
        assert_eq!(by_class(&["button_9U6LUN buttonColor_9U6LUN", AUDIO, AUDIO]), Some((1, 2)));
        for all in [&[AUDIO][..], &[AUDIO, AUDIO, AUDIO], &["button_1", "button_1"], &["myaudioButton", AUDIO], &[]] {
            assert_eq!(by_class(all), None, "{all:?}");
        }
    }

    #[test]
    fn a_name_can_only_speak_against_it() {
        for (m, d) in [
            ("Mute", "Deafen"),
            ("Couper le micro", "Mettre en sourdine"),
            ("Stummschalten", "Ein- und Ausgabe deaktivieren"),
            ("Unmute", "Undeafen"),
            ("マイクミュート", "スピーカーミュート"),
            ("", ""),
        ] {
            assert!(!denied(m, d), "{m} {d}");
            assert_eq!(denied(d, m), named(m).is_some(), "{d} {m}");
        }
        assert!(denied("Mettre en sourdine", "???") && denied("???", " mute "));
    }

    #[test]
    fn only_news_are_told() {
        let mut w = Watch::default();
        assert_eq!(w.look(Some((1, OPEN)), false), Some(Says::Voice(1, OPEN)));
        assert_eq!(w.look(Some((1, OPEN)), false), None);
        assert_eq!(w.look(Some((1, MUTED)), false), Some(Says::Voice(1, MUTED)));
        assert!(w.pause() < 500, "a change in Discord shows within half a second");
    }

    #[test]
    fn a_late_answer_is_waited_for_and_silence_is_said_once() {
        let mut w = Watch::default();
        let mut waited = 0;
        for _ in 1..PATIENCE {
            assert_eq!(w.look(None, false), None);
            waited += w.pause();
        }
        assert!((1000..2500).contains(&waited), "{waited}");
        assert_eq!(w.look(None, false), Some(Says::Nothing(Silent::NoAnswer)));
        assert_eq!(w.look(None, false), None);
        // It is still asked, only less often, and comes back at once.
        assert_eq!(w.look(Some((1, OPEN)), false), Some(Says::Voice(1, OPEN)));
        // A single miss does not make it blink; a window that is gone does not keep its state for long.
        assert_eq!(w.look(None, false), None);
        assert_eq!((2..=PATIENCE).filter_map(|_| w.look(None, false)).collect::<Vec<_>>(), [Says::Nothing(Silent::NoAnswer)]);
    }

    #[test]
    fn minimised_it_is_only_believed_once_it_has_been_seen_to_change() {
        let mut w = Watch::default();
        assert_eq!(w.look(Some((1, OPEN)), true), Some(Says::Nothing(Silent::Minimised)));
        assert_eq!(w.look(Some((1, OPEN)), true), None);
        // Somebody used the shortcut of Discord, and it says so.
        assert_eq!(w.look(Some((1, MUTED)), true), Some(Says::Voice(1, MUTED)));
        assert_eq!(w.look(Some((1, OPEN)), true), Some(Says::Voice(1, OPEN)));
        // What changed right before it was minimised proves nothing.
        let mut w = Watch::default();
        w.look(Some((1, OPEN)), false);
        assert_eq!(w.look(Some((1, MUTED)), true), Some(Says::Nothing(Silent::Minimised)));
        // Another window is no change, and one that is open needs no proof.
        let mut w = Watch::default();
        w.look(Some((1, OPEN)), true);
        assert_eq!(w.look(Some((2, MUTED)), true), None);
        assert_eq!(w.look(Some((2, MUTED)), false), Some(Says::Voice(2, MUTED)));
    }

    #[test]
    fn a_switch_is_pressed_once_or_not_at_all() {
        use std::cell::Cell;
        let (state, presses) = (Cell::new(OPEN), Cell::new(0));
        let press = |stuck: bool| {
            let (state, presses) = (&state, &presses);
            move || {
                presses.set(presses.get() + 1);
                let v = state.get();
                state.set(Voice { muted: v.muted ^ !stuck, ..v });
                true
            }
        };
        let read = || Some(state.get());
        assert!(set(read, press(false), Switch::Mute, true));
        // A second click asks for the same again, and cannot open the microphone that was just muted.
        assert!(set(read, press(false), Switch::Mute, true));
        assert_eq!((state.get(), presses.get()), (MUTED, 1));
        // One that does not move is reported.
        assert!(!set(read, press(true), Switch::Mute, false));
        assert_eq!(presses.get(), 2);
        // Nothing is known, or it cannot be used.
        assert!(!set(|| None, press(false), Switch::Mute, true));
        assert_eq!(presses.get(), 2);
        assert!(!set(read, || false, Switch::Deafen, true));
        // It takes a moment to answer.
        let n = Cell::new(0);
        let slow = || {
            n.set(n.get() + 1);
            Some(if n.get() > 4 { MUTED } else { OPEN })
        };
        assert!(set(slow, || true, Switch::Mute, true));
    }
}
