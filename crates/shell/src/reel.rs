// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the compositor really makes of the bar, filmed off stage: no window is ever shown. Offscreen pictures do not
//! know any movement, and the springs in the program are only our own idea of the ones that run.
//!
//! `cargo test -p smooth-shell reel::the_next_song -- --ignored --nocapture` writes the films to the folder in `SMOOTH_FILM`. One test
//! at a time: the compositor does not outlive the thread it began on.
use crate::overlay::{Overlay, Panel, Shown, Slot};
use crate::state::*;
use crate::surface::Place;
use crate::ui::Ctx;
use crate::views::topic;
use smooth_compose::{Backdrop, Bitmap, Gfx, Glass, GlassStyle, Shape};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Island, Width};
use smooth_core::controls::{Aim, Pointed};
use smooth_core::mixer::Loud;
use smooth_core::tasks::Task;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::image::Pixels;
use smooth_platform::util::Monitor;
use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

mod clear;
mod coming;
mod far;
mod guest;
mod keys;
mod news;
mod pour;
mod shine;
mod welcome;
mod zones;

const SCREEN: (i32, i32) = (1400, 800);
/// Where the pointer holds a widget.
const HAND: f32 = 340.0;
/// How much of the bottom of the screen is filmed.
const TALL: i32 = 72;

pub struct Frame {
    /// Since the first one.
    pub ms: f32,
    pub px: Vec<u8>,
}
impl Frame {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * SCREEN.0 as usize + x) * 4;
        self.px[i..i + 4].try_into().unwrap()
    }
    /// Middle and width of what has this colour, by the first and the last column it is in: something may lie over a part of it.
    fn find(&self, c: Color, tolerance: f32) -> Option<(f32, f32)> {
        let want = [c.b, c.g, c.r].map(|v| v * 255.0);
        // An app seen through the edge of something that is carried over it can have the colour of the cover as well, for as
        // long as a frame: only what hangs together is one thing, and the largest is the one that is meant.
        const APART: f32 = 16.0;
        let mut all: Vec<(usize, f32, f32)> = vec![];
        for x in 0..SCREEN.0 as usize {
            let is = |p: [u8; 4]| (0..3).all(|i| (p[i] as f32 - want[i]).abs() < tolerance);
            // The wave has the colour of the cover, but is not as tall.
            if (0..TALL as usize).filter(|y| is(self.at(x, *y))).count() >= 18 {
                let x = x as f32;
                match all.last_mut().filter(|a| x - a.2 < APART) {
                    Some(a) => (a.0, a.2) = (a.0 + 1, x + 1.0),
                    None => all.push((1, x, x + 1.0)),
                }
            }
        }
        all.into_iter().filter(|a| a.0 > 3).max_by_key(|a| a.0).map(|(_, min, max)| ((min + max) / 2.0, max - min))
    }
    /// The edges of the dock, in its middle row.
    fn edges(&self) -> (f32, f32) {
        let y = TALL as usize - 30;
        let solid = |x: &usize| self.at(*x, y)[3] > 250;
        let l = (0..SCREEN.0 as usize).find(solid).unwrap_or(0);
        let r = (0..SCREEN.0 as usize).rev().find(solid).unwrap_or(0);
        let part = |x: usize| if x < SCREEN.0 as usize { self.at(x, y)[3] as f32 / 255.0 } else { 0.0 };
        (l as f32 - part(l.wrapping_sub(1)) * 0.0, r as f32 + 1.0)
    }
}

/// Takes pictures of a visual that is in no window.
pub struct Camera {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    d3d: ID3D11Device,
    size: (usize, usize),
    /// When the first frame was made. The clock runs since the PC was started: after some days, an `f32` of it knows only every eighth
    /// millisecond or so.
    since: Cell<Option<i64>>,
    _stage: ContainerVisual,
}
struct Set {
    o: Overlay,
    st: State,
    camera: Camera,
    motion: Motion,
}
/// Changes to what the bar shows, and how many milliseconds after the last one.
type Cue = (u64, u32, Box<dyn Fn(&mut State)>);

fn color(i: usize) -> Color {
    [0xff2020, 0x20ff20, 0x3060ff, 0xffff20, 0xff20ff, 0x20ffff, 0xff9020, 0x9020ff][i % 8].pipe(rgb)
}
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl Pipe for u32 {}
fn plain(c: Color) -> Rc<Bitmap> {
    let p = [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8);
    Bitmap::new(8, 8, p.repeat(64))
}
fn song(st: &mut State, title: &str, artist: &str, c: Option<u32>) {
    let cover = c.map(|c| {
        let c = rgb(c);
        let p = [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8);
        Arc::new(Pixels { w: 8, h: 8, bgra: p.repeat(64) })
    });
    st.cover = cover.clone().map(|p| (p.clone(), Bitmap::new(8, 8, p.bgra.clone()), Some(rgb(c.unwrap()))));
    let t = st.track.as_mut().unwrap();
    (t.title, t.artist, t.cover, t.at) = (title.into(), artist.into(), cover, Instant::now());
}
/// The bar as in the picture: some apps, a song, and neighbours.
fn scene() -> State {
    let mut st = crate::render::demo(true, None, Some(rgb(0x7fb0ff)));
    // Nothing goes on beside the clock.
    crate::render::pick(&mut st, "dock-music").unwrap();
    st.cfg.bar.order = vec![Island::Memory, Island::Apps, Island::Music, Island::Github, Island::Status];
    st.code = None;
    let ids: Vec<String> = (0..8).map(|i| format!("app{i}")).collect();
    st.tasks = ids.iter().enumerate().map(|(i, id)| Task { id: id.clone(), windows: vec![9000 + i as isize], pinned: false }).collect();
    st.active = 9000;
    for (i, id) in ids.iter().enumerate() {
        st.icons.borrow_mut().insert(id.clone(), Some(plain(color(i))));
    }
    song(&mut st, "Northern Lights", "The Quiet Hours", Some(0xc84060));
    st
}

/// What was changed goes to the compositor between messages.
fn pump() {
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
impl Camera {
    pub fn new(stage: ContainerVisual) -> Result<Camera> {
        unsafe {
            // As in a window: soft edges.
            stage.SetBorderMode(CompositionBorderMode::Soft)?;
            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let d3d = d3d.unwrap();
            let dev: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&d3d.cast::<IDXGIDevice>()?)?.cast()?;
            let item = GraphicsCaptureItem::CreateFromVisual(&stage)?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 4, size)?;
            let session = pool.CreateCaptureSession(&item)?;
            session.StartCapture()?;
            Ok(Camera { session, pool, d3d, size: (size.Width as usize, size.Height as usize), since: Cell::new(None), _stage: stage })
        }
    }
    fn read(&self, f: &Direct3D11CaptureFrame) -> Result<Frame> {
        unsafe {
            let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            (d.Usage, d.BindFlags, d.CPUAccessFlags, d.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
            let mut copy = None;
            self.d3d.CreateTexture2D(&d, None, Some(&mut copy))?;
            let copy = copy.unwrap();
            let dc = self.d3d.GetImmediateContext()?;
            dc.CopyResource(&copy, &tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            dc.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut px = vec![];
            for y in 0..self.size.1 {
                px.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), self.size.0 * 4));
            }
            dc.Unmap(&copy, 0);
            let t = f.SystemRelativeTime()?.Duration;
            let since = self.since.get().unwrap_or(t);
            self.since.set(Some(since));
            Ok(Frame { ms: (t - since) as f32 / 1e4, px })
        }
    }
    /// Let some of them run and count the frames.
    pub fn watch(all: &[&Camera], time: u64) -> Result<usize> {
        let (until, mut n) = (Instant::now() + Duration::from_millis(time), 0);
        while Instant::now() < until {
            pump();
            for c in all {
                while let Ok(f) = c.pool.TryGetNextFrame() {
                    f.Close()?;
                    n += 1;
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(n)
    }
    /// What the clock of the frames says now, if there was one.
    pub fn now(&self) -> Option<f32> {
        let (mut t, mut second) = (0, 1);
        unsafe {
            let _ = windows::Win32::System::Performance::QueryPerformanceCounter(&mut t);
            let _ = windows::Win32::System::Performance::QueryPerformanceFrequency(&mut second);
        }
        Some(((t as f64 / second as f64 * 1e7) - self.since.get()? as f64) as f32 / 1e4)
    }
    /// Run for a while and keep every frame; there is none while nothing moves.
    pub fn roll(&self, time: u64, frames: &mut Vec<Frame>, mut tick: impl FnMut()) -> Result<()> {
        let end = Instant::now() + Duration::from_millis(time);
        while Instant::now() < end {
            pump();
            tick();
            while let Ok(f) = self.pool.TryGetNextFrame() {
                frames.push(self.read(&f)?);
                let _ = f.Close();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
impl Set {
    fn new(st: State) -> Result<Set> {
        Set::close(st, 1.0)
    }
    /// On a screen where everything is `k` times as large, so there is less room. The frames are higher then.
    fn close(st: State, k: f32) -> Result<Set> {
        Set::high(st, k, TALL)
    }
    /// With more of what is above the bar.
    fn high(st: State, k: f32, tall: i32) -> Result<Set> {
        let tall = (tall as f32 * k).floor();
        Set::part(st, k, SCREEN, rect(0.0, SCREEN.1 as f32 - tall, SCREEN.0 as f32, tall))
    }
    /// Only this part of such a screen, in pixels.
    fn part(st: State, k: f32, screen: (i32, i32), r: Rect) -> Result<Set> {
        let gfx = Gfx::new()?;
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: screen.0, h: screen.1, scale: k, primary: true };
        let (o, root) = Overlay::offstage(&gfx, &st, &m)?;
        let stage = gfx.compositor.CreateContainerVisual()?;
        stage.SetSize(Vector2 { X: r.w, Y: r.h })?;
        stage.SetClip(&gfx.compositor.CreateInsetClip()?)?;
        root.SetOffset(Vector3 { X: -r.x, Y: -r.y, Z: 0.0 })?;
        stage.Children()?.InsertAtTop(&root)?;
        Ok(Set { o, st, camera: Camera::new(stage)?, motion: Motion::default() })
    }
    fn roll(&mut self, time: u64, film: &mut Vec<Frame>) -> Result<()> {
        let o = &mut self.o;
        self.camera.roll(time, film, || {
            let _ = o.tick(Instant::now());
        })
    }
    fn play(&mut self, cues: &[Cue]) -> Result<Vec<Frame>> {
        let motion = self.motion;
        let shown = |o: &Overlay, st: &State| Shown {
            held: st.held.map(|i| (i, HAND)),
            // Over the second app.
            tip: st.level.as_ref().filter(|l| !l.over).and_then(|_| o.island(Island::Apps)).map(|r| Panel { what: What::Level, monitor: 1, from: rect(r.x + 48.0, r.y, 40.0, r.h) }),
            ..Default::default()
        };
        self.o.refresh(&self.st, motion, &shown(&self.o, &self.st), topic::ALL)?;
        let mut film = vec![];
        self.roll(1000, &mut film)?;
        // Nothing is drawn while nothing moves: the last one is what there was before.
        film.drain(..film.len().saturating_sub(1));
        for (after, dirty, f) in cues {
            self.roll(*after, &mut film)?;
            f(&mut self.st);
            self.o.refresh(&self.st, motion, &shown(&self.o, &self.st), *dirty)?;
            self.o.speaks(&self.st, motion)?;
            self.o.loud(&self.st, motion)?;
        }
        self.roll(900, &mut film)?;
        let t = film.get(1).map_or(0.0, |f| f.ms);
        film.iter_mut().for_each(|f| f.ms -= t);
        Ok(film)
    }
}

/// Every `step`-th frame below the one before, on a grey ground.
fn strip(name: &str, film: &[Frame], step: usize, many: usize) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let list: Vec<_> = film.iter().step_by(step).take(many).collect();
    let mut bgra = vec![];
    for f in &list {
        for p in f.px.chunks(4) {
            let k = 1.0 - p[3] as f32 / 255.0;
            bgra.extend([p[0] as f32 + 150.0 * k, p[1] as f32 + 140.0 * k, p[2] as f32 + 130.0 * k].map(|v| v.min(255.0) as u8));
            bgra.push(255);
        }
    }
    let p = Pixels { w: SCREEN.0 as u32, h: list.iter().map(|f| f.px.len() / 4 / SCREEN.0 as usize).sum::<usize>() as u32, bgra };
    smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), &p).unwrap();
}
/// The part `r` of these frames, twice as large, in columns.
fn sheet(name: &str, film: &[&Frame], r: Rect, cols: usize) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let (w, h, gap) = (r.w as usize * 2, r.h as usize * 2, 8);
    let (all_w, all_h) = (cols * (w + gap), film.len().div_ceil(cols) * (h + gap));
    let mut bgra = [150u8, 140, 130, 255].repeat(all_w * all_h);
    for (n, f) in film.iter().enumerate() {
        // Down first.
        let (ox, oy) = (n / film.len().div_ceil(cols) * (w + gap), n % film.len().div_ceil(cols) * (h + gap));
        for y in 0..h {
            for x in 0..w {
                let (p, to) = (f.at(r.x as usize + x / 2, r.y as usize + y / 2), ((oy + y) * all_w + ox + x) * 4);
                let k = 1.0 - p[3] as f32 / 255.0;
                (0..3).for_each(|i| bgra[to + i] = (p[i] as f32 + bgra[to + i] as f32 * k).min(255.0) as u8);
            }
        }
    }
    smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), &Pixels { w: all_w as u32, h: all_h as u32, bgra }).unwrap();
}
fn table(name: &str, film: &[Frame], cols: &[(&str, Color)]) {
    let mut out = String::from("ms\tleft\tright");
    cols.iter().for_each(|c| write!(out, "\t{}\tw", c.0).unwrap());
    let mut was = None;
    for f in film {
        let (l, r) = f.edges();
        let now = (l, r, cols.iter().map(|c| f.find(c.1, 40.0)).collect::<Vec<_>>());
        if was.as_ref() == Some(&now) {
            continue;
        }
        was = Some(now);
        write!(out, "\n{:.0}\t{l}\t{r}", f.ms).unwrap();
        for (_, c) in cols {
            match f.find(*c, 40.0) {
                Some((x, w)) => write!(out, "\t{x:.1}\t{w}").unwrap(),
                None => out += "\t-\t-",
            }
        }
    }
    println!("== {name}, {} frames\n{out}", film.len());
}

fn close(s: &mut Set) -> Result<Vec<Frame>> {
    s.play(&[(30, topic::APPS, Box::new(|st| drop(st.tasks.remove(3))))])
}
fn apps() -> Vec<(&'static str, Color)> {
    (0..6).map(|i| (["a0", "a1", "a2", "a3", "a4", "a5"][i], color(i))).chain([("cover", rgb(0xc84060))]).collect()
}
const LONG: (&str, &str) = ("RIEN D'EXCEPTIONNEL - A COLORS SHOW", "La Fève");

pub fn on_stage() {
    unsafe {
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        // It lives as long as the thread.
        std::mem::forget(
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap(),
        );
        // Another test may have done so.
        let _ = crate::win::register();
    }
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn apps_come_and_go() {
    on_stage();
    let cut = |st: &mut State, id: &str| st.tasks.retain(|t| t.id != id);
    let film = close(&mut Set::new(scene()).unwrap()).unwrap();
    show("close", &film, &apps());
    one_movement("close", &film, &apps());

    // Three in a row, each while the others are still on their way, and then one comes back.
    let cues: Vec<Cue> = vec![(30, topic::APPS, Box::new(move |st| cut(st, "app3"))), (90, topic::APPS, Box::new(move |st| cut(st, "app6"))), (90, topic::APPS, Box::new(move |st| cut(st, "app1")))];
    let film = Set::new(scene()).unwrap().play(&cues).unwrap();
    show("three", &film, &apps());
    one_movement("three", &film, &apps());

    let film = Set::new(scene()).unwrap().play(&[(30, topic::APPS, Box::new(|st| st.tasks.insert(4, Task { id: "app9".into(), windows: vec![77], pinned: false })))]).unwrap();
    show("open", &film, &apps());
    one_movement("open", &film, &apps());

    // The pointer rests on the icon that goes, and the icons around it are larger.
    let mut set = Set::new(scene()).unwrap();
    set.o.magnify(Some(424.0), Motion::default());
    let film = close(&mut set).unwrap();
    show("under the pointer", &film, &apps());
    one_movement("under the pointer", &film, &apps());
}
/// Every second frame on which something happens.
fn moving(film: &[Frame]) -> Vec<&Frame> {
    film.windows(2).filter(|w| w[0].px != w[1].px).map(|w| &w[1]).step_by(2).take(28).collect()
}
/// What goes on beside the clock comes, changes places and leaves, and the bar makes room for it in one movement.
#[test]
#[ignore = "needs a desktop; writes films"]
fn what_goes_on() {
    on_stage();
    // The apps have the same colours on both sides, so these are enough.
    let row = [("a0", color(0)), ("a7", color(7)), ("cover", rgb(0xc84060))];
    let timer = |st: &mut State| st.timer = Some(Timer::new(1500, Duration::from_secs(1112), true, st.now));
    let code = |st: &mut State| {
        st.code = Some(Code { digits: "482913".into(), from: "GitHub".into(), copied: false, by_itself: false, until: Instant::now() + Duration::from_secs(60), mail: false, way: None })
    };
    let message = |st: &mut State| {
        let note = st.notes[0].clone();
        st.seen.remove(&note.id);
        st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
    };
    let cue = |ms: u64, f: &dyn Fn(&mut State)| -> Cue {
        // The state as it will be is not known here, so what is done is put together from the three above.
        let mut probe = scene();
        f(&mut probe);
        let (t, k, m, seen) = (probe.timer, probe.code, probe.toast, probe.seen);
        (ms, topic::PILL | topic::TIMER | topic::NOTES, Box::new(move |st: &mut State| (st.timer, st.code, st.toast, st.seen) = (t.clone(), k.clone(), m.clone(), seen.clone())))
    };
    let run = |name: &str, cues: &[Cue]| {
        let mut set = Set::new(scene()).unwrap();
        let film = set.play(cues).unwrap();
        show(name, &film, &row);
        // Around the clock.
        let some = moving(&film);
        sheet(&format!("{name} close"), &some, rect(780.0, 0.0, 540.0, TALL as f32), 2);
        film
    };
    let still = |name: &str, film: &[Frame]| {
        let (a, b) = (film.first().unwrap().edges(), film.last().unwrap().edges());
        assert_eq!(a, b, "{name}: the bar is as before");
    };
    let f = run("a chip comes", &[cue(30, &timer)]);
    let way = (f.last().unwrap().edges().0 - f[0].edges().0).abs();
    one_movement("a chip comes", &f, &row);
    let f = run("a chip comes and goes", &[cue(30, &timer), cue(900, &|_| ())]);
    one_movement("a chip comes and goes", &f, &row);
    still("a chip comes and goes", &f);
    // It goes while it is still coming.
    let f = run("a chip turns back", &[cue(30, &timer), cue(90, &|_| ())]);
    moves("a chip turns back", &f, &row, true, way);
    still("a chip turns back", &f);
    let both = |st: &mut State| {
        timer(st);
        code(st);
    };
    one_movement("two chips", &run("two chips", &[cue(30, &timer), cue(700, &both), cue(700, &timer)]), &row);
    one_movement("a chip for another", &run("a chip for another", &[cue(30, &code), cue(700, &timer)]), &row);
    let told = |st: &mut State| {
        message(st);
        st.toast = None;
    };
    let f = run("a message becomes a number", &[cue(30, &message), cue(900, &told), cue(700, &|_| ())]);
    one_movement("a message becomes a number", &f, &row);
    still("a message becomes a number", &f);
}
/// A session on the bar: it comes, runs, is pointed at, rests, goes on and is over. The bar is as wide all the while it is there,
/// and what is painted once a second is what all of it painted again would be.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_session() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let mut st = scene();
    st.tasks.truncate(4);
    st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::Status];
    let mut s = Set::close(st, 1.5).unwrap();
    let (motion, shown) = (s.motion, Shown::default());
    s.o.refresh(&s.st, motion, &shown, topic::ALL).unwrap();
    let mut film = vec![];
    s.roll(1000, &mut film).unwrap();
    film.drain(..film.len().saturating_sub(1));
    // As the program does it: every time a second is over.
    let run = |s: &mut Set, film: &mut Vec<Frame>, ms: u64| {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as u64;
            let next = s.st.timer.as_ref().filter(|t| t.paused.is_none()).map_or(u64::MAX, |t| t.left().subsec_millis() as u64 + 2);
            s.roll(left.min(next), film).unwrap();
            if next >= left {
                return;
            }
            s.o.second(&s.st, motion, &shown).unwrap();
        }
    };
    let slot = Slot::Bar(Island::Status);
    let point = |s: &mut Set, at: Option<Place>| {
        s.st.on_timer = at.map(|_| 1);
        s.o.refresh(&s.st, motion, &shown, topic::PILL).unwrap();
        s.o.with(&s.st, motion, slot, |cx, f| f.page.hover(cx, at)).unwrap().unwrap();
    };
    let wide = |s: &Set| s.o.island(Island::Status).unwrap().w;
    run(&mut s, &mut film, 500);
    let rest = wide(&s);
    s.st.timer = Some(Timer::new(1500, Duration::from_millis(1_112_400), true, s.st.now));
    s.o.refresh(&s.st, motion, &shown, topic::TIMER).unwrap();
    run(&mut s, &mut film, 1500);
    let with = wide(&s);
    assert!(with > rest + 150.0, "{with} after {rest}");
    // Nothing is left over from the digits before, and nothing beside them has gone.
    let one = film.len();
    s.o.refresh(&s.st, motion, &shown, topic::TIMER).unwrap();
    s.roll(300, &mut film).unwrap();
    let (a, b) = (&film[one - 1], film.last().unwrap());
    let far = a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(far <= 2, "all of it painted again looks different: {far}");
    run(&mut s, &mut film, 700);
    let chip = s.o.surface(slot).unwrap().page.out.spots.iter().position(|s| s.chip.is_some()).unwrap();
    for (at, ms) in [(Some(chip), 900), (Some(chip + 1), 500)] {
        point(&mut s, at.map(Place::Chrome));
        run(&mut s, &mut film, ms);
        assert_eq!(wide(&s), with, "pointed at");
    }
    for ms in [900, 700] {
        let now = s.st.now;
        s.st.timer.as_mut().unwrap().pause(now);
        s.o.refresh(&s.st, motion, &shown, topic::TIMER).unwrap();
        run(&mut s, &mut film, ms);
        assert_eq!(wide(&s), with, "it rests, or goes on");
    }
    point(&mut s, None);
    run(&mut s, &mut film, 1200);
    assert_eq!(wide(&s), with, "left alone");
    s.st.timer = None;
    let mut note = s.st.notes[0].clone();
    (note.id, note.app, note.aumid, note.title, note.body, note.face) =
        (0, smooth_core::NAME.into(), String::new(), smooth_core::i18n::tr("Focus is over").into(), smooth_core::i18n::exact(1500), None);
    s.st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
    s.o.refresh(&s.st, motion, &shown, topic::TIMER | topic::NOTES).unwrap();
    run(&mut s, &mut film, 1500);
    s.st.toast = None;
    s.o.refresh(&s.st, motion, &shown, topic::NOTES).unwrap();
    run(&mut s, &mut film, 1000);
    // For `pictures.mjs`.
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let begin = film.get(1).map_or(0.0, |f| f.ms) - 400.0;
    let (w, h) = s.camera.size;
    let mut all = [w as u32, h as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for (i, f) in film.iter().enumerate() {
        all.extend(if i == 0 { 0.0 } else { f.ms - begin }.to_le_bytes());
        all.extend(&f.px);
    }
    let path = std::path::Path::new(&dir).join("session");
    std::fs::write(path.with_extension("raw"), all).unwrap();
    std::fs::write(path.with_extension("json"), "{\"light\":false,\"ground\":[58,62,84],\"taskbar\":[[0,0]],\"room\":[[0,0]]}").unwrap();
}
/// A call in Discord: it comes, is muted and unmuted, cannot be asked for a while, and is over. The bar makes room in one
/// movement, and none of its states moves anything.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_call() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let row = [("a0", color(0)), ("a3", color(3)), ("cover", rgb(0xc84060))];
    let small = || {
        let mut st = scene();
        st.tasks.truncate(4);
        st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::Discord, Island::Status];
        st.cfg.bar.sizes.insert(Island::Discord, Width::Wide);
        st
    };
    let cue = |ms: u64, kind: &'static str| -> Cue { (ms, topic::PLAYERS, Box::new(move |st: &mut State| crate::render::call(st, kind, 0))) };
    let film = Set::new(small()).unwrap().play(&[cue(30, "on")]).unwrap();
    assert!(film.last().unwrap().edges().0 < film[0].edges().0 - 40.0, "it has come");
    one_movement("a call comes", &film, &row);
    let film = Set::new(small()).unwrap().play(&[cue(30, "on"), cue(900, "none")]).unwrap();
    assert_eq!(film[0].edges(), film.last().unwrap().edges());
    one_movement("a call comes and goes", &film, &row);

    let mut s = Set::close(small(), 1.5).unwrap();
    let film = s.play(&[cue(500, "waiting"), cue(400, "on"), cue(1600, "muted"), cue(1500, "deafened"), cue(1500, "on"), cue(1300, "old"), cue(1300, "on"), cue(1000, "none")]).unwrap();
    raw("call", &s, &film);
}
/// A mail comes in and is read, and one with a code: the widget and the bar make room in one movement, and "Copied" moves nothing.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_mail() {
    use smooth_core::letter::Head;
    use smooth_core::mail::Action;
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    const BOX: &str = "camille.delacroix@gmail.com";
    let row = [("a0", color(0)), ("a3", color(3)), ("cover", rgb(0xc84060))];
    let bar = |size: &str| {
        let mut st = scene();
        let track = st.track.take();
        crate::render::pick(&mut st, &format!("mailbar-{size}")).unwrap();
        st.track = track;
        st.tasks.truncate(4);
        st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::Mail, Island::Status];
        st
    };
    let mail = |ms: u64, uid: u32, name: &'static str, subject: &'static str| -> Cue {
        (
            ms,
            topic::VIEW,
            Box::new(move |st: &mut State| {
                let head = Head { uid, name: name.into(), address: "x@exemple.fr".into(), subject: subject.into(), at: smooth_platform::util::now() + uid as i64, seen: false, ..Default::default() };
                st.post.hear(BOX, Action::New(head));
            }),
        )
    };
    let read = |ms: u64, uid: u32| -> Cue { (ms, topic::VIEW, Box::new(move |st: &mut State| st.post.hear(BOX, Action::Seen(uid, true)))) };
    let code = |ms: u64, copied: Option<bool>| -> Cue {
        (
            ms,
            topic::VIEW | topic::PILL,
            Box::new(move |st: &mut State| {
                st.code = copied.map(|copied| Code { digits: "482913".into(), from: "Mail".into(), copied, by_itself: false, until: Instant::now() + Duration::from_secs(60), mail: true, way: None });
            }),
        )
    };
    let link = |ms: u64, opened: Option<bool>| -> Cue {
        let way = crate::render::sample_link(false, false);
        (ms, topic::VIEW | topic::PILL, Box::new(move |st: &mut State| st.code = opened.map(|copied| Code { copied, until: Instant::now() + Duration::from_secs(60), ..way.clone() })))
    };
    for size in ["compact", "wide"] {
        let film = Set::new(bar(size)).unwrap().play(&[link(30, Some(false)), link(900, Some(true)), link(1300, None)]).unwrap();
        one_movement(&format!("a link by mail, {size}"), &film, &row);
        assert_eq!(film[0].edges(), film.last().unwrap().edges(), "the bar is as before");
        let film = Set::new(bar(size)).unwrap().play(&[mail(30, 900, "Marie-Christine de La Rochefoucauld", "Compte rendu de la réunion")]).unwrap();
        one_movement(&format!("a mail comes, {size}"), &film, &row);
        let film = Set::new(bar(size)).unwrap().play(&[code(30, Some(false)), code(900, Some(true)), code(1300, None)]).unwrap();
        one_movement(&format!("a code by mail, {size}"), &film, &row);
        assert_eq!(film[0].edges(), film.last().unwrap().edges(), "the bar is as before");
    }
    let mut s = Set::close(bar("wide"), 1.5).unwrap();
    let film = s
        .play(&[
            mail(500, 900, "Zoé Lambert", "On se voit à 18 h ?"),
            read(1600, 900),
            mail(1200, 901, "GitHub", "Votre code de connexion"),
            code(60, Some(false)),
            code(1600, Some(true)),
            code(1500, None),
        ])
        .unwrap();
    raw("mail-widget", &s, &film);
    drop(s);
    let mut s = Set::close(bar("wide"), 1.5).unwrap();
    // It comes, the pointer rests on it, a click, and it goes.
    let (motion, shown) = (s.motion, Shown::default());
    let mut film = vec![];
    s.o.refresh(&s.st, motion, &shown, topic::ALL).unwrap();
    s.roll(1000, &mut film).unwrap();
    film.drain(..film.len().saturating_sub(1));
    let point = |s: &mut Set, on: bool| {
        let slot = Slot::Bar(Island::Mail);
        let chip = s.o.surface(slot).unwrap().page.out.spots.iter().position(|s| s.chip.is_some()).filter(|_| on);
        s.o.with(&s.st, motion, slot, |cx, f| f.page.hover(cx, chip.map(Place::Chrome))).unwrap().unwrap();
    };
    for (cue, at) in [
        (mail(400, 902, "Acme", "Connexion à Acme"), None),
        (link(60, Some(false)), None),
        (link(1500, Some(false)), Some(true)),
        (link(1100, Some(true)), None),
        (link(1400, Some(true)), Some(false)),
        (link(400, None), None),
    ] {
        s.roll(cue.0, &mut film).unwrap();
        cue.2(&mut s.st);
        s.o.refresh(&s.st, motion, &shown, cue.1).unwrap();
        if let Some(on) = at {
            point(&mut s, on);
        }
    }
    s.roll(900, &mut film).unwrap();
    let t = film.get(1).map_or(0.0, |f| f.ms);
    film.iter_mut().for_each(|f| f.ms -= t);
    raw("mail-link", &s, &film);
}
/// A bar with a call in it, whose panel can be opened.
fn calling(islands: bool) -> State {
    let mut st = scene();
    st.tasks.truncate(4);
    if islands {
        st.cfg.bar.style = smooth_core::config::BarStyle::Islands;
    }
    st.cfg.bar.order = vec![Island::Apps, Island::Discord, Island::Status];
    st.cfg.bar.sizes.insert(Island::Discord, Width::Wide);
    crate::render::call(&mut st, "on", 12);
    crate::render::company(&mut st, 3);
    crate::render::devices(&mut st, false);
    st.levels = [0; 2];
    st
}
fn with_panel(s: &mut Set, open: bool, dirty: u32) {
    let what = crate::state::What::Widget(Island::Discord);
    let from = s.o.island(Island::Discord).unwrap_or_default();
    let panel = open.then_some(crate::overlay::Panel { what, monitor: 1, from });
    s.o.refresh(&s.st, s.motion, &Shown { panel, ..Default::default() }, dirty).unwrap();
}
/// The panel of a call grows out of the widget, both ends talk, the microphone goes off and on, another device is taken, and it
/// closes. In the dock and with separate blocks.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_call_opens() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let (k, screen) = (1.5, (2100, 1320));
    for (name, islands) in [("panel", false), ("panel-islands", true)] {
        let place = {
            let mut s = Set::part(calling(islands), k, screen, rect(0.0, 0.0, 64.0, 64.0)).unwrap();
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
            s.o.island(Island::Discord).unwrap()
        };
        let (w, h) = (460.0 * k, screen.1 as f32);
        let r = rect(((place.x + place.w / 2.0) * k - w / 2.0).round(), 0.0, w, h);
        let mut s = Set::part(calling(islands), k, screen, r).unwrap();
        let mut film = vec![];
        with_panel(&mut s, false, topic::ALL);
        s.roll(700, &mut film).unwrap();
        film.drain(..film.len().saturating_sub(1));
        with_panel(&mut s, true, topic::VIEW);
        s.roll(700, &mut film).unwrap();
        if !islands {
            // Somebody says a few words, and then we do.
            speak(&mut s, &mut film, 1.6, |t| [0.0, talk(t)]);
            speak(&mut s, &mut film, 1.6, |t| [talk(t), 0.0]);
            speak(&mut s, &mut film, 0.8, |_| [0.0; 2]);
            for kind in ["muted", "on"] {
                crate::render::call(&mut s.st, kind, 12);
                with_panel(&mut s, true, topic::PLAYERS);
                s.roll(450, &mut film).unwrap();
            }
            // The microphones open, another one is taken, and the list folds; then the outputs, and from there the microphones.
            let lists = crate::views::company::LISTS;
            for (open, chosen, time) in [(Some(0), None, 500), (Some(0), Some("1"), 650), (None, None, 500), (Some(1), None, 500), (Some(0), None, 500), (None, None, 500)] {
                s.st.unfolded = open.map(|n: usize| lists[n]).into_iter().collect();
                if let Some(id) = chosen {
                    s.st.line.as_mut().unwrap()[0].chosen = id.into();
                }
                println!("{open:?} {chosen:?} at {:.0} ms", film.last().unwrap().ms - film[1].ms);
                with_panel(&mut s, true, topic::VIEW | topic::PLAYERS);
                s.roll(time, &mut film).unwrap();
            }
        }
        with_panel(&mut s, false, topic::VIEW);
        s.roll(700, &mut film).unwrap();
        let t = film.get(1).map_or(0.0, |f| f.ms);
        film.iter_mut().for_each(|f| f.ms -= t);
        raw(name, &s, &film);
    }
}
/// What the levels and the seconds of the open panel cost.
#[test]
#[ignore = "needs a desktop; measures"]
fn a_call_is_heard() {
    use smooth_compose::tally::{self, What};
    on_stage();
    let mut s = Set::new(calling(false)).unwrap();
    with_panel(&mut s, false, topic::ALL);
    s.roll(300, &mut vec![]).unwrap();
    with_panel(&mut s, true, topic::VIEW);
    s.roll(700, &mut vec![]).unwrap();
    let was = tally::sums();
    let (mut spent, mut worst) = (Duration::ZERO, Duration::ZERO);
    const TIMES: usize = 600;
    for n in 0..TIMES {
        s.st.levels = [(n * 7 % 31) as u8, (n * 11 % 31) as u8];
        let begin = Instant::now();
        s.o.hears(&s.st, s.motion).unwrap();
        let took = begin.elapsed();
        (spent, worst) = (spent + took, worst.max(took));
        std::thread::sleep(Duration::from_millis(5));
    }
    let now = tally::sums();
    for w in [What::Paint, What::Surface, What::Refresh] {
        assert_eq!(now[w as usize], was[w as usize], "something was painted");
    }
    let begin = Instant::now();
    for _ in 0..20 {
        s.o.second(&s.st, s.motion, &Shown::default()).unwrap();
    }
    let (second, then) = (begin.elapsed() / 20, tally::sums());
    let of = |w: What| (then[w as usize] - now[w as usize]) / 20;
    println!("{TIMES} levels of both ends: {spent:?} in all, {worst:?} at most, nothing painted; a second: {second:?}, {} painted, {} pixels", of(What::Paint), of(What::Pixels));
    assert_eq!(of(What::Refresh), 0);
}
/// The peak that would be read of somebody who talks, at a time in seconds: syllables, words, and a breath between two sentences.
fn talk(t: f32) -> f32 {
    let (sentence, syllable) = ((t / 3.1).fract(), (t * 4.7).fract());
    let word = 0.55 + 0.45 * (t * 5.3).sin() * (t * 1.7).cos();
    if sentence > 0.8 {
        0.0004
    } else {
        0.32 * word * (0.12 + 0.88 * (syllable * std::f32::consts::PI).sin())
    }
}
/// Both ends talk for some seconds: `at` says which peaks would be read.
fn speak(s: &mut Set, film: &mut Vec<Frame>, secs: f32, at: impl Fn(f32) -> [f32; 2]) {
    use smooth_platform::line::LOOK;
    let mut needles = [smooth_core::line::Needle::default(); 2];
    let step = LOOK.as_secs_f32();
    // They have listened before.
    needles.iter_mut().for_each(|n| _ = n.look(0.0004, 0.0));
    for n in 0..(secs / step) as usize {
        let peaks = at(n as f32 * step);
        let levels = std::array::from_fn(|i| needles[i].look(peaks[i], step * 1000.0));
        if std::mem::replace(&mut s.st.levels, levels) != levels {
            s.o.hears(&s.st, s.motion).unwrap();
        }
        s.roll(LOOK.as_millis() as u64, film).unwrap();
    }
}
/// The line in the panel of a call: silence, we talk, the others, both, a whisper, a laugh, muted, deafened, and silence. In dark and
/// in light, and as large as on a screen without scaling, and without the
/// animations of Windows: `SMOOTH_FILM_LIGHT`, `SMOOTH_FILM_SCALE`, `SMOOTH_FILM_STILL`.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_voice() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let light = std::env::var_os("SMOOTH_FILM_LIGHT").is_some();
    let k: f32 = std::env::var("SMOOTH_FILM_SCALE").ok().and_then(|k| k.parse().ok()).unwrap_or(1.5);
    let mut st = calling(false);
    if light {
        st.pal = crate::render::demo(false, None, Some(rgb(0x7fb0ff))).pal;
    }
    let screen = ((1400.0 * k) as i32, (880.0 * k) as i32);
    let mut s = Set::part(st, k, screen, rect((470.0 * k).round(), (300.0 * k).round(), (460.0 * k).round(), (580.0 * k).round())).unwrap();
    s.motion.reduced = std::env::var_os("SMOOTH_FILM_STILL").is_some();
    with_panel(&mut s, false, topic::ALL);
    with_panel(&mut s, true, topic::VIEW);
    let mut film = vec![];
    s.roll(900, &mut film).unwrap();
    film.drain(..film.len().saturating_sub(1));
    let part = |s: &mut Set, film: &mut Vec<Frame>, name: &str, secs: f32, at: &dyn Fn(f32) -> [f32; 2]| {
        println!("{name} from {:.0} ms", film.last().unwrap().ms - film[0].ms);
        speak(s, film, secs, at);
    };
    part(&mut s, &mut film, "we", 2.6, &|t| [talk(t), 0.0]);
    part(&mut s, &mut film, "they", 2.6, &|t| [0.0, talk(t + 0.4)]);
    part(&mut s, &mut film, "both", 2.0, &|t| [talk(t), talk(t + 0.7)]);
    part(&mut s, &mut film, "whisper", 1.6, &|t| [talk(t) * 0.09, 0.0]);
    part(&mut s, &mut film, "laugh", 1.4, &|t| [0.0, if (t * 6.0).fract() < 0.6 { 0.7 } else { 0.05 }]);
    for (kind, name) in [("muted", "muted"), ("deafened", "deafened"), ("on", "on again")] {
        crate::render::call(&mut s.st, kind, 12);
        with_panel(&mut s, true, topic::PLAYERS);
        part(&mut s, &mut film, name, 1.3, &|t| [talk(t), talk(t + 0.7)]);
    }
    part(&mut s, &mut film, "silence", 1.6, &|_| [0.0; 2]);
    let t = film[1].ms;
    film.iter_mut().for_each(|f| f.ms -= t);
    raw(&format!("voice{}{}-{}", if light { "-light" } else { "" }, if s.motion.reduced { "-still" } else { "" }, (k * 100.0) as u32), &s, &film);
}
/// What both ends cost while they talk and while nobody does, in turns, for whoever reads the counters of the compositor meanwhile.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_voice_costs() {
    use smooth_core::line::Needle;
    use smooth_platform::line::LOOK;
    on_stage();
    let r = rect(700.0, 200.0, 700.0, 520.0);
    let mut s = Set::part(calling(false), 1.5, (2100, 1320), rect(700.0, 600.0, r.w, 720.0)).unwrap();
    with_panel(&mut s, false, topic::ALL);
    with_panel(&mut s, true, topic::VIEW);
    s.roll(1500, &mut vec![]).unwrap();
    let ms = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    for round in 0..4 {
        for both in [true, false] {
            let (mut needles, mut frames, mut told, mut spent, from) = ([Needle::default(); 2], 0, 0, 0.0, ms());
            for n in 0..120 {
                let t = n as f32 * LOOK.as_secs_f32();
                let level = [0.0, 1.3].map(|o| if both { talk(t + o) } else { 0.0 });
                let level = std::array::from_fn(|i| needles[i].look(level[i], LOOK.as_secs_f32() * 1000.0));
                if std::mem::replace(&mut s.st.levels, level) != level {
                    let was = crate::bench::used()[1];
                    s.o.hears(&s.st, s.motion).unwrap();
                    (told, spent) = (told + 1, spent + crate::bench::used()[1] - was);
                }
                let mut film = vec![];
                s.roll(LOOK.as_millis() as u64, &mut film).unwrap();
                frames += film.len();
            }
            let to = ms();
            println!("COST {from} {to} {} round {round}: {frames} frames, {told} levels, {spent:.1} ms of ours", if both { "talk" } else { "still" });
        }
    }
}
/// All of a film, for `docs/entrance/pictures.mjs`.
fn raw(name: &str, s: &Set, film: &[Frame]) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let (w, h) = s.camera.size;
    let mut all = [w as u32, h as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for f in film {
        all.extend(f.ms.max(0.0).to_le_bytes());
        all.extend(&f.px);
    }
    let path = std::path::Path::new(&dir).join(name);
    std::fs::write(path.with_extension("raw"), all).unwrap();
    std::fs::write(path.with_extension("json"), "{\"light\":false,\"ground\":[58,62,84],\"taskbar\":[[0,0]],\"room\":[[0,0]]}").unwrap();
}
/// The people in it: two come, one speaks, one is muted, one leaves. They slide and fade in one movement with the bar.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_company() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let row = [("a0", color(0)), ("a3", color(3)), ("cover", rgb(0xc84060))];
    let small = |n: usize| {
        let mut st = scene();
        st.tasks.truncate(4);
        st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::Discord, Island::Status];
        st.cfg.bar.sizes.insert(Island::Discord, Width::Wide);
        crate::render::call(&mut st, "on", 0);
        // The pictures of all who will come are there.
        crate::render::company(&mut st, 8);
        st.company.room.as_mut().unwrap().people.truncate(n + 1);
        st.company.speaking.clear();
        for p in &mut st.company.room.as_mut().unwrap().people {
            (p.muted, p.deafened) = (false, false);
        }
        st
    };
    // Everybody who can come, so that they come as they are.
    let all = small(8).company.room.unwrap().people;
    let come = |ms: u64, i: usize| -> Cue {
        let p = all[i].clone();
        (ms, topic::PLAYERS, Box::new(move |st: &mut State| st.company.room.as_mut().unwrap().people.push(p.clone())))
    };
    let leave = |ms: u64, i: usize| -> Cue {
        let id = all[i].id.clone();
        (ms, topic::PLAYERS, Box::new(move |st: &mut State| st.company.room.as_mut().unwrap().people.retain(|p| p.id != id)))
    };
    let speak = |ms: u64, who: &[usize]| -> Cue {
        let who: Vec<String> = who.iter().map(|i| all[*i].id.clone()).collect();
        (ms, 0, Box::new(move |st: &mut State| st.company.speaking = who.clone()))
    };
    let mute = |ms: u64, i: usize, on: bool| -> Cue {
        let id = all[i].id.clone();
        (ms, topic::PLAYERS, Box::new(move |st: &mut State| st.company.room.as_mut().unwrap().people.iter_mut().filter(|p| p.id == id).for_each(|p| p.muted = on)))
    };
    // The bar grows by one step on both sides together, and is as it was in the end.
    let film = Set::new(small(2)).unwrap().play(&[come(30, 3)]).unwrap();
    assert!((film[0].edges().0 - film.last().unwrap().edges().0 - 9.5).abs() < 1.5, "one more: {:?}, {:?}", film[0].edges(), film.last().unwrap().edges());
    one_movement("somebody comes", &film, &row);
    let film = Set::new(small(3)).unwrap().play(&[leave(30, 1), come(60, 4), leave(80, 2), come(90, 1), leave(600, 4)]).unwrap();
    one_movement("coming and going", &film, &row);

    let mut s = Set::close(small(1), 1.5).unwrap();
    let cues = [come(500, 2), come(900, 3), speak(900, &[2]), speak(500, &[1, 2]), speak(500, &[2]), speak(700, &[]), mute(700, 3, true), speak(700, &[1]), speak(600, &[]), leave(700, 2)];
    let film = s.play(&cues).unwrap();
    raw("company", &s, &film);
}
/// The wheel turns over an app: the music gives way to the line and comes back, or it stands above the app.
#[test]
#[ignore = "needs a desktop; writes films"]
fn an_app_gets_louder() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let start = |music: bool| {
        // With real icons.
        let mut st = crate::render::demo(true, None, Some(rgb(0x7fb0ff)));
        crate::render::pick(&mut st, "dock-music").unwrap();
        st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
        st.tasks.truncate(6);
        st.cfg.bar.order.retain(|i| music || *i != Island::Music);
        for t in &st.tasks {
            let picture = crate::icons::load(&t.id, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(t.id.clone(), picture);
        }
        st
    };
    let level = |ms: u64, music: bool, app: usize, loud: Option<(f32, bool)>| -> Cue {
        (ms, topic::PLACES, Box::new(move |st| st.level = Some(Level { app: st.tasks[app].id.clone(), note: None, monitor: 1, loud: loud.map(|(volume, muted)| Loud { volume, muted }), over: music })))
    };
    let over = |ms: u64| -> Cue { (ms, topic::PLACES, Box::new(|st| st.level = None)) };
    // The last one is for whoever has switched the animations of Windows off.
    for (name, music, reduced) in [("over", true, false), ("above", false, false), ("still", true, true)] {
        let turn = |from: i32, to: i32, step: i32, ms: u64| {
            (1..).map(move |i| from + i * step).take_while(move |v| if step > 0 { *v <= to } else { *v >= to }).map(move |v| level(ms, music, 1, Some((v as f32 / 100.0, v == 0))))
        };
        let mut cues = vec![level(200, music, 1, Some((0.56, false)))];
        cues.extend(turn(56, 84, 4, 70));
        cues.extend(turn(84, 0, -6, 34));
        cues.extend([level(700, music, 3, Some((0.4, false))), level(600, music, 2, None), over(900)]);
        // Again before it is gone.
        cues.extend([level(60, music, 1, Some((0.3, false))), over(500)]);
        let mut s = Set::high(start(music), 1.5, if music { TALL } else { 130 }).unwrap();
        s.motion.reduced = reduced;
        let film = s.play(&cues).unwrap();
        raw(&format!("volume-{name}"), &s, &film);
    }
    // Everything, beside its sign.
    let all = |ms: u64, v: Option<i32>| -> Cue {
        (
            ms,
            topic::SOUND | topic::PILL,
            Box::new(move |st| {
                st.volume_until = v.map(|_| Instant::now() + Duration::from_secs(9));
                if let Some(v) = v {
                    (st.sound.volume, st.sound.muted) = (v as f32 / 100.0, v == 0);
                }
            }),
        )
    };
    let mut cues = vec![all(200, Some(48))];
    cues.extend((1..9).map(|i| all(60, Some(48 - 6 * i))));
    cues.extend([all(500, Some(40)), all(700, None)]);
    let mut s = Set::close(start(true), 1.5).unwrap();
    let film = s.play(&cues).unwrap();
    raw("volume-all", &s, &film);
}
/// The music alone gets louder: by the wheel over its widget, then in its panel under a finger, and muted and back.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_music_alone_gets_louder() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let (k, screen, high) = (1.5, (2100, 1080), 560.0 * 1.5);
    let state = || {
        let mut st = crate::render::demo(true, None, Some(rgb(0x7fb0ff)));
        crate::render::pick(&mut st, "dock-music").unwrap();
        crate::render::pick(&mut st, "tune-browser-face-cover").unwrap();
        st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
        st.tasks.truncate(6);
        for id in st.tasks.iter().map(|t| t.id.clone()).chain(["Chrome".into()]) {
            let picture = crate::stand::of(&id).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(id, picture);
        }
        st
    };
    let tell = |st: &mut State, volume: f32, muted: bool| crate::tune::sample(st, "browser", Loud { volume, muted }).unwrap();
    let place = {
        let mut s = Set::part(state(), k, screen, rect(0.0, 0.0, 64.0, 64.0)).unwrap();
        s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
        s.o.island(Island::Music).unwrap()
    };
    let w = 620.0 * k;
    let mut s = Set::part(state(), k, screen, rect((place.cx() * k - w / 2.0).round(), screen.1 as f32 - high, w, high)).unwrap();
    let panel = |s: &mut Set, open: bool, dirty: u32| {
        let from = s.o.island(Island::Music).unwrap_or_default();
        let panel = open.then_some(crate::overlay::Panel { what: crate::state::What::Player, monitor: 1, from });
        s.o.refresh(&s.st, s.motion, &Shown { panel, ..Default::default() }, dirty).unwrap();
    };
    let mut film = vec![];
    panel(&mut s, false, topic::ALL);
    s.roll(700, &mut film).unwrap();
    film.drain(..film.len().saturating_sub(1));
    s.roll(500, &mut film).unwrap();
    for n in (1..=7).map(|i| 0.42 + 0.04 * i as f32).chain((1..=4).map(|i| 0.70 - 0.02 * i as f32)) {
        tell(&mut s.st, n, false);
        let t = s.st.tuned().unwrap();
        s.st.level = Some(Level { app: t.icon, note: t.note, monitor: 1, loud: Some(t.loud), over: true });
        s.o.loud(&s.st, s.motion).unwrap();
        s.roll(75, &mut film).unwrap();
    }
    s.roll(1200, &mut film).unwrap();
    s.st.level = None;
    s.o.loud(&s.st, s.motion).unwrap();
    s.roll(800, &mut film).unwrap();
    panel(&mut s, true, topic::VIEW);
    s.roll(1000, &mut film).unwrap();
    // The knob is there for whoever points at the line.
    let point = |s: &mut Set, on: bool| {
        let its = |s: &crate::ui::Spot| matches!(s.act, Act::Slide(Slide::Music));
        let find = |o: &Overlay, slot| o.surface(slot)?.page.out.spots.iter().position(its).map(|i| (slot, i));
        let (slot, i) = find(&s.o, Slot::Pop).or_else(|| find(&s.o, Slot::Bar(Island::Music))).unwrap();
        s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, on.then_some(Place::Chrome(i)))).unwrap().unwrap();
    };
    point(&mut s, true);
    s.roll(500, &mut film).unwrap();
    s.st.sliding = Some(Instant::now());
    for i in 0..=90 {
        tell(&mut s.st, 0.62 + 0.3 * (i as f32 / 90.0 * std::f32::consts::TAU).sin(), false);
        panel(&mut s, true, topic::SOUND);
        s.roll(16, &mut film).unwrap();
    }
    s.st.sliding = None;
    s.roll(300, &mut film).unwrap();
    point(&mut s, false);
    for muted in [true, false] {
        s.roll(600, &mut film).unwrap();
        tell(&mut s.st, 0.62, muted);
        panel(&mut s, true, topic::SOUND);
    }
    s.roll(900, &mut film).unwrap();
    panel(&mut s, false, topic::VIEW);
    s.roll(700, &mut film).unwrap();
    let t = film.get(1).map_or(0.0, |f| f.ms);
    film.iter_mut().for_each(|f| f.ms -= t);
    raw("volume-musique", &s, &film);
}
/// The finer picture of the same song comes a moment later: it takes over softly, in the panel and in the bar, and nothing shines through.
#[test]
#[ignore = "needs a desktop"]
fn a_finer_cover_takes_over_softly() {
    on_stage();
    let (screen, w, h) = ((1400, 800), 1000.0, 760.0);
    // So far apart that every step can be seen. In truth they are the same picture.
    let (small, large) = ([90u8, 60, 200], [200u8, 60, 90]);
    let cover = |st: &mut State, n: u32, c: [u8; 3]| {
        let p = smooth_platform::image::Pixels { w: n, h: n, bgra: [c[0], c[1], c[2], 255].repeat((n * n) as usize) };
        st.cover = Some((std::sync::Arc::new(p.clone()), Bitmap::new(n, n, p.bgra), None));
    };
    for face in ["player", "face-cover"] {
        let mut st = crate::render::demo(true, None, Some(rgb(0x7fb0ff)));
        crate::render::pick(&mut st, "dock-music").unwrap();
        crate::render::pick(&mut st, face).unwrap();
        st.cfg.bar.order = vec![Island::Music, Island::Status];
        cover(&mut st, 150, small);
        let mut s = Set::part(st, 1.0, screen, rect((screen.0 as f32 - w) / 2.0, screen.1 as f32 - h, w, h)).unwrap();
        s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
        let from = s.o.island(Island::Music).unwrap();
        let shown = || Shown { panel: Some(crate::overlay::Panel { what: crate::state::What::Player, monitor: 1, from }), ..Default::default() };
        s.o.refresh(&s.st, s.motion, &shown(), topic::VIEW).unwrap();
        let mut film = vec![];
        s.roll(1200, &mut film).unwrap();
        let far = |p: &[u8], c: [u8; 3]| (0..3).map(|i| p[i].abs_diff(c[i])).max().unwrap();
        // Where the small one is seen at rest, well inside.
        let last = film.pop().unwrap();
        let at = |x: usize, y: usize| (y * w as usize + x) * 4;
        let inside: Vec<usize> = (8..h as usize - 8)
            .flat_map(|y| (8..w as usize - 8).map(move |x| (x, y)))
            .filter(|&(x, y)| [(0, 0), (6, 6), (6, 0), (0, 6)].iter().all(|d| far(&last.px[at(x + d.0 - 3, y + d.1 - 3)..], small) < 3))
            .map(|(x, y)| at(x, y))
            .collect();
        let bar = ((h - 60.0) * w) as usize * 4;
        let (panel, bar): (Vec<usize>, Vec<usize>) = inside.into_iter().partition(|i| *i < bar);
        println!("{face}: {} in the panel, {} in the bar", panel.len(), bar.len());
        assert!(panel.len() > 1000 && bar.len() > 50);
        let mut film = vec![];
        cover(&mut s.st, 544, large);
        s.o.refresh(&s.st, s.motion, &shown(), topic::MEDIA).unwrap();
        s.roll(900, &mut film).unwrap();
        for (name, spots) in [("panel", panel), ("bar", bar)] {
            let i = spots[spots.len() / 2];
            // How far it is, and by how much it is darker or lighter than anything in between.
            let steps: Vec<(f32, i32)> = film.iter().map(|f| (f.px[i] as f32, f.px[i] as i32 + f.px[i + 2] as i32)).map(|(b, sum)| ((b - 90.0) / 110.0, sum - 290)).collect();
            let largest = steps.windows(2).map(|w| (w[1].0 - w[0].0).abs()).fold(0.0, f32::max);
            let between = steps.iter().filter(|s| (0.05..0.95).contains(&s.0)).count();
            println!("  {name}: {between} pictures in between, largest step {largest:.2}, off by at most {}", steps.iter().map(|s| s.1.abs()).max().unwrap());
            // How many pictures the camera gets depends on what else the computer does. A jump would have none in between.
            assert!(steps.last().unwrap().0 > 0.97 && between >= 2 && largest < 0.75);
            assert!(steps.windows(2).all(|w| w[1].0 > w[0].0 - 0.03) && steps.iter().all(|s| s.1.abs() < 24), "{steps:?}");
        }
    }
}
/// The wheel turns as fast as a wheel can, for four seconds, and then the line just stands there for two.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_turn_costs() {
    use smooth_compose::tally::{self, What};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    on_stage();
    let busy = || unsafe {
        let mut t = [Default::default(); 4];
        let [a, b, c, d] = &mut t;
        GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap();
        t[2..].iter().map(|t| t.dwLowDateTime as f64 / 1e4).sum::<f64>()
    };
    let mut st = wide(&[1, 2, 3]);
    st.tasks.truncate(4);
    let mut s = Set::new(st).unwrap();
    s.play(&[]).unwrap();
    let turned = |s: &mut Set, v: u32| {
        s.st.level = Some(Level { app: s.st.tasks[1].id.clone(), note: None, monitor: 1, loud: Some(Loud { volume: v as f32 / 100.0, muted: v == 0 }), over: true });
        s.o.loud(&s.st, s.motion).unwrap();
    };
    turned(&mut s, 50);
    s.roll(600, &mut vec![]).unwrap();
    let (was, from) = (tally::sums(), busy());
    let (mut spent, mut worst) = (Duration::ZERO, Duration::ZERO);
    const TIMES: u32 = 240;
    for n in 0..TIMES {
        let begin = Instant::now();
        turned(&mut s, 50 + (n % 60).abs_diff(30));
        let took = begin.elapsed();
        (spent, worst) = (spent + took, worst.max(took));
        pump();
        std::thread::sleep(Duration::from_millis(16));
    }
    let (now, turning) = (tally::sums(), busy() - from);
    assert_eq!(now[What::Refresh as usize], was[What::Refresh as usize], "the bar itself is left alone");
    let painted = now[What::Paint as usize] - was[What::Paint as usize];
    // At rest nothing moves, so there is no new picture.
    s.roll(800, &mut vec![]).unwrap();
    while let Ok(f) = s.camera.pool.TryGetNextFrame() {
        let _ = f.Close();
    }
    let (from, end, mut frames) = (busy(), Instant::now() + Duration::from_secs(2), 0);
    while Instant::now() < end {
        pump();
        while let Ok(f) = s.camera.pool.TryGetNextFrame() {
            frames += 1;
            let _ = f.Close();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("{TIMES} steps: {spent:?} in all, {worst:?} at most, {painted} small paintings, {turning:.0} ms of processor; at rest {frames} frames, {:.0} ms", busy() - from);
    assert_eq!(frames, 0);
}
/// Ten people talk over each other. Nothing is painted for it, not even a part of the bar.
#[test]
#[ignore = "needs a desktop; measures"]
fn ten_talk() {
    use smooth_compose::tally::{self, What};
    on_stage();
    let mut st = scene();
    st.tasks.truncate(4);
    st.cfg.bar.order = vec![Island::Apps, Island::Discord, Island::Status];
    st.cfg.bar.sizes.insert(Island::Discord, Width::Wide);
    crate::render::call(&mut st, "on", 0);
    crate::render::company(&mut st, 10);
    for p in &mut st.company.room.as_mut().unwrap().people {
        (p.muted, p.deafened) = (false, false);
    }
    let who: Vec<String> = st.company.others().iter().map(|p| p.id.clone()).collect();
    let mut s = Set::new(st).unwrap();
    s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
    s.roll(500, &mut vec![]).unwrap();
    let was = tally::sums();
    let (mut spent, mut worst) = (Duration::ZERO, Duration::ZERO);
    const TIMES: usize = 600;
    for n in 0..TIMES {
        let id = &who[n * 7 % who.len()];
        match s.st.company.speaking.iter().position(|s| s == id) {
            Some(i) => _ = s.st.company.speaking.remove(i),
            None => s.st.company.speaking.push(id.clone()),
        }
        let begin = Instant::now();
        s.o.speaks(&s.st, s.motion).unwrap();
        let took = begin.elapsed();
        (spent, worst) = (spent + took, worst.max(took));
        std::thread::sleep(Duration::from_millis(5));
    }
    let now = tally::sums();
    for w in [What::Paint, What::Surface, What::Refresh] {
        assert_eq!(now[w as usize], was[w as usize], "something was painted");
    }
    println!("{TIMES} times somebody began or stopped: {spent:?} in all, {worst:?} at most, nothing painted");
}
/// The music leaves the bar with its player, and comes back with the next one.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_music_leaves_and_comes() {
    on_stage();
    let row = [("a0", color(0)), ("a7", color(7))];
    let gone = |ms: u64| -> Cue { (ms, topic::MEDIA | topic::PILL, Box::new(|st: &mut State| (st.track, st.cover) = (None, None))) };
    let back = |ms: u64| -> Cue {
        let st = scene();
        let (t, k) = (st.track, st.cover);
        (ms, topic::MEDIA | topic::PILL, Box::new(move |st: &mut State| (st.track, st.cover) = (t.clone(), k.clone())))
    };
    let mut way = 0.0;
    for (name, cues) in [("music leaves", vec![gone(30)]), ("music leaves and comes", vec![gone(30), back(900)]), ("music turns back", vec![gone(30), back(90)])] {
        let film = Set::new(scene()).unwrap().play(&cues).unwrap();
        show(name, &film, &row);
        moves(name, &film, &row, true, if name.contains("back") { way } else { 0.0 });
        if way == 0.0 {
            way = (film.last().unwrap().edges().0 - film[0].edges().0).abs();
        }
        let some = moving(&film);
        sheet(&format!("{name} close"), &some, rect(560.0, 0.0, 700.0, TALL as f32), 2);
        if cues.len() > 1 {
            assert_eq!(film[0].edges(), film.last().unwrap().edges(), "{name}: the bar is as before");
        }
    }
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_next_song() {
    on_stage();
    let next = |ms: u64, title: &'static str, artist: &'static str, c: u32| -> Cue { (ms, topic::MEDIA, Box::new(move |st| song(st, title, artist, Some(c)))) };
    let row = [("a0", color(0)), ("a7", color(7))];
    // Longer, shorter, and the same artist again.
    let film = Set::new(scene()).unwrap().play(&[next(30, LONG.0, LONG.1, GREEN)]).unwrap();
    one_song("song", &film, &row);
    let mut st = scene();
    song(&mut st, LONG.0, LONG.1, Some(RED));
    let film = Set::new(st).unwrap().play(&[next(30, "Io", LONG.1, GREEN)]).unwrap();
    one_song("shorter song", &film, &row);

    // Four in a row, faster than any of them can settle.
    let cues = [next(30, LONG.0, LONG.1, OLIVE), next(110, "Io", "Ada", RED), next(110, "Harbour in the Morning", "Ada", OLIVE), next(110, "Tides", "The Quiet Hours", GREEN)];
    let film = Set::new(scene()).unwrap().play(&cues).unwrap();
    one_song("skipping", &film, &row);

    // The buttons are out and the widget keeps its width.
    let mut st = scene();
    st.controls = Some(Controls { monitor: 1, w: 240.0, at: 1.0 });
    let film = Set::new(st).unwrap().play(&[next(30, LONG.0, LONG.1, GREEN)]).unwrap();
    one_song("with the buttons", &film, &row);

    // The picture comes after all.
    let cues: Vec<Cue> = vec![(30, topic::MEDIA, Box::new(|st| song(st, LONG.0, LONG.1, None))), next(300, LONG.0, LONG.1, GREEN)];
    let film = Set::new(scene()).unwrap().play(&cues).unwrap();
    show("late picture", &film, &songs(&row));
    one_movement("late picture", &film, &row);
}
/// The wide music widget with the covers of the next songs, or with none.
fn wide(next: &[usize]) -> State {
    let mut st = scene();
    st.track.as_mut().unwrap().app = "Spotify.exe".into();
    st.tasks.truncate(3);
    st.cfg.bar.sizes.insert(Island::Music, Width::Wide);
    // The timeline has a colour that nothing else has.
    st.cfg.look.album_colour = false;
    queue(&mut st, next);
    st
}
/// What the program does with a song and what it knows of the next ones. There are three places as soon as one is taken.
fn queue(st: &mut State, next: &[usize]) {
    let now = st.track.as_ref().map(|t| t.title.clone());
    let names: Vec<_> = next.iter().map(|i| (format!("n{i}"), NAMES[*i])).collect();
    let pairs: Vec<_> = names.iter().map(|n| (n.0.as_str(), n.1)).collect();
    st.train.set(now.as_deref(), &pairs);
    let made = next.iter().zip(st.train.next()).map(|(i, t)| {
        Some(Next { key: format!("song:{t}"), uri: format!("n{i}"), title: NAMES[*i].into(), artist: "Ada".into(), cover: Some(plain(tone(*i))), going: false, plays: false, gone: false })
    });
    st.up_next = made.collect();
    if !next.is_empty() {
        st.up_next.resize_with(3, || None);
    }
}
/// These have the covers 0 to 8.
const NAMES: [&str; 9] = ["Northern Lights", "Io", "Harbour in the Morning", "Tides", "Lanterns", "Paper Boats", "Sunday", "A Very Long Way from Home", "Rain"];
const TONES: [u32; 9] = [RED, GREEN, 0xffff20, 0xff20ff, 0x20ffff, 0xff9020, 0x9020ff, 0x105040, 0xffc0c0];
fn tone(i: usize) -> Color {
    rgb(TONES[i])
}
fn tones(all: &[usize]) -> Vec<(&'static str, Color)> {
    all.iter().map(|i| (["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8"][*i], tone(*i))).chain([("a0", color(0)), ("a2", color(2))]).collect()
}
/// Song `now` plays, and those come after it.
fn turn(ms: u64, now: usize, next: &'static [usize]) -> Cue {
    let next = next.to_vec();
    (
        ms,
        topic::MEDIA,
        Box::new(move |st| {
            song(st, NAMES[now], "Ada", Some(TONES[now]));
            st.track.as_mut().unwrap().position = 1.0;
            queue(st, &next);
            // Their places are kept until Spotify has answered.
            st.up_next.resize_with(3, || None);
        }),
    )
}

/// What the wide music widget does when the song changes.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_next_song_of_many() {
    many(false);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn another_song_of_many() {
    many(true);
}
fn many(others: bool) {
    on_stage();
    let start = || {
        let mut st = wide(&[]);
        song(&mut st, NAMES[0], "Ada", Some(TONES[0]));
        queue(&mut st, &[1, 2, 3]);
        st
    };
    let place = |f: &Frame, i: usize| f.find(tone(i), 40.0).map(|(x, w)| (x - f.find(color(0), 40.0).unwrap().0, w));
    let film = |name: &str, st: State, cues: Vec<Cue>, cols: &[usize]| {
        let film = Set::new(st).unwrap().play(&cues).unwrap();
        show(name, &film, &tones(cols));
        // The widget is as wide as before, whatever happens in it.
        for f in &film {
            assert_eq!(f.edges(), film[0].edges(), "{name}: the bar moves at {} ms", f.ms);
        }
        film
    };
    // From where to where they go: the place of the song, and the three beside it.
    let first = film("still", start(), vec![], &[0, 1, 2, 3]);
    let at: Vec<f32> = (0..4).map(|i| place(&first[0], i).unwrap().0).collect();
    let rests = |name: &str, f: &[Frame], all: &[usize]| {
        for (n, i) in all.iter().enumerate() {
            let (x, w) = place(f.last().unwrap(), *i).unwrap_or_else(|| panic!("{name}: {i} is missing"));
            assert!((x - at[n]).abs() < 1.0 && (w - if n == 0 { 30.0 } else { 26.0 }).abs() <= 1.0, "{name}: {i} lies at {x} and is {w} wide");
        }
    };
    if !others {
        // As it really happens: first the title and the cover, and the new last one when Spotify has answered.
        let f = film("wide next", start(), vec![turn(30, 1, &[2, 3]), turn(900, 1, &[2, 3, 4])], &[0, 1, 2, 3, 4]);
        let late = f.iter().position(|f| f.ms > 800.0).unwrap();
        one_movement("wide next", &f[..late], &tones(&[1, 2, 3]));
        rests("wide next", &f[..late], &[1, 2, 3]);
        one_movement("wide next, the answer", &f[late - 1..], &tones(&[1, 2, 3]));
        rests("wide next, the answer", &f, &[1, 2, 3, 4]);

        let f = film("wide next, all known", start(), vec![turn(30, 1, &[2, 3, 4])], &[0, 1, 2, 3, 4]);
        one_movement("wide next, all known", &f, &tones(&[1, 2, 3]));
        rests("wide next, all known", &f, &[1, 2, 3, 4]);

        let mut st = start();
        song(&mut st, NAMES[4], "Ada", Some(TONES[4]));
        queue(&mut st, &[1, 2, 3]);
        let f = film("wide previous", st, vec![turn(30, 0, &[4, 1, 2])], &[0, 1, 2, 3, 4]);
        one_movement("wide previous", &f, &tones(&[4, 1, 2]));
        rests("wide previous", &f, &[0, 4, 1, 2]);
        return;
    }
    // It was clicked: a ring first, then the same movement.
    let ring: Cue = (30, topic::MEDIA, Box::new(|st| st.up_next[2].as_mut().unwrap().going = true));
    let f = film("wide jump", start(), vec![ring, turn(500, 3, &[]), turn(900, 3, &[4, 5, 6])], &[0, 1, 2, 3, 4, 5, 6]);
    one_movement("wide jump", &f, &tones(&[3]));
    rests("wide jump", &f, &[3, 4, 5, 6]);

    // Something else altogether: nothing moves.
    let f = film("wide unrelated", start(), vec![turn(30, 8, &[4, 5, 6])], &[0, 1, 2, 3, 4, 5, 6, 8]);
    rests("wide unrelated", &f, &[8, 4, 5, 6]);
    for f in &f {
        for i in [8, 4, 5, 6] {
            let n = [8, 4, 5, 6].iter().position(|k| *k == i).unwrap();
            assert!(place(f, i).is_none_or(|(x, _)| (x - at[n]).abs() < 1.5), "wide unrelated: {i} moves at {} ms", f.ms);
        }
    }

    // Its own cover comes later than the title. It is the one from Spotify until then.
    let cues: Vec<Cue> = vec![
        (
            30,
            topic::MEDIA,
            Box::new(|st| {
                song(st, NAMES[1], "Ada", None);
                st.song_cover = Some((plain(tone(1)), Some(tone(1))));
                queue(st, &[2, 3, 4]);
            }),
        ),
        turn(200, 1, &[2, 3, 4]),
    ];
    let f = film("wide late cover", start(), cues, &[0, 1, 2, 3, 4]);
    one_movement("wide late cover", &f, &tones(&[1, 2, 3]));
    rests("wide late cover", &f, &[1, 2, 3, 4]);

    // Three songs on, faster than any of them can settle, and one back.
    let f = film("wide skipping", start(), vec![turn(30, 1, &[2, 3]), turn(110, 2, &[3]), turn(110, 3, &[]), turn(110, 2, &[3]), turn(900, 2, &[3, 4, 5])], &[0, 1, 2, 3, 4, 5]);
    rests("wide skipping", &f, &[2, 3, 4, 5]);
    for w in f.windows(2) {
        // The song that plays and the one that becomes it are pictures in full at any time: there is always one.
        let big = |f: &Frame| (0..4).filter_map(|i| place(f, i)).any(|(_, w)| w > 24.0);
        assert!(big(&w[0]) || big(&w[1]), "wide skipping: nothing plays at {} ms", w[1].ms);
    }

    let film = Set::new(wide(&[])).unwrap().play(&[(30, topic::MEDIA, Box::new(|st: &mut State| queue(st, &[1, 2, 3])))]).unwrap();
    show("the queue arrives", &film, &tones(&[1, 2, 3]));
    one_movement("the queue arrives", &film, &[("a0", color(0)), ("a2", color(2))]);
}

/// Where the pointer goes: the time it takes, and to where on the screen. `None` is away from the bar.
type Way = (u64, Option<f32>);
impl Set {
    fn music(&self) -> Rect {
        self.o.island(Island::Music).unwrap()
    }
    /// The middle of place `i` of the covers.
    fn slot(&self, i: usize) -> f32 {
        let p = crate::views::bar::wide_now(&self.st, self.music().h);
        self.music().x + p.slots[i].cx()
    }
    /// The pointer is at `x`: what the program does then.
    fn aim(&mut self, x: Option<f32>, at: &mut Option<Option<Place>>, p: &mut Pointed<Over>) -> Result<()> {
        let y = self.music().cy();
        let hit = x.and_then(|x| self.o.hit(&self.st, x, y)).filter(|h| h.0 == Slot::Bar(Island::Music)).map(|h| h.1);
        p.tick(Instant::now());
        if *at != hit {
            let aim = hit.flatten().and_then(|p| self.o.spot(Slot::Bar(Island::Music), p)).map_or(Aim::Away, |s| crate::input::aim(s.0, None));
            p.aim(aim, Instant::now());
            *at = hit;
            let _ = self.o.with(&self.st, Motion::default(), Slot::Bar(Island::Music), |cx, s| s.page.hover(cx, hit.flatten()));
        }
        if self.st.over.as_ref() == p.shown() {
            return Ok(());
        }
        self.st.over = p.shown().cloned();
        self.o.refresh(&self.st, Motion::default(), &Shown::default(), topic::PILL)
    }
    /// The film of a pointer on its way. It starts outside.
    fn wander(&mut self, way: &[Way]) -> Result<Vec<Frame>> {
        self.o.refresh(&self.st, Motion::default(), &Shown::default(), topic::ALL)?;
        let mut film = vec![];
        self.roll(1000, &mut film)?;
        film.drain(..film.len().saturating_sub(1));
        self.st.over = None;
        let (mut at, mut on, mut x) = (None, Pointed::default(), None::<f32>);
        for (ms, to) in way {
            let (start, from) = (Instant::now(), x.or(*to));
            loop {
                let k = (start.elapsed().as_secs_f32() * 1000.0 / (*ms).max(1) as f32).min(1.0);
                x = to.zip(from).map(|(b, a)| a + (b - a) * k);
                self.aim(x, &mut at, &mut on)?;
                self.roll(4, &mut film)?;
                if k >= 1.0 {
                    break;
                }
            }
        }
        self.roll(700, &mut film)?;
        let t = film.get(1).map_or(0.0, |f| f.ms);
        film.iter_mut().for_each(|f| f.ms -= t);
        Ok(film)
    }
}
/// The line of words in the wide widget, and how much of what is known each frame shows.
struct Line {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}
impl Line {
    fn of(s: &Set) -> Line {
        let (r, p) = (s.music(), crate::views::bar::wide_now(&s.st, s.music().h));
        Line { x: (r.x + p.words.x) as usize, y: (r.y + p.words.y) as usize - (SCREEN.1 - TALL) as usize, w: (p.wave.x - p.words.x) as usize, h: p.words.h as usize }
    }
    fn light(&self, f: &Frame) -> Vec<f32> {
        (0..self.h).flat_map(|y| (0..self.w).map(move |x| (x, y))).map(|(x, y)| f.at(self.x + x, self.y + y)[1] as f32).collect()
    }
    /// How much of each of `known` can be read: the frame as a sum of two of them, one of which may be a little beside its place.
    fn seen(&self, f: &Frame, known: &[Vec<f32>]) -> Vec<f32> {
        let bare = |l: &[f32]| {
            let ground = l.iter().copied().fold(f32::MAX, f32::min);
            l.iter().map(|v| v - ground).collect::<Vec<_>>()
        };
        let (l, known) = (bare(&self.light(f)), known.iter().map(|k| bare(k)).collect::<Vec<_>>());
        let mut best = (f32::MAX, vec![0.0; known.len()]);
        for by in -5i32..=5 {
            for a in 0..known.len() {
                for b in (0..known.len()).filter(|b| *b != a) {
                    let (mut aa, mut bb, mut ab, mut la, mut lb, mut ll) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for (i, v) in l.iter().enumerate().filter(|p| p.0 % self.w >= MARK && p.0 % self.w < self.w - 5) {
                        let (p, q) = (known[a][i], known[b][(i as i32 - by) as usize]);
                        (aa, bb, ab) = (aa + p * p, bb + q * q, ab + p * q);
                        (la, lb, ll) = (la + v * p, lb + v * q, ll + v * v);
                    }
                    let d = aa * bb - ab * ab;
                    let (mut x, mut y) = if d > 1.0 { ((la * bb - lb * ab) / d, (lb * aa - la * ab) / d) } else { (la / aa, 0.0) };
                    if x < 0.0 {
                        (x, y) = (0.0, lb / bb);
                    } else if y < 0.0 {
                        (x, y) = (la / aa, 0.0);
                    }
                    let miss = ll - 2.0 * (x * la + y * lb) + x * x * aa + y * y * bb + 2.0 * x * y * ab;
                    if miss < best.0 {
                        best = (miss, vec![0.0; known.len()]);
                        (best.1[a], best.1[b]) = (x.max(0.0), y.max(0.0));
                    }
                }
            }
        }
        best.1
    }
    /// How far the sign before the title is from how it looks at rest.
    fn mark(&self, f: &Frame, rest: &[f32]) -> f32 {
        let l = self.light(f);
        (0..l.len()).filter(|i| i % self.w < MARK - 4).map(|i| (l[i] - rest[i]).abs()).fold(0.0, f32::max)
    }
}
/// How much room the sign before the title has.
const MARK: usize = 13;

/// The pointer goes from one cover to the next. The words follow it, and nothing else does.
#[test]
#[ignore = "needs a desktop; writes films"]
fn from_cover_to_cover() {
    on_stage();
    let start = |same: bool, lists: bool| {
        let mut st = wide(&[]);
        song(&mut st, NAMES[0], "Ada", Some(TONES[0]));
        queue(&mut st, &[1, 2, 3]);
        st.lists = lists;
        for n in st.up_next.iter_mut().flatten() {
            if same {
                (n.title, n.artist) = ("Paper Boats".into(), "Ada".into());
            }
            if lists {
                n.artist.clear();
            }
        }
        let mut s = Set::new(st).unwrap();
        s.o.refresh(&s.st, Motion::default(), &Shown::default(), topic::ALL).unwrap();
        s
    };
    // How each of them looks at rest.
    let rest = |same, lists, i: Option<usize>| {
        let mut s = start(same, lists);
        let way: Vec<Way> = i.map(|i| (0, Some(s.slot(i)))).into_iter().collect();
        let film = s.wander(&way).unwrap();
        Line::of(&s).light(film.last().unwrap())
    };
    let film = |name: &str, s: &mut Set, way: &[Way], known: &[Vec<f32>], stays: bool| {
        let film = s.wander(way).unwrap();
        let (r, line) = (s.music(), Line::of(s));
        // What is the same as the frame before is left out.
        let mut some: Vec<&Frame> = vec![&film[0]];
        for f in &film {
            let far = line.light(f).iter().zip(line.light(some.last().unwrap())).map(|(a, b)| (a - b).abs()).sum::<f32>();
            if far > 4000.0 {
                some.push(f);
            }
        }
        sheet(name, &some, rect(r.x, r.y - (SCREEN.1 - TALL) as f32, r.w, r.h), 2);
        let all: Vec<(f32, Vec<f32>)> = film.iter().map(|f| (f.ms, line.seen(f, known))).collect();
        println!("== {name}");
        let mut was = vec![];
        for (ms, v) in &all {
            let now: Vec<_> = v.iter().map(|v| (v * 100.0).round() as i32).collect();
            if now != was {
                println!("{ms:.0}\t{now:?}");
            }
            was = now;
        }
        for (ms, v) in &all {
            let mut most = v.clone();
            most.sort_by(|a, b| b.total_cmp(a));
            assert!(most[1] < 0.45, "{name}: two titles can be read at {ms} ms: {v:?}");
            assert!(v.iter().sum::<f32>() > 0.25, "{name}: there is nothing to read at {ms} ms: {v:?}");
        }
        // From when the first one is there to when the last one goes.
        let from = all.iter().position(|a| a.1[0] < 0.02).unwrap();
        let to = if stays { all.len() } else { all.iter().rposition(|a| a.1[0] < 0.02).unwrap() };
        for (ms, v) in &all[from..to] {
            // Between two pixels a title looks a little like another one.
            assert!(v[0] < 0.25, "{name}: the song that plays comes back at {ms} ms: {v:?}");
        }
        let still = film[from..].iter().position(|f| line.mark(f, &known[1]) < 8.0).unwrap() + from;
        let end = if stays { film.len() } else { film.iter().rposition(|f| line.mark(f, &known[1]) < 8.0).unwrap() };
        for f in &film[still..end] {
            assert!(line.mark(f, &known[1]) < 8.0, "{name}: the sign moves at {} ms", f.ms);
        }
        // The timeline steps back once, and the row stays where it is.
        for f in &film {
            assert_eq!(f.edges(), film[0].edges(), "{name}: the bar moves at {} ms", f.ms);
        }
        println!("   first there at {:.0} ms, over at {:.0} ms", film[from].ms, all.iter().rev().find(|a| a.1.iter().all(|v| *v < 0.97)).map_or(0.0, |a| a.0));
        film
    };
    let known: Vec<_> = [None, Some(0), Some(1), Some(2)].into_iter().map(|i| rest(false, false, i)).collect();
    let mut s = start(false, false);
    let [a, b, c] = [0, 1, 2].map(|i| Some(s.slot(i)));
    let edge = |x: Option<f32>, by: f32| x.map(|x| x + by);
    film("slowly", &mut s, &[(0, a), (400, a), (250, b), (300, b), (250, c), (300, c)], &known, true);
    film("quickly", &mut start(false, false), &[(0, a), (300, a), (110, c), (300, c)], &known, true);
    film("a sweep", &mut start(false, false), &[(0, a), (45, c), (45, a), (45, c), (300, c)], &known, true);
    film("there and back", &mut start(false, false), &[(0, a), (200, a), (100, b), (100, a), (120, None), (60, a), (200, a)], &known, true);
    // It rests beside them, and goes.
    film("between and out", &mut start(false, false), &[(0, b), (200, b), (60, edge(b, 16.5)), (500, edge(b, 16.5)), (0, None), (400, None)], &known, false);

    let lists: Vec<_> = [None, Some(0), Some(1), Some(2)].into_iter().map(|i| rest(false, true, i)).collect();
    film("playlists", &mut start(false, true), &[(0, a), (200, a), (200, c), (300, c)], &lists, true);

    // Three times the same: once it is there nothing changes at all.
    let same: Vec<_> = [None, Some(0)].into_iter().map(|i| rest(true, false, i)).collect();
    let mut s = start(true, false);
    let f = film("three alike", &mut s, &[(0, a), (300, a), (300, c), (300, c)], &same, true);
    let line = Line::of(&s);
    let there = f.iter().position(|f| line.seen(f, &same)[1] > 0.99).unwrap();
    for f in &f[there..] {
        let far = line.light(f).iter().zip(&same[1]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(far < 12.0, "three alike: the words change at {} ms", f.ms);
    }
}

/// The pointer comes to the wide music, or leaves it. What the widget does then.
fn pointed(ms: u64, on: bool) -> Cue {
    (ms, topic::PILL, Box::new(move |st| st.controls = on.then_some(Controls { monitor: 1, w: 400.0, at: 1.0 })))
}
/// The buttons come to where the wave is, and the wave steps aside. The title and everything around stay where they are.
#[test]
#[ignore = "needs a desktop; writes films"]
fn buttons_beside_the_title() {
    on_stage();
    let start = || {
        let mut st = wide(&[]);
        song(&mut st, NAMES[0], "Ada", Some(TONES[0]));
        queue(&mut st, &[1, 2, 3]);
        st
    };
    let long = || {
        let mut st = start();
        st.cfg.look.marquee = false;
        song(&mut st, "Northern Lights over the Quiet Harbour of an Island", "The Harbour Choir", Some(TONES[0]));
        st
    };
    let run = |name: &str, st: State, cues: Vec<Cue>, reduced: bool| {
        let mut s = Set::new(st).unwrap();
        s.motion.reduced = reduced;
        let film = s.play(&cues).unwrap();
        let r = s.music();
        changes(name, &film, rect(r.x, r.y, 460.0, r.h), 2);
        println!("== {name}, {} frames", film.len());
        (s, film)
    };
    // From where to where the wave is: nothing else on the line of words has a colour.
    let wave = |s: &Set, f: &Frame| {
        let line = Line::of(s);
        let is = |x: usize| (line.y..line.y + line.h).any(|y| f.at(x, y)[0] as i32 - f.at(x, y)[2] as i32 > 45);
        let r = s.music();
        let all: Vec<usize> = (line.x..(r.x + crate::views::bar::wide_now(&s.st, r.h).left.right()) as usize).filter(|x| is(*x)).collect();
        all.first().map(|a| (*a as f32, *all.last().unwrap() as f32 + 1.0))
    };
    // All looks as it did before the pointer came, down to the timeline, for the song has gone on. The compositor may round a colour once more.
    let as_before = |name: &str, s: &Set, f: &[Frame]| {
        let (a, b) = (&f[0].px, &f.last().unwrap().px);
        let off: Vec<_> =
            (0..(Line::of(s).y + Line::of(s).h) * SCREEN.0 as usize * 4).filter(|i| a[*i].abs_diff(b[*i]) > 2).map(|i| (i / 4 % SCREEN.0 as usize, i / 4 / SCREEN.0 as usize, a[i], b[i])).collect();
        assert!(off.is_empty(), "{name}: {} differ: {:?}", off.len(), &off[..off.len().min(12)]);
    };
    // `keep`: so much of the line of words has to be the same in every single frame, pixel by pixel.
    let check = |name: &str, s: &Set, film: &[Frame], keep: f32| {
        let (line, r) = (Line::of(s), s.music());
        let top = r.y as usize - (SCREEN.1 - TALL) as usize;
        for f in film {
            assert_eq!(f.edges(), film[0].edges(), "{name}: the bar moves at {} ms", f.ms);
            for y in line.y..line.y + line.h {
                for x in line.x - 2..line.x + keep as usize {
                    assert_eq!(f.at(x, y), film[0].at(x, y), "{name}: the title changes at {} ms, {x} {y}", f.ms);
                }
            }
            // Nothing lights up behind any of it: above the words, over the whole width, there is only the bar.
            for x in r.x as usize + 42..r.right() as usize - 4 {
                assert_eq!(f.at(x, top + 3), film[0].at(x, top + 3), "{name}: a ground at {} ms, {x}", f.ms);
            }
            for i in 1..4 {
                assert_eq!(f.find(tone(i), 40.0), film[0].find(tone(i), 40.0), "{name}: a cover moves at {} ms", f.ms);
            }
        }
        // The wave is there at any time, and goes no faster than a spring does.
        let way: Vec<(f32, f32)> = film.iter().map(|f| (f.ms, wave(s, f).unwrap_or_else(|| panic!("{name}: no wave at {} ms", f.ms)).0)).collect();
        println!("{name}: {:?}", way.iter().map(|w| (w.0 as i32, w.1 as i32)).collect::<Vec<_>>());
        way
    };
    let smooth = |name: &str, way: &[(f32, f32)]| {
        for w in way.windows(2) {
            let (step, time) = ((w[1].1 - w[0].1).abs(), (w[1].0 - w[0].0).min(100.0));
            assert!(step <= 74.0 * 0.018 * time.max(16.0) + 1.5, "{name}: the wave jumps by {step} px in {time} ms at {} ms", w[1].0);
        }
    };
    let p = crate::views::bar::wide_now(&start(), 40.0);
    let (far, title) = (p.wave.x - p.aside.x, 150.0);
    assert!(far > 60.0);

    let (s, f) = run("buttons come and go", start(), vec![pointed(30, true), pointed(900, false)], false);
    let way = check("buttons come and go", &s, &f, title);
    smooth("buttons come and go", &way);
    let out = way.iter().map(|w| w.1).fold(f32::MAX, f32::min);
    assert!((way[0].1 - out - far).abs() <= 1.5, "it steps aside by {}", way[0].1 - out);
    as_before("buttons come and go", &s, &f);
    let there = way.iter().position(|w| w.1 <= out + 0.5).unwrap();
    assert!(way[..there].windows(2).all(|w| w[1].1 <= w[0].1 + 0.5) && way[there..].windows(2).all(|w| w[1].1 >= w[0].1 - 0.5), "one way there and one back");

    // It turns around on its way, and once more.
    let (s, f) = run("buttons turn back", start(), vec![pointed(30, true), pointed(90, false), pointed(70, true), pointed(100, false)], false);
    let way = check("buttons turn back", &s, &f, title);
    smooth("buttons turn back", &way);
    as_before("buttons turn back", &s, &f);

    // Too long for the line anyway. Its beginning does not move, and its end fades out earlier.
    let (s, f) = run("buttons, a long title", long(), vec![pointed(30, true), pointed(900, false)], false);
    smooth("buttons, a long title", &check("buttons, a long title", &s, &f, p.aside.x - p.words.x - 30.0));
    as_before("buttons, a long title", &s, &f);

    // Paused, and then without a song before or after: play stays where it is.
    let mut st = start();
    st.track.as_mut().unwrap().playing = false;
    let (s, f) = run("buttons, paused", st, vec![pointed(30, true), pointed(900, false)], false);
    smooth("buttons, paused", &check("buttons, paused", &s, &f, title));
    let mut st = start();
    st.track.as_mut().unwrap().can_next = false;
    let (s, f) = run("buttons, no next", st, vec![pointed(30, true), pointed(900, false)], false);
    smooth("buttons, no next", &check("buttons, no next", &s, &f, title));

    // Without animations all of it is there at once, and still right.
    let (s, f) = run("buttons, no animations", start(), vec![pointed(30, true), pointed(400, false)], true);
    let way = check("buttons, no animations", &s, &f, title);
    assert!(way.iter().all(|w| (w.1 - way[0].1).abs() <= 1.0 || (way[0].1 - far - w.1).abs() <= 1.5), "nothing in between");

    // The song changes while they are out: the wave stays aside, and nothing else goes.
    let (s, f) = run("buttons, another song", start(), vec![pointed(30, true), turn(900, 1, &[2, 3, 4])], false);
    // The cover that becomes the current one flies over it.
    let covered = |f: &Frame| f.find(tone(1), 40.0).is_some_and(|c| (c.0 - s.music().x - p.aside.cx()).abs() < 40.0);
    let at: Vec<f32> = f.iter().filter(|f| f.ms > 700.0 && !covered(f)).map(|f| wave(&s, f).unwrap().0).collect();
    assert!(at.iter().all(|x| (x - at[0]).abs() <= 1.0) && f.iter().all(|x| x.edges() == f[0].edges()), "{at:?}");

    // A film in the browser has other buttons, and one more. It may come while those of a song are out.
    let mut st = start();
    crate::render::film(&mut st);
    queue(&mut st, &[]);
    let (s, f) = run("buttons, a film", st, vec![pointed(30, true), pointed(900, false)], false);
    let way: Vec<_> = f.iter().map(|f| (f.ms, wave(&s, f).unwrap().0)).collect();
    println!("buttons, a film: {:?}", way.iter().map(|w| (w.0 as i32, w.1 as i32)).collect::<Vec<_>>());
    assert!(way[0].1 - way.iter().map(|w| w.1).fold(f32::MAX, f32::min) > 85.0 && f[0].edges() == f.last().unwrap().edges());
    let to_film = |st: &mut State| {
        crate::render::film(st);
        queue(st, &[]);
    };
    let (_, f) = run("buttons, from a song to a film", start(), vec![pointed(30, true), (900, topic::MEDIA, Box::new(to_film)), pointed(900, false)], false);
    one_movement("buttons, from a song to a film", &f, &[("a0", color(0)), ("a2", color(2))]);
}
/// Pictures of the same from close by, for `docs/music-hover`. `SMOOTH_FILM_LANG=fr` has the words in French.
#[test]
#[ignore = "needs a desktop; writes pictures"]
fn buttons_from_close_by() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    const K: f32 = 2.0;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    for (theme, dark) in [("dark", true), ("light", false)] {
        for (name, view) in [("song", "widgets-music.wide-next"), ("long", "widgets-music.wide-next-long"), ("film", "widgets-music.wide-film"), ("paused", "widgets-music.wide-next-paused")] {
            let mut st = crate::render::demo(dark, None, None);
            crate::render::pick(&mut st, view).unwrap();
            st.cfg.bar.order = vec![Island::Music];
            st.cfg.look.marquee = false;
            let mut s = Set::close(st, K).unwrap();
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
            let loud = if name == "paused" { [0.0; 5] } else { [0.45, 0.8, 1.0, 0.6, 0.3] };
            s.o.with(&s.st, s.motion, Slot::Bar(Island::Music), |cx, _| cx.gfx.dance.to(&loud, Duration::from_millis(1))).unwrap().unwrap();
            assert!(crate::views::bar::is_wide(&s.st, s.o.ctx), "there is room for the wide one");
            let mut film = vec![];
            s.roll(900, &mut film).unwrap();
            let mut some = vec![film.pop().unwrap()];
            s.st.controls = Some(Controls { monitor: 1, w: 400.0, at: 1.0 });
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::PILL).unwrap();
            // The pointer goes on to play.
            let play = s.o.surface(Slot::Bar(Island::Music)).unwrap().page.out.spots.iter().position(|x| x.pic.as_deref() == Some("play")).map(Place::Chrome);
            let _ = s.o.with(&s.st, s.motion, Slot::Bar(Island::Music), |cx, f| f.page.hover(cx, play));
            film.clear();
            s.roll(900, &mut film).unwrap();
            let from = film[0].ms;
            some.push(film.remove(film.iter().position(|f| f.ms - from > 55.0).unwrap()));
            some.push(film.pop().unwrap());
            // One below the other, on a ground like a wallpaper.
            let (r, tall) = (s.o.island(Island::Music).unwrap(), (TALL as f32 * K) as usize);
            let (x0, w) = ((r.x * K) as usize - 30, (r.w * K) as usize + 60);
            let mut bgra = vec![];
            for f in &some {
                for y in 0..tall {
                    for x in x0..x0 + w {
                        let (p, t) = (f.at(x, y), (x - x0) as f32 / w as f32);
                        let k = 1.0 - p[3] as f32 / 255.0;
                        bgra.extend([p[0] as f32 + (150.0 - 20.0 * t) * k, p[1] as f32 + (120.0 - 20.0 * t) * k, p[2] as f32 + (90.0 + 80.0 * t) * k].map(|v| v.min(255.0) as u8));
                        bgra.push(255);
                    }
                }
            }
            let p = Pixels { w: w as u32, h: (tall * some.len()) as u32, bgra };
            smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("{name}-{theme}.png")), &p).unwrap();
        }
    }
}

/// Every frame of `film` in which the widget has changed, side by side.
fn changes(name: &str, film: &[Frame], r: Rect, cols: usize) {
    let r = rect(r.x, r.y - (SCREEN.1 - TALL) as f32, r.w, r.h);
    let light = |f: &Frame| (r.y as usize..r.bottom() as usize).flat_map(|y| (r.x as usize..r.right() as usize).map(move |x| (x, y))).map(|(x, y)| f.at(x, y)[1] as f32).collect::<Vec<_>>();
    let mut some = vec![(&film[0], light(&film[0]))];
    for f in film {
        let now = light(f);
        if now.iter().zip(&some.last().unwrap().1).map(|(a, b)| (a - b).abs()).sum::<f32>() > 6000.0 {
            some.push((f, now));
        }
    }
    sheet(name, &some.iter().map(|s| s.0).collect::<Vec<_>>(), r, cols);
}
/// Another player takes the place of the one before: a film with its wide picture and no next songs, and back. All of it is one
/// movement, there is always a picture, and what stays does not move by itself.
#[test]
#[ignore = "needs a desktop; writes films"]
fn from_player_to_player() {
    on_stage();
    let start = |pins: bool| {
        let mut st = wide(&[]);
        song(&mut st, NAMES[0], "Ada", Some(TONES[0]));
        queue(&mut st, &[1, 2, 3]);
        st.lists = pins;
        crate::render::second(&mut st);
        st
    };
    // The bar, as the program leaves it when that player is shown.
    let to_film = |st: &mut State| {
        crate::render::film(st);
        crate::render::second(st);
        if !st.lists {
            queue(st, &[]);
        }
        st.train.set(st.track.as_ref().map(|t| t.title.as_str()), &[]);
    };
    let to_song = |st: &mut State| {
        song(st, NAMES[0], "Ada", Some(TONES[0]));
        st.track.as_mut().unwrap().app = "Spotify.exe".into();
        crate::render::second(st);
        if !st.lists {
            queue(st, &[1, 2, 3]);
        }
    };
    let row = [("a0", color(0)), ("a2", color(2))];
    let run = |name: &str, st: State, cues: Vec<Cue>| {
        let mut s = Set::new(st).unwrap();
        let film = s.play(&cues).unwrap();
        println!("== {name}, {} frames", film.len());
        let r = s.music();
        changes(name, &film, rect(r.x - 30.0, r.y, 560.0, r.h), 2);
        one_movement(name, &film, &row);
        // In the place of the picture there is something at any time, and it is never empty for two frames.
        let ink = |f: &Frame| {
            let x = f.find(color(2), 40.0).unwrap().0 as usize;
            (x + 40..x + 60).flat_map(|x| (22..TALL as usize - 22).map(move |y| (x, y))).filter(|(x, y)| f.at(*x, *y)[..3].iter().any(|v| *v > 50)).count()
        };
        let inks: Vec<_> = film.iter().map(ink).collect();
        println!("{name}: picture {inks:?}");
        assert!(inks.iter().all(|i| *i > 100), "{name}: for a moment there is no picture");
        film
    };
    let cue = |ms: u64, f: Box<dyn Fn(&mut State)>| -> Cue { (ms, topic::MEDIA, f) };
    run("song to film", start(false), vec![cue(30, Box::new(to_film))]);
    let mut st = start(false);
    to_film(&mut st);
    run("film to song", st, vec![cue(30, Box::new(to_song))]);
    run("there and back again", start(false), vec![cue(30, Box::new(to_film)), cue(140, Box::new(to_song))]);
    // The playlists are as useful as before.
    let f = run("beside playlists", start(true), vec![cue(30, Box::new(to_film))]);
    let last = f.last().unwrap();
    assert!((1..4).all(|i| last.find(tone(i), 40.0).is_some()), "they stay");

    // With the buttons out, from the menu.
    let mut st = start(true);
    st.controls = Some(Controls { monitor: 1, w: 400.0, at: 1.0 });
    run("with other buttons", st, vec![cue(30, Box::new(to_film))]);

    // One that comes and goes: only its sign does, and the song goes on where it was.
    let mut st = start(false);
    let others = std::mem::take(&mut st.track.as_mut().unwrap().others);
    let film = run("a second one", st, vec![cue(30, Box::new(move |st| st.track.as_mut().unwrap().others = others.clone())), cue(900, Box::new(|st| st.track.as_mut().unwrap().others.clear()))]);
    // Its sign is a grey square. It never shows closer to the first cover than it will be.
    for f in &film {
        let (mid, w) = f.find(tone(1), 40.0).unwrap();
        let (x, y) = ((mid - w / 2.0) as usize, TALL as usize / 2);
        assert!(
            (x - 6..x - 2).all(|x| f.at(x, y)[..3].iter().all(|v| *v < 45)),
            "the sign comes out from behind a cover at {} ms, {:?}",
            f.ms,
            (x - 12..x + 3).map(|x| f.at(x, y)).collect::<Vec<_>>()
        );
    }
    let wide = film.iter().map(|f| f.edges().1 - f.edges().0).fold(0.0, f32::max);
    assert!((wide - (film[0].edges().1 - film[0].edges().0) - 32.0).abs() <= 1.0, "it takes {wide}");
    let covers = |f: &Frame| [0, 1, 2, 3].map(|i| f.find(tone(i), 40.0));
    assert!(film.iter().all(|f| covers(f).iter().all(|c| c.is_some())), "nothing else goes");
    assert_eq!(covers(&film[0]), covers(film.last().unwrap()));

    // A stream has no length.
    let mut st = start(false);
    to_film(&mut st);
    let live = |st: &mut State| {
        let t = st.track.as_mut().unwrap();
        (t.title, t.artist, t.duration, t.live, t.can_seek) = ("From the Harbour, all day".into(), "Quiet Roads".into(), 0.0, true, false);
    };
    run("a stream", st, vec![cue(30, Box::new(live))]);
}
/// A title that is too long moves until its end can be read, and begins again. Its beginning and its end are never there at once.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_long_title_passes() {
    on_stage();
    let mut st = wide(&[]);
    crate::render::film(&mut st);
    // An `M` at the beginning and nowhere else, so it can be told from the rest.
    st.track.as_mut().unwrap().title = "MM the long way over the hills, as told by those who went".into();
    let mut s = Set::new(st).unwrap();
    s.o.refresh(&s.st, Motion::default(), &Shown::default(), topic::ALL).unwrap();
    let mut film = vec![];
    s.roll(14500, &mut film).unwrap();
    let (r, p) = (s.music(), crate::views::bar::wide_now(&s.st, s.music().h));
    let some: Vec<&Frame> = (0..28).filter_map(|i| film.iter().rev().find(|f| f.ms <= i as f32 * 500.0)).collect();
    sheet("a long title", &some, rect(r.x, r.y - (SCREEN.1 - TALL) as f32, r.w, r.h), 2);
    // Where the words end and before they begin nothing is ever cut: a column has no hard edge that the one beside it has not.
    let (x, y) = ((r.x + p.words.x) as usize, (r.y + p.words.y) as usize - (SCREEN.1 - TALL) as usize);
    let most = |f: &Frame, x: usize| (y..y + 20).map(|y| f.at(x, y)[1]).max().unwrap();
    for f in &film {
        assert!(most(f, x - 8) < 60, "it runs into the picture at {} ms", f.ms);
    }
}

/// The waves of the music glide from look to look, and still do so after a while. The clock of the compositor is not ours: once
/// they were ahead of all that is new after a second, and jumped fifteen times a second instead.
#[test]
#[ignore = "needs a desktop; measures"]
fn the_waves_glide_on() {
    on_stage();
    let gfx = Gfx::new().unwrap();
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: 60.0, Y: 60.0 }).unwrap();
    let w = smooth_compose::parts::Wave::new(&gfx, rect(5.0, 5.0, 50.0, 50.0), Color::WHITE).unwrap();
    stage.Children().unwrap().InsertAtTop(&w.visual).unwrap();
    let camera = Camera::new(stage).unwrap();
    // Two looks every 66 ms, as the program hears it.
    const LOOK: Duration = Duration::from_millis(33);
    let loud = |t: f32| -> [f32; 5] { std::array::from_fn(|i| ((t * (3.0 + i as f32 * 1.7)).sin() * 0.5 + 0.5).powi(2)) };
    let (mut film, mut n, begun) = (vec![], 0, Instant::now());
    camera
        .roll(16_000, &mut film, || {
            if begun.elapsed() >= 2 * n * LOOK {
                let t = 2.0 * n as f32 * LOOK.as_secs_f32();
                gfx.dance.steps(&[loud(t), loud(t + LOOK.as_secs_f32())], LOOK).unwrap();
                n += 1;
            }
        })
        .unwrap();
    // How high the bars are, all together.
    let tall = |f: &Frame| -> f32 { (0..5).flat_map(|i| (0..60).map(move |y| (y * 60 + 9 + i * 10) * 4)).map(|i| f.px[i] as f32 / 255.0).sum() };
    println!("the clock of the compositor goes {:.4} times as fast as ours", smooth_compose::pace::pace());
    let mut worst = usize::MAX;
    for s in 0..15 {
        let some: Vec<f32> = film.iter().filter(|f| (s as f32..s as f32 + 1.0).contains(&(f.ms / 1000.0))).map(tall).collect();
        let steps: Vec<f32> = some.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        let moves = steps.iter().filter(|s| **s > 0.05).count();
        println!("second {s:>2}: {:>3} pictures, {moves:>3} of them new, the largest step {:.1} px", some.len(), steps.iter().copied().fold(0.0, f32::max));
        if s > 0 {
            worst = worst.min(moves);
        }
    }
    // A film has 60 pictures a second at most, and there are 15 times two looks.
    assert!(worst > 35 && smooth_compose::pace::known(), "in one second there were only {worst} new pictures");
}

/// How many pictures the compositor makes for the timeline, and what this process does meanwhile.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_song_costs() {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    on_stage();
    let busy = || unsafe {
        let mut t = [Default::default(); 4];
        let [a, b, c, d] = &mut t;
        GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap();
        t[2..].iter().map(|t| t.dwLowDateTime as f64 / 1e4).sum::<f64>()
    };
    let mut st = wide(&[1, 2, 3]);
    st.track.as_mut().unwrap().position = 120.0;
    let mut set = Set::new(st).unwrap();
    set.play(&[]).unwrap();
    let mut spend = |name: &str, seconds: u64, on: bool, light: bool| {
        let (from, mut by_second) = (busy(), vec![]);
        for s in 0..seconds {
            if on {
                let Set { o, st, .. } = &mut set;
                let v = crate::views::bar::progress(st.track.as_ref().unwrap());
                o.with(st, Motion::default(), Slot::Bar(Island::Music), |cx, f| {
                    f.page.progress(cx, v)?;
                    if light && s % 8 == 0 {
                        f.page.shine()
                    } else {
                        Ok(())
                    }
                })
                .unwrap()
                .unwrap();
            }
            let end = Instant::now() + Duration::from_secs(1);
            let mut here = 0;
            while Instant::now() < end {
                pump();
                while let Ok(f) = set.camera.pool.TryGetNextFrame() {
                    here += 1;
                    let _ = f.Close();
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            by_second.push(here);
        }
        println!("{name}: {} frames in {seconds} s {by_second:?}, {:.1} ms of processor", by_second.iter().sum::<i32>(), busy() - from);
        by_second
    };
    assert_eq!(spend("paused", 6, false, false), [0; 6], "nothing moves, nothing is drawn");
    let dull = spend("playing, no light", 6, true, false);
    let bright = spend("playing", 16, true, true);
    // It had to catch up at first.
    assert!(dull[1..].iter().all(|n| (1..=2).contains(n)), "a step a second");
    assert!(bright[0] > 20 && bright[4..8].iter().all(|n| *n <= 2), "the light passes, and then there is rest");
}

#[test]
fn what_only_shines_through_is_not_the_cover() {
    let mut f = Frame { ms: 0.0, px: vec![0; (SCREEN.0 * TALL * 4) as usize] };
    let red = rgb(RED);
    let mut paint = |all: std::ops::Range<usize>| {
        for (x, y) in all.flat_map(|x| (20..50).map(move |y| (x, y))) {
            let i = (y * SCREEN.0 as usize + x) * 4;
            f.px[i..i + 4].copy_from_slice(&[red.b, red.g, red.r, 1.0].map(|v| (v * 255.0) as u8));
        }
    };
    // The cover, with something thin before it, and the edge of an app under a widget that is carried.
    [588..600, 606..618, 797..801].into_iter().for_each(&mut paint);
    assert_eq!(f.find(red, 40.0), Some((603.0, 30.0)));
}
/// Widgets that come, go, change their size or are carried.
#[test]
#[ignore = "needs a desktop; writes films"]
fn widgets_make_room() {
    on_stage();
    let few = || {
        let mut st = wide(&[]);
        st.cfg.bar.sizes.clear();
        st
    };
    let row = [("a0", color(0)), ("a2", color(2)), ("cover", rgb(RED))];
    let cue = |f: fn(&mut State)| -> Vec<Cue> { vec![(30, topic::ALL, Box::new(f))] };
    let sized = |i: Island, w: Width| {
        let mut st = few();
        st.cfg.bar.sizes.insert(i, w);
        st
    };
    let mut arranging = few();
    arranging.arranging = Some(1);
    let mut carried = few();
    (carried.arranging, carried.held) = (Some(1), Some(Island::Github));
    for (name, st, cues) in [
        ("taken off", few(), cue(|st| st.cfg.bar.remove(Island::Github))),
        ("put back", few(), cue(|st| st.cfg.bar.order.insert(2, Island::Disk))),
        ("the music gets wide", few(), cue(|st| _ = st.cfg.bar.sizes.insert(Island::Music, Width::Wide))),
        ("the music gets small", sized(Island::Music, Width::Wide), cue(|st| _ = st.cfg.bar.sizes.insert(Island::Music, Width::Compact))),
        ("the memory gets wide", few(), cue(|st| _ = st.cfg.bar.sizes.insert(Island::Memory, Width::Wide))),
        ("sized while arranging", arranging, cue(|st| _ = st.cfg.bar.sizes.insert(Island::Memory, Width::Wide))),
    ] {
        let film = Set::new(st).unwrap().play(&cues).unwrap();
        show(name, &film, &row);
        one_movement(name, &film, &row);
    }
    // The others make room while it is still in the hand, and pass under it. Then it is let go.
    let cues: Vec<Cue> = vec![(30, topic::ALL, Box::new(|st| st.cfg.bar.order.swap(1, 3))), (600, topic::ALL, Box::new(|st| st.held = None))];
    let film = Set::new(carried).unwrap().play(&cues).unwrap();
    let late = film.iter().position(|f| f.ms > 580.0).unwrap();
    show("carried", &film[..late], &row);
    one_movement("carried", &film[..late], &row[2..]);
    show("let go", &film[late..], &row);
    one_movement("let go", &film[late..], &row);
}
const RED: u32 = 0xc84060;
const GREEN: u32 = 0x40c860;
const OLIVE: u32 = 0x90a040;
fn songs(row: &[(&'static str, Color)]) -> Vec<(&'static str, Color)> {
    row.iter().copied().chain([("old", rgb(RED)), ("new", rgb(GREEN))]).collect()
}
/// The picture moves with the row and is never cut, there are always words, and nothing changes after all is at rest.
fn one_song(name: &str, film: &[Frame], row: &[(&'static str, Color)]) {
    show(name, film, &songs(row));
    one_movement(name, film, row);
    let (first, last) = (&film[0], film.last().unwrap());
    let off = |f: &Frame, c: u32| f.find(rgb(c), 40.0).map(|(x, w)| (x - f.find(row[0].1, 40.0).unwrap().0, w));
    let (at, wide) = off(first, RED).unwrap();
    for f in film {
        // Wider than that is not the picture: half way between two colours lies a third, and other things have it.
        for (x, w) in [RED, GREEN, OLIVE].iter().filter_map(|c| off(f, *c)).filter(|w| w.1 <= wide + 2.0) {
            assert!((x - at).abs() <= 1.5 && w >= wide - 2.0, "{name}: the picture is {w} wide and {} px off at {} ms", x - at, f.ms);
        }
    }
    // How much there is to read in the place where every title has something.
    let ink = |f: &Frame| {
        let x = (f.find(row[0].1, 40.0).unwrap().0 + at) as usize + 22;
        (x..x + 14).flat_map(|x| (16..TALL as usize - 16).map(move |y| (x, y))).map(|(x, y)| f.at(x, y)[..3].iter().map(|v| *v as f32).fold(0.0, f32::max) - 60.0).map(|v| v.max(0.0)).sum::<f32>()
    };
    // One turns into the other, so both are faint for a frame, but not for two.
    let least = film.windows(2).map(|f| ink(&f[0]).max(ink(&f[1]))).fold(f32::MAX, f32::min);
    assert!(least > ink(first).min(ink(last)) * 0.1, "{name}: for a moment there is nothing to read: {least}");
    println!("{name}: words {:.0} → {least:.0} → {:.0}: {:?}", ink(first), ink(last), film.iter().map(|f| ink(f) as i32).collect::<Vec<_>>());
}
fn show(name: &str, film: &[Frame], cols: &[(&str, Color)]) {
    table(name, film, cols);
    strip(name, film, 1, 26);
}
/// Nothing jumps, and all come to rest at the same time.
fn one_movement(name: &str, film: &[Frame], cols: &[(&str, Color)]) {
    moves(name, film, cols, true, 0.0)
}
/// `edges`: also those of the dock. `bound`: how far they set out to go, if they turned around before they were there: the
/// spring is as fast as that way is long, and not as the part of it they went.
fn moves(name: &str, film: &[Frame], cols: &[(&str, Color)], edges: bool, bound: f32) {
    // Where something passes over an app or a cover, as Start does on its way, the middle of what is left of it is not its
    // middle. Covers may change their size, but none is ever smaller than both what it was and what it gets.
    let whole = |name: &str, c: Color| {
        let all: Vec<_> = film.iter().filter_map(|f| f.find(c, 40.0).map(|(x, w)| (f.ms, x, w))).collect();
        let most = all.iter().map(|a| a.2).fold(0.0, f32::max);
        let least = all.first().zip(all.last()).map_or(0.0, |(a, b)| a.2.min(b.2));
        let seen = if name.starts_with('a') { most } else { least } - 2.0;
        all.into_iter().filter(|a| a.2 >= seen).map(|a| (a.0, a.1)).collect()
    };
    let mut ways: Vec<(&str, Vec<(f32, f32)>)> = cols.iter().map(|(n, c)| (*n, whole(n, *c))).collect();
    if edges {
        ways.push(("left", film.iter().map(|f| (f.ms, f.edges().0)).collect()));
        ways.push(("right", film.iter().map(|f| (f.ms, f.edges().1)).collect()));
    }
    let mut rests = vec![];
    for (n, way) in &ways {
        // One that goes is not there to the end.
        if way.last().is_none_or(|w| w.0 < film.last().unwrap().ms) {
            continue;
        }
        let end = way.last().unwrap().1;
        let far = way.iter().map(|w| (w.1 - end).abs()).fold(0.0, f32::max);
        // With two movements in one film the first may be longer than what is between the two places of rest.
        let (least, most) = way.iter().fold((f32::MAX, f32::MIN), |a, w| (a.0.min(w.1), a.1.max(w.1)));
        let long = (most - least).max(bound);
        for w in way.windows(2) {
            // As fast as the spring gets, half as much again, and a pixel for looking.
            let (step, time) = ((w[1].1 - w[0].1).abs(), (w[1].0 - w[0].0).min(100.0));
            assert!(step <= long * 0.0125 * time.max(16.0) + 1.0, "{name}: {n} jumps by {step} px in {time} ms at {} ms", w[1].0);
        }
        // On one spring all have the same share of their way before them at any time, and a pixel is a larger share of a
        // short way.
        if far > 12.0 {
            let near = (far * 0.03).max(1.0);
            let last = way.iter().rposition(|w| (w.1 - end).abs() > near);
            let rest = last.map_or(0.0, |i| way[i].0);
            // While something lay over it nobody could see it come to rest: some time until it was seen again, it did.
            let seen = last.and_then(|i| way.get(i + 1)).map_or(rest, |w| w.0);
            rests.push((*n, rest, if seen - rest > 40.0 { seen } else { rest }));
        }
    }
    println!("{name}: at rest {rests:?}");
    let (a, b) = rests.iter().fold((f32::MAX, 0.0f32), |a, r| (a.0.min(r.2), a.1.max(r.1)));
    assert!(b - a <= 70.0, "{name}: they come to rest at different times: {rests:?}");
}

/// Panels and docks over grounds that are hard on a shadow: small blocks, white, a photo, nearly black.
#[test]
#[ignore = "needs a desktop; writes pictures"]
fn shadows() {
    on_stage();
    let gfx = Gfx::new().unwrap();
    for k in [1.0f32, 1.25, 1.5] {
        let tile = ((350.0 * k) as usize, (300.0 * k) as usize);
        let (w, h) = (tile.0 * 4, tile.1 * 2);
        let photo = smooth_platform::image::load(r"C:\Windows\Web\Wallpaper\Windows\img0.jpg", 1600).unwrap();
        let mut ground = Pixels { w: w as u32, h: h as u32, bgra: Vec::with_capacity(w * h * 4) };
        for y in 0..h {
            for x in 0..w {
                let (bx, by) = (x / 9, y / 6);
                let noise = (bx.wrapping_mul(7919) ^ by.wrapping_mul(104729)).wrapping_mul(2654435761) >> 7 & 255;
                let c = match x / tile.0 {
                    0 => [[96, 88, 84], [120, 110, 104], [150, 136, 126], [58, 56, 54]][noise % 4],
                    1 => [255; 3],
                    2 => {
                        let i = ((y % tile.1 + 200) * photo.w as usize + x % tile.0 + 500) * 4;
                        [photo.bgra[i], photo.bgra[i + 1], photo.bgra[i + 2]]
                    }
                    _ => [34, 28, 26],
                };
                ground.bgra.extend([c[0], c[1], c[2], 255]);
            }
        }
        let c = &gfx.compositor;
        let stage = c.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: w as f32, Y: h as f32 }).unwrap();
        let add = |b: &Bitmap| {
            let l = gfx.layer().unwrap();
            l.paint(w as f32, h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0)).unwrap();
            l
        };
        let wall = add(&Bitmap::new(ground.w, ground.h, ground.bgra.clone()));
        stage.Children().unwrap().InsertAtTop(&wall.visual).unwrap();
        ground.blur(18);
        let blurred = add(&Bitmap::new(ground.w, ground.h, ground.bgra));
        let mut all = vec![];
        for i in 0..8 {
            let dark = i < 4;
            let st = crate::render::demo(dark, None, Some(rgb(0x7fb0ff)));
            let (x, y) = ((i % 4 * tile.0) as f32, (i / 4 * tile.1) as f32);
            let s = Overlay::shadow(&st);
            for (what, r, q, b) in [
                (Some(What::Windows("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into())), rect(47.0, 24.0, 256.0, 196.0), 24.0, Backdrop::Wallpaper(blurred.brush().cast().unwrap())),
                (None, rect(30.0, 250.0, 290.0, 42.0), 14.0, Backdrop::Slab),
            ] {
                let style = GlassStyle::new(&gfx, b, k, s).unwrap();
                let g = Glass::new(&gfx, (w as f32, h as f32)).unwrap();
                g.style(&style, &st.pal, Duration::ZERO).unwrap();
                let at = crate::surface::px(r, k).offset(x, y);
                g.move_to(Shape { rect: at, radius: q * k }, None).unwrap();
                g.show().unwrap();
                if let Some(what) = what {
                    let l = gfx.layer().unwrap();
                    let ctx = Ctx { docked: false, apps: 9, monitor: 1, w: 1400.0, h: 800.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
                    l.paint(r.w, r.h, k, |p| drop(crate::render::view(p, &st, ctx, &what, p.area()))).unwrap();
                    l.visual.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 }).unwrap();
                    g.content.Children().unwrap().InsertAtTop(&l.visual).unwrap();
                    all.push((None, Some(l)));
                }
                stage.Children().unwrap().InsertAtTop(&g.root).unwrap();
                all.push((Some((g, style)), None));
            }
        }
        let camera = Camera::new(stage).unwrap();
        let mut film = vec![];
        camera.roll(500, &mut film, || ()).unwrap();
        let bgra = film.pop().unwrap().px;
        if let Ok(dir) = std::env::var("SMOOTH_FILM") {
            smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("shadows-{}.png", k * 100.0)), &Pixels { w: w as u32, h: h as u32, bgra }).unwrap();
        }
    }
}

/// One of three screens: it is arranged, a widget goes and comes back, somebody asks about the others and hears yes.
#[test]
#[ignore = "needs a desktop; writes films"]
fn a_screen_is_arranged() {
    use smooth_core::config::BarStyle;
    on_stage();
    type Do = fn(&mut State);
    let arrange: Do = |st| st.arranging = Some(1);
    let ready: Do = |st| st.arranging = None;
    let off: Do = |st| st.cfg.bar.row.take_off(Island::Memory);
    let ask: Do = |st| {
        st.guests.others = Some((1, crate::resume::Asked { what: crate::resume::Ask::Others, apps: vec![], steps: smooth_core::guest::Steps::all() }));
    };
    let less: Do = |st| {
        st.guests.others = None;
        let plugs: Vec<_> = st.plugs.iter().cloned().map(|p| smooth_core::screens::Plug { main: p.monitor == 3, ..p }).collect();
        st.plugs = plugs.clone();
        st.cfg.bar.lighten(&plugs);
    };
    for style in [BarStyle::Dock, BarStyle::Islands] {
        for (name, before, cues) in [
            ("arranged", None, vec![(30, arrange)]),
            ("ready", Some(arrange), vec![(30, ready)]),
            ("one goes", None, vec![(30, off)]),
            ("one goes while arranging", Some(arrange), vec![(30, off)]),
            ("asked", None, vec![(30, ask)]),
            ("answered", Some(ask), vec![(30, less)]),
        ] {
            let name = format!("{} {name}", if style == BarStyle::Dock { "dock" } else { "islands" });
            if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !name.contains(&o)) {
                continue;
            }
            let mut st = scene();
            crate::render::desk(&mut st);
            st.cfg.bar.style = style;
            st.cfg.bar.order = vec![Island::Memory, Island::Apps, Island::Music, Island::System, Island::Status];
            st.cfg.bar.sizes.clear();
            if let Some(f) = before {
                f(&mut st);
            }
            let cues: Vec<Cue> = cues.into_iter().map(|(t, f)| (t, topic::ALL, Box::new(f) as Box<dyn Fn(&mut State)>)).collect();
            let film = Set::high(st, 1.0, 120).unwrap().play(&cues).unwrap();
            strip(&name, &film, 2, 16);
            let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / 1e4;
            println!("== {name}: {:?}", film.windows(2).map(|w| (w[1].ms as i32, far(&w[0], &w[1]) as i32)).collect::<Vec<_>>());
        }
    }
}

/// While nothing plays there is a button. A song takes its place, it comes back, and it goes when somebody does not want it: the bar
/// follows with its springs, and its end never leaps.
#[test]
#[ignore = "needs a desktop; writes films"]
fn some_music_is_put_on() {
    use smooth_core::config::Idle;
    on_stage();
    type Do = fn(&mut State);
    let ends: Do = |st| (st.track, st.lists) = (None, false);
    let plays: Do = |st| {
        st.track = crate::render::demo(true, None, None).track;
        song(st, "Northern Lights", "The Quiet Hours", Some(0xc84060));
    };
    let without: Do = |st| st.cfg.music.idle = Idle::Nothing;
    let with: Do = |st| st.cfg.music.idle = Idle::Button;
    for (name, before, cue) in [("a song comes", vec![ends], plays), ("the song ends", vec![], ends), ("the button goes", vec![ends], without), ("the button comes", vec![ends, without], with)] {
        let mut st = scene();
        (st.heard_out, st.lists) = (true, false);
        st.up_next.clear();
        before.iter().for_each(|f| f(&mut st));
        let film = Set::high(st, 1.0, 120).unwrap().play(&[(30, topic::ALL, Box::new(cue) as Box<dyn Fn(&mut State)>)]).unwrap();
        strip(name, &film, 3, 14);
        // The end of the bar on the line through its middle.
        let end = |f: &Frame| (0..SCREEN.0 as usize).rev().find(|x| f.at(*x, 88)[3] > 200).unwrap_or(0) as f32;
        let ends: Vec<f32> = film.iter().map(end).collect();
        let (from, to) = (ends[0], ends[ends.len() - 1]);
        let leap = film.windows(2).map(|w| (end(&w[1]) - end(&w[0])).abs() / (w[1].ms - w[0].ms).max(1.0) * 8.3).fold(0.0, f32::max);
        println!("{name}: the end goes from {from} to {to}, {} frames, at most {leap:.1} in 8 ms", film.len());
        assert!((from - to).abs() > 20.0 && leap < (from - to).abs() * 0.3, "{name} leaps");
    }
}

/// Two become one, and part again: also halfway, while arranging, and with Start, which leaves the apps for it.
#[test]
#[ignore = "needs a desktop; writes films"]
fn widgets_join() {
    use smooth_core::config::BarStyle;
    on_stage();
    let row = [("a0", color(0)), ("a2", color(2)), ("cover", rgb(RED))];
    type Do = fn(&mut State);
    let join: Do = |st| st.cfg.bar.join(Island::Music, Island::Status, false);
    let part: Do = |st| st.cfg.bar.separate(Island::Music);
    let start: Do = |st| st.cfg.bar.join(Island::Start, Island::Status, false);
    let home: Do = |st| st.cfg.bar.separate(Island::Start);
    let none: Do = |_| {};
    let arrange: Do = |st| st.arranging = Some(1);
    let hold: Do = |st| (st.arranging, st.held) = (Some(1), Some(Island::Music));
    let offer: Do = |st| st.joining = Some((Island::Music, Island::Status, false));
    let take_back: Do = |st| st.joining = None;
    let quiet: Do = |st| (st.track, st.cover) = (None, None);
    for style in [BarStyle::Dock, BarStyle::Islands] {
        for (name, before, cues) in [
            ("join", none, vec![(30, join)]),
            ("part", join, vec![(30, part)]),
            ("join and part halfway", none, vec![(30, join), (90, part)]),
            ("part and join halfway", join, vec![(30, part), (90, join)]),
            ("start joins", none, vec![(30, start)]),
            ("start goes home", start, vec![(30, home)]),
            ("start turns around", none, vec![(30, start), (90, home)]),
            ("the song ends", join, vec![(30, quiet)]),
            ("arranging", join, vec![(30, arrange)]),
            ("offered", hold, vec![(30, offer)]),
            ("offered and not", hold, vec![(30, offer), (110, take_back)]),
        ] {
            let name = format!("{} {name}", if style == BarStyle::Dock { "dock" } else { "islands" });
            if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !name.contains(&o)) {
                continue;
            }
            let mut st = scene();
            st.cfg.bar.style = style;
            st.cfg.bar.order = vec![Island::Memory, Island::Apps, Island::System, Island::Music, Island::Status];
            st.cfg.bar.sizes.clear();
            before(&mut st);
            let cues: Vec<Cue> = cues.into_iter().map(|(t, f)| (t, topic::ALL, Box::new(f) as Box<dyn Fn(&mut State)>)).collect();
            let film = Set::new(st).unwrap().play(&cues).unwrap();
            strip(&name, &film, 1, 22);
            // How much of the picture changes from one frame to the next, of all that changes.
            let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / 1e4;
            println!("== {name}: {:?}", film.windows(2).map(|w| (w[1].ms as i32, far(&w[0], &w[1]) as i32)).collect::<Vec<_>>());
            if !name.contains("halfway") && !name.contains("around") && !name.contains("not") && !name.contains("offered") && !name.contains("arranging") {
                moves(&name, &film, if name.contains("ends") { &row[..2] } else { &row }, style == BarStyle::Dock, 0.0);
            }
        }
    }
}
