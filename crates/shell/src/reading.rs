//! Draws pictures like those people copy and has Windows read them, see `smooth_platform::ocr`.
use smooth_compose::{Align, Gfx, Painter, TextStyle};
use smooth_core::color::{rgb, Color};
use smooth_core::rect;
use smooth_platform::image::{save_png, Pixels};
use smooth_platform::ocr;
use std::time::Instant;
use windows::Win32::System::WinRT::*;

fn line(p: &mut Painter, x: f32, y: f32, size: f32, color: Color, s: &str) {
    p.text(s, rect(x, y, 12000.0, size * 1.6), TextStyle { size, weight: 400, align: Align::Left, color, wrap: false });
}

fn picture(gfx: &std::rc::Rc<Gfx>, name: &str, w: u32, h: u32, draw: impl FnOnce(&mut Painter)) -> std::path::PathBuf {
    let bgra = gfx.offscreen(w, h, 1.0, draw).unwrap();
    let path = std::env::temp_dir().join(format!("buttersmooth-reading-{name}-{}.png", std::process::id()));
    save_png(&path, &Pixels { w, h, bgra }).unwrap();
    path
}

/// Without accents and case, so that one missed dot does not fail the whole line. A Windows that reads English alone sees "å" in "â".
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

#[test]
fn drawn_pictures_are_read() {
    // What `--render` sets up too, or nothing can be drawn.
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let gfx = Gfx::new().unwrap();
    let ground = |p: &mut Painter, c: u32| p.fill(p.area(), 0.0, rgb(c));
    eprintln!("largest side Windows takes: {}", windows::Media::Ocr::OcrEngine::MaxImageDimension().unwrap());
    let pictures: [(&str, std::path::PathBuf, &[&str]); 7] = [
        (
            "small dark screenshot",
            picture(&gfx, "dark", 460, 150, |p| {
                ground(p, 0x1e1e22);
                line(p, 14.0, 12.0, 12.0, rgb(0xf0f0f2), "Build failed with 2 errors");
                line(p, 14.0, 38.0, 11.0, rgb(0x9a9aa2), "error: cannot find value `total` in this scope");
                line(p, 14.0, 58.0, 11.0, rgb(0x9a9aa2), "--> src/main.rs:42:17");
                line(p, 14.0, 92.0, 12.0, rgb(0x6cb6ff), "https://doc.rust-lang.org/error_codes");
                line(p, 14.0, 120.0, 10.0, rgb(0x6e6e76), "Press any key to close this window");
            }),
            &["build failed", "cannot find value", "src/main.rs", "rust-lang", "close this window"],
        ),
        (
            "whole screen",
            picture(&gfx, "screen", 1920, 1080, |p| {
                ground(p, 0x17171b);
                line(p, 24.0, 16.0, 12.0, rgb(0xc8c8d0), "File  Edit  Selection  View  Terminal  Help");
                for n in 0..30 {
                    line(p, 340.0, 80.0 + n as f32 * 22.0, 13.0, rgb(0x8a8a94), &format!("let total_{n} = read_line(input, {n}); // keeps the running sum"));
                }
                line(p, 1500.0, 1040.0, 12.0, rgb(0xa0a0aa), "Ln 42, Col 17   UTF-8   Windows");
            }),
            &["selection", "terminal", "running sum", "windows"],
        ),
        (
            "French accents",
            picture(&gfx, "french", 620, 190, |p| {
                ground(p, 0xfbfbfd);
                line(p, 20.0, 16.0, 17.0, rgb(0x16161a), "Réunion décalée à l’été prochain");
                line(p, 20.0, 56.0, 13.0, rgb(0x33333a), "Voici les numéros : 06 12 34 56 78, où ça ?");
                line(p, 20.0, 82.0, 13.0, rgb(0x33333a), "L’hôtel Château-Rêve est à côté de la forêt.");
                line(p, 20.0, 108.0, 13.0, rgb(0x33333a), "Merci de répondre avant mercredi 14 août.");
            }),
            &["reunion decalee", "numeros", "06 12 34 56 78", "chateau", "foret", "aout"],
        ),
        (
            "two columns",
            picture(&gfx, "columns", 900, 260, |p| {
                ground(p, 0xffffff);
                for (i, (left, right)) in [
                    ("Ingredients", "Preparation"),
                    ("200 g of flour", "Heat the oven first."),
                    ("3 fresh eggs", "Whisk eggs with sugar."),
                    ("120 g of sugar", "Fold in the flour."),
                    ("A pinch of salt", "Bake for thirty minutes."),
                ]
                .iter()
                .enumerate()
                {
                    let y = 24.0 + i as f32 * 40.0;
                    line(p, 30.0, y, 16.0, rgb(0x222228), left);
                    line(p, 500.0, y, 16.0, rgb(0x222228), right);
                }
            }),
            &["200 g of flour", "whisk eggs", "pinch of salt", "thirty minutes"],
        ),
        (
            "very large",
            picture(&gfx, "large", 12000, 7000, |p| {
                p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0xf4ecdc)), (1.0, rgb(0xd8e4f0))], true);
                line(p, 600.0, 800.0, 420.0, rgb(0x20202a), "Grand concert au parc");
                line(p, 600.0, 2400.0, 220.0, rgb(0x20202a), "Samedi 21 juin à partir de 18 heures");
                line(p, 600.0, 5200.0, 130.0, rgb(0x404050), "Entrée libre, buvette sur place");
            }),
            &["grand concert", "samedi 21 juin", "buvette"],
        ),
        ("see-through", picture(&gfx, "clear", 420, 90, |p| line(p, 16.0, 26.0, 20.0, rgb(0x101014), "Invoice number 2024-117")), &["invoice number", "2024"]),
        (
            "no text",
            picture(&gfx, "none", 800, 500, |p| {
                p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true);
                p.fill(rect(120.0, 90.0, 260.0, 260.0), 130.0, rgb(0xf2c14e));
                p.fill(rect(420.0, 220.0, 280.0, 200.0), 24.0, rgb(0x2f6f62));
            }),
            &[],
        ),
    ];
    for (name, path, wanted) in &pictures {
        let start = Instant::now();
        let at = path.to_str().unwrap().to_string();
        let read = std::thread::spawn(move || ocr::read(&std::fs::read(at).unwrap())).join().unwrap();
        let took = start.elapsed();
        let _ = std::fs::remove_file(path);
        // A computer may have no language that Windows can read, such as a bare build server.
        let text = match read {
            Ok(t) => t,
            Err(ocr::Failed::NoLanguage) => return eprintln!("no text reading on this computer"),
            Err(e) => panic!("{name}: {e:?}"),
        };
        eprintln!("== {name}: {} ms\n{text}", took.as_millis());
        if wanted.is_empty() {
            assert_eq!(text, "", "{name}");
        }
        for w in *wanted {
            assert!(plain(&text).contains(w), "{name}: no {w:?} in\n{text}");
        }
    }
}
