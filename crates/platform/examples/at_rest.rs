// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the whole program does while nobody does anything: how often its threads begin to run, which ones, and what that costs.
//! It runs on a desktop of its own, on pretended screens (`stage.rs`), and nothing of the real desktop is touched.
//! `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 SMOOTH_STAGE="2560x1440 1920x1080" at_rest <ButterSmooth.exe> [seconds] [seconds before that]`
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("kernel32.dll" "system" fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32);
windows_core::link!("kernel32.dll" "system" fn K32GetMappedFileNameW(process: HANDLE, at: *const u8, to: *mut u16, size: u32) -> u32);
windows_core::link!("ntdll.dll" "system" fn NtQueryInformationThread(thread: HANDLE, class: i32, to: *mut u64, size: u32, needs: *mut u32) -> i32);
windows_core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: u32, to: *mut u64, size: u32, needs: *mut u32) -> i32);

/// How often each thread of that process has begun to run so far.
fn threads(pid: u32) -> HashMap<u64, u32> {
    // SYSTEM_PROCESS_INFORMATION and the SYSTEM_THREAD_INFORMATION after it, on 64 bits.
    let (mut all, mut needs) = (vec![0u64; 1 << 18], 0);
    while unsafe { NtQuerySystemInformation(5, all.as_mut_ptr(), all.len() as u32 * 8, &mut needs) } != 0 {
        all.resize(needs as usize / 8 + (1 << 15), 0);
    }
    let number = |at: usize| (all[at / 8] >> (at % 8 * 8)) as u32;
    let mut at = 0;
    while all[(at + 0x50) / 8] != pid as u64 {
        if number(at) == 0 {
            return HashMap::new();
        }
        at += number(at) as usize;
    }
    (0..number(at + 4) as usize).map(|i| at + 0x100 + i * 0x50).map(|t| (all[(t + 0x30) / 8], number(t + 0x40))).collect()
}
/// Its name, or the library it began in.
fn name(process: HANDLE, thread: u64) -> String {
    unsafe {
        let Ok(h) = OpenThread(THREAD_QUERY_INFORMATION, false, thread as u32) else { return "gone".into() };
        let name = GetThreadDescription(h).map(|n| n.to_string().unwrap_or_default()).unwrap_or_default();
        let (mut begins, mut file) = (0u64, [0u16; 300]);
        NtQueryInformationThread(h, 9, &mut begins, 8, std::ptr::null_mut());
        let n = K32GetMappedFileNameW(process, begins as _, file.as_mut_ptr(), file.len() as u32);
        let _ = CloseHandle(h);
        let file = String::from_utf16_lossy(&file[..n as usize]);
        Some(name).filter(|n| !n.is_empty()).unwrap_or(format!("of Windows, {}", file.rsplit('\\').next().unwrap_or_default()))
    }
}
fn cycles(p: HANDLE) -> u64 {
    let mut n = 0;
    unsafe { QueryProcessCycleTime(p, &mut n) };
    n
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or| args.get(i).and_then(|n| n.parse().ok()).unwrap_or(or);
    assert!(std::env::var_os("SMOOTH_HOME").is_some() && std::env::var_os("SMOOTH_STAGE").is_some(), "only with a folder and screens of its own");
    let exe = &args[0];
    let desk = w!("ButterSmoothRest");
    unsafe {
        assert!(!CreateDesktopW(desk, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()).is_invalid());
        let start = |args: &str| {
            let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_ptr() as _), ..Default::default() };
            let (mut line, mut p) = (HSTRING::from(format!("\"{exe}\" {args}")).to_vec(), PROCESS_INFORMATION::default());
            line.push(0);
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, Default::default(), None, None, &how, &mut p).unwrap();
            p
        };
        let p = start("");
        std::thread::sleep(Duration::from_secs(number(2, 30)));
        let (first, was, begun) = (threads(p.dwProcessId), cycles(p.hProcess), Instant::now());
        std::thread::sleep(Duration::from_secs(number(1, 60)));
        let (last, is, time) = (threads(p.dwProcessId), cycles(p.hProcess), begun.elapsed().as_secs_f64());
        let mut each: HashMap<String, u32> = HashMap::new();
        for (t, n) in &last {
            *each.entry(name(p.hProcess, *t)).or_default() += n.wrapping_sub(first.get(t).copied().unwrap_or(0));
        }
        let mut each: Vec<_> = each.into_iter().filter(|e| e.1 > 0).collect();
        each.sort_by_key(|e| std::cmp::Reverse(e.1));
        println!(
            "{:.1} million cycles a second, {:.1} times a second a thread begins to run, {} threads",
            (is - was) as f64 / time / 1e6,
            each.iter().map(|e| e.1).sum::<u32>() as f64 / time,
            last.len()
        );
        for (name, n) in each.iter().take(16) {
            println!("  {name:<28} {:>6.2} a second", *n as f64 / time);
        }
        // From the same desktop, or it is not found.
        start("--quit");
        if WaitForSingleObject(p.hProcess, 10_000) != WAIT_OBJECT_0 {
            println!("it does not end when told to, and is ended");
            let _ = TerminateProcess(p.hProcess, 1);
        }
    }
}
