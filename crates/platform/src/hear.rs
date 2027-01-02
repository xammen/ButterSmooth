// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How loud programs are, each by itself. Windows has a meter for every sound, but there are outputs where it shows how loud all are
//! together, so no meter is asked: the program itself is listened to (`tap.rs`), on whatever output it plays. If that cannot be had it
//! lies still, for no movement is better than a wrong one.
//!
//! As long as this is kept somebody looks. With it goes whatever listens.
use crate::audio::{enumerator, parents};
use crate::tap::Tap;
use crate::util::process_path;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::CLSCTX_ALL;

/// What of the sound system this needs. The tests bring their own.
pub(crate) trait Sounds {
    /// Another look begins.
    fn begin(&mut self) {}
    /// Is that sound open and running?
    fn runs(&self, sound: usize) -> bool;
    /// How loud it is set in the mixer of Windows, 0 to 1.
    fn volume(&self, sound: usize) -> f32;
    /// How loud a process is, with all it has started, since the look before. Nothing if Windows does not let us know.
    fn listen(&mut self, process: u32) -> Option<f32>;
}
/// A sound somebody has open.
#[derive(Clone, Debug, PartialEq)]
struct Sound {
    exe: String,
    process: u32,
    /// Somebody wants to know about it.
    wanted: bool,
    /// The sounds of other programs that this one has started.
    below: Vec<usize>,
}
pub(crate) struct Hear<S: Sounds> {
    s: S,
    all: Vec<Sound>,
}
impl<S: Sounds> Hear<S> {
    /// The programs somebody wants to know about and that have a sound running, and the peak of each, 0 to 1.
    pub fn look(&mut self) -> Vec<(String, f32)> {
        let mut out: Vec<(String, f32)> = vec![];
        self.s.begin();
        for (n, sound) in self.all.iter().enumerate().filter(|s| s.1.wanted) {
            if !self.s.runs(n) {
                continue;
            }
            // A browser that was opened by a link in Discord is heard with Discord. As long as it sounds nobody can tell what is whose.
            let mixed = sound.below.iter().any(|b| self.s.runs(*b) && self.s.listen(self.all[*b].process) != Some(0.0));
            let heard = if mixed { 0.0 } else { self.s.listen(sound.process).unwrap_or(0.0) };
            // It is heard after its volume, and the lines that show it take that into account themselves.
            let volume = self.s.volume(n);
            let v = if volume > 0.01 { (heard / volume).min(1.0) } else { 0.0 };
            match out.iter_mut().find(|o| o.0 == sound.exe) {
                Some(o) => o.1 = o.1.max(v),
                None => out.push((sound.exe.clone(), v)),
            }
        }
        out
    }
}

pub(crate) struct Real {
    all: Vec<(IAudioSessionControl2, ISimpleAudioVolume)>,
    /// Where a program is listened to. `None`: Windows would not let us.
    taps: HashMap<u32, Option<Tap>>,
    /// What they said in this look: they only tell what is new since they were asked last.
    said: HashMap<u32, Option<f32>>,
    /// Who started whom, when these sounds were found.
    above: HashMap<u32, u32>,
    /// Told of sounds that come.
    tell: Option<(IAudioSessionNotification, Vec<IAudioSessionManager2>)>,
}
impl Sounds for Real {
    fn begin(&mut self) {
        self.said.clear();
    }
    fn runs(&self, n: usize) -> bool {
        unsafe { self.all[n].0.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
    }
    fn volume(&self, n: usize) -> f32 {
        unsafe { self.all[n].1.GetMasterVolume() }.unwrap_or(1.0)
    }
    fn listen(&mut self, process: u32) -> Option<f32> {
        *self.said.entry(process).or_insert_with(|| {
            let tap = self.taps.entry(process).or_insert_with(|| Tap::on(process).ok());
            let v = tap.as_mut().and_then(|t| t.peak().ok());
            if v.is_none() {
                *tap = None;
            }
            v
        })
    }
}
impl Drop for Real {
    fn drop(&mut self) {
        if let Some((to, on)) = self.tell.take() {
            on.iter().for_each(|m| drop(unsafe { m.UnregisterSessionNotification(&to) }));
        }
    }
}
/// Was `process` started by `by`, or by something that was?
pub(crate) fn under(above: &HashMap<u32, u32>, mut process: u32, by: u32) -> bool {
    // Numbers are used again, so there may be a ring.
    for _ in 0..32 {
        match above.get(&process) {
            Some(up) if *up == by => return true,
            Some(up) if *up != 0 => process = *up,
            _ => return false,
        }
    }
    false
}
/// Find out for each sound which others are heard with it.
fn sort_out(all: &mut [Sound], above: &HashMap<u32, u32>) {
    let who: Vec<(u32, String)> = all.iter().map(|s| (s.process, s.exe.clone())).collect();
    for s in all.iter_mut().filter(|s| s.wanted) {
        let its = |w: &(u32, String)| !w.1.eq_ignore_ascii_case(&s.exe) && under(above, w.0, s.process);
        s.below = who.iter().enumerate().filter(|w| its(w.1)).map(|w| w.0).collect();
    }
}

impl Hear<Real> {
    /// All sounds as they are now. `old` is what there was before, so that what listens already can go on. `tell` is called when a
    /// sound comes: with it, this has to be opened again.
    pub fn open(wanted: impl Fn(&str) -> bool, tell: Option<IAudioSessionNotification>, old: Option<Self>) -> Result<Self> {
        let (mut all, mut list, mut on) = (vec![], vec![], vec![]);
        unsafe {
            let ends = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for d in (0..ends.GetCount()?).filter_map(|i| ends.Item(i).ok()) {
                let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                if let Some(t) = &tell {
                    let _ = m.RegisterSessionNotification(t);
                }
                // Whoever wants to be told of new ones has to have counted the old ones.
                let Ok(l) = m.GetSessionEnumerator() else { continue };
                for c in (0..l.GetCount().unwrap_or(0)).filter_map(|i| l.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()).ok()) {
                    let process = c.GetProcessId().unwrap_or(0);
                    // What we have open only listens. The bells of Windows belong to nobody.
                    if process == std::process::id() || c.IsSystemSoundsSession().0 == 0 || c.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(volume) = c.cast() else { continue };
                    let exe = process_path(process).unwrap_or_default();
                    list.push(Sound { wanted: !exe.is_empty() && wanted(&exe), exe, process, below: vec![] });
                    all.push((c, volume));
                }
                on.push(m);
            }
        }
        // Those that were needed until now go on, if they work and are still wanted.
        let (mut taps, mut above) = (HashMap::new(), None);
        if let Some(mut o) = old {
            let same = o.all.iter().map(|s| s.process).eq(list.iter().map(|s| s.process));
            above = same.then(|| std::mem::take(&mut o.s.above));
            taps = std::mem::take(&mut o.s.taps);
            taps.retain(|p, t| t.is_some() && o.s.said.contains_key(p) && list.iter().any(|s| s.process == *p));
        }
        // It takes some milliseconds to ask, and only another sound can change the answer.
        let above = above.unwrap_or_else(parents);
        sort_out(&mut list, &above);
        Ok(Hear { s: Real { all, taps, said: HashMap::new(), above, tell: tell.map(|t| (t, on)) }, all: list })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound system of our own: what each program really plays. Its meters, if anybody asked them, would show the whole.
    #[derive(Default)]
    struct Made {
        plays: Vec<Option<f32>>,
        volume: f32,
        above: HashMap<u32, u32>,
        /// Windows lets nobody listen to these.
        deaf: Vec<u32>,
        listened: Vec<u32>,
    }
    impl Sounds for Made {
        fn begin(&mut self) {
            self.listened.clear();
        }
        fn runs(&self, n: usize) -> bool {
            self.plays[n].is_some()
        }
        fn volume(&self, _: usize) -> f32 {
            self.volume
        }
        /// Process and place are the same number here, plus ten.
        fn listen(&mut self, process: u32) -> Option<f32> {
            self.listened.push(process);
            let its = (0..self.plays.len()).filter(|n| *n as u32 + 10 == process || under(&self.above, *n as u32 + 10, process));
            (!self.deaf.contains(&process)).then(|| its.filter_map(|n| self.plays[n]).sum::<f32>().min(1.0))
        }
    }
    const DISCORD: u32 = 10;
    const BROWSER: u32 = 11;
    /// Only Discord and the browser are looked at.
    fn made(above: &[(u32, u32)]) -> Hear<Made> {
        let above: HashMap<u32, u32> = above.iter().copied().collect();
        let mut all: Vec<Sound> =
            ["discord", "browser", "player"].iter().zip(DISCORD..).map(|(exe, process)| Sound { exe: exe.to_string(), process, wanted: *exe != "player", below: vec![] }).collect();
        sort_out(&mut all, &above);
        Hear { s: Made { plays: vec![None; 3], volume: 1.0, above, ..Default::default() }, all }
    }
    fn shown(h: &mut Hear<Made>, plays: [Option<f32>; 3]) -> [Option<f32>; 2] {
        h.s.plays = plays.to_vec();
        let got = h.look();
        ["discord", "browser"].map(|e| got.iter().find(|g| g.0 == e).map(|g| g.1))
    }

    #[test]
    fn everybody_is_shown_by_themselves() {
        let mut h = made(&[]);
        assert_eq!(shown(&mut h, [Some(0.0), Some(0.4), Some(0.3)]), [Some(0.0), Some(0.4)]);
        assert_eq!(shown(&mut h, [Some(0.2), Some(0.4), None]), [Some(0.2), Some(0.4)]);
        assert_eq!(shown(&mut h, [Some(0.2), None, None]), [Some(0.2), None]);
        // Who is not wanted, or has nothing running, is not listened to.
        assert_eq!(h.s.listened, [DISCORD]);
        shown(&mut h, [None, None, Some(0.5)]);
        assert!(h.s.listened.is_empty());
    }
    #[test]
    fn who_cannot_be_heard_lies_still() {
        let mut h = made(&[]);
        h.s.deaf = vec![DISCORD];
        assert_eq!(shown(&mut h, [Some(0.3), Some(0.4), None]), [Some(0.0), Some(0.4)]);
    }
    #[test]
    fn a_browser_that_discord_has_started_does_not_move_its_line() {
        // By way of the browser's own first process, which has no sound.
        let mut h = made(&[(BROWSER, 50), (50, DISCORD), (DISCORD, 4)]);
        assert_eq!(shown(&mut h, [Some(0.0), Some(0.4), None]), [Some(0.0), Some(0.4)]);
        assert_eq!(shown(&mut h, [Some(0.2), Some(0.4), None]), [Some(0.0), Some(0.4)], "nobody can tell them apart");
        // Paused, or gone.
        assert_eq!(shown(&mut h, [Some(0.2), Some(0.0), None]), [Some(0.2), Some(0.0)]);
        assert_eq!(shown(&mut h, [Some(0.2), None, None]), [Some(0.2), None]);
        // If the browser cannot be heard by itself, nobody knows whether it plays.
        h.s.deaf = vec![BROWSER];
        assert_eq!(shown(&mut h, [Some(0.2), Some(0.0), None]), [Some(0.0), Some(0.0)]);
    }
    #[test]
    fn the_volume_in_the_mixer_is_taken_out() {
        let mut h = made(&[]);
        h.s.volume = 0.5;
        assert_eq!(shown(&mut h, [Some(0.2), None, None]), [Some(0.4), None]);
        h.s.volume = 0.0;
        assert_eq!(shown(&mut h, [Some(0.0), None, None]), [Some(0.0), None]);
    }
    #[test]
    fn who_was_started_by_whom() {
        let above = HashMap::from([(10, 4), (11, 10), (12, 11), (20, 4), (30, 31), (31, 30)]);
        assert!(under(&above, 12, 10) && under(&above, 11, 10));
        assert!(!under(&above, 20, 10) && !under(&above, 10, 10) && !under(&above, 30, 10) && !under(&above, 99, 10));
    }
}
