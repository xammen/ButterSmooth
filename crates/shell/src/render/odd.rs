//! Data as nobody expects it, in every view: names without an end or without a letter, numbers that are none, times of another
//! age. A feed, a mail or a server decides what is in there, and none of them may bring the bar down.
use super::*;
use smooth_core::letter::{Block, Letter};

const LONG: &str = "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft";
fn texts() -> Vec<String> {
    vec![
        String::new(),
        " ".into(),
        LONG.repeat(40),
        "e\u{301}\u{302}\u{303}".repeat(300),
        "👩‍👩‍👧‍👦🏳️‍🌈".repeat(80),
        "\u{202e}exe.pdf مرحبا שלום \u{202c}".repeat(20),
        "a\0b\r\n\t\n\n\nc".repeat(50),
        "\u{ffff}\u{10ffff}\u{ad}\u{200b}".into(),
    ]
}
/// The next of the texts each time.
struct Odd(usize, Vec<String>);
impl Odd {
    fn text(&mut self) -> String {
        self.0 += 1;
        self.1[self.0 % self.1.len()].clone()
    }
    fn some(&mut self, all: &[f32]) -> f32 {
        self.0 += 1;
        all[self.0 % all.len()]
    }
    /// As far away as Windows can say it, which counts in ten millionths of a second.
    fn when(&mut self) -> i64 {
        self.0 += 1;
        [0, -1, 900_000_000_000, -11_644_473_600, 1_790_000_000][self.0 % 5]
    }
}
fn spoil(st: &mut State, turn: usize) {
    let mut o = Odd(turn, texts());
    const DEGREES: [f32; 6] = [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.0, -0.0];
    st.user = o.text();
    st.cfg.general.name = o.text();
    for n in &mut st.notes {
        (n.app, n.title, n.body, n.at) = (o.text(), o.text(), o.text(), o.when());
    }
    if let Some(c) = &mut st.code {
        (c.digits, c.from) = (o.text(), o.text());
    }
    for w in &mut st.wins {
        w.title = o.text();
        w.size = [(0.0, 0.0), (1.0, 100_000.0), (100_000.0, 1.0), (-5.0, 3.0)][turn % 4];
    }
    st.apps.iter_mut().for_each(|a| a.name = o.text());
    let day = st.day;
    for (i, e) in st.events.iter_mut().enumerate() {
        (e.title, e.place) = (o.text(), o.text());
        (e.start, e.end) = [(day.at(600), day.at(600)), (day.at(-90_000), day.at(900_000)), (day.at(700), day.at(500)), (day.at(1439), day.at(1441))][(i + turn) % 4];
        (e.all_day, e.feed, e.unknown_zone) = (i % 3 == turn % 3, usize::MAX, (i % 2 == 0).then(|| o.text()));
    }
    let many = st.events.clone();
    st.events.extend(many.iter().cycle().take(300).cloned());
    for e in &mut st.own {
        (e.title, e.minutes, e.remind, e.color) = (o.text(), [0, -5, 1 << 40][turn % 3], Some([-1, 1 << 40, 0][turn % 3]), 255);
    }
    for t in &mut st.todos {
        (t.text, t.color) = (o.text(), 200);
    }
    if let Some(w) = &mut st.weather {
        (w.temp, w.feels, w.wind, w.humidity) = (o.some(&DEGREES), o.some(&DEGREES), o.some(&DEGREES), o.some(&DEGREES));
        for h in &mut w.hours {
            (h.0, h.1, h.3) = ([0, 23, 99, 255][turn % 4], o.some(&DEGREES), o.some(&DEGREES));
        }
        for d in &mut w.days {
            (d.1, d.2) = (o.some(&DEGREES), o.some(&DEGREES));
        }
        match turn % 4 {
            0 => w.hours.clear(),
            1 => w.days.clear(),
            2 => (w.hours.truncate(1), w.days.truncate(1)).0,
            _ => {}
        }
    }
    if let Some(t) = &mut st.cfg.weather.town {
        (t.name, t.region) = (o.text(), o.text());
    }
    for p in &mut st.accounts {
        (p.name, p.maker, p.tier, p.seen, p.spare) = (o.text(), o.text(), o.text(), o.when(), u32::MAX);
        for w in &mut p.windows {
            (w.label, w.used, w.resets_at, w.length) = (o.text(), o.some(&[f32::NAN, f32::INFINITY, -20.0, 1e9, 100.0]), [0, 100_000_000_000][turn % 2], [0, 100_000_000_000][o.0 % 2]);
        }
    }
    for g in st.github.iter_mut().step_by(3) {
        (g.1, g.2) = (255, 9_999_999);
    }
    st.github.truncate([0, 1, 5, 200][turn % 4]);
    for i in &mut st.stash.items {
        i.kind = match &i.kind {
            StashKind::Text(_) => StashKind::Text(o.text()),
            StashKind::Files(_) => StashKind::Files(if turn % 2 == 0 { vec![] } else { vec![o.text(), o.text()] }),
            StashKind::Code { .. } => StashKind::Code { code: o.text(), from: o.text() },
            k => k.clone(),
        };
        i.at = o.when();
    }
    if let Some(t) = &mut st.track {
        (t.title, t.artist, t.album) = (o.text(), o.text(), o.text());
        (t.position, t.duration, t.rate) = [(1e18, 1.0, 8.0), (-1e18, 0.0, 0.1), (5.0, 1e18, 1.0), (0.0, 0.0, 1.0)][turn % 4];
    }
    st.stats = os::stats::Stats { cpu: o.some(&[0.0, 1.0, 7.0]), mem_used: u64::MAX, mem_total: [0, 1][turn % 2], disks: st.stats.disks.clone(), down: 1e30, up: 0.0 };
    for d in st.post.boxes.values_mut() {
        for h in &mut d.heads {
            (h.name, h.address, h.subject, h.at) = (o.text(), o.text(), o.text(), o.when());
        }
    }
    if let Some(l) = st.post.open.as_mut().and_then(|l| l.letter.as_mut()) {
        let blocks = (0..40).flat_map(|_| [Block::Title(o.text()), Block::Text(o.text())]).collect();
        *l = Letter { blocks, code: Some(o.text()), pass: None, files: (0..50).map(|_| o.text()).collect(), cut: true };
    }
}

/// `SMOOTH_ONLY=weather,month` paints only these.
#[test]
fn odd_data_brings_nothing_down() {
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let mut gfx = Gfx::new().unwrap();
    const VIEWS: &str = "bar,home,month,notes,start,search,clips,clips-many,clips-widget,weather,limits-usual,limits-critical,limits-many,widget-ai,quick,switcher,switch,music,mail-inbox,mail-letter,mailbar,resume-offer,spaces,chat-long,timer,settings-mail,settings-ai,widgets-github.wide-ai.wide,widgets-music.wide-memory,windows-odd";
    let only = std::env::var("SMOOTH_ONLY").unwrap_or(VIEWS.into());
    let mut bad = vec![];
    let mut slowest = (Duration::ZERO, "", 0);
    for name in only.split(',') {
        for turn in 0..8 {
            let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut st = demo(turn % 2 == 0, None, None);
                let Some(list) = pick(&mut st, name) else { return Err("there is no such view".to_string()) };
                spoil(&mut st, turn);
                st.relist();
                let at = Instant::now();
                paint(&gfx, &st, &list, 1.0, name, &[]).map_err(|e| e.to_string())?;
                slowest = slowest.max((at.elapsed(), name, turn));
                Ok(())
            }));
            match went {
                Ok(Ok(())) => {}
                Ok(Err(e)) => bad.push(format!("{name}, {turn}: {e}")),
                Err(_) => {
                    bad.push(format!("{name}, {turn}: panic"));
                    // It was in the middle of a picture.
                    std::mem::forget(std::mem::replace(&mut gfx, Gfx::new().unwrap()));
                }
            }
        }
    }
    println!("the slowest: {slowest:?}");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// It would have to be painted as a whole before it can go by.
#[test]
fn a_title_without_an_end_does_not_go_by() {
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let gfx = Gfx::new().unwrap();
    let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    let goes = |title: String| {
        let mut st = demo(true, None, None);
        pick(&mut st, "music").unwrap();
        st.cfg.look.marquee = true;
        st.track.as_mut().unwrap().title = title;
        let mut out = Out::default();
        gfx.offscreen(400, 60, 1.0, |p| out = view(p, &st, ctx, &What::Island(Island::Music), rect(0.0, 0.0, 300.0, 44.0))).unwrap();
        out.marquee.is_some()
    };
    assert!(goes("A title that is somewhat longer than there is room for".into()));
    assert!(!goes("Kurz".into()) && !goes(LONG.repeat(50)));
}
