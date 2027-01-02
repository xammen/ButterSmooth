use super::*;

/// Gestures with whole pixels and a tremor, as a mouse gives them, and what the mock-up of the tools makes of them.
const HANDS: &str = include_str!("hands.txt");
fn numbers(line: &str) -> Vec<Vec<f32>> {
    line.split(' ').map(|p| p.split(',').map(|n| n.parse().unwrap()).collect()).collect()
}
struct Hand {
    name: &'static str,
    pen: bool,
    raw: Vec<(Point, f32)>,
    trace: Vec<Vec<f32>>,
}
fn hands() -> Vec<Hand> {
    let lines: Vec<&'static str> = HANDS.lines().collect();
    let strokes = lines.chunks(3).filter(|c| !c[0].starts_with("arrow"));
    strokes
        .map(|c| {
            let head: Vec<&'static str> = c[0].split(' ').collect();
            let ms: f32 = head[2].parse().unwrap();
            let raw = numbers(c[1]).iter().enumerate().map(|(i, p)| ((p[0], p[1]), i as f32 * ms)).collect();
            Hand { name: head[0], pen: head[1] == "pen", raw, trace: numbers(c[2]) }
        })
        .collect()
}
fn drawn(breathes: bool, k: f32, raw: impl IntoIterator<Item = (Point, f32)>) -> Ink {
    let mut ink = Ink::new(breathes, k);
    raw.into_iter().for_each(|(p, t)| {
        ink.push(p, t);
    });
    ink.trace();
    ink
}
/// How often an outline goes around a point.
fn around_it(outline: &[Point], p: Point) -> i32 {
    let next = outline.iter().cycle().skip(1);
    outline.iter().zip(next).fold(0, |n, (a, b)| {
        let left = (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1);
        n + i32::from(a.1 <= p.1 && b.1 > p.1 && left > 0.0) - i32::from(a.1 > p.1 && b.1 <= p.1 && left < 0.0)
    })
}
fn near(a: Point, b: Point, by: f32) -> bool {
    apart(a, b) <= by
}

#[test]
fn it_draws_what_the_mock_up_drew() {
    for h in hands() {
        let t = drawn(h.pen, 1.0, h.raw).trace;
        assert_eq!(t.at.len(), h.trace.len(), "{}", h.name);
        for (i, w) in h.trace.iter().enumerate() {
            assert!(near(t.at[i], (w[0], w[1]), 0.03) && (t.thick[i] - w[2]).abs() < 0.02, "{} {i}: {:?} {} and {w:?}", h.name, t.at[i], t.thick[i]);
        }
    }
    let lines: Vec<&str> = HANDS.lines().collect();
    for c in lines.chunks(3).filter(|c| c[0].starts_with("arrow")) {
        let n = &numbers(c[0].split(' ').nth(1).unwrap())[0];
        let a = Arrow { from: (n[0], n[1]), to: (n[2], n[3]), bend: n[4] }.lines(n[5], 1.0).unwrap();
        for (t, line) in [(&a.shaft, c[1]), (&a.head, c[2])] {
            let want = numbers(line);
            assert_eq!(t.at.len(), want.len());
            assert!(t.at.iter().zip(&want).all(|(p, w)| near(*p, (w[0], w[1]), 0.03)), "{}", c[0]);
        }
    }
}
#[test]
fn the_line_ends_where_the_hand_is_at_every_moment() {
    for h in hands() {
        let mut ink = Ink::new(h.pen, 1.0);
        for (p, t) in h.raw {
            ink.push(p, t);
            let last = *ink.raw().last().unwrap();
            assert!(near(*ink.trace().at.last().unwrap(), last, 0.001) && near(last, p, NEAR), "{}", h.name);
        }
    }
}
#[test]
fn what_is_settled_stays_and_frames_make_no_difference() {
    for h in hands() {
        let whole = drawn(h.pen, 1.0, h.raw.clone()).trace;
        for every in [1, 5] {
            let mut live = Live::new(Ink::new(h.pen, 1.0), 4.0);
            let mut before: Vec<Piece> = vec![];
            for some in h.raw.chunks(every) {
                some.iter().for_each(|(p, t)| {
                    live.ink.push(*p, *t);
                });
                let old = std::mem::take(&mut before);
                let dirty = live.frame().inset(-0.01, -0.01);
                assert_eq!(live.settled[..old.len()], old);
                // Whatever is new lies in the box that is painted again.
                for p in live.settled[old.len()..].iter().chain([&live.tail]) {
                    assert!(p.outline.iter().all(|p| dirty.contains(p.0, p.1)), "{}", h.name);
                }
                before = live.settled.clone();
            }
            assert_eq!(live.ink.trace, whole, "{} by {every}", h.name);
            // Nothing jumps when the button is let go: there is nothing left to do.
            let (last, tail) = (*live.ink.raw().last().unwrap(), live.tail.clone());
            assert!(!live.ink.push(last, 1e6));
            live.frame();
            assert_eq!(live.tail, tail);
        }
    }
}
#[test]
fn there_is_never_a_hole_in_it_however_tight_it_turns() {
    let sharp: Vec<(Point, f32)> = [(0.0, 0.0), (60.0, 0.0), (1.0, 1.0), (60.0, 3.0), (58.0, 30.0), (60.0, 2.0), (60.0, 60.0)].iter().enumerate().map(|(i, p)| (*p, i as f32 * 8.0)).collect();
    let all = hands().into_iter().map(|h| (h.name, h.raw)).chain([("sharp", sharp)]);
    for (name, raw) in all {
        for half in [1.5, 10.0, 15.0] {
            let t = drawn(half < 2.0, 1.0, raw.clone()).trace;
            let last = t.at.len() - 1;
            let mut o = vec![];
            outline(&t, half, (0, last), (true, true), &mut o);
            assert!(o.iter().all(|p| p.0.is_finite() && p.1.is_finite() && t.away(*p) <= half * 1.17 + 0.01), "{name} {half}");
            for i in (0..=last).step_by(5) {
                let (c, r) = (t.at[i], half * t.thick[i] * 0.93);
                for g in 0..12 {
                    let (s, x) = (g as f32 * TAU / 12.0 + 0.1).sin_cos();
                    for r in [r, r * 0.5] {
                        assert_ne!(around_it(&o, (c.0 + x * r, c.1 + s * r)), 0, "{name} {half} at {i}");
                    }
                }
            }
        }
    }
}
#[test]
fn a_trembling_hand_draws_a_steady_line() {
    let h = hands().into_iter().find(|h| h.name == "slowline").unwrap();
    // How much the line bends in all: a straight one not at all.
    let bends = |p: &[Point]| {
        p.windows(3)
            .map(|w| ((w[1].0 - w[0].0) * (w[2].1 - w[1].1) - (w[1].1 - w[0].1) * (w[2].0 - w[1].0)).atan2((w[1].0 - w[0].0) * (w[2].0 - w[1].0) + (w[1].1 - w[0].1) * (w[2].1 - w[1].1)).abs())
            .sum::<f32>()
    };
    let ink = drawn(true, 1.0, h.raw);
    let steps: Vec<Point> = ink.steps.iter().map(|s| s.at).collect();
    assert!(bends(&ink.trace.at) < bends(&steps) / 12.0, "{} of {}", bends(&ink.trace.at), bends(&steps));
}
#[test]
fn small_letters_keep_their_size_and_quick_is_thinner() {
    for r in [5.0f32, 8.0, 20.0, 60.0] {
        let round = (0..=90).map(|i| ((r * (i as f32 / 30.0 * TAU).cos(), r * (i as f32 / 30.0 * TAU).sin()), i as f32 * r));
        let t = drawn(true, 1.0, round).trace;
        let middle = &t.at[t.at.len() / 3..t.at.len() * 2 / 3];
        let mean = middle.iter().map(|p| p.0.hypot(p.1)).sum::<f32>() / middle.len() as f32;
        assert!((mean / r - 1.0).abs() < 0.12, "{r}: {mean}");
    }
    let line = |ms: f32| drawn(true, 1.0, (0..60).map(|i| ((i as f32 * 5.0, 0.0), i as f32 * ms))).trace.thick[100];
    assert!(line(40.0) > line(5.0) && line(5.0) > line(1.0) && line(1.0) > 0.74 && line(40.0) < 1.17);
}
#[test]
fn twice_the_pixels_are_the_same_line_twice_as_large() {
    let h = hands().into_iter().find(|h| h.name == "loops").unwrap();
    let one = drawn(true, 1.0, h.raw.clone()).trace;
    let two = drawn(true, 2.0, h.raw.iter().map(|((x, y), t)| ((x * 2.0, y * 2.0), *t))).trace;
    assert_eq!(one.at.len(), two.at.len());
    assert!(one.at.iter().zip(&two.at).all(|(a, b)| near((a.0 * 2.0, a.1 * 2.0), *b, 0.05)));
}
#[test]
fn a_nearly_straight_gesture_is_known_there_and_back() {
    let wave = |high: f32, n: i32| (0..=n).map(|i| (i as f32 * 5.0, high * (i as f32 / 4.0).sin())).collect::<Vec<_>>();
    assert!(straight(&wave(3.0, 40), false, 1.0).unwrap().nearly);
    assert!(!straight(&wave(20.0, 40), false, 1.0).unwrap().nearly);
    let mut back = wave(2.0, 40);
    back.extend(wave(3.0, 40).into_iter().rev());
    let s = straight(&back, false, 1.0).unwrap();
    assert!(s.nearly && (s.far - 200.0).abs() < 2.0);
    assert_eq!(straight(&[(1.0, 1.0)], false, 1.0), None);
    let t = laid(&Trace::even(wave(3.0, 40)), (0.0, 7.0), (200.0, 7.0), 1.0);
    assert!(t.at.iter().all(|p| (p.1 - 7.0).abs() < 0.001));
}
#[test]
fn an_arrow_bends_through_its_middle_and_its_head_follows() {
    let a = Arrow { from: (10.0, 10.0), to: (210.0, 10.0), bend: 0.0 };
    let l = a.lines(4.5, 1.0).unwrap();
    assert_eq!((l.shaft.at.len(), l.middle), (2, (110.0, 10.0)));
    let f = Form::Arrow(a);
    for y in [60.0f32, -90.0] {
        let Form::Arrow(bent) = f.dragged(Grip::Middle, (110.0, 10.0 + y), false, 4.5, 1.0) else { panic!() };
        let l = bent.lines(4.5, 1.0).unwrap();
        // It comes as near as the little way around the straight one, where it does nothing.
        assert!(near(l.middle, (110.0, 10.0 + y - 4.0 * y.signum()), 0.05), "{:?}", l.middle);
        assert!(near(l.shaft.at[0], a.from, 0.01) && near(*l.shaft.at.last().unwrap(), a.to, 0.01));
        // Its wings lie the same to both sides of the way it arrives.
        let before = l.shaft.at[l.shaft.at.len() - 3];
        assert!((apart(l.head.at[0], before) - apart(l.head.at[2], before)).abs() < 2.0);
    }
    assert_eq!(f.dragged(Grip::Middle, (110.0, 12.0), false, 4.5, 1.0), f);
    let head = |to: f32, size: f32| {
        let l = Arrow { to: (to, 10.0), ..a }.lines(size, 1.0).unwrap();
        apart(l.head.at[0], l.head.at[1])
    };
    assert!(head(210.0, 7.5) > head(210.0, 3.0) && head(30.0, 7.5) < 9.1);
    assert_eq!(Arrow { to: a.from, ..a }.lines(3.0, 1.0), None);
}
#[test]
fn things_are_taken_by_their_lines_ends_and_corners() {
    let r = rect(100.0, 100.0, 80.0, 40.0);
    let (b, ring, area) = (Form::Box(r), Form::Ring(r), Form::Area(r));
    assert_eq!(b.grab((141.0, 101.0), 4.0, 1.0), Some(Grip::All));
    assert_eq!(b.grab((140.0, 120.0), 4.0, 1.0), None);
    assert_eq!(b.grab((184.0, 144.0), 4.0, 1.0), Some(Grip::Side(1, 1)));
    assert!(ring.touches((140.0, 100.0), 4.0, 4.0, 1.0) && !ring.touches((140.0, 120.0), 4.0, 4.0, 1.0) && !ring.touches((101.0, 101.0), 4.0, 4.0, 1.0));
    assert_eq!(area.grab((140.0, 120.0), 4.0, 1.0), Some(Grip::All));
    assert_eq!(area.grab((140.0, 143.0), 4.0, 1.0), Some(Grip::Side(0, 1)));
    assert_eq!(area.dragged(Grip::Side(0, 1), (0.0, 170.0), false, 4.0, 1.0), Form::Area(rect(100.0, 100.0, 80.0, 70.0)));
    // Over to the other side, and square with Shift.
    assert_eq!(b.dragged(Grip::Side(1, 1), (60.0, 90.0), false, 4.0, 1.0), Form::Box(rect(60.0, 90.0, 40.0, 10.0)));
    assert_eq!(b.dragged(Grip::Side(1, 1), (150.0, 110.0), true, 4.0, 1.0), Form::Box(rect(100.0, 100.0, 50.0, 50.0)));
    assert_eq!(b.dragged(Grip::All, (5.0, -5.0), false, 4.0, 1.0), Form::Box(rect(105.0, 95.0, 80.0, 40.0)));

    let h = hands().into_iter().find(|h| h.name == "ring").unwrap();
    let t = drawn(true, 1.0, h.raw).trace;
    let free = Form::Free(t.clone());
    let f = free.frame(4.5, 1.0).unwrap();
    assert_eq!(free.grab(t.at[40], 4.5, 1.0), Some(Grip::All));
    let Form::Free(two) = free.dragged(Grip::Side(1, 1), (f.x + f.w * 2.0, f.y + f.h * 2.0), false, 4.5, 1.0) else { panic!() };
    assert!((two.area().w / t.area().w - 2.0).abs() < 0.02);
    assert!(two.at.windows(2).all(|w| apart(w[0], w[1]) < STEP * 1.3));

    let l = Form::Line((0.0, 0.0), (100.0, 0.0));
    assert_eq!(l.grab((97.0, 4.0), 20.0, 1.0), Some(Grip::To));
    let Form::Line(_, to) = l.dragged(Grip::To, (100.0, 4.0), true, 20.0, 1.0) else { panic!() };
    assert!(to.1.abs() < 0.001 && to.0 > 100.0);
}
#[test]
fn a_dot_is_round_and_nothing_is_nothing() {
    let mut live = Live::new(Ink::new(true, 1.0), 3.0);
    assert_eq!(live.frame(), Rect::default());
    live.ink.push((10.0, 10.0), 0.0);
    let r = live.frame();
    assert!((r.w - r.h).abs() < 0.05 && r.w > 5.0 && near(r.center_point(), (10.0, 10.0), 0.05));
    assert!(!live.ink.push((f32::NAN, 0.0), 1.0));
}

/// `INK_OUT=<file> cargo test -p smooth-shapes writes_outlines -- --ignored`: outlines to be painted beside those of the mock-up.
#[test]
#[ignore]
fn writes_outlines() {
    let mut out = String::new();
    for h in hands() {
        let t = drawn(h.pen, 1.0, h.raw).trace;
        let all = pieces(&t, if h.pen { 2.25 } else { 10.0 });
        let one = |p: &Piece| p.outline.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(" ");
        out += &format!("{} {}|{}\n", h.name, if h.pen { "pen" } else { "mark" }, all.iter().map(one).collect::<Vec<_>>().join("|"));
    }
    std::fs::write(std::env::var("INK_OUT").unwrap(), out).unwrap();
}
/// `cargo test --release -p smooth-shapes what_a_stroke_costs -- --ignored --nocapture`
#[test]
#[ignore]
fn what_a_stroke_costs() {
    use std::time::Instant;
    for (kind, half) in [(true, 2.25), (false, 10.0)] {
        for n in [100usize, 1000, 5000] {
            let at = |i: usize| {
                let (a, i) = (i as f32 / 18.0, i as f32);
                (430.0 + (120.0 + 260.0 * (i / 900.0).sin()) * a.cos(), 265.0 + (90.0 + 130.0 * (i / 700.0).cos()) * (a * 1.03).sin())
            };
            // A mouse with 1 000 reports a second and a screen with 360 images: three points for each.
            let (mut push, mut frame) = (vec![], vec![]);
            for _ in 0..10 {
                let mut live = Live::new(Ink::new(kind, 1.5), half * 1.5);
                for i in (0..n).step_by(3) {
                    let t = Instant::now();
                    for j in i..(i + 3).min(n) {
                        live.ink.push(at(j), j as f32);
                    }
                    push.push(t.elapsed().as_nanos() as f64 / 3000.0);
                    let t = Instant::now();
                    std::hint::black_box(live.frame());
                    frame.push(t.elapsed().as_nanos() as f64 / 1000.0);
                }
            }
            let mut late = frame.split_off(frame.len() - 30.min(frame.len()));
            frame.extend(&late);
            let part = |v: &mut Vec<f64>, p: f64| {
                v.sort_by(f64::total_cmp);
                v[((v.len() - 1) as f64 * p) as usize]
            };
            let (a, b, c, d) = (part(&mut push, 0.5), part(&mut frame, 0.5), part(&mut frame, 0.99), part(&mut late, 0.5));
            println!("{} {n:5} points: a point {a:.2} us, a frame {b:.1} us, the slowest hundredth {c:.1} us, the last ones {d:.1} us", if kind { "pen        " } else { "highlighter" });
        }
    }
}

/// Smaller and larger again, over and over: it has as many places as before, and the shape it had.
#[test]
fn a_line_stays_the_same_however_often_its_size_is_changed() {
    let at: Vec<Point> = (0..1000).map(|i| i as f32 * 0.05).map(|u| (300.0 + 200.0 * u.cos() * (u * 0.1).sin(), 200.0 + 150.0 * u.sin())).collect();
    let first = Form::Free(Trace::even(at));
    let mut f = first.clone();
    for _ in 0..5 {
        for by in [0.125, 8.0] {
            let r = f.frame(4.0, 1.0).unwrap();
            f = f.dragged(Grip::Side(1, 1), (r.x + r.w * by, r.y + r.h * by), false, 4.0, 1.0).moved(3.0, -2.0);
        }
    }
    let (Form::Free(a), Form::Free(b)) = (&first, &f) else { panic!() };
    assert!(b.at.len() <= 2 * a.at.len(), "{} places", b.at.len());
    // Moved or a little larger, but nothing of it is another shape.
    let (r, s) = (a.area(), b.area());
    for i in (0..1000).step_by(37) {
        let (p, q) = (a.at[i], b.at[i * (b.at.len() - 1) / 999]);
        let off = ((p.0 - r.x) / r.w - (q.0 - s.x) / s.w).hypot((p.1 - r.y) / r.h - (q.1 - s.y) / s.h);
        assert!(off < 0.002, "{off} at {i}");
    }
    // And there is an end to it when it is only made larger.
    for _ in 0..4 {
        f = f.dragged(Grip::Side(1, 1), (90_000.0, 90_000.0), false, 4.0, 1.0);
    }
    assert!(matches!(&f, Form::Free(t) if t.at.len() <= PLACES + 1));
}
