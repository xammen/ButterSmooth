// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What one copy of the program leaves to the next: all icons and badges, so that no program has to be asked for them again.
//!
//! The two may be of different versions. A copy that cannot read what it is given says so, and asks all programs, as at the first
//! start. So whoever changes anything here gives it another number.
use super::*;

const KIND: u32 = 1;

fn bytes(to: &mut Vec<u8>, b: &[u8]) {
    to.extend((b.len() as u32).to_le_bytes());
    to.extend(b);
}
fn picture(to: &mut Vec<u8>, p: &Pixels) {
    to.extend(p.w.to_le_bytes());
    to.extend(p.h.to_le_bytes());
    bytes(to, &p.bgra);
}
pub(super) fn write(icons: &[Icon], badges: &Badges) -> Vec<u8> {
    let mut to = KIND.to_le_bytes().to_vec();
    to.extend((icons.len() as u32).to_le_bytes());
    for i in icons {
        to.extend((i.hwnd as i64).to_le_bytes());
        to.extend(i.guid.to_le_bytes());
        for n in [i.uid, i.callback, i.version, i.hidden as u32, i.image.is_some() as u32] {
            to.extend(n.to_le_bytes());
        }
        bytes(&mut to, i.pin_key.as_bytes());
        bytes(&mut to, i.tip.as_bytes());
        if let Some(p) = &i.image {
            picture(&mut to, p);
        }
    }
    to.extend((badges.len() as u32).to_le_bytes());
    for (h, p) in badges {
        to.extend((*h as i64).to_le_bytes());
        picture(&mut to, p);
    }
    to
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn window(&mut self) -> Option<isize> {
        Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?) as isize)
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
    fn picture(&mut self) -> Option<Arc<Pixels>> {
        let (w, h) = (self.u32()?, self.u32()?);
        let bgra = self.bytes()?.to_vec();
        // However large: some programs give theirs as large as they have it.
        (bgra.len() as u64 == w as u64 * h as u64 * 4).then(|| Arc::new(Pixels { w, h, bgra }))
    }
}
pub(super) fn read(b: &[u8]) -> Option<(Vec<Icon>, Badges)> {
    let mut r = Reader(b);
    if r.u32()? != KIND {
        return None;
    }
    let mut icons = vec![];
    for _ in 0..r.u32()? {
        let hwnd = r.window()?;
        let guid = u128::from_le_bytes(r.take(16)?.try_into().ok()?);
        let [uid, callback, version, hidden, image] = [r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?];
        let (pin_key, tip) = (smooth_core::config::lasting_tray_key(r.text()?), r.text()?);
        let image = if image != 0 { Some(r.picture()?) } else { None };
        icons.push(Icon { hwnd, uid, guid, pin_key, tip, image, hidden: hidden != 0, callback, version, words: true });
    }
    let mut badges = Badges::new();
    for _ in 0..r.u32()? {
        badges.insert(r.window()?, r.picture()?);
    }
    r.0.is_empty().then_some((icons, badges))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_of_it_arrives_or_nothing() {
        let p = |n| Arc::new(Pixels { w: 2, h: 1, bgra: vec![n; 8] });
        let one = Icon { hwnd: -5, uid: 3, guid: u128::MAX - 1, pin_key: "app:é:3".into(), tip: "Größe".into(), image: Some(p(7)), hidden: true, callback: 1025, version: 4, words: true };
        let icons = vec![one, Icon { hwnd: 9, words: true, ..Default::default() }];
        let badges = Badges::from([(11, p(1)), (12, p(2))]);
        let b = write(&icons, &badges);
        assert_eq!(read(&b), Some((icons, badges)));
        assert!((0..b.len()).all(|n| read(&b[..n]).is_none()), "cut off anywhere");
        let mut other = b.clone();
        other[0] = 2;
        assert!(read(&other).is_none() && read(&[b, vec![0]].concat()).is_none());
        let large = vec![Icon { image: Some(Arc::new(Pixels { w: 1500, h: 1100, bgra: vec![9; 1500 * 1100 * 4] })), words: true, ..Default::default() }];
        assert_eq!(read(&write(&large, &Badges::new())), Some((large, Badges::new())), "one huge picture must not cost all others");
        assert_eq!(read(&write(&[], &Badges::new())), Some((vec![], Badges::new())));
    }
}
