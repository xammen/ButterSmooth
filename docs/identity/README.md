# The mark of ButterSmooth

A closed block of butter, half of it still in its blue checked paper, with a torn white edge between the two. It is the same drawing on the bar, in the icon
of the program and wherever the program speaks of itself. How it is used is in [DESIGN.md](../DESIGN.md).

![The block opens and closes in its five ways](start-motion/built/all-100.gif)

- `src/block.mjs` draws it. Every size is set for itself, on a grid of its own, and is never made larger or smaller.
- `src/butter.mjs` has its colours, `src/px.mjs` the grid and a small writer for PNG.
- `node src/build.mjs` writes what the program takes: `crates/shell/res/pixel` and `crates/shell/res/buttersmooth.ico`.
- `start-motion/built.mjs` makes the films out of what the program itself has painted (`film::start_shown`).

| | |
| --- | --- |
| By default it melts, at 100 % and 150 % | ![](start-motion/built/fonte-100-real-size.gif) ![](start-motion/built/fonte-150-real-size.gif) |
| Under a magnifier | ![](start-motion/built/fonte-100.gif) ![](start-motion/built/fonte-150.gif) |

One pixel object on a screen at most, at whole multiples of its grid, never smoothed. Not in lists, not beside text.

The word mark is set in [Departure Mono](https://departuremono.com) by Helena Zhang, under the SIL Open Font License 1.1.
