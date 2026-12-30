# winget and Chocolatey

What the two stores need to offer ButterSmooth. Nothing in here sends anything by itself.

| | |
| --- | --- |
| `winget/` | the four files that go to [winget-pkgs](https://github.com/microsoft/winget-pkgs), into `manifests/x/xammen/ButterSmooth/<version>/` |
| `chocolatey/` | the package for the [Chocolatey Community Repository](https://community.chocolatey.org) |
| `icon.png` | the icon Chocolatey shows, fetched by its address at the tag of the release |
| `publish-packages.yml` | a proposal to let GitHub do the sending. It is switched off, as it does not lie in `.github/workflows` |

**0.1.0 cannot go to either of them.** It asks a question before it uninstalls, and shows a window when something fails. On a machine where nobody sits, that waits forever.
From 0.1.1 on there is `--quiet`.

## For each release

1. Publish the release as always, and wait until it is out.
2. `node tools/packages.mjs x.y.z` fetches it, compares the file with what GitHub and `SHA256SUMS.txt` say, and writes version, address, checksum and date into all files.
3. `winget validate --manifest packaging\winget`
4. Commit that, and send it: by hand as below, or with the workflow.

**winget:** `wingetcreate submit --prtitle "xammen.ButterSmooth version x.y.z" packaging\winget` opens the pull request from the account that signs in. One version for each pull request.

**Chocolatey:** `choco pack packaging\chocolatey\buttersmooth.nuspec`, then `choco push buttersmooth.x.y.z.nupkg --source https://push.chocolatey.org/`. Without choco on the computer,
`node tools/packages.mjs --pack` makes the same package in `target/packages`, to be uploaded at https://community.chocolatey.org/packages/upload.
If a reviewer wants something changed, the same version is sent again.

## Why it is like this

- **winget: `exe` and not `portable`.** A portable program is a file winget puts into a folder of its own and deletes again. ButterSmooth has to give the taskbar back before it goes, take its
  start with Windows and its shortcut along, and it replaces its own file when it updates, which winget would take for a file somebody has tampered with. And whoever clicks *Install* in the settings
  would have two copies.
- **Chocolatey: it downloads, and does not carry the program.** So there is one file, the one GitHub has built and attested, and its checksum is in the script.
- **Its verifier runs Windows Server 2019**, which ButterSmooth does not support, and the package says so instead of installing it. So the first submission needs an exemption, which then holds for
  all versions: "ButterSmooth needs Windows 11 (build 22000), and the verifier runs Windows Server 2019 (17763). Please exempt the package from verification."
- **It installs for one user, without rights of an administrator.** The bar does not start by itself. If the installed one runs during an upgrade, the new one takes its place.
- **Settings, notes and lists stay** when it is upgraded or removed. `--with-data`, or `/RemoveData` in Chocolatey, deletes them.
