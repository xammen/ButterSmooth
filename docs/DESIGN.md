# How ButterSmooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **Nothing pops.** Whatever changes on a page glides, turns into the next or fades, quickly and quietly. See “Changes on a page”.
6. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, rectangles, corners        ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a widget able to grow into a panel without any window being
resized. With *Open panels beside the bar* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

The settings are the exception. Whoever follows a guide there goes back and forth between them and the browser, so they are an ordinary window
(`shell/window.rs`): one `Overlay` like that of a screen, with the same surface in it, but showing and taking input in one window and with
nothing but the page. `Screens` finds it by number and by window after the last bar, so pointer, keyboard and screen readers know no difference.
What is only for bars goes over the bars alone.

- Windows does the moving, resizing, snapping and minimising: `WM_NCHITTEST` says what is title, edge or inside (`core/window.rs`). While it does,
  it keeps the thread, so `win::dispatch` lets the program go on from a timer.
- There is one caret and one focus. They belong to the window or to the bar, and what the window had is kept until the keyboard is back.
- Among the apps it goes by `smooth:settings`, not by the path of the program. So it cannot be pinned or ended, and its time is not counted.
- Minimised it is not painted. Closed nothing of it is left. The welcome stays a panel: it is shown once, and leads nowhere else.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The shadow is a picture in nine parts, painted from two blurs: light from above and the light around. It is darkest at the edge, at about a
fifth, and has no end that could be seen. There is one picture for each corner (`glass::Shadows`), measured from the very outline of the glass,
because the shadow of other corners is dark in these. What has joined the edge of the screen has none.

How dark it is depends on three things (`Overlay::shadow`): the theme, which gives light glass little more than half of it, the choice in the settings (normal, soft, none), and the edge. At
the top the shadow falls on the windows below it, often on a white page, where it was a dark band along the whole bar. There it has six tenths. Without any shadow light glass gets a dark
hairline for a rim, for on a white window nothing else says where it ends.

**How clear it is** is one slider from opaque to clear (`Look::clear`), which sets the kind of the background, its strength (`tint`) and whether the solid bar is of glass, too (`bar_clear`).
The bar is opaque as it comes. Tint alone cannot go far: over a white window butter as it comes is at the very limit of what can be read. So below that a curve takes back what is behind the
glass (`Veil`: `low + reach × v ^ bend` for each channel). How far is worked out from the colours of the theme (`theme::veil`), for the worst that can be there, so no wallpaper has to be looked at and
nothing changes while windows move. It bends, because a straight line would be the same as more tint. For the live backdrop it is one more step in the effect that is there anyway, for the
picture of the wallpaper a table when that is laid down. Where a theme needs none, the effect is the same as before; of all themes as they come only the dark Frost gets one.
`clear_glass_can_be_read_over_anything` tries every theme, strength and side over 125 colours, and `reel::clear` shows that the compositor makes the same of it.
Windows comes first: without its transparency effects, over a remote connection and on battery saver everything is opaque (`State::may_shine`), and the settings say so in place of the slider.

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Corners

There is one kind of corner (`shapes/corner.rs`). It does not go from straight to round at once but bends little by little, as design tools do with
“corner smoothing”; here it is 0.8. It needs 1.8 times its radius along each edge. Where there is less, there is less of it, and none in a
capsule, which stays as round as can be.

**What lies in something has its radius less the gap**: `inner(outer, gap)`, but at least 4. So `ui::PANEL` is typed and `ui::CARD` is not. A new
radius in a view is nearly always one of these two or an `inner` of them. Covers from Spotify are the exception: their rules
allow 4 at most (`home::cover_round`).

The compositor can only cut circles and ellipses. Three such boxes in each other, a circle and the same ellipse lying and standing, come within 0.4 % of
the radius, a tenth of a pixel on the largest panel (`Corner::boxes`). So:

- What is painted has the outline itself (`Painter::fill` and the others).
- Glass and what is in it are cut by the three boxes, tied to the five numbers like everything else (`compose/cut.rs`). They follow every spring and
  nothing is painted. Each piece in motion costs about 0.05 ms a frame more than one plain box at 900×600; four corners cut as paths cost 0.13, and
  a path cannot follow a spring of width and height.
- What has one colour (rim, highlight, frame) is that colour through a picture of the outline in nine parts.
- Live pictures are cut by the same boxes in the other compositor.

## Under the pointer

What is pointed at has a light behind it (`Palette::glow`), what has the keyboard a frame of the same shape (`Spot::lit`). It is a tile, never a disc:

- Rows, cards and the tiles of Start have `CARD`. A sign without a shape of its own has `ui::soft`, three tenths of its place. A button that is painted
  is lit in its own outline.
- **An app on the bar has nothing behind it: the icon answers.** It grows, or rises by two units where growing is switched off or Windows shows no
  animations. `Spot::bare` says so. The tile is there only while it is pressed, and as the frame of the keyboard.
- **There is one ground in the bar.** At rest nothing lies behind a widget or a part of one, joined or not. Under the pointer, and while its panel is open, it is one and
  the same tile (`views::bar::tile`): 34 high, 3 inside its widget, 7 around what is shown, with corners that share their centre with those of the dock (10) or of the
  island (17). At the end of the dock it is as far from the end as from above and below. Two that are joined are 2 apart; what a widget shows is 10 from the line beside it.
  What goes on beside the clock means something, so it has that tile at rest, too, in the same tint.
- `Page::opened` lights the place a panel came from. It never lies on top of the light of the pointer: one goes as the other comes, and what is seen stays the same.
- The signs of the system are all `SIGN` large, where their lines are one pixel, and are placed by what can be seen of them. The part of the sound and of the network
  that is missing is faint, so the sign stays as wide.
- The music has no ground in any size: its cover answers.
- While the bar is away the clock stands on a dock of its own (`layout::lone`), which goes along with it until the bar is there again.
- To a neighbour that is alike the light glides, and turns around if the pointer does. Anywhere else it goes out here and comes on there
  (`surface::Ground`).

`film::pointed_apps`, `pointed_widgets`, `pointed_tiles` and `pointed_elsewhere` show it (`SMOOTH_FILM_WALL=calm` for a quiet ground), and a test in `render.rs` goes through the views
for lights that are too round, and through every widget in every size for tiles that differ. A render with `-lit` in its name shows all tiles of the bar at once.

### The volume of one app

- The wheel over an app in the dock did nothing before, so nothing makes way for it. What comes back from Windows is shown, never what was asked for: an app may hold its volume, and one without a sound has none.
- The line takes the place of the music, since there the bar has the room and the dock does not get wider under the pointer. Where the music is only a cover, or not on this screen, there is a pill above the app, in the place of its windows and its name.
- All sounds of an app are turned together. One that comes from a program without a window belongs to the first above it that has one, but not to Explorer or to us, who start everything.
- A slow wheel goes by 2, a quick one by up to 6; what a touchpad sends is added up. At 0 the app is muted as well, and the first step up ends that.
- The fill is a layer that is moved, and only the number is painted. The line is told directly and not over `topic`, or a wheel would paint the bar sixty times in a second. `reel::what_a_turn_costs` measures it.
- The list of sounds came every 900 ms. Now Windows says when one comes, goes or changes, and only while somebody looks at the list (`App::keep_sounds`).

### The volume of the music

- The wheel over the music widget turned the volume of the computer. Now it turns the music and nothing else, also while nothing plays: a wheel that means one thing or the other would have to be looked at each time. The clock, the signs of the system and the mixer still have the volume of the computer.
- Whose volume it is, is decided in one place (`mixer::Player::holder`): the tab with YouTube Music if our extension tells how loud it is, the sound of the program in Windows, all of a browser, or Spotify's service for a phone or a speaker. If nobody could turn it there is no line, and the wheel does nothing.
- A browser has one volume for all that is in it, so it says so: "All of Chrome", in the panel and over the line in the widget.
- The program is turned by the same `Cmd::Turn` and `Cmd::Session` as an app in the dock and in the mixer, and found by its name in the media controls (`audio::Player`), so one without a window is found as well. While the panel is open the list of the mixer is watched, and Windows tells of every change. At rest nobody listens: Windows is asked once when another player comes, begins or stops.
- The song comes first. The line in the panel is thinner than the one of the song and has no colour, its sign and number are in the ink of a remark, and its knob comes with the pointer, the keyboard or a finger (`dial::Form::Fine`). In yellow, with a large knob, it was the first thing one saw. The line in the mixer stays as it is: there the volume is what the panel is about.
- *Spotify somewhere else.* Windows shows the song of a phone as if it played here. It does not if it plays and its program has no active sound for a second. Then the service is asked for its device, once, and again when somebody opens the panel or begins to turn. The wheel never touches the silent program meanwhile (`Who::sounding`). A device that cannot be turned from afar, or no connected account: no line. The service is told one value after the other, and only the latest.
- *YouTube Music.* From 1.2 on the extension says `loud` by itself when the page says `volumechange`, apart from the queue, and takes `loud`. An older one never says it, and then it is all of the browser. The page is told at most twenty times a second, and what it answers to an older turn is held back for a moment, or the line would jump back under the finger.
- *The tab is closed.* The line to the extension closes with the last tab, but not in the first minute after the extension was added or replaced, and then the app believed in a closed tab until the minute was over: the volume turned nothing. So the extension also says `bye`, and the app gives the tab five seconds, as it may only load again.
- `tune::tests` goes through all of it with sounds that are made up, `audio::only_our_own_sound_is_turned` with a silent one of its own, `from_the_panel_to_the_page` through a browser. `--render tune-<own|browser|tab|phone|gone>-[muted-][turned-]<view>` paints it, `reel::the_music_alone_gets_louder` films it.

### BetterTrumpet

- The volumes never go through it, although it could: both read the same sessions of Windows, so both show the same, and nobody waits for a pipe. It adds what Windows offers no public way to do, and what is its own: an output for one app, and presets.
- It answers on the thread of its windows, one line for each connection, and its pipe is gone for a moment after each. So it is asked on a thread of its own, with a limit, and only when Start, the sound, the menu of an app or the page about it opens.
- The pipe has a name that anybody could take. Before anything is said its owner has to be the user, and it may learn who we are, but not act for us.
- It finds apps and outputs by a part of their name and moves all that fit. `Known::address` looks for a name that fits only the one that is meant, and there is no move if there is none: "Code" would take "T3 Code" along.
- It says nothing itself about a preset that somebody else has asked for, so the bar does, unless our own mixer is open: there the mark says it.
- What a version can do is in `features` of its `ping`, and up to 3.5 there is nothing. Never try a word: an unknown one is taken for the name of a preset and applied. With `set-device-by-id` an app is moved by its process and the id of the output, and can go back to *Default*; what cannot be done is not shown.
- Its settings are `open-settings`, if it knows that. Up to 3.5 they are only in the menu of its icon, so `trumpet_settings` asks for that menu as a click on the icon does and has the line chosen through UI Automation (`Invoke`), in that program's own popup and nowhere else. No key or click is made up. If the line is not found, the menu simply stays open.
- Saving writes over a preset of the same name without a word. So the name is compared while it is typed, and once more with a fresh list right before it is sent.

**Its widget and its mixer** (`views/trumpet.rs`, `lights.rs`). Volumes are those of Windows, so without BetterTrumpet the page is the same minus presets and outputs of apps.
- Whether it runs is seen from its icon beside the clock; nobody asks for the sake of the widget. Without it the sign is pale and alone.
- The sign is the party popper of its icon, set anew as pixels in `res/pixel/popper-*.txt`, in the blues of the paper around the butter.
- An app is in the way if it makes no sound, has no window and nobody has touched its volume. Those, Windows and we ourselves are behind one line. The others stand by name: by loudness or by who plays they would jump under the pointer.
- *It keeps its size.* It was twice as high, grew with every list that was unfolded in it, and its large number counted. Now each thing has one line of 36, and what is opened lies over it or is scrolled to. The number is only set (`dial::Form::Line`), so nothing in it counts.
- The outputs are a menu (`Menu::Places`), the same for all of the sound and for one app: a surface of its own, so it can be longer than the panel. It stays between the first line and the foot (`layout::beside`) and leaves the sign that leads to it free. First its glass comes, then what is on it, or one would read the lines behind at the same time; 140 ms in all. The wheel turns nothing behind it, and a click on the sign of another app opens that list at once. `App::keep_list` closes it when its app or the last output is gone.
- The whole line is the slider. On the line itself the volume goes to the finger, beside it, on the name, it goes along with it (`Way::Along`), so that nobody who takes hold of the name makes it jump to nothing. Two clicks in one place are 100.
- An output is called by what tells it apart (`line::apart`): "VISTA 27Q E2", not that it hangs on the graphics card. The rest is a second line, only where two would look the same.
- Taking a preset away is `delete`, the word its own help and source have since 3.3.1. It asks before, and the name has to be in a fresh list exactly: what is taken away does not come back.
- *How loud an app is* is a thin light inside the filled part of its line, never further than the volume lets it. The thread of the sound listens to each app by itself (`platform/hear.rs`, see the panel of a call), every 90 ms (`audio::Cmd::Hear`), every 450 ms once all are silent, and only while the panel is open. The light is painted once and only its clip moves, straight to the next level in the time until the one after. Without animations there is none. `bench::mixer` measures it.

## The control centre

`views/quick.rs` has the pages and what each control is; `views/controls.rs` has the layouts of the first page, and `views/layouts.rs` the choice
between them with a small picture of each. *Tiles* is what it always was and stays the default. All of them offer the same things, so nobody
loses a switch by choosing: only the shape differs. What a PC has no use for (a screen that cannot be dimmed, Wi-Fi, Bluetooth) is left out and
the rest takes its room, rather than being greyed.

**A slider is a dial** (`dial.rs`): a pill, a gauge, a row of bars, a ruler or a block. The view says where and how much, and the compositor moves
it: one property holds the value, and the sweep of the ring, the clip of the bars and the place of the pointer are expressions of it.
- *Under a finger the value is there at once.* A spring would be smooth and always a little behind. Only where the finger comes down can be far
  away: that leap is made up for by a second property, an offset that springs back to nothing, while the value already follows the finger.
  The wheel, the keys and other programs have no finger to be behind of, and get the spring for feedback.
- *Nothing is painted while somebody drags.* `Out::steady` sums up all that such a page says except the levels. As long as it is the same,
  `Page::levels` moves the dials and leaves the page alone. Whatever new thing a page says about the sound has to be in `quick::steady`, or
  it is not shown.
- *A number has places.* Each digit is a strip of ten in a box as wide as the widest, so nothing beside it moves. It rolls the shorter way round;
  when several changes come in a breath or a finger holds it, it is simply the next number, for a blur cannot be read.
- *A gauge is taken by its ring or by its middle.* On the ring the value is where the finger is and never goes through the gap from one end to the
  other; from the middle it is pulled up or down.

**From one layout to the next** the panel takes its size and the tiles go along; all else fades in its place. Rows of a list that became
the gauges would cross each other on their way: one thing moves. The names of the parts carry the layout for that.

**The screen stays on** (`shell/awake.rs`) for an hour or until somebody has enough of it, by a line of its own under the switches of every layout: a ninth tile would have begun
a new row, and could not say how long is left. Windows is asked with a power request (`power::Awake`), for the screens and against sleep. It belongs to the process, so it is gone
with it, however that ends. There is one appointment, the end; the minutes that are left come along with those of the clock, and only while the panel is open. On the bar it
is a quiet cup beside the network, or beside the clock where there is no such widget. The end is a time on the clock of the world, so sleep does not put it off. When a copy hands over it leaves
`awake.json`, which only a copy that takes over believes: after a normal start nothing is kept on that nobody asked for that day.

The ruler gives each line a letter. It is taken from the word in the language in use, and the first line that can have it gets it.

### VPN, hotspot, wireless, headphones

**The page does not grow.** There are at most eight small tiles, chosen in Settings › Appearance, and without a choice they are the eight that were
always there. VPN, hotspot and the switch for the radios can be among them; on the page of the network they always are, so nobody has to choose
one to find it. A tile is there only if the PC has the thing, and one that cannot show takes none of the eight places.

**Windows asks for passwords, never we.** A VPN that needs a sign-in or a second step comes back with an error for that, and then the page of
Windows opens, but only while somebody is still looking at ours. Programs like Proton or Tailscale are not named: Windows shows their adapters,
and whether one of those is a VPN would be a guess.

**What is called airplane mode is Windows' own.** There is no public way to switch it, only a private interface. Its state
can be read and followed, so the key of a laptop shows here at once, and the tile then leads to the page of Windows. Our switch turns off every
radio through `Windows.Devices.Radios` and says exactly that. Which ones were on is written down first, so a restart in between does not leave
somebody without Wi-Fi. It does not turn on what was off before.

**Energy saver is only told, not switched.** The one way without admin rights is to change the battery level at which the power plan begins to save,
and that would be left behind in the plan.

**The password of the hotspot** is read when somebody asks for it and forgotten when they leave the page, also if it arrives after that. Windows tells
nobody when a guest comes or goes. The number is read when the page opens, after a change and with the button, never by a clock.

**Connecting headphones is the driver's work.** Opening a link to a paired device, as is often advised, connects it for a moment and lets it go.
The sound driver of the device has a call of its own for it (`KSPROPERTY_ONESHOT_RECONNECT`), the same that Windows uses. It answers before
anything has happened, so the row counts what Windows says about the device in the following seconds, and says so if nothing came. A controller has no
such driver: its link can be cut, and only its own button brings it back, so there is a switch only while it is connected. Mice, keyboards and
phones have none, for switching off the mouse one is holding helps nobody.

`links::System` has a stand-in in the tests, and a guest (`SMOOTH_GUEST`) switches nothing for real.

## Previews of windows

`core/previews.rs` says where they go, from nothing but the sizes of the windows: about as high as each other, never larger than the window,
rows that fit the screen. The pictures lie on top of everything of ours, so their thin outline is drawn around them. A picture covers
its place, so that there is no bar if the two differ by a pixel; if the window has got another shape since, all of it shows.

The cross is a `Reveal`: a spot like any other, so screen readers and the Tab key find it, but drawn on a layer that shows while its window
is pointed at.

When the panel goes from one app to the next, `overlay::ride` works out the way of the glass ahead and hands it to `Thumbs` as curves, for the
two compositors cannot share a spring. They are about a frame apart. That is why pictures are kept inside of both where the glass is and
where it was 30 ms ago: a picture may end a little early while the glass flies, but never sticks out.

**Mute and deafen in Discord** (`core/voice.rs`, `platform/discord.rs`). A thread lives as long as the preview, and asks through UI Automation with
the automatic focus switched off. Nothing is asked in the first 120 ms, in case the pointer only passes.

- Discord 2 is a native program and has ids for the two (`user-panel-mute`, `user-panel-deafen`). The older one is a browser inside; there the class
  begins with a name from its source. Names depend on the language and are only used against a find. If it is not exactly these two, nothing is found.
- The older one says old things while it draws nothing, so it is asked to scroll to the button first. Discord 2 has nothing like that. Minimised, it is
  believed only once it has been seen to change there; until then the preview says to open it. A wrong state is worse than none.
- A switch is pressed once and then looked at. It is never tried again, for that could open a microphone.
- A program that has been asked keeps what it made for screen readers until it ends. There is no way to take that back from outside.
- `docs/discord/replica.html` is a page with the switches. `SMOOTH_BROWSER=<msedge.exe> SMOOTH_PAGE=<that file> cargo test -p smooth-platform a_replica -- --ignored
  --nocapture` uses it on a desktop nobody sees. `look_at_discord` only reads a real one. `film::discord` films the buttons.

**The Discord widget** (`core/call.rs`, `platform/calls.rs`, `bar::discord`). One thread as long as it is in the bar, asleep unless something happens.

- The sound sessions of Windows report when a client takes a microphone or begins to play. That costs Discord nothing, but a test of the microphone or
  a video sounds the same. So then, and only then, the window is asked: Discord 2 has `rtc-disconnect` as long as there is a call. The older client has no
  such id, so there a microphone held for four seconds is a call, and six seconds without any sound are its end. Joined muted, it is not seen before that.
- Told by the window, a call goes on without any sound: muted, push-to-talk, alone in the channel. Minimised, the sound has to do.
- The two switches report their own changes (UI Automation events). A look every ten seconds is the net. The older client reports nothing while it is
  covered, so it is asked every two seconds then. Nothing is asked outside a call, while the screen is off or during a game.
- What may be old is faint and cannot be pressed. Leaving is pressed once, and it counts when the button has gone.
- The time is ours from the moment the call began. One that was there before us began when Windows wrote down the use of the microphone, or has no time.
- `a_call_on_a_replica` goes through a call and measures a minute of it, `look_at_the_calls` only reads a real one, `reel::a_call` films it.
A game that has the screen to itself (exclusive full screen) keeps the Alt+Tab of Windows, for anything of ours would throw it out of that.

**The panel of a call** (`core/line.rs`, `platform/line.rs`, `shell/swing.rs`, `compose/swing.rs`, `views/company.rs`). One thread as long as there is a call, asleep unless a
device changes or the panel is open.

- What we say is measured in Discord's own stream (`IAudioMeterInformation` of the session). It is there because Discord opened it, so nothing
  of ours opens a microphone. Windows measures what comes in before its own mute, so that is asked too. If nobody knows whether Discord is muted
  (minimised, no list), our half lies still: one that moves would say that others hear you.
- **No meter is asked for the others** (`platform/hear.rs`, `platform/tap.rs`). Windows has one for every sound, but on one output, a USB headset with the driver of Windows itself, it
  shows how loud all are together, so somebody alone in a call saw "the others" talk like the video in their browser. To find out which outputs do that was tried and
  failed: the browser's meter was three hundredths off, and that looked like the truth. So the program itself is listened to (process loopback), on every output, and only while
  the panel or the mixer is open. What is kept is the highest number; the sound is thrown away in the loop that reads it. It opens in one to three milliseconds, costs 0.2 % of
  a core for a call and 0.4 % for five apps in the mixer, and is no microphone for Windows. If it cannot be had, nothing moves.
- One hears a process with all it has started, so the one to ask is the one that has the sound open: in a browser, one that does only that. In Discord it is its first
  process, and a browser opened by a link in Discord is heard with it. That one can be heard by itself too, and as long as it sounds Discord lies still: nobody can tell
  them apart. That only happens if no browser was running before the click.
- To Windows this is a sound we have open on the output. So we leave ourselves out of the mixer, or it would get a row by being opened.
- The microphone is measured in the stream Discord has open there. Nothing else can be in it than what the microphone hears.
- The bars beside the song hear their player the same way (`audio::listen`), and nothing else: without a player that is known they lie flat. Its name in the media controls mostly says
  nothing, but Start knows the program behind it (`apps::program_of`). Two tabs of one browser cannot be told apart.
- `the_others_lie_still_while_music_plays`, `the_mixer_tells_them_apart` and `the_bars_hear_their_player` read all this from what plays right now.
- **One line for both ends**, between the head and the buttons: its left half swings while we speak, its right half while the others do, and in silence it is
  a still, thin line and no dead meter. Rows of small bars were there before, and looked like a tool for measuring.
- The compositor moves it alone. Each half goes through sixteen outlines of its waves without end, scaled by one number, its level. The stroke is not
  scaled with them, so it is as fine at a whisper as at a shout. A level only starts a spring, up quickly and down slowly, and paints nothing. When a half has sunk its
  outlines are stopped: they would cost a picture for each of the screen, for a line that lies still (`nothing_runs_in_silence`). An outline scaled to exactly
  nothing is not drawn at all, so a thousandth of the waves is left.
- What is read is not what is shown (`line::Needle`). A sound counts with the second look, so keys that are hit are none. What never stops and is not loud is a fan: how
  quiet a room is, is learnt from the pauses, and a voice has to stand out from it. Music is louder than any hum and stays. Levels sink over the gap between two
  syllables instead of falling, and are told only if somebody could see the difference, five to ten times a second. They are read every 50 ms, and every 100
  while nobody speaks.
- Switched off, a half lies still and turns grey, and the word under it says so. Without the animations of Windows nothing swings: a half has its colour while
  somebody speaks, and is grey otherwise.
- `reel::a_voice` films it, `reel::what_a_voice_costs` measures it.
- A device is chosen for calls only (`eCommunications`), so music stays where it is. That is what Discord takes if it is set to "Default",
  though people report that it does not always follow in the middle of a call. Windows also has a choice per program. Neither way is documented, but
  that one changed with Windows 11, and leaves its choice behind after we are gone. So we do not use it.
- **The devices are folded up.** At rest the panel is the card of the call. The microphone and the sound each have an arrow in their button: the button
  switches it off, the arrow opens the one list under the card. Two buttons side by side would have been six in the row, so it is one plate with a thin line in
  it and two places, each with a light of its own a little inside. The lists are in `State::unfolded` (`company::LISTS`), never both, and share one card and one
  tick, so one turns into the other. Another opening of the panel begins without them; Escape folds one before it closes the panel.
- Whether Discord went there can be seen: it has a stream open on some device. The tick goes where one clicked. The list folds when that was seen (650 ms)
  and Discord is there (`line::then`), or has nothing open that says otherwise, as when it is muted. If it is still elsewhere after three seconds, the tick goes
  back and the list stays.
- **Then nothing is offered that would do nothing.** Discord has a device of its own, or does not follow in the middle of a call; from outside both look alike.
  Another choice would only change Windows behind its back. So the list has the one that is in use, the way to Discord, where it can be changed, and one row
  that connects Discord, after which its whole list can be chosen here (see below).
- A device goes by what tells it from the others (`line::named`): “Studio Mic”, not “Microphone”, but the name of a screen and not that of its graphics card, and
  whatever somebody has called it. The page of the sound has the same names.
- The body of the panel is there even with nothing in it, one unit high. A new one could only fade in, and not turn around on its way.
- The arrows turn on layers of their own (`arrows.rs`, `Ui::arrow`). `steps::call_lists` films the lists, `the_devices_fold` goes through them in the whole program.
- **Other calls are not in here.** A microphone in use and something playing is a call in Zoom, but also a voice message in WhatsApp, and dictation or a
  recorder in a browser, where one process has the sound of all tabs. Discord can be asked; these cannot, and a wrong "call" is worse than none.
- `reel::a_call_opens` films it, `reel::a_call_is_heard` measures it, and the tests in `platform/line.rs` have a sound system of their own.

**Who is in the call** (`core/company.rs`, `platform/company.rs`, `shell/company.rs`, `shell/faces.rs`). Optional. The line is Discord's own local pipe
(`discord-ipc-0` to `9`), with an app the user has made.

- No secret: AUTHORIZE with a PKCE challenge, and the exchange as a “Public Client”. The switch for that is tried at once by renewing the key, or it
  would only fail after a week. Discord lets the makers and testers of an app use this pipe, nobody else, so there is no app of ours for everybody.
- It asks for `rpc`, which Discord grants to an app the user made themselves and which covers reading the call and choosing devices; the narrower
  `rpc.voice.read` and `rpc.voice.write` scopes require Discord's own approval and fail with `invalid_scope` on personal apps. Should `rpc` alone not
  be enough for the list of people, the voice scopes are asked alongside it. A key from before may only read; everything goes on with it, and the right
  to choose is asked for in one step (`Guide::more`) when somebody wants to choose a device. Once Discord has said no, nobody is led there again until
  the bar starts anew.
- **It sets one thing: the device, when somebody chooses one.** Then the arrows open Discord's own list, and Windows is left alone. Discord's documentation:
  one app at a time can change the voice settings, they are locked for other apps meanwhile, and *“Settings reset to what they were before being changed
  after the controlling app disconnects.”* Everything about it follows from that:
  - The choice is good for one call, and the list says so. Until the call ends the line is kept, also during a game or with the screen off; it only sleeps.
  - When the line is lost, the device is set again with the next one (`Held`). If that takes longer than one try, or fails, a notice says that Discord has its
    own device again. Nobody should speak into another microphone without knowing.
  - Whoever chooses while there is no line, just after signing in or when Discord has hung up, is not told no: the choice waits for the next line, which is
    tried at once. If there is none, that is said.
  - A restart of the bar cuts the line as well. An orderly end writes down what was chosen (`call.bin`, sealed, only ids of devices), and a bar that is back
    within two minutes sets it again. After a crash or a longer time it only says so: it may be another call.
  - Whoever changes the device in Discord has the last word, and it is not set again. Taken back within three seconds it counts as a choice that failed.
  - The switches are not set over the line: they would jump back, too, and a muted microphone could open by itself. They are still pressed in the window.
    Should one that was off be on after the line was lost, that is said.
- Who speaks is asked only while somebody can see it, and nothing at all outside a call, or with the screen off or during a game unless a device is held.
- The ring is a layer of its own, one per picture, that only fades. Nothing is painted or laid out when somebody speaks (`reel::ten_talk`).
- Names, channel and pictures are only in memory. Pictures go with the person.
- `tests::ten_people_talk` and its neighbours in `platform/company.rs` use a Discord of their own. `the_guide_leads_there` goes through the guide.

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the velocity at that moment, and the next spring starts with it from where the thing is on screen
(`glass::run` gives no initial value then). The position of the model would be a jump: the screen is 15 to 30 ms behind it, and never the
same twice, which made up to 8 px when songs were skipped quickly.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

A panel grows out of its icon, but from the edge of the bar and not from on top of it. It goes back in one piece (`Glass::fold`): glass, content,
shadow and live pictures shrink a little towards that point (`layout::door`) and fade on the same curve, from the first moment to the last. As the
point lies on the edge of the bar, nothing can get past it, however far the panel has come. Opened again on its way out, it is the same panel that
turns around. An island that is open itself becomes small again, and keeps what was in it until it nearly is.

**The glass sets out before its page is painted.** What is on a panel comes to light 40 ms after the glass, and painting it takes two to eight. So
`Overlay::set_out` only moves the glass, and `fill_in` paints in the turns after, once the compositor has heard of the first: the page with all that can be
clicked on it, then a large clock, then its list strip by strip. The panel begins that much sooner, and nothing holds up what begins meanwhile. `App::turn`
does it before it looks at a single event, so nobody ever finds a page empty. What does not come out of the dark (windows, Alt+Tab, menus, a widget
that turns into itself) is painted at once. Direct2D collects what it is told and works it off when it has enough, so whoever measures one layer alone
measures the debts of others: a flush after each tells who made them.

What it belongs to is the button it came from, unless it is the panel of a whole widget (`app::whole_of`): that one stands over all of the widget,
whichever part was clicked, and stays where it opened while the widget changes its width. So it never wanders under the pointer.

A place is kept for something that is coming only as long as it is coming, and a list ends in words, not in a sign: a grey dot that stays and half a
round sign over the foot both look like loading that never ends.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is three visuals. The outer one glides along the bar, and grows or shrinks when the app comes or goes. In it, one grows under the
  pointer, by an expression, and the picture in there is squashed by a click and hops.
- The music in the bar turns into its controls and back (`shell/fold.rs`). One number goes from 0 to 1 on a spring without overshoot, and every
  part follows it by an expression, each in its own stretch of the way (`motion::Stage`). So parts come one after the other, yet turning around
  halfway is one spring turning around. The island keeps its width, and nothing beside it moves. In the wide music the words are no part of
  that: only the wave steps aside, and the buttons come in the place it leaves, the one it leaves first before the others.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

When the bar makes room, everything in it sets out at the same moment (`Cx::now`) on the same spring (`Motion::room`): the edges, the widgets,
the icons. Then they stay side by side whatever happens on the way, because springs add up. What is in a widget holds on to its left edge
(`Glass::pin_left`), and an icon that comes or goes does so where the gap opens or closes (`core/layout.rs`, `carried`).

The music stays one page whatever the song (`fold.rs`). Each line, the picture and the colours turn into the next at the same moment
(`come`, `leave`), a line that says the same is not touched, and nothing is scaled. The wave rides on `Page::end`, the
moving end of the song, and the words fade out before it (`soft_right`), so a widget on its way to another width never cuts anything. What comes
after the song in the wide widget lie inside the glass (`Drawn::inside`). Its covers have a module of their own, `covers.rs`, see below.
Every size of the music has these same parts, so another size is no other page. Players tell a song in
pieces, so `core/songs.rs` holds the last one until title and picture are both there, 450 ms at most.

A player that hangs, or that Windows has put to sleep, never answers. All of them are asked on one thread, so each question has four seconds
(`media::within`), and the others go on. An output that comes back under the name it had is another object to Windows, and the old one says
nothing any more: it is asked whether it still answers before it is taken for the same (`audio::anew`).

**Which player is shown** is up to `core/players.rs`, not to the "current session" of Windows, which changes with every advert. ButterSmooth looks at all
sessions and knows each by a key that stays. The rules, in this order:

0. YouTube Music with our extension, and Spotify, are music, and come before any other video or sound while they play. Music takes over from a
   video after 3 s even if that one goes on; a video never takes over from music that plays. If the music is paused, the rules below hold.
1. A player somebody chose stays until its session ends, whatever else plays. "Always the one that plays" in the menu undoes that. A song started from
   ButterSmooth is no such choice, but its player is taken at once.
2. The only one that plays is shown. If the shown one is paused, another that starts must play for 3 s and the pause be 5 s old; if the shown
   one still plays, another that starts later needs 8 s. So a preview, an advert and a short pause take nothing over.
3. If nothing plays, what was shown stays. A gap of 2 s between songs is no new start, and a session that vanishes keeps its place for 1.2 s:
   browsers end one and begin another between two videos.

Nothing polls: `Pick::due` says when to look again, and it is empty as soon as nothing is undecided. The other player is mentioned after 1.5 s, as its
icon beside the left zone of the wide music (`Zone::Other`) and in the menu. A click there changes only what is shown and controlled; both go on
playing, and "Pause ..." in the menu is a line of its own. The compact and the normal size have only the menu, since the wheel is the volume.

**What a player says is only read inside of its own events** (`platform/media/kept.rs`). `Windows.Media.MediaControl.dll` frees what `GetPlaybackInfo` and
`GetTimelineProperties` hand out while another thread may be asking for it, and then Windows ends the program with 0xC0000374. The events of one player come one after the other, and
nothing is replaced while one of them runs. So the values are copied there, and everybody else reads the copy. Only a player that was there before us is asked once. `media/race.rs` puts a
made-up player behind the real session of that file, in a process of its own; asked in the old way it ended in a fraction of a second.

**YouTube Music is a player of its own** (`core/stage.rs`, `platform/media.rs`, `shell/tube.rs`). A browser has one session for all that is in it, and Chromium
gives it to the page that began last (`ActiveMediaSessionController`, `AudioFocusManager`). So a video on another site took the title, the picture, the line and
the buttons away from the music, and "pause" paused the video. From 1.2 on the extension says `play` for its tab: song, whether it plays, where it is and what can
be done. It says so when something changes, and in between the place is counted.

- The tab goes through the same `Pick` as the sessions, under the key `TAB`. Its buttons and its line go to the page (`press_player`), never to Windows.
- The session of the browser that repeats the tab (same title, begins or stops within 1.5 s of it) is hidden, or the song would be there twice. When it tells of
  something else, it is a player like any other: with the tab playing it waits its turn, in the menu.
- The tab stops for a moment between two songs. The app waits 250 ms before it believes a pause it did not ask for; the page cannot, since a tab in the background has slow clocks.
- Of several tabs with YouTube Music, the one that plays counts. If it stops and another plays, that one follows after 1.5 s.
- An extension from before 1.2 says none of this. Then it is as it was: the session of the browser is all there is.
- **Only YouTube Music and Spotify** (`music.only`, off): nothing else is ever shown. Without the extension nobody can tell the music from other pages, so a browser
  is not shown at all, and the setting says that and offers the extension.
- **The media keys** of the keyboard are not ours. Windows gives them to the session it takes for the current one, so they may still pause the video. We grab none of them.

**The cover.** Chromium gives Windows a picture of about 150 px (`kDesiredImageSize`), and the largest one here is 340 points wide, 510 px at 150 %. So the cover of
the tab comes from its address, cut by Google to what is needed: 544 up to 160 %, then 720, then 1080 (`tube::pictures`, `side`). A video is asked for as `hq720`,
`maxresdefault`, the address the page has, then `hqdefault`; the grey one that stands for a missing one is not taken. Hosts and sizes are limited as before. It comes within 450 ms or the
smaller one, which the row of the next songs has already, is shown first; then the finer one comes over it, and the old one stays below until it is there (`Ui::solid`,
`a_finer_cover_takes_over_softly`). One cover of 544 is 1.2 MB in memory, and there is one at a time. Spotify's picture comes from its own program and is as it was.

**A film** (`core/thumb.rs`) has a wide picture of 48 by 27. Black, plain and blurred bars are cut off only if both sides have them and a common shape
is left. The names of sites come from window titles, and " - YouTube" leaves the title. The next songs belong to Spotify and go with it, and
the words get their room; pinned playlists stay, because they start something whatever plays. The buttons are made from what the session says
it can do (`controls::row`), so none is dead. Without a length the line is whole and quiet, and cannot be dragged.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Changes on a page

Another step, tab or page, a row more, an error, results that arrive: a view paints what is, and never says how it got there. It only **names its
parts**. `core/flow.rs` compares the names and the ink of before and after, and `shell/flow.rs` has the compositor do the rest.

**One thing moves, the rest only changes its light.** The thing that moves is what the change is about: the light behind a tab, the rows that make
room, the card of a step, the glass that gets another size. The words of another page stand still.

How much of that shows depends on the surface. `Motion::manner` has all the numbers, in two registers (`views::manner` says who has which):

| | *quiet*: the settings and their guides | *lively*: home, quick settings, Start, Spotify, menus |
| --- | --- | --- |
| what stays (`glide`) | a spring without overshoot, ω 28 | the same, ω 30 |
| what goes (`leave`) | 90 ms | 80 ms |
| what is new (`enter`) | 180 ms, 20 ms after the old begins to go | 170 ms, together with the old |
| the same in other colours (`melt`) | 160 ms | 130 ms |
| another page comes from (`come`) | nowhere: light only | 4 units to the side, if nothing else moves |
| the light behind what is chosen (`reach`) | glides to a neighbour; further away it goes out here and on there | always glides |

What is new gets its light on `GENTLE`, which begins softly and settles for long. Another page of the settings is there for the eye after 170 ms, and
everything has come to rest within 320 ms at the latest (`all`). The register is chosen by what a surface is for, not by taste.

The setting *Motion › Character* is about taste. **Springy**: the bar and the panels swing a little when they open, icons hop, a cover flies over
to its panel, and panels change in the lively register. **Calm**: no spring overshoots, nothing hops or flies, and all surfaces have the quiet register.
The settings are quiet with both. *Speed* stretches all of it.

| | what happens |
| --- | --- |
| same name, same picture | glides to its new place, or stays |
| same name and words, other colours | one dissolves into the other |
| same name, other words | the old ones go, then the new ones come; in the quiet register where they belong, if that is further than one and a half times their height |
| new | appears in its place, in the room that opens for it |
| gone | fades where it was, while its room closes over it |

The panel, its height and what is below go on the same spring from the same moment, so all of it comes to rest together. Nothing is scaled and
nobody waits for a turn. The new page takes input at once. If windows show no animations, everything changes at once.

What a view has to do (`ui.rs`):

- Nothing, if it is made of the usual pieces: buttons, fields, switches, pickers, cards and labels name themselves.
- `part(key, r, ..)`, or `begin` and `end`, around a thing of its own, such as a row. The key says **what it is about** (the path of a file, the
  number of a step), never which place it has in the list. Parts can have parts: a picture in a row that goes on to be a title.
- `light` for what is behind the chosen one of several, with what they all lie in. It is a plate, too. The chosen one has a quiet fill; a frame is for
  the keyboard and for what the arrow keys choose in a list.
- `plate`, `card` or `row_card` for a box in one colour. It gets its place, size and colour from the compositor: the light behind a chosen tab, the
  knob of a switch, the card that grows. Painted with `fill` it could only fade.
- `within(key, ..)` around things whose names mean something else on another page.
- `unfold(key)` after a heading: what follows opens under it, no further than its card or the next heading, and closes into it.
- `out.place = (across, down)`: where this page lies among the others. Tabs count across, steps and pages of the settings down, a page inside
  another is one further across. That is all there is to a direction.
- `out.about`: what the change is about, for a list that has to scroll to it.
- `live()` in a part that changes by itself (a clock, a level) or under the pointer: it is painted at once, though it moves with the others.
- `at_once(..)` around what follows the arrow keys, and `out.brisk = true` while somebody types. Then nothing is delayed or moves by itself: what is
  found stands in its place with a third of its light and has all of it 90 ms later. If the panel gets another size, everything rides along with it.

What belongs to no part is the page itself. It changes at once as long as the page is the same, and fades with another page.

How it works, for those who change it:

- A dry pass (`Gfx::rehearse`) runs the view without painting, for names, places and marks of what is painted. If nothing has moved or faded,
  the page is painted over as ever, and there is no more to it.
- The pass also returns one number for the whole picture, and a layer remembers the number of what is on it (`Layer::holds`). If it is the same, nothing is painted.
  Most news make no difference to most widgets: every step in a panel used to paint eight of them again on every screen. Rather than decide for a hundred kinds
  of news who has to hear of them, which goes wrong one day and leaves an old picture standing, everybody hears of it and looks. A look costs a tenth of the
  painting. The number forgives nothing, not a hair's breadth and not another picture with the same content; `compose/told.rs` has every way to paint, and
  whoever adds one adds it there. `weight::others` compares what was left out with what it would have been, and counts that other screens do nothing.
  News of everything (`topic::ALL`) paints in any case.
- Three screens have three bars, and mostly they say the same. So a layer looks whether another one shows that number already, and then shows the same sheet
  (`Layer::share`): it is painted once and kept once for all screens of one scale. Whoever has something else to say takes a new sheet, and never paints over one
  that somebody else shows or that is still fading out. Only a second that goes by (`Layer::touch`) is painted on the shared one, as it goes by for all.
- Otherwise the old pictures are kept and the new page is painted on new ones. The compositor shows both cut into pieces, one for all that moves alike
  (`compose/pieces.rs`), while the painted page is hidden. After 320 ms it is one picture again. No frame is painted in between.
- Every piece is dear, more than the pixels on it: it is made, set out and taken down again, each some dozen calls. What is out of sight on a page that comes is
  part of that page and no piece of its own. When it was one, all the gaps between such parts were pieces as well: 82 on the longest page of the settings, for one
  that anybody saw. `weight::others::what_a_step_costs` tells what each step holds up.
- Bare ground is no piece either. A part says how much was painted in it itself (`Marks`), and a cut that meets only parts with nothing in them is left out. So nothing may be
  painted beyond the part it belongs to, or it is missing while the page changes: `nothing_is_painted_where_a_page_says_so` looks for that on every page.
- An animation costs six times what a plain value does, and one that moves nothing runs in the compositor all the same. What stands still gets a plain place, no clip and no light of its own.
- What is over is taken down a few pieces in each turn (`Flow::husks`). All at once it held up the interface for 4-5 ms, just when the hand goes on.
- Every piece has an `Animated` and a `Fade`, so where it is and how bright is known at any moment. The next change starts from there: three
  quick clicks are one movement, and going back halfway turns around.
- A page that takes the place of another is dark for a moment too. So its list sets out on sheets with nothing on them (`Layer::room`), and is painted in the turns
  after, a strip at a time, then the tiles, the gallery and the clock that lie on it (`Body::rest`), one tile and one slide in each. The wait before they come to light counts from when the page set
  out, so they come together, however long they took to paint. A sheet that is still empty is nobody else's picture.
- A strip with things on it that take long, such as the screens with their bars, says where they are (`Out::heavy`). It is painted in columns then, one of them in each turn.
- Two things take the system far longer than they look. A symbol of several colours, such as the weather, takes as long as fifteen words, each time: `Painter::symbols` paints it once and
  keeps it, and so any line that has some in it: fourteen subjects of letters with one each took 55 ms every time, and take 1.4 from the second on. What was not asked for the longest goes, so that
  all of them together stay under 8 MB, and all go once nothing is open. And the smaller a picture is seen, the longer it takes: an icon two pixels wide takes longer than on the bar. `Bitmap::less` halves it first, once, and only what
  is seen at an eighth of its size or less. Everything else is painted as it always was.
- The device paints on the processor with threads of its own, and even a small picture wakes them. It could do without them
  (`D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS`), which saves about 1 ms a second of an evening. But then the thread of the interface fills all pixels alone, and the pages
  with the themes and the screens hold it up for 6-7 ms instead of 4-5. So the threads stay. The segment heap of Windows was tried as well: no less work, and no less late.
- Out of view nothing travels, and nothing travels further than three quarters of the view, or of the one before if that was higher and the page is the same.
  It goes here and comes there.
- If nothing on a list stays, nothing of it moves: the view is in its new place at once, and stays open as far as the old one
  was until that has faded (`Body::stand`). With the glass on its way the edge goes along (`Turn::drift`).
- Old words fade on a curve that starts slowly. With the usual one they were gone in one frame, and the page was blank for two.

**What the settings do not say at once.** A row has a short label and, only if that is not enough, one short line. There is no paragraph anywhere, not in the
guides either. What is longer, but has to be found (what goes online and when, what ButterSmooth may do with an account, when consent ends), is a list of
facts behind one quiet row with a chevron: `List::more` in a card, `List::aside` among the lines of a step, `List::fact` for each fact. Something that
goes wrong and wants an answer is never folded away.

- Which are open is in `State::unfolded`, by names from `settings::FOLDS`. All are closed again when the window closes, on another page and at the next step.
- It is not part of `views::key`. So opening one is a change of the same page: it can be turned around halfway, needs nothing with animations off, and
  the keyboard stays where it is.
- What has just been opened comes into view as a whole, if it fits (`Out::opened`, `Page::reveal`).
- Screen readers know the row as something that expands (`Role::Fold`), hear it when it does, and get the facts as its help text.
- `steps::folds` films it. A render with `-open` after its name has all of them open, such as `settings-privacy-open`.

What can be shown is not told: `List::service` is who is asked for something and whether that is on, `List::examples` what can be typed in Start. A click tries it.

**The marks of other services** are in `shell/services.rs`, one entry of `Mark` each, and drawn from the makers' own drawings (`Painter::drawing`, sharp at any
size). Where each is from and what its licence says is in `crates/shell/res/marks/README.md`. None is drawn after memory: without a source there is a neutral sign.

The bar has ways of its own (above). Alt+Tab is left out (`views::stages`), since what is shown while keys are held has
to be there at once.

`shell/steps.rs` films all this off the desktop and judges the frames: no frame may bring half of a change, there is always something to see, and all is at
rest within 360 ms, in the settings mostly within 260. The words of another page of the settings may not move at all (3 units would be let through).
A new page gets a line there. `cargo test -p smooth-shell steps::guide -- --ignored`, and `SMOOTH_FILM` names a folder for strips to look at,
`SMOOTH_FILM_LANG=fr` has them in French.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

What was painted is given back when it has been quiet for some seconds (`App::give_back`), never during a movement. That is not as simple as letting go of
it. Surfaces lie together on sheets of several megabytes, and one small surface that stays keeps its whole sheet. So does the device: it
is only gone with the last thing that came from it. Hence, after a lot has been painted and when nobody is looking, all that can still be seen is
painted once more on a new device (`Gfx::renew`, 30 to 60 ms on three screens). The old pictures stay on show until the new ones are there. This
is only worth something if nothing at all stays behind, and what does is easily overlooked: a drawing, a brush for a piece of
text inside a layout, the shadow of glass that is not to be seen at the moment, the slide of a theme nobody has come by. `Gfx::held` counts surfaces on an earlier device,
and `weight::nothing_grows` wants that to be none.

After heavy use the heap of Windows keeps 20 of its 44 MB for blocks that are long gone: they lie between small ones that stay. `SMOOTH_MADE_OF=1` has
`nothing_grows` say what the memory consists of. The newer heap (`heapType` in the manifest) gives them back (70 to 58 MB), but in a first comparison
panels and pages took a fifth to a third longer to begin. Until that is measured on a quiet computer we do not use it.

Pictures (covers, faces, previews) have a limit in bytes, not in number, and those looked at longest ago go first (`State::thin_pictures`).

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

**Nothing here asks another process without an end.** Windows, Explorer, the clipboard, Credential Manager and other programs' windows may all hang. Whoever wants to know something at a click asks
through `shell/later.rs`: the answer is there within 30 ms while a panel opens, or 100 ms at a click, as it nearly always is, and is used in the same picture. Otherwise the panel opens without it, and what comes
later is taken up then (`platform/patience.rs`). What nobody waits for goes to a thread at once. What we copy is written by a thread too (`clipboard::write`), with one try after the other while somebody holds the clipboard.

`platform/asks.rs` watches over that in debug builds and tests. It puts itself before the few doors in `ntdll` and `win32u` through which a thread waits for another process, in our own process only, and notes
who was asked on the interface thread, by whom and for how long. `the_interface_asks_nobody` goes through all panels with it. Services of Windows itself are let through (fonts, the session, the text
services): no window can be painted without them.

What comes again at rest, the look around, the measuring and the files of the agents, comes at one beat (`App::on_beat`), so the interface wakes up once for all of it.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

The start has an order (`App::new`), see [The start](#the-start). `bench::how_soon_the_bar_is_there` measures our own part of it.

What is done often must be cheap, and is measured (`bench::what_arranging_costs`, see "Trying things"):

- Something carried moves by one number in the compositor (`Glass::carry`), once for each picture of the screen: `platform/beat.rs` waits for the
  compositor's clock, and until it answers, steps of the mouse only replace each other (`App::follow`). While the last picture is still on its
  way, Windows keeps the mouse to itself.
- `topic::PLACES` says that widgets have other places or sizes. No widget is painted for it unless its key or its size is another one, and places are
  whole pixels, or being pushed aside would make it a pixel wider. `App::near` is news for the screen of the hand alone. The others, saving
  and what is measured meanwhile (`App::owed`) wait until the hand lets go.
- The waves of all screens go by one property set (`parts::Dance`), and two looks at the music travel together. Beginning an animation and hearing
  that it is over costs more than what is in it, and woke the interface three times for each. So the compositor runs a clock for as long as a song
  plays, works out from it where the bars are, and something new is four numbers. After silence the clock stops by itself.
- The compositor's clock is not ours (`compose/pace.rs`). With a screen of 360 pictures a second it is 8 % ahead, as `CompositionScopedBatch`
  and films say alike. The hands of a clock were five seconds wrong after a minute, and new steps of the waves lay in the past after one second, so
  they jumped 15 times a second. Its pace is measured at the start, with other screens, and while something goes by it, between the ends of two
  animations: when they begin nobody knows. What goes on and on gets its time with `lasting`; short movements stay as they were judged by eye.
  `reel::the_waves_glide_on` and `clock::film::a_face_keeps_time` prove it.
- **To paint is dear, however little it is**: one picture of 16 pixels is 0.7 ms, for the flush of the device and the threads it wakes, and to show one that is
  there on all screens is 0.1 (`compose/costs.rs` measures such things one by one). So what comes again and again is kept: an icon of the
  notification area has its last 128 pictures (`compose/flick.rs`), and all bars with one scale share one brush.
- A volume that turns is the same thing: a sign, a number and a bar on every screen, up to a hundred times a second. The signs and numbers are kept
  pictures (`Ui::say`), the bar is a layer that grows. Everything around them is painted once, with room for the widest number, and stays: where only the
  value is news, `steady` says that nothing else would look different, and nothing is painted. `what_is_painted_in_place_looks_the_same` holds
  every volume against a page painted afresh.
- A program that fades the volume reports each step, and to read all devices and sessions again costs forty times as much as to read the one number. So a
  report of the volume reads only that (`Cmd::Turned`), and what nobody could see is not passed on (`Sound::is_news`) unless a slider is in sight.
- A thread that waits for a time must not have one that is past and cannot be met: it does not wait at all then. The media thread did
  that when the player that was shown had gone with a look still due, and kept a third of a processor busy until somebody played something (`media::alarm`).
- A shadow is painted when somebody can see it, not when the glass is made.
- Programs report the place of their caret and of every scroll bar, hundreds of times a second. After each such call `wins::watch` stops
  listening for a moment and then looks for itself where the window is. Whoever goes on like that for a second is only looked at for the next two:
  to stop listening and begin again ten times a second costs more than all the rest of that thread. The window of Explorer behind the tray is remembered: looking for it
  asks for the program of every window.
- What other programs do many times a second must not reach the layout. An icon in the notification area that moves is only another picture on a
  layer of its own, or nothing at all while nobody sees it (`App::take_tray`, `App::again`). It used to have all bars laid out again twenty times a
  second. A window with another title is no news for the bar.
- Such an icon is passed on at most every 60 ms while it is in sight and once a second while it is not (`tray::Told`): a new picture is painted for
  every scale, and one the size of a letter looks no better for fifty a second. The last one always comes, whoever opens the list gets it at once,
  and an icon that is new, gone or to be clicked in another way does not wait.
- Programs ask the taskbar whether somebody may be disturbed, or whether it hides, and a game that ran did something of the kind with every picture, 355 times a
  second. Each question woke the tray twice and Explorer once, and the game waited for both: 10 ms a second here, almost all this program used during a match, and
  26 in Explorer. The same question now has the same answer for a tenth of a second (`tray::question`). Only what changes nothing is one, and whatever is told
  in `WM_COPYDATA` and is none makes all answers old. Where the taskbar is (`ABM_GETTASKBARPOS`) still goes to Explorer: the answer has to be written into
  the memory of the program that asks, and this one opens no other, least of all a game that is watched over.
- A slider under a finger is news with every picture of the screen, 360 times a second on a fast one. It moves that often, but the bars are only
  painted when they would say another number (`bar::heard`), and laid out only when that is wider (`App::sounds`).
- To go through all sounds of all devices takes ten to thirty milliseconds, and every program that opens one is news. So `audio::Ears` only does it when devices
  come or go, and otherwise looks at the one that is new. Two things about Windows took long to find: it says nothing of new sounds until somebody has
  counted the old ones, and a session never reports that it stops if it came with the news of itself, or from the same manager that reports the news.
  So the sessions that are followed always come from a manager of their own.
- What is asked over and over keeps its thread, its connection and its prepared question as long as there are answers (`agents::Reader`): opening the database cost
  ten times the question.
- Files are written when something in them has changed. Numbers that always change, such as the use of the plans, wait for a quarter of an hour.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## The start

The bar is there before anything else, and complete. In this order:

1. Files, the open windows and the graphics device are looked up on threads of their own, all at once. Whatever the first picture does not need
   (`util::thread`) begins once that is there (`hold_threads`).
2. The windows of the bar are made for all screens, still empty, and the strips are made known to Explorer, on its own thread (`claim`).
3. `bar.bin` has the bar of the last time (`core::kept`): pins and their order, names, icons, plan limits, weather. All of it is looked up again
   afterwards, and what is the same is not painted again. Pinned icons of the notification area stay until their program has sent them again, for
   eight seconds at most.
4. The song, the network and the microphone change the width of the bar, so they get up to 40 ms (`App::hear`).
5. One picture on all screens (`App::begin_to_come`). From here on it can be clicked. Where a window reaches the edge it is the bare ground of the bar, as
   tall as the taskbar of Windows and in front of it.
6. The taskbar of Windows goes, in 290 ms, before Explorer is asked for anything (`taskbar::hide`, see [Taskbar](#taskbar)). Then Explorer has it hide
   itself, and leaves room for the strips, asked for together. In that order, because next to a taskbar that is still there Explorer would put our strip above
   it. It is asked again until every screen has its room (see [Taskbar](#taskbar)). It lays out all maximised windows for each of these requests, one screen after the other, 20 to 120 ms for each. For a moment they have the whole
   screen, and nobody sees that, as the ground lies over it. Those two sizes could not be made one so far: Explorer puts our strip above its own taskbar for as long as that does not hide. A strip is not asked for again where it already is (`Strip::moved`).
7. `App::let_in`: the bar comes over the free desktop as soon as the taskbar is gone, and what lies on the ground of the others once Explorer is done,
   after 1.5 s at the latest. Where windows still reach under the bar by then, the ground stays as tall as it is until they do not
   (`Overlay::has_room`). Neither begins before the song is known, so nothing has to make room for it.
8. The tray host opens then, once there is room on all screens or after another 2.5 s, and not before: from that moment every program gives it its icons, and what Explorer is asked for
   has to wait behind them and needs a helper process. To have those icons we send `TaskbarCreated` ourselves, to four windows every 4 ms and not in one broadcast: some hundred hear it, and many programs draw their icons anew. Our own windows hear it too, so it
   counts only if the taskbar of Explorer really is another one (`taskbar::is_new`). Explorer shows its taskbars again some 200 ms after that.

What is slow does not hold up a click: open windows are listed by a thread of their own (`jobs::windows`), icons that come in one by one are painted
together, and the thread of the interface goes before others.

Once the first picture is there, **everything of ours gives way for four seconds** (`util::stand_back`): the whole process runs below the priority of other
programs, because most of the work is done by threads Windows keeps for us, and only the thread of the interface stays level with them. What waited in
`hold_threads` begins one after the other, 25 ms apart, and the list of all programs, the limits, the weather and the calendars follow later. Without that the
start took more than two processors for half a second, and the pointer had to share them. A click, a key or the start of a program ends it at once
(`step_up`): a program would inherit the lower priority and keep it.

How it comes is in `overlay/entrance.rs`, and each screen has its own way:

- **At the edge** (`Waits::Ground`): the ground comes to light in 230 ms, stays as it is while windows move behind it, and goes down to its own 42 pixels when
  what lies on it comes: from one end to the other, icon by icon, each rising 6 pixels while it comes to light. One second for all of it.
- **Over the free desktop** (`Waits::Unseen`): the block of butter falls to its place, and from there the bar spreads to both sides, one shape with its corners
  all the way. What lies on it comes to light behind the edge: `Way` asks the same spring when it gets there. The height is there before the width, or icons
  would stick out of a thin bar. Islands open one after the other from the side of the block; what is in them hangs on the one point that does not move.
  "Calm" drops the bounce and lets the block settle from close by. Other screens follow the main one by 60 ms for each screen in between. 1.4 s in all.

All of it is handed to the compositor in one go, and nothing is painted meanwhile. A window that is maximised or restored in the middle of it changes the shape of the
bar as always, and what is on its way goes on. What arrives late waits until the others have made room for it.

| When | How |
|---|---|
| At log-on, by hand | the whole of it |
| Restart and update, `--take-over` | `Show::Over`: it comes to light over the bar of the copy before, all at once |
| The copy before does not know that, or `--make-way` | the same, over a picture of that bar |
| After a crash, on a new screen | `Show::Quiet`: the ground is there at once, what lies on it comes to light |
| Explorer has restarted | the bar stays, and only its room is asked for again |
| Back from hiding, other settings | `Show::Rise`: over the edge |
| Closed by hand, `--quit` | `Overlay::depart`: back into the block, or at the edge first what lies on the bar and then its ground, in 220 ms. The taskbar of Windows comes to light under it in that time (`taskbar::give_back_softly`) |
| Animations are off, the bar hides, something fills the screen | nothing to see |

### From one copy to the next

A restart and an update never leave a moment without a bar. `ButterSmooth --take-over [--try]` starts the next copy beside the one that runs, and `update::take_over(exe, args)`
does that from inside: **the one way to restart, whatever for**. It can be called from the running copy itself, returns at once, and needs no waiting for the old process.
Without a running copy it is an ordinary start. In `shell/heir.rs` is who does what:

1. The next copy asks the one before to write down all it knows. That waits up to 30 s for a good moment: no panel open, nothing in the hand, no answer of an assistant under way.
2. It reads that, makes its windows and paints its bar, unseen, over the other one, which still takes the clicks. After 700 ms all that comes late is there, too, and then
   it comes to light in 260 ms, all of it at once.
3. It takes the keyboard, once no key is held.
4. Its tray stands behind the other one, is given all icons and badges (`tray/legacy.rs`), and goes to the front. No program is asked for its icon again. What still arrives at
   the other one is passed on.
5. The one before fades away under it and ends with 102. If the settings were in front, they are again.

Until the last step the one before still has everything it needs to go on, and does so if the next one ends, or is not ready 15 s after step 1: then it is ended. After an update
`ButterSmooth.old.exe --handover` then puts the files back. The two may be of different versions, so the messages of `heir.rs` and `keeper.rs` keep their numbers and meaning for good. The
list of icons has a number of its own, and who cannot read it asks all programs.

The copy that goes gives way to all others from the moment it fades (`util::last_in_line`).

**What is not done** counts as much, because it is felt in the pointer. Explorer is not told again that its taskbar hides itself when it says that it does: that had it lay out
everything anew, for a quarter of a second. No program is asked for its icon. And the thread of the tray goes before everything, also while the rest gives way: every program that
changes its icon waits for it, and if such a program listens to the mouse as well, the pointer waits, too. `examples/stutter.rs` watches the lock all windows of a session share, and with
`hooks` also how long those listeners take, and every step of the mouse. Only the steps in the midst of a fast movement tell a pointer that is held up from a hand that rests.
Beside a game or a program against cheating it says so, and leaves `hooks` out.

**The strips belong to nobody who leaves.** Explorer drops a strip as soon as its window is gone, 2 to 30 ms later, and has every maximised window laid out twice until there is the next. So the
windows Explorer knows are not those of the bar: the guard makes them, hidden, and passes on what Explorer says about them (`platform/keeper.rs`). It stays while copies come and go, and
watches over whichever is there. The next copy finds a strip just where it wants one and only writes itself down as its owner. Nothing is asked of Explorer. That
is so after a crash as well. If Explorer gives no room to such a window for two seconds, or there is no guard, the window of the bar stands for itself, as it always did before.
As the guard may be older than the program, Windows keeps the file it was started from. An update moves that out of the way as `ButterSmooth.old1.exe` and so on, and it is deleted once it is free.

A copy from before all this, and `--make-way`, go the old way: that copy ends with 102 and leaves the taskbar hidden, and the guard
waits up to eight seconds for the next copy before it gives the taskbar back. After a crash it starts that copy itself. Its strips go
with it. The next copy has written down where they were, and has its own guard keep these places at once (`taskbar::keep_early`), most of a second before it has windows. Strips that nobody keeps are
in `strips.txt`, for the next one to clear away. So that nobody sees the desktop in between, a process with a
picture of the bar stays (`hold.rs`, `--hold`): it copies the screen where the bar keeps windows away, lets clicks through, and goes when the next copy has come, or
after eight seconds. Whoever starts the next copy must not wait until every process is gone: the guard and the picture wait for *it*.

**How long it takes** is in a table if you want it: make an empty file `start.log` in the data folder. Every start adds what happened in its first
twelve seconds, counted from the moment Windows created the process: our own steps, each request to Explorer with its reason and how long it took,
and what Windows itself says: how much room it keeps free on each screen, and how many of its taskbars can be seen. After that a line follows for
each change, so it also tells about new screens, waking up and a new Explorer. `SMOOTH_TRACE=<file>` does the same.

**What makes the pointer stutter**: `cargo run --release -p smooth-platform --example stutter -- 24 out=report.txt` records for so many seconds, whatever starts or
ends meanwhile: how regularly the pictures of the compositor come, each stretch in which no movement of the mouse arrives and whether that looks like a hand that
stopped, which threads of ours run for 8 ms or longer at a stretch and with what priority, and the lines of `start.log` beside it. It only looks.
`--example freeze -- yes` holds each thing that may hold up the pointer for 0.2 s on purpose, one after the other, and says which of them does. It
stops the mouse twice for that long, so ask whoever works on that computer first.

**Without touching the desktop**: `SMOOTH_STAGE="2560x1440 1920x1080"` runs the real start on pretended screens far outside the desktop. No taskbar
is hidden, nothing is registered, no keys are taken, and a pretended Explorer takes 20 ms for each request, or `SMOOTH_STAGE_EXPLORER` milliseconds. A `+` behind a screen has a window reach its edge. It remembers its strips in `stage.txt` of `SMOOTH_HOME`, so that a copy can follow another one there, too. Use it with
`SMOOTH_HOME`.

### The very first start

Once, where nothing of this program has ever run (neither `update.json` nor `bar.bin` is there), the block falls on the taskbar of Windows and melts; the butter runs to both sides, sets,
and is the bar. It takes 7.1 s and stays in the lowest 240 units of the main screen. `shell/first.rs` decides what begins when:

1. The bar is built as always, but nothing of it is seen, and the taskbar has not been touched. It begins once the list of apps is there and the bar was at rest for 350 ms, or
   after 4 s: then nothing else of the start wants the processor. Its pictures and its sound are made before that, on a thread of their own.
2. All of what is seen is handed to the compositor in one go (`compose/pour.rs`): one sheet with all pictures of the right half, on which a brush jumps from one to the next at up to 120
   a second, shown twice, once as its own mirror image. The block, the words and the parts of the bar move by themselves at whatever rate the screen has. Nothing is painted
   until all of the bar has come (`first_holds`), so the bar under the butter stays as wide as the butter is.
3. After 1.7 s Explorer is asked to let go of its taskbar, which fades under the butter in 1.2 s. Then the bars of the other screens come to light, all of each at once.
4. The real bar lies under the butter from 4.3 s on, and the butter goes at 4.72 s. The pictures are made for the size of this bar (`core/pour.rs`): 14 rows are as high as it is,
   and its ends are the ends of the last picture. Its parts come with four notes, Start lands with the last one.

A click, Escape, Enter, or anything that opens a panel ends it: in 170 ms the bar is whole, the butter gone, and the sound silent. Losing the keyboard does not end it. If something is full
screen, if animations are off, if the bar is at the top, or if there is nothing to melt over, the bar comes as it always does. What comes after it is one call, `first_card`.

The sound is a score in `core/score.rs`, made of sines, triangles and noise when it is needed, so there is no file and nobody else's work in it. `platform/chime.rs` plays it as a stream of our own: no
volume is ever set, the loudest it gets is a tenth of full scale, and as the last thing before Windows every number goes through a wall at a fifth. Over a game or
something else that is full screen there is none, nor if the sound of Windows is muted or on a stage. A call or an open microphone does not silence it: it comes once, it is quiet, and the user wants it so. If
Windows lowers other programs during a call it lowers this one too, and we leave that as it is. `start.log` says "with its music", or the one reason why there is none.

**The welcome after it** (`core/tour.rs`, `shell/tour.rs`, `views/welcome/`) is a panel that grows out of the middle of the bar on the main screen: the style, the clock, what to keep in
sight, the music, mails and BetterTrumpet, all set. Each step has a size of its own. Every answer counts at once, so the bar itself is the picture of it and there is nothing to
confirm. Left and right choose, Enter goes on, one can go back, and Escape or "Skip" leaves everything as it is and says where the keys are.

- Panel and bar are one body: the panel is a `Fan` as the list of downloads is (`overlay/arrivals.rs`), its joints are the same ones, and one spring moves both (`Motion::body`, and `bodiless` on the
  way back). `the_panel_and_the_bar_are_one` compares pixels at the joints. With islands it is an island of its own, `APART` from the others. The bar is at least `ASIDE` wider than the panel on
  both sides as long as that stands (`welcome::ASIDE`).
- Beside the body nothing is covered, and a click goes to whatever is there (`Overlay::body_area`).
- `Tour` says whether it stands. **Folded**: another panel, arranging, or something that has all of the screen; it goes into the bar at once and is back at the same step 220 ms after that has gone, or
  as soon as the screen is free, without taking the keyboard from anybody. **Away**: the window of the settings is open; only the block stays, and a click on it brings the panel back. Alt+Tab, the
  overview, menus and hints lie over it, and it stays when the keyboard goes to another window.
- When the theme changes, the panel that was there is cut away from above and butter that runs down hides the cut (`overlay/table.rs`, `core/table.rs`). The bar gets its new colours when the
  butter has reached it (`reaches`), and news of the bar wait until then (`App::pouring`).
- The block is the mark of Start, which is not seen in the bar meanwhile (`overlay/actor.rs`). It leans over to the pointer, and falls asleep when nobody does anything. Each jump is worked out once
  and runs in the compositor. It wears its paper in the shades that can be told from the ground (`logo::coat`, `APART`, a distance in OKLab); `nothing_is_lost_on_the_panel_of_any_theme` tries all.
- What flies is `overlay/air.rs`, one sheet of small pictures that all of it is cut from, and **how much of it there is stands in `core/crumbs.rs` alone**: `ROOM` is the most there ever is at once. It is
  behind the bar and the panel, or below the words of the panel, so that it never lies on anything that is read.
- What takes long to draw is made beforehand, one thing in each turn: the block in its sizes and what flies while the very first opening has nothing left that falls (`Overlay::warms`), the clocks of the next
  step while a style is chosen (`Overlay::prepares`), and the blocks of the themes after the page is there (`next_block`).
- The page is smaller where there is no room for it (`Body::of`). With the bar at the top the block stands in the panel.
- A download that asks to be installed shows the name where the opening had it (`welcome::name_at`). The installed copy stands its panel over the one that is there, and takes the paper off the block once
  that one has gone (`App::tour_unwraps`).
- With animations off nothing runs, jumps, flies or falls: sizes change at once and one panel fades into the other.
- Nothing moves while the welcome waits. Once it is over all of it is let go of (`clear_table`).
- `pages_of_the_welcome` takes pictures of every page, `from_the_butter_to_the_last_question` films all of it, `what_each_step_costs` and `what_the_welcome_uses` measure.
- The step is kept in `tour.json`, so whoever ends the program in the middle goes on there.
- `welcomed` is only written at the end or when it is skipped. Whoever switches the computer off in between goes on without the butter.
- A copy with a borrowed data folder (`SMOOTH_HOME`) never touches what starts with Windows.

**While nothing plays** the music is a small button (`State::puts_on`) that opens the lists of Spotify or YouTube Music where one of them is connected, or else whoever played last
(`music.source`, only the name of the app or the page). `music.idle` chooses between that and nothing. A file from before 0.2 gets nothing: that is how its bar has always been. The button is not there
before Windows has said that nothing plays, so it never comes and goes with the start of the program. `some_music_is_put_on` films it.

To see all of this on a real desktop beside the copy one uses, `SMOOTH_GUEST=1` together with a new `SMOOTH_HOME` makes it a guest: nothing is written to the registry, secrets
are only kept as long as it runs, those that are there are neither found nor deleted, and nothing is read of what other programs know about their accounts (`util::guest`). It neither reads nor changes the clipboard, and its screenshots are of a made-up screen.

**A download is asked first whether to install it** (`Moment::Install`, only when none is installed: `install::adrift`). That is the clear way, "Just try it" the quiet one. The installed
copy goes on at the same step, which `tour.json` tells it. Whoever only tries it is asked once more, three days later, in the place of the music (`Ask::Install`): `general.install_asks`
says when, and it is 0 again before the question is seen. Whoever has been welcomed by an earlier version, a package and an installed copy never hear of it.

**Only the installed copy starts with Windows** (`install::start_with_windows`). A download is moved or cleared away one day, and Windows says nothing about it. At every start an entry of ours
that leads nowhere is led to the installed copy, or goes if there is none (`moving::repair`). One that leads to a file that is still there stays, wherever that is.

**Install** in the settings is only there while the program runs from somewhere else than its folder (`install::offered`). It does what `--install` does, but the installed copy
takes over from the running one (`heir.rs`), so the bar stays. A guest is offered it only with `SMOOTH_PROGRAMS=<folder>`, and then everything goes there.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

If Windows takes the hook away after all, nobody is told (`keys/doubt.rs`). So now and then, and after a sleep and an unlock, raw input listens until the next key: if the hook hears that one too, all is
well, and nobody listens any more. No key is sent to find out. The new hook is set before the old one goes, and only while no key is down, or a release would be taken for something else.

Whether windows are being switched is for the hook to say, not for the shell, which may be busy painting: two quick Alt+Tabs can be over before
it has looked at the first. The windows follow `core/switch.rs`: by last use, and only shown when Alt is held for 80 ms or Tab
comes twice. So a quick press shows nothing at all. With Alt+Tab left to Windows, the hook lets all of it through.

**Alt+Tab is one choice in two places** (`overlay/switch.rs`): pictures in the middle of the screen (`views/overview.rs`, `overlay/centre.rs`) and a row in the
bar (`views/switcher.rs`), on the screen with the window in front. Both are drawn from `State::switch` and `State::selected`, so they cannot disagree, and
both have the same order: by last use, and the window in use at the end (`switch::away`). One Tab is one to the right in both. Up and down go by the rows of the pictures.

**One screen only** (`general.alt_tab_of`): the screen is that of the window in front, or of the pointer if there is none, and is decided once, at the first Tab
(`State::switch_at`), for the list and for the place. The windows are put in order before those of other screens are left out, since `Recent` forgets what it is
not told of. A screen without windows says so instead of offering those of another one, and the bar makes no room. If the front window is on a screen without a bar there is nothing of
ours to show them on: they are still its windows, but on the screen with the pointer. When the screens change while Alt is held the choice is dropped, and letting go leads nowhere.

The pictures (`core/overview.rs`) keep the proportions of their windows, fill their rows from edge to edge, and get smaller from row to row. Nothing moves while Alt is
held, except when a window is closed. The title stands once, at the foot of the panel and always at the same place; twice it was only noise. The others are a little darker than
the chosen one, minimised ones much darker, with the sign of their program in the middle. The panel comes and goes without any animation.

**A window is closed from there** (`parting.rs`) with the cross on its picture, with Del or W, or with the wheel button. W is the letter of Ctrl+W, and the hand that
holds Alt reaches it on every keyboard; Q means the whole program elsewhere, so it is not taken. The cross is small and its corner of the picture is all its own. It lies
on the chosen picture only: at once under the pointer, and faintly for the keyboard once the choice has rested for 350 ms. In the bar there is none, for a place there is hardly wider than it.
Its picture gets smaller and fades, the others glide, and only then is the window asked to close, never more than asked. If it has a question, hangs or refuses, it
comes back to its place, chosen unless something else has been chosen since, and the title says why. What has glided under a pointer that lies still was not pointed at, so a second click there does nothing.
From the first one closed on (`Closing::lifted`) all that is to be seen of a window is in the wall, since what is painted below could not glide with it.
The mark lies below the pictures, so it comes only when its picture has arrived. `App::closed_from_switch` is the one place that hears of each of them and how it was closed, and
`Closing::foot` is one short line at the foot of the panel, for which the title makes room and the pictures do not.

In the bar as few widgets as will do make room, from the apps on, and the clock last of all; the others stay where they are, at a third of their strength. Only windows
that share a program have a name beside them. If they do not fit with their names they stand without, then closer together, and then there is a part of them at a time.
A row longer than the bar takes its place. Where the bar is hidden there is no row: a piece of the bar that comes back for it was too much beside the panel.

Nothing is painted to show it. The hook tells when Alt goes down (`Key::Alt`), and both are painted then, out of sight (`Overlay::ready`); to show them, some
opacities change. `App::paint_switch` leaves the rest of the bar alone, for that has nothing new to say. Only the mark in the bar glides. After a minute without
Alt all of it is let go. Pointing chooses only once the pointer has moved, and one notch of the wheel is one window.

The live pictures (`compose/thumbs/wall.rs`) are the window manager's. One takes some 0.4 ms to make, so they are made four at a time from the moment Alt goes down,
the most recent first, and the panel never waits: until a picture is there, and for a window that was never shown, one sees the card and the sign painted below it. They are
let go of 0.4 s after the panel, or 2.5 s after an Alt without a Tab, so there are none at rest. They have a compositor of their own, which cannot be made to commit
together with that of the panel; the two may be one picture of the screen apart.

A program that runs as administrator keeps its keys to itself: while it is in front, Alt+Tab is that of Windows. Its windows are in the row like any other,
and can be switched to (`wins::activate`).

`shell/switching.rs` tries all of this with windows of its own on a desktop nobody sees, measures it from the key to the compositor, and films it.

Windows opens its own Start when Win is released and no other key came in between, so a key without a meaning is slipped in. While some games
run, even minimised, Windows takes no keys from other programs. That is tried out when Win goes down in a game, and outside of one once Windows
has refused a key, until it takes one again. Not at every press: other programs see that key too, and Telegram lost the next letter over it. Never with
Ctrl, Alt or Shift, since Ctrl+Win is what one holds to dictate: in a game the answer of the last time counts then. If it fails, Windows never hears that Win is down, and what it would have done with Win+E and the like is done by the shell (`Key::Native`). In a game only
Win on its own and Alt+Tab are taken, everything else stays with Windows.

The hook hears nothing at all while a program that runs as administrator is in front, and some games have the same effect. There Windows opens its own
Start, whatever we do. But it also tells everybody which window comes to the front. When that is its Start, and the key is ours, theirs is closed with the
command its button has, and ours opens (`shell/theirs.rs`). While theirs is open, Windows gives the keyboard to nobody else, so it has to go first. If
ours was open already, the key was meant to close it, and it stays closed. Whoever chooses the Start of Windows in our menu keeps it. Win+E and the like, and
Alt+Tab, are left to Windows there.

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the volume shows beside the clock instead (`core/bubble.rs`). One without the
other is somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## The language of the keyboard

Windows has one for every thread, so the label tells about the thread that is typed into (`platform/keyboard.rs`). That is not always the one the window belongs to: an app
from the Store sits in a frame of somebody else, and a console says it belongs to the program in it, which has none. For the console the window of its input method knows better.

- Nothing tells other programs of a change, and nobody asks again and again. There are four reasons to look: another window is in front, keys were let go that may have changed it
  (only told by the hook, never swallowed), `HSHELL_LANGUAGE`, and the window in which Windows itself shows its languages. Each time a thread of its own looks twice, 60 and 240 ms
  later, and sleeps again. The hook is not started for this alone.
- Win+Space and Alt+Shift stay with Windows. Its small list can do more than ours could (it knows the input methods), and with a second one of ours both would be on the screen.
  Ours is only the label. Where the list of Windows would lie on the bar it is moved off it; it is never hidden.
- The widget gets its place beside the clock once, the first time there is more than one language (`keyboard_came`). Whoever takes it off then has decided. With one language it is
  zero wide and offered nowhere.
- A window of a program that runs as administrator cannot be told to change. That is said, with the keys that do it.
- How an input method writes (あ or A) has to be asked of the other window. That waits 100 ms at most, and only happens for languages that have such a thing.
- Two input methods of one language, such as Pinyin and Wubi, have the same number for all programs but themselves, so they are one line in the list.

## Dictation

The bar turns into it (`Guise`), so there is no window above it and the keyboard stays where it is. It is one of the tools of the toolbox.

- **Nothing of it exists before the click.** The microphone, the engine, its threads and the timers are made by the click on the microphone, or by the key somebody has chosen for it. The microphone closes with “Write”, the cross,
  Escape, a locked session, one that goes to another screen or another person or ends, sleep, a dark screen, a game, another program in front, 12 seconds in which nothing was said at all, 25 after the last word, or 15 minutes. The
  engine is kept for 60 seconds, for whoever goes on dictating, and then its memory is given back.
- **The thread that has the microphone keeps the time itself** (`dictate::listen`). Whether the engine is stuck or the bar does not answer, the limits hold. It asks whether anybody still wants it before it opens the microphone, and
  again right before that begins to hear. Quitting and making way for an update close it before anything else.
- **At most thirty seconds wait for the engine.** A computer that is further behind stops listening and says so, and what was heard until then is still turned into text.
- **Three threads while it listens.** One takes the sound from Windows (`platform/mic.rs`, WASAPI, the default microphone, made into 16 kHz), one lets the engine think
  (`platform/dictate.rs`), and ours draws. The sound goes from one to the next in memory and is nowhere else. No text is written into a log or a file.
- **What the engine says** comes as three kinds of words: those that will not change, those that take the place of others, and those it is not sure of (`core/dictation.rs`).
  `core/dictation/letters.rs` compares the new text with the old one, first by words and then by letters. If a word is close enough, only the wrong letters melt and the right ones glide.
- **A letter is a picture of its own** (`compose/letters.rs`), with a sharp one and a few blurred ones that are painted once and used again. Its way, its brightness and its blur are movements of the
  compositor, so nothing is painted while they run. Only a change of the text costs us something.
- **The wave** (`compose/voice.rs`) is given the loudness of the voice, and the compositor moves its bars.
- **The words of computers.** The engine gets 25 English words that people say in every language, with a push of 2.0. With 3.0 it found two more of 26, but also heard one nobody had said.
- **The text comes in one block** (`platform/landing.rs`). A plain field of Windows takes it directly (`EM_REPLACESEL`, one step to undo). Everywhere else the clipboard is lent for a moment (`clipboard/lend.rs`): the text is only
  promised there, with the marks that keep it out of every history, so Windows asks us for it when the program it is meant for pastes. Another program with a window that asks before that gets nothing. A reader without a window, or one that comes
  after the program has taken the text, can see it for that moment, as with anything that is copied. What was there before is back 0.4 seconds later, unless somebody has copied something new since. If it could not be put back whole (cells of
  Excel, files that are still in an attachment, handles only their program knows, more than 128 MB) or its program does not answer, the clipboard is left alone and the text is typed.
- **Keys that wait in a program that hangs** must not find what was copied before. So the text is only typed after a second without an answer if the window has certainly gone through its keys: it answers at once, five times in a row.
  A window of a browser, or of a program made like one, answers while the page in it hangs, so it never counts as certain. If it isn’t certain after four seconds, nothing is typed, the text stays on the bar with a button to copy it, and the
  promise stays for up to 30 seconds: keys that arrive late get the text. For that long, whoever pastes elsewhere gets nothing, unless they copy something new. What remains: a program that wakes up later than that, or after ours has ended,
  pastes what is there then; one that answers while it waits for something else looks as if it were done; and if ours is killed in this time, what was copied before is lost.
- **What was copied is owed.** Everything is made anew before the clipboard is emptied, and if Windows refuses, it is tried again with pauses for as long as nobody has copied something else. The promise lasts a second if no keys follow. At the end of
  the program it goes back first; after the bar is gone the program waits up to eight seconds for it, four if another copy follows, and within the five seconds of Windows when that shuts down.
- **Between the last look and the keys** the focus can still move to another field of the same program, even one for a password: Windows has no way to look and paste in one step.
- **Terminals and what is written.** Terminals have keys of their own for it. What comes back is marked as old news, so no history has it twice. The field is asked first: a password, a window of an administrator or a window that is gone get nothing, and the text
  stays on the bar with a button to copy it. If another window is in front by then, the one the dictation began in is brought back first. The engine makes no paragraphs, and Enter would send a message in a chat, so
  a new line is a space.
- **The field is remembered, not only the window** (`landing::Target::remember`, `core::dictation::Place`). At the click the field says which one it is: its number in UI Automation, its name, the title of the window and the address of the
  page. All of that is compared before the text is typed, and once more right before the keys, with nothing in between that waits. Only an answer within 150 ms of the click, with the same title and the same field twice, counts as the field of the click; what
  comes later may be of somewhere else. What could not be read is not the same as what is not there, and equals nothing. If anything is different, or nobody can tell, nothing is typed, the bar says so, and a second click writes
  where the cursor is then. A page that throws its field away and makes the same one anew looks exactly like another conversation, so it costs that click too. In a chat that shows nothing of whom one writes to in any of the four, and
  keeps the field, a change is not noticed.
- **One text, one way.** While it is written, another click or key press begins nothing. The cross calls it back until the moment the keys are sent. If Windows takes only a part of it, only the rest stays on the bar.
- **Nobody listens where nobody can see it.** Whatever takes the bar from a dictation ends it (`App::turn_into`), and other tools wait until it is done.
- **The text goes when it is done.** Once it is typed, copied or dropped, nothing of ours keeps it, not even the sizes of texts that were measured to draw it. “Copied” is only said once
  the clipboard has it, and Windows is asked not to keep it in its history, which may send it to other computers.
- **Escape is ours only while the bar listens.** Then the hook of the keys keeps it; at any other time it is not even looked at.
- **The files of the engine** (`shell/dictation/fetch.rs`) have one address, one size and one SHA-256 each, packed and unpacked, all in the program. They come over a line that can break: what is there stays, and
  the next time goes on from there. They get their name only when they are whole and right. Their sum is looked at again each time the engine comes from the disk; if it is another one, the bar offers to fetch them again.
- **The engine itself** is in `vendor/tinyasr`, not a letter changed. Its page says which revision, and how to check that.

## Leaving the computer

`platform/session.rs` asks Windows what this computer can do whenever Start or the power menu opens, which takes no time and needs nobody to watch.

- Sleep is there with Modern Standby as well. Such a computer refuses to be suspended without a word; switching its screens off is what puts it to sleep.
- Hibernate is there if the computer can do it, its file is a whole one (the small one is only for a fast start), and nobody has taken it out of the menu of Windows.
- With an update waiting (`RebootRequired`) there are two more lines, that install it first. The plain ones stay: whoever is in a hurry must be able to leave.
- Nothing is ever forced to end. If a program refuses, Windows covers the screen, names it and lets one go back; the bar only gives the taskbar back once Windows says it is
  really over, so after going back everything is as it was.
- Shift with Restart leads to the recovery options, as in Windows.

## The tools of Windows in the search

- Device Manager, the console, the old pages of the Control Panel and the rest are a table in `shell/tools.rs`, and more pages of the settings of Windows beside it.
  Windows lists only some of them among the apps, and where it does, it does so under its own names. Such an app is found by all the words of the tool, and there is no second line for it.
- They are offered by what is there: the file has to exist. Home has the files of some tools that then only say they are not meant for it, so the edition is asked too.
  This is looked at each time Start opens, on a thread of its own, because features of Windows come and go.
- A tool counts a hundred less than an app that is as much alike. So the beginning of any word in the name of an app comes before it, and only who types the
  name of the file gets the tool above everything.
- `.cpl` files have no "open" in the registry, only a word of their own, so they go through `control.exe`.
- Nothing that shows or changes passwords is in the table.

## The search in Start

`core/search.rs` compares, `core/habits.rs` remembers, `shell/search.rs` puts it together.

- A name gives a number up to 1000: the name itself, its beginning, the beginning of a later word, the beginnings of several words ("vscode"), somewhere in the
  middle, letters in order, and a slip or two. From `SURE` on everything was typed right; no slip gets there. Small words ("de", "the") may be missing.
- Apps also go by their program and settings by what people call them, for less. What is open or was used a lot in the last two weeks (`screen.json`) gets some
  more, and most of all what was chosen for the same letters before.
- All of this happens on every key, on the thread of the interface, so names are kept ready and the settings of Windows are looked up in an index of their words.
  `what_a_key_costs` measures it. Only the results there is room for are put together.
- Folders everybody has and files opened lately are read at the first letter. The index of Windows is asked after 120 ms, for names without their accents and
  names with slips only once the fingers rest, and not at all if its last answer holds this one, too.
- What arrives late never takes the place of a good first answer, and what was selected stays selected: Enter may be on its way already.
- The panel grows with its results but does not shrink again until the field is empty.

## Start with a band

`views/start.rs` is what Start always was and stays the default; `views/band.rs` is the other one, with the time over the wallpaper. Which of them is worn
is `Look::start`, and the themes other than Butter name it. A file that has a theme and says nothing about Start keeps what it had.

- *Nothing is shown that is empty.* No wallpaper, no appointment, no workspace: the part is not there and the rest takes its room. If today is the only card
  it gets two columns.
- *With little above them, all apps have the room.* Sized to what it holds, Start with one pin and nothing else was a strip. Then it takes whole rows
  up to the usual height (`USUAL`, about that of the other Start) and the next one cut through its icons; with few apps it ends where they end. At that
  height what was found is no lower, so the field does not move with the first letter. A few pins with only all apps under them get the heading
  "Pinned": alone and unnamed, one icon looked left over.
- What is at the top is `search.band`: the wallpaper, nothing (then the wallpaper is not read for Start at all), or `own:<id>`, something people brought along
  themselves; `band_daily` takes another one of these every day. See below.
- *Text on a wallpaper is computed.* `core/cover.rs` reads the lightest and the darkest there is, once by how bright and once by how colourful, since a
  strong colour under a veil is not where its brightness says. `share` then says how much of the picture may be seen so that every word has its
  contrast over all four. A wallpaper that is calm shows more of itself.
- *The scene lies under the page* (`Ui::backdrop`, a layer of its own in `surface.rs`). Painted into the page it would cover the ghosts of what leaves, so digits
  went at once instead of fading, and every new minute painted a whole picture. The same layer holds the large cover of the player.
- The crop is made once for the size of the band, on the thread for slow things, and is dropped with Start if it is larger than 1.5 MB.
- *Letters do not wait.* While somebody types, everything stands at its new place at once and only the size of the glass is on its way. Just the first letter, and taking the last one
  back, are a change of page (`Turn::edge`): there the old one dissolves, and the new one is readable from the first frame.
- What can be done with a result stands under the chosen row and is named by its place, not by its row, so it goes along with the choice.

### Its pins and folders

`core/folders.rs` decides what becomes of the pins, `views/pins.rs` where they stand (`lay`, for the picture and for the hand alike),
`shell/pins.rs` what hand and keys do, `shell/lifted.rs` moves what hangs on the pointer.

- `start_pins` in the settings stays the flat list it always was, those of a folder side by side. What lies in which folder is in `folders.json`.
  A version that knows no folders shows all pins and loses none, and whatever it changes is right: the list decides, the folders only group it.
- **What the hand means depends on where it is, not on where it came from.** The middle of an app is the app, its edges are the gaps beside it.
  Others make room only after 170 ms, or an app would flee from whoever wants to put something on it. Letting go does not wait for that.
- The one in the hand is a layer of its own. The page is painted when a place changes, never for a step of the pointer.
- An open folder is the ground of the closed one, grown: the same plate under the same key (`Ui::grown`, however far it has to go). A target gets the ground its folder will have, so
  that it is there already when the hand opens.
- A folder opens under its row and the list scrolls; the panel keeps its height unless the card would not fit.
- What was done can be taken back until Start is closed, one step. Naming a folder does not count as one.
- `start2.bin`, where Windows keeps its own pins, is described nowhere, so it is not read. `Export-StartLayout` writes the pins down and wants no
  rights. What it says about a folder in the Start of Windows was not seen: there was none to try with. It is asked only after a click.

### A picture, a video or a GIF of one's own

`shell/backs.rs` is all that happens, `views/crop.rs` the choice and the page where it is cut, `canvas.rs` what moves, `core/backdrop.rs` the arithmetic,
`platform/footage.rs` reads and writes, `platform/projector.rs` is the second process.

- *The frame is Start itself.* Somebody cuts under the real time, greeting and field, in the real size, so there is nothing to find out afterwards. All that moves is four numbers in the
  compositor; the page is painted again only when what can be read on it changes.
- *What is left out lies around the frame*, dimmed, on the same four numbers, and ends softly before the window does. While a hand is on it there is more of it, and the panel with the
  controls lets it through. Behind that is a glow in the colours of the picture, for where it has ended: on a light ground only its hue, a dark one would be dirt. The band and its controls
  are one panel, as large as the window lets it be.
- *While it is pulled* what is behind the words is found on pictures of 160 pixels, and only that is painted anew. On release it is looked at properly.
- *We keep a small copy* in the data folder (`backdrops/`): a JPEG and, for what moves, a silent H.264 of at most 30 s and 30 pictures a second, both only of the part that was chosen and as wide as
  the sharpest screen needs. The original is never touched. Cutting again begins with it if it is still there, and with the copy if not.
- *The end of a film lies over its beginning* for half a second, computed when the copy is made. A GIF that is taken whole is left as it is: nearly all of them go round by themselves.
- *Films are shown by a second process* (`--footage`), which draws on a surface it shares with the compositor. Windows' own `MediaPlayer` was tried: it opens an audio session for a silent file, and the
  drivers keep up to 220 MB in our process afterwards. Like this all of it is gone when Start closes, and a file that breaks a decoder does not break the bar.
- *Start never waits.* The still picture is in memory (it is kept, at most 2.7 MB) and is the first picture of the film, which comes over it once it is there. No film without
  animations in Windows, on battery saver, or behind a full-screen game.
- *What is behind the words is computed over the whole film*: a soft veil only where they are, and light or dark letters, whichever needs less of it, with the theme having no say.
- Only what Windows can read. There is no codec of ours, and a file that cannot be read says so.

## The chat

ChatGPT, OpenRouter, Claude and Gemini in one panel (`Win+Y`, a widget nobody has unless they ask for it, or a question typed in Start). `core/chat.rs` knows what they want to
hear and how their streams are read, `core/codex.rs` the same for OpenAI's helper, `platform/chat.rs` carries it, `shell/chat.rs` keeps the conversations, `sheet.rs`
says where everything stands, `speech.rs` puts it on the glass.

**From nothing to an answer.** The first page is the chat itself: the field is there, and above it one button and a quieter one (`views/begin.rs`, `shell/chat/enter.rs`). Whoever types first
loses nothing: the question is held and goes off by itself after the sign-in, unless it was changed meanwhile. Nothing is fetched, opened or connected without a click. If the
panel was closed during the download, no browser opens in the middle of something else; the widget and one line say that all is ready.

**Who is reached how** (`core/accounts.rs`, `platform/accounts.rs`; terms read in December 2026, worth another look from time to time):

- *ChatGPT, straight*: “Sign in with ChatGPT” for open-source programs that run on one's own PC (developers.openai.com/siwc/token-sharing-open-source,
  openai.com/policies/sign-in-with-chatgpt-terms). OAuth with PKCE and a `state`, back to a door on 127.0.0.1 (`platform/door.rs`). No download. We say once that the plan is used, and at the limit the
  page with the usage is the main button: their guidelines ask for both. Not every plan may do this, and nobody can tell before the sign-in.
- *ChatGPT, through OpenAI's helper*: for the other plans. `codex app-server` with its own sign-in. OpenAI lets local and open-source programs go on with that, recommends the way above, and
  has never allowed it for commercial or hosted services (learn.chatgpt.com/docs/app-server). **So a ButterSmooth that is sold could not have this.**
- *OpenRouter*: OAuth with PKCE; what comes back is a key, kept in Credential Manager. A short list of families, free ones first. `chat::chosen` never takes a paid one nobody chose.
- *Keys of one's own* for Claude, Gemini and ChatGPT, in Credential Manager. A key of Google may be free; the one to begin with is a model such a key can use.
- *Claude Code* and *Gemini CLI*: their sign-in is left out. Anthropic “does not permit third-party developers to offer Claude.ai login into their own applications” (code.claude.com/docs/en/legal-and-compliance),
  and Google calls using that of its CLI from other software a violation of the terms.

The tokens of ChatGPT are in one file, `chat/account`, sealed for this account (DPAPI); they are longer than Credential Manager takes. Signing out has them revoked and deletes the file, except for the number OpenAI
knows this copy by. They are renewed by one at a time, as each renewal ends the one before.

**The helper** (`platform/helper.rs`) is fetched from OpenAI's releases on GitHub, one version we have tried, with the sum of the download and of the file written in our code. After that Windows has to say that
OpenAI signed it. Only then is it renamed to something that can be started. A download that stopped goes on where it was, for a week. New versions come with new versions of ButterSmooth; an older one we know keeps
working until somebody clicks *Update*. The file is not changed, only compressed by Windows (WOF, LZX): 314 MB take up 100, and it starts as quickly. Without that it is merely larger. It has a home of its own in
`helper/home`, never sees `~/.codex`, runs without a window and below normal priority, and is gone when the answer is.

**The helper only talks here.** Codex is a program that works on a computer, so everything it could do anything with is switched off (`OFF`, `SETTINGS`), it stands in an empty folder, may
write nothing and ask for nothing. That is not trusted but checked: a conversation with other instructions, another provider or a single tool in it is given up before the
question is sent, and so is one in which it begins to do anything but answer. It sits in a job object and is gone with it. Its sign-in is its own, and a Codex of somebody’s own is neither used nor touched.

- Switches alone do not do it: what the list of models says about one (`apply_patch`, a shell, a mode that runs code) is a tool even with every feature off. So it gets
  a list with that one model and none of these (`codex::plain`), and whatever its own list of features calls "under development" and on is off, too.
- What it can still do is ask somebody a question of its own. There is no switch for that; it ends the answer. So does an `AGENTS.md` in its home folder, as nobody can tell what is in it.
- A program that says nothing is given up after a minute before the question, and after five in the middle of an answer.

**Models** come from the provider's own list, once a day at most and only while the panel is open, so no name in the code goes stale. Which one is first is a rule about families.

**A steady flow.** The network brings lumps. `Pace` lets out whole words at a speed that follows how much is waiting: quicker at once, slower only little by little, about 0.7 s behind.
Every 70 ms the sheet is laid out again, but a paragraph that did not change is the very same `Rc`, and `Speech` can tell by that what to leave alone. Words that are new
come on a small layer that fades in and become part of their paragraph afterwards. So a step costs 1.5 ms in a short answer and 6 ms after 70 000 letters (test build), with about ten layers
in both. The panel is low when it is empty and becomes tall once, with the first question. Growing with every line would move everything somebody is reading. A table may
still become wider while its rows arrive.

**Leaving words need their veil.** What fades at the edges of a view is an expression over a property set of ours. The compositor stops it when we let go of that set, and what was under it is gone in
that frame. So `Flow::dismiss_with` keeps it until the words have faded.

**What an answer may do:** nothing. Markdown becomes letters and boxes; a link shows where it leads and opens only with a click, and only `http`, `https` and `mailto`; pictures in an answer are not loaded.
What it read may have been written by strangers. So characters nobody sees or that turn the direction of a line are dropped, words that name another address than the one they lead to are followed
by the real one, and everything that can be nested, repeated or endless has an end (`tests/garbage.rs`). A long answer takes longer to lay out; the steps then come
less often, so that the bar keeps most of the time.

**What is kept** is one file for each conversation and picture, encrypted for this account (DPAPI). “Do not keep” stops writing at once, what was kept before stays until it is
deleted. Deleting can be taken back for ten seconds, or until the panel closes; then the file is gone.

**Nothing runs** when no answer is coming, and nothing is read before the panel is opened. Only Start looks which models were there the last time, to know whether to offer the row.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

It is shown as one row of large cards above the bar, the newest at the left and chosen already (`views/clips.rs`, moved by `shell/cards.rs`).
What something looks like depends on what it is (`stash::look`): a short code is large, a colour is a swatch, an address shows its site and where it leads,
without asking the network anything. What is kept for good stays in its place and has a filter of its own, which is only there when something is kept.
Only cards that are near exist, a few are painted at a time, and the row is one visual the compositor moves: a step to the next card moves the frame and
paints nothing. A new card comes in from the edge together with those that make room for it, so none ever lies on another. Whoever looks at something further
on sees it stay where it is. Space shows one from close by, growing out of its card; the panel grows with it, on the side away from the bar. The pictures of the cards are
dropped a few seconds after closing. The widget nods when something is copied, and has no number.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and a line beside the clock says so.

A program may only promise what it copied and make it when somebody pastes, and Windows waits for that for ever. So Ctrl+V in one of our own fields
asks on another thread and gives up after two seconds. `platform/tests/clipboard.rs` tries it with a program that hangs, on a clipboard of its own: every
window station has one.

The emojis are the other place of that panel (`shell/emoji.rs`, `views/emoji.rs`), because whoever takes Win+V from Windows takes its emojis with it. It keeps
its size, so only what is in it changes: what was used lately, then kind by kind on one long page, and the kinds at the top go along with whatever is chosen.
Ctrl+Tab changes the place, Tab goes to the next kind, letters search, in the language of the program and in English. The names, the words and the order are Unicode's (CLDR), made
by `tools/emoji.mjs` into one file for each language, about 30 KB each, of which only two are unpacked; men and women are only found by looking for them, or every person would be there three times. The pictures are
those of the typeface of Windows, and what that lacks is left out: the flags of countries, and what is newer than it. Painting one takes some 4 ms, each time anew, so
a thread paints them once and puts them into a file, reads them from there after that, and lays them out on sheets of 64. It ends with the panel, and with it goes
all of this but what was used and the skin tone. An emoji is pasted like everything else, but marked so that neither the history of Windows nor
any other keeps it; it does take the place of what was on the clipboard.

**Pages with passwords.** Chromium says which page something was copied from. Copies from the pages of the common password managers are kept nowhere, and so are those from
the page where Google makes app passwords (`clipboard::from_passwords`). Only the host and the beginning of the path count, never a name somewhere in the address. A program that
does not say where a copy comes from is only known by the marks Windows has for secrets.

**Passwords from anywhere else** are kept, but covered. `core/secret.rs` guesses from the text alone: keys by how they begin, the password in `scheme://user:password@host`,
and then one word without spaces. Names, addresses, numbers and code are let through first; what is left must look made up, or be a word, a number and a sign in the usual
orders. Its tests hold two made-up lists and the words of all our own texts, and print how often it is wrong. What is seen instead is a `Veil` on the entry: up to three signs and
always eight dots. Everything that shows a clip asks `StashItem::text()` and `look()`, never `kind`, which is only for pasting. The search sees the dots too, also while the eye is
open, or a password could be found letter by letter. The veil is not written down but found when the list is read, on the thread that reads it; what somebody said about
an entry (`secret`) is. Used from the list, such a text goes through `write_secret`, and several joined ones are as private as the most private of them. Forgetting them is one timer
for the oldest, and none if there is nothing to forget.

**Who uses the camera** is asked of the camera system itself (`privacy::Eyes`). The list Windows keeps in the registry can hold an entry for days that was never closed, and the
icon stayed with it. The list is only used where the camera system does not answer.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then floats like one
of our own (see *What becomes of a new one*). The Snipping Tool gives up saving its file if somebody opens the clipboard while it is still working on it, so nothing of ours
does before the number of the clipboard has rested for 0.3 s, 2 s at most (`clipboard::settle`; a dictation and a gift wait for that in `left_alone`). Only a login code does not wait. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes.

## The toolbox

One button in the bar (`shell/toolbox.rs`, `views/toolbox.rs`), and `Tool::ALL` is what is in it, in that order. A tool is there when it works. The next one goes to the end of that
list, with a sign, a name and what `use_tool` does; the width of the bar, the order for the keyboard and the row in the settings follow from the list.

**What is before the button does not move.** The layout is made without the tools first (`layout.rs`), and then only what lies behind the button gives way. In the right zone there is no room behind it, so
the tools come out before the button, and that stays as well. `toolbox_film.rs` compares every picture of the film with the first one: beside the button not one byte may differ.

**The bar turns into a tool** and back (`State::guise`, `Slot::Guise`, `App::turn_into`). A guise is a page like any other with a glass of its own; the widgets go while it comes. It knows nothing about screenshots: a new face is
one more `Guise` and what it draws.

**The tools for drawing are the one guise that is not in the bar** (`Guise::is_below`). They are the same page in the same slot, so the keys, the names for screen readers and the clicks are those of any guise, but they lie right below the picture on a plate that is always dark (`Ctx::night`), and the bar stays a bar.
`lies` in `shoot.rs` places the picture and the tools as one thing, with room below for what a tool is called; `State::shoot.lies` says how much of the picture can be seen, and `layout::below` follows that. Where the tools would have to be closer together than `CLOSE` they take two lines.
Whatever opens from the bar or with a key puts the picture away first, with all that was drawn (`App::drawing_waits`), and nothing opens by itself under the pointer. A menu, the music or the volume leave it alone.

### A screenshot

`shell/shoot.rs` is the order of things, `shoot/sheet.rs` one window over each screen, `compose/curtain.rs` what lies on it, `platform/screen.rs` takes the picture and `core/capture.rs` does all that is only arithmetic.

The screens are taken first and shown after, each by a thread of its own, so what is under the pointer is what was there at the click. Our windows are left out with `WDA_EXCLUDEFROMCAPTURE` for that moment, and the
strip of the bar is taken once more for whoever wants all of the screen. One that forbids pictures, and a game in exclusive full screen, are said in words: black is no answer.

**A window alone has nothing of another one on it.** Where nothing lies over it the photograph of the screen has it. Everywhere else its program is asked to draw it (`screen::alone`), and a click waits for that. If there is no answer after 300 ms the bar says so and
nothing is taken. Small helpers and layers that let clicks through count as covers too, though nobody can choose them (`Pane::small`). The windows are listed before the photograph and once more after it, and only what lies free and in the same place both times is cut from it (`capture::seen_whole`). A program that hangs keeps its thread and one bitmap, so there is only ever one of those (`screen::Turn`).
The text is read as soon as the screen stands still and somebody is choosing a text, so it is there when the button is let go.

**What was hidden is not in the picture any more.** A cover looks like text that was made into squares, but the text is made up. `capture::rests_of` and then `capture::cover_some` are the only way in, and everything in `capture/squares.rs` sees the picture through `Eye`, which has no pixel for a place under any cover or beyond the crop.
What is seen around a cover says what colour the page is, where its lines lie, how tall and how dark they are; the letters come from a number that belongs to the cover (`Cover::seed`). Where nobody has written anything nothing is made up, and on a photo the edges run into each other. A letter that is cut by the side of a cover goes as a whole. Its rest is found first and all by itself (`rests_of`), and from then on it is as hidden as what is under the cover, for every cover there is.
The highlighter takes its brightness from what is covered already and from nothing that is cut off (`Light`), and is painted again if any of that changes within its reach (`Light::reach`). It does not go along covered lines either. Where the lines that can be seen lie was read from the picture before anything was covered, though, so what is hidden may have moved one of those by a hair (`read_drawn`).
The letters and the squares lie still on the picture while a cover is moved over them, and nothing depends on how it got there: what is seen on the screen, after a step back or in the file is the same. Tests put noise and plain colours under covers of all kinds, move them, pull them larger, take that back, draw over them with everything there is, and compare every byte. `sketch/hidden.rs` makes up what somebody does and pictures for it, as long as one lets it.
The cover is baked in when it is kept, and what is kept in memory for the next time is the baked one.

Every copy of a screenshot, touched up or not, carries the marks that keep it out of the history of Windows, out of its cloud and out of other lists (`clipboard::write_picture`, `write_shot`): nothing could be taken back from there if somebody covers something later. Our own list gets it directly and can clean it. When a touched-up one is kept, it takes the place of the one before.

- **In the file** (`shoot/file.rs`): only in one that is ours, by its number on the disk and every byte in it, and never through a link, nor if it has a second name or the disk cannot say which file it is. The new one is written whole beside it, the old one steps aside, the new one gets its name, and only then the old one is marked to go, overwritten with zeros and
  deleted. Until it has its name the new one is marked to go when it is closed, so a full disk or a killed program leaves no half of a file. If the original cannot be removed, or cannot get its name back, it is not lost sight of: the bar says so, and keeping the picture once more tries again where it is now (`Filed::left`).
- **In the list** (`Stash::banish`): one that was kept becomes the covered one where it is. One that was deleted a moment ago cannot be brought back. That holds with the list switched off, and when the covered one could not be stored. Its file goes, or is written down to go later if another program has it open.
- Each version has a number (`Trail`), and what is heard of an older one changes nothing any more.

What a cloud has fetched meanwhile, or an SSD keeps in cells nobody can address, is out of reach. So is the original if the program or the computer stops after it has stepped aside and before it is marked to go: then it stays there with a `~` in its name. It may be all there is of the picture, so nobody deletes it later.

**What is seen is what is kept.** Everything that gives the picture away first puts down what the hand is still drawing (`lift_pen`). Lines of text that are found while the hand is down count from the next stroke on, so a cover never becomes another one than was seen.
A text read from the picture is only copied if the picture is still the same since, down to every letter and every step of the hand, and was not put away (`drop_text`, called from `show_drawn`).

#### What becomes of a new one

It floats at once (`shoot/floats.rs`): it glides to the corner of its screen above the bar, and says in a row of buttons what can be done with it. Those that nobody has moved stand over one another there, the newest at the bottom (`floats_park`). **It is no file yet.** In the clipboard and our list it is.

- **Nobody touches it**: after 10 s it is saved and goes. There is one timer for all of them (`float_clock`, `Due::Leaves`), and none while one is pinned, under the pointer, drawn on, or could not be saved.
- **Pinned or carried** it stays; both are the same state, so the pin always says what is so. Its buttons come with the pointer then.
- **Its cross** means that nobody wants it: no file is made.
- **Copy and delete** (`Fate::Goes`): the version that is seen goes into the clipboard, and only once it is there its file goes. Its entry of the list is the one that copy makes.
- **The program or Windows ends**: `save_shots` begins with all that is no file yet before anything else ends, and `shots_saved` waits for that for a while, never for ever.

**A screenshot of Windows** comes with all its pixels from the thread that reads the clipboard (`App::snipped`). Windows saves some of them itself (`shoot/theirs.rs`): one counts as that picture only if it is a PNG in the chosen folder, was made between 10 s before and 5 s after, and every pixel is the same. Then ours is not written, and *Copy and delete* or a cover that is kept puts
it into the Recycle Bin. With two that look the same nobody knows which one was meant, so both stay. The folder of the Snipping Tool's own package is never touched, so a copy may be left there.

#### Carrying it over the screens

It stays wherever it is let go, on any screen, and is only ever moved by that. **A program gets it by "Paste into…" and in no other way**: pulled there, or with a click on the button and another on the field. Between those two clicks nothing is held down, so a thread asks Windows where the pointer is and whether a button is down (`giving::Stroll`), without a hook and only for that long; a game ends it. Only a text
field takes it: the field under the pointer is asked for on a thread of its own (`platform/giving.rs`), it gets a line around it, and letting go puts the picture into the clipboard and presses Ctrl+V there. Nobody drops a file on a page by accident.
Only an answer about the very place it was let go counts, to this time and no earlier one. It is waited for up to 0.4 s, and no answer is no field. The keys are pressed only if that field certainly has the keyboard, its window is in front, nobody holds a key down, and the clipboard still has the number it got with our picture, asked in this order, as the first may take long
(`giving::Sure`). Between that last question and the program reading the clipboard another one could still change it; Windows has nothing against that.

**One place says what follows from where it is.** `float_follows` is where everything ends that moved a picture, changed its size or let go of it: on which screens it is seen (`float_reaches`, also with every move of its corner), where it takes clicks (`float_clicks`, never beyond what is seen), what it lies on and in how many pixels.
Nobody else sets the region of its window. What goes with the pointer is made before anything is changed, and a window that could not be made is tried again every second.

**What is covered stays covered.** Which copies there are of a picture (`Trail`) is known for as long as anybody can still take it up, floating or waiting, and not only for the last one (`look_at_trails`). Each picture has a token for how it looks (`Taken::look`) that goes with it wherever it is, and that ends when something else is kept on it. Pixels, copies, gifts and copies from the list that were begun with one that has ended are dropped; the clipboard is open when that is asked, so what takes their place comes after them.
A picture whose new pixels cannot be painted is not seen until they are (`Float::blank`).

**One window for each screen, and none of them moves.** Each is as large as its screen, clicks go through it, and it is there only while a picture touches that screen; all of them while one is in the hand. In each hangs the same picture (`compose/float.rs`), so it goes from one
screen to the next without a jump, each at its own rate. What takes the clicks is a small window that is never painted, with the shape of the picture and, under the pointer, of its buttons. None of them ever has the keyboard, so Escape is only listened for while something is in the hand.
In the hand it lies over the bar. At rest it lies under it, and it slides off if that would hide it.

**Its size is in units.** On a screen with other units it grows or shrinks around the hand. Its pixels are made smaller on a thread (`afloat::smaller`), to exactly as many as are shown; until then the compositor stretches the ones before.

**At rest there is nothing but what is seen**: no timer, no painting, the shown pixels and the packed picture. The buttons, the deeper shadow, the windows of the other screens and the unpacked pixels go once it has arrived (`floats_rest`). `what_they_cost` measures all that.
The windows and shadows for the other screens are made from the press on, one at a time (`float_ready`), so neither the first move nor a border costs a picture.

**Out of the way.** On a screen with something full screen it is hidden, at once for a game, and it takes no clicks there. If a screen goes, it comes to the nearest one left; if one changes, it is in the same place of it. It is a window like others on a later screenshot, but no window that can be chosen, and it covers none.

**What is drawn is not lost by closing it.** With marks nobody has kept it becomes a draft in our list; if it is not in that list, it stays and says why. There can be several drafts, and one goes
with its entry of the list, though not while that can still be brought back.

A click opens the editor on the screen it is on, and so does its button.

They end with the program: after a restart or an update they are not there again, but in the folder and the list as always.

#### Drawing on it

`core/sketch.rs` has all of it and knows no window: `Sketch` is a list of things, `History` the sketches before and after, `Desk` what the hand is at. `shoot/drawing.rs` brings the pointer, the keys and the letters to it, and `shapes/ink.rs` makes outlines from what a hand does.

**One painter for the screen and the file.** `Board` fills outlines with the share of each pixel they cover (`shapes/fill.rs`). The screen gets the parts that are new, and what is kept is made once more from the picture itself (`Desk::kept`), so nothing the screen showed for a moment is in it. A test holds both together byte by byte.
Always in this order, whatever was drawn first: the picture, the covers, the highlighter, and then all else in the order it came. So a cover never hides a drawing, and the highlighter only ever sees what is covered already.

**It follows the hand.** While a line is drawn every message of the mouse counts, each with its time (`win::steps`), but there is one picture for each beat of the compositor (`App::ask_beat`). A long line is cut into pieces, and only the last ones are painted again. When nothing moves nothing is painted.
A surface that is begun several times in one picture waits about 3 ms for the graphics card each time. So the parts go into a copy on the card first, and the surface is begun once (`Layer::patch`). Of a cover only one pixel for each square goes there, and the card makes them as large as they are (`Mosaic`). In memory the pixels of a cover are only painted when something is drawn on it or somebody asks for all of them (`Board::owed`).
`how_fast_it_follows_the_hand` measures it on a made-up 4K screen; large covers are what costs most there, and that is mostly looking at what is around them.

**Nothing leaves that was not shown.** If an upload fails or there are no letters to be had, `Drawn::behind` says since when. It is tried again with every beat, all of the picture and not only what was new, and until it works nothing is kept or copied. After two seconds, or if somebody wants the picture before that and one more try fails, or if the graphics device was lost, it goes back to the bar as a draft and that is said (`App::give_up_shots`).
A text on its way into the clipboard is called back by whatever takes its place (`App::copies`).

**Bounds.** A stroke that is made larger or smaller is always worked out from what the hand drew, with 20,000 places at most. 200 steps can be taken back, fewer if they hold more than 64 MB. Words that would take more room than any picture has are not taken.

**Words** are typed into a field like any other (`Field::Caption`), so accents, input methods and the emoji panel come by the same way. The letters are painted by the same code as those of the bar, with a thin edge that is dark around yellow and white and white around the rest: it hardly shows where it is not needed. As long as somebody writes no letter is a shortcut.
A line that was read on the picture only pulls the highlighter. A cover is a plain rectangle whose edges can be moved.

**Escape goes back one step**: what is in the hand or being written, then what is selected, and only then all of it. Somebody who has just drawn something has it selected, so one key too many does not cost the drawing.

**A small screen** has room for all of it: in the bar buttons and colours move closer together (`guise::snug`), below a picture they take two lines, nothing goes into a menu. A test goes through every language.

**Nothing takes the place of a choice.** `App::tell` waits while somebody chooses or draws, or another tool has the bar. `look_at_shots` runs after each turn: a screen that still stands still though nobody chooses or draws is let go. Whoever locks the computer, sends it to sleep, leaves the session or
goes to another window while they draw loses nothing: the picture goes back to the bar as it was last kept, the marks wait with it, a dot on it says so, and a click brings both back. After five minutes it leaves the bar, and for the rest of an hour "Go on drawing" on the picture in our list does the same (only if it is in that list: with the list off the marks go with it). Nothing is copied or saved by that, because nobody has said that it is finished.

What was read is known until the bar has said it, and then not any more, with the sizes of its letters (`Shared::forget_texts`). That something is copied is said when it is.

The picture flies as several sizes on top of each other, each half as large, which take over from one another: a large picture that the compositor makes tiny by itself flickers. Everything of the screens is given back when the sheets have faded;
what stays is one packed picture, for as long as it is in the bar. `a_picture_leaves_nothing_behind` measures that.

**It leaves by itself** (`App::wind`, `App::shelved`): 25 s after a capture nobody touched, 6 s after "Keep", five minutes with marks that wait or an original that is still in the folder. The pointer on it or its editor stops the clock, and leaving it begins a shorter one. A cross on it and the wheel button send it away at once. The file, the clipboard and the list stay as they are.
It does not go before it is known what became of the original, and it comes back when that has to be told.

**Keys** are `RegisterHotKey`, one for each tool that has one, and none otherwise. The hook has nothing to do with them. While one is being chosen all are given back, or the one that is taken could not be pressed.

**Trying it.** A test, a check (`SMOOTH_TEST`), a guest and a program on a stage (`util::tries_out`) get a made-up screen, a clipboard that is a list in memory and a folder among their own data. The name of the test program does not matter. A test on a window station of its own has the clipboard of that. `toolbox_live.rs` goes through all of it, `shoot_film.rs` writes a film and the pictures of every state.
A program under test does not listen to the notifications of the PC either (`Run::reads_notes`).

## Login codes

`core/codes.rs` finds them in notifications and mails. A wrong code is worse than none, so a number needs a word that names a code ("code",
"kod", "OTP") in its sentence, or in the line above when it is alone on its own, or a sentence that asks to type it to
sign in. Words like "login" alone say nothing about a number. Length only
decides how much proof a token needs: letters alone, small letters and hyphens need the most. For this, `core/mime.rs` begins a new line at
each block of a page. Neither the mail nor the code is ever written to a log.

A code is gone when the program ends: `stash.bin` leaves it out, unless somebody keeps it for good. And notifications are only read while something needs them,
the panel of the clock, the notice on the bar or the codes (`Config::reads_notifications`). With all three off, nobody asks Windows for them.

**Being early.** The phone was there about 20 seconds before the bar. Our own share, from the mail reaching a pretended server to the code being known, was a tenth of a second;
a line that looked healthy had no such wait of ours. Others have measured the messages of Gmail's `IDLE` 21 to 30 s after the mail, some always on the full or half minute
(five mails in all, in two public projects). So it is likely Google's and not proven for anybody here. That is why there is a clock, below.
- While somebody seems to wait for a code, the mailboxes are asked once a second, for 90 s at most, until the first code comes and 20 times an hour at most (`shell/codes.rs`). The sign for it is
  that they open the inbox or refresh it. Never in a game or while the PC is locked. No title of a window is looked at for this: the user has decided against it.
- It is asked in turns with `NOOP` and with opening the inbox anew, as on some servers only the second one sees new mail. Whether either of them is ahead of `IDLE` at Gmail, nobody has published.
- This has a connection of its own, only for servers that tell late (`X-GM-EXT-1`, or no `IDLE`). The one at rest stays in `IDLE` and may still be first.
- **The quiet question** (`core/quiet.rs`) goes over the same connection, only at Google: every 5 s, 15 s on battery, and not at all with the battery saver, when nobody has touched anything for two minutes, while the PC is locked
  or in a game. One small question at a time, `NOOP` and `STATUS INBOX (UIDNEXT)` in turns: the first sees what this connection is told, the second what the server has counted. The mail is only fetched when there is one.
  All mailboxes ask at the same moments. Whether it makes sense is decided in the look around every two seconds that was there before, and the interface hears nothing of the questions. When nobody is there the line stays
  open without a timer, as Google slows down those who sign in again and again; it signs in every five minutes at most. An answer after more than 2 s, a no or a line that is hung up makes it slower: 15 s, 60 s, then an hour of
  `IDLE` alone; ten minutes without trouble take one step back. The line in `IDLE` never notices.
- It costs about 0.15 ms of processor a second with two mailboxes (`what_the_quiet_question_costs`); encryption adds nothing that can be measured (`what_encryption_adds`). **It is on trial**: if the log shows that `IDLE` is as
  early, it goes, and the head of `core/quiet.rs` says what belongs to it.
- The end of `IDLE` and the order for the mail go out together, and a code is told as soon as the part it stands in is complete, not after the pictures of the mail.
- A dead line is looked for when the PC wakes, is unlocked or gets another network, and when a code is awaited. What came while it was down, in the last ten minutes, is still offered.
- The notifications are looked at every 250 ms instead of 1.5 s in the same time, and whoever tells first wins. The same code from another place within five minutes is not news.

A real push exists only in the Gmail API (`users.watch` with Pub/Sub). It needs a project at Google Cloud and a sign-in with Google, renewed every week, so it is not here.

**Copied by itself** (`alerts.copy_codes`, off). Only a fresh code, never while the PC is locked. What is in the clipboard is read into the list before it is replaced, so it is one step away.
A code that was sent earlier but arrives later does not replace a newer one. The chip says "Copied" and leaves after 12 s, as nobody has to do anything with it any more.

**Links for one click** (`core/pass.rs`). "Sign in now" and "Confirm my address" get a button where a code would stand, for as long, by the same switch, and a click opens the browser.
- The subject or the words of the mail have to speak of it, and the words of the link as well. What is about orders, offers, appointments, invitations, new sign-ins, threats or passwords has none, and neither has a
  mail that can be unsubscribed from, that is long, or that has two such links. A link to sign in also needs a word about how long it is good, or that nobody has to have asked for it. In a mail with a code the code goes first.
- A link for a new password never has a button. It is what phishing imitates most, and nobody is in a hurry for it.
- Only `https`, a house with a plain name, and something in the link nobody can guess. It belongs to the sender, by their address or the name they go by, or to one of the few that carry mails for others (`CARRIERS`).
  Such a one is shown as it is, `…ct.sendgrid.net`, and not hidden: we do not know where it goes on to. Every other house gets no button. If the server of the mailbox says `dmarc=fail` there is none either.
- Who wrote and where it leads are always there, in every size. A long name of a house loses its beginning, as its end says whose it is.
- Nothing ever goes there by itself, as most are good once. After the click it leaves like a code that was copied, and that mail offers nothing any more. Notifications offer none: they do not say where their words lead.
- The link is in no act, no `Debug`, no log, no file and no clipboard. What was offered is remembered as a number with a salt. While somebody records the screen it is not there at all, since the browser would show it whole.

**The clock.** With an empty `start.log` in the data folder, each code leaves a line there: when the server had it, how much later it was heard of here, by which way, and when it was painted. A second line with
"the same" tells how late the other way was: "IDLE" is the line that listens, "NOOP" and "STATUS" are the questions. The first number is by two clocks and in full seconds. Only times and the way are written.

To try it: `platform/examples/mailbox.rs` plays a server that tells late (`late`), is far away (`far`) or forgets a line (`forgets`); `shell/race.rs` runs the whole bar with it, and
the views `mailbar-code`, `mailbar-code-itself`, `settings-alerts`, `settings-mail` and `mail-facts` show the rest.

## Finished downloads

A download that is complete waits at the end of the bar as a parcel, can be dragged into any program, and goes after a while. On the pointer
the end of the bar grows over the parcel and shows the others. `core::arrivals` decides which files count and how long they stay; `platform/downloads.rs` listens
to the folder; `shell/arrivals.rs` says when and in which bar; `overlay/arrivals.rs` moves the list.

- **The parcel is a widget nobody arranges** (`Island::Parcel`, like `Tools`): so hiding, the edge, several screens and clicks at the very edge
  of the screen are what they are for the others, and it is in no setting and no order. It always has the same width, whatever the name.
- **It costs nobody a place.** It says its name only if every widget keeps its size and every app its place; otherwise it is only the picture. If even
  that is too much, a widget gets smaller before an app goes (`layout::islands`). On a bar that is spread it comes in at the inner end of the
  right group, where nothing moves aside for it (`Row::parcel_at`).
- **Nothing moves away from under the pointer.** While that is in the bar, the parcel does not come in yet and none goes. While the list is
  open the parcel stays where it is (`Arrivals::still`), even when a notification beside the clock ends and the bar gets narrower.
- **A bar that hides itself looks out**, with the clock and the parcel only, for as long as a notification is shown. The bar stays for whoever is at it
  or has one of them in the hand. If "do not disturb" keeps it from looking out, the time does not run until the parcel has been seen.
- One screen has it: the one with the pointer when it came, or the main one if that has no bar. It does not follow the pointer.
- **The list is the bar.** Its end grows by one line for each file, exactly as wide as the parcel, with one outline: `overlay/arrivals.rs` lays two cut copies of
  the bar's own glass against each other and paints the small inverse corner between them. The newest is the parcel itself and not there twice, so with
  one file nothing grows. About eight lines are seen, the wheel brings the others. Where the parcel is only a picture on a block of its own, the list is a column
  of pictures, and the names are in the tip beside it. It does not open over a panel. Holding the parcel before dragging does
  not start arranging.

- **Only the names of the folder are listened to**, not sizes and not what is written, and nothing below it. A download of gigabytes wakes the thread twice,
  and at rest it does nothing (`what_listening_costs` asserts that). The folder is asked from Windows and followed when it moves. Removable
  drives are not listened to: that would keep them from being taken out.
- **A file counts when it has the mark of the web, can be opened, and has stopped growing.** What a program or a sync client puts there has no mark. An
  unpacked archive passes the mark on to a thousand files, so many at once count only if a browser renamed them at the end. Where the drive
  cannot keep marks (FAT), renaming is the only sign, and files written straight there are not noticed: rather one too few than somebody else's file.
- **Only the site is shown**, never the address, which may have secrets in it. Nothing about a download is written down.
- **The time runs only while it can be seen and nobody is at it.** Afterwards at least four seconds are left, so that nothing goes from under a hand.
  With a full-screen program, a game or a locked computer they are not put up at all, and come afterwards. With "do not disturb" there is only the picture.
- **What does something when it is opened is shown in its folder by a click, never started**, no picture is made of it, and the mark stays on the file. The
  list is Outlook's, and Windows is asked as well. Its icon goes by the ending, so an icon in an `.exe` cannot pretend to be a document.
- The drag allows moving, with copying as what is preferred: without that, Explorer moves on the same drive without a word. `take::live` drags into a real
  folder. Of the clipboard list only copies are given, as before.
- The keyboard gets to them from the menu "More" in Start: what comes by itself must not take the focus.

One that is still coming down is in the same parcel (`core::coming`), if it takes more than two seconds, and becomes the finished one in its place:

- **No number is made up.** The part in the folder says how much is there. The whole is known only to the browser, which says one number for all it fetches to the
  taskbar (`core::progress`). It is taken if one browser alone says one. For a single file it also has to fit: while a number holds, the file was between two sizes that were seen, and if no
  whole fits all of them (`Whole`) the number is about something else. Without a number it is said how much has come. Several files are one parcel with one number.
- **Butter says how far it is** (`compose::butter`): a pat glides along the lower edge, upright, and gets smaller by what it leaves behind as a trail. It keeps its own
  colours with every accent, and goes cold when nothing comes. Name, number and arrow stand `LIFT` higher meanwhile, so it touches no letter. A few numbers move it in the
  compositor, and rounded outlines follow them by expressions: a stretched picture would lose its round corners. Without a known whole it lies still, and with reduced motion
  there is only the trail.
- **It goes in surges** (`motion::glide`). A browser says small steps many times a second, and to follow each of them would be to creep. They are gathered (`GATHER`), a large one or
  the end goes at once, and a surge that begins in another one keeps its speed. The number is read from the same movement, so it is never ahead of the butter, and only that word is
  painted when it is another whole number.
- **The end has an order** (`arrivals::Way`): the pat arrives and "100 %" with it, it sinks, a light runs back along the trail and takes it away, and when it is at the picture the file
  takes its place. The file can be opened and dragged from the first moment on. Another file, or one that is taken away meanwhile, ends all of it. A browser that takes
  its number away has a moment (`SILENT`) before nobody knows any more: most do so just before the file is there.
- **It costs two looks a second at the size of the file**, only while one comes down, fewer once it stands still, and none at rest.
- It calls no hidden bar out, makes no sound and opens nothing. Paused and failed are told only if the browser says so. One that is cancelled goes at once, and one that
  has not grown for ten seconds goes until it grows again.

`SMOOTH_DOWNLOADS=<folder>` listens to another folder, also in a guest. `arrivals_live.rs` goes the whole way with real files on a desktop nobody sees, and films it.

## What all panels share

Many hands made the panels, so what they have in common is made once, in `ui.rs`, and none of them has one of its own:

- `Ui::title` and `Ui::back`: every panel and page has its name in the same size, and the way back is a chevron that begins where the cards do. An arrow with a
  tail means undoing. Only a day, an hour or a song is larger than a title, because the panel is about that.
- `Ui::tick` says which one is chosen in a list, in `chosen`, the colour of the switches: all of them answer "which one is it now?". `accent` is for what is
  going on and for what can be done. `Ui::ring` is for what gets done, and round everywhere, so it is not taken for a choice.
- `Ui::heading` stands over a card, closer to it than to the one before. `Ui::empty` and `Ui::rest` have the contrast of other texts: whoever reads them has nothing else to read.
- `keys` writes a shortcut as it is on the keyboard of that language. A `Switch` has a second, short name for its tile.

Between a small panel and one much wider (`ANOTHER` in `surface.rs`) the old page goes quicker and the new one waits a moment, or the small month would be read through the large
one. A longer wait looks worse: then the panel is empty for two or three frames. The days do not fly to their new places, as the two months lie in different layers.
Something that goes from one face to another has the same size in both (`SIGN` in `sleeve.rs`): a part is placed by its corner, and with another size it leaves its picture behind.

## Languages

A percent sign and the units of a time are written as the language does it. The narrow space of French belongs to the value in its file, which is why only usual spaces are cut from it.
A row of the settings puts its choices below its title when they do not fit beside it whole, in as many lines as they need: names of languages cannot be shortened, and there are more of them each time.
The English text is the key (`core/i18n.rs`), and each language is one file in `core/src/lang`. What is understood when somebody adds an appointment or a timer comes from the
same files, for the language on the screen and for those of the keyboards. A language is offered, or chosen by itself, only when it is whole. The one Windows is shown in decides, not
the region. A length of time is shown through `i18n::span`; the one in `date.rs` is for the crate alone, as it only knows English.

How a day is put together is the language's own business, too: `@weekday_day` and `@full_date` exist because Chinese says the day before the weekday and the year before everything.
Chinese has no spaces to tell words apart, so what is typed into the calendar is first cut into words, but only at its beginning: further on, `日` or `周` is more likely part of a name.
`--render` names every text it had to cut off. That is the quickest way to find a label that is too long in a language nobody here reads.

## Connecting a mailbox

There is one guide, in the mail panel (`views/inbox.rs`). The settings, a trouble in the list and the centre all lead to it. `core/guide.rs` knows the steps for each
provider, the page each one opens, and which step puts which trouble right; `views/mail.rs` has the words. An address says by its domain who the provider
is. Only for a domain of somebody's own the DNS is asked for its MX record, and only when they go on, not for every letter.

While the browser is in front to make a password, the panel stays (`App::guide_waits`), and it takes the keyboard back when the inbox arrives. Where somebody has got to is
kept outside of the panel (`State::guide`), without any secret: the password is a draft and is gone as soon as the panel closes. Once an account is
saved, the guide shows what its connection says. One that has never been connected goes again with *Back*.

**The clipboard.** Google shows an app password once, and copying it is the natural last step. So while the page for it is open, and only then, a copied
text of exactly that shape is taken: sixteen small letters, with single spaces or none for Google and with hyphens for Apple. The page says so. Anything else goes the
usual way to the list of copied things, and the password does not: it is taken out of that list if it was there before. What Windows itself has in its clipboard is left alone.
As soon as the password is with Credential Manager, the sixteen boxes hold dots and no letters. The first two steps tick themselves off only then: a password proves them, and until then
nobody here knows how far somebody has got on a page in the browser. The third waits for the server.

There is no sign-in with Google or Microsoft (OAuth): it needs an app registered with them, by whoever publishes the program. Microsoft accepts nothing else, so these
addresses are told so at once.

Names of menus are the ones on the help pages of the provider, in the language of the reader. Links have no language in them.

Bridge signs its own certificate, so Windows cannot vouch for it. The first time, ButterSmooth stops before the password and asks. The user exports the certificate
from Bridge and chooses the file, and ButterSmooth compares its SHA-256 with that of the connection. Even if they match, only
the button after that trusts it. A certificate that changes later stops everything and asks again.

## The inbox

It lives on the connection that waits for codes: one per mailbox, at rest in `IDLE`. On that one nothing asks at intervals. Mailboxes at Google have a second one that does while somebody is there (see *Login codes*). After the login come the names of the folders and the
headers of the last 50 mails, and of those further back that a sort needs (see *Sorted mails*); a whole one, up to 256 KiB, only when somebody opens it. All of it is in memory only (`post.rs`), and never in a log.

- The inbox is opened with `EXAMINE`, so a mistake here cannot change anything. Only an order that somebody clicked for opens it with `SELECT`, and after that
  it is `EXAMINE` again with the next connection.
- Reading a mail does not mark it as read. Another program on the same mailbox may count on that.
- *Archive* and *Delete* hide the mail at once, and the mailbox hears of it after six seconds, or as soon as the panel closes. *Undo* then has nothing to undo over there. If the
  program ends in between, the mail is simply still in the inbox. If the server says no, it comes back with a sentence.
- Folders are found by their role (`\Archive`, `\Trash`, `\All`) and only then by a name. For Gmail archiving means moving to "All Mail", which takes the label of the inbox away.
  Without `MOVE` it is copied, marked and removed by its number (`UID EXPUNGE`), never with a plain `EXPUNGE`, which would also remove what another program has marked.
  A button whose folder does not exist is not there.
- `core/letter.rs` makes plain blocks of HTML. Nothing is loaded from the net, so the sender learns nothing. A link shows the house it really leads to, in red if its words name another one.
- Answers are written on the web page or in the mail program.
- A mail is written by a stranger. A piece of it that is too long is read past and not kept: giving up the connection would let one mail with an endless subject close the mailbox for
  good, as it is still there the next time. For the same reason a `NO` after the login is no trouble of the account; the connection begins anew, with growing pauses. Only a refused password is never tried again.
- An order that did not reach the mailbox, or whose answer was lost, comes back as failed, and the mail with it. It is not sent a second time.
- With two folders of the same role by name, the one furthest out counts: `Archive`, not `Clients/Archive`.

**A code in the list.** Its row has a button with the code, so nobody opens the mail for it. How it is known: what comes in is looked through anyway. When the inbox is opened, the
last ten mails of each box that are younger than an hour are looked into as well, 64 KiB of each and with `PEEK`, so they stay unread (`Order::Glance`). That comes after everything somebody has clicked
for, and each mail is looked into once.
- For a quarter of an hour the button has the colour of what matters. Until an hour has passed it is there in grey, as a few codes live that long. Then it is gone (`codes::worth`): a code that no longer works only
  costs a try.
- "Copied" has the width of the code, so nothing moves. The code goes the way of the others: to the clipboard, not into `stash.bin`, not into a log.
- The button is a part of its row (`ui.part` inside `ui.begin`). Beside it, the row would cover its old digits at once and they would be gone for a moment.

**Refresh** (the sign in the head, F5, Ctrl+R, the menu of the widget). A line in `IDLE` that has died looks like one on which nothing happens, so every box is sent a `NOOP`, and
a dead line is made anew at once instead of after the usual pause. A round lasts at least 700 ms, or its words would only flicker, and 30 s at most. While it lasts, more clicks do nothing. A mailbox where somebody
has to do something first is left out: asking again with a password that was refused can lock an account. The line below the title says since when the list is as it is; with several boxes that
is the one that was asked the longest ago. `whirl.rs` turns the sign on a layer of its own and lets it run out to a whole turn.

**The widget** (`bar::mail`). It is not on the bar by itself: nobody's bar changes because of an update. The inbox asks once, in one line, and the page of the mail in the settings has a switch.
- Small, it is the sign and how many are unread, and with none unread only the sign, without a 0. Normal adds who wrote last, wide also what about. A dot on the sign means that a mailbox needs somebody (red) or cannot be reached (amber).
- Its panel opens over it and has no way back, since it came from nowhere else. From the panel of the clock the inbox stays a page of that (`State::mail_apart`).
- A code that comes with a mail stands in the widget and not beside the clock (`Ctx::code_by_mail`). On a screen that has only the clock, or where the widget found no room, the clock has it. If a program tells
  of the same code, nothing happens a second time.
- While the screen is recorded, it says how many there are and nothing else.
- Unread are as many as Google counts in the whole inbox. Other providers cannot say it by sort without a list of all of them, so there it is those among the mails that are known here.

**Several mailboxes** (`core/boxes.rs`). With one, nothing of this is there.
- Each has a name and a colour by itself. The name is the provider, or, with two of one provider, the word of the address that tells them apart; long ones that begin alike show their end. The
  settings change both (`Mailbox::name`, `Mailbox::colour`). The colours are those of `Palette::tag`, no two alike; from the seventh on they are outlines. Taking the colour of another one swaps
  the two. Neither is a reason to connect again (`boxes::connects_alike`).
- A mail says in its second line where it came to: a small square in that colour and the name. The logo of the provider said nothing, because two of them can be the same, and a colour alone says
  nothing to whoever has not learned it or cannot see it. What is round in the list means something else: new, or in trouble.
- Below *All* and *Unread* the mailboxes are the second filter, each with its unread (`inbox::tabs`). A line holds about four, more go to a second one. The panel stays as high as all of it needs,
  or the tabs would run away from the pointer when one is chosen. Closing the panel forgets the choice.
- One that is out of reach or needs somebody has a sign in the place of its colour, and one that still has not answered after 1.5 s turns there; nothing beside it moves. If a single one said
  nothing, the sentence names it.
- The open mail, the hint of the widget and a new code name the mailbox too. The bar itself does not.
- The same address with another spelling (dots and `+` at Gmail, the three names of iCloud, the two of Proton) is known (`boxes::same`), and is told before anybody makes a password for it.
- The name lives in the settings file, like the address, and never in a log.

**Sorted mails** (`core/kinds.rs`, on unless somebody switches it off). The main ones are what one sees; promotions, networks, notifications and spam are signs beside them with how many are new, and only the
chosen one has its name. They stand where *All* and *Unread* stood; *Unread* is the funnel at the end of the line. *Undo* is a line below the list, so nothing above it moves.
- Google has sorted already, and that counts: `UID SEARCH … X-GM-RAW "category:promotions"`, and the same for social with forums and for updates. What is in none of them is a main one. `category:primary` is
  not asked, as it finds nothing for some accounts. The three questions go in one packet with the list, with each new mail, and when the inbox is opened, once a minute at most. No timer asks.
- Each sort has some fifty mails of its own, not what the last fifty of the inbox happen to hold. The list is there first, as before; then the line goes back, one small question at a time, and everything else goes
  before the next one: a new mail, a code, an order. Google is asked which are main ones (what is in none of the other categories) in windows of 1,000 mails, five at most, and only headers not here yet are fetched.
  The other sorts are fetched when somebody opens them. Elsewhere the headers of 50 more come at a time until 50 are main ones, or 300 have been looked at. What is known survives a lost line, so after it only
  the marks are asked for. Nothing of this happens at rest. No more than 60 of a sort are kept, and 500 in all.
- How many are unread comes from Google with the list, four counts in the same packet (`SEARCH RETURN (COUNT)`). `Shelf::beyond` is what of that is not here.
- A list that grows moves nothing: whoever has scrolled keeps the row they look at (`Out::stands`).
- If Google finds nothing in any of them, refuses, or leaves it unanswered twice, the mails speak for themselves, as at every other provider.
- There, `guess` reads a few header lines (`List-Id`, `List-Unsubscribe`, `Precedence`, `Auto-Submitted` …) on this computer. It leans to one side: an answer to something, a person who writes to a person, or any
  doubt is a main one. An advertisement among the main ones is a nuisance, a letter among the advertisements is lost.
- A new mail stands nowhere until Google has answered, or it would jump from one list to the next. Its login code waits for nothing: codes are looked for before anything is sorted, whatever it is, and a mail with a fresh
  one stands with the main ones too.
- The badge, the widget and its hint speak of the main ones, unless the settings say otherwise.
- *Always in Main* keeps the address of the sender in the settings file (500 at most). It counts before anything else, but not for spam.
- Spam is a folder of its own (`\Junk`, or its name in many languages). It is read with `EXAMINE` when somebody opens it and forgotten when the panel closes. Its links do not open and codes in it are not
  offered. *Not spam* moves it to the inbox. While that folder is open the connection hears nothing of the inbox, so it goes back at once and looks what has come meanwhile.

## Spotify

A click on the cover opens the panel for Spotify and brings any other player to the front. `core/spotify.rs` knows the protocol,
`core/music.rs` what the panel and the guide do next, `platform/spotify.rs` has one thread for the connection, and `views/spotify.rs` and `views/connect.rs`
draw. Only the official Web API is used, with the Client ID of an app each person makes: a shared one would serve six people.

**Signing in** is Authorization Code with PKCE (S256), so there is no secret. The listener is bound to `127.0.0.1`, exists for five minutes at most, checks
`state`, takes one answer and closes. The refresh token is in Windows Credential Manager, the access token only in memory. Five scopes, all named in the guide, and
`playlist-read-collaborative` on top: a connection from before it was asked for is still enough (`Tokens::enough`), `Tokens::shared` says whether it is there, and
only the end of the playlists offers to allow it.
Spotify never calls back about a wrong Client ID or redirect address; its page in the browser is the only one that knows. So the guide says what to compare.

**Requests** happen while the panel is open, and for the covers in the bar (below). The panel asks twice when it opens (the queue, and whether the song is liked), the queue again when the song changes,
the library when its tab is first opened (below), a search 400 ms after the last letter, a page when it is opened. `Retry-After` is honoured before anything else is sent.
`QUOTA_EXCEEDED` is not an ordinary 429: nothing tries again by itself. Lists and covers are in memory only, as Spotify wants it, except the pictures of pinned playlists.

**Going to a song in the queue** has no request of its own. ButterSmooth reads the queue once more, finds the song nearest to where it was seen, and skips up to
it, one after the other, twenty at most. What comes after it stays. Songs in between are passed over and may be heard for a moment, and those somebody
had queued by hand are used up. If the song is gone, nothing is skipped. A failed skip is not repeated, since it may have worked. Starting the song
in its playlist instead would throw away the queue.

**The next songs in the bar** (`Ahead` in `core/music.rs`) cost one request for each song, and only if somebody can see them: Spotify is
connected and plays on this computer, and the music widget is wide on a screen that shows it, so not when it had to step down, nor in a game or
behind the lock. The request leaves 900 ms after all of that is true or the song has changed, and skipping starts those anew, so ten songs skipped are one
request. There is no timer behind it, no second try, and nothing while the music is paused. An open panel asks for both.

- A song that begins to play leaves the list at once. An answer counts if it is about the song that plays, or if that song is in it: then Spotify is
  one behind, and the rest is right. Anything else, another player and every fault close the tray. The bar
  says nothing about it; the panel does. After "needs Premium" or "not allowed" the bar asks no more until a queue arrives.
- Pinned playlists (`config::Music::pins`) take their place if the user wants. Then nobody asks for the queue, only once for each song which playlist plays (`Ask::Place`), for
  the mark under it. Name, address and picture address are in the settings and the pictures in `covers` in the data folder, so showing them takes no request; an open panel
  brings both up to date. A playlist Spotify no longer has says so and can be unpinned with a right click. Disconnecting deletes the pictures.
- Going to a song further down skips those before it. What is heard on the way (`Music::passing`) is not shown.
- A closing panel drops what it wanted to look at, but not the queue the bar waits for (`spotify::hush`).
- A click goes to the song as in the panel. Until Spotify has done it the cover has a ring around it and no other can be chosen; then the
  songs up to it are gone from the bar, before this computer has noticed.

A song from the search starts in its album, so that something follows; that replaces what was playing.

**The library** (`core/library.rs`) is the Playlists tab.

- Playlists come 50 at a time, the next part as soon as the last one is there, up to 1000, so that typing finds any of them. Albums come with all their songs, so
  the next 20 wait until their place can be seen. Both stay for 15 minutes; then a newer list is fetched behind the old one and takes its place when it is whole.
- The next part begins at a multiple of 50, whatever came: Spotify takes things out of a part after cutting it. What it counts in `total` and does not hand over, as
  `null` or not at all, is counted (`Rack::hidden`) and said once, at the end. One with an address but no name is shown.
- Its own playlists (Discover Weekly, Daily Mix, daylist) are kept from new apps since [27 November 2024](https://developer.spotify.com/blog/2024-11-27-changes-to-the-web-api),
  but play by their address. So a link can be pasted into the field, and the one that plays (`Ask::Place`, once a minute at most) can be added. They are in
  `config::Music::added`. Their name and picture come from `GET /playlists/{id}`, or if that says 404 from the
  [oEmbed](https://developer.spotify.com/documentation/embeds/reference/oembed) endpoint, which needs no key and gets none; every twelve hours at most.
- Liked songs have no address `/me/player/play` [accepts](https://developer.spotify.com/personal/documentation/web-api/reference/start-a-users-playback): only albums, artists and playlists.
  `Ask::Mine` reads up to 100 of them, from the chosen one on or from two random places, and starts those as `uris`. The page says so if there are more. `spotify::LIKED` is their
  address inside ButterSmooth. While they play Spotify names no context, so `Music::place` keeps it until there is another one.
- Their cover is ours, a star at dusk (`icons::mine`): Spotify's is not for others to use, and its guidelines do not want a heart.
- Artists are not here: the ones somebody follows would take one more scope.
- ↑ ↓ go by rows, ← → by tiles unless the caret has somewhere to go, and the rest is as in the search.

**Search and pages** (`core/browse.rs`: what was found, what is open, how to go back, what is chosen).

- One request finds all four sorts and the best match. The filters show what is there already; one of them asks once more when it is
  scrolled to its end, so a sort has twenty at most, as the guidelines ask. An answer to words that have changed since is dropped.
- A page costs one request, an album a second one (is it saved?), an artist up to two. The next part, 50 songs or 10 records, comes when its place
  can be seen, up to 300 songs or 60 records; the rest is a click away in Spotify. 24 pages stay for 15 minutes, in memory.
- Going back finds the words, the filter, the scroll position and the choice as they were.
- ↑ ↓, Page and Ctrl+Home/End choose, Enter plays, Shift+Enter or Alt+→ opens (a song: its album), Ctrl+Enter adds to the queue, the menu key opens the
  menu, Alt+← or Esc goes back. A song page with nothing chosen plays from the top.
- Shuffle switches Spotify to it and starts at a song picked from those that are loaded. The next thing played in order from ButterSmooth switches it off again,
  but only if ButterSmooth had switched it on.
- What a personal app does not get is not shown: the top songs of an artist (the page searches for songs by that name instead), the songs of Spotify's own
  playlists (they still play, and the page says why it is empty), and saving playlists or following artists, which would need more scopes.
- Recent searches are the last six that led to something. They are never written down, like everything else about what somebody listens to, so
  there is no switch for them, only "Clear everything".

The design guidelines of Spotify ask for the plus instead of a heart, for the logo wherever their content is, for covers that are whole and bare, in the bar too, and for a way
to each item in Spotify (in the menu of a right click). Texts must not stay cut off, so a tip has all of them. Their files in `shell/res/spotify` are unchanged except for the size of the icons.

## Adding the extension for YouTube Music

What the extension does is in `docs/youtube-music-extension`. This is about how it gets into the browser: `shell/adding.rs` has what happens when,
`views/tube.rs` the card, `peek.rs` the small picture, `core/browsers.rs` what is known about each browser.

- **By hand, and always with their yes.** No program may put an extension into a browser, and the ways around that (policies, the registry) are not
  taken. A page in the store of Chrome would spare the developer mode; there is none, so `STORE` is empty and `Step::Store` is never reached.
- **A block instead of a folder.** Chrome and Edge take a folder that is dropped onto the page with the extensions. The card hands out ours with the same
  `DoDragDrop` as the clipboard list does, so nobody looks for a hidden folder. With the developer mode off, the browser lists the files in a tab instead.
- **The page cannot be opened for them.** A browser that is given `chrome://extensions` opens an empty tab. The caret is in its address bar, so the address
  is copied and Ctrl+V, Enter is all. The clipboard is written after a click only. If the page is open already, there is no new tab.
- **It says only what it knows**: the title of a window (the page is there; our files were listed, so the developer mode is off) and the extension
  speaking up. The switch itself cannot be seen, so no step is ever ticked off. Help comes after 25 seconds, or 4 after a drop.
- **Words of the browser** are those it shows itself, looked up in Chrome and Edge. Where they are not known (Brave, Opera) the card names no place.
- **Beside the browser.** The card is the player panel in another state: no keyboard of its own, it stays when somebody clicks elsewhere, and makes way for full
  screen. Esc and × leave it; if nothing had been tried, the files and the entry in the registry go too. On a screen too low for all of it, the picture makes way for the help.
- **The small picture** is a browser seen by a camera. Its pieces are painted once, large enough for the nearest look, one at a time and ahead of their moment; then only
  the compositor moves them. It plays twice and rests; pointing at it plays it again. Without animations it stands still at the moment that tells most.
- **The developer mode has to stay on**: Chrome switches such extensions off together with it (Edge did not). It is said once, under the good news.
- **Versions.** From 1.1 on an extension knows `reload` and `remove`, from 1.2 on the volume of its tab and what its player does (`play`). An older version is asked once to load itself again after the new files are written; asked again
  and again, it would only stop again and again. 1.0.1 cannot do that and gets a sentence in the settings.

## Lyrics

The words of the song, in time with it: in the panel of the music, and as one line in its widget. `core/lyrics.rs` knows what a line is, `lyrics/ask.rs` what to ask
for and which answer fits, `lyrics/clock.rs` how far the song is, `lyrics/keep.rs` what is kept. `shell/lyrics.rs` finds them on a thread of its own and says
which line is sung, `views/lyrics.rs` says where they go, `verses.rs` moves them. The idea, and how lyrics files are read, owe a lot to VitorAf0nso's pull request 299 for Smooth.

**Asking.** Nobody is asked before somebody has switched it on, and then only while the words can be seen, for a song that has stayed for 0.7 s. First comes the
recording with exactly this name, artist, album and length, then at most a few searches with cleaned names ("Official Video", "Remastered 2011", "feat.", "Artist - Title"),
one after the other with a pause. An answer has to be of the same song, and timed words only of about the same length. All of it has 12 seconds, ends when the
song changes, and reads no more than `ask::LARGEST`. `Retry-After` is honoured, and after a failure nobody asks for a while (`ask::Rest`). A film, or a page without a cover, is only asked about if its title looks like a song.
What was found is in `lyrics` in the data folder, one small file for each song and a limit to all of them; "nothing found" is kept for a shorter while. They belong to those who wrote them:
**never put words of real songs into tests, pictures or commits.** `render::MADE` is a song that nobody sings.

**The time.** Windows says where a player was at some moment, and some only do so every few seconds. In between it is reckoned, with the speed of the player. `clock::Clock` leaves
out what is only a stale report. A line comes `LEAD` (80 ms) before its time, since it takes that long until one can read it, and one that is there does not go again for a step back
of less than `BACK`. There is one timer, for the next line, and none while the song rests or nobody looks. Songs that are off can be moved by quarters of a second; that is kept with the words.

**In the panel** every line is a layer of its own, painted once in a small and once in a large size, so both are sharp. The page jumps to where the line is, and each
line comes after it on a spring of its own (`Motion::verse`), those further down a little later; calm, they move as one. Out of view there are no layers. Lines are broken so that no word is alone
in the last row. Who scrolls or uses the keyboard is left alone for four seconds. In a break three points fill up. Nothing of that is painted by us while it moves.

**On the bar** the line has the place of the artist, or of title and artist in the wide size. The widget is as wide as it is without words, whatever is sung, and a line that is too long comes in two or more pieces,
each for as long as its share of the letters. In breaks and on pause the usual text is back. Screen readers hear title and artist there as ever, and no line unasked; in the panel the lines are buttons.

The compact widget has no words at all, so no line either. If the service could not be asked, the bar tries again every 45 seconds while the song plays.

`lyrics::film` films it, `the_line_comes_to_every_bar` (`lyrics/bar.rs`) looks at three bars all the time while the players, the panel, the pointer and the settings change, `the_words_go_along` runs it in the whole program, `lrclib_answers` asks the real service and never prints words. `--render lyrics` has pictures: `lyrics-at-42`, `lyrics-home`,
`lyrics-offer`, `lyrics-plain`, `lyrics-scripts`, `lyrics-failed`, `lyrics-tune`, `widgets-music.wide-sings.42`. A film is in [docs/lyrics](lyrics/README.md).

## The faces of the player

`views/player.rs` and `views/spotify.rs` are the player as it was, the default. `views/sleeve.rs` has three more: the cover that ends softly in the ground,
a sheet in the strongest colour of the cover, and a small one with a wave. All have the same things in reach: lyrics, queue, playlists and search open the lists that were there before.

- *A cover of Spotify is whole and bare*, with corners of 4 at most, whatever face is chosen. "The cover" shows it so and lets its colour fill the panel around it; nothing lies on it and
  nothing is cut off.
- *The colour of a sheet is pushed until the text can be read* (`cover::sheet`), so the title is dark or light by contrast and never by taste.
- The wave is moved by the compositor and only while the music plays and somebody looks. It says that something plays, not how loud: nobody listens in.
- The faces and the lists carry different names for the same things (`"face"`). A small cover that became a large one would cross everything on its way.
- From one song to the next the new cover comes over the old one, which stays until it is hidden. Two that fade into each other are dark in the middle.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then makes its windows see-through, sets it to hide itself and hides its windows. While the file
   exists there is something to put back. Hiding alone is not enough: Explorer shows them again while it learns to hide them, and after every
   `TaskbarCreated`. The opacity stays whatever Explorer does (`veil`). A mark on the window says that it was us (`ButterSmoothVeiled`), so whoever puts the taskbar back gives
   it exactly the style it had: this copy, the guard, `--restore`. A window somebody else has made see-through is left as it is. Versions before 0.5 do not know that mark.
   When the bar is closed, Explorer gets its old state back while its taskbars are still see-through. So windows move once, from our strip to its taskbar, and that comes to light
   where it is to stay. The note goes last: whatever happens before that, the guard finishes it.
2. The guard process waits for the main one to end, for whatever reason, and puts it back, unless another copy follows at once. Then it goes on with that one. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it. It runs under a name of its own, `ButterSmooth guard.exe` in the data folder, the same
   file twice: whoever ends all programs called `ButterSmooth.exe` would have ended it too.
   If Explorer is down at that moment, the guard waits for it for ten minutes. The guard is watched as well: it looks like a second copy nobody needs, so people end it, and the next
   crash would have left them without any taskbar. The program sleeps on its process and starts another, but not a fourth time in a row: then somebody means it.
   Three crashes in a row, with less than an hour between them, and the taskbar stays with Windows until somebody starts the program again.
3. If both die, the next start (or `ButterSmooth --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again. Whatever was decided while there was no Explorer is done then: a bar that was closed meanwhile
   gives the taskbar back at once, and one that was started before Explorer asks it first how it was. Without that question the note would have said "never hides", whatever the user had chosen.

One thread hears what becomes of Explorer (`platform/explorer.rs`) and tells the strips, the tray and the guard, which used to look every second or two, each by itself. It waits for the end of the
process and for a new window `Shell_TrayWnd`. That something of Explorer's has come in front of our tray is an event of the *desktop*, which has another order of windows
(`EVENT_OBJECT_REORDER`); the window that comes in front says nothing. Half a second lies between a new taskbar and the first word to it, because Explorer hears nothing before that. Whatever is
not reported, or done by another program, is found by the one timer behind all this, every 30 seconds. `platform/tests/explorer.rs` plays Explorer on a desktop of its own.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. The guard keeps the window of that strip. A bar that hides by itself reserves nothing.

What Explorer answers to that is not enough. After `ABM_SETSTATE` has returned, and even once the work area reaches down to the edge, it may go on counting its own
taskbar on the screens beside the main one for more than half a second. A strip asked for then comes back cut off where that taskbar would begin, an empty rectangle, and
keeps nothing free. A strip can also be lost later, or stay on the list without counting, and nobody says so. So `room.rs` goes by the work area of each screen
(`GetMonitorInfo`, some microseconds) and by nothing else:

- It puts the question first (`ABM_QUERYPOS`), which moves nothing, and places the strip once the answer is right. So windows move once, however often it has to ask.
- As long as a screen has no room it asks again, after 40 ms at first and every 30 s in the end, and never stops. Now and then it has Explorer forget the strip and take
  note of it anew.
- After two seconds in vain it takes a makeshift: a line of one pixel where Explorer believes its taskbar to begin. Windows then end a little higher than they need to,
  and not under the bar. The next right answer puts the real strip there.
- Every two seconds, with every change of the work area, after `TaskbarCreated`, a change of screens and a sleep it looks whether the room is still there. If something
  keeps taking it away, the pauses grow to a minute, so that windows do not jump up and down.

`SMOOTH_STAGE_COUNTS` has the pretended Explorer behave like that for as many milliseconds, and `crates/platform/tests/room.rs` goes through all of it.

A second copy of the program (`--strip`, gone at once) says where the strip is: Windows hands the rectangle over in shared memory, but only
between two processes, and the first `Shell_TrayWnd` it finds is our own.

When a window minimises or comes back, Windows asks for its button with `HSHELL_GETMINRECT`. The answer cannot wait for the event
queue. After painting, `App::icon_targets` saves each window's icon rectangle in desktop pixels. The host registered with
`RegisterShellHookWindow` answers from that table alone. No icon means no answer. Explorer keeps its role even if ButterSmooth dies.

Measured on Windows 11 build 26300 x64: the sent `SHELLHOOK` message points into the receiving thread's stack. After the window
handle come four signed **16-bit** edges, despite the `RECT` in the SDK's `SHELLHOOKINFO`. Writing a full `RECT` would write
past those edges. This is the window message, not a `WH_SHELL` hook procedure.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the clock, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether something beside the clock is worth coming out for.

- The islands are one row in the middle of the screen. A clock that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view. On the screens a game leaves free the bar still takes clicks.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, ButterSmooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## The clock and the centre

The music and the day are two things, so they have two places. The music widget shows what plays, or the pinned playlists, or is not there
(`State::plays`, `only_pins`). The clock opens its panel (`views/home.rs`): the time, the month, and one line that says
what comes next. It once held music, mail, notifications, timer and clipboard too, and was full before one looked at the time. Each of these has its own
place now: notifications a bell and a panel (`views/notes.rs`), the timer its chip beside the clock and a panel (`views/timer.rs`).

- The panel lies (`LYING`, `SHARE`): the clock on the left, the month on the right. It is as large whatever the face, whatever is planned and whether a day
  is open, so nothing around it ever moves. Only where a screen is too narrow does the month go under the clock.
- A chosen day takes the room of the weeks: its own goes up to the first line, the others go out, and the list comes in under it. While it is
  open the arrows and the wheel turn weeks. The month always has six rows.
- The line under the month is always there, because at its end are the only ways to a session and to what was copied for somebody who knows no
  shortcut (`home::ways`). A chip is there only while something runs, so it can never be the only way to begin it. A session that runs is a ring around its sign.
- From the clock to the row of copied things both panels are full to their edges. There the new page comes as the old one goes, instead of after it, and the glass goes the long way
  without swinging back (`views::full`). Otherwise one would look at an empty panel for a tenth of a second.
- What has no place on the bar unless somebody puts it there (workspaces, screen time, what was open before, the notifications when there are none) is behind "…" in Start
  (`Menu::More`), so that everything can be found by looking.
- **The time lies in three numbers in the compositor** (`clock/mod.rs`): seconds of the minute, of the hour and of the day, each one linear animation without end. All
  of a face hangs on them by expressions, down to which digit is there and how far it has rolled (`Kit::follow`). So nothing of ours runs while the clock is looked
  at, hands glide at the rate of the screen, and hour, minute and second turn over in the same frame because they are read from each other.
- They are set when the panel opens and looked at once a minute. Only if they are wrong by more than a frame or two, after sleep, or when Windows says that
  the clock was set (`WM_TIMECHANGE`) they are set again, and the hands go there by the shorter way. Without animations in Windows the same numbers go in steps.
- A face is one file with two functions: `draw` for pictures and the settings, `build` for layers that follow the time, and how far behind it begins as the
  panel opens. It has all of its part of the panel and lays itself out in it. `clock/film.rs` films each: opening, a new hour, and without animations.
- In the settings (`layouts::choose_clock`) only one face is alive: the chosen one, or the one pointed at (`Over::Face`). It is the real one, built at a smaller scale (`Clock::zoom`), so nothing
  is drawn twice; the others are names with a tiny picture that says no more than their shape. Ten running previews would cost ten clocks and leave nothing to look at.
- Two things cost the graphics card more than all the rest of a face, measured with `what_faces_cost_to_draw`: a group with an opacity of its own, which is drawn apart first for every
  frame, and a line the compositor draws by itself (`ShapeVisual`), wherever it is and however short. So each picture has its own opacity (`Digits::dimmed`), and arcs are pictures with
  a light that turns behind them (`ring.rs`, `course.rs`). Only the trail of the tracks is still such a line: it gets thinner along bends.
- The face in words has all it will ever say painted once, three pictures, and moves them behind three windows. What is said is worked out in `core/spoken.rs`, with rules for each
  language and tests; a language without rules is not offered the face. The compositor takes expressions only up to a length, so what many need is a number of its own (`Kit::number`).
- The flaps are leaves that turn in space (`clock/flaps.rs`): which number each half shows and how far the leaf has fallen follow from one number, so while the board runs to the time
  every card passes through all numbers on the way. The bounce at the stop is only there once nothing hurries any more.
- The pieces of the tracks are pictures (`clock/tracks.rs`), each uncovered in the direction it goes. The comet is a stroke on a path of which only a part is shown
  (`compose/track.rs`), so nothing is painted while it runs. The trail is twenty-two faint strokes that all begin at the head: on each other they fade without steps.
- The scales of the disc (`clock/disc.rs`) are a mask that turns over a light that stands still, so the lines fade towards the edges and glow under the needle by themselves. Only as
  much of a scale is painted as goes by until it looks the same again; the numbers are four sprites that each say what comes by.
- The sky (`clock/course.rs`) is one small picture with a column for every quarter of an hour or so, drawn so wide that only one column is seen; so it goes from dawn to dusk without
  being painted, as the panel opens and wherever somebody points. The hills are that same sky through a mask, and dark. Where the sun is comes from `core/sun.rs`, with the place from a
  table of time zones: a question for the location would be asked of everybody for a picture. Once a minute the face is built anew, for the words and for the next night.
- The light that runs over the lines of the dial is one picture that turns behind another with holes (`Kit::through`), not sixty animations.
- What lies behind digits is one picture too: the light that rises in *digits that fill* is a brush the digits are a mask for, so a wave and a level move it and
  nothing is painted. Its offset stays above nought, because the rest of a division (`Mod`) of a number below nought is below nought in the compositor.
- The bell is there while there is something to read, and says a number only for what nobody has seen. It comes and goes as every other tile does.
- What goes on is a list (`State::things`). `core/centre.rs` decides which two of it stand beside the clock, what matters more first: a code, a
  message, a screenshot, a timer, an event that is near, agents. A timer that runs is always one of them, even where there is room for one only. The one under the pointer keeps its place, whatever comes, and does not run out.
- A timer has the sizes of the clock (`bar::timer`): the ring and the time, then what it is for, then also until when. With little room it has the
  shortest. Pointed at, its words give way to pause and stop in the room they leave, so it is as wide in every state.
- Once a second only its ring and its digits are painted again, into the layer that is there (`ui::Hand`, `Layer::touch`). Nothing is laid out for it.
  While nobody can see a timer there is one appointment, its end (`App::count`). `bench::what_a_session_costs` measures it.
- They take only what the bar has to spare. On a full one they say less, then only one is left (`centre::Room`), before a widget gets smaller or
  an app loses its place.
- The clock and all beside it is one page of named parts, on the spring of the neighbours. What is new waits until they have made most of its room
  (`Motion::row`), so nothing lies on anything on the way.
- The countdown is as wide at its end as at its beginning, so nothing twitches with the seconds.
- A notification is one line for some seconds and then waits behind the bell, in its number until the panel was open. Nobody is disturbed by it in a game,
  with "Do not disturb" or while focusing, and while another program records the screen it says only that there is a message.
- In `config.toml` the music is still called `pill`, and the switches `home` and `in_pill`: an old file means the same as before, and
  an older version can still read a new one.

**Into the meeting** (`core/meet.rs`). If an event of a subscribed calendar leads to a meeting, its chip beside the clock says "Join" from two minutes before
until five after it began, and a click opens the link in the browser instead of the centre. The word stands in the row of that day and in the event's page as well,
as long as it is not over. Anybody can send an invitation, so a link counts only over https, only on the exact hosts of six services (no port, no name before it, nothing that only
looks like one) and only if its path is one of a meeting there; everything else in the event stays words. `ics.rs` takes it from the fields made for it, then from `URL`,
`LOCATION` and `DESCRIPTION`. Links wrapped by a mail filter are not unwrapped. When two events are near, the one that can be joined has the chip.

## The large calendar

It is the panel of the clock grown large (`State::cal.big`), not a window of its own: the same glass, so the way there and back is one movement, and Esc, the clock
and a click beside it mean what they always mean. `core/diary.rs` puts together what there is on each day, `shell/calendar.rs` is what can be done
with it, and `views/calendar.rs` draws it.

- Nothing is stored twice. Events of one's own, tasks and calendars from outside stay where they were; an `Item` is only the place of one in there. `Days`
  goes through all of it once for as many days as are asked for, so a year of 2000 entries costs a fraction of a millisecond.
- **A month is a strip** (`Ui::strip`): a name, a number and how far neighbours are apart. A higher number comes from the right, a lower one from the
  left, and the day names and the frame stay. The week and the day are strips too. A view still never says how it got there.
- The month always has six rows. With five in some, the field below would jump with every click.
- The rows of a day scroll, and what they are is in `Out::list`. If that changes, the old ones fade where they were scrolled to, and the new ones appear at
  their own place. Otherwise both would travel by a distance that means nothing.
- What comes from a subscribed calendar has a dot instead of a ring, cannot be picked up, and its page says where it is from. There is no error to
  read, because there is nothing to press but the way into its meeting. Only its colour is ours, and that is a setting (`feeds.colors`).
- What can be moved starts after 6 units, so a click stays a click. Moving one day of a repetition takes that day out and leaves the others.
- An entry is changed in the words it could have been added with (`Diary` writes them, `quickadd` reads them, a test goes there and back). So there is one
  language to learn and no form. What is read in it is shown before Enter, and what cannot be read stays a title.
- “Free after” counts only what has an end and is not over. With an open end it names the last beginning instead, since nobody knows more.
- **Bells**: one timer, for the next one (`diary::next_bell`), set again when entries change and when the PC wakes. What was to
  ring while the PC slept rings once then; what was to ring while the program was not running is old news. Without a bell there is no timer.
- Room for one column only: the day goes below the month. `it_fits_on_every_screen` tries the sizes.
- `steps::calendar` films it, `the_calendar_by_hand` uses the whole program on a desktop of its own, and `bench::what_the_calendar_costs` measures it with
  2000 entries.

## Arranging widgets

Holding a widget for half a second, or its menu, starts the arrange mode of one screen (`State::arranging`). `core/arrange.rs` decides
everything that can be decided without Windows: where a dropped widget goes, which size an edge snaps to, and what fits.

- A size (`Width`) changes the width and the content of a widget, never its height. Normal is not written to the configuration, and an
  unknown widget or size there is skipped without losing the rest.
- The button for the desktop is a widget like the others and not a corner of the screen: the bar floats, so there is no corner that belongs to it. Explorer does the work,
  so a second click brings back the same windows.
- `arrange::fit` makes a bar fit its screen: wide widgets become normal, then normal ones compact, and only then do some leave. Those
  furthest from the music go first. The chosen size stays in the configuration, so it returns with the room.
- The wobble is one rotation per carrier that the compositor repeats. Nothing is painted for it, and it is taken off at the end. Without
  animations in Windows, a still outline takes its place.
- The music, the clock and the apps cannot be removed (`Island::stays`): they lead to the music, the centre and the settings. On other screens than the main one the music can.
- The buttons for it (`Island::Tools`) are the last in the list of `layout::islands` but not in the row: they float over the middle of the bar with a glass of their own, so
  nothing moves for them. Whatever goes through the row leaves them out.
- What is held follows from the first pixel. Esc puts it back, together with all that was changed since it was taken (`App::untouched`), and only the next Esc ends the mode. A
  pointer that leaves for another screen lets go of it where it was last.
- The mode ends with "Done", Esc, a click elsewhere, a game or a full-screen window, a lock, the loss of the keyboard, and after a minute
  without input. The window that had the keyboard before gets it back.
- The graphs of memory and disk collect their past only while a wide one is in sight, with the measurements that are taken anyway.
- The wide music (`core/controls.rs::wide`) has two zones, and `Spot::zone` says which one a place is in. The left one opens the panel, from its cover (`Spot::origin`),
  the right one starts things and never opens anything; what lies between the covers catches clicks and does nothing. For screen readers they are two groups. The widget is as
  wide whatever the song is called or how many are known.
- Under the pointer previous, play and next come to where the wave is. Neither title nor artist moves. The wave slides before the buttons and is smaller there
  (`Wide::aside`), and the words fade out before it wherever it is (`parts::End`), so only what is in its way goes: mostly the artist, or the end of a long title.
  The normal size has no room for that, there the words still give way. Repeating is in the menu of the widget, as each button more would cost the title 28 units.
- A button answers 3 units beside it as well, and up to the edge (`controls::reach`), where a pointer ends that is pushed against the top of the screen. What
  is further away does nothing (`Wide::guard`), so a miss never opens the panel. The normal size does the same.
- Nothing lights up behind any of it. A button gets brighter itself (`ui::Morph::light`). On the part that opens the panel the cover comes towards the pointer, as the
  others do on the right, and whoever goes on resting there is told in a bubble. The buttons also come when a screen reader puts the focus on the song.
- `State::up_next` holds what is on the right, songs or playlists; an empty place is `None`. `core/train.rs` gives every song a ticket, so a cover that becomes the current
  one keeps its name, and `covers.rs` moves it there: on by one or more, back by one, or, if nothing stays, a cross-fade in place. All with one spring from one moment.
  The size of a cover is on that spring too, as the offset of an empty visual that all its layers scale by. A cover comes to the song across its
  words, so the new ones wait for half the time of that way (`Covers::passing`) and appear behind it, still before everything rests.
- The covers stand on the bar itself, and only space divides the two zones. A place without a cover is a faint square. All squares are one picture with hard edges and an
  empty pixel around it: with soft ones the line between the two triangles of a visual shows in one see-through colour.
- Which cover the words are about is up to `core/controls.rs::Pointed`, for the pointer and the keyboard. The first one is there at once. Between two of them nothing changes,
  another one counts after 40 ms, so a quick hand makes one change and not three, and after leaving them the song comes back in 180 ms. The words begin where the
  title of the song does and the artist ends where the timeline ends, so the sign and whatever is the same stay still. New words come in 150 ms, 4 px along
  with the pointer, and wait only as long as there are others to read (`Fold::update`): never two titles at once, and never none. The cover that is lifted follows the words.
- Buttons that show only while something is pointed at or has the keyboard (`ui::Reveal`) are layers the compositor fades, in a panel and in its
  list alike. A playlist has two, the way to its songs and its pin; the pin of a pinned one stays. At rest its name has the whole line.
- The timeline (`compose::parts::Timeline`) moves a step a second without any painting. Every eight seconds light passes along it once, as an animation that ends: in between the
  compositor draws nothing. Neither runs while paused, hidden, locked or in a game, and the light not with reduced motion.

### Left, centre, right

`core/zones.rs` says for every widget in which third it stands. The middle is what nobody has to write down: a file without `zones` is the one row in the middle that there
always was, laid out by the code that always did it, down to the pixel.

- `Row::order` stays one list for the whole bar, sorted by group, so everything that asks who stands next to whom goes on as before. Neighbours, joining and the dividing line
  end where a group ends.
- The middle group is centred on the screen, not between the others. Only when one of those comes too near does it give way, by as much as is missing (`zones::spread`), and what does
  not fit is made smaller by the same `arrange::fit` as ever. A widget that turns into a panel grows towards the side that has room (`zones::grow`).
- **One solid bar comes apart into up to three pieces** (`overlay/wings.rs`), each only as long as what is on it. Over the whole width it was tried too: that is mostly an empty plank over
  the wallpaper, with "Like Windows" the whole left half. So there is no setting for it. When a window comes down to the edge the pieces are one strip across the screen, as they were before.
- The piece with the apps is the block the bar always had; the others are called wings. If the apps change sides, the glass is swapped and not the place, so nothing jumps. A new piece sets out from
  where its widgets are at that moment, one that is not needed any more goes along with them.
- Dragging decides by the place of the widget, not of the pointer: pushed over an edge it belongs there, otherwise to the group that is nearest (`Row::zone_at`). The one it is in now holds it a
  little (`STAYS`), so nothing flutters between two. A frame in the accent stands where it will land.
- Only a spread bar reaches into the corners: there the outermost widgets answer up to the edge and the corner of the screen, for a hand that throws the pointer there.
- In the arrange mode the arrows of a widget go through the groups, too: from the last place of one to the first of the next.

### A bar for each screen

There is one rule: a screen does as the main one does, until something is changed on it. From then on it has a row of its own (`config::Row`: order, sizes, what is
joined). `core/screens.rs` decides all of it, and nothing of it is in the file before somebody changes something, so an old file is the same bar everywhere.

- A screen is known by the lasting name of its panel (`places::lasting`), never by a number or by where it stands. On another socket it is known by its make, as long as no
  other one can be meant. Whichever is the main screen has the main bar; what was chosen for it waits until it is not that any more.
- The main screen always has a bar, and every bar has the apps with Start and the clock. So nobody is ever without the way to the settings.
- `Reach` says what a change counts for: this screen, or every one. A change on the main screen is also one on all that follow it, and the switch says so. Where both
  would be the same there is no switch.
- What is joined belongs to the row. A screen that gets a row of its own takes along what is joined and goes on alone. For every screen, the same is done wherever both widgets are.
- A panel whose widget is not on that screen opens over the clock (`overlay::panel_owner`), so every shortcut works everywhere.
- What a widget shows is asked for while one screen has it (`State::anywhere`, `App::in_sight`), and only the bars that show it are looked at when it changes.
  `weight::other_bars_cost_no_more` compares three bars alike with one full and two light ones.
- Bars that come or go do so on their screen alone (`App::begin_again`, `App::going`).
- `lighter.rs` asks once, in the place of the music on one of the other screens, whether they could do with less: three minutes after the start, not while somebody does something
  with the bar, and never whoever has arranged them already. It is written down when it is asked, not when it is answered.
- `several.rs` goes through all of it on three pretended screens.

## Joining widgets

`core/join.rs` decides everything about it: `Bar::order` stays one flat row, and `Bar::joined` lists which neighbours are one. An older version skips
`joined` and shows them side by side. A file without `joined` is from before the clock and the icons (`Island::System`) were apart: the icons
get the place before the clock, and its size. `Bar::tidy` puts every list in order, whoever wrote it.

- To the eye there is one ground and the same space, `RHYTHM`, between all that is shown (`views::bar::air` says how much each has of its own). Below
  that they stay widgets, each with its own page, clicks, menu and panel. One that hides leaves no gap, and what is left stays joined.
- In the dock the ground is the dock, and only the line between them is missing. Among islands it is a glass under them
  (`Overlay::lay_grounds`). It opens from under the one that was there first and goes back under it, on the spring of the row, so both ways can turn
  around. A widget keeps its own glass until the ground is there.
- Start is a widget only while it is joined with another one than the apps (`State::start_apart`). Its mark is handed on with the place it
  has at that moment, so there is one on the way and never two. Start opens from the block of butter, the panel of the clock from the time, the
  time or anything between: two places that light up apart and say their name.
- Beside Start or a song the clock has two lines, on the lines of title and artist. The time glides from one form to the other.
- Dropping on one another is not dropping between two: the middle of what is held has to lie on the middle of a widget (`join::over`) for `DWELL`. Then
  the row opens for it and a frame shows the widget it will be, before anything is decided. `reel::widgets_join` films all of it.

Pictures are in `docs/join`.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Picking up, and workspaces

What was open before a restart can come back to its place, and an arrangement can be kept under a name. Both are one thing: an `Arrangement`
(`core/resume.rs`), a list of windows and the screens they were on. `core/places.rs` decides where each belongs on the screens of now,
`core/putback.rs` in which order things are opened and moved, `core/spaces.rs` keeps the names. `platform/places.rs` looks and moves,
`shell/resume.rs` and `shell/spaces.rs` tie it together. `core` knows no window, so the odd programs are tests there.

**Noting.** The list of windows is there anyway, and a note is taken when it or a place in it changes. It is written ten seconds later, not in
a game, and when Windows ends. Programs close one after the other then, so what has closed in the last fifteen seconds still counts.

- A window is known by what the bar knows it by, and by a number for each word of its title, only good for comparing. Of
  browsers and of programs that keep passwords there are not even those. Private windows are left out if their title says so; those of some
  browsers do not, but then nothing is known except that the browser was open. Elevated programs are never noted: opening one asks for a password.
- A folder comes from Explorer itself, a document only from the list Windows keeps, and only if the title names it. Command lines are not read:
  they can hold secrets, and most programs would open twice with them.
- A screen goes by the lasting name of its panel, never by a number: Windows numbers them as they come.
- `resume.bin` and `spaces.bin` are encrypted for this account. Switched off, the first is emptied.

**What counts as a restart.** Only another sign-in. The program itself ending, being replaced or crashing is none: its windows are all still
there, and it goes on with the list it has. So nothing is asked if Windows does not say which sign-in this is, nor when nothing was kept, as at the
very first start with an older version before it. A program has crashed only if its exit code is one of an exception: closing a console or a
program that answers -1 is no crash. `resume::tests::beginning_again` begins three times among open windows, and nothing may be asked, opened or moved.

- One thread writes all files the interface has a hand in (`core/writer.rs`). Of one file only the newest state is written, what fails is tried again, and nobody who draws waits for a disk. The end of the program waits, and so does the
  copy that hands over to the next one: from then on the files belong to that, and what is still waiting is dropped.
- One write at a time, and an older state never replaces a newer one. A file that is only busy is tried again; one that cannot be read is kept as `.bad`.
- Nothing is moved and nobody is asked in a game or over a film, also not by a screen that comes back meanwhile: that is done after it.
- Programs with changing titles, terminals above all, do not have the list of documents read each time: at most once a minute, folders after 2 s.

**Asking.** Once for each sign-in, and only when nothing new has appeared for five seconds: Windows and many programs open things by themselves,
and nothing may open twice. Whoever has begun to work by then is not asked. A No leaves out the next time, two the next three, and so on; letting
it pass counts for half of that. When a screen comes back, windows go back without a word: nothing was opened, so there is nothing to ask.

The question, how far it is and how it went stand in the place of the music. Who may have that place when several want it is in
`core/guest.rs` and nowhere else. The number stands before the name of the app, so nothing moves while the names change behind it.

**Putting back.** Up to three programs start at the same time, from the back to the front. Whatever window then appears is compared with what is
missing, by app and not by process: some hand over to another one. A window that vanishes soon was a splash screen, and its app is waited for
again. Some programs restore their own place late, so each is looked at three more times. One that hangs is given up after half a minute if
nothing else goes on. Windows are placed without being activated, and if one takes the keyboard from somebody who is typing, it is given back.

- Places are those one can see: the invisible borders are measured on each window, before and after, because they depend on the scale of the
  screen. Going to a screen with another scale, a window is first moved there and then sized, or it would scale itself once more.
- What was on a screen that is gone goes to another that stands the same way, or to the main one, to the same part of it. All of a title bar stays in reach.

**Workspaces** hold only what can be seen: a minimised window is not part of an arrangement. Switching minimises everything else and never closes
anything. Updating and deleting can be taken back for ten seconds instead of asking before. A workspace is suggested once, when the same three or
more apps were open together for half an hour on four days; the days are counted here and hold only which apps, for how many minutes.

No public interface moves the window of another program to a virtual desktop, so all of it is about the one that is shown.

`cargo run -p smooth-platform --example putting_back` tries it with copies of itself that behave like the worst of programs, on a desktop that
is never shown. `reel::guest` films the bar and the panel. The keyboard is given back once, and only by a window that has just appeared: whoever
clicks on another one means it. Placing a maximised window brings it to the front, so it goes back behind the one it was behind.

## Closing programs

The memory and processor panels can close what they list. `core/closing.rs` decides what and when, `platform/programs.rs` asks Windows.

A row stands for all processes of one file. It has a cross only if each of them is known to run in our session, for our user, with no more
rights than we have, neither critical nor protected, outside the folder of Windows, and may be ended. An answer Windows does not give counts
as a no. Names only take away: ButterSmooth, WebView2, which lives inside other programs, and the folders of security software.

The cross posts to every window what its own cross would. As long as a dialog keeps a window waiting, the row says so and nothing else happens.
After five seconds, or at once without a window, force is on offer. It takes its own click, and that is only heard 0.6 s later, so a double
click cannot reach it. A process is known by its number and the time it was created. Right before anything is done, all of them are checked
again through the handles that are then used, because an open handle keeps the number from being given out again. Force ends the processes
that were asked and those of the same file they have started since; another copy opened meanwhile is not touched.

Nothing moves while somebody aims: with the pointer moving over the panel or on a button, or with the keyboard in the list, rows keep their places
and one that has ended stays as “Closed”. The crosses come first in the page and the buttons of single rows after them, so a cross keeps its number.
What is being closed is looked after only while the panel is open.

`cargo run -p smooth-platform --example closing` tries all of it on copies of itself, off the screen.

### The bar without a mouse, and the menus of others

- Win+T, Win+X, Win+number and Ctrl+Alt+Tab come through the same hook as our other keys. In a game over the whole screen none of them is taken, so nothing changes there.
- The menu on Start takes its lines from the catalogue the search has (`tools.rs`): one list to keep, and what this Windows does not have is missing in both.
- `frames.rs` asks a window what it can do when its menu opens, and not before. A line that would do nothing is not there. While the menu is open the pictures stay, or it would
  hang in the air. A window that goes to another screen keeps its place in proportion, and a maximised one is maximised there as well.
- "Quit" and "Restart Explorer" are only in the menu of the empty bar. In every menu, they stood closest to the pointer. A bar in islands keeps them everywhere: there is nothing empty to click.
- Switching the user is offered where Windows would: more than one person has a folder here, and no policy is against it. Seen from another computer, closing the connection comes
  first and sleep is missing: nobody over there could wake it up.
- A Wi-Fi that asks who one is leads to Windows. A password alone is never right there, and a field for it would only teach people to type it in the wrong place. Joining by itself
  is one word in the profile of the network; it is changed in the text Windows gives us, with the key in it encrypted as it was, and everything else letter for letter. What a company
  has set cannot be changed, and is not offered.
- "Text size" of Windows multiplies our own size, up to the largest one we have (1.3). Beyond that panels would no longer fit on a small screen.
- No button for Task View and no "show on all desktops": Win+Tab goes on working, and there is no documented way for the second.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. ButterSmooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when ButterSmooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

An icon also hears when the pointer rests on it (`NIN_POPUPOPEN`) and leaves (`NIN_POPUPCLOSE`), if it is of version 4. Without `NIF_SHOWTIP` it then shows a card of its own, and our words
stay away. Every way of closing our own words says that the pointer has left, so no card stays behind.

What was running before ButterSmooth has sent its icon to Explorer already. Everybody is asked at the start, then those without an icon after 3, 12 and 40
seconds, and again whenever Explorer's window was in front of ours for a moment. That includes windows that only take messages, which no broadcast reaches. No
window is asked more than five times, so all of this comes to an end. After an update nobody is asked: the copy before hands its icons over. A change to an icon
we never heard of, which Explorer accepts, brings the icon too if it says enough.
A program that crashes leaves its icons. Windows tells when its process ends (`tray/ends.rs`), and nobody looks through all icons for that. If only the window of an icon goes, a new icon or the timer of
`explorer.rs` has it found.

The number on the button of a chat program comes another way. `ITaskbarList` asks the first `Shell_TrayWnd` for the window that keeps the list of
tasks, in the property `TaskbandHWND`, and sends its requests there. Ours names a window of our own, which keeps the small picture of
`SetOverlayIcon` and passes every request on to Explorer's. A program asks for that window once and holds on to it until it is gone. So one that
was running before ButterSmooth started may go on talking to Explorer directly, and shows its badge here after its own next start. When
ButterSmooth ends, programs find Explorer's by themselves, and ours again with the next change of their badge.

How far a copy or a download is comes the same way: `SetProgressValue` and `SetProgressState` arrive as `WM_USER + 64` (the window, and 0 to
0xfffe) and `WM_USER + 65` (the window, and a `TBPFLAG`). Neither is documented; `cargo run -p smooth-platform --example progress` shows them on a
desktop nobody sees, tried on build 26300. Every one is passed on, and what looks odd is only not heard here. `core/progress.rs` decides: of several
windows of an app the worst state counts and the smallest number, a window that is gone takes its progress along, also when its program died
half way (looked at every two seconds), and a line that was full and then ends has ended well. Some programs report a hundred times a second. The thread of the
tray tells the interface four times a second at most, and `App::progress` paints nothing for it: the dot under the icon grows into a line as wide
as the icon, and `compose/progress.rs` moves a few numbers from which the compositor works out everything else. States differ in their shape and not
only in their colour: a whole line while it runs, two halves when it is paused, a stroke and a point for an error, a light that passes along when nobody
knows how long it takes. At the end the line is full for a moment and draws together into the dot. A copy that was already running when ButterSmooth
started talks to Explorer and is not seen. `reel::far::how_far_apps_are` films it, `bench::what_progress_costs` measures it.

## What apps offer in their menus

The menu of an app also has the tasks and files that Windows shows there (jump lists). Windows keeps them in two folders under
`%APPDATA%\Microsoft\Windows\Recent`, each file named after a CRC of the id of its program: `CustomDestinations` has what a program has registered,
`AutomaticDestinations` what was opened with it. `core/jump.rs` reads both, and takes nothing in them for granted: every length is checked, a file has at most 8 MB,
and a damaged one is an empty list. They are never written to. They are read when a menu opens, on a thread of their own; the menu does not wait, and
what is found joins it on the side away from the bar, so that no line moves under the pointer. There are at most six files, which make way first on
a small screen, and eight tasks. Files need both "recent files" in our search settings and the one of Windows. What lies on another computer is neither looked for nor asked for its icon before
somebody clicks it. A task is started with the target, folder and arguments of its shortcut, each handed over by itself and not as a line for a shell, and a file with the program in whose menu it was
if that one can open it. `SMOOTH_JUMPS` names another folder to read, for tests. `cargo run -p smooth-platform --example jumps` reads those of this computer and prints
nothing but how many there are.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, the history the Claude app keeps of its percentages (without when they start over; that is taken from another reading if one knows), and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

One subscription can be signed in to in several places, and each of them is an account. `usage::subscriptions` shows it once, with all its names:
the same limits of the same service, used just as far and back at the same moment. The first difference parts them again. Accounts nobody has used
yet all look the same, so they are never put together. Names such as "Go weekly" are taken apart where they are read (`usage::tier`): "Go" is the
plan, and how long a limit lasts says the rest.

The panel (`views/limits.rs`) answers one question at a glance: how much is left before something stops you. Each subscription has one line with the
mark in a ring, as on the bar, and one number, that of `Plan::tight`, the limit that stops it first. What else there is unfolds under it, like in the
settings; where there is nothing else, nothing can be unfolded. `core/usage.rs` decides the `Standing` of an account, and nothing else does: *low*
comes first, then *fine*, *out* and *unknown*, without headings, because the number says it. Low is 80% used, or a pace at which it runs out at least
an eighth of its time too early once half of it is gone; a busy first hour proves nothing. Only a limit with little left is larger.

Rings and bars are in the colour of the words. The accent with less of its light turns to olive on a dark ground, and a tinted card to brown, so
there is neither. Orange and red are for warnings only, on the bar as well (`bar::tone`), and never alone: the number and a sentence say it too.
Judge colours in here over a wall that is nearly black (`wall=`), not over the one of the demo. `limits-real` is the case to try first.

How old numbers are is said once, at the foot, for all that were written down together, and only after half an hour. Such numbers make no claims about
pace. ButterSmooth reads the files of T3 Code every minute while the widget is on the bar, and when the panel opens. T3 Code itself renews them when
somebody uses it or looks at its limits, so they can be older than that.

The marks of the services are in `crates/shell/res/makers`, with their sources and licences, and `marks.rs` knows their names. Outlines are read from
the files as they are (`shapes/path.rs`). A service without a trustworthy mark gets the icon of its program or a neutral sign. Nothing is made up.

The bars are plates (`Ui::meter`). How wide they are has a spring of its own, `Motion::pour`: they fill once when they are unfolded and take longer than
`Manner::all` on purpose, because one is to follow them. A limit that has come back lights up once (`Motion::gleam`) and says so for a quarter of an
hour. An account counts as being used for ten minutes after its numbers have gone up. Countdowns are `live`: they go on without anything stirring.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`. Everything is read from there: it is opened read-only, with the SQLite that comes with Windows, and only when its size or time, or that
of its write-ahead log, has changed (`core/looks.rs`), or once a minute for those that run out. That is looked at every 1.5 seconds. Windows can tell of changes in
a folder instead, but not before the writer has everything put on the disk, which was tried: a notification could be a minute late.

Asking Windows for the list has it write all of it anew, 280 MB each time with 30 notifications, which a program that looks for changes takes for one: some lost
gigabytes to that. So it is only done when reading has not worked for a minute. Whatever is written from then on until five seconds of quiet is the doing of the
question, however slow the disk, and leads to no other. If others go on writing, and there was nothing new in the answer, the time between two questions
doubles, up to an hour. The tests in `looks.rs` let a day go by with all of this. Then the icon of the app is shown instead of the picture.

The same text can say where a click leads. An address that anybody can open is opened. What only the sender understands (`launch`) is handed to the sender
word for word, by the way Windows itself takes (`platform/answer.rs`): the class the app has registered for clicks on its notifications,
`INotificationActivationCallback`, found under `AppUserModelId` in the registry, in its shortcut or in its package. COM starts the app if need be, by what the app has
registered, and never by anything the message says. On a thread of its own, with six seconds of patience; if nobody answers, the app comes forward as before.
A message never puts a window away, as a click on the icon does.

- **Who cannot be told**: apps from the Store without such a class, since only Windows can give them the activation of a toast, and what is left
  (`ActivateApplication` with arguments) reaches a UWP app as another kind of start and a full-trust one as a command line; and programs that only listen
  inside their own process, as many made with Electron do. They come forward. On the computer this was written on, 46 of 79 ordinary senders have the class, but
  only 2 of 107 installed packages.
- **No buttons and no replies.** They would take the same way and end at the same border, which is where most chats are. Nobody says whether an answer has arrived, so one could be
  lost without a trace. A click that opens the app does no harm in that case, a lost reply does.

**Once and not twice.** Windows shows its own beside ours. It has no documented way to stop that for somebody else's apps: `ShowBanner` in the registry is
nobody's promise, and `ToastEnabled` or a policy lose the notifications altogether. "Do not disturb" of Windows does the right thing, as they still go to its notification
centre and we read them there. But it can only be read by a program (`NotificationMode`, from 22H2), not set. So the first opening and the settings say so and open the page of
Windows, nothing is changed by us, and nothing has to be given back when ButterSmooth ends or crashes.

- `alerts.follow_windows` is on: when Windows is quiet, so are we, and the bell counts. "Each notification only once" switches it off, since Windows is then meant to keep only its own to itself.
- The mode is asked (about 1 ms) when something new comes, when Windows tells of a change, and once a minute; each second only while the page that waits for it is open.

**The list** (`shell/notes.rs`, `views/notes.rs`). Two or more of one app stand together under its name, three of them at first; an app with one looks as it always did.
Muting is by app: nothing of it is shown beside the clock or counted, but all of it is still in the list. The way back stands at the foot of the panel, beside the clock and under Ctrl+Z, and later in the settings.

**While the PC is locked** (`shell/missed.rs`) nothing of a program is put beside the clock; only the numbers of what would have been are kept. About a second after unlocking,
once the bar can be seen, one is shown as always and several as one line that opens the list. What has left the list by then, was seen in it or is of a muted app does not count; in a quiet time,
a game or full screen nothing is said, then or later. A login code keeps its own rules and is never counted. A bar that starts behind the
lock screen asks Windows once whether it is there (`win::locked_now`).

The menu of one opens with a right click, the menu key or Shift+F10; Delete dismisses.

`cargo run -p smooth-platform --example sending` sends one from a sender of its own, clicks it and cleans up. `--example resting` measures what reading costs while nothing comes.
`SMOOTH_HOME=<folder> cargo test -p smooth-shell notes_live:: -- --ignored` goes through all of it on a desktop of its own, and `SMOOTH_FILM=<folder>` films it.
`--render` knows `notes-apps`, `-apart`, `-whole`, `-mute`, `menu-note`, `welcome3-once`, `-twice`, `settings-alerts-once` and `-twice`.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so ButterSmooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

**Our own** (`shell/install.rs`). A program that runs cannot delete itself. The usual way out is a line for `cmd.exe` that waits and deletes, and that looks for its tools in the current folder
first and reads percent signs in a path as its own. A running file may be renamed, though: it moves itself to the temporary folder, and Windows clears that away.

**With nobody there** (`--install --quiet`, `--uninstall --quiet`): that is how winget and Chocolatey call it, see `packaging`. Nothing is asked or shown, and what went wrong is on the error output and in the
exit code. No bar comes up that was not there. One that runs from the installed file is followed by the new one: its file gets another name, as in an update (`update::place`), because a browser with our
extension or the guard may hold it as well. The new bar gets nothing of the installer's output, or Chocolatey would wait until somebody quits the bar. Removing keeps the data unless `--with-data` is there too.
`QuietUninstallString` in the registry says all that to winget.

## The name, the butter and the colours

`core::NAME` is the name for people and for Windows alike: the file, the data folder, the registry, the keys in the Credential Manager, the windows, pipes and locks, and the answer to
`--version`. Until 0.1.0 all of that but the first was still called Smooth, like the program this one was made from, so the two could not be told apart in Task Manager and shared their settings.

Left as they were, because nobody sees them and a change would cost something: the names of the crates and of the variables for developers (`SMOOTH_HOME` and so on), the name browsers know us by
(`core::tube::HOST`), which every extension asks for that is already added, the word that locks the conversations with an assistant (`platform/chat.rs`), the mark at the head of `bar.bin`, and
the name the settings have in the order of the bar. `crates/core/tests/name.rs` holds the list for the name in between and fails for any other place. The apps somebody has made at Spotify or Discord
are known by their Client ID, so what they are called there does not matter.

### Coming from before 0.1.0

**The data are copied, never moved** (`platform/before.rs`). Whoever wants to go back finds the old folder as it was. All of it is made ready in `ButterSmooth.moving`, compared byte by byte, and gets
its name in one step. `update.json` is written last and says that all is there, so whatever interrupts it, the next start begins again. The copy that runs waits only 15 s after it has written
everything down, so most is copied before it is asked, and afterwards only what is different. If something cannot be copied, this program says so and ends, and the one before goes on: to start without
the settings would look like having lost them. The keys are copied before the folder gets its name, for the same reason.

**The two speak to each other in the old words.** Windows of a copy, its messages, its lock and its guard are known to `before.rs` by their old names, and whoever talks to one of them looks at its class first.
The guard of the version before stays when the program goes, as ever, with the names it has, so `keeper.rs` and `taskbar.rs` use those until the next start of Windows. Both locks are held, so a copy of
before and one of today are never there at once.

**The program this was made from has the very same names.** So nothing outside our own folder is changed before the file it leads to has the address of our repository inside
(`before::ours`): not its entry for the start with Windows, its shortcut, its place in Installed apps, nor its file (`shell/moving.rs`). If it runs when ButterSmooth is opened, its settings come up and
ButterSmooth steps back; only `--take-over` and Install take its place.

**A version of ours that was installed** is followed there: the file that was opened puts itself into `Programs\ButterSmooth` and goes on from there. The old file is still held by its guard, so it is deleted
at the first start after that has gone.

**The numbers began anew**, and 0.1.0 is less than 0.7.0. `Memory::anew` says that the ones in `update.json` are ours; without it all of them are dropped (`Memory::renumbered`), or no version of ours would be
new or offered for a long time.

`shell/logo.rs` draws the butter: a closed block, half of it still in its checked paper, with a torn white edge between the two. It is the same drawing on the
bar, in the icon of the program, and wherever the program speaks of itself; where there is nothing to show it lies on its dish. Never in lists or beside text.
Each size is a drawing of its own (`res/pixel`, made by `docs/identity/src/block.mjs`; `node build.mjs` there also writes the icon), and one of its pixels is
always a whole number of pixels on the screen (`Painter::pixels`).

On the bar it has its colours too, is as large as the icons of apps and stands on their line. While Start opens and closes it does one of five things
(`search.button`, by default it melts), or another one each time; then the closing is always the one that belongs to the opening. The icon of an app rises
under the pointer, this one answers with a picture of its own way, and by chance only with its paper, as it does not tell what comes. Held down it is the first
picture of what it is about to do. Its pixels are never squeezed.

`core/butter.rs` draws all of it: a pose is a few numbers (how far the paper is torn, how thick the slice is, how far the drips are down), and every picture is
painted from them on the grid of its own size, so there are no pictures in the program and every size is on whole pixels. What sticks out of the square of the
icon is given a `Reach`, and a pose that needs more gives up as much as it takes: `surface::air` says how far it is to the edge of the screen and to the next
icon, with both as large as they get under the pointer. `compose/flip.rs` shows them: all pictures lie side by side on one sheet behind a window, and one
key frame animation jumps from one to the next. So the compositor turns the pages, nothing here has a timer, and a new way through the book replaces the old
one: however often Start is opened, nothing queues. `shell/block.rs` knows which picture is seen right now, and halfway goes on from the one that looks most
like it. The speed in the settings counts, the calm character does not: somebody has chosen this. Without animations it is open or closed at once.

In the settings each way has a tile, with the block as one knows that way by. It moves when it is pointed at, has the keyboard or is chosen, once. The tiles are
declared like the buttons that hide (`Out::tiles`) and lie on the list as visuals of their own.

`film::start_mark` compares every picture it takes with the ones there are, at every scale, in the dock and in islands: they have to be equal and in their order,
halfway and in a hurry too, and nothing beside the button may change. `film::start_grown` shows it under the magnifier, `film::start_tiles` watches the
settings, and `film::start_shown` leaves what `docs/identity/start-motion/built.mjs` makes films of.

The small bar above the settings of the bar is the bar itself, painted by its own code and made smaller (`views/small.rs`), so it cannot show anything else.

In butter the accent is `butter` unless somebody chooses `wallpaper`, `windows` or a colour. An empty accent is what files said before that, and becomes butter. Butter
brings a warm black and a warm white along; other accents colour the glass themselves. On light glass it turns to ochre, except on the button that goes on
(`Palette::primary`). Warnings are orange, so they are never taken for butter; `shapes/color.rs` tests all of that.

In the settings, rows right below each other share one card (`List::slot`): the page is laid out once without painting to know how high each card is.

## Themes

The themes are inspired by the work of [@ffddxx15931](https://x.com/ffddxx15931) on X.

A theme is data (`core/theme.rs`): all colours of its dark and its light side, which side it is made for, the kind and strength of its glass, how much rounder
its panels are, and which layout of the control centre suits it. Butter is the one without colours of its own: it still comes from `Palette::new`, so whoever
updates sees not one pixel change. A test holds every theme to the same contrast, also with every accent somebody may put on top.

**Roles, not the accent.** What is chosen, how full something is, a tile that is on and its sign are roles of `Palette` (`chosen`, `level`, `lit`, `badge`). In
butter all of them are the accent, in Graphite they are white and only the signs are blue. So a view never asks for the accent because it wants to say
“chosen”, and never types a colour: `colours_come_from_the_theme` reads the sources and fails. What has a colour of its own, such as a cover, says `typed`.

**The rows below the gallery change the worn theme, and only that one.** What somebody set stays with the theme (`Look::kept`) and is there again when they
come back to it, so looking around costs nothing. A theme that is as it came leaves nothing in the file. The layout of the control centre is one of these rows. Butter
has the tiles, and a file that says nothing about it gets them.

**Changing the colours.** Every page is painted again anyway, so the question is only how the old one goes. Two pictures that fade over each other are both half
gone in the middle: letters get thin and what lies behind shines through. `compose/melt.rs` adds them up instead, `old × (1−t) + new × t`, in one effect whose two
sources are the living pages: every pixel goes straight from its old colour to its new one, all equally far at any moment (`turning::` measures it: between two dark ones they are less
than one percent apart). Glass has its colours in brushes and only animates those. All surfaces are painted first and set out together. The effect is taken away
afterwards. While one change is on its way the next one waits for it, and only the last wish counts.
If the theme brings another layout, an open control centre has other things in other places. Added up they would be words on words, so there the old page goes before
the new one comes, both on the edge that rests, while the glass takes on its new size (`turning::layouts`). Inside an effect the compositor draws the edges of its own shapes
in steps, so gauges and bars that are shapes are painted for that moment (`Dials::hold`).

**The gallery** (`shell/gallery.rs`) shows the real control centre and a piece of the real bar, painted small by their own code. All that moves in it hangs on one number in
a property set: slides, their light, the name, the arrows, the light on the dots. A finger, a wheel, a key and a spring only send that number somewhere. A slide is painted
when it is about to be seen, and again only if its theme looks different. During a change of colours the old page and the new one both show the gallery, so they share
pictures and number, and it glides through as if nothing happened. The name is gone before the next one comes, because two words on top of each other cannot be read.
A touchpad goes on sending after the fingers have left it, so one swipe is one theme however long it is.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. ButterSmooth looks for a new version 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

**The packet** (`shell/packet.rs`, pictures in `core/butter.rs`) stands at the end of the bar while there is something to say about a version. `Update::sign` is all of what it
can be: on offer, on its way (its paper goes back as far as the download has come), waiting, about to change, or the bare block of a version that is new here. `shell/newer.rs`
leads from one to the next. One click fetches it, a second one gives it up. If something is full screen or the computer is locked when it is there, it waits for another click. A call
is no reason to: we only listen to Discord's window, and it does not notice that we start anew.

The green dot at its corner means that there is something to fetch. It is drawn into the pictures of the packet (`packet::dotted`), with a pixel of air around it, comes a moment after
the packet, catches the light of a sign, and runs empty while the paper goes back: with the last of it, it is gone. Its green is a yellowish one (`logo.rs`), so nobody takes it for the
one of a call or of who is there. News have none.

What the bar says of the packet is one tip, `What::Packet`, from the first word to the last. It reads `Update` when it is painted, has room from the beginning for all it says until the
bar restarts, and only its words and the figure change. A tip whose text is its name (`What::Tip`) would be another tip with every step; if only figures differ it stays too (`views::flows`).

When it makes itself noticed is in `core/packet.rs`: a light runs over it and it jumps by two pixels, when it comes, after 20 s, 2 min, 10 min, and then every half hour, each time
less. Twice it says something (`compose/talk.rs`): dots first, then a few words. Never once somebody has pointed at it, only on the main screen, and the settings can switch the words off. It
waits while a panel or a menu is open, something is full screen or presented, the computer is locked, somebody is focused or the battery is being saved, and comes just after that
(`packet_is_free`, looked at after whatever happens). All of it is silent, so a call or an open microphone holds nothing back. In between there is one timer and no picture is painted.
Whoever adds something to say keeps it true, below twenty letters and without any pressure. What it offers is its label for screen readers too, so the words of a click must
not change while the finger is down.

Once the next version stands, the block lands and a line of butter runs along the bar (`Overlay::butter`), 1 s on a bar of the usual width and up to 1.8 s on one as
wide as a large screen, where it is longer too (`talk::Line::drawn_out`), and then it says so. It sets out only once the process of the copy before is really gone and the bar has lain still for `STILL`: during a
hand-over nobody can tell one movement from another. A dock at the edge of the screen has a ground that is larger than the screen, so the line runs where the screen ends and not where the ground does. That is once for every step
forward, whatever lies between the two versions (`Memory::begin`), and never for a step back, the same number or a build without one. It is the answer to a click, so
only what hides it holds it back, and then it waits for up to ten minutes. With animations off or on battery saver the block just stands there. `start.log` says that it passes, or why not. The
block stays for a day at most.

The ground takes the light of the butter (`Overlay::light_up`, `talk::Light`). On a bar at the edge of the screen a soft light goes along with the tip of the line, on the same
animation, so both are one gesture; what floats gives one beat of 800 ms instead, which spreads from the block as it lands, and islands follow one after the other as the line gets
to them. It lies inside the glass, between what that is made of and what is on it (`Glass::lit`): so its outline cuts it off at every size, texts stay as sharp as they are, and a
bar that joins the edge meanwhile takes it along. It is a gradient the compositor works out, no picture, and is gone once it is over. On light glass white would not be seen, so there it is a deeper yellow.

**The notes** (`core/paper.rs` reads them, `views/update.rs` lays them out, `shell/showcase.rs` shows the scenes) come from `CHANGELOG.md`: from the release before an update, from the
program's own copy after it, so nobody is asked for them again. Whoever left out versions sees all of them, the newest first, and of the older ones only what mattered most. French is
folded away in the same text; without it there is English. What comes from the network is only ever text: a scene is a word, and a word the program does not know leaves plain text.

A scene is the real panel with made-up things on it, 0.82 times as large at most. It has a `State` of its own (`made`), so nothing in it can be mistaken for what is going on here, and nothing in
it can be clicked. There is only ever one, besides the one that fades out. What moves in it by itself is done in steps by `Tick::Perform`, which ends with the panel. The compositor fills the line beside
the list, and after 6.2 s the next scene comes, up to the last page, which is only to be read. The first touch, key or pointer on the panel ends that for good, and with animations off it never begins.
The scene of the screens (`views/desk.rs`) is the drawing from the settings with the wallpaper of whoever looks: the bars on the side screens lose one widget after the other.
A single novelty has no list: its words are there instead. Notes without scenes, and screens with less than 780 by 350 units above the bar, have one column.
`ButterSmooth --render showcase-real-p0-offer out.png fr` paints a page without a window, `reel::news::the_showcase` films it.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `ButterSmooth.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `ButterSmooth.new.exe`, and has to answer `--version` with `ButterSmooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `ButterSmooth.old.exe`, the new one to `ButterSmooth.exe`. A computer that goes off between two renames would have no program, so there are none (`platform/swap.rs`): the old
   file gets its second name first, and the new one then takes its place in one step.
3. `ButterSmooth.old.exe --handover` starts the new one, which takes over from the running copy (see [From one copy to the next](#from-one-copy-to-the-next)), and watches it for
   20 seconds. If it does not get there, or ends badly, the names are changed back and `update.json` says so. The running copy has never ended then and reads that within a second, or the old version starts
   again. Either way it says what happened, and does not offer that version again by itself.
4. The new copy deletes `ButterSmooth.old.exe` once that is over.

The program that arrives must also have the address of this repository inside (`release::ours`), so that no other file published by mistake takes the place of this one.

To try all of this, a build with debug assertions asks `SMOOTH_UPDATES=http://127.0.0.1:…` instead of GitHub. `update/tests.rs` has such a server, and `examples/stand_in.rs` is
the program that is updated there; `newer/live.rs` does it with a real bar on a desktop of its own.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

GitHub answers “not found” for a repository that is not public. In that case ButterSmooth asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and ButterSmooth never sees a token.

Copies of different versions start each other, as guard, as helper and in an update. `--speaks=<n>` says in which wording (`platform/contract.rs`, which also has the rules for whoever changes one); without the number it is
the first. A strip that is described in a later wording than a copy knows is not placed at all: numbers taken for others would move all windows, and without the strip only its room is missing.

### What lies next to the program

People start it from the folder where the browser puts everything, and Windows looks for libraries and programs next to a program first. So the libraries come from Windows alone:
`shell/build.rs` says so for those needed at the start, `main` for those that are loaded later, and `tools/exe.mjs` looks at every finished file. Programs of Windows are started by
their whole path (`util::of_windows`), and `gh` only from the `PATH` (`util::on_path`).

The file GitHub builds is some 3.5 MB larger than one from the toolchain of LLVM. With Microsoft's, every piece of tidying up after a panic is a function of its own: 23,000 of them, 2.7 MB. Only
`panic = "abort"` would save that, and then nothing could give the taskbar back after a panic.

## As a package from the Microsoft Store

One program for both ways. `package::inside()` asks Windows once, and a view asks `st.packaged`. Outside of a package none of what follows exists, not even a thread. What is different and why is in
`tools/store/README.md`.

- **The first question** (`core/asking.rs` decides, `shell/asking.rs` does it). The whole bar is there, unseen, before the card comes, so a yes leads straight into the very first opening. `Which`, the
  question beside a version that runs, is asked by a copy that is only tried out: it takes no key and has no guard. *Not now* and Escape change nothing.
- **Two versions.** A package holds the lock of the other version as well as its own, and answers for its window. So a version that knows nothing of packages finds "itself" running and ends. There is
  never a moment with two bars that both hide the taskbar.
- **Its folder** lies beside `LocalCache\Local` and not in it. A package that says a name in `%LOCALAPPDATA%` finds its own copy there first, so with our data in it the settings of the other version could
  not be read any more as soon as we had some.
- **Who hears of the bar.** `Overlay::heard`: a screen reader finds no bar as long as nobody sees one, neither behind the question nor behind the butter of the very first opening.
- **The end** (`platform/leaving.rs`). An event with a name tells all processes of a data folder, and a lock has the taskbar given back once. The guard has a window of the desktop only to be asked by
  Windows: one for messages alone hears nothing. On a stage it takes 20 to 30 ms until the taskbar is back and about 100 until nobody is left.
- **What cannot be there is off** (`asking::fit`), whatever settings were brought over.

`SMOOTH_HOME=<new folder> cargo test -p smooth-shell asking:: -- --ignored --nocapture --test-threads=1` goes through the questions and has two versions and their guards meet on a stage. It needs
`SMOOTH_EXE=<a debug build>`, and each test wants a process of its own. The views are `asked-may`, `asked-may-offers`, `asked-which`, `asked-which-offers`, and `store-<any view>`.

## Reporting a bug

The program writes the report, somebody reads it, and their own browser opens the page of GitHub with the form filled in. So there is no key in the program that
could be taken out of it, no server, and nothing that is sent behind anybody's back. `core/report.rs` decides what is in it, `platform/report.rs` asks Windows,
`shell/report.rs` and `views/report.rs` are the page.

- **A list, not a filter.** `Facts` has all there is. Whatever is a text in it has to consist of words that are known there: parts of names of processors and graphics
  cards, a theme of ours, a place in our source. What nobody has thought of is therefore left out and not let through. `start.log` is never read for it, as it has names of programs.
- What was got over is noted with `report::slip`: one of our own sentences and a number. The type has no room for more.
- The message of a panic can hold anything, such as the text that was being cut or the path that was not found. Only its kind is told, and its place without
  the folder it was built in. A release has no names of functions in its trace, but the place is always there.
- The address stays under 2000 characters. GitHub answers 414 to what is too long and does not say how long that is, Windows hands on some 2080, and whoever is not signed in is sent round with
  all of it packed into another address. What does not fit is copied, and the page says so before the click.
- `.github/ISSUE_TEMPLATE/bug.yml` has the names of the fields; a test compares them. GitHub knows the form only from the main branch.

**After a crash.** The hook writes `crash.txt` for every panic, also of a thread the program does without. Only an `ended:` in its last line makes it the end of
the program: `main` adds it, or the guard, which also notes when Windows ended it. Twenty seconds after the next start it is asked about in the place of the music, once and
never again for the same place in the same version (`report.json`), which is written down before the question comes. Nobody is asked in a game, over a film, or when they are away.
A broken heap or a bad address is no panic. `platform/fall.rs` writes down the places the thread was in, as `ntdll.dll+0x1a2b`: a file of Windows or the program itself by its name, any
other as `other`, and nothing out of the memory. It asks for no memory and for no lock, as another thread may hold them and never let go.

## Files

In `%LOCALAPPDATA%\ButterSmooth` (or the folder in `SMOOTH_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `todos.json`, `events.json`, `screen.json` | your data |
| `stash.bin` | the list of what was copied: encrypted for this account |
| `folders.json` | the folders in Start: names and which pins lie in them. The pins are in `config.toml` |
| `habits.json` | what was chosen in Start for what was typed: apps and settings only, at most 400 lines |
| `windows-settings.json` | the settings of Windows and their words. Windows takes seconds to list them, so they are read again only when its list or language changes |
| `stash` | the pictures that were copied, each with a small one for the list: encrypted for this account |
| `lent` | copies of them that another program was given by dragging, drawing or showing in the folder. They go after a day |
| `dictation` | the files for dictation, there only if somebody said yes to them; the settings can delete them. Never a sound and never a text |
| `emoji.json`, `emoji` | the emojis used last and the skin tone, and pictures of all of them, 4 MB for each scale of a screen. The folder can be deleted at any time |
| `resume.bin`, `spaces.bin` | what was open and where, and the workspaces: encrypted for this account |
| `chat` | the conversations with the assistants and their pictures: encrypted for this account; `models.json` says which models there were, `account` is the sign-in to ChatGPT |
| `helper` | there only if somebody fetched the program of OpenAI: that program, its home and its sign-in. Signing out deletes all of it |
| `lyrics` | the lyrics that were found, and which songs have none: 200 songs and 3 MB at most, gone when lyrics are switched off |
| `window.json` | where the settings were, and how large |
| `store.json` | only in the package: what was answered to its first question |
| `taskbar.txt`, `strips.txt` | there only while the taskbar is hidden |
| `bar.bin` | what the bar looked like, for the next start; can be deleted at any time |
| `start.log` | only if you make it: how long every start takes, and what happens to the room for the bar |
| `timer.json`, `awake.json` | there only during an update: the timer that was running, and how long the screen is still kept on |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.json` | the last plan limits Claude Code reported |
| `crash.txt` | the last panic, or where the program was when Windows ended it; a report of a bug takes its place and its kind from it, and only you can send that |
| `report.json` | which crashes you were already asked about |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

**What cannot be read is not replaced.** A file that is busy, on a disk that hiccups or in a folder that is being synced looks empty to a program that takes every error for "not there",
and the next save makes that true. So `core/store.rs` tells "there is none" from "I could not read it", and moves the second out of the way as `.bad` before anything is written in its place.
If it cannot be moved either, nothing is saved. A second broken one becomes `.2.bad`: the first may have been all there was, and this one only what was begun after it. The half written file has a name of its own each time: two threads, or the old and the new copy during an update, once wrote into the same one.
Leftovers of that kind go after a day (`store::sweep`).

**From `stash.json` to `stash.bin`** (`shell/sealed.rs`) in two steps, since a version that fails can put the old program back. First the sealed list is written, read again and
compared; only after three minutes of good running does the open one go. Until then an older version finds its own file. A list that this account cannot open is set aside and not
written over.

**The pictures of that list** (`shell/pictures.rs`) keep their name in it, so an older version still reads the list; the locked file lies beside that name. They go the same two steps:
locked, and the open one gone once the locked one was read again and is the same. Another program can only take a file by its path, so it is lent one. If it is changed there, as Paint does,
the change is taken in the next time the picture is needed.

**Locked by us, the key locked by Windows** (`platform/secret.rs`). `CryptProtectData` took 160 ms for a screenshot of 3.7 MB, which a drag would have waited for. It now locks only a key made
for that one file, and AES-256-GCM the rest: 2.5 ms. With the small picture beside it one is ready for the list in 2 ms, where the open file took 34 (`what_a_picture_costs`).

**A list that is broken says nothing about its files.** The pictures behind the time in Start are cleaned up by what the list does not name. While there is a `.bad` one beside it, nothing is.

**A key that could not be kept is still good.** OpenAI and Discord give a new key with every use and the old one ends. When the disk is full the new one is kept in memory and tried again
(`accounts::hold`), or a full disk would sign people out.

## What comes from outside

- **A line that has gone quiet ends** (`platform/web.rs`). A limit for each read is not enough: a server that sends a byte every few seconds held the thread for good. There is one for the whole answer
  too, and half a document is an error, not a short document.
- **Answers may come late** (`shell/jobs.rs`). Whoever asks for the weather of one town and then of another gets both answers, in any order. Each has the number of its question, and only the answer to the last one counts.
  A calendar that is not there today does not take away the copy of yesterday.
- **A file on another computer is not looked into** (`stash::is_far`). To open `\\host\share\x.png` for its preview, Windows signs in over there with a hash of the password, and a copied path or
  a notification would be enough to have it do that. Such files have the icon of their kind.
- **Old letters are read by Windows.** Mail in KOI8-R, GB18030, ISO-2022-JP and the like came out as noise. `core` has no tables for them and asks through `letter::READER`, which `platform` sets to the
  tables Windows has. A subject may be cut in the middle of a letter, so its pieces are put together before they are read.
  For GB18030 and ISO-2022-JP Windows loads a library while it holds its lock of all languages. The driver of a graphics card, being loaded, asks for the languages, and both wait for ever: seen with
  NVIDIA's, about once in six runs of the tests, and possible whenever such a mail comes as a graphics device is made. So we load the two before (`util::library_for`), and a test reads all pages under the lock.
- **A calendar may name a time zone and not describe it.** Then Windows is asked (`platform/zones.rs`): its registry knows only names of its own, but its `icu.dll` knows those of the world too, with every change of every clock.
  What even that does not know stays as it is written, and the entry says so. A guess would look like any other time.
- **What repeats** (`core/ics/rules.rs`) follows RFC 5545, down to hours, minutes, and weeks and days of the year; only seconds are left out. Weeks of the year belong to the year the week does, so
  its first may begin in December. "This and all following" moves each later one by as much as the one that was moved, and one that was moved by itself stays where it was put.
- **A server that is in trouble has not refused a password.** Only an answer that says so ends in the question for a new one; everything else is tried again.
- **A percent is a share of what stands before it.** `200+10%` is 220 in the search, as on every calculator, and `100+(10%)` is 100.1. `1.500` is fifteen hundred where Windows writes thousands that way.
- **Of a line without an end only the beginning is painted** (`Shared::reach`). Direct2D paints symbols of several colours also beyond the edge, some milliseconds each, and one title of a page with a thousand of them held up
  the bar for seconds. A title wider than 1500 does not go by either: all of it would have to be painted beforehand.
- **Whoever waits for a code during a pause of the line is not forgotten** (`platform/mail.rs`). The mailbox knows until when the code was expected, and asks every second once the line is back.
- `render/odd.rs` paints every view with names without an end, numbers that are none and times of another age.

## Trying things

- `ButterSmooth --try` starts beside the taskbar and takes no keys.
- `ButterSmooth --render <view> out.png [light] [pl] [scale=1.5] [wall=picture.jpg] [icons=22]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `day-folder` (also `card`, `name`, `onto`, `into`, `gap`, `offer`, after `many`; `day-plain-folder` in the plain Start), `search`, `clips`, `clips-pictures`, `secrets` (made-up passwords; also `at2`, `pointing`, `closer`, `seen`, `search`, `menu`), `clips-many` (also `picked`, `deleted`, `search`, `pictures`, `pointing`, `closer`, `at30`, `w960-h1600`), `clips-widget`, `emojis` (also `new`, `search`, `nothing`, `tone`; for `scale=1.5`), `centre` (Alt+Tab in the middle of the screen, also `centre-8`, `centre-8-at1`; `windows=<folder>` gives its windows pictures, from files such as `1 5 Title.png`), `switch` (also `switch-15` with that many windows, `islands`, `hidden`, `small`, `far`, `at7`), `shot`, `quick`, `awake-quick`, `awake-stay-quick`, `awake-bar`, `wifi`, `sound`, `level` (also `quiet`, `silent`), `dock-some-loud`, `dock-some-loads`, `menu-jumps` (also `top`), `trumpet-panel` (also `outputs`, `route`, `back`, `rest`, `save`, `taken`, `first`, `many`, `fifteen`, `full`, `one`, `same`, `long`, `ask`, `presets`, `quiet`, `silent`, `muted`, `starting`, `away`, `none`, joined with `-`), `trumpet-sound` (also `mixer`, `menu`, `output`, `silent`, `settings`, `search:mode`; and all of them as `trumpet-away-…` and `trumpet-none-…`), `weather`, `switcher`, `switcher-fast-25`, `settings-look`, `widget-ai`, `limits-usual` (also `critical`, `many`, `one`, `pace`, `out`, `stale`, `lost`, `long`, `renewed`, `loading`, `empty`), `widgets-limits.critical-ai.wide`, `windows-one`, `windows-three-0` (with the pointer on the first place), `windows-minimised`, `windows-odd`, `windows-many`, `clock-timer`, `clock-join`, `dock-timer-code`, `dock-small-message`, `centre-count`, `centre-timer-code`, `music-50`, `music-100-paused`, `music-100-dock`, `update`, `updating`, `settings-mail`, `mail`, `mail-address`, `mail-to-gmail`, `mail-orange-wrong`, `mail-google-connecting`, `mail-proton-2`, `mail-check`, `mail-inbox` (also `one`, `unread`, `trouble`, `undo`, `failed`, `empty`, `waiting`, `codes`, `taken`, `asking`, `silent`, `lost`, `widget`, `offer`), `mailbar` (also `compact`, `wide`, `islands`, `read`, `many`, `long`, `offline`, `refused`, `connecting`, `none`, `code`, `copied`, `watched`, and several of them), `mail-letter` (also `code`, `lies`, `loading`), `spotify-queue`, `spotify-search-loading`, `spotify-search-albums`, `spotify-search-recent-blank`, `spotify-album-discs`, `spotify-artist`, `spotify-list-closed`, `spotify-menu`, `spotify-queue-offline`, `connect-3`, `connect-denied`, `resume-offer` (also `many`, `crash`, `hint`, `words`, `back`, `opening`, `done`, `failed`, `stopped`), `spaces` (also `name`, `change`, `gone`, `empty`, `widget`, `search`), `widgets-music.wide-memory-film-second` (also `live`, `start`, `listed`)…
- The icons and wallpapers of Windows in what `--render` paints, and in the films of the clipboard and of how the bar comes, are stand-ins drawn by `shell/stand.rs`,
  so that the pictures can be shown to anybody. `real` has the true ones. With `layers` it is the other way round: there `made-up` asks for the stand-ins.
- `node docs/pictures.mjs <ButterSmooth.exe> <empty folder>` paints the pictures of the bar and of some panels in `docs/` again.
- `ButterSmooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `clock-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SMOOTH_FILM=<folder> cargo test -p smooth-shell film::film -- --ignored` takes pictures of panels opening and closing, as the compositor really moves
  them, in windows far off the desktop. `SMOOTH_FILM_ONLY=dock-bottom:memory` takes one set of them. `steps::limits` films the limits as they change. `film::playlists` points at playlists, pins one and uses the keyboard. Live pictures of windows do not show there.
- `SMOOTH_FILM=<folder> cargo test -p smooth-shell reel::the_next_song -- --exact --ignored --nocapture` films the bar itself, frame by frame from the
  compositor and without any window: `the_next_song`, `the_next_song_of_many`, `another_song_of_many` and `from_cover_to_cover` (the wide music), `buttons_beside_the_title` (its buttons; not a pixel of the title may change), `buttons_from_close_by` (pictures of them), `from_player_to_player` (songs and films, a second player, a stream), `a_long_title_passes`, `what_a_song_costs` (frames and processor), `apps_come_and_go`, `widgets_make_room`, and `shadows`
  over different grounds. It fails if something jumps, is cut, or comes to rest later than the rest. One test at a time, for these and for
  `film::film`: the compositor does not outlive the thread it began on. Pictures from `--render` do not show movement.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_arranging_costs -- --ignored --nocapture` runs the whole program on three pretended
  screens far off the desktop, carries, joins and resizes widgets with a mouse that reports a thousand times a second, and rests with and without
  music. It prints how long our thread worked at a time, what was painted and laid out, the processor used, and how many pictures would have been
  missed at 60 to 240 Hz. A minute; the middle of three runs.
- `nothing_grows`, `quiet_at_rest` and `another_device_is_not_seen` (`weight.rs`) watch over memory and rest, see
  [CONTRIBUTING](../CONTRIBUTING.md). They print private bytes, what our own code holds, graphics memory, handles, threads and surfaces after each round, and
  which threads wake up. `SMOOTH_ONLY=themes,start SMOOTH_ROUNDS=6` narrows down what leaves something behind.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_wide_music_answers -- --ignored` puts the pointer and a screen reader on the wide music in the whole program. No command gets to a real player.
- `SMOOTH_HOME=<new folder> SMOOTH_SHOTS=<folder> cargo test -p smooth-shell in_its_own_window -- --ignored` runs the whole program on a pretended screen
  far off the desktop, puts the window of the settings through everything, and takes pictures of it.
- `SMOOTH_FILM=<folder> cargo test -p smooth-shell the_bar_comes -- --ignored --nocapture` films how the bar comes and goes (`SMOOTH_FILM_ONLY=calm,exit` only
  those). `docs/entrance/pictures.mjs` makes moving pictures of them.
- `--render mail-boxes` has four mailboxes, also `-work` (one chosen), `-slow`, `-silent`, `-lost`, `-long`, `-letter`; `mail-naming` is their page in the settings, `mailbar-boxes` the bar.
- `--render mail-sorted` has mails of every sort, also `-one` or `-boxes` (how many mailboxes), `-promotions`, `-social`, `-updates`, `-spam`, `-unread`, `-undo`, `-empty`, `-asking`, `-lost`, `-code`, `-off`,
  `-letter`, `-always`, `-settings`. `steps::mail_of_one_sort` films the way from one to the next, and `sorting_in_the_whole_program` (in `post.rs`) goes through it with the played mailbox.
- `cargo run -p smooth-platform --example mailbox` is a mailbox that is only played, and `SMOOTH_REHEARSE_MAIL=<port>` sends every connection of a debug build there, without
  a password of anybody and without Credential Manager. `from_the_address_to_the_inbox` (in `post.rs`) goes the whole way with it, and `steps::mailbox` films it.
- `theme=<name>` after `--render` puts a theme on. `SMOOTH_FILM=<folder> cargo test -p smooth-shell turning:: -- --ignored --nocapture --test-threads=1` films
  the change from one to another and measures every pixel. `SMOOTH_HOME=<new folder> cargo test -p smooth-shell every_way_to_choose -- --ignored --nocapture` uses the gallery with
  mouse, wheel and keys in the whole program, on a desktop nobody sees, and says what it costs.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell chat::tests:: -- --ignored --nocapture --test-threads=1` has a conversation in the whole program with a pretended server, and measures
  what a very long answer costs. `SMOOTH_FILM=<folder> cargo test -p smooth-shell chat::film -- --ignored --nocapture --test-threads=1` films opening, streaming and changing.
  `chat-first`, `chat-new`, `chat-long`, `chat-streaming`, `chat-list`, `chat-choosing`, `chat-limit`, `chat-settings` … are its views for `--render`, and can be put together: `chat-long-list`.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell a_rough_day -- --ignored --nocapture` has all that can happen to a day happen in any order and without a pause, three times, and
  counts what is taken from Windows: a new Explorer, screens that go, a locked session, themes, languages, a game, all guests at once. `SMOOTH_SEED` gives another day.
  Handles grow by one for every few panels opened. That is Windows' own thread pool and its composition, and was so before there were themes.
- The films look for a cover by its colour, and an app seen through something that is carried over it can have the same one for a frame. So only what
  hangs together counts as one thing.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast nothing_holds_up -- --ignored --nocapture` opens every panel, turns every page and types, and holds each
  time the interface was busy against the pictures of a screen at 120 to 480 Hz. What glides goes on in the compositor whatever we do; this is about what begins.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_interface_asks_nobody -- --ignored --nocapture` opens every panel and fails if the interface asked another program. `SMOOTH_ASKS=1` before any
  debug build prints each such question once, with the place in our code. `the_store_hangs_and_the_panel_opens` has Credential Manager never answer.
- `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 SMOOTH_STAGE="2560x1440 1920x1080" cargo run -p smooth-platform --example at_rest -- <ButterSmooth.exe> 60` starts the program on a desktop nobody sees and says which of its threads
  begin to run how often while nothing happens. On the pretended screens there is no tray.
- A test with a clipboard needs a window station of its own, and one without a name is not: all of a session with the same rights share it. `tests/clipboard.rs` takes turns for that.
- `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast emoji_live -- --ignored --nocapture --test-threads 1` goes through the emojis with keys, mouse and wheel in
  the whole program, on a desktop nobody sees, and measures what they cost.
- `SMOOTH_HOME` is the data folder. Two copies with different folders can run at once. A test that has none gets one of its own (`util::data_dir`), and never that of
  the bar somebody uses.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

- `--render report` is the page for a bug (also `filled`, `crash`, `long`, `without`, `opened`, `copied`, joined with `-`), `resume-report` the question after a crash.
  `SMOOTH_HOME=<new folder> cargo test -p smooth-shell report::tests:: -- --ignored --nocapture` goes from a crash to the address in the whole program, on a desktop
  nobody sees. It only writes the address down: `App::browse` is what opens a page, and a test puts something else there.

## Left out on purpose

- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.

## Small tips

Eight gestures nobody would guess are told about in one quiet line, each at the moment it would have helped (`core::tips` has the table, the
rules and their tests, `shell/tips.rs` what is noticed and how the line looks). A tip is decided before its panel opens and is painted with it,
so nothing moves for it and Alt+Tab has it in the picture made while only Alt is down. Only the one about a download comes by itself.

- Twice in a life, three days apart, one a day, four hours after the welcome. Never again once the gesture was made, however it was made:
  `App::tip_known` is called by what is done, not by the key or the button that led there.
- Never in a game, over anything full screen, in a call, while somebody writes, or when they want to be left alone.
- Where neither of its two sentences has room there is no tip. It is never cut.
- `tips.json` has how often each was seen, what is known, and until when all are quiet. What was counted on the way is never written down.
