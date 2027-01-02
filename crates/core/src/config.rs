//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use crate::spotify::Playlist;
use crate::zones::Zone;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The accents that are no colour of their own: the one of the program, that of the wallpaper, that of Windows.
pub const BUTTER: &str = "butter";
pub const WALLPAPER: &str = "wallpaper";
pub const WINDOWS: &str = "windows";
/// The one that belongs to the theme.
pub const THEME: &str = "theme";

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// One opaque block that joins the edge of the screen when a window comes down to it, or islands of glass.
    BarStyle { Dock, Islands }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// How dark the shadow of the bar and the panels is.
    Shadow { Normal, Soft, None }
);
choice!(
    /// How the control centre shows sound, brightness and what can be switched.
    Controls { Tiles, Gauges, Meters, Ruler, Big }
);
/// A small tile of the control centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tile {
    Quiet,
    Focus,
    Dark,
    Screenshot,
    Picker,
    NightLight,
    Cast,
    Accessibility,
    Vpn,
    Hotspot,
    Wireless,
    Saver,
}
impl Tile {
    pub const ALL: [Tile; 12] =
        [Tile::Quiet, Tile::Focus, Tile::Dark, Tile::Screenshot, Tile::Picker, Tile::NightLight, Tile::Cast, Tile::Accessibility, Tile::Vpn, Tile::Hotspot, Tile::Wireless, Tile::Saver];
    /// The ones there are from the beginning.
    pub fn first() -> Vec<Tile> {
        Tile::ALL[..TILES].to_vec()
    }
}
/// So many small tiles have a place in the control centre: two rows. More would crowd it.
pub const TILES: usize = 8;
fn known_tiles<'d, D: serde::Deserializer<'d>>(d: D) -> Result<Vec<Tile>, D::Error> {
    let mut seen = std::collections::HashSet::new();
    Ok(Vec::<toml::Value>::deserialize(d)?.into_iter().filter_map(|v| v.try_into().ok()).filter(|t| seen.insert(*t)).collect())
}
choice!(
    /// How Start is laid out: the pins and the lists, or under a band with the time, and with what goes on today.
    Start { Plain, Band }
);
choice!(
    /// What the panel of the music shows first: its keys and lists, the cover, its colour, or little with a wave.
    Player { Plain, Cover, Colour, Wave }
);
choice!(
    /// The face of the clock in its panel. `Dial`: with hands, and the one for the seconds glides. `Ring`: sixty lines around the
    /// digits, one more lit every second. `Fill`: large digits that light rises in
    /// over the minute. `Rolls`: hours, minutes and seconds as three rolls.
    /// `Dots`: the time and the seconds on a board of small lamps.
    /// `Words`: the time as one says it, in three lines.
    /// `Flaps`: cards that turn over, as on an old station board.
    /// `Tracks`: a light that runs around the time, and the minutes and hours beside its track.
    /// `Disc`: the edge of a large disc that turns under a needle.
    /// `Course`: the sky with the sun or the moon on its way.
    Face { Dial, Ring, Fill, Rolls, Dots, Words, Flaps, Tracks, Disc, Course }
);
choice!(
    /// What the block of butter does while Start opens and closes. `Random`: another one each time.
    StartMotion { Melt, Paper, Slice, Soft, Curl, Random }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// What a screen gets that nothing is known about: the bar of the main one, or only the apps and the clock.
    Others { Same, Light }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// The key that opens the chat with the assistants, together with Win.
    ChatKey { Y, C, J, Off }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code are told beside the clock: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// What the wide music widget offers on the right: playlists, as soon as some are pinned, or always the next songs.
    Offers { Playlists, Songs }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(
    /// Who answers Alt+Tab: a plain list for the keyboard, Windows itself, or live pictures.
    AltTab { Bar, Windows }
);
choice!(
    /// Which windows our Alt+Tab goes through: all of them, or those of the screen one is on.
    AltTabOf { Every, Here }
);
choice!(
    /// How much of itself a widget of the bar shows. Only its width changes, never its height.
    Width { Normal, Compact, Wide }
);
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
    /// Together with the text size of Windows. Not beyond our largest: a bar and its panels only have so much room.
    pub fn with_text(self, text: f32) -> f32 {
        (self.factor() * text.max(1.0)).min(Size::Larger.factor())
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    /// The clock, with what goes on beside it. It opens the centre. The network, the sound and the battery were part of it
    /// once, and it is still called what it was then.
    Status,
    /// What plays. It was one place for everything once, and is still called that in every file there is.
    #[serde(rename = "pill")]
    Music,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    /// The network, the sound and the battery, and the weather beside them.
    System,
    /// A button for the desktop. Nobody has it unless they ask for it.
    ShowDesktop,
    /// The call in Discord. Like the music it is only there while there is one, unless it is to stay.
    Discord,
    /// A button for the chat with the assistants. Nobody has it unless they ask for it.
    Chat,
    /// The workspace that is open, and the way to the others. Nobody has it unless they ask for it.
    Spaces,
    /// The mail: how many are unread and the last of them. Nobody has it unless they ask for it.
    Mail,
    /// A button for what was copied. Nobody has it unless they ask for it.
    Clips,
    /// The toolbox: a button that opens the tools beside it, in the bar. Nobody has it unless they ask for it.
    Toolbox,
    /// How loud it is and where it plays, with the mixer behind it. Nobody has it unless they ask for it.
    Trumpet,
    /// The language of the keyboard. Only there while there is more than one to choose from.
    Keyboard,
    /// The Start button, once it is joined with another widget. Otherwise it is the first of the apps, and not in the order.
    Start,
    /// The finished downloads, at the end of the bar for as long as there are any. Never in the settings.
    #[serde(skip)]
    Parcel,
    /// The buttons at the end of the bar while its widgets are arranged. Never in the settings, so not in `ALL` either.
    #[serde(skip)]
    Tools,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::System,
        Island::Keyboard,
        Island::Music,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::Discord,
        Island::Chat,
        Island::Spaces,
        Island::Mail,
        Island::Clips,
        Island::Toolbox,
        Island::Trumpet,
        Island::ShowDesktop,
    ];
    /// The music, the clock and the apps are the bar itself; the rest can be switched off. The clock leads to the centre, so
    /// there is always a way there; the music is only seen while there is some.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Music | Island::Apps | Island::Status | Island::Start | Island::Tools | Island::Parcel)
    }
    /// However full the bar is, these get smaller but never leave it.
    pub fn stays(self) -> bool {
        self.fixed() || self == Island::System
    }
    /// The sizes that make sense for it, from narrow to wide.
    pub fn widths(self) -> &'static [Width] {
        use Width::*;
        match self {
            Island::Apps | Island::Tray | Island::Start | Island::Tools | Island::ShowDesktop | Island::Chat | Island::Clips | Island::Toolbox | Island::Keyboard => &[Normal],
            Island::Wallpaper | Island::Spaces => &[Compact, Normal],
            Island::Parcel => &[Compact, Wide],
            _ => &[Compact, Normal, Wide],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub calendar: CalendarCfg,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub mail: Mail,
    pub music: Music,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub chat: ChatCfg,
    pub resume: Resume,
    pub tools: ToolsCfg,
    pub dictation: DictationCfg,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationCfg {
    /// What is spoken: `fr`. Nothing: the language of the program.
    pub language: String,
}

/// The tools of the toolbox.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsCfg {
    /// A screenshot that nobody touches becomes a file before it goes. It is in the clipboard in any case.
    pub save: bool,
    /// It has been said that the picture can be carried away.
    pub hinted: bool,
    /// Where. Nothing: the folder Windows has for them.
    pub folder: String,
    /// Keys of somebody's own, as `hotkey.rs` writes them. Nothing: none, and that is how it begins.
    pub shot_key: String,
    pub text_key: String,
    pub talk_key: String,
    /// Win+Shift+S takes a screenshot with the bar, and not with the Snipping Tool of Windows.
    pub snip_key: bool,
}
impl Default for ToolsCfg {
    fn default() -> Self {
        Self { save: true, hinted: false, folder: String::new(), shot_key: String::new(), text_key: String::new(), talk_key: String::new(), snip_key: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    #[serde(deserialize_with = "alt_tab")]
    pub alt_tab: AltTab,
    pub alt_tab_of: AltTabOf,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// When whoever only tries it is asked whether to install it, in seconds. 0: not, or not any more.
    pub install_asks: i64,
    /// Ask GitHub for new versions.
    pub updates: bool,
    /// The packet that stands for one may say something.
    pub packet_talks: bool,
    /// A gesture nobody would guess is told about at the right moment, see `tips`.
    pub tips: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Which of `theme::ALL`: the colours, the ground and the corners. Not to be confused with the next one, which was
    /// called theme before there were any.
    pub scheme: String,
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// The solid bar is of that glass as well, and not opaque.
    pub bar_clear: bool,
    pub shadow: Shadow,
    /// `theme`, `butter`, `wallpaper`, `windows` or a colour as `#rrggbb`.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    /// How the control centre is laid out.
    pub controls: Controls,
    /// What its small tiles are, in their order. There are `TILES` places for them, whatever this PC has.
    #[serde(deserialize_with = "known_tiles")]
    pub tiles: Vec<Tile>,
    pub start: Start,
    pub player: Player,
    /// What was changed by hand in themes that are not worn now, so that looking around in the gallery costs nothing.
    /// Tables come last in the file.
    pub kept: BTreeMap<String, Wear>,
}
/// Below that nobody means glass.
const LEAST_CLEAR: f32 = 0.03;
/// What a theme brings with it, and what can be set differently on top of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wear {
    pub theme: Theme,
    pub glass: Glass,
    pub tint: f32,
    pub bar_clear: bool,
    pub accent: String,
    pub controls: Controls,
    pub start: Start,
    pub player: Player,
}
impl Default for Wear {
    fn default() -> Self {
        crate::theme::find(BUTTER).wear()
    }
}
impl Wear {
    fn repair(&mut self, own: &Wear) {
        self.tint = if self.tint.is_finite() { self.tint.clamp(0.3, 0.95) } else { own.tint };
        let known = match self.accent.as_str() {
            BUTTER | WALLPAPER | WINDOWS => true,
            // Butter has that word already for its own.
            THEME => own.accent == THEME,
            hex => Color::parse(hex).is_some(),
        };
        if !known {
            self.accent = own.accent.clone();
        }
    }
}
impl Shadow {
    /// How much of it is left.
    pub fn part(self) -> f32 {
        match self {
            Shadow::Normal => 1.0,
            Shadow::Soft => 0.5,
            Shadow::None => 0.0,
        }
    }
}
impl Look {
    /// How clear the glass is, from 0 (opaque) to 1: the kind of the background, its strength and whether the bar has it, as one thing.
    pub fn clearness(&self) -> f32 {
        if self.glass == Glass::Solid {
            0.0
        } else {
            ((0.95 - self.tint) / 0.65).clamp(LEAST_CLEAR, 1.0)
        }
    }
    pub fn clear(&mut self, v: f32) {
        self.bar_clear = v >= LEAST_CLEAR;
        if !self.bar_clear {
            // The strength stays: whoever chooses glass again gets the one that was there.
            self.glass = Glass::Solid;
            return;
        }
        if self.glass == Glass::Solid {
            self.glass = Glass::Live;
        }
        self.tint = 0.95 - 0.65 * v.min(1.0);
    }
    fn repair(&mut self) {
        // A theme of another version counts for butter.
        self.scheme = crate::theme::find(&self.scheme).id.into();
        let mut now = self.worn();
        now.repair(&crate::theme::find(&self.scheme).wear());
        self.put_on(now);
        self.kept.retain(|id, w| {
            let theme = crate::theme::find(id);
            w.repair(&theme.wear());
            theme.id == id && *id != self.scheme
        });
    }
    fn worn(&self) -> Wear {
        Wear { theme: self.theme, glass: self.glass, tint: self.tint, bar_clear: self.bar_clear, accent: self.accent.clone(), controls: self.controls, start: self.start, player: self.player }
    }
    fn put_on(&mut self, w: Wear) {
        (self.theme, self.glass, self.tint, self.accent) = (w.theme, w.glass, w.tint, w.accent);
        (self.bar_clear, self.controls, self.start, self.player) = (w.bar_clear, w.controls, w.start, w.player);
    }
    /// Changes to another theme: as it was left, or as it comes.
    pub fn wear(&mut self, id: &str) {
        let next = crate::theme::find(id);
        if next.id == self.scheme {
            return;
        }
        let now = self.worn();
        let old = std::mem::replace(&mut self.scheme, next.id.into());
        if now == crate::theme::find(&old).wear() {
            self.kept.remove(&old);
        } else {
            self.kept.insert(old, now);
        }
        let w = self.kept.remove(next.id).unwrap_or_else(|| next.wear());
        self.put_on(w);
    }
    /// Is something set differently from what the theme brings? Dark and light is a question of its own.
    pub fn altered(&self) -> bool {
        self.worn() != Wear { theme: self.theme, ..crate::theme::find(&self.scheme).wear() }
    }
    /// Back to what the theme brings.
    pub fn restore(&mut self) {
        self.put_on(Wear { theme: self.theme, ..crate::theme::find(&self.scheme).wear() });
    }
}

/// What stands on a bar, and how.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    #[serde(deserialize_with = "known_islands")]
    pub order: Vec<Island>,
    /// Those that are joined into one, see `join`. They stand next to each other in `order`.
    #[serde(deserialize_with = "known_groups")]
    pub joined: Vec<Vec<Island>>,
    /// Those that are not of the normal size.
    #[serde(deserialize_with = "known_widths")]
    pub sizes: BTreeMap<Island, Width>,
    /// Those that do not stand in the middle, see `zones`.
    #[serde(deserialize_with = "crate::zones::known", skip_serializing_if = "BTreeMap::is_empty")]
    pub zones: BTreeMap<Island, Zone>,
}
impl Default for Row {
    fn default() -> Self {
        use Island::*;
        Self { order: vec![Apps, Music, System, Status], joined: vec![], sizes: BTreeMap::new(), zones: BTreeMap::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub style: BarStyle,
    pub edge: Edge,
    /// The bar of the main screen, and of every other one that is to be like it. A bar *is* its row to whoever uses it.
    #[serde(flatten)]
    pub row: Row,
    pub all_screens: bool,
    /// What is different on the other screens, see `screens`.
    #[serde(deserialize_with = "crate::screens::known")]
    pub screens: Vec<crate::screens::OnScreen>,
    /// What those get that nothing is known about.
    pub others: Others,
    /// Whoever has several screens was asked whether the others are to have less on them.
    pub others_offered: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    /// Turning the wheel over an app makes it louder or quieter.
    pub wheel_volume: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// The Discord widget stays when there is no call.
    pub discord_stays: bool,
    /// The Client ID of the user's own Discord app, once it is connected. It is no secret; the key is in Windows Credential
    /// Manager.
    pub discord: String,
    /// Whoever has BetterTrumpet was asked whether its widget is to be on the bar.
    pub trumpet_offered: bool,
    /// There was more than one language of the keyboard, and it got its place beside the clock.
    pub keyboard_came: bool,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

/// How a tray icon without a GUID is remembered: by its owner, such as `app:chat`, and the number it has there. Some programs take
/// the handle of a window or an address in memory for that number, and have another one after every start. Nobody counts that far, so a
/// large number is left out.
pub fn tray_key(owner: &str, number: u32) -> String {
    if number > 0xFFFF {
        format!("{owner}:any")
    } else {
        format!("{owner}:{number}")
    }
}
/// The same for one that was written down with such a number. All others stay as they are.
pub fn lasting_tray_key(key: String) -> String {
    let named = !key.starts_with("guid:");
    key.rsplit_once(':').filter(|_| named).and_then(|(owner, n)| Some(tray_key(owner, n.parse().ok()?))).unwrap_or(key)
}

impl std::ops::Deref for Bar {
    type Target = Row;
    fn deref(&self) -> &Row {
        &self.row
    }
}
impl std::ops::DerefMut for Bar {
    fn deref_mut(&mut self) -> &mut Row {
        &mut self.row
    }
}

impl Bar {
    pub fn dock(&self) -> bool {
        self.style == BarStyle::Dock
    }
    /// Panels open beside the bar. A dock never makes room for them.
    pub fn floats(&self) -> bool {
        self.floating_panels || self.dock()
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                // Beside the other icons.
                let icons = if self.order.contains(&Island::System) { Island::System } else { Island::Status };
                self.beside(Island::Tray, icons);
            }
        }
    }
}

impl Row {
    /// The size that was chosen for a widget.
    pub fn width(&self, i: Island) -> Width {
        self.sizes.get(&i).copied().filter(|w| i.widths().contains(w)).unwrap_or_default()
    }
    pub fn has(&self, i: Island) -> bool {
        self.order.contains(&i)
    }
    /// Takes a widget off the bar. Its size is kept for when it comes back.
    pub fn remove(&mut self, i: Island) {
        self.order.retain(|o| *o != i || i.fixed());
        self.tidy();
    }
    /// Brings a widget back, at the end of the bar. On one that is spread it goes back to its group, and a new one stands first
    /// among those at the right: the clock stays where it is.
    pub fn add(&mut self, i: Island) {
        if !matches!(i, Island::Tools | Island::Parcel | Island::Start) && !self.order.contains(&i) {
            let new = self.spread() && !self.zones.contains_key(&i) && self.group(Zone::Right).next().is_some();
            if new {
                self.order.insert(0, i);
                self.set_zone(i, Zone::Right);
            } else {
                self.order.push(i);
            }
            self.tidy();
        }
    }
    /// Brings a widget to the left of another one and into its group, but not into the middle of what is joined.
    pub fn beside(&mut self, i: Island, other: Island) {
        if !self.order.contains(&i) {
            let first = self.mates(other).first().copied().unwrap_or(other);
            let at = self.order.iter().position(|o| *o == first).unwrap_or(0);
            self.order.insert(at, i);
            let zone = self.zone(other);
            self.stand(i, zone);
        }
    }
    /// One place to the left or to the right: among those it is joined with, and at their end past the neighbour, together
    /// with them.
    pub fn shift(&mut self, i: Island, right: bool) {
        let next = |at: usize| if right { at + 1 } else { at.wrapping_sub(1) };
        let Some(at) = self.order.iter().position(|o| *o == i) else { return };
        let Some(other) = self.order.get(next(at)).copied().filter(|o| self.zone(*o) == self.zone(i)) else {
            // At the end of its group: the next one begins there, whether or not anybody is in it.
            if let Some(z) = Zone::ALL.get(next(self.zone(i) as usize)).filter(|_| self.spread()) {
                self.stand(i, *z);
            }
            return;
        };
        if self.together(i, other) {
            crate::layout::move_item(&mut self.order, at, next(at));
        } else {
            let mut blocks = self.blocks();
            let Some(at) = blocks.iter().position(|b| b.contains(&i)) else { return };
            crate::layout::move_item(&mut blocks, at, next(at));
            self.order = blocks.concat();
        }
        self.tidy();
    }
    /// What could still be put on the bar.
    pub fn missing(&self) -> Vec<Island> {
        Island::ALL.iter().copied().filter(|i| !self.order.contains(i)).collect()
    }
    pub fn resize(&mut self, i: Island, w: Width) {
        if w == Width::Normal {
            self.sizes.remove(&i);
        } else if i.widths().contains(&w) {
            self.sizes.insert(i, w);
        }
    }
}

impl Row {
    /// Puts right what a file may have wrong. `main`: the music stays on it, too.
    pub fn repair(&mut self, main: bool) {
        let mut seen = std::collections::HashSet::new();
        self.order.retain(|i| !matches!(i, Island::Tools | Island::Parcel) && seen.insert(*i));
        self.sizes.retain(|i, w| *w != Width::Normal && i.widths().contains(w));
        for (must, at) in [(Island::Music, self.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if (main || must != Island::Music) && !self.order.contains(&must) {
                self.order.insert(at.min(self.order.len()), must);
            }
        }
        self.tidy();
    }
}
impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub face: Face,
    /// What is to be done is in the calendar too.
    pub todo: bool,
    pub notifications: bool,
    pub focus_minutes: i64,
}

/// How somebody left the large calendar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarCfg {
    /// A week, and not a month.
    pub week: bool,
    /// The day by the clock, and not as a list.
    pub hours: bool,
    /// What is added there rings.
    pub bell: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// What is often opened comes first. It is remembered for that what was chosen for what was typed.
    pub habits: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// What the button of Start does while it opens and closes.
    pub button: StartMotion,
    /// What is behind the time, in the Start that has a band.
    pub band: Band,
    /// Another one of the own pictures every day.
    pub band_daily: bool,
}

/// What is behind the time in Start. In the file it is one word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Band {
    #[default]
    Wallpaper,
    None,
    /// One of the pictures and films somebody has brought along, by its name in `backdrop::Own`.
    Own(String),
}
impl Serialize for Band {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Band::Wallpaper => s.serialize_str("wallpaper"),
            Band::None => s.serialize_str("none"),
            Band::Own(id) => s.serialize_str(&format!("own:{id}")),
        }
    }
}
impl<'de> Deserialize<'de> for Band {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Band, D::Error> {
        let s = String::deserialize(d)?;
        Ok(match (s.as_str(), s.strip_prefix("own:")) {
            ("none", _) => Band::None,
            (_, Some(id)) => Band::Own(id.into()),
            _ => Band::Wallpaper,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    /// Say beside the clock what comes in. It is called like this in files from before.
    pub in_pill: bool,
    pub codes: bool,
    /// Put a code into the clipboard as soon as it is there.
    pub copy_codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait beside the clock for a moment, to be dragged somewhere.
    pub shots: bool,
    /// Finished downloads wait at the side of the screen, for so many seconds; 0: until somebody takes them away.
    pub downloads: bool,
    pub downloads_seconds: u32,
    /// Also those that are still coming down, with how far they are.
    pub downloads_coming: bool,
    pub muted: Vec<String>,
    /// Be quiet whenever Windows is. Without this its "Do not disturb" only silences Windows itself, so nothing is shown twice.
    pub follow_windows: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Music {
    /// The Client ID of the user's own Spotify app, once it is connected. It is no secret; the key is in Windows
    /// Credential Manager.
    pub spotify: String,
    pub offers: Offers,
    /// What the widget is while nothing plays.
    pub idle: Idle,
    /// Who played last, for the button that is there then: the id of an app, or `sites::TUBE`. Empty as long as nobody knows.
    pub source: String,
    /// Nothing but YouTube Music and Spotify in the widget. Otherwise they only come first.
    pub only: bool,
    /// The playlists pinned to the bar.
    #[serde(deserialize_with = "known_pins")]
    pub pins: Vec<Pin>,
    /// Playlists somebody added by their link, because Spotify does not tell other programs about them.
    #[serde(deserialize_with = "known_pins")]
    pub added: Vec<Pin>,
    /// YouTube Music tells what comes next, through our extension in the browser.
    pub tube: bool,
    /// The panel may offer that.
    pub tube_offer: bool,
    /// Show the words of what plays. To find them its title and who it is by go to a service on the internet, so somebody
    /// has to want that.
    pub lyrics: bool,
    /// In the bar as well, and not only in the panel.
    pub lyrics_bar: bool,
}
/// While nothing plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Idle {
    /// One that leads to some music.
    #[default]
    Button,
    Nothing,
}
impl Default for Music {
    fn default() -> Self {
        Music {
            spotify: String::new(),
            offers: Offers::default(),
            idle: Idle::default(),
            source: String::new(),
            only: false,
            pins: vec![],
            added: vec![],
            tube: false,
            tube_offer: true,
            lyrics: false,
            lyrics_bar: true,
        }
    }
}
/// A playlist, with all it takes to show it without asking Spotify.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub uri: String,
    pub name: String,
    /// The address of its picture; empty if it has none.
    pub cover: String,
}
/// One that is broken does not take the others with it.
fn known_pins<'a, D: serde::Deserializer<'a>>(d: D) -> Result<Vec<Pin>, D::Error> {
    Ok(Vec::<toml::Value>::deserialize(d)?.into_iter().filter_map(|v| v.try_into().ok()).collect())
}
impl Music {
    /// As many as there are places for.
    pub const PINS: usize = crate::train::SLOTS;
    pub fn pinned(&self, uri: &str) -> bool {
        self.pins.iter().any(|p| p.uri == uri)
    }
    /// Whether there is room for one more.
    pub fn room(&self) -> bool {
        self.pins.len() < Self::PINS
    }
    /// Pin a playlist, or take it off again. Whoever pins one wants to see it.
    pub fn toggle_pin(&mut self, p: &Playlist) {
        if self.pinned(&p.uri) {
            self.unpin(&p.uri);
        } else if self.room() {
            self.pins.push(Pin { uri: p.uri.clone(), name: p.name.clone(), cover: p.cover.clone().unwrap_or_default() });
            self.offers = Offers::Playlists;
        }
    }
    pub fn unpin(&mut self, uri: &str) {
        self.pins.retain(|p| p.uri != uri);
    }
    /// Names and pictures as Spotify has them now. Not every playlist is in the list, so one that is missing says
    /// nothing. Returns whether anything is new.
    pub fn refresh_pins(&mut self, all: &[Playlist]) -> bool {
        let was = (self.pins.clone(), self.added.clone());
        for p in self.pins.iter_mut().chain(&mut self.added) {
            if let Some(new) = all.iter().find(|n| n.uri == p.uri && !n.name.is_empty()) {
                p.name.clone_from(&new.name);
                p.cover = new.cover.clone().unwrap_or_default();
            }
        }
        was != (self.pins.clone(), self.added.clone())
    }
    const ADDED: usize = 200;
    /// Keep a playlist by its address. The newest one comes first, where it is seen.
    pub fn add(&mut self, p: &Playlist) {
        self.added.retain(|a| a.uri != p.uri);
        self.added.insert(0, Pin { uri: p.uri.clone(), name: p.name.clone(), cover: p.cover.clone().unwrap_or_default() });
        self.added.truncate(Self::ADDED);
    }
    pub fn drop_added(&mut self, uri: &str) {
        self.added.retain(|a| a.uri != uri);
    }
    pub fn has_added(&self, uri: &str) -> bool {
        self.added.iter().any(|a| a.uri == uri)
    }
    /// The playlists the bar shows in place of the next songs, if it does.
    pub fn on_bar(&self) -> Option<&[Pin]> {
        (self.offers == Offers::Playlists && !self.pins.is_empty()).then_some(&self.pins)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mail {
    /// Somebody has seen that the mail can be on the bar, and has said yes or no to it.
    pub offered: bool,
    /// The main ones apart from advertising, networks and the like. See `kinds`.
    pub sort: bool,
    /// The bar counts and names those as well.
    pub count_all: bool,
    /// Whoever writes from these addresses is always among the main ones.
    pub main: Vec<String>,
    pub accounts: Vec<Mailbox>,
}
impl Default for Mail {
    fn default() -> Self {
        Self { offered: false, sort: true, count_all: false, main: vec![], accounts: vec![] }
    }
}
impl Mail {
    /// What comes from this address is one of the main ones from now on, or as it would be by itself.
    pub fn always_main(&mut self, address: &str, on: bool) {
        let address = address.trim().to_lowercase();
        self.main.retain(|a| *a != address);
        if on && !address.is_empty() {
            self.main.push(address);
            // Nobody has so many. A file that somebody else has filled does not make the list slow.
            let over = self.main.len().saturating_sub(500);
            self.main.drain(..over);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mailbox {
    pub enabled: bool,
    pub server: String,
    pub user: String,
    pub fingerprint: Option<String>,
    /// As somebody wants it to be called. Empty: see `boxes::names`.
    pub name: String,
    /// See `boxes::colour`.
    pub colour: u8,
}

/// Picking up where one left off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resume {
    /// Remember what is open, and offer to put it back after a restart.
    pub on: bool,
    /// Apps that are never written down, by their ids.
    pub without: Vec<String>,
}
impl Default for Resume {
    fn default() -> Self {
        Self { on: true, without: vec![] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    /// What each of them is shown in, see `Palette::tag`. 0, or nothing: its turn.
    pub colors: Vec<u8>,
    pub clipboard: bool,
    /// Passwords among what was copied are shown behind dots.
    pub mask: bool,
    /// And how long they stay.
    pub forget: Forget,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Forget {
    #[default]
    Never,
    Hour,
    Day,
}
impl Forget {
    /// In seconds.
    pub fn after(self) -> Option<i64> {
        match self {
            Forget::Never => None,
            Forget::Hour => Some(3600),
            Forget::Day => Some(86_400),
        }
    }
}

/// Talking with assistants. No key is ever in here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatCfg {
    pub key: ChatKey,
    /// Keep the conversations on this PC.
    pub keep: bool,
    /// Who is asked, and which of their models; none: the one to begin with.
    pub maker: crate::chat::Maker,
    pub claude: String,
    pub chatgpt: String,
    pub gemini: String,
    pub openrouter: String,
    /// Ask ChatGPT through the helper of OpenAI, with the account that is signed in there.
    pub codex: bool,
}
impl ChatCfg {
    pub fn model(&self, m: crate::chat::Maker) -> &str {
        match m {
            crate::chat::Maker::Claude => &self.claude,
            crate::chat::Maker::ChatGpt => &self.chatgpt,
            crate::chat::Maker::Gemini => &self.gemini,
            crate::chat::Maker::Router => &self.openrouter,
        }
    }
    pub fn choose(&mut self, m: crate::chat::Maker, id: &str) {
        self.maker = m;
        *match m {
            crate::chat::Maker::Claude => &mut self.claude,
            crate::chat::Maker::ChatGpt => &mut self.chatgpt,
            crate::chat::Maker::Gemini => &mut self.gemini,
            crate::chat::Maker::Router => &mut self.openrouter,
        } = id.into();
    }
}
impl Default for ChatCfg {
    fn default() -> Self {
        ChatCfg { key: ChatKey::Y, keep: true, maker: Default::default(), claude: String::new(), chatgpt: String::new(), gemini: String::new(), openrouter: String::new(), codex: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

/// Islands this version does not know are left out, the others keep their order.
fn known_islands<'d, D: serde::Deserializer<'d>>(d: D) -> Result<Vec<Island>, D::Error> {
    Ok(Vec::<toml::Value>::deserialize(d)?.into_iter().filter_map(|v| v.try_into().ok()).collect())
}
/// And for those that are joined: what is odd about it costs only itself.
fn known_groups<'d, D: serde::Deserializer<'d>>(d: D) -> Result<Vec<Vec<Island>>, D::Error> {
    let all = toml::Value::deserialize(d)?;
    let group = |g: &toml::Value| -> Option<Vec<Island>> { Some(g.as_array()?.iter().filter_map(|v| v.clone().try_into().ok()).collect()) };
    Ok(all.as_array().into_iter().flatten().filter_map(group).collect())
}
/// The same for their sizes: an odd one costs only itself.
fn known_widths<'d, D: serde::Deserializer<'d>>(d: D) -> Result<BTreeMap<Island, Width>, D::Error> {
    let all = BTreeMap::<String, toml::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(k, v)| Some((toml::Value::String(k).try_into().ok()?, v.try_into().ok()?))).collect())
}

/// It was a switch once: on or off. Then there were two lists of ours, `fast` and `previews`, and what took their place is in the bar.
fn alt_tab<'d, D: serde::Deserializer<'d>>(d: D) -> Result<AltTab, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Read {
        Old(bool),
        New(AltTab),
    }
    Ok(match Read::deserialize(d)? {
        Read::Old(true) => AltTab::Bar,
        Read::Old(false) => AltTab::Windows,
        Read::New(a) => a,
    })
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: AltTab::Bar,
            alt_tab_of: AltTabOf::Every,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            install_asks: 0,
            updates: true,
            packet_talks: true,
            tips: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        let Wear { theme, glass, tint, bar_clear, accent, controls, start, player } = Wear::default();
        Self {
            scheme: BUTTER.into(),
            theme,
            glass,
            tint,
            bar_clear,
            shadow: Shadow::Normal,
            accent,
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            controls,
            tiles: Tile::first(),
            start,
            player,
            kept: BTreeMap::new(),
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        Self {
            style: BarStyle::Dock,
            edge: Edge::Bottom,
            row: Row::default(),
            all_screens: true,
            screens: vec![],
            others: Others::Same,
            others_offered: false,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 22.0,
            magnify: true,
            middle_click_closes: false,
            wheel_volume: true,
            labels: true,
            disk: DiskShows::Free,
            discord_stays: false,
            discord: String::new(),
            trumpet_offered: false,
            keyboard_came: false,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { face: Face::Dial, todo: true, notifications: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, habits: true, all_apps: true, button: StartMotion::Random, band: Band::Wallpaper, band_daily: false }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            in_pill: true,
            codes: true,
            copy_codes: false,
            seconds: 6,
            agents: Agents::Off,
            shots: true,
            downloads: true,
            downloads_seconds: 30,
            downloads_coming: true,
            muted: vec![],
            follow_windows: true,
        }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], colors: vec![], clipboard: true, mask: true, forget: Forget::Never }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// The sizes to choose from.
    pub fn widths(&self, i: Island) -> &'static [Width] {
        i.widths()
    }
    /// The chosen size of a widget.
    pub fn width(&self, i: Island) -> Width {
        self.bar.width(i)
    }
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest. A list only loses the entries that do not.
            let one = |k: &str, v: &toml::Value| toml::Value::Table(toml::Table::from_iter([(k.to_string(), v.clone())]));
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let fits = |v: &toml::Value| one(key, v).try_into::<T>().is_ok();
                let mut val = val.clone();
                if !fits(&val) {
                    match &mut val {
                        toml::Value::Array(a) => a.retain(|x| fits(&toml::Value::Array(vec![x.clone()]))),
                        toml::Value::Table(t) => t.retain(|k, x| fits(&one(k, x))),
                        _ => continue,
                    }
                    // With nothing left it says nothing.
                    if val.as_array().is_some_and(|a| a.is_empty()) || !fits(&val) {
                        continue;
                    }
                }
                good.insert(key.clone(), val);
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            calendar: section(&t, "calendar"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            mail: section(&t, "mail"),
            music: section(&t, "music"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            chat: section(&t, "chat"),
            resume: section(&t, "resume"),
            tools: section(&t, "tools"),
            dictation: section(&t, "dictation"),
        };
        // 0.1.0 showed nothing while nothing plays. Whoever knows their bar like that keeps it, and can choose the button.
        let said = t.get("music").and_then(|m| m.as_table()).is_some_and(|m| m.contains_key("idle"));
        if c.general.welcomed && !said {
            c.music.idle = Idle::Nothing;
        }
        // It was a switch once.
        let search = t.get("search").and_then(|b| b.as_table());
        if search.is_some_and(|s| !s.contains_key("band") && s.get("band_picture").and_then(|v| v.as_bool()) == Some(false)) {
            c.search.band = Band::None;
        }
        // From before there was a dock: whoever never arranged the islands gets the short row made for it.
        use Island::*;
        let bar = t.get("bar").and_then(|b| b.as_table());
        if bar.is_some_and(|b| !b.contains_key("style")) && c.bar.order == [Disk, Memory, Cpu, Status, Music, Apps, Ai] {
            c.bar.order = Row::default().order;
        }
        // From before widgets could be joined: then the clock still had the icons in it. They stay beside it, as large as they were.
        if bar.is_some_and(|b| !b.contains_key("joined")) && !c.bar.order.contains(&System) {
            let at = c.bar.order.iter().position(|i| *i == Status).unwrap_or(0);
            c.bar.order.insert(at, System);
            let size = c.width(Status);
            c.bar.resize(System, size);
        }
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        self.bar.row.repair(true);
        self.bar.repair_screens();
        let mut pins = std::collections::HashSet::new();
        self.bar.tray_pins = std::mem::take(&mut self.bar.tray_pins).into_iter().map(lasting_tray_key).filter(|k| pins.insert(k.clone())).collect();
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 22.0 };
        // Nothing at all is what every file said before there was butter, whoever never chose a colour. Following the
        // wallpaper has a word of its own since, so this happens once and a choice stays one.
        self.look.repair();
        crate::boxes::colour(&mut self.mail.accounts);
        self.feeds.colors.truncate(self.feeds.calendars.len());
        self.bar.discord = crate::company::client_id(&self.bar.discord).unwrap_or_default();
        self.music.spotify = crate::spotify::client_id(&self.music.spotify).unwrap_or_default();
        let m = &mut self.music;
        let list = |p: &Pin| p.uri.starts_with("spotify:playlist:") && crate::spotify::uri(&p.uri);
        let mut seen = std::collections::HashSet::new();
        m.pins.retain(|p| (list(p) || p.uri == crate::spotify::LIKED) && seen.insert(p.uri.clone()));
        m.pins.truncate(Music::PINS);
        seen.clear();
        m.added.retain(|p| list(p) && seen.insert(p.uri.clone()));
        m.added.truncate(Music::ADDED);
        m.pins.iter_mut().chain(&mut m.added).filter(|p| !crate::spotify::picture(&p.cover)).for_each(|p| p.cover.clear());
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        if self.alerts.downloads_seconds != 0 {
            self.alerts.downloads_seconds = self.alerts.downloads_seconds.clamp(5, 3600);
        }
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        for k in [&mut self.tools.shot_key, &mut self.tools.text_key, &mut self.tools.talk_key] {
            *k = crate::hotkey::Combo::read(k).map_or(String::new(), |c| c.write());
        }
        if self.tools.text_key == self.tools.shot_key {
            self.tools.text_key.clear();
        }
        if [&self.tools.shot_key, &self.tools.text_key].contains(&&self.tools.talk_key) {
            self.tools.talk_key.clear();
        }
        // Every path ends with nothing, so an empty line would make each window a game.
        self.games.exes.retain(|e| !e.trim().is_empty());
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Whoever comes from 0.1.0 keeps what they have chosen, and is neither welcomed nor asked anything again.
    #[test]
    fn the_settings_of_0_1_0_stay() {
        let old = "[general]\nlanguage = \"fr\"\nwin_key = false\nalt_tab = \"windows\"\nwelcomed = true\n[look]\nscheme = \"paper\"\n[bar]\norder = [\"apps\", \"pill\", \"status\"]\n";
        let c: Config = Config::parse(old);
        let g = &c.general;
        assert_eq!((g.language.as_str(), g.win_key, g.alt_tab, g.welcomed, g.install_asks), ("fr", false, AltTab::Windows, true, 0));
        assert_eq!((c.look.scheme.as_str(), &c.bar.order[..]), ("paper", &[Island::Apps, Island::Music, Island::System, Island::Status][..]));
        assert_eq!((c.music.idle, Config::parse("").music.idle, Config::default().music.idle), (Idle::Nothing, Idle::Button, Idle::Button), "their bar stays as they know it");
        let again: Config = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(again, c);
        // Whoever has seen the welcome of this version is not taken for one of them.
        let mut new = Config::default();
        new.general.welcomed = true;
        assert_eq!(Config::parse(&toml::to_string(&new).unwrap()).music.idle, Idle::Button);
    }

    #[test]
    fn the_text_size_of_windows_counts() {
        let all = |t: f32| [Size::Small, Size::Normal, Size::Large, Size::Larger].map(|s| (s.with_text(t) * 100.0).round() as i32);
        assert_eq!(all(1.0), [88, 100, 114, 130]);
        assert_eq!(all(1.2), [106, 120, 130, 130]);
        assert_eq!(all(2.25), [130; 4]);
    }
    #[test]
    fn added_playlists_are_kept_and_broken_ones_are_not() {
        let c = Config::parse(
            r#"[music]
            pins = [{ uri = "spotify:collection:tracks", name = "Liked" }]
            added = [{ uri = "spotify:playlist:a", name = "A", cover = "https://evil.example/x" }, 5, { uri = "spotify:album:b" }, { uri = "spotify:playlist:a" }, { uri = "spotify:collection:tracks" }]"#,
        );
        assert_eq!((c.music.pins.len(), c.music.added.len(), c.music.added[0].cover.as_str()), (1, 1, ""));
        let mut m = c.music;
        let list = |id: &str, name: &str| Playlist { uri: format!("spotify:playlist:{id}"), name: name.into(), cover: None };
        m.add(&list("b", "B"));
        m.add(&list("a", "A again"));
        assert_eq!(m.added.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A again", "B"]);
        assert!(m.refresh_pins(&[list("b", "New"), list("a", "")]) && m.added[1].name == "New" && m.added[0].name == "A again", "a name is not lost to none");
        m.drop_added("spotify:playlist:b");
        assert!(m.has_added("spotify:playlist:a") && !m.has_added("spotify:playlist:b"));
    }
    #[test]
    fn mails_are_sorted_also_for_who_was_here_before() {
        let c = Config::parse("[mail]\noffered = true\n[[mail.accounts]]\nuser = \"a@b.fr\"\nserver = \"imap.b.fr\"");
        assert!(c.mail.offered && c.mail.sort && !c.mail.count_all && c.mail.main.is_empty() && c.mail.accounts.len() == 1);
        let mut c = Config::parse("[mail]\nsort = false\ncount_all = true");
        c.mail.always_main("News@Shop.example", true);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        assert!(!c.mail.sort && c.mail.count_all && c.mail.main == ["news@shop.example"]);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn only_an_untouched_row_becomes_the_dock() {
        use Island::*;
        let old = "[bar]\norder = [\"disk\", \"memory\", \"cpu\", \"status\", \"pill\", \"apps\", \"ai\"]";
        let c = Config::parse(old);
        assert_eq!((c.bar.style, &c.bar.order[..]), (BarStyle::Dock, &[Apps, Music, System, Status][..]));
        // Chosen again later, it stays.
        assert_eq!(Config::parse(&format!("{old}\nstyle = \"dock\"")).bar.order.len(), 8, "the icons on their own as well");
        assert_eq!(Config::parse("[bar]\norder = [\"cpu\", \"apps\", \"pill\", \"status\"]").bar.order, [Cpu, Apps, Music, System, Status]);
    }

    #[test]
    fn alt_tab_was_a_switch_once() {
        // With a neighbour on each side, which must survive whatever stands there.
        let read = |v: &str| {
            let c = Config::parse(&format!("[general]\nname = \"Ola\"\nalt_tab = {v}\nwin_key = false\n[look]\nglass = \"solid\""));
            assert_eq!((c.general.name.as_str(), c.general.win_key, c.look.glass), ("Ola", false, Glass::Solid), "{v}");
            c.general.alt_tab
        };
        assert_eq!((read("true"), read("false")), (AltTab::Bar, AltTab::Windows));
        assert_eq!((read("\"fast\""), read("\"windows\""), read("\"previews\""), read("\"bar\"")), (AltTab::Bar, AltTab::Windows, AltTab::Bar, AltTab::Bar));
        for odd in ["\"sideways\"", "\"\"", "7", "[]", "{ a = 1 }"] {
            assert_eq!(read(odd), AltTab::Bar, "{odd}");
        }
        assert_eq!(Config::parse("").general.alt_tab, AltTab::Bar);
        assert_eq!(Config::parse("[general]\nname = \"Ola\"").general.alt_tab, AltTab::Bar);
        for a in AltTab::ALL {
            let mut c = Config::default();
            c.general.alt_tab = *a;
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        }
    }

    #[test]
    fn alt_tab_goes_through_every_screen_unless_told() {
        let read = |t: &str| Config::parse(t).general.alt_tab_of;
        assert_eq!([read(""), read("[general]\nalt_tab = \"bar\""), read("[general]\nalt_tab_of = \"up\"")], [AltTabOf::Every; 3], "an older file, or an odd one");
        assert_eq!(read("[general]\nalt_tab_of = \"here\""), AltTabOf::Here);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn playlists_are_pinned_and_outlive_a_restart() {
        let list = |n: u32| Playlist { uri: format!("spotify:playlist:p{n}"), name: format!("List {n}"), cover: Some(format!("https://i.scdn.co/image/{n}")) };
        let mut c = Config::default();
        assert_eq!(c.music.on_bar(), None);
        c.music.offers = Offers::Songs;
        for n in 1..=4 {
            c.music.toggle_pin(&list(n));
        }
        assert_eq!((c.music.pins.len(), c.music.room(), c.music.offers), (3, false, Offers::Playlists), "a fourth has no place");
        c.music.toggle_pin(&list(2));
        assert!(!c.music.pinned(&list(2).uri) && c.music.on_bar().is_some_and(|p| p.len() == 2));
        let back = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(back.music, c.music);
        c.music.offers = Offers::Songs;
        assert!(c.music.on_bar().is_none() && c.music.pins.len() == 2, "they stay without being shown");
        // Another name and picture, and one that is not in the list.
        assert!(c.music.refresh_pins(&[Playlist { name: "New".into(), cover: None, ..list(1) }]));
        assert_eq!((c.music.pins[0].name.as_str(), c.music.pins[0].cover.as_str(), c.music.pins[1].name.as_str()), ("New", "", "List 3"));
        assert!(!c.music.refresh_pins(&[]));
    }
    #[test]
    fn an_empty_line_is_no_game() {
        assert_eq!(Config::parse("[games]\nexes = [\"\", \"  \", \"game.exe\"]").games.exes, ["game.exe"]);
    }
    #[test]
    fn strange_pins_are_left_out() {
        let text = r#"
            [music]
            pins = [5, { uri = "spotify:playlist:a", name = "A", cover = "http://evil.example/a.png" }, { uri = "spotify:track:b" }, { uri = "calc.exe" }, { uri = "spotify:playlist:a" }]
        "#;
        let c = Config::parse(text);
        assert_eq!(c.music.pins, [Pin { uri: "spotify:playlist:a".into(), name: "A".into(), cover: String::new() }]);
    }
    #[test]
    fn a_tray_icon_is_known_again_after_a_restart() {
        assert_eq!((tray_key("app:chat", 1), tray_key("app:chat", 0xFFFF)), ("app:chat:1".into(), "app:chat:65535".into()));
        assert_eq!(tray_key("app:synth", 0x000A_04D2), tray_key("app:synth", 0x0021_0B3C), "the handle of a window");
        // What earlier versions have written down, with a number for every start.
        let c = Config::parse(
            r#"[bar]
            tray_pins = ["app:synth:656594", "app:chat:1", "guid:00000000000000000000000000656594", "app:synth:2165564", "app:chat:2", "class:Some:Window:7340038"]"#,
        );
        assert_eq!(
            c.bar.tray_pins,
            [tray_key("app:synth", u32::MAX), "app:chat:1".into(), "guid:00000000000000000000000000656594".into(), "app:chat:2".into(), tray_key("class:Some:Window", u32::MAX)]
        );
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::System]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn start_and_the_player_stay_as_they_were_until_somebody_chooses() {
        // Also what was kept of another theme before there was a choice.
        for old in ["", "[look]\ntint = 0.5\n", "[look]\nstart = \"tower\"\nplayer = \"vinyl\"\n", "[look]\nscheme = \"butter\"\n[look.kept.graphite]\ntint = 0.8\n"] {
            let c = Config::parse(old);
            assert_eq!((c.look.start, c.look.player), (Start::Plain, Player::Plain), "{old}");
        }
        for (start, player) in Start::ALL.iter().cycle().zip(Player::ALL) {
            let mut c = Config::default();
            (c.look.start, c.look.player) = (*start, *player);
            let again = Config::parse(&toml::to_string_pretty(&c).unwrap());
            assert_eq!((again.look.start, again.look.player), (*start, *player));
        }
        let mut c = Config::default();
        c.look.wear("graphite");
        assert_eq!((c.look.start, c.look.player), (Start::Band, Player::Cover), "a theme brings what goes with it");
        c.look.player = Player::Plain;
        assert!(c.look.altered());
        c.look.wear(BUTTER);
        assert_eq!((c.look.start, c.look.player), (Start::Plain, Player::Plain));
        c.look.wear("graphite");
        assert_eq!(c.look.player, Player::Plain, "as it was left");
    }
    #[test]
    fn the_control_centre_stays_as_it_was_until_somebody_chooses() {
        for old in ["", "[look]\ntint = 0.5\n", "[look]\ncontrols = \"knobs\"\ntint = 0.5\n"] {
            assert_eq!(Config::parse(old).look.controls, Controls::Tiles);
        }
        for way in Controls::ALL {
            let mut c = Config::default();
            c.look.controls = *way;
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).look.controls, *way);
        }
    }
    #[test]
    fn the_picture_over_start_was_a_switch_once() {
        let band = |t: &str| Config::parse(t).search.band;
        assert_eq!(Config::default().search.band, Band::Wallpaper);
        assert_eq!(band(""), Band::Wallpaper);
        assert_eq!(band("[search]\nfiles = false"), Band::Wallpaper);
        assert_eq!(band("[search]\nband_picture = true"), Band::Wallpaper);
        assert_eq!(band("[search]\nband_picture = false"), Band::None);
        // Whoever has chosen since is not asked again.
        assert_eq!(band("[search]\nband_picture = false\nband = \"wallpaper\""), Band::Wallpaper);
        assert_eq!(band("[search]\nband = \"own:a1b2\""), Band::Own("a1b2".into()));
        assert_eq!(band("[search]\nband = \"of a later version\""), Band::Wallpaper);
        for b in [Band::Wallpaper, Band::None, Band::Own("a1b2".into())] {
            let c = Config { search: SearchCfg { band: b.clone(), band_daily: true, ..Default::default() }, ..Default::default() };
            let back = Config::parse(&toml::to_string_pretty(&c).unwrap());
            assert_eq!((back.search.band, back.search.band_daily), (b, true));
        }
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Music, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn the_button_of_start_goes_by_chance_unless_told_otherwise() {
        let of = |s: &str| Config::parse(&format!("[search]\nrecent = false\n{s}")).search;
        for odd in ["", "button = \"fry\"", "button = 3", "button = [\"curl\"]"] {
            assert_eq!((of(odd).button, of(odd).recent), (StartMotion::Random, false), "{odd}");
        }
        for way in StartMotion::ALL {
            let mut c = Config::default();
            c.search.button = *way;
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).search.button, *way);
        }
        assert_eq!(of("button = \"melt\"").button, StartMotion::Melt);
    }
    #[test]
    fn widgets_keep_their_sizes_and_an_odd_one_costs_only_itself() {
        let c = Config::parse("[bar]\nmagnify = false\norder = [\"cpu\", \"jukebox\", \"apps\", 7, \"pill\", \"status\"]\n[bar.sizes]\ncpu = \"wide\"\nmemory = \"gigantic\"\njukebox = \"wide\"\ndisk = 3\napps = \"compact\"\nwallpaper = \"wide\"\nstatus = \"compact\"\nnetwork = \"normal\"\n");
        assert_eq!(c.bar.order, [Island::Cpu, Island::Apps, Island::Music, Island::System, Island::Status]);
        assert_eq!(c.bar.sizes, BTreeMap::from([(Island::Cpu, Width::Wide), (Island::Status, Width::Compact), (Island::System, Width::Compact)]));
        assert!(!c.bar.magnify);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        for odd in ["7", "\"wide\"", "[1, 2]"] {
            let c = Config::parse(&format!("[bar]\nsizes = {odd}\nmagnify = false\nicon_size = 20.0"));
            assert_eq!((c.bar.sizes.len(), c.bar.magnify, c.bar.icon_size), (0, false, 20.0), "{odd}");
        }
        // A file from before there were sizes looks as it did.
        let old = Config::parse("[bar]\norder = [\"memory\", \"apps\", \"pill\", \"status\"]");
        assert!(Island::ALL.iter().all(|i| old.width(*i) == Width::Normal));
    }
    #[test]
    fn a_file_from_before_the_centre_loses_nothing() {
        use Island::*;
        let old = "[bar]\norder = [\"cpu\", \"pill\", \"apps\"]\n[bar.sizes]\npill = \"wide\"\nstatus = \"compact\"\n[home]\nmedia = false\nstash = false\nfocus_minutes = 45\n[alerts]\nin_pill = false\nseconds = 10\n";
        let c = Config::parse(old);
        // What was the pill is the music, in the same place and size.
        let row: Vec<_> = c.bar.order.iter().copied().filter(|i| !matches!(i, Status | System)).collect();
        assert_eq!(row, [Cpu, Music, Apps]);
        assert_eq!((c.width(Music), c.width(Status)), (Width::Wide, Width::Compact));
        // The clock leads to the centre: it is there even if the file has none.
        assert!(c.bar.order.contains(&Status) && Status.fixed());
        // What the panel of the clock no longer has is passed over, and the rest is kept.
        assert_eq!((c.home.face, c.home.todo, c.home.notifications, c.home.focus_minutes), (Face::Dial, true, true, 45));
        assert_eq!((c.alerts.in_pill, c.alerts.seconds), (false, 10));
        // It is written as it was read, so an older version understands it too.
        let new = toml::to_string_pretty(&c).unwrap();
        assert!(new.contains("\"pill\"") && new.contains("pill = \"wide\"") && !new.contains("music = \"wide\""), "{new}");
        assert_eq!(Config::parse(&new), c);
    }
    #[test]
    fn the_clock_and_the_icons_part_once_and_an_older_version_still_reads_it() {
        use Island::*;
        let old = "[bar]\norder = [\"apps\", \"status\", \"pill\"]\n[bar.sizes]\nstatus = \"wide\"\n";
        let mut c = Config::parse(old);
        assert_eq!((&c.bar.order[..], c.width(System), c.width(Status)), (&[Apps, System, Status, Music][..], Width::Wide, Width::Wide), "side by side, where they were");
        // Taken off, they do not come back with the next start.
        c.bar.remove(System);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.order, [Apps, Status, Music]);
        // The clock is still called what it was, so whoever knows nothing of the icons shows both in it again.
        assert!(toml::to_string_pretty(&c).unwrap().contains("\"status\""));
        // Whoever has no file starts with both.
        assert_eq!(Config::parse("").bar.order, [Apps, Music, System, Status]);
    }
    #[test]
    fn what_is_joined_is_kept_and_what_is_odd_about_it_costs_only_itself() {
        use Island::*;
        let mut c = Config::default();
        c.bar.join(Status, Start, true);
        c.bar.join(Music, System, true);
        assert_eq!(c.bar.order, [Start, Status, Apps, System, Music]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        let read = |joined: &str| Config::parse(&format!("[bar]\nmagnify = false\norder = [\"cpu\", \"apps\", \"pill\", \"system\", \"status\"]\njoined = {joined}")).bar;
        for odd in ["7", "[7]", "[[]]", "[[\"cpu\"]]", "[[\"cpu\", \"jukebox\"]]", "[[\"cpu\", \"memory\"]]", "[[\"start\", \"apps\"]]", "\"all\""] {
            let b = read(odd);
            assert_eq!((b.joined.len(), &b.order[..], b.magnify), (0, &[Cpu, Apps, Music, System, Status][..], false), "{odd}");
        }
        // Not next to each other, and one of them claimed twice.
        let b = read("[[\"cpu\", \"status\", 7], [\"status\", \"pill\", \"system\"]]");
        assert_eq!((&b.order[..], &b.joined[..]), (&[Cpu, Status, Apps, Music, System][..], &[vec![Cpu, Status], vec![Music, System]][..]));
        assert_eq!(read("[[\"start\", \"status\"]]").order, [Cpu, Apps, Music, System, Start, Status]);
    }
    #[test]
    fn what_cannot_be_removed_stays_and_the_rest_comes_back_as_it_was() {
        let mut b = Bar { row: Row { order: vec![Island::Cpu, Island::Apps, Island::Music, Island::Status], ..Default::default() }, ..Default::default() };
        b.resize(Island::Cpu, Width::Wide);
        for i in Island::ALL {
            b.remove(*i);
        }
        assert_eq!(b.order, [Island::Apps, Island::Music, Island::Status]);
        assert!(b.missing().contains(&Island::Cpu) && !b.missing().contains(&Island::Music));
        b.add(Island::Cpu);
        b.add(Island::Cpu);
        b.add(Island::Tools);
        assert_eq!((b.order.len(), b.order[3], b.sizes[&Island::Cpu]), (4, Island::Cpu, Width::Wide));
        b.shift(Island::Cpu, true);
        assert_eq!(b.order, [Island::Apps, Island::Music, Island::Status, Island::Cpu], "nothing is further right");
        b.shift(Island::Cpu, false);
        assert_eq!(b.order, [Island::Apps, Island::Music, Island::Cpu, Island::Status]);
        b.shift(Island::Apps, false);
        assert_eq!(b.order[0], Island::Apps);
        b.resize(Island::Cpu, Width::Normal);
        b.resize(Island::Apps, Width::Wide);
        assert!(b.sizes.is_empty());
    }
    #[test]
    fn every_widget_has_its_usual_size() {
        let mut c = Config::default();
        c.bar.resize(Island::Ai, Width::Compact);
        assert_eq!(c.width(Island::Ai), Width::Compact);
        for i in Island::ALL {
            assert!(c.widths(*i).contains(&Width::Normal));
        }
    }
    /// For some days there was a switch for reading the titles of windows. It is gone, and whoever had it keeps all the rest.
    #[test]
    fn a_switch_that_is_gone_takes_nothing_with_it() {
        let c: Config = toml::from_str("[alerts]\ncopy_codes = true\nfaster_codes = true\nfaster_offered = true\nseconds = 9\n").unwrap();
        assert!(c.alerts.copy_codes && c.alerts.seconds == 9);
        assert!(!toml::to_string(&c).unwrap().contains("faster"));
    }
    #[test]
    fn one_unknown_entry_does_not_cost_the_list() {
        // An island of a newer version, after going back to this one.
        let c = Config::parse("[bar]\norder = [\"tray\", \"status\", \"from-tomorrow\", \"apps\", \"pill\"]\npins = [\"a\", 7, \"b\"]\n");
        assert_eq!(c.bar.order, [Island::Tray, Island::System, Island::Status, Island::Apps, Island::Music]);
        assert_eq!(c.bar.pins, Some(vec!["a".into(), "b".into()]));
        let c = Config::parse("[ai.accounts]\nclaude = \"hidden\"\ncodex = \"somewhere\"\n");
        assert_eq!(c.ai.accounts, BTreeMap::from([("claude".into(), Seat::Hidden)]));
        // It is only whole with all its parts.
        assert_eq!(Config::parse("[weather.town]\nname = \"Rome\"\nregion = \"\"\nlat = \"x\"\nlon = 1.0\n").weather.town, None);
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("buttersmooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn who_never_chose_a_colour_gets_butter_once() {
        let of = |s: &str| Config::parse(s).look.accent;
        assert_eq!(Config::default().look.accent, BUTTER);
        assert_eq!(of("[look]\naccent = \"\"\n"), BUTTER, "as every file was written before");
        assert_eq!(of("[look]\ntint = 0.5\n"), BUTTER);
        assert_eq!(of("[look]\naccent = \"#a78bfa\"\n"), "#a78bfa");
        assert_eq!(of("[look]\naccent = \"windows\"\n"), WINDOWS);
        // Whoever goes back to the wallpaper stays there, also after it was saved and read again.
        let mut c = Config::parse("[look]\naccent = \"\"\n");
        c.look.accent = WALLPAPER.into();
        let again = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!((again.look.accent.as_str(), &again), (WALLPAPER, &c));
    }
    #[test]
    fn a_file_from_before_the_themes_stays_as_it_was() {
        let c = Config::parse("[look]\ntheme = \"dark\"\nglass = \"solid\"\ntint = 0.8\naccent = \"#a78bfa\"\n");
        let l = &c.look;
        assert_eq!((l.scheme.as_str(), l.theme, l.glass, l.tint, l.accent.as_str(), l.controls), (BUTTER, Theme::Dark, Glass::Solid, 0.8, "#a78bfa", Controls::Tiles));
        // From when there were layouts and no themes.
        let c = Config::parse("[look]\ncontrols = \"ruler\"\n");
        assert_eq!((c.look.scheme.as_str(), c.look.controls), (BUTTER, Controls::Ruler));
        assert_eq!(Config::parse("[look]\nscheme = \"of tomorrow\"\n").look, Look::default());
    }
    #[test]
    fn looking_around_in_the_gallery_costs_nothing() {
        let mut c = Config::default();
        c.look.accent = "#a78bfa".into();
        c.look.tint = 0.8;
        c.look.controls = Controls::Meters;
        let mine = c.look.clone();
        c.look.wear("graphite");
        assert_eq!((c.look.glass, c.look.accent.as_str(), c.look.altered()), (Glass::Solid, THEME, false), "as it comes");
        c.look.accent = WINDOWS.into();
        assert!(c.look.altered());
        c.look.wear("paper");
        assert_eq!(c.look.theme, Theme::Light);
        // Also over a restart.
        let mut c = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(c.look.kept.len(), 2);
        c.look.wear("graphite");
        assert_eq!(c.look.accent, WINDOWS, "as it was left");
        c.look.controls = Controls::Big;
        c.look.restore();
        assert!(!c.look.altered() && c.look.accent == THEME);
        assert_eq!(c.look.controls, crate::theme::find("graphite").controls, "each theme has its layout");
        c.look.wear(BUTTER);
        assert_eq!(c.look, mine);
    }
    #[test]
    fn small_tiles_are_chosen_once_each() {
        assert_eq!(Config::parse("").look.tiles, Tile::first());
        assert_eq!(Config::parse("[look]\ntiles = [\"vpn\", \"quiet\", \"teleport\", \"vpn\"]\n").look.tiles, [Tile::Vpn, Tile::Quiet]);
        // None at all is a choice too, and a theme has no say in it.
        let mut c = Config::parse("[look]\ntiles = []\n");
        assert!(c.look.tiles.is_empty());
        c.look.wear("graphite");
        assert!(Config::parse(&toml::to_string_pretty(&c).unwrap()).look.tiles.is_empty());
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, BUTTER, 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
