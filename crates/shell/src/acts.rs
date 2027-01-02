//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::centre::{self, Added};
use smooth_core::chat::Maker;
use smooth_core::edit::TextBox;
use smooth_core::guide::Step;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::tips::Tip;
use smooth_core::{arrange, Rect};
use smooth_platform::{apps, audio, calls, clipboard, keys, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Whether an entry of a menu is done at once, without a window or a panel that would want the keyboard.
fn brings_nothing(a: &Act) -> bool {
    matches!(
        a,
        Act::None
            | Act::Pin(_)
            | Act::Unpin(_)
            | Act::StartPin(..)
            | Act::ResetIcon(_)
            | Act::HideApp(_)
            | Act::CloseApp(_)
            | Act::EndTask(_)
            | Act::EndProcess(_)
            | Act::Set(_)
            | Act::RestartExplorer
            | Act::Row(_)
            | Act::Copy(_)
            | Act::Media(_)
            | Act::Route(..)
            | Act::Trumpet(_)
            | Act::PinList(_)
            | Act::HushPacket
            | Act::Network(_)
    )
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        self.tip_pressed(&a);
        // A menu is gone once something was chosen from it.
        let chosen = at.slot == Slot::Menu;
        if chosen {
            self.close_menu();
        }
        let done = chosen && brings_nothing(&a);
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Toolbox => self.toolbox(at.monitor),
            Act::Use(t) => self.use_tool(t, at.monitor),
            Act::Hear(t) => self.choose_key((self.st.toolbox.hears != Some(t)).then_some(t)),
            Act::ShotFolder => {
                let link = self.link.clone();
                util::thread("folder", move || {
                    if let Some(f) = crate::pick::folder() {
                        link.send(crate::jobs::Msg::Then(Box::new(move |a: &mut App| a.set(|c| c.tools.folder = f))));
                    }
                });
            }
            Act::Shoot(s) => self.shoot(s, at.monitor),
            Act::Speak(s) => self.speak(s, at.monitor),
            Act::Wear(i) => self.wear(i, None),
            Act::Unfold(what) => {
                let open = !self.st.unfolded.contains(&what);
                if crate::views::company::LISTS.contains(&what) {
                    // One of them at a time.
                    self.fold_devices();
                }
                self.st.unfolded.retain(|x| *x != what);
                if open {
                    self.st.unfolded.push(what);
                }
                self.reveal |= open;
                self.dirty |= topic::VIEW;
            }
            Act::UnfoldLimit(id) => {
                let open = !self.st.limits_open.contains(&id);
                self.st.limits_open.retain(|x| *x != id);
                if open {
                    self.st.limits_open.push(id);
                }
                self.reveal |= open;
                self.dirty |= topic::VIEW;
            }
            Act::Try(words) => {
                self.open(What::Start, Some(at.monitor), None);
                self.st.drafts.insert(Field::Search, TextBox::new(words));
                self.edited(Field::Search);
            }
            Act::Arrange(true) => {
                // The window of the settings is no screen: there it is about the one that is chosen.
                let there = self.screen(at.monitor).map(|s| s.m.id);
                self.arrange(there.unwrap_or(self.st.on_desk()));
            }
            Act::Arrange(false) => self.end_arrange(true),
            Act::Resize(i) => {
                let next = arrange::next(self.st.cfg.widths(i), self.st.width_on(at.monitor, i));
                self.arrange_row(at.monitor, |r| r.size(i, next));
            }
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, at.monitor, p) != Some(i))) {
                    // The keyboard goes back to the same window, only later.
                    let before = self.before;
                    self.close(false);
                    self.before = before;
                }
                let list = matches!(m, Menu::Places(_));
                let led = self.focus.filter(|_| list || self.walking || matches!(m, Menu::Preset(_) | Menu::Presets | Menu::Note(_))).map(|f| (f, What::Menu(m.clone())));
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y);
                self.led = led;
                // It lies beside what leads to it.
                if let Some(p) = self.shown.menu.as_mut().filter(|_| list) {
                    p.from = at.from;
                }
            }
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(What::Player) if !self.is_open(&What::Player, at.monitor) && self.st.web_guide.is_none() && self.raise_player() => {}
            // It stands there without the keyboard. Whoever calls it with a key wants to go there.
            Act::Toggle(What::Player) if self.guide_open() && !self.active && at.slot == Slot::Pop => self.take_keyboard(at.monitor),
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floats() && panel_owner(&self.st, at.monitor, &w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps))).then_some(at.from);
                    // With no mailbox yet, its widget leads to connecting one.
                    let begin = w == What::Mail && at.slot == Slot::Bar(smooth_core::config::Island::Mail) && self.st.cfg.mail.accounts.is_empty();
                    self.open(w, Some(at.monitor), from);
                    if begin && self.st.guide.is_none() {
                        self.post(crate::post::Post::Begin);
                    }
                }
            }
            Act::Close if self.screens.is_own(at.monitor) => self.close_window(),
            Act::Close => self.close(true),
            Act::Minimize => {
                if let Some(s) = &self.screens.own {
                    crate::win::shrink(s.input, self.run.hands_off);
                }
            }
            Act::WindowsStart => {
                self.close(false);
                if !self.run.hands_off {
                    self.theirs.wanted();
                    smooth_platform::keys::windows_start();
                }
            }

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Jump(id, what) => self.jump(&id, &what),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => self.start_pin(id, on),
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    self.close_listed(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Program(step, exe) => self.program(step, exe),
            Act::Window(h) => {
                // Alt has nothing left to decide.
                keys::SWITCHING.store(false, Relaxed);
                self.close(false);
                wins::activate(h);
            }
            Act::Frame(f) => self.frame(f),
            Act::ShowDesktop => self.show_desktop(),
            Act::Keyboard(id) => self.type_with(id),
            // The button of the wheel says so itself.
            Act::CloseWindow(h) if self.panel() == Some(&What::Switch) => self.close_in_switch(h, crate::parting::How::Cross),
            Act::CloseWindow(h) => {
                self.close_listed(h);
                if matches!(self.panel(), Some(What::Windows(_))) {
                    // It may ask whether to save first, so its picture stays until it is really gone.
                    self.after(Tick::Windows, 200);
                    return;
                }
                self.st.wins.retain(|x| x.hwnd != h);
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(media::Cmd::Skip(by)) => {
                if let Some(to) = self.st.track.as_ref().map(|t| t.now() + by) {
                    self.seek_to(to);
                }
            }
            // Browsers do not hand these on, but our extension does.
            Act::Media(media::Cmd::Shuffle) if self.st.web_plays() => self.tube_do(smooth_core::tube::shuffle()),
            Act::Media(media::Cmd::Repeat) if self.st.web_plays() => self.tube_do(smooth_core::tube::repeat()),
            Act::Media(c) => {
                if c == media::Cmd::Prev {
                    self.st.music.back();
                    self.st.web.back();
                }
                if matches!(c, media::Cmd::Prev | media::Cmd::Next) {
                    self.pages.asked(Instant::now());
                }
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                self.press_player(c);
            }
            Act::Discord(window, switch, on) => {
                let set = smooth_platform::discord::Set { window, switch, on, at: Instant::now() };
                if let Some(to) = &self.calling.ask {
                    let _ = to.send(set);
                } else if let Some(to) = &self.calling.bar {
                    to.send(calls::Cmd::Set(set));
                }
            }
            Act::Line(mic, id) => self.take_device(mic, id),
            Act::HangUp(window) => {
                if let Some(to) = &self.calling.bar {
                    to.send(calls::Cmd::Leave(window, Instant::now()));
                }
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::FocusFor(min) => self.timer(min * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    t.pause(util::local_now());
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerMore(secs) => {
                if let Some(t) = &mut self.st.timer {
                    t.more(secs);
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::StashRead(id) => self.read_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.st.settled = true;
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => self.delete(&[id]),
            Act::StashClear => self.clear_clips(),
            Act::StashRow(id) => self.click_clip(id),
            Act::StashCheck(id) => self.pick_clip(id),
            Act::StashCloser(id) => self.look_closer(id),
            Act::StashSee(id) => self.see_clip(id),
            Act::StashSecret(id, yes) => self.say_secret(id, yes),
            Act::Emoji(e) => self.emoji(e, at.monitor),
            Act::Awake(w) => self.waking(w),
            Act::PickAll => self.pick_all(),
            Act::PickNone => self.unpick(),
            Act::PickPaste => self.paste_picked(),
            Act::PickCopy => self.copy_picked(),
            Act::PickPin => self.pin_picked(),
            Act::PickDelete => {
                let ids = self.st.picked.clone();
                self.delete(&ids);
            }
            Act::Resume(r) => self.reply(r),
            Act::Space(s) => self.space(s),
            Act::Arrival(a) => self.arrival(a),
            Act::StashUndo => self.undo_delete(),
            Act::TodoDone(i) => {
                let today = self.st.today();
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                    // What was left over has been done today, and can still be taken back there.
                    if t.done && t.day < today {
                        t.day = today;
                    }
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.note(id).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if n.tray.as_ref().is_some_and(tray::balloon_clicked) => {
                        // Not every program listens. Then its window has to do.
                        let front = wins::foreground();
                        let there = n.tray.as_ref().is_some_and(|i| tray::owner_pid(i) == tray::window_pid(front));
                        if !n.aumid.is_empty() && !there {
                            self.unanswered = Some((self.st.sender(&n), front));
                            self.later(Tick::Answer, 1000);
                        }
                    }
                    // The program itself knows what it was about.
                    Some(n) if n.launch.is_some() && !n.aumid.is_empty() => n.launch.clone().into_iter().for_each(|what| self.answer(&n, what)),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::Noting(n) => self.noting(n),
            Act::Follow => self.follow_offer(),
            Act::CopyCode => {
                // A link may have taken its place just now, and that has nothing to copy.
                if let Some(c) = self.st.code.clone().filter(|c| c.way.is_none()) {
                    if self.copy_code(&c.digits) {
                        self.code_copied(&c.digits);
                    }
                }
            }

            Act::Back(b) => self.back(b),
            Act::Day(d) => self.day_clicked(d),
            Act::Cal(d) => self.diary(d),
            Act::Pins(p) => self.pin(p),
            Act::EventDelete(i) => {
                // The panel shows one day, and of what is repeated only that one goes.
                let day = self.st.day;
                match self.st.own.get_mut(i) {
                    Some(e) if e.repeat.on() => smooth_core::diary::drop_day(e, day),
                    Some(_) => drop(self.st.own.remove(i)),
                    None => {}
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::DisconnectMail(user) => {
                self.disconnect_mail(&user);
            }
            Act::Post(p) => self.post(p),
            Act::PinList(p) => self.pin_list(&p),
            Act::ShowLists => {
                self.set(|c| c.music.offers = smooth_core::config::Offers::Playlists);
                if self.st.cfg.music.pins.is_empty() {
                    self.st.music.tab = smooth_core::music::Tab::Playlists;
                    self.open(What::Player, Some(at.monitor), None);
                }
            }
            Act::Tubing(t) => self.tubing(t),
            Act::Song(_) | Act::SongTab(_) | Act::Face | Act::SongAgain | Act::Walk(_) | Act::SongShow(_) | Act::ShowPlayer => self.song(a),
            Act::Lyrics(l) => self.lyric(l, at.monitor),
            Act::Chat(c) => self.chatting(c, at.monitor),
            Act::Connecting(c) => self.connecting(c),
            Act::Joining(j) => self.joining(j),
            Act::Report(r) => self.reporting(r),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.chose(&h);
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                // As in Windows, Shift with Restart leads to the recovery options.
                let shift = crate::win::held(windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT);
                self.close(false);
                self.save();
                use util::session::*;
                type Leave = fn(bool) -> bool;
                let (name, leave): (_, Leave) = match s {
                    Session::Lock => return lock(),
                    Session::Sleep => return sleep(),
                    Session::Hibernate => return hibernate(),
                    Session::SwitchUser => ("Switch user", |_| let_go()),
                    Session::Disconnect => ("Close the remote connection", |_| let_go()),
                    Session::SignOut => ("Sign out", |_| sign_out()),
                    Session::Restart => ("Restart", restart),
                    Session::ShutDown => ("Shut down", |_| shut_down()),
                    Session::UpdateRestart => ("Update and restart", |_| update(true)),
                    Session::UpdateShutDown => ("Update and shut down", |_| update(false)),
                };
                // Windows asks the process that knows all passwords whether we may, and that one may take its time.
                let question = move || leave(shift);
                self.ask_away("end the session", question, move |a, begun| {
                    if !begun {
                        a.say(tr(name), tr("That did not work"));
                    }
                });
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Device(..) | Act::Vpn(..) | Act::Share(_) | Act::ShareKey(_) | Act::Guests | Act::Silent(_) => self.reach(a),
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Network(c) => {
                let _ = self.to.net.send(c);
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Input(id) => {
                self.st.sound.input.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Trumpet(w) => self.preset(w),
            Act::Route(id, to) => self.route(&id, &to),
            Act::StartTrumpet => self.start_trumpet(),
            Act::PresetName(on) => self.name_preset(on),
            Act::TrumpetSettings => self.trumpet_settings(at),
            Act::TrumpetMixer => self.trumpet_mixer(at),
            Act::TrumpetOffer(yes) => self.set(|c| {
                c.bar.trumpet_offered = true;
                if yes {
                    c.bar.add(smooth_core::config::Island::Trumpet);
                }
            }),
            Act::Mixer => {
                self.st.mixer ^= true;
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::MuteMusic => self.mute_music(),
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            // With the tools on the bar it is that one everywhere.
            Act::Url(u) if u.starts_with("ms-screenclip:") && self.st.anywhere(smooth_core::config::Island::Toolbox) && self.may_shoot() => self.begin_shot(crate::shoot::Aim::Area, at.monitor),
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&crate::pictures::ours().lend(&u).unwrap_or(u));
                });
            }
            Act::Tool(i, admin) => {
                self.expect();
                self.close(false);
                util::thread("tool", move || _ = crate::tools::start(i, admin));
            }
            Act::Notices => {
                self.expect();
                self.close(false);
                util::thread("open", || {
                    // The program carries it along, so that no copy is without it.
                    let at = crate::app::file("licences.txt");
                    if std::fs::write(&at, include_str!("../../../THIRD-PARTY-LICENSES.txt")).is_ok() {
                        util::open(&at.to_string_lossy());
                    }
                });
            }
            Act::Setting(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    smooth_platform::settings::open(&p);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&crate::pictures::ours().lend(&p).unwrap_or(p)));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Desk(m) => {
                self.st.desk = Some(m);
                self.dirty |= topic::VIEW;
            }
            Act::Lighten(yes) => self.lightened(yes),
            Act::Tour(go) => self.tour(go, at),
            Act::Again(yes) => self.notes_answered(yes),
            Act::Answer(a) => self.answers(a),
            Act::Reach(r) => {
                self.st.reach = r;
                self.dirty |= topic::VIEW;
            }
            Act::Row(f) => self.arrange_row(at.monitor, |r| f(r)),
            Act::Autostart(on) if self.st.packaged => {
                self.tour_hears(on);
                self.start_with_windows(on)
            }
            Act::Autostart(on) => {
                self.tour_hears(on);
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::PutOn => self.put_music_on(),
            Act::Install if !self.st.installing => {
                self.st.installing = true;
                self.dirty |= topic::VIEW;
                let link = self.link.clone();
                // Not one of the usual threads: the shortcut wants another kind.
                std::thread::spawn(move || link.send(jobs::Msg::NotInstalled(crate::install::install_from_within().message())));
            }
            Act::Install => {}
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after the next answer of Claude Code.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => self.fetch_update(),
            Act::Packet => self.packet_clicked(at),
            Act::Notes(i) => self.turn_to(i, true),
            Act::HushPacket => self.hush_packet(),
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.close_for_good(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.sort_unstable();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
        if done {
            self.leave_menu();
        }
    }

    /// Ask one of the listed windows to close, unless its number has gone to another one since.
    fn close_listed(&self, h: isize) {
        if self.makers.get(&h).is_some_and(|m| wins::whose(h).as_ref() == Some(m)) {
            wins::close(h);
        }
    }
    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| wins::minimized(w[i]));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    pub fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    pub fn launch(&mut self, id: String, admin: bool) {
        if id == SETTINGS {
            return self.open(What::Settings(self.settings_page().unwrap_or(Page::General)), None, None);
        }
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer::new(secs, Duration::from_secs(secs.max(1) as u64), focus, util::local_now()));
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    pub fn dismiss(&mut self, id: u32) {
        if let Some(who) = self.st.note(id).filter(|n| !n.aumid.is_empty()).map(|n| self.st.sender(n)) {
            self.tip_counts(Tip::Mute, &who);
        }
        // Windows may have filed the message of a tray icon under a number of its own.
        let shown = self.st.toast.as_ref().map(|t| &t.note).filter(|n| n.id == 0 && id == 0);
        if let Some(filed) = shown.and_then(|c| self.st.notes.iter().find(|n| self.st.same_message(c, n))).map(|n| n.id) {
            self.to.notes(notify::Cmd::Remove(filed));
            self.st.notes.retain(|n| n.id != filed);
        }
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    /// Where that part of a screen is on the desktop.
    fn on_desktop(screen: &crate::overlay::Overlay, r: Rect) -> RECT {
        let at = |v: f32, from: i32| from + (v * screen.scale).round() as i32;
        RECT { left: at(r.x, screen.m.x), top: at(r.y, screen.m.y), right: at(r.right(), screen.m.x), bottom: at(r.bottom(), screen.m.y) }
    }
    /// The pointer rests on an icon of the notification area. Whether its program shows something of its own there.
    pub fn meet_icon(&mut self, i: usize, monitor: isize, r: Rect) -> bool {
        self.leave_icon();
        let Some(place) = self.screen(monitor).map(|s| Self::on_desktop(s, r)) else { return false };
        let Some(t) = self.st.tray.get(i).cloned() else { return false };
        let own = tray::rest(&t, util::cursor(), place);
        self.met = Some(t);
        own
    }
    /// It has gone on, or clicks.
    pub fn leave_icon(&mut self) {
        if let Some(t) = self.met.take() {
            tray::leave(&t, util::cursor());
        }
    }
    pub fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        self.leave_icon();
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let place = Self::on_desktop(screen, at.from);
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, place);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        self.run.hands_off || clipboard::write(self.link_host(), clipboard::Clip::Text(t.into())).soon()
    }
    pub fn copy_code(&self, t: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), t).soon()
    }
    /// Remember what was picked for what was typed.
    pub fn chose(&mut self, h: &crate::state::Hit) {
        if let Some(what) = crate::search::habit(h).filter(|_| self.st.cfg.search.habits) {
            let typed = self.st.draft(Field::Search).to_string();
            self.st.habits.learn(&typed, what, util::now());
            self.unsaved.habits = true;
            self.after(Tick::Save, 500);
        }
    }
    pub fn todos_changed(&mut self) {
        // Taking back what was done before would lose this.
        self.st.cal.before = None;
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    pub fn events_changed(&mut self) {
        self.st.cal.before = None;
        self.bells();
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Forget the password and the mailbox. `false`: Windows did not let go of the password, so it stays in the list, switched off.
    pub fn disconnect_mail(&mut self, user: &str) -> bool {
        let Some(account) = self.st.cfg.mail.accounts.iter().find(|a| a.user == user) else { return true };
        self.st.mail_error = None;
        let gone = smooth_platform::mail::forget(account);
        if gone {
            self.set(|config| config.mail.accounts.retain(|a| a.user != user));
        } else {
            self.set(|config| {
                for account in config.mail.accounts.iter_mut().filter(|a| a.user == user) {
                    account.enabled = false;
                }
            });
            self.st.mail_error = Some("Could not remove the password from Windows Credential Manager");
        }
        gone
    }
    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = if f.secret() { String::new() } else { self.st.draft(f).trim().to_string() };
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::MailUser if self.st.guide.as_ref().is_some_and(|g| g.step == Step::SignIn) => self.set_field(Some(Field::MailPassword)),
            Field::MailUser | Field::MailServer | Field::MailPassword | Field::MailPort => self.mail_entered(),
            Field::SpotifyId => self.spotify_id(),
            Field::DiscordId => self.discord_id(),
            Field::Song => self.first_song(),
            Field::ClaudeKey => self.keep_key(Maker::Claude),
            Field::ChatGptKey => self.keep_key(Maker::ChatGpt),
            Field::GeminiKey => self.keep_key(Maker::Gemini),
            Field::Space => self.save_space(),
            Field::Preset => self.save_preset(),
            Field::Folder => self.folder_named(),
            Field::Lists | Field::Search | Field::Clips | Field::Chat | Field::ChatFind | Field::ChatName | Field::BugWhat | Field::BugDoing | Field::Caption => {}
            Field::Add => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                match centre::line(&text, today, self.st.day) {
                    None => return,
                    Some(Added::Timer(s, focus)) => self.timer(s.unwrap_or(self.st.cfg.home.focus_minutes * 60), focus),
                    Some(Added::Event(e)) => self.add_event(e),
                    Some(Added::Todo { text, day, named }) => self.add_todo(text, day, named),
                }
                clear(self);
            }
            Field::Entry => self.save_entry(),
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                if let Some(url) = smooth_core::feeds::calendar(&text) {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                } else if !text.is_empty() {
                    self.say(tr("Only addresses that start with https:// work"), "");
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
            Field::MailName => self.naming(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        if f.secret() {
            return;
        }
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::ChatName => self.name_talk(),
            Field::Folder => self.name_folder(&t),
            Field::MailName => self.name_box(),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain_mut(|e| {
            // Of what goes on for years nobody has to know which days were ticked off long ago.
            e.done.retain(|d| d.at(0) > old);
            smooth_core::diary::alive(e, old)
        });
    }
}
