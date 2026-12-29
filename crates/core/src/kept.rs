// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the bar looked like the last time, so that it is complete from its first picture on. Everything in it is looked up
//! again afterwards: this is never more than a good guess.
//!
//! One file: a mark, the length of a part in JSON, that part, and then the pixels of all pictures, one after the other. They
//! are not packed, as reading them has to take no time at all.
use crate::feeds::Weather;
use crate::tasks::Shortcut;
use crate::usage::Plan;
use serde::{Deserialize, Serialize};

const MARK: &[u8] = b"smooth bar 1\n";
/// No picture on the bar is larger.
const SIDE: u32 = 256;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// How large the icons of apps were asked for.
    pub size: i32,
    /// What is pinned to the Windows taskbar.
    pub pins: Vec<Shortcut>,
    /// The order of the apps.
    pub order: Vec<String>,
    /// Id, name and program of all that is installed.
    pub apps: Vec<[String; 3]>,
    pub plans: Vec<Plan>,
    /// And when it was asked for, in seconds.
    pub weather: Option<(i64, Weather)>,
    pub icons: Vec<Picture>,
    /// Icons of the notification area that are pinned to the bar.
    pub tray: Vec<Picture>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub key: String,
    pub w: u32,
    pub h: u32,
}
impl Picture {
    fn bytes(&self) -> Option<usize> {
        ((1..=SIDE).contains(&self.w) && (1..=SIDE).contains(&self.h)).then(|| (self.w * self.h * 4) as usize)
    }
}

impl Kept {
    /// `pixels`: of the icons and then of the tray, premultiplied BGRA.
    pub fn pack(&self, pixels: &[&[u8]]) -> Vec<u8> {
        let text = serde_json::to_vec(self).unwrap_or_default();
        let mut out = [MARK, &(text.len() as u32).to_le_bytes(), &text].concat();
        pixels.iter().for_each(|p| out.extend_from_slice(p));
        out
    }
    /// `None` for anything that is not just as it was written.
    pub fn unpack(file: &[u8]) -> Option<(Kept, Vec<&[u8]>)> {
        let (len, rest) = file.strip_prefix(MARK)?.split_first_chunk::<4>()?;
        let (text, mut rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
        let k: Kept = serde_json::from_slice(text).ok()?;
        let mut all = vec![];
        for p in k.icons.iter().chain(&k.tray) {
            let (one, more) = rest.split_at_checked(p.bytes()?)?;
            all.push(one);
            rest = more;
        }
        rest.is_empty().then_some((k, all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    use crate::feeds::Sky;
    fn some() -> (Kept, Vec<Vec<u8>>) {
        let p = |key: &str, w, h| Picture { key: key.into(), w, h };
        let k = Kept {
            size: 64,
            pins: vec![Shortcut { id: "a".into(), program: "é".into(), file: String::new() }],
            order: vec!["b".into(), "a".into()],
            apps: vec![["a".into(), "An app".into(), r"C:\\a.exe".into()]],
            plans: vec![Plan { id: "x".into(), seen: 5, ..Default::default() }],
            weather: Some((
                9,
                Weather {
                    temp: 17.5,
                    feels: 15.0,
                    wind: 3.0,
                    humidity: 60.0,
                    sky: Sky::Rain,
                    day: true,
                    hours: vec![(5, 1.5, Sky::Clear, 0.0)],
                    days: vec![(Date::new(2026, 5, 14), 1.0, 9.0, Sky::Partly)],
                },
            )),
            icons: vec![p("a", 2, 3), p("b", 1, 1)],
            tray: vec![p("t", 2, 2)],
        };
        (k, vec![vec![1; 24], vec![2; 4], vec![3; 16]])
    }
    #[test]
    fn it_comes_back_as_it_was() {
        let (k, px) = some();
        let file = k.pack(&px.iter().map(|p| &p[..]).collect::<Vec<_>>());
        let (back, all) = Kept::unpack(&file).unwrap();
        assert_eq!(back, k);
        assert_eq!(all, px);
        assert_eq!(Kept::unpack(&Kept::default().pack(&[])), Some((Kept::default(), vec![])));
    }
    #[test]
    fn half_a_file_is_none() {
        let (k, px) = some();
        let file = k.pack(&px.iter().map(|p| &p[..]).collect::<Vec<_>>());
        for n in 0..file.len() {
            assert_eq!(Kept::unpack(&file[..n]), None, "{n} bytes");
        }
        assert_eq!(Kept::unpack(&[&file[..], b"!"].concat()), None);
        let huge = Kept { icons: vec![Picture { key: String::new(), w: u32::MAX, h: 2 }], ..Default::default() };
        assert_eq!(Kept::unpack(&huge.pack(&[])), None);
    }
}
