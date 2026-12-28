//! How fast the clock of the compositor goes.
//!
//! It is not ours. On a screen with 360 pictures a second it is 8 % ahead: an animation of ten seconds is over after 9.27. Nobody
//! sees that in something short, and what is short has been judged by eye as it is. But the hand of a clock was five seconds wrong
//! after a minute, and what the waves of the music were told next lay in the past after the first second, so they only jumped. So
//! whatever goes on and on is given its time with `lasting`.
use crate::glass::span;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::UI::Composition::*;

/// Three animations begin together, and what counts is how long after the one the next is over: when they really begin nobody knows,
/// for that waits until this thread has done what it is doing. The end is heard a few milliseconds late, which is less than a
/// thousandth of it. Both halves have to say the same, or something came in between.
const FIRST: Duration = Duration::from_millis(800);
const LONG: Duration = Duration::from_secs(4);
const SAME: f64 = 0.005;
/// So long it is believed. If other screens come the program hears of it, so this is for what nobody thought of.
const AGAIN: Duration = Duration::from_secs(600);

struct Look {
    since: Instant,
    /// When each of them was over.
    ends: Vec<Instant>,
    /// Without them it would be over at once.
    _keep: (CompositionPropertySet, [CompositionScopedBatch; 3]),
}
thread_local! {
    /// How many seconds pass for the compositor in one of ours, and when that was found out with the screens there are. Every
    /// compositor belongs to one thread, and Windows has one for all.
    static PACE: Cell<(f64, Option<Instant>)> = const { Cell::new((1.0, None)) };
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}

/// As far as anybody knows.
pub fn pace() -> f64 {
    PACE.get().0
}
pub fn known() -> bool {
    PACE.get().1.is_some()
}
/// So much of our time, as the compositor has to be told it.
pub fn lasting(d: Duration) -> TimeSpan {
    span(d.mul_f64(pace()))
}
/// Look how fast it goes now, unless that is known or somebody looks already. It takes a while, and the compositor is awake meanwhile.
pub fn measure(c: &Compositor) -> Result<()> {
    if PACE.get().1.is_some_and(|t| t.elapsed() < AGAIN) {
        return Ok(());
    }
    // The one before was never heard of again: the computer slept, or there was no picture.
    if LOOK.with_borrow(|l| l.as_ref().is_some_and(|l| l.since.elapsed() < 4 * LONG)) {
        return Ok(());
    }
    let (props, since) = (c.CreatePropertySet()?, Instant::now());
    let one = |name: &HSTRING, time: Duration| {
        props.InsertScalar(name, 0.0)?;
        let (a, batch) = (c.CreateScalarKeyFrameAnimation()?, c.CreateScopedBatch(CompositionBatchTypes::Animation)?);
        a.InsertKeyFrame(1.0, 1.0)?;
        a.SetDuration(span(time))?;
        batch.Completed(&TypedEventHandler::new(move |_, _| {
            over(since, Instant::now());
            Ok(())
        }))?;
        props.StartAnimation(name, &a)?;
        batch.End()?;
        Ok::<_, Error>(batch)
    };
    let all = [one(h!("a"), FIRST)?, one(h!("b"), FIRST + LONG)?, one(h!("c"), FIRST + 2 * LONG)?];
    LOOK.set(Some(Look { since, ends: vec![], _keep: (props, all) }));
    Ok(())
}
fn over(since: Instant, now: Instant) {
    let ends = LOOK.with_borrow_mut(|l| {
        // Another screen has come meanwhile, and it does not count.
        let l = l.as_mut().filter(|l| l.since == since)?;
        l.ends.push(now);
        <[Instant; 3]>::try_from(&l.ends[..]).ok()
    });
    if let Some([a, b, c]) = ends {
        LOOK.set(None);
        if let Some(p) = of([b - a, c - b]) {
            PACE.set((p, Some(now)));
        }
    }
}
fn of(halves: [Duration; 2]) -> Option<f64> {
    let [a, b] = halves.map(|t| LONG.as_secs_f64() / t.as_secs_f64().max(0.001));
    // Farther off it was not the clock: the computer slept, or nothing was shown.
    ((0.8..1.25).contains(&a) && (a / b - 1.0).abs() < SAME).then_some((a + b) / 2.0)
}
/// There are other screens now, and it may go otherwise.
pub fn again(c: &Compositor) -> Result<()> {
    LOOK.set(None);
    PACE.set((pace(), None));
    measure(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_can_be_a_clock_is_one() {
        let ms = |a, b| of([Duration::from_millis(a), Duration::from_millis(b)]);
        assert!((ms(3706, 3706).unwrap() - 1.0793).abs() < 0.0001 && ms(3700, 3712).is_some());
        // It slept, nothing was shown, and something took a while.
        assert_eq!((ms(10_000, 10_000), ms(0, 0), ms(3706, 3806)), (None, None, None));
        let since = Instant::now();
        // Nobody asked for these any more.
        (1..4).for_each(|i| over(since, since + i * Duration::from_millis(3706)));
        assert!(!known() && pace() == 1.0 && lasting(LONG).Duration == 40_000_000);
    }
}
