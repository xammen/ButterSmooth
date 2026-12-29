// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The row of copied things in the whole program, on a desktop nobody sees, with the keys, the mouse and the wheel.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell a_hand_and_the_keys_in_the_row -- --ignored --nocapture`.
use crate::app::{file, App, Run, Tick};
use crate::jobs::Copied;
use crate::overlay::Slot;
use crate::state::What;
use crate::surface::Place;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Glass, Island};
use smooth_core::stash::{Sort, StashKind};
use smooth_platform::util::Monitor;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

fn key(a: &mut App, k: VIRTUAL_KEY) {
    win::push(Ev::Key(k.0));
    a.run_for(60);
}
fn write(a: &mut App, text: &str) {
    for c in text.chars() {
        win::push(Ev::Key(c.to_ascii_uppercase() as u16));
        win::push(Ev::Char(c));
    }
    a.run_for(120);
}
/// Where a card is, in pixels of the desktop.
fn card(a: &App, i: usize) -> (i32, i32) {
    let s = a.screens.iter().find(|s| s.surface(Slot::Pop).is_some()).expect("nothing is open");
    let (_, r) = s.spot(Slot::Pop, Place::Body(i)).expect("no such card");
    (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
}
/// One that is in sight, wherever the row has come to rest.
fn seen(a: &App) -> (i32, i32) {
    card(a, (scrolled(a) / crate::views::clips::PITCH).ceil() as usize + 1)
}
fn scrolled(a: &App) -> f32 {
    a.screens.iter().find_map(|s| s.surface(Slot::Pop)?.page.cards()).map_or(0.0, |r| r.scrolled())
}
fn open(a: &App) -> bool {
    a.panel() == Some(&What::Clips)
}

/// The whole program on a desktop of its own, as long as what comes with it is there.
fn begin() -> (App, impl Sized) {
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothClips"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    // Upright and narrow, as a turned screen is.
    crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 1440, h: 2560, scale: 1.5, primary: true }]);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.bar.order = vec![Island::Apps, Island::Clips, Island::Status];
    c.save(&file("config.toml")).unwrap();
    (App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap(), queue)
}

/// The clipboard itself is not touched: automatic checks leave it alone.
/// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell a_password_stays_behind -- --ignored --nocapture`
#[test]
#[ignore = "needs a desktop"]
fn a_password_stays_behind_its_dots() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin();
    a.run_for(1200);
    a.st.cfg.feeds.clipboard = true;
    for t in ["Bonjour", "kT7#wZ4&nBq9$Lx2"] {
        a.copied(Copied { source: None, kind: StashKind::Text(t.into()), picture: None, small: None });
    }
    a.st.cfg.feeds.clipboard = false;
    let id = a.st.stash.items[0].id;
    let name = |a: &App| crate::views::clips::spots(&a.st)[0].label.clone();
    a.open(What::Clips, None, None);
    a.run_for(500);
    assert!(name(&a).starts_with("kT7•") && !name(&a).contains("wZ4"), "{}", name(&a));
    // The eye, and closed again.
    assert!(a.clips_key(VK_E, true));
    a.run_for(300);
    assert!(name(&a).starts_with("kT7#wZ4&nBq9$Lx2"));
    a.close(false);
    a.run_for(300);
    a.open(What::Clips, None, None);
    a.run_for(500);
    assert!(!name(&a).contains("wZ4"), "it is covered again");
    // Typed letter by letter it does not give itself away.
    write(&mut a, "wz4");
    assert!(a.st.clips.is_empty());
    a.close(false);
    a.open(What::Clips, None, None);
    a.run_for(300);
    // Used with another one, both together are no less private.
    a.st.picked = a.st.clips.clone();
    a.copy_picked();
    a.run_for(300);
    assert!(a.st.stash.items.len() == 3 && a.st.stash.items[0].private() && !a.st.stash.items[0].line().contains("wZ4"));
    // Somebody knows better, and later changes their mind.
    a.say_secret(id, false);
    assert!(a.st.stash.get(id).unwrap().line().contains("wZ4"));
    a.say_secret(id, true);
    // Nothing waits as long as they stay for good, and one timer does when they do not.
    assert!(!a.waiting(Tick::Secrets));
    a.set(|c| c.feeds.forget = smooth_core::config::Forget::Hour);
    a.run_for(100);
    assert!(a.waiting(Tick::Secrets) && a.st.stash.items.len() == 3);
    a.st.stash.items.iter_mut().for_each(|i| i.at -= 3600);
    a.st.stash.items[0].pinned = true;
    a.after(Tick::Secrets, 0);
    a.run_for(200);
    assert!(a.st.stash.get(id).is_none() && a.st.stash.items.len() == 2, "what is pinned stays, and what is no password");
    assert!(!a.waiting(Tick::Secrets));
}

#[test]
#[ignore = "needs a desktop"]
fn a_hand_and_the_keys_in_the_row() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    crate::render::messy(&mut a.st);
    a.run_for(1200);
    let h = a.screens[0].input;
    let click = |a: &mut App, b: Button, (x, y): (i32, i32)| {
        win::push(Ev::Move(h, x, y));
        a.run_for(30);
        win::push(Ev::Press(h, b, x, y));
        a.run_for(30);
        win::push(Ev::Release(h, b, x, y));
        a.run_for(60);
    };

    // The widget opens it and closes it again.
    let r = a.screens[0].island(Island::Clips).expect("it is not in the bar");
    let sign = (a.screens[0].m.x + (r.cx() * 1.5) as i32, a.screens[0].m.y + (r.cy() * 1.5) as i32);
    click(&mut a, Button::Left, sign);
    a.run_for(500);
    assert!(open(&a));
    click(&mut a, Button::Left, sign);
    a.run_for(500);
    assert!(!open(&a));

    // The keys. The pointer has gone away first.
    win::push(Ev::Leave(h));
    a.open(What::Clips, None, None);
    a.run_for(500);
    let all = a.st.clips.clone();
    let last = all.len() - 1;
    assert_eq!((a.st.selected, scrolled(&a)), (0, 0.0), "the newest is chosen already");
    for (k, want) in [(VK_RIGHT, 1), (VK_RIGHT, 2), (VK_LEFT, 1), (VK_END, last), (VK_RIGHT, last), (VK_HOME, 0), (VK_LEFT, 0)] {
        key(&mut a, k);
        assert_eq!(a.st.selected, want, "{k:?}");
    }
    key(&mut a, VK_END);
    a.run_for(700);
    assert!(scrolled(&a) > 1000.0);
    key(&mut a, VK_HOME);
    a.run_for(700);
    assert!(scrolled(&a) < 1.0);
    // Closer, on to the next one from there, and back.
    key(&mut a, VK_SPACE);
    assert!(a.st.closer);
    key(&mut a, VK_RIGHT);
    assert!(a.st.closer && a.st.selected == 1);
    key(&mut a, VK_ESCAPE);
    assert!(!a.st.closer && open(&a), "Esc only takes one step back");
    for want in [Sort::Texts, Sort::Pictures, Sort::Links, Sort::Files, Sort::Kept, Sort::All] {
        key(&mut a, VK_TAB);
        assert!(a.st.sort == want && a.st.selected == 0 && !a.st.clips.is_empty());
    }
    // What is typed is looked for at once, and a space belongs to it.
    write(&mut a, "le port");
    assert!(a.st.clips.len() < all.len() && !a.st.clips.is_empty() && !a.st.closer);
    write(&mut a, " introuvable");
    assert!(a.st.clips.is_empty());
    for k in [VK_RIGHT, VK_LEFT, VK_DELETE, VK_RETURN, VK_UP] {
        key(&mut a, k);
    }
    assert!(open(&a), "there is nothing to paste");
    a.close(false);
    a.open(What::Clips, None, None);
    a.run_for(600);
    assert_eq!(a.st.clips, all, "it begins anew");

    // One is copied while it is open.
    key(&mut a, VK_RIGHT);
    // Only told so: the clipboard of the user is not listened to.
    a.st.cfg.feeds.clipboard = true;
    a.copied(Copied { source: None, kind: StashKind::Text("Tout neuf".into()), picture: None, small: None });
    a.st.cfg.feeds.clipboard = false;
    a.run_for(700);
    assert_eq!(a.st.clips.len(), all.len() + 1);
    let on = a.st.clips[a.st.selected];
    assert!(on == all[1] || a.st.selected == 0, "what was chosen stays chosen");
    // Deleted, and brought back.
    key(&mut a, VK_HOME);
    let new = a.st.clips[0];
    key(&mut a, VK_DELETE);
    a.run_for(400);
    assert_eq!(a.st.clips, all);
    a.undo_delete();
    a.run_for(400);
    assert_eq!(a.st.clips[0], new);

    // The wheel glides, further than one card, and stops by itself.
    let (x, y) = card(&a, 1);
    win::push(Ev::Move(h, x, y));
    for _ in 0..3 {
        win::push(Ev::Wheel(h, -120, x, y));
        a.run_for(40);
    }
    a.run_for(900);
    let far = scrolled(&a);
    assert!(far > 200.0, "{far}");
    a.run_for(200);
    assert_eq!(scrolled(&a), far);
    for _ in 0..12 {
        win::push(Ev::Wheel(h, 120, x, y));
        a.run_for(16);
    }
    a.run_for(900);
    assert_eq!(scrolled(&a), 0.0);
    // A hand throws it: it goes on after the hand has let go, and nothing is pasted.
    win::push(Ev::Press(h, Button::Left, x, y));
    for i in 1..=10 {
        win::push(Ev::Move(h, x - i * 24, y));
        a.run_for(10);
    }
    let held = scrolled(&a);
    assert!((held - 160.0).abs() < 12.0, "it is under the hand: {held}");
    win::push(Ev::Release(h, Button::Left, x - 240, y));
    a.run_for(1500);
    assert!(scrolled(&a) > held + 60.0 && open(&a), "{held} {}", scrolled(&a));
    // Lost in the middle of it.
    let (x, y) = seen(&a);
    win::push(Ev::Press(h, Button::Left, x, y));
    win::push(Ev::Move(h, x + 60, y));
    a.run_for(20);
    win::push(Ev::Lost);
    a.run_for(900);
    assert!(open(&a));
    // The other button opens the menu of a card.
    let at = seen(&a);
    click(&mut a, Button::Right, at);
    a.run_for(300);
    assert!(a.shown.menu.is_some());
    key(&mut a, VK_ESCAPE);
    a.run_for(300);
    assert!(a.shown.menu.is_none() && open(&a));

    // A click uses it, which closes the row. It is the newest then.
    key(&mut a, VK_HOME);
    a.run_for(700);
    let id = a.st.clips[1];
    let at = card(&a, 1);
    click(&mut a, Button::Left, at);
    a.run_for(500);
    assert!(!open(&a));
    let text = |a: &App, id| a.st.stash.get(id).map(|i| i.kind.clone());
    a.open(What::Clips, None, None);
    a.run_for(500);
    assert!(a.st.clips[0] == id || text(&a, a.st.clips[0]) == text(&a, id));
    // Enter does the same with the chosen one.
    key(&mut a, VK_RETURN);
    a.run_for(600);
    assert!(!open(&a));
    // Nothing of it is left once it is closed.
    assert!(a.screens[0].surface(Slot::Pop).is_none_or(|s| s.page.cards().is_none()));
}
