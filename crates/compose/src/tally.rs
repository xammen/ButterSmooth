//! What has been done on this thread so far, for whoever measures. Counting costs nothing worth mentioning.
use std::cell::Cell;

#[derive(Clone, Copy)]
pub enum What {
    /// A layer was painted.
    Paint,
    /// And how many pixels that were.
    Pixels,
    /// The system made a new surface for one.
    Surface,
    /// Somebody wanted to know how large a text is, and it had to be laid out for that.
    Text,
    /// The bar of one screen was laid out.
    Layout,
    /// All of one screen was brought in line with the state.
    Refresh,
    /// The compositor was told where something is, or where it goes.
    Move,
}
pub const KINDS: usize = What::Move as usize + 1;
thread_local!(static SUMS: Cell<[u64; KINDS]> = const { Cell::new([0; KINDS]) });

pub fn add(what: What, n: u64) {
    let mut s = SUMS.get();
    s[what as usize] += n;
    SUMS.set(s);
}
pub fn sums() -> [u64; KINDS] {
    SUMS.get()
}
