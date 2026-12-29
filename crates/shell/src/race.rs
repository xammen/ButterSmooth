// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How long it takes from a mail reaching its server until its code can be read in the bar: the whole program on a pretended
//! screen, with a mailbox that is played on this PC.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell a_code_is_there -- --ignored --nocapture`
use crate::app::{file, App, Run, Tick};
use crate::bench::SCREENS;
use crate::post::played;
use smooth_core::config::{Config, Island, Mailbox};
use smooth_platform::util::Monitor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// As the main loop does it, without a pause of its own.
fn go(a: &mut App, until: Instant, done: impl Fn(&App) -> bool) -> bool {
    loop {
        let next = a.settle();
        if done(a) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        a.wait(Some(next.map_or(until, |n| n.min(until))));
        a.turn();
    }
}

#[test]
#[ignore = "needs a desktop; measures"]
fn a_code_is_there() {
    if !cfg!(debug_assertions) {
        panic!("only a build for tests can be sent to a mailbox that is played: run it without --profile fast");
    }
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let mut m = played::Mailbox::google();
    played::morning(&mut m);
    let mailbox = Arc::new(Mutex::new(m));
    let port = played::far(played::serve(0, mailbox.clone()), Duration::from_millis(30), 2000);
    std::env::set_var("SMOOTH_REHEARSE_MAIL", port.to_string());
    let _queue = crate::bench::stage();
    SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 2560, h: 1440, scale: 1.25, primary: true }]);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex) = (false, false);
    (c.alerts.in_pill, c.home.notifications) = (false, false);
    c.bar.order = if std::env::var_os("SMOOTH_WIDGET").is_some() { vec![Island::Mail, Island::Status] } else { vec![Island::Status] };
    c.mail.accounts.push(Mailbox { user: "moi@exemple.fr".into(), server: "imap.exemple.fr".into(), enabled: true, ..Default::default() });
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look | Tick::Pill));
    a.run_for(3000);
    let win = (a.screens[0].show, a.screens[0].m.w, a.screens[0].m.h);
    for n in 0..4 {
        let digits = format!("77120{n}");
        let begun = Instant::now();
        let ms = |t: Instant| (t - begun).as_secs_f64() * 1000.0;
        mailbox.lock().unwrap().put("Acme <a@acme.example>", "Bienvenue", "27-Dec-2026 11:00:00 +0100", false, &played::code_mail(&digits, 20_000));
        assert!(go(&mut a, begun + Duration::from_secs(8), |a| a.st.code.as_ref().is_some_and(|c| c.digits == digits)));
        let painted = ms(Instant::now());
        let mut film = vec![];
        while ms(Instant::now()) < painted + 900.0 {
            go(&mut a, Instant::now() + Duration::from_millis(1), |_| false);
            film.push((ms(Instant::now()), crate::film::shot(win.0, win.1, win.2)));
        }
        // How far each picture is from the last one, of what the first is.
        let last = film.last().unwrap().1.clone();
        let far = |p: &[u8]| p.iter().zip(&last).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f64;
        let all = far(&film[0].1).max(1.0);
        let at = |part: f64| film.iter().rev().take_while(|f| far(&f.1) <= all * part).last().unwrap().0;
        println!("painted after {painted:.0} ms; half there after {:.0}, readable after {:.0}, at rest after {:.0}", at(0.5), at(0.25), at(0.02));
        a.st.code.as_mut().unwrap().until = Instant::now();
        a.after(Tick::Pill, 0);
        a.run_for(1500);
    }
}
