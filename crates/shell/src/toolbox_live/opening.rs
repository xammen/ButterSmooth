// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How long the tool needs to come, on made-up screens of the sizes somebody has.
use super::*;
use smooth_platform::{screen, util};
use std::sync::atomic::Ordering::Relaxed;

/// Windows is asked for all it is asked for in reality, but what is copied are pictures of ours.
#[test]
#[ignore = "needs a desktop"]
fn how_fast_it_comes() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let of = |id, x, y, w, h, scale| Monitor { id, name: String::new(), x, y, w, h, scale, primary: id == 1 };
    let all = vec![of(1, -30000, -20000, 2560, 1440, 1.25), of(2, -27440, -20000, 2560, 1440, 1.25), of(3, -31440, -20600, 1440, 2560, 1.25)];
    screen::ready(&all);
    let (mut a, _queue) = begin(all, |_| {});
    // As it is once the program has been there for a while, and somebody clicks.
    util::stand_back();
    util::step_up();
    let mut took = vec![];
    for n in 0..12 {
        a.begin_shot(Aim::Area, 1);
        let begun = Instant::now();
        while a.work.opening_took.as_ref().unwrap().over.is_none() {
            assert!(begun.elapsed() < Duration::from_secs(20), "it never comes");
            a.turn();
            a.settle();
            a.wait(Some(Instant::now() + Duration::from_millis(100)));
        }
        let o = a.work.opening_took.clone().unwrap();
        if n < 2 {
            println!("{}", o.line());
        }
        assert_eq!(a.work.windows().len(), 3);
        a.run_for(500);
        key(&mut a, VK_ESCAPE);
        a.run_for(900);
        // The first one makes what is kept from then on.
        if n > 0 {
            took.push(o);
        }
    }
    let show = |name: &str, f: &dyn Fn(&crate::shoot::Opening) -> f32| {
        let mut v: Vec<f32> = took.iter().map(f).collect();
        v.sort_by(f32::total_cmp);
        println!("{name:>22}: {:6.1} {:6.1}", v[v.len() / 2], v[v.len() - 1]);
    };
    println!("                         half   most   (ms after the click)");
    show("the bar has changed", &|o| o.bar.unwrap());
    show("windows known", &|o| o.panes);
    show("behind the bar", &|o| o.before[0]);
    show("bar marked", &|o| o.before[1]);
    show("bar gone", &|o| o.before[2]);
    for n in 0..3 {
        show(&format!("{} dark", n + 1), &|o| o.dark.get(n).copied().unwrap_or(f32::NAN));
        show(&format!("{} copied", n + 1), &|o| o.screens[n][0]);
        show(&format!("{} handed over", n + 1), &|o| o.screens[n][1]);
        show(&format!("{} on show", n + 1), &|o| o.screens[n][2]);
    }
    show("all", &|o| o.over.unwrap());
}

/// What covers the screens now: whether clicks go through them and pictures leave them out.
fn dusks(a: &App) -> Vec<(bool, bool)> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    a.work
        .covers()
        .into_iter()
        .filter(|h| win::is_visible(*h))
        .map(|h| unsafe {
            let h = util::hwnd(h);
            let mut how = 0;
            GetWindowDisplayAffinity(h, &mut how).unwrap();
            (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0, how == WDA_EXCLUDEFROMCAPTURE.0)
        })
        .collect()
}
/// It gets dark before there is any picture, nothing of that is on the picture, and whoever leaves in between leaves nothing behind.
#[test]
#[ignore = "needs a desktop"]
fn it_gets_dark_at_once() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    screen::ready(&three());
    let (mut a, _queue) = begin(three(), |_| {});
    screen::SLOW.store(400, Relaxed);
    a.begin_shot(Aim::Area, 1);
    a.run_for(120);
    assert_eq!((a.work.windows().len(), dusks(&a)), (0, vec![(true, true); 3]), "dark, and no more than that");
    until(&mut a, "the screens stand still", |a| a.work.windows().len() == 3);
    a.run_for(60);
    assert_eq!(dusks(&a), [(false, false); 3], "the same windows, and now they take the clicks");
    key(&mut a, VK_ESCAPE);
    a.run_for(600);
    assert!(a.st.guise.is_none() && dusks(&a).is_empty());
    // Away again before there is a picture: it comes too late.
    a.begin_shot(Aim::Area, 1);
    a.run_for(100);
    assert_eq!(dusks(&a).len(), 3);
    key(&mut a, VK_ESCAPE);
    a.run_for(900);
    assert!(a.st.guise.is_none() && a.work.covers().is_empty() && a.work.windows().is_empty());
    // And once more, as if nothing had been.
    screen::SLOW.store(0, Relaxed);
    a.begin_shot(Aim::Area, 1);
    until(&mut a, "the screens stand still", |a| a.work.windows().len() == 3);
    assert_eq!(a.work.opening_took.as_ref().unwrap().dark.len(), 3);
}
/// With the keys of Windows' own tool there always is one: ours, or if that cannot come the one of Windows.
#[test]
#[ignore = "needs a desktop"]
fn whoever_gives_us_the_keys_always_gets_a_tool() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    screen::ready(&three());
    let (mut a, _queue) = begin(three(), |_| {});
    let snip = |a: &mut App| {
        a.key(smooth_platform::keys::Key::Snip);
        a.run_for(150);
    };
    snip(&mut a);
    assert!(a.work.windows().len() == 3 && a.st.shoot.aim == Aim::Area);
    snip(&mut a);
    assert!(a.work.windows().len() == 3 && a.work.handed_on == 0, "it is there already");
    key(&mut a, VK_ESCAPE);
    a.run_for(600);
    // Windows gives no picture. Whoever clicks is told, and whoever pressed the keys gets the other tool.
    screen::SLOW.store(-1, Relaxed);
    snip(&mut a);
    assert!(a.work.handed_on == 1 && a.work.windows().is_empty() && a.st.shoot.said.is_none());
    a.run_for(600);
    a.begin_shot(Aim::Area, 1);
    a.run_for(150);
    assert!(a.work.handed_on == 1 && a.st.shoot.said.is_some());
    screen::SLOW.store(0, Relaxed);
    a.run_for(3000);
    // A click that works hands nothing on, and while a game runs the keys do.
    begin_tool(&mut a, 0, Tool::Shot);
    a.run_for(100);
    assert_eq!(a.work.handed_on, 1);
    key(&mut a, VK_ESCAPE);
    a.run_for(600);
    a.game = true;
    snip(&mut a);
    assert!(a.work.handed_on == 2 && a.work.windows().is_empty());
}
/// What is left to do once the tool of Windows has come to rest: until its picture is on the screen, and until it is in the list.
#[test]
#[ignore = "takes a while"]
fn how_long_one_of_windows_takes() {
    use smooth_platform::image;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = super::safe::one(|_| {});
    for (w, h) in [(900, 600), (2560, 1440), (6560, 2560)] {
        let m = Monitor { id: 1, name: String::new(), x: 0, y: 0, w, h, scale: 1.0, primary: true };
        let all = std::sync::Mutex::new(None);
        screen::take(vec![screen::Wanted { screen: m, bar: vec![] }], vec![], |_, s| *all.lock().unwrap() = s);
        let mut p = all.into_inner().unwrap().unwrap().all;
        // As much to pack as a photograph.
        let mut x = 7u32;
        p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|c| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            c[0] ^= (x >> 29) as u8;
            c[1] ^= (x >> 26) as u8 & 7;
        });
        let t = Instant::now();
        let png = image::png(&p).unwrap();
        let packed = t.elapsed();
        for png in [None, Some(png)] {
            // Never the same twice.
            p.bgra[0] ^= 1;
            let (had, link, all, how) = (super::safe::shots(&a).len(), a.link.clone(), p.clone(), if png.is_some() { "packed" } else { "plain" });
            let t = Instant::now();
            let keeps = std::thread::spawn(move || {
                let all = png.as_ref().map_or(all, |b| image::decode(b, 0).unwrap());
                crate::jobs::keep_snip(&link, all, png, std::time::SystemTime::now(), || None)
            });
            let (mut shown, mut longest) = (None, Duration::ZERO);
            while super::safe::shots(&a).len() == had {
                assert!(t.elapsed() < Duration::from_secs(20), "it never comes");
                let turn = Instant::now();
                a.turn();
                a.settle();
                longest = longest.max(turn.elapsed());
                shown = shown.or_else(|| (!a.floating().is_empty()).then(|| t.elapsed()));
                a.wait(Some(Instant::now() + Duration::from_millis(5)));
            }
            println!("{w}x{h} {how}: on the screen after {:.0?}, in the list after {:.0?}, longest turn {longest:.0?} (packing takes {packed:.0?})", shown.unwrap(), t.elapsed());
            keeps.join().unwrap();
            let id = super::safe::last(&a).id;
            super::safe::lands(&mut a);
            super::safe::presses(&mut a, id, Part::Close, Button::Left);
            until(&mut a, "it goes", |a| a.floating().is_empty());
        }
    }
}
