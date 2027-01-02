// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What can be done with the notifications that wait, apart from opening one (`acts.rs`).
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_platform::{notify, util};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Noting {
    /// No longer show those of whoever sent this one. They still wait in the list.
    Mute(u32),
    /// Show them again.
    Unmute(String),
    /// Take back the last `Mute`.
    Undo,
    /// Away with all of whoever sent this one.
    Clear(u32),
    /// Show all of what this one says, or one line of it again.
    Unfold(u32),
    /// Show all of what this app has sent, or only the newest again.
    Whole(String),
    /// Show each notification once: Windows is to keep its own to itself, and ours go on.
    Once,
}
/// What is known about the notifications besides themselves.
#[derive(Clone, Debug, Default)]
pub struct Noted {
    /// Who was muted last, by id and by name, for as long as that can be taken back.
    pub muted: Option<(String, String)>,
    /// Those that show all they say.
    pub open: HashSet<u32>,
    /// The apps of which more than the newest are shown.
    pub whole: HashSet<String>,
    /// Whether Windows has its "Do not disturb" on. `None`: it cannot be asked.
    pub windows: Option<bool>,
    /// Until then somebody is in the settings of Windows to switch it on for that.
    pub asked: Option<Instant>,
}
/// It can be taken back for so long.
const UNDO: u64 = 10_000;
/// How long somebody may look for the switch in the settings of Windows.
const LOOKS: Duration = Duration::from_secs(180);

/// What is said when somebody was muted.
pub fn muted(name: &str) -> String {
    tr("{} is on mute").replace("{}", name)
}

impl App {
    pub fn noting(&mut self, n: Noting) {
        match n {
            Noting::Mute(id) => {
                let Some(n) = self.st.note(id).filter(|n| !n.aumid.is_empty()).cloned() else { return };
                let (who, name) = (self.st.sender(&n), self.st.note_app(&n));
                // Not everybody who sends something is an app that has a name.
                if self.st.app(&who).is_none() {
                    self.st.names.insert(who.clone(), name.clone());
                }
                let k = who.clone();
                self.set(|c| {
                    if !c.alerts.muted.contains(&k) {
                        c.alerts.muted.push(k);
                    }
                });
                self.st.noted.muted = Some((who, name.clone()));
                self.later(Tick::Unmuted, UNDO);
                if self.panel() == Some(&What::Notes) {
                    // It is said in the panel, and the notice would say it twice.
                    self.st.toast = None;
                    crate::uia::announce(self, &muted(&name));
                } else {
                    self.say(&muted(&name), tr("Undo"));
                    if let Some(t) = &mut self.st.toast {
                        (t.to, t.until) = (To::Unmute, Instant::now() + Duration::from_millis(UNDO));
                    }
                }
            }
            Noting::Unmute(who) => {
                self.set(|c| c.alerts.muted.retain(|m| *m != who));
                if self.st.noted.muted.as_ref().is_some_and(|m| m.0 == who) {
                    self.unmuted();
                }
            }
            Noting::Undo => {
                if let Some((who, _)) = self.st.noted.muted.take() {
                    self.noting(Noting::Unmute(who));
                }
                self.unmuted();
            }
            Noting::Clear(id) => crate::views::notes::alike(&self.st, id).into_iter().for_each(|id| self.dismiss(id)),
            Noting::Unfold(id) => _ = self.st.noted.open.remove(&id) || self.st.noted.open.insert(id),
            Noting::Once if self.st.noted.windows == Some(true) => self.set(|c| c.alerts.follow_windows = false),
            // There is no documented way to do it for them, and what they switch on themselves they find again.
            Noting::Once => {
                let until = Instant::now() + LOOKS;
                self.st.noted.asked = Some(until);
                self.to.notes(notify::Cmd::Often(until));
                self.act(Act::Url("ms-settings:notifications".into()), self.keyboard());
            }
            Noting::Whole(who) => _ = self.st.noted.whole.remove(&who) || self.st.noted.whole.insert(who),
        }
        self.dirty |= topic::NOTES | topic::VIEW;
    }
    /// Windows has switched its "Do not disturb" on or off. If that is why somebody went there, it is meant for Windows alone.
    pub fn windows_quiet(&mut self, on: Option<bool>) {
        self.st.noted.windows = on;
        if on == Some(true) && self.st.noted.asked.take().is_some_and(|t| t > Instant::now()) {
            self.set(|c| c.alerts.follow_windows = false);
        }
        self.dirty |= topic::NOTES | topic::VIEW;
    }
    /// It cannot be taken back any more.
    pub fn unmuted(&mut self) {
        self.cancel(Tick::Unmuted);
        if self.st.noted.muted.take().is_some() {
            self.dirty |= topic::NOTES;
        }
        if self.st.toast.as_ref().is_some_and(|t| t.to == To::Unmute) {
            self.st.toast = None;
            self.dirty |= topic::NOTES;
        }
    }
    /// Tell whoever sent it that it was clicked, with the words they left for that. If nobody listens, their window comes forward.
    pub fn answer(&mut self, n: &notify::Note, what: smooth_core::toast::Click) {
        let (aumid, app) = (n.aumid.clone(), self.st.sender(n));
        self.expect();
        self.close(false);
        let link = self.link.clone();
        smooth_platform::answer::click(aumid, what, move |heard| {
            if !heard {
                link.send(crate::jobs::Msg::Unheard(app));
            }
        });
    }
    /// The panel closes: next time everything is as short as before.
    pub fn leave_notes(&mut self) {
        self.unmuted();
        self.st.noted.open.clear();
        self.st.noted.whole.clear();
    }
    /// The names of those that are muted and are no apps, as they call themselves. Asked once, away from the interface.
    pub fn name_muted(&self) {
        let (link, all) = (self.link.clone(), self.st.cfg.alerts.muted.clone());
        if all.is_empty() {
            return;
        }
        util::thread("muted", move || {
            for id in all.into_iter().filter(|id| !id.contains(":\\")) {
                let name = smooth_platform::apps::sender_name(&id);
                if !name.is_empty() {
                    link.send(crate::jobs::Msg::Name(id, name));
                }
            }
        });
    }
    /// The keys of the list.
    pub fn list_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.panel() != Some(&What::Notes) {
            return false;
        }
        match k {
            VK_Z if ctrl && self.st.noted.muted.is_some() => self.noting(Noting::Undo),
            VK_DELETE => {
                let on = self.focus.and_then(|(w, slot, p)| self.screens.iter().find(|s| s.input == w)?.spot(slot, p));
                let Some(Act::NoteOpen(id)) = on.map(|(s, _)| s.act.clone()) else { return false };
                self.dismiss(id);
            }
            _ => return false,
        }
        true
    }
}

impl State {
    /// Windows keeps its own to itself, and ours are shown: each comes once.
    pub fn once(&self) -> bool {
        self.noted.windows == Some(true) && !self.cfg.alerts.follow_windows
    }
    /// Whether nobody wants to be told what this sender has to say.
    pub fn muted(&self, n: &notify::Note) -> bool {
        let all = &self.cfg.alerts.muted;
        !n.aumid.is_empty() && !all.is_empty() && (all.contains(&n.aumid) || all.contains(&self.sender(n)))
    }
    /// What whoever sent it is called.
    pub fn note_app(&self, n: &notify::Note) -> String {
        let who = self.sender(n);
        match self.app(&who) {
            Some(a) => a.name.clone(),
            None if n.app.is_empty() => self.app_name(&who),
            None => n.app.clone(),
        }
    }
}

/// Messages of several apps for the pictures, as untidy as real ones are.
pub fn made(st: &mut State, how: &str) {
    let now = util::now();
    let fr = smooth_core::i18n::language_code().starts_with("fr");
    let say = |a: &str, b: &str| if fr { a.to_string() } else { b.to_string() };
    let one = |id, app: String, aumid: &str, title: String, body: String, ago: i64| notify::Note {
        id,
        app,
        aumid: aumid.into(),
        title,
        body,
        at: now - ago,
        face: None,
        link: None,
        launch: None,
        tray: None,
    };
    let (chat, mail, day) = ("MSEdge", "Microsoft.Paint_8wekyb3d8bbwe!App", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App");
    let (c, m, d) = (say("Messages", "Messages"), say("Courrier", "Mail"), say("Calendrier", "Calendar"));
    st.notes = vec![
        one(
            11,
            c.clone(),
            chat,
            "Marguerite Delacroix-Fontaine".into(),
            say(
                "Je viens d’avoir l’imprimeur : les tirages seront prêts jeudi matin, pas mercredi. On peut décaler le montage à vendredi ?\nSinon je passe les prendre et on s’y met jeudi soir.",
                "I just had the printer on the phone: the prints will be ready on Thursday morning, not on Wednesday. Could we move the setup to Friday?\nOtherwise I pick them up and we start on Thursday evening.",
            ),
            120,
        ),
        one(12, m, mail, say("Facture de décembre", "December invoice"), say("Le document est en pièce jointe", "The document is attached"), 900),
        one(13, c.clone(), chat, "Olek".into(), say("D’accord, à demain", "Fine, see you tomorrow"), 1500),
        one(14, d, day, say("Revue de conception", "Design review"), say("Dans 15 minutes, dans la petite salle", "Starts in 15 minutes in the small room"), 3000),
        one(15, c.clone(), chat, "Olek".into(), say("Tu as les clés du local ?", "Do you have the keys?"), 4000),
        one(16, c.clone(), chat, "Ola Nowak".into(), say("Photo", "Photo"), 7300),
        one(17, c, chat, "Ola Nowak".into(), say("Regarde ce que j’ai trouvé au marché", "Look what I found at the market"), 7400),
    ];
    match how {
        "apart" => st.noted.open = [11].into(),
        "whole" => st.noted.whole = [st.sender(&st.notes[0])].into(),
        "mute" => st.noted.muted = Some((chat.into(), st.note_app(&st.notes[0]))),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::apps::App as Known;

    fn note(id: u32, aumid: &str) -> notify::Note {
        notify::Note { id, app: "Papers".into(), aumid: aumid.into(), title: "Hi".into(), body: "there".into(), at: 0, face: None, link: None, launch: None, tray: None }
    }
    #[test]
    fn windows_is_followed_unless_it_is_only_to_keep_its_own_to_itself() {
        let mut st = crate::render::demo(true, None, None);
        (st.timer, st.cfg.alerts.do_not_disturb) = (None, false);
        // What Windows says, whether it is followed; whether we are quiet, whether each comes once.
        for (windows, follow, quiet, once) in
            [(None, true, false, false), (Some(false), true, false, false), (Some(true), true, true, false), (Some(true), false, false, true), (Some(false), false, false, false)]
        {
            (st.noted.windows, st.cfg.alerts.follow_windows) = (windows, follow);
            assert_eq!((st.quiet(), st.once()), (quiet, once), "{windows:?} {follow}");
        }
        st.cfg.alerts.do_not_disturb = true;
        assert!(st.quiet(), "ours counts by itself");
    }
    #[test]
    fn who_is_muted_waits_without_being_counted() {
        let mut st = crate::render::demo(true, None, None);
        st.apps = vec![Known { id: "Maker.Chat".into(), name: "Chat".into(), ..Default::default() }];
        // One sends under a name of its own, one has no app, one says nothing about itself.
        st.notes = vec![note(1, "Maker.Chat.Alerts"), note(2, "Papers.Toast"), note(3, "")];
        (st.seen, st.toast) = (Default::default(), None);
        assert_eq!(st.waiting(), 3);
        st.cfg.alerts.muted = vec!["Maker.Chat".into()];
        assert_eq!((st.waiting(), st.muted(&st.notes[0]), st.muted(&st.notes[1])), (2, true, false));
        assert!(st.bell(), "it is still there to be read");
        st.cfg.alerts.muted = vec!["Papers.Toast".into(), String::new()];
        assert_eq!((st.waiting(), st.muted(&st.notes[2])), (2, false), "nobody is not somebody");
        assert_eq!((st.note_app(&st.notes[0]), st.note_app(&st.notes[1])), ("Chat".into(), "Papers".into()));
    }
}
