# The history of Smooth

ButterSmooth started as a fork of [Smooth](https://github.com/fursonek/smooth) by [fursonek](https://github.com/fursonek). These are the versions of Smooth that are in it, as they
were told at the time, with what we had added to them by 0.6.0. What ButterSmooth itself brings begins with 0.1.0, in [CHANGELOG.md](../CHANGELOG.md).

## 0.6.0

ButterSmooth now has everything from Smooth 0.6.0, the original program by fursonek, in its own look.

### New

- The Bluetooth page shows what is left in your mouse, headset, keyboard or controller: over Bluetooth, for those that tell Windows, and for Logitech on its own receiver and the Fractal Design Scape headset on its dongle. A word beside the clock says when one is nearly empty.
- "Dentist tomorrow 3pm" and timers are understood in sixteen languages, and in those of the keyboards you have installed.
- Search in Start forgives typing mistakes: "calcualtrice" finds the calculator. Programs that are only on the desktop are found too.
- Search finds every setting of Windows, by the words people use for it.
- What you often open comes first in the search. You can turn this off under Settings → Start and search.
- A button on the bar shows the desktop, and a second click brings your windows back. Turn on "Show desktop" under Settings → Bar.
- Win and Alt+Tab also work in full-screen games. They follow what you chose under Settings → Shortcuts.
- Win+N opens your notifications, Win+Ctrl+V the volume of each app, and Ctrl+Esc opens Start.
- The clipboard list has buttons to copy, keep and delete on the chosen row, and one that clears everything you did not keep.
- The limits of Claude can come from the Claude app, without Claude Code, and can be switched off. Choose it under Settings → AI limits.
- A click on the cover or the title in the panel of a player opens that player.
- Alt+Tab with previews shows a picture of minimised windows too.
- A volume gesture on the touchpad shows beside the clock, instead of the bubble of Windows.
- The list of Wi-Fi networks has a button to look again.
- Every download comes with a checksum and a proof that it was built from the public code.

### Better

- Login codes are not written to the disk, unless you keep one. Those that older versions kept there are removed.
- Notifications are read only while something shows them, and only when there are new ones.
- The bars of the player follow the music, also when it is quiet or plays on another output.
- Live wallpapers keep moving while a panel is open.
- Panels leave the disks and the power settings alone until something shows them, so they open faster.
- Search finds names without typing their accents, also those of files, and knows more kinds of web addresses.
- Chinese, Japanese and Korean text is drawn inside the field while you compose it.
- Removing ButterSmooth leaves nothing behind that it added elsewhere.
- The language no longer depends on your region. With Windows in English, ButterSmooth is in English.

### Fixed

- The Start menu of Windows should no longer open together with ours. That happened with games like Counter-Strike 2, on a busy PC, and
  next to PowerToys.
- Start opens only when Win was pressed alone, not after a longer shortcut.
- The bar stays while the menu of an icon in the background is open. Their menus open next to them, and a double click reaches them.
- Notifications of Windows make their sound again.
- ButterSmooth joins WPA3 and older WPA networks, and keeps a saved network when joining fails.
- The brightness of a laptop screen is right on battery, and quick settings notice the charger and waking up.
- Previews of windows come back after the graphics driver was reset.
- A window closed in Alt+Tab no longer leaves a gap, and a last row that is not full stands in the middle.
- "Draw on it" opens the picture in newer versions of the Snipping Tool.
- Space on a button no longer types a space into the search field as well.
- Cleared notifications stay cleared.
- The bar names only programs that really use the microphone.
- The limits of Codex come from the newest session of the account you use.
- Events that repeat once a quarter, every two weeks or on extra dates show on the right days.
- Login codes that look like a year are found, and telephone numbers are not taken for one.
- The calculator reads 5,000 as five thousand, and a price is no longer taken for a time.
- A copy of more than 500 files is kept whole.
- "Run as administrator" keeps what a shortcut hands to its program.
- Steam games are in Start once, not twice.

More than fifty people made Smooth 0.6.0. fursonek thanks, for the languages: AlexBrin, ltwpzhg3794-cmyk, NikolaJyun, giorno3247, nazunamoe,
networkchannel, pavelsiller, ardakrt, aquirozdev, DeadforKen, miguepaintball, VitorAf0nso, luh3o, recn1, 23xjzjdfqif123175,
Carpethuret and Taekominami. For everything else: 4i8, 9050nasser, AakashMutum, adityasinha-4real, akashsaladi,
benoitzelsmann, BlackSoul1337, CJKaufman, cremedebacuri, Danielxpj, daviddimi, demacrook, DizaDesire, dxrk666, fransobral,
GOLDSTEALTH, Hasher95, Incognito391, Istiak-ahamed, lemon079, lunar-me, mirpri, MMETehrani, Normolo, p4c1f1cu5, pyrosensei,
RevKM, rudycelekli, saltlake002, ssh-gaurav, uqruu8, vijaydotin, vladimirdeynichenko, VoolFI71, webtools-dotcom, X1nDi, Xiasts,
yrCodem, yuvrajsarvaiya505-lgtm, damian5602, melkor2193 and brnmadalena, and everyone who wrote down what went wrong. So do we.

## 0.5.0

### New

- The clock opens the centre: one calm sheet with what runs right now, your notifications, the week or the whole month, events and things to
  do. One line at its foot adds to it: "lunch 13:00", "timer 10 min" or "buy bread".
- What goes on stands beside the clock while it matters, in a small shape of its own: a login code, a message, a screenshot, a running
  timer, the next event, agents. Never more than two, and a number says how many notifications wait.
- The music has the middle of the bar for itself and opens nothing but music. It leaves with the last player, unless playlists are pinned to it.
- The AI limits show one line and one number for each account: what is left of the limit that stops you first, and when it renews. Click an account
  for all its limits. What runs out soon stands on top and says when. A subscription that you use in several places is listed once. Every service has
  its own logo, in the panel, on the bar and in the settings. Accounts that are signed out or do not answer say so. With only rings, the widget now
  has a compact size too.
- The Start button moves while Start opens, and pulls itself together when it closes: a different way each time. If you prefer one of the
  five, choose it under Settings → Start and search.
- What you copied is under Win+V, with a link to it in the centre. Files can be dropped on the clock to keep them.
- While another program records or shares the screen, the bar says that there is a message, but not from whom or what it says.
- Things to do belong to a day. What is left over waits under today until it is done.
- Arrange the bar like the home screen of a phone. Hold a widget, or right-click it and choose "Arrange widgets": drag widgets where you
  want them, remove them with the ×, bring them back with the +. "Done", Esc or a click elsewhere ends it.
- The clock and the icons for network, sound and battery are two widgets now. Move and size each as you like, or take the icons off the bar.
- Join widgets into one: while you arrange the bar, rest one on another until a frame shows what will become of it, and let go. Pull it out of the bar to
  separate it again. The menu of the right button and Settings → Bar do the same. Each part keeps its own click. Joined with the clock, Start stands beside
  the time and what is waiting, and a song beside two short lines with the time and the date.
- Widgets come in three sizes. Compact shows only the essential, wide shows more: the time left in a song, the full date with your next
  event, a graph of the memory, processor, disk or network. Where a screen is too narrow, widgets get smaller by themselves and grow
  back once there is room. The same choices are under Settings → Bar.
- Login codes that arrive by mail can be copied from the bar. Settings → Mail shows step by step how to connect Gmail, iCloud, Proton or
  another mailbox, opens the right pages, and says what to do if something goes wrong. Mail is off by default. Smooth leaves messages
  unread and keeps only the code. Gmail and iCloud use app passwords. Proton uses Proton Mail Bridge on this PC.
- Alt+Tab has a fast version, and it is what you get now: a plain list for the keyboard, without animations. A quick press goes straight
  to the previous window. Live previews and the Alt+Tab of Windows are a click away in Settings → Shortcuts.
- Rest the pointer on the music in the bar and it turns into its own controls: previous, pause, next, repeat and the position in the song.
  Nothing pops up.
- Lyrics, as they are sung. The music panel shows them large and moves from line to line with the song, and the music widget has the line that is sung.
  Click a line to go there, or scroll to read ahead. If they are off, move them earlier or later. They come from LRCLIB, a free service, so this is off
  until you switch it on, in the panel or under Settings → Music.
- With Spotify, a click on the cover opens what plays next, your playlists and a search, and saves the song to your Liked Songs. It needs
  Spotify Premium and an app of your own at Spotify, which is free: Settings → Music shows step by step how to make it. With any other
  player, the click brings that player to the front.
- The panels of the memory and processor islands have a small cross for each program. It closes all its windows, so the program can still
  ask whether to save. If it stays, you can force it to quit, which takes a second click. Windows itself, Smooth and what runs with more
  rights have no cross; point at them to see why.
- The wide music widget is new. On the left is what plays, with a timeline in the colour of the cover; now and then a soft light passes
  along it. A click there opens the panel. The timeline stays where it is when the buttons come out, and you can click or drag it.
  So do the title and the artist: only the sound wave steps aside for previous, play and next. Repeat is in the menu of the right button.
- With Spotify connected, the covers of the next three songs stand on the right of the wide widget. Point at one to read what it is, and go
  from one to the next: only the words that differ change. Click it to go there. Smooth asks Spotify for them once for each song, and only while they can be seen.
- Pin up to three playlists there instead of the next songs: with the pin that shows beside a playlist when you point at it, on its page, or
  with a right click on any playlist, found ones too. One click plays it. Which of the two you see is up to you: right-click the widget, or go to Settings → Bar.
- Videos have their own look in the bar: the picture keeps its wide shape, black bars around it are cut off, and title and channel get the room
  the next songs would take. The buttons are those the player can follow, such as 10 seconds back and on. Live streams say that they are live.
- When two players are open, say Spotify and YouTube, Smooth no longer jumps between them. What plays wins; a short pause, an advert or a preview
  takes nothing over. The other player is a small icon beside the wide music widget, and a click changes to it. All of them are in the menu of
  the right click, where one can also be chosen for good or the other one paused.
- The search for Spotify finds songs, albums, artists and playlists at once, with the best match on top. Albums, artists and playlists open
  inside the panel: play all of it, shuffle it, start at any song, add songs to the queue, save the album. The keyboard does all of it:
  arrows choose, Enter plays, Shift+Enter opens, Ctrl+Enter adds to the queue, Esc goes back to where you were. A right-click on a song
  leads to its album and artist. Your recent searches are there until Smooth closes, and are never saved.
- The Playlists tab has your whole library: all your playlists instead of the first twenty, your Liked Songs in front, and your saved albums. Type
  to find one. The arrows choose, Enter plays, Shift+Enter opens. Liked Songs can be pinned to the bar like a playlist; Spotify takes up to 100
  of them at a time from another program.
- Spotify does not tell other programs about every playlist it makes for you. Smooth says how many it left out. Paste the link of such a
  playlist, or add it while it plays: then it stays in the list, plays with a click and can be pinned.
- Connecting Spotify now also asks for playlists you make with others. Nobody has to connect again; the end of the list has a button for it.
- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Apps on each screen" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Open panels beside the bar" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Arranging the bar is fluid on every screen, up to 240 Hz: a widget stays under the pointer and the others make room without a hitch.
- Smooth is there almost at once: the whole bar with all its icons, on all screens, and windows make room for it a single time. Before, that took
  some seconds, and windows could grow and shrink six times.
- And it arrives calmly, one thing after the other. First the Windows taskbar goes. Under a maximised window the bar then is simply there, and its
  icons and widgets rise into their places one by one. On the free desktop the block of butter settles and the bar spreads out from it. You can use
  the bar from the first moment. When you close Smooth it goes the same way back. If animations are off in Windows, the bar is simply there.
- After an update or a crash neither the Windows taskbar nor the desktop shows for a moment: the bar stays where it is until the new one is there. A screen
  that you plug in has its bar sooner, and the other bars stay as they are.
- Maximised windows end above the bar on every screen. Smooth checks that itself now and puts it right, should Windows lose the room for the bar.
- Smooth uses less of the processor: about half as much while music plays, and much less while you type or scroll, or while programs
  keep changing their icons.
- Point at an app on the bar and the icon itself answers: it grows, or rises a little if you have switched that off. The disc behind it is gone.
  In Start, in lists and behind small buttons the light is a quiet tile with even corners. It glides to the next one and never jumps.
- When the song changes, title, cover and colours turn into the next at once while the bar finds its width, and all of it comes to rest
  together. In the wide widget the cover of the next song travels to its place and the others move up. Skipping through songs stays calm too.
- When an app opens or closes, its icon grows or shrinks in its place while the others, the widgets and the edges of the bar move as one.
  Nothing jumps any more, also when several close in a row or the pointer is on the bar.
- Shadows are much lighter and softer, follow the corners exactly and no longer leave a dark halo. The picture of a single window has no
  second frame around it, and the bar casts no shadow on the window above when it has joined the edge.
- The previews of windows are new. Each picture has the shape of its window, without bars beside it. The icon of the app is next to the
  title, a long title fades out, and the cross shows only when you point at a window. Minimized windows say so. From one app to the next the
  preview glides over and the pictures turn into each other.
- Corners are rounder where they should be and softer everywhere: they bend little by little, like on a phone, and what lies inside something
  fits into its corners. Pictures of windows end exactly at theirs.
- The settings are a window of their own. They stay open while you look something up in the browser, can be moved, resized, minimized and
  covered, and are on the bar and in Alt+Tab like any other app. They open again where you left them.
- The steps for connecting Spotify follow the form Spotify has now: which fields can stay empty, and that the address has to be added
  before you save.
- Panels close in one movement: they shrink towards their icon and fade, and nothing lies on the bar any more, neither then nor while they open.
- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Nothing pops any more when something changes in a panel or in the settings. From one step of a guide to the next, between tabs, pages and
  search results, only what the change is about moves, the rest fades softly from one to the other. It is quick, it never makes you wait,
  and typing is as direct as before. If Windows is set to show no animations, there are none here either.
- The settings are calmer. Another page is a soft change of light and nothing on it slides, the light behind the chosen page glides only to its
  neighbour, and a row that comes or goes has its room open or close. The chosen page has a quiet fill instead of a blue frame, headings line
  up with what is below them, and everything on the right of a row has one height.
- "Character" under Settings → Look says what it does. Springy: the bar and the panels swing a little. Calm: nothing swings, hops or flies, and
  pages in the panels only fade, too.
- The settings and the guides say much less. What is worth knowing but long, such as what goes online and when, opens under a quiet row right where it is.
- Every text in the program was read again and put into plain sentences: what a setting does, what a button does and what went wrong can be understood at
  the first reading. Some settings have clearer names, such as "Clock panel" and "Apps on each screen".
- Mailboxes, Spotify and other services in the settings have their own logos.
- Settings → Start and search shows what can be typed there. Click an example to try it.
- Changing a colour or a size in the settings no longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- Nothing lies behind the widgets of the bar any more, also while it touches the edge of the screen. Under the pointer and while their panel is open they
  all have the same quiet shape, which follows the corners of the bar.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- The music buttons on the bar also answer at the very edge of the screen and just beside them. A thin strip around them did nothing.
- Login codes are recognized by what is written around them, in mails and in notifications. Codes of letters only, with a hyphen or with
  each character in its own box are found, and postcodes, order numbers and promo codes are no longer taken for one.
- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Of two quick Alt+Tabs in a row the second one no longer gets lost.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the bar once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you yanexx01, W4L0KI, marotherwise, ardakrt, till-tus,
AetherLapse, usopp-sama, VitorAf0nso, desmonub, juminai, MihCWats, samu-el, Kukzze, yrCodem, uqruu8, arex6240,
Jnyananjan, dlndaii, n3vzery, electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you sakazux, sh-ayu, pyrosensei, pabloescobar-reborn,
sivasaiboggu and MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
