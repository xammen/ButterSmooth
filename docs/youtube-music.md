# The next songs, likes and playlists of YouTube Music

Windows tells ButterSmooth the song, artist, cover, position and the usual buttons, without anything to install. A browser passes on nothing about
the queue, likes, playlists, shuffle or repeat. This page compares the ways to get them. The first one is built: see [the extension](youtube-music-extension/README.md).

Ruled out from the start: the user's cookies or Google password (what the unofficial libraries for YouTube Music rely on), and any program that signs in in their name.

| | (a) A small extension of our own | (b) Reading the page as a screen reader does | (c) Google's official YouTube interface |
| --- | --- | --- | --- |
| **What you get** | Next songs, like, shuffle, repeat, and the playlists the page shows; a click on a next song plays it | The same in theory, but only what is unfolded on the page at that moment | Playlists, and liking a song. No queue, no shuffle |
| **To install** | One extension, one click in the browser's store; nothing for those who do not want it | Nothing | Nothing, but a Google sign-in in the browser, and a consent page |
| **How fragile** | Medium: it reads YouTube's page, which changes without notice. It can be repaired by an update of the extension alone | High: it depends on the page, its language, the browser, and on the tab being in front | Low: documented and versioned |
| **Privacy, security** | Good if kept small: allowed on `music.youtube.com` only, no access to cookies, talks to ButterSmooth and to no server | Poor fit: Windows gives access to every open page, not just this one | Clean, but ButterSmooth would keep a key to the whole YouTube account |
| **Effort** | Medium: the extension, a small bridge, store reviews, upkeep | Medium to build, high to keep working | Medium, plus Google's review of the program |

## (a) The extension

- Chrome on Windows only takes extensions from its store, or by hand in developer mode ([Chrome](https://developer.chrome.com/docs/extensions/mv2/external-extensions)). So it has to be published. That takes a [developer account with a one-time fee](https://developer.chrome.com/docs/webstore/register). Edge can install from the same store; Firefox needs its own signed version.
- It should reach ButterSmooth through [native messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging): the browser starts our program and speaks to it directly. ButterSmooth writes one entry in the user's own registry and names the one extension allowed. No open port, no administrator rights.
- A local port would be worse: any program could knock, and Chrome now [asks before pages reach the local machine](https://developer.chrome.com/blog/local-network-access).

## (b) Reading the page

Measured in Edge with an empty profile and a made-up page of 1,500 rows, one run:

| | Processor time of the browser |
| --- | --- |
| Not touched | 25–32 ms a second |
| After only its tab names were read | 67–87 ms a second |
| After the page was read once | 99 ms a second |

One full reading went through 7,548 elements and took 1.6 to 1.8 seconds. The queue would need that again at every change. Chromium itself keeps this [off until something asks for it](https://chromium.org/developers/design-documents/accessibility), for the sake of speed. The figures are rough, but the direction is clear: it costs the browser most, for the least reliable result.

ButterSmooth does read the tab *names* once, when you click "Open YouTube Music" and the tab is behind others. It never does so in the background.

## (c) What else there is

- **Google's interface** ([YouTube Data API](https://developers.google.com/youtube/v3)) is the best of the rest, and complements (a). Reading a page of a playlist costs 1 of [10,000 units a day](https://developers.google.com/youtube/v3/determine_quota_cost), which all users of ButterSmooth would share. Until Google has checked a program that asks for sensitive access, it is [limited to 100 users](https://support.google.com/cloud/answer/7454865) and shows a warning. Whether it knows the likes of YouTube Music exactly was not tried.
- **Remote control of the browser** (its debugging port): no. It opens the whole browser to any program, and Chrome [refuses it for the normal profile](https://developer.chrome.com/blog/remote-debugging-port) since version 136 for that reason.
- **YouTube Music in a window of our own**: no. Google does not allow signing in inside such windows, and it would be one more player to run.

## Recommendation

**Build (a), as something optional, and keep it small: next songs and the like button first.** Everything else keeps working without it, and
the panel shows the queue only once the extension is there. Before that, live with what is built now for a while: if the queue is not missed, nothing needs to be installed at all.

*Not looked up, from general knowledge: the Firefox signing rule, the ban on signing in inside embedded windows, and how the unofficial libraries sign in.*
