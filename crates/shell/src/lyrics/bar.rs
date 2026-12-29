// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Does the line that is sung come to the bar, whatever happens to the song, the players and the pointer? The whole program
//! on three pretended screens, with players that are made up. It asks nobody. In Git Bash:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_line_comes_to_every_bar -- --ignored`.
use super::*;
use crate::app::Run;
use smooth_core::config::Config;
use smooth_core::sites::TUBE;
use smooth_platform::media::{Other, Track};
use windows::Win32::System::WinRT::*;

const SPOTIFY: &str = "Spotify.exe";
const BROWSER: &str = "Chrome";
/// Too long for its place, so it passes by if nobody sings.
const LONG: &str = "A Very Long Title of a Song That Nobody Has Ever Sung to Anybody Anywhere (Live at the Harbour)";

struct Bars {
    a: App,
    /// What went wrong, and when.
    wrong: Vec<String>,
}
fn words() -> Words {
    lyrics::lrc("[00:01.00]One boat\n[00:01.60]Two boats\n[00:02.20]Three boats that go all the way round the island and come back when the evening is over\n[00:04.00]Four\n[00:05.00]\n[00:12.00]Five\n[00:13.00]Six\n[00:14.00]Seven\n[00:15.00]Eight\n[00:16.00]Nine\n[00:17.00]Ten\n[00:18.00]Eleven\n[00:30.00]Twelve")
}
fn song(app: &str, title: &str, playing: bool, position: f64) -> Track {
    let mut t = crate::render::demo(true, None, None).track.unwrap();
    let web = app == BROWSER;
    (t.key, t.app, t.title, t.artist) = (1 + web as u64, app.into(), title.into(), "The Quiet Hours".into());
    (t.playing, t.position, t.duration, t.at) = (playing, position, 216.0, Instant::now());
    // The other one is there too, and rests.
    let other = if web { SPOTIFY } else { BROWSER };
    t.others = vec![Other { key: 2 - web as u64, app: other.into(), title: "Something Else".into(), artist: "Somebody".into(), album: true, playing: false }];
    t
}
impl Bars {
    /// As the real player would, by the same way.
    fn tell(&mut self, t: Track) {
        self.a.run.hands_off = false;
        self.a.message(crate::jobs::Msg::Track(Some(t)));
        self.a.run.hands_off = true;
    }
    /// The service answers.
    fn found(&mut self) {
        assert!(matches!(self.a.st.lyrics.stage, Stage::Looking | Stage::Long), "nobody has asked: {:?}", self.a.st.lyrics.stage);
        let turn = self.a.st.lyrics.turn;
        self.a.message(crate::jobs::Msg::Lyrics(turn, Found::Here(words(), 0)));
    }
    /// What a bar says if it does not say what it should.
    fn look(&self, n: usize) -> Option<String> {
        let (a, s) = (&self.a, &self.a.screens[n]);
        let (l, t) = (&a.st.lyrics, a.st.track.as_ref().unwrap());
        let at = lyrics::at(&l.verses, l.now(t));
        let sung = at.filter(|i| t.playing && !l.verses[*i].is_break());
        let (said, passing) = s.surface(Slot::Bar(Island::Music))?.page.says();
        let verse: Vec<usize> = said.iter().filter_map(|w| Some(w.1? / 8)).collect();
        let wide = s.ctx.width(Island::Music) == Width::Wide;
        let title = passing.is_some() || said.iter().any(|w| w.0 == t.title);
        // In the wide size the line is there instead of the title, and in the normal one below it.
        let right = match sung {
            Some(i) => verse == [i] && title != wide,
            None => verse.is_empty() && title,
        };
        (!right).then(|| format!("screen {n} ({:?}) has {said:?} and passing {passing:?}, but {:?} is sung", s.ctx.width(Island::Music), sung.map(|i| &l.verses[i].text)))
    }
    fn watch(&mut self, what: &str, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut since = [None::<Instant>; 3];
        let mut said = [false; 3];
        while Instant::now() < end {
            self.a.run_for(10);
            for n in 0..3 {
                match self.look(n) {
                    None => since[n] = None,
                    // Whatever it is, it may take a moment, also here where nothing is as quick as in life.
                    Some(w) => {
                        if since[n].get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(200) && !std::mem::replace(&mut said[n], true) {
                            self.wrong.push(format!("{what}: {w}"));
                        }
                    }
                }
            }
        }
        if said == [false; 3] {
            println!("{what}: right on {:?}", self.a.screens.iter().map(|s| s.ctx.width(Island::Music)).collect::<Vec<_>>());
        }
    }
    fn point(&mut self, at: Option<(usize, f32, f32)>) {
        for n in 0..3 {
            let r = self.a.screens[n].island(Island::Music).unwrap();
            self.a.point(n, at.filter(|p| p.0 == n).map(|p| (r.x + r.w * p.1, r.y + r.h * p.2)));
        }
    }
}

#[test]
#[ignore = "needs a desktop"]
fn the_line_comes_to_every_bar() {
    if std::env::var_os("SMOOTH_HOME").is_none() {
        return;
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let cfg = Config::parse(
        "[general]\nlanguage = \"en\"\nwelcomed = true\nupdates = false\n[feeds]\nclipboard = false\n[look]\nmarquee = true\n\
         [bar]\nstyle = \"dock\"\nedge = \"bottom\"\nall_screens = true\nicon_size = 22.0\n[bar.sizes]\npill = \"wide\"\n[music]\noffers = \"playlists\"\nlyrics = true\nlyrics_bar = true\n",
    );
    assert!(cfg.width(Island::Music) == Width::Wide && cfg.music.lyrics && cfg.music.lyrics_bar && cfg.music.pins.is_empty());
    cfg.save(&crate::app::file("config.toml")).unwrap();
    let screen = |(n, w): (i32, i32)| smooth_platform::util::Monitor { id: n as isize + 1, name: String::new(), x: -32000 + n * 4000, y: -20000, w, h: 1000, scale: 1.0, primary: n == 0 };
    crate::bench::SCREENS.set([(0, 2560), (1, 2560), (2, 1440)].map(screen).into());
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    let (tx, _told) = channel();
    a.to.media = tx;
    a.run_for(500);
    assert_eq!(a.screens.len(), 3);
    let cover = crate::render::demo(true, None, None).cover;
    let mut b = Bars { a, wrong: vec![] };
    let with_cover = |mut t: Track| {
        t.cover = cover.as_ref().map(|c| c.0.clone());
        t
    };

    // A song begins with the panel closed, and its words come after the first line.
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 0.0)));
    b.a.run_for(1800);
    b.found();
    b.watch("words that come late", 4600);
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 12.1)));
    b.watch("somebody goes on in the song", 1500);
    let mut t = with_cover(song(SPOTIFY, "Paper Boats", false, 13.6));
    b.tell(t.clone());
    b.watch("pause", 700);
    (t.playing, t.at) = (true, Instant::now());
    b.tell(t.clone());
    b.watch("on again", 1500);

    // The panel opens and closes again.
    b.a.open(What::Player, Some(1), None);
    b.watch("with the panel open", 900);
    b.a.act(Act::Lyrics(Lyric::Open(true)), b.a.keyboard());
    b.watch("with the words in the panel", 900);
    b.a.close(false);
    b.watch("the panel closed again", 1200);

    // A long title, which passes by.
    let mut n = 0;
    for app in [SPOTIFY, BROWSER] {
        n += 1;
        let title = format!("{LONG} {n}");
        if app == BROWSER {
            b.a.st.sites.insert((BROWSER.into(), title.clone()), TUBE);
        }
        b.tell(with_cover(song(app, &title, false, 0.0)));
        b.a.run_for(600);
        b.tell(with_cover(song(app, &title, true, 0.0)));
        b.a.run_for(300);
        b.found();
        b.watch(&format!("a long title in {app}"), 6000);
        b.tell(with_cover(song(app, &title, true, 11.2)));
        b.watch("a break is over", 1400);
        // Other things are news just when somebody begins to sing, and when they stop.
        for (from, what) in [(11.6, "news when a line begins"), (4.5, "news when a break begins")] {
            b.tell(with_cover(song(app, &title, true, from)));
            b.a.run_for(100);
            let end = Instant::now() + Duration::from_millis(600);
            while Instant::now() < end {
                b.a.dirty |= topic::CLOCK;
                b.a.run_for(1);
            }
            b.watch(what, 450);
        }
        // Nobody can see the bar for a while.
        b.tell(with_cover(song(app, &title, true, 11.3)));
        b.a.run_for(100);
        crate::win::push(crate::win::Ev::Visible(false));
        b.a.run_for(1300);
        crate::win::push(crate::win::Ev::Visible(true));
        b.watch("the screen was off", 1500);
    }

    // The pointer comes, stays, and goes.
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 0.9)));
    b.a.run_for(400);
    b.found();
    for screen in 0..3 {
        b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 12.05)));
        b.point(Some((screen, 0.4, 0.4)));
        b.watch(&format!("pointed at on {screen}"), 1600);
        b.point(None);
        b.watch(&format!("no longer pointed at on {screen}"), 900);
    }

    // So much is on the bar that the music gets smaller by itself.
    let order = b.a.st.cfg.bar.order.clone();
    use Island::*;
    b.a.set(|c| c.bar.order = vec![Cpu, Memory, Network, Disk, Github, Ai, Apps, Music, System, Status]);
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 12.05)));
    b.watch("among many widgets", 2500);
    b.a.set(|c| _ = c.bar.sizes.insert(Island::Music, Width::Normal));
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 11.5)));
    b.watch("in the normal size", 2500);
    b.a.set(|c| {
        c.bar.sizes.insert(Island::Music, Width::Wide);
        c.bar.order = order;
    });

    // The service cannot be reached once.
    b.tell(with_cover(song(SPOTIFY, "Tin Boats", true, 1.2)));
    b.a.run_for(400);
    let turn = b.a.st.lyrics.turn;
    b.a.message(crate::jobs::Msg::Lyrics(turn, Found::Failed));
    b.a.run_for(50);
    assert!(b.a.st.lyrics.stage == Stage::Failed && b.a.waiting(Tick::Words), "nobody tries again");
    b.a.look_for_words();
    b.found();
    b.watch("found at the second time", 900);

    // They are switched on in the middle of a song.
    b.a.set(|c| c.music.lyrics = false);
    b.a.run_for(400);
    b.tell(with_cover(song(SPOTIFY, "Paper Boats", true, 12.0)));
    b.a.set(|c| c.music.lyrics = true);
    b.a.run_for(500);
    b.found();
    b.watch("switched on while it plays", 3000);
    b.a.set(|c| c.music.lyrics_bar = false);
    b.a.run_for(400);
    b.a.set(|c| c.music.lyrics_bar = true);
    b.watch("on the bar again", 1500);

    assert!(b.wrong.is_empty(), "\n{}", b.wrong.join("\n"));
}
