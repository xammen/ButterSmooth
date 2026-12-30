// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Closing a program with all its processes. `core/closing.rs` decides which; here Windows is asked, and told.
//!
//! A handle keeps the number of its process from being given out again. So everything is done with the handle the
//! process was checked through, and it stays open until that is over.
use crate::util::{hwnd, text};
use crate::wins;
use smooth_core::closing::{family, refusal, Facts, Here, Id, Program, Running, Seen, Why};
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;

struct Process {
    id: Id,
    h: HANDLE,
    /// Whether the handle is good for ending it, and not only for looking at it.
    may_end: bool,
}
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
        }
    }
}
impl Process {
    /// With the right to end it, if that is given.
    fn open(pid: u32, to_end: bool) -> Option<Process> {
        let look = PROCESS_QUERY_LIMITED_INFORMATION;
        let end = to_end.then(|| unsafe { OpenProcess(look | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) }.ok()).flatten();
        let h = end.or_else(|| unsafe { OpenProcess(look, false, pid) }.ok())?;
        let mut p = Process { id: Id { pid, created: 0 }, h, may_end: end.is_some() };
        let (mut a, mut b, mut c, mut d) = Default::default();
        unsafe { GetProcessTimes(h, &mut a, &mut b, &mut c, &mut d) }.ok()?;
        p.id.created = (a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64;
        Some(p)
    }
    fn path(&self) -> String {
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = unsafe { QueryFullProcessImageNameW(self.h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) };
        r.map_or(String::new(), |_| String::from_utf16_lossy(&b[..n as usize]))
    }
    /// The user it runs for, and whether as administrator.
    fn token(&self) -> Option<(Vec<u8>, bool)> {
        unsafe {
            let mut t = HANDLE::default();
            OpenProcessToken(self.h, TOKEN_QUERY, &mut t).ok()?;
            let (mut up, mut n) = (TOKEN_ELEVATION::default(), 0);
            // Enough for the longest name of a user, and aligned for the pointer in front of it.
            let mut b = [0u64; 32];
            let ok = GetTokenInformation(t, TokenElevation, Some(&mut up as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n)
                .and_then(|_| GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n));
            let _ = CloseHandle(t);
            ok.ok()?;
            let sid = (*(b.as_ptr() as *const TOKEN_USER)).User.Sid;
            Some((std::slice::from_raw_parts(sid.0 as *const u8, GetLengthSid(sid) as usize).to_vec(), up.TokenIsElevated != 0))
        }
    }
    fn memory(&self) -> u64 {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        unsafe { GetProcessMemoryInfo(self.h, &mut c as *mut _ as _, n) }.map_or(0, |_| c.PrivateUsage as u64)
    }
    fn alive(&self) -> bool {
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.h, &mut code) }.is_err() || code == STILL_ACTIVE.0 as u32
    }
    fn refusal(&self) -> Option<Why> {
        static ME: OnceLock<(Here, Option<Vec<u8>>)> = OnceLock::new();
        let (here, me) = ME.get_or_init(|| {
            let own = Process::open(std::process::id(), false);
            let token = own.as_ref().and_then(Process::token);
            let mut b = [0u16; 512];
            unsafe { GetWindowsDirectoryW(Some(&mut b)) };
            let path = own.map_or(String::new(), |p| p.path());
            (Here { path, session: session(std::process::id()), elevated: token.as_ref().is_some_and(|t| t.1), windows: text(&b), shell: 0 }, token.map(|t| t.0))
        });
        // The desktop may have been started again.
        let here = Here { shell: wins::pid(unsafe { GetShellWindow() }), ..here.clone() };
        let token = self.token();
        let (mut critical, mut guard) = (BOOL(0), PROCESS_PROTECTION_LEVEL_INFORMATION::default());
        let asked = unsafe { IsProcessCritical(self.h, &mut critical) };
        let told = unsafe { GetProcessInformation(self.h, ProcessProtectionLevelInfo, &mut guard as *mut _ as _, size_of_val(&guard) as u32) };
        let facts = Facts {
            pid: self.id.pid,
            path: self.path(),
            session: session(self.id.pid),
            ours: token.as_ref().zip(me.as_ref()).map(|(t, m)| t.0 == *m),
            elevated: token.map(|t| t.1),
            critical: asked.ok().map(|_| critical.as_bool()),
            protected: told.ok().map(|_| guard.ProtectionLevel != PROTECTION_LEVEL_NONE),
            may_end: self.may_end,
        };
        refusal(&facts, &here)
    }
}
fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    unsafe { ProcessIdToSessionId(pid, &mut s) }.ok().map(|_| s)
}

/// Why a process has to be left alone, if it does.
pub fn left_alone(id: Id) -> Option<Why> {
    match Process::open(id.pid, true) {
        Some(p) if p.id == id => p.refusal(),
        _ => Some(Why::Unknown),
    }
}

/// The processes that belong to `p` now, the oldest first.
fn members(p: &Program, to_end: bool) -> Vec<Process> {
    let name = p.exe.rsplit('\\').next().unwrap_or(&p.exe);
    let mut found: Vec<(Running, Process)> = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![] };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let known = p.ids.iter().any(|i| i.pid == e.th32ProcessID);
            if known || text(&e.szExeFile).eq_ignore_ascii_case(name) {
                if let Some(q) = Process::open(e.th32ProcessID, to_end).filter(Process::alive) {
                    found.push((Running { id: q.id, parent: e.th32ParentProcessID, exe: q.path() }, q));
                }
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    let all: Vec<Running> = found.iter().map(|f| f.0.clone()).collect();
    let ours = family(&p.ids, &p.exe, &all);
    let mut out: Vec<Process> = found.into_iter().map(|f| f.1).filter(|q| ours.contains(&q.id)).collect();
    out.sort_by_key(|q| q.id);
    out
}
fn windows(of: &[Process]) -> Vec<isize> {
    let pids: Vec<u32> = of.iter().map(|q| q.id.pid).collect();
    wins::of_processes(&pids)
}

/// Ask a program to close, as the cross of each of its windows does. What it takes now, and one of its windows if it has any.
pub fn ask(p: &Program) -> std::result::Result<(u64, isize), Why> {
    let all = members(p, true);
    if let Some(w) = all.iter().find_map(Process::refusal) {
        return Err(w);
    }
    let list = windows(&all);
    // One that waits for its own dialog cannot close before that is answered.
    list.iter().filter(|h| unsafe { IsWindowEnabled(hwnd(**h)) }.as_bool()).for_each(|h| _ = wins::close(*h));
    Ok((all.iter().map(Process::memory).sum(), list.first().copied().unwrap_or(0)))
}
/// What has become of it.
pub fn look(p: &Program) -> Seen {
    let all = members(p, false);
    let list = windows(&all);
    let waits = |h: &&isize| !unsafe { IsWindowEnabled(hwnd(**h)) }.as_bool();
    let asks = list.iter().find(waits);
    Seen { alive: all.len(), window: asks.or(list.first()).copied().unwrap_or(0), asks: asks.is_some(), hung: list.iter().any(|h| wins::hung(*h)) }
}
/// End it by force, and nothing but it. Everything is checked before the first process ends.
pub fn end(p: &Program) -> bool {
    let all = members(p, true);
    if all.iter().any(|q| q.refusal().is_some()) {
        return false;
    }
    // Every one of them, even if one before it could not be ended.
    let ended: Vec<bool> = all.iter().map(|q| unsafe { TerminateProcess(q.h, 1) }.is_ok()).collect();
    let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    all.iter().zip(ended).all(|(q, ok)| {
        let left = until.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        // One may have gone together with the one before it.
        unsafe { WaitForSingleObject(q.h, if ok { left } else { 200 }) == WAIT_OBJECT_0 }
    })
}
