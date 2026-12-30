# YouTube Music with the extension

In French. Songs, artists and covers are made up. The film is from the compositor, at true speed with some thirty pictures a second.

| Picture | What it shows |
| --- | --- |
| [search](search.gif) | Typing, what was found, an album, a like, and shuffle |
| [queue-dark](queue-dark.png), [queue-light](queue-light.png) | The next songs. The song is liked; shuffle and repeat are on |
| [search-dark](search-dark.png), [search-light](search-light.png) | Songs, albums, artists and playlists |
| [playlists-dark](playlists-dark.png), [playlists-light](playlists-light.png) | Playlists and albums of one's own |
| [adding](adding.gif) | Adding the extension, from the row in the player to the search |
| [offer-dark](offer-dark.png), [offer-light](offer-light.png) | Without the extension: one row in the player, until somebody declines it |
| [open-dark](open-dark.png), [open-light](open-light.png) | First step: the page with the extensions |
| [drop-dark](drop-dark.png), [drop-light](drop-light.png) | Second step: developer mode, then the block |
| [help-dark](help-dark.png), [help-light](help-light.png) | The block was dropped, and nothing has come of it |
| [met-dark](met-dark.png), [met-light](met-light.png) | The extension has spoken up |
| [connected-dark](connected-dark.png), [connected-light](connected-light.png) | Connected, and the way to remove it |

![search](search.gif)

![adding](adding.gif)

## Setting it up

click *Add* in the player while YouTube Music plays, or *Install* under *Settings → Music and sound*. a card stays beside the browser and tells you what to do:

1. a new tab is open and the address is already copied: ctrl+v, enter.
2. switch on "Developer mode", then drag the block of butter from the card onto the page.

you don't have to reload the tab with YouTube Music. leave developer mode on, Chrome switches the extension off together with it. no mouse? "Need help?" has "Copy the path",
for "Load unpacked" on that page.

later versions load themselves. only 1.0.1 and older ones need the round arrow on the extensions page once more, and the settings tell you so. *Remove* in the settings takes away
the extension, the files and the entry in the registry.

## How it works

`page.js` runs in the page and uses what the page itself offers: its store for the queue, its own requests for search and lists, its own navigation to play.
`link.js` passes text from there to `worker.js`, which has the browser start `ButterSmooth.exe`. That process does nothing but pass messages to the running ButterSmooth.

- **What the player does** (from 1.2): `play` has the song, whether it plays, the place, the length and what can be done; `on`, `next`, `back` and `seek` go the other way. It is sent when something changes, never by the clock. So a video in another tab does not get in the way.
- **Permissions**: `music.youtube.com`, `nativeMessaging`, and `scripting`, which reaches the tabs that were open before the extension came and is limited to the same site. Nothing else. No cookies, no storage, no server, no code from elsewhere.
- **The pipe** can be opened only by the same Windows user, and both ends check it. The browser lets only our extension start the program, and the program checks that again.
- **What arrives is not trusted**: size, depth, lengths and types are limited (`crates/core/src/tube.rs`), covers come only from Google's picture hosts, and nothing is opened or run.
- **The registry** has one entry, `HKCU\Software\Google\Chrome\NativeMessagingHosts\app.bettersmooth.music`, written when it is switched on. Chrome reads that key; Helium and Edge have it in their program as well. For Brave it was not looked up.
- **When the site changes**, each part fails by itself: the panel says so, or shows less.

## What it costs

Measured in a headless Edge on the real site, signed out, two runs, with a debug build.

| | |
| --- | --- |
| Page, while a song plays | no difference to be seen: nothing is sent |
| Page, at a new song | 7 to 12 ms for everybody who listens to its store, ours among them; one message of 2 to 3 KB, 17 KB while the panel is open |
| 45 s with songs of 15 s | 7 messages about the queue, 7 about the player and 1 about the volume, 16 KB in all (11 KB before 1.2 had `play`) |
| Paused | no messages |
| The program between | 3 MB of its own, 16 ms of processor time in all |
| No tab with YouTube Music | the extension sleeps, the program between has ended, one thread of ButterSmooth waits |

## Trying it without touching a browser of one's own

    SMOOTH_HOME=<folder> TUBE_PAGE=made cargo test -p smooth-shell from_the_panel_to_the_page -- --ignored --nocapture
    SMOOTH_HOME=<folder> node extension/test/run.mjs <browser.exe> <ButterSmooth.exe> [real]

Both at once, with the same folder. The browser is headless, with a profile that is thrown away. `made` is `extension/test/page.html`, where somebody is
signed in, and a second page plays a video meanwhile; `real` is the public site, signed out; `old` is `made` with an extension from before 1.2, whose folder is in `EXTENSION` for `run.mjs`. Only the browser's look into the registry is left out.
Pictures: `ButterSmooth --render web-search out.png fr light`. Films: `steps::web_songs`, `steps::web_adding` and `steps::web_story`.

The way by hand, each with a profile that is thrown away and on a desktop nobody sees: `extension/test/drag.mjs` drops the folder onto the page with the
extensions as Windows does it, `extension/test/install.mjs` checks the open tab, loading itself again and removing itself.
