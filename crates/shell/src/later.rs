// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What another process answers: the store Windows has for passwords, or the program that copied something. As a rule that is a
//! moment, and then all goes on at once, as if it had been asked right here. If it hangs, the interface does not: what was to happen
//! happens when the answer is there.
use crate::app::App;
use crate::jobs::Msg;
use crate::state::Field;
use crate::views::topic;
use smooth_platform::patience::{self, Asker};
use smooth_platform::{clipboard, secret};
use std::time::Duration;

/// What is to be done on the thread of the interface, because its answer came late.
pub type Then = Box<dyn FnOnce(&mut App) + Send>;

/// Passwords and keys: one after the other, so that what is kept, read and thrown away keeps its order.
static STORE: Asker = Asker::new("store");
/// Nearly always it is there within a thousandth of a second or two. While a panel opens nobody waits longer than for two pictures.
const PANEL: Duration = Duration::from_millis(30);
/// For what somebody has asked for with a key or a click: nobody notices less than this.
const CLICK: Duration = Duration::from_millis(100);

impl App {
    /// `question` asks the store for passwords, `then` goes on with the answer.
    pub fn ask_store<T: Send + 'static>(&mut self, opening: bool, question: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let link = self.link.clone();
        let late = move |answer, then: _| link.send(Msg::Then(late(answer, then)));
        if let Some((answer, then)) = STORE.ask_or(if opening { PANEL } else { CLICK }, question, then, late) {
            then(self, answer);
        }
    }
    /// The same for what was copied: `question` gets the window it is asked for.
    pub fn ask_clipboard<T: Send + 'static>(&mut self, question: impl FnOnce(isize) -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let (link, host) = (self.link.clone(), self.link_host());
        let late = move |answer, then: _| link.send(Msg::Then(late(answer, then)));
        if let Some((answer, then)) = patience::ask_or("paste", CLICK, move || question(host), then, late) {
            then(self, answer);
        }
    }
    /// The same for something that is asked for once, and may take as long as it likes.
    pub fn ask_away<T: Send + 'static>(&mut self, name: &str, question: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        let link = self.link.clone();
        let late = move |answer, then: _| link.send(Msg::Then(late(answer, then)));
        if let Some((answer, then)) = patience::ask_or(name, CLICK, question, then, late) {
            then(self, answer);
        }
    }
    /// Ctrl+V in a field.
    pub fn paste_in(&mut self, f: Field) {
        let read = if f.secret() { clipboard::paste_password } else { clipboard::read_text };
        self.paste_with(f, read);
    }
    pub fn paste_with(&mut self, f: Field, read: impl FnOnce(isize) -> Option<String> + Send + 'static) {
        // Every caption on a picture is written in the same field.
        let which = (f == Field::Caption).then(|| self.caption());
        self.ask_clipboard(read, move |a, t| {
            if which.is_none_or(|n| n == a.caption()) {
                a.pasted(f, t);
            }
        });
    }
    /// Whoever has gone somewhere else in the meantime does not want it there any more.
    pub fn pasted(&mut self, f: Field, text: Option<String>) {
        let Some(text) = text.filter(|_| self.st.field == Some(f)) else { return };
        let t = self.st.drafts.entry(f).or_default();
        let before = (!f.secret()).then(|| t.text.clone());
        // Nothing of a password stays behind.
        secret::wiped(text, |text| t.insert(text));
        self.dirty |= topic::EDIT;
        if before.is_none_or(|b| self.st.drafts[&f].text != b) {
            self.edited(f);
        }
    }
}
fn late<T: Send + 'static>(answer: T, then: impl FnOnce(&mut App, T) + Send + 'static) -> Then {
    Box::new(move |a| then(a, answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use crate::state::What;
    use std::sync::mpsc::channel;
    use std::time::Instant;
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_store_hangs -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_store_hangs_and_the_panel_opens() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = crate::bench::stage();
        let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
        a.run_for(300);
        // One answer comes at once, and what is asked while another hangs has its turn after it.
        a.ask_store(true, || 7, |a, n| a.st.selected = n);
        assert_eq!(a.st.selected, 7);
        let (go, wait) = channel::<()>();
        let since = Instant::now();
        a.ask_store(true, move || wait.recv().is_ok(), |a, _| a.st.selected += 1);
        a.ask_store(true, || (), |a, ()| a.st.selected *= 2);
        a.open(What::Chat, None, None);
        assert!(since.elapsed() < Duration::from_secs(1), "the interface stood still for {:?}", since.elapsed());
        a.run_for(200);
        assert!(a.chat_shown());
        assert_eq!(a.st.selected, 7, "nothing is made up");
        go.send(()).unwrap();
        a.run_for(300);
        assert_eq!(a.st.selected, 16, "and it goes on in the order it was asked");
        // What is pasted late is only for the field that is still there.
        a.st.drafts.clear();
        a.set_field(Some(Field::Chat));
        a.pasted(Field::Chat, Some("butter".into()));
        a.pasted(Field::MailUser, Some("not here".into()));
        assert_eq!(a.st.draft(Field::Chat), "butter");
        assert_eq!(a.st.draft(Field::MailUser), "");
    }
}
