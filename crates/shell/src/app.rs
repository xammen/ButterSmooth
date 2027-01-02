//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::clips::LINGER;
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg, StatsAsk, Work};
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Show, Shown, Side, Slot, Waits, Windows};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::views::topic;
use crate::win::{self, Call, Ev};
use crate::window::{Own, Screens};
use smooth_compose::{tally, Begun, Bitmap, Gfx};
use smooth_core::agents::{Agent, Phase};
use smooth_core::centre::Thing;
use smooth_core::color::Palette;
use smooth_core::config::{Agents, AltTab, Band, Bar, Config, DiskShows, Edge, Glass, Hide, Island, MotionSpeed, MotionStyle, Others, Row, Seat, Start, Width};
use smooth_core::cover::ends;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::release::Memory;
use smooth_core::report;
use smooth_core::screens::{Plug, Reach};
use smooth_core::tips::Tip;
use smooth_core::tray_menu::{self, Foreground, MenuFocus};
use smooth_core::usage::{self, Move, Turn};
use smooth_core::writer::DISK;
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Speed, Style};
use smooth_platform as os;
use smooth_platform::taskbar::Place as StripAt;
use smooth_platform::{audio, calls, devices, keys, media, net, notify, power, room, taskbar, trace, tray, util, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Milliseconds until the computer is measured again; `None` when nobody would see it. `looks`: how often it was since somebody could see it.
fn measure_every(on_bar: bool, opened: bool, game: bool, looks: u32) -> Option<u64> {
    match () {
        _ if !on_bar && !opened => None,
        // What is there may be old. The processor's load needs two looks.
        _ if looks == 0 => Some(0),
        _ if looks == 1 => Some(250),
        _ if opened => Some(1000),
        // A game needs the computer more than the bar does.
        _ if game => Some(5000),
        _ => Some(2000),
    }
}

/// What goes on at rest happens at the same moments, so the interface wakes up once for all of it.
const BEAT: u64 = 2000;
/// The beat closest to `ms` from now, and always one that is still to come. `now` and what comes out: since the beat began.
fn beat(now: u64, ms: u64) -> u64 {
    (now + ms.max(BEAT) + BEAT / 2) / BEAT * BEAT
}

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    /// The bar has said what there was to say about the dictation.
    Voice,
    /// Something in the guide to the extension for YouTube Music.
    Adding(crate::adding::Due),
    /// The start is over, and all of ours is as urgent as any other program again.
    Calm,
    /// Look after the copy that takes over, or see whether one has come at all.
    Heir,
    /// It has all passed over, or should have by now.
    Follow,
    /// Say what could not be said about a battery.
    LowBattery,
    Second,
    Stats,
    /// Something in the calendar rings.
    Bell,
    /// What was changed there can no longer be taken back.
    Settled,
    /// Something beside the clock has run out.
    Pill,
    /// What came while the computer was locked can be told.
    Missed,
    Windows,
    /// The packet gives a sign, the new version takes over, and its block has stood there for long enough.
    Lure,
    /// What it says has been written, or read.
    Bubble,
    /// The next moment of the very first opening.
    Pour,
    /// The card with the question is gone, and so is the program.
    Answered,
    /// The new version is in place, and is to take over.
    Await,
    /// The next page of the notes of a version, and the next thing that happens on this one.
    Turn,
    Perform,
    Stale,
    /// Is anything covering a screen?
    Look,
    /// After Win+D no window has come or gone for a while.
    Shuffled,
    Cover,
    /// Explorer has told us something about the strips.
    Strip,
    Tip,
    /// One of the small tips was there long enough to be read; the one about a download is due, or was there long enough.
    TipSeen,
    Tips,
    /// The pointer left a preview.
    Unhover,
    /// The pointer is on another cover in the bar, or has left them, and may be back in a moment.
    Offers,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// What was deleted cannot be brought back any more.
    Forget,
    /// A copied password has been here for long enough.
    Secrets,
    /// The cards that are not in sight yet.
    Cards,
    /// The same for a mail that was put away.
    Post,
    /// A mailbox was connected, and that has been said.
    Inbox,
    /// All mailboxes were asked for news: that was seen, or one of them does not answer.
    Asked,
    /// It takes them long enough to say which one is missing.
    Late,
    /// Something of a screenshot is over.
    Shot(crate::shoot::Due),
    /// "Copied" has been read in the list of mails.
    Taken,
    /// The picture of a screenshot reaches its place in the bar.
    /// The screen was kept on for long enough.
    Awake,
    /// How loud is the music, and does it play here? And what the page with it said is not only an answer any more.
    Tune,
    Tab,
    /// What is being dragged hangs straight again.
    Level,
    /// A line under an icon is full, and has been seen.
    Finished,
    Reveal,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// A picture that floats has arrived where it was going. Escape while one is in the hand.
    Float,
    FloatKey,
    /// The pointer has left the controls of the music and not come back.
    Controls,
    /// Nobody turns the volume of an app any more.
    Loud,
    /// Whether BetterTrumpet is ready by now.
    Trumpet,
    /// The device chosen for the call was seen in its list.
    Chosen,
    /// The music has not got to the song that was clicked.
    Between,
    /// A widget is held down.
    Hold,
    /// A widget has rested on another one for long enough to be joined with it.
    Join,
    /// Nobody has touched the widgets that are being arranged for a while.
    Arrange,
    /// What has become of the programs that are being closed?
    Programs,
    /// More of an answer is to be shown, "Copied" has been read, and a conversation is gone for good.
    Flow,
    ChatCopied,
    /// "It is ready" has been read.
    ChatEntered,
    ChatGone,
    /// Icons of what is being started hop again.
    Hop,
    /// A bar that is no longer wanted on its screen has gone.
    Left,
    /// Ask whether the other screens could do with less, and nobody has answered.
    Others,
    /// The card of the very first start is to come, or to come back.
    Tour,
    /// Something goes on by itself on a step of the welcome.
    Shows,
    Switcher,
    /// A window that Alt+Tab was told to close has something to say, or has gone.
    Parting,
    Apps,
    Files,
    Towns,
    /// Look at what comes next in Spotify.
    Queue,
    /// The same for the covers in the bar.
    Ahead,
    /// Somebody has stopped typing the name of a song.
    Song,
    /// What was said about a song has been read.
    Said,
    /// YouTube Music: the tab is gone, Windows says something else than the page, and a question has no answer.
    Untied,
    Agree,
    Unanswered,
    /// The song has stayed for long enough to look for its words, and to say that it takes a while.
    Words,
    /// The film in Start begins, or ends.
    Roll,
    /// The part of a film that was chosen goes round.
    Round,
    Patience,
    /// The next line of it is sung.
    Verse,
    /// Nobody has scrolled through the words for a while.
    Return,
    Rescan,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    /// Write down what the bar looks like, for the next start.
    Keep,
    /// Icons of the notification area that were only there the last time.
    Strays,
    Restyle,
    Display,
    Trim,
    Renew,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
    /// The Start menu of Windows is there although the key is ours.
    Start,
    /// Has a program done something about the click on its message?
    Answer,
    /// The bar has waited long enough and comes, whatever Explorer does.
    Enter,
    /// Paint the icons that have arrived.
    Icons,
    /// The picture of the bar before this one can go.
    LetGo,
    /// Is it time to ask whether to go on where somebody left off?
    Consider,
    /// The next part of a question joins it, and it has been there for long enough.
    Steps,
    Offered,
    /// Windows went: did their programs crash?
    Lost,
    /// The program itself crashed the last time, and it may be asked about that.
    Report,
    /// Whoever only tries it may be asked whether to install it.
    Install,
    /// Ask for what cannot be seen of a window, and write down what is open.
    Titles,
    Keepsake,
    /// The screens are what they are now, so windows find their places again.
    Home,
    /// Windows are being put back, and how it went has been read.
    Putting,
    Told,
    /// What was done to a workspace cannot be taken back any more.
    Undone,
    /// Nor who was muted.
    Unmuted,
    /// The time of a finished download is up, and their list opens or closes.
    Arrivals,
    Fan,
    /// The butter of a running download is at another whole number, sets out again, or is there.
    Glide,
    /// A pin of Start in the hand: see `pins.rs`.
    PinStays,
    PinOpens,
    PinRolls,
    PinLands,
}
/// What the first picture is still waiting for, see `let_in`.
#[derive(Clone, Copy, Default)]
pub struct Coming {
    /// The taskbar of Windows is gone.
    gone: bool,
    /// Explorer has done its work, and windows have found their size.
    settled: bool,
    /// Whether a song is playing, so that nothing has to make room for it later.
    known: bool,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// Every so many seconds light passes along the timeline in the bar. Between two of these the compositor rests.
const SHINE: u32 = 8;
/// The names of the apps that share a program with others, for `tasks::match_window`.
fn shared(apps: &[os::apps::App]) -> Vec<&str> {
    apps.iter().map(|a| if a.shared { a.name.as_str() } else { "" }).collect()
}
/// How often painting is tried again after it failed, with twice the time in between each time: a minute in all. After that it
/// waits for something that has everything painted.
const PAINT_AGAIN: u32 = 8;
/// Memory is given back once this many pixels were painted since the last time: some hundred clocks, or a few pages.
const PAINTED: u64 = 3_000_000;
/// And everything is painted on another device after so many: a dozen panels.
const RENEWED: u64 = 10_000_000;
/// How many bytes of covers, previews and other large pictures are kept. With nothing open it is half of that.
const PICTURES: usize = 24 << 20;
/// When to paint everything again, in milliseconds, if anything `failed`. `whole`: everything was to be painted, so if nothing
/// failed all is well. Otherwise the one that failed may only not have been asked.
fn paint_again(unpainted: &mut u32, failed: bool, whole: bool) -> Option<u64> {
    if !failed {
        if whole {
            *unpainted = 0;
        }
        return None;
    }
    (*unpainted < PAINT_AGAIN).then(|| {
        *unpainted += 1;
        250 << (*unpainted - 1)
    })
}
/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
use crate::codes::CODE;
/// How often to look for a new version, in milliseconds.
pub const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
    pub habits: bool,
    pub folders: bool,
    pub emoji: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

#[derive(Default)]
pub struct Calling {
    windows: Vec<isize>,
    /// Which preview this is, for answers that come late.
    turn: u64,
    /// While this is there it is looked at.
    pub ask: Option<Sender<os::discord::Set>>,
    /// While its widget is in the bar its calls are followed; what that was told last.
    pub bar: Option<calls::Attending>,
    /// And who is in them. Begins with the first question.
    pub company: Option<os::company::Company>,
    /// What that was told last.
    pub wanted: os::company::Want,
    /// The sound of the call there is, for which program, and whether anybody looks at the levels.
    pub line: Option<(String, os::line::Line, bool)>,
    /// When a device was chosen for it, as long as its list is open for that.
    pub chose: Option<Instant>,
    /// What Discord was told to use for this call, and whether it was seen to that this outlasts a restart of the bar.
    pub held: smooth_core::company::Held,
    pub looked: bool,
    pub start: Option<Instant>,
    told: (Vec<calls::Window>, bool),
}
pub struct Services {
    pub audio: Sender<audio::Cmd>,
    /// Begins with the first question.
    pub trumpet: Option<Sender<os::trumpet::Ask>>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub links: Sender<os::links::Cmd>,
    pub devices: Sender<devices::Cmd>,
    pub mail: HashMap<String, os::mail::Watch>,
    /// Begins with the first question.
    pub spotify: Option<os::spotify::Spotify>,
    /// The line to our extension in the browser, if somebody has switched that on.
    pub tube: Option<crate::tube::Line>,
    /// Begins with the first question.
    pub lyrics: Option<crate::lyrics::Finder>,
    /// While something needs them.
    pub notes: Option<Sender<notify::Cmd>>,
    /// While it is on a bar.
    pub keyboard: Option<Sender<os::keyboard::Ask>>,
    pub light: Sender<power::Cmd>,
    pub power: Sender<power::Pick>,
    pub stats: Sender<Work>,
    pub clips: Sender<jobs::Copying>,
    pub loader: Loader,
    pub agents: jobs::Threads,
}
impl Run {
    /// What people are told by their programs is nothing for a test.
    fn reads_notes(&self, c: &Config) -> bool {
        !self.hands_off && c.reads_notifications()
    }
}
impl Services {
    pub fn notes(&self, c: notify::Cmd) {
        if let Some(to) = &self.notes {
            let _ = to.send(c);
        }
    }
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Somebody closed it, and the taskbar of Windows is back.
    Closed,
    /// Another copy follows at once.
    Relieved,
}
/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// How the bar comes.
    pub show: Show,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
    /// The copy whose place it takes.
    pub elder: Option<crate::heir::Elder>,
    /// Nothing of this program has ever run here.
    pub first: bool,
    /// Before anything else, see `asking.rs`.
    pub asks: Option<smooth_core::asking::Question>,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub speech: crate::dictation::Speech,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub screens: Screens,
    /// The window of the settings, when it is open. What is in it is with the screens.
    pub own: Option<Own>,
    pub shown: Shown,
    pub dirty: u32,
    /// What changed for the screen where something is in the hand, and what the others will hear of once it is let go.
    pub near: u32,
    /// What is painted again where it lies: nothing gets another size or another place from it.
    pub again: u32,
    owed: u32,
    /// The last step of the pointer waits for the next picture, if there was one for this picture already.
    beat: Option<os::beat::Beat>,
    pub beating: bool,
    ahead: Option<(isize, i32, i32)>,
    pub timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    pub lister: wins::Lister,
    /// Has them listed without waiting for it, and how many times the interface has looked itself.
    pub list: Sender<u64>,
    looked: u64,
    pub walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    /// The app whose message was clicked, and the window that was in front then.
    pub unanswered: Option<(String, isize)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Which of the covers in the bar it tells about.
    pub offers: smooth_core::controls::Pointed<Over>,
    /// What the widget under the pointer consisted of: how it is called, and how many places it has.
    was_there: (String, usize),
    /// What stood beside the clock when it was looked at last.
    told: Vec<Thing>,
    /// A song that is only heard on the way to another one.
    between: Option<Option<media::Track>>,
    /// What the player said last, word for word, and which sites play.
    pub heard: Option<media::Track>,
    pub pages: smooth_core::sites::Sites,
    /// Seconds since light last passed along the timeline.
    dull: u32,
    /// The widget the left button is down on, on which screen, and where.
    pub pressing: Option<(isize, Island, f32)>,
    /// The widget in the hand is over this one, and will soon be offered to join it.
    pub pair: Option<(Island, Island)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// The windows Alt+Tab was told to close, when the last time was and how, and how often something was chosen there.
    pub parting: Vec<crate::parting::Parting>,
    pub closed_at: Option<Instant>,
    pub closed_how: Option<crate::parting::How>,
    pub choices: u32,
    /// When the pictures began to glide to other places.
    pub glided: Option<Instant>,
    /// Who had made each of the windows when they were listed.
    pub makers: HashMap<isize, wins::Whose>,
    /// How far the wheel was pushed to the side, when last, and whether that was enough for a step.
    pub pushed: (i32, Instant, bool),
    /// The volume of an app that was clicked last, when, and where.
    pub tapped: Option<(Slide, Instant, f32)>,
    /// What the keyboard was on when it opened a menu of the mixer.
    pub led: Option<((isize, Slot, Place), What)>,
    /// The wheel over the music, the clock and the signs: the volume of everything.
    pub turning: smooth_core::mixer::Turning,
    /// What the wheel has turned over the windows of Alt+Tab, short of a whole notch.
    pub notches: i32,
    /// The app whose volume is turned, if one is.
    pub loud: crate::loud::Turned,
    pub follow: crate::trumpet::Follow,
    /// How far each app was when it was looked at last.
    pub far_along: HashMap<String, smooth_core::progress::Load>,
    pub grab: crate::input::Grab,
    pub watch: crate::calendar::Watch,
    pub aim: crate::hungry::Aim,
    /// Somebody can see the timer.
    counting: bool,
    pub focus_tray: bool,
    /// The keyboard goes along the bar, with nothing open.
    pub walking: bool,
    /// The icon of the notification area that was told that the pointer rests on it.
    pub met: Option<smooth_platform::tray::Icon>,
    /// The windows of Alt+Tab stay without Alt, and have the keyboard.
    pub staying: bool,
    /// Which icons of the notification area can be seen, as it was last said: all, or these.
    pub tray_sight: Option<(bool, Vec<String>)>,
    /// And to what a step of the mail guide is about.
    pub focus_mail: bool,
    /// The keyboard was in a list that has folded up: it goes on from the arrow that opens it.
    pub focus_list: Option<&'static str>,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// The last key pressed what has the focus, so the letter it makes is not for the field.
    pub key_used: bool,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    pub active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// How long the pointer has to lie still for something to show, and where it lay last.
    pub rest: (u64, f32, f32),
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    pub game: bool,
    /// The program in front has the screen to itself: nothing can be drawn over it.
    exclusive: bool,
    pub visible: bool,
    /// Somebody has to sign in to Windows first.
    pub locked: bool,
    /// Which messages came meanwhile; see `missed.rs`.
    pub missed: Vec<u32>,
    pub balloons: Vec<crate::missed::Balloon>,
    pub codes: crate::codes::Codes,
    /// How often the computer was measured since the numbers came into view.
    looks: u32,
    /// The player whose sound moves the bars.
    /// The player the waves go by, and for a tab what tells its browser.
    listening: Option<(String, Option<u32>)>,
    /// The Discord whose preview is open.
    pub calling: Calling,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    /// How often in a row not everything could be painted.
    unpainted: u32,
    /// What ended the program the last time, if somebody may still be asked about it.
    pub crash: Option<smooth_core::report::Crash>,
    /// How a page of a report is opened.
    pub browse: fn(String),
    /// Something has set out with nothing on it yet, and this is what was news then.
    behind: Option<u32>,
    /// This turn has already painted some of it.
    filled: bool,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    /// The windows of Alt+Tab came, went, or another one is chosen. That is painted by itself.
    pub switching: bool,
    /// When all of that was last made ready.
    pub readied: Option<Instant>,
    /// In which order windows were used.
    pub recent: smooth_core::switch::Recent,
    /// Win+D has put everything away, or is bringing it back.
    shuffle: crate::shuffle::Shuffle,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub shots: smooth_core::stash::ShotOffers,
    /// The screenshot that is being taken, and the last one.
    pub work: crate::shoot::Work,
    /// The Start menu of Windows; see `theirs`.
    pub theirs: crate::theirs::Theirs,
    /// What Windows shows the volume in, and whether the pill does it instead.
    bubble: (isize, smooth_core::bubble::Bubble),
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Who listens to the folder for downloads, and the pictures of those that are shown.
    pub downloads: Option<os::downloads::Watch>,
    pub arrival_faces: Vec<String>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    /// The bar as it was before a widget was taken hold of, for the Escape key.
    pub untouched: Option<smooth_core::config::Bar>,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    pub memory: Memory,
    pub tips: crate::tips::Tips,
    pub newer: crate::newer::Newer,
    /// While this is there Windows keeps the screen on.
    pub awake: Option<power::Awake>,
    pub keeper: crate::resume::Keeper,
    /// The copy before, until its bar is covered, and then until it may go.
    pub elder: Option<crate::heir::Elder>,
    pub leaving: Option<crate::heir::Elder>,
    /// Since when ours covers it.
    pub settled: Option<Instant>,
    /// The copy that takes over from this one.
    pub heir: Option<crate::heir::Heir>,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    /// The only screens there are, for checks far off the desktop.
    #[cfg(test)]
    pub pretend: Vec<util::Monitor>,
    pub quit: bool,
    pub end: End,
    /// Somebody who sees the bar has closed it, so it may say goodbye.
    bow: bool,
    /// Windows for the bar on screens that have none yet.
    ready: Vec<Windows>,
    /// How the bar comes on those.
    show: Show,
    /// Bars on their way out, and until when.
    going: Vec<(Instant, Overlay)>,
    /// Until the bar has come for the first time.
    pub coming: Option<Coming>,
    /// The very first opening, as long as it is going on.
    pub first: Option<crate::first::First>,
    /// Until when the colours are turning into others, and whether they have to once more after that.
    recolouring: Option<Instant>,
    owes_colours: bool,
    /// The ground of the welcome is being poured over, and the bars get their colours when the butter has reached them. What was
    /// news to them until then has to wait.
    pub pouring: Option<(Instant, u32)>,
    /// Widgets that have been put on the bar in the welcome, and from where.
    pub falls: Vec<(Island, Rect)>,
    /// Icons come in one after the other at the start, and are painted together until then.
    early: Instant,
    /// What took longest since the interface woke up, for whoever wants to know.
    slowest: (Duration, String),
    /// A sum over what was written down last about the bar.
    pub kept: crate::kept::Written,
    /// How much had been painted when memory was given back last.
    trimmed: u64,
    /// On how many screens a screen reader has been told about the bar.
    bars_heard: usize,
    /// And when all was painted on another device, and the next one.
    renewed: u64,
    begun: Option<Begun>,
}

/// How long the bar waits for Explorer before it comes anyway, and for what is on it where a bar has just been.
const AT_LAST: u64 = 1500;
const SHORTLY: u64 = 250;
/// Over the bar of the copy before nothing hurries: what is on this one has come by then, and nothing on it moves any more.
const AT_EASE: u64 = 700;
/// So long after the first picture everything of ours goes after the other programs.
const CALM: u64 = 4000;
/// The first picture waits so long for what may be playing. Longer than this nobody takes, unless Windows itself is starting.
const PATIENCE: Duration = Duration::from_millis(40);

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

fn power_source_changed(before: Option<power::Battery>, after: Option<power::Battery>) -> bool {
    before.map(|b| (b.plugged, b.saver)) != after.map(|b| (b.plugged, b.saver))
}

/// So long it takes in what comes before it does what is due and paints.
const AT_ONCE: Duration = Duration::from_millis(150);
impl App {
    pub fn new(run: Run) -> Result<App> {
        #[cfg(test)]
        assert!(run.trial && run.hands_off, "a test never takes over the desktop of somebody");
        #[cfg(test)]
        util::this_is_a_test();
        // Only in debug builds: whoever makes this thread wait for another process is written down.
        smooth_platform::asks::listen();
        // Whatever is not needed for the first picture begins once that is there.
        util::hold_threads(true);
        let begun = Gfx::begin();
        let _ = std::fs::create_dir_all(util::data_dir());
        let before = jobs::before();
        let cfg = crate::asking::fitted(Config::load(&file("config.toml")));
        let look = util::system_look();
        trace::mark("settings read");
        win::register()?;
        let host = win::host()?;
        if !run.trial {
            win::stand_for_neighbour();
            // Told by Windows or by our guard.
            smooth_platform::leaving::come_back(crate::guard::AGAIN);
        }
        util::watch_text_size(host);
        let (link, rx) = Link::new(host);
        if !run.trial {
            let left = link.post(|()| Msg::Leaving);
            smooth_platform::leaving::then(move || {
                smooth_platform::leaving::give_back(Duration::from_secs(3));
                left(());
            });
        }
        let mut st = State::new(cfg, look);
        #[cfg(test)]
        let pretend = far_away();
        #[cfg(test)]
        let all = pretend.clone();
        #[cfg(not(test))]
        let all = util::monitors();
        // The windows of the bar first, although there is nothing in them yet: Explorer keeps the space for them free while
        // the bar is being painted.
        let mut ready = vec![];
        (st.plugs, st.displays) = (plugs(&all), all.clone());
        st.packaged = smooth_platform::package::inside();
        st.asked = run.asks.map(crate::asking::asked);
        for m in wanted(&st.cfg, &run, &st.plugs, all) {
            ready.push(Windows::new(&m)?);
        }
        trace::mark("empty windows made");
        let hears = link.post(|()| Msg::Room);
        room::hear(move || hears(()));
        let places = claim(&st, &run, &mut ready);
        let gfx = Gfx::with(begun)?;
        gfx.shared.set_family(&st.cfg.look.font);
        trace::mark("graphics devices");
        // It is there as a rule. If the disk is asleep the bar comes without.
        let soon = Duration::from_millis(150);
        crate::kept::put(&mut st, before.bar.recv_timeout(soon).unwrap_or_default());
        let (lister, open) = before.open.recv_timeout(soon).map_or((wins::Lister::default(), None), |(l, v)| (l, Some(v)));
        st.battery = power::battery();
        trace::mark("the last bar and open windows read");
        let to = Services {
            audio: audio::start(link.post(Msg::Sound), link.post(Msg::Heard), link.post(Msg::Peaks)),
            trumpet: None,
            media: media::start(link.post(Msg::Track), link.post(Msg::Players), st.cfg.music.only),
            net: net::start(link.post(Msg::Net)),
            links: os::links::start(link.post(Msg::Links)),
            devices: devices::start(link.post(Msg::Devices)),
            mail: HashMap::new(),
            spotify: None,
            tube: None,
            notes: run.reads_notes(&st.cfg).then(|| notify::start(link.post(Msg::Notes))),
            keyboard: None,
            lyrics: None,
            light: power::brightness(link.post(Msg::Screens)),
            power: power::schemes(link.post(Msg::Schemes)),
            stats: jobs::stats(&link),
            clips: jobs::clips(&link),
            loader: Loader::new(&link),
            agents: Default::default(),
        };
        os::privacy::watch(link.post(Msg::InUse));
        let list = jobs::windows(&link);
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            screens: Screens::default(),
            own: None,
            shown: Shown::default(),
            dirty: topic::ALL,
            near: 0,
            again: 0,
            owed: 0,
            beat: None,
            beating: false,
            ahead: None,
            timers: vec![],
            unsaved: Unsaved::default(),
            lister,
            list,
            looked: 0,
            walls: HashMap::new(),
            used_up: HashMap::new(),
            agents_at: None,
            unanswered: None,
            hover: None,
            offers: Default::default(),
            was_there: Default::default(),
            told: vec![],
            between: None,
            heard: None,
            pages: Default::default(),
            dull: 0,
            pressing: None,
            pair: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            parting: vec![],
            closed_at: None,
            glided: None,
            makers: HashMap::new(),
            closed_how: None,
            choices: 0,
            key_used: false,
            pushed: (0, Instant::now(), false),
            tapped: None,
            led: None,
            turning: Default::default(),
            notches: 0,
            loud: Default::default(),
            follow: Default::default(),
            far_along: Default::default(),
            grab: crate::input::Grab::None,
            watch: Default::default(),
            aim: Default::default(),
            counting: false,
            focus_tray: false,
            walking: false,
            met: None,
            staying: false,
            tray_sight: None,
            focus_mail: false,
            focus_list: None,
            focus: None,
            focus_name: String::new(),
            soft: false,
            speech: Default::default(),
            before: 0,
            passing: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            rest: (0, 0.0, 0.0),
            revealed: None,
            exclusive: false,
            game: false,
            visible: true,
            // Started or restarted behind the lock screen, nobody would say so.
            locked: !run.hands_off && win::locked_now(),
            missed: vec![],
            balloons: vec![],
            codes: Default::default(),
            looks: 0,
            listening: None,
            calling: Calling { start: Some(Instant::now()), ..Default::default() },
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            unpainted: 0,
            crash: None,
            browse: crate::report::browser,
            behind: None,
            filled: false,
            tray_click: None,
            starting: vec![],
            switching: false,
            readied: None,
            recent: Default::default(),
            shuffle: Default::default(),
            pasting: None,
            shots: Default::default(),
            work: Default::default(),
            theirs: Default::default(),
            bubble: Default::default(),
            sketch: None,
            taking: None,
            downloads: None,
            arrival_faces: vec![],
            reveal: false,
            untouched: None,
            apps_at: None,
            apps_again: vec![],
            memory: Memory::default(),
            tips: Default::default(),
            newer: Default::default(),
            pins_were: vec![],
            #[cfg(test)]
            pretend,
            quit: false,
            end: End::Closed,
            bow: false,
            ready,
            show: run.show,
            going: vec![],
            coming: Some(Coming::default()),
            first: None,
            recolouring: None,
            owes_colours: false,
            pouring: None,
            falls: vec![],
            early: Instant::now() + Duration::from_secs(3),
            slowest: Default::default(),
            kept: Default::default(),
            trimmed: 0,
            bars_heard: 0,
            renewed: 0,
            begun: None,
            awake: None,
            keeper: Default::default(),
            elder: run.elder,
            leaving: None,
            settled: None,
            heir: None,
        };
        let mut lists = before.lists.try_recv().ok();
        let late = lists.is_none();
        if let Some(l) = lists.take() {
            a.put_lists(l);
        }
        // What was left by writing that was cut short.
        util::thread("tidy", || smooth_core::store::tidy(&util::data_dir()));
        a.look();
        match open {
            Some(v) => a.sort_windows(v),
            None => a.windows(),
        }
        let asks = a.st.asked.is_some();
        let first = !asks && a.is_first();
        if first || asks {
            // Nothing is seen of it yet, on any screen.
            a.show = Show::Over;
        }
        a.build(false)?;
        trace::mark("the bar has its windows");
        // Something may be full screen, and what reaches the edge decides on the shape of the bar.
        a.look_around();
        // Then nothing has to make room for a song half a moment later.
        a.hear([|m| matches!(m, Msg::Track(_)), |m| matches!(m, Msg::Net(_)), |m| matches!(m, Msg::InUse(_))]);
        // The compositor sends it out from in here.
        let soon = a.settle();
        if asks {
            a.asks_first();
        } else if first {
            a.first_waits(places);
        } else {
            a.begin_to_come(places, None);
        }
        for _ in 0..2 {
            let now = Instant::now() + Duration::from_millis(2);
            a.wait(Some(soon.map_or(now, |t| t.min(now))));
        }
        trace::mark("the bar can be clicked");
        a.accept_drops();
        a.show = Show::Quiet;
        #[cfg(not(test))]
        util::stand_back();
        a.after(Tick::Calm, CALM);
        util::thread("environment", smooth_platform::environment::remember);
        util::hold_threads(false);
        if late {
            // Nobody has had the time to change any of it.
            if let Ok(l) = before.lists.recv() {
                a.put_lists(l);
                a.dirty = topic::ALL;
            }
        }
        a.tidy();
        a.take_over();
        trace::mark("the interface goes on");
        a.check_kept();
        a.sync_mail();
        a.name_muted();
        a.tube_switched();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        a.watch_downloads();
        // The list of all programs is the most work of all, and the pins of the last time are there already.
        a.after(Tick::Apps, if a.st.shortcuts.is_empty() { 0 } else { 1500 });
        a.wallpaper();
        a.power();
        for t in [Tick::Minute, Tick::Look] {
            a.after(t, 0);
        }
        a.look_at_keyboard();
        // One after the other: each of them asks something, and paints the bar when it knows.
        for (n, t) in [Tick::Limits, Tick::Agents, Tick::Weather, Tick::Calendars, Tick::Github].into_iter().enumerate() {
            a.after(t, 500 + 150 * n as u64);
        }
        _ = smooth_compose::pace::measure(&a.gfx.compositor);
        a.arrived();
        a.begin_resume();
        a.begin_report();
        if !run.trial && !run.hands_off {
            a.think_of_installing();
        }
        trace::mark("everything begun");
        if !first && !asks && !a.st.cfg.general.welcomed && (!run.hands_off || crate::first::played()) {
            a.after(Tick::Tour, 900);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// About `ms` from now, together with all else that comes again and again.
    fn on_beat(&mut self, t: Tick, ms: u64) {
        static BEGUN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let begun = *BEGUN.get_or_init(Instant::now);
        self.at(t, begun + Duration::from_millis(beat(begun.elapsed().as_millis() as u64, ms)));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        let mut woke = Instant::now();
        while !self.quit {
            let next = self.settle();
            if trace::on() && woke.elapsed() > Duration::from_millis(8) {
                let (time, what) = &self.slowest;
                trace::mark(&format!("  that kept the interface busy for {:.0} ms, {:.0} of them: {what}", woke.elapsed().as_secs_f64() * 1000.0, time.as_secs_f64() * 1000.0));
            }
            self.slowest = Default::default();
            woke = self.wait(next);
            self.turn();
        }
        // From here on what somebody has copied is on its way back, and by the end nobody sees that something is still being waited for. Whoever
        // follows or has asked for the end waits a little longer than this.
        smooth_platform::clipboard::lend::hurry();
        self.leave();
        smooth_platform::clipboard::lend::all_back(Duration::from_secs(if self.end == End::Relieved { 4 } else { 8 }));
    }
    /// Sleep until something happens, or until `next`. Returns when it woke up.
    pub fn wait(&mut self, next: Option<Instant>) -> Instant {
        // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
        // other way, however similar, leaves its changes lying around until something else happens.
        unsafe {
            let mut m = MSG::default();
            let mut woke = Instant::now();
            if next.is_none_or(|t| t > woke) {
                let ms = next.map_or(60_000, |t| t.saturating_duration_since(woke).as_millis().min(60_000) as u32 + 1);
                SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                if self.patient() {
                    // Whatever was changed has been sent already.
                    MsgWaitForMultipleObjectsEx(None, u32::MAX, QS_ALLINPUT & !QS_MOUSEMOVE, MWMO_INPUTAVAILABLE);
                }
                if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                    self.quit = true;
                }
                woke = Instant::now();
                // Without this the key that wakes us up types nothing.
                win::dispatch(&m, &mut || self.meanwhile());
            }
            // What is left stays in line, and the next time does not wait.
            while woke.elapsed() < AT_ONCE && PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    self.quit = true;
                }
                win::dispatch(&m, &mut || self.meanwhile());
            }
            woke
        }
    }
    /// Take in everything that has happened.
    pub fn turn(&mut self) {
        // Before anybody looks for something on it.
        self.filled = self.behind.is_some();
        self.fill_in();
        while let Some(e) = win::next() {
            let (since, what) = (Instant::now(), trace::on().then(|| format!("{e:?}")));
            self.event(e);
            self.took(since, || what.unwrap_or_default());
        }
        self.link.awake();
        let begun = Instant::now();
        while let Ok(m) = self.rx.try_recv() {
            let (since, what) = (Instant::now(), m.name());
            self.message(m);
            self.took(since, || what.unwrap_or("a message").into());
            if begun.elapsed() > AT_ONCE {
                // Whoever never stops talking holds up neither the clock nor what is painted. The rest comes next, in the same order.
                self.link.again();
                break;
            }
        }
        let now = Instant::now();
        let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
        for t in due {
            self.cancel(t);
            let since = Instant::now();
            self.tick(t);
            self.took(since, || format!("{t:?}"));
        }
    }
    fn took(&mut self, since: Instant, what: impl FnOnce() -> String) {
        if trace::on() && since.elapsed() > self.slowest.0 {
            self.slowest = (since.elapsed(), what());
        }
    }
    /// Wait until each of these has said something, but not for long.
    fn hear<const N: usize>(&mut self, who: [fn(&Msg) -> bool; N]) {
        let end = Instant::now() + PATIENCE;
        let mut silent = who.to_vec();
        while !silent.is_empty() {
            let Ok(m) = self.rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break };
            silent.retain(|is| !is(&m));
            self.message(m);
        }
        trace::mark("what goes on is known");
    }
    /// Go on for a while, as the main loop does.
    #[cfg(test)]
    pub fn run_for(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    win::dispatch(&m, &mut || self.meanwhile());
                }
            }
            self.meanwhile();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// The window of the settings is being moved or resized, and Windows does not come back before that is over.
    fn meanwhile(&mut self) {
        self.turn();
        self.settle();
    }

    /// The pointer has moved: at once for the first time in a while, and from then on once for every picture.
    fn follow(&mut self, h: isize, x: i32, y: i32) {
        if self.beating {
            self.ahead = Some((h, x, y));
            return;
        }
        self.ask_beat();
        self.moved(h, x, y);
    }
    /// Say when the next picture begins.
    pub fn ask_beat(&mut self) {
        if !std::mem::replace(&mut self.beating, true) {
            self.beat.get_or_insert_with(|| os::beat::Beat::new(self.link.post(|()| Msg::Beat))).ask();
        }
    }
    /// The pointer has moved again, and nothing comes of that before the next picture. Until then there is no need to hear
    /// of every single step it takes: Windows keeps the last one. A line that somebody draws goes through all of them.
    pub fn patient(&self) -> bool {
        self.beating && self.ahead.is_some() && self.dirty | self.near == 0 && !self.strokes()
    }
    /// Something is news. With a widget in the hand it is so there first: the other screens follow when it is let go.
    pub fn stir(&mut self, topics: u32) {
        if self.shown.hand.is_some() {
            self.near |= topics;
            self.owed |= topics;
        } else {
            self.dirty |= topics;
        }
    }
    /// The hand is empty again.
    pub fn empty_hand(&mut self) {
        self.shown.hand = None;
        self.dirty |= std::mem::take(&mut self.owed) | std::mem::take(&mut self.near);
    }

    /// Repaint what changed and find out when something happens next.
    pub fn settle(&mut self) -> Option<Instant> {
        if !std::mem::take(&mut self.filled) {
            self.fill_in();
        }
        self.keep_sounds();
        self.watch_tray();
        self.paint_switch();
        // Twice, if the pointer finds something else where it was.
        for _ in 0..2 {
            if self.first_holds() {
                break;
            }
            // It goes by what has a topic, and to look through all of it costs more than the step of a wave.
            if self.dirty | self.near != 0 {
                self.centre();
            }
            self.count();
            self.in_place();
            if self.dirty | self.near == 0 {
                break;
            }
            self.aside();
            self.keep_controls();
            self.next_songs();
            self.words_now();
            let (dirty, near) = (std::mem::take(&mut self.dirty), std::mem::take(&mut self.near));
            let since = Instant::now();
            if let Some((_, news)) = &mut self.pouring {
                *news |= dirty | near;
                for s in self.screens.iter_mut().filter(|s| s.m.id == self.st.main) {
                    if s.pours_over(&self.st, self.motion, dirty | near).is_err() {
                        self.dirty |= topic::VIEW;
                    }
                }
                break;
            }
            self.refresh(dirty, near);
            self.took(since, || format!("painting {dirty:#x}"));
            self.work.bar_is_there();
            trace::mark("painted");
            trace::change(|| {
                let widths = |s: &Overlay| s.bar.iter().map(|(i, s)| format!("{i:?} {:.0}", s.rect.w)).collect::<Vec<_>>().join(", ");
                format!("  the widgets have these widths: {}", self.screens.first().map_or(String::new(), widths))
            });
        }
        self.let_in();
        // The bar comes without being painted once more.
        let heard = self.screens.iter().filter(|s| s.heard()).count();
        if std::mem::replace(&mut self.bars_heard, heard) != heard {
            crate::uia::publish(self);
        }
        self.bubble_gives_way();
        self.packet_is_free();
        let now = Instant::now();
        let mut next = self.behind.map(|_| now);
        // One screen after the other: Windows takes a millisecond for each, and nobody clicks that soon.
        if let Some(s) = self.screens.iter_mut().find(|s| s.unmasked.is_some_and(|t| t <= now)) {
            s.mask(&self.st);
        }
        for s in self.screens.all_mut() {
            next = [next, s.unmasked].into_iter().flatten().min();
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    /// The sound is another one than `was`. Under a finger that happens with every picture of the screen, and mostly nothing
    /// but the volume is new.
    pub fn sounds(&mut self, was: audio::Sound) {
        let now = &self.st.sound;
        let wide = |s: &audio::Sound| crate::views::bar::percent(s.volume) == crate::views::bar::percent(1.0);
        // Two digits are as wide as two others, so no widget gets another place.
        let stays = wide(&was) == wide(now) && audio::Sound { volume: now.volume, ..was } == *now;
        if stays {
            self.again |= topic::SOUND;
        } else {
            self.dirty |= topic::SOUND;
        }
    }
    /// A single picture is another one. The rest of the bar has nothing to do with it.
    fn in_place(&mut self) {
        let again = std::mem::take(&mut self.again);
        if self.dirty != 0 {
            self.dirty |= again;
        } else if again != 0 && self.screens.iter_mut().any(|s| s.again(&self.st, self.motion, again).is_err()) {
            self.dirty = topic::ALL;
        }
    }

    /// A timer somebody can see again is right from the first moment on, and only then it needs every second.
    fn count(&mut self) {
        let on = self.st.timer.is_some() && self.visible && !self.game && self.screens.iter().any(|s| s.counts());
        if std::mem::replace(&mut self.counting, on) != on {
            self.cancel(Tick::Second);
            self.dirty |= topic::POSITION;
        }
    }
    /// Whoever has the panel of the notifications open sees what waits there.
    fn centre(&mut self) {
        let on = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Notes);
        let news = self.st.notes.iter().any(|n| !self.st.seen.contains(&n.id));
        if on && news && self.st.cfg.home.notifications {
            self.st.seen.extend(self.st.notes.iter().map(|n| n.id));
            self.dirty |= topic::NOTES;
        }
        // What has just begun is said once, to those who cannot see it come.
        let now = self.st.chips(self.st.monitor);
        let was = std::mem::replace(&mut self.told, now.clone());
        for t in now.into_iter().filter(|t| !was.contains(t) && matches!(t, Thing::Code | Thing::Event)) {
            if let Some((label, detail, _)) = crate::views::bar::says(&self.st, t) {
                crate::uia::announce(self, &format!("{label}, {detail}"));
            }
        }
    }
    /// `near`: what is news only where something is in the hand.
    fn refresh(&mut self, dirty: u32, near: u32) {
        if self.st.toolbox.hears.is_some() && !matches!(self.settings_page(), Some(Page::Keys | Page::Bar)) {
            // Whoever goes away does not choose a key any more.
            self.choose_key(None);
        }
        let (mut failed, mut whole) = (false, dirty == topic::ALL);
        if whole {
            self.gfx.forget();
        }
        for s in &mut self.screens {
            let news = if self.shown.hand == Some(s.m.id) { dirty | near } else { dirty };
            // Numbers are nothing to a screen that shows none of them.
            let numbers = MEASURED.iter().fold(topic::STATS, |all, m| all | m.1);
            let row = self.st.row_on(s.m.id);
            if news & !numbers == 0 && !MEASURED.iter().any(|m| row.has(m.0)) && self.shown.panel.as_ref().is_none_or(|p| p.monitor != s.m.id) {
                continue;
            }
            if news == topic::POSITION {
                failed |= s.second(&self.st, self.motion, &self.shown).is_err();
            } else if news != 0 {
                failed |= s.set_out(&self.st, self.motion, &self.shown, news).is_err();
            }
        }
        for (i, from) in std::mem::take(&mut self.falls) {
            for s in self.screens.iter_mut().filter(|s| s.m.id == self.st.main) {
                failed |= s.drops(&self.st, self.motion, i, from).is_err();
            }
        }
        failed |= dirty != 0 && self.paint_window(dirty).is_err();
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            report::slip("the graphics device was lost", None);
            for s in &mut self.screens {
                s.recover_thumbs();
            }
            self.restyle();
            // Not in the middle of this.
            self.link.send(Msg::Then(Box::new(|a: &mut App| a.give_up_shots())));
            (failed, whole) = (false, true);
            for s in &mut self.screens {
                failed |= s.refresh(&self.st, self.motion, &self.shown, topic::ALL).is_err();
            }
            failed |= self.paint_window(topic::ALL).is_err();
        }
        if failed {
            report::slip("something could not be painted", None);
        }
        // What has changed is forgotten by now, so everything starts over.
        if let Some(ms) = paint_again(&mut self.unpainted, failed, whole) {
            self.after(Tick::Restyle, ms);
        }
        // Whatever was news before this and has waited is done with it.
        let dirty = dirty | self.behind.take().unwrap_or(0);
        if self.screens.all_mut().any(|s| s.is_behind()) {
            self.behind = Some(dirty);
        } else {
            self.painted(dirty);
        }
    }
    /// Paint what is on a panel that has just set out. Nobody can see that for some 40 milliseconds, and until now its glass would
    /// have waited for it.
    fn fill_in(&mut self) {
        let Some(dirty) = self.behind.take() else { return };
        let since = Instant::now();
        let mut done = true;
        for s in self.screens.all_mut() {
            done &= s.fill_in(&self.st, self.motion).is_ok();
        }
        self.took(since, || "painting what has set out".into());
        if done {
            // What is left of it says nothing new.
            self.behind = self.screens.all_mut().any(|s| s.is_behind()).then_some(0);
            self.painted(dirty);
        } else {
            // This finds out what is wrong, and does all that is left then.
            self.dirty = topic::ALL;
        }
    }
    /// All of it is there, and `dirty` was news.
    fn painted(&mut self, dirty: u32) {
        if dirty != 0 {
            self.icon_targets();
        }
        self.look_at_shots();
        self.look_at_floats();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        self.fetch_icons();
        self.row_moved();
        self.check_focus();
        if tally::sums()[tally::What::Pixels as usize] - self.trimmed > PAINTED && !self.waiting(Tick::Trim) {
            self.after(Tick::Trim, 10_000);
        }
        if dirty != 0 {
            self.demand();
            crate::uia::publish(self);
        }
        self.first_painted();
        self.code_painted();
        self.point_again();
    }
    /// Ask for the icons that were missing.
    pub fn fetch_icons(&mut self) {
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                let window = self.st.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
                self.to.loader.load(k, window);
            }
        }
        self.fetch_emojis();
    }
    /// The windows of Alt+Tab, and nothing else: this goes from a key to the next picture of the screen. What waits for
    /// all of the bar shows them as well.
    fn paint_switch(&mut self) {
        if !std::mem::take(&mut self.switching) || self.dirty & topic::VIEW != 0 {
            return;
        }
        let at = self.shown.panel.as_ref().filter(|p| p.what == What::Switch).map(|p| p.monitor);
        let mut done = true;
        for s in &mut self.screens {
            done &= s.switch(&self.st, self.motion, at == Some(s.m.id), topic::VIEW).is_ok();
        }
        if !done {
            self.dirty = topic::ALL;
            return;
        }
        self.show_cross();
        self.fetch_icons();
        self.check_focus();
        crate::uia::publish(self);
    }

    /// Nothing is in the middle of something, and nobody would see a few milliseconds go by. The window of the settings may well
    /// be there: some leave it open for days, behind others or put away.
    fn at_rest(&self) -> bool {
        let busy = !self.work.is_empty() || self.shown.menu.is_some() || self.shown.hand.is_some() || !matches!(self.grab, crate::input::Grab::None) || self.st.arranging.is_some();
        let still = if self.in_window() { 3 } else { 1 };
        !busy && self.coming.is_none() && (self.run.hands_off || util::idle_seconds() >= still)
    }
    /// Let go of all that is only kept to be faster the next time.
    pub fn give_back(&mut self) {
        self.screens.iter_mut().for_each(|s| s.forget_row());
        self.thin_out();
        self.st.thin_pictures(PICTURES / 2);
        self.gfx.trim();
        util::give_back();
        let painted = tally::sums()[tally::What::Pixels as usize];
        if std::mem::replace(&mut self.trimmed, painted) != painted {
            // The compositor may still have held on to some of it. What it has let go by then goes the second time.
            self.after(Tick::Trim, 4000);
        }
        if self.trimmed - self.renewed > RENEWED && !self.waiting(Tick::Renew) {
            self.after(Tick::Renew, 15_000);
        }
    }

    /// Paint all there is on another device, see `Gfx::renew`: once enough was painted, and nobody is near. It takes some 50
    /// milliseconds on three screens. The device is made beside it, as it takes just as long.
    fn renew(&mut self) {
        if self.shown.panel.is_some() || self.hover.is_some() || self.game || !self.at_rest() {
            self.begun = None;
            return self.after(Tick::Renew, 10_000);
        }
        match self.begun.take() {
            Some(b) if b.is_ready() => self.go_on_with(b),
            b => {
                self.begun = b.or_else(|| Some(Gfx::begin()));
                self.after(Tick::Renew, 200);
            }
        }
    }

    pub fn go_on_with(&mut self, b: Begun) {
        // Laid out for a conversation that nobody has looked at for a while.
        self.st.chat.let_go();
        if self.gfx.renew(b).is_ok() {
            self.restyle();
            self.window_renewed();
            // The one before is let go once the compositor has heard of all this.
            self.later(Tick::Trim, 1000);
        }
        self.renewed = tally::sums()[tally::What::Pixels as usize];
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        // What only a wide widget shows is forgotten with it.
        if !self.wide_on_show(Island::Memory) {
            self.st.memory.clear();
        }
        if !self.wide_on_show(Island::Disk) {
            self.st.disk.clear();
        }
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        let on_bar = MEASURED.iter().any(|i| self.in_sight(i.0));
        if let Some(ms) = measure_every(on_bar, widget.is_some_and(|i| measured(&i)), self.game, self.looks) {
            if !self.waiting(Tick::Stats) {
                if ms < BEAT {
                    self.after(Tick::Stats, ms);
                } else {
                    self.on_beat(Tick::Stats, ms);
                }
            }
        } else {
            self.cancel(Tick::Stats);
            self.looks = 0;
        }
        let mut calling = match &self.shown.panel {
            // Automatic checks leave the calls of the user alone.
            Some(p) if !self.run.hands_off => match &p.what {
                What::Windows(id) => self.st.discord_on(id, p.monitor),
                _ => vec![],
            },
            _ => vec![],
        };
        // Their order changes with every click on one of them.
        calling.sort_unstable();
        if calling != self.calling.windows {
            // What was seen the last time may no longer be true.
            self.st.discord = None;
            let turn = self.calling.turn + 1;
            let link = self.link.clone();
            let ask = (!calling.is_empty()).then(|| os::discord::watch(calling.clone(), std::sync::Arc::new(move |n| link.send(Msg::Discord(turn, n)))));
            (self.calling.windows, self.calling.turn, self.calling.ask) = (calling, turn, ask);
        }
        self.attend();
        self.time_arrivals();
        // The second hand: a running timer, or a song that is being looked at.
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        let talking = self.talking();
        if let Some(left) = running.filter(|_| self.counting || talking.is_none()) {
            // Just after the digits change. While nobody can see them, there is only the end to wait for.
            let ms = if self.counting { left.subsec_millis() as u64 } else { left.as_millis() as u64 };
            self.after(Tick::Second, ms + 2);
        } else if let Some(t) = talking {
            // Just after it says another second.
            self.after(Tick::Second, 1002 - t.subsec_millis() as u64);
        } else if self.showing_position() || self.showing_line() {
            self.after(Tick::Second, 1000);
        } else {
            self.cancel(Tick::Second);
        }
        self.next_wanted();
        self.words_wanted();
        self.chat_painted();
        // When does what is said beside the clock run out?
        let now = Instant::now();
        let ends = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.st.code.as_ref().map(|c| c.until), self.st.arrivals.sign];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        // Also during a game: a screen that it covers shows no wave, and the others are still looked at.
        let dance = self.visible && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        let player = self.st.track.as_ref().filter(|_| dance).map(|t| (t.app.clone(), self.tab_browser(t)));
        if player != self.listening {
            self.listening = player.clone();
            if let Some((app, by)) = player {
                audio::listen(app, by, self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                let time = if self.motion.reduced { Duration::from_millis(1) } else { Duration::from_millis(250) };
                let _ = self.gfx.dance.to(&[0.0; 5], time);
            }
        }
    }

    /// Discord's calls, for as long as its widget is in the bar.
    fn attend(&mut self) {
        // Somebody pretends to be in one, to try what may not mind it. Never in a program that is published.
        if cfg!(debug_assertions) && std::env::var_os("SMOOTH_CALL").is_some() {
            self.st.call.get_or_insert_with(crate::views::bar::sample_call);
            return;
        }
        if !self.st.anywhere(Island::Discord) || self.run.hands_off {
            if self.calling.bar.take().is_some() {
                self.devices_back();
                self.st.call = None;
                self.dirty |= topic::PLAYERS;
            }
            return self.accompany();
        }
        let new = self.calling.bar.is_none();
        let bar = self.calling.bar.get_or_insert_with(|| calls::attend(self.link.post(Msg::Call)));
        let mut windows: Vec<_> = self.st.wins.iter().filter(|w| smooth_core::voice::is_client(&w.exe)).map(|w| calls::Window { hwnd: w.hwnd, exe: w.exe.clone(), minimized: w.minimized }).collect();
        // Their order changes with every click on one of them.
        windows.sort_unstable_by_key(|w| w.hwnd);
        let told = (windows, !self.visible || self.game);
        if new || told.0 != self.calling.told.0 {
            bar.send(calls::Cmd::Windows(told.0.clone()));
        }
        if new || told.1 != self.calling.told.1 {
            bar.send(calls::Cmd::Rest(told.1));
        }
        self.calling.told = told;
        self.accompany();
    }
    /// The bar is there and nobody plays a game in front of it.
    pub fn awake(&self) -> bool {
        self.visible && !self.game
    }
    fn showing_position(&self) -> bool {
        self.visible
            && !self.game
            && (self.panel() == Some(&What::Player) && (!self.st.mini || crate::views::sleeve::shown(&self.st)))
            && self.st.track.as_ref().is_some_and(|t| t.playing && t.duration > 0.0)
    }

    /// A timeline in the bar can be seen, and the song goes on.
    fn showing_line(&self) -> bool {
        let there = |s: &Overlay| self.st.controls_on(s.m.id).is_some() || s.shows(Island::Music) && crate::views::bar::is_wide(&self.st, s.ctx);
        self.visible && !self.game && self.st.track.as_ref().is_some_and(|t| t.playing && t.duration > 0.0) && self.screens.iter().any(there)
    }
    /// Move the timelines in the bar to where the song is. Nothing is painted.
    fn line(&mut self) {
        let Some(v) = self.st.track.as_ref().map(crate::views::bar::progress) else { return };
        self.dull += 1;
        let shine = self.dull >= SHINE && !self.motion.reduced;
        if shine {
            self.dull = 0;
        }
        for s in self.screens.iter_mut().filter(|s| s.shows(Island::Music)) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Music), |cx, s| {
                s.page.progress(cx, v)?;
                if shine {
                    s.page.shine()
                } else {
                    Ok(())
                }
            });
        }
        crate::uia::moved(self);
    }
    /// It stayed at a song that was only on the way.
    pub fn stayed(&mut self) {
        self.cancel(Tick::Between);
        if let Some(t) = self.between.take() {
            self.track(t);
        }
    }
    pub fn track(&mut self, t: Option<media::Track>) {
        let st = &mut self.st;
        st.heard_out = true;
        match t.as_ref().and_then(|t| t.cover.clone()) {
            Some(p) => {
                if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                }
            }
            None => st.cover = None,
        }
        let old = std::mem::replace(&mut st.track, t).map(|t| (t.app, t.title));
        self.dirty |= topic::MEDIA;
        self.note_source();
        self.song_changed(old);
        self.tube_fits();
        self.words_follow();
    }
    /// The controls of the music need the music, and the widget they are in.
    fn keep_controls(&mut self) {
        let Some(c) = &self.st.controls else { return };
        let grown = self.shown.panel.as_ref().is_some_and(|p| p.monitor == c.monitor && crate::overlay::grows_from(&self.st, c.monitor, &p.what) == Some(Island::Music));
        let there = self.screen(c.monitor).is_some_and(|s| s.shows(Island::Music));
        if self.st.track.is_none() || grown || !there || self.st.guest_on(c.monitor).is_some() {
            self.end_controls();
        }
    }
    pub fn end_controls(&mut self) {
        self.cancel(Tick::Controls);
        if self.st.controls.take().is_some() {
            self.dirty |= topic::PILL;
        }
    }
    /// The widget shows something else now than when the pointer came, or an app has gone and the others have moved up:
    /// see again what it is on.
    fn point_again(&mut self) {
        let Some((win, Slot::Bar(i @ (Island::Music | Island::Status | Island::System | Island::Apps)), _)) = self.hover else { return };
        let Some(n) = self.screens.iter().position(|s| s.input == win) else { return };
        let Some(spots) = self.screens[n].surface(Slot::Bar(i)).map(|s| &s.page.out.spots) else { return };
        let is = if i == Island::Apps {
            (spots.iter().filter_map(|s| s.drag.as_deref()).collect::<Vec<_>>().join("\n"), usize::MAX)
        } else if matches!(i, Island::Status | Island::System) {
            // Every place there has another number, and another place, once one of them comes or goes.
            (spots.iter().map(|s| format!("{:?}{}", s.chip, s.r.x as i32)).collect::<Vec<_>>().join(" "), usize::MAX - 1)
        } else {
            (spots.first().map_or(String::new(), |s| s.label.clone()), spots.len())
        };
        let news = std::mem::replace(&mut self.was_there, is.clone()) != is;
        if let (true, crate::input::Grab::None, Some((w, x, y))) = (news, &self.grab, self.pointer) {
            if w == win {
                self.hover = None;
                self.point(n, Some((x, y)));
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Minute => {
                let was_day = self.st.now.div_euclid(86_400);
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                if self.st.now.div_euclid(86_400) != was_day {
                    self.dirty |= topic::GITHUB;
                    if !self.st.cfg.feeds.github.is_empty() {
                        self.later(Tick::Github, 0);
                    }
                }
                self.power();
                self.screen_time();
                // One may have come back since they were read.
                self.limits();
                self.day_goes_on();
                keys::doubt(false);
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if let Some(timer) = self.st.timer.as_ref().filter(|t| t.paused.is_none()) {
                    if timer.left().is_zero() {
                        self.timer_done();
                    } else if self.counting {
                        self.dirty |= topic::POSITION;
                    }
                } else if self.showing_position() {
                    self.dirty |= topic::POSITION;
                }
                if self.talking().is_some() {
                    self.dirty |= topic::POSITION;
                }
                if self.showing_line() {
                    self.line();
                    // Nothing was painted, so nobody else asks for the next one.
                    self.after(Tick::Second, 1000);
                }
            }
            Tick::Stats => {
                self.looks = self.looks.saturating_add(1);
                let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(i)) => Some(*i),
                    _ => None,
                };
                let disk_bar = self.in_sight(Island::Disk);
                let ask = StatsAsk {
                    disks: widget == Some(Island::Disk) || disk_bar,
                    disk_activity: widget == Some(Island::Disk) || disk_bar && (self.st.cfg.bar.disk == DiskShows::Activity || self.wide_on_show(Island::Disk)),
                    top: self.hungry().map(|m| (m, self.st.top.list.iter().map(|r| r.program.exe.clone()).collect())),
                };
                let _ = self.to.stats.send(Work::Measure(ask));
            }
            Tick::Pill => {
                let now = Instant::now();
                // What is pointed at stays: it is being read, or about to be clicked.
                let held = self.st.on_chip;
                if let Some(t) = self.st.toast.as_mut().filter(|t| t.until <= now) {
                    match held {
                        Some(Thing::Message) => t.until = now + LINGER,
                        _ => self.st.toast = None,
                    }
                }
                if let Some(c) = self.st.code.as_mut().filter(|c| c.until <= now && (!c.copied || c.by_itself) && held == Some(Thing::Code)) {
                    c.until = now + LINGER;
                }
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Hold => self.held(),
            Tick::Consider => self.consider(),
            Tick::Steps => self.next_step(),
            Tick::Others => self.about_others(),
            Tick::Tour => self.tour_goes_on(),
            Tick::Answered => self.quit(),
            Tick::Shows => self.tour_plays(),
            Tick::Offered => self.still_offered(),
            Tick::Lost => self.look_at_lost(),
            Tick::Report => self.consider_report(),
            Tick::Install => self.consider_installing(),
            Tick::Titles => self.ask_what_is_open(),
            Tick::Keepsake => self.keep_arrangement(),
            Tick::Home => self.come_home(),
            Tick::Putting => self.put_on(),
            Tick::Told => self.told(),
            Tick::Undone => self.undone(),
            Tick::Unmuted => self.unmuted(),
            Tick::Missed => self.tell_missed(),
            Tick::Arrivals => self.sweep_arrivals(),
            Tick::Fan => self.fan_arrivals(),
            Tick::Glide => self.glides(false),
            Tick::PinStays => self.pin_stays(),
            Tick::PinOpens => self.pin_opens(),
            Tick::PinRolls => self.pin_rolls(),
            Tick::PinLands => self.landed(),
            Tick::Bell => self.ring(),
            Tick::Settled => self.settled(),
            Tick::Join => self.offer_to_join(),
            // The pointer may be resting on one of them; it is over only once nothing is held.
            Tick::Arrange if matches!(self.grab, crate::input::Grab::None) => self.end_arrange(true),
            Tick::Arrange => self.still_arranging(),
            Tick::Paste => self.go_on_pasting(),
            Tick::Awake => self.awake_over(),
            Tick::Shot(d) => self.shot_due(d),
            Tick::Level => self.level(),
            Tick::Finished => self.finished(),
            Tick::Windows => _ = self.list.send(self.looked),
            Tick::Enter => self.coming = self.coming.map(|_| Coming { gone: true, settled: true, known: true }),
            Tick::Icons => self.dirty |= topic::ICONS,
            Tick::LetGo if self.elder.is_some() => self.succeed(),
            Tick::LetGo => crate::hold::let_go(),
            Tick::Heir => self.look_after_heir(),
            Tick::Follow => self.succeeded(),
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Float => self.floats_rest(),
            Tick::FloatKey => self.float_key(),
            Tick::Programs => self.watch_programs(),
            Tick::Controls if !matches!(self.grab, crate::input::Grab::None) => self.after(Tick::Controls, 200),
            Tick::Controls => self.end_controls(),
            Tick::Loud => self.loud_over(),
            Tick::Tune => self.ask_tune(),
            Tick::Tab => self.tab_due(),
            Tick::Trumpet => self.trumpet_again(),
            Tick::Chosen => self.device_seen(),
            Tick::Between => self.stayed(),
            Tick::Look => {
                self.look_around();
                self.quiet_questions();
                // Explorer does not say so when a strip is gone.
                room::look();
                self.on_beat(Tick::Look, 2000);
            }
            Tick::Shuffled => self.shuffled(),
            Tick::Cover => taskbar::cover_again(),
            Tick::Voice => self.voice_due(),
            Tick::Strip => self.shell(4, 0),
            Tick::Tip => self.show_tip(),
            Tick::TipSeen => self.tip_seen(),
            Tick::Tips => self.tip_turns(),
            Tick::Offers => self.offers_due(),
            Tick::Unhover => {
                // The menu of a window lies on its picture. When it is gone the pointer has the say again.
                if self.soft && !self.window_menu() {
                    self.close(false);
                }
            }
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Flow => self.chat_step(),
            Tick::ChatCopied => self.chat_copied(),
            Tick::ChatEntered => self.entered(),
            Tick::ChatGone => self.forget_talk(),
            Tick::Hop => self.hop(),
            Tick::Left => {
                let now = Instant::now();
                self.going.retain(|g| g.0 > now);
                if let Some(next) = self.going.iter().map(|g| g.0).min() {
                    self.after(Tick::Left, (next - now).as_millis() as u64 + 1);
                }
            }
            Tick::Switcher => self.open_switcher(),
            Tick::Parting => self.partings(),
            Tick::Calm => util::step_up(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 && !crate::search::answered(&self.st, &q) {
                    jobs::files(&self.link, q);
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                } else {
                    // The answer to what was typed before may still be on its way.
                    jobs::TOWNS.next();
                }
            }
            Tick::Queue => self.look_at_queue(),
            Tick::Words => self.look_for_words(),
            Tick::Patience => self.words_take_long(),
            Tick::Verse => self.sing(),
            Tick::Return => self.back_to_the_song(),
            Tick::Ahead => self.look_ahead(),
            Tick::Song => self.search_songs(),
            Tick::Said => {
                (self.st.music.word, self.st.web.word) = (None, None);
                self.dirty |= topic::SONGS;
            }
            Tick::Untied => self.tube_over(),
            Tick::Adding(d) => self.guide_due(d),
            Tick::Agree => self.tube_agreed(),
            Tick::Unanswered => self.tube_unanswered(),
            Tick::LowBattery => self.tell_low(),
            Tick::Rescan => {
                if self.panel() != Some(&What::Quick(Quick::Wifi)) {
                    return;
                }
                let _ = self.to.net.send(net::Cmd::Scan);
                self.after(Tick::Rescan, 10_000);
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.anywhere(Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off => {
                let now = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    self.to.agents.ask(&self.link);
                }
                self.on_beat(Tick::Agents, 2000);
            }
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if self.st.cfg.general.updates {
                    // Whoever is fetching one, or has one waiting, needs no other yet.
                    if !self.st.update.busy() {
                        crate::update::look(&self.link);
                    }
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Lure => self.lure(),
            Tick::Pour => self.first_goes_on(),
            Tick::Await => self.await_new_one(),
            Tick::Turn => self.next_page(),
            Tick::Perform => self.perform(),
            Tick::Bubble => self.bubble_goes_on(),
            Tick::Stale => self.news_are_old(),
            // What waits there is still wanted.
            Tick::Clean if self.st.update.busy() || self.st.update.stage == Stage::Held => self.after(Tick::Clean, 60_000),
            Tick::Clean => crate::update::clean(),
            Tick::Forget => self.forget_deleted(),
            Tick::Secrets => self.forget_secrets(),
            Tick::Cards => self.catch_up(),
            Tick::Post => self.post_settle(),
            Tick::Inbox => self.post_arrive(),
            Tick::Asked => self.post_asked(),
            Tick::Late => self.post_late(true),
            Tick::Taken => {
                self.st.post.taken_code = None;
                self.st.post.taken_way = None;
                self.dirty |= topic::VIEW;
            }
            // The disk may take its time, and somebody is looking.
            Tick::Save if self.shown.hand.is_some() => self.after(Tick::Save, 400),
            Tick::Save => self.save(),
            Tick::Keep => self.keep_bar(),
            Tick::Roll => self.roll(),
            Tick::Round => self.round(),
            Tick::Strays => self.drop_strays(),
            Tick::Restyle if self.owes_colours => self.recolour(),
            Tick::Restyle => self.restyle(),
            Tick::Display => {
                self.rebuild();
                self.rescue_window();
            }
            Tick::Trim => {
                // It takes a few milliseconds. Closing the panel asks for it again.
                if self.shown.panel.is_none() {
                    match self.at_rest() {
                        true => self.give_back(),
                        false => self.after(Tick::Trim, 2000),
                    }
                }
            }
            Tick::Renew => self.renew(),
            Tick::TrayClick => {
                self.tray_click = None;
                let ours = self.screens.iter().any(|s| s.input == wins::foreground());
                if !ours && !self.soft && self.tray_menu.is_none() && self.panel().is_some_and(|p| matches!(p, What::Quick(_))) {
                    self.close(false);
                }
            }
            Tick::TrayMenu => self.tray_foreground(true),
            Tick::Start => self.replace_start(),
            Tick::Answer => {
                if let Some((id, _)) = self.unanswered.take().filter(|u| u.1 == wins::foreground()) {
                    self.show(&id);
                }
            }
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        if let Ev::Move(h, x, y) = e {
            return self.follow(h, x, y);
        }
        if matches!(e, Ev::Press(..) | Ev::Key(_)) {
            // Somebody wants something, and may be about to start a program.
            util::step_up();
        }
        // Whatever happens now happens where the pointer is.
        if let Some((h, x, y)) = self.ahead.take() {
            self.moved(h, x, y);
        }
        match e {
            Ev::Active(h, on) if self.screens.is_own(h) => {
                if on {
                    self.enter_window();
                    self.look_at_starts();
                } else {
                    self.choose_key(None);
                    self.leave_window();
                }
                // Windows tells us about the windows of others only.
                self.after(Tick::Windows, 40);
            }
            Ev::Placed(h) if self.screens.is_own(h) => self.placed(),
            Ev::Close(h) if self.screens.is_own(h) => self.close_window(),
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // The first click on an icon may bring its program forward; the second one still needs the icon.
                if !on && self.tray_click.is_some() {
                    return;
                }
                if !on {
                    self.fold_tools(false);
                    self.shot_left(h);
                    self.end_arrange(false);
                    self.leave_bar(false);
                    if self.staying {
                        self.end_switch(false);
                    }
                }
                // Clicking anywhere else closes what is open. If it is on another screen, the keyboard has only gone there.
                let here = |p: &Option<Panel>| p.as_ref().is_some_and(|p| self.screen(p.monitor).is_none_or(|s| s.input == h));
                // What is in the middle of the screen is a window of its own, and stays next to the others.
                if !on && !self.soft && here(&self.shown.panel) && !self.panel().is_some_and(in_the_middle) && !self.guide_waits() && !self.guide_open() {
                    self.close(false);
                } else if !on {
                    if here(&self.shown.menu) {
                        self.close_menu();
                    }
                    if matches!(self.panel(), Some(What::Settings(_) | What::Welcome(_) | What::Mail)) {
                        // What is typed now goes elsewhere.
                        self.set_field(None);
                    }
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                self.whats_copied(|a, list| {
                    if list {
                        let _ = a.to.clips.send(jobs::Copying::Look);
                    }
                });
            }
            Ev::Settings(what) => {
                trace::late(&format!("  heard WM_SETTINGCHANGE {what:#x}"));
                // SPI_SETWORKAREA: each of our windows hears that a dozen times when a strip finds its place, and nothing looks
                // different for it.
                if what == 0x2f {
                    room::look();
                    self.room_moved();
                    return self.after(Tick::Display, 400);
                }
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                self.look_at_keyboard();
                let look = util::system_look();
                if look != self.st.look {
                    let size = self.st.size();
                    self.st.look = look;
                    self.recolour();
                    self.wallpaper();
                    if self.st.size() != size {
                        self.grow(size);
                    }
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => {
                trace::late("  heard that a screen has changed");
                self.screens_moved();
                self.drop_shots();
                self.floats_on_screens();
                _ = smooth_compose::pace::again(&self.gfx.compositor);
                room::again();
                self.look_at_screens(400);
            }
            Ev::Time => {
                self.st.clock_set += 1;
                self.st.place = crate::state::place();
                self.after(Tick::Minute, 0);
                self.after(Tick::Bell, 0);
            }
            Ev::Away => self.nobody_here(),
            Ev::Resumed => {
                self.drop_shots();
                self.st.clock_set += 1;
                self.after(Tick::Bell, 0);
                self.after(Tick::Secrets, 0);
                trace::late("  the computer has woken up");
                keys::doubt(true);
                self.screens_moved();
                // Each goes on where it was, so a code that came meanwhile is not missed.
                self.to.mail.retain(|user, w| self.st.mail.get(user).is_some_and(crate::post::needs_somebody) || w.renew());
                self.sync_mail();
                self.look_at_screens(800);
                room::again();
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
                self.power();
                self.refresh_power();
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                self.look_at_keyboard();
                if on {
                    // Not every screen says how it came back.
                    self.screens_moved();
                    self.look_at_screens(800);
                    self.probe_mail();
                    self.missed_soon();
                } else {
                    self.end_arrange(false);
                    self.nobody_here();
                }
                self.dirty |= topic::CLOCK;
            }
            Ev::Locked(on) => {
                self.locked = on;
                if on {
                    self.float_key();
                    self.nobody_here();
                } else {
                    keys::doubt(true);
                    self.missed_soon();
                }
                self.dirty |= topic::PLACES;
                self.quiet_questions();
            }
            Ev::Power => {
                if self.power() {
                    self.refresh_power();
                }
            }
            // Explorer says so several times, to each of our windows, while windows find their new size.
            Ev::Strip(full) => self.after(if full { Tick::Strip } else { Tick::Windows }, 60),
            Ev::Plan => {
                let _ = self.to.power.send(power::Pick::Refresh);
            }
            Ev::Explorer => {
                // Our own tray host says so when it asks all programs for their icons, and all of our windows hear it. Whoever
                // took that for a new taskbar would give the room back and ask for it again, once for each of them.
                if !taskbar::is_new() {
                    trace::late("  heard TaskbarCreated: Explorer is the same, nothing to do");
                    if !self.run.trial {
                        self.after(Tick::Cover, 200);
                    }
                    room::again();
                    return;
                }
                trace::late("  heard TaskbarCreated: Explorer is a new one, all strips again");
                // A new taskbar knows nothing about the old one, nor about our strips.
                if !self.run.trial {
                    taskbar::cover_again();
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.after(Tick::Cover, 1500);
            }
            Ev::Ending => {
                self.stop_listening();
                self.save_shots();
                smooth_platform::clipboard::lend::all_back(Duration::from_millis(500));
                self.screen_time();
                self.save();
                self.keep_place();
                self.keep_the_end(true);
                // Windows waits for five seconds, and this is not all there is to do.
                self.shots_saved(Duration::from_millis(2500));
                crate::disk::finish_for_shutdown();
            }
            Ev::Call(Call::Quit) => self.close_for_good(),
            Ev::Call(Call::MakeWay) => self.make_way(),
            Ev::Follow(step, pid) => self.asked_to_follow(step, pid),
            Ev::Call(Call::Show) => self.open(What::Settings(Page::General), None, None),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn icon_targets(&self) {
        let enabled = !self.run.trial && self.st.cfg.general.replace_taskbar;
        win::minimize_to(
            self.host,
            self.st.wins.iter().filter_map(|window| {
                if !enabled {
                    return None;
                }
                let app = self.st.owner.get(&window.hwnd)?;
                let screen = self.screens.iter().find(|screen| screen.m.id == window.monitor).or_else(|| self.screens.first())?;
                let bar = screen.surface(Slot::Bar(Island::Apps))?;
                let sprite = bar.page.out.sprites.iter().find(|sprite| sprite.magnify && sprite.key == *app)?;
                let icon = sprite.r.offset(bar.rect.x, bar.rect.y);
                let bounds = smooth_core::tasks::icon_bounds(icon, screen.scale, (screen.m.x, screen.m.y))?;
                Some((window.hwnd, bounds))
            }),
        );
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        const LANGUAGE: u32 = 8;
        if code == LANGUAGE {
            return self.look_at_keyboard();
        }
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            let look = || self.st.wins.iter().map(|w| (w.hwnd, smooth_platform::places::on_top(w.hwnd))).collect();
            if self.shuffle.front(wins::is_desktop(wins::foreground()), Instant::now(), look) {
                self.later(Tick::Shuffled, crate::shuffle::SETTLED.as_millis() as u64);
            } else {
                self.in_front_again();
            }
        }
        self.after(Tick::Windows, 40);
    }
    fn in_front_again(&self) {
        // Nothing of ours goes above what has just taken the whole screen: a game may lose it again over that.
        let full = wins::fullscreen(wins::foreground());
        for s in self.screens.iter().filter(|s| full != Some(s.m.id)) {
            // A tray app's own popup must be free to appear over Quick settings.
            if !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                s.raise();
            }
        }
    }
    /// Win+D has done its work: what ended up on top by mistake comes down, and the bar goes back in front.
    fn shuffled(&mut self) {
        let (down, again) = self.shuffle.settled(Instant::now(), smooth_platform::places::on_top);
        if !down.is_empty() {
            let front = Some(wins::root_owner(wins::foreground())).filter(|h| self.st.wins.iter().any(|w| w.hwnd == *h));
            // Their programs have to answer, and one that is busy is not to hold up the bar.
            util::thread("come down", move || smooth_platform::places::come_down(&down, front));
        }
        self.in_front_again();
        if let Some(d) = again {
            self.later(Tick::Shuffled, d.as_millis() as u64 + 1);
        }
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let front = wins::foreground();
        let h = wins::root_owner(front);
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        // Some programs have a hidden main window, and only what it owns is in the list.
        // One that has a place there of its own was used, and not the one it belongs to.
        if !self.st.wins.iter().any(|w| w.hwnd == front) {
            self.recent.touch(h);
        }
        self.recent.touch(front);
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        // Time in the settings is no time in an app.
        self.used.0 = self.st.owner.get(&h).filter(|id| *id != SETTINGS).cloned().unwrap_or_default();
    }

    pub fn message(&mut self, m: Msg) {
        if let (Msg::Track(_), Some(c), None) = (&m, &mut self.coming, &self.elder) {
            c.known = true;
        }
        let m = if let Msg::Track(t) = m { Msg::Track(self.track_told(t)) } else { m };
        // Those that show a curve, which goes on while the number stays.
        let wide = if matches!(m, Msg::Stats(..)) { MEASURED.map(|i| self.wide_on_show(i.0)) } else { Default::default() };
        let there = if matches!(m, Msg::Stats(..)) { MEASURED.map(|i| self.in_sight(i.0)) } else { Default::default() };
        let panel = self.shown.panel.is_some();
        if let Some(name) = m.name().filter(|_| trace::on()) {
            trace::mark(&format!("  came: {name}"));
        }
        let st = &mut self.st;
        match m {
            Msg::Key(k) => {
                util::step_up();
                self.key(k)
            }
            Msg::Players(players) => {
                st.players = players;
                self.dirty |= topic::PLAYERS;
            }
            // It may have been on its way when the preview closed.
            Msg::Discord(turn, _) if turn != self.calling.turn || self.calling.ask.is_none() => {}
            Msg::Discord(_, os::discord::News::Says(s)) => {
                st.discord = Some(s);
                self.dirty |= topic::PLAYERS;
            }
            // It may have been on its way when the widget was taken off.
            Msg::Call(_) if self.calling.bar.is_none() => {}
            Msg::Call(calls::Tell::Call(c)) => {
                st.call = c;
                self.dirty |= topic::PLAYERS;
                if self.st.call.is_none() && self.panel() == Some(&What::Widget(Island::Discord)) {
                    self.close(true);
                }
            }
            // It may have been on its way when the call ended.
            Msg::Line(_) if self.calling.line.is_none() => {}
            Msg::Line(os::line::Tell::Sides(s)) => self.line_says(s),
            Msg::Line(os::line::Tell::Levels(l)) => {
                st.levels = l;
                for s in &mut self.screens {
                    let _ = s.hears(&self.st, self.motion);
                }
            }
            Msg::Line(os::line::Tell::Failed) => self.say(tr("Sound"), tr("That did not work")),
            Msg::Call(calls::Tell::Failed) => self.say("Discord", tr("That did not work")),
            Msg::Discord(_, os::discord::News::Failed) => self.say("Discord", tr("That did not work")),
            // Tests bring a song of their own, whatever really plays on this computer, and nothing else tells one measurement from another.
            Msg::Track(_) if self.run.hands_off => {}
            // Only the time is told more exactly now. Nothing but the words goes by that.
            Msg::Track(Some(t)) if st.track.as_ref().is_some_and(|o| o.same(&t) && !o.elsewhere(&t)) => {
                if let Some(o) = &mut st.track {
                    (o.position, o.at, o.rate) = (t.position, t.at, t.rate);
                }
                self.sing();
            }
            Msg::Lyrics(turn, found) => self.words_came(turn, found),
            Msg::Chat(n) => self.chat_news(n),
            Msg::Track(t) => {
                // Spotify gets to a song further down by skipping those before it. Nobody has to see that.
                if t.as_ref().is_some_and(|t| smooth_core::music::is_spotify(&t.app) && st.music.passing(&t.title)) {
                    self.between = Some(t);
                    self.after(Tick::Between, 1500);
                    return;
                }
                self.between = None;
                self.cancel(Tick::Between);
                self.track(t);
            }
            Msg::Resume(n) => self.resume_news(n),
            Msg::Then(then) => then(self),
            Msg::Beat => {
                self.beating = false;
                if let Some((h, x, y)) = self.ahead.take() {
                    self.follow(h, x, y);
                } else {
                    self.show_moving();
                }
            }
            Msg::Cleared(file, gone) => self.tour_cleared(file, gone),
            Msg::NotInstalled(why) => {
                self.st.installing = false;
                self.not_installed();
                self.say(tr("That did not work"), &why);
                self.dirty |= topic::VIEW;
            }
            Msg::Starts(r) => self.starts_now(r),
            Msg::Read(id, found) => self.picture_read(id, found),
            Msg::Dictation(n, t) => self.voice_heard(n, t),
            Msg::Landed(n, done) => self.voice_landed(n, done),
            Msg::Voice(n, s) => self.voice_step(n, s),
            Msg::VoiceFiles => self.voice_files(),
            Msg::Levels(v) => {
                let playing = st.track.as_ref().is_some_and(|t| t.playing);
                let Some(v) = active_levels(self.listening.is_some(), playing, v) else { return };
                let _ = self.gfx.dance.steps(&v, os::audio::LOOK);
            }
            Msg::Heard(h) => self.heard(h),
            Msg::Peaks(p) => self.peaks(p),
            Msg::Trumpet(e) => self.trumpet_said(e),
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_) | Slide::Music, ..));
                if !mine && st.sound != s {
                    let turned = st.sound.device == s.device && (st.sound.volume, st.sound.muted) != (s.volume, s.muted);
                    let was = std::mem::replace(&mut st.sound, s);
                    // Headphones can be connected for a while before they can be heard, and Windows only tells the sound of that.
                    if st.sound.devices != was.devices {
                        let _ = self.to.devices.send(devices::Cmd::Changed(false));
                    }
                    self.tune_list(&was);
                    self.sounds(was);
                    if turned && self.bubble.1.volume(Instant::now()) {
                        self.instead_of_bubble();
                    }
                }
            }
            Msg::Mail((id, event)) => {
                let Some(user) = self.to.mail.iter().find(|(_, watch)| watch.id == id).map(|w| w.0.clone()) else { return };
                match event {
                    os::mail::Event::State(status) => self.mail_status(&user, status),
                    os::mail::Event::Code(uid, digits, course) => {
                        self.st.post.found(&user, uid, Some(digits.clone()), None);
                        if self.st.cfg.alerts.codes {
                            let from = if self.st.several() { format!("{} ({})", tr("Mail"), self.st.box_name(&user)) } else { tr("Mail").into() };
                            let at = self.st.post.head(&user, uid).map_or(0, |h| h.at);
                            self.offer_code(digits, from, crate::codes::From::Mail(user, uid, at), course);
                        }
                    }
                    os::mail::Event::Pass(uid, pass, _) => {
                        self.st.post.led(&user, uid, Some(pass.clone()));
                        let head = self.st.post.head(&user, uid).filter(|h| h.kind != smooth_core::kinds::Kind::Junk).map(|h| (h.name.clone(), h.at));
                        if let Some((name, at)) = head.filter(|_| self.st.cfg.alerts.codes) {
                            self.offer_way(pass, name, user, uid, at);
                        }
                    }
                    os::mail::Event::News(a) => self.mail_news(&user, a),
                }
            }
            Msg::Exchanges(domain, found) => self.exchanges_found(&domain, found),
            Msg::Spotify(e) => self.spotify_says(e),
            Msg::Company(e) => self.company_says(e),
            Msg::Tube(e) => self.tube_says(e),
            Msg::Net(n) => {
                if st.net != n {
                    let other = n.online && (st.net.online, &st.net.name, st.net.wireless) != (true, &n.name, n.wireless);
                    st.net = n;
                    self.dirty |= topic::NET;
                    if other {
                        self.probe_mail();
                    }
                }
            }
            Msg::Links(e) => self.linked(e),
            Msg::Devices(mut v) => {
                // Under somebody's eyes a row stays where it is: what drops out only goes pale.
                if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Quick(Quick::Bluetooth)) {
                    crate::views::quick::keep_places(&st.devices, &mut v);
                }
                if st.devices != v {
                    st.devices = v;
                    self.dirty |= topic::NET;
                    self.tell_low();
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Schemes((mode, plans)) => {
                if (st.mode, &st.plans) != (mode, &plans) {
                    (st.mode, st.plans) = (mode, plans);
                    self.dirty |= topic::POWER;
                }
            }
            Msg::InUse(v) => {
                let was = st.watched();
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
                // A link is not there while somebody records the screen.
                if was != st.watched() && st.code.as_ref().is_some_and(|c| c.way.is_some()) {
                    self.dirty |= topic::PILL;
                }
            }
            // It may still be on its way when nobody wants to know any more.
            Msg::Keyboard(now) if self.to.keyboard.is_some() => self.typed_with(now),
            Msg::Keyboard(_) => {}
            Msg::Notes(e) => self.notes(e),
            // It is not where the message is, but closer to it than nothing.
            Msg::Unheard(app) => self.show(&app),
            Msg::Tray(e) => self.tray(e),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Foreground) => {
                self.snipping_came();
                self.tray_foreground(false);
                self.voice_front(wins::foreground());
                self.look_at_keyboard();
                self.replace_start();
                if self.game {
                    self.after(Tick::Windows, 40);
                }
            }
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            // While it was asked for the interface has looked itself, and knows better.
            Msg::List(turn, _) if turn != self.looked => {}
            Msg::List(_, v) => {
                self.sort_windows(v);
                self.look_around();
            }
            Msg::Poured(p) => self.first_begins(*p),
            Msg::Gone => self.coming = self.coming.map(|c| Coming { gone: true, ..c }),
            Msg::Settled => self.coming = self.coming.map(|c| Coming { gone: true, settled: true, ..c }),
            Msg::Windows(wins::Change::Language(h)) => self.windows_shows_language(h),
            Msg::Windows(wins::Change::Bubble(h)) => {
                self.bubble.0 = h;
                if self.bubble.1.window(Instant::now()) {
                    self.instead_of_bubble();
                }
            }
            Msg::Leaving => {
                trace::late("the package has to go");
                self.quit();
            }
            Msg::Room => {
                for s in &mut self.screens {
                    let _ = s.has_room(!room::lacks(s.show), self.motion);
                }
            }
            Msg::Windows(wins::Change::Taskbar) => {
                if self.coming.is_some() {
                    // Explorer puts it in front of everything, and there our ground has to be.
                    self.screens.iter().for_each(|s| [s.show, s.input].into_iter().for_each(win::raise));
                }
                if !self.run.trial {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                let [memory, _, disk, _] = wide;
                let says = |st: &State| MEASURED.map(|i| crate::views::bar::detail(st, i.0));
                let was = says(st);
                if memory && s.mem_total > 0 {
                    st.memory.push_back(s.mem_used as f32 / s.mem_total as f32);
                }
                if let Some(d) = s.disks.first().filter(|_| disk) {
                    st.disk.push_back(d.busy);
                }
                for h in [&mut st.memory, &mut st.disk] {
                    while h.len() > 60 {
                        h.pop_front();
                    }
                }
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                let first = st.stats.mem_total == 0;
                st.stats = s;
                // The same number again is no reason to paint anything.
                let mut news = if first || panel { topic::STATS } else { 0 };
                for (((((_, t), was), is), wide), there) in MEASURED.iter().zip(was).zip(says(st)).zip(wide).zip(there) {
                    // One that is not on the bar changes all day as well, and nobody has asked.
                    if first || wide || is != was && (panel || there) {
                        news |= t;
                    }
                }
                if self.shown.hand.is_some() {
                    self.owed |= news;
                } else {
                    self.dirty |= news;
                }
                if let Some((by_memory, list)) = top {
                    self.measured(by_memory, list);
                }
                if news == 0 {
                    // Nothing is painted, so nobody else asks for the next ones.
                    self.demand();
                }
            }
            Msg::Programs(n) => self.programs(n),
            Msg::CodeCopied(digits, true) => self.code_copied_by_itself(&digits),
            // Another program did not let go of the clipboard. A click is still there.
            Msg::CodeCopied(..) => {}
            Msg::Copied(c) => self.copied(c),
            Msg::TubeFiles(r) => self.tube_filed(r),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Download(n) => self.downloaded(n),
            Msg::Emoji(turn, d) => self.emoji_drawn(turn, d),
            Msg::Icon(k, p) if k.starts_with(crate::icons::ART) => self.art_came(&k, p),
            Msg::Icon(k, p) => {
                st.thin_pictures(PICTURES);
                if let (true, Some(p)) = (st.music.ahead.shows(&k) || st.web.ahead.shows(&k), &p) {
                    st.tints.insert(k.clone(), smooth_core::color::accent(&p.rgba()));
                }
                if crate::kept::same(st.icons.borrow().get(&k).and_then(|b| b.as_deref()), &p) {
                    return;
                }
                let person = k.starts_with(crate::icons::PERSON);
                // They may have gone while it was on its way.
                if person && !st.icons.borrow().contains_key(&k) {
                    return;
                }
                let picture = p.map(|p| Bitmap::new(p.w, p.h, p.bgra));
                picture.iter().for_each(|p| st.asked(p));
                st.icons.borrow_mut().insert(k, picture);
                if person {
                    self.dirty |= topic::PLAYERS;
                    return;
                }
                if Instant::now() < self.early {
                    self.after(Tick::Icons, 50);
                } else {
                    self.dirty |= topic::ICONS;
                }
                self.keep_soon();
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone = st.apps.iter().filter(|a| !v.iter().any(|b| b.id == a.id));
                // Before Windows knew a new app there was at best the icon of its window to be had. The first list
                // is no news, though: only what could not be found comes again.
                let first = st.apps.is_empty();
                let new = v.iter().filter(|a| !st.apps.iter().any(|b| b.id == a.id));
                let new = new.filter(|a| !first || matches!(st.icons.borrow().get(&a.id), Some(None)));
                let other: Vec<String> = gone.chain(new).map(|a| a.id.clone()).collect();
                if !other.is_empty() {
                    st.icons.borrow_mut().retain(|k, _| !other.contains(k));
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                self.mend_pins();
                self.sort_again();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::StartOfWindows(v) => self.brought_over(v),
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}{}{name}", tr("That did not work"), smooth_core::i18n::colon()), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    self.gone_from_folders(&id);
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.sort_again();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Settings(v) => {
                st.settings = v;
                self.refresh_search();
                self.dirty |= topic::SEARCH;
            }
            Msg::Jumps(app, all) => self.jumps(app, all),
            Msg::NotOpened(what) => self.say(tr("This could not be opened"), &what),
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Near(v) => {
                st.near = v;
                self.refresh_search();
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(found) => {
                if st.draft(Field::Search).trim() == found.query && st.files != found {
                    st.files = found;
                    self.refresh_search();
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Weather(turn, _) if !jobs::WEATHER.counts(turn) => {}
            Msg::Towns(turn, _) if !jobs::TOWNS.counts(turn) => {}
            Msg::Events(turn, ..) if !jobs::CALENDARS.counts(turn) => {}
            Msg::Github(turn, _) if !jobs::GITHUB.counts(turn) => {}
            Msg::Weather(_, w) => match w {
                Some(w) => {
                    (st.weather, st.weather_at) = (Some(w), util::now());
                    self.dirty |= topic::WEATHER;
                    self.keep_soon();
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(_, v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(_, v, names) => self.feeds_came(v, names),
            Msg::Github(_, v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.found.codex_since != found.codex_since {
                    // A new account's lower usage is not a reset of the previous plan.
                    self.used_up.retain(|(id, _, _), _| id != "codex");
                }
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                    self.keep_soon();
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(run, s) => self.fetched(run, s),
            Msg::Updated(r) => self.changed_over(r),
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                st.scene = st.scene.take().filter(|s| s.own.is_some());
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(smooth_core::color::BUTTER);
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    // With a colour of one's own the one of the picture changes nothing.
                    if glass || self.colours() != self.st.pal {
                        self.recolour();
                    }
                }
                self.dirty |= topic::WALL;
                if self.panel() == Some(&What::Start) {
                    self.scenery();
                }
            }
            Msg::Scene(screen, scene) => {
                // Start may be closed by now, or on another screen.
                if st.band_wallpaper() && self.shown.panel.as_ref().is_some_and(|p| p.what == What::Start && p.monitor == screen) {
                    st.scene = scene.map(|(p, ends)| crate::state::Scene { map: Bitmap::new(p.w, p.h, p.bgra), ends, monitor: screen, sharp: true, own: None });
                    self.dirty |= topic::WALL;
                }
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
            Msg::Back(w) => self.back_word(w),
            Msg::Certificate(found) => self.compare_certificate(found),
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        smooth_core::i18n::set_language(smooth_core::i18n::resolve(&cfg.general.language, sys.language));
        smooth_core::i18n::set_typed(&util::typed_languages());
        self.gfx.shared.set_locale(smooth_core::i18n::tag());
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !sys.animations,
        };
        self.st.pal = self.colours();
    }
    fn colours(&self) -> Palette {
        self.st.colours(&self.st.cfg.look)
    }
    /// Turns everything into the colours that are wanted now, on all screens at once. They are wanted again and again
    /// while somebody looks through the gallery; then one change ends before the next one begins.
    pub fn recolour(&mut self) {
        let now = Instant::now();
        self.cancel(Tick::Restyle);
        // Nothing is there yet that could change, or it is still on its way.
        if self.coming.is_some() {
            self.owes_colours = false;
            self.look();
            return self.restyle();
        }
        let laid = !self.motion.reduced && self.screens.iter().any(|s| s.is_laid());
        if laid && self.pouring.is_none_or(|(until, _)| now < until) && self.st.pal != self.colours() {
            self.look();
            let time = self.motion.frame(crate::overlay::reaches(&self.st));
            self.pouring = Some((now + time, self.pouring.map_or(0, |p| p.1)));
            self.owes_colours = true;
            self.dirty |= topic::VIEW;
            self.later(Tick::Shows, crate::tour::REHEARSES);
            return self.after(Tick::Restyle, time.as_millis() as u64);
        }
        let wait = self.recolouring.filter(|t| now < *t).map(|t| t - now);
        self.owes_colours = wait.is_some();
        if let Some(t) = wait {
            return self.after(Tick::Restyle, t.as_millis() as u64 + 1);
        }
        self.look();
        // Not longer than the butter needs along the bar.
        let time = if laid { self.motion.frame(220) } else { self.motion.turn() };
        self.dress(time);
        // It sets out when all is painted, and some time passes before that is seen.
        self.recolouring = Some(Instant::now() + time + Duration::from_millis(90));
        self.dirty |= topic::PLACES;
    }
    pub fn solid(&self) -> bool {
        !self.st.may_shine() || self.st.cfg.look.glass == Glass::Solid
    }
    pub fn wallpaper_glass(&self) -> bool {
        self.st.cfg.look.glass == Glass::Wallpaper || (self.st.cfg.look.glass == Glass::Live && !util::win11())
    }
    pub fn restyle(&mut self) {
        self.dress(Duration::ZERO);
        self.dirty = topic::ALL;
    }
    /// `time`: how long the change takes.
    fn dress(&mut self, time: Duration) {
        if let Some((_, news)) = self.pouring.take() {
            self.dirty |= news;
        }
        let solid = self.solid();
        let use_wall = self.wallpaper_glass();
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall, time);
        }
        self.dress_window(time);
    }
    pub fn wallpaper(&self) {
        let mut v: Vec<_> = if self.wallpaper_glass() { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        // The settings may be on a screen without a bar.
        if let Some((id, r)) = self.window_screen().filter(|w| !v.is_empty() && v.iter().all(|s| s.0 != w.0)) {
            v.push((id, r.x as i32, r.y as i32, r.w as i32, r.h as i32));
        }
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    /// What lies behind the time in Start, on the screen it opens on. The small picture there is of the wallpaper is good
    /// enough until the sharp one comes, and that is kept if it is not large.
    pub fn scenery(&mut self) {
        // Switched off, the picture is neither read nor kept.
        if self.st.cfg.search.band == Band::None {
            self.st.scene = None;
            return;
        }
        if self.st.cfg.look.start == Start::Band && self.st.wearing().is_some() {
            return self.own_scene();
        }
        self.wall_scene();
    }
    pub fn wall_scene(&mut self) {
        let monitor = self.st.monitor;
        if self.st.cfg.look.start != Start::Band || self.st.scene.as_ref().is_some_and(|s| s.sharp && s.own.is_none() && s.monitor == monitor) {
            return;
        }
        let main = self.screens.first().map(|s| s.m.id);
        self.st.scene = self
            .st
            .wallpaper
            .as_ref()
            .filter(|_| main == Some(monitor))
            .and_then(|w| Some(crate::state::Scene { map: w.clone(), ends: ends(&w.bgra, w.w as usize, w.h as usize)?, monitor, sharp: false, own: None }));
        if let Some(s) = self.screen(monitor) {
            jobs::scene(&self.link, monitor, (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2), crate::views::band::picture(s.scale));
        }
    }

    /// All screens, with a bar or without.
    pub fn displays(&self) -> Vec<util::Monitor> {
        #[cfg(test)]
        if !self.pretend.is_empty() {
            return self.pretend.clone();
        }
        util::monitors()
    }
    fn monitors(&self) -> Vec<util::Monitor> {
        let all = self.displays();
        wanted(&self.st.cfg, &self.run, &plugs(&all), all)
    }
    /// A bar on every screen that is to have one. Those that have it already keep it if `stays`.
    fn build(&mut self, stays: bool) -> Result<()> {
        win::minimize_to(self.host, std::iter::empty());
        let all = self.displays();
        (self.st.plugs, self.st.displays) = (plugs(&all), all);
        let mut old = std::mem::take(&mut *self.screens);
        if !stays {
            old.clear();
        }
        let mut ready = std::mem::take(&mut self.ready);
        let middle = |m: &util::Monitor| (m.x + m.w / 2, m.y + m.h / 2);
        let mut main = None;
        // A game that changes the resolution brings us here while it has the screen.
        let full = wins::fullscreen(wins::foreground());
        for m in self.monitors() {
            if let Some(i) = old.iter().position(|s| s.m == m) {
                self.screens.push(old.swap_remove(i));
                continue;
            }
            let w = match ready.iter().position(|w| w.of(&m)) {
                Some(i) => ready.swap_remove(i),
                None => Windows::new(&m)?,
            };
            let mut s = Overlay::new(&self.gfx, &self.st, w, full == Some(m.id), self.game && taken(full.as_slice(), m.id))?;
            let (from, at) = (*main.get_or_insert(middle(&m)), middle(&m));
            // From the main screen on to its neighbours.
            let far = (((at.0 - from.0) as f32).hypot((at.1 - from.1) as f32) / m.w.max(m.h) as f32).round().min(3.0);
            // As a rule it is as tall as that.
            let over = self.hides(&m);
            s.comes(self.show, over, self.motion.ripple(far));
            self.screens.push(s);
        }
        // Whoever is not wanted any more on a screen that is still there leaves as it does at the end.
        old.retain(|s| self.st.plugs.iter().any(|p| p.monitor == s.m.id));
        for mut s in old {
            let time = s.depart(&self.st, self.motion);
            if !time.is_zero() {
                self.going.push((Instant::now() + time, s));
                self.after(Tick::Left, time.as_millis() as u64);
            }
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        self.st.main = self.st.monitor;
        self.think_of_others();
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.restyle();
        // Both take a while to answer, and the panel that shows them should open complete.
        let _ = self.to.light.send(power::Cmd::Refresh);
        let _ = self.to.power.send(power::Pick::Refresh);
        Ok(())
    }
    /// How much of a taskbar the bar takes the place of on this screen, in pixels.
    fn hides(&self, m: &util::Monitor) -> f32 {
        if self.run.trial || !self.st.cfg.general.replace_taskbar {
            0.0
        } else {
            taskbar::height(m.id).map_or(48.0 * m.scale, |h| h as f32)
        }
    }
    /// It has been there unseen until now, and is to come like one that was only just made.
    pub fn comes_in_full(&mut self) {
        for n in 0..self.screens.len() {
            let over = self.hides(&self.screens[n].m);
            self.screens[n].comes(Show::Full, over, Duration::ZERO);
        }
    }
    /// Where Explorer is to make room for the bars, now that it may be asked.
    pub fn wants_room(&mut self) -> Vec<StripAt> {
        let st = &self.st;
        let on = reserves(&st.cfg, &self.run);
        self.screens.iter_mut().filter_map(|s| s.reserve(st, on)).collect()
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            // Windows may have pushed ours aside while the screen was gone for a moment.
            self.screens.iter_mut().for_each(|s| s.stand(&self.st));
            if self.gfx.recover() {
                self.begin_on_new_device();
            } else {
                for s in &mut self.screens {
                    s.check_thumbs();
                }
            }
            self.screens.iter().for_each(|s| s.settle());
            self.floats_on_screens();
            return;
        }
        self.begin_again(true);
        self.floats_on_screens();
        // The screens may still be waking up. Not if one of them cannot have a bar, or this would go on for ever.
        if self.screens.len() == self.monitors().len() {
            self.after(Tick::Display, 2000);
        }
    }
    /// Nothing that was painted is there any more.
    pub fn begin_on_new_device(&mut self) {
        self.give_up_shots();
        for s in &mut self.screens {
            s.recover_thumbs();
        }
        self.restyle();
    }
    pub fn start_over(&mut self) {
        let was = std::mem::replace(&mut self.show, Show::Rise);
        self.begin_again(false);
        self.floats_on_screens();
        self.show = was;
    }
    /// Windows says several times over that something has changed, so that has `ms` milliseconds to calm down. But a new
    /// screen does not have to wait that long for its bar: those on the others stay as they are.
    fn look_at_screens(&mut self, ms: u64) {
        let bare = self.monitors().iter().any(|m| !self.screens.iter().any(|s| s.m == *m));
        self.after(Tick::Display, if bare { ms.min(120) } else { ms });
    }
    /// Whoever sat here has gone, or cannot see the bar: nobody is listened to, and nothing they were at stays in sight.
    fn nobody_here(&mut self) {
        self.stop_listening();
        self.drop_shots();
        if matches!(self.grab, crate::input::Grab::Float) {
            win::capture(None);
            self.let_go();
        }
    }
    /// `stays`: what is right on a screen as it is stays there.
    fn begin_again(&mut self, stays: bool) {
        trace::late(if stays { "  the bars are looked at again" } else { "  the bars are made anew" });
        self.end_controls();
        self.end_arrange(false);
        // The card of the very first start is about just that, and stays where its screen does.
        let card = self.shown.panel.take().filter(|p| stays && matches!(p.what, What::Welcome(_) | What::Asked));
        (self.shown, self.switch_cursor) = (Shown::default(), None);
        // Nobody sees them any more. Letting go of Alt leads nowhere then, and another Tab begins again on a screen that is there.
        self.clear_switch();
        // The window of the settings stays.
        self.hover = self.hover.filter(|h| self.screens.is_own(h.0));
        self.pointer = self.pointer.filter(|p| self.screens.is_own(p.0));
        self.focus = self.focus.filter(|f| self.screens.is_own(f.0));
        self.grab = crate::input::Grab::None;
        self.st.sliding = None;
        self.gfx.recover();
        if self.build(stays).is_ok() {
            self.accept_drops();
            if self.failed >= GIVE_BACK {
                self.take_over();
            } else {
                self.reserve();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.shown.panel = card.filter(|p| self.screen(p.monitor).is_some());
        // Only now it is known which screens there are, and also if not all of them could be made.
        self.voice_moves();
        self.tour_may_come();
        self.wallpaper();
        self.look_around();
    }

    /// The first picture is with the compositor. From here on one thing follows the other: as soon as it is on the screens the
    /// taskbar of Windows goes, and only then is Explorer asked for the room for the bar.
    ///
    /// `melts`: something else covers the taskbar on the main screen, and it goes in this time everywhere.
    pub fn begin_to_come(&mut self, places: Vec<StripAt>, melts: Option<Duration>) {
        let full = self.run.show == Show::Full;
        let replaces = full && !self.run.trial && self.st.cfg.general.replace_taskbar;
        let under = if melts.is_some() { vec![] } else { self.screens.iter().filter(|s| s.covers()).map(|s| s.m.id).collect() };
        // The ground is there for sure by then.
        let time = melts.unwrap_or(self.motion.ground() + Duration::from_millis(60));
        let (a, b) = (self.link.clone(), self.link.clone());
        let go = move || {
            trace::mark("THE FIRST PICTURE IS ON ALL SCREENS");
            if replaces {
                taskbar::hide(under, time, move || a.send(Msg::Gone));
                taskbar::clear_old_strips();
            }
            room::reserve(places);
            room::then(move || {
                trace::mark("Explorer has done all it was asked for");
                b.send(Msg::Settled);
            });
        };
        match self.gfx.compositor.RequestCommitAsync() {
            Ok(done) => _ = done.when(|_| go()),
            Err(_) => go(),
        }
        if self.elder.is_some() {
            // Until then the one before takes the clicks.
            self.screens.iter().for_each(|s| win::visible(s.input, false));
        }
        self.after(
            Tick::Enter,
            if full {
                AT_LAST + melts.map_or(0, |m| m.as_millis() as u64)
            } else if self.elder.is_some() {
                AT_EASE
            } else {
                SHORTLY
            },
        );
    }
    /// The bar comes, on each screen as soon as nothing stands in its way there.
    fn let_in(&mut self) {
        let c = self.coming.unwrap_or(Coming { gone: true, settled: true, known: true });
        let full = self.run.show == Show::Full;
        for s in &mut self.screens {
            let ready = |w| c.known && (!full || if w == Waits::Unseen { c.gone } else { c.settled });
            if let Some(w) = s.waits().filter(|w| ready(*w)) {
                trace::mark(if w == Waits::Unseen { "  the bar comes" } else { "  what lies on the bar comes" });
                if self.elder.is_some() || self.run.first {
                    win::visible(s.input, true);
                }
                let _ = s.has_room(!full || !room::lacks(s.show), self.motion);
                let _ = s.enter(&self.st, self.motion);
            }
        }
        if self.coming.is_some() && c.settled && c.known {
            self.coming = None;
            self.cancel(Tick::Enter);
            if self.elder.is_some() && !self.st.cfg.general.welcomed {
                // Its welcome goes on where that of the copy before stands.
                self.after(Tick::Tour, 0);
            }
            if self.run.show == Show::Over {
                self.after(Tick::LetGo, self.motion.soft().as_millis() as u64 + 80);
            }
            self.take_over();
        }
    }

    /// Something other than the keys has changed the volume, and Windows is about to say so.
    fn instead_of_bubble(&mut self) {
        // Whoever leaves the volume keys to Windows wants its bubble, and in a game nothing of ours is in the way.
        if keys::VOLUME.load(Relaxed) && !self.game {
            wins::hide_bubble(self.bubble.0);
            self.volume_shown();
        }
    }
    pub fn take_keys(&self) {
        if self.st.asked.is_some() {
            // Nobody has allowed it yet.
            return keys::stop();
        }
        let g = &self.st.cfg.general;
        let on = !self.run.trial && !self.game;
        let win_only = !self.run.trial && self.game && g.win_key;
        keys::win_only(win_only);
        keys::WIN.store(on && g.win_key, Relaxed);
        // A program that has the screen to itself would have to give it up for ours, and ours could not even be seen.
        let alt_tab = !self.run.trial && !self.exclusive && g.alt_tab != AltTab::Windows;
        keys::ALT_TAB.store(alt_tab, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        keys::NOTES.store(on && self.st.cfg.home.notifications, Relaxed);
        let snips = on && takes_snips(&self.st.cfg, &self.st.plugs);
        keys::SNIPS.store(snips, Relaxed);
        let chat = if on { self.chat_letter() } else { 0 };
        keys::CHAT.store(chat, Relaxed);
        if win_only || alt_tab || snips || chat != 0 || keys::ESCAPE.load(Relaxed) || on && (g.win_key || g.media_keys || clips) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
    }
    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        if self.elder.is_some() {
            // The copy before still has all of it.
            return;
        }
        self.take_keys();
        self.tool_keys();
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        if self.coming.is_some() {
            // One thing after the other: the rest follows when the bar has come.
            return;
        }
        if on && g.replace_taskbar {
            // After a game it is ours already, and all this only looks whether that is still so.
            trace::late(if taskbar::is_ours() { "  the taskbar is still ours" } else { "  the taskbar is taken over" });
            taskbar::hide(vec![], self.motion.ground(), || {});
            self.after(Tick::Cover, 500);
            // The tray host waits for that by itself.
            self.reserve();
            tray::start(self.link.post(Msg::Tray));
            return;
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
            self.st.badges.clear();
            self.st.loads.clear();
        }
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    pub fn reserve(&mut self) {
        let c = &self.st.cfg;
        wins::FOLLOW.store(c.bar.hide == Hide::Covered || c.bar.dock(), Relaxed);
        let st = &self.st;
        let on = reserves(&st.cfg, &self.run) && st.asked.is_none();
        room::reserve(self.screens.iter_mut().filter_map(|s| s.reserve(st, on)).collect());
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    pub fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        (self.st.results, self.st.selected) = crate::search::refresh(&self.st, &q);
        self.st.tall = self.st.tall.max(crate::views::start::tall(&self.st));
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = shared(&st.apps);
        let mend = |v: &[String]| smooth_core::tasks::mend(v, &st.shortcuts, &apps, &shared);
        let (bar, start) = (st.cfg.bar.pins.as_deref().map(mend), st.cfg.bar.start_pins.as_deref().map(mend));
        st.taskbar_pins = mend(&st.taskbar_pins);
        let (was, now) = (st.cfg.bar.start_pins.clone().unwrap_or_default(), &apps);
        if st.pins.folders.follow(&was, |id| smooth_core::tasks::mend(&[id.to_string()], &st.shortcuts, now, &shared).remove(0)) {
            self.unsaved.folders = true;
            self.after(Tick::Save, 1000);
        }
        self.set(|c| (c.bar.pins, c.bar.start_pins) = (bar, start));
    }
    /// The same for what was pinned elsewhere, by its shortcuts.
    pub fn mended(&self, ids: &[String], shortcuts: &[smooth_core::tasks::Shortcut]) -> Vec<String> {
        let apps: Vec<(&str, &str)> = self.st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        smooth_core::tasks::mend(ids, shortcuts, &apps, &shared(&self.st.apps))
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        self.looked += 1;
        let list = self.lister.list();
        #[cfg(test)]
        let list = crate::switching::on_pretended(list, &self.pretend);
        self.sort_windows(list);
    }
    /// The windows are the same, but something else is known about apps.
    fn sort_again(&mut self) {
        self.arrange_windows(self.st.wins.clone());
    }
    fn sort_windows(&mut self, list: Vec<wins::Win>) {
        let all = list.iter().chain(self.st.far.iter().map(|f| &f.0));
        self.makers = all.filter_map(|w| Some((w.hwnd, wins::whose(w.hwnd)?))).collect();
        self.arrange_windows(list);
    }
    fn arrange_windows(&mut self, list: Vec<wins::Win>) {
        self.tip_moved(&list);
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = shared(&st.apps);
        let mut owner = HashMap::new();
        for w in list.iter().chain(st.far.iter().map(|f| &f.0)) {
            let was = st.owner.get(&w.hwnd).map_or("", |o| o);
            let own = smooth_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
            let app = || smooth_core::tasks::match_window(&w.aumid, &w.exe, &w.title, was, &apps, &shared).map(|i| st.apps[i].id.clone());
            let settings = self.screens.is_own(w.hwnd).then(|| SETTINGS.to_string());
            let id = settings.or(own).or_else(app).unwrap_or_else(|| {
                // A pinned program that is not in the app list goes by its path.
                if !w.exe.is_empty() {
                    w.exe.clone()
                } else {
                    w.aumid.clone()
                }
            });
            owner.insert(w.hwnd, id);
        }
        let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let pins = st.pins().to_vec();
        if st.cfg.bar.pins.is_none() && self.pins_were != pins {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            smooth_core::tasks::pins_first(&mut st.order, &pins);
            self.pins_were.clone_from(&pins);
        }
        let tasks = smooth_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        for t in smooth_core::tasks::opened(&st.tasks, &tasks).filter(|t| t.id.contains(":\\") && st.icons.borrow().contains_key(&t.id)) {
            // Its picture was looked for while there was no window to ask.
            self.to.loader.load(t.id.clone(), t.windows.first().copied());
        }
        // The bar shows neither the title nor the size of a window, and some have another title every second.
        let open = self.shown.panel.is_some() || self.shown.menu.is_some() || self.shown.tip.is_some() || self.shown.cargo.is_some();
        if tasks != st.tasks || if open { list != st.wins } else { !wins::alike(&list, &st.wins) } {
            self.dirty |= topic::APPS;
        }
        let ids = |v: &[smooth_core::tasks::Task]| v.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        let other = ids(&tasks) != ids(&st.tasks);
        st.attention.retain(|h| owner.contains_key(h));
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        if other {
            self.keep_soon();
        }
        if self.panel() == Some(&What::Switch) {
            let st = &mut self.st;
            let was = st.switch.len();
            smooth_core::switch::keep(&mut st.switch, &mut st.selected, |h| st.owner.contains_key(&h));
            if st.switch.len() != was {
                self.pictures_glide();
            }
        }
        if !self.st.loads.is_empty() || !self.far_along.is_empty() {
            // A window that has closed took its progress along.
            self.progress(&[]);
            self.further();
        }
        self.activated();
        // The last window of the app that is being looked at is gone, so there is nothing to look at.
        if matches!(self.panel(), Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            self.close(!self.soft);
        }
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| if w.minimized { wins::asks_for_rights(w.hwnd) } else { !p.known.contains(&w.hwnd) }).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
        self.windows_seen();
        self.guide_look();
    }

    /// Step aside on screens where something covers everything; respect the Start and switcher preferences in games.
    pub fn look_around(&mut self) {
        let foreground = wins::foreground();
        // Start takes focus from the game. Keep checking the window it will return to.
        let front = if self.game && self.panel().is_some() && self.before != 0 && self.screens.iter().any(|s| s.input == foreground) { self.before } else { foreground };
        let behind = wins::behind_desktop();
        let fullscreen = Some(front).filter(|h| !behind.contains(h)).and_then(wins::fullscreen);
        let mut covered: Vec<isize> = vec![];
        self.reached.clear();
        let (dock, bottom) = (self.st.cfg.bar.dock(), self.st.cfg.bar.edge == Edge::Bottom);
        for s in &mut self.screens {
            let joins = |w: &wins::Win| w.monitor == s.m.id && wins::fills(w.hwnd, bottom);
            let on = dock && (os::stage::filled(s.m.id) || in_sight(&self.st.wins, &behind).any(joins));
            #[cfg(test)]
            let on = on || dock && crate::arrivals_live::JOINED.get();
            if s.join_edge(on) {
                self.dirty |= topic::VIEW;
            }
            let reaches = |w: &wins::Win| wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.cfg.bar.hide == Hide::Covered && in_sight(&self.st.wins, &behind).any(reaches) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = in_sight(&self.st.wins, &behind).find(|w| w.monitor == s.m.id).map(|w| w.hwnd);
            if fullscreen == Some(s.m.id) || top.is_some_and(|h| h != front && wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        let exclusive = fullscreen.is_some() && wins::game_running();
        let news = std::mem::replace(&mut self.exclusive, exclusive) != exclusive;
        let front_is_game = !covered.is_empty() && {
            let known_game = fullscreen.is_some()
                && self.st.wins.iter().find(|w| w.hwnd == front).is_some_and(|w| {
                    let exe = w.exe.to_lowercase();
                    exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe)
                });
            known_game || wins::game_running()
        };
        let front_is_shell_overlay = self.game && !front_is_game && wins::shell_overlay(front);
        let game = step_aside_game(self.st.cfg.games.step_aside, self.game, !covered.is_empty(), front_is_game, front_is_shell_overlay);
        let changed = game != self.game;
        let main = self.st.main;
        if game || covered.contains(&main) {
            self.tour_folds();
        } else if self.game || self.covered.contains(&main) {
            self.tour_may_come();
        }
        if changed {
            self.game = game;
            if game {
                self.fold_tools(false);
                self.stop_listening();
                self.end_arrange(false);
                if self.guide_open() {
                    self.st.web_guide.as_mut().unwrap().aside = true;
                }
                self.close(false);
                self.take_keys();
            } else {
                self.take_over();
            }
            self.dirty |= topic::CLOCK;
        } else if news && self.elder.is_none() {
            self.take_keys();
        }
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = !covered.contains(&m) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None) || self.in_tray_menu();
            if !near && !busy {
                self.revealed = None;
            } else {
                self.after(Tick::Look, 400);
            }
        }
        self.covered = covered;
        if self.game || changed {
            self.leave_to_game();
        }
        self.guide_aside();
        self.floats_aside();
        if self.st.arranging.is_some_and(|m| self.covered.contains(&m)) {
            self.end_arrange(false);
        }
        self.aside();
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        self.place_arrivals();
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = if self.game { taken(&self.covered, id) } else { self.covered.contains(&id) };
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Look, 400);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(&self.st, c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // Nor does the clock, while it is pointed at.
            let pointed = s.side == Side::Clock && matches!(self.hover, Some((w, Slot::Bar(_), _)) if w == s.input);
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: panel == Some(false)
                    || self.st.main == id && self.st.tour.is_some_and(|t| t.stands())
                    || panel.is_none() && (menu || self.walking && self.st.monitor == id)
                    || self.st.arranges(id)
                    || self.st.toolbox.open == Some(id)
                    || self.st.guise_on(id).is_some(),
                middle: panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id),
                news: pointed || self.news(full) || self.arrival_news(id),
            });
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Is there something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the clock in the way.
        let code = st.offer().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        st.volume_until.is_some_and(|t| t > now) || !full && (st.toast.as_ref().is_some_and(|t| t.until > now) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then_some(if self.st.cfg.bar.edge == Edge::Bottom { s.m.y + s.m.h - y } else { y - s.m.y })
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.point(x - s.m.x, 0).0)
    }
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) <= (6.0 * s.scale).max(4.0))
    }
    fn near(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) < 80.0 * s.scale)
    }

    fn power(&mut self) -> bool {
        let before = self.st.battery;
        let b = power::battery();
        if b != before {
            self.st.battery = b;
            self.dirty |= topic::POWER;
            self.after(Tick::Roll, 0);
            if before.is_some_and(|b| b.saver) != b.is_some_and(|b| b.saver) && self.st.cfg.look.glass != Glass::Solid {
                // Battery saver leaves nothing to blur, as in Windows itself.
                self.recolour();
            }
        }
        power_source_changed(before, b)
    }
    fn refresh_power(&mut self) {
        let _ = self.to.power.send(power::Pick::Refresh);
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            // It is written before the end as well. This is for a computer that loses its power.
            self.after(Tick::Save, 600_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Arranging the widgets.

    /// From now on the widgets of this screen can be moved, resized and taken off.
    pub fn arrange(&mut self, monitor: isize) {
        if self.st.arranges(monitor) || self.game {
            return;
        }
        if monitor == self.st.main {
            self.tour_folds();
        }
        self.drawing_waits();
        self.fold_tools(false);
        self.close(false);
        self.end_controls();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        for s in &self.screens {
            s.magnify(None, self.motion);
        }
        if let Some((w, Slot::Bar(i), _)) = self.hover.take() {
            // It had come to meet the pointer.
            if let Some(s) = self.screens.iter().find(|s| s.input == w) {
                s.lift(&self.st, i, false, self.motion);
            }
        }
        (self.st.arranging, self.st.reach) = (Some(monitor), Reach::Here);
        self.dirty |= topic::PLACES;
        self.still_arranging();
        // For the Escape key, and to hear of a click somewhere else.
        self.take_keyboard(monitor);
    }
    /// Change the widgets of a screen: of all of them while that is what arranging is set to, otherwise of this one.
    pub fn arrange_row(&mut self, monitor: isize, f: impl Fn(&mut Row)) {
        let plugs = self.st.plugs.clone();
        let reach = if self.st.arranging.is_some() { self.st.reach } else { Reach::Here };
        self.set(|c| c.bar.arrange(&plugs, monitor, reach, f));
    }
    /// Somebody is still at it.
    pub fn still_arranging(&mut self) {
        if self.st.arranging.is_some() {
            self.later(Tick::Arrange, smooth_core::arrange::IDLE as u64);
        }
    }
    /// The bar is a bar again. `back`: return the keyboard to whoever had it.
    pub fn end_arrange(&mut self, back: bool) {
        self.cancel(Tick::Arrange);
        if self.st.arranging.take().is_none() {
            return;
        }
        if matches!(self.grab, crate::input::Grab::Ready(..) | crate::input::Grab::Island(..) | crate::input::Grab::Edge(..)) {
            self.grab = crate::input::Grab::None;
            win::capture(None);
        }
        self.put_down();
        self.tour_may_come();
        self.shown.tip = None;
        self.close_menu();
        self.hover = None;
        self.dirty |= topic::PLACES;
        if back {
            self.return_keyboard();
            self.before = 0;
        }
    }
    /// The keyboard goes to a screen of ours, and who had it is remembered.
    pub fn take_keyboard(&mut self, monitor: isize) {
        if self.run.hands_off {
            return;
        }
        let Some(h) = self.screen(monitor).map(|s| s.input) else { return };
        let front = wins::foreground();
        if front != h {
            if !self.screens.iter().any(|s| s.input == front) {
                self.before = front;
            }
            win::focus(h);
        }
    }
    pub fn return_keyboard(&self) {
        let mine = wins::foreground();
        if self.before != 0 && self.screens.iter().any(|s| s.input == mine) {
            // The window that was in front may be the one that was just closed.
            let next = Some(self.before).filter(|w| wins::exists(*w)).or_else(|| self.st.wins.iter().find(|w| !w.minimized && wins::exists(w.hwnd)).map(|w| w.hwnd));
            if let Some(w) = next {
                wins::activate(w);
            }
        }
    }
    /// Is a widget in its wide form on a bar that can be seen? Next to a game one can, on another screen or after Win.
    pub fn wide_on_show(&self, i: Island) -> bool {
        self.visible && self.screens.iter().any(|s| s.side == Side::Here && s.ctx.width(i) == Width::Wide && s.island(i).is_some())
    }
    /// Is a widget on a bar that can be seen? Nobody measures anything for one that is not.
    pub fn in_sight(&self, i: Island) -> bool {
        self.visible && self.screens.iter().any(|s| s.side == Side::Here && self.st.row_on(s.m.id).has(i))
    }
    /// Can the covers of the next songs be seen, or the timeline that keeps their place?
    pub fn music_on_show(&self) -> bool {
        let wide = |s: &Overlay| s.shows(Island::Music) && s.ctx.width(Island::Music) == Width::Wide;
        // A panel that has grown out of the widget stands in its place.
        let there = |s: &Overlay| s.surface(Slot::Bar(Island::Music)).map_or(self.st.track.is_none() && s.shows(Island::Music), |f| matches!(f.what, What::Island(_)));
        // Without a player the pinned playlists stand there in any size.
        self.visible && !self.game && self.screens.iter().any(|s| (wide(s) || self.st.track.is_none() && s.shows(Island::Music)) && there(s))
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        if self.st.asked.is_some() && what != What::Asked {
            // First things first. Whoever calls for something may have lost sight of the card.
            return self.asking_goes_on();
        }
        self.drawing_waits();
        // Whoever calls for something does not want to wait for the end of a show.
        self.first_skip();
        self.walking = false;
        self.fold_tools(false);
        self.end_arrange(false);
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        if let What::Settings(page) = what {
            return self.open_settings(page, monitor);
        }
        if what == What::Notes {
            self.missed_read();
        }
        // The switcher leaves the keyboard where it is.
        if what != What::Switch {
            self.leave_window();
        }
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        if what == What::Mail && self.panel() != Some(&what) {
            // From the clock panel it is a page of that. From anywhere else it opens at its own widget, if there is one.
            self.st.post.apart = self.panel() != Some(&What::Home);
        }
        // Whatever part of its widget was clicked, a panel that belongs to all of it stands over all of it. It stays where
        // it opened, however the widget changes meanwhile.
        let from = self.whole(&what, monitor).or(from).or_else(|| self.origin(&what, monitor));
        if monitor == self.st.main && !matches!(what, What::Welcome(_) | What::Asked | What::Switch | What::Overview) {
            self.tour_folds();
        }
        let fresh = self.panel() != Some(&what);
        if fresh {
            self.led_from(&what);
            self.fold_devices();
        }
        if fresh && self.panel() == Some(&What::Player) {
            self.close_songs();
        }
        if fresh && self.panel() == Some(&What::Chat) {
            let at = self.chat_place();
            self.close_chat(at);
        }
        let was = std::mem::take(&mut self.soft);
        if fresh && self.panel() == Some(&What::Mail) {
            self.post_closed();
        }
        self.measure(&what);
        if fresh {
            self.tip_with(&what, monitor);
        }
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        if self.game {
            // Before the keyboard: a hidden window cannot have it.
            self.leave_to_game();
        }
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        if !self.in_window() {
            self.focus = None;
            self.set_field(None);
        }
        if fresh {
            if what == What::Start {
                self.theirs.opened();
            }
            self.switch_cursor = (what == What::Switch).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        // A game can keep recentering the pointer until it loses foreground focus.
        let switcher = what == What::Switch;
        let quiet = matches!(what, What::Welcome(_)) && self.st.tour.is_some_and(|t| t.quiet);
        if !self.run.hands_off && !quiet && (!switcher || self.game || wins::fullscreen(wins::foreground()).is_some() || win::cursor_confined()) {
            self.take_keyboard(monitor);
            if switcher && self.screen(monitor).is_some_and(|s| s.input == wins::foreground()) {
                win::release_cursor();
                self.switch_cursor = Some(self.pointer());
            }
        }
    }
    /// The widget a panel belongs to as a whole, if it is on that screen.
    fn whole(&self, what: &What, monitor: isize) -> Option<Rect> {
        // The mail does so as long as it is not a page of the clock's panel.
        let apart = || (*what == What::Mail && self.st.mail_apart()).then_some(Island::Mail);
        let island = whole_of(what).or_else(apart)?;
        self.screen(monitor)?.island(island).filter(|r| r.w > 0.0)
    }
    /// Where a panel belongs that somebody opens with the keyboard, or that comes by itself: the button a click would have
    /// been on.
    pub fn origin(&self, what: &What, monitor: isize) -> Option<Rect> {
        let s = self.screen(monitor)?;
        let clock = || s.island(Island::Status);
        let has = |i: Island| self.st.bar(monitor).has(i);
        let island = match what {
            What::Widget(i) => *i,
            What::Start | What::Welcome(_) | What::Windows(_) => Island::Apps,
            What::Player if has(Island::Music) => Island::Music,
            What::Chat if has(Island::Chat) => Island::Chat,
            What::Mail if self.st.mail_apart() => Island::Mail,
            What::Clips if has(Island::Clips) => Island::Clips,
            What::Weather if has(Island::System) => Island::System,
            _ => crate::overlay::panel_owner(&self.st, monitor, what).unwrap_or(Island::Status),
        };
        // It stands in the place of the widget, or belongs to all of it.
        if crate::overlay::grows_from(&self.st, monitor, what).is_some() || matches!(what, What::Widget(_) | What::Windows(_)) {
            return s.island(island).or_else(clock);
        }
        let find = |i: Island, is: &dyn Fn(&crate::ui::Spot) -> bool| {
            let bar = s.surface(Slot::Bar(i))?;
            bar.page.out.spots.iter().find(|b| is(b)).map(|b| b.r.offset(bar.rect.x, bar.rect.y))
        };
        let opens = |w: What| move |b: &crate::ui::Spot| matches!(&b.act, Act::Toggle(x) if *x == w);
        let chip = |t: Thing| find(Island::Status, &|b| b.chip == Some(t));
        match what {
            // The deeper pages of the quick settings come from the same button.
            What::Quick(_) => find(island, &opens(What::Quick(Quick::Main))),
            What::Weather => find(island, &opens(What::Weather)),
            What::Chat | What::Mail | What::Clips if matches!(island, Island::Chat | Island::Mail | Island::Clips) => s.island(island).filter(|r| r.w > 0.0),
            What::Start | What::Welcome(_) => [Island::Start, island].into_iter().find_map(|i| find(i, &|b| b.pic.as_deref() == Some(crate::views::bar::START))),
            What::Code => chip(Thing::Code),
            What::Timer => chip(Thing::Timer),
            What::Notes => find(island, &opens(What::Notes)),
            What::Update => chip(Thing::Message),
            What::Player => s.island(island).filter(|r| r.w > 0.0),
            _ => None,
        }
        .or_else(|| find(Island::Status, &opens(What::Home)))
        .or_else(clock)
    }
    /// Windows change their size all the time, but it only matters to the pictures of them.
    fn measure(&mut self, what: &What) {
        let of = |w: &wins::Win| match what {
            What::Windows(id) => self.st.owner.get(&w.hwnd) == Some(id),
            _ => false,
        };
        for w in self.st.wins.iter_mut().filter(|w| of(w)) {
            w.size = wins::size(w.hwnd);
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        if self.st.guise_on(monitor).is_some() {
            // Nothing comes by itself over what somebody draws on.
            return;
        }
        self.cancel(Tick::Unhover);
        self.measure(&what);
        if self.panel() != Some(&what) {
            self.tip_with(&what, monitor);
        }
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        self.st.mixer = false;
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected, self.st.tall, self.st.settled) = (vec![], 0, 0.0, false);
                self.scenery();
                self.after(Tick::Roll, 150);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                jobs::settings(&self.link);
                (self.st.can, self.st.portrait) = (util::session::can(), util::session::portrait());
                let tools = self.st.tools.clone();
                util::thread("tools", move || crate::tools::look(&tools));
                self.chat_known();
                self.st.usual = self.st.screen.usual(self.st.today());
                self.st.files = Default::default();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Chat => self.open_chat(),
            What::Mail => {
                self.look_for_codes();
                self.sort_mail_again();
                // Who looks here may well be looking for one.
                self.expect_code();
            }
            What::Settings(Page::Chat) => self.chat_looks(),
            What::Player => self.open_songs(),
            What::Home => {
                self.st.now = util::local_now();
                self.st.day = self.st.today();
                self.st.cal = Default::default();
            }
            What::Quick(q) => {
                let _ = self.to.power.send(power::Pick::Refresh);
                let _ = self.to.light.send(power::Cmd::Refresh);
                self.st.share_key = None;
                match q {
                    Quick::Vpn | Quick::Hotspot => self.look_at_links(),
                    Quick::Wifi => {
                        self.look_at_links();
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Bluetooth => {
                        self.forget_password();
                        let _ = self.to.devices.send(devices::Cmd::Look);
                    }
                    Quick::Main => {
                        self.look_at_links();
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Update => self.notes_open(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => {
                self.st.limits_open.clear();
                self.after(Tick::Limits, 0);
            }
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.start_hungry();
                self.later(Tick::Stats, 0);
            }
            _ => {}
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        let alone = self.alone();
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        self.leave_icon();
        if self.on_tour() {
            // It is there until it is answered, whatever else is done.
            if back {
                self.return_keyboard();
            }
            return;
        }
        let place = self.chat_place();
        let news = self.dirty;
        let Some(p) = self.shown.panel.take() else { return };
        self.tip_leaves(&p.what);
        if p.what == What::Switch {
            self.clear_switch();
        }
        if p.what == What::Clips {
            self.st.stash.cover();
        }
        // A panel that never had the keyboard leaves the settings alone.
        if !self.in_window() {
            self.commit_field();
            self.set_field(None);
            self.focus = None;
        }
        self.forget_password();
        if p.what == crate::spaces::PANEL {
            self.leave_naming();
            self.undone();
        }
        if p.what == What::Notes {
            self.leave_notes();
        }
        if p.what == crate::trumpet::PANEL {
            self.leave_mixer();
        }
        if p.what == What::Player {
            self.close_songs();
        }
        if p.what == What::Start {
            self.theirs.closed();
            self.st.scene = self.st.scene.take().filter(|s| s.light());
            self.st.backs.reel = None;
            self.cancel(Tick::Roll);
            self.leave_pins();
        }
        if p.what == What::Chat {
            self.close_chat(place);
        }
        if p.what == What::Mail {
            self.post_closed();
        }
        if p.what == What::Clips {
            self.st.emoji.leave();
        }
        self.tour_may_come();
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        if p.what == What::Switch {
            // The row is small, and whoever uses it is about to use it again.
            self.after(Tick::Trim, 60_000);
            self.only_that(alone, news);
        } else {
            self.later(Tick::Trim, 5000);
        }
        if back {
            self.return_keyboard();
        }
        self.before = 0;
        if self.game {
            self.leave_to_game();
        }
        if self.screens.is_own(wins::foreground()) {
            self.enter_window();
        }
    }
    /// On the screen of a game nothing of ours takes clicks, unless it was called there. The bar on another screen
    /// still does: a click that went through it would hit whatever is behind, and take the game's screen for nothing.
    fn leave_to_game(&self) {
        for s in self.screens.iter() {
            let called = !self.soft && self.shown.panel.as_ref().is_some_and(|p| p.monitor == s.m.id);
            s.vanish(self.game && !called && taken(&self.covered, s.m.id));
        }
    }
    /// Nobody waits for the window of a program any more.
    pub fn pass_on(&mut self) {
        self.passing = None;
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.share_key = None;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        let window = self.window_menu();
        if self.shown.menu.take().is_some() {
            if window && self.soft {
                self.after(Tick::Unhover, 260);
            }
            self.focus = self.focus.filter(|f| self.screens.is_own(f.0));
            self.dirty |= topic::VIEW;
        }
    }
    /// Make everything anew where its size or its place is another one. `was`: how large it was.
    pub fn grow(&mut self, was: f32) {
        let open = self.shown.panel.clone();
        self.start_over();
        if self.st.size() != was {
            self.resize_window(self.st.size() / was);
        }
        if let Some(p) = open {
            self.open(p.what, Some(p.monitor), None);
        }
    }
    /// Close the menu when nothing comes after it that would have the keyboard.
    pub fn leave_menu(&mut self) {
        self.close_menu();
        // An open panel goes on using it, and so does somebody who arranges. A panel that opened by itself never had it.
        if (self.shown.panel.is_none() || self.soft) && self.st.arranging.is_none() {
            self.walking = false;
            self.return_keyboard();
            self.before = 0;
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.leave_window();
        self.clear_tray_menu();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        if matches!(what, What::Menu(Menu::Power | Menu::Tools)) {
            self.st.can = util::session::can();
        }
        if let What::Menu(m) = &what {
            self.look_at_frames(m, monitor);
        }
        self.look_for_jumps(&what);
        if what == What::Menu(Menu::Face) {
            self.tip_known(Tip::Faces);
        }
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    /// Try now, not when the next attempt is due.
    pub fn watch_mail_again(&mut self, user: &str) {
        self.to.mail.remove(user);
        self.sync_mail();
        self.guide_moved();
    }
    /// Something has happened that a connection may not have survived, or that opens the way to the server again.
    fn probe_mail(&self) {
        self.to.mail.values().for_each(|w| _ = w.probe());
    }

    fn notes(&mut self, e: notify::Event) {
        if self.to.notes.is_none() {
            // Read before they were switched off.
            return;
        }
        match e {
            notify::Event::Denied => self.st.notes_denied = true,
            notify::Event::Windows(on) => self.windows_quiet(on),
            notify::Event::All(v, new) => {
                self.st.notes_denied = false;
                self.st.notes = v;
                let there: std::collections::HashSet<u32> = self.st.notes.iter().map(|n| n.id).collect();
                self.st.seen.retain(|id| there.contains(id));
                // A number may be used again.
                self.missed.retain(|id| there.contains(id));
                self.st.noted.open.retain(|id| there.contains(id));
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.muted(n)).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    pub fn quiet(&self) -> bool {
        self.st.quiet()
    }
    /// Say something beside the clock.
    pub fn toast(&mut self, n: notify::Note) {
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        if self.locked {
            self.missed_balloon(&n);
        }
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        if again && n.tray.is_some() && self.st.toast.as_ref().is_some_and(|t| self.st.same_message(&n, &t.note)) {
            // Windows was faster, but only the program itself says who wants to know about a click.
            self.st.toast.as_mut().unwrap().note.tray = n.tray.clone();
        }
        // Behind the lock screen a balloon of the tray is not the one to remember: the copy of Windows follows, with a number.
        if !(self.locked && n.id == 0) {
            self.said = (text, Instant::now());
        }
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.offer_code(d, from, crate::codes::From::Notice(n.aumid), os::mail::Course::now(os::mail::Road::Notice));
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            // Behind the lock screen its time would run out unseen.
            if self.locked {
                return self.missed_one(&n);
            }
            self.st.toast = Some(Toast { note: n, until: Instant::now() + secs, to: To::Sender });
            self.dirty |= topic::NOTES;
        }
    }
    /// One word about what is running low, and never twice before it has been charged. Held back while alerts are
    /// to be left alone or something else is being said.
    pub fn tell_low(&mut self) {
        let low: Vec<_> = self.st.devices.iter().filter(|d| d.warn).collect();
        if low.is_empty() {
            return;
        }
        if !self.st.cfg.alerts.in_pill {
            return;
        }
        if self.quiet() || self.st.toast.is_some() {
            self.later(Tick::LowBattery, 60_000);
            return;
        }
        let ids = low.iter().map(|d| d.id.clone()).collect();
        let (title, body) = crate::views::quick::low_words(&low);
        self.say(&title, &body);
        let _ = self.to.devices.send(devices::Cmd::Told(ids));
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note { id: 0, app: smooth_core::NAME.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), face: None, link: None, launch: None, tray: None };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to: To::Sender });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        self.panel() == Some(&What::Quick(Quick::Main))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if panel && wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 500 } else { 3000 });
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    /// Is the menu of a tray icon open, or about to be? The bar does not leave from under it.
    fn in_tray_menu(&self) -> bool {
        self.tray_menu.as_ref().is_some_and(|m| matches!(m.focus, MenuFocus::Waiting) || wins::menu_of(m.pid, |h| self.st.wins.iter().any(|w| w.hwnd == h)))
    }
    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => self.take_tray(v),
            tray::Event::Here => self.succeeded(),
            tray::Event::Badges(v) => {
                self.st.badges = v.into_iter().map(|(w, p)| (w, Bitmap::new(p.w, p.h, p.bgra.clone()))).collect();
                self.dirty |= topic::APPS;
            }
            tray::Event::Progress(all, done) => {
                self.st.loads = all;
                self.progress(&done);
                self.further();
            }
            tray::Event::Balloon { hwnd, title, body, icon } => {
                // Its icon may be one from before we started, which nobody told us about.
                let id = self.st.app_of(util::process_path(tray::window_pid(hwnd)).unwrap_or_default());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None, link: None, launch: None, tray: icon });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                match was.and_then(|was| usage::moved(was, is.used)) {
                    Some(Move::Spent) => _ = self.st.using.insert(p.id.clone(), now),
                    Some(Move::Renewed) => _ = self.st.renewed.insert((p.id.clone(), w.label.clone(), w.length), now),
                    None => {}
                }
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                let colon = smooth_core::i18n::colon();
                match t {
                    Turn::NearlyOut if w.resets_at > now => self.say(
                        &format!("{name}{}{}", colon, tr("limit nearly used up")),
                        &format!("{what}{}{}, {} {}", colon, limit(w.used), tr("renews in"), smooth_core::i18n::span(w.resets_at - now)),
                    ),
                    Turn::NearlyOut => self.say(&format!("{name}{}{}", colon, tr("limit nearly used up")), &format!("{what}{}{}", colon, limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}{}{}", colon, tr("limit available again")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at T3 Code anyway.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        self.dirty |= topic::APPS | topic::PILL;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = smooth_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app);
        if looking || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        if !self.st.hushed() {
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
            }
        }
        let len = smooth_core::i18n::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        // Whoever was deep in something looks up a little later.
        if let Some(t) = &mut self.st.toast {
            t.until += Duration::from_secs(10);
        }
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        self.known_by_settings();
        if (&was.search.band, was.search.band_daily) != (&now.search.band, now.search.band_daily) {
            // Let go of, or read again: what shows turns into the other by itself.
            self.st.scene = None;
            self.st.backs.reel = None;
            if self.panel() == Some(&What::Start) || self.st.wearing().is_some() {
                self.scenery();
            }
            self.dirty |= topic::WALL;
        }
        // What only has other colours, or another layout, turns into them. Not under a slider: that is followed at once, step by step.
        let sliding = matches!(self.grab, crate::input::Grab::Slide(..));
        let colours =
            |c: &Config| (c.look.scheme.clone(), c.look.theme, c.look.glass, c.look.accent.clone(), c.look.tint, (c.look.bar_clear, c.look.shadow), (c.look.controls, c.look.start, c.look.player));
        let recolours = !sliding && colours(&was) != colours(&now) && was.general.language == now.general.language && was.look.font == now.look.font;
        if recolours {
            if was.look.glass != now.look.glass {
                self.wallpaper();
            }
            if now.look.glass == Glass::Wallpaper && self.walls.is_empty() {
                // The blurred picture is a moment away, and brings the colours with it. Without it they come alone.
                self.owes_colours = true;
                self.after(Tick::Restyle, 600);
            } else {
                self.recolour();
            }
        } else if was.look != now.look || was.general.language != now.general.language {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
                self.st.chat.letters_changed();
            }
            self.look();
            if was.look.glass != now.look.glass {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if was.general.size != now.general.size || was.bar.edge != now.bar.edge || was.bar.style != now.bar.style {
            self.grow(was.general.size.with_text(self.st.look.text));
        }
        let on = |c: &Config| -> Vec<bool> { self.st.plugs.iter().map(|p| c.bar.on(&self.st.plugs, p.monitor)).collect() };
        if on(&was) != on(&now) {
            // The bars on the other screens stay as they are.
            self.begin_again(true);
        }
        if takes(&was, &self.st.plugs) != takes(&now, &self.st.plugs) {
            self.take_over();
            self.look_around();
        }
        if was.tools != now.tools {
            self.tool_folder();
            self.tool_keys();
        }
        if was.alerts.downloads_coming != now.alerts.downloads_coming {
            // Somebody else listens now, for more or for less.
            self.downloads = None;
            self.watch_downloads();
        }
        if was.alerts.downloads != now.alerts.downloads {
            self.watch_downloads();
        }
        if was.alerts.downloads_seconds != now.alerts.downloads_seconds {
            self.downloads_stay();
        }
        if was.feeds.mask != now.feeds.mask {
            self.st.stash.judge(now.feeds.mask);
            self.dirty |= topic::LISTS;
        }
        if (was.feeds.mask, was.feeds.forget) != (now.feeds.mask, now.feeds.forget) {
            self.forget_secrets();
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            // What is still on its way is about the town before.
            jobs::WEATHER.next();
            jobs::TOWNS.next();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            jobs::forget_calendars(&now.feeds.calendars);
            jobs::CALENDARS.next();
            self.later(Tick::Calendars, 0);
        }
        if self.run.reads_notes(&now) != self.to.notes.is_some() {
            self.to.notes(notify::Cmd::Stop);
            self.to.notes = self.run.reads_notes(&now).then(|| notify::start(self.link.post(Msg::Notes)));
            self.st.notes.clear();
            self.st.notes_denied = false;
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.mail != now.mail {
            for account in &now.mail.accounts {
                // Another name or colour is no reason to connect again.
                if !was.mail.accounts.iter().any(|a| smooth_core::boxes::connects_alike(a, account)) {
                    self.to.mail.remove(&account.user);
                }
            }
            if was.mail.sort != now.mail.sort {
                self.to.mail.values().for_each(|w| w.sort(now.mail.sort));
            }
            self.sync_mail();
            self.dirty |= topic::VIEW;
        }
        if (was.music.lyrics, was.music.lyrics_bar) != (now.music.lyrics, now.music.lyrics_bar) {
            self.words_switched(was.music.lyrics);
        }
        if was.music.only != now.music.only {
            let _ = self.to.media.send(media::Cmd::Only(now.music.only));
        }
        if was.music.tube != now.music.tube {
            self.tube_switched();
        }
        if was.resume != now.resume {
            self.resume_switched();
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.search.habits && !now.search.habits {
            self.st.habits = Default::default();
            self.unsaved.habits = true;
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            jobs::GITHUB.next();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps {
            self.windows();
        }
        if was.bar.pins != now.bar.pins || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar != now.bar {
            self.think_of_others();
            self.look_at_keyboard();
        }
        // The widgets of every screen that is there.
        let rows = |c: &Config| -> Vec<Row> { self.st.plugs.iter().map(|p| c.bar.row_on(&self.st.plugs, p.monitor).clone()).collect() };
        let (had, has) = (rows(&was), rows(&now));
        let disk = |all: &[Row]| -> Vec<Option<Width>> { all.iter().map(|r| r.has(Island::Disk).then(|| r.width(Island::Disk))).collect() };
        if (disk(&had) != disk(&has) || was.bar.disk != now.bar.disk) && disk(&has).iter().any(|w| w.is_some()) {
            self.later(Tick::Stats, 0);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size {
            self.after(Tick::Restyle, 0);
        }
        let plain = |c: &Config| Config { bar: Bar { row: Row::default(), screens: vec![], others: Others::Same, others_offered: true, ..c.bar.clone() }, ..c.clone() };
        // The pins of Start are nowhere else.
        let only_start = was.bar.start_pins != now.bar.start_pins && plain(&was) == plain(&Config { bar: Bar { start_pins: was.bar.start_pins.clone(), ..now.bar.clone() }, ..now.clone() });
        // That has painted everything already.
        let was = if recolours { Config { look: now.look.clone(), ..was } } else { was };
        self.stir(if only_start {
            topic::SEARCH
        } else if plain(&was) != plain(&now) {
            topic::ALL
        } else if was.bar.joined != now.bar.joined || had.iter().zip(&has).any(|(a, b)| a.joined != b.joined) {
            topic::PLACES | topic::VIEW | topic::PILL | topic::APPS
        } else {
            topic::PLACES
        });
    }

    /// Hands over what has changed. A full disk or a busy file is the matter of whoever writes: nothing is forgotten there.
    pub fn save(&mut self) {
        let u = std::mem::take(&mut self.unsaved);
        let st = &self.st;
        if u.config {
            let (path, cfg) = (file("config.toml"), st.cfg.clone());
            DISK.put(path.clone(), move || cfg.save(&path));
        }
        if u.todos {
            DISK.keep(file("todos.json"), st.todos.clone());
        }
        if u.own {
            DISK.keep(file("events.json"), st.own.clone());
        }
        if u.screen {
            DISK.keep(file("screen.json"), st.screen.clone());
        }
        if u.habits {
            DISK.keep(file("habits.json"), st.habits.clone());
        }
        if u.folders {
            DISK.keep(file("folders.json"), st.pins.folders.clone());
        }
        if u.emoji {
            DISK.keep(file("emoji.json"), st.emoji.used.clone());
        }
        if u.stash && crate::sealed::keep(&st.stash) {
            // Once more, to be rid of the plain file of before 0.1.0.
            self.unsaved.stash = true;
            self.after(Tick::Save, crate::sealed::SETTLED.as_millis() as u64);
        }
    }

    #[cfg(test)]
    pub fn is_over(&self) -> bool {
        self.quit
    }
    pub fn quit(&mut self) {
        self.close_microphone();
        self.quit = true;
    }
    /// Somebody wants it gone, by a click or by `--quit`, and no other copy follows.
    pub fn close_for_good(&mut self) {
        self.bow = true;
        self.quit();
    }
    /// Another copy follows at once, and finds everything as it is: the taskbar stays hidden and the space for the bar free.
    pub fn make_way(&mut self) {
        self.close_microphone();
        if !self.run.trial {
            // Until the next one has painted its bar there is a picture of this one.
            crate::hold::begin();
        }
        self.end = End::Relieved;
        self.quit();
    }
    /// For the copy that takes over: it reads all of this before anything of it is seen.
    pub fn write_all(&mut self) {
        self.devices_left();
        self.screen_time();
        self.forget_deleted();
        self.save();
        self.keep_the_end(false);
        self.keep_bar_now();
        self.keep_timer();
        self.keep_awake();
        self.keep_place();
        crate::disk::finish();
    }
    fn leave(&mut self) {
        self.close_microphone();
        // What nobody has saved yet is on its way to the disk while the rest is being done.
        self.save_shots();
        // A dictation may have the clipboard of somebody for another moment. As a rule that is over before anybody sees a difference.
        smooth_platform::clipboard::lend::all_back(Duration::from_millis(250));
        if self.end == End::Relieved && self.heir.is_some() {
            // Everything is written down, and may be another one's by now.
            smooth_core::writer::DISK.leave();
            self.screens.own = None;
            keys::stop();
            self.fade_under();
            self.floats_depart();
            self.leave_chat();
            self.shots_saved(Duration::from_secs(5));
            return audio::stop_listening();
        }
        self.devices_left();
        let begin = Instant::now();
        let mut time = Duration::ZERO;
        if self.bow && self.end == End::Closed {
            // It goes while the rest is being done.
            time = self.screens.iter_mut().map(|s| s.depart(&self.st, self.motion)).max().unwrap_or_default().max(self.floats_depart());
            self.wait(Some(Instant::now() + Duration::from_millis(2)));
        }
        self.screen_time();
        self.forget_deleted();
        self.leave_chat();
        self.save();
        self.shots_saved(Duration::from_secs(5));
        self.keep_the_end(false);
        self.keep_bar_now();
        audio::stop_listening();
        keys::stop();
        tray::stop();
        self.keep_place();
        self.screens.own = None;
        if self.end == End::Relieved {
            self.screens.iter_mut().for_each(Overlay::forget_strip);
            crate::disk::finish();
            taskbar::finish(Duration::from_millis(200));
            return;
        }
        // The taskbar of Windows comes before the space for ours goes, so that windows find their new size at once.
        if !self.run.trial {
            if time.is_zero() {
                taskbar::give_back(Duration::ZERO);
            } else {
                // Under the bar that goes, and there when that is gone.
                taskbar::give_back_softly((begin + time.mul_f32(0.3)).saturating_duration_since(Instant::now()), time.mul_f32(0.7));
            }
        }
        while begin.elapsed() < time {
            self.wait(Some(begin + time));
        }
        self.screens.clear();
        // Nobody sees it any more while the disk takes its time.
        crate::disk::finish();
        taskbar::finish(Duration::from_secs(2));
    }
    fn put_lists(&mut self, l: jobs::Lists) {
        let st = &mut self.st;
        st.backs.all = l.backs;
        st.portrait = l.portrait;
        // Fetched now, and there when Start opens.
        crate::views::start::portrait(st);
        (st.user, st.todos, st.own, st.stash, st.screen, st.habits) = (l.user, l.todos, l.own, l.stash, l.screen, l.habits);
        (st.claude_ready, st.autostart, self.memory) = (l.claude_ready, l.autostart, l.memory);
        (st.starts, st.neighbour, st.loose, st.adrift) = (l.starts, l.neighbour, l.loose, l.adrift);
        self.tips_read(l.tips);
        self.folders_read(l.folders);
        self.bells();
        if !self.st.cfg.feeds.mask {
            self.st.stash.judge(false);
        }
        self.forget_secrets();
        // The program ended while what had been deleted could still be brought back.
        let gone = self.st.stash.empty_trash();
        if !gone.is_empty() {
            self.forget_pictures(gone);
        }
        // It is there when Start opens for the first time.
        if self.st.wearing().is_some() {
            self.scenery();
        }
        self.sweep_backs();
        crate::pictures::look_after();
        if crate::sealed::waits() {
            self.unsaved.stash = true;
            self.after(Tick::Save, crate::sealed::SETTLED.as_millis() as u64);
        }
        // Earlier versions have written login codes down.
        if self.st.stash.forget_codes() {
            self.unsaved.stash = true;
            self.after(Tick::Save, 1000);
        }
    }
    /// Things can be dropped on the bar. Windows takes a while to take note of that.
    fn accept_drops(&self) {
        self.screens.iter().for_each(|s| crate::drop::accept(s.input));
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// The widget that a panel belongs to as a whole, and not to one button in it.
fn whole_of(what: &What) -> Option<Island> {
    match what {
        What::Player => Some(Island::Music),
        What::Chat => Some(Island::Chat),
        What::Clips => Some(Island::Clips),
        // "More apps" is one button among those of the apps.
        What::Widget(i) => Some(*i).filter(|i| *i != Island::Apps),
        _ => None,
    }
}

/// What the screens are known by. The first one is the main one. As long as it is alone nobody has to ask for its name.
fn plugs(all: &[util::Monitor]) -> Vec<Plug> {
    let name = |m: &util::Monitor| if all.len() > 1 { os::places::lasting(m) } else { String::new() };
    all.iter().enumerate().map(|(n, m)| Plug { monitor: m.id, id: name(m), main: n == 0 }).collect()
}
/// The screens with a bar.
fn wanted(cfg: &Config, run: &Run, plugs: &[Plug], all: Vec<util::Monitor>) -> Vec<util::Monitor> {
    match run.screens {
        0 => all.into_iter().filter(|m| cfg.bar.on(plugs, m.id)).collect(),
        bits => all.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1).collect(),
    }
}
/// Whether windows are kept off the bar.
fn reserves(c: &Config, run: &Run) -> bool {
    c.bar.reserve_space && c.bar.hide == Hide::Never && c.general.replace_taskbar && !run.trial
}
/// Have Explorer take note of the bar, on a thread of its own. Says where the room for it is to be: that is asked for once the
/// ground of the bar hides how windows move. Where there has been a bar until now nothing moves, and it all happens at once.
fn claim(st: &State, run: &Run, all: &mut [Windows]) -> Vec<StripAt> {
    if run.trial {
        return vec![];
    }
    // Its first look only takes note of the taskbar that is there.
    taskbar::then(|| {
        taskbar::is_new();
    });
    if run.asks.is_some() {
        return vec![];
    }
    let on = reserves(&st.cfg, run);
    let places: Vec<StripAt> = all.iter_mut().filter_map(|w| w.reserve(st, on)).collect();
    // Before anything is hidden there is somebody to bring it back.
    taskbar::then(|| _ = os::keeper::ready());
    if run.show == Show::Full {
        return places;
    }
    if st.cfg.general.replace_taskbar {
        taskbar::hide(vec![], Duration::ZERO, || {});
    }
    taskbar::clear_old_strips();
    room::reserve(places);
    vec![]
}

/// The windows that can cover something. `behind`: those the desktop was raised over.
fn in_sight<'a>(wins: &'a [wins::Win], behind: &'a [isize]) -> impl Iterator<Item = &'a wins::Win> {
    wins.iter().filter(|w| !w.minimized && !behind.contains(&w.hwnd))
}

/// Does a game have this screen? One that is not seen on any may have them all.
pub fn taken(covered: &[isize], screen: isize) -> bool {
    covered.is_empty() || covered.contains(&screen)
}

/// Win+Shift+S is ours. Without the tools on a bar nobody would find out how to give it back.
fn takes_snips(c: &Config, plugs: &[Plug]) -> bool {
    c.tools.snip_key && c.bar.anywhere(plugs, Island::Toolbox)
}
/// All that decides what we take from Windows, the keys above all: with another one of these it is done anew.
fn takes(c: &Config, plugs: &[Plug]) -> impl PartialEq + use<> {
    let g = &c.general;
    ((g.replace_taskbar, g.win_key, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, takes_snips(c, plugs)), (c.home.notifications, c.bar.reserve_space, c.bar.hide, c.chat.key))
}
/// Whether ButterSmooth should step aside for a game.
/// While already stepped aside, keep hands off as long as a native Windows shell overlay (Start
/// menu, Search, Task View) holds foreground focus so a second `Win` press closes the native menu
/// instead of opening ButterSmooth's bar and Start menu underneath it.
fn step_aside_game(enabled: bool, was_game: bool, covered: bool, front_is_game: bool, front_is_shell_overlay: bool) -> bool {
    enabled && (covered && front_is_game || was_game && front_is_shell_overlay)
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<End> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // Whoever clicks is not to wait for what other programs do at the same moment.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let mut a = App::new(run)?;
    a.main_loop();
    let end = a.end;
    if end == End::Relieved {
        // The bar stays in sight until the program is gone.
        std::mem::forget(a);
    }
    Ok(end)
}

/// Checks happen where nobody sees them.
#[cfg(test)]
fn far_away() -> Vec<util::Monitor> {
    let some = crate::bench::SCREENS.take();
    if some.is_empty() {
        return vec![util::Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1600, h: 1000, scale: 1.0, primary: true }];
    }
    some
}

/// What is measured all the time, and what is painted again for it.
pub const MEASURED: [(Island, u32); 4] = [(Island::Memory, topic::MEMORY), (Island::Cpu, topic::CPU), (Island::Disk, topic::DISK), (Island::Network, topic::TRAFFIC)];

fn active_levels(listening: bool, playing: bool, incoming: os::audio::Levels) -> Option<os::audio::Levels> {
    (listening && playing).then_some(incoming)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_keys_of_a_screenshot_change_hands_at_once() {
        let plugs = super::plugs(&super::far_away());
        let mut c = super::Config::default();
        c.bar.order = vec![super::Island::Apps, super::Island::Toolbox];
        let was = c.clone();
        assert!(!super::takes_snips(&c, &plugs), "nobody has asked for it");
        c.tools.snip_key = true;
        assert!(super::takes_snips(&c, &plugs) && super::takes(&was, &plugs) != super::takes(&c, &plugs));
        // The tools are taken off the bar, and the keys belong to Windows again.
        let with = c.clone();
        c.bar.order.pop();
        assert!(!super::takes_snips(&c, &plugs) && super::takes(&with, &plugs) != super::takes(&c, &plugs));
    }
    use super::*;
    #[test]
    fn a_test_leaves_the_real_folder_alone() {
        let real = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(smooth_core::NAME);
        assert!(!file("config.toml").starts_with(real));
    }
    #[test]
    fn what_comes_again_comes_together() {
        // Whoever asks at a beat, or a little later because there was something to do, has the next one.
        assert_eq!([0, 3, 40, 900].map(|late| beat(4000 + late, 2000)), [6000; 4]);
        // Never at once, which would measure nothing.
        assert!((0..10_000).all(|now| (1000..=3000).contains(&(beat(now, 2000) - now))));
        assert!((0..10_000).all(|now| (4000..=6000).contains(&(beat(now, 5000) - now))));
    }
    /// A panel of a whole widget stands over all of it; one of a button among several stays on that button.
    #[test]
    fn whole_widgets_and_single_buttons() {
        assert_eq!(whole_of(&What::Player), Some(Island::Music));
        assert_eq!(whole_of(&What::Chat), Some(Island::Chat));
        for i in [Island::Discord, Island::Ai, Island::Spaces, Island::Network, Island::Disk, Island::Github, Island::Cpu] {
            assert_eq!(whole_of(&What::Widget(i)), Some(i));
        }
        let buttons = [What::Widget(Island::Apps), What::Start, What::Home, What::Notes, What::Timer, What::Quick(Quick::Main), What::Weather, What::Code, What::Windows("a".into())];
        for what in buttons {
            assert_eq!(whole_of(&what), None, "{what:?}");
        }
    }
    /// The first start took 970 KB of the 1024 KB there were, and there is no crash to report when it is too much.
    #[test]
    fn there_is_room_on_the_stack() {
        let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let head = u32::from_le_bytes(exe[60..64].try_into().unwrap()) as usize;
        let room = u64::from_le_bytes(exe[head + 96..head + 104].try_into().unwrap());
        assert!(room >= 4 << 20, "{room}");
        assert!(size_of::<App>() < 256 << 10, "all of it is moved several times on the way: {}", size_of::<App>());
    }

    #[test]
    fn a_game_behind_the_desktop_covers_nothing() {
        let win = |hwnd, minimized| wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized, monitor: 1, size: (1.0, 1.0) };
        let all = [win(1, true), win(2, false), win(3, false)];
        let seen = |behind: &[isize]| in_sight(&all, behind).map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((seen(&[]), seen(&[2])), (vec![2, 3], vec![3]));
    }

    #[test]
    fn a_game_has_only_the_screens_it_covers() {
        assert!(taken(&[1], 1) && !taken(&[1], 2));
        assert!(taken(&[], 1) && taken(&[], 2));
    }
    #[test]
    fn a_bar_next_to_a_game_is_still_measured() {
        assert_eq!(measure_every(true, false, true, 30), Some(5000));
        assert_eq!(measure_every(true, false, false, 30), Some(2000));
        assert_eq!(measure_every(false, true, true, 30), Some(1000));
        assert_eq!(measure_every(false, false, true, 30), None);
    }
    /// Such as when Win brings the bar back over a game.
    #[test]
    fn old_numbers_are_replaced_at_once() {
        assert_eq!(measure_every(true, false, true, 0), Some(0));
        assert_eq!(measure_every(true, false, true, 1), Some(250));
        assert_eq!(measure_every(true, false, true, 2), Some(5000));
    }

    #[test]
    fn step_aside_survives_native_start_menu_until_focus_leaves() {
        // Enter game mode when a fullscreen game covers a screen.
        assert!(step_aside_game(true, false, true, true, false));
        // Native Start opens over a borderless fullscreen game (still covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, true, false, true));
        // Native Start opens after an exclusive fullscreen game minimizes (not covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, false, false, true));
        // Focus leaves native Start for the desktop or a regular app -> exit game mode.
        assert!(!step_aside_game(true, true, false, false, false));
        assert!(!step_aside_game(true, true, true, false, false));
        // Native Start opened outside a game (or over a non-game fullscreen video) -> never enter game mode.
        assert!(!step_aside_game(true, false, false, false, true));
        assert!(!step_aside_game(true, false, true, false, true));
        // Disabling the setting exits game mode immediately even while native Start is open.
        assert!(!step_aside_game(false, true, true, true, false));
        assert!(!step_aside_game(false, true, true, false, true));
    }
    #[test]
    fn painting_is_tried_again_but_not_for_ever() {
        let mut n = 0;
        assert_eq!(paint_again(&mut n, false, true), None);
        assert_eq!(paint_again(&mut n, true, false), Some(250));
        assert_eq!((paint_again(&mut n, false, false), n), (None, 1), "the one that failed was not asked");
        let waits: Vec<u64> = std::iter::from_fn(|| paint_again(&mut n, true, true)).collect();
        assert_eq!((waits.len(), waits[0]), (PAINT_AGAIN as usize - 1, 500));
        assert!((30_000..90_000).contains(&waits.iter().sum::<u64>()));
        assert_eq!(paint_again(&mut n, false, true), None);
        assert_eq!(paint_again(&mut n, true, true), Some(250), "it was all well in between");
    }
    #[test]
    fn stale_levels_after_pause_are_ignored() {
        let live = [[0.7, 0.5, 0.9, 0.4, 0.6]; 2];
        assert_eq!(active_levels(true, true, live), Some(live));
        assert_eq!(active_levels(false, false, live), None);
        assert_eq!(active_levels(true, false, live), None);
        assert_eq!(active_levels(false, true, live), None);
    }
    fn bat(percent: u8, charging: bool, plugged: bool, saver: bool, minutes: Option<u32>) -> power::Battery {
        power::Battery { percent, charging, plugged, saver, minutes }
    }

    #[test]
    fn power_source_changed_tracks_ac_saver_and_presence() {
        let dc = Some(bat(80, false, false, false, Some(240)));
        let ac = Some(bat(80, false, true, false, Some(240)));
        assert!(power_source_changed(dc, ac));
        assert!(power_source_changed(ac, dc));

        let dc_saver = Some(bat(80, false, false, true, Some(240)));
        assert!(power_source_changed(dc, dc_saver));
        assert!(power_source_changed(dc_saver, dc));

        assert!(power_source_changed(None, dc));
        assert!(power_source_changed(dc, None));
    }

    #[test]
    fn power_source_changed_ignores_level_charging_or_none() {
        let base = Some(bat(80, false, false, false, Some(240)));
        assert!(!power_source_changed(base, Some(bat(79, false, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(80, false, false, false, Some(230)))));
        assert!(!power_source_changed(base, Some(bat(80, true, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(81, true, false, false, None))));
        assert!(!power_source_changed(None, None));
    }
}
