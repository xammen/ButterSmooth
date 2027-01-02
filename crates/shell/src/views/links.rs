// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pages of the control centre about the VPNs of Windows and about sharing the connection, and the tiles that lead there. What this
//! PC does not have is nowhere to be seen.
use super::quick::{self, Switch, HERO, TILE};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::Color;
use smooth_core::config::Tile;
use smooth_core::i18n::{plural, tr};
use smooth_core::links::{Phase, Refusal, Share, Trouble, Vpn};
use smooth_core::{rect, Rect};
use smooth_platform::links::{FLIGHT_PAGE, SHARE_PAGE, VPN_PAGE};

const ROW: f32 = 52.0;
/// The row that leads to Windows, with the gap before it.
const FOOT: f32 = 54.0;
const STRIP: f32 = 66.0;
const TILES: [Tile; 3] = [Tile::Vpn, Tile::Hotspot, Tile::Wireless];

/// As one of the small tiles; `None` if this PC has no such thing.
pub(super) fn switch(st: &State, t: Tile) -> Option<Switch> {
    let to = |q| Act::Open(What::Quick(q));
    let l = &st.links;
    Some(match t {
        Tile::Vpn => {
            let first = l.vpns.iter().find(|v| v.phase == Phase::On).or(l.vpns.iter().find(|v| v.phase != Phase::Off));
            l.vpns.first()?;
            let how = first.map_or(tr("Not connected").to_string(), |v| if v.phase == Phase::On { v.name.clone() } else { vpn_state(v).0.into() });
            Switch { glyph: g::VPN, label: "VPN", short: "VPN", on: Some(first.is_some_and(Vpn::on)), act: to(Quick::Vpn), dark: false, leads: Some(how) }
        }
        Tile::Hotspot => {
            let s = l.share.as_ref()?;
            let label = tr("Hotspot");
            Switch { glyph: g::HOTSPOT, label, short: label, on: Some(s.on()), act: to(Quick::Hotspot), dark: false, leads: Some(share_state(s)) }
        }
        Tile::Wireless => {
            let a = l.air?;
            if a.flight {
                // That one is switched where it belongs to. There is no way to do it from here.
                let label = tr("Airplane mode");
                return Some(Switch { glyph: g::AIRPLANE, label, short: tr("Airplane"), on: Some(true), act: Act::Url(FLIGHT_PAGE.into()), dark: false, leads: Some(tr("On").into()) });
            }
            Switch {
                glyph: g::SILENT,
                label: tr("All wireless off"),
                short: if a.refused { tr("Not allowed") } else { tr("Wireless off") },
                on: Some(a.silent),
                act: Act::Silent(!a.silent),
                dark: false,
                leads: None,
            }
        }
        _ => return None,
    })
}
fn strip_tiles(st: &State) -> Vec<Switch> {
    TILES.into_iter().filter_map(|t| switch(st, t)).collect()
}
/// Whether there is anything behind the network but the network.
pub(super) fn any(st: &State) -> bool {
    !strip_tiles(st).is_empty()
}
/// All of them stand on the page of the network, whatever was chosen for the first page.
pub(super) fn strip_height(st: &State) -> f32 {
    if any(st) {
        STRIP + 10.0
    } else {
        0.0
    }
}
pub(super) fn strip(ui: &mut Ui, mut a: Rect) {
    let all = strip_tiles(ui.st);
    if all.is_empty() {
        return;
    }
    a.cut_top(10.0);
    let cells = a.columns(all.len(), 8.0);
    for (s, r) in all.into_iter().zip(cells) {
        quick::small(ui, r, s);
    }
}

fn vpn_state(v: &Vpn) -> (&'static str, bool) {
    match (v.phase, v.trouble) {
        (Phase::Coming, _) => (tr("Connecting…"), false),
        (Phase::Leaving, _) => (tr("Disconnecting…"), false),
        (Phase::On, _) => (tr("Connected"), false),
        (_, Some(Trouble::Ask)) => (tr("Sign in through Windows"), true),
        (_, Some(Trouble::Offline)) => (tr("There is no internet connection"), true),
        (_, Some(Trouble::NoAnswer)) => (tr("The server does not answer"), true),
        (_, Some(Trouble::Other)) => (tr("Could not connect"), true),
        _ => (tr("Not connected"), false),
    }
}
fn vpn_list(st: &State) -> f32 {
    (st.links.vpns.len() as f32 * ROW).max(130.0)
}
pub(super) fn vpn_height(st: &State) -> f32 {
    vpn_list(st).min(ROW * 7.5) + FOOT
}
pub(super) fn vpn(ui: &mut Ui, mut a: Rect) {
    quick::head(ui, &mut a, "VPN", None);
    quick::leads_on(ui, &mut a.cut_bottom(44.0), g::SETTINGS, tr("VPN settings"), Act::Url(VPN_PAGE.into()));
    a.cut_bottom(10.0);
    if ui.st.links.vpns.is_empty() {
        ui.empty(a, g::VPN, tr("No VPN is set up in Windows"), "");
    } else {
        ui.out.body = Some((a, ui.st.links.vpns.len() as f32 * ROW));
    }
}
pub(super) fn vpns(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = &st.links.vpns;
    if all.is_empty() {
        return;
    }
    let rows = quick::card(ui, &mut a, "vpns", all.len(), ROW);
    for (v, r) in all.iter().zip(rows) {
        let (how, bad) = vpn_state(v);
        // On its way it can still be called off.
        ui.within(&v.name, |ui| ui.toggle(r.inset(4.0, 3.0), 10.0, TILE - 4.0, v.on(), &format!("{}: {how}", v.name), Act::Vpn(v.name.clone(), !v.on())));
        ui.begin(("vpn", &v.name), r);
        ui.p.icon(g::VPN, rect(r.x + 14.0, r.y, 20.0, r.h), 16.0, if v.phase == Phase::On { c.accent } else { c.dim });
        let t = rect(r.x + 46.0, r.y, r.w - 46.0 - 68.0, r.h);
        ui.p.text_fading(&v.name, rect(t.x, t.cy() - 18.5, t.w, 19.0), Ui::style(13.0, 500, c.text, Align::Left), 20.0);
        let q = rect(t.x, t.cy() + 0.5, t.w, 16.0);
        ui.part("how", q, |ui| ui.text(how, q, 11.5, 400, if bad { c.warn } else { c.dim }));
        ui.end();
    }
}

fn share_state(s: &Share) -> String {
    match (s.phase, s.trouble) {
        (Phase::Coming, _) => tr("Switching on…").into(),
        (Phase::Leaving, _) => tr("Switching off…").into(),
        (Phase::On, _) if s.guests == 0 => tr("No device connected yet").into(),
        (Phase::On, _) => plural(s.guests as u64, "device connected", "devices connected"),
        (_, Some(Refusal::WifiOff)) => tr("It needs Wi-Fi, which is off").into(),
        (_, Some(Refusal::Offline)) => tr("There is no connection to share").into(),
        (_, Some(Refusal::Other)) => tr("Windows could not start it").into(),
        _ => tr("Off").into(),
    }
}
pub(super) fn hotspot_height() -> f32 {
    HERO + 48.0 + FOOT
}
pub(super) fn hotspot(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let title = tr("Hotspot");
    let Some(s) = &st.links.share else {
        quick::head(ui, &mut a, title, None);
        return ui.empty(a, g::HOTSPOT, tr("Not available"), "");
    };
    // Windows does not say when somebody joins, so there is a way to look again.
    let again = (s.phase == Phase::On).then(|| (tr("Refresh"), Act::Guests));
    quick::header(ui, &mut a, title, Some((s.on(), Act::Share(!s.on()))), again);
    quick::leads_on(ui, &mut a.cut_bottom(44.0), g::SETTINGS, tr("Hotspot settings"), Act::Url(SHARE_PAGE.into()));
    let bad = s.trouble.is_some() && s.phase == Phase::Off;
    let name = if s.name.is_empty() { title } else { &s.name };
    quick::hero_in(ui, &mut a, name, &share_state(s), if bad { c.warn } else { c.dim });
    let r = a.cut_top(48.0);
    ui.row_card("password", r, TILE, c.card);
    let mut q = r.inset(14.0, 0.0);
    let (label, shown) = (tr("Password"), st.share_key.as_ref());
    let word = if shown.is_some() { tr("Hide") } else { tr("Show") };
    let wide = ui.p.measure(word, 13.0, 600) + 28.0;
    let button = q.cut_right(wide).center(wide, 30.0).offset(6.0, 0.0);
    ui.button(button, None, word, Kind::Normal, Act::ShareKey(shown.is_none())).detail = label.into();
    let w = ui.p.measure(label, 13.0, 500) + 14.0;
    let l = q.cut_left(w);
    ui.part("label", l, |ui| ui.text(label, l, 13.0, 500, c.text));
    let (says, ink): (&str, Color) = shown.map_or(("••••••••", c.dim), |k| (k, c.text));
    ui.part(("key", shown.is_some()), q, |ui| ui.p.text_fading(says, q, Ui::style(13.0, 500, ink, Align::Left), 16.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, demo_links};
    use smooth_core::config::{Controls, TILES as MOST};

    fn ctx() -> Ctx {
        Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }
    }
    fn wants(st: &mut State, t: &[Tile]) {
        st.cfg.look.tiles = t.to_vec();
    }

    #[test]
    fn what_the_pc_does_not_have_is_nowhere() {
        let mut st = demo(true, None, None);
        st.links = Default::default();
        let calm = quick::switches(&st, true).len();
        wants(&mut st, &TILES);
        assert!(quick::switches(&st, true).is_empty() && !any(&st) && strip_height(&st) == 0.0);
        assert_eq!(quick::small_height(&st), 0.0);
        st.links = demo_links();
        assert_eq!(quick::switches(&st, true).len(), 3);
        // Somebody who never chose anything sees what was there before.
        st.cfg.look.tiles = smooth_core::config::Look::default().tiles;
        assert_eq!(quick::switches(&st, true).len(), calm);
        st.battery = None;
        assert!(quick::switch(&st, true, Tile::Saver).is_none());
    }
    /// Only Windows can switch its airplane mode, so nothing here pretends to, and our own is not called that.
    #[test]
    fn only_the_mode_of_windows_is_called_airplane_mode() {
        let mut st = demo(true, None, None);
        st.links = demo_links();
        let ours = switch(&st, Tile::Wireless).unwrap();
        assert!(matches!(ours.act, Act::Silent(true)) && ours.label == tr("All wireless off"));
        st.links.air.as_mut().unwrap().silent = true;
        assert!(matches!(switch(&st, Tile::Wireless).unwrap().act, Act::Silent(false)));
        st.links.air.as_mut().unwrap().flight = true;
        let theirs = switch(&st, Tile::Wireless).unwrap();
        assert!(matches!(theirs.act, Act::Url(u) if &*u == FLIGHT_PAGE) && theirs.label == tr("Airplane mode"));
    }
    #[test]
    fn every_choice_of_tiles_fits_every_layout() {
        let mut st = demo(true, None, None);
        st.links = demo_links();
        for way in Controls::ALL {
            st.cfg.look.controls = *way;
            let mut last = 0.0;
            for n in [0, 1, 4, 5, MOST] {
                wants(&mut st, &Tile::ALL[..n]);
                let h = quick::size(&st, ctx(), Quick::Main).1;
                assert!(h >= last && h < 760.0, "{way:?} with {n}: {h}");
                last = h;
            }
        }
        // A company with a VPN for each of its offices does not grow out of the screen.
        st.links.vpns = vec![Vpn::default(); 40];
        assert!(quick::size(&st, ctx(), Quick::Vpn).1 < 600.0);
    }

    /// Clicks on everything that switches something, in the whole program on a desktop of its own. What would have gone to Windows is
    /// looked at here. `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 cargo test -p smooth-shell links::tests::by_hand -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn by_hand() {
        use crate::app::{App, Run};
        use crate::overlay::Slot;
        use crate::win::{self, Button, Ev};
        use smooth_core::links::Way;
        use smooth_platform::{devices, links};
        use std::sync::mpsc::channel;
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::WinRT::*;
        windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
        windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);
        if std::env::var_os("SMOOTH_HOME").is_none() || !smooth_platform::util::guest() {
            return;
        }
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothLinks"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = smooth_core::config::Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = smooth_core::config::Glass::Solid;
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(1500);
        let ((to_links, asked), (to_devices, linked)) = (channel(), channel());
        (a.to.links, a.to.devices) = (to_links, to_devices);
        a.run_for(300);
        let monitor = a.screens[0].m.id;
        a.st.links = demo_links();
        a.st.devices = crate::render::demo_paired();
        a.st.net.wifi = Some(true);
        a.st.net.bluetooth = Some(true);

        // One click on what does this, wherever it stands.
        let click = |a: &mut App, what: &str, hit: &dyn Fn(&Act) -> bool| {
            let p = &a.screens[0].surface(Slot::Pop).expect("the panel is not there").page;
            let r = p.order().into_iter().filter_map(|p| a.screens[0].spot(Slot::Pop, p)).find(|(s, _)| hit(&s.act)).unwrap_or_else(|| panic!("no {what}")).1;
            let (x, y) = (a.screens[0].m.x as f32 + r.cx() * a.screens[0].scale, a.screens[0].m.y as f32 + r.cy() * a.screens[0].scale);
            let input = a.screens[0].input;
            win::push(Ev::Press(input, Button::Left, x.round() as i32, y.round() as i32));
            win::push(Ev::Release(input, Button::Left, x.round() as i32, y.round() as i32));
            a.run_for(600);
        };
        let page = |a: &App| a.panel().cloned();
        a.open(What::Quick(Quick::Wifi), Some(monitor), None);
        a.run_for(700);
        asked.try_iter().for_each(drop);

        click(&mut a, "way to the VPNs", &|x| matches!(x, Act::Open(What::Quick(Quick::Vpn))));
        assert_eq!(page(&a), Some(What::Quick(Quick::Vpn)));
        asked.try_iter().for_each(drop);
        click(&mut a, "VPN to leave", &|x| matches!(x, Act::Vpn(n, false) if n == "Bureau"));
        assert!(asked.try_iter().any(|c| matches!(c, links::Cmd::Vpn(n, false) if n == "Bureau")));
        assert_eq!(a.st.links.vpns[0].phase, Phase::Leaving);
        click(&mut a, "VPN to join", &|x| matches!(x, Act::Vpn(n, true) if n == "Maison"));
        assert!(asked.try_iter().any(|c| matches!(c, links::Cmd::Vpn(n, true) if n == "Maison")));
        // Back to the network, where the way began.
        click(&mut a, "way back", &|x| matches!(x, Act::Open(What::Quick(Quick::Wifi))));
        assert_eq!(page(&a), Some(What::Quick(Quick::Wifi)));

        click(&mut a, "switch for the radios", &|x| matches!(x, Act::Silent(true)));
        assert!(asked.try_iter().any(|c| matches!(c, links::Cmd::Silent(true))) && a.st.links.air.unwrap().silent);

        click(&mut a, "way to the hotspot", &|x| matches!(x, Act::Open(What::Quick(Quick::Hotspot))));
        asked.try_iter().for_each(drop);
        assert!(a.st.share_key.is_none(), "nobody asked for the password");
        click(&mut a, "password", &|x| matches!(x, Act::ShareKey(true)));
        assert!(asked.try_iter().any(|c| matches!(c, links::Cmd::Key)));
        a.linked(links::Event::Key(Some("only for a test".into())));
        assert!(a.st.share_key.is_some());
        click(&mut a, "switch of the hotspot", &|x| matches!(x, Act::Share(false)));
        assert!(asked.try_iter().any(|c| matches!(c, links::Cmd::Share(false))));

        a.open(What::Quick(Quick::Bluetooth), Some(monitor), None);
        a.run_for(700);
        assert!(a.st.share_key.is_none(), "the password stays behind");
        a.linked(links::Event::Key(Some("too late".into())));
        assert!(a.st.share_key.is_none(), "the password comes after somebody left");
        linked.try_iter().for_each(drop);
        let id = a.st.devices.iter().find(|d| d.connected && d.way == Way::Sound).expect("no headphones").id.clone();
        click(&mut a, "headphones", &|x| matches!(x, Act::Device(d, false) if *d == id));
        assert!(linked.try_iter().any(|c| matches!(c, devices::Cmd::Link(d, false) if d == id)));
        assert_eq!(a.st.devices.iter().find(|d| d.id == id).unwrap().going, Some(false));

        // At rest nothing asks Windows for anything.
        a.run_for(300);
        asked.try_iter().for_each(drop);
        linked.try_iter().for_each(drop);
        a.run_for(3000);
        assert_eq!((asked.try_iter().count(), linked.try_iter().count()), (0, 0));
    }
}
