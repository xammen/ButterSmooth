// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How somebody gets from nothing to the first answer: one click, one sign-in in the browser, and what was typed meanwhile is asked
//! by itself. The work is done in `platform/accounts.rs` and `platform/helper.rs`; how it looks is in `views/begin.rs`.
//!
//! Nothing is fetched, opened or connected without a click, and whatever has begun can be left at any time.
use super::*;
use smooth_core::accounts::Snag;
use smooth_platform::accounts::Step;
use smooth_platform::door::Page as Sheet;

/// How long "It is ready" is shown, with a question that waits and without one.
const READY: [u64; 2] = [1100, 3200];
/// Somebody who has typed something so long ago is still writing.
const WRITING: Duration = Duration::from_millis(2500);

/// How far somebody has come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// So many bytes of so many.
    Fetching(u64, u64),
    Checking,
    /// All is here, and somebody has to say when they want to go to the browser.
    Waiting,
    Browser,
    Failed(Snag),
    Ready,
}
pub struct Entry {
    pub gate: Gate,
    pub stage: Stage,
    /// Where they sign in, to be opened again.
    page: Option<String>,
    number: u64,
    /// Letting go of it ends it.
    _stop: Option<Stop>,
}
impl Entry {
    pub fn new(gate: Gate, stage: Stage) -> Entry {
        Entry { gate, stage, page: None, number: 0, _stop: None }
    }
}
/// What is asked as soon as somebody can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// What stands in the field, as long as it stays the same.
    Draft(String),
    /// The last question of this conversation, once more.
    Again(String),
}

impl Chat {
    /// The way in that belongs to somebody, if there is one without a key.
    pub fn gate(&self, m: Maker) -> Option<Gate> {
        match m {
            Maker::ChatGpt if self.helper.version.is_some() => Some(Gate::Helper),
            Maker::ChatGpt => Some(Gate::ChatGpt),
            Maker::Router => Some(Gate::Router),
            _ => None,
        }
    }
    /// Somebody else who can be asked.
    pub fn instead(&self, cfg: &ChatCfg, m: Maker) -> Option<Maker> {
        Maker::ALL.into_iter().find(|o| *o != m && self.ready(cfg, *o))
    }
    /// There is something to see here, or to do.
    pub fn calls(&self) -> bool {
        self.unseen.is_some() || self.entry.as_ref().is_some_and(|e| e.stage == Stage::Waiting)
    }
    /// Whether a question goes off by itself in the end.
    pub fn goes_on(&self, draft: &str) -> bool {
        match &self.held {
            Some(Held::Draft(t)) => !t.is_empty() && t == draft.trim(),
            Some(Held::Again(_)) => true,
            None => false,
        }
    }
}

impl App {
    fn stage(&mut self, s: Stage) {
        if let Some(e) = self.st.chat.entry.as_mut() {
            e.stage = s;
        }
        // Those who cannot see it hear each step, but not how a line grows.
        if !matches!(s, Stage::Fetching(..)) {
            let w = crate::views::begin::words(&self.st);
            crate::uia::announce(self, &format!("{} {}", w.title, w.sub));
        }
        self.dirty |= topic::VIEW;
    }
    /// It was asked without anybody there to answer.
    pub(super) fn hold_question(&mut self) {
        self.st.chat.held = Some(Held::Draft(self.st.draft(Field::Chat).trim().into()));
        self.dirty |= topic::VIEW;
    }
    /// From the settings one comes to where it can be seen.
    pub(super) fn show_entry(&mut self, monitor: isize) {
        if !self.chat_shown() {
            self.open(What::Chat, Some(monitor), None);
        }
    }
    /// What is to be asked in the end: what stands there, or the question that has just failed.
    fn hold(&mut self) {
        let text = self.st.draft(Field::Chat).trim().to_string();
        let c = &self.st.chat;
        let failed = c.talk().filter(|t| !c.answering() && t.messages.last().is_some_and(|m| matches!(m.end, End::Trouble(_))));
        self.st.chat.held = match failed {
            _ if !text.is_empty() => Some(Held::Draft(text)),
            Some(t) => Some(Held::Again(t.id.clone())),
            None => None,
        };
    }
    fn begin_entry(&mut self, gate: Gate, stage: Stage, start: impl FnOnce(u64, smooth_platform::Post<Event>) -> Stop) {
        self.cancel(Tick::ChatEntered);
        self.st.chat.count += 1;
        let number = self.st.chat.count;
        let post = self.chat_post();
        // The one before ends first.
        self.st.chat.entry = None;
        let _stop = (!self.run.hands_off).then(|| start(number, post));
        self.st.chat.entry = Some(Entry { number, _stop, ..Entry::new(gate, stage) });
        self.stage(stage);
    }
    /// Continue with an account.
    pub(super) fn enter(&mut self, g: Gate) {
        // Whose helper is here has been told before that the other way is not for them.
        let g = if g == Gate::ChatGpt { self.st.chat.gate(Maker::ChatGpt).unwrap_or(g) } else { g };
        self.hold();
        self.sign_in(g);
    }
    fn sign_in(&mut self, g: Gate) {
        let page = Sheet {
            language: smooth_core::i18n::language_code(),
            good: (tr("You are signed in"), tr("You can close this page. ButterSmooth is waiting for you.")),
            bad: (tr("That did not work"), tr("Go back to ButterSmooth. It says how to go on.")),
        };
        self.begin_entry(g, Stage::Browser, |n, post| accounts::enter(g, n, page, post));
    }
    pub(super) fn fetch_helper(&mut self) {
        self.hold();
        let all = helper::megabytes() as u64 * 1_000_000;
        self.begin_entry(Gate::Helper, Stage::Fetching(0, all), accounts::fetch);
    }
    pub(super) fn browser_again(&mut self) {
        match self.st.chat.entry.as_ref().map(|e| (e.gate, e.page.clone())) {
            Some((_, Some(p))) => self.go_to(&p),
            Some((g, None)) => self.sign_in(g),
            None => {}
        }
    }
    fn go_to(&self, page: &str) {
        if !self.run.hands_off {
            crate::report::browser(page.into());
        }
    }
    /// Let it be. What was typed stays.
    pub(super) fn halt(&mut self) {
        self.cancel(Tick::ChatEntered);
        (self.st.chat.entry, self.st.chat.held) = (None, None);
        self.set_field(Some(Field::Chat));
        self.dirty |= topic::VIEW;
    }
    pub(super) fn other_ways(&mut self) {
        self.hold();
        self.offer_ways();
    }
    fn offer_ways(&mut self) {
        self.st.chat.entry = Some(Entry::new(Gate::ChatGpt, Stage::Failed(Snag::Plan)));
        self.stage(Stage::Failed(Snag::Plan));
    }
    /// The program was closed in the middle of the download: whoever comes back can go on with it.
    pub(super) fn entry_left(&mut self) {
        let c = &self.st.chat;
        if c.helper.part && c.entry.is_none() && c.who(&self.st.cfg.chat).is_none() {
            self.st.chat.entry = Some(Entry::new(Gate::Helper, Stage::Failed(Snag::Cut)));
        }
    }

    pub(super) fn gate_news(&mut self, n: u64, s: Step) {
        let Some(e) = self.st.chat.entry.as_mut().filter(|e| e.number == n) else { return };
        let gate = e.gate;
        match s {
            Step::Fetching(a, b) => self.stage(Stage::Fetching(a, b)),
            Step::Checking => self.stage(Stage::Checking),
            Step::Here => {
                if !self.run.hands_off {
                    self.st.chat.helper = helper::state();
                }
                if self.st.chat.helper.signed_in {
                    // It was only missing, or an older one.
                    self.has_entered(None);
                } else if self.chat_shown() {
                    self.sign_in(Gate::Helper);
                } else {
                    // They do something else by now. Nobody opens a browser in the middle of that.
                    self.stage(Stage::Waiting);
                    self.say(tr("Everything is ready for ChatGPT"), tr("Open the assistants to sign in."));
                }
            }
            Step::Page(p) => {
                self.go_to(&p);
                e_page(self, p);
                self.stage(Stage::Browser);
            }
            Step::Done(models) => self.has_entered(models),
            Step::Failed(s) => {
                let was = self.st.chat.entry.as_ref().map(|e| e.stage);
                // Without the straight way there are still the helper and OpenRouter.
                self.stage(Stage::Failed(s));
                if was == Some(Stage::Browser) && s != Snag::Late {
                    self.come_back();
                }
                if gate == Gate::Helper && s == Snag::Dead && !self.run.hands_off {
                    self.st.chat.helper = helper::state();
                }
            }
        }
    }
    /// Back from the browser.
    fn come_back(&mut self) {
        if !self.chat_shown() {
            self.open(What::Chat, None, None);
        } else if let Some(m) = self.shown.panel.as_ref().map(|p| p.monitor) {
            self.take_keyboard(m);
        }
        self.set_field(Some(Field::Chat));
    }
    fn has_entered(&mut self, models: Option<Vec<Model>>) {
        let Some(gate) = self.st.chat.entry.as_ref().map(|e| e.gate) else { return };
        let m = gate.maker();
        self.set(|c| {
            c.chat.maker = m;
            if m == Maker::ChatGpt {
                c.chat.codex = gate == Gate::Helper;
            }
        });
        let c = &mut self.st.chat;
        match gate {
            Gate::ChatGpt => c.signed = true,
            Gate::Helper => c.helper.signed_in = true,
            Gate::Router => c.sites[m as usize].key = true,
        }
        let s = &mut c.sites[m as usize];
        (s.asking, s.asked) = (false, if models.is_some() { now() } else { 0 });
        s.models = models.map(Ok);
        let known = s.models.is_some();
        // Nobody needs the rest of a download any more.
        if gate != Gate::Helper && std::mem::take(&mut c.helper.part) && !self.run.hands_off {
            helper::drop_part();
        }
        if known {
            self.keep_models();
        } else {
            self.look_again(m);
        }
        self.stage(Stage::Ready);
        self.come_back();
        let waits = self.st.chat.goes_on(self.st.draft(Field::Chat));
        self.later(Tick::ChatEntered, READY[!waits as usize]);
        self.chat_changed();
    }
    /// It has been read. What was asked before is asked now.
    pub fn entered(&mut self) {
        if self.st.chat.entry.as_ref().is_none_or(|e| e.stage != Stage::Ready) {
            return;
        }
        // Somebody who is writing decides for themselves when it goes off.
        let writing = self.st.chat.typed.is_some_and(|t| t.elapsed() < WRITING);
        let goes = self.st.chat.goes_on(self.st.draft(Field::Chat)) && !writing;
        self.st.chat.entry = None;
        match self.st.chat.held.take() {
            Some(Held::Draft(_)) if goes => self.chat_send(),
            Some(Held::Again(id)) if self.st.chat.talks.iter().any(|t| t.id == id) => {
                self.show_talk(Some(id));
                self.chatting(Chatting::Again, 0);
            }
            _ => {}
        }
        self.dirty |= topic::VIEW;
    }

    pub(super) fn sign_out(&mut self, m: Maker, way: Way) {
        // Who is just answering that way stops.
        let c = &mut self.st.chat;
        if c.way(&self.st.cfg.chat, m) == way {
            for l in &mut c.live {
                if c.talks.iter().any(|t| t.id == l.talk && t.messages.last().is_some_and(|a| a.maker == m)) {
                    (l.stop, l.end) = (None, Some(End::Stopped));
                }
            }
            let s = &mut c.sites[m as usize];
            (s.models, s.asking, s.asked) = (None, false, 0);
        }
        match way {
            Way::Account => c.signed = false,
            Way::Program => c.helper = Default::default(),
            Way::Key => c.sites[m as usize].key = false,
        }
        c.entry = None;
        if way == Way::Program && self.st.cfg.chat.codex {
            self.set(|c| c.chat.codex = false);
        }
        for i in (0..self.st.chat.live.len()).rev() {
            if self.st.chat.live[i].end == Some(End::Stopped) {
                self.chat_flow(i, true);
            }
        }
        if !self.run.hands_off {
            accounts::leave(way, m, self.chat_post());
        }
        self.chat_changed();
    }
    pub(super) fn has_left(&mut self, m: Maker, gone: bool) {
        self.chat_ways(move |a| {
            if !gone {
                a.say(tr("That did not work"), &tr("Something of {} is still on this PC. Try once more in a moment.").replace("{}", m.name()));
            }
            a.chat_changed();
        });
    }
}
fn e_page(a: &mut App, p: String) {
    if let Some(e) = a.st.chat.entry.as_mut() {
        e.page = Some(p);
    }
}
