# The Discord widget

Pictures in French with made-up data, painted by `ButterSmooth --render widgets-w1440-music-apps-discord.<size>-status-call.<state> <file> fr scale=1.5 [light]`.

From left to right: on, microphone off, both off, and not known for sure (Discord 2 is minimised). From top to bottom: compact, normal, wide. The last row:
no call but always kept there, the same with something unread, and the separate blocks.

![](dark.png)
![](light.png)

A full bar on a screen of 1440 at 150 %, where two of the apps have made way for it:

![](full-1440.png)

Beside the wide music and the AI limits, at 100 %, on 1920 and on 1440:

![](full-1920-100.png)
![](light-1440-100.png)

While the bar is arranged:

![](arrange.png)

A call begins, the microphone goes off, then the sound, and back; Discord is minimised and opened again, and the call ends. Filmed by `reel::a_call`.

![](call.gif)

## The panel of the call

It opens from the widget, both are heard, the microphone goes off and on, the lists of devices open and fold, another device is chosen, and it closes. `reel::a_call_opens` films it.

It is painted by `company-<n>` and `company-none`, and with the microphone off, both off, not known for sure, and Discord staying with a device of its own by
`-muted`, `-deafened`, `-old` and `-stays`. The film above shows the widget; `reel::a_call_opens` writes that of the panel.

## Who is in the call

The people are made up. Two come, one speaks, one mutes, one leaves. Filmed by `reel::a_company`.

![](company.gif)

Seven others, dark and light (`widgets-w1440-discord.wide-status-call.on-people.7`):

![](people.png)

The guide is painted by `join-1` to `join-4`, `join-3-wrong`, `join-waiting`, `join-done` and `join-tester`, and the row that leads there by `join-offer` and `join-linked`.

## What it costs

A minute of a call on `docs/discord/replica.html`, in a browser of its own, measured by `a_call_on_a_replica`:

| | ButterSmooth | The browser with the page |
| --- | --- | --- |
| Like Discord 2 | 62 ms of processor | 999 ms |
| Like the older client, covered | 63 ms | 1217 ms |

The browser used 1.7 to 2.4 s in 20 s afterwards, when nobody asked it anything, so what we cause is lost in what it does by itself. It is a stand-in:
what the real Discord spends on it was not measured.

Ten people who talk all at once, against a Discord of our own (`ten_people_talk`): 1215 changes in 20 s take 62 ms of processor. On the bar, 600 changes take
14.8 ms in all and 168 µs at most, and nothing is painted (`reel::ten_talk`).

With the panel open, 600 levels of both ends take 42 ms in all and 331 µs at most, and nothing is painted; the time paints one small layer each second,
which takes 0.2 ms (`reel::a_call_is_heard`). While it is closed no level is read.
