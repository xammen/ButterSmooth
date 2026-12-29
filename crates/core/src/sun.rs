// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where the sun is, worked out here: no question of where somebody is, and nothing from the network. The place is the largest
//! city of the time zone Windows is set to, which is right to within minutes for most people.
//! The sums are those of the NOAA solar calculator.

/// Degrees north and east.
pub type Place = (f64, f64);

/// The middle of the sun is so far below the horizon as its edge appears.
const EDGE: f64 = -0.833;
const DAY: i64 = 86400;

/// The time zones of Windows by their names in the registry.
#[rustfmt::skip]
const PLACES: &[(&str, f32, f32)] = &[
    ("Afghanistan Standard Time", 34.5, 69.2), ("Alaskan Standard Time", 61.2, -149.9), ("Aleutian Standard Time", 51.9, -176.7),
    ("Altai Standard Time", 53.3, 83.8), ("Arab Standard Time", 24.7, 46.7), ("Arabian Standard Time", 25.2, 55.3),
    ("Arabic Standard Time", 33.3, 44.4), ("Argentina Standard Time", -34.6, -58.4), ("Astrakhan Standard Time", 46.3, 48.0),
    ("Atlantic Standard Time", 44.6, -63.6), ("AUS Central Standard Time", -12.5, 130.8), ("Aus Central W. Standard Time", -31.7, 128.9),
    ("AUS Eastern Standard Time", -33.9, 151.2), ("Azerbaijan Standard Time", 40.4, 49.9), ("Azores Standard Time", 37.7, -25.7),
    ("Bahia Standard Time", -13.0, -38.5), ("Bangladesh Standard Time", 23.8, 90.4), ("Belarus Standard Time", 53.9, 27.6),
    ("Bougainville Standard Time", -6.2, 155.6), ("Canada Central Standard Time", 50.4, -104.6), ("Cape Verde Standard Time", 14.9, -23.5),
    ("Caucasus Standard Time", 40.2, 44.5), ("Cen. Australia Standard Time", -34.9, 138.6), ("Central America Standard Time", 14.6, -90.5),
    ("Central Asia Standard Time", 42.9, 74.6), ("Central Brazilian Standard Time", -15.6, -56.1), ("Central Europe Standard Time", 47.5, 19.0),
    ("Central European Standard Time", 52.2, 21.0), ("Central Pacific Standard Time", -9.4, 160.0), ("Central Standard Time", 41.9, -87.6),
    ("Central Standard Time (Mexico)", 19.4, -99.1), ("Chatham Islands Standard Time", -43.9, -176.5), ("China Standard Time", 31.2, 121.5),
    ("Cuba Standard Time", 23.1, -82.4), ("E. Africa Standard Time", -1.3, 36.8), ("E. Australia Standard Time", -27.5, 153.0),
    ("E. Europe Standard Time", 47.0, 28.9), ("E. South America Standard Time", -23.5, -46.6), ("Easter Island Standard Time", -27.1, -109.4),
    ("Eastern Standard Time", 40.7, -74.0), ("Eastern Standard Time (Mexico)", 21.2, -86.8), ("Egypt Standard Time", 30.0, 31.2),
    ("Ekaterinburg Standard Time", 56.8, 60.6), ("Fiji Standard Time", -18.1, 178.4), ("FLE Standard Time", 50.5, 30.5),
    ("Georgian Standard Time", 41.7, 44.8), ("GMT Standard Time", 51.5, -0.1), ("Greenland Standard Time", 64.2, -51.7),
    ("Greenwich Standard Time", 64.1, -21.9), ("GTB Standard Time", 38.0, 23.7), ("Haiti Standard Time", 18.5, -72.3),
    ("Hawaiian Standard Time", 21.3, -157.9), ("India Standard Time", 22.6, 77.2), ("Iran Standard Time", 35.7, 51.4),
    ("Israel Standard Time", 31.8, 35.2), ("Jordan Standard Time", 32.0, 35.9), ("Kaliningrad Standard Time", 54.7, 20.5),
    ("Kamchatka Standard Time", 53.0, 158.7), ("Korea Standard Time", 37.6, 127.0), ("Libya Standard Time", 32.9, 13.2),
    ("Line Islands Standard Time", 1.9, -157.4), ("Lord Howe Standard Time", -31.6, 159.1), ("Magadan Standard Time", 59.6, 150.8),
    ("Magallanes Standard Time", -53.2, -70.9), ("Marquesas Standard Time", -8.9, -140.1), ("Mauritius Standard Time", -20.2, 57.5),
    ("Middle East Standard Time", 33.9, 35.5), ("Montevideo Standard Time", -34.9, -56.2), ("Morocco Standard Time", 33.6, -7.6),
    ("Mountain Standard Time", 39.7, -105.0), ("Mountain Standard Time (Mexico)", 24.1, -110.3), ("Myanmar Standard Time", 16.8, 96.2),
    ("N. Central Asia Standard Time", 55.0, 82.9), ("Namibia Standard Time", -22.6, 17.1), ("Nepal Standard Time", 27.7, 85.3),
    ("New Zealand Standard Time", -36.8, 174.8), ("Newfoundland Standard Time", 47.6, -52.7), ("Norfolk Standard Time", -29.0, 168.0),
    ("North Asia East Standard Time", 52.3, 104.3), ("North Asia Standard Time", 56.0, 92.9), ("North Korea Standard Time", 39.0, 125.8),
    ("Omsk Standard Time", 55.0, 73.4), ("Pacific SA Standard Time", -33.4, -70.7), ("Pacific Standard Time", 34.1, -118.2),
    ("Pacific Standard Time (Mexico)", 32.5, -117.0), ("Pakistan Standard Time", 24.9, 67.0), ("Paraguay Standard Time", -25.3, -57.6),
    ("Qyzylorda Standard Time", 51.2, 71.4), ("Romance Standard Time", 48.86, 2.35), ("Russia Time Zone 10", 67.5, 153.7),
    ("Russia Time Zone 11", 53.0, 158.7), ("Russia Time Zone 3", 53.2, 50.2), ("Russian Standard Time", 55.8, 37.6),
    ("SA Eastern Standard Time", -3.7, -38.5), ("SA Pacific Standard Time", 4.7, -74.1), ("SA Western Standard Time", -16.5, -68.1),
    ("Saint Pierre Standard Time", 46.8, -56.2), ("Sakhalin Standard Time", 47.0, 142.7), ("Samoa Standard Time", -13.8, -171.8),
    ("Sao Tome Standard Time", 0.3, 6.7), ("Saratov Standard Time", 51.5, 46.0), ("SE Asia Standard Time", 13.8, 100.5),
    ("Singapore Standard Time", 1.35, 103.8), ("South Africa Standard Time", -26.2, 28.0), ("South Sudan Standard Time", 4.9, 31.6),
    ("Sri Lanka Standard Time", 6.9, 79.9), ("Sudan Standard Time", 15.5, 32.6), ("Syria Standard Time", 33.5, 36.3),
    ("Taipei Standard Time", 25.0, 121.6), ("Tasmania Standard Time", -42.9, 147.3), ("Tocantins Standard Time", -7.2, -48.2),
    ("Tokyo Standard Time", 35.7, 139.7), ("Tomsk Standard Time", 56.5, 85.0), ("Tonga Standard Time", -21.1, -175.2),
    ("Transbaikal Standard Time", 52.0, 113.5), ("Turkey Standard Time", 41.0, 29.0), ("Turks And Caicos Standard Time", 21.5, -71.1),
    ("Ulaanbaatar Standard Time", 47.9, 106.9), ("US Eastern Standard Time", 39.8, -86.2), ("US Mountain Standard Time", 33.4, -112.1),
    ("Venezuela Standard Time", 10.5, -66.9), ("Vladivostok Standard Time", 43.1, 131.9), ("Volgograd Standard Time", 48.7, 44.5),
    ("W. Australia Standard Time", -31.95, 115.9), ("W. Central Africa Standard Time", 6.5, 3.4), ("W. Europe Standard Time", 52.5, 13.4),
    ("W. Mongolia Standard Time", 48.0, 91.6), ("West Asia Standard Time", 41.3, 69.2), ("West Bank Standard Time", 31.5, 34.5),
    ("West Pacific Standard Time", -9.4, 147.2), ("Yakutsk Standard Time", 62.0, 129.7), ("Yukon Standard Time", 60.7, -135.1),
];

/// Where a time zone is. `offset`: how many seconds it is ahead of UTC. That is all there is to know of one without a city,
/// and says how far east it is.
pub fn place(zone: &str, offset: i64) -> Place {
    PLACES.iter().find(|p| p.0 == zone).map_or((45.0, offset as f64 / 240.0), |p| (p.1 as f64, p.2 as f64))
}

/// How high the sun is, in degrees, `utc` seconds after 1970.
pub fn altitude((lat, lon): Place, utc: f64) -> f64 {
    let sin = |d: f64| d.to_radians().sin();
    let cos = |d: f64| d.to_radians().cos();
    // Centuries since the noon the year 2000 began with.
    let t = (utc / DAY as f64 + 2440587.5 - 2451545.0) / 36525.0;
    let mean = (280.46646 + t * (36000.76983 + t * 0.0003032)).rem_euclid(360.0);
    let anomaly = 357.52911 + t * (35999.05029 - 0.0001537 * t);
    let round = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let middle = sin(anomaly) * (1.914602 - t * (0.004817 + 0.000014 * t)) + sin(2.0 * anomaly) * (0.019993 - 0.000101 * t) + sin(3.0 * anomaly) * 0.000289;
    let node = 125.04 - 1934.136 * t;
    let long = mean + middle - 0.00569 - 0.00478 * sin(node);
    let tilt = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0 + 0.00256 * cos(node);
    let north = (sin(tilt) * sin(long)).asin();
    let y = (tilt / 2.0).to_radians().tan().powi(2);
    // By how many minutes a sundial is ahead of the clock.
    let ahead = 4.0
        * (y * sin(2.0 * mean) - 2.0 * round * sin(anomaly) + 4.0 * round * y * sin(anomaly) * cos(2.0 * mean) - 0.5 * y * y * sin(4.0 * mean) - 1.25 * round * round * sin(2.0 * anomaly))
            .to_degrees();
    let hour = (utc.rem_euclid(DAY as f64) / 60.0 + ahead + 4.0 * lon) / 4.0 - 180.0;
    (sin(lat) * north.sin() + cos(lat) * north.cos() * cos(hour)).asin().to_degrees()
}

/// The way the sun is on: from where it rose to where it sets, or the night from one to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Course {
    pub up: bool,
    /// Seconds in UTC.
    pub from: i64,
    pub to: i64,
    /// It does not set today, or does not rise. Then this is one time around, with its highest or lowest in the middle.
    pub whole: bool,
}
pub fn course(place: Place, utc: i64) -> Course {
    let over = |t: i64| altitude(place, t as f64) > EDGE;
    let up = over(utc);
    const STEP: i64 = 300;
    // Where it changes first, looking that way.
    let end = |way: i64| {
        let mut far = (1..=DAY / STEP).map(|i| utc + i * STEP * way).find(|t| over(*t) != up)?;
        let mut near = far - STEP * way;
        while (far - near).abs() > 1 {
            let mid = (far + near) / 2;
            *(if over(mid) == up { &mut near } else { &mut far }) = mid;
        }
        Some(far)
    };
    let (from, to) = match (end(-1), end(1)) {
        (Some(from), Some(to)) => (from, to),
        // The last day before it stays, or the first one after that.
        (Some(from), None) => (from, from + DAY),
        (None, Some(to)) => (to - DAY, to),
        (None, None) => {
            let best = (0..DAY / STEP).map(|i| utc - DAY / 2 + i * STEP).max_by(|a, b| {
                let high = |t: i64| altitude(place, t as f64) * if up { 1.0 } else { -1.0 };
                high(*a).total_cmp(&high(*b))
            });
            let best = best.unwrap_or(utc);
            return Course { up, from: best - DAY / 2, to: best + DAY / 2, whole: true };
        }
    };
    Course { up, from, to, whole: false }
}

/// How old the moon is, from 0 to 1: new, half and growing at a quarter, full at a half.
pub fn moon(utc: i64) -> f64 {
    // A new moon, and how many days it is from one to the next.
    const NEW: i64 = 947182440;
    ((utc - NEW) as f64 / DAY as f64 / 29.530588).rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    const PARIS: Place = (48.86, 2.35);
    fn at(y: i32, m: u8, d: u8, hour: i64) -> i64 {
        Date::new(y, m, d).at(0) + hour * 3600
    }
    /// The minutes of the day it rises and sets, on clocks so many hours ahead.
    fn day(place: Place, noon: i64, ahead: i64) -> (i64, i64) {
        let c = course(place, noon);
        assert!(c.up && !c.whole, "{c:?}");
        let minutes = |t: i64| ((t + ahead * 3600 + 30) / 60).rem_euclid(1440);
        (minutes(c.from), minutes(c.to))
    }
    fn near(got: (i64, i64), rise: (i64, i64), set: (i64, i64)) {
        let far = (got.0 - rise.0 * 60 - rise.1).abs().max((got.1 - set.0 * 60 - set.1).abs());
        assert!(far <= 2, "{}:{:02} and {}:{:02}, not {rise:?} and {set:?}", got.0 / 60, got.0 % 60, got.1 / 60, got.1 % 60);
    }
    #[test]
    fn it_rises_and_sets_when_the_almanac_says() {
        near(day(PARIS, at(2026, 12, 28, 11), 1), (8, 44), (17, 1));
        near(day(PARIS, at(2026, 6, 21, 12), 2), (5, 47), (21, 58));
        near(day((40.71, -74.0), at(2026, 12, 28, 17), -5), (7, 19), (16, 35));
        near(day((-33.87, 151.21), at(2026, 12, 28, 2), 11), (5, 46), (20, 8));
    }
    #[test]
    fn a_night_goes_from_the_evening_to_the_next_morning() {
        for hour in [18, 23, 26, 31] {
            let c = course(PARIS, at(2026, 12, 28, hour));
            assert!(!c.up && !c.whole);
            assert_eq!((c.from + 3600) / 3600 - at(2026, 12, 28, 0) / 3600, 17);
            assert!((15 * 3600..16 * 3600).contains(&(c.to - c.from)));
        }
        // It hangs together: one ends where the other begins.
        let d = course(PARIS, at(2026, 12, 28, 12));
        assert!((course(PARIS, d.to + 60).from - d.to).abs() <= 2 && (course(PARIS, d.from - 60).to - d.from).abs() <= 2);
    }
    #[test]
    fn far_in_the_north_it_stays_up_or_away_for_months() {
        const TROMSO: Place = (69.65, 18.96);
        let summer = course(TROMSO, at(2026, 6, 21, 3));
        assert!(summer.up && summer.whole && summer.to - summer.from == DAY);
        let top = altitude(TROMSO, ((summer.from + summer.to) / 2) as f64);
        assert!(top > altitude(TROMSO, summer.from as f64) + 30.0, "its highest is in the middle");
        let winter = course(TROMSO, at(2026, 12, 28, 11));
        assert!(!winter.up && winter.whole);
        // Whatever the day, it is somewhere on its way.
        for place in [TROMSO, (89.9, 0.0), (-77.0, 166.0), (0.0, 0.0)] {
            for d in 0..366 {
                let now = at(2026, 1, 1, 0) + d * DAY + d * 977;
                let c = course(place, now);
                assert!(c.from <= now && now <= c.to && c.to - c.from <= DAY, "{place:?} on day {d}: {c:?}");
            }
        }
    }
    #[test]
    fn the_moon_is_as_old_as_it_looks() {
        // Full in the night to the 24th of December 2026, new on the 9th of December 2026.
        assert!((moon(at(2026, 12, 24, 1)) - 0.5).abs() < 0.03);
        let new = moon(at(2026, 12, 9, 1));
        assert!(!(0.03..=0.97).contains(&new));
    }
    #[test]
    fn every_zone_has_a_place_on_its_side_of_the_earth() {
        assert_eq!(place("Romance Standard Time", 3600), (48.86f32 as f64, 2.35f32 as f64));
        assert_eq!(place("UTC-02", -7200), (45.0, -30.0), "one without a city");
        assert!(PLACES.iter().all(|p| p.1.abs() < 70.0 && p.2.abs() <= 180.0));
        let mut names: Vec<_> = PLACES.iter().map(|p| p.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PLACES.len());
    }
}
