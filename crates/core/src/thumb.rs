// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The picture of what plays. Players hand over anything: covers, pictures of a film, and films that lie between black
//! bars or on a blurred copy of themselves, because the site wanted another shape.

/// Wider than that it is the picture of a film, and gets a place of that shape.
const FILM: f32 = 1.25;
pub fn is_film(w: u32, h: u32) -> bool {
    w as f32 >= h as f32 * FILM
}

/// Shapes a picture really has. Only one of these is looked for between bars.
const SHAPES: [(u32, u32); 7] = [(16, 9), (1, 1), (4, 3), (9, 16), (21, 9), (4, 5), (2, 1)];
/// Narrower than this share on either side is no bar.
const LEAST: f32 = 0.05;

/// Where in `w`×`h` pixels (4 bytes each) the picture lies, if there are bars around it: x, y, width, height. In doubt there are none.
pub fn trim(w: u32, h: u32, px: &[u8]) -> Option<(u32, u32, u32, u32)> {
    if w < 32 || h < 32 || px.len() < (w * h * 4) as usize {
        return None;
    }
    let light = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        px[i..i + 3].iter().map(|v| *v as i32).sum::<i32>() / 3
    };
    SHAPES.into_iter().find_map(|(a, b)| {
        let (iw, ih) = (h * a / b, w * b / a);
        // Bars at the sides, or above and below. Across: from the edge inwards.
        let (side, far, along) = if iw < w { (true, w, h) } else { (false, h, w) };
        let bar = (far - if side { iw } else { ih }) / 2;
        if (bar as f32) < far as f32 * LEAST {
            return None;
        }
        let at = |d: u32, l: u32| if side { light(d, l) } else { light(l, d) };
        // Rounding, and the soft edge of a compressed picture.
        let slack = 2 + far / 100;
        let near = |n: u32| (n.saturating_sub(slack).max(3)..=(n + slack).min(far / 2 - 2)).filter(|d| bars(*d, far, along, &at)).max();
        let n = near(bar)?;
        Some(if side { (n, 0, w - 2 * n, h) } else { (0, n, w, h - 2 * n) })
    })
}
/// Do the first and last `n` lines have nothing to show, and does something begin right behind them?
fn bars(n: u32, far: u32, along: u32, at: &impl Fn(u32, u32) -> i32) -> bool {
    let all = |f: &dyn Fn(u32) -> bool| (0..along).filter(|l| f(*l)).count() as f32 / along as f32;
    let one = |d: &dyn Fn(u32) -> u32| {
        // Compressed black is not quite black. The last line or two may have a bit of the picture in them.
        let inner = n.saturating_sub(2).max(1);
        let black = (0..inner).all(|i| all(&|l| at(d(i), l) > 26) < 0.01);
        if black {
            // The picture may have dark parts at its edge too.
            return all(&|l| at(d(n + 1), l) - at(d(inner - 1), l) > 12) > 0.35;
        }
        // Blurred, or one colour: hardly a difference from one point to the next.
        let calm = |i: u32| {
            (1..along).map(|l| (at(d(i), l) - at(d(i), l - 1)).abs()).sum::<i32>() as f32 / along as f32 + (0..along).map(|l| (at(d(i), l) - at(d(i + 1), l)).abs()).sum::<i32>() as f32 / along as f32
        };
        let quiet = (0..inner.saturating_sub(1)).map(calm).fold(0.0, f32::max) < 5.0;
        quiet && all(&|l| (at(d(n + 1), l) - at(d(inner - 1), l)).abs() > 14) > 0.6
    };
    one(&|i| i) && one(&|i| far - 1 - i)
}

/// The largest square in the middle: x, y, width, height.
pub fn middle(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let s = w.min(h);
    ((w - s) / 2, (h - s) / 2, s, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `inner` lies in the middle of w×h; `ground` is what is around it.
    fn picture(w: u32, h: u32, inner: (u32, u32), ground: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let (x0, y0) = ((w - inner.0) / 2, (h - inner.1) / 2);
        let mut v = vec![];
        for y in 0..h {
            for x in 0..w {
                let inside = x >= x0 && x < x0 + inner.0 && y >= y0 && y < y0 + inner.1;
                let busy = 60 + (((x / 3).wrapping_mul(2654435761) ^ (y / 3).wrapping_mul(40503)) >> 7) % 180;
                let c = if inside { busy as u8 } else { ground(x, y) };
                v.extend([c, c, c, 255]);
            }
        }
        v
    }
    fn close(a: Option<(u32, u32, u32, u32)>, b: (u32, u32, u32, u32)) -> bool {
        a.is_some_and(|a| a.0.abs_diff(b.0) <= 4 && a.1.abs_diff(b.1) <= 4 && a.2.abs_diff(b.2) <= 8 && a.3.abs_diff(b.3) <= 8 && a.0 >= b.0 && a.1 >= b.1)
    }

    #[test]
    fn black_bars_go() {
        let film = picture(400, 300, (400, 224), |x, y| ((x ^ y) % 5) as u8);
        assert!(close(trim(400, 300, &film), (0, 38, 400, 224)), "{:?}", trim(400, 300, &film));
        let cover = picture(400, 224, (224, 224), |_, _| 0);
        assert!(close(trim(400, 224, &cover), (88, 0, 224, 224)), "{:?}", trim(400, 224, &cover));
        let phone = picture(400, 224, (126, 224), |_, _| 3);
        assert!(close(trim(400, 224, &phone), (137, 0, 126, 224)), "{:?}", trim(400, 224, &phone));
    }
    #[test]
    fn blurred_ones_too() {
        let cover = picture(400, 224, (224, 224), |x, y| (90.0 + 60.0 * ((x as f32) / 70.0).sin() * ((y as f32) / 60.0).cos()) as u8);
        assert!(close(trim(400, 224, &cover), (88, 0, 224, 224)), "{:?}", trim(400, 224, &cover));
    }
    #[test]
    fn a_picture_that_fills_its_shape_stays_whole() {
        let whole = picture(400, 224, (400, 224), |_, _| 0);
        assert_eq!(trim(400, 224, &whole), None);
        assert_eq!(trim(300, 300, &picture(300, 300, (300, 300), |_, _| 0)), None);
        // Dark at the edges, but not in a shape that anybody uses; only on one side; and all of it black or one colour.
        assert_eq!(trim(400, 224, &picture(400, 224, (330, 224), |_, _| 0)), None);
        let mut one = picture(400, 224, (400, 224), |_, _| 0);
        (0..224).for_each(|y| one[y * 1600..y * 1600 + 88 * 4].fill(0));
        assert_eq!(trim(400, 224, &one), None);
        assert_eq!(trim(400, 224, &vec![0; 400 * 224 * 4]), None);
        assert_eq!(trim(400, 224, &vec![120; 400 * 224 * 4]), None);
        // The night sky with a light in the middle, and a soft sunset.
        let glow = |x: u32, y: u32| (255.0 - (x as f32 - 200.0).hypot(y as f32 - 112.0) * 1.6).max(0.0) as u8;
        let sky: Vec<u8> = (0..224).flat_map(|y| (0..400).flat_map(move |x| [glow(x, y), glow(x, y), glow(x, y), 255])).collect();
        assert_eq!(trim(400, 224, &sky), None);
        assert_eq!(trim(4, 4, &[0; 64]), None);
    }
    #[test]
    fn the_cover_in_the_picture_of_a_video_comes_out_square() {
        assert_eq!((middle(720, 405), middle(300, 300), middle(3, 8)), ((157, 0, 405, 405), (0, 0, 300, 300), (0, 2, 3, 3)));
        // A cover between two bars in a video, which lies between bars above and below.
        let (mut w, mut h, mut px) = (400, 300, picture(400, 300, (224, 224), |_, y| if (38..262).contains(&y) { 90 } else { 0 }));
        for _ in 0..2 {
            let (x, y, a, b) = trim(w, h, &px).unwrap();
            px = (y..y + b).flat_map(|l| px[((l * w + x) * 4) as usize..((l * w + x + a) * 4) as usize].to_vec()).collect();
            (w, h) = (a, b);
        }
        assert!(w.abs_diff(224) <= 6 && h.abs_diff(224) <= 6, "{w}×{h}");
    }
    #[test]
    fn a_film_is_wide() {
        assert!(is_film(1280, 720) && is_film(480, 360) && !is_film(300, 300) && !is_film(720, 1280) && !is_film(310, 300));
    }
}
