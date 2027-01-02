//! What the single things cost that are asked of the compositor, fifteen times a second each, on three windows and with nothing
//! else going on. To paint one letter costs five times as much as to show a picture that is there.
//! `cargo test -p smooth-compose --profile fast what_each_thing_costs -- --ignored --nocapture`, `SMOOTH_ONLY` for some of them.
use crate::parts::Wave;
use crate::Gfx;
use smooth_shapes::color::Color;
use smooth_shapes::rect;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::*;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
}
fn cycles() -> f64 {
    let mut n = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
    n as f64
}
fn per_ms() -> f64 {
    let go = |_| {
        let (n, t) = (cycles(), Instant::now());
        while t.elapsed() < Duration::from_millis(5) {}
        (cycles() - n) / (t.elapsed().as_secs_f64() * 1000.0)
    };
    (0..10).map(go).fold(f64::MAX, f64::min)
}

#[test]
#[ignore = "needs a desktop; measures"]
fn what_each_thing_costs() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let gfx = Gfx::new()?;
        let c = &gfx.compositor;
        let mut kept = vec![];
        let mut hosts = vec![];
        for n in 0..3 {
            let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, -30000 + n * 3000, -20000, 2560, 1440, None, None, None, None)?;
            let _ = ShowWindow(h, SW_SHOWNA);
            let t = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
            let root = c.CreateContainerVisual()?;
            t.SetRoot(&root)?;
            let w = Wave::new(&gfx, rect(100.0, 100.0, 20.0, 16.0), Color::WHITE)?;
            root.Children()?.InsertAtTop(&w.visual)?;
            kept.push((t, w));
            hosts.push(root);
        }
        let icons: Vec<_> = (0..6).map(|_| gfx.layer()).collect::<Result<_>>()?;
        for (i, l) in icons.iter().enumerate() {
            l.paint(16.0, 16.0, 1.0, |p| p.fill(p.area(), 4.0, Color::WHITE.alpha(0.2 + i as f32 * 0.1)))?;
            if i < 3 {
                hosts[i].Children()?.InsertAtTop(&l.visual)?;
            }
        }
        let shared = c.CreateSurfaceBrushWithSurface(&icons[0].picture().unwrap())?;
        for h in &hosts {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: 16.0, Y: 16.0 })?;
            v.SetOffset(Vector3 { X: 300.0, Y: 100.0, Z: 0.0 })?;
            v.SetBrush(&shared)?;
            h.Children()?.InsertAtTop(&v)?;
        }
        let lone = c.CreateSpriteVisual()?;
        lone.SetSize(Vector2 { X: 16.0, Y: 16.0 })?;
        hosts[0].Children()?.InsertAtTop(&lone)?;
        lone.SetBrush(&c.CreateColorBrush()?)?;
        static EVERY: AtomicU32 = AtomicU32::new(0);
        let host = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
        let me = GetCurrentThreadId();
        std::thread::spawn(move || loop {
            match EVERY.load(Relaxed) {
                0 => std::thread::sleep(Duration::from_millis(20)),
                n => {
                    std::thread::sleep(Duration::from_millis(n as u64));
                    let _ = PostThreadMessageW(me, WM_APP, WPARAM(0), LPARAM(0));
                }
            }
        });
        let per = per_ms();
        let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
        let fine = [128u8; 16 * 16 * 4];
        for name in ["nothing", "message", "waves", "a number", "a number in three", "another picture", "paint one", "paint three", "copy one", "copy three"] {
            if !only.is_empty() && !only.split(',').any(|o| o == name) {
                continue;
            }
            let begun = Instant::now();
            let (mut from, mut was, mut woke, mut n) = (None, 0.0, 0, 0usize);
            EVERY.store(if name == "nothing" { 0 } else { 66 }, Relaxed);
            while begun.elapsed() < Duration::from_millis(2600) {
                if from.is_none() && begun.elapsed() > Duration::from_millis(300) {
                    (from, was, woke) = (Some(Instant::now()), cycles(), 0);
                }
                let mut m = MSG::default();
                SetTimer(Some(host), 1, 500, None);
                let _ = GetMessageW(&mut m, None, 0, 0);
                woke += 1;
                let mut told = false;
                loop {
                    told |= m.message == WM_APP;
                    DispatchMessageW(&m);
                    if !PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        break;
                    }
                }
                if !told {
                    continue;
                }
                n += 1;
                let look = |t: f32| -> [f32; 5] { std::array::from_fn(|i| ((t * (3.0 + i as f32 * 1.7)).sin() * 0.5 + 0.5).powi(2)) };
                let t = n as f32 * 0.066;
                match name {
                    "waves" => gfx.dance.steps(&[look(t), look(t + 0.033)], Duration::from_millis(33))?,
                    "a number" => lone.SetOffset(Vector3 { X: n as f32, Y: 0.0, Z: 0.0 })?,
                    "a number in three" => icons[..3].iter().try_for_each(|l| l.visual.SetOffset(Vector3 { X: n as f32, Y: 0.0, Z: 0.0 }))?,
                    "another picture" => shared.SetSurface(&icons[3 + n % 3].picture().unwrap())?,
                    "paint one" | "paint three" => {
                        for l in &icons[..if name == "paint one" { 1 } else { 3 }] {
                            l.paint(16.0, 16.0, 1.0, |p| p.fill(p.area(), 4.0, Color::WHITE.alpha((n % 9) as f32 / 9.0)))?;
                        }
                    }
                    "copy one" | "copy three" => {
                        for l in &icons[..if name == "copy one" { 1 } else { 3 }] {
                            let s: ICompositionDrawingSurfaceInterop = l.picture().unwrap().cast()?;
                            let mut at = POINT::default();
                            let t: ID3D11Texture2D = s.BeginDraw(None, &mut at)?;
                            let to = D3D11_BOX { left: at.x as u32, top: at.y as u32, front: 0, right: at.x as u32 + 16, bottom: at.y as u32 + 16, back: 1 };
                            t.GetDevice()?.GetImmediateContext()?.UpdateSubresource(&t, 0, Some(&to), fine.as_ptr() as _, 64, 0);
                            s.EndDraw()?;
                        }
                    }
                    _ => {}
                }
            }
            let time = from.unwrap().elapsed().as_secs_f64();
            println!("{name:<18} {:>6.2} ms/s, the thread wakes up {:>5.1} times a second", (cycles() - was) / per / time, woke as f64 / time);
        }
        drop(kept);
    }
    Ok(())
}

/// Whether a spring that has come to rest still wakes this thread, as an open pull request to Smooth (#2123) has seen on Windows 10. In
/// windows that show nothing: none at all, one beside the screens, and one of a few empty pixels on it.
/// `cargo test -p smooth-compose what_a_spring_at_rest_costs -- --ignored --nocapture`
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_spring_at_rest_costs() -> Result<()> {
    use crate::glass::{drive, go, put};
    use smooth_motion::{Animated, Spring};
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let gfx = Gfx::new()?;
        let c = &gfx.compositor;
        let dc = GetDC(None);
        println!("the screen has {} pictures a second", GetDeviceCaps(Some(dc), VREFRESH));
        ReleaseDC(None, dc);
        let per = per_ms();
        // How often the thread is woken, how many messages that is, and how long the process works, each for a second.
        let look = |what: &str, time: u64| {
            let (begun, was, mut woke, mut heard) = (Instant::now(), cycles(), 0u32, 0u32);
            let time = Duration::from_millis(time);
            while let Some(left) = time.checked_sub(begun.elapsed()).filter(|l| l.as_millis() > 0) {
                if MsgWaitForMultipleObjectsEx(None, left.as_millis() as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_TIMEOUT {
                    break;
                }
                woke += 1;
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    heard += 1;
                    DispatchMessageW(&m);
                }
            }
            let s = begun.elapsed().as_secs_f64();
            println!("  {what:<34} woken {:>6.1}, messages {:>6.1}, {:>6.2} ms of work, each second", woke as f64 / s, heard as f64 / s, (cycles() - was) / per / s);
        };
        let on = Spring::new(18.0, 0.9);
        for (place, at) in [("no window", None), ("a window beside the screens", Some((-30000, 400))), ("a window on the screen", Some((0, 8)))] {
            println!("{place}");
            let v = c.CreateSpriteVisual()?;
            let _shown = match at {
                Some((x, size)) => {
                    let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
                    let h = CreateWindowExW(ex, w!("STATIC"), w!(""), WS_POPUP, x, 0, size, size, None, None, None, None)?;
                    let _ = ShowWindow(h, SW_SHOWNA);
                    let t = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
                    let root = c.CreateContainerVisual()?;
                    t.SetRoot(&root)?;
                    v.SetSize(Vector2 { X: 4.0, Y: 4.0 })?;
                    root.Children()?.InsertAtTop(&v)?;
                    Some((t, h))
                }
                None => None,
            };
            look("before", 1000);
            go(&v, h!("Offset.X"), Some(0.0), 60.0, Some(on), Duration::ZERO)?;
            look("a spring moves", 400);
            look("(it comes to rest)", 1600);
            look("one spring at rest", 1500);
            put(&v, h!("Offset.X"), 60.0)?;
            look("(put)", 200);
            look("after put", 1000);
            let props = c.CreatePropertySet()?;
            let names = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e"), h!("f"), h!("g"), h!("h")];
            for n in names {
                props.InsertScalar(n, 0.0)?;
                drive(c, &props, n, &mut Animated::new(0.0), 60.0, Some(on), Instant::now())?;
            }
            look("(eight more move)", 2000);
            look("eight springs at rest", 1500);
            names.iter().try_for_each(|n| props.StopAnimation(n))?;
            look("(stopped)", 200);
            look("after they were stopped", 1000);
            if let Some((_, h)) = _shown {
                let _ = DestroyWindow(h);
            }
        }
    }
    Ok(())
}
