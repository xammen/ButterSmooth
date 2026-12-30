// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The first time somebody opens the chat, and signing in: one friendly line, one button, a quieter one below. While somebody is on
//! the way the same place says how far it is. In a conversation the same words stand in a strip above the place to write.
use crate::chat::{Chatting, Held, Stage};
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, TextStyle};
use smooth_core::accounts::{Gate, Snag};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::helper::megabytes;

/// What stands above the place to write, and how high the strip is.
pub const HIGH: f32 = 312.0;
pub const STRIP: f32 = 88.0;
const WIDE: f32 = 320.0;
const TEXT: f32 = 440.0;
const LINE: f32 = 3.0;

/// What is said, and what can be done.
pub struct Words {
    pub title: String,
    pub sub: String,
    /// The one thing to do, if there is one.
    main: Option<(String, Chatting)>,
    also: Vec<(String, Chatting)>,
    /// How much of something is done.
    done: Option<f32>,
}
fn other(g: Gate) -> (String, Chatting) {
    match g {
        Gate::Router => (tr("Continue with ChatGPT").into(), Chatting::Enter(Gate::ChatGpt)),
        _ => (tr("Continue with OpenRouter").into(), Chatting::Enter(Gate::Router)),
    }
}
pub fn words(st: &State) -> Words {
    let goes = st.chat.goes_on(st.draft(Field::Chat));
    let by_itself = || tr("Your question then goes off by itself.").to_string();
    let halt = || (tr("Cancel").to_string(), Chatting::Halt);
    let Some(e) = &st.chat.entry else {
        let held = matches!(st.chat.held, Some(Held::Draft(_))) && goes;
        return Words {
            title: if held { tr("Only the sign-in is missing") } else { tr("What would you like to know?") }.into(),
            sub: if held { by_itself() } else { tr("Sign in once, and an AI answers you right here.").into() },
            main: Some((tr("Continue with ChatGPT").into(), Chatting::Enter(Gate::ChatGpt))),
            also: vec![other(Gate::ChatGpt)],
            done: None,
        };
    };
    let say = |title: &str, sub: String| Words { title: title.into(), sub, main: None, also: vec![], done: None };
    match e.stage {
        Stage::Fetching(a, b) => Words {
            also: vec![halt()],
            done: Some(a as f32 / b.max(1) as f32),
            ..say(
                tr("Getting the program from OpenAI"),
                tr("{a} of {b} MB. You can go on typing, or close this and come back.").replace("{a}", &(a / 1_000_000).to_string()).replace("{b}", &(b / 1_000_000).to_string()),
            )
        },
        Stage::Checking => Words { done: Some(1.0), ..say(tr("Almost there"), tr("What has arrived is being checked and put in its place.").into()) },
        Stage::Waiting => Words {
            main: Some((tr("Open the browser").into(), Chatting::Browser)),
            also: vec![halt()],
            ..say(tr("Everything is there"), tr("All that is left is to sign in with your ChatGPT account.").into())
        },
        Stage::Browser => Words {
            also: vec![(tr("Open the page again").into(), Chatting::Browser), halt()],
            ..say(tr("Sign in in your browser"), if goes { by_itself() } else { tr("You then come back here by yourself, without doing anything.").into() })
        },
        Stage::Ready => say(
            tr("You are all set"),
            match e.gate {
                Gate::Router => tr("You begin with a free model. The others are under its name."),
                _ => tr("You are using your ChatGPT plan."),
            }
            .into(),
        ),
        Stage::Failed(s) => {
            // The Store lets no program fetch another one.
            if s == Snag::Plan && st.packaged {
                let (main, also) = (Some(other(Gate::ChatGpt)), vec![halt()]);
                return Words {
                    main,
                    also,
                    ..say(tr("Not with this plan"), tr("It needs a program from OpenAI that the version from the Store may not fetch. OpenRouter or a key of your own will do.").into())
                };
            }
            let again = match s {
                Snag::Plan => (tr("Download it ({} MB)").replace("{}", &megabytes().to_string()), Chatting::Fetch),
                Snag::Cut => (tr("Go on").into(), Chatting::Fetch),
                Snag::False | Snag::Room(_) => (tr("Try again").into(), Chatting::Fetch),
                _ => (tr("Try again").into(), Chatting::Enter(e.gate)),
            };
            let title = match s {
                Snag::Plan => tr("One more step for your plan"),
                Snag::Cut => tr("The download is not finished"),
                Snag::Denied => tr("Nothing has changed"),
                _ => tr("It did not work this time"),
            };
            // With somebody else to talk to, this can simply be put away.
            let also = if st.chat.who(&st.cfg.chat).is_some() { halt() } else { other(e.gate) };
            Words { main: Some(again), also: vec![also], ..say(title, s.says(e.gate)) }
        }
    }
}
/// Which of the states it is: from one to the next the words change places, within one they stay.
fn which(st: &State) -> u8 {
    match st.chat.entry.as_ref().map(|e| e.stage) {
        None => st.chat.goes_on(st.draft(Field::Chat)) as u8,
        Some(Stage::Fetching(..)) => 2,
        Some(Stage::Checking) => 3,
        Some(Stage::Waiting) => 4,
        Some(Stage::Browser) => 5,
        Some(Stage::Failed(_)) => 6,
        Some(Stage::Ready) => 7,
    }
}
fn middle(ui: &mut Ui, key: &str, s: &str, r: Rect, size: f32, faint: bool) {
    let color = if faint { ui.c.faint } else { ui.c.dim };
    ui.part((key, s), r, |ui| ui.p.text(s, r, TextStyle { wrap: true, ..Ui::style(size, 400, color, Align::Center) }));
}
/// In the middle of an empty page.
pub fn centre(ui: &mut Ui, a: Rect) {
    let (st, w) = (ui.st, words(ui.st));
    let first = st.chat.entry.is_none();
    let sub = ui.p.height(&w.sub, 14.0, 400, TEXT.min(a.w - 40.0)).ceil();
    // The buttons with what is to be known about each, or a line that grows.
    let notes = [tr("With the account you already have, in your browser."), tr("Free models to begin with, 50 questions a day. The companies behind them may keep what you write and learn from it.")];
    let note = |ui: &Ui, s: &str| ui.p.height(s, 12.0, 400, WIDE + 60.0).ceil();
    let mut h = 34.0 + 6.0 + sub;
    if w.done.is_some() {
        h += 22.0 + LINE;
    }
    if w.main.is_some() {
        h += 22.0 + 44.0;
    }
    if first {
        h += 8.0 + note(ui, notes[0]) + 14.0 + 38.0 + 8.0 + note(ui, notes[1]);
    } else if !w.also.is_empty() {
        h += 10.0 + 34.0;
    }
    let ready = st.chat.entry.as_ref().is_some_and(|e| e.stage == Stage::Ready);
    if ready {
        h += 44.0 + 12.0;
    }
    let col = a.center(TEXT.min(a.w - 40.0), h).offset(0.0, -6.0);
    let mut y = col.y;
    ui.within(which(st), |ui| {
        if ready {
            let r = rect(col.cx() - 22.0, y, 44.0, 44.0);
            ui.plate("ready", r, 22.0, ui.c.chosen);
            ui.part("ready", r, |ui| ui.p.icon(g::CHECK, r, 19.0, ui.c.on_chosen));
            y += 56.0;
        }
        let r = rect(col.x, y, col.w, 34.0);
        ui.part(("title", &w.title), r, |ui| ui.center(&w.title, r, 24.0, 600, ui.c.text));
        y += 40.0;
        let r = rect(col.x, y, col.w, sub + 1.0);
        middle(ui, "sub", &w.sub, r, 14.0, false);
        let s = ui.spot(rect(col.x, y - 40.0, col.w, 40.0 + sub), &w.title, 0.0, Act::None);
        (s.role, s.glow, s.detail) = (Role::Text, None, w.sub.clone());
        y += sub;
        if let Some(v) = w.done {
            y += 22.0;
            line(ui, rect(col.cx() - WIDE / 2.0, y, WIDE, LINE), v);
            y += LINE;
        }
        if let Some((label, act)) = &w.main {
            y += 22.0;
            let wide = if first { WIDE } else { (ui.p.measure(label, 13.0, 600).ceil() + 56.0).max(200.0) };
            ui.button(rect(col.cx() - wide / 2.0, y, wide, 44.0), None, label, Kind::Primary, Act::Chat(act.clone())).detail = if first { notes[0].into() } else { String::new() };
            y += 44.0;
        }
        if first {
            let r = rect(col.cx() - WIDE / 2.0 - 30.0, y + 8.0, WIDE + 60.0, note(ui, notes[0]) + 1.0);
            middle(ui, "note", notes[0], r, 12.0, true);
            y = r.bottom() - 1.0 + 14.0;
            let (label, act) = &w.also[0];
            ui.button(rect(col.cx() - WIDE / 2.0, y, WIDE, 38.0), None, label, Kind::Normal, Act::Chat(act.clone())).detail = notes[1].into();
            y += 38.0 + 8.0;
            let r = rect(r.x, y, r.w, note(ui, notes[1]) + 1.0);
            middle(ui, "note", notes[1], r, 12.0, true);
        } else if !w.also.is_empty() {
            y += 10.0;
            let wide: Vec<f32> = w.also.iter().map(|a| ui.p.measure(&a.0, 13.0, 600).ceil() + 32.0).collect();
            let mut x = col.cx() - (wide.iter().sum::<f32>() + 4.0 * (wide.len() - 1) as f32) / 2.0;
            for ((label, act), w) in w.also.iter().zip(wide) {
                ui.button(rect(x, y, w, 34.0), None, label, Kind::Quiet, Act::Chat(act.clone()));
                x += w + 4.0;
            }
        }
    });
}
fn line(ui: &mut Ui, r: Rect, v: f32) {
    ui.plate("way", r, LINE / 2.0, ui.c.track);
    ui.plate("done", rect(r.x, r.y, (r.w * v.clamp(0.0, 1.0)).max(LINE), LINE), LINE / 2.0, ui.c.accent);
}

/// Whether a conversation has something to say about signing in.
pub fn needed(st: &State) -> bool {
    st.chat.open.is_some() && (st.chat.entry.is_some() || st.chat.who(&st.cfg.chat).is_none() && !st.chat.answering() && st.chat.held.is_some())
}
/// The same above the place to write, in a conversation.
pub fn strip(ui: &mut Ui, r: Rect) {
    let (st, w) = (ui.st, words(ui.st));
    ui.plate("strip", r, 18.0, ui.c.card);
    ui.within(which(st), |ui| {
        let mut q = r.inset(16.0, 0.0);
        let mut put = |ui: &mut Ui, (label, act): &(String, Chatting), kind| {
            let b = ui.p.measure(label, 13.0, 600).ceil() + 28.0;
            ui.button(q.cut_right(b).center(b, 32.0), None, label, kind, Act::Chat(act.clone()));
            q.cut_right(6.0);
        };
        // Two at most: there is no room for more beside the words.
        for a in w.also.iter().rev().take(if w.main.is_some() { 1 } else { 2 }) {
            put(ui, a, Kind::Quiet);
        }
        if let Some(m) = &w.main {
            put(ui, m, Kind::Primary);
        }
        q.cut_right(6.0);
        let h = ui.p.height(&w.sub, 12.5, 400, q.w).min(50.0).ceil();
        let t = q.center(q.w, 20.0 + h);
        ui.part("title", t, |ui| ui.text(&w.title, rect(t.x, t.y, t.w, 19.0), 13.5, 600, ui.c.text));
        let b = rect(t.x, t.y + 20.0, t.w, h);
        ui.part(("sub", &w.sub), b, |ui| ui.para(&w.sub, b, 12.5, ui.c.dim));
        let s = ui.spot(t, &w.title, 0.0, Act::None);
        (s.role, s.glow, s.detail) = (Role::Text, None, w.sub.clone());
        if let Some(v) = w.done {
            line(ui, rect(r.x + 16.0, r.bottom() - 9.0, r.w - 32.0, LINE), v);
        }
    });
}
