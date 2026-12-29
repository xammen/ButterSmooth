//! What it costs to read the notifications while nothing comes: our processor time, and what Windows' push service reads and writes
//! meanwhile. It counts, and shows nothing of what it reads.
//! `cargo run -p smooth-platform --example resting -- <process id of WpnUserService> [seconds] [nobody]`
use smooth_platform::notify;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Threading::*;

/// Milliseconds of processor, bytes read, bytes written, times written.
fn of(p: HANDLE) -> [u64; 4] {
    unsafe {
        let (mut a, mut b, mut kernel, mut user, mut io) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default(), IO_COUNTERS::default());
        GetProcessTimes(p, &mut a, &mut b, &mut kernel, &mut user).unwrap();
        GetProcessIoCounters(p, &mut io).unwrap();
        let ms = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000;
        [ms(kernel) + ms(user), io.ReadTransferCount, io.WriteTransferCount, io.WriteOperationCount]
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let service = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, args[1].parse().unwrap()).unwrap() };
    let secs = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(45);
    let told = Arc::new(AtomicUsize::new(0));
    let count = told.clone();
    let _worker = (args.get(3).map(String::as_str) != Some("nobody")).then(|| notify::start(Arc::new(move |_| _ = count.fetch_add(1, Relaxed))));
    // The first reading is not rest.
    std::thread::sleep(Duration::from_secs(5));
    let (us, them, first) = (of(unsafe { GetCurrentProcess() }), of(service), told.load(Relaxed));
    std::thread::sleep(Duration::from_secs(secs));
    let (us, them): (Vec<u64>, Vec<u64>) = {
        let (a, b) = (of(unsafe { GetCurrentProcess() }), of(service));
        ((0..4).map(|i| a[i] - us[i]).collect(), (0..4).map(|i| b[i] - them[i]).collect())
    };
    println!(
        "{secs} s: we used {} ms, read {} KB, wrote {} KB; the service used {} ms, read {} KB, wrote {} KB in {} times; told {first} + {}",
        us[0],
        us[1] / 1024,
        us[2] / 1024,
        them[0],
        them[1] / 1024,
        them[2] / 1024,
        them[3],
        told.load(Relaxed) - first
    );
}
