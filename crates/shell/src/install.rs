//! Everything written outside the data folder: starting with Windows, the installed copy, and
//! the connection to Claude Code. All of it belongs to the current user and can be undone.
use crate::win::{self, call, Call};
use smooth_core::i18n::tr;
use smooth_core::store::write_atomic;
use smooth_core::NAME;
use smooth_platform::package::{self, Starts};
use smooth_platform::{apps, taskbar, util};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use windows::core::{Error, HSTRING};
use windows::Win32::Foundation::{SetHandleInformation, E_FAIL, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = windows::core::Result<()>;

pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
pub const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ButterSmooth";

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
pub fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

pub fn startup_target(command: &str) -> Option<&Path> {
    let path = command.strip_prefix('"')?.strip_suffix('"')?;
    let target = Path::new(path);
    (target.is_absolute() && !path.contains('"') && target.extension()?.eq_ignore_ascii_case("exe")).then_some(target)
}

/// Whether an entry is one that this program has written: nothing but the file, and that is a version of it. One that is gone is known by
/// its name, as a browser may have changed it: `ButterSmooth (1).exe`. Whatever else stands there somebody has written themselves.
pub fn is_ours(command: &str) -> bool {
    let Some(target) = startup_target(command) else { return false };
    if target.is_file() {
        return smooth_platform::before::ours(target);
    }
    let name = target.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let more = name.strip_prefix("buttersmooth").map(str::trim);
    let number = |m: &str| m.strip_prefix('(').and_then(|m| m.strip_suffix(')')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    more.is_some_and(|m| m.is_empty() || number(m))
}
/// Lead our own entry to where the program is now, if there is one. Whether it is switched on is not for us to say.
pub fn leads_to(root: HKEY, to: &Path) -> Done {
    match util::reg_text(root, RUN, NAME).is_some_and(|c| is_ours(&c)) {
        true => util::reg_set_text(root, RUN, NAME, &format!("\"{}\"", to.display())),
        false => Ok(()),
    }
}
/// Somebody has switched it off in Task Manager.
pub fn switched_off(root: HKEY, name: &str) -> bool {
    util::reg_bytes(root, APPROVED, name).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0))
}
pub fn autostart() -> bool {
    starts().map_or_else(with_windows, |s| s.on())
}
/// Somebody has switched this program off there. A copy with a borrowed folder has nothing to do with that.
pub fn is_switched_off() -> bool {
    !borrowed() && switched_off(HKEY_CURRENT_USER, NAME)
}
/// Nobody has said there how it is to be, neither with that switch nor with a command of their own. Only then may it begin unasked.
pub fn undecided(root: HKEY) -> bool {
    !switched_off(root, NAME) && util::reg_text(root, RUN, NAME).is_none_or(|c| is_ours(&c))
}
/// What Windows says about the package. `None` outside of one. Waits for Windows, so not for the interface.
pub fn starts() -> Option<Starts> {
    package::inside().then(package::starts)
}
/// Whether the version that is a file like any other starts with Windows.
pub fn with_windows() -> bool {
    !switched_off(HKEY_CURRENT_USER, NAME) && util::reg_text(HKEY_CURRENT_USER, RUN, NAME).is_some_and(|command| startup_target(&command).is_none_or(Path::is_file))
}
/// Whether this copy only has its data folder for now, from who started it. Windows would start it without, in the place of the one
/// that is really used, so it stays away from that.
pub fn borrowed() -> bool {
    const ALL: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    let kept = |root, path| util::reg_text(root, path, "SMOOTH_HOME").is_some();
    util::guest() || std::env::var_os("SMOOTH_HOME").is_some() && !kept(HKEY_CURRENT_USER, "Environment") && !kept(HKEY_LOCAL_MACHINE, ALL)
}
pub fn set_autostart(on: bool) -> Done {
    if borrowed() {
        return Err(wrong(tr("This copy runs with a data folder of its own")));
    }
    start_with_windows(HKEY_CURRENT_USER, on.then(installed).as_deref())
}
/// Only the installed copy is ever written there. A download is moved or cleared away one day, and Windows says nothing about it.
pub fn start_with_windows(root: HKEY, on: Option<&Path>) -> Done {
    if let Some(to) = on {
        if !to.is_file() {
            return Err(wrong(tr("Once ButterSmooth is installed")));
        }
        util::reg_delete(root, APPROVED, NAME);
        return util::reg_set_text(root, RUN, NAME, &format!("\"{}\"", to.display()));
    }
    util::reg_delete(root, APPROVED, NAME);
    util::reg_delete(root, RUN, NAME);
    Ok(())
}
/// Before the program goes: only its own entry goes with it, and not a command that somebody has put in its place.
pub fn starts_no_more(root: HKEY) -> Done {
    match util::reg_text(root, RUN, NAME).is_none_or(|c| is_ours(&c)) {
        true => start_with_windows(root, None),
        false => Ok(()),
    }
}

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
/// Where a guest may install itself, to try that out: `SMOOTH_PROGRAMS`. The shortcut then lies there too.
fn trial() -> Option<PathBuf> {
    std::env::var_os("SMOOTH_PROGRAMS").filter(|_| util::guest()).map(PathBuf::from)
}
fn home() -> PathBuf {
    trial().unwrap_or_else(|| folder("LOCALAPPDATA", r"Programs\ButterSmooth"))
}
pub fn shortcut() -> PathBuf {
    if let Some(t) = trial() {
        return t.join("ButterSmooth.lnk");
    }
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\ButterSmooth.lnk")
}
/// The program once it is installed.
pub fn installed() -> PathBuf {
    home().join("ButterSmooth.exe")
}

/// Ask the running copy to leave, and wait until its file is free.
fn stop(file: &Path) -> Done {
    call(Call::Quit);
    for _ in 0..60 {
        if !file.exists() || std::fs::OpenOptions::new().write(true).open(file).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(wrong(tr("ButterSmooth is still running")))
}

/// Nobody is there to read or to answer: `winget` and Chocolatey say so.
pub const QUIET: &str = "--quiet";
/// With `--uninstall --quiet`: the settings, notes and lists go as well. Without it they stay, as nobody was asked.
pub const WITH_DATA: &str = "--with-data";

/// Copy this program to the user's programs, with a shortcut and an entry in Installed apps. `quiet`: no bar comes up that was not
/// there, and only the installed one is followed by the new one.
pub fn install(quiet: bool) -> Done {
    if util::guest() {
        return Err(wrong(tr("This copy runs with a data folder of its own")));
    }
    let (from, to) = (exe(), installed());
    let running = win::other();
    let from_there = |(_, pid): (isize, u32)| util::process_path(pid).is_some_and(|p| same(Path::new(&p), &to));
    if quiet {
        let follow = from != to && running.is_some_and(from_there);
        settle(&from, &to)?;
        if follow {
            keep_to_ourselves(&[STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|h| unsafe { GetStdHandle(h) }.unwrap_or_default()));
            crate::update::successor(&to, &[]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(wrong)?;
        }
        return Ok(());
    }
    // One that runs from there has to let go of its file. Any other one can go on until the new one is there.
    if from != to && running.is_none_or(from_there) {
        stop(&to)?;
    }
    settle(&from, &to)?;
    if from != to {
        if win::other().is_some() { crate::update::take_over(&to, &[]) } else { Command::new(&to).spawn() }.map_err(wrong)?;
    }
    Ok(())
}
/// Whoever reads what we say waits until nobody is left who could say more, and the bar stays for days.
fn keep_to_ourselves(handles: &[HANDLE]) {
    for h in handles.iter().filter(|h| !h.is_invalid()) {
        let _ = unsafe { SetHandleInformation(*h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
    }
}
/// Whether the version beside the package is still installed. Only Windows can remove it.
pub fn neighbour() -> bool {
    package::inside() && !borrowed() && installed().is_file()
}
/// Whether the settings offer to install: this copy runs from wherever it was downloaded to.
pub fn offered() -> bool {
    !package::inside() && (!borrowed() || trial().is_some()) && !same(&exe(), &installed())
}
/// The same, and none is installed either: there is nothing that could start with Windows.
pub fn adrift() -> bool {
    offered() && !installed().is_file()
}
fn same(a: &Path, b: &Path) -> bool {
    a == b || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b))
}
/// The same from the copy that runs: the installed one takes over from it, so the bar stays where it is. Comes back only if that
/// did not work, and then this copy goes on.
pub fn install_from_within() -> Error {
    let go = || -> Done {
        let (from, to) = (exe(), installed());
        settle(&from, &to)?;
        crate::update::take_over(&to, &[]).and_then(|mut p| p.wait()).map_err(wrong)?;
        Ok(())
    };
    go().err().unwrap_or_else(|| wrong(tr("The new version did not start, so this one stays")))
}
/// The copy, and all that Windows and others know about where it is.
pub fn settle(from: &Path, to: &Path) -> Done {
    // Shortcuts are written by a COM object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    if from != to {
        std::fs::create_dir_all(home()).map_err(wrong)?;
        crate::update::place(from, to).map_err(wrong)?;
    }
    let path = to.to_string_lossy();
    apps::write_link(&shortcut(), &path, "", tr("A shell for Windows 11"))?;
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    for (k, v) in
        [("DisplayName", NAME), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", env!("CARGO_PKG_AUTHORS")), ("DisplayIcon", &path), ("InstallLocation", &home().to_string_lossy())]
    {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    for (k, v) in ways_out(&path) {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, &v)?;
    }
    for (k, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    if from != to {
        // From now on Windows starts the installed copy, not the downloaded one.
        leads_to(HKEY_CURRENT_USER, to)?;
        // And so does a browser with our extension.
        smooth_platform::tube::moved(from, to).map_err(wrong)?;
    }
    Ok(())
}

/// What Windows calls to remove it, and what a package manager does.
fn ways_out(path: &str) -> [(&'static str, String); 2] {
    [("UninstallString", format!("\"{path}\" --uninstall")), ("QuietUninstallString", format!("\"{path}\" --uninstall {QUIET}"))]
}

/// After an update: *Installed apps* in Windows should show the name and the version that are there now.
pub fn refresh() {
    let to = installed();
    if exe() != to || util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion").is_none() {
        return;
    }
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayName", NAME);
    let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    let _ = util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, "EstimatedSize", size);
    // 0.1.0 did not know the second one.
    for (k, v) in ways_out(&to.to_string_lossy()) {
        let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, &v);
    }
}

/// Undo all of it. Settings and lists are deleted only when the user says so. `quiet`: nothing is asked, and `with_data` says it.
pub fn uninstall(quiet: bool, with_data: bool) -> Done {
    if util::guest() {
        return Err(wrong(tr("This copy runs with a data folder of its own")));
    }
    let ask = |text: &str, kind, unasked| match quiet {
        true => unasked,
        false => unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(NAME), kind | MB_SETFOREGROUND) },
    };
    if ask(tr("Remove ButterSmooth from this computer?"), MB_YESNO | MB_ICONQUESTION, IDYES) != IDYES {
        return Ok(());
    }
    let to = installed();
    if !win::original() {
        // What it still has to write down must not come back after it was deleted.
        if let Some(pid) = call(Call::Quit) {
            crate::guard::ended(pid, Duration::from_secs(10));
        }
    }
    std::thread::sleep(Duration::from_millis(1500));
    taskbar::restore();
    if claude_undo().is_ok() {
        // Both were only there to give the status line back.
        for f in [earlier_line(), before_us(&claude_settings())] {
            let _ = std::fs::remove_file(f);
        }
    }
    crate::moving::entries();
    crate::moving::rest();
    crate::tube::undo();
    starts_no_more(HKEY_CURRENT_USER)?;
    let _ = std::fs::remove_file(shortcut());
    crate::update::clean_beside(&to);
    let _ = std::fs::remove_file(crate::guard::own_name());
    util::reg_delete_tree(HKEY_CURRENT_USER, REMOVE);
    // A folder chosen by a variable may hold more than our files.
    let ours = std::env::var_os("SMOOTH_HOME").is_none() && util::data_dir().exists();
    if ours && ask(tr("Delete your settings, notes and lists too?"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2, if with_data { IDYES } else { IDNO }) == IDYES {
        crate::moving::forget_earlier_data();
        let _ = std::fs::remove_dir_all(util::data_dir());
    } else if ours {
        smooth_core::store::forget(&util::data_dir());
    }
    ask(tr("ButterSmooth has been removed."), MB_OK | MB_ICONINFORMATION, IDOK);
    let away = [folder("LOCALAPPDATA", "Temp"), std::env::temp_dir()];
    // The name of the guard is one more name of the same file, so it may not be deleted either while we run.
    let guard = crate::guard::own_name();
    if guard.exists() {
        vanish(&guard, &util::data_dir(), &away);
    }
    if exe() == to {
        vanish(&to, &home(), &away);
    } else {
        let _ = std::fs::remove_file(&to);
        let _ = std::fs::remove_dir(home());
    }
    Ok(())
}

/// A program that runs cannot delete itself, but it can be moved: it goes to where Windows clears up from time to time, and its folder at
/// once if nothing else is in it. No command does that for it: a line of ours in a shell would find other programs than those meant.
fn vanish(exe: &Path, home: &Path, to: &[PathBuf]) -> bool {
    let name = format!("{}-removed-{}.exe", exe.file_stem().unwrap_or_default().to_string_lossy(), std::process::id());
    let gone = to.iter().any(|d| d.is_dir() && std::fs::rename(exe, d.join(&name)).is_ok());
    let _ = std::fs::remove_dir(home);
    gone
}

/// Say what went wrong, in a window if somebody is there to close it.
pub fn failed(e: &Error, quiet: bool) {
    if quiet || std::env::var_os("SMOOTH_TEST").is_some() {
        return eprintln!("{e}");
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(e.message()), &HSTRING::from(NAME), MB_OK | MB_ICONERROR);
    }
}

// Claude Code tells its status line command how much of the limits is used. Being that command
// is the documented way to know, and needs no access to the user's account.

const FLAG: &str = "--claude-statusline";

fn claude_settings() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| folder("USERPROFILE", ".claude")).join("settings.json")
}
/// How the settings of Claude Code were before ButterSmooth first changed them.
fn before_us(settings: &Path) -> PathBuf {
    settings.with_extension("json.before-buttersmooth")
}
/// The status line the user had before, which keeps working.
fn earlier_line() -> PathBuf {
    util::data_dir().join("claude-line.txt")
}
fn read_settings() -> Result<serde_json::Map<String, serde_json::Value>, String> {
    if util::guest() {
        return Ok(Default::default());
    }
    let p = claude_settings();
    match std::fs::read_to_string(&p) {
        Ok(t) if t.trim().is_empty() => Ok(Default::default()),
        Ok(t) => match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
            Ok(serde_json::Value::Object(m)) => Ok(m),
            // Better not to touch a file we do not understand.
            _ => Err(format!("{}{}{}", tr("This file cannot be read"), smooth_core::i18n::colon(), p.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn write_settings(m: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    if util::guest() {
        return Err(tr("This copy runs with a data folder of its own").into());
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?;
    write_atomic(&claude_settings(), (text + "\n").as_bytes()).map_err(|e| e.to_string())
}
fn line_of(m: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    m.get("statusLine")?.get("command")?.as_str()
}
/// Connected, and to a copy of ButterSmooth that is still there: whoever moves or deletes it can connect again.
pub fn claude_ready() -> bool {
    read_settings().is_ok_and(|m| line_of(&m).is_some_and(|l| l.contains(FLAG) && copy(l).is_none_or(there)))
}
/// The name under which a package can be started is no file that anybody could open.
fn there(p: &Path) -> bool {
    p.is_file() || p.ends_with(r"WindowsApps\ButterSmooth.exe") && p.symlink_metadata().is_ok()
}
/// What Claude Code is to run. Windows lets others start a package only by that name, and somebody can switch it off.
fn own_name() -> Result<String, String> {
    let Some(alias) = package::alias() else { return Ok(util::short_path(&exe())) };
    if alias.symlink_metadata().is_err() {
        return Err(tr("Windows does not let other apps start ButterSmooth. Search for “app execution aliases” in the Windows settings, and switch ButterSmooth on there.").into());
    }
    Ok(match (alias.parent(), alias.file_name()) {
        (Some(d), Some(f)) => Path::new(&util::short_path(d)).join(f).to_string_lossy().into_owned(),
        _ => alias.to_string_lossy().into_owned(),
    })
}
/// Which copy of ButterSmooth a status line runs. `None` if that is not plain to see: whoever has put a command of their own around it knows better.
pub fn copy(line: &str) -> Option<&Path> {
    let before = line.split_once(FLAG)?.0.trim();
    let p = before.strip_prefix('"').and_then(|p| p.strip_suffix('"')).unwrap_or(before);
    (Path::new(p).is_absolute() && !p.contains('"') && p.matches(':').count() == 1).then_some(Path::new(p))
}
/// The status line led to the version beside the package, and somebody has said that all of it is to come here.
pub fn claude_comes() {
    if read_settings().is_ok_and(|m| line_of(&m).and_then(copy).is_some_and(|p| same(p, &installed()))) {
        let _ = claude_setup();
    }
}
/// The package goes, and with it what the status line runs.
pub fn claude_goes() {
    let ours = |l: &str| l.contains(FLAG) && copy(l).is_none_or(|p| p.ends_with(r"WindowsApps\ButterSmooth.exe"));
    if read_settings().is_ok_and(|m| line_of(&m).is_some_and(ours)) {
        let _ = claude_undo();
    }
}
/// Lead the status line here if it runs a version of ours from before 0.1.0.
pub fn claude_follows() {
    let there = |m: &serde_json::Map<String, serde_json::Value>| line_of(m).and_then(copy).is_some_and(|p| !same(p, &exe()) && old_name(p) && smooth_platform::before::ours(p));
    if !read_settings().is_ok_and(|m| there(&m)) {
        return;
    }
    let p = claude_settings();
    let was = p.with_extension("json.before-smooth");
    if was.is_file() && !before_us(&p).exists() {
        let _ = std::fs::rename(was, before_us(&p));
    }
    let _ = claude_setup();
}
/// The file as it was called until 0.1.0, also as Windows shortens it.
pub fn old_name(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("smooth"))
}
/// Called only when the user asks for it.
pub fn claude_setup() -> Result<(), String> {
    if util::guest() {
        return Err(tr("This copy runs with a data folder of its own").into());
    }
    let own = own_name()?;
    let mut m = read_settings()?;
    let p = claude_settings();
    if !p.parent().is_some_and(|d| d.is_dir()) {
        return Err(tr("Claude Code was not found on this computer").into());
    }
    match line_of(&m) {
        Some(c) if c.contains(FLAG) => {}
        Some(c) => write_atomic(&earlier_line(), c.as_bytes()).map_err(|e| e.to_string())?,
        None => {
            let _ = std::fs::remove_file(earlier_line());
        }
    }
    let copy = before_us(&p);
    if p.exists() && !copy.exists() {
        std::fs::copy(&p, &copy).map_err(|e| e.to_string())?;
    }
    // Runs in whatever shell Claude Code uses: forward slashes work in all of them.
    let path = own.replace('\\', "/");
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    let mut line = m.get("statusLine").and_then(|l| l.as_object()).cloned().unwrap_or_default();
    line.insert("type".into(), "command".into());
    line.insert("command".into(), format!("{path} {FLAG}").into());
    m.insert("statusLine".into(), line.into());
    write_settings(m)
}
/// Give the user their own status line back, and forget what Claude Code told.
pub fn claude_undo() -> Result<(), String> {
    let _ = std::fs::remove_file(crate::jobs::claude_file());
    let mut m = read_settings()?;
    if !line_of(&m).is_some_and(|c| c.contains(FLAG)) {
        return Ok(());
    }
    match std::fs::read_to_string(earlier_line()) {
        Ok(c) => m["statusLine"]["command"] = c.into(),
        Err(_) => {
            m.shift_remove("statusLine");
        }
    }
    write_settings(m)
}

/// Windows would look in its own folder first and find the `bash` of its Linux subsystem there.
fn git_bash() -> Option<PathBuf> {
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
    let path = std::env::var_os("PATH")?;
    let told = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
    let found = std::env::split_paths(&path).filter(|d| {
        let d = d.to_string_lossy().to_lowercase();
        !d.starts_with(&windows) && !d.contains("windowsapps")
    });
    told.into_iter().chain(found.map(|d| d.join("bash.exe"))).find(|p| p.is_file())
}

/// The status line itself: remember the limits, then print what the user's own line prints.
pub fn claude_line() {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    let plan = smooth_core::usage::claude(&json, util::now());
    if plan.is_some() {
        let _ = write_atomic(&crate::jobs::claude_file(), json.as_bytes());
    }
    if let Ok(line) = std::fs::read_to_string(earlier_line()) {
        let bash = (std::env::var_os("MSYSTEM").is_some() || std::env::var_os("SHELL").is_some()).then(git_bash).flatten();
        let args = if bash.is_some() { &["-c"][..] } else { &["-NoProfile", "-Command"][..] };
        let mut c = Command::new(bash.or_else(|| util::of_windows("powershell.exe")).unwrap_or("powershell.exe".into()));
        c.args(args).arg(line).stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
        if let Ok(mut p) = c.spawn() {
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(json.as_bytes());
            }
            let _ = p.wait();
            return;
        }
    }
    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let ai = smooth_core::config::Config::load(&crate::app::file("config.toml")).ai;
    let left = if ai.count == smooth_core::config::Count::Left { " left" } else { "" };
    let mut out = v.pointer("/model/display_name").and_then(|m| m.as_str()).unwrap_or("Claude").to_string();
    for w in plan.iter().flat_map(|p| &p.windows) {
        out += &format!(" · {} {:.0}%{left}", if w.length < 86400 { "5h" } else { "7d" }, ai.shown(w.used / 100.0) * 100.0);
    }
    println!("{out}");
}

#[cfg(test)]
mod live;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_runs_leaves_its_folder() {
        let base = std::env::temp_dir().join(format!("buttersmooth-vanish-{}", std::process::id()));
        let (home, temp) = (base.join("100% & more"), base.join("temp"));
        let _ = std::fs::remove_dir_all(&base);
        [&home, &temp].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        let exe = home.join("ButterSmooth.exe");
        std::fs::copy(util::of_windows("ping.exe").unwrap(), &exe).unwrap();
        let mut p = Command::new(&exe).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().unwrap();
        assert!(std::fs::remove_file(&exe).is_err(), "it runs");
        assert!(vanish(&exe, &home, &[base.join("nowhere"), temp.clone()]));
        assert!(!home.exists() && std::fs::read_dir(&temp).unwrap().count() == 1);
        p.kill().unwrap();
        let _ = p.wait();
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn windows_knows_how_to_remove_it_without_a_question() {
        let [asks, quiet] = ways_out(r"C:\Users\Me & You\ButterSmooth.exe");
        assert_eq!(asks, ("UninstallString", r#""C:\Users\Me & You\ButterSmooth.exe" --uninstall"#.into()));
        assert_eq!(quiet, ("QuietUninstallString", r#""C:\Users\Me & You\ButterSmooth.exe" --uninstall --quiet"#.into()));
    }
    #[test]
    fn the_next_bar_does_not_hold_the_output_of_the_installer() {
        use std::os::windows::io::AsRawHandle;
        let (_read, write) = std::io::pipe().unwrap();
        let h = HANDLE(write.as_raw_handle());
        let inherited = || {
            let mut flags = 0;
            unsafe { windows::Win32::Foundation::GetHandleInformation(h, &mut flags) }.unwrap();
            flags & HANDLE_FLAG_INHERIT.0 != 0
        };
        unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }.unwrap();
        assert!(inherited());
        keep_to_ourselves(&[HANDLE::default(), h]);
        assert!(!inherited());
    }
    #[test]
    fn startup_recognises_only_our_quoted_executable() {
        let old = r"C:\Users\Me\Downloads\ButterSmooth (1).exe";
        assert_eq!(startup_target(&format!(r#""{old}""#)), Some(Path::new(old)));
        assert_eq!(startup_target(r#""C:\Apps\ButterSmooth.exe" --try"#), None);
        assert_eq!(startup_target(r#""C:\Apps\Other.exe" "C:\Apps\ButterSmooth.exe""#), None);
        assert_eq!(startup_target(r#""ButterSmooth.exe""#), None);
    }

    #[test]
    fn an_entry_that_is_gone_is_known_by_its_name() {
        let gone = |name: &str| is_ours(&format!(r#""C:\nowhere-{}\{name}""#, std::process::id()));
        for ours in ["ButterSmooth.exe", "buttersmooth.EXE", "ButterSmooth (1).exe", "ButterSmooth(12).exe"] {
            assert!(gone(ours), "{ours}");
        }
        for not in ["Starter.exe", "ButterSmooth starter.exe", "ButterSmoother.exe", "ButterSmooth ().exe", "ButterSmooth (a).exe", "ButterSmooth.cmd"] {
            assert!(!gone(not), "{not}");
        }
        assert!(!is_ours(r#""C:\nowhere\ButterSmooth.exe" --try"#) && !is_ours(r"C:\nowhere\ButterSmooth.exe"));
    }
    #[test]
    fn knows_which_copy_a_status_line_runs() {
        assert_eq!(copy("C:/Apps/ButterSmooth.exe --claude-statusline"), Some(Path::new("C:/Apps/ButterSmooth.exe")));
        assert_eq!(copy("\"C:/My Apps/ButterSmooth.exe\" --claude-statusline"), Some(Path::new("C:/My Apps/ButterSmooth.exe")));
        for own in [
            "bash -c 'C:/Apps/ButterSmooth.exe --claude-statusline | head -1'",
            "& \"C:/Apps/ButterSmooth.exe\" --claude-statusline",
            "C:/wrap.exe C:/Apps/ButterSmooth.exe --claude-statusline",
            "~/ButterSmooth.exe --claude-statusline",
            "ccusage statusline",
        ] {
            assert_eq!(copy(own), None, "{own}");
        }
    }
}
