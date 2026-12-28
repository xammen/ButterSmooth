//! A picture is not painted again when its rehearsal returns the same number, so nothing that can be told apart may have the same.
//! Whoever gives `Painter` another way to paint, or another argument, adds a line here.
use crate::painter::{Align, Bitmap, Painter, TextStyle};
use crate::rich::{Run, Voice};
use crate::Gfx;
use smooth_shapes::color::Color;
use smooth_shapes::path::{Path, Seg};
use smooth_shapes::rect;
use windows::core::Result;
use windows::Win32::System::WinRT::*;

const A: Color = Color { r: 0.2, g: 0.4, b: 0.8, a: 1.0 };
const B: Color = Color { r: 0.2, g: 0.4, b: 0.8, a: 0.99 };
/// Less than anybody sees, and still another picture.
const HAIR: f32 = 0.03;

type Draw = Box<dyn Fn(&mut Painter)>;
macro_rules! ways {
    ($p:ident: $($e:expr;)*) => { vec![$(Box::new(move |$p: &mut Painter| { let _ = $e; }) as Draw),*] };
}

#[test]
fn whatever_looks_different_is_told_apart() -> Result<()> {
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
    };
    let gfx = Gfx::new()?;
    let r = rect(4.0, 4.0, 40.0, 20.0);
    let moved = r.offset(HAIR, 0.0);
    let t = TextStyle { size: 13.0, weight: 400, align: Align::Left, color: A, wrap: false };
    let stops = [(0.0, A), (1.0, B)];
    let other = [(0.1, A), (1.0, B)];
    let points = [(4.0, 4.0), (20.0, 9.0), (30.0, 4.0)];
    let bent = [(4.0, 4.0), (20.0, 9.0 + HAIR), (30.0, 4.0)];
    let cross = || Path { segs: vec![Seg::Move((0.0, 0.0)), Seg::Line((8.0, 0.0)), Seg::Line((8.0, 8.0)), Seg::Close], even_odd: false };
    let shapes: &'static [Path; 2] = Box::leak(Box::new([cross(), cross()]));
    let look = [100u8, 60, 20, 255].repeat(64);
    // They look the same and are two, as when one is gone and the next lies where it was.
    let images: &'static [_; 2] = Box::leak(Box::new([Bitmap::new(8, 8, look.clone()), Bitmap::new(8, 8, look)]));
    let voice = Voice { size: 13.0, weight: 400, line: 18.0, align: Align::Left, mono: false };
    let run = [Run { from: 2, to: 4, ink: 1, ..Default::default() }];
    let rich: &'static [_; 2] = Box::leak(Box::new([gfx.shared.rich("Butter", voice, &run, 90.0)?, gfx.shared.rich("Butter", Voice { mono: true, ..voice }, &run, 90.0)?]));
    let colors = [[A, B], [B, A]];

    let mut ways: Vec<Draw> = ways! { p:
        p.area();
        p.fill(r, 4.0, A); p.fill(r, 4.0, B); p.fill(r, 5.0, A); p.fill(moved, 4.0, A); p.fill(rect(4.0, 4.0, 40.0 + HAIR, 20.0), 4.0, A);
        p.fill_gradient(r, 4.0, &stops, true); p.fill_gradient(r, 4.0, &stops, false); p.fill_gradient(r, 5.0, &stops, true); p.fill_gradient(r, 4.0, &other, true);
        p.stroke(r, 4.0, 1.0, A); p.stroke(r, 5.0, 1.0, A); p.stroke(r, 4.0, 1.5, A); p.stroke(moved, 4.0, 1.0, A);
        p.line((4.0, 4.0), (20.0, 9.0), 1.0, A); p.line((4.0, 9.0), (20.0, 4.0), 1.0, A); p.line((4.0, 4.0), (20.0, 9.0), 2.0, A);
        p.line_fading((4.0, 4.0), (20.0, 9.0), 1.0, &stops); p.line_fading((20.0, 9.0), (4.0, 4.0), 1.0, &stops); p.line_fading((4.0, 9.0), (20.0, 4.0), 1.0, &stops);
        p.trace(&points, 1.0, true, A); p.trace(&bent, 1.0, true, A); p.trace(&points, 2.0, true, A);
        p.trace_fading(&points, 1.0, (4.0, 4.0), (30.0, 4.0), &stops); p.trace_fading(&points, 1.0, (4.0, 4.0), (31.0, 4.0), &stops); p.trace_fading(&bent, 1.0, (4.0, 4.0), (30.0, 4.0), &stops);
        p.area_of(&points, A); p.area_of(&bent, A);
        p.glow(20.0, 14.0, 9.0, &stops); p.glow(20.0, 14.0, 9.0, &other); p.glow(20.0, 14.0, 9.0 + HAIR, &stops);
        p.circle(20.0, 14.0, 9.0, A); p.circle(20.0, 14.0, 9.0 + HAIR, A);
        p.swing(r, [0.2, 0.4], colors); p.swing(r, [0.4, 0.2], colors); p.swing(r, [0.2, 0.4], [colors[1], colors[0]]);
        p.shape(&shapes[0], 8.0, r, A); p.shape(&shapes[1], 8.0, r, A); p.shape(&shapes[0], 9.0, r, A);
        p.arc(20.0, 14.0, 9.0, 2.0, 0.0, 0.5, A); p.arc(20.0, 14.0, 9.0, 2.0, 0.1, 0.5, A); p.arc(20.0, 14.0, 9.0, 2.0, 0.0, 0.501, A); p.arc(20.0, 14.0, 9.0, 2.1, 0.0, 0.5, A);
        p.chart(r, &[0.1, 0.5, 0.2], 1.0, A, true); p.chart(r, &[0.1, 0.5, 0.2], 1.5, A, true); p.chart(r, &[0.1, 0.5, 0.2], 1.0, A, false); p.chart(r, &[0.1, 0.5, 0.3], 1.0, A, true);
        p.text("Butter", r, t); p.text("Butte", r, t); p.text("Butter", moved, t); p.text("Butter", r, TextStyle { wrap: true, ..t }); p.text("Butter", r, TextStyle { weight: 600, ..t });
        p.text("Butter", r, TextStyle { size: 13.0 + HAIR, ..t }); p.text("Butter", r, TextStyle { align: Align::Right, ..t }); p.text("Butter", r, TextStyle { color: B, ..t });
        p.text_lit("Butter", r, t, B); p.text_lit("Butter", r, t, A);
        p.text_fading("Butter", r, t, 8.0); p.text_fading("Butter", r, t, 9.0);
        p.icon('\u{e700}', r, 13.0, A); p.icon('\u{e701}', r, 13.0, A); p.icon('\u{e700}', r, 14.0, A);
        p.image(&images[0], r, 4.0, 1.0); p.image(&images[1], r, 4.0, 1.0); p.image(&images[0], r, 5.0, 1.0); p.image(&images[0], r, 4.0, 0.9);
        p.image_ending(&images[0], r, 4.0, 1.0, (0.2, 0.8)); p.image_ending(&images[0], r, 4.0, 1.0, (0.2, 0.9)); p.image_ending(&images[1], r, 4.0, 1.0, (0.2, 0.8));
        p.image_fit(&images[0], r, 1.0); p.image_fit(&images[1], r, 1.0); p.image_fit(&images[0], r, 0.9);
        p.pixels(&images[0], r, 1); p.pixels(&images[0], r, 2); p.pixels(&images[1], r, 1);
        p.rich(&rich[0], (4.0, 4.0), &[A, A], None); p.rich(&rich[0], (4.0, 4.0), &[A, B], None); p.rich(&rich[0], (4.0, 4.0), &[A, A], Some(0..3)); p.rich(&rich[1], (4.0, 4.0), &[A, A], None);
    };
    // The same box, and all that can be around it.
    ways.extend(ways! { p:
        { p.clip(rect(6.0, 6.0, 9.0, 9.0)); p.fill(r, 4.0, A); p.unclip() };
        { p.clip(rect(6.0, 6.0, 9.0, 9.1)); p.fill(r, 4.0, A); p.unclip() };
        { p.within(r, 8.0); p.fill(r, 4.0, A); p.out() };
        { p.within(r, 9.0); p.fill(r, 4.0, A); p.out() };
        { p.within(r, 8.0); p.fill(r, 4.0, A); p.out(); p.fill(moved, 4.0, A) };
        { p.within(r, 8.0); p.fill(r, 4.0, A); p.fill(moved, 4.0, A); p.out() };
        { p.ending(r, 0.5, |p| p.fill(r, 4.0, A)); p.fill(moved, 4.0, A) };
        p.ending(r, 0.5, |p| { p.fill(r, 4.0, A); p.fill(moved, 4.0, A) });
        p.ending(r, 0.6, |p| p.fill(r, 4.0, A));
        p.inner(r, |p| p.fill(r, 4.0, A));
        p.small(r, 0.5, |p| p.fill(r, 4.0, A)); p.small(r, 0.6, |p| p.fill(r, 4.0, A));
        p.taller(r, 1.5, |p| p.fill(r, 4.0, A)); p.taller(r, 1.6, |p| p.fill(r, 4.0, A));
        p.leaning(r, 5.0, |p| p.fill(r, 4.0, A)); p.leaning(r, 6.0, |p| p.fill(r, 4.0, A));
        { p.bend = 0.5; p.fill(r, 4.0, A) };
        { p.fill(r, 4.0, A); p.fill(moved, 4.0, B) };
        { p.fill(moved, 4.0, B); p.fill(r, 4.0, A) };
    });
    let told = |w: f32, scale: f32, d: &Draw| gfx.rehearse(w, 30.0, scale, rect(0.0, 0.0, w, 30.0), |p| d(p));
    let mut all = std::collections::HashMap::new();
    for (i, d) in ways.iter().enumerate() {
        let n = told(60.0, 1.0, d)?;
        assert_eq!(n, told(60.0, 1.0, d)?, "number {i} is not the same twice");
        if let Some(before) = all.insert(n, i) {
            panic!("number {i} is taken for number {before}");
        }
    }
    // Another size, another scale, another typeface: each time all of it is new.
    let text = ways.iter().skip(ways.len() - 1);
    for d in text {
        let n = told(60.0, 1.0, d)?;
        assert!(n != told(61.0, 1.0, d)? && n != told(60.0, 1.25, d)?);
        gfx.shared.set_family("Georgia");
        assert_ne!(n, told(60.0, 1.0, d)?);
        let n = told(60.0, 1.0, d)?;
        gfx.shared.set_locale("ja-JP");
        assert_ne!(n, told(60.0, 1.0, d)?);
    }
    let empty = |scale| gfx.rehearse(9.0, 9.0, scale, rect(0.0, 0.0, 9.0, 9.0), |_| {});
    assert_ne!(empty(1.0)?, empty(1.25)?, "it has another size in pixels");
    println!("{} pictures, and no two are the same", ways.len());
    Ok(())
}
#[test]
fn a_layer_knows_what_is_on_it() -> Result<()> {
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
    };
    let gfx = Gfx::new()?;
    let l = gfx.layer()?;
    let r = rect(0.0, 0.0, 20.0, 20.0);
    let paint = || l.paint(20.0, 20.0, 1.0, |p| p.fill(r, 0.0, A));
    assert!(!l.holds(7));
    paint()?;
    assert!(!l.holds(7), "nobody has said what that is");
    l.is_now(7);
    assert!(l.holds(7) && !l.holds(8));
    l.touch(rect(2.0, 2.0, 4.0, 4.0), 1.0, |p| p.fill(r, 0.0, B))?;
    assert!(!l.holds(7), "a part of it is another now");
    for change in ["painted", "afresh", "forgotten"] {
        paint()?;
        l.is_now(7);
        match change {
            "painted" => paint()?,
            "afresh" => l.afresh(),
            _ => l.forget(),
        }
        assert!(!l.holds(7), "{change}");
    }
    Ok(())
}
#[test]
fn who_shows_the_same_shares_it_until_it_changes() -> Result<()> {
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
    };
    let gfx = Gfx::new()?;
    let [a, b, c] = [gfx.layer()?, gfx.layer()?, gfx.layer()?];
    let r = rect(0.0, 0.0, 20.0, 20.0);
    let paint = |l: &crate::Layer, told| -> Result<()> {
        l.paint(20.0, 20.0, 1.0, |p| p.fill(r, 0.0, A))?;
        l.is_now(told);
        Ok(())
    };
    let sheets = || gfx.held()[0].0;
    assert!(!a.share(7)?, "nobody has it");
    paint(&a, 7)?;
    assert!(b.share(7)? && c.share(7)? && b.holds(7) && !c.share(8)?);
    assert_eq!((sheets(), a.picture() == b.picture()), (1, true));
    // One of them says something else now, and the others do not.
    paint(&b, 8)?;
    assert!(a.holds(7) && b.holds(8) && c.holds(7) && a.picture() != b.picture());
    assert!(a.share(8)? && c.share(8)?);
    assert_eq!(sheets(), 1, "nobody shows the one before");
    // A second goes by. All of them show it, and what a rehearsal has said of it is no longer true.
    c.touch(rect(2.0, 2.0, 4.0, 4.0), 1.0, |p| p.fill(r, 0.0, B))?;
    assert!(sheets() == 1 && !a.holds(8) && !b.share(8)? && a.picture() == c.picture());
    paint(&c, 8)?;
    assert!(a.share(8)? && b.share(8)?);
    // Something is new that is not in the number: what is painted from now on is shared, and nothing else.
    gfx.forget();
    assert!(!gfx.layer()?.share(8)?);
    paint(&a, 8)?;
    assert!(b.picture() != a.picture() && b.share(8)? && b.picture() == a.picture() && c.share(8)?);
    // It is alone with it, but one that has left may still be fading out with the picture.
    let was = a.picture();
    a.afresh();
    drop(c);
    paint(&b, 9)?;
    assert!(b.picture() != was);
    // And one that nobody else has seen is painted over where it is.
    let was = b.picture();
    paint(&b, 10)?;
    assert!(b.picture() == was && !a.share(9)? && a.share(10)?);
    // Room is kept for a picture, and pieces of it are shown already: that is where it has to be painted.
    let d = gfx.layer()?;
    d.room(20.0, 20.0, 1.0)?;
    let was = d.picture();
    assert!(was.is_some() && d.stale() && !d.share(10)?);
    paint(&d, 10)?;
    assert!(d.picture() == was && !d.stale() && d.holds(10));
    Ok(())
}
