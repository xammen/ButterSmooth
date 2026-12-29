// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Mute and deafen in Discord's desktop client, through the two switches of its own window that screen readers use. No keys
//! are sent, it is never brought to the front, and the microphone and the volume of Windows stay as they are.
//!
//! A program that is asked keeps a second copy of its page for screen readers from then on, so nothing is asked before its
//! preview is open, and nothing after. Of all other switches only the id and the class are seen, never a name.
//!
//! The way in and the refreshing of a covered window are GM-galibmahin's (fursonek/smooth#844).
use crate::util::{self, hwnd, process_path};
use crate::{wins, Post};
use smooth_core::voice::{self, Says, Switch, Voice, Watch};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;

/// Turn a switch on or off, as asked at that moment.
#[derive(Clone, Copy, Debug)]
pub struct Set {
    pub window: isize,
    pub switch: Switch,
    pub on: bool,
    pub at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    Says(Says),
    /// What was asked for did not happen.
    Failed,
}

pub(crate) struct Switches {
    pub window: isize,
    mute: IUIAutomationTogglePattern,
    deafen: IUIAutomationTogglePattern,
    /// The two themselves.
    pub both: [IUIAutomationElement; 2],
    /// It has names of its own for them, so it also says whether there is a call.
    pub named: bool,
    pub leave: Option<Leave>,
    /// What makes the older client bring up to date what it says.
    pub stir: Option<IUIAutomationScrollItemPattern>,
}
/// The button for leaving the call. Only Discord 2 has one that cannot be mistaken for another.
pub(crate) struct Leave(IUIAutomationElement, IUIAutomationInvokePattern);
impl Leave {
    /// It vanishes with the call.
    pub fn there(&self) -> bool {
        unsafe { self.0.CurrentAutomationId().is_ok_and(|id| id == voice::LEAVE) && self.0.CurrentIsEnabled().is_ok_and(|e| e.as_bool()) }
    }
    pub fn press(&self) -> bool {
        unsafe { self.1.Invoke() }.is_ok()
    }
}

/// UI Automation gives a control the focus before it uses it, which would bring Discord to the front. One that cannot be told
/// not to is not used at all.
pub(crate) fn automation() -> Option<IUIAutomation2> {
    unsafe {
        let u: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        u.SetAutoSetFocus(false).ok()?;
        // One that hangs does not hold us up for long.
        u.SetConnectionTimeout(1500).ok()?;
        u.SetTransactionTimeout(1500).ok()?;
        (!u.AutoSetFocus().ok()?.as_bool()).then_some(u)
    }
}

/// Mute and deafen in a window, and the way out of the call.
pub(crate) fn find(u: &IUIAutomation2, window: isize) -> Result<Option<Switches>> {
    unsafe {
        let is = |p, v| u.CreatePropertyCondition(p, &v);
        let button = is(UIA_ControlTypePropertyId, VARIANT::from(UIA_ButtonControlTypeId.0))?;
        let toggle = is(UIA_IsTogglePatternAvailablePropertyId, VARIANT::from(true))?;
        let ours = u.CreateOrCondition(&toggle, &is(UIA_AutomationIdPropertyId, VARIANT::from(voice::LEAVE))?)?;
        let ask = u.CreateCacheRequest()?;
        ask.AddProperty(UIA_AutomationIdPropertyId)?;
        ask.AddProperty(UIA_ClassNamePropertyId)?;
        let found = u.ElementFromHandle(hwnd(window))?.FindAllBuildCache(TreeScope_Descendants, &u.CreateAndCondition(&button, &ours)?, &ask)?;
        let all: Vec<_> = (0..found.Length()?).filter_map(|i| found.GetElement(i).ok()).collect();
        let text = |s: Result<BSTR>| s.map(|s| s.to_string()).unwrap_or_default();
        let ids: Vec<_> = all.iter().map(|e| text(e.CachedAutomationId())).collect();
        let known = voice::by_id(&ids);
        let (m, d) = match known {
            Some(at) => at,
            None => {
                let classes: Vec<_> = all.iter().map(|e| text(e.CachedClassName())).collect();
                let Some((m, d)) = voice::by_class(&classes) else { return Ok(None) };
                // Both are in the row with the name of the user.
                let walker = u.RawViewWalker()?;
                if !u.CompareElements(&walker.GetParentElement(&all[m])?, &walker.GetParentElement(&all[d])?)?.as_bool() {
                    return Ok(None);
                }
                (m, d)
            }
        };
        if voice::denied(&text(all[m].CurrentName()), &text(all[d].CurrentName())) {
            return Ok(None);
        }
        let of = |i: usize| all[i].GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId);
        let mut out = ids.iter().zip(&all).filter(|(id, _)| *id == voice::LEAVE).map(|(_, e)| e);
        let leave = match (out.next(), out.next()) {
            (Some(e), None) if known.is_some() => e.GetCurrentPatternAs(UIA_InvokePatternId).ok().map(|p| Leave(e.clone(), p)),
            _ => None,
        };
        let both = [all[m].clone(), all[d].clone()];
        Ok(Some(Switches { window, both, named: known.is_some(), leave, mute: of(m)?, deafen: of(d)?, stir: all[m].GetCurrentPatternAs(UIA_ScrollItemPatternId).ok() }))
    }
}

/// How long Discord takes to bring up to date what it says.
const FRESH: Duration = Duration::from_millis(70);

impl Switches {
    /// While the older client is minimised or covered it draws nothing, and what it says stays as it was: it may say that the
    /// microphone is open long after a key muted it. Before it does anything it is asked for, it catches up. So it is asked to
    /// scroll to a button that is in view anyway.
    pub fn read(&self) -> Option<Voice> {
        if let Some(s) = &self.stir {
            unsafe { s.ScrollIntoView() }.ok()?;
        }
        std::thread::sleep(FRESH);
        let on = |t: &IUIAutomationTogglePattern| match unsafe { t.CurrentToggleState() } {
            Ok(s) if s == ToggleState_On => Some(true),
            Ok(s) if s == ToggleState_Off => Some(false),
            _ => None,
        };
        Some(Voice { muted: on(&self.mute)?, deafened: on(&self.deafen)? })
    }
    pub fn press(&self, s: Switch) -> bool {
        let t = match s {
            Switch::Mute => &self.mute,
            Switch::Deafen => &self.deafen,
        };
        unsafe { t.Toggle() }.is_ok()
    }
    /// Discord 2 has nothing like that, and a minimised window of its kind does not paint. So what it says then may be old.
    pub fn stale(&self) -> bool {
        self.stir.is_none() && unsafe { IsIconic(hwnd(self.window)) }.as_bool()
    }
}

/// How long what was asked for is still wanted, if something held it up.
pub(crate) const WANTED: Duration = Duration::from_millis(1500);
/// The pointer may only be passing over.
const LINGER: Duration = Duration::from_millis(120);
/// It has been seen to tell the truth while minimised.
pub(crate) static LIVELY: AtomicBool = AtomicBool::new(false);

/// The handle may belong to somebody else by now.
pub(crate) fn own(w: isize) -> bool {
    process_path(wins::pid(hwnd(w))).is_some_and(|p| voice::is_client(&p))
}

/// Keep an eye on the first of these windows that has the switches, until the sender is dropped.
pub fn watch(windows: Vec<isize>, post: Post<News>) -> Sender<Set> {
    let (tx, rx) = channel();
    util::thread("discord", move || run(&windows, own, &post, &rx));
    tx
}
fn run(windows: &[isize], own: impl Fn(isize) -> bool, post: &Post<News>, rx: &Receiver<Set>) {
    if matches!(rx.recv_timeout(LINGER), Err(RecvTimeoutError::Disconnected)) {
        return;
    }
    let client = automation();
    let mut kept: Option<Switches> = None;
    let mut watch = Watch::new(LIVELY.load(Ordering::Relaxed));
    loop {
        // What was found is asked again as long as it is there: looking for it costs far more.
        let mut read = kept.as_ref().filter(|s| own(s.window)).and_then(Switches::read);
        if read.is_none() {
            kept = client.as_ref().and_then(|u| windows.iter().filter(|w| own(**w)).find_map(|w| find(u, *w).ok().flatten()));
            read = kept.as_ref().and_then(Switches::read);
        }
        let stale = kept.as_ref().is_some_and(Switches::stale);
        if let Some(s) = watch.look(kept.as_ref().zip(read).map(|(k, v)| (k.window, v)), stale) {
            post(News::Says(s));
        }
        LIVELY.fetch_or(watch.lively, Ordering::Relaxed);
        match rx.recv_timeout(Duration::from_millis(watch.pause())) {
            Ok(c) => {
                let there = kept.as_ref().filter(|s| s.window == c.window && c.at.elapsed() < WANTED && own(s.window) && (watch.lively || !s.stale()));
                if !there.is_some_and(|s| voice::set(|| s.read(), || s.press(c.switch), c.switch, c.on)) {
                    post(News::Failed);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use smooth_core::voice::Silent;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn a_switch_is_used_without_giving_it_the_focus() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            assert!(!automation().unwrap().AutoSetFocus().unwrap().as_bool());
        }
    }

    #[test]
    fn nobody_is_asked_when_the_pointer_only_passes() {
        let (tx, rx) = channel();
        drop(tx);
        run(&[1], |_| panic!("looked at a window"), &(Arc::new(|n: News| assert_eq!(n, News::Failed, "said something")) as Post<News>), &rx);
    }

    #[test]
    fn a_window_that_is_gone_or_another_program_is_not_asked() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let (tx, rx) = channel();
        let news = Arc::new(Mutex::new(vec![]));
        let to = news.clone();
        std::thread::spawn(move || {
            std::thread::sleep(LINGER * 2);
            let _ = tx.send(Set { window: 1, switch: Switch::Mute, on: true, at: Instant::now() });
            std::thread::sleep(Duration::from_millis(2500));
        });
        run(&[1], |_| false, &(Arc::new(move |n| to.lock().unwrap().push(n)) as Post<News>), &rx);
        assert_eq!(*news.lock().unwrap(), [News::Failed, News::Says(Says::Nothing(Silent::NoAnswer))]);
    }

    type Each = unsafe extern "system" fn(HWND, LPARAM) -> BOOL;
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);
    windows_core::link!("user32.dll" "system" fn EnumDesktopWindows(desk: HANDLE, each: Each, all: LPARAM) -> BOOL);

    unsafe extern "system" fn add(w: HWND, all: LPARAM) -> BOOL {
        if title(w.0 as isize).starts_with("REPLICA") {
            unsafe { (*(all.0 as *mut Vec<isize>)).push(w.0 as isize) };
        }
        true.into()
    }
    /// Windows of that desktop are only found from there.
    pub fn go_to(desk: isize) {
        unsafe { SetThreadDesktop(HANDLE(desk as _)) }.unwrap();
    }
    pub fn title(w: isize) -> String {
        let mut t = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd(w), &mut t) } as usize;
        String::from_utf16_lossy(&t[..n])
    }
    /// What the page itself says, in its title: `REPLICA fr old m=0 d=1 f=0 x=0`.
    pub fn truth(w: isize) -> (Voice, bool) {
        let t = title(w);
        (Voice { muted: t.contains("m=1"), deafened: t.contains("d=1") }, t.contains("f=0 x=0"))
    }
    /// Memory in MB and processor time in ms of all that was started with this profile.
    pub fn cost(profile: &str) -> (u64, u64) {
        let ask = format!("$p=Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? CommandLine -like '*{profile}*'; ($p|measure PrivatePageCount -Sum).Sum; ($p|measure KernelModeTime -Sum).Sum+($p|measure UserModeTime -Sum).Sum");
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output().unwrap().stdout;
        let n: Vec<u64> = String::from_utf8_lossy(&out).split_whitespace().filter_map(|n| n.parse().ok()).collect();
        // The counters of a browser that has just been started are whole numbers; memory is too, so KB would not help.
        (n.first().map_or(0, |b| b >> 20), n.get(1).map_or(0, |t| t / 10_000))
    }

    /// Only what was started with this profile, whose name is ours alone.
    fn end(profile: &str) {
        let line =
            format!("Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | ? CommandLine -like '*{profile}*' | % {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}");
        let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &line]).output();
    }

    /// Pages with the switches of Discord, in a browser and a profile made for this alone, on a desktop nobody sees:
    /// `SMOOTH_BROWSER` is the program, `SMOOTH_PAGE` the file `docs/discord/replica.html`. `f` gets the desktop, the name of the
    /// profile and the windows.
    pub fn on_replicas<T: Send + 'static>(kinds: &'static [&'static str], f: impl FnOnce(isize, &str, Vec<isize>) -> T + Send + 'static) -> Option<T> {
        let (Ok(program), Ok(page)) = (std::env::var("SMOOTH_BROWSER"), std::env::var("SMOOTH_PAGE")) else { return None };
        let on_desk = move || unsafe {
            let name = format!("buttersmooth-discord-{}", std::process::id());
            let mut on: Vec<u16> = format!("{name}\0").encode_utf16().collect();
            let desk = CreateDesktopW(PCWSTR(on.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid());
            SetThreadDesktop(desk).unwrap();
            let profile = std::env::temp_dir().join(&name);
            for (i, kind) in kinds.iter().enumerate() {
                let line = format!(
                    "\"{program}\" --user-data-dir=\"{}\" --no-first-run --no-default-browser-check --disable-sync --mute-audio --disable-features=CalculateNativeWinOcclusion --new-window --app=\"file:///{page}?{kind}\"",
                    profile.display()
                );
                let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
                let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(on.as_mut_ptr()), ..Default::default() };
                let mut p = PROCESS_INFORMATION::default();
                CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, None, &how, &mut p).unwrap();
                std::thread::sleep(Duration::from_millis(if i == 0 { 4000 } else { 700 }));
            }
            std::thread::sleep(Duration::from_secs(3));
            let mut windows: Vec<isize> = vec![];
            let _ = EnumDesktopWindows(desk, add, LPARAM(&raw mut windows as isize));
            let (to, at) = (name.clone(), desk.0 as isize);
            let out = std::thread::spawn(move || {
                go_to(at);
                f(at, &to, windows)
            })
            .join();
            end(&name);
            std::thread::sleep(Duration::from_secs(1));
            let _ = std::fs::remove_dir_all(profile);
            out.unwrap()
        };
        Some(std::thread::spawn(on_desk).join().unwrap())
    }

    #[test]
    #[ignore = "starts a browser of its own"]
    fn a_replica_is_switched_while_it_is_open_covered_and_minimised() {
        on_replicas(&["en-old", "fr-old", "de-old", "fr-new", "en-odd"], |desk, name, windows| {
            let before = cost(name);
            let begun = Instant::now();
            let one = |w: &isize| {
                let w = *w;
                std::thread::spawn(move || {
                    go_to(desk);
                    visit(desk, w)
                })
            };
            let all: Vec<_> = windows.iter().map(one).collect();
            let done: Vec<_> = all.into_iter().map(|t| t.join().map_err(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())).collect();
            let took = begun.elapsed();
            let after = cost(name);
            std::thread::sleep(Duration::from_secs(5));
            let rest = cost(name);
            println!("{} pages, {took:?}: {} -> {} MB, {} ms of processor while watched, {} ms in 5 s afterwards", windows.len(), before.0, after.0, after.1 - before.1, rest.1 - after.1);
            for d in &done {
                println!("{d:?}");
            }
            assert!(windows.len() == 5 && done.iter().all(|d| d.is_ok()));
        });
    }

    /// Everything with one page. What happened, in words.
    fn visit(desk: isize, w: isize) -> String {
        let kind = title(w).split(' ').skip(1).take(2).collect::<Vec<_>>().join(" ");
        let (tx, rx) = channel();
        let news = Arc::new(Mutex::new(vec![]));
        let to = news.clone();
        let worker = std::thread::spawn(move || unsafe {
            go_to(desk);
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            run(&[w], |_| true, &(Arc::new(move |n| to.lock().unwrap().push((Instant::now(), n))) as Post<News>), &rx);
        });
        let last = || news.lock().unwrap().iter().rev().find_map(|n| if let News::Says(s) = n.1 { Some((n.0, s)) } else { None });
        let until = |what: &str, ok: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !ok() {
                assert!(t.elapsed() < Duration::from_secs(5), "{kind}: {what}: page {:?}, we {:?}", title(w), last());
                std::thread::sleep(Duration::from_millis(5));
            }
            t.elapsed().as_millis()
        };
        let mut out = kind.clone();
        // One with a third switch of the kind: nothing is touched.
        if kind.contains("odd") {
            until("silence", &|| last().is_some_and(|l| l.1 == Says::Nothing(Silent::NoAnswer)));
            let _ = tx.send(Set { window: w, switch: Switch::Mute, on: true, at: Instant::now() });
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!(truth(w), (Voice { muted: false, deafened: false }, true), "{kind}");
            assert!(news.lock().unwrap().iter().any(|n| n.1 == News::Failed));
            drop(tx);
            worker.join().unwrap();
            return out + ": left alone";
        }
        out += &format!(": first answer {} ms", until("first", &|| last().is_some()));
        for how in ["open", "minimised"] {
            if how == "minimised" {
                unsafe {
                    let _ = ShowWindow(hwnd(w), SW_SHOWMINNOACTIVE);
                }
                std::thread::sleep(Duration::from_millis(600));
            }
            for (switch, on) in [(Switch::Mute, true), (Switch::Deafen, true), (Switch::Deafen, false), (Switch::Mute, false)] {
                let _ = tx.send(Set { window: w, switch, on, at: Instant::now() });
                let page = until("the page", &|| truth(w).0.on(switch) == on);
                let we = until("we", &|| last().is_some_and(|l| l.1 == Says::Voice(w, truth(w).0)));
                out += &format!(", {how} {switch:?} {on}: {page}+{we} ms");
            }
            // The page switches itself now, as with a shortcut of Discord.
            let was = truth(w).0;
            until("the page itself", &|| truth(w).0 != was);
            let late = until("its news", &|| last().is_some_and(|l| l.1 == Says::Voice(w, truth(w).0)));
            assert!(late < 700, "{kind} {how}: {late} ms late");
            out += &format!(", {how} by itself: {late} ms late");
            until("back again", &|| !truth(w).0.muted);
            until("we too", &|| last().is_some_and(|l| l.1 == Says::Voice(w, truth(w).0)));
            assert!(truth(w).1, "{kind} {how}: it got the focus, or another switch was used: {}", title(w));
            assert_eq!(unsafe { IsIconic(hwnd(w)) }.as_bool(), how == "minimised");
        }
        assert!(news.lock().unwrap().iter().all(|n| n.1 != News::Failed));
        drop(tx);
        worker.join().unwrap();
        out
    }

    /// Reads a Discord that runs, and nothing else: how the two are, never what is around them.
    #[test]
    #[ignore = "looks at a running Discord without using it"]
    fn look_at_discord() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let front = wins::foreground();
        let u = automation().unwrap();
        for w in wins::Lister::default().list().iter().filter(|w| voice::is_client(&w.exe)) {
            for _ in 0..4 {
                let t = Instant::now();
                let s = find(&u, w.hwnd).ok().flatten();
                let found = t.elapsed();
                // Without stirring it.
                let v = s.as_ref().map(|s| unsafe { [s.mute.CurrentToggleState(), s.deafen.CurrentToggleState()].map(|t| t.map(|t| t.0)) });
                println!("minimised {}, stir {:?}: {v:?}, found in {found:?}, read in {:?}", w.minimized, s.map(|s| s.stir.is_some()), t.elapsed() - found);
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        assert_eq!(wins::foreground(), front);
    }
}
