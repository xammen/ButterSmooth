// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What may stand in the place of the music for a while. The order of importance is here and nowhere else: whoever wants
//! that place gets a line in `Guest`, and says in `State::guests` when it is there.

/// The most important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Guest {
    /// Windows are being put back, and how it went. Somebody waits for that.
    Work,
    /// A question about what was open before: it is of use only now.
    Offer,
    /// A question that could be asked as well tomorrow.
    Hint,
    /// Whether the other screens could do with less. It is asked on one of those only.
    Others,
}
/// How loud an app is lies over whatever is here, and is no guest: it is an answer to somebody's hand, gone in a second, and
/// nothing has to move for it.
pub fn first(there: impl IntoIterator<Item = Guest>) -> Option<Guest> {
    there.into_iter().min()
}

/// How a question comes: the words first, then the pictures one after the other, then what can be answered. One step at a
/// time, so that the eye can follow. `n`: how many pictures there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    pub at: u8,
}
/// The words are there for so long before anything joins them, and then it goes step by step. In milliseconds.
const WORDS: u64 = 300;
const STEP: u64 = 70;
impl Steps {
    pub fn all() -> Steps {
        Steps { at: u8::MAX }
    }
    pub fn pictures(self, n: usize) -> usize {
        n.min(self.at as usize)
    }
    pub fn yes(self, n: usize) -> bool {
        self.at as usize > n
    }
    pub fn no(self, n: usize) -> bool {
        self.at as usize > n + 1
    }
    /// The next step, and how long until it is time for the one after, if there is one.
    pub fn next(&mut self, n: usize) -> Option<u64> {
        self.at = self.at.saturating_add(1);
        (!self.no(n)).then_some(STEP)
    }
    pub const fn begins() -> u64 {
        WORDS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whoever_waits_comes_before_who_asks() {
        assert_eq!(first([Guest::Hint, Guest::Offer, Guest::Work]), Some(Guest::Work));
        assert_eq!(first([Guest::Hint, Guest::Offer]), Some(Guest::Offer));
        assert_eq!(first([]), None);
    }
    #[test]
    fn a_question_is_complete_after_its_last_answer() {
        let mut s = Steps::default();
        assert!(s.pictures(3) == 0 && !s.yes(3));
        let mut n = 1;
        while s.next(3).is_some() {
            n += 1;
        }
        assert_eq!(n, 5);
        assert!(s.pictures(3) == 3 && s.yes(3) && s.no(3));
        assert!(Steps::all().no(4) && Steps::all().pictures(4) == 4);
    }
}
