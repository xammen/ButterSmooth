// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Does the thread of the interface ask another process anything? Whoever is asked may hang, and then every panel and Alt+Tab hang with
//! it. That cannot be seen by reading: one call of Windows asks five services, its neighbour none. So debug builds and tests listen at
//! the few doors every such question leaves through, in this process only: the ports that COM and RPC use, and messages to windows of
//! others. What is found is written into `start.log` once per place, and a test can ask for all of it.
//!
//! Nothing of this is in a release build.
#[cfg(all(debug_assertions, target_arch = "x86_64"))]
pub use real::*;

/// Who answers when it is a part of Windows itself that all programs need: if one of those hangs, so does the whole desktop.
pub const SERVICE: &str = "a service";
/// One place that asks.
#[derive(Clone, Debug)]
pub struct Asked {
    /// The program that has to answer, in small letters, if Windows says.
    pub whom: String,
    /// Which door it left through.
    pub door: &'static str,
    /// Our own functions on the way there, the innermost first, and what of Windows we called.
    pub way: String,
    pub times: u32,
    /// The longest it took, in milliseconds.
    pub longest: f64,
}
#[cfg(not(all(debug_assertions, target_arch = "x86_64")))]
pub fn listen() {}
#[cfg(not(all(debug_assertions, target_arch = "x86_64")))]
pub fn found() -> Vec<Asked> {
    vec![]
}

#[cfg(all(debug_assertions, target_arch = "x86_64"))]
mod real {
    use super::{Asked, SERVICE};
    use std::backtrace::Backtrace;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, MutexGuard, Once, OnceLock};
    use std::time::Instant;
    use windows::core::{s, w, PCSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    windows_core::link!("kernel32.dll" "system" fn RtlCaptureStackBackTrace(skip: u32, n: u32, to: *mut *mut c_void, hash: *mut u32) -> u16);

    /// Eight are more than any of these doors takes, and handing on too many does no harm.
    type Door = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize, usize) -> usize;
    const DOORS: usize = 7;
    static BEHIND: [AtomicUsize; DOORS] = [const { AtomicUsize::new(0) }; DOORS];
    static THREAD: AtomicU32 = AtomicU32::new(0);
    /// What went through, by its stack. Nobody holds this for longer than a moment.
    static SEEN: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);
    struct Seen {
        door: &'static str,
        whom: u32,
        times: u32,
        longest: f64,
        /// Until somebody has looked up the names.
        stack: Option<Backtrace>,
    }
    /// Who had to answer, and the way there.
    static NAMED: Mutex<Option<HashMap<u32, (String, String)>>> = Mutex::new(None);
    static NEWS: OnceLock<Sender<()>> = OnceLock::new();
    thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });

    /// Is this window somebody else's?
    fn foreign(w: usize) -> bool {
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(HWND(w as _), Some(&mut pid)) };
        thread != 0 && pid != unsafe { GetCurrentProcessId() }
    }
    const ASYNC: usize = 0x4000;
    /// Every door has its own function, and this decides whether what goes through is a question.
    fn question(door: usize, a: &[usize; 8]) -> Option<&'static str> {
        match door {
            // Port, flags, what is sent: without that it only listens.
            0 => (a[2] != 0).then_some("port"),
            1 => foreign(a[0]).then_some("message"),
            2 => (a[6] & ASYNC == 0 && foreign(a[0])).then_some("SetWindowPos"),
            3 => foreign(a[0]).then_some("ShowWindow"),
            4 => foreign(a[0]).then_some("SetWindowPlacement"),
            5 => foreign(a[0]).then_some("SetWindowLongPtr"),
            _ => foreign(a[0]).then_some("SetWindowLong"),
        }
    }
    unsafe extern "system" fn through<const N: usize>(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize) -> usize {
        let on: Door = std::mem::transmute(BEHIND[N].load(Relaxed));
        if THREAD.load(Relaxed) != GetCurrentThreadId() || INSIDE.get() {
            return on(a, b, c, d, e, f, g, h);
        }
        let Some(door) = question(N, &[a, b, c, d, e, f, g, h]) else { return on(a, b, c, d, e, f, g, h) };
        let begun = Instant::now();
        let out = on(a, b, c, d, e, f, g, h);
        let took = begun.elapsed().as_secs_f64() * 1000.0;
        // What Windows says about its last error is for whoever has called this.
        let last = windows::Win32::Foundation::GetLastError();
        INSIDE.set(true);
        note(door, took, if N == 0 { server(a) } else { crate::wins::pid(HWND(a as _)) });
        INSIDE.set(false);
        windows::Win32::Foundation::SetLastError(last);
        out
    }
    /// The process at the other end of a port.
    fn server(port: usize) -> u32 {
        windows_core::link!("ntdll.dll" "system" fn NtAlpcQueryInformation(port: usize, class: u32, to: *mut [u32; 2], size: u32, needs: *mut u32) -> i32);
        // AlpcServerSessionInformation: which session, and which process.
        const SERVER: u32 = 12;
        let mut said = [0u32; 2];
        unsafe { NtAlpcQueryInformation(port, SERVER, &mut said, size_of_val(&said) as u32, std::ptr::null_mut()) };
        said[1]
    }
    fn open<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// This is in the middle of a call, and Windows may hold a lock of its own around it. Looking up names waits for the one of all loaded
    /// files, and whoever has that may wait for the first: then nothing went on any more. So only the bare stack is taken here.
    fn note(door: &'static str, took: f64, whom: u32) {
        let (mut frames, mut hash) = ([std::ptr::null_mut(); 60], 0);
        let n = unsafe { RtlCaptureStackBackTrace(2, frames.len() as u32, frames.as_mut_ptr(), &mut hash) };
        debug_assert!(n > 0);
        let mut seen = open(&SEEN);
        let seen = seen.get_or_insert_default();
        if let Some(s) = seen.get_mut(&hash) {
            s.times += 1;
            s.longest = s.longest.max(took);
            return;
        }
        seen.insert(hash, Seen { door, whom, times: 1, longest: took, stack: Some(Backtrace::force_capture()) });
        if let Some(n) = NEWS.get() {
            let _ = n.send(());
        }
    }
    /// Looks up all names that are still missing. Not from within a call.
    fn name_them() {
        // One after the other, so that whoever comes second finds all of them.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = open(&ONE);
        let was = INSIDE.replace(true);
        loop {
            let next = open(&SEEN).iter_mut().flat_map(|s| s.iter_mut()).find_map(|(hash, s)| Some((*hash, s.stack.take()?, s.door, s.whom, s.longest)));
            let Some((hash, stack, door, whom, took)) = next else { break };
            let way = way(&stack.to_string());
            // Those of Windows that belong to nobody who works here do not let themselves be looked at.
            let whom = crate::util::process_path(whom).map_or_else(|| SERVICE.into(), |p| crate::util::file_stem(&p).to_lowercase());
            let mut named = open(&NAMED);
            let named = named.get_or_insert_default();
            // The same place by another way is not worth another line. With `SMOOTH_ASKS` any test that is tried out by hand says it.
            if !named.values().any(|n| n.1 == way) {
                if std::env::var_os("SMOOTH_ASKS").is_some() {
                    eprintln!("asks {whom} by {door}, {took:.1} ms: {way}");
                }
                crate::trace::late(&format!("asked another process on the thread of the interface ({whom}, {door}, {took:.1} ms): {way}"));
            }
            named.insert(hash, (whom, way));
        }
        INSIDE.set(was);
    }
    /// Our functions in a stack, and the last one that is not ours before them.
    fn way(stack: &str) -> String {
        let names = stack.lines().filter_map(|l| l.trim_start().split_once(": ")).filter(|(n, _)| n.parse::<u32>().is_ok()).map(|(_, name)| name.trim());
        let (mut theirs, mut ours) = ("", vec![]);
        for name in names.filter(|n| !["asks::real", "::call_once", "Painter>::inner::<"].iter().any(|no| n.contains(no))) {
            let at = name.trim_start_matches(['<', '&']);
            if at.starts_with("smooth_") || at.starts_with("ButterSmooth") {
                if ours.len() < 6 {
                    ours.push(name);
                }
            } else if ours.is_empty() && !["core::", "std::", "<unknown>"].iter().any(|n| name.starts_with(n)) {
                theirs = name;
            }
        }
        if ours.is_empty() {
            return format!("{theirs} (none of ours)");
        }
        format!("{theirs} < {}", ours.join(" < "))
    }

    /// From now on, for the thread that calls this.
    pub fn listen() {
        static ONCE: Once = Once::new();
        THREAD.store(unsafe { GetCurrentThreadId() }, Relaxed);
        ONCE.call_once(|| unsafe {
            let (tx, rx) = channel();
            let _ = NEWS.set(tx);
            crate::util::thread("asks", move || rx.iter().for_each(|()| name_them()));
            let _ = LoadLibraryW(w!("win32u.dll"));
            put(0, "ntdll", s!("NtAlpcSendWaitReceivePort"), through::<0>);
            put(1, "win32u", s!("NtUserMessageCall"), through::<1>);
            put(2, "win32u", s!("NtUserSetWindowPos"), through::<2>);
            put(3, "win32u", s!("NtUserShowWindow"), through::<3>);
            put(4, "win32u", s!("NtUserSetWindowPlacement"), through::<4>);
            put(5, "win32u", s!("NtUserSetWindowLongPtr"), through::<5>);
            put(6, "win32u", s!("NtUserSetWindowLong"), through::<6>);
        });
    }
    /// All that was found so far, the slowest first. What goes the same way is one.
    pub fn found() -> Vec<Asked> {
        name_them();
        let mut all: Vec<Asked> = vec![];
        let named = open(&NAMED).clone().unwrap_or_default();
        for (hash, s) in open(&SEEN).iter().flat_map(|s| s.iter()) {
            let Some((whom, way)) = named.get(hash) else { continue };
            match all.iter_mut().find(|a| a.way == *way && a.door == s.door) {
                Some(a) => (a.times, a.longest) = (a.times + s.times, a.longest.max(s.longest)),
                None => all.push(Asked { whom: whom.clone(), door: s.door, way: way.clone(), times: s.times, longest: s.longest }),
            }
        }
        all.sort_by(|a, b| b.longest.total_cmp(&a.longest));
        all
    }

    /// How each way into the kernel begins: `mov r10, rcx; mov eax, <number>`, then only what does not depend on where it stands.
    const BEGINS: [u8; 4] = [0x4C, 0x8B, 0xD1, 0xB8];
    const LONG: usize = 24;
    /// Leads one of them through `to`. If it does not look as expected, it stays as it is.
    unsafe fn put(n: usize, file: &str, name: PCSTR, to: Door) {
        let Ok(m) = GetModuleHandleW(&windows::core::HSTRING::from(file)) else { return };
        let Some(at) = GetProcAddress(m, name).map(|f| f as *mut u8) else { return };
        if std::slice::from_raw_parts(at, 4) != BEGINS || *at.add(20) != 0xC3 {
            return crate::trace::late(&format!("{} looks different, nobody listens there", name.display()));
        }
        let copy = VirtualAlloc(None, LONG, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as *mut u8;
        if copy.is_null() {
            return;
        }
        std::ptr::copy_nonoverlapping(at, copy, LONG);
        BEHIND[n].store(copy as usize, Relaxed);
        // mov rax, <to>; jmp rax
        let mut jump = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
        jump[2..10].copy_from_slice(&(to as usize).to_le_bytes());
        let mut was = PAGE_PROTECTION_FLAGS::default();
        if VirtualProtect(at as _, LONG, PAGE_EXECUTE_READWRITE, &mut was).is_ok() {
            std::ptr::copy_nonoverlapping(jump.as_ptr(), at, jump.len());
            let _ = VirtualProtect(at as _, LONG, was, &mut was);
        }
    }
}

#[cfg(all(test, debug_assertions, target_arch = "x86_64"))]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    #[inline(never)]
    fn a_question_to_the_desktop() {
        // Of the process that has the desktop window, and it answers nobody.
        unsafe { SendMessageTimeoutW(GetDesktopWindow(), WM_NULL, Default::default(), Default::default(), SMTO_ABORTIFHUNG, 50, None) };
    }
    #[inline(never)]
    fn a_question_to_a_service() {
        windows_core::link!("advapi32.dll" "system" fn OpenSCManagerW(at: *const u16, base: *const u16, access: u32) -> *mut core::ffi::c_void);
        windows_core::link!("advapi32.dll" "system" fn CloseServiceHandle(h: *mut core::ffi::c_void) -> i32);
        const CONNECT: u32 = 1;
        unsafe { CloseServiceHandle(OpenSCManagerW(std::ptr::null(), std::ptr::null(), CONNECT)) };
    }
    #[inline(never)]
    fn of_another_thread() {
        a_question_to_a_service();
    }
    #[test]
    fn whoever_asks_is_found() {
        // Alone in a process: the doors are changed while others may be on their way through, and in a crowd Windows does not always
        // find the names of who is on the stack.
        if std::env::var_os("SMOOTH_ALONE").is_none() {
            let mut me = std::process::Command::new(std::env::current_exe().unwrap());
            let out = me.args(["--exact", "asks::tests::whoever_asks_is_found"]).env("SMOOTH_ALONE", "1").output().unwrap();
            let says = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && says.contains("1 passed"), "{says}");
            return;
        }
        let other = std::thread::spawn(|| {
            listen();
            a_question_to_the_desktop();
            a_question_to_a_service();
            a_question_to_a_service();
            // Another thread may ask whatever it wants.
            std::thread::spawn(of_another_thread).join().unwrap();
        });
        other.join().unwrap();
        let all = found();
        let of = |what: &str| all.iter().filter(|a| a.way.contains(what)).cloned().collect::<Vec<_>>();
        assert_eq!(of("a_question_to_the_desktop").iter().map(|a| (a.door, a.times)).collect::<Vec<_>>(), [("message", 1)], "{all:#?}");
        // One call takes several messages to and fro. Opening and closing are two ways where Windows tells their names apart.
        let service = of("a_question_to_a_service");
        assert!(service.iter().all(|a| a.door == "port") && service.iter().map(|a| a.times).sum::<u32>() >= 2, "{all:#?}");
        assert!(of("of_another_thread").is_empty(), "{all:#?}");
    }
}
