// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Who is in the call: connecting Discord for that, and what it says. It is asked only while there is a call and somebody can
//! see it. Names and pictures are nowhere but in memory, and go with the call.
use crate::app::{App, Tick};
use crate::icons::PERSON;
use crate::state::*;
use crate::surface::Place;
use crate::views::{company, topic};
use smooth_core::company::{client_id, Guide, Held, Link, Right, Sound, Step, Trouble, PORTAL};
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::line::{then, Then, SEEN};
use smooth_platform::company::{Company, Event, Slip, Want};
use smooth_platform::{line, places, util};
use std::time::{Duration, Instant};

impl App {
    fn company(&mut self) -> &Company {
        self.calling.company.get_or_insert_with(|| Company::start(self.link.post(crate::jobs::Msg::Company)))
    }
    /// How much of the company can be seen right now?
    fn company_wanted(&self) -> Want {
        // Automatic checks leave the Discord of the user alone.
        if self.run.hands_off || self.st.company.link != Link::On || self.st.call.is_none() {
            Want::Nothing
        } else if !self.awake() {
            // Discord goes back to its own devices when nobody is there any more. So somebody is, as long as the call lasts.
            if self.calling.held.any() {
                Want::Voice
            } else {
                Want::Nothing
            }
        } else if self.panel() == Some(&What::Widget(Island::Discord)) || self.wide_on_show(Island::Discord) {
            Want::Speech
        } else {
            // The switches are true even while its window is minimised.
            Want::Voice
        }
    }
    /// How long the call has lasted, if its panel says so to the second.
    pub fn talking(&self) -> Option<Duration> {
        let since = self.st.call.as_ref()?.since?;
        (self.awake() && self.panel() == Some(&What::Widget(Island::Discord))).then(|| since.elapsed())
    }
    /// The sound of the call, from its beginning to its end. How loud it is, is read only while the panel is open.
    fn follow_sound(&mut self) {
        let Some(exe) = self.st.call.as_ref().map(|c| c.exe.clone()).filter(|_| !self.run.hands_off) else {
            if self.calling.line.take().is_some() {
                (self.st.line, self.st.levels) = (None, [0; 2]);
            }
            if self.st.call.is_none() {
                self.fold_devices();
                self.st.unfolded.retain(|f| *f != company::PEOPLE);
            }
            return;
        };
        let look = self.awake() && self.panel() == Some(&What::Widget(Island::Discord));
        let post = self.link.post(crate::jobs::Msg::Line);
        let (of, line, looks) = self.calling.line.get_or_insert_with(|| (exe.clone(), line::start(exe.clone(), post), false));
        if *of != exe {
            line.send(line::Cmd::Of(exe.clone()));
            *of = exe;
        }
        if std::mem::replace(looks, look) != look {
            line.send(line::Cmd::Watch(look));
        }
    }
    /// Fold up the list of devices in the panel of the call. Returns whether one was open.
    pub fn fold_devices(&mut self) -> bool {
        self.cancel(Tick::Chosen);
        self.calling.chose = None;
        self.st.company.missed = None;
        let Some(list) = company::LISTS.into_iter().find(|l| self.st.unfolded.contains(l)) else { return false };
        self.st.unfolded.retain(|f| *f != list);
        self.back_to_arrow(list);
        self.dirty |= topic::VIEW;
        true
    }
    fn back_to_arrow(&mut self, list: &'static str) {
        if matches!(self.focus, Some((_, _, Place::Body(_)))) {
            self.focus_list = Some(list);
        }
    }
    /// Another device for the call. The tick goes there at once. It comes back if the program stays where it is.
    pub fn take_device(&mut self, mic: bool, id: String) {
        // Only one of the two is told: what is chosen in Discord leaves Windows as it is.
        let theirs = self.st.theirs.is_some();
        let Some(sides) = self.st.theirs.as_mut().or(self.st.line.as_mut()) else { return };
        let side = &mut sides[!mic as usize];
        self.st.company.missed = None;
        if side.chosen != id {
            (side.chosen, side.stays, side.lags) = (id.clone(), false, true);
            if theirs {
                if let Some(line) = &self.calling.company {
                    line.take(mic, id);
                }
            } else if let Some((_, line, _)) = &self.calling.line {
                line.send(line::Cmd::Choose(mic, id));
            }
        }
        self.calling.chose = Some(Instant::now());
        self.later(Tick::Chosen, SEEN);
        self.dirty |= topic::PLAYERS;
    }
    /// The devices of the call, or which of them are in use, have changed.
    pub fn line_says(&mut self, s: line::Sides) {
        self.st.line = Some(s);
        self.headphones();
        self.dirty |= topic::PLAYERS;
        self.device_seen();
    }
    /// Discord says which devices it has. One that somebody has just chosen keeps its tick until it is known how that ended.
    fn sound_says(&mut self, right: Option<bool>, s: Option<Sound>) {
        let c = &mut self.st.company;
        // Without a line nothing is known, and what was known before is no worse.
        match right {
            Some(true) => c.right = Right::Given,
            Some(false) if c.right != Right::Refused => c.right = Right::Missing,
            _ => {}
        }
        c.sound = s;
        if c.sound.is_none() && self.st.theirs.iter().flatten().any(|e| e.lags) {
            // Somebody has just chosen in this list, and that goes on over the next line. It stays until it is known how it ended.
            return;
        }
        let was = self.st.theirs.take();
        self.st.theirs = self.st.company.sound.clone().map(|s| {
            let mut ends = s.into_iter().enumerate().map(|(i, e)| {
                let goes = was.as_ref().map(|w| &w[i]).filter(|w| w.lags);
                let devices = e.devices.into_iter().map(|(id, name)| line::Device { id, name, headphones: false }).collect();
                line::Side { devices, chosen: goes.map_or(e.chosen, |w| w.chosen.clone()), stays: false, lags: goes.is_some() }
            });
            [ends.next().unwrap_or_default(), ends.next().unwrap_or_default()]
        });
        self.headphones();
    }
    /// Discord does not say which of its outputs are headphones, but Windows does.
    fn headphones(&mut self) {
        let (Some(theirs), Some(ours)) = (&mut self.st.theirs, &self.st.line) else { return };
        for (t, o) in theirs.iter_mut().zip(ours) {
            for d in &mut t.devices {
                d.headphones = o.devices.iter().any(|o| o.headphones && o.name == d.name);
            }
        }
    }
    /// It uses what was chosen, or it does not.
    fn device_taken(&mut self, mic: bool, done: bool) {
        let i = !mic as usize;
        if self.st.company.sound.is_none() {
            self.st.theirs = None;
        }
        let Some(theirs) = &mut self.st.theirs else {
            // The line was lost over it.
            self.calling.chose = None;
            if !done && self.st.call.is_some() {
                self.say("Discord", self.kept(i));
            }
            return;
        };
        theirs[i].lags = false;
        if let Some(s) = &self.st.company.sound {
            theirs[i].chosen = s[i].chosen.clone();
        }
        if !done {
            self.st.company.missed = Some(i);
            // Only where the list is open can it be seen.
            if !self.st.unfolded.contains(&company::LISTS[i]) || self.panel() != Some(&What::Widget(Island::Discord)) {
                self.say("Discord", self.kept(i));
            } else {
                self.calling.chose.get_or_insert_with(Instant::now);
            }
        }
        self.device_seen();
    }
    fn kept(&self, i: usize) -> &'static str {
        [tr("Discord has kept its microphone"), tr("Discord has kept its output")][i]
    }

    // What was chosen is good for one call. Discord takes it back when we go.

    fn devices_held(&mut self, h: Held) {
        let text = if h.any() { h.write(&self.st.cfg.bar.discord, util::now(), false) } else { String::new() };
        self.calling.held = h;
        if !self.run.hands_off {
            places::save_soon(crate::app::file("call.bin"), text);
        }
    }
    /// The bar ends. If it is back in a moment, everything is to be as it was.
    pub fn devices_left(&mut self) {
        if self.calling.held.any() && !self.run.hands_off {
            places::save_soon(crate::app::file("call.bin"), self.calling.held.write(&self.st.cfg.bar.discord, util::now(), true));
        }
    }
    /// The first call since we began. Was it there before, with a device that was chosen here?
    fn devices_again(&mut self, client: &str) {
        let path = crate::app::file("call.bin");
        let Some(text) = places::load::<String>(&path).filter(|t| !t.is_empty()) else { return };
        let old = self.st.call.as_ref().is_some_and(|c| c.since.is_none_or(|s| self.calling.start.is_some_and(|b| s <= b)));
        match Held::read(&text, client, util::now()).filter(|_| old) {
            Some((h, true)) => {
                self.calling.held = h.clone();
                self.company().hold(h);
            }
            r => {
                places::save_soon(path, String::new());
                if let Some((h, _)) = r {
                    self.calling.held = h;
                    self.devices_back();
                }
            }
        }
    }
    /// Nobody holds them any more, in the middle of a call. That has to be said: the others may hear another microphone.
    pub fn devices_back(&mut self) {
        let h = std::mem::take(&mut self.calling.held);
        for i in [1, 0] {
            if h.devices[i].is_some() {
                self.slipped(Slip::Back(i == 0));
            }
        }
    }
    fn slipped(&mut self, s: Slip) {
        if self.st.call.is_none() {
            return;
        }
        let (title, text) = match s {
            Slip::Back(true) => (tr("Discord is using its own microphone again"), tr("You can choose yours again in the panel of the call.")),
            Slip::Back(false) => (tr("Discord is using its own output again"), tr("You can choose yours again in the panel of the call.")),
            Slip::Open => (tr("Your microphone is on again"), tr("Discord has turned it back on. Turn it off again if you need to.")),
        };
        self.say(title, text);
    }
    /// Somebody has chosen in the list that is open: may it fold?
    pub fn device_seen(&mut self) {
        let (Some(at), Some(sides)) = (self.calling.chose, self.st.sides()) else { return };
        let Some(i) = company::LISTS.iter().position(|l| self.st.unfolded.contains(l)) else { return };
        let missed = self.st.theirs.is_some() && self.st.company.missed == Some(i);
        match then(at.elapsed().as_millis() as u64, sides[i].lags, sides[i].stays || missed) {
            Then::Wait => {}
            Then::Fold => drop(self.fold_devices()),
            Then::Explain => {
                self.calling.chose = None;
                self.back_to_arrow(company::LISTS[i]);
                let why = if missed { self.kept(i) } else { tr("Discord follows its own voice settings") };
                crate::uia::announce(self, why);
            }
        }
    }
    /// Tell the line what is worth listening to.
    pub fn accompany(&mut self) {
        self.follow_sound();
        let want = self.company_wanted();
        if want == self.calling.wanted {
            return;
        }
        self.calling.wanted = want;
        let client = self.st.cfg.bar.discord.clone();
        self.company().want(&client, want);
        if want != Want::Nothing && !std::mem::replace(&mut self.calling.looked, true) {
            self.devices_again(&client);
        }
    }
    pub fn company_says(&mut self, e: Event) {
        let c = &mut self.st.company;
        // It may have been on its way when somebody disconnected.
        if c.link != Link::On && matches!(e, Event::Room(..) | Event::Speaking(_) | Event::Voice(_) | Event::Sound(..) | Event::Taken(..) | Event::Slipped(_) | Event::Stopped(_)) {
            return;
        }
        match e {
            Event::Speaking(who) => {
                c.speaking = who;
                for s in &mut self.screens {
                    let _ = s.speaks(&self.st, self.motion);
                }
                return;
            }
            Event::Room(me, room) => {
                (c.me, c.room) = (me, room);
                self.strangers_go();
            }
            Event::Voice(v) => c.voice = v,
            Event::Sound(right, s) => self.sound_says(right, s),
            Event::Taken(mic, done) => self.device_taken(mic, done),
            Event::Held(h) => return self.devices_held(h),
            Event::Slipped(s) => return self.slipped(s),
            Event::Signed(r) => {
                let missed = r == Err(Trouble::TimedOut);
                match r {
                    Ok((client, right)) => {
                        c.right = if right { Right::Given } else { Right::Refused };
                        if let Some(g) = &mut c.guide {
                            g.more = false;
                        }
                        let old = self.st.cfg.bar.discord.clone();
                        self.st.company.link = Link::On;
                        if old != client {
                            if !old.is_empty() {
                                self.company().forget(old);
                            }
                            self.set(|c| c.bar.discord = client.clone());
                        }
                        self.calling.wanted = Want::Nothing;
                    }
                    Err(t) => {
                        if t == Trouble::NoChoice {
                            // It would say the same the next time, so nobody is led there again.
                            c.right = Right::Refused;
                        }
                        c.link = Link::Stopped(t);
                    }
                }
                self.dirty |= topic::PLAYERS;
                // They are in Discord, and done there. After five minutes they may be anywhere.
                if !missed {
                    self.open(What::Settings(Page::Bar), None, None);
                } else if self.settings_page() != Some(Page::Bar) {
                    return;
                }
                return self.join_moved();
            }
            Event::Stopped(t) => {
                c.link = Link::Stopped(t);
                c.forget();
                self.st.theirs = None;
                self.strangers_go();
                self.dirty |= topic::VIEW;
            }
            Event::Forgotten(true) => {}
            Event::Forgotten(false) => self.say(tr("That did not work"), tr("Windows Credential Manager still has the key. Remove the entry “ButterSmooth/Discord” there.")),
        }
        self.dirty |= topic::PLAYERS;
    }
    /// The pictures of those who are no longer there are forgotten.
    fn strangers_go(&mut self) {
        let here: Vec<String> = self.st.company.room.iter().flat_map(|r| &r.people).map(|p| format!("{PERSON}{}", p.picture)).collect();
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(PERSON) || here.contains(k));
    }

    pub fn joining(&mut self, j: Joining) {
        match j {
            Joining::Start => {
                let id = self.st.cfg.bar.discord.clone();
                let step = match self.st.company.link {
                    _ if id.is_empty() => Step::Create,
                    Link::Stopped(t) => t.step(),
                    _ => Step::Allow,
                };
                if !id.is_empty() {
                    self.st.drafts.insert(Field::DiscordId, TextBox::new(&id));
                }
                self.st.company.guide = Some(Guide::at(step));
                if let Link::Stopped(_) = self.st.company.link {
                    self.st.company.link = Link::Out;
                }
                self.open(What::Settings(Page::Bar), None, None);
                self.join_moved();
            }
            Joining::More => {
                self.st.drafts.insert(Field::DiscordId, TextBox::new(&self.st.cfg.bar.discord));
                self.st.company.guide = Some(Guide { more: true, ..Guide::at(Step::Allow) });
                self.open(What::Settings(Page::Bar), None, None);
                self.join_moved();
            }
            Joining::Step(s) => self.join_to(s),
            Joining::Next => {
                if let Some(s) = self.st.company.guide.as_ref().and_then(Guide::next) {
                    self.join_to(s);
                }
            }
            Joining::Leave => {
                self.stop_joining();
                self.st.company.guide = None;
                self.set_field(None);
                self.join_moved();
            }
            Joining::Page => {
                if let Some(g) = &mut self.st.company.guide {
                    g.opened = true;
                }
                self.dirty |= topic::VIEW;
                let at = self.keyboard();
                self.act(Act::Url(PORTAL.into()), at);
            }
            Joining::Copy(s) => {
                if self.copy(s) {
                    if let Some(g) = &mut self.st.company.guide {
                        g.copied = Some(s);
                    }
                    self.dirty |= topic::VIEW;
                    crate::uia::announce(self, tr("Copied"));
                }
            }
            Joining::Allow => {
                let Some(id) = client_id(self.st.draft(Field::DiscordId)) else { return self.join_to(Step::ClientId) };
                self.st.company.guide.get_or_insert_with(|| Guide::at(Step::Allow)).step = Step::Allow;
                self.st.company.link = Link::Waiting;
                self.company().link(id);
                self.join_moved();
            }
            Joining::Cancel => {
                self.stop_joining();
                self.join_to(Step::Allow);
            }
            Joining::Disconnect => {
                let id = self.st.cfg.bar.discord.clone();
                self.devices_back();
                self.set(|c| c.bar.discord.clear());
                (self.st.company, self.st.theirs) = Default::default();
                self.st.drafts.remove(&Field::DiscordId);
                self.strangers_go();
                self.calling.wanted = Want::Nothing;
                if !id.is_empty() {
                    self.company().forget(id);
                }
                if self.panel() == Some(&What::Widget(Island::Discord)) {
                    self.close(false);
                }
                self.dirty |= topic::VIEW | topic::PLAYERS;
                crate::uia::announce(self, tr("Discord is not connected"));
            }
        }
    }
    fn stop_joining(&mut self) {
        let c = &mut self.st.company;
        if c.link == Link::Waiting {
            if let Some(line) = &self.calling.company {
                line.give_up();
            }
        }
        if matches!(c.link, Link::Waiting | Link::Stopped(_)) {
            // With more rights or without, what was allowed before is still good.
            c.link = if c.guide.as_ref().is_some_and(|g| g.more) { Link::On } else { Link::Out };
            self.calling.wanted = Want::Nothing;
        }
    }
    fn join_to(&mut self, s: Step) {
        self.set_field(None);
        self.stop_joining();
        let more = self.st.company.guide.as_ref().is_some_and(|g| g.more);
        self.st.company.guide = Some(Guide { more, ..Guide::at(s) });
        self.join_moved();
    }
    /// The Client ID was entered.
    pub fn discord_id(&mut self) {
        match client_id(self.st.draft(Field::DiscordId)) {
            Some(id) => {
                self.st.drafts.insert(Field::DiscordId, TextBox::new(&id));
                self.join_to(Step::Allow);
            }
            None => {
                if let Some(g) = &mut self.st.company.guide {
                    g.trouble = Some(Trouble::NotAnId);
                }
                self.join_moved();
            }
        }
    }
    /// Another step is on show: say it, and let the keyboard go on from there.
    fn join_moved(&mut self) {
        self.dirty |= topic::VIEW;
        self.st.unfolded.clear();
        self.focus_mail = self.focus.is_some();
        if self.st.company.guide.as_ref().is_some_and(|g| g.step == Step::ClientId) && company::stand(&self.st) == company::Stand::Steps {
            self.focus_mail = false;
            self.window_field(Field::DiscordId);
        }
        crate::uia::announce(self, &company::speech(&self.st));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use smooth_core::company::{Person, Room};
    use smooth_core::config::{Config, Glass, Width};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::WinRT::*;

    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

    /// The lists of devices in the whole program, on a desktop nobody sees. The devices are made up, and none is really chosen.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_devices_fold -- --ignored`.
    #[test]
    #[ignore]
    fn the_devices_fold() {
        use crate::overlay::Slot;
        use smooth_core::line::SEEN;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothDevices"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Discord, Island::Status];
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(200);
        let call = What::Widget(Island::Discord);
        crate::render::call(&mut a.st, "on", 5);
        crate::render::devices(&mut a.st, false);
        a.open(call.clone(), None, None);
        a.run_for(200);
        let [mic, sound] = company::LISTS;
        let press = |a: &mut App, act: Act| {
            let at = a.keyboard();
            a.act(act, at);
            a.run_for(40);
        };
        let on = |a: &App| a.focus.and_then(|(w, slot, p)| a.screens.iter().find(|s| s.input == w)?.spot(slot, p).map(|s| s.0.act.clone()));

        // One at a time, and the same arrow folds it.
        press(&mut a, Act::Unfold(mic));
        assert_eq!(a.st.unfolded, [mic]);
        press(&mut a, Act::Unfold(sound));
        assert_eq!(a.st.unfolded, [sound]);
        press(&mut a, Act::Unfold(sound));
        assert!(a.st.unfolded.is_empty());

        // With the keyboard: down into the list, Escape leads back to the arrow, and once more closes the panel.
        press(&mut a, Act::Unfold(mic));
        let list = |a: &App, f: &dyn Fn(&Act) -> bool| {
            let (n, slot) = a.front().unwrap();
            let page = &a.screens[n].surface(slot).unwrap().page;
            (n, slot, page.order().into_iter().find(|p| page.spot(*p).is_some_and(|s| f(&s.act))).unwrap())
        };
        let (n, slot, p) = list(&a, &|x| matches!(x, Act::Line(true, id) if id == "1"));
        assert_eq!(slot, Slot::Pop);
        a.focus_on(n, slot, p);
        crate::win::push(crate::win::Ev::Key(VK_ESCAPE.0));
        a.run_for(60);
        assert!(a.st.unfolded.is_empty() && a.panel() == Some(&call));
        assert!(matches!(on(&a), Some(Act::Unfold(l)) if l == mic), "the keyboard is on the arrow");
        crate::win::push(crate::win::Ev::Key(VK_ESCAPE.0));
        a.run_for(60);
        assert!(a.panel().is_none());

        // It is folded when the panel comes back.
        a.open(call.clone(), None, None);
        press(&mut a, Act::Unfold(sound));
        a.close(false);
        a.run_for(300);
        a.open(call.clone(), None, None);
        a.run_for(60);
        assert!(a.st.unfolded.is_empty());

        // Chosen: the tick goes there, the program follows, and it folds after it was seen.
        let says = |a: &mut App, chosen: &str, stays: bool| {
            let mut s = a.st.line.clone().unwrap();
            (s[0].chosen, s[0].stays, s[0].lags) = (chosen.into(), stays, false);
            a.line_says(s);
        };
        press(&mut a, Act::Unfold(mic));
        press(&mut a, Act::Line(true, "1".into()));
        assert_eq!(a.st.line.as_ref().unwrap()[0].chosen, "1");
        says(&mut a, "1", false);
        a.run_for(100);
        assert_eq!(a.st.unfolded, [mic], "the choice can be seen");
        a.run_for(SEEN);
        assert!(a.st.unfolded.is_empty() && a.panel() == Some(&call));

        // It takes its time, so the list waits. It does not follow, so the list stays and says so.
        press(&mut a, Act::Unfold(mic));
        press(&mut a, Act::Line(true, "0".into()));
        a.run_for(SEEN + 200);
        assert_eq!(a.st.unfolded, [mic]);
        says(&mut a, "1", true);
        a.run_for(SEEN + 200);
        assert_eq!(a.st.unfolded, [mic]);
        // The one that is in use already is no question to anybody.
        press(&mut a, Act::Unfold(sound));
        press(&mut a, Act::Line(false, "3".into()));
        a.run_for(SEEN + 200);
        assert!(a.st.unfolded.is_empty());
        // Somebody goes on to the other list before it folds: that one stays.
        press(&mut a, Act::Unfold(sound));
        press(&mut a, Act::Line(false, "3".into()));
        press(&mut a, Act::Unfold(mic));
        a.run_for(SEEN + 200);
        assert_eq!(a.st.unfolded, [mic]);

        // Discord lets us choose: its own list, whatever Windows has. The names of its headphones are known from Windows.
        use smooth_core::company::End;
        a.st.company.link = Link::On;
        let end = |id: &str| End { chosen: id.into(), devices: [("default", "Default"), ("x", "Headphones (Studio Mic)"), ("y", "Yeti")].map(|(i, n)| (i.into(), n.into())).to_vec() };
        let sound = |a: &mut App, id: &str| a.company_says(Event::Sound(Some(true), Some([end(id), end("x")])));
        let tick = |a: &App| a.st.sides().unwrap()[0].chosen.clone();
        sound(&mut a, "x");
        a.run_for(60);
        assert_eq!((tick(&a).as_str(), a.st.company.right, a.st.unfolded.as_slice()), ("x", Right::Given, &[mic][..]));
        assert_eq!(a.st.sides().unwrap()[1].devices.iter().map(|d| d.headphones).collect::<Vec<_>>(), [false, true, false]);
        let windows = a.st.line.clone();
        press(&mut a, Act::Line(true, "y".into()));
        // Something else is told meanwhile. The tick waits for the end of it.
        sound(&mut a, "x");
        a.run_for(SEEN + 100);
        assert_eq!((tick(&a).as_str(), a.st.unfolded.as_slice()), ("y", &[mic][..]));
        sound(&mut a, "y");
        a.company_says(Event::Taken(true, true));
        a.run_for(60);
        assert_eq!((tick(&a).as_str(), a.st.unfolded.is_empty()), ("y", true));
        assert_eq!(a.st.line, windows, "Windows was left alone");
        // Without a line for a moment: the list stays as it is, and the choice goes on over the next one.
        press(&mut a, Act::Unfold(mic));
        press(&mut a, Act::Line(true, "x".into()));
        a.company_says(Event::Sound(None, None));
        a.run_for(SEEN + 100);
        assert_eq!((tick(&a).as_str(), a.st.unfolded.as_slice()), ("x", &[mic][..]));
        sound(&mut a, "x");
        a.company_says(Event::Taken(true, true));
        a.run_for(60);
        assert_eq!((tick(&a).as_str(), a.st.unfolded.is_empty()), ("x", true));
        sound(&mut a, "y");
        // It does not take it: the tick goes back, and the list stays and says so.
        press(&mut a, Act::Unfold(mic));
        press(&mut a, Act::Line(true, "default".into()));
        a.company_says(Event::Taken(true, false));
        a.run_for(SEEN + 200);
        assert_eq!((tick(&a).as_str(), a.st.unfolded.as_slice(), a.st.company.missed), ("y", &[mic][..], Some(0)));
        press(&mut a, Act::Line(true, "x".into()));
        assert!(a.st.company.missed.is_none());
        // The line is lost over it. The list of Windows is there again, and somebody is told.
        a.st.toast = None;
        a.company_says(Event::Sound(None, None));
        a.company_says(Event::Taken(true, false));
        assert!(a.st.theirs.is_none() && a.st.toast.as_ref().is_some_and(|t| t.note.body == tr("Discord has kept its microphone")));
        a.fold_devices();
        // What is held is said when it is lost, and there is somebody to hold it while nobody can see the bar.
        a.company_says(Event::Held(Held { devices: [Some("x".into()), None], muted: false }));
        a.st.toast = None;
        a.company_says(Event::Slipped(Slip::Back(true)));
        assert!(a.st.toast.as_ref().is_some_and(|t| t.note.title == tr("Discord is using its own microphone again")));
        a.st.toast = None;
        a.joining(Joining::Disconnect);
        assert!(a.st.toast.is_some() && !a.calling.held.any() && a.st.company.link == Link::Out);
        a.run_for(100);
        // Nothing is left to do once it is at rest.
        assert!(a.calling.chose.is_none() && !a.waiting(Tick::Chosen));
    }

    /// Through the guide in the whole program, on a desktop nobody sees. Nothing is asked of the real Discord.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_guide_leads -- --ignored`.
    #[test]
    #[ignore]
    fn the_guide_leads_there() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothGuide"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Discord, Island::Status];
        cfg.bar.resize(Island::Discord, Width::Wide);
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(200);
        let step = |a: &App| a.st.company.guide.as_ref().map(|g| g.step);

        a.joining(Joining::Start);
        a.run_for(200);
        assert_eq!((step(&a), a.settings_page()), (Some(Step::Create), Some(Page::Bar)));
        a.joining(Joining::Next);
        assert_eq!(step(&a), Some(Step::Set));
        a.joining(Joining::Next);
        a.run_for(100);
        assert_eq!((step(&a), a.st.field), (Some(Step::ClientId), Some(Field::DiscordId)), "one can type at once");

        // Something else was pasted, then the right thing with a space around it.
        a.st.drafts.insert(Field::DiscordId, TextBox::new("not a number"));
        a.discord_id();
        assert_eq!((step(&a), a.st.company.guide.as_ref().unwrap().trouble), (Some(Step::ClientId), Some(Trouble::NotAnId)));
        a.st.drafts.insert(Field::DiscordId, TextBox::new(" 123456789012345678 "));
        a.discord_id();
        assert_eq!((step(&a), a.st.draft(Field::DiscordId)), (Some(Step::Allow), "123456789012345678"));

        // Discord says no, then yes.
        a.st.company.link = Link::Waiting;
        a.company_says(Event::Signed(Err(Trouble::Denied)));
        a.run_for(60);
        assert_eq!((a.st.company.link, a.st.cfg.bar.discord.as_str()), (Link::Stopped(Trouble::Denied), ""));
        a.st.company.link = Link::Waiting;
        a.company_says(Event::Signed(Ok(("123456789012345678".into(), true))));
        a.run_for(60);
        assert_eq!((a.st.company.link, a.st.cfg.bar.discord.as_str()), (Link::On, "123456789012345678"));
        a.joining(Joining::Leave);
        assert!(a.st.company.guide.is_none() && a.st.company.link == Link::On);

        // One that may only read. It goes on while somebody reads the page, and also when Discord says no.
        a.company_says(Event::Sound(Some(false), None));
        assert_eq!(a.st.company.right, Right::Missing);
        a.joining(Joining::More);
        a.run_for(60);
        assert_eq!((step(&a), company::stand(&a.st), a.st.company.link), (Some(Step::Allow), company::Stand::Steps, Link::On));
        a.st.company.link = Link::Waiting;
        a.company_says(Event::Signed(Err(Trouble::NoChoice)));
        a.run_for(60);
        assert_eq!(company::stand(&a.st), company::Stand::Trouble(Trouble::NoChoice));
        a.joining(Joining::Leave);
        assert_eq!((a.st.company.link, a.st.company.right, a.st.cfg.bar.discord.as_str()), (Link::On, Right::Refused, "123456789012345678"));
        a.joining(Joining::More);
        a.st.company.link = Link::Waiting;
        a.joining(Joining::Cancel);
        assert_eq!((a.st.company.link, a.st.company.guide.as_ref().unwrap().more), (Link::On, true));
        a.st.company.link = Link::Waiting;
        a.company_says(Event::Signed(Ok(("123456789012345678".into(), true))));
        assert_eq!((company::stand(&a.st), a.st.company.right), (company::Stand::Done, Right::Given));
        a.joining(Joining::Leave);

        // The picture of somebody who left goes, and so does everything when the key is taken back.
        let one = |n: &str| Person { id: n.into(), name: n.into(), picture: n.into(), muted: false, deafened: false };
        let room = |all: &[&str]| Event::Room(None, Some(Room { id: "1".into(), name: "x".into(), people: all.iter().map(|n| one(n)).collect() }));
        a.company_says(room(&["a", "b"]));
        for n in ["a", "b"] {
            a.st.icons.borrow_mut().insert(format!("{PERSON}{n}"), None);
        }
        a.company_says(room(&["a"]));
        let kept = |a: &App| a.st.icons.borrow().keys().filter(|k| k.starts_with(PERSON)).count();
        assert_eq!(kept(&a), 1);
        a.company_says(Event::Stopped(Trouble::Expired));
        a.run_for(60);
        assert_eq!((kept(&a), a.st.company.room.is_none(), a.st.company.link), (0, true, Link::Stopped(Trouble::Expired)));
        // What was still on its way changes nothing.
        a.company_says(room(&["a"]));
        assert!(a.st.company.room.is_none());
        a.joining(Joining::Start);
        assert_eq!(step(&a), Some(Trouble::Expired.step()));
        assert_eq!(a.calling.wanted, Want::Nothing);
    }
}
