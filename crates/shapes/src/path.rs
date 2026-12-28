//! Outlines written down as in SVG: the `d` of a `<path>`. Only for files that come with the program.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move((f32, f32)),
    Line((f32, f32)),
    Quad((f32, f32), (f32, f32)),
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    /// Radii, how far they are turned in degrees, the long way round, clockwise, and where it ends.
    Arc((f32, f32), f32, bool, bool, (f32, f32)),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
    /// Where two parts of it lie on each other there is a hole, whichever way round they go.
    pub even_odd: bool,
}

struct Read<'a>(&'a [u8]);
impl Read<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n' | b'\r' | b'\t', rest @ ..] = self.0 {
            self.0 = rest;
        }
    }
    /// Numbers need nothing between them: `.5-.3.1` are three.
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let (mut n, mut dot, mut exp) = (0, false, false);
        for (i, b) in self.0.iter().enumerate() {
            match b {
                b'0'..=b'9' => {}
                b'-' | b'+' if i == 0 || matches!(self.0[i - 1], b'e' | b'E') => {}
                b'.' if !dot && !exp => dot = true,
                b'e' | b'E' if i > 0 && !exp => exp = true,
                _ => break,
            }
            n = i + 1;
        }
        let v = std::str::from_utf8(&self.0[..n]).ok()?.parse().ok()?;
        self.0 = &self.0[n..];
        Some(v)
    }
    /// One digit, and the next number may begin right after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let (b, rest) = self.0.split_first()?;
        self.0 = rest;
        matches!(b, b'0' | b'1').then_some(*b == b'1')
    }
    fn letter(&mut self) -> Option<u8> {
        self.skip();
        let (b, rest) = self.0.split_first().filter(|b| b.0.is_ascii_alphabetic())?;
        self.0 = rest;
        Some(*b)
    }
}

impl Path {
    /// The first path of an SVG file.
    pub fn of_svg(svg: &str) -> Option<Path> {
        let d = svg.split(" d=\"").nth(1)?.split('"').next()?;
        Some(Path { segs: segs(d)?, even_odd: svg.contains("fill-rule=\"evenodd\"") })
    }
}

fn segs(d: &str) -> Option<Vec<Seg>> {
    let mut r = Read(d.as_bytes());
    let mut out = vec![];
    let ((mut x, mut y), mut start) = ((0.0, 0.0), (0.0, 0.0));
    // The last handle of a curve, for one that goes on from it.
    let mut bend: Option<(f32, f32)> = None;
    let mut cmd = 0u8;
    loop {
        match r.letter() {
            Some(c) => cmd = c,
            None if r.0.is_empty() => return Some(out),
            // More of the same; after the first point of a figure these are lines.
            None => match cmd {
                0 | b'z' | b'Z' => return None,
                b'm' => cmd = b'l',
                b'M' => cmd = b'L',
                _ => {}
            },
        }
        let (dx, dy) = if cmd.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        let point = |r: &mut Read| Some((r.num()? + dx, r.num()? + dy));
        let went_on = bend.take().map_or((x, y), |b| (2.0 * x - b.0, 2.0 * y - b.1));
        let seg = match cmd.to_ascii_lowercase() {
            b'm' => {
                start = point(&mut r)?;
                Seg::Move(start)
            }
            b'l' => Seg::Line(point(&mut r)?),
            b'h' => Seg::Line((r.num()? + dx, y)),
            b'v' => Seg::Line((x, r.num()? + dy)),
            b'c' => Seg::Cubic(point(&mut r)?, point(&mut r)?, point(&mut r)?),
            b's' => Seg::Cubic(went_on, point(&mut r)?, point(&mut r)?),
            b'q' => Seg::Quad(point(&mut r)?, point(&mut r)?),
            b't' => Seg::Quad(went_on, point(&mut r)?),
            b'a' => Seg::Arc((r.num()?, r.num()?), r.num()?, r.flag()?, r.flag()?, point(&mut r)?),
            b'z' => Seg::Close,
            _ => return None,
        };
        (x, y) = match seg {
            Seg::Move(p) | Seg::Line(p) | Seg::Arc(.., p) => p,
            Seg::Quad(b, p) | Seg::Cubic(_, b, p) => {
                bend = Some(b);
                p
            }
            Seg::Close => start,
        };
        out.push(seg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Seg::*;
    #[test]
    fn reads_what_drawing_programs_write() {
        assert_eq!(segs("M1 2l.5-.5.5 1H4V.5z").unwrap(), [Move((1.0, 2.0)), Line((1.5, 1.5)), Line((2.0, 2.5)), Line((4.0, 2.5)), Line((4.0, 0.5)), Close]);
        // Flags stuck to the number after them, and a figure that begins where the last one did.
        assert_eq!(segs("m2 2a1 1.5 0 012 2zm1 1h1").unwrap(), [Move((2.0, 2.0)), Arc((1.0, 1.5), 0.0, false, true, (4.0, 4.0)), Close, Move((3.0, 3.0)), Line((4.0, 3.0))]);
        assert_eq!(segs("M0 0q1 0 1 1t1 1").unwrap(), [Move((0.0, 0.0)), Quad((1.0, 0.0), (1.0, 1.0)), Quad((1.0, 2.0), (2.0, 2.0))]);
        assert_eq!(segs("M0 0c0 1 1 1 1 0s1-1 1 0").unwrap()[2], Cubic((1.0, -1.0), (2.0, -1.0), (2.0, 0.0)));
        assert_eq!(segs("M0 0 1e1 2 3 4").unwrap(), [Move((0.0, 0.0)), Line((10.0, 2.0)), Line((3.0, 4.0))]);
    }
    #[test]
    fn what_makes_no_sense_is_nothing() {
        for bad in ["1 2", "M1", "M0 0x1", "M0 0a1 1 0 2 0 1 1", "M0 0z1"] {
            assert_eq!(segs(bad), None, "{bad}");
        }
        assert_eq!(Path::of_svg("<svg/>"), None);
        assert_eq!(Path::of_svg("<path id=\"a\" d=\"M0 0h1z\" fill-rule=\"evenodd\"/>").map(|p| (p.segs.len(), p.even_odd)), Some((3, true)));
    }
}
