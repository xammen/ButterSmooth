// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the panel of a call says about its sound: how loud both ends are, and which devices it goes through. Whoever reads the
//! devices is in `platform/line.rs`; here is what may be said of what was read.
//!
//! Times are milliseconds of any clock that only goes forward.

/// The loudest a level can be. It is a whole number, so that the same again is no news.
pub const LOUD: u8 = 30;
/// Below this nothing is shown: a quiet room is not a voice. In decibels, like all that follows.
const FLOOR: f32 = -52.0;
/// So loud is a voice close to the microphone.
const FULL: f32 = -6.0;
/// What never stops is no voice either, but a fan or the street, as long as it is not louder than this.
const HUM: f32 = -38.0;
/// A voice stands out from that by as much.
const OVER: f32 = 7.0;
/// A hum is found out by and by, so much of it a second. A pause between two words says at once how quiet it really is.
const RISE: f32 = 2.0;
/// In this time a level sinks to a third, the quieter the slower: so the gap between two syllables is hardly seen, in a whisper either.
const FALL: f32 = 400.0;
/// It is another level only if somebody could see that. Between two of them the line goes on by itself, so with fewer of them it
/// is calmer, and costs less.
const STEP: f32 = 3.0;

/// The level of one end, out of the peaks that are read there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needle {
    /// The last peak.
    last: Option<f32>,
    /// How loud it is while nobody speaks.
    quiet: f32,
    level: f32,
    said: u8,
}
impl Needle {
    /// The peak that was read, `ms` after the one before.
    pub fn look(&mut self, peak: f32, ms: f32) -> u8 {
        let peak = if peak > 0.0 { 20.0 * peak.log10() } else { f32::NEG_INFINITY }.clamp(-90.0, 0.0);
        // A key that is hit is over before the next look, and a voice is not.
        let loud = peak.min(self.last.unwrap_or(-90.0));
        self.quiet = match self.last {
            None => peak,
            Some(_) if loud < self.quiet => self.quiet + (loud - self.quiet) * (ms / 200.0).min(1.0),
            Some(_) => self.quiet + RISE * ms / 1000.0,
        }
        .min(HUM);
        self.last = Some(peak);
        let from = FLOOR.max(self.quiet + OVER);
        // Those who whisper are seen, and those who talk leave some room for a laugh.
        let reach = ((loud - from) / (FULL - from)).clamp(0.0, 1.0).powf(1.25) * LOUD as f32;
        self.level = reach.max(self.level * (-ms / FALL).exp());
        // So little is a line that trembles, not one that swings.
        if self.level < STEP / 2.0 {
            self.level = 0.0;
            self.said = 0;
        } else if (self.level - self.said as f32).abs() >= STEP || self.said == 0 {
            self.said = self.level.round() as u8;
        }
        self.said
    }
    /// Nobody is heard, and nothing was a moment ago.
    pub fn rests(&self) -> bool {
        self.said == 0 && self.last.is_none_or(|l| l < FLOOR.max(self.quiet + OVER))
    }
}

/// One end of a call: into which of the microphones, or on which of the outputs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct End {
    /// What Windows has for calls.
    usual: String,
    /// Where the program really has its sound open.
    uses: Vec<String>,
    asked: Option<(String, u64)>,
}
/// A program takes a moment to go to another device.
pub const MOVES: u64 = 3000;

impl End {
    pub fn see(&mut self, usual: String, mut uses: Vec<String>, now: u64) {
        uses.sort();
        uses.dedup();
        (self.usual, self.uses) = (usual, uses);
        // It is there, or it will not go.
        if self.asked.as_ref().is_some_and(|(id, at)| now >= at + MOVES || self.uses.contains(id)) {
            self.asked = None;
        }
    }
    pub fn ask(&mut self, id: String, now: u64) {
        self.asked = Some((id, now));
    }
    /// It may still move.
    pub fn waits(&self) -> bool {
        self.asked.is_some()
    }
    /// It still has its sound open somewhere else than was asked for. Without any there is nothing to wait for.
    pub fn lags(&self) -> bool {
        self.asked.is_some() && !self.uses.is_empty()
    }
    /// The one with the tick: what was just asked for, then what is really used, then what Windows has for calls.
    pub fn chosen(&self) -> &str {
        match &self.asked {
            Some((id, _)) => id,
            None if self.uses.is_empty() || self.uses.contains(&self.usual) => &self.usual,
            None => &self.uses[0],
        }
    }
    /// The program has a device of its own and does not follow Windows.
    pub fn stays(&self) -> bool {
        self.asked.is_none() && !self.uses.is_empty() && !self.uses.contains(&self.usual)
    }
}

/// A device was chosen, and its list is still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Wait,
    /// It is in use, and that was seen.
    Fold,
    /// The program has not followed. The list stays and says so.
    Explain,
}
/// So long the tick is seen in its new place, in milliseconds.
pub const SEEN: u64 = 650;
/// What the list does `ms` after somebody has chosen in it. `lags`, `stays`: see `End`.
pub fn then(ms: u64, lags: bool, stays: bool) -> Then {
    match () {
        _ if stays => Then::Explain,
        _ if lags || ms < SEEN => Then::Wait,
        _ => Then::Fold,
    }
}

/// What Windows calls a device that has no name of its own, in the languages this is likely to meet. Never a part of a
/// name: somebody may have called theirs “Micro du salon”.
const PLAIN: [&str; 43] = [
    "microphone",
    "microphone array",
    "headphones",
    "headphone",
    "headset",
    "headset microphone",
    "headset earphone",
    "speakers",
    "speaker",
    "line",
    "line in",
    "hdmi",
    "digital audio interface",
    "micro",
    "réseau de microphones",
    "casque",
    "casque-micro",
    "écouteurs",
    "écouteur",
    "oreillette",
    "oreillette de casque",
    "microphone de casque",
    "haut-parleurs",
    "haut-parleur",
    "ligne",
    "entrée ligne",
    "mikrofon",
    "mikrofonarray",
    "kopfhörer",
    "lautsprecher",
    "headset-mikrofon",
    "słuchawki",
    "głośniki",
    "zestaw słuchawkowy",
    "mikrofon zestawu słuchawkowego",
    "micrófono",
    "auriculares",
    "altavoces",
    "microfono",
    "cuffie",
    "altoparlanti",
    "microfone",
    "alto-falantes",
];
/// What is built into so many computers that its name says no more than that.
const BUILT_IN: [&str; 6] = ["high definition audio", "realtek", "usb audio device", "audio usb", "display audio", "smart sound"];

/// Windows says “Speakers (Realtek Audio)”: what it is, and which one. What tells it from the others comes first.
pub fn named(name: &str) -> (&str, &str) {
    let (what, model) = match name.split_once(" (") {
        Some((what, model)) if model.ends_with(')') && !what.trim().is_empty() => (what, &model[..model.len() - 1]),
        _ => return (name, ""),
    };
    let (plain, own) = (what.trim().to_lowercase(), model.to_lowercase());
    if PLAIN.contains(&plain.as_str()) && !own.trim().is_empty() && !BUILT_IN.iter().any(|b| own.contains(b)) {
        (model, what)
    } else {
        (what, model)
    }
}
/// All of these by what tells them apart. The second is empty, unless two would look the same without it.
pub fn apart(names: &[&str]) -> Vec<(String, String)> {
    let all: Vec<_> = names.iter().map(|n| named(n)).collect();
    all.iter().map(|(a, b)| (a.to_string(), if all.iter().filter(|x| x.0.eq_ignore_ascii_case(a)).count() > 1 { b.to_string() } else { String::new() })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_rises_at_once_and_falls_slowly() {
        let mut n = Needle::default();
        assert_eq!([0.0, -1.0, f32::NAN, 0.001].map(|p| n.look(p, 50.0)), [0; 4]);
        assert!(n.rests());
        assert_eq!([1.0, 1.0].map(|p| n.look(p, 50.0)), [0, LOUD], "whatever lasts is seen with the second look");
        let fall: Vec<u8> = (0..30).map(|_| n.look(0.0, 50.0)).collect();
        assert!(fall.is_sorted_by(|a, b| a >= b) && fall[1] > 20 && fall[12] > 0, "{fall:?}");
        assert_eq!(fall[24..], [0; 6], "and it comes to rest: {fall:?}");
        assert!(n.rests());
        // Louder is never less.
        let of = |p: f32| {
            [0.0, p, p].map(|p| n.clone().look(p, 50.0))[0].max({
                let mut n = Needle::default();
                [0.0, p, p].map(|p| n.look(p, 50.0))[2]
            })
        };
        let all: Vec<u8> = (0..=100).map(|p| of(p as f32 / 100.0)).collect();
        assert!(all.is_sorted() && (12..24).contains(&all[8]) && all[60] == LOUD, "{all:?}");
    }

    /// Peaks as they come out of a stream: `at` says how loud it is at a time in seconds, in decibels. How many times another level
    /// was told, and all of them from `from` on.
    fn heard(secs: f32, from: f32, at: impl Fn(f32) -> f32) -> (usize, Vec<u8>) {
        let (mut n, mut seed) = (Needle::default(), 7u32);
        let all: Vec<u8> = (0..(secs * 20.0) as usize)
            .map(|i| {
                // No two peaks are the same.
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let rough = (seed >> 16) as f32 / 65536.0 * 5.0 - 2.5;
                n.look(10f32.powf((at(i as f32 * 0.05) + rough) / 20.0), 50.0)
            })
            .collect();
        (all.windows(2).filter(|w| w[0] != w[1]).count(), all[(from * 20.0) as usize..].to_vec())
    }
    /// Four syllables and a half a second, almost three seconds long, and a breath.
    fn speech(t: f32, loud: f32, room: f32) -> f32 {
        let voiced = t % 4.0 < 2.8 && (t * 4.5).fract() < 0.7;
        if voiced {
            loud + 4.0 * (t * 2.3).sin()
        } else {
            room
        }
    }
    #[test]
    fn a_voice_is_seen_and_noise_is_not() {
        let mean = |v: &[u8]| v.iter().map(|l| *l as f32).sum::<f32>() / v.len() as f32;
        let talk = |v: &[u8]| v.iter().enumerate().filter(|(i, _)| (6..54).contains(&(i % 80))).map(|v| *v.1).collect::<Vec<_>>();
        // A conversation: it does not fall between two syllables, and lies still in every breath.
        let (told, v) = heard(20.0, 0.0, |t| speech(t, -16.0, -62.0));
        let said = talk(&v);
        assert!(said.iter().all(|l| *l > 8) && (14.0..25.0).contains(&mean(&said)), "{v:?}");
        assert!(v.iter().skip(68).step_by(80).all(|l| *l < 12) && v.iter().skip(78).step_by(80).all(|l| *l == 0), "{v:?}");
        assert!(told < 20 * 8, "{told} times in 20 s");
        // Whispering is less, and there all the same.
        let (_, v) = heard(20.0, 0.0, |t| speech(t, -36.0, -64.0));
        assert!(talk(&v).iter().all(|l| *l > 0) && (4.0..14.0).contains(&mean(&talk(&v))), "{v:?}");
        // A laugh is more, and still no more than all.
        let (_, v) = heard(4.0, 0.3, |t| if (t * 6.0).fract() < 0.6 { -5.0 } else { -30.0 });
        assert!(mean(&v) > 24.0, "{v:?}");
        // Keys: loud, and as short as one look.
        let (told, _) = heard(20.0, 0.0, |t| if ((t * 20.0).round() as u32).is_multiple_of(4) { -18.0 } else { -60.0 });
        assert_eq!(told, 0);
        // A fan, from the first look on, or switched on later. Whoever speaks beside it is seen.
        assert_eq!(heard(20.0, 0.0, |_| -45.0).0, 0);
        let (_, v) = heard(40.0, 14.0, |t| if t < 2.0 { -70.0 } else { -44.0 });
        assert!(v.iter().all(|l| *l == 0), "{v:?}");
        let (_, v) = heard(40.0, 12.0, |t| speech(t, -18.0, -44.0));
        assert!(mean(&talk(&v)) > 8.0 && v.contains(&0), "{v:?}");
        // Music never stops, and is no hum.
        let (told, v) = heard(40.0, 1.0, |t| -14.0 + 5.0 * (t * 12.0).sin());
        assert!(v.iter().all(|l| *l > 6) && told < 40 * 10, "{told} {v:?}");
    }
    #[test]
    fn the_tick_is_where_the_sound_is() {
        let s = |s: &str| s.to_string();
        let mut e = End::default();
        // No call has anything open yet: what Windows has for calls.
        e.see(s("a"), vec![], 0);
        assert_eq!((e.chosen(), e.stays()), ("a", false));
        // Asked for another one, and it goes there.
        e.ask(s("b"), 1000);
        assert_eq!((e.chosen(), e.waits()), ("b", true));
        e.see(s("b"), vec![s("a")], 1200);
        assert_eq!((e.chosen(), e.stays()), ("b", false), "it takes a moment");
        e.see(s("b"), vec![s("b")], 1600);
        assert_eq!((e.chosen(), e.waits(), e.stays()), ("b", false, false));
        assert!(!e.lags());
        // It has one of its own and stays there.
        e.see(s("b"), vec![s("c")], 5000);
        assert_eq!((e.chosen(), e.stays()), ("c", true));
        e.ask(s("a"), 6000);
        e.see(s("a"), vec![s("c")], 6000 + MOVES - 1);
        assert_eq!((e.chosen(), e.stays(), e.lags()), ("a", false, true));
        e.see(s("a"), vec![s("c")], 6000 + MOVES);
        assert_eq!((e.chosen(), e.stays(), e.lags()), ("c", true, false));
        // Muted, it may let go of the microphone. Then nothing speaks against Windows.
        e.see(s("a"), vec![], 20_000);
        assert_eq!((e.chosen(), e.stays()), ("a", false));
        // Then nothing can lag behind either.
        e.ask(s("b"), 21_000);
        e.see(s("b"), vec![], 21_010);
        assert_eq!((e.chosen(), e.waits(), e.lags()), ("b", true, false));
    }
    #[test]
    fn a_list_folds_when_the_choice_was_seen_and_has_worked() {
        assert_eq!([0, SEEN - 1, SEEN, 9000].map(|ms| then(ms, false, false)), [Then::Wait, Then::Wait, Then::Fold, Then::Fold]);
        // As long as nobody knows, it stays open.
        assert_eq!([0, SEEN, 2900].map(|ms| then(ms, true, false)), [Then::Wait; 3]);
        assert_eq!([0, SEEN, MOVES].map(|ms| then(ms, false, true)), [Then::Explain; 3]);
    }
    #[test]
    fn a_device_goes_by_what_tells_it_from_the_others() {
        for (name, first, second) in [
            ("Microphone (Studio Mic)", "Studio Mic", "Microphone"),
            ("Microphone (Full HD Webcam)", "Full HD Webcam", "Microphone"),
            ("HDMI (Capture 4K)", "Capture 4K", "HDMI"),
            ("Casque-micro (Arctis Dongle)", "Arctis Dongle", "Casque-micro"),
            ("Oreillette de casque (Arctis Dongle)", "Arctis Dongle", "Oreillette de casque"),
            ("Écouteurs (2- Arctis Nova)", "2- Arctis Nova", "Écouteurs"),
            ("Haut-parleurs (Focusrite USB Audio)", "Focusrite USB Audio", "Haut-parleurs"),
            // The name of a screen says more than that of the graphics card.
            ("VISTA 27Q E2 (NVIDIA High Definition Audio)", "VISTA 27Q E2", "NVIDIA High Definition Audio"),
            ("Haut-parleurs (Realtek(R) Audio)", "Haut-parleurs", "Realtek(R) Audio"),
            ("Headphones (USB Audio Device)", "Headphones", "USB Audio Device"),
            // Somebody has given it a name.
            ("Micro du salon (Studio Mic)", "Micro du salon", "Studio Mic"),
        ] {
            assert_eq!(named(name), (first, second));
        }
        for s in ["Yeti", "Yeti (", "(Yeti)", "", " (x)", "Microphone ()x"] {
            assert_eq!(named(s), (s, ""));
        }
        assert_eq!(named("Microphone ()"), ("Microphone", ""));
        let two = ["Haut-parleurs (Realtek(R) Audio)", "PV27QHD (NVIDIA High Definition Audio)", "Haut-parleurs (USB Audio Device)"];
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(apart(&two), [s("Haut-parleurs", "Realtek(R) Audio"), s("PV27QHD", ""), s("Haut-parleurs", "USB Audio Device")]);
    }
}
