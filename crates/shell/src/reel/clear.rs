// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Glass and shadow as the compositor really makes them: on a bright and a dark wallpaper, and whether the curve of `Veil` is the one the
//! contrast is worked out with.
use super::*;
use smooth_compose::effect::Effect;
use smooth_core::color::Veil;
use smooth_core::config::{Edge, Shadow, Theme};
use smooth_core::zones::Ready;

const WIDE: (i32, i32) = (1920, 1080);

fn over(f: &Frame, wall: &Pixels, top: usize) -> Pixels {
    let ground = &wall.bgra[top * wall.w as usize * 4..][..f.px.len()];
    let mut bgra = Vec::with_capacity(f.px.len());
    for (p, g) in f.px.as_chunks::<4>().0.iter().zip(ground.as_chunks::<4>().0) {
        let k = 255 - p[3] as u32;
        bgra.extend([0, 1, 2].map(|i| (p[i] as u32 + g[i] as u32 * k / 255).min(255) as u8));
        bgra.push(255);
    }
    Pixels { w: wall.w, h: (f.px.len() / 4 / wall.w as usize) as u32, bgra }
}
fn wallpaper(name: &str) -> Pixels {
    let all = WIDE.0 as usize * WIDE.1 as usize * 4;
    match name {
        "white" => Pixels { w: 1920, h: 1080, bgra: vec![255; all] },
        path => {
            let p = smooth_platform::image::load(path, 1920).unwrap();
            // Its middle, as large as the screen.
            let mut bgra = Vec::with_capacity(all);
            for y in 0..1080 {
                for x in 0..1920 {
                    let i = ((y * p.h as usize / 1080) * p.w as usize + x * p.w as usize / 1920) * 4;
                    bgra.extend(&p.bgra[i..i + 4]);
                }
            }
            Pixels { w: 1920, h: 1080, bgra }
        }
    }
}

#[test]
#[ignore = "needs a desktop; writes pictures"]
fn glass_and_shadow() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let walls = [("clair", std::env::var("SMOOTH_BRIGHT").unwrap_or("white".into())), ("sombre", std::env::var("SMOOTH_DARK").unwrap_or("white".into())), ("blanc", "white".into())];
    for (name, path) in walls {
        let wall = wallpaper(&path);
        let mut soft = wall.shrink(240, 135);
        soft.blur(9);
        let soft = Bitmap::new(soft.w, soft.h, soft.bgra);
        for (dark, edge) in [(true, Edge::Bottom), (false, Edge::Bottom), (true, Edge::Top), (false, Edge::Top)] {
            let mut rows: Vec<u8> = vec![];
            let cases = [(0.0, Shadow::Normal), (0.0, Shadow::Soft), (0.0, Shadow::None), (0.51, Shadow::Normal), (1.0, Shadow::Normal), (1.0, Shadow::None)];
            for (clear, shadow) in cases {
                let mut st = crate::render::demo(dark, None, Some(smooth_core::color::BUTTER));
                crate::render::pick(&mut st, "dock").unwrap();
                st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
                st.cfg.bar.ready(Ready::Windows);
                st.cfg.bar.edge = edge;
                (st.code, st.attention) = (None, Default::default());
                st.cfg.look.theme = if dark { Theme::Dark } else { Theme::Light };
                st.cfg.look.clear(clear);
                st.cfg.look.shadow = shadow;
                st.pal = st.colours(&st.cfg.look);
                let tall = 100.0;
                let top = if edge == Edge::Top { 0.0 } else { WIDE.1 as f32 - tall };
                let mut s = Set::part(st, 1.0, WIDE, rect(0.0, top, WIDE.0 as f32, tall)).unwrap();
                s.o.restyle(&s.st, s.motion, clear == 0.0, Some(&soft), Duration::ZERO).unwrap();
                let film = s.play(&[]).unwrap();
                rows.extend(over(film.last().unwrap(), &wall, top as usize).bgra);
            }
            let side = if edge == Edge::Top { "haut" } else { "bas" };
            let file = format!("{name}-{}-{side}.png", if dark { "sombre" } else { "clair" });
            smooth_platform::image::save_png(&std::path::Path::new(&dir).join(file), &Pixels { w: 1920, h: 100 * cases.len() as u32, bgra: rows }).unwrap();
        }
    }
}

/// Every shade of grey goes through the effect and comes out as `Veil::at` says.
#[test]
#[ignore = "needs a desktop"]
fn the_curve_is_the_one_that_was_checked() {
    use windows::Graphics::Effects::IGraphicsEffectSource;
    on_stage();
    let gfx = Gfx::new().unwrap();
    let c = &gfx.compositor;
    let shades: Vec<u8> = (0..256).flat_map(|v| [v as u8, v as u8, v as u8, 255]).collect();
    for v in [Veil::new(true, 0.4), Veil::new(true, 0.8), Veil::new(false, 0.5), Veil::NONE] {
        let l = gfx.layer().unwrap();
        l.paint(256.0, 1.0, 1.0, |p| p.image(&Bitmap::new(256, 1, shades.clone()), p.area(), 0.0, 1.0)).unwrap();
        l.stretch().unwrap();
        let src = CompositionEffectSourceParameter::Create(h!("behind")).unwrap();
        // The same two steps as in the glass; without a colour the second one changes nothing.
        let fx = Effect::saturation(Effect::veil(src.cast::<IGraphicsEffectSource>().unwrap(), v).cast().unwrap(), 1.55);
        let brush = c.CreateEffectFactory(&fx).unwrap().CreateBrush().unwrap();
        brush.SetSourceParameter(h!("behind"), l.brush()).unwrap();
        let (stage, sprite) = (c.CreateContainerVisual().unwrap(), c.CreateSpriteVisual().unwrap());
        for s in [stage.cast::<Visual>().unwrap(), sprite.cast().unwrap()] {
            s.SetSize(Vector2 { X: 256.0, Y: 16.0 }).unwrap();
        }
        sprite.SetBrush(&brush).unwrap();
        stage.Children().unwrap().InsertAtTop(&sprite).unwrap();
        let mut film = vec![];
        Camera::new(stage).unwrap().roll(400, &mut film, || ()).unwrap();
        let px = &film.last().unwrap().px;
        for i in (4..252).step_by(8) {
            let (is, want) = (px[(8 * 256 + i) * 4] as f32, v.at(i as f32 / 255.0) * 255.0);
            assert!((is - want).abs() <= 3.0, "{v:?} at {i}: {is} and not {want:.1}");
        }
    }
}

/// What the curve costs the graphics card, over something that never rests: a pane as large as four bars, by the counters of Windows for its compositor,
/// which draws the user's desktop at the same time. So the kinds take turns. About a minute, with `--profile fast`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_the_curve_costs() {
    use std::io::{BufRead, BufReader, Write};
    use windows::Graphics::Effects::IGraphicsEffectSource;
    const ASK: &str = "$d = (Get-Process dwm)[0].Id; $c = [Diagnostics.PerformanceCounterCategory]::new('GPU Engine'); while ([Console]::In.ReadLine() -ne $null) { $s = $c.ReadCategory()['Running Time']; $n = 0.0; foreach ($k in $s.Keys) { if ($k -like \"pid_$($d)_*\") { $n += $s[$k].RawValue } }; [Console]::Out.WriteLine([string][long]$n) }";
    let quiet = std::process::Stdio::piped;
    let mut ps = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", ASK]).stdin(quiet()).stdout(quiet()).spawn().unwrap();
    let (mut ask, mut hear) = (ps.stdin.take().unwrap(), BufReader::new(ps.stdout.take().unwrap()));
    let mut worked = || {
        let mut l = String::new();
        writeln!(ask).unwrap();
        hear.read_line(&mut l).unwrap();
        (l.trim().parse::<f64>().unwrap() / 1e4, Instant::now())
    };
    on_stage();
    let gfx = Gfx::new().unwrap();
    let c = &gfx.compositor;
    let size = Vector2 { X: 1920.0, Y: 168.0 };
    let make = |kind: usize| -> Camera {
        let stage = c.CreateContainerVisual().unwrap();
        stage.SetSize(size).unwrap();
        let below = c.CreateSpriteVisual().unwrap();
        below.SetSize(size).unwrap();
        below.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 60, G: 140, B: 220 }).unwrap()).unwrap();
        let a = c.CreateScalarKeyFrameAnimation().unwrap();
        a.InsertKeyFrame(0.0, 0.0).unwrap();
        a.InsertKeyFrame(1.0, 900.0).unwrap();
        a.SetDuration(windows::Foundation::TimeSpan { Duration: 2 * 10_000_000 }).unwrap();
        a.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
        below.StartAnimation(h!("Offset.X"), &a).unwrap();
        stage.Children().unwrap().InsertAtTop(&below).unwrap();
        let pane = c.CreateSpriteVisual().unwrap();
        pane.SetSize(size).unwrap();
        if kind > 0 {
            let src = CompositionEffectSourceParameter::Create(h!("behind")).unwrap().cast::<IGraphicsEffectSource>().unwrap();
            let src = if kind == 2 { Effect::veil(src, Veil::new(true, 0.5)).cast().unwrap() } else { src };
            let brush = c.CreateEffectFactory(&Effect::saturation(src, 1.55)).unwrap().CreateBrush().unwrap();
            brush.SetSourceParameter(h!("behind"), &c.CreateBackdropBrush().unwrap()).unwrap();
            pane.SetBrush(&brush).unwrap();
        }
        stage.Children().unwrap().InsertAtTop(&pane).unwrap();
        Camera::new(stage).unwrap()
    };
    let mut got = [const { vec![] }; 3];
    for round in 0..5 {
        for i in 0..3 {
            let kind = (i + round) % 3;
            let camera = make(kind);
            Camera::watch(&[&camera], 700).unwrap();
            let was = worked();
            let n = Camera::watch(&[&camera], 2800).unwrap();
            let is = worked();
            let secs = (is.1 - was.1).as_secs_f64();
            got[kind].push(((is.0 - was.0) / secs, n as f64 / secs));
        }
    }
    drop(ask);
    let _ = ps.wait();
    for (name, mut g) in ["no glass", "glass as before", "with the curve"].into_iter().zip(got) {
        let each = g.iter().map(|g| format!("{:.1}", g.0)).collect::<Vec<_>>().join(" ");
        g.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{name:<16}| card {:>6.2} ms/s | {:>4.0} pictures a second | each {each}", g[2].0, g[2].1);
    }
}
