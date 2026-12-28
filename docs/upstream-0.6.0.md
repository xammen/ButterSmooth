# What came from Smooth 0.6.0

The original program, fursonek/smooth, went from 0.5.0 to 0.6.0 with 111 commits. They were merged, not copied, so their authors stay in the
history and the next time begins where this one ended. This is what became of each of them.

| | |
|---|---|
| taken | as it is, with our names |
| adapted | the same for the user, in our look or in our code |
| partly | a part is taken, the rest waits |
| already ours | the same change had been brought in before |
| ours kept | both had an answer, ours goes further |
| replaced | a later commit of theirs took its place |
| left out | with the reason |

51 taken, 21 already ours, 13 adapted, 10 ours kept, 10 partly, 5 left out, 1 replaced.

| Commit | Pull request | Author | | What it does |
|---|---|---|---|---|
| 9f53fea | #203 | Vladimir D. | already ours | Sounds of notifications stay audible while the bar is shown. |
| b1602cf | #482 | Xiasts | ours kept | Room for the bar is really made when it is reserved, also for other programs that ask for room. Ours does it with a small program of its own for every screen (`--strip`, see DESIGN.md), measured on several real screens; passing requests on through shared memory (`forward_appbar`) is not needed with it. |
| 3ab5d1f | #362 | Swetank Pritam | ours kept | Programs are asked to register their tray icons again after Explorer restarted. Ours asks all of them (`needs_icons`), upstream only those whose icon got lost. |
| 2f6f4fc | #221 | Diza Dezire | already ours | Explorer is not held up while it starts its taskbar. |
| 5b43c62 | #483 | Xiasts | taken | The Start menu of Windows can be open over a game, and the second press closes it. |
| f978e7e | #415 | Hasher95 | taken | The window that takes the clicks is only as large as the bar and its open panels. |
| 075b74c | #477 | Xiasts | adapted | Previews of windows come back after the graphics driver was reset. Put into our own picture code (`Shots`). |
| ad20899 | #449 | Shizhuo Liu | taken | Works next to other programs that hold back the Windows key, such as PowerToys. |
| 15fa435 | #431 | CosmologicalButter | ours kept | The room is reserved once at the start. Ours has one request for each screen and sends it when the taskbar is gone. |
| 97db6fc | #310 | Francisco Sobral | taken | Cleared notifications stay cleared. |
| 4651969 | #196 | Benoit ZELSMANN | adapted | A volume gesture on the touchpad shows the volume. With us beside the clock, where everything stands that goes on. |
| 38c99de | #361 | Swetank Pritam | taken | The limits of Codex come from the newest session of the plan. |
| da239a0 | #485 | demacrook | taken | A Codex reading counts also when it does not say when it renews. |
| 2bec862 | #435 | cremedebacuri | taken | A Steam game is listed once when its names differ. |
| 1321cfb | #429 | Max | taken | Windows itself is asked who uses the microphone. Our notice about screen recording stays beside it. |
| 59c5b34 | #501 | aakashmutum | taken | A copy of more than 500 files is kept whole in the clipboard list. |
| 6d23aa1 | #509 | aakashmutum | taken | "Run as administrator" keeps the arguments of a shortcut. |
| 5b6cebb | #264 | Gleb | already ours | Two programs that get the same process number one after the other are not mixed up. |
| 8d7b8c4 | #285 | ulquiorra. | already ours | The bar behind an open menu does not react. |
| 23f4c4f | #303 | VitorAf0nso | already ours | A tray icon can be clicked twice. |
| 0bbc052 | #304 | VitorAf0nso | taken | A picture opens in the newer Snipping Tool, which no longer takes a file. |
| 47e7883 | #324 | David Dimitriev | already ours | The edge of the screen lights up only with the pointer there. |
| 81afc0a | #345 | Danielxpj | adapted | No faint line between the parts of a long panel at odd scales. Put into our painting, which paints only what is new. |
| 92ed0aa | #208 | Akash Saladi | already ours | A window whose program has no icon shows its own. |
| 0b0c1bf | #259 | BlackSoul1337 | taken | Offers to connect Claude Code again when the copy it was connected with is gone. |
| 35b0f9f | #360 | Swetank Pritam | taken | The Wi-Fi list has a button to look again, and renews itself when Windows is done looking. The button has our look. |
| a948983 | #487 | aakashmutum | ours kept | Own events count down on the bar. Ours stand beside the clock 15 minutes ahead (`near_event`); their test cases were added. |
| 24f9b2f | #488 | CJ | taken | Alt+Tab with previews shows a picture of minimised windows. |
| 8331c23 | #135 | Yuvraj Sarvaiya | already ours | The calculator reads 5,000 as five thousand. |
| a7e8fd4 | #136 | Yuvraj Sarvaiya | already ours | A price is not taken for a time when something is added. |
| 6d5e4d3 | #137 | Yuvraj Sarvaiya | ours kept | Login codes that look like a year are found. Ours (`codes.rs`) asks for more proof; their test cases were added. |
| 4a98087 | #159 | Rudy Mizrahi Celekli | already ours | "5-10 min" is not 510 minutes. |
| 087a12c | #160 | Rudy Mizrahi Celekli | already ours | Repeating events keep to the months they name. |
| e33333f | #161 | Rudy Mizrahi Celekli | already ours | The weeks of a repeating event begin where its calendar says. |
| 7405df6 | #162 | Rudy Mizrahi Celekli | already ours | Dates that were added to an event are shown. |
| 22c9ad3 | #163 | Rudy Mizrahi Celekli | already ours | Backslashes in calendars are read one at a time. |
| b436086 | #166 | Rudy Mizrahi Celekli | taken | Search knows more kinds of web addresses, and does not take a mail address for one. |
| 60ff8de | #167 | Rudy Mizrahi Celekli | already ours | Names are found without typing their accents. |
| 645170a | #219 | Gleb | already ours | Commands that uninstall programs are cut at the right place. |
| 83213d7 | #229 | ADITYA SINHA | ours kept | The right login code is found after accents and emoji. Same in ours; their test cases were added. |
| 7a96443 | #255 | BlackSoul1337 | already ours | The power mode is read without holding up the interface. |
| 0e9214e | #263 | bilal_dev | replaced | The bars of the player fall when the music pauses. Upstream replaced it itself, see c4416a4. |
| c08614d | #268 | Gleb | ours kept | The disks are only read while something shows them. Ours does the same for each number on its own. |
| 7ee2b71 | #254 | BlackSoul1337 | already ours | Notifications are only asked for when there are new ones. |
| 03bc359 | #250 | p4c1f1cu5 | already ours | The menu of a tray icon opens next to it. |
| 9ace39d | #257 | BlackSoul1337 | adapted | The preview closes with its last window, and pictures wait for their frame. Put into our previews. |
| 4e029a3 | #258 | BlackSoul1337 | taken | Start opens on the screen with the pointer, with the first press. |
| f5dce12 | #387 | Ji Kunjie | taken | Chinese, Japanese and Korean text is drawn inside our fields while it is composed. |
| 035533e | #148 | Yash Rawalkar | already ours | "sun" and "sat" are days only where a day is meant. |
| 608bfc5 | #158 | Rudy Mizrahi Celekli | ours kept | A telephone number is not taken for a login code. Same in ours; their test cases were added. |
| 6aa7b0f | #165 | Rudy Mizrahi Celekli | already ours | Numbers with a space between them are not joined in the calculator. |
| 3272f4f | #193 | webtools-dotcom | ours kept | "Today" means today on the page of another day too. Ours is in `centre::line`. |
| 9f3cf5b | #464 | SYED AAMAIR SHAREEF AHMED | taken | Checksums and a proof of origin for releases, with our repository and names. |
| e5a47cd |  | fursonek | taken | A Windows key sent by a remote desktop or by the button of a mouse counts. |
| 0f58916 |  | fursonek | taken | A minimised window without a picture shows its icon. |
| 8750c98 |  | fursonek | left out | The name in Task Manager is short again ("Smooth"). Ours is ButterSmooth and stays. |
| 5897e1e |  | fursonek | taken | Programs are told how large their tray icon is. |
| 70c336c |  | fursonek | left out | A pointer to the Discord of the original. |
| 6c11a98 |  | fursonek | left out | Tells that Discord about new versions. |
| 918c62f |  | fursonek | left out | The picture that invites to that Discord. |
| 3fd634f | #515 | Istiak Ahamed | taken | Addresses without a path are fetched, an empty one is refused. |
| 4b196a1 | #534 | BlackSoul1337 | taken | Nothing stays behind when the program is removed. With our names. |
| 69d73e8 | #552 | Gaurav-Rajawat | taken | The taskbar hides also when Smooth starts before Explorer. |
| 9bd6590 | #571 | lunar-me | taken | A repeated word in the text about updates. |
| 6d7c9fc | #572 | lunar-me | adapted | Says what is looked for in the section about updates. In our words, and only at our repository. |
| 8a4aa8a | #546 | KST_Ghost | taken | The Start menu of Windows stays closed also on a busy PC. |
| 007c6fc | #532 | D666 | taken | The brightness of a laptop is read for the power source in use. |
| 11e1151 | #560 | D666 | taken | Power mode and brightness are read again after sleep and at the charger. |
| 34add31 | #581 | 9050nasser | taken | Start opens only when Win was pressed alone. |
| 4498463 | #539 | D666 | taken | Joins Wi-Fi with the right adapter and the right kind of security (WPA3 and older WPA), and keeps a saved network when that fails. |
| 9c37613 | #598 | KST_Ghost | taken | A window closed in Alt+Tab leaves no gap. |
| 19fb503 | #522 | vijay | ours kept | The settings stay open next to other windows. Ours are a window of their own. |
| c4416a4 |  | fursonek | adapted | The bars of the player move with the music, also when it is quiet or plays elsewhere. Drawn by our own wave (`Levels`). |
| 70764a4 |  | fursonek | taken | Limits for calendars from the internet: how large they are, how much they may repeat. |
| 07d4f48 |  | fursonek | taken | Login codes are never written to the disk, and old ones there are removed. A code you pinned stays. |
| a32f6ac |  | fursonek | taken | Notifications are only read while something needs them. |
| fc9081f |  | fursonek | taken | The bar stays while the menu of a tray icon is open. |
| 1043222 |  | fursonek | taken | One job builds a release and may write nothing, another publishes it. With our repository and names. |
| d307a63 | #588 | pavelsiller | taken | Ctrl+Esc opens Start. |
| 7a7a141 | #556 | Gaurav-Rajawat | taken | Win+Ctrl+V opens the volume of each app. |
| 943a41e | #531 | MMETehrani | adapted | Win+N opens the notifications. With us that is the panel of the clock. |
| c439d43 | #575 | pavelsiller | adapted | A click on the cover or the title opens the player. In our panel of the player; on the bar ours already had a meaning. |
| 3404d21 | #554 | Arth | adapted | The clipboard list can be cleared, and the chosen row has buttons. The one that clears stands small at the foot, beside the count, and keeps what is pinned. |
| b4a0cf3 | #520 | BlackSoul1337 | taken | The limits of Claude can come from the Claude app. A choice under Settings → AI limits: off, the app, or Claude Code. |
| c49b76c | #562 | X1nDi | taken | Win and Alt+Tab follow the settings in full-screen games. The text about it is ours. |
| 66d8544 |  | fursonek | taken | The Start menu of Windows stays closed while a game keeps our keys from us. |
| 7efc5e6 | #475 | Alex | adapted | One file for each language, and Russian. The way of doing it is taken, for Russian see below. |
| a7032ff |  | fursonek | taken | A language brings its own words, plurals and order of a date. |
| 7bbd2e0 | #10 | ltwpzhg3794-cmyk | partly | Simplified Chinese, see below. |
| 53a84f3 | #505 | NikolaJyun | partly | Traditional Chinese, see below. |
| 902e6fd | #27 | giorno3247 | partly | Japanese, see below. |
| ab5f2a3 | #523 | nazunamoe | partly | Korean, see below. |
| 20a7996 | #249 | jeezy | left out | French. Ours is the only one; the words it understands in dates were compared with ours. |
| 16ac087 | #567 | pavelsiller | partly | Czech, see below. |
| 78843e9 | #36 | Arda Karataş | partly | Turkish, see below. |
| 4e8f0c8 | #105 | Ángel Quiroz | partly | Spanish, see below. |
| 9104742 | #177 | VitorAf0nso | partly | Portuguese, see below. |
| cd601ee | #456 | luh3o | partly | Vietnamese, see below. |
| 19b8395 | #414 | Zelenák Sándor János | partly | German, Italian and Hungarian, see below. |
| cf372bf |  | fursonek | taken | Tests for what is understood in every language, and `--render` names texts that did not fit. |
| 7f634dc | #609 | aakashmutum | taken | A timer understands "30 seconds" and "1 minute". |
| e1d6fb9 | #610 | aakashmutum | taken | "3 pm, room 5" is three o'clock. |
| c98cd63 |  | fursonek | adapted | The list of what is new, in our words and without what we do not have. All who are thanked there are thanked here. |
| 9f3bfee | #463 | Damian Owczarek | adapted | A button that shows the desktop. With us a widget like the others: it can be moved, joined and taken away. That it fills the corner of the screen at the end of the row does not fit a bar that floats, so that is left out. |
| e2db693 |  | fursonek | taken | Win+D shows the desktop the same way in games. |
| 375c3fc |  | fursonek | adapted | A line about that button in the list of what is new. |
| fa2490d | #612 | aakashmutum | taken | Space on a button types no space. |
| f07db06 | #619 | VitorAf0nso | taken | The Snipping Tool is asked first in the way that works. |
| e52d047 | #611 | aakashmutum | taken | A last row that is not full stands in the middle in Alt+Tab. |
| 0fc496b |  | fursonek | taken | Win+R opens the Run window in games without a detour. |
| f8599a8 |  | fursonek | taken | Version 0.6.0. |

## Languages

Dates, times and timers are understood in all sixteen languages, whichever one the program is shown in. The texts of the program are
another matter. We wrote most of the English ones anew, and a translation of the old sentence does not fit the new one. Every translation whose
English is still the same was carried over. None was made by a machine.

| Language | Texts | Offered in the settings |
|---|---|---|
| English, French, Polish | 1020 of 1020 | yes |
| Czech (`cs`) | 391 of 1020, 38 % | no |
| German (`de`) | 391 of 1020, 38 % | no |
| Spanish (`es`) | 391 of 1020, 38 % | no |
| Hungarian (`hu`) | 391 of 1020, 38 % | no |
| Italian (`it`) | 391 of 1020, 38 % | no |
| Japanese (`ja`) | 391 of 1020, 38 % | no |
| Korean (`ko`) | 391 of 1020, 38 % | no |
| Portuguese (`pt`) | 391 of 1020, 38 % | no |
| Russian (`ru`) | 391 of 1020, 38 % | no |
| Turkish (`tr`) | 391 of 1020, 38 % | no |
| Vietnamese (`vi`) | 391 of 1020, 38 % | no |
| Chinese, simplified (`zh-cn`) | 391 of 1020, 38 % | no |
| Chinese, traditional (`zh-tw`) | 391 of 1020, 38 % | no |

Half a program in one language and half in another is worse than English, so a language is offered once it has at least 95 % of the texts. Then its line in
`languages!` in `crates/core/src/i18n.rs` gets a `true`. The language follows the one Windows is shown in, never the region.

## Pictures

Dark, in French.

The button for the desktop, at the right end:

![](upstream-0.6.0/bar-desktop-button.png)

Look again for Wi-Fi networks:

![](upstream-0.6.0/wifi-refresh.png)

A last row that is not full in Alt+Tab:

![](upstream-0.6.0/alt-tab.png)
