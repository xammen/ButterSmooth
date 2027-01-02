# changing ButterSmooth

start with [docs/DESIGN.md](docs/DESIGN.md). it says which rules must hold and why. an older version of this page called it short. it's about 35,000 words now, so
use ctrl+f lmao.

## building

[rust](https://rustup.rs) and the Visual Studio C++ build tools, that's all.

```
cargo build -p smooth-shell --profile fast     builds in seconds, runs like the release
target\fast\ButterSmooth.exe --try                   beside your taskbar, no keys taken
```

please use `--try` while working. if you do hide the taskbar and something goes wrong, `ButterSmooth --restore` brings it back.

`cargo build --release` optimises the whole program at once, which `fast` doesn't, so it can fail where that one passes. try it after a larger change.
if LLVM itself stops there (`SmallVector unable to grow`),
`cargo rustc --release -p smooth-shell --bin ButterSmooth -- -C llvm-args=--debug-pass=Executions` names the function it was in as the last one before the error.
look there for what is only known as it runs and could be written out instead, as with the arrows in `gallery.rs`.

## before you send a change

```
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

- nothing pops. what a view paints has a name, so it can glide or fade when it changes: "Changes on a page" in [DESIGN](docs/DESIGN.md) says how.
- logic belongs in `core`, with a test. a bug that can be tested gets a test that failed before the fix.
- a change to a view comes with a picture: `ButterSmooth --render home out.png`, dark and light, and once with `fr` and `pl`, because their texts are longer. it also
  tells you which texts didn't fit.
- nothing runs while nothing happens, and what is closed gives its memory back. if you touched timers, animations, pictures or caches, run these. each uses the whole
  program far off the desktop, takes about a minute, and wants a new folder of its own:

  ```
  SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast nothing_grows -- --ignored --nocapture
  SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast quiet_at_rest -- --ignored --nocapture
  SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast another_device_is_not_seen -- --ignored --nocapture
  SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_is_painted_in_place_looks_the_same -- --ignored --nocapture
  ```

  the first goes through all panels again and again and fails if memory, handles or surfaces grow with each round. the second fails if too much runs with nothing going
  on, with music, in a call, or while another program moves its icon or the volume. run that one alone, its times are those of your computer. the third fails if giving
  memory back can be seen. the fourth fails if a volume or an icon painted where it lies looks different from one in a bar laid out from the beginning.
- anything near the taskbar must survive `taskkill /F` at any moment.
- `unsafe` stays in `platform`, `compose` and the few window files of `shell`, close to the call that needs it.
- texts of the interface go through `tr("…")`. english is the key, the other languages are files in `crates/core/src/lang/`, one line each. a sentence with a value in
  it is one text with `{}`, never pieces glued together, because word order differs.
- new dependencies need a reason. there are few on purpose. after a change of the crates, or with something by others among the files, run `node tools/licences.mjs`: it
  writes `THIRD-PARTY-LICENSES.txt`, and the checks on GitHub compare it.

## languages

a better translation is one line in one file, and very welcome. a new language is a copy of `lang/pl.txt` and its name in `languages!` in `i18n.rs`. detecting the
language of Windows and `--render` pick it up from there.

the settings only offer a language once it is whole (`Locale.whole`), otherwise half of every page would be in english. english, french and polish are. the other
thirteen came with the original program, whose english texts were different. they hold what still fits, and a test speaks up when only one text in twenty is missing.
if you speak one of them, that's probably the easiest way in, btw. at the top of a file:

- `@tags`: what Windows calls the language, such as `zh-TW|zh-HK`. only needed when it isn't the name of the file.
- `@plural`: how many forms a number has: `one`, `one-other`, `french`, `czech`, `polish` or `east-slavic`. the texts with `one|many` as the key need as many forms.
  the number goes in front, or where a form has `{}`.
- `@long_date`, `@month_year`, `@months` (as in a date), `@months_nominative` (on their own), `@days`, `@days_short`, `@units`.
- `@add_…`: words that are understood when somebody adds an appointment or starts a timer, with commas between them. `@add_short` are those names of days that are also
  ordinary words, `@add_joiners` the words in front of a day or a time ("on", "at"), `@add_at` those of them that only stand before a time.
  `@add_tonight` is the evening of today ("tonight", "heute Abend"), and `@add_for` a word like "for" where it isn't one of the joiners already.

look at the result with `ButterSmooth --render settings-general out.png fr`, and at narrow places such as `quick`, `home`, `settings-bar` and `settings-ai`. the command names
the texts that were cut.

## making a release

1. write a section `## x.y.z` at the top of [CHANGELOG.md](CHANGELOG.md). it is the text of the release and what people read before they update. use headings, lists and
   plain sentences, the program shows nothing else.
2. set the same version in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` follows.
3. commit, then `git tag vx.y.z` and `git push origin main vx.y.z`.
4. once it is out, `node tools/packages.mjs x.y.z` puts it into the packages for winget and Chocolatey. [packaging](packaging/README.md) says how to send them.

[the workflow](.github/workflows/release.yml) compares the three and publishes the very program [ci](.github/workflows/ci.yml) built, tested and signed for that commit, with a
checksum. it waits for ci when that still runs, and builds by itself when there is no such run. *Actions → release → Run workflow* does all of it except publishing. every copy of
ButterSmooth offers the new version within six hours, so try the build before the tag. to take a release back, delete it on GitHub and publish a higher number: nobody
goes back to a lower one.

## found a bug?

*Settings → About → Report a bug* fills in the form on GitHub for you, with your Windows build and your screens. say whether it also happens with `--try`. if the app won't even start, the
form on GitHub works on its own. changed its fields? they are in `.github/ISSUE_TEMPLATE/bug.yml` and `crates/core/src/report.rs`, and a test compares the two.

## licence

contributions to `motion`, `shapes` and `compose` are under MIT or Apache-2.0, at the choice of whoever uses them; everything else is under GPL-3.0.
