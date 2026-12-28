//! How a film is shown: how fast it is there, whether it goes round without a stop, and what it costs.
use smooth_core::backdrop::Part;
use smooth_platform::projector::*;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::{ProcessStatus::*, Threading::*};
fn of(h: HANDLE) -> (f64, f64) {
    unsafe {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let _ = GetProcessMemoryInfo(h, &mut m as *mut _ as _, size_of_val(&m) as u32);
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        let _ = GetProcessTimes(h, a, b, c, d);
        (m.PrivateUsage as f64 / 1e6, [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e4).sum())
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some(WORK) {
        std::process::exit(work());
    }
    let me = unsafe { GetCurrentProcess() };
    let secs = |s: f32| std::thread::sleep(Duration::from_secs_f32(s));
    println!("we before: {:.1} MB", of(me).0);
    for f in std::env::args().skip(1) {
        let t = Instant::now();
        let s = Showing::new(&f, (1080, 348), Part { from: 0.0, to: 2.5 }, move |w| println!("   {:.3} {w:?}", t.elapsed().as_secs_f32())).unwrap();
        println!("{f}: returned after {:?}", t.elapsed());
        secs(1.5);
        let Some(pid) = s.pid() else {
            println!("no process");
            continue;
        };
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap() };
        let a = of(h);
        secs(5.0);
        let b = of(h);
        println!("   it: {:.1} MB, {:.2} % of one core; we: {:.1} MB", b.0, (b.1 - a.1) / 50.0, of(me).0);
        s.tell(Tell::Still(1.0));
        s.tell(Tell::Still(1.7));
        secs(0.3);
        s.tell(Tell::Round(Part { from: 1.0, to: 2.0 }));
        secs(1.5);
        drop(s);
        secs(0.3);
        println!("   after: {:.1} MB, gone: {}", of(me).0, unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0);
    }
}
