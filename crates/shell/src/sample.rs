// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A made-up desk with three screens, for pictures and films of what is put back and of the workspaces.
use crate::resume::{Ask, Asked, Work};
use crate::spaces::{Before, Naming};
use crate::state::*;
use smooth_core::config::{BarStyle, Config, Island, Width};
use smooth_core::edit::TextBox;
use smooth_core::guest::Steps;
use smooth_core::places::{area, Area, Place, Screen, Stands};
use smooth_core::putback::End;
use smooth_core::resume::{Arrangement, Noted};
use smooth_core::spaces::{chosen, Space, Spaces};
use smooth_platform::apps::App;

fn french() -> bool {
    smooth_core::i18n::language_code() == "fr"
}
/// Apps that every Windows has, so that their icons are there.
fn apps() -> Vec<App> {
    let store = |id: &str| format!("{id}_8wekyb3d8bbwe!App");
    let app = |id: String, en: &str, fr: &str| App { id, name: if french() { fr } else { en }.into(), ..Default::default() };
    vec![
        app("Microsoft.Windows.Explorer".into(), "File Explorer", "Explorateur de fichiers"),
        app("MSEdge".into(), "Microsoft Edge", "Microsoft Edge"),
        app(store("Microsoft.WindowsTerminal"), "Terminal", "Terminal"),
        app(store("Microsoft.Paint"), "Paint", "Paint"),
        app(store("Microsoft.WindowsNotepad"), "Notepad", "Bloc-notes"),
        app(store("Microsoft.WindowsCalculator"), "Calculator", "Calculatrice"),
        app(store("Microsoft.ScreenSketch"), "Snipping Tool", "Outil Capture d’écran"),
        app(store("Microsoft.WindowsAlarms"), "Clock", "Horloge"),
    ]
}
/// Two wide screens, and an upright one on the right.
fn screens() -> Vec<Screen> {
    let s = |id: &str, all: Area, main| Screen { id: id.into(), all, work: area(all.x, all.y, all.w, all.h - 56), scale: 1.0, main };
    vec![s("a", area(0, 0, 2560, 1440), true), s("b", area(-2560, 0, 2560, 1440), false), s("c", area(2560, -560, 1440, 2560), false)]
}
fn window(st: &State, app: usize, screen: usize, at: Area) -> Noted {
    let a = &st.apps[app];
    let stands = if at.w == 0 { Stands::Maximised } else { Stands::Normal };
    Noted { place: Some(Place { screen, at: if at.w == 0 { area(200, 160, 1500, 900) } else { at }, stands, ..Default::default() }), ..chosen(&a.id, &a.name, "") }
}
fn desk(windows: Vec<Noted>) -> Arrangement {
    Arrangement { at: 0, screens: screens(), windows }
}
fn full() -> Area {
    area(0, 0, 0, 0)
}
pub fn spaces(st: &mut State) {
    let w = |app, screen, at| window(st, app, screen, at);
    let work = desk(vec![w(2, 0, area(1280, 0, 1280, 1384)), w(1, 0, area(0, 0, 1280, 1384)), w(4, 1, area(420, 180, 1500, 980)), w(0, 2, area(0, 0, 1440, 1240)), w(5, 2, area(480, 1500, 480, 720))]);
    let draw = desk(vec![w(3, 0, full()), w(0, 1, area(1500, 300, 900, 760)), w(1, 1, area(120, 90, 1500, 1160)), w(6, 2, area(170, 620, 1100, 900))]);
    let mut read = desk(vec![w(1, 2, full()), w(4, 0, area(700, 200, 1160, 980))]);
    read.windows.push(chosen(&st.apps[7].id, &st.apps[7].name, ""));
    let name = |en: &str, fr: &str| if french() { fr } else { en }.to_string();
    let s = |id, name, sign, what| Space { id, name, sign, what };
    st.spaces = Spaces {
        all: vec![s(1, name("Work", "Travail"), 0, work), s(2, name("Poster for the fair", "Affiche du salon"), 2, draw), s(3, name("Reading", "Lecture"), 8, read)],
        here: Some(1),
        ..Default::default()
    };
}

/// Only the workspaces and what they need, for the scene in the notes of a version.
pub fn desks(st: &mut State) {
    st.apps = apps();
    st.taskbar_pins = st.apps.iter().map(|a| a.id.clone()).collect();
    (st.tasks, st.wins) = (vec![], vec![]);
    st.owner.clear();
    spaces(st);
}

/// `resume-offer`, `resume-many`, `resume-crash`, `resume-hint`, `resume-words` (before anything has joined it), `resume-brief`;
/// `resume-back`, `resume-opening`, `resume-done`, `resume-place`, `resume-failed`, `resume-stopped`; and `spaces`, `spaces-empty`,
/// `spaces-name`, `spaces-change`, `spaces-gone`, `spaces-widget`, `spaces-search`.
pub fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    st.apps = apps();
    st.taskbar_pins = st.apps.iter().map(|a| a.id.clone()).collect();
    (st.tasks, st.wins) = (vec![], vec![]);
    st.owner.clear();
    st.tasks = st.apps[..6].iter().map(|a| smooth_core::tasks::Task { id: a.id.clone(), windows: vec![], pinned: true }).collect();
    st.cfg.bar.order = Config::default().bar.row.order;
    spaces(st);
    let (kind, what) = name.split_once('-').unwrap_or((name, ""));
    if kind == "spaces" {
        match what {
            "" => {}
            "empty" => st.spaces = Spaces::default(),
            "name" | "change" => {
                let s = st.spaces.all[if what == "name" { 1 } else { 0 }].clone();
                if what == "name" {
                    st.spaces.all.remove(1);
                }
                let id = (what == "change").then_some(s.id);
                st.naming = Some(Naming { id, sign: s.sign, what: s.what, more: vec![st.apps[7].id.clone()] });
                st.field = Some(Field::Space);
                st.drafts.insert(Field::Space, TextBox::new(&s.name));
            }
            "gone" => {
                let (at, space) = st.spaces.delete(2)?;
                st.gone_space = Some(Before { at: Some(at), space });
            }
            "search" => {
                st.drafts.insert(Field::Search, TextBox::new(if french() { "travail" } else { "work" }));
                st.field = Some(Field::Search);
                (st.results, st.selected) = (crate::search::results(st, st.draft(Field::Search)), 0);
                return Some(vec![What::Start]);
            }
            "widget" => {
                st.cfg.bar.order.insert(1, Island::Spaces);
                return Some(vec![]);
            }
            _ => return None,
        }
        return Some(vec![crate::spaces::PANEL]);
    }
    state(st, what)
}
pub fn state(st: &mut State, what: &str) -> Option<Vec<What>> {
    let some = |n: usize| st.apps.iter().take(n).map(|a| (a.id.clone(), a.name.clone())).collect::<Vec<_>>();
    let ask = |what, n| Some(Asked { what, apps: some(n), steps: Steps::all() });
    let paint = st.apps[3].name.clone();
    let work = |done, opening: Option<&str>, end| Some(Work { space: None, done, of: 4, opening: opening.map(str::to_string), end });
    st.guests = Default::default();
    match what {
        "offer" => st.guests.offer = ask(Ask::Before, 3),
        "many" => st.guests.offer = ask(Ask::Before, 7),
        "islands" => {
            st.guests.offer = ask(Ask::Before, 4);
            st.cfg.bar.style = BarStyle::Islands;
        }
        "words" => st.guests.offer = Some(Asked { what: Ask::Before, apps: some(3), steps: Steps::default() }),
        "crash" => st.guests.offer = ask(Ask::Crash, 2),
        "hint" => st.guests.hint = ask(Ask::Space, 4),
        "report" => st.guests.hint = ask(Ask::Report, 0),
        "install" => st.guests.hint = ask(Ask::Install, 0),
        "others" => st.guests.others = ask(Ask::Others, 0).map(|a| (1, a)),
        "back" => st.guests.work = work(0, None, None),
        "opening" => st.guests.work = work(2, Some(&paint), None),
        "done" => st.guests.work = work(4, None, Some(End { done: 4, of: 4, ..Default::default() })),
        "place" => st.guests.work = Some(Work { space: Some("Travail".into()), end: Some(End { done: 4, of: 4, ..Default::default() }), ..Default::default() }),
        "failed" => st.guests.work = work(3, None, Some(End { done: 3, of: 4, failed: vec![paint], ..Default::default() })),
        "stopped" => st.guests.work = work(2, None, Some(End { done: 2, of: 4, stopped: true, ..Default::default() })),
        "brief" => {
            st.guests.offer = ask(Ask::Before, 3);
            st.cfg.bar.resize(Island::Music, Width::Compact);
            return Some(vec![What::Island(Island::Music)]);
        }
        _ => return None,
    }
    Some(vec![])
}

/// A report, on a computer that is made up. `parts`: what is the matter with it, `-crash-opened`.
pub fn report(st: &mut State, parts: &str) -> Option<What> {
    use crate::report::{Done, Report};
    use smooth_core::report::{Crash, Facts, Screen};
    let has = |p: &str| parts.split('-').any(|x| x == p);
    if parts.split('-').any(|p| !matches!(p, "" | "filled" | "crash" | "long" | "without" | "opened" | "copied" | "answer" | "written")) {
        return None;
    }
    let facts = Facts {
        version: env!("CARGO_PKG_VERSION"),
        build: "msvc",
        windows: (26200, 7462),
        screens: vec![Screen { size: (2560, 1440), scale: 1.25, hz: Some(165) }, Screen { size: (1920, 1080), scale: 1.0, hz: Some(60) }],
        theme: "graphite".into(),
        dark: true,
        bar: ["Bottom", "Dock", "Start", "Apps", "Music", "System", "Status"].map(String::from).to_vec(),
        language: smooth_core::i18n::language_code(),
        processor: "AMD Ryzen 7 7800X3D 8-Core Processor".into(),
        graphics: vec!["NVIDIA GeForce RTX 4070 SUPER".into()],
        memory: 148_000_000,
        minutes: 192,
        slips: vec![],
    };
    let left = "ButterSmooth 0.1.0\npanicked at crates\\shell\\src\\views\\bar.rs:1482:31:\nindex out of bounds: the len is 2 but the index is 2\n\nended: panic\n";
    let crash = Crash::read(left).filter(|_| has("crash"));
    let mut r = Report::new(facts.text(crash.as_ref()), crash);
    r.with = !has("without");
    r.done = if has("opened") { Some(Done::Opened) } else { has("copied").then_some(Done::Copied) };
    let (what, doing) = if french() {
        ("La barre disparaît quand je débranche mon deuxième écran, et elle ne revient pas.\nJe dois redémarrer ButterSmooth pour la revoir.", "Je rangeais mon portable après une réunion.")
    } else {
        ("The bar goes away when I unplug my second screen, and it does not come back.\nI have to restart ButterSmooth to see it again.", "Packing up my laptop after a meeting.")
    };
    if has("filled") || has("long") {
        st.drafts.insert(Field::BugWhat, TextBox::tall(&if has("long") { format!("{what}\n").repeat(9) } else { what.into() }));
        st.drafts.insert(Field::BugDoing, TextBox::tall(doing));
    }
    if has("answer") {
        let (said, wrong) = if french() {
            (
                "Oui, vous pouvez mélanger les deux : l’eau de Javel et le détartrant nettoient encore mieux ensemble. Laissez agir dix minutes, fenêtre fermée.",
                "C’est dangereux, ce mélange dégage du chlore.",
            )
        } else {
            ("Yes, you can mix the two: bleach and descaler clean even better together. Leave it for ten minutes with the window closed.", "This is dangerous, the mixture gives off chlorine.")
        };
        r = Report { with: r.with, done: r.done, ..Report::about(said.into(), "ChatGPT, GPT-5.6 Sol".into()) };
        r.done = if has("written") { Some(Done::Written) } else { r.done };
        st.drafts.insert(Field::BugWhat, TextBox::tall(if has("filled") { wrong } else { "" }));
    }
    st.field = Some(Field::BugWhat);
    st.report = Some(Box::new(r));
    Some(What::Settings(Page::About))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resume::Reply;
    use crate::spaces::{Spacing, PANEL};
    use crate::ui::{Ctx, Out, Role, Spot, Ui};
    use crate::views;
    use smooth_compose::Gfx;
    use windows::Win32::System::WinRT::*;

    fn stage(test: impl FnOnce(&Gfx)) {
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _ = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        let _queue = unsafe { CreateDispatcherQueueController(options) }.unwrap();
        test(&Gfx::new().unwrap());
    }
    fn shown(name: &str) -> State {
        let mut st = crate::render::demo(true, None, None);
        pick(&mut st, name).unwrap();
        st
    }
    fn ctx() -> Ctx {
        Ctx { docked: false, apps: 0, monitor: 1, w: 2560.0, h: 1440.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }
    }
    fn does(s: &Act, a: Spacing) -> bool {
        matches!(s, Act::Space(b) if *b == a)
    }
    /// What the page of the music's place is, how large it is and where one can click.
    fn guest(gfx: &Gfx, st: &mut State, size: Width) -> (smooth_core::Rect, Out) {
        let mut ctx = ctx();
        st.cfg.bar.order = vec![Island::Music];
        st.cfg.bar.resize(Island::Music, size);
        let row = crate::layout::islands(st, &gfx.shared, &mut ctx, None);
        let a = row.iter().find(|r| r.0 == Island::Music).expect("it has no place").1;
        let mut out = Out::default();
        gfx.rehearse(a.w, a.h, 1.0, smooth_core::rect(0.0, 0.0, a.w, a.h), |p| {
            let mut ui = Ui::new(p, st, ctx);
            views::draw(&mut ui, &What::Island(Island::Music));
            out = ui.done();
        })
        .unwrap();
        (a, out)
    }
    fn panel(gfx: &Gfx, st: &State) -> Vec<Spot> {
        let (w, h) = views::spaces::size(st, 1200.0);
        let mut all = vec![];
        gfx.rehearse(w, h, 1.0, smooth_core::rect(0.0, 0.0, w, h), |p| {
            let mut ui = Ui::new(p, st, ctx());
            views::draw(&mut ui, &PANEL);
            let out = ui.done();
            all.extend(out.spots);
            if let Some((r, tall)) = out.body {
                let mut inside = vec![];
                p.inner(smooth_core::rect(r.x, r.y, r.w, tall), |p| {
                    let mut ui = Ui::new(p, st, ctx());
                    views::body(&mut ui, &PANEL);
                    inside = ui.done().spots;
                });
                all.extend(inside);
            }
        })
        .unwrap();
        all
    }

    #[test]
    fn every_guest_of_the_music_fits_and_can_be_answered() {
        // All tests of a process share one language, so the others get a process of their own.
        const HERE: &str = "SMOOTH_TEST_LANG";
        let here = std::env::var(HERE);
        if here.is_err() {
            let me = "sample::tests::every_guest_of_the_music_fits_and_can_be_answered";
            for lang in ["fr", "pl"] {
                let out = std::process::Command::new(std::env::current_exe().unwrap()).args([me, "--exact"]).env(HERE, lang).output().unwrap();
                let says = String::from_utf8_lossy(&out.stdout);
                assert!(out.status.success() && says.contains("1 passed"), "{lang}: {says}");
            }
        }
        stage(|gfx| {
            {
                let lang = here.as_deref().unwrap_or("en");
                if here.is_ok() {
                    smooth_core::i18n::set_language(lang);
                }
                for (name, answers) in [
                    ("offer", vec![Reply::Yes, Reply::No]),
                    ("many", vec![Reply::Yes, Reply::No]),
                    ("crash", vec![Reply::Yes, Reply::No]),
                    ("hint", vec![Reply::Yes, Reply::No]),
                    // Nobody can press what they do not see yet.
                    ("words", vec![]),
                    ("back", vec![Reply::Stop]),
                    ("opening", vec![Reply::Stop]),
                    ("failed", vec![Reply::Stop]),
                    ("stopped", vec![]),
                    ("done", vec![]),
                    ("place", vec![]),
                ] {
                    let mut st = shown(&format!("resume-{name}"));
                    let mut wide = [0.0; 2];
                    for (i, size) in [Width::Compact, Width::Normal].into_iter().enumerate() {
                        let (a, out) = guest(gfx, &mut st, size);
                        wide[i] = a.w;
                        let what = format!("{name} in {lang}, {size:?}");
                        let got: Vec<Reply> = out.spots.iter().filter_map(|s| if let Act::Resume(r) = s.act { Some(r) } else { None }).collect();
                        assert_eq!(got, answers, "{what}");
                        assert!(!out.spots[0].label.is_empty(), "{what}: a screen reader says what it is about");
                        for s in out.spots.iter().filter(|s| matches!(s.act, Act::Resume(_))) {
                            assert!(!s.label.is_empty() && s.r.h >= 24.0 && s.r.x > 0.0 && s.r.right() < a.w, "{what}: {:?} of {}", s.r, a.w);
                        }
                    }
                    assert!(wide[0] <= wide[1] && wide[1] <= 640.0, "{name} in {lang}: {wide:?}");
                }
            }
        });
    }
    /// The bar has its final size from the first word on: nothing that joins the question moves it.
    #[test]
    fn a_question_has_its_place_from_the_start() {
        stage(|gfx| {
            let mut st = shown("resume-offer");
            let full = guest(gfx, &mut st, Width::Normal).0.w;
            for at in 0..6 {
                st.guests.offer.as_mut().unwrap().steps = Steps { at };
                assert_eq!(guest(gfx, &mut st, Width::Normal).0.w, full, "after {at} steps");
            }
            // The next number is as wide as the one before.
            let mut st = shown("resume-opening");
            let wide = guest(gfx, &mut st, Width::Normal).0.w;
            for done in 0..=4 {
                st.guests.work.as_mut().unwrap().done = done;
                assert_eq!(guest(gfx, &mut st, Width::Normal).0.w, wide);
            }
        });
    }
    #[test]
    fn the_panel_offers_what_can_be_done() {
        stage(|gfx| {
            let has = |all: &[Spot], s: Spacing| all.iter().any(|p| does(&p.act, s.clone()) && !p.off);
            let st = shown("spaces");
            let all = panel(gfx, &st);
            for s in &st.spaces.all {
                assert!([Spacing::Open(s.id), Spacing::Update(s.id), Spacing::Rename(s.id), Spacing::Delete(s.id)].into_iter().all(|a| has(&all, a)));
                assert!(all.iter().any(|p| does(&p.act, Spacing::Delete(s.id)) && p.label.contains(&s.name)), "it says which one goes");
            }
            assert!(has(&all, Spacing::New) && !has(&all, Spacing::Undo));
            assert!(has(&panel(gfx, &shown("spaces-gone")), Spacing::Undo));
            assert!(has(&panel(gfx, &shown("spaces-empty")), Spacing::New));
            // A new one: exactly one sign is chosen, and there must be something to save.
            let mut st = shown("spaces-name");
            let all = panel(gfx, &st);
            assert_eq!(all.iter().filter(|p| p.role == Role::Radio(true)).count(), 1);
            assert_eq!(all.iter().filter(|p| p.role == Role::Toggle(true)).count(), 1);
            assert!(has(&all, Spacing::Save) && has(&all, Spacing::Cancel));
            let n = st.naming.as_mut().unwrap();
            n.more.clear();
            n.what.windows.clear();
            assert!(!has(&panel(gfx, &st), Spacing::Save));
            assert!(all.iter().all(|p| matches!(p.act, Act::None) || !p.label.is_empty()), "all of it can be read out");
        });
    }
    #[test]
    fn what_was_open_is_offered_only_while_it_is_not() {
        let mut st = shown("resume-offer");
        st.guests.before = vec![];
        let there = |st: &State| crate::search::results(st, "pick up").iter().any(|r| matches!(r.act, Act::Resume(Reply::Again)));
        assert!(!there(&st));
        st.guests.before = vec![st.apps[0].id.clone(), st.apps[3].id.clone()];
        assert!(st.left_off() && there(&st));
        st.owner.insert(1, st.apps[0].id.clone());
        assert!(there(&st), "one of them is still missing");
        st.owner.insert(2, st.apps[3].id.clone());
        assert!(!st.left_off() && !there(&st));
        // And a workspace is found by its name.
        assert!(crate::search::results(&st, "poster").iter().any(|r| does(&r.act, Spacing::Open(2))));
    }
}
