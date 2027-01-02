<p align="center"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/hero.jpg"><img src="docs/images/hero.webp" width="100%" alt="a very close look at the bar: the start button, a block of butter in pixels, half out of its blue paper"></picture></p>
<h1 align="center">ButterSmooth</h1>
<p align="center">a new bar for Windows 11, plus the start menu, alt+tab, your music, your mail and your day.<br>
one 19 MB file, written in rust. the start button is a block of butter.</p>
<!-- the film goes here, once it has an address:
<p align="center"><a href="ADDRESS-OF-THE-FILM"><b>watch the film</b></a></p>
-->
<p align="center"><a href="https://github.com/xammen/ButterSmooth/releases/latest"><b>download</b></a> · <a href="CHANGELOG.md">what's new</a> · <a href="#is-it-safe">is it safe?</a> · <a href="#privacy">privacy</a> · <a href="docs/README.fr.md">en français</a></p>

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/update.jpg"><img src="docs/images/update.webp" width="100%" alt="an update has arrived: a wrapped block of butter waits at the end of the bar"></picture></p>

that's an update, btw. it turns up as a parcel at the end of the bar and waits until you open it.

there's no browser hiding in here, it's native code drawn by the compositor Windows itself uses. quit it and your old taskbar is back.

> **it's young.** it's careful with your taskbar, but so far it has only been used on one build of Windows 11 (26300). expect rough edges.

## what's in it

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/clock.jpg"><img src="docs/images/clock.webp" width="100%" alt="a click on the clock: a big dial, the time in huge digits and the month"></picture></p>

- **the clock** opens a big dial, the month and what's next. type "dentist tomorrow 4 pm" and it's in there.
- **the bar** has the widgets you pick, and every screen can have its own.
- **start** finds apps, settings and files even if you typo, and does your sums.
- **win+v** is everything you copied, and emojis. it hides passwords behind dots, can undo a delete, and reads the text out of a screenshot.
- **the toolbox** is one button that unfolds inside the bar: a screenshot of an area, a window or the whole screen, the text of anything you can see, or a colour. it's in your clipboard before you've let go of the thought. then draw on it: pen, highlighter, arrows, shapes, a few words, and you can still move all of it around. crop or blur it too, and the blur really can't be undone. or pin the picture and it stays on top while you work, on any screen. the toolbox is off until you add it to your bar.
- **dictation** is in there too: click the mic, talk, click *Write*, and the text lands where you were typing. twelve languages, all worked out on your pc.
- **downloads** show up at the end of the bar with a pat of butter that melts its way to 100 %. then you drag the file wherever you need it.
- **workspaces** put a bunch of windows back where they were.
- **alt+tab** shows your windows live, right away, the ones you just used the biggest, and lines them up in the bar too. a small cross closes one right there. or keep the one from Windows if you'd rather.

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/alttab.jpg"><img src="docs/images/alttab.webp" width="100%" alt="alt+tab: open windows as live pictures, the chosen one in a white frame"></picture></p>

<table>
<tr>
<td width="50%"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/music.jpg"><img src="docs/images/music.webp" alt="the song on the bar, with the line that is being sung"></picture></td>
<td width="50%"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/call.jpg"><img src="docs/images/call.webp" alt="a Discord call: how long it lasts, whose voice it is, mic, sound and leave"></picture></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/calendar.webp" alt="the large calendar: the month, and the day beside it"></td>
<td width="50%"><img src="docs/images/start.webp" alt="start: the time, the search, and your apps"></td>
</tr>
</table>

- **music** from any player, with lyrics if you want them, and its own volume: just turn the wheel over it.
- **your Discord call**: how long it's been going, mute, leave, who's talking.
- **mail**, sorted so the ads stay out of the way, and a login code lands next to the clock, one click copies it. a sign-in link gets a button there too.
- **win+y** asks an ai, with your ChatGPT plan, OpenRouter, or your own key for Claude, Gemini or ChatGPT.
- **ai limits**: how much is left of your Claude or Codex plan, before you find out the hard way.
- **[BetterTrumpet](https://bettertrumpet.com)**, if you have it: a volume and an output for each app.

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/themes.jpg"><img src="docs/images/themes.webp" width="100%" alt="the quick settings, going through the themes"></picture></p>

nine themes, from almost black to paper. it speaks english, german, spanish, french, italian, polish, portuguese, russian and chinese (some of it could use a native, fixes welcome), and works from the keyboard and with screen readers. any shortcut it takes can be handed back in
*Settings → Shortcuts*.

### what some of it needs

- **Spotify** search, playlists and queue: **Spotify Premium** and a free app of your own at Spotify, *Settings → Music and sound* walks you through it. play, pause and skip work without.
- **YouTube Music** search, playlists and queue: a small extension **you add to your browser by hand**, it isn't in a store. click *Add* in the player while YouTube Music plays. yes, you will be dragging a block of butter onto the extensions page.
- **who's in the Discord call**: a free app of your own at Discord, also guided. time, mute and leave work without.
- **mail**: an app password for Gmail, iCloud and Yahoo. Proton needs a paid plan and Proton Mail Bridge. Outlook.com and Microsoft 365 don't work.

## install

you need **Windows 11 on a 64-bit pc (x64)**. no admin rights, nothing else to install.

1. get `ButterSmooth.exe` from the [latest release](https://github.com/xammen/ButterSmooth/releases/latest).
2. open it.
3. want to keep it? right-click the bar, open the settings, and under *General* click **Install**. you can delete the download after the next restart of the pc.

<p><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/images/pour.jpg"><img src="docs/images/pour.webp" width="100%" alt="the first opening: a block of butter drops, melts across the screen and turns into the bar"></picture></p>

or let winget fetch it:

```
winget install xammen.ButterSmooth
```

new versions get there a little later than here.

just looking? `.\ButterSmooth.exe --try` puts the bar next to your taskbar. nothing gets hidden, no keys get taken.

### "Windows protected your PC"

you'll probably see this, because the file is **not signed yet**. that's SmartScreen, and it isn't saying it found something, it's saying it doesn't know who made the file. *More info → Run anyway* opens it. if Smart App Control is on, Windows blocks the file and gives you no such button.

don't want to take my word for it? GitHub builds each release from the code in here, and this checks that your file is that one:

```
gh attestation verify ButterSmooth.exe --repo xammen/ButterSmooth
```

there's a `SHA256SUMS.txt` in the release too, or you can [build it yourself](#build-it-yourself).

## getting your taskbar back

- **for now:** right-click the bar, *Quit*.
- **for good:** *Windows Settings → Apps → Installed apps → ButterSmooth → Uninstall*, or `ButterSmooth.exe --uninstall`. it asks if your settings and lists should go too, they are in `%LOCALAPPDATA%\ButterSmooth`. never installed it? quit and delete the file.
- **if it crashes:** a second, tiny process has one job, waiting for the first one to die. then it brings the taskbar back.
- **if even that fails:** `ButterSmooth.exe --restore`.

no system file is changed and nothing is injected into other programs.

## updates

a few times a day it asks GitHub if there's a new version. one click on the parcel shows what's new, another installs it, and nothing is installed without you. the download has to match
the checksum GitHub keeps for it, and if the new version doesn't start, the old one takes its place again. the off switch is in *Settings → About*.

the parcel can also talk. three times per version at most, then it shuts up.

## is it safe?

- it never downloads a program or an update without asking you first. that includes the OpenAI program some ChatGPT plans need, and the files dictation needs.
- i don't collect any data. there's no server to send it to, and honestly i don't care about your data.
- mail, Spotify, Discord, the YouTube Music extension, ChatGPT and the other assistants are all off until you turn them on. before you do, you can read what each one does and who it talks to.
- the exe isn't signed yet, so SmartScreen will [warn you](#windows-protected-your-pc). i'm working on getting it signed, together with [BetterTrumpet](https://bettertrumpet.com), my other open source app, which is further along.

## privacy

no telemetry, no account, no server of mine. looking for new versions is the only thing that's on from the start, everything else goes online only once you set it up.

**what never leaves your pc:** what you copy, your screenshots and the text read from them, your files, what you type in the search of start (unless you choose to search the web), your notes and events, your notifications, how long
you use which program, and your workspaces.
**your microphone** is only open while you dictate: it starts with a click or the key you chose, and closes when you're done. it all happens on your pc, the sound is never written to the disk, and nothing you say is sent or kept.
the files it needs to understand you are an optional download from GitHub, and you can delete them again in *Settings → General*.

passwords and keys are in Windows Credential Manager or encrypted for your Windows account. what a password manager marks as private is not kept in the list of copied things.

<details><summary><b>who gets asked, and what they get</b></summary>

| | who | what they get |
|---|---|---|
| new versions (on) | GitHub | what every visit shows: your ip address and the name of the program |
| weather | [Open-Meteo](https://open-meteo.com) | the town you type, then its coordinates |
| calendars, GitHub activity | the addresses you add; GitHub | the user name you enter |
| mail | the server of your mailbox, encrypted, or Proton Mail Bridge on this pc | your sign-in. mails are never written to the disk, pictures in them are not loaded |
| Spotify | Spotify | what you search, open, play and like in its panel |
| YouTube Music | Google's picture servers | requests for covers. the extension only works on music.youtube.com and only talks to ButterSmooth on this pc |
| Discord, once connected | Discord | a renewal of the key, and requests for the pictures of the people in your call |
| dictation, once, when you say yes | GitHub | your ip address and which language you want, that's where its files are (34 to 39 MB). after that it works without internet |
| lyrics | [LRCLIB](https://lrclib.net) | title, artist, album and length of the songs you play |
| assistants | the one you choose: OpenAI, OpenRouter, Anthropic or Google | your question, that conversation, the pictures you add. some ChatGPT plans need a program of OpenAI (about 78 MB), only fetched when you say so |
| bug reports | GitHub, through your own browser | what you wrote and the details you were shown, once you confirm on the page |
| ai limits | nobody, except addresses you add yourself | nothing, the numbers are in files other programs keep on this pc |

*Settings → Privacy* shows the same list, and who is being asked right now.

</details>

## what it costs

- **disk:** 19 MB and nothing beside it. fits on fourteen floppy disks.
- **memory:** about 25 MB, plus 3 MB for the process that waits for the other one to die.
- **processor, at rest:** 0.1 % of one core.

that's 0.1.0, freshly set up on one 1920 × 1080 screen and left alone for 40 seconds, on one computer. open panels, more screens, mail and music take more.

## what it can't do

- virtual desktops and win+tab stay with Windows. night light and casting just open the page Windows has for them.
- the Windows key opens the start of Windows while a program that runs as administrator is in front.
- alt+tab is the one of Windows there too, and in a game in exclusive full screen.
- barely tested or not at all: laptops (battery, brightness), touch screens, input method editors, games in exclusive full screen. no build for arm.

## found a bug?

likely, tbh. *Settings → About → Report a bug*, or type "report a bug" in start. write what happened, and it adds the technical bits: versions, screens, theme, that kind of thing.
you see all of it first and can leave it out. your name, files, messages and window titles are not in there.

then your browser opens the GitHub page with everything filled in, and nothing is sent until you confirm there. you need a GitHub account, and anyone can read the reports.
if ButterSmooth crashed, it asks you once if you want to report that.

## build it yourself

get [rust](https://rustup.rs) and the Visual Studio C++ build tools, then:

```
git clone https://github.com/xammen/ButterSmooth
cd ButterSmooth
cargo build --release -p smooth-shell
```

you get `target\release\ButterSmooth.exe`. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it, [docs/DESIGN.md](docs/DESIGN.md) says how it works, in about 35,000 words. for a taskbar lmao.

## where it comes from

ButterSmooth started as a fork of [Smooth](https://github.com/fursonek/smooth) by [fursonek](https://github.com/fursonek), GPL-3.0 like this one. a good part of what's under the hood is still
that work. thank you, seriously. coming from there? your settings get copied on the first start and Smooth stays whole. its old versions are in [the history](docs/HISTORY-OF-SMOOTH.md).

## thanks

- **[fursonek](https://github.com/fursonek)** for [Smooth](https://github.com/fursonek/smooth), and everybody who sent changes to it. their work is in the history of this repository, under their names.
- the people whose changes came from open requests at Smooth: generalct83, Aprovei, Pistoine, Bluecyph, GM-galibmahin, Istiak-ahamed, MihCWats, VitorAf0nso, feelvm, njarrar and spartaque12.
- **[@ffddxx15931](https://x.com/ffddxx15931)** on X, whose work inspired the themes.
- [scapectl](https://github.com/charlietran/scapectl), whose authors wrote down how the Fractal Design Scape headset tells its battery.
- [Helena Zhang](https://departuremono.com) for Departure Mono, [Open-Meteo](https://open-meteo.com) for the weather (CC BY 4.0), [LRCLIB](https://lrclib.net) for the lyrics.
- [Simple Icons](https://simpleicons.org) and [lobe-icons](https://github.com/lobehub/lobe-icons) for marks of [services](crates/shell/res/marks/README.md) and [assistants](crates/shell/res/makers/README.md).
- windows-rs, serde, toml, ruzstd and winresource, the crates it's built with.

## licence

take the code, take the ideas, just say where it's from. and pick your own name, btw: the name and the block of butter are ours. the long version is in [NOTICE](NOTICE.md).

[GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under MIT or Apache 2.0. Departure Mono is under the
[SIL Open Font License](crates/shell/res/pixel/DepartureMono-OFL.txt). the notices of everything by others in the program are in [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES.txt) and
under *Settings → About → Licences*.

the names and logos of other companies belong to them and are not under this licence. ButterSmooth is an independent project, not affiliated with or endorsed by Microsoft,
Spotify, Google, Discord or anybody else it names. the songs, people and appointments in the pictures are invented.
