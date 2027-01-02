// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Login codes on their way: when to ask for them, to offer each of them once, and how long each took.
//!
//! About a code that was there only times are kept, and the way it came: in memory, and in the log of the program if somebody has
//! asked for one (`start.log`, see `trace.rs`). Never the code, an address or a word of the mail.
use crate::app::App;
use crate::jobs::Copying;
use crate::post::TAKEN;
use crate::state::*;
use crate::views::topic;
use smooth_core::codes::WANTED;
use smooth_core::i18n::tr;
use smooth_core::mail::MISSED;
use smooth_core::pass::Pass;
use smooth_core::quiet;
use smooth_core::stash::StashKind;
use smooth_platform::mail::{Course, Road};
use smooth_platform::{notify, trace, util, wins};
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a code is offered.
pub const CODE: Duration = Duration::from_secs(45);
/// One that was copied by itself has done its work. It stays for as long as somebody needs to look up and find it.
const BY_ITSELF: Duration = Duration::from_secs(12);
/// So long the mailboxes are asked once a second when somebody seems to wait for a code: most are there by then.
const ASKED: Duration = Duration::from_secs(90);
/// And at most so often in an hour. There are people whose work is about signing in.
const OFTEN: usize = 20;
/// The same code from somewhere else, within this time, is the same one: the phone, a browser and two mailboxes may all tell of it.
const SAME: Duration = Duration::from_secs(300);

/// Where a code was read.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    /// The mailbox, the number of the message, and when it came by the clock of its server.
    Mail(String, u32, i64),
    /// The program that showed a notification.
    Notice(String),
}
impl From {
    fn same_place(&self, o: &From) -> bool {
        match (self, o) {
            (From::Mail(a, ..), From::Mail(b, ..)) | (From::Notice(a), From::Notice(b)) => a == b,
            _ => false,
        }
    }
    fn at(&self) -> i64 {
        if let From::Mail(_, _, at) = self {
            *at
        } else {
            0
        }
    }
}
/// A code that was offered.
struct Told {
    n: u32,
    digits: String,
    from: From,
    when: Instant,
}
/// For so long a click on a link that has taken the place of another offer does nothing.
const CALM: std::time::Duration = std::time::Duration::from_millis(700);

/// A link that was offered. The link itself is not kept for this, only a number made of it, which means nothing outside of this run.
struct Led {
    link: u64,
    user: String,
    uid: u32,
    at: i64,
}
#[derive(Default)]
pub struct Codes {
    told: VecDeque<Told>,
    led: VecDeque<Led>,
    salt: RandomState,
    count: u32,
    /// The code with this number has not been painted yet.
    unseen: Option<(u32, Instant)>,
    /// When it was asked for, the last hour, and until when that goes on.
    begun: VecDeque<Instant>,
    until: Option<Instant>,
    /// How often the mailboxes at Google are asked quietly, as they were last told.
    pub pace: Option<Duration>,
}
impl Codes {
    /// Whether this was offered already. Asked for again, a service may send the same code in another mail: that one is news.
    fn known(&self, digits: &str, from: &From, now: Instant) -> Option<&Told> {
        self.told.iter().find(|t| t.digits == digits && (t.from == *from || !t.from.same_place(from) && now - t.when < SAME))
    }
    /// One more hour's worth of asking is used up.
    fn may_ask(&mut self, now: Instant) -> bool {
        self.begun.retain(|t| now - *t < Duration::from_secs(3600));
        let may = self.until.is_none_or(|t| t <= now) && self.begun.len() < OFTEN;
        if may {
            self.begun.push_back(now);
            self.until = Some(now + ASKED);
        }
        may
    }
}

/// Seconds since 1970, with their parts.
fn clock(t: Instant) -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) - t.elapsed().as_secs_f64()
}
/// A line for the log: when the server had it, and how much later it was heard of here and its words were here. The server only knows
/// full seconds, and its clock may differ from ours by a little.
fn line(n: u32, at: i64, c: &Course, asked: Option<Duration>) -> String {
    let way = match c.road {
        Road::Told => "the server said so (IDLE)",
        Road::Asked => "asked for (NOOP)",
        Road::Opened => "asked for (inbox opened anew)",
        Road::Counted => "asked for (STATUS)",
        Road::Missed => "it came while the line was down",
        Road::Notice => "a notification",
    };
    let heard = clock(c.heard);
    let server = if at > 0 {
        let t = util::to_local(at).rem_euclid(86_400);
        format!("server had it at {:02}:{:02}:{:02}, heard of it {:+.1} s later, ", t / 3600, t / 60 % 60, t % 60, heard - at as f64)
    } else {
        String::new()
    };
    let asked = match asked {
        Some(a) => format!("asking once a second for {:.0} s", a.as_secs_f64()),
        None if matches!(c.road, Road::Asked | Road::Opened | Road::Counted) => "the quiet question".into(),
        None => "nobody was waiting".into(),
    };
    format!("  code {n}: {way}; {server}read {:.0} ms after that; {asked}", (c.known - c.heard).as_secs_f64() * 1000.0)
}

impl App {
    /// A code has come. `name`: whom it is from, as it is shown.
    pub fn offer_code(&mut self, digits: String, name: String, from: From, course: Course) {
        let now = Instant::now();
        let asked = self.codes.until.filter(|t| *t > now).map(|t| ASKED.saturating_sub(t - now));
        if let Some(t) = self.codes.known(&digits, &from, now) {
            // Told twice: it stays where it is, or is over. Only the log wants to know who came second.
            let late = (now - t.when).as_secs_f64();
            trace::late(&format!("{} (the same, {late:.1} s after the first)", line(t.n, from.at(), &course, asked)));
            return;
        }
        self.codes.count += 1;
        let n = self.codes.count;
        trace::late(&line(n, from.at(), &course, asked));
        // Nobody has to ask any longer.
        self.enough_codes();
        let last = self.codes.told.back().map_or(0, |t| t.from.at());
        let on_show = self.st.code.as_ref().is_some_and(|c| c.until > now && c.way.is_none());
        let older = on_show && from.at() > 0 && from.at() < last;
        let (mail, at) = (matches!(from, From::Mail(..)), from.at());
        self.codes.told.push_back(Told { n, digits: digits.clone(), from, when: now });
        if self.codes.told.len() > 20 {
            self.codes.told.pop_front();
        }
        if older {
            // It took longer on its way than the one that is there. It is in the list, and the newer one stays.
            let newer = self.st.code.as_ref().map(|c| StashKind::Code { code: c.digits.clone(), from: c.from.clone() });
            self.keep(StashKind::Code { code: digits, from: name });
            newer.into_iter().for_each(|k| self.keep(k));
            return;
        }
        self.keep(StashKind::Code { code: digits.clone(), from: name.clone() });
        let fresh = at == 0 || util::now() - at < MISSED;
        if self.st.cfg.alerts.copy_codes && fresh && !self.locked {
            self.copy_by_itself(&digits);
        }
        self.st.code = Some(Code { digits, from: name, copied: false, by_itself: false, until: now + CODE, mail, way: None });
        self.codes.unseen = Some((n, course.known));
        self.dirty |= topic::PILL;
    }
    /// The one link a mail was sent for. It is offered as a code is, and by mails only: a notification does not say where its words lead.
    /// `name`: who wrote. Nothing about it is written anywhere, and nothing goes there before somebody clicks.
    pub fn offer_way(&mut self, pass: Pass, name: String, user: String, uid: u32, at: i64) {
        let now = Instant::now();
        let link = self.codes.salt.hash_one(pass.to());
        // The other connection and the second mailbox tell of it too. And no mail offers anything twice.
        if self.codes.led.iter().any(|l| l.link == link || l.uid == uid && l.user == user) {
            return;
        }
        let newest = self.codes.led.iter().map(|l| l.at).max().unwrap_or(0);
        self.codes.led.push_back(Led { link, user: user.clone(), uid, at });
        if self.codes.led.len() > 20 {
            self.codes.led.pop_front();
        }
        let shown = self.st.code.as_ref().filter(|c| c.until > now);
        // A code that nobody has copied yet is what somebody waits for, and an older mail does not push a newer one away. In the list it is there all the same.
        let waits = shown.is_some_and(|c| if c.way.is_some() { at > 0 && at < newest } else { !c.copied });
        if waits || at > 0 && util::now() - at >= WANTED {
            return;
        }
        self.st.code = Some(Code {
            digits: String::new(),
            from: name,
            copied: false,
            by_itself: false,
            until: now + CODE,
            mail: true,
            way: Some(Way { pass, user, uid, calm: shown.is_some().then(|| now + CALM) }),
        });
        self.dirty |= topic::PILL;
    }
    /// Somebody has clicked for the link that is offered.
    pub fn follow_offer(&mut self) {
        let Some(c) = self.st.code.as_mut().filter(|c| !c.copied) else { return };
        let Some(w) = c.way.clone() else { return };
        // It took the place of another one a moment ago, and that is the one the hand was on its way to.
        if w.calm.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.open_way(&w.pass, &w.user, w.uid);
    }
    /// The only place from which such a link is opened, and only for a click. Every place that shows it says so, and it is offered no more.
    pub fn open_way(&mut self, pass: &Pass, user: &str, uid: u32) {
        self.expect();
        (self.browse)(pass.to().into());
        if let Some(c) = self.st.code.as_mut().filter(|c| c.way.as_ref().is_some_and(|w| w.uid == uid && w.user == user)) {
            (c.copied, c.until) = (true, Instant::now() + TAKEN);
        }
        self.way_used(user, uid);
        crate::uia::announce(self, tr("Opened"));
        self.dirty |= topic::PILL;
    }
    fn copy_by_itself(&mut self, digits: &str) {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return self.link.send(crate::jobs::Msg::CodeCopied(digits.into(), true));
        }
        // What is in the clipboard now is read first, unless it is nothing for the list.
        let digits = digits.to_string();
        self.whats_copied(move |a, look| _ = a.to.clips.send(Copying::Put(digits, look)));
    }
    /// The code is in the clipboard, without a click.
    pub fn code_copied_by_itself(&mut self, digits: &str) {
        let Some(c) = self.st.code.as_mut().filter(|c| c.digits == digits && !c.copied) else { return };
        (c.copied, c.by_itself, c.until) = (true, true, Instant::now() + BY_ITSELF.max(TAKEN));
        // What was copied before it may only have been noticed now. It is the next one in the list.
        let kind = StashKind::Code { code: c.digits.clone(), from: c.from.clone() };
        self.keep(kind);
        crate::uia::announce(self, tr("Copied"));
        self.dirty |= topic::PILL;
    }
    /// The bar has been painted, with a code in it that nobody had seen before.
    pub fn code_painted(&mut self) {
        if let Some((n, known)) = self.codes.unseen.take() {
            trace::late(&format!("  code {n}: painted {:.0} ms after it was read", known.elapsed().as_secs_f64() * 1000.0));
        }
    }

    /// Somebody seems to wait for a code: ask for it, for a while.
    pub fn expect_code(&mut self) {
        if !self.st.cfg.alerts.codes || self.locked || self.game || !self.codes.may_ask(Instant::now()) {
            return;
        }
        trace::late("  somebody may be waiting for a code: the mailboxes are asked");
        self.to.mail.values().for_each(|w| w.expect(ASKED));
        self.to.notes(notify::Cmd::Often(Instant::now() + ASKED));
    }
    /// Whether it makes sense now to ask the mailboxes quietly, and how often. This comes along with a look around that is there
    /// anyway, and only a change is told. See `smooth_core::quiet`.
    pub fn quiet_questions(&mut self) {
        // A test says itself what is to be.
        if self.to.mail.is_empty() || self.run.hands_off {
            return;
        }
        let (a, battery) = (&self.st.cfg.alerts, self.st.battery);
        let now = quiet::Now {
            codes: a.codes,
            idle: util::idle_seconds(),
            locked: self.locked || !self.visible,
            // Bars may stay in games, if somebody wants that. Their line is not for us all the same.
            game: self.game || !self.covered.is_empty() && wins::game_running(),
            battery: battery.is_some_and(|b| !b.plugged),
            saver: battery.is_some_and(|b| b.saver),
        };
        let pace = quiet::pace(now);
        if std::mem::replace(&mut self.codes.pace, pace) != pace {
            self.to.mail.values().for_each(|w| w.pace(pace));
        }
    }
    fn enough_codes(&mut self) {
        if self.codes.until.take().is_some() {
            self.to.mail.values().for_each(|w| w.enough());
            self.to.notes(notify::Cmd::Often(Instant::now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_news_once() {
        let now = Instant::now();
        let mail = |uid| From::Mail("a@x.fr".into(), uid, 0);
        let mut c = Codes::default();
        c.told.push_back(Told { n: 1, digits: "482913".into(), from: mail(7), when: now });
        let known = |digits: &str, from: From, secs| c.known(digits, &from, now + Duration::from_secs(secs)).is_some();
        // The other connection, the phone, and the second mailbox.
        assert!(known("482913", mail(7), 4000) && known("482913", From::Notice("phone".into()), 40) && known("482913", From::Mail("b@x.fr".into(), 7, 0), 40));
        // Sent once more, long after, and another one.
        assert!(!known("482913", mail(8), 40) && !known("482913", From::Notice("phone".into()), 400) && !known("771204", mail(7), 1));
    }

    #[test]
    fn nobody_is_asked_all_day() {
        let (mut c, now) = (Codes::default(), Instant::now());
        // Every ten seconds another title that speaks of signing in, for two hours.
        let asked = (0..720).filter(|n| c.may_ask(now + Duration::from_secs(n * 10))).count();
        assert_eq!(asked, 2 * OFTEN);
    }

    #[test]
    fn the_log_says_nothing_but_times() {
        let heard = Instant::now();
        let c = Course { road: Road::Told, heard, known: heard + Duration::from_millis(80) };
        let l = line(3, util::now() - 20, &c, None);
        assert!(l.contains("code 3: the server said so (IDLE)") && l.contains("read 80 ms after that; nobody was waiting"), "{l}");
        assert!(l.contains("+20.") || l.contains("+19.") || l.contains("+21."), "{l}");
        // Which of the two was first is what this is for.
        let l = line(3, 0, &Course { road: Road::Counted, ..c }, None);
        assert!(l.contains("asked for (STATUS)") && l.contains("the quiet question"), "{l}");
    }
}
