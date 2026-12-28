# YouTube Music in the player

In French. Songs, artists, covers and words are made up; they come from the shapes a browser gives, not from the real site. The film is from the
compositor, at true speed with some thirty pictures a second. How the queue, likes and playlists could be had: [youtube-music.md](../youtube-music.md).

| Picture | What it shows |
| --- | --- |
| [open](open.gif) | The song, its words, back, and the next song |
| [skips](skips.gif) | The next song, and then three more in quick succession |
| [panel-dark](panel-dark.png), [panel-light](panel-light.png) | The panel. The cover is cut out of the wide picture of a video |
| [words-dark](words-dark.png), [words-light](words-light.png) | With the words |
| [long-dark](long-dark.png), [long-light](long-light.png) | A title and artists that are too long, and a second player |
| [live-dark](live-dark.png), [live-light](live-light.png) | A live stream without an artist, a cover or a length |
| [bar-dark](bar-dark.png), [bar-light](bar-light.png) | The widget |

![open](open.gif)

    SMOOTH_FILM=<folder> SMOOTH_FILM_LANG=fr SMOOTH_FILM_ONLY=tube,tube-skips cargo test -p smooth-shell the_words_go_by -- --ignored --nocapture
    node docs/entrance/pictures.mjs <folder>/tube.raw open.gif step=30
