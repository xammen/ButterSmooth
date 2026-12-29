// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What time it is, the way a clock with hands or rolls shows it.

/// A time of the day in seconds. The parts of a second count: a hand that glides is never on a line for long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment(f64);

/// The three circles it goes around in, in seconds: a minute, an hour, a day.
pub const ROUNDS: [f64; 3] = [60.0, 3600.0, 86400.0];

impl Moment {
    /// `local`: seconds since 1970 as the clock on the wall counts them, `ms`: how much of the next one is over.
    pub fn new(local: i64, ms: u32) -> Moment {
        Moment(local.rem_euclid(86400) as f64 + ms.min(999) as f64 / 1000.0)
    }
    /// How far it is around each circle, in seconds.
    pub fn rounds(self) -> [f32; 3] {
        ROUNDS.map(|r| (self.0 % r) as f32)
    }
    /// Degrees from twelve for the hands: hours, minutes, seconds.
    pub fn angles(self) -> [f32; 3] {
        [43200.0, 3600.0, 60.0].map(|r| ((self.0 % r) / r * 360.0) as f32)
    }
    /// The four digits of the hours and the minutes.
    pub fn digits(self, h24: bool) -> [u32; 4] {
        let (h, m) = (self.hour(h24), self.0 as u32 / 60 % 60);
        [h / 10, h % 10, m / 10, m % 10]
    }
    pub fn hour(self, h24: bool) -> u32 {
        let h = self.0 as u32 / 3600;
        match h % 12 {
            _ if h24 => h,
            0 => 12,
            h => h,
        }
    }
    pub fn second(self) -> u32 {
        self.0 as u32 % 60
    }
    /// How far it is from here to there by the shorter way, in seconds: a clock that was set right does not go around for
    /// half a day.
    pub fn to(self, there: Moment) -> f64 {
        let d = (there.0 - self.0).rem_euclid(86400.0);
        if d > 43200.0 {
            d - 86400.0
        } else {
            d
        }
    }
    pub fn plus(self, seconds: f64) -> Moment {
        Moment((self.0 + seconds).rem_euclid(86400.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(h: i64, m: i64, s: i64, ms: u32) -> Moment {
        Moment::new(20_000 * 86400 + h * 3600 + m * 60 + s, ms)
    }
    #[test]
    fn the_hands_stand_where_they_do_on_every_clock() {
        assert_eq!(at(0, 0, 0, 0).angles(), [0.0; 3]);
        assert_eq!(at(3, 0, 0, 0).angles(), [90.0, 0.0, 0.0]);
        assert_eq!(at(15, 30, 0, 0).angles(), [105.0, 180.0, 0.0], "half past, and the small hand is between two hours");
        let [h, m, s] = at(10, 8, 37, 500).angles();
        assert!((s - 225.0).abs() < 1e-3, "it glides between the lines");
        assert!((m - (8.0 + 37.5 / 60.0) * 6.0).abs() < 1e-3);
        assert!((h - (10.0 + (8.0 + 37.5 / 60.0) / 60.0) * 30.0).abs() < 1e-3);
        // The last moment of a day, before all three are at the top again.
        assert!(at(23, 59, 59, 999).angles().iter().all(|a| (359.9..=360.0).contains(a)));
    }
    #[test]
    fn digits_in_both_ways_to_write_them() {
        assert_eq!((at(9, 41, 0, 0).digits(true), at(9, 41, 0, 0).digits(false)), ([0, 9, 4, 1], [0, 9, 4, 1]));
        assert_eq!((at(16, 5, 0, 0).digits(true), at(16, 5, 0, 0).digits(false)), ([1, 6, 0, 5], [0, 4, 0, 5]));
        assert_eq!((at(0, 30, 0, 0).digits(true), at(0, 30, 0, 0).digits(false)), ([0, 0, 3, 0], [1, 2, 3, 0]));
        assert_eq!(at(12, 0, 7, 0).digits(false), [1, 2, 0, 0]);
        assert_eq!(at(12, 0, 7, 0).second(), 7);
    }
    #[test]
    fn a_clock_that_is_set_goes_the_shorter_way() {
        assert_eq!(at(10, 0, 0, 0).to(at(11, 0, 0, 0)), 3600.0);
        assert_eq!(at(11, 0, 0, 0).to(at(10, 0, 0, 0)), -3600.0);
        assert_eq!(at(23, 59, 0, 0).to(at(0, 1, 0, 0)), 120.0);
        assert_eq!(at(0, 1, 0, 0).to(at(23, 59, 0, 0)), -120.0);
        assert_eq!(at(23, 59, 0, 0).plus(120.0), at(0, 1, 0, 0));
        assert_eq!(at(1, 2, 3, 500).rounds(), [3.5, 123.5, 3723.5]);
    }
}
