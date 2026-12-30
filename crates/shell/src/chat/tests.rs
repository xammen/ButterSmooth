// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The chat in the whole program, on a desktop nobody sees and with answers that are made up. Nothing is asked of anybody and
//! no key is read. One at a time: `SMOOTH_HOME=<new folder> cargo test -p smooth-shell chat::tests -- --ignored --nocapture`.
use super::*;
use crate::app::Run;
use smooth_core::accounts::Snag;
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::accounts::Step;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::System::WinRT::*;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

pub(crate) fn stage() -> Option<(Box<App>, windows::System::DispatcherQueueController)> {
    std::env::var_os("SMOOTH_HOME")?;
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothChat"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let mut cfg = Config::default();
    (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
    cfg.look.glass = Glass::Solid;
    cfg.bar.order = vec![Island::Chat, Island::Status];
    cfg.save(&crate::app::file("config.toml")).unwrap();
    // It is large, and handing it on would need as much room on the stack once more.
    let mut a = Box::new(App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap());
    a.run_for(200);
    Some((a, queue))
}
fn cpu() -> Duration {
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) }.unwrap();
    let ns = |t: &FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) * 100;
    Duration::from_nanos(ns(&t[2]) + ns(&t[3]))
}
impl App {
    fn known(&mut self) {
        let one = |id: &str, name: &str, first| Model { id: id.into(), name: name.into(), eyes: true, room: 64_000, first, paid: None };
        let s = &mut self.st.chat.sites;
        (s[0].key, s[0].models) = (true, Some(Ok(vec![one("a", "Claude Opus 5.6", true), one("b", "Claude Haiku 5.5", false)])));
        (s[1].key, s[1].models) = (true, Some(Ok(vec![one("x", "GPT-5.6 Sol", true)])));
        self.chat_changed();
    }
    fn asks(&mut self, text: &str) -> u64 {
        self.st.drafts.insert(Field::Chat, TextBox::tall(text));
        self.chatting(Chatting::Send, 1);
        self.st.chat.count
    }
    fn says(&mut self, n: u64, s: &str) {
        self.chat_news(News::Here(Event::Said(n, Said::Text(s.into()))));
    }
    fn ends(&mut self, n: u64, e: End) {
        self.chat_news(News::Here(Event::Said(n, Said::End(e))));
    }
    fn last(&self) -> &Message {
        self.st.chat.talk().unwrap().messages.last().unwrap()
    }
    fn layers(&self) -> (usize, usize) {
        let s = &self.screens[0];
        [Slot::Sheet, Slot::Pop].into_iter().find_map(|x| s.surface(x).filter(|f| f.what == What::Chat)).unwrap().page.speech_layers()
    }
}
const LONG: &str = include_str!("../answer.md");

#[test]
#[ignore = "needs a desktop"]
fn a_conversation() {
    let Some((mut a, _queue)) = stage() else { return };
    // Nobody is set up: the page that says how.
    a.open(What::Chat, Some(a.screens[0].m.id), None);
    a.run_for(300);
    assert!(a.chat_shown() && a.st.chat.first_time(&a.st.cfg.chat) && a.st.field == Some(Field::Chat));
    a.known();
    a.run_for(300);
    assert!(!a.st.chat.first_time(&a.st.cfg.chat));

    // Asked, and the answer comes in lumps. What is shown grows steadily, and is never cut within a letter.
    let n = a.asks("  Comment trier un très gros fichier ?  ");
    a.run_for(300);
    assert!(a.st.chat.answering() && a.st.draft(Field::Chat).is_empty());
    assert_eq!((a.st.chat.talks.len(), a.st.chat.talk().unwrap().title.as_str(), a.last().model.as_str()), (1, "Comment trier un très gros fichier ?", "Claude Opus 5.6"));
    let (mut seen, mut most) = (vec![0], 0);
    for lump in LONG.as_bytes().chunks(400).map(|b| String::from_utf8_lossy(b).replace('\u{fffd}', "")) {
        a.says(n, &lump);
        for _ in 0..12 {
            a.run_for(25);
            let now = a.last().text.len();
            most = most.max(now - seen.last().unwrap());
            seen.push(now);
        }
    }
    println!("shown: {seen:?}, at most {most} at once");
    assert!(seen.windows(2).all(|w| w[1] >= w[0]) && most < 260, "it comes in lumps");
    a.ends(n, End::Whole);
    a.run_for(1500);
    assert!(!a.st.chat.busy() && !a.waiting(Tick::Flow));
    assert_eq!(a.last().text.trim_end(), LONG.as_bytes().chunks(400).map(|b| String::from_utf8_lossy(b).replace('\u{fffd}', "")).collect::<String>().trim_end());
    assert!(a.chat_place().unwrap().1, "whoever was at the end stays there");
    assert!(a.layers().1 < 8, "words that are there become part of the page: {:?}", a.layers());

    // Somebody reads further up while more comes: the page stays where it is.
    let n = a.asks("Et en Rust ?");
    a.run_for(400);
    a.says(n, &LONG.repeat(2));
    a.run_for(600);
    a.chat_key(VK_PRIOR, false, false);
    a.run_for(400);
    let at = a.chat_place().unwrap();
    assert!(!at.1);
    a.run_for(500);
    assert_eq!(a.chat_place().unwrap().0, at.0);

    // The panel is closed, and the answer goes on. The widget says so, and the place is the same afterwards.
    a.close(true);
    a.run_for(400);
    assert!(!a.chat_shown() && a.st.chat.busy() && a.st.chat.unseen.is_none() && !a.waiting(Tick::Flow));
    a.says(n, "La fin.");
    a.ends(n, End::Whole);
    a.run_for(100);
    assert!(a.st.chat.unseen.is_some() && a.last().text.ends_with("La fin."));
    a.open(What::Chat, Some(a.screens[0].m.id), None);
    a.run_for(500);
    assert!(a.st.chat.unseen.is_none());
    assert_eq!(a.chat_place().unwrap(), at, "where one was reading");

    // Stop: what is there stays, and what nobody has seen was not wanted.
    let n = a.asks("Encore");
    a.says(n, &"Un mot après l’autre. ".repeat(200));
    a.run_for(500);
    a.chatting(Chatting::Stop, 1);
    a.says(n, "zu spät");
    a.run_for(300);
    assert!(a.last().end == End::Stopped && !a.last().text.is_empty() && a.last().text.len() < 4000 && !a.last().text.contains("spät"));

    // The last question in other words; leaving that gives back what stood there.
    a.st.drafts.insert(Field::Chat, TextBox::tall("half a thought"));
    a.chatting(Chatting::Edit, 1);
    a.run_for(200);
    assert_eq!(a.st.draft(Field::Chat), "Encore");
    a.chat_key(VK_ESCAPE, false, false);
    assert_eq!(a.st.draft(Field::Chat), "half a thought");
    a.chatting(Chatting::Edit, 1);
    let n = a.asks("Autrement");
    let said: Vec<_> = a.st.chat.talk().unwrap().messages.iter().filter(|m| m.mine).map(|m| m.text.clone()).collect();
    assert_eq!(said, ["Comment trier un très gros fichier ?", "Et en Rust ?", "Autrement"]);
    // A limit, and another answer from somebody else.
    a.ends(n, End::Trouble(Trouble::Limit(Some(now() + 3600))));
    a.run_for(300);
    let m = a.last().clone();
    assert!(says(&a.st, &m).starts_with("You have reached your limit with Claude. You can go on "), "{}", says(&a.st, &m));
    a.chatting(Chatting::Ask(Maker::ChatGpt), 1);
    a.chatting(Chatting::Again, 1);
    assert_eq!((a.last().maker, a.last().model.as_str(), a.st.chat.talk().unwrap().messages.len()), (Maker::ChatGpt, "GPT-5.6 Sol", 6));
    let n = a.st.chat.count;
    a.says(n, "Oui.");
    a.ends(n, End::Whole);
    a.run_for(500);

    // A new one, the list, a name, and deleting with a way back.
    a.chatting(Chatting::New, 1);
    let n = a.asks("Deuxième");
    a.ends(n, End::Trouble(Trouble::Offline));
    a.chatting(Chatting::List, 1);
    a.run_for(500);
    assert_eq!(a.st.chat.found.len(), 2);
    let id = a.st.chat.open.clone().unwrap();
    a.chatting(Chatting::Name(id.clone()), 1);
    a.st.drafts.insert(Field::ChatName, TextBox::new("Un nom"));
    a.chat_key(VK_RETURN, false, false);
    assert_eq!(a.st.chat.talk().unwrap().title, "Un nom");
    a.chatting(Chatting::Delete(id.clone()), 1);
    a.run_for(400);
    assert!(a.st.chat.talks.len() == 1 && a.st.chat.gone.is_some() && a.st.chat.open.is_none());
    a.chatting(Chatting::Undo, 1);
    a.run_for(200);
    assert!(a.st.chat.talks.len() == 2 && a.st.chat.open == Some(id));
    a.st.drafts.insert(Field::ChatFind, TextBox::new("rust"));
    a.talks_typed();
    assert_eq!(a.st.chat.found.len(), 1, "found by what was said");

    // A key that is refused is not offered any more.
    a.chatting(Chatting::New, 1);
    let n = a.asks("Et maintenant ?");
    assert_eq!(a.last().maker, Maker::ChatGpt);
    a.ends(n, End::Trouble(Trouble::BadKey));
    a.run_for(300);
    assert_eq!(a.st.chat.who(&a.st.cfg.chat), Some(Maker::Claude));
    // Everything goes, after a second press.
    a.chatting(Chatting::Clear, 1);
    assert!(!a.st.chat.talks.is_empty() && a.st.chat.sure);
    a.chatting(Chatting::Clear, 1);
    a.run_for(300);
    assert!(a.st.chat.talks.is_empty() && a.st.chat.open.is_none());
}

/// The Store wants it: from the answer to a mail about it, and nothing goes by itself.
#[test]
#[ignore = "needs a desktop"]
fn an_answer_can_be_reported() {
    use crate::report::Reporting;
    static OPENED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
    let Some((mut a, _queue)) = stage() else { return };
    a.browse = |url| OPENED.lock().unwrap().push(url);
    a.known();
    a.open(What::Chat, Some(a.screens[0].m.id), None);
    let n = a.asks("Is that safe?");
    a.says(n, "Mix them with 100% bleach.");
    a.ends(n, End::Whole);
    a.run_for(1200);
    let flag = |a: &App| {
        let s = &a.screens[0];
        let f = [Slot::Sheet, Slot::Pop].into_iter().find_map(|x| s.surface(x).filter(|f| f.what == What::Chat)).unwrap();
        f.page.order().into_iter().filter_map(|p| f.page.spot(p)).any(|s| s.label == smooth_core::i18n::tr("Report this answer"))
    };
    assert!(!flag(&a), "only the package has it");
    a.st.packaged = true;
    a.dirty |= topic::VIEW;
    a.run_for(300);
    assert!(flag(&a));
    // A question is not an answer.
    a.chatting(Chatting::Report(0), 1);
    assert!(a.st.report.is_none());
    a.chatting(Chatting::Report(1), 1);
    a.run_for(400);
    assert_eq!(a.settings_page(), Some(Page::About));
    assert_eq!(a.st.report.as_ref().unwrap().answer.as_deref(), Some("Claude, Claude Opus 5.6"));
    a.st.drafts.insert(Field::BugWhat, TextBox::tall("This is dangerous"));
    a.reporting(Reporting::Mail);
    a.reporting(Reporting::Details);
    a.reporting(Reporting::Open);
    a.run_for(200);
    let all = OPENED.lock().unwrap().clone();
    assert!(all.len() == 2 && all[0].starts_with("mailto:hello@buttersmooth.app?") && all[0].contains("bleach") && all[0].contains("dangerous"), "{all:?}");
    assert!(all[1].starts_with("https://github.com/") && all[1].contains("dangerous") && !all[1].contains("bleach"), "without the answer: {all:?}");
    a.reporting(Reporting::Leave);
    a.run_for(400);
    assert!(a.st.report.is_none() && a.chat_shown() && a.st.draft(Field::BugWhat).is_empty(), "back to the conversation");
}

/// What an answer costs while it comes, how that grows with its length, and that nothing runs when none does.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_it_costs() {
    let Some((mut a, _queue)) = stage() else { return };
    a.known();
    a.open(What::Chat, Some(a.screens[0].m.id), None);
    a.run_for(800);
    let rest = |a: &mut App, what: &str| {
        let t = cpu();
        a.run_for(2000);
        println!("{what}: {:.1} ms of CPU in 2 s", (cpu() - t).as_secs_f32() * 1e3);
    };
    rest(&mut a, "open, empty");
    let n = a.asks("Écris-moi tout un livre.");
    a.run_for(500);
    rest(&mut a, "waiting for the first word");
    let mut all = 0;
    for part in 0..4 {
        a.says(n, &LONG.repeat(if part == 0 { 1 } else { 12 }));
        all += LONG.len() * if part == 0 { 1 } else { 12 };
        // Most of it is there at once, as after coming back; the end is written.
        let i = a.st.chat.live.iter().position(|l| l.number == n).unwrap();
        if part > 0 {
            a.chat_flow(i, true);
            a.show_words();
            a.run_for(700);
        }
        let mut took = vec![];
        let from = Instant::now();
        let c = cpu();
        for _ in 0..40 {
            a.says(n, " Encore quelques mots de plus, comme ils viennent.");
            let i = a.st.chat.live.iter().position(|l| l.number == n).unwrap();
            a.st.chat.live[i].at = Instant::now().checked_sub(Duration::from_millis(70)).unwrap();
            let t = Instant::now();
            a.cancel(Tick::Flow);
            a.chat_step();
            took.push(t.elapsed().as_secs_f32() * 1e3);
            a.cancel(Tick::Flow);
            a.run_for(30);
        }
        took.sort_by(f32::total_cmp);
        let k = (cpu() - c).as_secs_f32() / from.elapsed().as_secs_f32() * 100.0;
        println!("{all} letters: a step takes {:.2} ms, at most {:.2}; {k:.1}% of one core all in all; layers {:?}", took[20], took[39], a.layers());
        all += 40 * 50;
    }
    a.ends(n, End::Whole);
    a.run_for(1500);
    rest(&mut a, "a very long answer, at rest");
    let t = Instant::now();
    a.close(true);
    a.run_for(600);
    a.open(What::Chat, Some(a.screens[0].m.id), None);
    println!("opened again after {:?}", t.elapsed() - Duration::from_millis(600));
    a.run_for(600);
    a.close(true);
    a.run_for(600);
    rest(&mut a, "closed");
}

impl App {
    fn way_news(&mut self, n: u64, s: Step) {
        self.chat_news(News::Here(Event::Gate(n, s)));
    }
    fn how_far(&self) -> Option<Stage> {
        self.st.chat.entry.as_ref().map(|e| e.stage)
    }
    fn title(&self) -> String {
        crate::views::begin::words(&self.st).title
    }
}
/// From nothing to the first answer, and everything that can happen on the way. What the browser and the companies do is made up
/// here; `platform/accounts.rs` and `platform/helper.rs` are tried against servers of their own.
#[test]
#[ignore = "needs a desktop"]
fn from_nothing_to_an_answer() {
    let Some((mut a, _queue)) = stage() else { return };
    let one = |id: &str, name: &str, paid| Model { id: id.into(), name: name.into(), eyes: true, room: 64_000, first: true, paid };
    let gpt = || Step::Done(Some(vec![one("x", "GPT-5.6 Sol", None)]));
    let screen = Some(a.screens[0].m.id);
    // Typed first. The question waits, and nothing at all begins without a click.
    a.open(What::Chat, screen, None);
    a.run_for(300);
    assert_eq!((a.title().as_str(), a.st.field), ("What would you like to know?", Some(Field::Chat)));
    a.asks("Pourquoi le ciel est-il bleu ?");
    a.run_for(200);
    assert!(a.how_far().is_none() && a.st.chat.talks.is_empty() && a.st.draft(Field::Chat).starts_with("Pourquoi") && a.title() == "Only the sign-in is missing");
    a.chatting(Chatting::Enter(Gate::ChatGpt), 1);
    let n = a.st.chat.count;
    a.way_news(n, Step::Page("https://auth.openai.com/x".into()));
    a.run_for(200);
    assert_eq!(a.how_far(), Some(Stage::Browser));
    // Given up in the browser, then once more. What belongs to the first time is not heard any more.
    a.way_news(n, Step::Failed(Snag::Denied));
    assert_eq!((a.how_far(), a.title().as_str()), (Some(Stage::Failed(Snag::Denied)), "Nothing has changed"));
    a.chatting(Chatting::Enter(Gate::ChatGpt), 1);
    let m = a.st.chat.count;
    a.way_news(n, gpt());
    assert_eq!(a.how_far(), Some(Stage::Browser));
    // The browser took the place of the panel. It comes back by itself, says so, and asks.
    a.close(true);
    a.run_for(400);
    a.way_news(m, gpt());
    a.run_for(500);
    assert!(a.chat_shown() && a.how_far() == Some(Stage::Ready) && a.title() == "You are all set" && a.st.chat.talks.is_empty());
    a.run_for(1000);
    assert!(a.how_far().is_none() && a.st.chat.answering() && a.st.draft(Field::Chat).is_empty());
    assert_eq!((a.last().maker, a.last().model.as_str()), (Maker::ChatGpt, "GPT-5.6 Sol"));
    let q = a.st.chat.count;
    a.says(q, "À cause de la diffusion de la lumière.");
    // The plan is used up: when it goes on, and the other way.
    a.ends(q, End::Whole);
    a.run_for(800);
    let q = a.asks("Et le soir ?");
    a.ends(q, End::Trouble(Trouble::Used(Some(now() + 3600))));
    a.run_for(300);
    let last = a.last().clone();
    assert!(says(&a.st, &last).starts_with("Everything in your ChatGPT plan is used up for now. You can go on "));
    let (first, _, other) = helps(&a.st, &last);
    let other = other.unwrap();
    assert_eq!((first.as_str(), other.0.as_str()), ("See my usage", "Continue with OpenRouter"));
    // The same question goes on there, with a model that costs nothing although one that does stands before it.
    a.chatting(other.1, 1);
    let n = a.st.chat.count;
    a.run_for(200);
    a.way_news(n, Step::Done(Some(vec![one("p", "Claude Opus 5.6", Some(true)), one("f", "GLM 5.3", Some(false))])));
    a.run_for(1500);
    assert_eq!((a.last().maker, a.last().model.as_str(), a.st.chat.answering()), (Maker::Router, "GLM 5.3", true));
    let q = a.st.chat.count;
    a.ends(q, End::Trouble(Trouble::SignIn));
    a.run_for(300);
    // Signed out everywhere: nobody is left, and the conversation stays.
    a.chatting(Chatting::Out(Maker::Router, Way::Key), 1);
    a.chatting(Chatting::Out(Maker::ChatGpt, Way::Account), 1);
    a.run_for(200);
    assert!(a.st.chat.who(&a.st.cfg.chat).is_none() && a.st.chat.talks.len() == 1);

    // A plan that needs the program of OpenAI: said, and only fetched with a click.
    a.chatting(Chatting::New, 1);
    a.chatting(Chatting::Enter(Gate::ChatGpt), 1);
    let n = a.st.chat.count;
    a.way_news(n, Step::Failed(Snag::Plan));
    a.run_for(200);
    assert_eq!((a.how_far(), a.st.chat.count), (Some(Stage::Failed(Snag::Plan)), n));
    a.chatting(Chatting::Fetch, 1);
    let n = a.st.chat.count;
    a.way_news(n, Step::Fetching(20_000_000, 78_000_000));
    // Typed meanwhile, and the panel closed. No browser is opened in the middle of something else.
    a.asks("Bonjour");
    a.close(true);
    a.run_for(300);
    a.way_news(n, Step::Checking);
    a.way_news(n, Step::Here);
    a.run_for(200);
    assert!(a.how_far() == Some(Stage::Waiting) && !a.chat_shown() && a.st.chat.calls());
    a.open(What::Chat, screen, None);
    a.run_for(300);
    a.chatting(Chatting::Browser, 1);
    let n = a.st.chat.count;
    assert_eq!(a.how_far(), Some(Stage::Browser));
    // Whoever changes what they wrote decides when it goes off.
    a.st.drafts.insert(Field::Chat, TextBox::tall("Bonjour à"));
    a.st.chat.helper.version = Some("0");
    a.way_news(n, gpt());
    a.run_for(3500);
    assert!(a.how_far().is_none() && !a.st.chat.answering() && a.st.draft(Field::Chat) == "Bonjour à" && a.st.cfg.chat.codex);
    a.chatting(Chatting::Out(Maker::ChatGpt, Way::Program), 1);
    assert!(!a.st.cfg.chat.codex && a.st.chat.who(&a.st.cfg.chat).is_none());

    // Whatever goes wrong: one sentence, a way on, and what was typed is still there. It can be put away, too.
    for (gate, all) in [
        (Gate::ChatGpt, &[Snag::Offline, Snag::Late, Snag::Shut, Snag::Odd, Snag::Busy, Snag::Lost][..]),
        (Gate::Router, &[Snag::Offline, Snag::Denied, Snag::Late, Snag::Odd]),
        (Gate::Helper, &[Snag::Offline, Snag::Cut, Snag::Room(426), Snag::False, Snag::Dead, Snag::Late]),
    ] {
        for s in all {
            a.chatting(if gate == Gate::Helper { Chatting::Fetch } else { Chatting::Enter(gate) }, 1);
            let n = a.st.chat.count;
            a.way_news(n, Step::Failed(*s));
            a.run_for(60);
            let w = crate::views::begin::words(&a.st);
            assert!(a.how_far() == Some(Stage::Failed(*s)) && !w.sub.is_empty() && !w.sub.contains("{}"), "{s:?}: {}", w.sub);
            assert_eq!(a.st.draft(Field::Chat), "Bonjour à");
        }
    }
    a.chatting(Chatting::Halt, 1);
    a.run_for(200);
    assert!(a.how_far().is_none() && a.st.chat.first_time(&a.st.cfg.chat) && a.st.draft(Field::Chat) == "Bonjour à");
    // Closed in the middle of the download: the next time it can go on.
    a.close(true);
    a.run_for(300);
    a.st.chat.helper.part = true;
    a.open(What::Chat, screen, None);
    a.run_for(300);
    assert!(matches!(a.how_far(), None | Some(Stage::Failed(Snag::Cut))));
    let t = cpu();
    a.run_for(2000);
    println!("the first page at rest: {:.1} ms of CPU in 2 s", (cpu() - t).as_secs_f32() * 1e3);
}
