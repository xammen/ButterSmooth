// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The way to BetterTrumpet, if it runs. What is said is in `core/trumpet.rs`. Everything happens on a thread of its own and
//! only when somebody asked for something.
use crate::tube::{me, End};
use crate::{util, Post};
use serde_json::Value;
use smooth_core::trumpet::*;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Is it there, and what does it know?
    Look,
    Do(Wish),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Known(Result<Known, Trouble>),
    /// What became of a wish; of a preset its name. What is known comes afterwards.
    Done(Wish, Result<Option<String>, Trouble>),
}

/// How long to wait for what.
#[derive(Clone, Copy)]
struct Patience {
    /// It answers from the thread that also draws its windows, so it may take a moment.
    answer: Duration,
    /// Moving many apps at once takes longer.
    work: Duration,
    /// It takes one line at a time, and for a moment after each its pipe is gone.
    again: Duration,
}
const PATIENCE: Patience = Patience { answer: Duration::from_secs(2), work: Duration::from_secs(6), again: Duration::from_millis(400) };

struct Line {
    name: HSTRING,
    /// It has answered the last time, so it is worth waiting for.
    met: bool,
    patience: Patience,
}
impl Line {
    fn open(&self, sid: &str, until: Instant) -> Result<End, Trouble> {
        let gone = Instant::now() + if self.met { self.patience.again } else { self.patience.again / 8 };
        loop {
            // It may learn who we are, but not act in our name.
            let how = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            // Reading who it belongs to is part of reading.
            match unsafe { CreateFileW(&self.name, (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, how, None) } {
                Ok(h) => {
                    let end = End(h);
                    return if end.belongs_to(sid).unwrap_or(false) { Ok(end) } else { Err(Trouble::Stranger) };
                }
                Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && Instant::now() < until => {}
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() && Instant::now() < gone => {}
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Err(Trouble::Away),
                Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => return Err(Trouble::Stranger),
                Err(_) => return Err(Trouble::Silent),
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    fn ask(&mut self, line: &str, patience: Duration) -> Result<Value, Trouble> {
        self.ask_for(line, patience, false)
    }
    /// `window`: it is to open one, and may bring it to the front.
    fn ask_for(&mut self, line: &str, patience: Duration, window: bool) -> Result<Value, Trouble> {
        let said = self.say(line, patience, window);
        self.met = !matches!(said, Err(Trouble::Away | Trouble::Silent | Trouble::Stranger));
        said
    }
    fn say(&self, line: &str, patience: Duration, window: bool) -> Result<Value, Trouble> {
        let until = Instant::now() + patience;
        let end = self.open(&me().map_err(|_| Trouble::Stranger)?, until)?;
        if window {
            let mut pid = 0;
            // Windows only lets those to the front who were given leave by whoever was clicked.
            let _ = unsafe { GetNamedPipeServerProcessId(end.0, &mut pid).and_then(|_| AllowSetForegroundWindow(pid)) };
        }
        let said = format!("{line}\n").into_bytes();
        let silent = |_| Trouble::Silent;
        let mut at = 0;
        while at < said.len() {
            at += end.wait_until(Some(until), |o| unsafe { WriteFile(end.0, Some(&said[at..]), None, Some(o)) }).map_err(silent)?;
        }
        let (mut all, mut b) = (vec![], vec![0; 32 << 10]);
        while !all.contains(&b'\n') {
            match end.wait_until(Some(until), |o| unsafe { ReadFile(end.0, Some(&mut b), None, Some(o)) }) {
                Ok(n) if n > 0 && all.len() + n <= LIMIT => all.extend_from_slice(&b[..n]),
                // It hangs up after the answer.
                Err(_) if !all.is_empty() && Instant::now() < until => break,
                _ => return Err(Trouble::Silent),
            }
        }
        answer(&String::from_utf8_lossy(&all))
    }
    fn look(&mut self) -> Result<Known, Trouble> {
        let patience = self.patience.answer;
        let hello = self.ask(PING, patience)?;
        let version = version(&hello).ok_or(Trouble::Silent)?;
        // While it starts it has no outputs yet, and says so. That is no reason to say it is not there.
        let mut late = hello["ready"] == false;
        let mut list = |line| match self.ask(line, patience) {
            Err(Trouble::Refused(_)) => {
                late = true;
                Ok(Value::Null)
            }
            other => other,
        };
        let (outs, sets) = (outputs(&list(OUTPUTS)?), presets(&list(PRESETS)?));
        Ok(Known { version, can: can(&hello), starting: late, outputs: outs, presets: sets })
    }
    fn wish(&mut self, w: &Wish) -> Result<Option<String>, Trouble> {
        let work = self.patience.work;
        match w {
            // Whether the name is free is looked up right before: it may have been given there in the meantime.
            Wish::Save(name) => {
                if taken(&presets(&self.ask(PRESETS, self.patience.answer)?), name) {
                    return Err(Trouble::Taken);
                }
            }
            // It looks for a name that is only like this one, too, and what it takes away does not come back.
            Wish::Delete(name) => {
                if !presets(&self.ask(PRESETS, self.patience.answer)?).iter().any(|p| p.name == *name) {
                    return Err(Trouble::Refused("no such preset".into()));
                }
            }
            // Only one that says it knows the word gets to hear it.
            Wish::Settings | Wish::Mixer | Wish::Exact(..) => {
                let word = match w {
                    Wish::Settings => OPEN_SETTINGS,
                    Wish::Mixer => OPEN_MIXER,
                    _ => BY_ID,
                };
                if !can(&self.ask(PING, self.patience.answer)?).iter().any(|c| c == word) {
                    return Err(Trouble::Refused("not in this version".into()));
                }
            }
            _ => {}
        }
        self.ask_for(&w.line(), work, matches!(w, Wish::Settings | Wish::Mixer)).map(|v| applied(&v))
    }
}

fn own() -> String {
    let mut session = 0;
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    pipe(session)
}
/// Does it run? Takes no time and does not disturb it.
pub fn there() -> bool {
    is_there(&own())
}
fn is_there(name: &str) -> bool {
    unsafe { WaitNamedPipeW(&HSTRING::from(name), 1) }.as_bool() || windows::core::Error::from_thread().code() != ERROR_FILE_NOT_FOUND.to_hresult()
}

/// Its settings in the menu of its icon, in every language it speaks: the newer page, then the older one, which is all there was
/// before. Up to 3.5 nothing else leads there, unless somebody has given it a hotkey.
const SETTINGS: [&[&str]; 2] = [&["Open settings (beta)", "Ouvrir les paramètres (beta)"], &["Open settings", "Ouvrir les paramètres", "打开设置", "開啟設定"]];
/// How long its menu may take to open.
const MENU: Duration = Duration::from_millis(1500);

/// Choose the settings in the menu that has just been asked for at the icon of `pid`, the way a screen reader does: the line of
/// the menu itself is told, so nothing is clicked and no other window can get it. `false`: it has no such line, and the menu
/// stays open for the user.
pub fn settings_from_menu(pid: u32) -> bool {
    let Some(u) = crate::discord::automation() else { return false };
    let until = Instant::now() + MENU;
    while Instant::now() < until {
        if choose(&u, pid).unwrap_or(false) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    false
}
fn choose(u: &IUIAutomation2, pid: u32) -> windows::core::Result<bool> {
    unsafe {
        let is = |p, v| u.CreatePropertyCondition(p, &v);
        let line = is(UIA_ControlTypePropertyId, VARIANT::from(UIA_MenuItemControlTypeId.0))?;
        for w in crate::wins::popups(pid) {
            let Ok(all) = u.ElementFromHandle(util::hwnd(w)).and_then(|w| w.FindAll(TreeScope_Descendants, &line)) else { continue };
            let all: Vec<_> = (0..all.Length()?).filter_map(|i| all.GetElement(i).ok()).map(|e| (e.CurrentName().unwrap_or_default().to_string(), e)).collect();
            // The presets of the user stand above, whatever they are called.
            let its = SETTINGS.iter().find_map(|names| all.iter().rfind(|(n, _)| names.contains(&n.trim())));
            if let Some((_, e)) = its {
                if e.CurrentProcessId()? as u32 != pid {
                    continue;
                }
                return e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke().map(|_| true);
            }
        }
        Ok(false)
    }
}

/// Runs until the sender is dropped, and sleeps until something is asked.
pub fn start(post: Post<Event>) -> Sender<Ask> {
    start_with(own(), PATIENCE, post)
}
fn start_with(name: String, patience: Patience, post: Post<Event>) -> Sender<Ask> {
    let (tx, rx) = channel();
    util::thread("trumpet", move || {
        let mut line = Line { name: HSTRING::from(&name), met: false, patience };
        while let Ok(first) = rx.recv() {
            // Whoever opens three pages at once wants one answer.
            for ask in std::iter::once(first).chain(rx.try_iter().collect::<Vec<_>>()).filter(|a| *a != Ask::Look) {
                if let Ask::Do(w) = ask {
                    let r = line.wish(&w);
                    post(Event::Done(w, r));
                }
            }
            post(Event::Known(line.look()));
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};
    use windows::Win32::System::Pipes::*;

    /// How BetterTrumpet 3.5 does it (`EarTrumpet/CLI/PipeServer.cs`, `CliHandler.cs`): one end, one line, one answer, then the
    /// end is closed and a new one made.
    struct Fake {
        name: String,
        heard: Arc<Mutex<Vec<String>>>,
        over: Arc<AtomicBool>,
    }
    const DEVICES: &str = r#"[{"id":"a","name":"Casque (Arctis Nova 7)","volume":80,"isMuted":false,"isDefault":true,"apps":[{"id":"1","name":"Spotify","exeName":"Spotify","volume":65,"isMuted":false}]},{"id":"b","name":"Écran — HDMI","volume":50,"isMuted":true,"isDefault":false,"apps":[]}]"#;
    impl Fake {
        fn new(says: impl Fn(&str) -> Option<String> + Send + 'static) -> Fake {
            static N: AtomicU32 = AtomicU32::new(0);
            let name = format!(r"\\.\pipe\ButterSmoothTest.Trumpet.{}.{}", std::process::id(), N.fetch_add(1, SeqCst));
            let f = Fake { name: name.clone(), heard: Default::default(), over: Default::default() };
            let (heard, over) = (f.heard.clone(), f.over.clone());
            let (tx, ready) = channel();
            std::thread::spawn(move || {
                while !over.load(SeqCst) {
                    let make = |how: &_| unsafe { CreateNamedPipeW(&HSTRING::from(&name), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED, PIPE_TYPE_BYTE, 1, 4096, 4096, 0, Some(how)) };
                    let end = crate::tube::owned_by(&me().unwrap(), make).unwrap();
                    let _ = tx.send(());
                    let soon = || Some(Instant::now() + Duration::from_secs(8));
                    if end.wait_until(soon(), |o| unsafe { ConnectNamedPipe(end.0, Some(o)) }).is_err() || over.load(SeqCst) {
                        continue;
                    }
                    let mut b = [0; 4096];
                    let Ok(n) = end.wait_until(soon(), |o| unsafe { ReadFile(end.0, Some(&mut b), None, Some(o)) }) else { continue };
                    let line = String::from_utf8_lossy(&b[..n]).trim_end().to_string();
                    heard.lock().unwrap().push(line.clone());
                    if let Some(a) = says(&line) {
                        // In two parts, as pipes like to do.
                        let a = format!("{a}\n").into_bytes();
                        for part in [&a[..a.len() / 2], &a[a.len() / 2..]] {
                            let _ = end.wait_until(soon(), |o| unsafe { WriteFile(end.0, Some(part), None, Some(o)) });
                        }
                        unsafe { _ = FlushFileBuffers(end.0) };
                    } else {
                        // It hangs.
                        while !over.load(SeqCst) {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                    }
                    end.let_go();
                    drop(end);
                    std::thread::sleep(Duration::from_millis(30));
                }
            });
            ready.recv().unwrap();
            f
        }
        fn usual() -> Fake {
            Fake::speaks(false)
        }
        /// `newer`: with what is prepared for it. Either way a word it does not know is taken for a preset, as it really does.
        fn speaks(newer: bool) -> Fake {
            Fake::new(move |line| {
                Some(match line.split(' ').next().unwrap() {
                    "ping" if newer => r#"{"status":"ok","version":"3.6.0.0","ready":true,"features":["open-settings","open-mixer","set-device-by-id"]}"#.into(),
                    "ping" => r#"{"status":"ok","version":"3.5.3.0"}"#.into(),
                    "open-settings" | "open-mixer" if newer => r#"{"ok":true}"#.into(),
                    "save" => r#"{"ok":true,"preset":"Nuit","slug":"nuit"}"#.into(),
                    "delete" => r#"{"ok":true,"preset":"Jeu"}"#.into(),
                    "list-devices" if newer => DEVICES.replace(r#""exeName":"Spotify""#, r#""exeName":"Spotify","processId":4312"#),
                    "list-devices" => DEVICES.into(),
                    "list-profiles" => r#"[{"name":"Jeu","summary":"1 device","lastApplied":false}]"#.into(),
                    "apply-profile" if line.contains("Jeu") => r#"{"ok":true,"preset":"Jeu","slug":"jeu","appsMissing":0}"#.into(),
                    "set-device" => r#"{"ok":true,"app":"Spotify","device":"x","processesRouted":1}"#.into(),
                    _ => r#"{"error":"QuickTrumpet preset not found: x"}"#.into(),
                })
            })
        }
        fn asked(&self, all: &[Ask]) -> Receiver<Event> {
            self.asked_by(CALM, all)
        }
        fn asked_by(&self, patience: Patience, all: &[Ask]) -> Receiver<Event> {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            let to = start_with(self.name.clone(), patience, Arc::new(move |e| drop(tx.lock().unwrap().send(e))));
            all.iter().for_each(|a| to.send(a.clone()).unwrap());
            rx
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.over.store(true, SeqCst);
        }
    }
    const SOON: Duration = Duration::from_secs(60);
    /// Whoever answers gets the time to do so, however busy the computer is with other things meanwhile.
    const CALM: Patience = Patience { answer: Duration::from_secs(30), work: Duration::from_secs(30), again: Duration::from_secs(30) };

    #[test]
    fn it_tells_what_it_knows_and_does_what_is_wished() {
        let f = Fake::usual();
        assert!(is_there(&f.name));
        let rx = f.asked(&[Ask::Look, Ask::Do(Wish::Apply("Jeu".into())), Ask::Look, Ask::Do(Wish::Apply("Nuit".into()))]);
        let mut all: Vec<Event> = vec![];
        while !matches!(all.last(), Some(Event::Known(Ok(k))) if all.len() > 2 && k.outputs[1].name == "Écran — HDMI") {
            all.push(rx.recv_timeout(SOON).expect("no answer"));
        }
        let done: Vec<_> = all.iter().filter_map(|e| if let Event::Done(_, r) = e { Some(r.clone()) } else { None }).collect();
        assert_eq!(done, [Ok(Some("Jeu".into())), Err(Trouble::Refused("QuickTrumpet preset not found: x".into()))]);
        let Some(Event::Known(Ok(k))) = all.last() else { panic!() };
        assert_eq!((k.version.as_str(), k.presets.len()), ("3.5.3.0", 1));
        let w = k.moves(r"C:\Spotify\Spotify.exe", "b").remove(0);
        assert!(matches!(f.asked(&[Ask::Do(w)]).recv_timeout(SOON), Ok(Event::Done(_, Ok(None)))));
        assert!(f.heard.lock().unwrap().iter().any(|l| l == r#"set-device "Spotify" "Écran — HDMI""#));
    }
    #[test]
    fn only_one_that_knows_a_word_gets_to_hear_it() {
        let done = |f: &Fake, w: Wish| match f.asked(&[Ask::Do(w)]).recv_timeout(SOON) {
            Ok(Event::Done(_, r)) => r,
            e => panic!("{e:?}"),
        };
        let (old, new) = (Fake::speaks(false), Fake::speaks(true));
        for w in [Wish::Settings, Wish::Mixer, Wish::Exact(4312, "b".into())] {
            assert!(matches!(done(&old, w.clone()), Err(Trouble::Refused(_))), "{w:?}");
            assert_eq!(done(&new, w), Ok(None));
        }
        assert!(old.heard.lock().unwrap().iter().all(|l| ["ping", "list-devices", "list-profiles"].contains(&l.as_str())), "{:?}", old.heard);
        assert!(new.heard.lock().unwrap().iter().any(|l| l == r#"set-device --pid 4312 --device-id "b""#));
        let Ok(Event::Known(Ok(k))) = new.asked(&[Ask::Look]).recv_timeout(SOON) else { panic!() };
        assert!(k.can(OPEN_SETTINGS) && k.can(OPEN_MIXER) && !k.starting);
        assert_eq!(k.moves(r"C:\Spotify\Spotify.exe", DEFAULT), [Wish::Exact(4312, DEFAULT.into())]);
    }
    /// A tray icon with a menu made like that of BetterTrumpet 3.5 (`ShellNotifyIcon.cs`, `ContextMenuItemTemplate`), in a program
    /// of its own on a desktop nobody sees. Its title says what was chosen.
    const MENU_OF_ITS_OWN: &str = r#"
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase, System.Xaml
Add-Type -ReferencedAssemblies PresentationFramework, PresentationCore, WindowsBase, System.Xaml -TypeDefinition @'
using System; using System.Windows; using System.Windows.Controls; using System.Windows.Input; using System.Windows.Interop; using System.Windows.Markup; using System.Windows.Media;
public class Line { public string DisplayName { get; set; } public ICommand Command { get; set; } }
public class Run : ICommand { Action a; public Run(Action a) { this.a = a; } public bool CanExecute(object o) { return true; } public event EventHandler CanExecuteChanged { add {} remove {} } public void Execute(object o) { a(); } }
public class Pick : ItemContainerTemplateSelector { public ItemContainerTemplate T; public override DataTemplate SelectTemplate(object i, ItemsControl p) { return T; } }
public static class Fake {
  public static void Go(string[] names) {
    var app = new Application(); var w = new Window { Title = "FAKE nothing", Width = 200, Height = 100, ShowInTaskbar = false, ShowActivated = false };
    w.SourceInitialized += (s, e) => ((HwndSource)PresentationSource.FromVisual(w)).AddHook((IntPtr h, int m, IntPtr a, IntPtr b, ref bool done) => {
      if (m == 0x8001 && (b.ToInt64() & 0xffff) == 0x7b) {
        var t = (ItemContainerTemplate)XamlReader.Parse("<ItemContainerTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'><MenuItem Command='{Binding Command}' Header='{Binding DisplayName}'/></ItemContainerTemplate>");
        var lines = new System.Collections.Generic.List<Line>();
        for (int i = 0; i < names.Length; i++) { int n = i; lines.Add(new Line { DisplayName = names[i], Command = new Run(() => w.Title = "FAKE " + n) }); }
        var c = new ContextMenu { ItemsSource = lines, UsesItemContainerTemplate = true, ItemContainerTemplateSelector = new Pick { T = t }, StaysOpen = true };
        c.IsOpen = true;
      }
      return IntPtr.Zero; });
    app.Run(w);
  }
}
'@
[Fake]::Go($env:FAKE_MENU.Split('|'))
"#;
    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: windows::core::PCWSTR, device: windows::core::PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    #[test]
    #[ignore = "starts a program of its own on a hidden desktop"]
    fn its_settings_are_chosen_in_the_menu_of_its_icon() {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        use windows::Win32::System::Threading::*;
        let file = std::env::temp_dir().join(format!("buttersmooth-fake-menu-{}.ps1", std::process::id()));
        std::fs::write(&file, format!("\u{feff}{MENU_OF_ITS_OWN}")).unwrap();
        // A preset with the same name as the line, and one menu without it.
        let menus = [("Jeu|Open settings|Volume mixer|Open settings (beta)|Open settings", "FAKE 3"), ("Jeu|Ouvrir les paramètres", "FAKE 1"), ("Jeu|Mixer", "FAKE nothing")];
        let path = file.clone();
        let done = std::thread::spawn(move || unsafe {
            let mut on: Vec<u16> = format!("buttersmooth-menu-{}\0", std::process::id()).encode_utf16().collect();
            let desk = CreateDesktopW(PCWSTR(on.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid());
            crate::discord::tests::go_to(desk.0 as isize);
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut started = vec![];
            for (names, _) in menus {
                std::env::set_var("FAKE_MENU", names);
                let mut line: Vec<u16> = format!("powershell -NoProfile -STA -ExecutionPolicy Bypass -File \"{}\"\0", path.display()).encode_utf16().collect();
                let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(on.as_mut_ptr()), ..Default::default() };
                let mut p = PROCESS_INFORMATION::default();
                CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &how, &mut p).unwrap();
                started.push(p);
            }
            let mut out = vec![];
            for (p, (_, chosen)) in started.iter().zip(menus) {
                let pid = p.dwProcessId;
                let window = || crate::wins::titled(pid, "FAKE");
                let since = Instant::now();
                while window().is_none() && since.elapsed() < Duration::from_secs(40) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let w = window().expect("the fake has not come up");
                let icon = crate::tray::icon_of(w, 0x8001);
                let t = Instant::now();
                crate::tray::click(&icon, crate::tray::Click::Right, 100, 100, RECT::default());
                let found = settings_from_menu(pid);
                let took = t.elapsed();
                std::thread::sleep(Duration::from_millis(300));
                let says = crate::discord::tests::title(w);
                let _ = TerminateProcess(p.hProcess, 0);
                println!("{says}: {found}, {took:?}");
                out.push((found, says == chosen));
            }
            out
        })
        .join();
        let _ = std::fs::remove_file(file);
        assert_eq!(done.unwrap(), [(true, true), (true, true), (false, true)]);
    }
    #[test]
    fn saving_never_writes_over_a_preset() {
        let f = Fake::usual();
        let rx = f.asked(&[Ask::Do(Wish::Save("jeu".into())), Ask::Do(Wish::Save("Nuit".into()))]);
        assert!(matches!(rx.recv_timeout(SOON), Ok(Event::Done(_, Err(Trouble::Taken)))));
        // The second may come in a turn of its own, after what is known by then.
        let second = std::iter::from_fn(|| rx.recv_timeout(SOON).ok()).find(|e| matches!(e, Event::Done(..)));
        assert!(matches!(second, Some(Event::Done(_, Ok(Some(n)))) if n == "Nuit"));
        let said: Vec<_> = f.heard.lock().unwrap().iter().filter(|l| l.starts_with("save")).cloned().collect();
        assert_eq!(said, [r#"save "Nuit""#]);
    }
    #[test]
    fn only_the_preset_that_is_meant_is_taken_away() {
        let f = Fake::usual();
        let rx = f.asked(&[Ask::Do(Wish::Delete("Je".into())), Ask::Do(Wish::Delete("Jeu".into()))]);
        let done: Vec<_> = std::iter::from_fn(|| rx.recv_timeout(SOON).ok()).filter_map(|e| if let Event::Done(_, r) = e { Some(r) } else { None }).take(2).collect();
        assert!(matches!(done[0], Err(Trouble::Refused(_))) && done[1] == Ok(Some("Jeu".into())), "{done:?}");
        let said: Vec<_> = f.heard.lock().unwrap().iter().filter(|l| l.starts_with("delete")).cloned().collect();
        assert_eq!(said, [r#"delete "Jeu""#]);
    }
    #[test]
    fn without_it_nobody_waits() {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let name = format!(r"\\.\pipe\ButterSmoothTest.Nobody.{}", std::process::id());
        assert!(!is_there(&name));
        let to = start_with(name, PATIENCE, Arc::new(move |e| drop(tx.lock().unwrap().send(e))));
        let t = Instant::now();
        to.send(Ask::Look).unwrap();
        assert_eq!(rx.recv_timeout(SOON), Ok(Event::Known(Err(Trouble::Away))));
        assert!(t.elapsed() < PATIENCE.answer);
    }
    #[test]
    fn one_that_hangs_or_talks_nonsense_is_let_go() {
        let hangs = Fake::new(|_| None);
        let (t, soon) = (Instant::now(), Duration::from_millis(300));
        // With the patience for an answer and not with that for work, which would be over long after the test.
        let brief = Patience { answer: soon, work: SOON * 2, ..CALM };
        assert_eq!(hangs.asked_by(brief, &[Ask::Look]).recv_timeout(SOON), Ok(Event::Known(Err(Trouble::Silent))));
        // Windows waits in whole milliseconds and by its own tick, so a wait may end a moment before our clock says so.
        assert!(t.elapsed() + Duration::from_millis(20) >= soon);
        let odd = Fake::new(|_| Some("<html>".into()));
        assert_eq!(odd.asked(&[Ask::Look]).recv_timeout(SOON), Ok(Event::Known(Err(Trouble::Silent))));
        // It is up, but has no sound yet.
        let early = Fake::new(|l| Some(if l == "ping" { r#"{"status":"ok","version":"3"}"# } else { r#"{"error":"audio not ready"}"# }.into()));
        assert!(matches!(early.asked(&[Ask::Look]).recv_timeout(SOON), Ok(Event::Known(Ok(k))) if k.outputs.is_empty() && k.presets.is_empty()));
    }
    #[test]
    fn a_pipe_of_somebody_else_is_not_spoken_to() {
        let f = Fake::usual();
        let line = Line { name: HSTRING::from(&f.name), met: false, patience: CALM };
        assert_eq!(line.open("S-1-5-18", Instant::now() + SOON).err(), Some(Trouble::Stranger));
        assert!(f.heard.lock().unwrap().is_empty());
    }
}
