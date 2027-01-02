// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The text of a dictation in fields of other programs. The windows are opened for this and closed again. Keys only reach the desktop
//! somebody looks at, so this waits for nobody: it runs only if the computer has been left alone for as many seconds as `SMOOTH_IDLE`
//! says, and stops as soon as the pointer moves.
//! `SMOOTH_IDLE=90 cargo test -p smooth-platform landing::live -- --ignored --nocapture --test-threads=1`
use super::*;
use crate::clipboard::{self, lend};
use crate::util::hwnd;
use smooth_core::dictation::Stays;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use windows::core::BSTR;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const TEXT: &str = "L’été, ça coûte 12,50 € à Łódź… « où ? » Ünïcödé 日本 🧈👩‍💻\nEt une deuxième ligne.";

/// The old way, to compare.
pub static TYPES: AtomicBool = AtomicBool::new(false);

fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}
fn alone(secs: u64) -> bool {
    let mut l = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut l) };
    let idle = unsafe { GetTickCount() }.wrapping_sub(l.dwTime) as u64 / 1000;
    idle >= secs && !wins::game_running() && !wins::presenting()
}
/// What somebody has copied, to be there again afterwards. If it could not be put back nothing touches it, and the text is typed.
struct Borrowed(Option<Vec<(u32, u64)>>);
impl Borrowed {
    fn new() -> Borrowed {
        clipboard::AWAY.store(true, SeqCst);
        let seen = lend::seen();
        println!("the clipboard can be lent: {}, {} formats", seen.is_some(), seen.as_ref().map_or(0, Vec::len));
        Borrowed(seen)
    }
    fn is_back(&self) {
        lend::all_back(Duration::from_secs(12));
        let now = lend::seen();
        println!("the clipboard is as it was: {}", now == self.0);
        assert!(now == self.0, "the clipboard is not what it was");
    }
}
impl Drop for Borrowed {
    fn drop(&mut self) {
        lend::all_back(Duration::from_secs(12));
        clipboard::AWAY.store(false, SeqCst);
    }
}
/// Ends with everything it has started.
struct Opened(Option<Child>, Option<PathBuf>);
impl Drop for Opened {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &c.id().to_string()]).output();
            let _ = c.wait();
        }
        if let Some(d) = &self.1 {
            std::thread::sleep(Duration::from_millis(500));
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
/// The window with this title, brought to the front.
fn window(title: &str) -> Option<isize> {
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        let there = wins::all().into_iter().map(|h| h.0 as isize).find(|h| wins::title(*h).starts_with(title) && wins::size(*h).0 > 50.0);
        if let Some(h) = there {
            std::thread::sleep(Duration::from_millis(900));
            for _ in 0..20 {
                if wins::foreground() == h {
                    return Some(h);
                }
                wins::activate(h);
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("it does not come to the front");
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}
/// Give the keyboard to the field of this name (or id), and tell what is in it.
fn focus(window: isize, name: &str) -> Option<IUIAutomationElement> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let u = discord::automation()?;
        for _ in 0..40 {
            let e = u.ElementFromHandle(hwnd(window)).ok()?;
            let by = |p| u.CreatePropertyCondition(p, &BSTR::from(name).into()).ok();
            let c = u.CreateOrCondition(&by(UIA_NamePropertyId)?, &by(UIA_AutomationIdPropertyId)?).ok()?;
            if let Ok(f) = e.FindFirst(TreeScope_Descendants, &c) {
                let _ = f.SetFocus();
                std::thread::sleep(Duration::from_millis(250));
                return Some(f);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }
}
fn content(e: &IUIAutomationElement) -> String {
    unsafe {
        let written = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).and_then(|t| t.DocumentRange()).and_then(|r| r.GetText(-1));
        let s = written.or_else(|_| e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v| v.CurrentValue()));
        s.map(|s| s.to_string()).unwrap_or_default().replace("\r\n", "\n").replace(['\r', '\u{b}'], "\n")
    }
}
/// Write it as the shell does.
fn write(t: &Target, text: &str, here: bool) -> Result<(), Stays> {
    t.write(text, here, &AtomicBool::new(false)).expect("nobody has called it back").map_err(|l| l.why)
}
/// Write `text` into this field, and compare. The field was remembered and somebody spoke for a while, as in earnest.
fn lands(place: &str, window: isize, field: &str, text: &str) -> bool {
    let (Some(t), Some(f)) = (Target::of(window), focus(window, field)) else {
        println!("{place}: there is no such field");
        return false;
    };
    t.remember();
    std::thread::sleep(Duration::from_millis(1500));
    let began = Instant::now();
    let said = write(&t, text, false);
    let took = began.elapsed().as_millis();
    std::thread::sleep(Duration::from_millis(500));
    let is = content(&f);
    let good = said.is_ok() && is.trim_end_matches('\n') == one_line(text);
    println!("{place}: {said:?} in {took} ms, {}", if good { "every letter is right".into() } else { format!("but there is {is:?}") });
    good
}
fn stays(place: &str, window: isize, field: &str, why: Stays) -> bool {
    let Some(t) = Target::of(window) else { return false };
    if focus(window, field).is_none() {
        println!("{place}: there is no such field");
        return false;
    }
    // Not even if somebody insists.
    let said = [false, true].map(|here| write(&t, "never", here));
    println!("{place}: {said:?}");
    said == [Err(why), Err(why)]
}
/// The keyboard comes back from another window, as from the bar, and the field is asked for at that moment. How often is it unknown?
fn unknown(place: &str, window: isize, other: isize, field: &str) -> Option<usize> {
    focus(window, field)?;
    let (mut wrong, mut slow) = (0, 0);
    for _ in 0..5 {
        wins::activate(other);
        std::thread::sleep(Duration::from_millis(200));
        let (t, since) = (Target::of(window)?, Instant::now());
        wins::activate(window);
        t.remember();
        while t.place.get().is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
        slow = slow.max(since.elapsed().as_millis());
        wrong += t.was().is_none() as usize;
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("{place}: unknown at the click {wrong} times of 5, answered after {slow} ms at most");
    Some(wrong)
}
/// Look at the field that has the keyboard again and again while somebody would speak: how often would it be taken for another one?
fn mistaken(place: &str, window: isize, field: &str, secs: u64) -> Option<(usize, usize)> {
    let t = Target::of(window)?;
    focus(window, field)?;
    t.remember();
    let Some(was) = t.was().cloned() else {
        println!("{place}: unknown from the beginning");
        return None;
    };
    let (mut all, mut wrong, mut slow) = (0, 0, Duration::ZERO);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(400));
        let real = Real::new(&t);
        real.look()?;
        let since = Instant::now();
        let is = real.glance();
        slow = slow.max(since.elapsed());
        all += 1;
        wrong += !is.is_some_and(|p| p.is(&was)) as usize;
    }
    println!("{place}: taken for another one {wrong} times of {all}, the last look took {slow:?} at most");
    Some((wrong, all))
}

fn powershell() -> Option<Opened> {
    let s = r#"
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form -Property @{Text='smooth-fields'; Width=500; Height=420}
$y = 10
foreach ($k in 'plain','rich','secret','fixed') {
  $t = if ($k -eq 'rich') { New-Object Windows.Forms.RichTextBox } else { New-Object Windows.Forms.TextBox }
  $t.Name = $k; $t.AccessibleName = $k; $t.Top = $y; $t.Left = 10; $t.Width = 440
  if ($k -eq 'secret') { $t.UseSystemPasswordChar = $true } else { $t.Multiline = $true; $t.Height = 70 }
  if ($k -eq 'fixed') { $t.ReadOnly = $true }
  $f.Controls.Add($t); $y += 85
}
[Windows.Forms.Application]::Run($f)"#;
    let c = Command::new("powershell").args(["-NoProfile", "-STA", "-Command", s]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    Some(Opened(Some(c), None))
}
/// A page that writes into its title how long everything in its fields is. The last field is an editor that pastes by itself, looks at
/// what there is several times over and takes its time for it.
const LONG: &str = "<!doctype html><meta charset=utf-8><title>smooth-long 0</title><body style='font:16px sans-serif'>\
    <textarea aria-label=area rows=8 cols=60></textarea><div aria-label=free role=textbox contenteditable style='border:1px solid;height:120px;overflow:auto;white-space:pre-wrap'></div>\
    <div aria-label=editor id=ed role=textbox contenteditable style='border:1px solid;height:120px;overflow:auto;white-space:pre-wrap'></div>\
    <script>let free=document.querySelector('[aria-label=free]'),area=document.querySelector('textarea');\
    ed.onpaste=e=>{e.preventDefault();let d=e.clipboardData,h=d.getData('text/html');let t=performance.now();while(performance.now()-t<60);document.execCommand('insertText',false,h||d.getData('text/plain'))};\
    let all=()=>area.value.length+free.textContent.length+ed.textContent.length;document.oninput=()=>requestAnimationFrame(()=>document.title='smooth-long '+all()+' '+Date.now())</script>";
fn browser() -> Option<Opened> {
    page("<!doctype html><meta charset=utf-8><title>smooth-page</title><body style='font:16px sans-serif'>\
        <textarea autofocus aria-label=area rows=4 cols=50></textarea><div aria-label=free role=textbox aria-multiline=true contenteditable style='border:1px solid;min-height:60px;white-space:pre-wrap'></div>\
        <input aria-label=line size=70><input aria-label=secret type=password><button aria-label=button>b</button>\
        <p id=clock></p><input aria-label=steady><span id=anew><input aria-label=rebuilt></span><input id=chat aria-label='to Anna'>\
        <script>let n=0;setInterval(()=>{n++;clock.innerHTML='<b>'+n+'</b> '+'x '.repeat(n%9);let s=document.querySelector('[aria-label=steady]');s.className='c'+n;s.style.width=150+n%5+'px';\
        let had=anew.contains(document.activeElement);anew.innerHTML='<input aria-label=rebuilt>';if(had)anew.firstChild.focus();},700);\
        chat.onfocus=()=>setTimeout(()=>chat.setAttribute('aria-label','to Ben'),1800)</script>")
}
fn page(html: &str) -> Option<Opened> {
    let dir = std::env::temp_dir().join(format!("smooth-fields-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let page = dir.join("fields.html");
    std::fs::write(&page, html).ok()?;
    let exe = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let c = Command::new(exe)
        .arg(format!("--user-data-dir={}", dir.join("profile").display()))
        .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-sync", "--disable-background-networking", "--window-size=700,500"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    Some(Opened(Some(c), Some(dir)))
}

#[test]
#[ignore = "takes the keyboard for some seconds"]
fn it_lands() {
    let Some(secs) = std::env::var("SMOOTH_IDLE").ok().and_then(|s| s.parse().ok()) else { return };
    assert!(alone(secs), "somebody is here");
    let (before, at) = (wins::foreground(), pointer());
    let copied = Borrowed::new();
    let mut all = vec![];
    let left_alone = || pointer() == at;
    let line = TEXT.lines().next().unwrap();
    {
        let _p = powershell();
        if let Some(w) = window("smooth-fields") {
            all.push(lands("a plain field of Windows", w, "plain", TEXT));
            all.push(lands("a rich field of Windows", w, "rich", TEXT));
            for f in ["plain", "rich"] {
                all.push(mistaken(f, w, f, 3).is_some_and(|m| m.0 == 0));
            }
            all.push(stays("a password", w, "secret", Stays::Password));
            all.push(stays("one that is only read", w, "fixed", Stays::NoField));
            if left_alone() {
                let _b = browser();
                match window("smooth-page") {
                    Some(b) => {
                        // Nobody has asked this browser for anything yet. It is only written down here how that goes.
                        for how in ["first", "second"] {
                            let (t, since) = (Target::of(b).unwrap(), Instant::now());
                            t.remember();
                            while t.place.get().is_none() {
                                std::thread::sleep(Duration::from_millis(1));
                            }
                            println!("the {how} question to a new browser: known {}, after {} ms", t.was().is_some(), since.elapsed().as_millis());
                            std::thread::sleep(Duration::from_millis(1500));
                        }
                        for (window, other, f) in [(w, b, "plain"), (w, b, "rich"), (b, w, "area"), (b, w, "free"), (b, w, "line"), (b, w, "steady")] {
                            all.push(unknown(f, window, other, f) == Some(0));
                        }
                        all.push(lands("a large field on a page", b, "area", TEXT));
                        all.push(lands("a free one on a page", b, "free", TEXT));
                        all.push(lands("a line on a page", b, "line", line));
                        all.push(stays("a password on a page", b, "secret", Stays::Password));
                        all.push(stays("a button on a page", b, "button", Stays::NoField));
                        // Things move around it, or its own looks change: it is the same.
                        for f in ["area", "free", "line", "steady"] {
                            all.push(mistaken(f, b, f, 4).is_some_and(|m| m.0 == 0));
                        }
                        // A page that throws its field away and makes the same one again. Nobody can tell that from another one.
                        all.push(mistaken("rebuilt", b, "rebuilt", 4).is_some_and(|m| m.0 > 0));
                        // The same field that belongs to somebody else by now, and another field of the same page.
                        for (from, to) in [("to Anna", None), ("steady", Some("line"))] {
                            let t = Target::of(b).unwrap();
                            focus(b, from);
                            t.remember();
                            std::thread::sleep(Duration::from_millis(2200));
                            let to = to.and_then(|n| focus(b, n)).or_else(|| focused(t.whose.pid));
                            let before = to.as_ref().map(content);
                            let said = write(&t, "one", false);
                            std::thread::sleep(Duration::from_millis(200));
                            let nothing = to.as_ref().map(content) == before;
                            let then = write(&t, "one", true);
                            std::thread::sleep(Duration::from_millis(300));
                            let there = to.as_ref().is_some_and(|e| content(e).contains("one"));
                            println!("{from}, then another one: {said:?}, nothing written {nothing}; said once more: {then:?}, written {there}");
                            all.push(said == Err(Stays::Changed) && nothing && then.is_ok() && there);
                        }
                        // The other window is in front now; the text still goes where it was meant to.
                        focus(b, "line");
                        let t = Target::of(w).unwrap();
                        let said = write(&t, "!", false);
                        println!("from another window: {said:?}, in front again: {}", wins::foreground() == w);
                        all.push(wins::foreground() == w);
                    }
                    None => all.push(false),
                }
            }
            let gone = Target::of(w).unwrap();
            drop(_p);
            std::thread::sleep(Duration::from_millis(400));
            let said = write(&gone, "never", true);
            println!("a window that is gone: {said:?}");
            all.push(said == Err(Stays::Elsewhere));
        } else {
            all.push(false);
        }
    }
    if !left_alone() {
        // They have the desktop back, and what was tried until then proves nothing.
        return println!("somebody came back: it was not tried to the end");
    }
    if before != 0 {
        wins::activate(before);
    }
    copied.is_back();
    println!("{} of {}", all.iter().filter(|b| **b).count(), all.len());
    assert!(all.iter().all(|b| *b));
}

/// The settings of Windows are made of WinUI. Their search is only typed into, and the window closed again.
#[test]
#[ignore = "takes the keyboard for some seconds"]
fn it_lands_in_winui() {
    let Some(secs) = std::env::var("SMOOTH_IDLE").ok().and_then(|s| s.parse().ok()) else { return };
    assert!(alone(secs), "somebody is here");
    // One that is there already belongs to somebody, and would only be led to another page.
    let there = Command::new("tasklist").args(["/FI", "IMAGENAME eq SystemSettings.exe"]).output().unwrap();
    if String::from_utf8_lossy(&there.stdout).contains("SystemSettings") {
        return println!("the settings of Windows are open already: nothing was tried");
    }
    let old = wins::all();
    let frames = |h: &isize| wins::class(hwnd(*h)) == "ApplicationFrameWindow" && wins::size(*h).0 > 50.0;
    let _ = Command::new("explorer").arg("ms-settings:about").status();
    let end = Instant::now() + Duration::from_secs(12);
    let w = loop {
        let new = wins::all().into_iter().filter(|h| !old.contains(h)).map(|h| h.0 as isize).find(frames);
        if new.is_some() || Instant::now() > end {
            break new;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let w = w.expect("no window of its own came");
    std::thread::sleep(Duration::from_millis(2500));
    wins::activate(w);
    std::thread::sleep(Duration::from_millis(300));
    let good = lands("the search of the settings", w, "TextBox", TEXT.lines().next().unwrap());
    wins::close(w);
    assert!(good);
}

/// Only into a window of this test.
fn chord(window: isize, k: VIRTUAL_KEY) {
    if wins::foreground() != window {
        return;
    }
    let key = |k, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
    let all = [key(VK_CONTROL, false), key(k, false), key(k, true), key(VK_CONTROL, true)];
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}
/// From "Write" until all of it is there, for as many letters: the new way, then one Ctrl+Z, and over a selection. The old way comes
/// last: its keys still arrive long after, and would get into everything else. A page says itself when it shows it, its title comes late.
#[test]
#[ignore = "takes the keyboard for some seconds"]
fn it_comes_at_once() {
    let Some(secs) = std::env::var("SMOOTH_IDLE").ok().and_then(|s| s.parse().ok()) else { return };
    assert!(alone(secs), "somebody is here");
    let (before, at) = (wins::foreground(), pointer());
    let copied = Borrowed::new();
    let mut good = true;
    {
        let (_p, _b) = (powershell(), page(LONG));
        let (Some(w), Some(b)) = (window("smooth-fields"), window("smooth-long")) else { panic!("no windows") };
        for (window, name) in [(w, "plain"), (w, "rich"), (b, "area"), (b, "free"), (b, "editor")] {
            if std::env::var("SMOOTH_FIELD").is_ok_and(|f| f != name) {
                continue;
            }
            let e = focus(window, name).unwrap();
            let own = unsafe { e.CurrentNativeWindowHandle() }.unwrap_or_default();
            let long = || match window == b {
                true => wins::title(b).split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0),
                false => unsafe { SendMessageW(own, WM_GETTEXTLENGTH, None, None).0 as usize },
            };
            let reaches = |n: usize, since: Instant, most: u64| {
                let begun = std::time::SystemTime::now() - since.elapsed();
                while long() != n && since.elapsed() < Duration::from_secs(most) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let seen = since.elapsed().as_millis();
                let begun = begun.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
                let shown = wins::title(b).split(' ').nth(2).and_then(|t| t.parse::<u128>().ok()).map(|t| t.saturating_sub(begun));
                (long() == n).then_some(if window == b { shown.unwrap_or(seen) } else { seen })
            };
            let once = |n: usize, old: bool| {
                let text: String = "Un été à Łódź, ça va. ".chars().cycle().take(n - 1).chain(['.']).collect();
                TYPES.store(old, SeqCst);
                let (t, had, since) = (Target::of(window).unwrap(), long(), Instant::now());
                let said = write(&t, &text, true);
                let told = since.elapsed().as_millis();
                let there = reaches(had + n, since, if old { 30 } else { 4 });
                TYPES.store(false, SeqCst);
                std::thread::sleep(Duration::from_millis(300));
                let ms = there.map_or(format!("only {}", long() as i64 - had as i64), |ms| format!("{ms} ms"));
                (said.is_ok() && there.is_some(), format!(" {n}: {ms} (told after {told})"))
            };
            let mut line = format!("{name}: new");
            for n in [50, 500, 2000, 10_000] {
                if pointer() != at {
                    return println!("somebody came back: it was not tried to the end");
                }
                let (ok, said) = once(n, false);
                good &= ok;
                line += &said;
            }
            println!("{line}");
            let had = long();
            let _ = write(&Target::of(window).unwrap(), "One more sentence.", true);
            let came = reaches(had + 18, Instant::now(), 2).is_some();
            std::thread::sleep(Duration::from_millis(200));
            chord(window, VK_Z);
            let undone = reaches(had, Instant::now(), 2).is_some();
            println!("{name}: {had} before, came {came}, {} after one Ctrl+Z", long());
            if name == "plain" {
                // A field of WinForms with several lines doesn't know Ctrl+A.
                unsafe { SendMessageW(own, windows::Win32::UI::Controls::EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
            } else {
                chord(window, VK_A);
            }
            std::thread::sleep(Duration::from_millis(200));
            let _ = write(&Target::of(window).unwrap(), "Instead.", true);
            std::thread::sleep(Duration::from_millis(400));
            let instead = content(&e).trim_end() == "Instead.";
            println!("{name}: undone with one Ctrl+Z {}, over a selection {instead}", came && undone);
            good &= came && undone && instead;
            let mut line = format!("{name}: old");
            for n in [50, 500, 2000] {
                if pointer() != at {
                    return println!("somebody came back: it was not tried to the end");
                }
                line += &once(n, true).1;
            }
            println!("{line}");
        }
    }
    if before != 0 && pointer() == at {
        wins::activate(before);
    }
    copied.is_back();
    assert!(good);
}
