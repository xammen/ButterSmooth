// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The words of a dictation as they come, letter by letter. Each letter is a thing of its own: it has a place it glides to, it is
//! born out of a slight blur, it gets its full light once the words are sure, and it melts when the program has changed its mind.
//!
//! Nothing in here knows a clock or a screen. Times are seconds since whatever moment, places are units of the interface, and `look`
//! says how a letter looks at any time. Whoever shows them can so work out the whole way at once, and leave it to the compositor.

/// How long a letter takes to be born, and to melt: when it is corrected, and when all of them lift off.
pub const BIRTH: f64 = 0.52;
pub const MELT: f64 = 0.26;
pub const LIFT: f64 = 0.34;
/// The blur a letter comes out of, and the one it goes into, as the deviation of a Gauss curve.
pub const BLUR: f32 = 3.2;
pub const MELTED: f32 = 3.0;
/// How bright a letter is that may still change.
pub const UNSURE: f32 = 0.62;
/// What was corrected stays butter for a moment, and then takes that long to turn white.
const WARM: f64 = 0.26;
const COOLS: f64 = 0.9;
/// The springs of the letters, of the line that scrolls and of the light at its end: how quick they are.
pub const PLACE: f32 = 13.0;
pub const SCROLL: f32 = 9.0;
pub const GLOW: f32 = 8.0;
/// How quickly a letter becomes sure.
pub const SURE: f32 = 5.0;
/// Beyond the left edge by so much, nobody sees a letter come back.
const GONE: f32 = 160.0;

/// A place on a critically damped spring: it arrives once and never swings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    from: f32,
    speed: f32,
    pub to: f32,
    since: f64,
    quick: f32,
}
impl Way {
    pub fn new(at: f32, quick: f32) -> Way {
        Way { from: at, speed: 0.0, to: at, since: 0.0, quick }
    }
    /// Where it is, and how fast it goes.
    pub fn at(&self, now: f64) -> (f32, f32) {
        let (t, d) = ((now - self.since).max(0.0) as f32, self.from - self.to);
        let (e, c) = ((-self.quick * t).exp(), self.speed + self.quick * d);
        (self.to + (d + c * t) * e, (self.speed - self.quick * c * t) * e)
    }
    /// Somewhere else from now on, from where it is and as fast as it goes. Says whether that is another place than before.
    pub fn go(&mut self, now: f64, to: f32) -> bool {
        if to == self.to {
            return false;
        }
        let (from, speed) = self.at(now);
        *self = Way { from, speed, to, since: now, ..*self };
        true
    }
    /// It is as good as there after that many seconds.
    pub fn left(&self, now: f64) -> f64 {
        const NEAR: f32 = 0.05;
        let far = |t: f64| {
            let (x, v) = self.at(t);
            (x - self.to).abs() > NEAR || v.abs() > 1.0
        };
        let mut t = now;
        while far(t) && t < now + 4.0 {
            t += 0.02;
        }
        t - now
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    at: f64,
    up: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    /// By this it is known, for as long as it lives.
    pub id: u64,
    pub c: char,
    pub place: Way,
    born: f64,
    /// It mends an older text: it comes where it belongs, and in the colour of butter.
    pub mends: bool,
    /// From, to and since when.
    sure: (f32, f32, f64),
    end: Option<End>,
}

/// How a letter looks at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub x: f32,
    pub y: f32,
    pub alpha: f32,
    pub blur: f32,
    pub scale: f32,
    /// 1 butter, 0 white.
    pub warm: f32,
}

impl Letter {
    pub fn look(&self, now: f64, still: bool) -> Look {
        let p = ((now - self.born) / BIRTH).clamp(0.0, 1.0) as f32;
        let q = 1.0 - (1.0 - p).powf(3.2);
        let light = UNSURE + (1.0 - UNSURE) * self.surety(now);
        let mut l = Look {
            x: self.place.at(now).0,
            y: if self.mends { 0.0 } else { (1.0 - q) * 5.0 },
            alpha: (1.0 - (1.0 - q).powf(1.6)) * light,
            blur: (1.0 - q).powf(1.15) * BLUR,
            scale: 0.9 + 0.1 * q,
            warm: if self.mends { 1.0 - ((now - self.born - WARM) / COOLS).clamp(0.0, 1.0) as f32 } else { 0.0 },
        };
        if still {
            l = Look { y: 0.0, alpha: q * light, blur: 0.0, scale: 1.0, ..l };
        }
        if let Some(e) = self.end {
            let p = ((now - e.at) / if e.up { LIFT } else { MELT }).clamp(0.0, 1.0) as f32;
            let q = p * p * (3.0 - 2.0 * p);
            l.alpha *= 1.0 - q;
            if !still {
                l.blur += q * MELTED;
                l.y -= q * if e.up { 13.0 } else { 4.0 };
                l.scale *= if e.up { 1.0 } else { 1.0 - q * 0.08 };
            }
        }
        l
    }
    fn surety(&self, now: f64) -> f32 {
        let (from, to, since) = self.sure;
        to + (from - to) * (-SURE * (now - since).max(0.0) as f32).exp()
    }
    /// It is on its way out.
    pub fn goes(&self) -> bool {
        self.end.is_some()
    }
    /// Until when anything but its place changes, and when that begins.
    pub fn busy(&self) -> (f64, f64) {
        if let Some(e) = self.end {
            return (e.at, e.at + if e.up { LIFT } else { MELT });
        }
        let born = self.born + if self.mends { WARM + COOLS } else { BIRTH };
        let sure = if self.sure.0 == self.sure.1 { self.sure.2 } else { self.sure.2 + 1.0 };
        (self.born, born.max(sure))
    }
}

/// What happened to a letter, for whoever shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Born(u64),
    /// It has another place to be.
    Moves(u64),
    /// Its light changes, or it begins to melt.
    Turns(u64),
    /// Nobody can see it any more.
    Gone(u64),
}

/// The line with all of them.
#[derive(Clone, Debug)]
pub struct Words {
    pub letters: Vec<Letter>,
    pub leaving: Vec<Letter>,
    text: String,
    /// So many characters of the text are beyond the left edge for good, and have no letters any more. `ahead`: how wide they are.
    stowed: usize,
    ahead: f32,
    pub end: f32,
    pub scroll: Way,
    pub glow: Way,
    room: f32,
    next: u64,
}

impl Words {
    /// `room`: how much of the line is seen before it scrolls.
    pub fn new(room: f32) -> Words {
        Words { letters: vec![], leaving: vec![], text: String::new(), stowed: 0, ahead: 0.0, end: 0.0, scroll: Way::new(0.0, SCROLL), glow: Way::new(0.0, GLOW), room, next: 0 }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn letter(&self, id: u64) -> Option<&Letter> {
        self.letters.iter().chain(&self.leaving).find(|l| l.id == id)
    }
    /// How far the soft edge at the left reaches in: it is there only once something has gone by.
    pub fn edge(scroll: f32) -> f32 {
        (-scroll * 1.4).clamp(0.0, 30.0)
    }

    /// The text is this now, and its first `sure` characters will hardly change. `edges`: where each character of a text begins, and
    /// where the last one ends.
    pub fn say(&mut self, now: f64, next: &str, sure: usize, edges: &dyn Fn(&str) -> Vec<f32>) -> Vec<News> {
        let mut news = self.tidy(now);
        news.extend(self.stow(now, next));
        let was: Vec<char> = self.text.chars().skip(self.stowed).collect();
        let is: Vec<char> = next.chars().skip(self.stowed).collect();
        let at: Vec<f32> = {
            let rest: String = is.iter().collect();
            let mut at: Vec<f32> = edges(&rest).into_iter().map(|x| x + self.ahead).collect();
            // Whoever measures may not know every character, but there is one place for each.
            let last = at.last().copied().unwrap_or(self.ahead);
            at.resize(is.len() + 1, last);
            at
        };
        let (keep, fold) = compare(&was, &is, &at);
        let mut old: Vec<Option<Letter>> = std::mem::take(&mut self.letters).into_iter().map(Some).collect();
        let kept: Vec<Option<Letter>> = keep.iter().map(|k| k.and_then(|k| old.get_mut(k)?.take())).collect();
        let mut gone = 0;
        for (k, mut l) in old.into_iter().enumerate().filter_map(|(k, l)| Some((k, l?))) {
            let place = fold.iter().find(|f| f.0 == k).map(|f| f.1);
            // One after the other, but nobody waits for the last of many.
            let wait = if place.is_some() { (gone * 2).min(30) } else { (gone * 10).min(70) };
            gone += 1;
            l.end = Some(End { at: now + wait as f64 / 1000.0, up: false });
            news.push(News::Turns(l.id));
            if place.is_some_and(|x| l.place.go(now, x)) {
                news.push(News::Moves(l.id));
            }
            self.leaving.push(l);
        }
        let (first, pace) = if gone > 0 { (0.045, 0.024) } else { (0.0, 0.019) };
        let mut born = 0;
        for (k, l) in kept.into_iter().enumerate() {
            let light = if self.stowed + k < sure { 1.0 } else { 0.0 };
            let l = match l {
                Some(mut l) => {
                    if l.place.go(now, at[k]) {
                        news.push(News::Moves(l.id));
                    }
                    if l.sure.1 != light {
                        l.sure = (l.surety(now), light, now);
                        news.push(News::Turns(l.id));
                    }
                    l
                }
                None => {
                    self.next += 1;
                    let place = Way { since: now, ..Way::new(at[k], PLACE) };
                    let mends = gone > 0 && k + 1 < was.len();
                    let l = Letter { id: self.next, c: is[k], place, born: now + first + born as f64 * pace, mends, sure: (0.0, light, now), end: None };
                    born += 1;
                    news.push(News::Born(l.id));
                    l
                }
            };
            self.letters.push(l);
        }
        self.text = next.to_string();
        self.end = at.last().copied().unwrap_or(0.0);
        self.scroll.go(now, (self.room - self.end).min(0.0));
        self.glow.go(now, self.end);
        news
    }
    /// All of them lift off, from the first to the last. The text goes to where it was meant for.
    pub fn lift(&mut self, now: f64) -> Vec<News> {
        let mut news = self.tidy(now);
        // Those that are seen, not those far to the left: the last may not come too late.
        let left = -self.scroll.at(now).0 - 40.0;
        let mut k = 0;
        for mut l in std::mem::take(&mut self.letters) {
            let x = l.place.at(now).0;
            l.end = Some(End { at: now + k as f64 * 0.003, up: true });
            if x > left {
                k += 1;
            }
            if l.place.go(now, x) {
                news.push(News::Moves(l.id));
            }
            news.push(News::Turns(l.id));
            self.leaving.push(l);
        }
        news
    }
    /// Forget those that have melted.
    pub fn tidy(&mut self, now: f64) -> Vec<News> {
        let (gone, stay) = std::mem::take(&mut self.leaving).into_iter().partition(|l| l.busy().1 <= now);
        self.leaving = stay;
        gone.into_iter().map(|l: Letter| News::Gone(l.id)).collect()
    }
    /// What has long scrolled by needs no letters. The text keeps it.
    fn stow(&mut self, now: f64, next: &str) -> Vec<News> {
        // Something far back has changed after all. Nobody sees that place, so what is there needs no letters either.
        let edge = -self.scroll.at(now).0.max(self.scroll.to) - GONE;
        let same = self.text.chars().zip(next.chars()).take_while(|(a, b)| a == b).count();
        let rests = |l: &Letter| l.sure.1 == 1.0 && l.busy().1 <= now && l.place.to < edge;
        let n = self.letters.iter().take(same.saturating_sub(self.stowed)).take_while(|l| rests(l)).count();
        if n < 24 {
            return vec![];
        }
        self.ahead = self.letters.get(n).map_or(self.end, |l| l.place.to);
        self.stowed += n;
        self.letters.drain(..n).map(|l| News::Gone(l.id)).collect()
    }
    /// Until when anything moves.
    pub fn busy(&self, now: f64) -> f64 {
        let ways = self.letters.iter().chain(&self.leaving).map(|l| (l.busy().1 - now).max(l.place.left(now)));
        ways.fold(self.scroll.left(now).max(self.glow.left(now)), f64::max).max(0.0)
    }
}

/// For each character that is there now, which of the old ones it is; and for the old ones of a word that is quite another now, where
/// they fold up while they melt.
type Compared = (Vec<Option<usize>>, Vec<(usize, f32)>);

/// First by words, then by letters inside the words that changed.
fn compare(was: &[char], is: &[char], at: &[f32]) -> Compared {
    let (a, b) = (cut(was), cut(is));
    let (mut keep, mut fold) = (vec![None; is.len()], vec![]);
    let (mut i, mut j) = (0, 0);
    let words = common(&a, &b, |p, q| was[p.clone()] == is[q.clone()]);
    for (x, y) in words.into_iter().chain([(a.len(), b.len())]) {
        let span = |all: &[std::ops::Range<usize>], from: usize, to: usize, end: usize| {
            let begin = all.get(from).map_or(end, |r| r.start);
            begin..if to > from { all[to - 1].end } else { begin }
        };
        let (old, new) = (span(&a, i, x, was.len()), span(&b, j, y, is.len()));
        if !old.is_empty() && !new.is_empty() {
            let (o, n) = (&was[old.clone()], &is[new.clone()]);
            let same = common(o, n, |c, d| c == d);
            // Close enough, and the letters are mended. Too different, and the old word folds into the place of the new one.
            if n.starts_with(o) || same.len() as f32 >= 0.4 * o.len().max(n.len()) as f32 {
                same.into_iter().for_each(|(p, q)| keep[new.start + q] = Some(old.start + p));
            } else {
                let (from, w) = (at[new.start], at[new.end] - at[new.start]);
                fold.extend((0..o.len()).map(|k| (old.start + k, from + w * k as f32 / o.len() as f32)));
            }
        }
        if let (Some(o), Some(n)) = (a.get(x), b.get(y)) {
            o.clone().zip(n.clone()).for_each(|(o, n)| keep[n] = Some(o));
        }
        (i, j) = (x + 1, y + 1);
    }
    (keep, fold)
}
/// Words, and the spaces between them.
fn cut(text: &[char]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = vec![];
    for (i, c) in text.iter().enumerate() {
        match out.last_mut() {
            Some(r) if text[r.start].is_whitespace() == c.is_whitespace() => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}
/// The longest row of things both have, in this order.
fn common<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let w = b.len() + 1;
    let mut t = vec![0u16; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i * w + j] = if same(&a[i], &b[j]) { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut out, mut i, mut j) = (vec![], 0, 0);
    while i < a.len() && j < b.len() {
        if same(&a[i], &b[j]) {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character is ten wide.
    fn ten(s: &str) -> Vec<f32> {
        (0..=s.chars().count()).map(|i| i as f32 * 10.0).collect()
    }
    fn kept(w: &Words, was: &Words) -> String {
        w.letters.iter().filter(|l| was.letters.iter().any(|o| o.id == l.id)).map(|l| l.c).collect()
    }
    fn after(a: &str, b: &str) -> (Words, Words) {
        let mut w = Words::new(322.0);
        w.say(0.0, a, 0, &ten);
        let was = w.clone();
        w.say(2.0, b, 0, &ten);
        (w, was)
    }

    #[test]
    fn only_the_wrong_letters_melt() {
        let (w, was) = after("on arrive plutot", "on arrive plutôt vers");
        assert_eq!(kept(&w, &was), "on arrive plutt");
        assert_eq!(w.leaving.iter().map(|l| l.c).collect::<String>(), "o");
        // Inside the old text it mends. What comes after it is only new.
        let new: Vec<_> = w.letters.iter().filter(|l| !was.letters.iter().any(|o| o.id == l.id)).map(|l| (l.c, l.mends)).collect();
        assert_eq!(new, [('ô', true), (' ', false), ('v', false), ('e', false), ('r', false), ('s', false)]);
    }
    #[test]
    fn a_word_that_grows_keeps_what_it_has() {
        let (w, was) = after("on arrive vers dix", "on arrive vers dix-sept");
        assert_eq!(kept(&w, &was), "on arrive vers dix");
        assert!(w.leaving.is_empty() && w.letters.iter().all(|l| !l.mends));
    }
    #[test]
    fn a_word_that_is_quite_another_folds_into_its_place() {
        let (w, was) = after("vers dix-sept heures", "vers 17 h.");
        assert_eq!(kept(&w, &was), "vers  ");
        assert_eq!(w.leaving.len(), "dix-septheures".len());
        // `dix-sept` closes over the 20 that `17` takes, `heures` over those of `h.`.
        let to = |i: usize| w.leaving[i].place.to;
        assert_eq!((to(0), to(4), to(8)), (50.0, 60.0, 80.0));
        assert!(w.leaving[..8].iter().all(|l| l.place.to < 70.0));
        // The space between them only moves.
        assert_eq!(w.letters[7].place.to, 70.0);
    }
    #[test]
    fn nothing_jumps_when_the_text_changes() {
        // At any moment of a dictation, however wild, a letter looks a moment later as it did before.
        let said = ["on", "on arrive", "on arrive plutot", "on arrive plutôt vers", "On arrivent plus tôt", "On", "On arrive plutôt vers 17 h. Tu peux prendre du pain ?", "Oui"];
        let mut w = Words::new(322.0);
        for (i, s) in said.iter().enumerate() {
            let now = i as f64 * 0.137;
            let before = w.clone();
            let news = w.say(now, s, i * 3, &ten);
            for l in before.letters.iter().chain(&before.leaving) {
                let was = l.look(now, false);
                let Some(n) = w.letter(l.id) else {
                    assert!(was.alpha < 0.01, "{} vanished at {}", l.c, was.alpha);
                    assert!(news.contains(&News::Gone(l.id)));
                    continue;
                };
                let is = n.look(now, false);
                for (a, b) in [(was.x, is.x), (was.y, is.y), (was.alpha, is.alpha), (was.blur, is.blur), (was.scale, is.scale), (was.warm, is.warm)] {
                    assert!((a - b).abs() < 1e-3, "{} jumps in {s:?}: {was:?} {is:?}", l.c);
                }
                assert!((l.place.at(now).1 - n.place.at(now).1).abs() < 1e-2);
            }
            for n in &w.letters {
                if news.contains(&News::Born(n.id)) {
                    assert_eq!(n.look(now, false).alpha, 0.0);
                }
            }
        }
    }
    #[test]
    fn whoever_shows_them_hears_of_every_change() {
        let mut w = Words::new(322.0);
        for (i, s) in ["le cha", "le chat", "le chien dort", "Le chat dort.", ""].iter().enumerate() {
            let (now, before) = (i as f64 * 0.2, w.clone());
            let news = w.say(now, s, i * 2, &ten);
            for l in w.letters.iter().chain(&w.leaving) {
                match before.letter(l.id) {
                    None => assert!(news.contains(&News::Born(l.id))),
                    Some(o) => {
                        assert_eq!(o.place != l.place, news.contains(&News::Moves(l.id)), "{s} {}", l.c);
                        assert_eq!((o.sure, o.end) != (l.sure, l.end), news.contains(&News::Turns(l.id)), "{s} {}", l.c);
                    }
                }
            }
        }
        assert!(w.letters.is_empty() && !w.leaving.is_empty());
        w.tidy(9.0);
        assert!(w.leaving.is_empty());
    }
    #[test]
    fn a_letter_is_born_slightly_blurred_and_can_be_read_soon() {
        let mut w = Words::new(322.0);
        w.say(1.0, "a", 1, &ten);
        let l = &w.letters[0];
        assert_eq!(l.look(1.0, false), Look { x: 0.0, y: 5.0, alpha: 0.0, blur: BLUR, scale: 0.9, warm: 0.0 });
        let soon = l.look(1.16, false);
        assert!(soon.blur < 1.0 && soon.alpha > 0.6, "{soon:?}");
        let end = l.look(4.0, false);
        assert!(end.blur == 0.0 && end.alpha > 0.999 && end.scale == 1.0 && end.y == 0.0);
        // Without movement there is light and nothing else.
        let still = l.look(1.1, true);
        assert!(still.blur == 0.0 && still.scale == 1.0 && still.y == 0.0 && still.alpha > 0.0);
    }
    #[test]
    fn what_is_corrected_is_butter_and_turns_white() {
        let (w, _) = after("plutot vite", "plutôt vite");
        let l = w.letters.iter().find(|l| l.mends).unwrap();
        assert_eq!((l.look(2.2, false).warm, l.look(4.0, false).warm), (1.0, 0.0));
        assert_eq!(l.look(2.045, false).y, 0.0);
        assert!((l.look(l.born + 0.71, false).warm - 0.5).abs() < 0.01);
    }
    #[test]
    fn a_long_line_scrolls_and_the_far_end_is_let_go() {
        let mut w = Words::new(322.0);
        let mut s = String::new();
        for i in 0..300 {
            s += if i % 6 == 5 { " " } else { "a" };
            w.say(i as f64 * 0.1, &s, i, &ten);
        }
        assert_eq!(w.text().len(), 300);
        assert_eq!((w.end, w.scroll.to), (3000.0, 322.0 - 3000.0));
        assert!(w.letters.len() < 100, "{}", w.letters.len());
        // Those that are left are where they belong.
        let first = w.letters[0].place.to;
        assert_eq!(first, (300 - w.letters.len()) as f32 * 10.0);
        assert!(first < 3000.0 - 322.0 - 100.0);
        // Even if the beginning changes after all, the end stays what it is.
        let before = w.clone();
        w.say(40.0, &s.replacen('a', "b", 1), 300, &ten);
        assert_eq!(kept(&w, &before).len(), w.letters.len());
    }
    #[test]
    fn they_lift_off_from_where_they_are() {
        let mut w = Words::new(322.0);
        w.say(0.0, "bon", 3, &ten);
        let was: Vec<_> = w.letters.iter().map(|l| l.look(2.0, false)).collect();
        w.lift(2.0);
        assert!(w.letters.is_empty());
        for (l, was) in w.leaving.iter().zip(was) {
            assert_eq!(l.look(2.0, false), was);
            assert_eq!(l.look(3.0, false).alpha, 0.0);
        }
        assert!(w.leaving[2].look(2.3, false).y < -9.0);
        assert!(w.busy(2.0) < 0.36);
    }
}
