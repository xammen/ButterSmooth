// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! New versions, from the first word about one until the next copy of the program has taken over: what the packet in the bar does
//! and says, and what a click on it leads to. Fetching and changing over are in `update.rs`, what the packet looks like in
//! `packet.rs`, when it makes itself noticed in `core/packet.rs`.
use crate::acts::At;
use crate::app::{file, App, Tick, LOOK};
use crate::guard;
use crate::overlay::{Side, Slot};
use crate::state::*;
use crate::update::{self, Answer, Step};
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::packet::{Lure, Say, FREE, STANDS};
use smooth_core::release::{Busy, News, Trouble, Version};
use smooth_core::store::{self, KeptTimer};
use smooth_core::writer::DISK;
use smooth_platform::web::Leash;
use smooth_platform::{stage, trace, util, wins};
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The bar has come, its icons have landed and the first of everything is painted: before that nothing small may happen.
const SETTLED: u64 = 1400;
/// The copy before is gone, and the bar just lies there: only then something moves on it again, in milliseconds.
const STILL: u64 = 700;
const TWICE: Duration = Duration::from_millis(500);
/// For how long the butter waits until somebody can see it. After that it would be about nothing any more.
const KEEPS: Duration = Duration::from_secs(10 * 60);
/// If nobody notices that it is free, it is looked at this often meanwhile, in milliseconds.
const LOOKS: u64 = 30_000;

#[cfg(test)]
mod live;
mod notes;

#[derive(Default)]
pub struct Newer {
    /// The copy before, as long as it is not known to be gone, and since when it may go.
    pub before: Option<(u32, Instant)>,
    /// Gives up what is being fetched.
    leash: Arc<Leash>,
    /// Which attempt this is: what is heard of an earlier one is not wanted any more.
    run: u64,
    begun: Option<Instant>,
    /// Since when the new version has been in place, and is to come.
    waits: Option<Instant>,
    lure: Lure,
    /// What it offered itself with last.
    last: Option<usize>,
    /// The first moment after an update is still to come.
    pub fresh: bool,
    /// Something is due and cannot be seen now.
    held: Option<Held>,
    /// Since when the butter has been waiting.
    kept: Option<Instant>,
    /// It is over, and is to be said.
    done: bool,
    /// It waits until it is in nobody’s way, and will say then that it is ready.
    ready: bool,
    /// How long what it says can be read, once it has written it.
    stays: u64,
    /// Instead of what somebody is really doing.
    #[cfg(test)]
    pub busy: Option<Busy>,
}

#[derive(Clone, Copy)]
struct Held {
    why: &'static str,
    /// It is something of our own, so its end is noticed at once. Whatever else it is, Windows has to be asked.
    near: bool,
    looked: Instant,
}

impl App {
    /// Whoever has been through the new welcome, or does not want to, is not asked about it any more.
    pub fn rewelcomed(&mut self) {
        if std::mem::take(&mut self.memory.unwelcomed) {
            self.remember();
        }
    }
    /// Whether the notes ask that, as things are now. A copy that never welcomes anybody by itself does not offer it either.
    pub fn may_ask_again(&self) -> bool {
        let shows = !self.run.hands_off && !self.run.trial || cfg!(test);
        shows && self.memory.asks_again(Version::own()) && self.st.cfg.general.welcomed && self.st.tour.is_none() && self.st.asked.is_none()
    }
    fn remember(&self) {
        DISK.keep(update::memory_file(), self.memory.clone());
    }

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    pub fn arrived(&mut self) {
        self.still_awake();
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { paused: t.paused.then_some(left), ..Timer::new(t.total, left, t.focus, util::local_now()) });
            }
        }
        let was = self.memory.clone();
        let (own, now) = (Version::own(), util::now());
        let news = self.memory.begin(own, self.st.cfg.general.welcomed, now);
        // Who has not looked after a day does not want to.
        let left = self.memory.when + STANDS - now;
        if self.memory.unread && left <= 0 {
            self.memory.seen();
        }
        if self.memory != was {
            crate::install::refresh();
            self.remember();
        }
        let u = &mut self.st.update;
        (u.news, u.hushed, u.papers) = (self.memory.unread, self.memory.hushed, self.memory.papers(own));
        self.st.update.asks = self.may_ask_again();
        if self.st.update.news {
            self.after(Tick::Stale, left as u64 * 1000);
        }
        self.newer.fresh = news == Some(News::Updated);
        self.st.update.landing = self.newer.fresh;
        if self.newer.fresh {
            self.after(Tick::Lure, SETTLED);
        }
        // The Store sees to a package.
        if !self.st.packaged {
            // There is no hurry, and maybe no network yet.
            self.after(Tick::Update, 40_000);
            // By then the old copy has seen that this one is well.
            self.after(Tick::Clean, 40_000);
        }
        if let Some(News::Failed(v)) = news {
            self.say_update(tr("The update did not work"), &tr("Version {} did not start. You still have version {}.").replacen("{}", &v, 1).replacen("{}", &own.to_string(), 1));
        }
        self.dirty |= topic::UPDATE;
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if self.st.packaged {
            return;
        }
        if !self.st.update.busy() && self.st.update.stage != Stage::Held {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            update::look(&self.link);
        }
        if self.st.cfg.general.updates {
            // The only start there is when this was switched on after the program had started.
            self.later(Tick::Update, LOOK);
        }
    }
    pub fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        let held = u.stage == Stage::Held;
        let had = u.newer().map(|r| r.version);
        if !held {
            u.stage = Stage::Rest;
        }
        match a {
            Answer::Newest(r) => {
                if held && had != Some(r.version) {
                    // The one that waits is old already.
                    u.stage = Stage::Rest;
                    update::forget();
                }
                (u.release, u.looked) = (Some(r), Some(util::local_now()));
            }
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(Trouble::Silence.says());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        // One that did not start here comes back only when somebody asks for it.
        if !self.memory.fine(v) {
            if !asked {
                self.st.update.release = None;
                return;
            }
            self.memory.bad.clear();
        }
        let new = self.memory.tell(v);
        if asked {
            // Whoever looks for it wants to see it.
            self.memory.hushed = false;
        }
        self.remember();
        self.st.update.hushed = self.memory.hushed;
        if self.st.update.sign() == Some(Sign::Offer) && had != Some(v) {
            self.newer.lure = Lure::new(!new);
            self.later(Tick::Lure, self.newer.lure.wait());
        }
    }

    /// What somebody is in the middle of.
    fn in_the_middle_of(&self) -> Busy {
        #[cfg(test)]
        if let Some(b) = self.newer.busy {
            return b;
        }
        // On a stage nothing of what is really there counts.
        let real = !stage::on() && !self.run.hands_off;
        Busy { locked: real && util::locked(), covered: self.game || !self.covered.is_empty() || real && wins::presenting() }
    }
    /// Why nothing may be heard now, in the words of the log. From a stage nobody sees it would come out of the speakers of whoever works
    /// here.
    pub fn wants_silence(&self) -> Option<&'static str> {
        if stage::on() || self.run.hands_off {
            Some("this is a stage nobody sees")
        } else {
            self.out_of_place()
        }
    }
    /// A call or an open microphone is no reason: that is what the user wants, and the music is quiet.
    fn out_of_place(&self) -> Option<&'static str> {
        let b = self.in_the_middle_of();
        match () {
            _ if b.locked => Some("the computer is locked"),
            _ if self.game => Some("a game runs"),
            _ if b.covered => Some("something is full screen"),
            _ => None,
        }
    }
    /// The part of `hidden_by` that is known without asking Windows.
    fn covered_by(&self) -> Option<&'static str> {
        Some(match () {
            // The settings are a window like any other.
            _ if self.shown.panel.is_some() && !self.in_window() => "a panel is open",
            _ if self.shown.menu.is_some() => "a menu is open",
            _ if self.st.arranging.is_some() => "the bar is being arranged",
            _ if self.game => "a game runs",
            _ if self.covered.contains(&self.st.main) => "something is full screen",
            _ if self.main_screen().is_none() => "the bar is out of sight",
            _ => return None,
        })
    }
    /// Why nothing small could be seen at the packet now. In the words of the log. A call is no reason: all of it is silent.
    fn hidden_by(&self) -> Option<&'static str> {
        self.covered_by().or_else(|| {
            let b = self.in_the_middle_of();
            // Full screen somewhere else is in nobody's way here, unless it is shown to others.
            let here = b.covered && (self.covered.is_empty() || !stage::on() && !self.run.hands_off && wins::presenting());
            if b.locked {
                Some("the computer is locked")
            } else {
                here.then_some("something is presented")
            }
        })
    }
    fn saves(&self) -> bool {
        self.st.battery.as_ref().is_some_and(|b| b.saver)
    }
    /// Why the packet may not move or speak now.
    fn held_by(&self) -> Option<&'static str> {
        let quiet = || self.quiet().then_some("nobody wants to be disturbed");
        self.hidden_by().or_else(quiet).or_else(|| self.saves().then_some("the battery is being saved"))
    }
    /// It has to wait: `what` it is about. Said once for each reason.
    fn holds(&mut self, what: &str, why: &'static str) {
        if self.newer.held.is_none_or(|h| h.why != why) {
            trace::late(&format!("{what}: {why}"));
        }
        self.newer.held = Some(Held { why, near: self.covered_by().is_some(), looked: Instant::now() });
    }
    /// Looked at after everything that happens, as long as something waits: as soon as nothing is in its way any more, it comes.
    pub fn packet_is_free(&mut self) {
        let Some(h) = self.newer.held else { return };
        if h.near && self.covered_by().is_some() || !h.near && h.looked.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.newer.held = Some(Held { near: false, looked: Instant::now(), ..h });
        if (if self.newer.fresh { self.hidden_by() } else { self.held_by() }).is_none() {
            self.newer.held = None;
            self.later(Tick::Lure, FREE);
        }
    }

    /// The packet, or its bubble.
    pub fn packet_clicked(&mut self, at: At) {
        self.bubble_goes();
        match self.st.update.sign() {
            Some(Sign::Offer) => self.fetch_update(),
            // The second half of a double click does not mean the opposite.
            Some(Sign::Loading(_)) if self.newer.begun.is_some_and(|t| t.elapsed() < TWICE) => {}
            Some(Sign::Loading(_)) => self.cancel_update(),
            // Whoever clicks now knows what else is going on.
            Some(Sign::Held) => self.change_over(),
            Some(Sign::News) => self.act(Act::Open(What::Update), at),
            Some(Sign::Restarting) | None => {}
        }
    }
    pub fn hush_packet(&mut self) {
        self.bubble_goes();
        match self.st.update.sign() {
            Some(Sign::News) => self.news_seen(),
            Some(s) => {
                if matches!(s, Sign::Loading(_)) {
                    self.cancel_update();
                }
                if s == Sign::Held {
                    self.st.update.stage = Stage::Rest;
                    update::forget();
                }
                (self.memory.hushed, self.st.update.hushed) = (true, true);
                self.cancel(Tick::Lure);
                self.remember();
            }
            None => {}
        }
        self.dirty |= topic::UPDATE;
    }
    pub fn fetch_update(&mut self) {
        if self.st.update.stage == Stage::Held {
            return self.change_over();
        }
        let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) else { return };
        self.cancel(Tick::Lure);
        self.newer.run += 1;
        self.newer.begun = Some(Instant::now());
        self.newer.leash = Default::default();
        self.st.update.stage = Stage::Fetching(0.0);
        self.dirty |= topic::UPDATE;
        update::fetch(&self.link, r, self.newer.run, self.newer.leash.clone());
        self.packet_says(Say::Coming);
        self.retell();
    }
    pub fn cancel_update(&mut self) {
        if matches!(self.st.update.stage, Stage::Fetching(_)) {
            self.newer.leash.cut();
            self.newer.run += 1;
            self.st.update.stage = Stage::Rest;
            self.dirty |= topic::UPDATE;
            self.bubble_goes();
            // It has been touched: it does not ask again soon.
            self.newer.lure = Lure::later();
            self.later(Tick::Lure, self.newer.lure.wait());
            self.retell();
        }
    }
    pub fn fetched(&mut self, run: u64, s: Step) {
        if run != self.newer.run || !matches!(self.st.update.stage, Stage::Fetching(_)) {
            return;
        }
        match s {
            Step::Part(v) => self.st.update.stage = Stage::Fetching(v),
            Step::Here if self.in_the_middle_of().any() => {
                self.st.update.stage = Stage::Held;
                self.st.update.why = self.in_the_middle_of().covered.then(|| tr("Something is full screen."));
                self.newer.ready = true;
                trace::late("the update is here and waits: something is full screen, or the computer is locked");
                self.later(Tick::Lure, FREE);
            }
            Step::Here => return self.change_over(),
            Step::Failed(t) => return self.went_wrong(t.says()),
        }
        self.dirty |= topic::UPDATE;
        self.retell();
    }
    /// The one way from this copy to the next: it takes its place, and this one ends. Whoever asked knows that nothing is in the
    /// way, or does not mind.
    pub fn change_over(&mut self) {
        let Some(r) = self.st.update.newer().cloned() else { return };
        if self.st.update.stage == Stage::Ready {
            return;
        }
        self.bubble_goes();
        self.st.update.stage = Stage::Ready;
        self.dirty |= topic::UPDATE;
        update::change(&self.link, r, self.run.trial);
        self.retell();
    }
    pub fn changed_over(&mut self, r: Result<(), Trouble>) {
        match r {
            // The new one comes and takes over (`heir.rs`). If it does not, that is worth a word.
            Ok(()) => {
                self.newer.waits = Some(Instant::now());
                self.later(Tick::Await, 1000);
            }
            Err(t) => self.went_wrong(t.says()),
        }
    }
    /// The new one is on its way. The old program under its other name writes down when it came to nothing: then nobody has to wait
    /// any longer. Once the new one has said a word, `heir.rs` looks after it.
    pub fn await_new_one(&mut self) {
        if self.st.update.stage != Stage::Ready || self.heir.is_some() {
            return;
        }
        let version = self.st.update.newer().map(|r| r.version.to_string());
        let lost = Some(store::load::<smooth_core::release::Memory>(&update::memory_file()).failed) == version;
        if lost || self.newer.waits.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            return self.look_after_heir();
        }
        self.later(Tick::Await, 1000);
    }
    /// It never got to take over, and this one goes on.
    pub fn new_one_failed(&mut self) {
        if let Some(r) = self.st.update.newer() {
            // The old program under its other name has written that down too, and ours must not take it back.
            self.memory.failed = r.version.to_string();
            self.memory.bad = self.memory.failed.clone();
            self.remember();
        }
        // By then the old program under its other name has put the files back and ended. What it leaves is of no use.
        self.later(Tick::Clean, 40_000);
        self.went_wrong(tr("The new version did not start, so this one stays").into());
    }
    /// The packet stands there as before, and says what was the matter to whoever points at it.
    fn went_wrong(&mut self, says: String) {
        self.st.update.stage = Stage::Failed(says.clone());
        self.dirty |= topic::UPDATE;
        self.newer.lure = Lure::later();
        self.later(Tick::Lure, self.newer.lure.wait());
        if self.panel() != Some(&What::Update) {
            self.say_update(tr("The update did not work"), &says);
        }
        self.retell();
    }
    /// A timer goes on in the next copy.
    pub fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            DISK.keep(file("timer.json"), t);
        }
    }

    // What the packet does by itself.
    /// The bar of the main screen, the only one with a packet, while it can be seen.
    fn main_screen(&self) -> Option<usize> {
        self.screens.iter().position(|s| s.m.id == self.st.main && s.side == Side::Here)
    }
    fn packet_shines(&mut self, loud: f32) {
        let motion = self.motion;
        if let Some(n) = self.main_screen() {
            let _ = self.screens[n].with(&self.st, motion, Slot::Bar(Island::Status), |cx, s| s.page.packet().map_or(Ok(()), |p| p.shine(cx, loud)));
        }
    }
    /// It says something, if there is room and nobody is in the way. Returns whether it does.
    fn packet_says(&mut self, say: Say) -> bool {
        let Some(n) = self.main_screen().filter(|_| self.st.cfg.general.packet_talks) else { return false };
        // What is open there would be covered, and whoever points at the packet reads what the bar says about it.
        if self.shown.tip.is_some() || self.held_by().is_some() {
            return false;
        }
        let pointer = self.pointer.filter(|p| p.0 == self.screens[n].input).map(|p| (p.1, p.2));
        let free = |r: smooth_core::Rect| !pointer.is_some_and(|(x, y)| r.contains(x, y));
        if let Ok(Some(writes)) = self.screens[n].say(&self.st, self.motion, say, free) {
            self.newer.stays = say.stays() as u64;
            self.later(Tick::Bubble, writes.as_millis() as u64);
            crate::uia::announce(self, say.text());
            return true;
        }
        false
    }
    /// It has written, or it has been read.
    pub fn bubble_goes_on(&mut self) {
        let stays = std::mem::take(&mut self.newer.stays);
        if stays == 0 {
            return self.bubble_is_over();
        }
        for s in &mut self.screens {
            s.said(&self.st);
        }
        self.later(Tick::Bubble, stays);
    }
    pub fn bubble_goes(&mut self) {
        self.cancel(Tick::Bubble);
        self.newer.stays = 0;
        for s in &mut self.screens {
            let _ = s.hush(self.motion);
        }
    }
    /// It has been read. Whoever still points at the packet may want to know how far it is.
    fn bubble_is_over(&mut self) {
        self.bubble_goes();
        if self.over_packet() && self.st.update.busy() {
            self.rested(200);
        }
    }
    /// Something else wants the place, or the packet is gone, or the bar it stands on: nothing floats over what is full screen.
    pub fn bubble_gives_way(&mut self) {
        if self.waiting(Tick::Bubble)
            && (self.shown.panel.is_some() || self.shown.menu.is_some() || self.shown.tip.is_some() || self.st.update.sign().is_none() || self.game || self.main_screen().is_none())
        {
            self.bubble_goes();
        }
    }
    /// A click on what it says is one on the packet.
    pub fn bubble_clicked(&mut self, n: usize, x: f32, y: f32) -> bool {
        let on = self.screens[n].on_talk(x, y);
        if let Some(r) = self.screens[n].packet().filter(|_| on) {
            self.act(Act::Packet, At { monitor: self.screens[n].m.id, slot: Slot::Bar(Island::Status), from: r, x: r.x, y: r.bottom() });
        }
        on
    }
    /// Returns how long it takes.
    fn butter_passes(&mut self) -> u64 {
        let Some(n) = self.main_screen() else { return 0 };
        self.screens[n].butter(&self.st, self.motion).map_or(0, |d| d.as_millis() as u64)
    }

    /// It is time for a sign, or for the small moment after an update.
    pub fn lure(&mut self) {
        // Not while the bar of the copy before is still under this one.
        if self.newer.fresh && (self.elder.is_some() || self.leaving.is_some()) {
            return self.later(Tick::Lure, 400);
        }
        if let (true, Some((pid, since))) = (self.newer.fresh, self.newer.before) {
            let gone = guard::ended(pid, Duration::ZERO);
            // It is made to go after five seconds.
            if !gone && since.elapsed() < Duration::from_secs(6) {
                return self.later(Tick::Lure, 100);
            }
            self.newer.before = None;
            trace::late(&format!("the copy before {}, {} ms after it might", if gone { "is gone" } else { "is still there" }, since.elapsed().as_millis()));
            return self.later(Tick::Lure, STILL);
        }
        if self.newer.fresh {
            return self.welcome_new();
        }
        if std::mem::take(&mut self.newer.done) && self.st.update.sign() == Some(Sign::News) {
            self.packet_says(Say::Done);
        }
        // It was ready while somebody was busy. As soon as that is over it says so, once.
        if self.st.update.stage == Stage::Held && self.newer.ready {
            if let Some(why) = self.held_by() {
                self.holds("the packet waits to say that it is ready", why);
                return self.later(Tick::Lure, self.newer.lure.held_back());
            }
            self.newer.ready = false;
            self.st.update.why = None;
            self.dirty |= topic::UPDATE;
            self.packet_shines(1.0);
            self.packet_says(Say::Ready);
            return;
        }
        // One that did not work does not call for attention.
        if self.st.update.sign() != Some(Sign::Offer) || matches!(self.st.update.stage, Stage::Failed(_)) {
            return;
        }
        if let Some(why) = self.held_by() {
            self.holds("the packet waits with its sign", why);
            return self.later(Tick::Lure, self.newer.lure.held_back());
        }
        self.newer.held = None;
        let s = self.newer.lure.sign(&self.memory);
        trace::late(&format!("the packet gives a sign, {:.2} of it", s.loud));
        self.packet_shines(s.loud);
        if s.speaks && self.st.cfg.general.packet_talks {
            let say = Say::offer(self.newer.last, std::hash::RandomState::new().build_hasher().finish());
            if self.packet_says(say) {
                if let Say::Offer(i) = say {
                    self.newer.last = Some(i);
                }
                self.memory.spoken += 1;
                self.remember();
            }
        }
        self.later(Tick::Lure, self.newer.lure.wait());
    }
    /// Somebody has pointed at it: that is when it shows itself, and it has no need to speak any more.
    pub fn packet_met(&mut self) {
        self.bubble_goes();
        match self.st.update.sign() {
            Some(Sign::Offer) => {
                if !self.memory.pointed {
                    self.memory.pointed = true;
                    self.remember();
                }
                self.packet_shines(1.0);
            }
            Some(Sign::Held | Sign::News) => self.packet_shines(0.85),
            _ => {}
        }
    }
    /// This version is new here, and somebody has just clicked for it: the butter passes, once. It is silent and takes a second, so
    /// only what hides it is a reason to wait, and then it comes as soon as it can be seen.
    fn welcome_new(&mut self) {
        let over = match () {
            _ if !self.st.update.news => Some("what is new has been seen already"),
            _ if self.saves() => Some("the battery is being saved"),
            _ => None,
        };
        let why = self.hidden_by().or_else(|| self.packet_place().is_none().then_some("the packet has no place yet"));
        if let (None, Some(why)) = (over, why) {
            let since = *self.newer.kept.get_or_insert_with(Instant::now);
            if since.elapsed() < KEEPS {
                self.holds("the butter waits", why);
                return self.later(Tick::Lure, LOOKS);
            }
        }
        (self.newer.fresh, self.newer.held, self.st.update.landing) = (false, None, false);
        self.dirty |= topic::UPDATE;
        if let Some(why) = over.or(why) {
            // The block just stands there.
            return trace::late(&format!("the butter does not pass: {why}"));
        }
        let time = self.butter_passes();
        trace::late(&if time > 0 {
            format!("the butter passes, for {time} ms, {}", self.main_screen().map_or("", |n| self.screens[n].lies()))
        } else {
            "the butter does not pass: animations are off".into()
        });
        // It says so when everything lies still again.
        self.newer.done = true;
        self.later(Tick::Lure, time + 450);
    }
    fn packet_place(&self) -> Option<smooth_core::Rect> {
        self.screens[self.main_screen()?].packet()
    }
    /// Somebody has looked at what is new.
    pub fn news_seen(&mut self) {
        if self.memory.seen() {
            self.remember();
        }
        if std::mem::take(&mut self.st.update.news) {
            self.cancel(Tick::Stale);
            self.dirty |= topic::UPDATE;
        }
    }
    pub fn news_are_old(&mut self) {
        self.news_seen();
    }
    /// Whether somebody reads what the bar says of the packet.
    pub fn reads_packet(&self) -> bool {
        self.shown.tip.as_ref().is_some_and(|t| t.what == What::Packet)
    }
    pub fn over_packet(&self) -> bool {
        let spot = |(w, s, p): (isize, Slot, Option<crate::surface::Place>)| Some(self.screens.iter().find(|x| x.input == w)?.spot(s, p?)?.0);
        self.hover.and_then(spot).is_some_and(|s| matches!(s.act, Act::Packet))
    }
    /// What is read there goes on with what has happened. It is one tip from the first word to the last: only its words change.
    fn retell(&mut self) {
        if self.reads_packet() {
            self.dirty |= topic::UPDATE | if self.st.update.sign().is_none() { topic::PLACES } else { 0 };
            self.shown.tip.take_if(|_| self.st.update.sign().is_none());
        }
    }
}
