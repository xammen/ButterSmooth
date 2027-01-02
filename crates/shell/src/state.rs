//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::centre;
use smooth_core::color::{Color, Palette};
use smooth_core::company;
use smooth_core::config::{Agents, AltTabOf, AppsOn, Config, Island, Row, Width};
use smooth_core::date::{minutes, Date};
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::guest::Guest;
use smooth_core::guide::Guide;
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::music::{self, Music};
use smooth_core::paper::Paper;
use smooth_core::pass::Pass;
use smooth_core::progress::Load;
use smooth_core::release::{Release, Version};
use smooth_core::screens::{Plug, Reach};
use smooth_core::sites::{self, TUBE};
use smooth_core::spotify::{Ask, Card, Only, Thing};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The window of the settings, among the apps. Not the path of the program: it would stand for ButterSmooth itself, to be
/// pinned, started once more or ended.
pub const SETTINGS: &str = "smooth:settings";

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    /// The panel of the clock.
    Home,
    /// The notifications that wait, from the bell beside the clock.
    Notes,
    /// The timer that runs, or how long one could be.
    Timer,
    /// The mailboxes, one mail of them, or the way to connect one.
    Mail,
    /// The music: Spotify with its queue, or only what is playing.
    Player,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    /// The chat with Claude, ChatGPT and Gemini.
    Chat,
    /// A new version, and what is new in it.
    Update,
    /// The windows of Alt+Tab, in the bar.
    Switch,
    /// The same in the middle of the screen, as pictures. It comes and goes with those.
    Overview,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    /// What the bar says of the packet. It stays the same tip from the first word about a version to the last.
    Packet,
    /// How loud the app is that the wheel turns over.
    Level,
    Settings(Page),
    /// The screens with their bars, as in the settings. Only the notes of a version show it by itself.
    Desk,
    Welcome(u8),
    /// What the package from the Microsoft Store asks before anything of Windows changes.
    Asked,
    /// The bar while it is something else.
    Guise(crate::guise::Guise),
    /// A finished download at the side of the screen, by its number; 0 is the line at the end of them.
    Arrival(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Vpn,
    Hotspot,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    /// The picture of a window.
    Window(isize),
    /// A network Windows knows.
    Wifi(String),
    /// The outputs this app can be sent to; or the program with this path.
    Output(String),
    /// The outputs, on the lines of the mixer: for all of the sound, or for the program with this path.
    Places(Option<String>),
    /// One preset of BetterTrumpet, and all of them.
    Preset(String),
    Presets,
    StartApp(String),
    /// A folder of Start.
    Folder(u32),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    /// The bar, and the widget that was pointed at.
    Bar(Option<Island>),
    /// The packet that stands for a new version.
    Packet,
    /// Widgets that could be put on the bar.
    Add,
    /// The languages to type with.
    Keyboard,
    /// From Start to what has no place of its own on the bar.
    More,
    Power,
    /// What Windows has behind Win+X and the right button on its Start: the tools people look for, and the end of the day.
    Tools,
    /// A picture of somebody's own for Start.
    Back(String),
    /// The languages to choose from.
    Stash(u64),
    /// One of the songs or playlists in the wide music widget: its address and what it is called.
    Offer(String, String),
    /// The faces of the large clock.
    Face,
    /// A song, an album, an artist or a playlist.
    Music(Thing),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
    /// A finished download, and all of them.
    Arrival(u64),
    Arrivals,
    /// A notification.
    Note(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Mail,
    Music,
    Keys,
    Chat,
    Ai,
    Feeds,
    Privacy,
    About,
    /// A picture for Start is cut. It is not in the list.
    Crop,
}
impl Page {
    pub const ALL: [Page; 14] =
        [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Mail, Page::Music, Page::Keys, Page::Chat, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    /// The one line of the centre: a timer, an event or something to do.
    Add,
    /// An entry of the calendar, in words.
    Entry,
    WifiPassword,
    MailUser,
    MailServer,
    /// Where Proton Mail Bridge listens on this PC.
    MailPort,
    MailPassword,
    /// What one of them is called.
    MailName,
    /// The Client ID of somebody's own Spotify app.
    SpotifyId,
    /// The same for Discord.
    DiscordId,
    /// The search for songs.
    Song,
    /// Finds something in the library, or takes the link of a playlist.
    Lists,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    /// The search in what was copied.
    Clips,
    /// What is asked in the chat, the search among its conversations, and the name of one.
    Chat,
    ChatFind,
    ChatName,
    /// What somebody writes on a screenshot. The field is the picture itself.
    Caption,
    /// What went wrong, and what somebody was doing.
    BugWhat,
    BugDoing,
    /// The keys of those who answer.
    ClaudeKey,
    ChatGptKey,
    GeminiKey,
    /// The name of a workspace.
    Space,
    /// The name of a preset of BetterTrumpet.
    Preset,
    /// The name of a folder of Start.
    Folder,
}

impl Field {
    /// What stands in it before anybody has written anything.
    pub fn blank(self) -> TextBox {
        if self.tall() {
            TextBox::tall("")
        } else {
            TextBox::default()
        }
    }
    /// It has room for more than a line.
    pub fn tall(self) -> bool {
        matches!(self, Self::Chat | Self::BugWhat | Self::BugDoing | Self::Caption)
    }
    pub fn secret(self) -> bool {
        matches!(self, Self::MailPassword | Self::WifiPassword | Self::ClaudeKey | Self::ChatGptKey | Self::GeminiKey)
    }
}

/// How loud an app is, said for a moment on one screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub app: String,
    /// What else goes along with it, or where it plays.
    pub note: Option<String>,
    pub monitor: isize,
    /// `None`: there is nothing to hear of it.
    pub loud: Option<smooth_core::mixer::Loud>,
    /// In the place of the music, and not above the app.
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    /// Of the music, whoever has it.
    Music,
    Seek,
    Tint,
    IconSize,
    /// The themes, one after the other.
    Theme,
    /// How close the picture is that is being cut, and which part of the film.
    Zoom,
    Part(smooth_core::backdrop::End),
    /// One of the three in the welcome. Nothing gets louder by it.
    Tour(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    Hibernate,
    /// To the picture where somebody else can sign in. This one goes on underneath.
    SwitchUser,
    /// The other computer lets go of this one, where everything goes on.
    Disconnect,
    SignOut,
    Restart,
    ShutDown,
    /// Install what waits first.
    UpdateRestart,
    UpdateShutDown,
}

/// Connecting Spotify, step by step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Connecting {
    Start,
    Step(music::Step),
    Next,
    Leave,
    /// A page of Spotify, in the browser.
    Page(&'static str),
    Copy(&'static str),
    /// Open the page where it is allowed, and wait.
    Allow,
    /// The same page once more.
    Reopen,
    Cancel,
    Disconnect,
}

/// Connecting Discord, step by step, to see who is in the call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joining {
    Start,
    /// It is connected, and shall choose the devices, too.
    More,
    Step(company::Step),
    Next,
    Leave,
    /// The page where apps are made, in the browser.
    Page,
    Copy(&'static str),
    /// Let Discord ask, and wait.
    Allow,
    Cancel,
    Disconnect,
}

/// About the words of the song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lyric {
    /// Show them in the panel of the music, or what was there before.
    Open(bool),
    /// Yes, look for them.
    Allow,
    /// Play the song from this line on.
    Go(usize),
    /// So many milliseconds later.
    Shift(i32),
    Tune,
    Again,
}
/// Setting up the extension for YouTube Music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tubing {
    Start,
    /// The page with the extensions is open, whatever we can see.
    Next,
    Leave,
    /// More about this step, or less.
    Help,
    Copy(Copied),
    /// Open YouTube Music, or load its tabs again.
    Music,
    Refresh,
    /// Never offer it again.
    Refuse,
    Remove,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copied {
    Address,
    Folder,
}
/// The steps of that. What leads from one to the next is in `adding.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// It comes from the store. Nobody gets here as long as it is not there.
    Store,
    /// Type the address of the page with the extensions.
    #[default]
    Paste,
    /// Drop the block on it.
    Drop,
    Met(Met),
}
/// The extension is in the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Met {
    Yes,
    /// YouTube Music is not open.
    Shut,
    /// It is open, and knows nothing of the extension. Then it loads again.
    Deaf,
    Wait,
}
/// Why there is help.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    Asked,
    /// Nothing has happened for a while.
    Slow,
    /// The block was dropped, and nothing came of it.
    Missed,
    /// The developer mode is off. We have seen what the browser does then.
    Off,
}
/// Where somebody has got to with that.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebGuide {
    pub step: Step,
    pub browser: smooth_core::browsers::Browser,
    pub exe: String,
    pub help: Option<Stuck>,
    pub copied: Option<Copied>,
    /// The block hangs on the pointer.
    pub held: bool,
    /// The browser may have got it.
    pub tried: bool,
    /// How far the small picture is.
    pub beat: usize,
    /// Something fills the screen, and it comes back after that.
    pub aside: bool,
}
/// Looking around in Spotify, inside the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Walk {
    Open(Card),
    Back,
    Only(Only),
    /// Search for these words.
    Find(String),
    /// Forget the recent searches.
    Forget,
    /// Play it in any order.
    Mix(String),
    /// The library: playlists or albums.
    Shelf(smooth_core::library::Shelf),
    /// Add a playlist to those Spotify lists, and take it off again.
    Keep(String),
    Drop(String),
    /// Add the one whose link was copied.
    Paste,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;
pub type RowChange = Rc<dyn Fn(&mut Row)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    /// Some music: where somebody listens to it.
    PutOn,
    /// The theme with this number.
    Wear(usize),
    Open(What),
    Toggle(What),
    WindowsStart,
    Close,
    /// The tools come out beside their button, or go back; and one of them is used.
    Toolbox,
    Use(crate::toolbox::Tool),
    /// Choose a key for it.
    Hear(crate::toolbox::Tool),
    /// Choose where screenshots are saved.
    ShotFolder,
    /// The tools of a screenshot, in the bar.
    Shoot(crate::shoot::Shooting),
    /// Dictation.
    Speak(crate::dictation::Speak),
    /// Put the window of the settings away.
    Minimize,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    /// One of `tools::TOOLS`, and whether as an administrator.
    Tool(usize, bool),
    NewWindow(String),
    /// A task or a file from the list of that app.
    Jump(String, Rc<crate::jumps::Jump>),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    /// Close one of the hungriest programs, by its file.
    Program(smooth_core::closing::Step, String),
    Window(isize),
    ShowDesktop,
    /// Type with this layout.
    Keyboard(isize),
    CloseWindow(isize),
    Frame(crate::frames::Framing),
    Media(os::media::Cmd),
    /// Mute or deafen in that window of Discord: on or off.
    Discord(isize, smooth_core::voice::Switch, bool),
    /// Leave the call in that window of it.
    HangUp(isize),
    Timer(i64),
    Focus,
    /// A session of so many minutes.
    FocusFor(i64),
    TimerPause,
    TimerStop,
    /// So many seconds more.
    TimerMore(i64),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    /// Copy the words in that picture of the list.
    StashRead(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// A click on an entry: pasted, or selected with Ctrl, with Shift, and while others are.
    StashRow(u64),
    /// The mark on its card.
    StashCheck(u64),
    /// Look at it from close by, or no longer.
    StashCloser(u64),
    /// Show a password as long as the list is open, or no longer.
    StashSee(u64),
    /// This is a password, or it is none.
    StashSecret(u64, bool),
    Emoji(crate::emoji::Emojing),
    Awake(crate::awake::Waking),
    PickAll,
    PickNone,
    PickPaste,
    PickCopy,
    PickPin,
    PickDelete,
    /// Bring back what was just deleted.
    StashUndo,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    Noting(crate::notes::Noting),
    CopyCode,
    /// Open the link that is offered. It is not in here: nothing may write it down.
    Follow,
    Day(Date),
    Cal(crate::calendar::Diary),
    /// Something about the folders of Start.
    Pins(crate::pins::Pin),
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    DisconnectMail(String),
    /// Something in the panel with the mailboxes.
    Post(crate::post::Post),
    /// Something for Spotify to do.
    Song(Ask),
    SongTab(music::Tab),
    /// Back from the lists to the face of the player.
    Face,
    /// Ask for the list on show once more.
    SongAgain,
    Walk(Walk),
    Tubing(Tubing),
    /// Show something in Spotify itself: a song, an album, a playlist.
    SongShow(String),
    /// Bring the player forward.
    ShowPlayer,
    /// Pin a playlist to the bar, or take it off again.
    PinList(smooth_core::spotify::Playlist),
    /// The bar shows the pinned playlists. Without any it leads to where they are pinned.
    ShowLists,
    Lyrics(Lyric),
    Chat(crate::chat::Chatting),
    Connecting(Connecting),
    Joining(Joining),
    Report(crate::report::Reporting),
    /// Take this microphone (`true`) or output for calls.
    Line(bool, String),
    /// Open or close something in the settings that is folded away, by its name.
    Unfold(&'static str),
    /// All limits of one subscription, by the account it goes by.
    UnfoldLimit(String),
    /// Open Start with these words in the search, as if somebody had typed them.
    Try(&'static str),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    /// Connect a paired device, or let it go.
    Device(String, bool),
    /// Connect a VPN of Windows, or let it go.
    Vpn(String, bool),
    /// Share the connection.
    Share(bool),
    /// Show the password for that, or hide it again.
    ShareKey(bool),
    /// See again who shares it.
    Guests,
    /// Switch all radios off, or those on again that were.
    Silent(bool),
    Connect(String, bool),
    /// Forget a network, or join it by itself or not.
    Network(os::net::Cmd),
    Disconnect,
    Output(String),
    /// The microphone to use.
    Input(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    MuteMusic,
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    Trumpet(smooth_core::trumpet::Wish),
    /// Send an app, or the program with this path, to the output with this id.
    Route(String, String),
    StartTrumpet,
    /// Show the outputs an app can be sent to, right under it, or fold them up again.
    /// Ask for the name of a new preset, or leave that.
    PresetName(bool),
    /// The settings of BetterTrumpet, and its own mixer.
    TrumpetSettings,
    TrumpetMixer,
    /// Its widget on the bar: yes or no.
    TrumpetOffer(bool),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    /// Something Windows can be set to, by its page.
    Setting(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    /// The widgets of the screen where it was clicked, and of the others if that counts for all of them.
    Row(RowChange),
    /// The settings of the bar are about this screen now.
    Desk(isize),
    /// Only the apps and the clock on the other screens, or leave them as they are.
    Lighten(bool),
    /// Something on the card of the very first start.
    Tour(Go),
    Answer(Answer),
    /// What is arranged counts for this screen or for all of them.
    Reach(Reach),
    Autostart(bool),
    /// The licences of what is by others, as a text.
    Notices,
    /// Install this copy, and go on from there.
    Install,
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    /// This page of the notes of a version.
    Notes(usize),
    /// Whether they want to go through the new welcome, which one page of them asks.
    Again(bool),
    /// The packet in the bar, or what it says, was clicked: whatever is next on the way to the new version.
    Packet,
    /// It goes away until the next version.
    HushPacket,
    ColorPicker,
    Quit,
    RestartExplorer,
    /// Begin to arrange the widgets, or be done with it.
    Arrange(bool),
    /// Give a widget its next size.
    Resize(Island),
    Resume(crate::resume::Reply),
    /// What somebody puts over Start.
    Back(crate::backs::Back),
    Space(crate::spaces::Spacing),
    Arrival(crate::arrivals::Arriving),
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

/// What is asked before anything of Windows changes, see `asking.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub question: smooth_core::asking::Question,
    /// The version beside this one has settings that could be brought over, and they are wanted.
    pub offers: bool,
    pub brings: bool,
    pub stay: smooth_core::asking::Stay,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    There(smooth_core::asking::Place),
    /// With the settings of the other version, or without.
    Bring,
    /// These keys stay with Windows, and the others do not.
    Keys(smooth_core::asking::Stay),
    /// This one, and not the other.
    This,
    /// Neither yes nor no: the program closes.
    Leave,
}

/// Where somebody is in the questions of the very first start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tour {
    pub at: smooth_core::tour::Moment,
    /// It is to start with Windows. That is only seen to at the end.
    pub boot: bool,
    /// Somebody has said so, or that it is not to.
    pub said: bool,
    /// All of the widgets are shown, and not only the first few.
    pub more: bool,
    /// The widget that was put on the bar last, whose size can be chosen.
    pub size: Option<Island>,
    /// The code in the letter has been copied, and the popper has gone off.
    pub copied: bool,
    pub fired: bool,
    /// How loud the three apps are that are not there.
    pub levels: [f32; 3],
    /// Which line of the song it is at.
    pub line: u8,
    /// Where the music comes from, once that was said: YouTube Music, Spotify, or somewhere else.
    pub source: Option<u8>,
    /// It has made room for another window, and only the block is left.
    pub away: bool,
    /// Something else was opened from the bar, and it is back when that closes.
    pub folded: bool,
    /// It has come back by itself while another window has the keyboard, and leaves it there.
    pub quiet: bool,
    /// This copy has just been installed out of the welcome.
    pub fresh: bool,
    /// The paper is off the block, which nobody does under the bar of the copy before.
    pub opened: bool,
    pub file: Leftover,
    /// Somebody who knows it goes through it once more. All of it begins as it is, nothing is written down on the way, and it may end
    /// at any moment as if it had never been there.
    pub again: bool,
}
impl Tour {
    /// It is to be seen, and not only the block.
    pub fn stands(&self) -> bool {
        !self.away && !self.folded
    }
}
/// What was downloaded, once it is of no more use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leftover {
    #[default]
    None,
    There,
    /// On its way to the recycle bin, as soon as nothing uses it any more.
    Going,
}
/// What can be done there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    Next,
    Back,
    To(smooth_core::tour::Moment),
    Skip,
    /// This widget on the bar, or off it.
    Put(Island, bool),
    More,
    Size(Option<Island>),
    /// Where the music comes from: YouTube Music, Spotify, or somewhere else.
    Source(u8),
    /// The way to connect that.
    Connect,
    Code,
    Fire,
    Mailbox,
    Site,
    Others(smooth_core::tour::Choice),
    Boot,
    /// The copy in the programs goes on from here.
    Install,
    /// What was downloaded goes to the recycle bin.
    Bin,
}

/// A strip of the wallpaper, with its darkest and its lightest part.
#[derive(Clone)]
pub struct Scene {
    pub map: Rc<Bitmap>,
    pub ends: smooth_core::cover::Ends,
    pub monitor: isize,
    /// Made for this place, and not the small picture there always is.
    pub sharp: bool,
    /// Something of their own.
    pub own: Option<smooth_core::backdrop::Own>,
}
impl Scene {
    /// So small that it can stay in memory while Start is closed.
    pub fn light(&self) -> bool {
        self.own.is_some() || self.map.bgra.len() <= 1_500_000
    }
}
#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    /// The same on the clock on the wall, in local seconds.
    pub till: i64,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    /// `now`: what the clock on the wall says.
    pub fn new(total: i64, left: Duration, focus: bool, now: i64) -> Timer {
        Timer { total, ends: Instant::now() + left, till: now + left.as_secs_f64().round() as i64, paused: None, focus }
    }
    /// Stop for a while, or go on.
    pub fn pause(&mut self, now: i64) {
        match self.paused.take() {
            Some(left) => *self = Timer::new(self.total, left, self.focus, now),
            None => self.paused = Some(self.left()),
        }
    }
    pub fn more(&mut self, secs: i64) {
        let by = Duration::from_secs(secs as u64);
        (self.total, self.ends, self.till) = (self.total + secs, self.ends + by, self.till + secs);
        self.paused = self.paused.map(|left| left + by);
    }
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// A picture of the list that is being read, or could not be.
pub struct Reading {
    pub id: u64,
    pub why: Option<NoWords>,
}
/// Why a picture gave no text.
pub enum NoWords {
    None,
    NoLanguage,
    /// What Windows answered.
    Unreadable(String),
}
impl NoWords {
    /// What happened, and what there is to add.
    pub fn says(&self) -> (&'static str, String) {
        match self {
            NoWords::None => (smooth_core::i18n::tr("No text in this picture"), String::new()),
            NoWords::NoLanguage => (smooth_core::i18n::tr("Windows cannot read your languages yet"), smooth_core::i18n::tr("Add text recognition in the Windows settings").into()),
            NoWords::Unreadable(e) => (smooth_core::i18n::tr("Windows could not read this picture"), e.clone()),
        }
    }
}

/// Something said beside the clock for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    /// Somebody was muted, and a click takes it back.
    Unmute,
    /// Several came while nobody was there, and a click opens the list.
    List,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
    /// This version is new here, and nobody has looked yet at what it brought.
    pub news: bool,
    /// That: all versions since the one before, the newest first.
    pub papers: Vec<Paper>,
    /// Somebody does not want to see the packet until the version after this one.
    pub hushed: bool,
    /// Why one that is ready has to wait.
    pub why: Option<&'static str>,
    /// The block has its place already, but has not landed there yet.
    pub landing: bool,
    /// Which page of the notes is there, how often one has come up since they were opened, and whether the next one comes by itself.
    pub page: usize,
    pub turn: u32,
    pub runs: bool,
    /// One of the pages asks whether they want to go through the new welcome; see `Memory::asks_again`.
    pub asks: bool,
}
/// What stands at the end of the bar, if anything does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// A packet: there is a new version.
    Offer,
    /// So much of its paper is gone.
    Loading(f32),
    /// Unwrapped. It waits for a better moment, or for a click.
    Held,
    /// It melts: this copy is about to end.
    Restarting,
    /// The bare block: this is the new version.
    News,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// It lies beside this one, checked, and nothing has changed yet.
    Held,
    /// It takes the place of this one, which is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
    pub fn sign(&self) -> Option<Sign> {
        match self.stage {
            Stage::Fetching(v) => Some(Sign::Loading(v)),
            Stage::Held => Some(Sign::Held),
            Stage::Ready => Some(Sign::Restarting),
            _ if self.newer().is_some() && !self.hushed => Some(Sign::Offer),
            _ => self.news.then_some(Sign::News),
        }
    }
    /// What the bar says about it when somebody points there: a line, and one below it.
    pub fn tells(&self) -> Option<(String, String)> {
        let version = self.newer().map_or(String::new(), |r| r.version.to_string());
        let size = |part: f32| {
            let of = self.newer().map_or(0.0, |r| r.size as f64 / 1e6);
            (crate::views::megabytes(of * part as f64), crate::views::megabytes(of))
        };
        Some(match self.sign()? {
            Sign::Offer => match &self.stage {
                Stage::Failed(e) => (tr("The update did not work").into(), e.clone()),
                _ => (tr("Update {}").replace("{}", &version), tr("{} MB, one click is enough").replace("{}", &size(1.0).1)),
            },
            Sign::Loading(v) => (tr("{} of {} MB").replacen("{}", &size(v).0, 1).replacen("{}", &size(v).1, 1), tr("Click to cancel").into()),
            Sign::Held => {
                (tr("The update is ready").into(), format!("{}{}", self.why.map_or(String::new(), |b| if b.ends_with('。') { b.into() } else { format!("{b} ") }), tr("Click to restart the bar.")))
            }
            Sign::Restarting => (tr("The bar restarts").into(), tr("Your windows do not move").into()),
            Sign::News => (tr("ButterSmooth {} is installed").replace("{}", &Version::own().to_string()), tr("See what is new").into()),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    /// Without a click, because somebody wants it so.
    pub by_itself: bool,
    pub until: Instant,
    /// It came with a mail.
    pub mail: bool,
    /// No code, but the one link a mail was sent for. Then there are no digits, and "copied" means that it was opened.
    pub way: Option<Way>,
}
/// Such a link, and the message it stands in.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub pass: Pass,
    pub user: String,
    pub uid: u32,
    /// It came in the place of another offer, and is not opened before this.
    pub calm: Option<Instant>,
}

/// The pointer rests on the music in the bar, so it shows its buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    /// The screen they are on.
    pub monitor: isize,
    /// How wide the widget was. It stays that way, whatever the next song is called.
    pub w: f32,
    /// How far they have come. Always 1, except in pictures: movements belong to the compositor.
    pub at: f32,
}

/// What the wide music widget offers beside the song that plays: a song that comes after it, or a playlist. `App::next_songs`
/// keeps `State::up_next` up to date.
#[derive(Clone)]
pub struct Next {
    /// The same for as long as it is there, wherever it is. A song that plays next takes it along.
    pub key: String,
    /// Its address at Spotify.
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Rc<Bitmap>>,
    /// It was clicked and is on its way.
    pub going: bool,
    /// This playlist is the one that plays.
    pub plays: bool,
    /// Spotify does not have it any more.
    pub gone: bool,
}
/// Something that shows more of itself while it is pointed at.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    /// One of the places in the wide music widget of that screen.
    Offer(isize, usize),
    /// A playlist in the panel.
    List(String),
    /// One of the looks of the clock in the settings.
    Face(smooth_core::config::Face),
    /// The small picture in the guide to the extension.
    Peek,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,
    /// The picture of the account, if there is one.
    pub portrait: Option<String>,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    /// What programs put on their taskbar buttons, by window.
    pub badges: HashMap<isize, Rc<Bitmap>>,
    /// How far programs say they are, by window, and which apps have just come to a good end, until when that is shown.
    pub loads: BTreeMap<isize, Load>,
    /// What the app has to offer whose menu is open.
    pub jumps: Option<crate::jumps::Jumps>,
    pub finished: HashMap<String, Instant>,
    pub tasks: Vec<Task>,
    /// How the windows were that the open menu is about, when it opened.
    pub frames: Vec<(isize, os::frames::Frame)>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    /// How often one of them was looked at, see `Bitmap::asked`.
    pub looks: std::cell::Cell<u64>,
    pub wanted: RefCell<HashSet<String>>,
    /// The small tip that is on show, and whether there was room for its line where it was painted last.
    pub tip: Option<smooth_core::tips::Tip>,
    pub tip_fits: std::cell::Cell<bool>,
    /// The end of a list from Spotify can be seen, and there is more of it.
    pub more: std::cell::Cell<bool>,

    /// It came as a package, from the Store: there Windows installs, renews and removes it.
    pub packaged: bool,
    /// The questions of the very first start, as long as they are not over.
    pub asked: Option<Asked>,
    pub tour: Option<Tour>,
    pub toolbox: crate::toolbox::Toolbox,
    /// The screen on which the bar is something else, and what.
    pub guise: Option<(isize, crate::guise::Guise)>,
    pub shoot: crate::shoot::Shoot,
    pub voice: crate::dictation::Voice,
    /// Who asks or tells something in the place of the music.
    pub guests: crate::resume::Guests,
    pub arrivals: crate::arrivals::Arrivals,
    pub spaces: smooth_core::spaces::Spaces,
    /// A workspace that is being named.
    pub naming: Option<crate::spaces::Naming>,
    /// What was done to one of them, as long as it can be taken back.
    pub gone_space: Option<crate::spaces::Before>,
    pub track: Option<os::media::Track>,
    /// The words of it.
    pub lyrics: crate::lyrics::Lyrics,
    pub chat: crate::chat::Chat,
    pub controls: Option<Controls>,
    /// What the wide music widget offers. A place can be empty for a moment; without any there is nothing to offer.
    pub up_next: Vec<Option<Next>>,
    /// Those are playlists, not the next songs.
    pub lists: bool,
    /// They belong to something that is over, so a click on them would do something else than it says.
    pub stale: bool,
    /// Who is who on that row of covers. The song that plays is one of them.
    pub train: smooth_core::train::Train,
    /// Its cover as Spotify has it, for as long as the player has not handed over its own, and the colour of that.
    pub song_cover: Option<(Rc<Bitmap>, Option<Color>)>,
    /// The colours of the covers from Spotify.
    pub tints: HashMap<String, Option<Color>>,
    pub over: Option<Over>,
    /// The same for the keyboard, which can be somewhere else.
    pub kept: Option<Over>,
    /// The screen on which the widgets are being arranged.
    pub arranging: Option<isize>,
    /// What is changed there counts for that screen, or for all of them.
    pub reach: Reach,
    /// Letting go now would join these: the one in the hand, the one it is over, and whether on the right of that.
    pub joining: Option<(Island, Island, bool)>,
    /// The one that hangs on the pointer meanwhile.
    pub held: Option<Island>,
    /// The panel is about the song itself, as large as it can be, and not about Spotify.
    pub large: bool,
    pub players: Vec<os::media::Player>,
    /// What Discord says of its switches, while its preview is open.
    pub discord: Option<smooth_core::voice::Says>,
    /// Who else is in the call, if somebody has connected that. It is never written down.
    pub company: company::Company,
    /// The devices of the call, and how loud its two ends are, in bars.
    pub line: Option<os::line::Sides>,
    /// The same as Discord has it, while it lets us choose there.
    pub theirs: Option<os::line::Sides>,
    pub levels: [u8; 2],
    /// The call that goes on, as long as its widget is in the bar.
    pub call: Option<smooth_core::call::Talk>,
    /// The sites on which these play, by app and title: known once the window has said so.
    pub sites: HashMap<(String, String), &'static str>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub sound: os::audio::Sound,
    pub trumpet: crate::trumpet::Trumpet,
    /// How loud the apps in the mixer are right now. Nobody asks unless it is open.
    pub peaks: os::audio::Peaks,
    pub mixer: bool,
    /// Since when a slider is held: what it says is where the finger is.
    pub sliding: Option<Instant>,
    pub net: os::net::Net,
    pub links: smooth_core::links::Links,
    /// The password of the shared connection, only for as long as somebody looks at it.
    pub share_key: Option<String>,
    /// The page of the control centre that led to this one.
    pub quick_back: Quick,
    pub devices: Vec<os::devices::Device>,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,
    /// What the keyboard types; without any layouts while nobody wants to know.
    pub keyboard: os::keyboard::Now,
    /// Which ways to leave the computer can be offered. Asked when a menu or Start opens.
    pub can: os::session::Can,
    /// Which tools of Windows are on this computer. Looked for when Start opens.
    pub tools: crate::tools::There,
    /// How many layouts there are to choose from.
    pub languages: usize,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    /// How full the memory and how busy the first drive was. Only kept while a wide widget shows it.
    pub memory: VecDeque<f32>,
    pub disk: VecDeque<f32>,
    pub top: smooth_core::closing::Rows,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub noted: crate::notes::Noted,
    /// Those that somebody has seen in their panel. The bell counts the rest.
    pub seen: HashSet<u32>,
    pub toast: Option<Toast>,
    pub reading: Option<Reading>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    /// The chip beside the clock that the pointer is on.
    pub on_chip: Option<centre::Thing>,
    /// The screen on whose bar the timer is pointed at, or has the keyboard: its words give way to its buttons there.
    pub on_timer: Option<isize>,
    pub volume_until: Option<Instant>,
    /// And that of one app.
    pub level: Option<Level>,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    /// When it came, in seconds.
    pub weather_at: i64,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    /// What the calendars that are followed call themselves.
    pub calendars: Vec<String>,
    pub cal: crate::calendar::Cal,
    pub pins: crate::pins::Pins,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub habits: smooth_core::habits::Habits,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    /// When each account was last seen being used, and when each of the limits last came back: account, what is limited,
    /// how long it is.
    pub using: HashMap<String, i64>,
    pub renewed: HashMap<(String, String, i64), i64>,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    /// What lies behind the time in Start.
    pub scene: Option<Scene>,
    pub backs: crate::backs::Backs,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    /// What Windows can be set to.
    pub settings: smooth_core::search::Catalog,
    /// Folders and files at hand, and what the index of Windows found last.
    pub near: Vec<os::files::Near>,
    pub files: os::files::Found,
    /// How much higher an app comes because it is often used.
    pub usual: HashMap<String, i32>,
    /// The height the results had since the first letter: it grows, but nothing shrinks and grows again while typing.
    pub tall: f32,
    pub timer: Option<Timer>,
    /// The screen is kept on.
    pub awake: Option<smooth_core::store::Awake>,

    // The interface itself.
    pub day: Date,
    /// How often the computer has slept or its clock was set. The large clock looks at the time again.
    pub clock_set: u32,
    /// About where the computer is, by its time zone.
    pub place: smooth_core::sun::Place,
    pub drafts: BTreeMap<Field, TextBox>,
    pub mail: HashMap<String, os::mail::Status>,
    pub mail_error: Option<&'static str>,
    /// What came in, as far as it is known.
    pub post: crate::post::Postbox,
    /// What is unfolded in the settings; the one opened last stands last. Another page begins folded.
    pub unfolded: Vec<&'static str>,
    /// The same for the accounts in the panel of the AI limits, which opens with all of them folded.
    pub limits_open: Vec<String>,
    /// Somebody is writing about something that went wrong.
    pub report: Option<Box<crate::report::Report>>,
    /// Somebody is adding a mailbox. It outlasts the panel, which closes when a page opens in the browser.
    pub guide: Option<Guide>,
    /// Spotify: how it is connected, and what it said.
    pub music: Music,
    /// The panel is about Spotify. It stays that way while it is open, whatever else begins to play.
    pub mini: bool,
    /// The panel shows the song, the way that was chosen, and not its lists.
    pub face: bool,
    /// The same panel, but about YouTube Music.
    pub at_web: bool,
    /// YouTube Music, as our extension in the browser tells of it.
    pub web: Music,
    /// What it said last.
    pub web_now: Option<Box<smooth_core::tube::Now>>,
    /// What the player in the tab does, if the extension there says it.
    pub web_play: Option<Box<smooth_core::tube::Play>>,
    /// How loud the music is, and whose volume that is.
    pub tune: crate::tune::Tune,
    pub web_guide: Option<WebGuide>,
    /// The extension in the browser is an older one than ours, and cannot load the new one by itself.
    pub web_old: bool,
    /// It has just done so.
    pub web_new: bool,
    /// We have gone, and the extension is still in the browser.
    pub web_left: bool,
    /// Somebody adds it, or may have done so without a word from it yet. So we listen.
    pub web_wait: bool,
    /// They have just said that they do not want it.
    pub web_no: bool,
    /// Where somebody signs in at the moment.
    pub sign_in: Option<String>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    /// The entries of the clipboard list that are selected together, and where a range of them begins.
    pub picked: Vec<u64>,
    pub anchor: Option<u64>,
    /// The pointer is what chose the entry of the list.
    pub pointing: bool,
    /// The chosen one is shown from close by.
    pub closer: bool,
    /// The arrows chose it, so a space is not one more letter of the search.
    pub steering: bool,
    pub row: crate::cards::Near,
    /// The other place of that panel.
    pub emoji: crate::emoji::Emojis,
    /// What was deleted a moment ago, one after the other.
    pub deleted: Vec<smooth_core::stash::Removed>,
    /// The list changed by what was done to it, not by typing: it may move.
    pub settled: bool,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    /// The windows of Alt+Tab, the last used one first, and the one in use at the end.
    pub switch: Vec<isize>,
    /// The screen Alt+Tab began on. It stays that one until Alt is let go.
    pub switch_at: Option<isize>,
    /// How large they were when Alt went down. Nothing moves about while it is held.
    pub shapes: Vec<(isize, (f32, f32))>,
    /// Those of them on other virtual desktops, and which one that is. Empty unless Windows is to show them too.
    pub far: Vec<(os::wins::Win, u32)>,
    /// What becomes of those that were closed there.
    pub closing: crate::parting::Closing,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    /// Where the widgets are on that one, for the page of the welcome.
    pub on_bar: RefCell<Vec<(Island, smooth_core::Rect)>>,
    /// The file this copy was installed from.
    pub leftover: Option<smooth_core::tour::Download>,
    /// All that are there, with a bar or without, and what each of them is known by.
    pub plugs: Vec<Plug>,
    /// The same, as large as they are and where they stand.
    pub displays: Vec<os::util::Monitor>,
    /// The one the settings of the bar are about, if somebody has chosen one.
    pub desk: Option<isize>,
    pub claude_ready: bool,
    pub autostart: bool,
    /// Who decides about that in a package, and whether the other version is still installed beside it.
    pub starts: Option<os::package::Starts>,
    pub neighbour: bool,
    /// Windows has said what plays, or that nothing does.
    pub heard_out: bool,
    /// This copy could be installed.
    pub loose: bool,
    /// And none is installed yet, so nothing can start with Windows.
    pub adrift: bool,
    pub installing: bool,
}

/// Where the time zone of Windows is.
pub fn place() -> smooth_core::sun::Place {
    let now = smooth_platform::util::now();
    smooth_core::sun::place(&smooth_platform::util::time_zone(), smooth_platform::util::to_local(now) - now)
}

pub fn look_at(looks: &std::cell::Cell<u64>, picture: &Bitmap) {
    looks.set(looks.get() + 1);
    picture.asked.set(looks.get());
}

/// An event of a day: start, end, title, place, index of an own event, link of the meeting.
pub type Entry = (i64, i64, String, String, Option<usize>, Option<String>);
impl State {
    /// Whether Alt+Tab only goes through the windows of one screen. With a single screen there is nothing to choose.
    pub fn switch_here(&self) -> bool {
        self.cfg.general.alt_tab_of == AltTabOf::Here && self.plugs.len() > 1
    }
    /// Whether anything may shine through at all. Windows decides that first: its transparency effects, a remote connection and battery saver.
    pub fn may_shine(&self) -> bool {
        self.look.transparency && !self.battery.is_some_and(|b| b.saver)
    }
    /// Whether the solid bar is of glass now.
    pub fn bar_shines(&self) -> bool {
        self.cfg.look.bar_clear && self.cfg.look.glass != smooth_core::config::Glass::Solid && self.may_shine()
    }
    /// The colours of these settings here: with what Windows says, and what hangs behind it all.
    pub fn colours(&self, look: &smooth_core::config::Look) -> Palette {
        let windows = self.look.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        smooth_core::theme::palette(look, smooth_core::theme::dark(look, self.look.dark), self.accent, windows)
    }
    /// The same on a plate that is always dark, as it lies over a screen that is dark as well.
    pub fn night(&self) -> Palette {
        let windows = self.look.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let dark = if self.pal.dark { self.pal } else { smooth_core::theme::palette(&self.cfg.look, true, self.accent, windows) };
        // As the row of a picture that floats: see `DARK` in `floats.rs`.
        Palette { solid: crate::shoot::DARK, rim: Color::WHITE.alpha(0.16), ..dark }
    }
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::BUTTER;
        let now = os::util::local_now();
        let connected = !cfg.music.spotify.is_empty();
        let somebody = !cfg.bar.discord.is_empty();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            portrait: None,
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            badges: Default::default(),
            loads: Default::default(),
            jumps: None,
            finished: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            looks: Default::default(),
            wanted: Default::default(),
            tip: None,
            tip_fits: Default::default(),
            more: Default::default(),
            packaged: false,
            asked: None,
            tour: None,
            toolbox: Default::default(),
            guise: None,
            shoot: Default::default(),
            voice: Default::default(),
            guests: Default::default(),
            arrivals: Default::default(),
            spaces: Default::default(),
            naming: None,
            gone_space: None,
            track: None,
            lyrics: Default::default(),
            chat: Default::default(),
            controls: None,
            up_next: vec![],
            lists: false,
            stale: false,
            train: Default::default(),
            song_cover: None,
            tints: Default::default(),
            over: None,
            kept: None,
            arranging: None,
            reach: Reach::Here,
            joining: None,
            held: None,
            players: vec![],
            discord: None,
            line: None,
            theirs: None,
            levels: [0; 2],
            company: company::Company { link: if somebody { company::Link::On } else { company::Link::Out }, ..Default::default() },
            call: None,
            large: false,
            sites: HashMap::new(),
            cover: None,
            sound: Default::default(),
            mixer: false,
            sliding: None,
            net: Default::default(),
            links: Default::default(),
            share_key: None,
            quick_back: Quick::Main,
            devices: vec![],
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            keyboard: Default::default(),
            can: Default::default(),
            tools: Default::default(),
            languages: 0,
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            memory: Default::default(),
            disk: Default::default(),
            top: Default::default(),
            notes: vec![],
            notes_denied: false,
            noted: Default::default(),
            seen: Default::default(),
            toast: None,
            reading: None,
            code: None,
            on_chip: None,
            on_timer: None,
            volume_until: None,
            level: None,
            trumpet: Default::default(),
            peaks: vec![],
            tray: vec![],
            weather: None,
            weather_at: 0,
            towns: vec![],
            events: vec![],
            calendars: vec![],
            cal: Default::default(),
            pins: Default::default(),
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            habits: Default::default(),
            accounts: vec![],
            found: Default::default(),
            using: HashMap::new(),
            renewed: HashMap::new(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            scene: None,
            backs: Default::default(),
            wallpapers: vec![],
            recent: vec![],
            settings: Default::default(),
            near: vec![],
            files: Default::default(),
            usual: HashMap::new(),
            tall: 0.0,
            timer: None,
            awake: None,
            day: Date::of(now),
            clock_set: 0,
            place: place(),
            drafts: Default::default(),
            report: None,
            mail: Default::default(),
            mail_error: None,
            post: Default::default(),
            unfolded: vec![],
            limits_open: vec![],
            guide: None,
            at_web: false,
            web: Music::web(),
            web_now: None,
            web_play: None,
            tune: Default::default(),
            web_guide: None,
            web_old: false,
            web_new: false,
            web_left: false,
            web_wait: false,
            web_no: false,
            music: Music::new(if connected { music::Link::On } else { music::Link::Out }),
            mini: false,
            face: false,
            sign_in: None,
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            picked: vec![],
            anchor: None,
            pointing: false,
            closer: false,
            steering: false,
            row: Default::default(),
            emoji: Default::default(),
            deleted: vec![],
            settled: false,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            switch_at: None,
            shapes: vec![],
            far: vec![],
            closing: Default::default(),
            monitor: 0,
            main: 0,
            on_bar: Default::default(),
            leftover: None,
            plugs: vec![],
            displays: vec![],
            frames: vec![],
            desk: None,
            claude_ready: false,
            autostart: false,
            starts: None,
            neighbour: false,
            heard_out: false,
            loose: false,
            adrift: false,
            installing: false,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// The app a player belongs to.
    pub fn player_app(&self, app: &str) -> Option<String> {
        let windows = self.wins.iter().filter_map(|w| Some((self.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
        smooth_core::tasks::media_owner(app, windows).map(String::from).or_else(|| self.app(app).map(|a| a.id.clone()))
    }
    /// What to call it: the site, if a browser plays one that is known.
    pub fn player_name(&self, app: &str, title: &str) -> String {
        self.site(app, title).map_or_else(|| self.app_name(&self.player_app(app).unwrap_or_else(|| app.into())), |s| s.to_string())
    }
    pub fn site(&self, app: &str, title: &str) -> Option<&'static str> {
        // The tab with our extension in it says so itself.
        if app == TUBE {
            return Some(TUBE);
        }
        self.sites.get(&(app.to_string(), title.to_string())).copied()
    }
    /// Windows shows no animations.
    pub fn still(&self) -> bool {
        !self.look.animations
    }
    /// YouTube Music plays, in a tab or as an app.
    pub fn tube(&self) -> bool {
        self.track.as_ref().is_some_and(|t| self.site(&t.app, &t.title) == Some(TUBE))
    }
    /// The picture that stands for a player: its mark if it is a site that has one here, or the icon of the app.
    pub fn player_icon(&self, app: &str, title: &str) -> String {
        if self.site(app, title) == Some(TUBE) {
            return crate::icons::TUBE.into();
        }
        self.player_app(app).unwrap_or_else(|| app.into())
    }
    /// What a player says, as it is shown: a song from YouTube Music has a square cover, and a title like on a record.
    pub fn dressed(&self, t: &os::media::Track) -> os::media::Track {
        let mut t = t.clone();
        for o in t.others.iter_mut().filter(|o| self.site(&o.app, &o.title) == Some(TUBE)) {
            (o.title, o.artist) = sites::song(&o.title, &o.artist);
        }
        if self.site(&t.app, &t.title) == Some(TUBE) {
            if t.key != os::media::TAB {
                (t.title, t.artist) = sites::song(&t.title, &t.artist);
                t.cover = t.square.clone().or(t.cover);
            }
            self.web_ways(&mut t);
        }
        t
    }
    /// The picture of what plays is that of a film.
    pub fn film(&self) -> bool {
        self.cover.as_ref().is_some_and(|c| smooth_core::thumb::is_film(c.0.w, c.0.h))
    }
    /// The song on this computer, if Spotify plays it.
    pub fn spotify(&self) -> Option<&os::media::Track> {
        self.track.as_ref().filter(|t| music::is_spotify(&t.app))
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    // The clipboard list. What this does to the program around it is in `clips.rs`.

    /// Look up what the list shows, and stay with what was selected.
    pub fn relist(&mut self) {
        let on = self.clips.get(self.selected).copied();
        self.clips = self.stash.find(self.draft(Field::Clips), self.sort);
        let at = on.and_then(|o| self.clips.iter().position(|c| *c == o));
        self.selected = at.unwrap_or(self.selected.min(self.clips.len().saturating_sub(1)));
        // Nothing stays selected out of sight: it would be deleted with the rest.
        self.picked.retain(|p| self.clips.contains(p));
        self.anchor = self.anchor.filter(|a| self.clips.contains(a));
    }
    pub fn toggle_pick(&mut self, id: u64) {
        match self.picked.iter().position(|p| *p == id) {
            Some(i) => _ = self.picked.remove(i),
            None => self.picked.push(id),
        }
        self.anchor = Some(id);
        if let Some(i) = self.clips.iter().position(|c| *c == id) {
            self.selected = i;
        }
        self.settled = true;
    }
    /// All from where the range begins to here.
    pub fn pick_to(&mut self, id: u64) {
        let at = |id| self.clips.iter().position(|c| *c == id);
        let Some(to) = at(id) else { return };
        let from = self.anchor.and_then(at).unwrap_or(0);
        self.anchor = self.clips.get(from).copied();
        self.picked = self.clips[from.min(to)..=from.max(to)].to_vec();
        (self.selected, self.settled) = (to, true);
    }
    /// Take these out of the list, to be brought back for a moment. `false`: none of them was in it.
    pub fn take_clips(&mut self, ids: &[u64]) -> bool {
        let gone = self.stash.take(ids);
        if gone.is_empty() {
            return false;
        }
        self.picked.retain(|p| !ids.contains(p));
        self.deleted.push(gone);
        self.settled = true;
        self.relist();
        true
    }
    pub fn bring_back(&mut self) {
        while let Some(gone) = self.deleted.pop() {
            self.stash.restore(gone);
        }
        self.settled = true;
        self.relist();
    }

    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    /// How large everything is, next to what the screen asks for.
    pub fn size(&self) -> f32 {
        self.cfg.general.size.with_text(self.look.text)
    }
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => {
                i.iter().for_each(|i| self.asked(i));
                i.clone()
            }
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// Somebody has just looked at this picture.
    pub fn asked(&self, picture: &Bitmap) {
        look_at(&self.looks, picture);
    }
    /// Let go of the pictures nobody has looked at for longest, until the large ones take no more than `most` bytes. Whatever is
    /// still in use will be asked for again; so that this is never seen, those in the bar stay.
    pub fn thin_pictures(&self, most: usize) {
        use crate::icons::{COVER, FACE, PERSON};
        const MANY: usize = 500;
        let mut icons = self.icons.borrow_mut();
        let large = |k: &str| [COVER, FACE, "preview:", "wall:"].iter().any(|p| k.starts_with(p));
        let bytes = |i: &Option<Rc<Bitmap>>| i.as_ref().map_or(0, |i| i.bgra.len());
        let mut sum: usize = icons.iter().filter(|(k, _)| large(k)).map(|(_, i)| bytes(i)).sum();
        // By a good part at once, or the next picture would have to go through all of them again.
        let mut over = if icons.len() > MANY { icons.len() - MANY * 4 / 5 } else { 0 };
        if sum <= most && over == 0 {
            return;
        }
        let asked = |i: &Option<Rc<Bitmap>>| i.as_ref().map_or(0, |i| i.asked.get());
        let mut old: Vec<(u64, String)> = icons.iter().filter(|(k, _)| !k.starts_with("tray:") && !k.starts_with(PERSON)).map(|(k, i)| (asked(i), k.clone())).collect();
        old.sort_unstable();
        for (_, k) in old {
            if over > 0 || sum > most && large(&k) {
                over = over.saturating_sub(1);
                let gone = icons.remove(&k);
                sum -= if large(&k) { gone.as_ref().map_or(0, bytes) } else { 0 };
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    /// Is `filed` what Windows made of `balloon`, a message that came with a tray icon? Another app with the same words
    /// is not meant; a sender that is no app has no name to borrow.
    pub fn same_message(&self, balloon: &os::notify::Note, filed: &os::notify::Note) -> bool {
        (&balloon.title, &balloon.body) == (&filed.title, &filed.body) && (balloon.at - filed.at).abs() <= 5 && self.may_be_from(&self.sender(balloon), filed)
    }
    /// Whether the sender of a balloon can be the one Windows filed a message under.
    pub fn may_be_from(&self, balloon: &str, filed: &os::notify::Note) -> bool {
        let from = self.sender(filed);
        from == balloon || self.app(&from).is_none()
    }
    /// The app a program is part of, or else the program itself.
    pub fn app_of(&self, exe: String) -> String {
        let apps: Vec<(&str, &str)> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        smooth_core::tasks::match_app("", &exe, &apps).map_or(exe, |i| self.apps[i].id.clone())
    }
    pub fn app_name(&self, id: &str) -> String {
        if id == SETTINGS {
            return smooth_core::i18n::tr("Settings").into();
        }
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    /// Whether Discord is among the programs.
    pub fn has_discord(&self) -> bool {
        self.apps.iter().any(|a| smooth_core::voice::is_discord(&a.id, &a.name))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows of the client that is called, or else of any.
    pub fn discords(&self) -> impl Iterator<Item = &os::wins::Win> {
        let exe = self.call.as_ref().map(|c| c.exe.as_str());
        self.wins.iter().filter(move |w| exe.map_or_else(|| smooth_core::voice::is_client(&w.exe), |e| e == w.exe))
    }
    /// The devices one can choose for the call: those of Discord, or else those of Windows.
    pub fn sides(&self) -> Option<&os::line::Sides> {
        self.theirs.as_ref().or(self.line.as_ref())
    }
    /// What brings Discord to the front, if it is anywhere.
    pub fn to_discord(&self) -> Act {
        let window = self.discords().next().map(|w| Act::Window(w.hwnd));
        // In the tray it has no window. It opens the one it has when it is started again.
        let app = || self.apps.iter().find(|a| smooth_core::voice::is_client(&a.target) || a.name == "Discord").map(|a| Act::App(a.id.clone()));
        window.or_else(app).or_else(|| self.call.as_ref().map(|c| Act::Url(c.exe.clone()))).unwrap_or(Act::None)
    }
    /// Of the windows of an app (`windows_on`) those that are Discord's own.
    pub fn discord_on(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.windows_on(id, monitor).iter().filter(|w| smooth_core::voice::is_client(&w.exe)).map(|w| w.hwnd).collect()
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// All that goes on right now and deserves a place beside the clock.
    pub fn things(&self) -> Vec<centre::Thing> {
        let now = Instant::now();
        // One of the agents has just spoken up: that says it already.
        let told = self.toast.as_ref().is_some_and(|t| t.until > now && matches!(t.to, To::Thread(_)));
        let mut v = vec![];
        let mut add = |t, on: bool| {
            if on {
                v.push(t)
            }
        };
        add(centre::Thing::Code, self.offer().is_some_and(|c| c.until > now));
        add(centre::Thing::Message, self.toast.as_ref().is_some_and(|t| t.until > now));
        add(centre::Thing::Timer, self.timer.is_some());
        add(centre::Thing::Event, self.near_event().is_some());
        add(centre::Thing::Agents, !self.busy_agents().is_empty() && !told);
        v
    }
    /// What stands beside the clock of this screen, if there is all the room in the world.
    pub fn chips(&self, monitor: isize) -> Vec<centre::Thing> {
        // What pops up would be in the way of whoever is arranging. It waits in the centre with the others.
        if self.arranges(monitor) {
            return vec![];
        }
        centre::chips(&self.things(), self.on_chip, centre::Room::Full)
    }
    /// The code or the link that is offered. Of a code only dots are seen while somebody records the screen; a link cannot be used
    /// unseen, as the browser shows all of it. So it is not there, and comes back if there is still time.
    pub fn offer(&self) -> Option<&Code> {
        self.code.as_ref().filter(|c| c.way.is_none() || !self.watched())
    }
    /// A code has just come with a mail, and the widget of the mail is on the bar to say so. Beside the clock it would stand
    /// there a second time.
    pub fn code_by_mail(&self, monitor: isize) -> bool {
        let now = Instant::now();
        self.offer().is_some_and(|c| c.mail && c.until > now) && self.row_on(monitor).has(Island::Mail) && !self.arranges(monitor)
    }
    /// There is more than one mailbox, so it matters which one a mail came to.
    pub fn several(&self) -> bool {
        self.cfg.mail.accounts.iter().filter(|a| a.enabled).count() > 1
    }
    pub fn box_name(&self, user: &str) -> String {
        let all = &self.cfg.mail.accounts;
        all.iter().position(|a| a.user == user).map_or(String::new(), |i| smooth_core::boxes::names(all).swap_remove(i))
    }
    /// The inbox belongs to its widget, not to the clock. On a screen without that widget it is a page of the clock's panel.
    pub fn mail_apart(&self) -> bool {
        self.post.apart && self.row_on(self.monitor).has(Island::Mail)
    }
    /// The volume has just changed, so it is shown for a moment.
    pub fn volume_shown(&self) -> bool {
        self.volume_until.is_some_and(|t| t > Instant::now())
    }
    /// Another program records the screen: then it is not said who writes, nor what.
    pub fn watched(&self) -> bool {
        !self.in_use.screen.is_empty()
    }
    /// Is there music in the bar?
    pub fn plays(&self) -> bool {
        self.track.is_some()
    }
    /// Nothing plays, and the widget is a button that leads to some music.
    pub fn puts_on(&self) -> bool {
        self.heard_out && self.track.is_none() && !self.only_pins() && self.cfg.music.idle == smooth_core::config::Idle::Button
    }
    /// Nothing plays, but there are playlists pinned to the bar to begin with.
    pub fn only_pins(&self) -> bool {
        self.track.is_none() && self.lists && !self.up_next.is_empty()
    }
    /// The controls of the music, if they are what the bar of this screen shows.
    pub fn controls_on(&self, monitor: isize) -> Option<&Controls> {
        self.controls.as_ref().filter(|c| c.monitor == monitor && self.track.is_some() && self.guest_on(monitor).is_none())
    }
    /// Who stands in the place of the music on this screen, if that has one. Whoever arranges the bar wants to see the bar.
    pub fn guest_on(&self, monitor: isize) -> Option<Guest> {
        let here = || self.guests.others.as_ref().filter(|o| o.0 == monitor).map(|_| Guest::Others);
        self.guests.first().or_else(here).filter(|_| !self.arranges(monitor) && self.row_on(monitor).has(Island::Music))
    }
    /// Are the widgets of this screen being arranged?
    pub fn arranges(&self, monitor: isize) -> bool {
        self.arranging == Some(monitor)
    }
    /// The widgets of a screen, as they were chosen for it.
    pub fn row_on(&self, monitor: isize) -> &Row {
        self.cfg.bar.row_on(&self.plugs, monitor)
    }
    /// The size chosen for a widget there.
    pub fn width_on(&self, monitor: isize, i: Island) -> Width {
        self.row_on(monitor).width(i)
    }
    /// Is it on the bar of any screen?
    pub fn anywhere(&self, i: Island) -> bool {
        self.cfg.bar.anywhere(&self.plugs, i)
    }
    /// It cannot be taken off the bar of this screen: the apps and the clock nowhere, the music not off the main one.
    pub fn keeps(&self, monitor: isize, i: Island) -> bool {
        i.fixed() && !(i == Island::Music && self.other_screen(monitor))
    }
    /// It is there, and it is not the main one.
    pub fn other_screen(&self, monitor: isize) -> bool {
        self.plugs.iter().any(|p| p.monitor == monitor && !p.main)
    }
    /// The screen the settings of the bar are about: the main one until another one is chosen.
    pub fn on_desk(&self) -> isize {
        self.desk.filter(|d| self.plugs.iter().any(|p| p.monitor == *d)).unwrap_or(self.main)
    }
    /// What is done with the widgets of the screen that is being arranged counts for this one, too.
    pub fn goes_along(&self, monitor: isize) -> bool {
        let Some(m) = self.arranging.filter(|m| *m != monitor && self.reach == Reach::Here) else { return true };
        let bar = &self.cfg.bar;
        bar.follows(&self.plugs, monitor) && !self.other_screen(m)
    }
    /// The widgets of a screen as they are to be seen: also what letting go of one would make of them.
    pub fn bar(&self, monitor: isize) -> Cow<'_, Row> {
        let row = self.row_on(monitor);
        match self.joining.filter(|_| self.goes_along(monitor)) {
            None => Cow::Borrowed(row),
            Some((who, to, right)) => {
                let mut row = row.clone();
                row.join(who, to, right);
                Cow::Owned(row)
            }
        }
    }
    /// Is Start a widget of its own, joined with another one? Otherwise it is among the apps.
    pub fn start_apart(&self, monitor: isize) -> bool {
        self.bar(monitor).has(Island::Start)
    }
    /// What the clock stands beside, in one widget with it: on its left and on its right. While joining is only offered it
    /// stays as it is.
    pub fn beside_clock(&self, monitor: isize) -> (Option<Island>, Option<Island>) {
        let all = self.row_on(monitor).mates(Island::Status);
        let at = all.iter().position(|i| *i == Island::Status).unwrap_or(0);
        (at.checked_sub(1).map(|i| all[i]), all.get(at + 1).copied())
    }
    /// Joined with a song or with Start, the clock has two short lines, as a song has.
    pub fn stacked(&self, monitor: isize) -> bool {
        let song = self.plays() || self.only_pins() || self.arranges(monitor);
        self.row_on(monitor).mates(Island::Status).iter().any(|i| *i == Island::Start || *i == Island::Music && song)
    }
    /// What comes out alone while the bar is away: the clock and the icons, and what they are joined with.
    pub fn sentinels(&self, monitor: isize) -> Vec<Island> {
        let bar = self.row_on(monitor);
        let all = [bar.mates(Island::System), bar.mates(Island::Status)].concat();
        bar.order.iter().copied().filter(|i| all.contains(i)).collect()
    }
    /// Do the finished downloads stand in the bar of this screen? Not while somebody arranges it: they are no widget to be moved.
    pub fn parcel_on(&self, monitor: isize) -> bool {
        self.arrivals.on == Some(monitor) && self.arrivals.any() && !self.arranges(monitor)
    }
    /// What stands for a new version at the end of this bar. There is one packet, on the main screen.
    pub fn sign_on(&self, monitor: isize) -> Option<Sign> {
        self.update.sign().filter(|_| monitor == self.main)
    }
    /// What comes next today: when it starts and what it is called.
    pub fn coming(&self) -> Option<(i64, String)> {
        let midnight = self.today().at(0);
        self.agenda(self.today()).into_iter().find(|e| e.0 > self.now && e.0 > midnight).map(|e| (e.0, e.2))
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// The badge of an app is that of its first window that has one.
    pub fn badge(&self, t: &Task) -> Option<Rc<Bitmap>> {
        t.windows.iter().find_map(|w| self.badges.get(w)).cloned()
    }
    /// How far an app is, if it says so.
    pub fn load(&self, t: &Task) -> Option<Load> {
        let now = smooth_core::progress::of(t.windows.iter().filter_map(|w| self.loads.get(w)).copied());
        now.or_else(|| (!t.windows.is_empty() && self.finished.contains_key(&t.id)).then_some(Load::DONE))
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event that is about to begin or has just begun: when, what it is called, and the meeting somebody can go into now.
    pub fn near_event(&self) -> Option<(i64, String, Option<String>)> {
        let midnight = self.today().at(0);
        // Just before midnight it may be one of tomorrow.
        let all = [self.today(), self.today().add(1)].into_iter().flat_map(|d| self.agenda(d));
        let near = all.filter(|e| e.0 > midnight && e.1 - e.0 < 86400 && minutes(e.0) != 0 && centre::soon(e.0, self.now).is_some());
        let mut near: Vec<_> = near.map(|e| (e.0, e.2, e.5.filter(|_| centre::joins(e.0, self.now)))).collect();
        // Of two of them the one that can be joined. What the other is called is in the centre.
        let i = near.iter().position(|e| e.2.is_some()).unwrap_or(0);
        (!near.is_empty()).then(|| near.swap_remove(i))
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        use smooth_core::diary::Id;
        let (a, b) = (day.at(0), day.add(1).at(0));
        let days = crate::views::calendar::days(self, day, 1);
        let mut v: Vec<_> = days
            .on(day)
            .iter()
            .filter_map(|i| {
                let (start, end) = if i.all_day { (a, b) } else { (i.start, i.end) };
                match i.id {
                    Id::Feed(n) => {
                        let e = &self.events[n];
                        Some((start, end, e.title.clone(), e.place.clone(), None, e.link.clone()))
                    }
                    Id::Own(n) => Some((start, end, self.own[n].title.clone(), String::new(), Some(n), None)),
                    Id::Todo(_) => None,
                }
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// The one on show first: it may know about a tray icon.
    pub fn note(&self, id: u32) -> Option<&os::notify::Note> {
        self.toast.iter().map(|t| &t.note).chain(&self.notes).find(|n| n.id == id)
    }
    /// Notifications nobody has seen yet. One that is being told is not counted, or it would be there twice, nor is one of an app
    /// that is muted.
    pub fn waiting(&self) -> usize {
        if !self.cfg.home.notifications {
            return 0;
        }
        let told = self.told();
        self.notes.iter().filter(|n| !self.seen.contains(&n.id) && Some(n.id) != told && !self.muted(n)).count()
    }
    /// The one that is being told beside the clock right now.
    fn told(&self) -> Option<u32> {
        self.toast.as_ref().filter(|t| t.until > Instant::now()).map(|t| t.note.id)
    }
    /// The bell is there as long as there is something to read, seen or not. One that is only just being told has its own
    /// place, and the bell comes as that one goes.
    pub fn bell(&self) -> bool {
        let told = self.told();
        self.cfg.home.notifications && self.notes.iter().any(|n| Some(n.id) != told)
    }
    /// What there is to do on a day, by its number in `todos`: what is left over from before belongs to today.
    pub fn todo_on(&self, day: Date) -> Vec<usize> {
        let today = self.today();
        let on = |t: &Todo| !t.loose && (t.day == day || day == today && t.day < today && !t.done);
        (0..self.todos.len()).filter(|i| on(&self.todos[*i])).collect()
    }
    /// "Do not disturb", ours or that of Windows.
    pub fn hushed(&self) -> bool {
        self.cfg.alerts.do_not_disturb || self.cfg.alerts.follow_windows && self.noted.windows == Some(true)
    }
    /// Are alerts to be left alone?
    pub fn quiet(&self) -> bool {
        self.hushed() || self.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_timer_rests_and_gets_longer() {
        let left = |t: &Timer| t.left().as_secs_f32().round() as i64;
        let mut t = Timer::new(1500, Duration::from_secs(600), true, 1000);
        assert_eq!((left(&t), t.till), (600, 1600));
        t.more(300);
        assert_eq!((left(&t), t.total, t.till), (900, 1800, 1900));
        t.pause(1100);
        t.more(300);
        assert_eq!((left(&t), t.total, t.paused.is_some()), (1200, 2100, true));
        // It has rested for a while, so it ends later.
        t.pause(5000);
        assert_eq!((left(&t), t.till, t.paused.is_some()), (1200, 6200, false));
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor, size: (1280.0, 800.0) });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn an_app_wears_the_badge_of_one_of_its_windows() {
        let look = os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        let task = |windows: &[isize]| Task { id: "a".into(), windows: windows.to_vec(), pinned: true };
        let b = Bitmap::new(1, 1, vec![255; 4]);
        st.badges.insert(11, b.clone());
        assert!(st.badge(&task(&[10, 11])).is_some_and(|x| Rc::ptr_eq(&x, &b)));
        assert!(st.badge(&task(&[10])).is_none() && st.badge(&task(&[])).is_none());
    }
    fn with(apps: Vec<os::apps::App>) -> State {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        st.apps = apps;
        st
    }
    #[test]
    fn a_program_is_not_taken_for_an_app_without_one() {
        let app = |id: &str, target: &str| os::apps::App { id: id.into(), target: target.into(), ..Default::default() };
        let st = with(vec![app("Store!App", ""), app("Maker.Game", r"C:\Game\GameLauncher.exe")]);
        for (exe, id) in [("", ""), (r"C:\Game\Bin\Game.exe", "Maker.Game"), (r"C:\Other\o.exe", r"C:\Other\o.exe")] {
            assert_eq!(st.app_of(exe.into()), id);
        }
    }
    #[test]
    fn a_message_is_known_again_by_its_words_and_its_sender() {
        let st = with(["Mail", "Chat"].map(|id| os::apps::App { id: id.into(), name: id.into(), ..Default::default() }).into());
        let note = |id, aumid: &str, body: &str, at| os::notify::Note {
            id,
            app: String::new(),
            aumid: aumid.into(),
            title: "Hi".into(),
            body: body.into(),
            at,
            face: None,
            link: None,
            launch: None,
            tray: None,
        };
        let balloon = note(0, "Mail", "there", 100);
        let filed = [note(1, "Mail", "there", 101), note(2, "Some.Program", "there", 100), note(3, "Chat", "there", 100), note(4, "Mail", "you", 100), note(5, "Mail", "there", 90)];
        assert_eq!(filed.map(|n| st.same_message(&balloon, &n)), [true, true, false, false, false]);
    }
    #[test]
    fn a_stale_notification_click_cannot_open_a_different_toast() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        let note = |id| os::notify::Note { id, app: String::new(), aumid: String::new(), title: String::new(), body: String::new(), at: 0, face: None, link: None, launch: None, tray: None };
        st.notes.push(note(1));
        st.toast = Some(Toast { note: note(2), until: Instant::now(), to: To::Sender });
        assert_eq!(st.note(1), Some(&note(1)));
        assert_eq!(st.note(2), Some(&note(2)));
        st.notes.clear();
        assert_eq!(st.note(1), None);
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), link: None, start: d.at(0), end: d.add(2).at(0), all_day: true, feed: 0, unknown_zone: None }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn events_of_your_own_count_down_beside_the_clock() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start, ..Default::default() };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(14 * 60 + 45))];
        assert_eq!(st.near_event(), Some((d.at(14 * 60 + 45), "Dentist".into(), None)));
        let link = Some("https://meet.jit.si/a".to_string());
        st.events = vec![Event { title: "Call".into(), place: String::new(), link: link.clone(), start: d.at(14 * 60 + 40), end: d.at(15 * 60), all_day: false, feed: 0, unknown_zone: None }];
        assert_eq!(st.near_event(), Some((d.at(14 * 60 + 40), "Call".into(), None)), "too early to go in");
        st.now = d.at(14 * 60 + 38);
        assert_eq!(st.near_event(), Some((d.at(14 * 60 + 40), "Call".into(), link.clone())));
        let click = |st: &State| crate::views::bar::says(st, centre::Thing::Event).unwrap().2;
        assert!(matches!(click(&st), Act::Url(to) if Some(&to) == link.as_ref()));
        st.now = d.at(14 * 60 + 37);
        assert!(!matches!(click(&st), Act::Url(_)), "before that it opens the centre");
        st.now = d.at(14 * 60 + 38);
        st.own.push(own("Coffee", d.at(14 * 60 + 35)));
        assert_eq!(st.near_event().unwrap().2, link, "it does not hide behind one that began before");
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.near_event(), None);
    }
}
