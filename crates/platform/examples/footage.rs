use smooth_core::backdrop::*;
use smooth_platform::{footage::*, image};
use std::path::Path;
fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = Path::new(&a[0]);
    for f in &a[1..] {
        let n = Path::new(f).file_name().unwrap().to_string_lossy().into_owned();
        let t = std::time::Instant::now();
        let r = look(f, 1024);
        println!("{n}: look {:?} {:?}", t.elapsed(), r.as_ref().map(|r| r.0));
        let Ok((i, p)) = r else { continue };
        let _ = image::save_png(&out.join(format!("{n}.look.png")), &p);
        if i.film {
            let t = std::time::Instant::now();
            let r = strip(f, 12, 72, |k, p| {
                let _ = image::save_png(&out.join(format!("{n}.{k}.png")), &p);
                true
            });
            println!("  strip {:?} {r:?}", t.elapsed());
        }
        if i.round {
            let t = std::time::Instant::now();
            println!("  playable {:?} {:?}", playable(f, &out.join(format!("{n}.play.mp4")), 1280, &mut |_| true), t.elapsed());
        }
        let t = std::time::Instant::now();
        let o = Order { cut: Cut { x: 0.5, y: 0.42, zoom: 1.2 }.kept((i.w as f32, i.h as f32)), part: Part::first(i.secs), wide: 1440 };
        let r = make(f, &o, &out.join(format!("{n}.still.jpg")), &out.join(format!("{n}.made.mp4")), &mut |_| true);
        println!("  make {:?} {:?}", t.elapsed(), r.map(|r| r.1));
    }
}
