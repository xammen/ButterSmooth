//! Springs that can be interrupted at any moment without a jump, and the motion
//! tokens the shell is built from. No OS code.

pub mod glide;

use std::time::{Duration, Instant};

/// A mass-1 spring. `omega` is the undamped angular frequency in rad/s, `zeta` the damping ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub omega: f32,
    pub zeta: f32,
}

impl Spring {
    pub const fn new(omega: f32, zeta: f32) -> Self {
        Self { omega, zeta }
    }

    /// What Windows calls the period of a spring animation. Despite the name it is not the time of
    /// one oscillation but the inverse of the angular frequency (measured, not documented).
    pub fn period(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.omega)
    }

    /// Position and velocity `t` seconds after starting at `x0` with velocity `v0`.
    pub fn sample(&self, x0: f32, v0: f32, target: f32, t: f32) -> (f32, f32) {
        let (w, z, d) = (self.omega, self.zeta, x0 - target);
        if t <= 0.0 {
            return (x0, v0);
        }
        if (z - 1.0).abs() < 1e-3 {
            let c = v0 + w * d;
            let e = (-w * t).exp();
            return (target + (d + c * t) * e, (c - w * (d + c * t)) * e);
        }
        if z < 1.0 {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * t).exp();
            let b = (v0 + z * w * d) / wd;
            let (s, c) = (wd * t).sin_cos();
            let x = e * (d * c + b * s);
            let v = -z * w * x + e * wd * (b * c - d * s);
            return (target + x, v);
        }
        let q = w * (z * z - 1.0).sqrt();
        let (r1, r2) = (-z * w + q, -z * w - q);
        let c2 = (v0 - r1 * d) / (r2 - r1);
        let c1 = d - c2;
        let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
        (target + c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }

    /// Time until the envelope is within `eps` of the travelled distance.
    pub fn settle(&self, eps: f32) -> f32 {
        let decay = if self.zeta <= 1.0 { self.zeta * self.omega } else { self.omega * (self.zeta - (self.zeta * self.zeta - 1.0).sqrt()) };
        -eps.ln() / decay
    }

    pub fn overshoot(&self) -> f32 {
        if self.zeta >= 1.0 {
            0.0
        } else {
            (-self.zeta * std::f32::consts::PI / (1.0 - self.zeta * self.zeta).sqrt()).exp()
        }
    }
}

/// A value on a spring. Mirrors what the compositor runs, so a new target can start
/// from the exact position and velocity on screen.
#[derive(Clone, Copy, Debug)]
pub struct Animated {
    pub spring: Spring,
    from: f32,
    velocity: f32,
    target: f32,
    start: Instant,
    instant: bool,
}

impl Animated {
    pub fn new(value: f32) -> Self {
        Self { spring: Spring::new(15.0, 1.0), from: value, velocity: 0.0, target: value, start: Instant::now(), instant: true }
    }
    pub fn target(&self) -> f32 {
        self.target
    }
    pub fn at(&self, now: Instant) -> (f32, f32) {
        if self.instant {
            return (self.target, 0.0);
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        if t > self.spring.settle(0.0005) {
            return (self.target, 0.0);
        }
        self.spring.sample(self.from, self.velocity, self.target, t)
    }
    pub fn value(&self, now: Instant) -> f32 {
        self.at(now).0
    }
    /// How long until it is within `eps` of its target and stays there.
    pub fn left(&self, now: Instant, eps: f32) -> Duration {
        if self.settled(now) {
            return Duration::ZERO;
        }
        let gone = now.saturating_duration_since(self.start).as_secs_f32();
        const STEP: f32 = 0.004;
        let steps = ((self.spring.settle(0.0005) - gone) / STEP).max(0.0) as u32;
        let far = |i: &u32| (self.spring.sample(self.from, self.velocity, self.target, gone + *i as f32 * STEP).0 - self.target).abs() > eps;
        (0..=steps).rev().find(far).map_or(Duration::ZERO, |i| Duration::from_secs_f32((i + 1) as f32 * STEP))
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.instant || now.saturating_duration_since(self.start).as_secs_f32() > self.spring.settle(0.0005)
    }
    pub fn set(&mut self, value: f32) {
        *self = Self { target: value, from: value, velocity: 0.0, instant: true, ..*self };
    }
    /// Head for `target`, keeping position and velocity. Returns the starting velocity.
    pub fn go(&mut self, now: Instant, target: f32, spring: Option<Spring>) -> f32 {
        let Some(spring) = spring else {
            self.set(target);
            return 0.0;
        };
        let (x, v) = self.at(now);
        *self = Self { spring, from: x, velocity: v, target, start: now, instant: (x - target).abs() < 1e-4 && v.abs() < 1e-3 };
        v
    }
}

impl Animated {
    /// On its way to `target` from `x`, as fast as it was going there.
    pub fn launch(now: Instant, x: f32, speed: f32, target: f32, spring: Option<Spring>) -> Self {
        let Some(spring) = spring else { return Self::new(target) };
        Self { spring, from: x, velocity: speed, target, start: now, instant: (x - target).abs() < 1e-3 && speed.abs() < 1e-2 }
    }
    /// The same movement, that many times as large.
    pub fn scaled(self, by: f32) -> Self {
        Self { from: self.from * by, velocity: self.velocity * by, target: self.target * by, ..self }
    }
    /// The way it set out with, for whoever carries it out: from where, and how fast.
    pub fn start(&self) -> (f32, f32) {
        (self.from, self.velocity)
    }
}

/// The curve of every fade: a quick start and a long soft landing. Two points of a cubic Bézier curve.
pub const EASE: Curve = [(0.16, 1.0), (0.3, 1.0)];
/// For what is over in a few frames: with a quick start the first of them would bring nearly all of it.
pub const SOFT: Curve = [(1.0 / 3.0, 0.0), (2.0 / 3.0, 1.0)];
/// How what is new gets its light: it begins gently and takes its time to settle.
pub const GENTLE: Curve = [(0.3, 0.0), (0.2, 1.0)];
pub type Curve = [(f32, f32); 2];

/// Something appearing or disappearing, as the compositor does it, so that it can be asked how far it is.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    pub from: f32,
    pub to: f32,
    start: Instant,
    pub delay: Duration,
    pub time: Duration,
    pub curve: Curve,
}
impl Fade {
    pub fn still(v: f32) -> Fade {
        Fade { from: v, to: v, start: Instant::now(), delay: Duration::ZERO, time: Duration::ZERO, curve: EASE }
    }
    pub fn new(now: Instant, from: f32, to: f32, delay: Duration, time: Duration) -> Fade {
        Fade { from, to, start: now, delay, time, curve: EASE }
    }
    pub fn soft(self) -> Fade {
        Fade { curve: SOFT, ..self }
    }
    pub fn on(self, curve: Curve) -> Fade {
        Fade { curve, ..self }
    }
    pub fn at(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.start);
        if self.from == self.to || t >= self.delay + self.time {
            return self.to;
        }
        let x = t.saturating_sub(self.delay).as_secs_f32() / self.time.as_secs_f32();
        let axis = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..16 {
            let s = (lo + hi) / 2.0;
            *(if axis(s, self.curve[0].0, self.curve[1].0) < x { &mut lo } else { &mut hi }) = s;
        }
        self.from + (self.to - self.from) * axis(lo, self.curve[0].1, self.curve[1].1)
    }
}

/// A part of a longer movement. When many things follow one number from 0 to 1, each has its own stretch of it: they
/// set out one after another, and all of them turn around at once when the number does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub from: f32,
    pub to: f32,
}

impl Stage {
    /// All of it, for what moves in one piece.
    pub const WHOLE: Stage = Stage { from: 0.0, to: 1.0 };
    /// What makes room goes first.
    pub const GOING: Stage = Stage { from: 0.0, to: 0.34 };
    /// What only steps aside goes ahead of whatever comes in its place, and all the way with it.
    pub const ASIDE: Stage = Stage { from: 0.0, to: 0.62 };
    /// The `i`-th of what comes instead; there is time for five.
    pub fn coming(i: usize) -> Stage {
        let from = 0.18 + 0.075 * i.min(4) as f32;
        Stage { from, to: from + 0.5 }
    }
    /// How far this part is, from 0 to 1, with a soft start and landing.
    pub fn at(&self, p: f32) -> f32 {
        let t = ((p - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Springy,
    Calm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Speed {
    Relaxed,
    #[default]
    Normal,
    Snappy,
}

/// How much a surface may show that something changes on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register {
    /// A window somebody reads and works in: light does it, and at most one thing moves.
    Quiet,
    /// A small panel that comes and goes.
    Lively,
}
/// How a page changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Everything that finds another place, and the glass around it: one spring for all of them, without a swing, so
    /// they set out and come to rest together.
    pub glide: Option<Spring>,
    /// How far another page comes, in units of the interface, from where it lies, if nothing else moves.
    pub come: f32,
    /// How many times its own size something glides that is the light behind what is chosen, or looks different there.
    /// Further away it goes out here and on there.
    pub reach: f32,
    /// What goes. Quicker than what comes, or one would read two things at once.
    pub leave: Duration,
    /// How long what is new waits for what goes.
    pub gap: Duration,
    pub enter: Duration,
    /// The same thing in other colours.
    pub melt: Duration,
    /// After this nothing of a change moves by as much as a pixel.
    pub all: Duration,
}

/// Every duration and spring in the shell comes from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Motion {
    pub style: Style,
    pub speed: Speed,
    /// Windows' "Animation effects" is off: everything arrives at once.
    pub reduced: bool,
}

impl Motion {
    fn k(&self) -> f32 {
        match self.speed {
            Speed::Relaxed => 0.72,
            Speed::Normal => 1.0,
            Speed::Snappy => 1.4,
        }
    }
    fn spring(&self, omega: f32, zeta: f32) -> Option<Spring> {
        if self.reduced {
            return None;
        }
        let zeta = if self.style == Style::Calm { 1.0 } else { zeta };
        Some(Spring::new(omega * self.k(), zeta))
    }
    fn time(&self, ms: f32) -> Duration {
        if self.reduced {
            Duration::ZERO
        } else {
            Duration::from_secs_f32(ms / 1000.0 / self.k())
        }
    }
    /// How long a picture of the block of butter is seen that is meant to be there for so many milliseconds.
    pub fn frame(&self, ms: u16) -> Duration {
        self.time(ms as f32)
    }
    /// The bar turns into something else: what was on it goes, and after so long the other comes in as much time.
    pub fn turning_out(&self) -> Duration {
        self.time(130.0)
    }
    pub fn turning_in(&self) -> (Duration, Duration) {
        (self.time(240.0), self.time(100.0))
    }
    /// The screen gets dark around what is to be taken, and light again.
    pub fn dusk(&self) -> Duration {
        self.time(350.0)
    }
    /// What is bright goes from one window to the next.
    pub fn seek(&self) -> Duration {
        self.time(240.0)
    }
    /// It begins to be bright, or ends.
    pub fn shine(&self) -> Duration {
        self.time(275.0)
    }
    /// The magnifier.
    pub fn glimpse(&self) -> Duration {
        self.time(140.0)
    }
    /// A picture that was taken goes to the bar, and back to where it was taken.
    pub fn homing(&self) -> (Duration, Duration) {
        (self.time(560.0), self.time(460.0))
    }
    /// The camera of a small picture, and what goes along with it: slow enough to be followed.
    pub fn travel(&self) -> Option<Spring> {
        self.spring(10.5, 1.0)
    }
    /// A widget growing into a panel, an island opening.
    pub fn panel(&self) -> Option<Spring> {
        self.spring(15.0, 0.78)
    }
    /// The dock joining the edge of the screen, and leaving it again.
    pub fn dock(&self) -> Option<Spring> {
        self.spring(14.0, 0.86)
    }
    /// A panel growing out of the icon it belongs to.
    pub fn unfold(&self) -> Option<Spring> {
        self.spring(20.0, 0.84)
    }
    /// One that is called away while it still grows comes to a stop.
    pub fn halt(&self) -> Option<Spring> {
        self.spring(30.0, 1.0)
    }
    /// The way of a panel back to its icon. It fades and shrinks from the first moment to the last.
    pub fn folding(&self) -> Duration {
        self.time(170.0)
    }
    /// Shrinking back never overshoots: a bounce on the way out reads as a glitch.
    pub fn retreat(&self) -> Option<Spring> {
        self.spring(19.0, 1.0)
    }
    /// The bar making room, or closing up: its edges, every widget and every icon on it take this one, or they would
    /// come apart on the way. A spring without any swing creeps over its last pixels, which looks like a hitch at the
    /// end; this one swings by a seventh of a percent, which nobody can see, and arrives in half the time.
    pub fn room(&self) -> Option<Spring> {
        self.spring(20.0, 0.9)
    }
    /// The bar growing into the welcome, for the first time or from one step of it to the next; it and all of the bar take this one, for
    /// they are one body. And back into the bar.
    pub fn body(&self, first: bool) -> Option<Spring> {
        if first {
            self.spring(17.0, 0.8)
        } else {
            self.spring(18.0, 0.83)
        }
    }
    pub fn bodiless(&self) -> Option<Spring> {
        self.spring(14.5, 1.0)
    }
    /// How long that can be seen.
    pub fn making_room(&self) -> Duration {
        self.time(340.0)
    }
    /// An open island becoming small again, and its neighbours closing up. Quicker than it opened.
    pub fn shut(&self) -> Option<Spring> {
        self.spring(26.0, 1.0)
    }
    /// The frame around what is chosen: there at once, without a swing, so fast keys are never ahead of it.
    pub fn ring(&self) -> Option<Spring> {
        self.spring(46.0, 1.0)
    }
    /// The ground of the window that is chosen with Alt+Tab. It has arrived before the next key can be pressed.
    pub fn mark(&self) -> Option<Spring> {
        self.spring(60.0, 1.0)
    }
    /// Something in the bar turning into its controls, and back.
    pub fn morph(&self) -> Option<Spring> {
        self.spring(17.0, 1.0)
    }
    /// Dragged things finding their place, icon magnification.
    pub fn follow(&self) -> Option<Spring> {
        self.spring(22.0, 0.82)
    }
    /// A bar that fills, and one that says something else now. Slower than what it lies on, so it can be followed.
    pub fn pour(&self) -> Option<Spring> {
        self.spring(9.0, 1.0)
    }
    /// The light that says that something is full again: how long it waits for the bar, and how long it takes to go.
    pub fn gleam(&self) -> (Duration, Duration) {
        (self.time(260.0), self.time(900.0))
    }
    /// How a page changes. All numbers of that are here.
    pub fn manner(&self, r: Register) -> Manner {
        // Who likes it calm has it quiet everywhere.
        let quiet = r == Register::Quiet || self.style == Style::Calm;
        let (omega, come, leave, gap, enter, melt) = if quiet { (28.0, 0.0, 90.0, 20.0, 180.0, 160.0) } else { (30.0, 4.0, 80.0, 0.0, 170.0, 130.0) };
        Manner {
            glide: self.spring(omega, 1.0),
            come,
            reach: if quiet { 1.5 } else { f32::INFINITY },
            leave: self.time(leave),
            gap: self.time(gap),
            enter: self.time(enter),
            melt: self.time(melt),
            all: self.time(320.0),
        }
    }
    /// The same for what comes into the bar: it waits until its neighbours have made most of the room it needs, or it would
    /// lie on them.
    pub fn row(&self) -> Manner {
        Manner { gap: self.time(110.0), ..self.manner(Register::Lively) }
    }
    /// Words that say something about what is pointed at. From one thing to the next they take the place of each other on one
    /// line: those that go, how long the others wait for them, and those that come.
    pub fn word_out(&self) -> Duration {
        self.time(90.0)
    }
    pub fn word_gap(&self) -> Duration {
        self.time(8.0)
    }
    pub fn word_in(&self) -> Duration {
        self.time(150.0)
    }
    /// The line in the panel of a call follows a voice: quick to rise, slow to sink. This takes the lumps out of the levels, which are
    /// read twenty times a second, so it never swings beyond them.
    pub fn voice(&self, up: bool) -> Option<Spring> {
        // As quick at any speed: a voice does not go by that.
        (!self.reduced).then(|| Spring::new(if up { 17.0 } else { 7.5 }, 1.0))
    }
    /// One end of it is switched off, or on again.
    pub fn voice_off(&self) -> Duration {
        self.time(260.0)
    }
    pub fn content_in(&self) -> Duration {
        self.time(150.0)
    }
    pub fn content_out(&self) -> Duration {
        self.time(80.0)
    }
    pub fn popover(&self) -> Duration {
        self.time(140.0)
    }
    /// All colours turning into others. Nothing moves in that, so it also happens where nothing should: only shorter.
    pub fn turn(&self) -> Duration {
        if self.reduced {
            return Duration::from_millis(120);
        }
        self.time(360.0)
    }
    /// Coming over the edge of the screen. `near` is 1 at the pointer and falls to 0 far from it:
    /// what is close swings the most, so the bar looks fullest where the pointer is.
    pub fn emerge(&self, near: f32) -> Option<Spring> {
        self.spring(23.0 + 4.0 * near, 0.78 - 0.24 * near)
    }
    /// Going back over it.
    pub fn sink(&self) -> Option<Spring> {
        self.spring(24.0, 1.0)
    }
    /// When the wave that starts at the pointer gets `far` away from it.
    pub fn wave(&self, far: f32) -> Duration {
        self.time((far / 8.0).clamp(0.0, 120.0))
    }
    /// The bar spreading out from the block of butter, once, when it comes. It never goes further than where it stays.
    /// The second one is for its height, which is there first.
    pub fn spread(&self) -> (Option<Spring>, Option<Spring>) {
        (self.spring(9.0, 1.0), self.spring(22.0, 1.0))
    }
    /// The bare ground of a bar that reaches from one side of the screen to the other, coming to light over the taskbar of
    /// Windows. That one is gone by the end of it.
    pub fn ground(&self) -> Duration {
        self.time(230.0)
    }
    /// It is as tall as that taskbar until windows have found their new size, and then goes along with them.
    pub fn settle(&self) -> Option<Spring> {
        self.spring(16.0, 1.0)
    }
    /// What lies on that ground, one after the other: how long it takes from one end of the bar to the other, how long each
    /// of them takes to be seen, and how it rises into its place.
    pub fn tide(&self) -> (Duration, Duration, Option<Spring>) {
        (self.time(640.0), self.time(360.0), self.spring(11.0, 1.0))
    }
    /// All of it at once, where there was a bar only a moment ago.
    pub fn soft(&self) -> Duration {
        self.time(260.0)
    }
    /// How much later it comes on a screen that is so many screens away.
    pub fn ripple(&self, far: f32) -> Duration {
        self.time(60.0 * far)
    }
    /// How long the block falls before that. For those who like it calm it only settles.
    pub fn landing(&self) -> Duration {
        self.time(240.0)
    }
    /// What lies on the bar comes up behind its edge: how it finds its place, and how long it takes to be seen.
    pub fn wake(&self) -> (Option<Spring>, Duration) {
        (self.spring(14.0, 1.0), self.time(300.0))
    }
    /// The bar goes back into the block, when the program is closed.
    pub fn farewell(&self) -> Duration {
        if self.reduced {
            return Duration::ZERO;
        }
        // Whoever has it slower everywhere does not have to wait for this.
        self.time(220.0).min(Duration::from_millis(230))
    }
    /// Something small that was let go, or has just appeared.
    pub fn bounce(&self) -> Option<Spring> {
        self.spring(25.0, 0.42)
    }
    /// What hangs on the pointer swings back.
    pub fn swing(&self) -> Option<Spring> {
        self.spring(13.0, 0.5)
    }
    /// One hop of an icon, from the ground to the ground.
    pub fn hop(&self) -> Duration {
        if self.style == Style::Calm {
            Duration::ZERO
        } else {
            self.time(520.0)
        }
    }
    /// Light spreading from a click.
    pub fn bloom(&self) -> Duration {
        self.time(420.0)
    }
    /// A picture on its way across the screen; not at all for those who like it calm.
    pub fn flight(&self) -> Duration {
        if self.style == Style::Calm {
            Duration::ZERO
        } else {
            self.time(560.0)
        }
    }
    /// The words of a song go on by a line. `far`: how many lines below the one that is sung. Those further down follow a
    /// little later, as if they hung on each other. Who likes it calm sees them move as one.
    pub fn verse(&self, far: f32) -> Option<Spring> {
        let far = if self.style == Style::Calm { 0.0 } else { far.clamp(0.0, 6.0) };
        self.spring(12.5 - 0.85 * far, 0.9)
    }
    /// The same in the bar, where there is only one line and no room to swing.
    pub fn line(&self) -> Option<Spring> {
        self.spring(19.0, 1.0)
    }
    pub fn verse_out(&self) -> Duration {
        self.time(130.0)
    }
    pub fn verse_in(&self) -> Duration {
        self.time(210.0)
    }
    /// Hover and press feedback drawn by the app itself.
    pub fn feedback(&self) -> Option<Spring> {
        self.spring(32.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_and_overshoots_as_configured() {
        let s = Spring::new(15.0, 0.7);
        let peak = (0..2000).map(|i| s.sample(0.0, 0.0, 1.0, i as f32 / 1000.0).0).fold(0.0, f32::max);
        assert!((peak - 1.0 - s.overshoot()).abs() < 1e-3);
        assert!((s.sample(0.0, 0.0, 1.0, 3.0).0 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn it_is_there_when_it_says_so() {
        let t0 = Instant::now();
        for z in [0.5, 0.78, 1.0, 1.6] {
            let mut a = Animated::new(0.0);
            assert_eq!(a.left(t0, 1.0), Duration::ZERO);
            a.go(t0, 300.0, Some(Spring::new(21.0, z)));
            let there = a.left(t0, 1.0);
            assert!((a.value(t0 + there - Duration::from_millis(4)) - 300.0).abs() > 1.0, "{z}: not sooner");
            for ms in (0..1000).step_by(5) {
                assert!((a.value(t0 + there + Duration::from_millis(ms)) - 300.0).abs() <= 1.0, "{z}: and it stays");
            }
            let later = a.left(t0 + there / 2, 1.0);
            assert!(later.abs_diff(there / 2) <= Duration::from_millis(5), "{z}: {later:?} of {there:?}");
        }
    }
    #[test]
    fn velocity_is_the_derivative() {
        for z in [0.5, 0.8, 1.0, 1.6] {
            let s = Spring::new(12.0, z);
            let h = 1e-3;
            for t in [0.05f32, 0.2, 0.5] {
                let d = (s.sample(3.0, -4.0, 8.0, t + h).0 - s.sample(3.0, -4.0, 8.0, t - h).0) / (2.0 * h);
                assert!((d - s.sample(3.0, -4.0, 8.0, t).1).abs() < 0.05, "zeta {z} t {t}");
            }
        }
    }

    #[test]
    fn interrupting_does_not_jump() {
        let t0 = Instant::now();
        let mut a = Animated::new(0.0);
        a.go(t0, 100.0, Some(Spring::new(15.0, 0.75)));
        let mid = t0 + Duration::from_millis(90);
        let (x, v) = a.at(mid);
        a.go(mid, 20.0, Some(Spring::new(19.0, 1.0)));
        let (x2, v2) = a.at(mid);
        assert!((x - x2).abs() < 1e-3 && (v - v2).abs() < 1e-2 && v > 0.0);
    }

    #[test]
    fn reduced_motion_is_instant() {
        let m = Motion { reduced: true, ..Default::default() };
        assert!(m.panel().is_none() && m.content_in().is_zero());
        let mut a = Animated::new(0.0);
        a.go(Instant::now(), 5.0, m.panel());
        assert_eq!(a.value(Instant::now()), 5.0);
    }

    #[test]
    fn the_wave_starts_at_the_pointer() {
        let m = Motion::default();
        assert!(m.wave(0.0).is_zero() && m.wave(-5.0).is_zero());
        assert!(m.wave(100.0) < m.wave(300.0) && m.wave(1e6) <= Duration::from_millis(121));
        assert!(m.emerge(1.0).unwrap().overshoot() > m.emerge(0.0).unwrap().overshoot());
    }

    #[test]
    fn stages_follow_each_other_and_all_arrive() {
        let all: Vec<Stage> = (0..5).map(Stage::coming).collect();
        for s in all.iter().chain([&Stage::GOING, &Stage::ASIDE]) {
            assert_eq!((s.at(-0.1), s.at(0.0), s.at(1.0)), (0.0, 0.0, 1.0));
            assert!((0..100).all(|i| s.at(i as f32 / 100.0) <= s.at((i + 1) as f32 / 100.0)));
        }
        for i in 0..=10 {
            let p = i as f32 / 10.0;
            assert!(all.windows(2).all(|s| s[0].at(p) >= s[1].at(p)));
        }
    }

    /// What the bar does when an app closes: the edges, the widgets and the icons each go their own way, some of them
    /// twice in a row. At no moment may one of them be ahead of another.
    #[test]
    fn making_room_is_one_movement_and_ends() {
        let s = Motion::default().room().unwrap();
        // Half a pixel of the longest way there is.
        assert!(s.overshoot() * 300.0 < 0.5);
        let end = Motion::default().making_room().as_secs_f32();
        for t in [end, end + 0.05, end + 0.2] {
            assert!((s.sample(110.0, 0.0, 0.0, t).0).abs() < 0.5, "{t}");
        }
        let (t0, ms) = (Instant::now(), Duration::from_millis);
        let ways = [21.0, -21.0, -42.0, 300.0];
        let mut all = ways.map(|_| Animated::new(0.0));
        let mut last = [0.0; 4];
        for i in 0..80u64 {
            let now = t0 + ms(i * 8);
            // Another app closes while the first is still leaving, and a third.
            if let Some(n) = [0, 11, 25].iter().position(|at| *at == i) {
                all.iter_mut().zip(ways).for_each(|(a, w)| _ = a.go(now, w * (n + 1) as f32, Some(s)));
            }
            let at = [0, 1, 2, 3].map(|k| all[k].value(now));
            for k in 0..4 {
                assert!((at[k] / ways[k] - at[0] / ways[0]).abs() < 1e-3, "{at:?}");
                assert!((at[k] - last[k]).abs() <= ways[k].abs() * 0.16, "a jump at {}: {last:?} {at:?}", i * 8);
            }
            last = at;
        }
        assert_eq!(last, ways.map(|w| w * 3.0));
    }

    #[test]
    fn closing_is_quicker_than_opening() {
        for speed in [Speed::Relaxed, Speed::Normal, Speed::Snappy] {
            for style in [Style::Springy, Style::Calm] {
                let m = Motion { style, speed, reduced: false };
                // Until an eye would call it open.
                assert!(m.folding().as_secs_f32() < m.unfold().unwrap().settle(0.02));
                assert!(m.shut().unwrap().settle(0.02) < m.panel().unwrap().settle(0.02));
            }
        }
        assert!(Motion { reduced: true, ..Default::default() }.folding().is_zero());
    }

    #[test]
    fn a_change_comes_to_rest_together() {
        for (speed, register) in [Speed::Relaxed, Speed::Normal, Speed::Snappy].into_iter().flat_map(|s| [(s, Register::Quiet), (s, Register::Lively)]) {
            let m = Motion { speed, ..Default::default() };
            let (c, k) = (m.manner(register), m.time(1000.0).as_secs_f32());
            let s = c.glide.unwrap();
            assert_eq!(s.overshoot(), 0.0);
            let left = |t: f32| s.sample(1.0, 0.0, 0.0, t * k).0;
            // Nearly there when the new words are, and over when it says so, even across 500 pixels.
            let shown = (c.gap + c.enter).as_secs_f32() / k;
            assert!(left(shown) < 0.05 && left(shown) > 0.0, "{}", left(shown));
            assert!(500.0 * left(c.all.as_secs_f32() / k) < 1.0);
            assert!(c.leave * 2 < c.enter + c.gap);
            // Quick: what is new is there for the eye within a quarter of a second.
            assert!(shown < 0.25);
        }
        let none = Motion { reduced: true, ..Default::default() }.manner(Register::Lively);
        assert!(none.glide.is_none() && none.all.is_zero());
    }

    #[test]
    fn who_likes_it_calm_has_it_quiet_everywhere() {
        let m = Motion { style: Style::Calm, ..Default::default() };
        assert_eq!(m.manner(Register::Lively), Motion::default().manner(Register::Quiet));
        assert_ne!(Motion::default().manner(Register::Lively), Motion::default().manner(Register::Quiet));
    }

    #[test]
    fn a_fade_can_be_taken_over_halfway() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let f = Fade::new(t, 0.0, 1.0, ms(40), ms(100));
        assert_eq!((f.at(t), f.at(t + ms(40)), f.at(t + ms(140))), (0.0, 0.0, 1.0));
        assert!((0..14).all(|i| f.at(t + ms(i * 10)) <= f.at(t + ms(i * 10 + 10))));
        // The curve of (0.16, 1) and (0.3, 1) is at 0.94 of its way after half of its time.
        assert!((f.at(t + ms(90)) - 0.97).abs() < 0.03, "{}", f.at(t + ms(90)));
        let back = Fade::new(t + ms(50), f.at(t + ms(50)), 0.0, ms(0), ms(70));
        assert!((back.at(t + ms(50)) - f.at(t + ms(50))).abs() < 1e-4);
    }

    #[test]
    fn calm_never_overshoots() {
        let m = Motion { style: Style::Calm, ..Default::default() };
        assert_eq!(m.panel().unwrap().overshoot(), 0.0);
        assert_eq!(m.emerge(1.0).unwrap().overshoot(), 0.0);
        assert!(m.hop().is_zero());
    }
}
