# The words of the song

Filmed from the compositor by the test `lyrics::film::the_words_go_by`, in an invisible window and in French. The moving pictures go at true speed, with some
thirty pictures a second; the real thing has as many as the screen. Song, artist, cover and every word are made up.

| Picture | What it shows |
| --- | --- |
| [lines](lines.gif) | Panel and bar, dark: a very long line, then three short ones in a row |
| [light](light.gif) | The same in the light, with another player than Spotify and the widget in its normal size |
| [seek](seek.gif) | A click on a line further down, and one on the first |
| [break](break.gif) | The song pauses for a while: three points fill up, and on the bar the title is back |
| [panel-dark](panel-dark.png), [panel-light](panel-light.png) | The panel |

![lines](lines.gif)

![light](light.gif)

From one line to the next, in milliseconds after the line has come: 0, 33, 67, 100, 150, 250, 400, 700.

![from line to line](step.png)

    SMOOTH_FILM=<folder> SMOOTH_FILM_LANG=fr SMOOTH_FILM_ONLY=lines cargo test -p smooth-shell the_words_go_by -- --ignored --nocapture
    node docs/entrance/pictures.mjs <folder>/lines.raw lines.gif step=30
