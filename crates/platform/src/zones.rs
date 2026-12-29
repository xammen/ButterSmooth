// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The clocks of other places, as Windows knows them. The registry has only names of its own and `Europe/Paris` is none of those,
//! but Windows brings along a library that knows both, with every change of every clock.
use smooth_core::ics::Changes;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Calendar = *mut c_void;
/// Above zero it is an error, and below that a remark.
type Code = i32;

/// What Windows gives back for a name.
type Found = unsafe extern "system" fn() -> isize;
type Open = unsafe extern "C" fn(*const u16, i32, PCSTR, i32, *mut Code) -> Calendar;
type Close = unsafe extern "C" fn(Calendar);
type Set = unsafe extern "C" fn(Calendar, f64, *mut Code);
type Get = unsafe extern "C" fn(Calendar, i32, *mut Code) -> i32;
type Next = unsafe extern "C" fn(Calendar, i32, *mut f64, *mut Code) -> i8;
type Canonical = unsafe extern "C" fn(*const u16, i32, *mut u16, i32, *mut i8, *mut Code) -> i32;
type OfWindows = unsafe extern "C" fn(*const u16, i32, PCSTR, *mut u16, i32, *mut Code) -> i32;

struct Icu {
    open: Open,
    close: Close,
    set: Set,
    get: Get,
    next: Next,
    canonical: Canonical,
    of_windows: OfWindows,
}
/// Windows has it since the spring of 2019.
fn icu() -> Option<&'static Icu> {
    static ICU: OnceLock<Option<Icu>> = OnceLock::new();
    let load = || unsafe {
        let dll = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! find {
            ($kind:ty, $name:literal) => {
                std::mem::transmute::<Found, $kind>(GetProcAddress(dll, s!($name))?)
            };
        }
        Some(Icu {
            open: find!(Open, "ucal_open"),
            close: find!(Close, "ucal_close"),
            set: find!(Set, "ucal_setMillis"),
            get: find!(Get, "ucal_get"),
            next: find!(Next, "ucal_getTimeZoneTransitionDate"),
            canonical: find!(Canonical, "ucal_getCanonicalTimeZoneID"),
            of_windows: find!(OfWindows, "ucal_getTimeZoneIDForWindowsID"),
        })
    };
    ICU.get_or_init(load).as_ref()
}

/// The first change and the last one that are of interest, in seconds since 1970.
const FROM: i64 = -10 * 365 * 86_400;
const TO: i64 = 100 * 365 * 86_400;

/// When the clocks of a zone change, by its name in the world (`Europe/Paris`) or in Windows (`Romance Standard Time`).
pub fn changes(name: &str) -> Option<Changes> {
    let icu = icu()?;
    let wide: Vec<u16> = name.encode_utf16().collect();
    if wide.is_empty() || wide.len() > 100 {
        return None;
    }
    let mut id = [0u16; 128];
    unsafe {
        let (mut code, mut system) = (0, 0);
        let mut n = (icu.canonical)(wide.as_ptr(), wide.len() as i32, id.as_mut_ptr(), id.len() as i32, &mut system, &mut code);
        if code > 0 || n <= 0 {
            code = 0;
            n = (icu.of_windows)(wide.as_ptr(), wide.len() as i32, PCSTR::null(), id.as_mut_ptr(), id.len() as i32, &mut code);
        }
        // What it does not know it takes for the time of Greenwich, under this name.
        if code > 0 || n <= 0 || n as usize > id.len() || String::from_utf16_lossy(&id[..n as usize]) == "Etc/Unknown" {
            return None;
        }
        let gregorian = 1;
        let cal = (icu.open)(id.as_ptr(), n, s!("en_US"), gregorian, &mut code);
        if code > 0 || cal.is_null() {
            return None;
        }
        let all = walk(icu, cal);
        (icu.close)(cal);
        all
    }
}
unsafe fn walk(icu: &Icu, cal: Calendar) -> Option<Changes> {
    let mut code = 0;
    let ahead = |t: i64, code: &mut Code| {
        (icu.set)(cal, t as f64 * 1000.0, code);
        // The time of the zone, and what summer adds.
        ((icu.get)(cal, 15, code) + (icu.get)(cal, 16, code)) as i64 / 1000
    };
    let mut before = ahead(FROM, &mut code);
    let mut all = vec![(i64::MIN / 4, before, before)];
    // Twice a year for a century, and some rulers changed their mind more often.
    while all.len() < 1000 {
        let mut at = 0.0;
        // The next one after the time it is set to.
        if code > 0 || (icu.next)(cal, 0, &mut at, &mut code) == 0 || at / 1000.0 > TO as f64 {
            break;
        }
        let t = (at / 1000.0) as i64;
        let after = ahead(t, &mut code);
        if after != before {
            all.push((t, before, after));
        }
        before = after;
    }
    (code <= 0).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util;
    use smooth_core::date::{Date, DAY};
    use smooth_core::ics;

    fn ahead(all: &Changes, utc: i64) -> i64 {
        all.iter().take_while(|c| c.0 <= utc).last().unwrap().2
    }
    #[test]
    fn places_and_their_clocks() {
        let at = |name: &str, y, m, d| ahead(&changes(name).unwrap_or_else(|| panic!("{name}")), Date::new(y, m, d).days() * DAY) / 60;
        for (name, winter, summer) in [
            ("Europe/Paris", 60, 120),
            ("Romance Standard Time", 60, 120),
            ("W. Europe Standard Time", 60, 120),
            ("America/New_York", -300, -240),
            ("Eastern Standard Time", -300, -240),
            ("US/Pacific", -480, -420),
            ("America/Argentina/Buenos_Aires", -180, -180),
            ("Asia/Calcutta", 330, 330),
            ("India Standard Time", 330, 330),
            ("Asia/Dubai", 240, 240),
            ("Australia/Sydney", 660, 600),
            ("Etc/UTC", 0, 0),
            ("Etc/GMT-2", 120, 120),
        ] {
            assert_eq!((at(name, 2026, 1, 15), at(name, 2026, 7, 15)), (winter, summer), "{name}");
        }
        // Moscow had summer time all year for a while, and then no more. Rules do not say that, only the list of what happened.
        assert_eq!([2010, 2013, 2020].map(|y| at("Europe/Moscow", y, 1, 15)), [180, 240, 180]);
        for no in ["", "Nowhere", "Home", "Etc/Unknown", "Customized Time Zone", "Europe/Atlantis", "é", &"x".repeat(5000)] {
            assert_eq!(changes(no), None, "{no}");
        }
    }
    /// The one of this computer, which Windows can tell in another way as well.
    #[test]
    fn the_same_as_the_clock_here() {
        let here = util::time_zone();
        let all = changes(&here).unwrap_or_else(|| panic!("{here}"));
        let now = util::now();
        for day in 0..360 {
            let t = now + day * 86_400;
            assert_eq!(ahead(&all, t), util::to_local(t) - t, "{here} in {day} days");
        }
    }
    #[test]
    fn a_calendar_from_far_away() {
        ics::ZONES.get_or_init(|| changes);
        let day = Date::new(2026, 7, 14);
        let of = |zone: &str| {
            let t = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:x\nDTSTART;TZID={zone}:20260714T090000\nEND:VEVENT\nEND:VCALENDAR");
            let e = ics::events(&t, day.add(-1), day.add(2), &|u| u).remove(0);
            ((e.start - day.at(0)) / 3600, e.unknown_zone)
        };
        assert_eq!(of("America/New_York"), (13, None));
        assert_eq!(of("Tokyo Standard Time"), (0, None));
        assert_eq!(of("/mozilla.org/20070129_1/America/Argentina/Buenos_Aires"), (12, None));
        assert_eq!(of("My time"), (9, Some("My time".into())));
    }
}
