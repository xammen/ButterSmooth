use super::*;
const SIZE: (i32, i32) = (420, 200);
const SECRET: Area = Area::new(120, 60, 160, 40);

/// Paper on the left and night on the right, and in one place something different for each `n`.
fn page(n: u32) -> Vec<u8> {
    let mut px = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut r = n.wrapping_mul(2_654_435_761) | 1;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let c = if SECRET.contains(x, y) {
                [(r >> 8) as u8, (r >> 16) as u8, (r >> 24) as u8]
            } else if x < 250 {
                [250, 248, 247]
            } else {
                [40, 30, (x / 4) as u8]
            };
            px[((y * SIZE.0 + x) * 4) as usize..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    px
}
/// Every letter is a block.
pub(super) fn blocks(text: &str, em: f32, _: f32, ink: usize) -> (Stamp, (f32, f32)) {
    let (w, h) = (text.chars().count() as f32 * em * 0.5, em * LINE);
    let (pw, ph) = (w.ceil() as i32 + 8, h.ceil() as i32 + 8);
    let c = INKS[ink];
    let one = |x: i32, y: i32| x >= 4 && y >= 7 && x < pw - 4 && y < ph - 7 && (x - 4) % ((em * 0.5) as i32).max(1) > 2;
    let px: Vec<u8> = (0..ph).flat_map(|y| (0..pw).map(move |x| (x, y))).flat_map(|(x, y)| if one(x, y) { [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8) } else { [0; 4] }).collect();
    (Stamp::of(&px, (pw, ph), 4, Color::BLACK, 1.5), (w, h))
}
struct Trial {
    desk: Desk,
    page: Vec<u8>,
    lines: Vec<Rect>,
    t: f32,
    steps: usize,
}
impl Trial {
    fn new(page: Vec<u8>) -> Trial {
        Trial { desk: Desk::new(&page, SIZE, 1.0, Look { pen: Pen::Free, ink: 0, size: 1 }, History::default()), page, lines: vec![], t: 0.0, steps: 12 }
    }
    fn paint(&mut self) {
        self.desk.paint(&self.page, 8.0, &self.lines, false);
    }
    fn go(&mut self, a: Point, b: Point) {
        for i in 1..=self.steps {
            let u = i as f32 / self.steps as f32;
            self.t += 8.0;
            self.desk.go((a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u), self.t, false, &blocks);
            self.paint();
        }
    }
    fn drag(&mut self, a: Point, b: Point) -> Did {
        self.desk.press(a, self.t, false);
        self.go(a, b);
        let did = self.desk.release(b, self.t, false, &blocks);
        self.rest();
        did
    }
    fn rest(&mut self) {
        self.paint();
        for _ in 0..200 {
            if !self.desk.moves() {
                return;
            }
            self.paint();
        }
        panic!("it never comes to rest");
    }
    fn draws(&mut self, pen: Pen, a: Point, b: Point) {
        self.desk.take_up(pen);
        self.drag(a, b);
    }
    fn click(&mut self, p: Point) -> Did {
        self.drag(p, p)
    }
    fn ink(&mut self, ink: usize, size: usize) {
        self.desk.change(Look { ink, size, ..self.desk.look }, &blocks);
        self.paint();
    }
    fn writes(&mut self, at: Point, text: &str) {
        self.desk.take_up(Pen::Text);
        assert_eq!(self.click(at), Did::Write(String::new()));
        self.desk.write(text, &blocks);
        self.paint();
        self.desk.finish();
        self.paint();
    }
    fn kept(&self) -> Vec<u8> {
        self.desk.kept(&self.page)
    }
    /// What was painted bit by bit is what comes of it in one go.
    #[track_caller]
    fn check(&mut self) {
        let (b, a) = (self.kept(), self.desk.pixels());
        let worst = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        let at = a.iter().zip(&b).position(|(a, b)| a.abs_diff(*b) > 1).map(|i| (i / 4 % SIZE.0 as usize, i / 4 / SIZE.0 as usize));
        assert!(worst <= 1, "{worst} at {at:?}");
    }
    fn at(&mut self, x: i32, y: i32) -> [u8; 3] {
        self.desk.pixels()[((y * SIZE.0 + x) * 4) as usize..][..3].try_into().unwrap()
    }
}
fn differ(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a != b).count()
}

/// The promise: whatever is done with a cover and over it, what is kept is the same for two pictures that differ only under it. Not one
/// byte tells them apart, and the same is so for what the screen shows.
#[test]
fn what_is_covered_is_in_no_byte_of_what_is_kept() {
    let both = [page(1), page(2)];
    assert!(differ(&both[0], &both[1]) > 10_000);
    let mut two = both.clone().map(Trial::new);
    let same = |two: &mut [Trial; 2], when: &str| {
        assert_eq!(differ(&two[0].kept(), &two[1].kept()), 0, "{when}: kept");
        let [a, b] = two;
        assert_eq!(differ(a.desk.pixels(), b.desk.pixels()), 0, "{when}: on the screen");
        two.iter_mut().for_each(Trial::check);
    };
    let step = |two: &mut [Trial; 2], when: &str, f: &dyn Fn(&mut Trial)| {
        two.iter_mut().for_each(f);
        same(two, when);
    };
    // It is a little larger than the secret, so it can move and shrink and still lie over it.
    step(&mut two, "covered", &|t| t.draws(Pen::Blur, (100.0, 40.0), (310.0, 125.0)));
    assert!(differ(&two[0].kept(), &both[0]) > 10_000);
    step(&mut two, "moved", &|t| _ = t.drag((200.0, 80.0), (210.0, 92.0)));
    step(&mut two, "moved back", &|t| {
        t.desk.undo();
        t.paint();
    });
    step(&mut two, "moved again", &|t| {
        t.desk.redo();
        t.paint();
    });
    step(&mut two, "larger", &|t| _ = t.drag((110.0, 52.0), (60.0, 20.0)));
    step(&mut two, "smaller", &|t| _ = t.drag((320.0, 90.0), (290.0, 90.0)));
    step(&mut two, "with the highlighter", &|t| t.draws(Pen::Marker, (40.0, 80.0), (330.0, 84.0)));
    step(&mut two, "with words", &|t| t.writes((130.0, 70.0), "éà"));
    step(&mut two, "with an arrow", &|t| {
        t.draws(Pen::Arrow, (80.0, 150.0), (240.0, 70.0));
        t.drag((160.0, 110.0), (190.0, 130.0));
        assert!(matches!(t.desk.selected().unwrap().form, Form::Arrow(a) if a.bend.abs() > 0.05));
    });
    step(&mut two, "with a box and a line", &|t| {
        t.ink(1, 0);
        t.draws(Pen::Box, (110.0, 50.0), (270.0, 95.0));
        t.draws(Pen::Free, (100.0, 90.0), (300.0, 40.0));
    });
    step(&mut two, "moved under all that", &|t| {
        t.desk.take_up(Pen::Take);
        t.click((280.0, 110.0));
        assert_eq!(t.desk.selected().unwrap().look.pen, Pen::Blur);
        t.drag((280.0, 110.0), (286.0, 104.0));
    });
    step(&mut two, "with another one on it", &|t| t.draws(Pen::Blur, (200.0, 10.0), (400.0, 80.0)));
    step(&mut two, "cut", &|t| t.draws(Pen::Crop, (90.0, 30.0), (380.0, 180.0)));
    step(&mut two, "cut through the cover", &|t| _ = t.drag((90.0, 100.0), (150.0, 100.0)));
    for i in 0..6 {
        step(&mut two, &format!("taken back {i}"), &|t| {
            t.desk.undo();
            t.paint();
        });
    }
    // While the hand has it, wherever it is let go of. All of the secret is under it for all of the way.
    two.iter_mut().for_each(|t| {
        t.desk.take_up(Pen::Take);
        t.click((280.0, 110.0));
        t.desk.press((280.0, 110.0), 0.0, false);
    });
    for i in 1..8 {
        let by = i as f32 * 1.1;
        two.iter_mut().for_each(|t| {
            t.desk.go((280.0 + by, 110.0 + by), 0.0, false, &blocks);
            t.paint();
        });
        let [a, b] = &mut two;
        assert_eq!(differ(a.desk.pixels(), b.desk.pixels()), 0, "in the hand");
    }
    two.iter_mut().for_each(|t| t.desk.finish());
    same(&mut two, "put down");
}
/// Taken away, the cover gives back what was there, and that is the picture to the last byte.
#[test]
fn all_taken_back_it_is_the_picture_again() {
    let mut t = Trial::new(page(1));
    for pen in [Pen::Free, Pen::Marker, Pen::Arrow, Pen::Box, Pen::Ring, Pen::Blur, Pen::Crop] {
        t.draws(pen, (60.0, 30.0), (300.0, 130.0));
        assert!(t.desk.history.has_past(), "{pen:?}");
        t.check();
    }
    t.writes((50.0, 150.0), "abc");
    for _ in 0..8 {
        t.desk.undo();
        t.paint();
        t.check();
    }
    assert!(!t.desk.history.has_past() && t.desk.history.now.is_empty());
    assert_eq!(differ(t.desk.pixels(), &t.page), 0);
    for _ in 0..8 {
        t.desk.redo();
        t.paint();
        t.check();
    }
    assert!(!t.desk.history.has_next() && t.desk.history.now.things.len() == 7);
}
#[test]
fn what_is_kept_is_what_was_seen_at_that_moment() {
    let lines = vec![rect(40.0, 50.0, 200.0, 18.0)];
    for (pen, far, frames) in [(Pen::Free, 90.0, 0), (Pen::Marker, 150.0, 0), (Pen::Marker, 150.0, 2), (Pen::Marker, 150.0, 60), (Pen::Arrow, 60.0, 0), (Pen::Ring, 80.0, 0), (Pen::Blur, 80.0, 0)] {
        for let_go in [false, true] {
            let mut t = Trial::new(page(1));
            t.lines = lines.clone();
            t.desk.take_up(pen);
            t.desk.press((40.0, 64.0), 0.0, false);
            // Bent at first, so that it only becomes straight on its way.
            for i in 1..=10 {
                t.desk.go(
                    (40.0 + far * i as f32 / 10.0, 64.0 + (i as f32 * 0.4).sin() * 3.0 - if matches!(pen, Pen::Blur | Pen::Ring) { 3.0 * i as f32 } else { 0.0 }),
                    i as f32 * 8.0,
                    false,
                    &blocks,
                );
                t.paint();
            }
            (0..frames).for_each(|_| t.paint());
            if let_go {
                t.desk.release((40.0 + far, if matches!(pen, Pen::Blur | Pen::Ring) { 34.0 } else { 61.0 }), 90.0, false, &blocks);
                t.paint();
            }
            // Only now somebody has found where the words really are.
            t.lines = vec![rect(40.0, 66.0, 200.0, 18.0)];
            let seen = t.desk.pixels().to_vec();
            t.desk.finish();
            assert_eq!(t.desk.history.now.things.len(), 1, "{pen:?}");
            let worst = seen.iter().zip(&t.kept()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 1, "{pen:?} after {frames}, {let_go}: {worst}");
            t.rest();
            t.check();
        }
    }
}
#[test]
fn a_highlighter_lies_on_the_middle_of_the_words() {
    let mut t = Trial::new(page(1));
    t.lines = vec![rect(20.0, 50.0, 150.0, 18.0), rect(20.0, 90.0, 150.0, 18.0)];
    t.draws(Pen::Marker, (24.0, 54.0), (140.0, 57.0));
    let Form::Line(a, b) = t.desk.history.now.things[0].form else { panic!("it is not straight") };
    assert!((a.1 - 59.0).abs() < 0.1 && (b.1 - 59.0).abs() < 0.1 && (a.0 - 24.0).abs() < 0.5 && (b.0 - 140.0).abs() < 0.5, "{a:?} {b:?}");
    t.check();
    // On paper it darkens like a pen, and in the night it is light. It is one even layer where it crosses another.
    let once = t.at(80, 59);
    assert!(once[0] < 200 && once[2] > 230, "{once:?}");
    t.lines.clear();
    t.draws(Pen::Marker, (80.0, 40.0), (81.0, 120.0));
    assert_eq!(t.at(80, 59), once);
    let was = t.at(400, 180);
    t.draws(Pen::Marker, (360.0, 180.0), (415.0, 181.0));
    assert!(t.at(400, 180)[2] > was[2] + 30);
}
#[test]
fn a_click_takes_what_is_there_and_leaves_nothing() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Ring, (20.0, 20.0), (100.0, 100.0));
    assert!(t.desk.selected().is_some(), "it can be put right at once");
    t.ink(2, 2);
    assert_eq!(t.desk.selected().unwrap().look, Look { pen: Pen::Ring, ink: 2, size: 2 });
    // Beside it a click only lets go of it, with a pen as with a hand.
    t.desk.take_up(Pen::Free);
    t.click((60.0, 20.0));
    assert!(t.desk.selected().is_some() && t.desk.history.now.things.len() == 1);
    t.click((200.0, 180.0));
    assert!(t.desk.selected().is_none() && t.desk.history.now.things.len() == 1);
    // And now it is a dot.
    t.click((200.0, 180.0));
    assert_eq!(t.desk.history.now.things.len(), 2);
    assert_eq!((t.desk.look.ink, t.desk.look.size), (2, 2), "the pen goes on in the colour of what was taken");
    t.desk.take_up(Pen::Take);
    t.click((60.0, 20.0));
    t.drag((60.0, 20.0), (90.0, 40.0));
    assert!(matches!(t.desk.selected().unwrap().form, Form::Ring(r) if r == rect(50.0, 40.0, 80.0, 80.0)));
    t.drag((130.0, 120.0), (150.0, 160.0));
    assert!(matches!(t.desk.selected().unwrap().form, Form::Ring(r) if r == rect(50.0, 40.0, 100.0, 120.0)));
    t.desk.delete();
    t.paint();
    assert_eq!(t.desk.history.now.things.len(), 1);
    t.check();
    // A slip of the hand is nothing.
    t.draws(Pen::Box, (300.0, 100.0), (304.0, 140.0));
    assert_eq!(t.desk.history.now.things.len(), 1);
    t.check();
}
#[test]
fn escape_goes_one_step_back() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Box, (20.0, 20.0), (100.0, 100.0));
    let kept = t.kept();
    t.desk.press((100.0, 100.0), 0.0, false);
    t.go((100.0, 100.0), (150.0, 150.0));
    assert!(t.desk.leave() && !t.desk.busy());
    t.paint();
    assert_eq!(differ(t.desk.pixels(), &kept), 0);
    assert!(t.desk.selected().is_some() && t.desk.leave() && t.desk.selected().is_none());
    assert!(!t.desk.leave());
    // Taking back what is in the hand takes back nothing else.
    t.desk.take_up(Pen::Blur);
    t.desk.press((10.0, 110.0), 0.0, false);
    t.go((10.0, 110.0), (150.0, 150.0));
    t.desk.undo();
    assert_eq!(t.desk.history.now.things.len(), 1);
}
#[test]
fn words_are_written_and_taken_again() {
    let mut t = Trial::new(page(1));
    t.writes((30.0, 100.0), "abc");
    let Form::Words(r) = t.desk.selected().unwrap().form else { panic!() };
    assert!((r.x, r.cy()) == (30.0, 100.0), "{r:?}");
    t.check();
    // A click on it goes on with it, and what is empty is gone.
    assert_eq!(t.click((40.0, 100.0)), Did::Write("abc".into()));
    t.ink(1, 2);
    t.desk.write("abcd", &blocks);
    t.paint();
    t.desk.finish();
    t.paint();
    let s = t.desk.selected().unwrap();
    assert_eq!((s.look, s.words.as_ref().unwrap().text.as_str()), (Look { pen: Pen::Text, ink: 1, size: 2 }, "abcd"));
    // By its corner all of it gets larger, and the other corner stays.
    let Form::Words(was) = s.form else { panic!() };
    t.check();
    let corner = t.desk.handles().unwrap().points[2].0;
    t.desk.take_up(Pen::Take);
    t.click((40.0, 100.0));
    t.drag(corner, (corner.0 + was.w, corner.1 + was.h));
    let Form::Words(now) = t.desk.selected().unwrap().form else { panic!() };
    assert!((now.x, now.y) == (was.x, was.y) && now.w > was.w * 1.7, "{was:?} {now:?}");
    t.check();
    assert_eq!(t.click((40.0, 100.0)), Did::Write("abcd".into()));
    t.desk.write("  ", &blocks);
    t.desk.finish();
    t.paint();
    assert!(t.desk.history.now.is_empty());
    t.desk.undo();
    assert_eq!(t.desk.history.now.things.len(), 1);
    // Nobody has written anything: there is nothing to take back either.
    let mut t = Trial::new(page(1));
    t.desk.take_up(Pen::Text);
    t.click((30.0, 100.0));
    t.desk.finish();
    assert!(!t.desk.history.has_past());
    // At the edge they move away from it.
    t.writes((410.0, 195.0), "abcdef");
    let Form::Words(r) = t.desk.selected().unwrap().form else { panic!() };
    assert!(r.right() <= 415.0 && r.bottom() <= 195.0 && r.x > 300.0, "{r:?}");
}
#[test]
fn the_crop_can_be_put_right() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Crop, (50.0, 40.0), (300.0, 160.0));
    assert_eq!(t.desk.crop(), Area::new(50, 40, 250, 120));
    t.drag((50.0, 100.0), (20.0, 100.0));
    assert_eq!(t.desk.crop(), Area::new(20, 40, 280, 120));
    t.drag((300.0, 160.0), (900.0, 900.0));
    assert_eq!(t.desk.crop(), Area::new(20, 40, 400, 160));
    // An edge never goes beyond the other one, and a slip is nothing.
    t.drag((20.0, 100.0), (900.0, 100.0));
    assert!(t.desk.crop().w >= CROP.0 && t.desk.crop().right() == 420);
    let was = t.desk.crop();
    t.draws(Pen::Crop, (100.0, 100.0), (110.0, 104.0));
    assert_eq!(t.desk.crop(), was);
    // All of it is no crop.
    t.draws(Pen::Crop, (200.0, 100.0), (-50.0, -50.0));
    t.drag((200.0, 100.0), (900.0, 900.0));
    assert!(t.desk.history.now.crop.is_none() && !t.desk.history.now.hides());
}
/// The hand goes on where the picture has ended, with every pen and in every way.
#[test]
fn nothing_breaks_beyond_the_edges() {
    let ends = [(500.0, 100.0), (-60.0, 50.0), (210.0, -60.0), (210.0, 300.0), (500.0, 300.0), (-60.0, -60.0)];
    let mut t = Trial::new(page(1));
    t.steps = 3;
    for pen in [Pen::Free, Pen::Marker, Pen::Arrow, Pen::Box, Pen::Ring, Pen::Blur, Pen::Text, Pen::Take, Pen::Crop] {
        for from in [(210.0, 100.0), (-20.0, 100.0), (430.0, 210.0), (0.0, 0.0)] {
            t.draws(Pen::Crop, (30.0, 30.0), (390.0, 170.0));
            for to in ends {
                t.desk.take_up(pen);
                if t.drag(from, to) != Did::Nothing {
                    t.desk.write("abc", &blocks);
                }
                t.desk.finish();
                t.paint();
                // And what is selected goes along beyond them.
                if let Some(h) = t.desk.handles() {
                    let p = h.points[0].0;
                    t.drag(p, (p.0 - 200.0, p.1 + 70.0));
                }
            }
            t.check();
            while t.desk.history.has_past() {
                t.desk.undo();
                t.paint();
            }
            t.check();
        }
    }
}
/// How long the parts of a picture take on a screen of 3840 by 2160 at 200 %. `cargo test --release -p smooth-core what_drawing_costs -- --ignored --nocapture`
#[test]
#[ignore = "measures"]
fn what_drawing_costs() {
    use std::time::Instant;
    let size = (3840, 2160);
    let page: Vec<u8> = (0..size.0 * size.1).flat_map(|i| if i / size.0 / 40 % 2 == 0 && i % 7 < 3 { [30, 30, 30, 255] } else { [250, 250, 250, 255] }).collect();
    let begun = Instant::now();
    let mut d = Desk::new(&page, size, 2.0, Look { pen: Pen::Free, ink: 0, size: 1 }, History::default());
    println!("opened in {:?}", begun.elapsed());
    let trial = |d: &mut Desk, name: &str, pen: Pen, steps: usize, at: &dyn Fn(f32) -> Point| {
        d.take_up(pen);
        d.press(at(0.0), 0.0, false);
        let mut all = vec![];
        for i in 1..=steps {
            let begun = Instant::now();
            for j in 0..4 {
                let u = i as f32 - 1.0 + (j + 1) as f32 / 4.0;
                if d.wants_all() || j == 3 {
                    d.go(at(u / steps as f32), u * 2.8, false, &blocks);
                }
            }
            let news = d.paint(&page, 2.8, &[], false);
            all.push((begun.elapsed().as_secs_f32() * 1e3, news.parts.iter().map(|a| a.w as u64 * a.h as u64).sum::<u64>()));
        }
        let px = all.iter().map(|a| a.1).max().unwrap();
        let end: Vec<f32> = all[all.len() * 9 / 10..].iter().map(|a| a.0).collect();
        let mut t: Vec<f32> = all.iter().map(|a| a.0).collect();
        t.sort_by(f32::total_cmp);
        let begun = Instant::now();
        d.release(at(1.0), 1e6, false, &blocks);
        while d.moves() {
            d.paint(&page, 2.8, &[], false);
        }
        println!(
            "{name:<28} {:.3} ms in the middle, {:.3} for one of a hundred, {:.3} at the most; {:.3} at its end; {px} pixels at the most; let go in {:?}",
            t[t.len() / 2],
            t[t.len() * 99 / 100],
            t[t.len() - 1],
            end.iter().sum::<f32>() / end.len() as f32,
            begun.elapsed()
        );
    };
    let round = |u: f32| (1900.0 + 1500.0 * (u * 40.0).cos() * (0.3 + u * 0.7), 1000.0 + 900.0 * (u * 37.0).sin() * (0.3 + u * 0.7));
    trial(&mut d, "a pen, for a minute", Pen::Free, 10_000, &round);
    trial(&mut d, "another over it", Pen::Free, 2_000, &round);
    trial(&mut d, "a highlighter, for long", Pen::Marker, 3_000, &round);
    trial(&mut d, "a straight highlighter", Pen::Marker, 600, &|u| (300.0 + 3000.0 * u, 700.0));
    trial(&mut d, "an arrow", Pen::Arrow, 600, &|u| (300.0 + 3000.0 * u, 200.0 + 1700.0 * u));
    trial(&mut d, "a box over all of it", Pen::Box, 600, &|u| (100.0 + 3600.0 * u, 100.0 + 1900.0 * u));
    trial(&mut d, "a ring over all of it", Pen::Ring, 600, &|u| (100.0 + 3600.0 * u, 100.0 + 1900.0 * u));
    trial(&mut d, "a cover of 1600 by 600", Pen::Blur, 300, &|u| (300.0 + 1600.0 * u, 300.0 + 600.0 * u));
    trial(&mut d, "a cover over all of it", Pen::Blur, 60, &|u| (10.0 + 3800.0 * u, 10.0 + 2100.0 * u));
    let begun = Instant::now();
    d.kept(&page);
    println!("kept in {:?}", begun.elapsed());
}

#[test]
fn there_is_an_end_to_what_can_be_taken_back() {
    let mut t = Trial::new(page(1));
    (t.steps, t.desk.look.pen) = (1, Pen::Box);
    let n = STEPS + 30;
    for i in 0..n {
        t.desk.take_up(Pen::Box);
        t.drag((10.0 + i as f32, 10.0), (60.0 + i as f32, 90.0));
    }
    assert_eq!(t.desk.history.now.things.len(), n);
    let mut back = 0;
    while t.desk.history.has_past() {
        t.desk.undo();
        back += 1;
    }
    t.paint();
    assert_eq!((back, t.desk.history.now.things.len()), (STEPS, n - STEPS));
    t.check();
    while t.desk.history.has_next() {
        t.desk.redo();
    }
    t.paint();
    assert_eq!(t.desk.history.now.things.len(), n);
    t.check();
    // Large letters are what takes most.
    for (mb, most) in [(10, 6), (100, 1)] {
        let large = |_: &str, _: f32, _: f32, _: usize| (Stamp { w: 1, h: 1, bgra: vec![0; mb << 20], pad: 0 }, (50.0, 20.0));
        let mut t = Trial::new(page(1));
        t.desk.take_up(Pen::Text);
        t.click((40.0, 40.0));
        t.desk.write("butter", &large);
        t.desk.finish();
        for i in 1..12 {
            t.desk.change(Look { ink: i % 4, ..t.desk.look }, &large);
        }
        assert_eq!(t.desk.history.past.len(), most, "with {mb} MB each");
    }
}

/// There were no letters to be had. The words are not lost for that, and are the same in every step that has them.
#[test]
fn words_without_letters_get_them_later() {
    let none = |_: &str, _: f32, _: f32, _: usize| Default::default();
    let mut t = Trial::new(page(1));
    t.desk.take_up(Pen::Text);
    t.click((300.0, 100.0));
    t.desk.write("butter", &none);
    t.desk.finish();
    t.draws(Pen::Box, (20.0, 20.0), (60.0, 60.0));
    assert!(t.desk.lacks());
    assert_eq!(differ(&t.kept()[180 * 1000..], &t.page[180 * 1000..]), 0);
    t.desk.mend(&none);
    assert!(t.desk.lacks());
    t.desk.mend(&blocks);
    t.paint();
    assert!(!t.desk.lacks());
    t.check();
    let with = t.kept();
    t.desk.undo();
    assert!(!t.desk.lacks(), "the step before has not got them");
    t.desk.redo();
    t.paint();
    assert!(t.kept() == with && differ(&with, &t.page) > 500);
    t.check();
    // Words of nothing but room between them have none.
    t.desk.take_up(Pen::Text);
    t.click((300.0, 40.0));
    t.desk.write(" ", &none);
    assert!(!t.desk.lacks());
}

/// A whole log that was pasted: what was written before stays.
#[test]
fn there_is_an_end_to_how_much_is_written() {
    let mut t = Trial::new(page(1));
    t.desk.take_up(Pen::Text);
    t.click((100.0, 100.0));
    assert!(t.desk.write("butter", &blocks));
    let far = |_: &str, _: f32, _: f32, _: usize| (Stamp::default(), (400.0, 300_000.0));
    assert!(!t.desk.write("a log", &far));
    t.desk.finish();
    t.paint();
    assert_eq!(t.desk.selected().unwrap().words.as_ref().unwrap().text, "butter");
    let look = t.desk.look;
    t.desk.change(Look { size: 2, ..look }, &far);
    assert_eq!((t.desk.look.size, t.desk.lacks()), (look.size, false));
    t.check();
}

/// Undone and done again, moved there and back, the same squares are there, to the byte, and what is over them as well.
#[test]
fn what_is_done_again_has_the_same_squares() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Blur, (100.0, 40.0), (310.0, 125.0));
    t.draws(Pen::Blur, (260.0, 100.0), (400.0, 180.0));
    t.draws(Pen::Marker, (40.0, 80.0), (330.0, 84.0));
    let first = t.kept();
    assert_eq!(t.desk.pixels(), first);
    t.desk.take_up(Pen::Take);
    t.drag((280.0, 60.0), (240.0, 50.0));
    let moved = t.kept();
    assert!(differ(&first, &moved) > 0);
    for _ in 0..3 {
        t.desk.undo();
        t.paint();
        assert!(t.kept() == first && t.desk.pixels() == first);
        t.desk.redo();
        t.paint();
        assert!(t.kept() == moved && t.desk.pixels() == moved);
    }
    // Two covers of the same place do not tell the same story.
    let looks = |id| crate::capture::cover_only(&t.page, SIZE, &[Cover { at: SECRET, seed: id }], Area::new(0, 0, SIZE.0, SIZE.1), 1.0);
    assert_ne!(looks(1), looks(2));
}
/// Its squares are only there as long as it is: a step that can be taken back knows where a cover was, and not how it looked.
#[test]
fn the_squares_go_with_their_cover() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Blur, (100.0, 40.0), (310.0, 125.0));
    let squares = Arc::downgrade(t.desk.board.squares[0].as_ref().unwrap());
    assert_eq!(squares.strong_count(), 1);
    t.desk.undo();
    let news = t.desk.paint(&t.page, 8.0, &[], false);
    assert!(news.covers.is_empty() && !news.parts.is_empty());
    assert!(squares.upgrade().is_none() && t.desk.board.squares.is_empty() && t.desk.board.owed.is_empty());
    assert_eq!(t.desk.pixels(), t.page);
}
/// At rest nothing is left to do, and nothing is done.
#[test]
fn nothing_is_painted_where_nothing_changes() {
    let mut t = Trial::new(page(1));
    t.draws(Pen::Blur, (100.0, 40.0), (310.0, 125.0));
    t.draws(Pen::Marker, (40.0, 80.0), (330.0, 84.0));
    for _ in 0..5 {
        assert!(!t.desk.moves() && t.desk.paint(&t.page, 8.0, &[], false).is_empty());
    }
}
/// The screen gets the squares and a few parts, and never the pixels of a cover. Put together that has to be what is kept, at every step.
#[test]
fn the_squares_and_the_parts_are_the_picture() {
    let mut t = Trial::new(page(1));
    let mut screen = t.page.clone();
    let mut n = 0;
    let mut step = |t: &mut Trial, f: &dyn Fn(&mut Desk)| {
        f(&mut t.desk);
        for _ in 0..200 {
            let news = t.desk.paint(&t.page, 8.0, &[], false);
            news.covers.iter().for_each(|c| c.parts.iter().for_each(|p| c.tile.lay(&mut screen, SIZE.0, *p)));
            let from = t.desk.parts();
            news.parts.iter().for_each(|p| each_row(*p, SIZE.0, |r| screen[r.clone()].copy_from_slice(&from[r])));
            if !t.desk.moves() {
                break;
            }
        }
        n += 1;
        // Asked for its pixels it paints what it owes, so that is only done now and then.
        if n % 7 == 0 {
            assert!(t.desk.pixels() == screen, "after {n}");
        }
    };
    type Step<'a> = &'a mut dyn FnMut(&mut Trial, &dyn Fn(&mut Desk));
    let hand = |step: Step, t: &mut Trial, pen: Pen, way: &[Point]| {
        step(t, &|d| {
            d.take_up(pen);
            d.press(way[0], 0.0, false);
        });
        for w in way.windows(2) {
            for i in 1..=9 {
                let at = |a: f32, b: f32| a + (b - a) * i as f32 / 9.0;
                step(t, &|d| d.go((at(w[0].0, w[1].0), at(w[0].1, w[1].1)), 0.0, false, &blocks));
            }
        }
        step(t, &|d| _ = d.release(way[way.len() - 1], 0.0, false, &blocks));
    };
    hand(&mut step, &mut t, Pen::Blur, &[(100.0, 40.0), (310.0, 125.0), (290.0, 110.0)]);
    hand(&mut step, &mut t, Pen::Marker, &[(40.0, 80.0), (330.0, 84.0)]);
    hand(&mut step, &mut t, Pen::Blur, &[(20.0, 150.0), (200.0, 70.0), (240.0, 60.0)]);
    hand(&mut step, &mut t, Pen::Arrow, &[(80.0, 150.0), (240.0, 70.0)]);
    hand(&mut step, &mut t, Pen::Take, &[(280.0, 60.0), (200.0, 90.0), (330.0, 140.0), (390.0, 20.0)]);
    hand(&mut step, &mut t, Pen::Crop, &[(60.0, 30.0), (350.0, 180.0)]);
    hand(&mut step, &mut t, Pen::Take, &[(100.0, 120.0), (140.0, 60.0), (60.0, 130.0)]);
    for _ in 0..7 {
        step(&mut t, &|d| d.undo());
    }
    for _ in 0..7 {
        step(&mut t, &|d| d.redo());
    }
    assert!(t.desk.pixels() == screen);
    t.check();
}

/// Text is found in the picture before anything is covered. A highlighter that went along a covered line would tell where it is.
#[test]
fn a_highlighter_does_not_find_a_line_that_is_covered() {
    let hidden = rect(130.0, 72.0, 120.0, 14.0);
    let done = |lines: Vec<Rect>, cover: bool| {
        let mut t = Trial::new(page(1));
        t.lines = lines;
        if cover {
            t.draws(Pen::Blur, (100.0, 50.0), (310.0, 110.0));
        }
        t.draws(Pen::Marker, (110.0, 86.0), (290.0, 88.0));
        t.check();
        t.kept()
    };
    assert!(done(vec![hidden], false) != done(vec![], false), "it goes along a line that is seen");
    assert!(done(vec![hidden], true) == done(vec![], true));
    // Nor if only the end of it is covered: how tall it is comes from all of it.
    let long = rect(20.0, 72.0, 130.0, 14.0);
    assert!(done(vec![long], true) == done(vec![], true));
}
