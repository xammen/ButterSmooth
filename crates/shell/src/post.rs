// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The mailboxes: what came in, what somebody does with it, and connecting one. Messages are only ever in memory, the last
//! ones of each box, and nothing in a mailbox changes unless somebody clicked for it.
use crate::app::{App, Tick};
use crate::jobs::{self, Msg};
use crate::overlay::Slot;
use crate::state::*;
use crate::views::mail::{speech, stand, Stand};
use crate::views::topic;
use smooth_core::boxes;
use smooth_core::codes::{worth, Worth};
use smooth_core::config::{Island, Mailbox};
use smooth_core::edit::TextBox;
use smooth_core::guide::{self, Ask, Guide, Proof, Provider, Step, Trouble};
use smooth_core::i18n::tr;
use smooth_core::kinds::Kind;
use smooth_core::letter::{Head, Letter};
use smooth_core::mail::{self, Action, Order, Place};
use smooth_core::pass::{Deed, Pass};
use smooth_core::stash::StashKind;
use smooth_platform::mail::Status;
use smooth_platform::{clipboard, util};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// So many are kept of each box when new ones come in.
const KEPT: usize = 60;
/// How long something that was put away can be brought back. Only then the mailbox hears of it.
const UNDO: Duration = Duration::from_secs(6);
/// How long the page says that it worked before it turns into the inbox.
const JOY: Duration = Duration::from_millis(1400);
/// So many mails of each box are looked into for a code, at most, when the inbox is opened.
const GLANCES: usize = 10;
/// How long "Copied" stands in the place of a code.
pub const TAKEN: Duration = Duration::from_millis(1800);
/// Asking for news takes at least so long, or the words about it would only flicker.
const SEEN: Duration = Duration::from_millis(700);
/// Whoever has said nothing by then is not waited for any longer. A line that turns out to be dead is made anew before that.
const PATIENCE: Duration = Duration::from_secs(30);
/// After this it is shown at each mailbox whether it is still being asked.
const LATE: Duration = Duration::from_millis(1500);

/// What the panel says when a box has not answered.
pub const SILENT: &str = "One mailbox does not answer: its last mails may be missing";
/// What was to be put away has stayed where it was.
const RETURNS: &str = "That did not work: the mail is back in your inbox";
const STAYS: &str = "That did not work: the mail is still with the spam";

/// What can be asked for in the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    /// Connect a mailbox.
    Begin,
    /// Look after one that has a problem.
    Fix(String),
    /// Back to where this page was opened from.
    Back,
    /// The one button of the page with the address.
    Go,
    /// To a step of the guide.
    To(Step),
    /// A page of the provider, in the browser. The guide waits beside it.
    Page(String),
    /// The same for 2-step verification, and back from there.
    TwoStep(bool),
    /// Try the connection again.
    Retry,
    /// Compare the certificate with a file, by eye, or once more, and trust it.
    Proof,
    ByHand,
    Recheck,
    Trust(String),
    /// Only what was not read yet.
    Unread(bool),
    /// Only the mails of this sort.
    Kind(Kind),
    /// What comes from this address always belongs to the main ones, or no longer.
    Main(String, bool),
    /// The one on show is no spam: back to the inbox with it.
    NotJunk,
    /// Only what came to this mailbox, or all of it.
    Only(Option<String>),
    /// Open or close the place where a mailbox gets another name and colour, and one of the colours.
    Name(String),
    Colour(String, u8),
    Read(String, u32),
    /// About the message on show.
    Mark(bool),
    Put(Place),
    Undo,
    Copy(String),
    /// The code of a mail in the list, without opening it.
    Take(String, u32),
    /// Open the one link the mail on show was sent for, or one in the list.
    Follow,
    Lead(String, u32),
    /// Ask all mailboxes for what there is now.
    Refresh,
    /// Yes or no to having the mail on the bar.
    OnBar(bool),
}

/// What is known of one mailbox.
#[derive(Default)]
pub struct Shelf {
    /// The numbers of the messages mean something only in here.
    series: u32,
    /// The newest first.
    pub heads: Vec<Head>,
    /// The list has come.
    pub known: bool,
    pub archive: bool,
    pub trash: bool,
    /// It has a folder with spam, and what is in there if somebody has asked.
    pub junk: bool,
    pub spam: Spam,
    /// What is known about codes in them. A message that was not looked into is not in here.
    codes: BTreeMap<u32, Option<String>>,
    /// The one link some of them were sent for, until it was opened or has run out, and which of them were opened.
    ways: BTreeMap<u32, Pass>,
    led: BTreeSet<u32>,
    /// Those that are being looked into.
    looking: BTreeSet<u32>,
    /// When it was known for certain that this is all.
    pub at: Option<i64>,
    /// The first one of the list. What is older than that was fetched so that there is enough of each sort.
    first: u32,
    /// What stays of that when the list comes the next time.
    keep: Vec<u32>,
    /// How many more of each sort nobody has read, further back than what is in here.
    beyond: [usize; 4],
    /// The server has said how many there are.
    counted: bool,
    /// Of these there is no more to come.
    pub full: [bool; 4],
}
impl Shelf {
    /// How many of each sort nobody has read, of those that are here.
    fn unread(&self) -> [usize; 4] {
        let mut n = [0; 4];
        for h in self.heads.iter().filter(|h| !h.seen) {
            if let Some(n) = n.get_mut(h.kind.index()) {
                *n += 1;
            }
        }
        n
    }
}
/// The folder with the spam of one mailbox. It is only looked into while somebody has it on show.
#[derive(Default)]
pub struct Spam {
    series: u32,
    pub heads: Vec<Head>,
    pub known: bool,
    pub failed: bool,
    /// Those that are on their way to the inbox.
    leaving: Vec<Head>,
}
pub struct Open {
    pub user: String,
    pub uid: u32,
    /// What its number belongs to. In another series it is the number of another mail, and nothing is done about that one.
    pub series: u32,
    /// It lies with the spam.
    pub junk: bool,
    pub letter: Option<Letter>,
    pub failed: bool,
    /// Its code was copied, or its link opened.
    pub copied: bool,
}
/// Put away, but the mailbox does not know yet.
pub struct Going {
    user: String,
    uid: u32,
    series: u32,
    pub place: Place,
}
/// What somebody has said about sorting, as it is in the settings.
#[derive(Clone, Default, PartialEq)]
pub struct Rules {
    pub sort: bool,
    pub count_all: bool,
    pub main: Vec<String>,
}
#[derive(Default)]
pub struct Postbox {
    pub boxes: BTreeMap<String, Shelf>,
    pub unread: bool,
    pub rules: Rules,
    /// The sort of mails that is on show.
    pub kind: Kind,
    /// How far the list of each sort was scrolled when another one was chosen.
    pub places: [f32; 5],
    /// When the sorting was asked for the last time.
    sorted: Option<Instant>,
    /// The time in a picture.
    pub now: Option<i64>,
    /// The mailbox that is looked at alone, for as long as the panel is open.
    pub only: Option<String>,
    /// The one that is being given another name, in the settings.
    pub naming: Option<String>,
    pub open: Option<Open>,
    /// The one that was read last, to come back to its place.
    pub last: Option<(String, u32)>,
    pub going: Option<Going>,
    /// What was put away and is on its way there.
    away: Vec<(String, u32)>,
    pub failed: Option<&'static str>,
    /// The password on the page was copied, not typed.
    pub taken: bool,
    /// A mailbox that has never been connected: if nothing comes of it, it goes again.
    trying: Option<String>,
    /// Whom the password in the field was meant for.
    server: &'static str,
    /// The panel stands at the widget of the mail and not at the clock.
    pub apart: bool,
    /// The one in the list whose code was just copied.
    pub taken_code: Option<(String, u32)>,
    /// The one whose link was just opened, and what its button said.
    pub taken_way: Option<(String, u32, Deed)>,
    /// The boxes that were asked for news and have not answered yet, and since when that goes on.
    asking: BTreeSet<String>,
    pub since: Option<Instant>,
    /// It takes so long that it helps to know who is still missing.
    late: bool,
    /// Those that said nothing at all the last time.
    pub silent: BTreeSet<String>,
}

impl Postbox {
    fn hidden(&self, user: &str, uid: u32) -> bool {
        self.going.as_ref().is_some_and(|g| g.uid == uid && g.user == user) || self.away.iter().any(|(u, i)| *i == uid && u == user)
    }
    /// Copied from the settings.
    pub fn follow(&mut self, c: &smooth_core::config::Mail) {
        self.rules = Rules { sort: c.sort, count_all: c.count_all, main: c.main.clone() };
        if !c.sort {
            self.kind = Kind::Main;
            // One list has no holes: what was fetched for a single sort goes.
            for b in self.boxes.values_mut() {
                let first = b.first;
                b.heads.retain(|h| h.uid >= first);
                (b.beyond, b.full) = Default::default();
            }
        }
    }
    /// All there is, the newest first.
    pub fn all(&self) -> Vec<(&str, &Head)> {
        self.list(|b| &b.heads, |u, h| !self.hidden(u, h.uid) && !self.waits(u, h))
    }
    fn list<'a>(&'a self, of: impl Fn(&'a Shelf) -> &'a Vec<Head>, wanted: impl Fn(&str, &Head) -> bool) -> Vec<(&'a str, &'a Head)> {
        let mut v: Vec<_> = self.boxes.iter().flat_map(|(u, b)| of(b).iter().map(move |h| (u.as_str(), h))).filter(|(u, h)| wanted(u, h)).collect();
        v.sort_by_key(|(u, h)| (std::cmp::Reverse(h.at), *u, std::cmp::Reverse(h.uid)));
        v
    }
    /// The same with what was just put away and can still be brought back.
    pub fn kept(&self) -> Vec<(&str, &Head)> {
        self.list(|b| &b.heads, |u, h| !self.away.iter().any(|(a, i)| *i == h.uid && a == u) && !self.waits(u, h))
    }
    /// The server is just saying what sort of mail this is. That takes the blink of an eye, and until then it stands nowhere: it would
    /// go to another list at once. One with a code or a link to sign in nobody keeps waiting.
    fn waits(&self, user: &str, h: &Head) -> bool {
        self.rules.sort && h.waits && self.code(user, h.uid).is_none() && self.way(user, h.uid).is_none()
    }
    /// Somebody has said that this address belongs to the main ones.
    pub fn always_main(&self, address: &str) -> bool {
        let address = address.to_lowercase();
        self.rules.main.contains(&address)
    }
    /// Among which this one stands. With a code that somebody may be waiting for it is always a main one.
    pub fn kind_of(&self, user: &str, h: &Head) -> Kind {
        let awaited = || (self.code(user, h.uid).is_some() || self.way(user, h.uid).is_some()) && worth(h.at, self.now.unwrap_or_else(util::now)) != Worth::Nothing;
        match h.kind {
            Kind::Junk => Kind::Junk,
            _ if !self.rules.sort => Kind::Main,
            k if k != Kind::Main && !self.always_main(&h.address) && !awaited() => k,
            _ => Kind::Main,
        }
    }
    /// The sorts there is something to say about: spam only where a mailbox has a folder for it.
    pub fn kinds(&self) -> Vec<Kind> {
        let junk = self.boxes.iter().any(|(u, b)| b.junk && self.here(u));
        Kind::ALL.into_iter().filter(|k| self.rules.sort && (*k != Kind::Junk || junk || self.kind == Kind::Junk)).collect()
    }
    /// All of one sort, in the mailboxes that are looked at.
    fn of(&self, kind: Kind) -> Vec<(&str, &Head)> {
        if kind == Kind::Junk {
            return self.list(|b| &b.spam.heads, |u, _| self.here(u));
        }
        let mut v = self.all();
        v.retain(|(u, h)| self.here(u) && self.kind_of(u, h) == kind);
        v
    }
    pub fn shown(&self) -> Vec<(&str, &Head)> {
        let mut v = self.of(self.kind);
        // Nobody goes through spam for what they have not read yet.
        v.retain(|(_, h)| !self.unread || !h.seen || self.kind == Kind::Junk);
        v
    }
    /// How many of this sort nobody has read. Nobody counts spam.
    pub fn new_of(&self, kind: Kind) -> usize {
        if kind == Kind::Junk {
            return 0;
        }
        self.of(kind).iter().filter(|(_, h)| !h.seen).count() + self.boxes.iter().filter(|b| self.here(b.0)).map(|b| b.1.beyond[kind.index()]).sum::<usize>()
    }
    /// The same for one mailbox, and the sort that is on show.
    pub fn new_in(&self, user: &str) -> usize {
        self.all().iter().filter(|(u, h)| !h.seen && *u == user && self.kind_of(u, h) == self.kind).count() + self.boxes.get(user).and_then(|b| b.beyond.get(self.kind.index())).copied().unwrap_or(0)
    }
    /// More of the sort that is on show is on its way.
    pub fn fills(&self) -> bool {
        self.rules.sort && self.boxes.iter().any(|(u, b)| self.here(u) && b.known && b.full.get(self.kind.index()) == Some(&false))
    }
    /// How many more there are in this mailbox that the bar speaks of.
    fn beyond(&self, b: &Shelf) -> usize {
        b.beyond.iter().take(if self.rules.count_all { 4 } else { 1 }).sum()
    }
    /// The spam of all that are looked at: whether it has come, and whether some of it could not.
    pub fn spam(&self) -> (bool, bool) {
        let mut all = self.boxes.iter().filter(|(u, b)| b.junk && self.here(u)).map(|x| &x.1.spam);
        (all.clone().all(|s| s.known || s.failed), all.any(|s| s.failed))
    }
    /// Is this mailbox among what is looked at?
    pub fn here(&self, user: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o == user)
    }
    /// What the bar speaks of: the main ones that nobody has read, and the others only if somebody wants that.
    fn told(&self) -> impl Iterator<Item = (&str, &Head)> {
        self.all().into_iter().filter(|(u, h)| !h.seen && (self.rules.count_all || self.kind_of(u, h) == Kind::Main))
    }
    pub fn count(&self) -> usize {
        self.told().count() + self.boxes.values().map(|b| self.beyond(b)).sum::<usize>()
    }
    pub fn count_of(&self, user: &str) -> usize {
        self.told().filter(|(u, _)| *u == user).count() + self.boxes.get(user).map_or(0, |b| self.beyond(b))
    }
    /// For the pictures: all have answered but this one.
    pub fn wait_for(&mut self, user: &str) {
        (self.late, self.since) = (true, Some(Instant::now()));
        self.asking.insert(user.into());
    }
    /// This one is still being asked, and the others have answered long ago.
    pub fn waits_for(&self, user: &str) -> bool {
        self.late && self.asking.contains(user)
    }
    pub fn known(&self) -> bool {
        self.boxes.values().any(|b| b.known)
    }
    pub fn head(&self, user: &str, uid: u32) -> Option<&Head> {
        self.boxes.get(user)?.heads.iter().find(|h| h.uid == uid)
    }
    /// A code in this message, if it is known to have one.
    pub fn code(&self, user: &str, uid: u32) -> Option<&str> {
        self.boxes.get(user)?.codes.get(&uid)?.as_deref()
    }
    /// The same for the list, as long as somebody could still want it.
    pub fn offered(&self, user: &str, h: &Head, now: i64) -> Option<(&str, Worth)> {
        let worth = worth(h.at, now);
        self.code(user, h.uid).filter(|_| worth != Worth::Nothing).map(|c| (c, worth))
    }
    /// The one link this message was sent for, if it is known to have one and nobody has opened it yet.
    pub fn way(&self, user: &str, uid: u32) -> Option<&Pass> {
        self.boxes.get(user)?.ways.get(&uid)
    }
    /// Its link was opened already.
    pub fn was_led(&self, user: &str, uid: u32) -> bool {
        self.boxes.get(user).is_some_and(|b| b.led.contains(&uid))
    }
    /// It is known what there is in this message.
    pub fn found(&mut self, user: &str, uid: u32, code: Option<String>, pass: Option<Pass>) {
        if let Some(b) = self.boxes.get_mut(user) {
            b.looking.remove(&uid);
            b.codes.insert(uid, code);
        }
        self.led(user, uid, pass);
    }
    /// A link is offered once, and the newest message that says nothing about one has none.
    pub fn led(&mut self, user: &str, uid: u32, pass: Option<Pass>) {
        if let Some(b) = self.boxes.get_mut(user) {
            match pass.filter(|_| !b.led.contains(&uid)) {
                Some(p) => drop(b.ways.insert(uid, p)),
                None => drop(b.ways.remove(&uid)),
            }
        }
    }
    /// Links nobody will want any more are not kept.
    fn forget_ways(&mut self, now: i64) {
        for b in self.boxes.values_mut().filter(|b| !b.ways.is_empty()) {
            let heads = &b.heads;
            b.ways.retain(|uid, _| heads.iter().any(|h| h.uid == *uid && worth(h.at, now) != Worth::Nothing));
        }
    }
    /// The messages that may hold a code somebody still wants, and that nobody has looked into yet: the last ones of each box.
    fn unknown(&self, now: i64) -> Vec<(String, u32)> {
        let of = |(user, b): (&String, &Shelf)| {
            let recent = b.heads.iter().filter(|h| worth(h.at, now) != Worth::Nothing).take(GLANCES);
            recent.filter(|h| !b.codes.contains_key(&h.uid) && !b.looking.contains(&h.uid)).map(|h| (user.clone(), h.uid)).collect::<Vec<_>>()
        };
        self.boxes.iter().flat_map(of).collect()
    }
    /// The last one that was not read yet.
    pub fn newest(&self) -> Option<(&str, &Head)> {
        self.told().next()
    }
    /// The message on show, and the box it is in.
    pub fn reading(&self) -> Option<(&Open, &Head, &Shelf)> {
        let o = self.open.as_ref()?;
        let shelf = self.boxes.get(&o.user)?;
        let heads = if o.junk { &shelf.spam.heads } else { &shelf.heads };
        Some((o, heads.iter().find(|h| h.uid == o.uid)?, shelf))
    }
    /// The series of the inbox, or of the folder with the spam, as it was heard last.
    fn series(&self, user: &str, junk: bool) -> u32 {
        self.boxes.get(user).map_or(0, |b| if junk { b.spam.series } else { b.series })
    }
    /// This message, on show from now on.
    pub fn opened(&self, user: &str, uid: u32, junk: bool) -> Open {
        Open { user: user.into(), uid, series: self.series(user, junk), junk, letter: None, failed: false, copied: false }
    }
    /// The one on show, if it is where that is said and its number still means it.
    fn meant(&self, junk: bool) -> Option<&Open> {
        self.open.as_ref().filter(|o| o.junk == junk && o.series == self.series(&o.user, junk))
    }
    fn seen(&mut self, user: &str, uid: u32, on: bool) {
        if let Some(h) = self.boxes.get_mut(user).and_then(|b| b.heads.iter_mut().find(|h| h.uid == uid)) {
            h.seen = on;
        }
    }
    fn gone(&mut self, user: &str, uid: u32) {
        if let Some(b) = self.boxes.get_mut(user) {
            b.heads.retain(|h| h.uid != uid);
        }
        self.away.retain(|(u, i)| *i != uid || u != user);
        self.going.take_if(|g| g.uid == uid && g.user == user);
        self.open.take_if(|o| !o.junk && o.uid == uid && o.user == user);
    }
    /// The spam is no longer on show, and nothing of it is kept.
    fn forget_spam(&mut self) {
        for b in self.boxes.values_mut() {
            // Whoever is on their way out of it may still come back.
            b.spam = Spam { series: b.spam.series, leaving: std::mem::take(&mut b.spam.leaving), ..Default::default() };
        }
    }
    /// Whoever carried out what was asked for in this box is gone. What was on its way is not known to have arrived, so it is in the
    /// inbox again; the next list says how it really is.
    fn lost(&mut self, user: &str) {
        let n = self.away.len();
        self.away.retain(|a| a.0 != user);
        if self.away.len() < n {
            self.failed = Some(RETURNS);
        }
        if let Some(o) = self.open.as_mut().filter(|o| o.user == user) {
            o.failed = o.letter.is_none();
        }
        if let Some(b) = self.boxes.get_mut(user) {
            b.looking.clear();
            // Nobody will say it any more. The list that comes next does.
            b.heads.iter_mut().for_each(|h| h.waits = false);
            b.full = [true; 4];
            b.spam.failed |= !b.spam.known;
        }
    }
    /// Out of the list, for as long as it can be brought back.
    pub fn put(&mut self, user: &str, uid: u32, place: Place) {
        self.going = Some(Going { user: user.into(), uid, series: self.series(user, false), place });
    }
    /// The one on show is no spam: it leaves, and this is what to ask for. `Err`: the folder has changed since it was opened, so nothing is moved.
    fn not_junk(&mut self) -> Option<Result<(String, Order), ()>> {
        let meant = self.meant(true).is_some();
        let o = self.open.take_if(|o| o.junk)?;
        let spam = self.boxes.get_mut(&o.user).map(|b| &mut b.spam).filter(|_| meant);
        let Some((spam, i)) = spam.and_then(|s| s.heads.iter().position(|h| h.uid == o.uid).map(|i| (s, i))) else {
            self.failed = Some(STAYS);
            return Some(Err(()));
        };
        let head = spam.heads.remove(i);
        spam.leaving.push(head);
        Some(Ok((o.user, Order::NotJunk(o.series, o.uid))))
    }
    /// A mailbox has something to say.
    pub fn hear(&mut self, user: &str, a: Action) {
        let b = self.boxes.entry(user.into()).or_default();
        match a {
            Action::Places(archive, trash, junk) => (b.archive, b.trash, b.junk) = (archive, trash, junk),
            Action::List(series, mut heads) => {
                heads.sort_by_key(|h| std::cmp::Reverse(h.uid));
                let other = b.known && b.series != series;
                b.at = Some(util::now());
                // What lies further back stays if it is still there, so that the list does not shrink and grow again.
                let keep = std::mem::take(&mut b.keep);
                b.first = heads.last().map_or(0, |h| h.uid);
                if other {
                    (b.beyond, b.full) = Default::default();
                } else {
                    heads.extend(b.heads.drain(..).filter(|h| h.uid < b.first && keep.contains(&h.uid)));
                }
                b.codes.retain(|uid, _| !other && heads.iter().any(|h| h.uid == *uid));
                b.ways.retain(|uid, _| !other && heads.iter().any(|h| h.uid == *uid));
                b.led.retain(|_| !other);
                b.looking.retain(|uid| !other && heads.iter().any(|h| h.uid == *uid));
                (b.series, b.heads, b.known) = (series, heads, true);
                if other {
                    // The same number is another message now.
                    self.away.retain(|a| a.0 != user);
                }
                self.open.take_if(|o| o.user == user && !o.junk && o.series != series);
                if self.going.take_if(|g| g.user == user && g.series != series).is_some() {
                    self.failed = Some(RETURNS);
                }
                if self.reading().is_none() {
                    self.open = None;
                }
            }
            Action::New(mut h) => {
                // Both connections tell of it. What the server has said to the one, the other does not ask again.
                if let Some(old) = b.heads.iter().find(|x| x.uid == h.uid && !x.waits) {
                    (h.kind, h.waits) = (old.kind, false);
                }
                b.heads.retain(|x| x.uid != h.uid);
                // It was looked through on the way. If there is a code in it, that is what comes next.
                b.codes.entry(h.uid).or_insert(None);
                b.at = Some(util::now());
                b.heads.insert(0, h);
                if !self.rules.sort {
                    b.heads.truncate(KEPT);
                }
            }
            Action::Keep(uids) => b.keep = uids,
            Action::Older(heads) => {
                for h in heads {
                    if b.heads.iter().any(|x| x.uid == h.uid) {
                        continue;
                    }
                    // It was counted among those further back.
                    if let Some(n) = b.beyond.get_mut(h.kind.index()).filter(|_| !h.seen) {
                        *n = n.saturating_sub(1);
                    }
                    b.heads.push(h);
                }
                b.heads.sort_by_key(|h| std::cmp::Reverse(h.uid));
            }
            Action::Drop(uids) => {
                let read = self.open.as_ref().filter(|o| !o.junk && o.user == user).map(|o| o.uid);
                let was = b.unread();
                b.heads.retain(|h| Some(h.uid) == read || !uids.contains(&h.uid));
                let now = b.unread();
                // Nobody has read them, and nobody has to for that.
                if b.counted {
                    (0..4).for_each(|i| b.beyond[i] += was[i] - now[i]);
                }
            }
            Action::Unread(all) => {
                let here = b.unread();
                b.beyond = std::array::from_fn(|i| (all[i] as usize).saturating_sub(here[i]));
                b.counted = true;
            }
            Action::Full(kind) => b.full[kind.index()] = true,
            Action::Kinds(all) => {
                for (uid, kind) in all {
                    if let Some(h) = b.heads.iter_mut().find(|h| h.uid == uid) {
                        (h.kind, h.waits) = (kind.unwrap_or(h.kind), false);
                    }
                }
            }
            Action::Junk(series, mut heads) => {
                heads.sort_by_key(|h| std::cmp::Reverse(h.uid));
                let mut leaving = std::mem::take(&mut b.spam.leaving);
                if b.spam.series != series {
                    // Here too the same number is another message now.
                    leaving.clear();
                    self.open.take_if(|o| o.user == user && o.junk);
                }
                heads.retain(|h| !leaving.iter().any(|l| l.uid == h.uid));
                b.spam = Spam { series, heads, known: true, failed: false, leaving };
            }
            Action::JunkLetter(uid, l) => {
                if let Some(o) = self.open.as_mut().filter(|o| o.junk && o.uid == uid && o.user == user) {
                    (o.letter, o.failed) = (Some(l), false);
                }
            }
            Action::Done(Order::NotJunk(series, uid)) => b.spam.leaving.retain(|h| h.uid != uid || b.spam.series != series),
            Action::Seen(uid, on) => self.seen(user, uid, on),
            Action::Gone(uid) | Action::Done(Order::Move(uid, _)) => self.gone(user, uid),
            Action::Fresh => b.at = Some(util::now()),
            Action::Glanced(uid, code, pass) => self.found(user, uid, code, pass),
            Action::Letter(uid, l) => {
                self.found(user, uid, l.code.clone(), l.pass.clone());
                if let Some(o) = self.open.as_mut().filter(|o| !o.junk && o.uid == uid && o.user == user) {
                    (o.letter, o.failed) = (Some(l), false);
                }
            }
            Action::Failed(o) => match o {
                Order::Open(uid) | Order::OpenJunk(_, uid) => {
                    let junk = o.away();
                    if let Some(o) = self.open.as_mut().filter(|o| o.junk == junk && o.uid == uid && o.user == user) {
                        o.failed = o.letter.is_none();
                    }
                }
                Order::Junk => b.spam.failed = !b.spam.known,
                Order::NotJunk(series, uid) => {
                    if let Some(i) = b.spam.leaving.iter().position(|h| h.uid == uid).filter(|_| b.spam.series == series) {
                        let h = b.spam.leaving.remove(i);
                        if b.spam.known {
                            b.spam.heads.push(h);
                        }
                    }
                    self.failed = Some(STAYS);
                }
                // Somebody will look again when the list is opened the next time.
                Order::Glance(uid) => drop(b.looking.remove(&uid)),
                Order::Seen(uid, on) => {
                    self.seen(user, uid, !on);
                    self.failed = Some("That did not work: the mail is as it was");
                }
                Order::Move(uid, _) => {
                    self.away.retain(|(u, i)| *i != uid || u != user);
                    self.failed = Some(RETURNS);
                }
            },
            _ => {}
        }
    }
}

impl App {
    fn in_post(&self) -> bool {
        self.panel() == Some(&What::Mail)
    }
    pub fn mail_news(&mut self, user: &str, a: Action) {
        let (fresh, list) = (a == Action::Fresh, matches!(a, Action::List(..)));
        // The widget says nothing about these.
        let quiet = matches!(
            a,
            Action::Fresh
                | Action::Keep(_)
                | Action::Full(_)
                | Action::Glanced(..)
                | Action::Letter(..)
                | Action::Junk(..)
                | Action::JunkLetter(..)
                | Action::Failed(Order::Glance(_) | Order::Open(_))
        ) || matches!(&a, Action::Done(o) | Action::Failed(o) if o.away());
        self.st.post.hear(user, a);
        self.st.post.forget_ways(util::now());
        if self.in_post() || !quiet && self.st.anywhere(Island::Mail) {
            self.dirty |= topic::VIEW;
        }
        if list && self.in_post() {
            self.look_for_codes();
        }
        if fresh {
            // Better late than never.
            self.st.post.silent.remove(user);
            self.st.post.failed.take_if(|f| *f == SILENT && self.st.post.asking.is_empty());
            self.mail_answered(user);
        }
    }
    /// The inbox is on show, and nothing of the guide.
    pub fn shows_inbox(&self) -> bool {
        self.in_post() && self.st.guide.is_none() && !self.st.cfg.mail.accounts.is_empty()
    }
    /// Look into the last mails for a code, so that nobody has to open them for it. They stay unread.
    pub fn look_for_codes(&mut self) {
        if !self.st.cfg.alerts.codes || !self.shows_inbox() {
            return;
        }
        for (user, uid) in self.st.post.unknown(util::now()) {
            if let Some(b) = self.st.post.boxes.get_mut(&user) {
                b.looking.insert(uid);
            }
            let series = self.st.post.series(&user, false);
            self.order(&user, series, Order::Glance(uid));
        }
    }
    /// The link of this mail was opened: the list says so for a moment, and then has nothing to offer there.
    pub fn way_used(&mut self, user: &str, uid: u32) {
        let post = &mut self.st.post;
        let Some(b) = post.boxes.get_mut(user) else { return };
        b.led.insert(uid);
        if let Some(p) = b.ways.remove(&uid) {
            post.taken_way = Some((user.into(), uid, p.deed));
            self.later(Tick::Taken, TAKEN.as_millis() as u64);
        }
        self.dirty |= topic::VIEW;
    }
    /// This code was copied, wherever it stood: every place that shows it says so.
    pub fn code_copied(&mut self, digits: &str) {
        if let Some(c) = self.st.code.as_mut().filter(|c| c.digits == digits) {
            (c.copied, c.until) = (true, Instant::now() + TAKEN);
            self.dirty |= topic::PILL;
        }
        let row = self.st.post.all().into_iter().find(|(u, h)| self.st.post.code(u, h.uid) == Some(digits)).map(|(u, h)| (u.to_string(), h.uid));
        if self.in_post() && row.is_some() {
            self.st.post.taken_code = row;
            self.later(Tick::Taken, TAKEN.as_millis() as u64);
            self.dirty |= topic::VIEW;
        }
    }

    /// The inbox was opened. What Google has sorted somebody may have put elsewhere by hand since: ask how it is now, once a minute at
    /// most. That is one small question, and no mail is fetched for it.
    pub fn sort_mail_again(&mut self) {
        const REST: Duration = Duration::from_secs(60);
        if !self.st.cfg.mail.sort || !self.shows_inbox() || self.st.post.sorted.is_some_and(|t| t.elapsed() < REST) {
            return;
        }
        self.st.post.sorted = Some(Instant::now());
        self.to.mail.values().for_each(|w| w.sort_again());
    }
    /// Somebody looks at another sort than the main ones: there is to be enough of it, too.
    fn fetch_more(&mut self, kind: Kind) {
        for (user, b) in self.st.post.boxes.iter_mut().filter(|_| self.st.cfg.mail.sort && !matches!(kind, Kind::Main | Kind::Junk)) {
            match self.to.mail.get(user) {
                Some(w) => w.more(kind),
                None => b.full[kind.index()] = true,
            }
        }
    }
    /// Look into the folders with the spam, of those that have one and were not looked into yet.
    fn look_for_spam(&mut self) {
        let of = |(u, b): (&String, &mut Shelf)| {
            let ask = b.junk && (!b.spam.known || b.spam.failed);
            b.spam.failed &= !ask;
            ask.then(|| u.clone())
        };
        let users: Vec<String> = self.st.post.boxes.iter_mut().filter_map(of).collect();
        users.iter().for_each(|u| self.order(u, 0, Order::Junk));
    }
    /// How far the list on show is scrolled.
    fn mail_scrolled(&self) -> f32 {
        let of = |s: &crate::overlay::Overlay| [Slot::Sheet, Slot::Pop].into_iter().find_map(|x| s.surface(x).filter(|f| f.what == What::Mail)).map(|f| f.page.scrolled());
        self.screens.iter().find_map(of).unwrap_or(0.0)
    }

    // Asking for what there is now.

    /// Ask every mailbox, and connect those anew that have lost their line. One that was asked and has not answered yet is not
    /// asked again. Where somebody has to do something first, asking would change nothing, or lock them out.
    fn post_refresh(&mut self) {
        // The last time is not over yet, or can still be seen.
        if self.st.post.since.is_some() {
            return;
        }
        self.expect_code();
        if self.st.post.kind == Kind::Junk {
            self.st.post.forget_spam();
            self.look_for_spam();
        }
        let users: Vec<String> = self.st.cfg.mail.accounts.iter().filter(|a| a.enabled && !self.st.post.asking.contains(&a.user)).map(|a| a.user.clone()).collect();
        let mut asked = false;
        for user in users {
            let status = self.st.mail.get(&user);
            if matches!(status, Some(s) if needs_somebody(s)) {
                continue;
            }
            if !self.to.mail.get(&user).is_some_and(|w| w.refresh()) {
                // It was given up after an answer nobody understood. That may have been a bad day.
                self.to.mail.remove(&user);
                self.sync_mail();
                if !self.to.mail.get(&user).is_some_and(|w| w.refresh()) {
                    continue;
                }
            }
            asked |= self.st.post.asking.insert(user);
        }
        if asked {
            self.st.post.since = Some(Instant::now());
            self.st.post.silent.clear();
            if self.st.several() {
                self.later(Tick::Late, LATE.as_millis() as u64);
            }
            self.later(Tick::Asked, PATIENCE.as_millis() as u64);
            crate::uia::announce(self, tr("Checking for new mail…"));
        }
        self.dirty |= topic::VIEW;
    }
    /// This box has said what there is, or that it cannot.
    fn mail_answered(&mut self, user: &str) {
        if self.st.post.asking.remove(user) && self.st.post.asking.is_empty() {
            let begun = self.st.post.since.map_or(SEEN, |t| t.elapsed());
            self.later(Tick::Asked, SEEN.saturating_sub(begun).as_millis() as u64);
        }
    }
    /// All have answered, or it has taken too long.
    pub fn post_asked(&mut self) {
        self.st.post.silent = std::mem::take(&mut self.st.post.asking);
        self.post_late(false);
        let silent = !self.st.post.silent.is_empty();
        self.st.post.since = None;
        if silent {
            self.st.post.failed = Some(SILENT);
        }
        if self.in_post() {
            let says = if silent { crate::views::inbox::failure(&self.st, SILENT) } else { crate::views::inbox::standing(&self.st) };
            crate::uia::announce(self, &says);
        }
        self.dirty |= topic::VIEW;
    }
    /// Most answer before anybody has looked. Only then does each one say for itself that it is still being asked.
    pub fn post_late(&mut self, on: bool) {
        self.cancel(Tick::Late);
        self.st.post.late = on && self.st.post.since.is_some();
        self.dirty |= topic::VIEW;
    }
    /// The name in the field is meant.
    pub fn name_box(&mut self) {
        let Some(user) = self.st.post.naming.clone() else { return };
        let name = self.st.draft(Field::MailName).to_string();
        self.set(|c| boxes::rename(&mut c.mail.accounts, &user, &name));
        self.dirty |= topic::VIEW;
    }
    /// The place for the name of a mailbox opens and closes. What was typed counts either way.
    pub fn naming(&mut self, user: Option<String>) {
        if self.st.field == Some(Field::MailName) {
            self.set_field(None);
        }
        self.st.post.naming = user.filter(|u| self.st.post.naming.as_ref() != Some(u));
        if let Some(u) = &self.st.post.naming {
            let mut b = TextBox::new(&self.st.box_name(u));
            b.select_all();
            self.st.drafts.insert(Field::MailName, b);
            self.set_field(Some(Field::MailName));
            self.reveal = true;
        }
        self.dirty |= topic::VIEW;
    }
    /// `series`: what the number in it belongs to, if it is one of the inbox.
    fn order(&mut self, user: &str, series: u32, o: Order) {
        match self.to.mail.get(user) {
            Some(w) if w.order(series, o) => {}
            _ => self.st.post.hear(user, Action::Failed(o)),
        }
    }
    /// The time to bring it back is over, or nobody can any more.
    pub fn post_settle(&mut self) {
        self.cancel(Tick::Post);
        let Some(g) = self.st.post.going.take() else { return };
        self.st.post.away.push((g.user.clone(), g.uid));
        self.order(&g.user, g.series, Order::Move(g.uid, g.place));
        self.dirty |= topic::VIEW;
    }
    pub fn post(&mut self, p: Post) {
        self.st.post.failed = None;
        self.dirty |= topic::VIEW;
        match p {
            Post::Begin => {
                self.forget_mail_drafts();
                self.st.post.server = "";
                self.st.guide = Some(Guide::new(Provider::Other));
                self.show_guide();
            }
            Post::Fix(user) => {
                let Some(account) = self.st.cfg.mail.accounts.iter().find(|a| a.user == user).cloned() else { return };
                self.forget_mail_drafts();
                let mut g = Guide::resume(&account);
                if matches!(self.st.mail.get(&user), Some(Status::Confirm(_))) {
                    g.step = Step::Certificate;
                }
                self.st.drafts.insert(Field::MailUser, TextBox::new(&account.user));
                match mail::bridge_port(&account.server) {
                    Some(port) => drop(self.st.drafts.insert(Field::MailPort, TextBox::new(&port.to_string()))),
                    None if mail::guess(&user) != account.server => {
                        g.found = Some((mail::domain(&user), None));
                        self.st.drafts.insert(Field::MailServer, TextBox::new(&account.server));
                    }
                    None => {}
                }
                self.st.post.server = mail::guess(&user);
                self.st.guide = Some(g);
                self.show_guide();
            }
            Post::Back => self.post_back(),
            Post::Go => self.post_go(),
            Post::To(s) => self.guide_to(s),
            Post::Page(url) => {
                if let Some(g) = &mut self.st.guide {
                    g.opened = true;
                }
                self.beside(url);
            }
            Post::TwoStep(go) => {
                let user = self.mail_user();
                let Some(g) = &mut self.st.guide else { return };
                (g.two, g.opened) = (go, true);
                let url = if go { g.provider.page(Step::TwoStep).map(String::from) } else { password_page(g.provider, &user) };
                if let Some(url) = url {
                    self.beside(url);
                }
            }
            Post::Retry => {
                if let Some(user) = self.st.guide.as_ref().and_then(|g| g.user.clone()) {
                    self.watch_mail_again(&user);
                }
            }
            Post::Proof => {
                self.close(false);
                jobs::certificate(&self.link);
            }
            Post::ByHand => {
                if let Some(g) = &mut self.st.guide {
                    g.by_hand = true;
                }
                self.guide_moved();
            }
            Post::Recheck => {
                // Without a known fingerprint nothing is sent until somebody has compared the new one.
                let Some(user) = self.st.guide.as_ref().and_then(|g| g.user.clone()) else { return };
                self.set(|config| {
                    for account in config.mail.accounts.iter_mut().filter(|a| a.user == user) {
                        account.fingerprint = None;
                    }
                });
                self.guide_moved();
            }
            Post::Trust(hash) => {
                let Some(user) = self.st.guide.as_ref().and_then(|g| g.user.clone()) else { return };
                if matches!(self.st.mail.get(&user), Some(Status::Confirm(pin)) if *pin == hash) {
                    self.set(|config| {
                        if let Some(account) = config.mail.accounts.iter_mut().find(|account| account.user == user) {
                            account.fingerprint = Some(hash);
                        }
                    });
                }
            }
            Post::Unread(on) => self.st.post.unread = on,
            Post::Kind(kind) => {
                let p = &self.st.post;
                if kind == p.kind {
                    return;
                }
                let (was, at) = (p.kind, self.mail_scrolled());
                let p = &mut self.st.post;
                (p.places[was.index()], p.kind, p.last) = (at, kind, None);
                if kind == Kind::Junk {
                    self.look_for_spam();
                } else if was == Kind::Junk {
                    self.st.post.forget_spam();
                }
                self.fetch_more(kind);
                let (name, says) = (tr(kind.name()), crate::views::inbox::standing(&self.st));
                crate::uia::announce(self, &format!("{name}, {says}"));
            }
            Post::Main(address, on) => {
                self.set(|c| c.mail.always_main(&address, on));
                // The list it lies in now is where the way back leads.
                if let Some(kind) = self.st.post.reading().map(|(o, h, _)| self.st.post.kind_of(&o.user, h)) {
                    (self.st.post.kind, self.st.post.places) = (kind, Default::default());
                }
            }
            Post::NotJunk => match self.st.post.not_junk() {
                Some(Ok((user, o))) => {
                    self.order(&user, 0, o);
                    crate::uia::announce(self, tr("Back in your inbox"));
                }
                Some(Err(())) => crate::uia::announce(self, tr(STAYS)),
                None => {}
            },
            Post::Only(user) => {
                self.st.post.only = user;
                self.st.post.places = Default::default();
                if self.st.post.kind == Kind::Junk {
                    self.look_for_spam();
                }
            }
            Post::Name(user) => self.naming(Some(user)),
            Post::Colour(user, n) => self.set(|c| boxes::paint(&mut c.mail.accounts, &user, n)),
            Post::Read(user, uid) => {
                self.st.post.last = Some((user.clone(), uid));
                let junk = self.st.post.kind == Kind::Junk;
                let o = self.st.post.opened(&user, uid, junk);
                let series = o.series;
                self.st.post.open = Some(o);
                self.order(&user, series, if junk { Order::OpenJunk(series, uid) } else { Order::Open(uid) });
            }
            Post::Mark(on) => {
                let Some((user, uid, series)) = self.st.post.meant(false).map(|o| (o.user.clone(), o.uid, o.series)) else { return };
                self.st.post.seen(&user, uid, on);
                self.order(&user, series, Order::Seen(uid, on));
            }
            Post::Put(place) => {
                if self.st.post.meant(false).is_none() {
                    return;
                }
                let Some(o) = self.st.post.open.take() else { return };
                // The one before cannot be brought back any more.
                self.post_settle();
                self.st.post.put(&o.user, o.uid, place);
                self.later(Tick::Post, UNDO.as_millis() as u64);
                crate::uia::announce(self, if place == Place::Archive { tr("Archived") } else { tr("Deleted") });
            }
            Post::Undo => {
                self.cancel(Tick::Post);
                self.st.post.going = None;
            }
            Post::Copy(code) => {
                if self.copy_code(&code) {
                    if let Some(o) = &mut self.st.post.open {
                        o.copied = true;
                    }
                    self.code_copied(&code);
                }
            }
            Post::Take(user, uid) => {
                let Some(code) = self.st.post.code(&user, uid).map(String::from) else { return };
                if self.copy_code(&code) {
                    self.code_copied(&code);
                    self.st.post.taken_code = Some((user, uid));
                    crate::uia::announce(self, tr("Copied"));
                }
            }
            Post::Follow => {
                let Some(o) = self.st.post.open.as_mut().filter(|o| !o.junk) else { return };
                let Some(pass) = o.letter.as_ref().and_then(|l| l.pass.clone()) else { return };
                o.copied = true;
                let (user, uid) = (o.user.clone(), o.uid);
                self.open_way(&pass, &user, uid);
            }
            Post::Lead(user, uid) => {
                let Some(pass) = self.st.post.way(&user, uid).cloned() else { return };
                self.open_way(&pass, &user, uid);
            }
            Post::Refresh => self.post_refresh(),
            Post::OnBar(yes) => self.set(|c| {
                c.mail.offered = true;
                if yes {
                    c.bar.add(Island::Mail);
                }
            }),
        }
    }
    /// Open a page in the browser, and stay here to go on from there.
    fn beside(&mut self, url: String) {
        self.dirty |= topic::VIEW;
        if self.run.hands_off {
            return;
        }
        self.expect();
        util::thread("open", move || {
            util::open(&url);
        });
    }
    fn mail_user(&self) -> String {
        self.st.guide.as_ref().and_then(|g| g.user.clone()).unwrap_or_else(|| self.st.draft(Field::MailUser).trim().into())
    }

    // Connecting one.

    /// Somebody is about to come back from the browser: the panel stays although the keyboard is elsewhere.
    pub fn guide_waits(&self) -> bool {
        self.in_post() && self.st.guide.as_ref().is_some_and(|g| g.opened || g.looking || g.user.is_some())
    }
    fn show_guide(&mut self) {
        self.st.post.taken = false;
        self.open(What::Mail, None, None);
        self.guide_moved();
    }
    fn forget_mail_drafts(&mut self) {
        self.set_field(None);
        for f in [Field::MailUser, Field::MailServer, Field::MailPort, Field::MailPassword] {
            self.st.drafts.remove(&f);
        }
    }
    /// What never worked leaves nothing behind.
    fn give_up(&mut self) {
        self.cancel(Tick::Inbox);
        if let Some(user) = self.st.post.trying.take().filter(|u| self.st.mail.get(u) != Some(&Status::Connected)) {
            self.disconnect_mail(&user);
        }
    }
    fn post_back(&mut self) {
        self.set_field(None);
        if self.st.guide.is_none() {
            if self.st.post.open.take().is_none() {
                self.open(What::Home, None, None);
            }
            return;
        }
        // A mailbox that was there before stays, and there are no steps to go back to.
        let old = self.st.guide.as_ref().is_some_and(|g| g.user.is_some()) && self.st.post.trying.is_none();
        self.give_up();
        let to = self.st.guide.as_ref().and_then(Guide::back).filter(|_| !old);
        match to {
            Some(s) => self.guide_to(s),
            None => {
                self.st.guide = None;
                self.forget_mail_drafts();
                self.guide_moved();
            }
        }
    }
    fn guide_to(&mut self, s: Step) {
        self.set_field(None);
        self.st.drafts.remove(&Field::MailPassword);
        self.st.post.taken = false;
        if let Some(g) = &mut self.st.guide {
            g.go(s);
        }
        self.guide_moved();
    }
    /// Enter in one of the fields.
    pub fn mail_entered(&mut self) {
        match self.st.guide.as_ref().map(|g| g.step) {
            Some(Step::Address) => self.post_go(),
            Some(Step::AppPassword | Step::SignIn) if stand(&self.st) != Stand::Waiting => self.connect_mail(),
            _ => {}
        }
    }
    /// The address says what comes next.
    pub fn post_go(&mut self) {
        let user = self.st.draft(Field::MailUser).trim().to_string();
        if stand(&self.st) == Stand::Waiting {
            return;
        }
        let Some(g) = self.st.guide.as_mut().filter(|g| !g.looking) else { return };
        g.trouble = None;
        // Before anybody makes a password for it.
        if g.user.is_none() && self.st.cfg.mail.accounts.iter().any(|a| boxes::same(&a.user, &user)) {
            g.trouble = Some(Trouble::Already);
            return self.guide_moved();
        }
        match g.asks(&user) {
            Ask::Nothing => {
                g.trouble = Some(Trouble::Address);
                self.guide_moved();
            }
            Ask::Microsoft => {}
            Ask::Way(p) => {
                g.provider = p;
                if let Some(s) = p.steps().get(1) {
                    self.guide_to(*s);
                }
                // It is what the button says.
                if let Some(url) = password_page(p, &user) {
                    self.post(Post::Page(url));
                }
            }
            Ask::Look => {
                g.looking = true;
                self.dirty |= topic::VIEW;
                jobs::exchanges(&self.link, mail::domain(&user));
            }
            ask => {
                g.provider = Provider::Other;
                let next = [(Field::MailServer, ask == Ask::Server), (Field::MailPassword, true)];
                match next.into_iter().find(|(f, wanted)| *wanted && self.st.draft(*f).is_empty() && self.st.field != Some(*f)) {
                    Some((f, _)) => self.set_field(Some(f)),
                    None => self.connect_mail(),
                }
            }
        }
    }
    /// Who takes the mail of a domain. `None`: nobody could be asked.
    pub fn exchanges_found(&mut self, domain: &str, found: Option<Vec<String>>) {
        let here = mail::domain(self.st.draft(Field::MailUser).trim()) == domain;
        let Some(g) = self.st.guide.as_mut().filter(|g| g.looking) else { return };
        g.looking = false;
        self.dirty |= topic::VIEW;
        if !here {
            return;
        }
        match found {
            Some(all) => {
                g.answered(domain, &all);
                self.post_go();
            }
            None => {
                g.trouble = Some(Trouble::Offline);
                self.guide_moved();
            }
        }
    }
    /// A field of the guide has another text.
    pub fn mail_typed(&mut self, f: Field) {
        // The sign, the button and the other fields follow the address.
        self.dirty |= topic::VIEW;
        let user = self.st.draft(Field::MailUser).trim().to_string();
        let Some(g) = &mut self.st.guide else { return };
        g.trouble = None;
        g.looking &= f != Field::MailUser;
        let server = g.server(&user);
        // A password was meant for the server that stood there.
        if f == Field::MailServer || std::mem::replace(&mut self.st.post.server, server) != server {
            self.st.drafts.remove(&Field::MailPassword);
        }
        if f == Field::MailPassword && g.step == Step::AppPassword {
            self.st.post.taken = false;
            if guide::letters(self.st.draft(f)).chars().count() == guide::LETTERS && stand(&self.st) != Stand::Waiting {
                self.connect_mail();
            }
        }
    }
    /// While the page for it is open, a password for programs that was just copied is taken from the clipboard and tried. What
    /// has any other shape is none of our business. `then` hears whether what is copied is for the list: no password, and nothing
    /// that comes while one is typed.
    pub fn whats_copied(&mut self, then: impl FnOnce(&mut App, bool) + Send + 'static) {
        let list = |a: &App| a.st.cfg.feeds.clipboard && !a.st.field.is_some_and(Field::secret);
        let here = self.in_post() && self.st.guide.as_ref().is_some_and(|g| g.step == Step::AppPassword);
        if !here || self.run.hands_off {
            let list = list(self);
            return then(self, list);
        }
        self.ask_clipboard(clipboard::read_text, move |a, text| {
            let list = !text.is_some_and(|t| a.take_password(&t)) && list(a);
            then(a, list);
        });
    }
    fn take_password(&mut self, text: &str) -> bool {
        let Some(provider) = self.st.guide.as_ref().filter(|g| g.step == Step::AppPassword).map(|g| g.provider) else { return false };
        let Some(letters) = guide::app_password(provider, text) else { return false };
        // Browsers say it twice.
        if matches!(stand(&self.st), Stand::Steps | Stand::Trouble(_)) {
            self.st.drafts.insert(Field::MailPassword, TextBox::new(&letters));
            self.connect_mail();
            self.st.post.taken = true;
        }
        true
    }
    /// It may be in our own list of copied things from before.
    fn forget_copied(&mut self, provider: Provider, letters: &str) {
        let same = |k: &StashKind| matches!(k, StashKind::Text(t) if guide::app_password(provider, t).as_deref() == Some(letters));
        let ids: Vec<u64> = self.st.stash.items.iter().filter(|i| same(&i.kind)).map(|i| i.id).collect();
        for id in &ids {
            self.st.stash.remove(*id);
        }
        if !ids.is_empty() {
            self.st.picked.retain(|p| !ids.contains(p));
            self.st.relist();
            self.forget_pictures(vec![]);
        }
    }
    fn connect_mail(&mut self) {
        let user = self.mail_user();
        let Some(g) = &self.st.guide else { return };
        let (provider, known) = (g.provider, g.server(&user));
        let server = match provider {
            Provider::Proton => self.st.draft(Field::MailPort),
            Provider::Other if !known.is_empty() => known,
            _ => self.st.draft(Field::MailServer),
        };
        // One that is there already gets the new password.
        let old = g.user.as_ref().and_then(|u| self.st.cfg.mail.accounts.iter().find(|a| a.user == *u).cloned());
        let others: Vec<Mailbox> = self.st.cfg.mail.accounts.iter().filter(|a| Some(*a) != old.as_ref()).cloned().collect();
        // On the page with the address it can still be another one.
        let user = if g.step == Step::AppPassword { user } else { self.st.draft(Field::MailUser).trim().into() };
        let found = guide::mailbox(provider, &user, server, self.st.draft(Field::MailPassword), &others).and_then(|mut account| {
            let mut password = self.st.drafts.get(&Field::MailPassword).cloned().unwrap_or_default().text;
            if matches!(provider, Provider::Gmail | Provider::Icloud) {
                let letters = guide::letters(&password);
                self.forget_copied(provider, &letters);
                password = guide::written(provider, &letters);
            }
            if let Some(old) = &old {
                (account.name, account.colour) = (old.name.clone(), old.colour);
            }
            if let Some(old) = old.as_ref().filter(|o| o.server == account.server) {
                account.fingerprint.clone_from(&old.fingerprint);
            }
            if smooth_platform::mail::remember(&account, password) {
                Ok(account)
            } else {
                Err(Trouble::NotSaved)
            }
        });
        match found {
            Ok(account) => {
                self.set_field(None);
                // The boxes stay full until it is known what comes of it, but not with the password.
                match provider {
                    Provider::Gmail | Provider::Icloud => self.st.drafts.insert(Field::MailPassword, TextBox::new(&"•".repeat(guide::LETTERS))),
                    _ => self.st.drafts.remove(&Field::MailPassword),
                };
                if let Some(old) = old.as_ref().filter(|o| o.user != account.user) {
                    smooth_platform::mail::forget(old);
                }
                if old.is_none() || self.st.post.trying.is_some() {
                    self.st.post.trying = Some(account.user.clone());
                }
                if let Some(g) = &mut self.st.guide {
                    (g.user, g.trouble) = (Some(account.user.clone()), None);
                }
                // Also if all of it is as it was, but for the password.
                self.to.mail.remove(&account.user);
                self.st.mail.remove(&account.user);
                self.set(|config| {
                    // Whoever connects a mailbox wants its codes, too.
                    config.alerts.codes |= old.is_none();
                    let all = &mut config.mail.accounts;
                    match old.and_then(|o| all.iter().position(|a| *a == o)) {
                        Some(i) => all[i] = account,
                        None => all.push(account),
                    }
                    boxes::colour(all);
                });
                self.sync_mail();
            }
            Err(t) => {
                if t == Trouble::NotAppPassword {
                    self.st.drafts.remove(&Field::MailPassword);
                }
                if let Some(g) = &mut self.st.guide {
                    g.trouble = Some(t);
                }
            }
        }
        self.guide_moved();
    }
    /// A mailbox is doing better or worse, or for the first time at all.
    pub fn mail_status(&mut self, user: &str, status: Status) {
        let news = self.st.mail.insert(user.into(), status.clone()).as_ref() != Some(&status);
        if !matches!(status, Status::Connected | Status::Connecting) {
            self.st.post.lost(user);
            self.mail_answered(user);
        }
        if news && self.st.anywhere(Island::Mail) {
            self.dirty |= topic::VIEW;
        }
        if status == Status::Connected {
            self.st.post.trying.take_if(|t| t == user);
        }
        let own = self.own.as_ref().is_some_and(|o| o.on(Page::Mail));
        if self.in_post() || own {
            self.dirty |= topic::VIEW;
        }
        let Some(g) = self.st.guide.as_mut().filter(|g| news && g.user.as_deref() == Some(user)) else { return };
        match status {
            // What was compared before says nothing about this one.
            Status::Confirm(_) => (g.step, g.proof, g.by_hand) = (Step::Certificate, None, false),
            Status::Connected => {
                if !self.in_post() {
                    self.st.guide = None;
                    return self.forget_mail_drafts();
                }
                self.later(Tick::Inbox, JOY.as_millis() as u64);
            }
            Status::Connecting => return,
            _ => {
                self.st.drafts.remove(&Field::MailPassword);
                self.st.post.taken = false;
            }
        }
        if self.in_post() {
            self.guide_moved();
        }
    }
    /// It was said that it worked: now what it is good for.
    pub fn post_arrive(&mut self) {
        if !matches!(stand(&self.st), Stand::Done) {
            return;
        }
        self.st.guide = None;
        (self.st.post.unread, self.st.post.only, self.st.post.kind) = (false, None, Kind::Main);
        self.forget_mail_drafts();
        self.look_for_codes();
        self.dirty |= topic::VIEW;
        // The browser had it. From now on this is a panel like any other, which goes when one looks elsewhere.
        if let Some(m) = self.shown.panel.as_ref().filter(|p| p.what == What::Mail).map(|p| p.monitor) {
            self.take_keyboard(m);
        }
        crate::uia::announce(self, tr("Mail"));
    }
    /// The panel has closed.
    pub fn post_closed(&mut self) {
        self.post_settle();
        (self.st.post.only, self.st.post.kind, self.st.post.places) = (None, Kind::Main, Default::default());
        self.st.post.forget_spam();
        (self.st.post.open, self.st.post.failed, self.st.post.last, self.st.post.taken_code) = (None, None, None, None);
        if stand(&self.st) != Stand::Waiting {
            self.st.drafts.remove(&Field::MailPassword);
        }
        // Whoever has gone to the browser or to Bridge comes back to the same step.
        let keep = self.st.guide.as_ref().is_some_and(|g| g.opened || g.user.is_some());
        if !keep || stand(&self.st) == Stand::Done {
            self.st.guide = None;
            self.forget_mail_drafts();
        }
    }
    /// Another step is on show: have its fields ready, say it, and let the keyboard go on from there.
    pub fn guide_moved(&mut self) {
        self.dirty |= topic::VIEW;
        self.st.unfolded.clear();
        self.focus_mail = self.focus.is_some();
        let Some(g) = self.st.guide.as_ref().filter(|_| matches!(stand(&self.st), Stand::Steps | Stand::Trouble(_))) else {
            return crate::uia::announce(self, &speech(&self.st));
        };
        let (step, ask) = (g.step, g.asks(self.st.draft(Field::MailUser)));
        if step == Step::SignIn && self.st.draft(Field::MailPort).is_empty() {
            self.st.drafts.insert(Field::MailPort, TextBox::new("1143"));
        }
        let fields: &[Field] = match step {
            Step::Address if ask == Ask::Password => &[Field::MailUser, Field::MailPassword],
            Step::Address if ask == Ask::Server => &[Field::MailUser, Field::MailServer, Field::MailPassword],
            Step::Address => &[Field::MailUser],
            Step::AppPassword => &[Field::MailPassword],
            Step::SignIn => &[Field::MailUser, Field::MailPassword],
            _ => &[],
        };
        if let Some(f) = fields.iter().find(|f| self.st.draft(**f).is_empty()).or(fields.first()) {
            self.focus_mail = false;
            if self.in_post() {
                self.set_field(Some(*f));
            }
        }
        crate::uia::announce(self, &speech(&self.st));
    }
    /// What the file from Bridge says, or nothing if none was chosen.
    pub fn compare_certificate(&mut self, found: Option<Option<String>>) {
        if let (Some(g), Some(found)) = (&mut self.st.guide, found) {
            if let Some(Status::Confirm(pin)) = g.user.as_ref().and_then(|u| self.st.mail.get(u)) {
                g.proof = Some(match found {
                    None => Proof::Unreadable,
                    Some(sum) if sum.eq_ignore_ascii_case(pin) => Proof::Same,
                    Some(_) => Proof::Different,
                });
            }
        }
        self.open(What::Mail, None, None);
        self.guide_moved();
    }
    /// The watches that are wanted now.
    pub fn sync_mail(&mut self) {
        self.st.post.follow(&self.st.cfg.mail);
        let accounts = &self.st.cfg.mail.accounts;
        self.to.mail.retain(|user, _| accounts.iter().any(|a| a.enabled && &a.user == user));
        self.st.mail.retain(|user, _| self.to.mail.contains_key(user));
        self.st.post.boxes.retain(|user, _| accounts.iter().any(|a| a.enabled && &a.user == user));
        self.st.post.asking.retain(|user| accounts.iter().any(|a| a.enabled && &a.user == user));
        self.st.post.silent.retain(|user| accounts.iter().any(|a| a.enabled && &a.user == user));
        self.st.post.only.take_if(|user| !accounts.iter().any(|a| a.enabled && &a.user == user));
        if self.st.post.naming.as_ref().is_some_and(|user| accounts.len() < 2 || !accounts.iter().any(|a| &a.user == user)) {
            self.st.post.naming = None;
            self.st.field.take_if(|f| *f == Field::MailName);
        }
        for account in accounts.iter().filter(|a| a.enabled) {
            if !self.to.mail.contains_key(&account.user) {
                self.st.mail.insert(account.user.clone(), Status::Connecting);
                self.st.post.lost(&account.user);
                let watch = smooth_platform::mail::start(account.clone(), self.st.cfg.mail.sort, self.link.post(Msg::Mail));
                watch.pace(self.codes.pace);
                self.to.mail.insert(account.user.clone(), watch);
            }
        }
    }
}

/// Nothing gets better with this mailbox before somebody has done something about it.
pub fn needs_somebody(s: &Status) -> bool {
    matches!(s, Status::Confirm(_) | Status::ChangedCertificate | Status::Rejected | Status::AppPassword | Status::ImapOff | Status::Credential)
}
/// Where a password for programs is made, for this address.
pub fn password_page(p: Provider, user: &str) -> Option<String> {
    match p {
        Provider::Gmail => Some(mail::passwords(user)),
        p => p.page(Step::AppPassword).map(String::from),
    }
}

#[cfg(test)]
#[path = "../../platform/examples/mailbox.rs"]
pub mod played;
#[cfg(test)]
mod tests {
    use super::*;
    /// The whole program on a screen that does not exist, with a mailbox that is only played: from the address to a mail that
    /// is archived. `SMOOTH_HOME=<new folder> SMOOTH_STAGE=1920x1080 SMOOTH_REHEARSE_MAIL=14330 cargo test -p smooth-shell
    /// from_the_address_to_the_inbox -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop"]
    fn from_the_address_to_the_inbox() {
        use crate::app::{file, Run};
        use smooth_core::config::{Config, Glass};
        use std::time::Instant;
        use windows::Win32::System::WinRT::*;
        let port = std::env::var("SMOOTH_REHEARSE_MAIL").ok().and_then(|p| p.parse().ok());
        let (Some(_), Some(_), Some(port)) = (std::env::var_os("SMOOTH_HOME"), std::env::var_os("SMOOTH_STAGE"), port) else { return };
        let server = std::sync::Arc::new(std::sync::Mutex::new(played::Mailbox::google()));
        played::morning(&mut server.lock().unwrap());
        played::serve(port, server.clone());
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        (cfg.look.glass, cfg.alerts.codes) = (Glass::Solid, false);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
        a.run_for(300);
        let until = |a: &mut App, what: &str, done: &dyn Fn(&App) -> bool| {
            let begun = Instant::now();
            while !done(a) {
                assert!(begun.elapsed() < Duration::from_secs(6), "{what}: {:?} {:?}", a.st.guide.as_ref().map(|g| (g.step, g.trouble)), server.lock().unwrap().said);
                a.run_for(10);
            }
            println!("{what}: {} ms", begun.elapsed().as_millis());
        };
        let user = "camille.delacroix@gmail.com";
        let password = "abcd efgh ijkl mnop";
        let act = |a: &mut App, p: Post| {
            a.act(Act::Post(p), a.keyboard());
            a.run_for(60);
        };
        let write = |a: &mut App, f: Field, t: &str| {
            a.st.drafts.insert(f, TextBox::new(t));
            a.mail_typed(f);
        };
        a.act(Act::Open(What::Mail), a.keyboard());
        a.run_for(200);

        // Nothing is taken from the clipboard before the page for it is there.
        act(&mut a, Post::Begin);
        assert_eq!((a.st.field, a.guide_waits()), (Some(Field::MailUser), false));
        assert!(!a.take_password(password));
        write(&mut a, Field::MailUser, "not an address");
        act(&mut a, Post::Go);
        assert_eq!(a.st.guide.as_ref().unwrap().trouble, Some(Trouble::Address));
        write(&mut a, Field::MailUser, user);
        act(&mut a, Post::Go);
        assert!(a.st.guide.as_ref().unwrap().step == Step::AppPassword && a.guide_waits());
        a.st.stash.push(StashKind::Text("a list of things".into()), 1, None);
        a.st.stash.push(StashKind::Text(password.into()), 2, None);
        for other in ["hello", "a list of things", "abcd-efgh-ijkl-mnop", "abcdefghijklmnopq"] {
            assert!(!a.take_password(other), "{other}");
        }

        // The server says no, and says why.
        server.lock().unwrap().refuses = Some("[AUTHENTICATIONFAILED] Invalid credentials (Failure)");
        assert!(a.take_password(password));
        assert_eq!(a.st.draft(Field::MailPassword), "•".repeat(16));
        assert!(!a.st.stash.items.iter().any(|i| i.kind == StashKind::Text(password.into())) && a.st.stash.items.len() == 1);
        // Browsers say it twice.
        assert!(a.take_password(password));
        until(&mut a, "refused", &|a| stand(&a.st) == Stand::Trouble(Trouble::Rejected));
        assert_eq!((a.st.draft(Field::MailPassword), server.lock().unwrap().said.iter().filter(|s| *s == "LOGIN").count()), ("", 1));

        // Another one, and it works. The page turns into the inbox by itself.
        server.lock().unwrap().refuses = None;
        assert!(a.take_password("ponm lkji hgfe dcba"));
        until(&mut a, "connected", &|a| stand(&a.st) == Stand::Done);
        until(&mut a, "the inbox", &|a| a.st.guide.is_none());
        assert!(a.panel() == Some(&What::Mail) && a.st.post.shown().len() == 4 && a.st.post.count() == 1);
        assert_eq!(a.st.draft(Field::MailPassword), "");
        crate::disk::finish();
        let kept = std::fs::read_to_string(file("config.toml")).unwrap_or_default();
        assert!(kept.contains(user) && !kept.contains("mnop") && !kept.contains("dcba"));

        // A new one comes by itself.
        server.lock().unwrap().put("Camille Durand <c@exemple.fr>", "Bonjour", "27-Dec-2026 12:00:00 +0100", false, "\r\nBonjour\r\n");
        until(&mut a, "a new mail", &|a| a.st.post.count() == 2);

        // Reading it marks nothing.
        act(&mut a, Post::Read(user.into(), 5));
        until(&mut a, "a whole mail", &|a| a.st.post.reading().is_some_and(|r| r.0.letter.is_some()));
        let seen = || server.lock().unwrap().folders[0].2.iter().filter(|m| m.seen).count();
        assert_eq!((seen(), a.st.post.count()), (3, 2));
        act(&mut a, Post::Mark(true));
        until(&mut a, "marked as read", &|_| seen() == 4);

        // Put away and brought back: the mailbox hears nothing of it.
        let moves = || server.lock().unwrap().said.iter().filter(|s| s.starts_with("UID MOVE")).count();
        act(&mut a, Post::Put(Place::Trash));
        assert_eq!(a.st.post.shown().len(), 4);
        act(&mut a, Post::Undo);
        a.run_for(300);
        assert_eq!((a.st.post.shown().len(), moves()), (5, 0));
        act(&mut a, Post::Read(user.into(), 4));
        act(&mut a, Post::Put(Place::Archive));
        a.run_for(300);
        assert_eq!(moves(), 0);
        // Whoever closes the panel means it.
        a.close(false);
        until(&mut a, "archived", &|_| server.lock().unwrap().folders[1].2.len() == 1);
        let left = server.lock().unwrap().folders[0].2.len();
        assert_eq!((left, moves()), (4, 1));

        // At rest nothing runs, with the inbox on show. The loop of this test itself looks around two hundred times a second.
        let rest = |a: &mut App| {
            a.run_for(1500);
            let (was, begun) = (crate::bench::used(), Instant::now());
            a.run_for(3000);
            (crate::bench::used()[0] - was[0]) / begun.elapsed().as_secs_f64()
        };
        a.act(Act::Open(What::Home), a.keyboard());
        let other = rest(&mut a);
        let said = server.lock().unwrap().said.len();
        a.act(Act::Open(What::Mail), a.keyboard());
        println!("at rest: {:.2} ms of processor per second, {other:.2} with the panel of the clock", rest(&mut a));
        // Only the small question for login codes goes on (see `Asker`), and nobody asks for the list or how it is sorted.
        let more = server.lock().unwrap().said[said..].iter().filter(|s| s.contains("SEARCH") || s.contains("HEADER") || s.starts_with("SELECT")).count();
        assert_eq!((more, a.dirty, a.beating), (0, 0, false));

        // A second mailbox. Then the mail goes on the bar, because somebody said so.
        let two = "camille.travail@gmail.com";
        a.act(Act::Open(What::Mail), a.keyboard());
        act(&mut a, Post::Begin);
        // The first one is known, however it is written. Nobody makes a password for it again.
        for same in [user, "Camille.Delacroix@Gmail.com", "camilledelacroix+x@googlemail.com"] {
            write(&mut a, Field::MailUser, same);
            act(&mut a, Post::Go);
            assert_eq!(a.st.guide.as_ref().map(|g| (g.step, g.trouble)), Some((Step::Address, Some(Trouble::Already))), "{same}");
        }
        assert!(!a.st.several());
        write(&mut a, Field::MailUser, two);
        act(&mut a, Post::Go);
        assert!(a.take_password("aaaa bbbb cccc dddd"));
        until(&mut a, "two mailboxes", &|a| a.st.guide.is_none() && a.st.post.boxes.len() == 2 && a.st.post.known());
        assert!(!a.st.cfg.bar.order.contains(&Island::Mail) && !a.st.cfg.mail.offered);
        // They have names and colours by themselves. Another name and colour stay, and nothing is connected anew for it.
        assert!(a.st.several() && a.st.box_name(user) == "Delacroix" && a.st.box_name(two) == "Travail");
        let colours = |a: &App| a.st.cfg.mail.accounts.iter().map(|a| a.colour).collect::<Vec<_>>();
        assert_eq!(colours(&a), [1, 2]);
        a.run_for(800);
        let was = server.lock().unwrap().said.len();
        act(&mut a, Post::Name(user.into()));
        assert_eq!((a.st.field, a.st.draft(Field::MailName)), (Some(Field::MailName), "Delacroix"));
        a.st.drafts.insert(Field::MailName, TextBox::new("  Perso "));
        act(&mut a, Post::Colour(user.into(), 2));
        act(&mut a, Post::Name(user.into()));
        assert_eq!((a.st.post.naming.as_ref(), a.st.field, a.st.box_name(user).as_str(), colours(&a)), (None, None, "Perso", vec![2, 1]));
        let mut heard = server.lock().unwrap().said[was..].to_vec();
        heard.retain(|s| s != "NOOP" && s != "EXAMINE INBOX" && !s.contains(":4294967295"));
        assert!(heard.is_empty(), "{heard:?}");
        // Only one of them, until the panel closes.
        let all = a.st.post.shown().len();
        act(&mut a, Post::Only(Some(two.into())));
        assert!(a.st.post.shown().iter().all(|m| m.0 == two) && a.st.post.shown().len() < all);
        a.close(false);
        a.run_for(300);
        a.act(Act::Open(What::Mail), a.keyboard());
        assert_eq!(a.st.post.shown().len(), all);
        act(&mut a, Post::OnBar(true));
        assert!(a.st.cfg.bar.order.contains(&Island::Mail) && a.st.cfg.mail.offered);
        a.close(false);
        a.run_for(400);

        // Its widget opens the inbox where it stands, and closes it again.
        let click = |a: &mut App| {
            let from = a.screens.iter().find_map(|s| s.island(Island::Mail)).expect("it is on the bar");
            let at = crate::acts::At { monitor: a.st.monitor, slot: crate::overlay::Slot::Bar(Island::Mail), from, x: from.cx(), y: from.y };
            a.act(Act::Toggle(What::Mail), at);
            a.run_for(300);
        };
        click(&mut a);
        assert!(a.panel() == Some(&What::Mail) && a.st.mail_apart());
        click(&mut a);
        assert_eq!(a.panel(), None);

        // A code that has just come stands in the widget. From the list it is copied without the mail being opened or marked.
        a.st.cfg.alerts.codes = true;
        a.sync_mail();
        let (day, t) = (smooth_core::date::Date::of(util::now()), util::now().rem_euclid(86400));
        let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][day.m as usize - 1];
        let at = format!("{:02}-{month}-{} {:02}:{:02}:{:02} +0000", day.d, day.y, t / 3600, t / 60 % 60, t % 60);
        let html = "Content-Type: text/html; charset=utf-8\r\n\r\n<p>Commande n&deg; 771204, une question ? 01 84 22 55 90.</p><p>Votre code de connexion :</p><h1>482913</h1>\r\n";
        let uid = server.lock().unwrap().put("Acme <no-reply@acme.example>", "Bienvenue", &at, false, html);
        until(&mut a, "a code by mail", &|a| a.st.code.as_ref().is_some_and(|c| c.digits == "482913" && c.mail));
        a.run_for(300);
        assert!(a.st.code_by_mail(a.st.monitor));
        assert!(a.st.code.as_ref().is_some_and(|c| ["Mail (Perso)", "Mail (Travail)"].contains(&c.from.as_str())));
        // As if it had come before the program was started: nobody has looked into it.
        a.st.code = None;
        for u in [user, two] {
            a.st.post.boxes.get_mut(u).unwrap().codes.clear();
        }
        let was = server.lock().unwrap().said.len();
        click(&mut a);
        until(&mut a, "found from the list", &|a| [user, two].iter().all(|u| a.st.post.code(u, uid) == Some("482913")));
        let looked = server.lock().unwrap().said[was..].iter().filter(|s| s.starts_with("UID FETCH") && s.contains("PEEK[]") && !s.contains(":4294967295")).count();
        assert_eq!(looked, 2, "only the recent one, once for each mailbox");
        act(&mut a, Post::Take(user.into(), uid));
        assert_eq!(a.st.post.taken_code, Some((user.into(), uid)));
        assert!(a.st.post.open.is_none() && server.lock().unwrap().folders[0].2.iter().any(|m| m.uid == uid && !m.seen));
        assert!(!a.st.stash.items.iter().any(|i| matches!(&i.kind, StashKind::Text(t) if t.contains("482913"))));
        until(&mut a, "copied is over", &|a| a.st.post.taken_code.is_none());

        // A mail that was sent for one link: offered in the same place, opened by a click and by nothing else, and then over.
        static LED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
        a.browse = |url| LED.lock().unwrap().push(url);
        let led = || LED.lock().unwrap().len();
        a.close(false);
        let mail = |n: u32, subject: &str, words: &str| {
            let html = format!("Content-Type: text/html; charset=utf-8\r\n\r\n<div style=\"font-size:0px\"><p style=\"font-size:16px\">{words}</p><a href=\"https://app.acme.example/in?token=eyJhbGciOiJIUzI1NiJ{n}\" style=\"font-size:15px\">Sign in now</a></div>\r\n");
            server.lock().unwrap().put("Acme <no-reply@acme.example>", subject, &at, false, &html)
        };
        let uid = mail(1, "Sign in to Acme", "This link expires in 10 minutes.");
        until(&mut a, "a link by mail", &|a| a.st.code.as_ref().is_some_and(|c| c.way.as_ref().is_some_and(|w| w.uid == uid)));
        // Both mailboxes are the same one here, so both tell of it.
        until(&mut a, "the other one knows it too", &|a| [user, two].iter().all(|u| a.st.post.way(u, uid).is_some()));
        a.run_for(300);
        assert!(a.st.code_by_mail(a.st.monitor) && a.st.code.as_ref().is_some_and(|c| c.from == "Acme" && !c.copied) && led() == 0);
        // Somebody records the screen: it is not there, and then it is again.
        a.st.in_use.screen.push(Default::default());
        assert!(!a.st.code_by_mail(a.st.monitor) && a.st.offer().is_none());
        a.st.in_use.screen.clear();
        let offer = a.st.code.as_ref().and_then(|c| c.way.as_ref()).map(|w| w.user.clone()).unwrap();
        a.act(Act::Follow, a.keyboard());
        a.act(Act::Follow, a.keyboard());
        assert_eq!(*LED.lock().unwrap(), ["https://app.acme.example/in?token=eyJhbGciOiJIUzI1NiJ1"]);
        assert!(a.st.code.as_ref().is_some_and(|c| c.copied) && a.st.post.way(&offer, uid).is_none());
        until(&mut a, "opened is over", &|a| a.st.code.is_none());
        // Looked into again, it has nothing to offer.
        a.st.post.boxes.get_mut(&offer).unwrap().codes.remove(&uid);
        click(&mut a);
        until(&mut a, "looked into once more", &|a| a.st.post.boxes[&offer].codes.contains_key(&uid));
        assert!(a.st.post.way(&offer, uid).is_none() && a.st.code.is_none());
        // Another one, from the list, without the mail being opened or marked.
        let uid = mail(2, "Your magic link", "It expires in 10 minutes.");
        until(&mut a, "another link", &|a| a.st.post.way(user, uid).is_some());
        act(&mut a, Post::Lead(user.into(), uid));
        assert_eq!((led(), a.st.post.taken_way.as_ref().map(|t| t.1)), (2, Some(uid)));
        assert!(a.st.post.open.is_none() && server.lock().unwrap().folders[0].2.iter().any(|m| m.uid == uid && !m.seen));
        until(&mut a, "nothing is left in the row", &|a| a.st.post.taken_way.is_none());
        // And from the mail itself.
        let uid = mail(3, "Sign in to Acme", "This link expires in 10 minutes.");
        until(&mut a, "a third one", &|a| a.st.post.head(user, uid).is_some());
        act(&mut a, Post::Read(user.into(), uid));
        until(&mut a, "the mail with the link", &|a| a.st.post.open.as_ref().is_some_and(|o| o.letter.as_ref().is_some_and(|l| l.pass.is_some())));
        act(&mut a, Post::Follow);
        assert!(led() == 3 && a.st.post.open.as_ref().is_some_and(|o| o.copied) && a.st.post.was_led(user, uid));
        // A code that nobody has copied stays where it is, and what frightens is no offer.
        act(&mut a, Post::Back);
        a.st.code = None;
        let uid = server.lock().unwrap().put("Acme <no-reply@acme.example>", "Your login code is 771204", &at, false, "\r\nHello\r\n");
        until(&mut a, "a code again", &|a| a.st.code.as_ref().is_some_and(|c| c.digits == "771204"));
        let next = mail(4, "Sign in to Acme", "This link expires in 10 minutes.");
        until(&mut a, "a link beside it", &|a| a.st.post.way(user, next).is_some());
        assert!(next > uid && a.st.code.as_ref().is_some_and(|c| c.digits == "771204"));
        a.st.code = None;
        let bad = mail(5, "New sign-in to your account", "If this was not you, review your activity.");
        until(&mut a, "one without an offer", &|a| [user, two].iter().all(|u| a.st.post.head(u, bad).is_some()));
        a.run_for(300);
        assert!(a.st.code.is_none() && a.st.post.way(user, bad).is_none() && led() == 3);

        // Asking for news: however often it is clicked, each mailbox is asked once, and it ends by itself.
        // One that takes the place of another just before the click is not what the hand was on its way to.
        let first = mail(6, "Sign in to Acme", "This link expires in 10 minutes.");
        let shows = |a: &App, uid: u32| a.st.code.as_ref().is_some_and(|c| c.way.as_ref().is_some_and(|w| w.uid == uid));
        until(&mut a, "a link alone", &|a| shows(a, first));
        let second = mail(7, "Sign in to Acme", "This link expires in 10 minutes.");
        until(&mut a, "another in its place", &|a| shows(a, second));
        a.act(Act::Follow, a.keyboard());
        a.act(Act::CopyCode, a.keyboard());
        assert!(led() == 3 && a.st.code.as_ref().is_some_and(|c| !c.copied));
        a.run_for(800);
        a.act(Act::Follow, a.keyboard());
        assert!(led() == 4 && a.st.code.as_ref().is_some_and(|c| c.copied));
        a.st.code = None;

        // Without codes nobody asks for one besides, or those questions would be counted as well.
        a.st.cfg.alerts.codes = false;
        server.lock().unwrap().slow = Duration::from_millis(150);
        let asked = |from: usize| server.lock().unwrap().said[from..].iter().filter(|s| *s == "NOOP").count();
        let was = server.lock().unwrap().said.len();
        for _ in 0..12 {
            a.act(Act::Post(Post::Refresh), a.keyboard());
            a.run_for(20);
        }
        assert!(a.st.post.since.is_some());
        until(&mut a, "up to date", &|a| a.st.post.since.is_none());
        assert_eq!((asked(was), a.st.post.failed), (2, None));
        a.st.cfg.alerts.codes = true;
        // They say nothing more, and nobody waits for that for ever.
        server.lock().unwrap().slow = Duration::from_secs(4);
        act(&mut a, Post::Refresh);
        a.later(Tick::Late, 50);
        until(&mut a, "who is late", &|a| [user, two].iter().all(|u| a.st.post.waits_for(u)));
        // Only now, or both may fall into one slow frame, and nobody has seen who is late.
        a.later(Tick::Asked, 50);
        until(&mut a, "no answer", &|a| a.st.post.failed == Some(SILENT) && a.st.post.since.is_none());
        assert!(a.st.post.silent.len() == 2 && !a.st.post.waits_for(user));
        server.lock().unwrap().slow = Duration::ZERO;

        // At rest again, with the widget on the bar and the inbox on show.
        a.run_for(9000);
        a.st.post.failed = None;
        let said = server.lock().unwrap().said.len();
        println!("at rest with the widget: {:.2} ms of processor per second", rest(&mut a));
        let more = server.lock().unwrap().said[said..].iter().filter(|s| s.contains("SEARCH") || s.contains("HEADER") || s.starts_with("SELECT")).count();
        assert_eq!((more, a.beating), (0, false));
        crate::disk::finish();
        let mut kept = ["config.toml", "stash.json", "log.txt"].map(|f| std::fs::read_to_string(file(f)).unwrap_or_default());
        kept[1] += &format!("{:?}", crate::sealed::load().items);
        assert!(kept.iter().all(|f| !f.contains("482913") && !f.contains("eyJhbG") && !f.contains("acme.example")));
        assert!(!kept[2].contains("Perso") && !kept[2].contains("Travail") && !kept[2].contains("camille"));
        // The one that is looked at goes: the other is there again, and no filter is left.
        a.act(Act::Open(What::Mail), a.keyboard());
        act(&mut a, Post::Only(Some(two.into())));
        a.disconnect_mail(two);
        assert!(a.st.post.only.is_none() && !a.st.several() && !a.st.post.shown().is_empty());

        // Away with it, and nothing is left.
        a.disconnect_mail(user);
        a.run_for(200);
        assert!(a.st.cfg.mail.accounts.is_empty() && a.st.post.boxes.is_empty() && a.to.mail.is_empty());
    }
    fn head(uid: u32, at: i64, seen: bool) -> Head {
        Head { uid, name: "Zoé".into(), address: "z@x.fr".into(), subject: "s".into(), at, seen, ..Default::default() }
    }
    #[test]
    fn several_boxes_are_one_list() {
        let mut p = Postbox::default();
        assert!(!p.known());
        p.hear("a@x.fr", Action::List(7, vec![head(1, 100, true), head(2, 300, false)]));
        p.hear("b@x.fr", Action::List(9, vec![head(1, 200, false)]));
        let list = |p: &Postbox| p.shown().iter().map(|(u, h)| format!("{}{}", &u[..1], h.uid)).collect::<Vec<_>>().join(" ");
        assert_eq!((list(&p), p.count()), ("a2 b1 a1".into(), 2));
        p.unread = true;
        assert_eq!(list(&p), "a2 b1");
        p.hear("b@x.fr", Action::New(head(2, 400, false)));
        p.hear("a@x.fr", Action::Seen(2, true));
        assert_eq!((list(&p), p.count()), ("b2 b1".into(), 2));
        // One of them alone. The widget goes on counting all.
        (p.unread, p.only) = (false, Some("a@x.fr".into()));
        assert_eq!((list(&p), p.count(), p.count_of("a@x.fr"), p.count_of("b@x.fr")), ("a2 a1".into(), 2, 0, 2));
        p.unread = true;
        assert_eq!(list(&p), "");
    }
    fn sort(p: &mut Postbox, f: impl Fn(&mut smooth_core::config::Mail)) {
        let mut c = smooth_core::config::Mail::default();
        f(&mut c);
        p.follow(&c);
    }
    #[test]
    fn each_sort_has_a_list_of_its_own() {
        const A: &str = "a@x.fr";
        let mut p = Postbox::default();
        let of = |uid, kind, seen| Head { kind, address: format!("Z{uid}@X.fr"), ..head(uid, uid as i64 * 100, seen) };
        p.hear(A, Action::Places(true, true, true));
        p.hear(A, Action::List(7, vec![of(1, Kind::Main, false), of(2, Kind::Promotions, false), of(3, Kind::Social, true), of(4, Kind::Promotions, false)]));
        let list = |p: &Postbox| p.shown().iter().map(|x| x.1.uid).collect::<Vec<_>>();
        // Without sorting it is one list, and the bar counts all of it.
        sort(&mut p, |c| c.sort = false);
        assert_eq!((list(&p), p.count(), p.kinds().len()), (vec![4, 3, 2, 1], 3, 0));
        sort(&mut p, |_| ());
        assert_eq!((list(&p), p.count(), p.count_of(A), p.newest().unwrap().1.uid), (vec![1], 1, 1, 1));
        assert_eq!(p.kinds(), Kind::ALL);
        p.kind = Kind::Promotions;
        assert_eq!((list(&p), p.new_of(Kind::Promotions), p.new_in(A), p.new_of(Kind::Social)), (vec![4, 2], 2, 2, 0));
        // The bar goes on speaking of the main ones, unless somebody wants all of them.
        assert_eq!(p.count(), 1);
        sort(&mut p, |c| c.count_all = true);
        assert_eq!((p.count(), p.newest().unwrap().1.uid), (3, 4));
        // A sender who always belongs to the main ones, however their address is written, and no longer.
        sort(&mut p, |c| c.always_main(" z4@x.FR ", true));
        assert_eq!(list(&p), [2]);
        sort(&mut p, |c| {
            c.always_main("z4@x.fr", true);
            c.always_main("Z4@x.fr", false);
        });
        assert_eq!(list(&p), [4, 2]);
        // A code somebody may be waiting for stands with the main ones, for as long as that.
        (p.now, p.kind) = (Some(460), Kind::Main);
        p.found(A, 4, Some("482913".into()), None);
        assert_eq!((list(&p), p.count()), (vec![4, 1], 2));
        p.now = Some(400 + 86_400);
        assert_eq!(list(&p), [1]);
    }
    #[test]
    fn each_sort_reaches_as_far_back_as_it_has_to() {
        const A: &str = "a@x.fr";
        const B: &str = "b@x.fr";
        let mut p = Postbox::default();
        sort(&mut p, |_| ());
        let of = |uid, kind, seen| Head { kind, ..head(uid, uid as i64 * 100, seen) };
        let list = |p: &Postbox| p.shown().iter().map(|x| x.1.uid).collect::<Vec<_>>();
        let first = || Action::List(7, vec![of(90, Kind::Main, false), of(89, Kind::Promotions, false), of(88, Kind::Promotions, true)]);
        p.hear(A, first());
        assert!(p.fills());
        // The server knows of more than what is here.
        p.hear(A, Action::Unread([3, 40, 0, 0]));
        assert_eq!((p.count(), p.count_of(A), p.new_of(Kind::Main), p.new_of(Kind::Promotions)), (3, 3, 3, 40));
        // What comes from further back was counted already. Told twice, it is there once.
        for _ in 0..2 {
            p.hear(A, Action::Older(vec![of(40, Kind::Main, false), of(50, Kind::Main, true)]));
        }
        assert_eq!((list(&p), p.count()), (vec![90, 50, 40], 3));
        p.hear(A, Action::Full(Kind::Main));
        assert!(!p.fills());
        // Read here or elsewhere, one less. Gone, too.
        p.hear(A, Action::Seen(40, true));
        assert_eq!(p.count(), 2);
        // Too far back to be kept, but still unread in the mailbox.
        p.hear(A, Action::Seen(40, false));
        p.hear(A, Action::Drop(vec![40]));
        assert_eq!((list(&p), p.count()), (vec![90, 50], 3));
        p.hear(A, Action::Gone(90));
        assert_eq!(p.count(), 2);
        // The list once more: what is said to stay stays, and nothing else.
        p.hear(A, Action::Older(vec![of(41, Kind::Main, true)]));
        p.hear(A, Action::Keep(vec![50]));
        p.hear(A, first());
        assert_eq!(list(&p), [90, 50]);
        // Another mailbox has numbers of its own, and as long as it still looks, there is more to come.
        p.hear(B, Action::List(1, vec![]));
        p.hear(B, Action::Unread([5, 0, 0, 0]));
        assert!(p.fills());
        assert_eq!((p.count_of(B), p.count(), p.new_of(Kind::Main)), (5, p.count_of(A) + 5, p.count()));
        p.only = Some(A.into());
        assert!(!p.fills() && p.new_of(Kind::Main) == p.count_of(A));
        p.only = Some(B.into());
        p.lost(B);
        assert!(!p.fills());
        p.only = None;
        // A mailbox that was made anew: nothing of the old one stays.
        p.hear(A, Action::Keep(vec![50]));
        p.hear(A, Action::List(8, vec![of(3, Kind::Main, true)]));
        assert_eq!((list(&p), p.count_of(A)), (vec![3], 0));
        // Without sorting it is one list, and one list has no holes.
        p.hear(A, Action::Older(vec![of(1, Kind::Main, false)]));
        p.hear(A, Action::Unread([9, 9, 9, 9]));
        sort(&mut p, |c| c.sort = false);
        assert_eq!((list(&p), p.count_of(A)), (vec![3], 0));
    }
    #[test]
    fn what_comes_stands_nowhere_until_it_is_sorted() {
        const A: &str = "a@x.fr";
        let mut p = Postbox { now: Some(1000), ..Default::default() };
        sort(&mut p, |_| ());
        p.hear(A, Action::List(7, vec![]));
        let new = |uid| Action::New(Head { waits: true, ..head(uid, 1000, false) });
        p.hear(A, new(1));
        assert!(p.shown().is_empty() && p.count() == 0);
        p.hear(A, Action::Kinds(vec![(1, Some(Kind::Updates)), (9, None)]));
        assert_eq!((p.count(), p.new_of(Kind::Updates)), (0, 1));
        // The other connection tells of it once more, and knows less.
        p.hear(A, new(1));
        assert_eq!((p.count(), p.new_of(Kind::Updates)), (0, 1));
        // Nobody waits for a code because of this.
        p.hear(A, new(2));
        p.found(A, 2, Some("482913".into()), None);
        assert_eq!(p.count(), 1);
        // The line breaks before it was said: what it says of itself has to do.
        p.hear(A, new(3));
        assert_eq!(p.count(), 1);
        p.lost(A);
        assert_eq!(p.count(), 2);
    }
    #[test]
    fn spam_is_kept_only_while_it_is_on_show() {
        const A: &str = "a@x.fr";
        let mut p = Postbox::default();
        sort(&mut p, |_| ());
        p.hear(A, Action::Places(true, true, true));
        // The same number in the inbox is another mail.
        p.hear(A, Action::List(7, vec![head(5, 100, false)]));
        p.kind = Kind::Junk;
        assert_eq!(p.spam(), (false, false));
        let junk = |uid| Head { kind: Kind::Junk, ..head(uid, 100, false) };
        p.hear(A, Action::Junk(3, vec![junk(5), junk(6)]));
        assert_eq!((p.shown().len(), p.spam(), p.new_of(Kind::Junk), p.count()), (2, (true, false), 0, 1));
        p.open = Some(p.opened(A, 5, true));
        p.hear(A, Action::Gone(5));
        assert!(p.reading().is_some_and(|r| r.1.kind == Kind::Junk));
        p.hear(A, Action::JunkLetter(5, Letter::default()));
        assert!(p.reading().unwrap().0.letter.is_some());
        // One goes back to the inbox, and that does not work.
        let b = p.boxes.get_mut(A).unwrap();
        let h = b.spam.heads.remove(0);
        let uid = h.uid;
        b.spam.leaving.push(h);
        p.hear(A, Action::Failed(Order::NotJunk(3, uid)));
        assert!(p.shown().len() == 2 && p.failed.is_some());
        p.forget_spam();
        assert!(p.shown().is_empty() && !p.spam().0);
        p.lost(A);
        assert_eq!(p.spam(), (true, true));
    }
    /// The mailbox is asked again while a letter is open, and begins to count anew: its number is that of another mail now.
    #[test]
    fn a_number_of_another_series_is_another_mail() {
        const A: &str = "a@x.fr";
        let mut p = Postbox::default();
        p.hear(A, Action::List(7, vec![head(5, 100, false)]));
        p.hear(A, Action::Junk(3, vec![head(5, 100, false), head(6, 90, false)]));
        // The same series again: it stays open, and it is the one that is meant.
        p.open = Some(p.opened(A, 5, true));
        p.forget_spam();
        p.hear(A, Action::Junk(3, vec![head(5, 100, false), head(6, 90, false)]));
        assert!(p.open.is_some() && p.meant(false).is_none());
        assert_eq!(p.not_junk(), Some(Ok((A.into(), Order::NotJunk(3, 5)))));
        // Another one while that is on its way: it hides nobody, and nobody takes its place if it fails.
        p.open = Some(p.opened(A, 6, true));
        p.forget_spam();
        p.hear(A, Action::Junk(4, vec![head(5, 300, false), head(6, 400, false)]));
        assert!(p.open.is_none() && p.not_junk().is_none(), "the letter is closed");
        assert_eq!(p.boxes[A].spam.heads.len(), 2);
        p.hear(A, Action::Failed(Order::NotJunk(3, 5)));
        assert_eq!((p.boxes[A].spam.heads.len(), p.failed), (2, Some(STAYS)));
        // Even one that is still open moves nothing.
        p.failed = None;
        p.open = Some(Open { series: 3, ..p.opened(A, 5, true) });
        assert_eq!((p.not_junk(), p.failed, p.boxes[A].spam.heads.len()), (Some(Err(())), Some(STAYS), 2));
        // The inbox: what is open and what is about to be put away.
        p.failed = None;
        p.open = Some(p.opened(A, 5, false));
        assert!(p.meant(false).is_some() && p.meant(true).is_none());
        p.put(A, 5, Place::Trash);
        p.hear(A, Action::List(8, vec![head(5, 500, false)]));
        assert!(p.open.is_none() && p.going.is_none() && p.failed == Some(RETURNS));
        p.open = Some(Open { series: 7, ..p.opened(A, 5, false) });
        assert!(p.meant(false).is_none());
    }
    /// The whole program again: the sorts one after the other, the spam, and a sender who belongs to the main ones. The same
    /// environment as above, with another folder and port.
    #[test]
    #[ignore = "a program of its own, see above"]
    fn sorting_in_the_whole_program() {
        use crate::app::{file, Run};
        use smooth_core::config::{Config, Glass};
        use std::time::Instant;
        use windows::Win32::System::WinRT::*;
        let port = std::env::var("SMOOTH_REHEARSE_MAIL").ok().and_then(|p| p.parse().ok());
        let (Some(home), Some(_), Some(port)) = (std::env::var_os("SMOOTH_HOME"), std::env::var_os("SMOOTH_STAGE"), port) else { return };
        let home = std::path::PathBuf::from(home);
        std::fs::create_dir_all(&home).unwrap();
        assert!(home.read_dir().unwrap().next().is_none(), "the folder has to be new");
        let mut mailbox = played::Mailbox::google();
        played::all_sorts(&mut mailbox, 30);
        mailbox.put("Prix <gagnez@prix.example>", "Gagné", "26-Dec-2026 11:00:00 +0100", false, "\r\nhttps://prix.example\r\n");
        mailbox.as_junk();
        let server = std::sync::Arc::new(std::sync::Mutex::new(mailbox));
        played::serve(port, server.clone());
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        (cfg.look.glass, cfg.alerts.codes) = (Glass::Solid, false);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
        a.run_for(300);
        let until = |a: &mut App, what: &str, ok: &dyn Fn(&App) -> bool| {
            let end = Instant::now() + Duration::from_secs(12);
            while !ok(a) {
                assert!(Instant::now() < end, "still waiting for: {what}");
                a.run_for(30);
            }
        };
        let act = |a: &mut App, p: Post| {
            a.act(Act::Post(p), a.keyboard());
            a.run_for(60);
        };
        let said = |what: &str| server.lock().unwrap().said.iter().filter(|s| s.contains(what)).count();
        a.set(|c| c.mail.accounts = vec![Mailbox { user: "camille.delacroix@gmail.com".into(), server: "imap.gmail.com".into(), enabled: true, ..Default::default() }]);
        until(&mut a, "the inbox", &|a| a.st.post.known());
        a.act(Act::Open(What::Mail), a.keyboard());
        a.run_for(400);
        let subjects = |a: &App| a.st.post.shown().iter().map(|x| x.1.subject.clone()).collect::<Vec<_>>();
        assert!(subjects(&a).len() == 3 && subjects(&a).iter().all(|s| s == "On se voit samedi ?"));
        // Another sort needs no word to the server.
        let was = server.lock().unwrap().said.len();
        act(&mut a, Post::Kind(Kind::Promotions));
        assert_eq!((subjects(&a).len(), &server.lock().unwrap().said[was..]), (9, &[][..]));
        // One sender goes to the main ones, and stays there when the program knows nothing but its settings.
        let uid = a.st.post.shown()[0].1.uid;
        act(&mut a, Post::Read("camille.delacroix@gmail.com".into(), uid));
        act(&mut a, Post::Main("bonjour@maisonverte.exemple".into(), true));
        act(&mut a, Post::Back);
        assert_eq!((a.st.post.kind, subjects(&a).len(), a.st.cfg.mail.main.len()), (Kind::Main, 12, 1));
        act(&mut a, Post::Main("bonjour@maisonverte.exemple".into(), false));
        assert_eq!(subjects(&a).len(), 3);
        // Nobody has asked for the spam until now.
        assert_eq!(said("Spam"), 0);
        act(&mut a, Post::Kind(Kind::Junk));
        until(&mut a, "the spam", &|a| a.st.post.shown().len() == 1);
        let uid = a.st.post.shown()[0].1.uid;
        act(&mut a, Post::Read("camille.delacroix@gmail.com".into(), uid));
        until(&mut a, "one of it", &|a| a.st.post.reading().is_some_and(|r| r.0.letter.is_some()));
        act(&mut a, Post::NotJunk);
        until(&mut a, "back in the inbox", &|a| a.st.post.all().iter().any(|x| x.1.subject == "Gagné"));
        assert!(a.st.post.shown().is_empty() && server.lock().unwrap().folders.last().unwrap().2.is_empty());
        a.close(false);
        a.run_for(300);
        assert!(a.st.post.kind == Kind::Main && a.st.post.boxes.values().all(|b| !b.spam.known));
        // One list, and sorted again, on the same connection.
        a.set(|c| c.mail.sort = false);
        assert_eq!(a.st.post.shown().len(), 31);
        a.set(|c| c.mail.sort = true);
        until(&mut a, "sorted again", &|a| a.st.post.shown().len() == 4);
        assert_eq!(said("LOGIN"), 1);
        a.set(|c| c.mail.accounts.clear());
    }
    /// The whole program with a mailbox where nine of ten are advertising: the list is there at once, then it grows, and whoever
    /// has scrolled keeps the row they look at. The same environment as above, with another folder and port.
    #[test]
    #[ignore = "a program of its own, see above"]
    fn growing_in_the_whole_program() {
        use crate::app::{file, Run};
        use smooth_core::config::{Config, Glass};
        use std::time::Instant;
        use windows::Win32::System::WinRT::*;
        let port = std::env::var("SMOOTH_REHEARSE_MAIL").ok().and_then(|p| p.parse().ok());
        let (Some(home), Some(_), Some(port)) = (std::env::var_os("SMOOTH_HOME"), std::env::var_os("SMOOTH_STAGE"), port) else { return };
        let home = std::path::PathBuf::from(home);
        std::fs::create_dir_all(&home).unwrap();
        assert!(home.read_dir().unwrap().next().is_none(), "the folder has to be new");
        let mut mailbox = played::Mailbox::google();
        played::mostly_shops(&mut mailbox, 2000);
        mailbox.slow = Duration::from_millis(40);
        let server = std::sync::Arc::new(std::sync::Mutex::new(mailbox));
        played::serve(port, server.clone());
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        (cfg.look.glass, cfg.alerts.codes) = (Glass::Solid, false);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
        a.run_for(300);
        let until = |a: &mut App, what: &str, ok: &dyn Fn(&App) -> bool| {
            let begun = Instant::now();
            while !ok(a) {
                assert!(begun.elapsed() < Duration::from_secs(12), "still waiting for: {what}");
                a.run_for(5);
            }
            println!("{what}: {} ms", begun.elapsed().as_millis());
        };
        let page =
            |a: &App| a.screens.iter().find_map(|s| [Slot::Sheet, Slot::Pop].into_iter().find_map(|x| s.surface(x).filter(|f| f.what == What::Mail)).map(|f| (f.page.scrolled(), f.page.rows())));
        let kept = |a: &App| crate::weight::weigh(a).ours;
        a.act(Act::Open(What::Mail), a.keyboard());
        a.run_for(400);
        a.set(|c| c.mail.accounts = vec![Mailbox { user: "camille.delacroix@gmail.com".into(), server: "imap.gmail.com".into(), enabled: true, ..Default::default() }]);
        until(&mut a, "the list", &|a| a.st.post.known());
        let few = a.st.post.shown().len();
        until(&mut a, "enough of the main ones", &|a| !a.st.post.fills());
        a.run_for(600);
        assert!(few < 10 && a.st.post.shown().len() >= 50, "{few}, {}", a.st.post.shown().len());
        // Every third one of the two hundred main ones is unread, and that is what the badge says, not how many of them are here.
        let unread = |sort: bool| server.lock().unwrap().folders[0].2.iter().filter(|m| !m.seen && m.category.is_some() == sort).count();
        until(&mut a, "what the server counts", &|a| a.st.post.count() == unread(false) && a.st.post.new_of(Kind::Promotions) == unread(true));
        // What those from further back weigh: as much as a copy of them.
        kept(&a);
        let before = kept(&a);
        let older = (0..100).map(|_| a.st.post.boxes.values().flat_map(|b| b.heads.iter().filter(|h| h.uid < b.first).cloned()).collect::<Vec<_>>()).collect::<Vec<_>>();
        println!("{} from further back, {:.3} MB", older[0].len(), (kept(&a) - before) / 100.0);

        // Somebody has scrolled. A new one comes above, and the rows stay where they are, in every frame.
        let (what, from) = (What::Mail, page(&a).unwrap());
        let s = a.screens.iter().position(|s| [Slot::Sheet, Slot::Pop].into_iter().any(|x| s.surface(x).is_some_and(|f| f.what == what))).unwrap();
        let slot = [Slot::Sheet, Slot::Pop].into_iter().find(|x| a.screens[s].surface(*x).is_some_and(|f| f.what == what)).unwrap();
        let _ = a.screens[s].with(&a.st, a.motion, slot, |cx, s| s.page.scroll(cx, &What::Mail, 900.0));
        a.run_for(800);
        let (at, rows) = page(&a).unwrap();
        assert!(at > from.0 + 500.0, "{at}");
        let looked = *rows.iter().find(|r| r.1 >= at).unwrap();
        server.lock().unwrap().put("Camille Durand <c@exemple.fr>", "Bonjour", "27-Dec-2026 12:00:00 +0100", false, "\r\nBonjour\r\n");
        let had = a.st.post.shown().len();
        until(&mut a, "a new one", &|a| {
            let (at_now, rows) = page(a).unwrap();
            let now = rows.iter().find(|r| r.0 == looked.0).expect("it is still there");
            assert!((now.1 - at_now - (looked.1 - at)).abs() < 1.0, "it jumped");
            a.st.post.shown().len() > had && at_now > at
        });
        // Another sort is fetched when it is opened, and only once.
        let act = |a: &mut App, p: Post| {
            a.act(Act::Post(p), a.keyboard());
            a.run_for(60);
        };
        act(&mut a, Post::Kind(Kind::Promotions));
        until(&mut a, "enough of the promotions", &|a| !a.st.post.fills());
        assert!(a.st.post.shown().len() >= 50);
        a.run_for(600);
        let said = server.lock().unwrap().said.len();
        act(&mut a, Post::Kind(Kind::Main));
        act(&mut a, Post::Kind(Kind::Promotions));
        a.run_for(3000);
        let more = server.lock().unwrap().said[said..].iter().filter(|s| s.contains("SEARCH") || s.contains("HEADER") || s.starts_with("SELECT")).cloned().collect::<Vec<_>>();
        assert!(more.is_empty(), "{more:?}");
        a.set(|c| c.mail.accounts.clear());
    }
    /// `a1` and so on: the mails that would be looked into.
    fn unknown(p: &Postbox, now: i64) -> String {
        p.unknown(now).iter().map(|(u, uid)| format!("{}{uid}", &u[..1])).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn a_code_is_offered_for_as_long_as_somebody_could_want_it() {
        let (now, mut p) = (1_800_000_000, Postbox::default());
        let (a, b) = ("a@x.fr", "b@x.fr");
        p.hear(a, Action::List(7, vec![head(1, now - 7200, false), head(2, now - 1800, true), head(3, now - 60, false)]));
        p.hear(b, Action::List(9, vec![head(3, now - 30, false)]));
        // The old one is never asked for. The same number in another box is another mail.
        assert_eq!(unknown(&p, now), "a3 a2 b3");
        p.hear(a, Action::Glanced(3, Some("482913".into()), None));
        p.hear(a, Action::Glanced(2, Some("70418265".into()), None));
        p.hear(b, Action::Glanced(3, None, None));
        assert_eq!(unknown(&p, now), "");
        let offered = |p: &Postbox, uid, ago| p.offered(a, &head(uid, now - ago, false), now).map(|(c, w)| (c.to_string(), w));
        assert_eq!(offered(&p, 3, 60), Some(("482913".into(), Worth::Now)));
        assert_eq!(offered(&p, 2, 1800), Some(("70418265".into(), Worth::Perhaps)));
        assert_eq!(offered(&p, 3, 3600), None);
        assert_eq!(p.offered(b, &head(3, now - 30, false), now), None);
        // It stays unread, whoever has looked.
        assert_eq!(p.count(), 3);
        // One that comes in was looked through on the way, so the mailbox is not asked again.
        p.hear(a, Action::New(head(4, now, false)));
        assert_eq!((unknown(&p, now), p.code(a, 4)), (String::new(), None));
        p.found(a, 4, Some("1234".into()), None);
        assert_eq!(p.code(a, 4), Some("1234"));
        // What is gone takes its code along, and after the numbers have changed there are none.
        p.hear(a, Action::List(7, vec![head(3, now - 60, false)]));
        assert_eq!((p.code(a, 4), p.code(a, 3)), (None, Some("482913")));
        p.hear(a, Action::List(8, vec![head(3, now - 60, false)]));
        assert_eq!((p.code(a, 3), unknown(&p, now)), (None, "a3".into()));
    }
    #[test]
    fn only_a_few_are_looked_into() {
        let (now, mut p) = (1_800_000_000, Postbox::default());
        p.hear("a@x.fr", Action::List(7, (1..=40).map(|i| head(i, now - 100 + i as i64, false)).collect()));
        assert_eq!(p.unknown(now).len(), GLANCES);
        // While they are on their way they are not asked for again. When the line drops they are.
        p.boxes.get_mut("a@x.fr").unwrap().looking.extend(31..=40);
        assert!(p.unknown(now).is_empty());
        p.hear("a@x.fr", Action::Failed(Order::Glance(40)));
        assert_eq!((unknown(&p, now), p.failed), ("a40".into(), None));
        p.lost("a@x.fr");
        assert_eq!(p.unknown(now).len(), GLANCES);
        // Known ones do not make room for older ones.
        (31..=40).for_each(|uid| p.found("a@x.fr", uid, None, None));
        assert!(p.unknown(now).is_empty());
    }
    #[test]
    fn who_is_not_asked_again() {
        use Status::*;
        assert!([Connecting, Connected, Offline, BridgeDown, Protocol].iter().all(|s| !needs_somebody(s)));
        assert!([Confirm("x".into()), ChangedCertificate, Rejected, AppPassword, ImapOff, Credential].iter().all(needs_somebody));
    }
    #[test]
    fn what_was_put_away_comes_back_if_the_mailbox_says_no() {
        let mut p = Postbox::default();
        p.hear("a@x.fr", Action::List(7, vec![head(1, 100, true), head(2, 300, false)]));
        p.put("a@x.fr", 2, Place::Trash);
        assert_eq!(p.shown().len(), 1);
        let g = p.going.take().unwrap();
        p.away.push((g.user, g.uid));
        // A list that still has it changes nothing.
        p.hear("a@x.fr", Action::List(7, vec![head(1, 100, true), head(2, 300, false)]));
        assert_eq!(p.shown().len(), 1);
        p.hear("a@x.fr", Action::Failed(Order::Move(2, Place::Trash)));
        assert!(p.shown().len() == 2 && p.failed.is_some());
        p.away.push(("a@x.fr".into(), 2));
        p.hear("a@x.fr", Action::Done(Order::Move(2, Place::Trash)));
        assert_eq!((p.shown().len(), p.boxes["a@x.fr"].heads.len()), (1, 1));
        // The connection was made anew while it was on its way, so nobody will ever say what has become of it.
        p.away.push(("a@x.fr".into(), 1));
        p.failed = None;
        p.lost("b@x.fr");
        assert!(p.shown().is_empty() && p.failed.is_none());
        p.lost("a@x.fr");
        assert!(p.shown().len() == 1 && p.failed.is_some());
        // After the numbers have changed nothing is known about the old ones.
        p.away.push(("a@x.fr".into(), 1));
        p.hear("a@x.fr", Action::List(8, vec![head(1, 500, false)]));
        assert_eq!(p.shown().len(), 1);
    }
}
