# Clearing the clipboard list

The history is made up, and so are the icons and the pictures in it. The moving picture is filmed from the compositor at true speed, without a
pointer: one entry is deleted and brought back, then two are selected and deleted.

![selecting](selecting.gif)

![selected](selected-dark.png)
![in a search, light](search-light.png)
![just deleted](undo-dark.png)
![pictures, light](pictures-light.png)

    SMOOTH_FILM=<folder> SMOOTH_FILM_LANG=fr cargo test -p smooth-shell clips_film -- --ignored --nocapture
    node docs/entrance/pictures.mjs <folder>/deleted.raw selecting.gif 0 0 1962 504 0.5 step=40
    node docs/pictures.mjs <ButterSmooth.exe> <empty folder>
