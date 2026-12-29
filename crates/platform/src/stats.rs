//! Processor, memory, disks, network traffic. Read only while something shows them.
use smooth_core::closing::{hosts, Id, Program, Running, Why};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub letter: char,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}

#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    net: Option<(Counted, Instant)>,
    /// Idle time and clock of each drive, by its number.
    drives: HashMap<u32, (i64, i64)>,
    /// `(creation_time, kernel + user)` per PID for `top()`.
    per_process: HashMap<u32, (u64, u64)>,
    process_total: u64,
    top_at: Option<Instant>,
    /// Whether what was listed may be closed.
    refusals: HashMap<Id, Option<Why>>,
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (ft(i), ft(k) + ft(u))
}

impl Sampler {
    pub fn sample(&mut self, disks: bool, disk_activity: bool) -> Stats {
        let (idle, total) = cpu_times();
        let (di, dt) = (idle.saturating_sub(self.cpu.0), total.saturating_sub(self.cpu.1));
        let first = self.cpu.1 == 0;
        self.cpu = (idle, total);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (net, now) = (traffic(), Instant::now());
        let (down, up) = self.net.zip(net).map_or((0.0, 0.0), |((was, at), net)| speed(was, net, now - at));
        self.net = net.map(|n| (n, now));
        let mut list = if disks { self::disks() } else { vec![] };
        if disk_activity && !list.is_empty() {
            self.activity(&mut list);
        } else {
            self.drives.clear();
        }
        Stats { cpu: if first || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 }, mem_used: m.ullTotalPhys - m.ullAvailPhys, mem_total: m.ullTotalPhys, disks: list, down, up }
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = std::collections::HashMap::new();
        for d in disks {
            let Some(n) = drive(d.letter) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    /// Drop cached per-process timings so reopening the widget starts fresh.
    pub fn clear_top(&mut self) {
        self.per_process.clear();
        self.process_total = 0;
        self.top_at = None;
        self.refusals.clear();
    }

    /// The hungriest programs, processes of one program added together, and after them what else is in `keep`.
    pub fn top(&mut self, n: usize, by_memory: bool, keep: &[String]) -> Vec<Program> {
        let now = Instant::now();
        // When the widget was closed (e.g. with no stats island on the bar), old deltas are stale.
        if self.top_at.is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(5)) {
            self.clear_top();
        }
        let mut by_exe: HashMap<String, Program> = HashMap::new();
        let mut all = vec![];
        let mut seen = HashMap::with_capacity(self.per_process.len());
        let (_, total) = cpu_times();
        let dt = total.saturating_sub(self.process_total).max(1);
        let mut buf = [0u16; 1024];
        unsafe {
            let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![] };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(s, &mut e).is_ok();
            while more {
                let pid = e.th32ProcessID;
                if let Some(p) = (pid > 4).then(|| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()).flatten() {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let _ = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let mut len = buf.len() as u32;
                    let exe = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).map(|_| String::from_utf16_lossy(&buf[..len as usize])).unwrap_or_default();
                    let _ = CloseHandle(p);
                    let (created, used) = (ft(a), ft(k) + ft(u));
                    let cpu = process_cpu(self.per_process.get(&pid).copied(), created, used, dt);
                    seen.insert(pid, (created, used));
                    if !exe.is_empty() {
                        let id = Id { pid, created };
                        let entry = by_exe.entry(exe.clone()).or_insert_with(|| Program { exe: exe.clone(), ..Default::default() });
                        entry.cpu += cpu;
                        entry.memory += c.PrivateUsage as u64;
                        entry.ids.push(id);
                        all.push(Running { id, parent: e.th32ParentProcessID, exe });
                    }
                }
                more = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
        self.per_process = seen;
        self.process_total = total;
        self.top_at = Some(now);
        let mut out: Vec<Program> = by_exe.into_values().collect();
        rank(&mut out, by_memory);
        let mut place = 0..;
        out.retain(|p| place.next().is_some_and(|i| i < n) || keep.contains(&p.exe));
        let mut known = HashMap::new();
        for p in &mut out {
            for i in &p.ids {
                let why = self.refusals.get(i).copied().unwrap_or_else(|| crate::programs::left_alone(*i));
                known.insert(*i, why);
                p.no = p.no.or(why);
            }
            p.hosts = hosts(&p.ids, &p.exe, &all);
        }
        self.refusals = known;
        out
    }
}

fn rank(processes: &mut [Program], by_memory: bool) {
    processes.sort_by(|first, second| {
        let memory = second.memory.cmp(&first.memory);
        let order = if by_memory { memory } else { second.cpu.total_cmp(&first.cpu).then(memory) };
        order.then_with(|| first.exe.cmp(&second.exe))
    });
}

fn process_cpu(old: Option<(u64, u64)>, created: u64, used: u64, dt: u64) -> f32 {
    match old {
        // Ignore a reused PID so a new process does not inherit an old one's CPU delta.
        Some((old_created, old_used)) if old_created == created && dt > 0 => used.saturating_sub(old_used) as f32 / dt as f32,
        _ => 0.0,
    }
}

/// What went through an interface since it is there.
#[derive(Clone, Copy)]
struct Counted {
    interface: u64,
    down: u64,
    up: u64,
}
/// Bytes per second. Each interface counts for itself: from Wi-Fi to a cable, or back from nowhere, the difference would be
/// all that ever went through the other one, gigabytes in a second.
fn speed(was: Counted, now: Counted, time: Duration) -> (f64, f64) {
    if was.interface != now.interface {
        return (0.0, 0.0);
    }
    let s = time.as_secs_f64().max(0.001);
    (now.down.saturating_sub(was.down) as f64 / s, now.up.saturating_sub(was.up) as f64 / s)
}
/// Which interface leads there.
fn way_to(to: IpAddr) -> Option<u32> {
    windows_core::link!("iphlpapi.dll" "system" fn GetBestInterfaceEx(to: *const u8, index: *mut u32) -> u32);
    // SOCKADDR_IN or SOCKADDR_IN6: the family, a port, for the new one a flow, the address, and its scope.
    let mut a = [0u8; 28];
    match to {
        IpAddr::V4(ip) => {
            a[0] = 2;
            a[4..8].copy_from_slice(&ip.octets());
        }
        IpAddr::V6(ip) => {
            a[0] = 23;
            a[8..24].copy_from_slice(&ip.octets());
        }
    }
    let mut i = 0;
    (unsafe { GetBestInterfaceEx(a.as_ptr(), &mut i) } == 0).then_some(i)
}
fn traffic() -> Option<Counted> {
    // Only the interface that leads to the internet; virtual ones would count twice. Some networks have no old addresses at all.
    let i = ["1.1.1.1", "2606:4700:4700::1111"].iter().find_map(|a| way_to(a.parse().ok()?))?;
    unsafe {
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        // The number may go to another one, this does not.
        GetIfEntry2(&mut row).is_ok().then_some(Counted { interface: row.InterfaceLuid.Value, down: row.InOctets, up: row.OutOctets })
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, time) = (now.0 - was.0, now.1 - was.1);
    if time <= 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive a letter is on. A volume over several drives has none.
fn drive(letter: char) -> Option<u32> {
    ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

/// The letters of the disks that are built in, or behave like it.
pub(crate) fn fixed() -> Vec<char> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let letters = (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char);
    letters.filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) == FIXED }).collect()
}
/// Whether somebody may unplug the drive of this path, or take what is in it out. Most of those call themselves built in.
pub(crate) fn comes_and_goes(path: &std::path::Path) -> bool {
    let Some(letter) = path.to_str().and_then(|p| p.split_once(':')).and_then(|p| p.0.chars().next_back()) else { return true };
    let plugged = |h: STORAGE_HOTPLUG_INFO| h.MediaRemovable || h.MediaHotplug || h.DeviceHotplug;
    !fixed().contains(&letter.to_ascii_uppercase()) || ask::<STORAGE_HOTPLUG_INFO>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_HOTPLUG_INFO).is_some_and(plugged)
}
pub fn disks() -> Vec<Disk> {
    fixed()
        .into_iter()
        .filter_map(|letter| unsafe {
            let root = HSTRING::from(format!("{letter}:\\"));
            let (mut free, mut total) = (0u64, 0u64);
            GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).ok()?;
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
            (total > 0).then(|| Disk { letter, label: crate::util::text(&b), free, total, busy: 0.0 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The own computer is there with old and with new addresses, whatever network there is.
    #[test]
    fn the_way_is_found_for_both_kinds_of_addresses() {
        let own = way_to("127.0.0.1".parse().unwrap());
        assert!(own.is_some() && way_to("::1".parse().unwrap()) == own);
    }
    #[test]
    fn only_a_disk_that_stays_is_held_on_to() {
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(!comes_and_goes(windows.as_ref()));
        let free = (b'A'..=b'Z').map(char::from).find(|l| !std::path::Path::new(&format!("{l}:\\")).exists()).unwrap();
        assert!(comes_and_goes(format!("{free}:\\Steam").as_ref()) && comes_and_goes(r"\\server\share\Steam".as_ref()));
    }
    #[test]
    fn tied_processes_keep_the_same_order_between_samples() {
        for by_memory in [false, true] {
            let mut list = ["second", "first"].map(|exe| Program { exe: exe.into(), memory: 4096, ..Default::default() });
            rank(&mut list, by_memory);
            assert_eq!(list[0].exe, "first");
        }
    }
    #[test]
    fn another_interface_is_no_traffic() {
        let (wifi, cable) = (Counted { interface: 1, down: 5_000, up: 700 }, Counted { interface: 2, down: 9_000_000_000, up: 4_000_000_000 });
        let two = Duration::from_secs(2);
        assert_eq!(speed(wifi, Counted { down: 9_000, up: 900, ..wifi }, two), (2_000.0, 100.0));
        assert_eq!((speed(wifi, cable, two), speed(cable, wifi, two)), ((0.0, 0.0), (0.0, 0.0)));
        // It was taken out and put in again, and counts from the beginning.
        assert_eq!(speed(cable, Counted { down: 10, up: 10, ..cable }, two), (0.0, 0.0));
    }
    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
    #[test]
    fn process_cpu_ignores_reused_pids_and_clears_state() {
        assert_eq!(process_cpu(None, 10, 50, 100), 0.0);
        assert_eq!(process_cpu(Some((10, 20)), 10, 45, 100), 0.25);
        assert_eq!(process_cpu(Some((10, 20)), 99, 45, 100), 0.0);
        let mut s = Sampler { process_total: 123, top_at: Some(Instant::now()), ..Default::default() };
        s.per_process.insert(42, (10, 20));
        s.clear_top();
        assert!(s.per_process.is_empty());
        assert_eq!(s.process_total, 0);
        assert!(s.top_at.is_none());
    }
    #[test]
    fn sample_skips_disks_and_clears_drive_history_when_unused() {
        let mut s = Sampler::default();
        s.drives.insert(0, (10, 20));
        let out = s.sample(false, false);
        assert!(out.disks.is_empty());
        assert!(s.drives.is_empty());
    }
}
