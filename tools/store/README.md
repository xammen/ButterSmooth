# ButterSmooth as a package for the Microsoft Store

`build.mjs` puts an `.msix` together from a finished `ButterSmooth.exe`. It installs, signs and sends nothing. The Store signs what it accepts.

```
node tools/store/build.mjs path/to/ButterSmooth.exe
```

It needs two things in `target/store`, which is not in git (another folder with `--store`):

- `identity.json` with `name`, `publisher`, `publisherDisplayName` and `displayName`, word for word as Partner Center shows them under *Product identity*. Without it
  there is a package to look at, and its name says that it is not for upload.
- `sdk-tools`: the NuGet package [Microsoft.Windows.SDK.BuildTools](https://www.nuget.org/packages/Microsoft.Windows.SDK.BuildTools), unpacked. It is a zip, and nothing gets installed.

`assets.mjs` makes all pictures from the block in `docs/identity`: a drawing of its own for every size, or a whole multiple of one.

The program asks Windows once whether it is in a package (`smooth_platform::package`), and everything below hangs on that one answer. Outside of a package nothing changes.

It has run as a real package, registered from its folder with developer mode on: the first question, both versions side by side, and the removal while the bar runs. What needs the Store itself, another
account or a restart is still to be tried.

## Why the manifest is as it is

- **The numbers.** The first number of a package may not be 0, so it is ours plus one: 0.1.0 is 1.1.0.0. The last one belongs to the Store.
- **Windows 11 24H2 and later.** That is the first one to know `UpdateWhileInUse`. With `defer`, an update waits until the program is started anew. Without it Windows may end the bar and its guard
  together, and nobody is left to bring the taskbar back.
- **`runFullTrust`.** An ordinary program needs it to be in a package at all. `userNotificationListener` and `globalMediaControl` are for the notifications and for what is playing.
- **Not `unvirtualizedResources`.** Microsoft gives it out for certain games and says it is not meant for others. So the entry in the registry by which a browser finds us cannot be
  written, and the extension for YouTube Music stays out.
- **`ButterSmooth.exe` as an alias.** The folder of a package has its version in its name. The alias is an address that stays.
- **English and French.** Every language named here needs a description of its own in the Store. Polish works in the program all the same.

## What the program does differently

- **It asks before it hides the taskbar and takes keys** (policy 10.2.8), and offers to run at the top beside the taskbar, which then keeps its keys. Until somebody has answered nothing of
  Windows is touched. `core/asking.rs`, `shell/asking.rs`, `views/ask.rs`; the answer is in `store.json`.
- **The taskbar comes back when the package goes** (10.2.7). Both the bar and its guard hear of it, by `PackageUninstalling` and by `WM_ENDSESSION`. Whoever is told first gives it back and tells
  the other. `platform/leaving.rs`.
- **Its data are in `%LOCALAPPDATA%\Packages\<family>\LocalCache\ButterSmooth`**, said by name. Not in `LocalCache\Local`: that is where Windows leads what a package writes to AppData, and what lies there
  hides the file of the same name in AppData. The package would then read its own settings in place of those of the version from GitHub.
- **It is not alone.** If the version from GitHub runs, it asks which of the two it is to be, ends that one and brings its settings over. It holds the lock and the window of the other one too, so that
  one leads here from then on. It cannot remove it, and leads to *Installed apps*.
- **It starts with Windows by `StartupTask`**, off until somebody wants it. What was switched off in Windows can only be switched on there, and the settings say so.
- **No updater, no *Install***, no `--install`, `--uninstall` or `--handover`. *About* leads to the updates of the Store.
- **No program of OpenAI and no extension for YouTube Music** (10.2.2). Where somebody would look for them there is a word about it.
- **The status line of Claude Code names the alias**, and is put back as it was when the package is removed.
- **Other packages are removed by Windows**, in *Installed apps*.
- **A flag below each answer of an assistant** leads to a report about it (11.16), by e-mail to hello@buttersmooth.app or on GitHub. Whoever sends it sees all of it before.
- **The privacy policy** is linked in *Settings, Privacy*: https://buttersmooth.app/privacy. It has to be online before the package is handed in.

## Trying it without a package

In a debug build `SMOOTH_PACKAGE=<any name>` pretends, always together with a `SMOOTH_HOME` of its own and `SMOOTH_GUEST=1`. `SMOOTH_NEIGHBOUR=<folder>` is the data folder of the version beside it, and
`starts.txt` in the data folder says what Windows would about the start: `yes`, `no` or `forbidden`. `--render store-<view>` paints any view as it is in the package.
`docs/DESIGN.md` names the tests.
