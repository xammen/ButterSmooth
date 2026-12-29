// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The calls of Discord, for as long as its widget is in the bar. Whether there may be one is told by the sound system of
//! Windows, which wakes us up when a client takes the microphone or begins to play something. Only then is its window asked,
//! as in `discord`, and from then on the window reports every change of the two switches by itself.
use crate::audio::Ears;
use crate::discord::{automation, find, own, Set, Switches, LIVELY, WANTED};
use crate::{privacy, util, wins, Post};
use smooth_core::call::{Calls, Client, Talk, Told};
use smooth_core::voice::{self, Says, Silent, Watch};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// A window of a client.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub hwnd: isize,
    pub exe: String,
    pub minimized: bool,
}
#[derive(Clone, Debug)]
pub enum Cmd {
    /// All windows of all clients.
    Windows(Vec<Window>),
    /// Nobody can see the bar. The sound is still followed, but no window is asked.
    Rest(bool),
    Set(Set),
    /// Leave the call in this window, as asked at that moment.
    Leave(isize, Instant),
    /// Something in the sound has changed.
    Heard,
    /// A switch has changed.
    Turned,
    End,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Tell {
    Call(Option<Talk>),
    /// What was asked for did not happen.
    Failed,
}

/// The switches report by themselves. This is for what gets lost.
const NET: u64 = 10_000;
/// The older client reports nothing while it is covered, so it is asked.
const COVERED: u64 = 2000;
/// After any news it is looked at again so soon, then after twice as long, up to `NET`: a call takes a moment to begin and to end.
const SOON: u64 = 500;

#[implement(IUIAutomationPropertyChangedEventHandler)]
struct Turned(Sender<Cmd>);
impl IUIAutomationPropertyChangedEventHandler_Impl for Turned_Impl {
    fn HandlePropertyChangedEvent(&self, _: Ref<IUIAutomationElement>, _: UIA_PROPERTY_ID, _: &VARIANT) -> Result<()> {
        let _ = self.0.send(Cmd::Turned);
        Ok(())
    }
}

/// The switches of a window, which say when they change.
struct Kept {
    of: Switches,
    u: IUIAutomation2,
    handler: IUIAutomationPropertyChangedEventHandler,
}
impl Kept {
    fn new(u: &IUIAutomation2, of: Switches, to: &Sender<Cmd>) -> Kept {
        let handler = Turned(to.clone()).into();
        for e in &of.both {
            let _ = unsafe { u.AddPropertyChangedEventHandlerNativeArray(e, TreeScope_Element, None, &handler, &[UIA_ToggleToggleStatePropertyId]) };
        }
        Kept { of, u: u.clone(), handler }
    }
}
impl Drop for Kept {
    fn drop(&mut self) {
        for e in &self.of.both {
            let _ = unsafe { self.u.RemovePropertyChangedEventHandler(e, &self.handler) };
        }
    }
}

/// What is known from the window of one client.
struct Line {
    exe: String,
    kept: Option<Kept>,
    told: Told,
    watch: Watch,
    says: Option<Says>,
    /// When to look again, and how long to wait after that.
    next: u64,
    pause: u64,
}
impl Line {
    fn new(exe: &str) -> Line {
        Line { exe: exe.into(), kept: None, told: Told::Unknown, watch: Watch::new(LIVELY.load(Ordering::Relaxed)), says: None, next: 0, pause: SOON }
    }
    /// What it says may be old.
    fn stale(&self) -> bool {
        !self.watch.lively && self.kept.as_ref().is_some_and(|k| k.of.stale())
    }
    fn look(&mut self, u: Option<&IUIAutomation2>, windows: &[Window], own: &dyn Fn(isize) -> bool, to: &Sender<Cmd>, now: u64) {
        let mut mine = windows.iter().filter(|w| w.exe == self.exe && own(w.hwnd)).peekable();
        if mine.peek().is_none() {
            // Closed to the tray. A window that opens is reported.
            *self = Line { says: Some(Says::Nothing(Silent::Minimised)), next: u64::MAX, ..Line::new(&self.exe) };
            return;
        }
        // Whether there is a call can only be seen again from the start, once there was none.
        let same = |k: &Kept| own(k.of.window) && (!k.of.named || k.of.leave.as_ref().is_some_and(|l| l.there()));
        let mut read = self.kept.as_ref().filter(|k| same(k)).and_then(|k| k.of.read());
        if read.is_none() {
            self.kept = None;
            self.kept = u.and_then(|u| mine.find_map(|w| find(u, w.hwnd).ok().flatten()).map(|s| Kept::new(u, s, to)));
            read = self.kept.as_ref().and_then(|k| k.of.read());
        }
        let stale = self.kept.as_ref().is_some_and(|k| k.of.stale());
        if let Some(s) = self.watch.look(self.kept.as_ref().zip(read).map(|(k, v)| (k.of.window, v)), stale) {
            self.says = Some(s);
        }
        LIVELY.fetch_or(self.watch.lively, Ordering::Relaxed);
        self.told = match &self.kept {
            Some(k) if !k.of.named || self.stale() => Told::Unknown,
            Some(k) if k.of.leave.is_some() => Told::Yes,
            Some(_) => Told::No,
            // Its settings are open, where a microphone is tested. No call begins there.
            None if self.told == Told::No => Told::No,
            None => Told::Unknown,
        };
        self.next = now
            + match &self.kept {
                _ if self.watch.waits() => self.watch.pause(),
                Some(k) if k.of.stir.is_some() && wins::foreground() != k.of.window => self.pause.min(COVERED),
                _ => self.pause,
            };
        self.pause = (self.pause * 2).min(NET);
    }
    fn soon(&mut self) {
        (self.next, self.pause) = (0, SOON);
    }
}

/// As long as this is kept, the calls are followed.
pub struct Attending(Sender<Cmd>);
impl Attending {
    pub fn send(&self, c: Cmd) {
        let _ = self.0.send(c);
    }
}
impl Drop for Attending {
    fn drop(&mut self) {
        self.send(Cmd::End);
    }
}

pub fn attend(post: Post<Tell>) -> Attending {
    let (tx, rx) = channel();
    let to = tx.clone();
    util::thread("calls", move || {
        let heard = to.clone();
        let mut ears = Ears::new(voice::is_client, move || drop(heard.send(Cmd::Heard))).ok();
        run(&mut || ears.as_mut()?.talking(), &own, &post, &to, &rx);
    });
    Attending(tx)
}

/// `sounds`: the clients that have to do with the sound, whether they have a microphone, and whether they play something. `None` if
/// nothing has happened to the sound of any of them.
fn run(sounds: &mut dyn FnMut() -> Option<Vec<(String, bool, bool)>>, own: &dyn Fn(isize) -> bool, post: &Post<Tell>, to: &Sender<Cmd>, rx: &Receiver<Cmd>) {
    // Far enough from nought for what was there before us.
    const START: u64 = 1 << 40;
    let begun = Instant::now();
    let clock = || START + begun.elapsed().as_millis() as u64;
    let time = |t: u64| if t < START { begun.checked_sub(Duration::from_millis(START - t)) } else { Some(begun + Duration::from_millis(t - START)) };
    let mut client = None;
    let (mut calls, mut lines, mut windows, mut rest) = (Calls::default(), Vec::<Line>::new(), Vec::<Window>::new(), false);
    let mut heard = sounds().unwrap_or_default();
    let held: Vec<_> = heard.iter().filter(|h| h.1).filter_map(|h| Some((h.0.clone(), START.saturating_sub(privacy::held(&h.0)?.as_millis() as u64)))).collect();
    let mut said = None;
    loop {
        let look = |calls: &mut Calls, lines: &[Line]| {
            let mut all: Vec<Client> = heard.iter().map(|h| Client { exe: h.0.clone(), mic: h.1, out: h.2, ..Default::default() }).collect();
            for w in &windows {
                if !all.iter().any(|c| c.exe == w.exe) {
                    all.push(Client { exe: w.exe.clone(), ..Default::default() });
                }
            }
            for c in &mut all {
                c.told = lines.iter().find(|l| l.exe == c.exe).map_or(Told::Unknown, |l| l.told);
                c.held = held.iter().find(|h| h.0 == c.exe).map(|h| h.1);
            }
            calls.look(clock(), &all);
            all
        };
        // Whom to ask follows from the sound, and whether it is a call from what they say.
        let all = look(&mut calls, &lines);
        lines.retain(|l| !rest && calls.curious(&l.exe, clock()) && all.iter().any(|c| c.exe == l.exe));
        for c in all.iter().filter(|c| !rest && calls.curious(&c.exe, clock())) {
            if !lines.iter().any(|l| l.exe == c.exe) {
                lines.push(Line::new(&c.exe));
            }
        }
        if !lines.is_empty() && client.is_none() {
            client = automation();
        }
        for l in lines.iter_mut().filter(|l| l.next <= clock()) {
            l.look(client.as_ref(), &windows, own, to, clock());
        }
        look(&mut calls, &lines);
        let now = calls.call().map(|c| {
            let line = lines.iter().find(|l| l.exe == c.exe);
            Talk {
                exe: c.exe.clone(),
                since: c.since.and_then(time),
                says: line.and_then(|l| l.says),
                leave: line.filter(|l| l.told == Told::Yes && matches!(l.says, Some(Says::Voice(..)))).and_then(|l| Some(l.kept.as_ref()?.of.window)),
            }
        });
        if said.as_ref() != Some(&now) {
            said = Some(now.clone());
            post(Tell::Call(now));
        }
        let next = lines.iter().map(|l| l.next).chain(calls.next(clock())).min().unwrap_or(u64::MAX);
        let first = if next == u64::MAX { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(Duration::from_millis(next.saturating_sub(clock()))) };
        let (mut changed, mut turned) = (false, false);
        for c in match first {
            Ok(c) => [c].into_iter().chain(rx.try_iter().collect::<Vec<_>>()),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        } {
            match c {
                Cmd::End => return,
                Cmd::Heard => changed = true,
                Cmd::Turned => turned = true,
                Cmd::Rest(r) => rest = r,
                Cmd::Windows(w) => {
                    windows = w;
                    lines.iter_mut().for_each(Line::soon);
                }
                Cmd::Set(s) => {
                    let line = lines.iter_mut().find(|l| s.at.elapsed() < WANTED && !l.stale() && l.kept.as_ref().is_some_and(|k| k.of.window == s.window && own(s.window)));
                    let done = line.is_some_and(|l| {
                        l.next = 0;
                        l.kept.as_ref().is_some_and(|k| voice::set(|| k.of.read(), || k.of.press(s.switch), s.switch, s.on))
                    });
                    if !done {
                        post(Tell::Failed);
                    }
                }
                Cmd::Leave(window, at) => {
                    let line = lines.iter_mut().find(|l| at.elapsed() < WANTED && !l.stale() && l.kept.as_ref().is_some_and(|k| k.of.window == window && own(window)));
                    let done = line.is_some_and(|l| {
                        l.next = 0;
                        // Pressed once, and it has to vanish.
                        let left = l.kept.as_ref().and_then(|k| k.of.leave.as_ref()).is_some_and(|b| {
                            b.there()
                                && b.press()
                                && (0..20).any(|_| {
                                    std::thread::sleep(Duration::from_millis(80));
                                    !b.there()
                                })
                        });
                        if left {
                            l.told = Told::No;
                        }
                        left
                    });
                    if done {
                        calls.over();
                    } else {
                        post(Tell::Failed);
                    }
                }
            }
        }
        // Any program that opens a sound is heard of. Discord is only asked again if it was its own.
        if let Some(new) = changed.then(&mut *sounds).flatten() {
            heard = new;
            lines.iter_mut().for_each(Line::soon);
        }
        if turned {
            lines.iter_mut().for_each(|l| l.next = 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord::tests::{cost, go_to, on_replicas, title, truth};
    use smooth_core::voice::Switch;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE};

    type Sounds = Arc<Mutex<Vec<(String, bool, bool)>>>;
    type Told = Arc<Mutex<Vec<Tell>>>;
    /// Everything but the real sound: what is heard is what the test says.
    fn stand_in(desk: Option<isize>) -> (Attending, Sounds, Told) {
        let (tx, rx) = channel();
        let (sounds, told) = (Sounds::default(), Told::default());
        let (from, news, to) = (sounds.clone(), told.clone(), tx.clone());
        std::thread::spawn(move || unsafe {
            if let Some(d) = desk {
                go_to(d);
            }
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            run(&mut || Some(from.lock().unwrap().clone()), &|_| true, &(Arc::new(move |n| news.lock().unwrap().push(n)) as Post<Tell>), &to, &rx);
        });
        (Attending(tx), sounds, told)
    }
    fn until(what: &str, most: u64, ok: impl Fn() -> bool) -> u128 {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_millis(most), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
        t.elapsed().as_millis()
    }
    fn last(told: &Told) -> Option<Talk> {
        told.lock().unwrap().iter().rev().find_map(|t| if let Tell::Call(c) = t { Some(c.clone()) } else { None }).flatten()
    }
    /// Processor time of this program, in ms.
    fn own_cost() -> u64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) }.unwrap();
        [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000).sum()
    }

    #[test]
    fn a_client_in_the_tray_has_a_call_without_switches() {
        let (to, sounds, told) = stand_in(None);
        until("nothing yet", 1000, || !told.lock().unwrap().is_empty());
        *sounds.lock().unwrap() = vec![("a".into(), true, true)];
        to.send(Cmd::Heard);
        until("it begins", 6000, || last(&told).is_some());
        let talk = last(&told).unwrap();
        assert_eq!((talk.says, talk.leave), (Some(Says::Nothing(Silent::Minimised)), None));
        assert!(talk.since.is_some_and(|t| t.elapsed() < Duration::from_secs(7)));
        // Nothing is switched or left there.
        to.send(Cmd::Leave(1, Instant::now()));
        until("it says so", 1000, || told.lock().unwrap().contains(&Tell::Failed));
        sounds.lock().unwrap().clear();
        to.send(Cmd::Heard);
        until("it ends", 3000, || last(&told).is_none());
    }

    /// Processor time of the browser with this profile in ms, without the processes that came or went in the meantime.
    fn spent(profile: &str, was: &[(u64, u64)]) -> (Vec<(u64, u64)>, u64) {
        let ask = format!("Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? CommandLine -like '*{profile}*' | % {{ \"$($_.ProcessId) $($_.KernelModeTime+$_.UserModeTime)\" }}");
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output().unwrap().stdout;
        let now: Vec<(u64, u64)> = String::from_utf8_lossy(&out).lines().filter_map(|l| l.trim().split_once(' ')).map(|(p, t)| (p.parse().unwrap(), t.parse::<u64>().unwrap() / 10_000)).collect();
        let sum = now.iter().filter_map(|n| Some(n.1 - was.iter().find(|w| w.0 == n.0)?.1)).sum();
        (now, sum)
    }

    /// A call from its beginning to its end on a page like Discord, and what a minute of it costs.
    fn a_call(desk: isize, name: &str, w: isize) {
        let two = title(w).contains("call");
        let show = |how| unsafe { ShowWindow(util::hwnd(w), how) }.as_bool();
        let window = |minimized| vec![Window { hwnd: w, exe: "a".into(), minimized }];
        let (to, sounds, told) = stand_in(Some(desk));
        let hear = |mic, out| {
            *sounds.lock().unwrap() = vec![("a".into(), mic, out)];
            to.send(Cmd::Heard);
        };
        let says = || last(&told).and_then(|t| t.says);
        let begins = || (until("begins", 6000, || last(&told).is_some()), until("switches", 4000, || matches!(says(), Some(Says::Voice(..)))));
        to.send(Cmd::Windows(window(false)));
        hear(false, false);
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(last(&told), None, "nobody asks before there is something to hear");
        hear(true, true);
        println!("a call and its switches after {:?} ms", begins());
        assert_eq!(last(&told).unwrap().leave, two.then_some(w));
        for (switch, on) in [(Switch::Mute, true), (Switch::Mute, false), (Switch::Deafen, true), (Switch::Deafen, false)] {
            to.send(Cmd::Set(Set { window: w, switch, on, at: Instant::now() }));
            let page = until("the page", 3000, || truth(w).0.on(switch) == on);
            println!("  {switch:?} {on}: {page}+{} ms", until("we", 3000, || says() == Some(Says::Voice(w, truth(w).0))));
        }
        // The page switches itself now, as with a shortcut of Discord.
        until("the page itself", 5000, || truth(w).0.muted);
        println!("  by itself: {} ms late", until("its news", 3000, || says() == Some(Says::Voice(w, truth(w).0))));
        until("back", 5000, || !truth(w).0.muted);
        until("its news", 3000, || says() == Some(Says::Voice(w, truth(w).0)));
        // The page alone in front moves its own focus to what is used, as with a click. Its window stays where it is.
        assert!(title(w).contains("x=0"), "another switch was used: {}", title(w));
        std::thread::sleep(Duration::from_secs(5));
        let ((was, _), mine, n) = (spent(name, &[]), own_cost(), told.lock().unwrap().len());
        std::thread::sleep(Duration::from_secs(60));
        let (mine, news) = (own_cost() - mine, told.lock().unwrap().len() - n);
        println!("  60 s of a call: {} ms of the browser, {mine} ms here, {news} news, {} MB", spent(name, &was).1, cost(name).0);
        show(SW_SHOWMINNOACTIVE);
        to.send(Cmd::Windows(window(true)));
        to.send(Cmd::Rest(true));
        until("at rest nothing is said of the switches", 2000, || last(&told).is_some_and(|t| t.says.is_none() && t.leave.is_none()));
        let (was, _) = spent(name, &[]);
        std::thread::sleep(Duration::from_secs(20));
        println!("  20 s at rest: {} ms of the browser", spent(name, &was).1);
        to.send(Cmd::Rest(false));
        until("awake again", 3000, || says().is_some());
        show(SW_SHOWNOACTIVATE);
        to.send(Cmd::Windows(window(false)));
        until("open again", 3000, || matches!(says(), Some(Says::Voice(..))));
        if two {
            until("the way out", 3000, || last(&told).is_some_and(|t| t.leave.is_some()));
            to.send(Cmd::Leave(w, Instant::now()));
            println!("  left after {} ms", until("over", 4000, || last(&told).is_none()));
            assert!(title(w).contains("c=0"), "{}", title(w));
        } else {
            hear(false, false);
            println!("  over after {} ms", until("over", 8000, || last(&told).is_none()));
        }
        assert!(title(w).contains("m=0 d=0") && title(w).contains("x=0") && !told.lock().unwrap().contains(&Tell::Failed), "{}", title(w));
    }
    #[test]
    #[ignore = "starts a browser of its own"]
    fn a_call_on_a_replica_of_discord_2() {
        on_replicas(&["fr-call"], |desk, name, windows| a_call(desk, name, windows[0]));
    }
    #[test]
    #[ignore = "starts a browser of its own"]
    fn a_call_on_a_replica_of_the_older_client() {
        on_replicas(&["en-old"], |desk, name, windows| a_call(desk, name, windows[0]));
    }

    /// The calls of a Discord that runs, as the bar would show them. Nothing is used, and nothing else is read.
    #[test]
    #[ignore = "looks at a running Discord without using it"]
    fn look_at_the_calls() {
        let front = wins::foreground();
        let to = attend(Arc::new(|t| {
            let Tell::Call(c) = t else { return };
            println!("{:?}", c.map(|c| (c.since.map(|t| t.elapsed().as_secs() / 60), c.says, c.leave.is_some())));
        }));
        let windows = wins::Lister::default().list().into_iter().filter(|w| voice::is_client(&w.exe)).map(|w| Window { hwnd: w.hwnd, exe: w.exe, minimized: w.minimized }).collect::<Vec<_>>();
        println!("{} windows, minimised: {:?}", windows.len(), windows.iter().map(|w| w.minimized).collect::<Vec<_>>());
        to.send(Cmd::Windows(windows));
        let mine = own_cost();
        std::thread::sleep(Duration::from_secs(12));
        println!("{} ms of processor here", own_cost() - mine);
        assert_eq!(wins::foreground(), front);
    }
}
