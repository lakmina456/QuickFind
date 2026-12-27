<div align="center">

<img src="app/assets/QuickFind.png" width="112" alt="QuickFind logo" />

# QuickFind

### Find any file on your PC in milliseconds. Light on RAM. Built for Windows.

A native, instant file-name search engine written in **Rust**.
It indexes **millions of files in seconds**, searches them **as you type**, and stays out of your way.

[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](#-install)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-CE412B?logo=rust&logoColor=white)](#-tech-stack)
[![Release](https://img.shields.io/github/v/release/lakmina456/QuickFind?display_name=tag&sort=semver)](https://github.com/lakmina456/QuickFind/releases)
[![Downloads](https://img.shields.io/github/downloads/lakmina456/QuickFind/total)](https://github.com/lakmina456/QuickFind/releases)
[![Stars](https://img.shields.io/github/stars/lakmina456/QuickFind?style=flat&logo=github)](https://github.com/lakmina456/QuickFind/stargazers)

[**Download**](https://github.com/lakmina456/QuickFind/releases/latest) ·
[**Features**](#-features) ·
[**Search syntax**](#-search-syntax) ·
[**Benchmarks**](#-benchmarks) ·
[**Build from source**](#-build-from-source)

<br/>

<img src="app/docs/ui-light.png" alt="QuickFind main window, light theme" width="900" />

</div>

---

## Why QuickFind?

Windows search is slow, and most "fast" search tools are heavy, ad-filled, or need a service running in the background.
QuickFind is the opposite:

| | |
|---|---|
| **Instant** | Results update on every keystroke. Searching ~3.2 million entries takes **6 to 42 ms** on the benchmark below. |
| **Light** | One portable **~20 MB `.exe`**. No installer, no service, no telemetry unless you turn it on (only an [update check](#updates) you can turn off). About **290 MB of RAM for 3.2 million files** (see [benchmarks](#-benchmarks)). |
| **Always current** | A file-system watcher keeps the index live. The index is cached on disk, so the next start is ready in about **half a second**. |
| **Powerful** | AND / OR / NOT, wildcards, regex, size and date filters, duplicate finder, content search and more. |
| **Pleasant** | Modern UI with light and dark themes, five accent colors, a live inspector and a command palette. |

---

## Screenshots

<div align="center">

**Dark theme with live inspector.** Matches are highlighted as you type.

<img src="app/docs/ui-dark.png" alt="Dark theme with the inspector open" width="880" />

<br/><br/>

**Command palette (`Ctrl+K`).** Every action is a few keystrokes away.

<img src="app/docs/ui-palette.png" alt="Command palette" width="880" />

<br/><br/>

<table>
<tr>
<td align="center"><b>Regex search</b><br/><img src="app/docs/ui-regex.png" alt="Regex search" width="440" /></td>
<td align="center"><b>Size filter, biggest first</b><br/><img src="app/docs/ui-size.png" alt="Size filter" width="440" /></td>
</tr>
<tr>
<td align="center" colspan="2"><b>Type filters and accent colors</b><br/><img src="app/docs/ui-pictures.png" alt="Picture filter with violet accent" width="440" /></td>
</tr>
</table>

<sub>Screenshots use a sample folder of demo files, not a real machine.</sub>

</div>

---

## Features

**Search**
- Instant search-as-you-type over every file and folder on your fixed drives
- Close spellings when a search finds almost nothing, and files you open often ranked first
- Operators `space` (AND), `|` (OR), `!` (NOT), `< >` grouping, `"exact phrase"`, and `*` / `?` wildcards
- Match case, whole word, full path, diacritics and **regular expressions**, each one toggle away
- Functions such as `ext:`, `size:`, `dm:` (date modified), `dc:`, `infolder:`, `len:`, `attrib:`, `empty:` and `dupe:`
- **Read ahead of time:** pick folders in Options → Search and QuickFind keeps the words in their files (text, Word, Excel, PowerPoint, OpenDocument, and PDF through the Windows text filters), so `content:acme contract` answers at once there
- **Quick starts as administrator:** on NTFS drives QuickFind reads the change journal at start and rereads only the folders that changed while it was closed, instead of walking every drive
- File details such as `dimensions:>=1920x1080`, `duration:>3:00`, `artist:`, `album:`, `author:` and `title:`, read from the Windows property system and shown in the inspector
- Optional **file-content search**
- Size (`> 10 MB`, `> 100 MB`, `> 1 GB`) and Modified (`Today`, `This week`, `This month`) dropdowns beside the file types; each shows its current choice
- File types: Folders, Documents, Pictures, Audio, Video, Archives, Apps

**Productivity**
- Multiple search **tabs** (`Ctrl+T`)
- **Bookmarks** (saved searches) and search **history**
- Built-in reports: *Biggest files, Biggest folders, Duplicate names, Empty folders, Changed today*
- **Inspector** pane with file details and previews of pictures, PDFs, text and (through the Windows preview handlers) Word, Excel, PowerPoint and Outlook files, plus *Open*, *Show in folder* and *Copy path*
- **Export** results to CSV
- **Command palette** (`Ctrl+K`)
- **Custom actions** in Options → Advanced, such as `Open in VS Code | code {path}`, listed in the right-click menu and the command palette
- Sort by any column, show or hide columns, comfortable or compact rows

**Native Windows integration**
- **System tray** with a global hotkey: `Ctrl+Alt+Space` opens a compact search box from anywhere
- **Open and Save dialogs:** press the hotkey while a file dialog is in front, pick a result, and Enter takes the dialog to that folder
- **Drag results** straight into Explorer, Outlook, Teams or any app that takes files
- Every control is named for screen readers (Narrator, NVDA), with a visible keyboard focus ring
- Can keep running in the background when you close the window
- While drives are scanned, the Windows taskbar button shows progress, and the title says Scanning
- Real file-type icons from the shell
- Per-drive switches, exclude folders, and skip hidden, system or junk files (Temp, caches, `node_modules`, `.git`)

**Look and feel**
- Light and dark themes, five accent colors (Blue, Slate, Violet, Orange, Teal)
- Custom title bar and smooth scrolling over millions of rows

---

## Benchmarks

Measured on a real Windows 11 machine, indexing **every file on two drives**: **3,223,213 entries** (about 402,000 folders). Numbers come from the app's built-in `--build-index` report and a Task Manager style working-set measurement of the running app.

| Metric | Result |
|---|---|
| Full scan, warm cache | **4.4 s** |
| Full scan, cold | **11.9 s** |
| Load saved index at startup | **0.5 s** |
| Memory (working set) with the full index loaded | **about 290 MB** (steady for 40 s) |
| Executable size | **about 20 MB**, single file |

Query latency over the full 3.2 M-entry index:

| Query | Results | Time |
|---|---:|---:|
| `report` | 3,581 | **9 ms** |
| `*.png` | 79,570 | **10 ms** |
| `ext:jpg;png` | 81,317 | **11 ms** |
| `size:>100mb` | 463 | **6 ms** |
| `dm:thisweek` | 160,075 | **7 ms** |
| `<foo\|bar> !node_modules` | 9,494 | **14 ms** |
| `windows\ system32\ .dll` (path match) | 7,090 | **42 ms** |

> Results vary with hardware, drive speed and how many files you have. Memory grows roughly in proportion to the number of indexed files and folders. Reproduce these numbers yourself with `QuickFind.exe --build-index`.

### Why it stays lean
- The index is a **compact in-memory table** of fixed-size entries (48 bytes each) pointing into one shared string buffer, with no per-file heap allocation. Times are kept to the second in 4 bytes each; this came after the memory figure above was measured and should take about 25 MB off it for 3.2 million files (not yet measured on Windows). `cargo test --release -- --ignored --nocapture query_benchmark` prints the bytes per entry.
- When the window is hidden to the tray, QuickFind hands its memory pages back to Windows; they come back quickly when it is shown again.
- Directory scanning is **parallel** (rayon), and the cache loads from a single binary file.
- The UI is an immediate-mode GPU renderer, so there is no web view and no runtime to ship.
- Only the visible rows are drawn, so a million results scroll as smoothly as ten.

---

## Install

1. Open the [**latest release**](https://github.com/lakmina456/QuickFind/releases/latest).
2. Download **`QuickFind.exe`** (or the `.zip`).
3. Run it. There is no installer. The first launch builds the index, which takes a few seconds.

> Release builds are code-signed once signing is configured (see [Code signing](#code-signing)). An unsigned build makes Windows SmartScreen warn on first run: choose **More info, then Run anyway**.

### macOS and Linux

From the next tagged release the same page also carries:

- **macOS:** `QuickFind-<version>-macos-universal.dmg` for Apple silicon and Intel (macOS 11 or later). Drag QuickFind to Applications. On first run QuickFind opens **System Settings > Privacy & Security > Full Disk Access**; turn QuickFind on there so Mail, Messages and other protected folders are indexed. A filled-in Homebrew cask (`quickfind.rb`) is attached for a tap.
- **Linux:** a `.deb` (Debian, Ubuntu), an `.rpm` (Fedora, RHEL, openSUSE), an `.AppImage` that runs anywhere, and a `.tar.gz`. A Flatpak manifest with host file access is in `packaging/linux/`.

These builds are compiled and checked by CI but have had less hands-on testing than the Windows build.

### Updates

A few seconds after it starts (and once a day while it keeps running), QuickFind quietly asks GitHub for the latest release. Nothing appears unless a newer version exists; then an **Update** badge shows in the title bar. Click it and QuickFind downloads the new version inside the app, checks it, installs it and starts again. **Skip this version** leaves this copy as it is. The browser is not opened.

- The download is checked against the SHA-256 checksum GitHub publishes for the file, and is discarded if it doesn't match.
- An **installed** copy runs the new setup silently and starts again. A **portable** copy replaces its own `.exe` and restarts; settings and the index are kept either way.
- The request carries no information about you or your files. Turn it off under **Tools → Options → Updates → Check for updates automatically**, or check by hand from **Help → Check for updates**.

**Command line**

```powershell
QuickFind.exe -search "invoice" -filter Documents -sort size -dark
QuickFind.exe -s "ext:png dm:thismonth" -accent violet
QuickFind.exe -regex -search "^IMG_\d{4}\.jpg$"
```

| Flag | What it does |
|---|---|
| `-s`, `-search <text>` | Start with a query |
| `-filter <name>` | Start on a type filter (`Documents`, `Picture`, `Video` ...) |
| `-sort <column>` | `name`, `path`, `size`, `ext`, `dm`, `dc`, `attributes` |
| `-sort-ascending` / `-sort-descending` | Sort direction |
| `-case`, `-ww`, `-matchpath`, `-diacritics`, `-regex` | Turn search options on (`-no...` turns them off) |
| `-dark` / `-light`, `-accent <name>` | Theme and accent |
| `-inspector`, `-palette`, `-selectfirst` | Open the inspector or palette, select the first result |
| `-location <folder>` | Search only inside this drive or folder; a running copy switches to it. The installer's "Search in QuickFind" folder menu in File Explorer uses this |

---

## Search syntax

| You type | It finds |
|---|---|
| `report 2026` | names containing both words |
| `png \| jpg` | either one |
| `invoice !draft` | `invoice` but not `draft` |
| `"annual report"` | the exact phrase |
| `*.pdf` | all PDFs (wildcards match the whole name) |
| `ext:jpg;png;webp` | those extensions |
| `size:>100mb` | bigger than 100 MB (also `tiny`, `small`, `large`, `huge`, `a..b`) |
| `dm:thisweek` | modified this week (also `today`, `last3days`, `2026-05`, `a..b`) |
| `infolder:D:\Projects` | directly inside a folder |
| `dupe:` | names that appear more than once |
| `empty:` | empty folders |
| `regex:^IMG_\d+` | a regular expression |
| `pic:` `audio:` `video:` `doc:` `zip:` `exe:` | built-in type macros |

When plain words find fewer than three files, QuickFind adds close spellings after them (`anual repot` still finds `annual-report.docx`); the status bar says so. Among names that fit equally well, files you open from QuickFind often or lately come first. Both follow your search history setting.

**Shortcuts:** `Ctrl+F` focus search · `Ctrl+K` palette · `Ctrl+T` new tab · `Ctrl+I` case · `Ctrl+B` whole word · `Ctrl+U` path · `Ctrl+M` accents · `Ctrl+R` regex · `Ctrl+Alt+Space` opens a compact search box from anywhere (Enter opens, Ctrl+Enter shows in folder, Tab opens the full window, Esc hides; turn it off in Options to get the full window instead)

### Command-line search (no window)

The launch flags under [Install](#install) open the window. `--query` instead prints results in the terminal or a script, using the saved file list (the app must have built it once):

```powershell
QuickFind.exe --query "ext:pdf invoice" --limit 20
QuickFind.exe -q "size:>1gb" --sort size --desc --json > big.json
QuickFind.exe --help
```

Exit codes: `0` matches found, `1` no matches, `2` error.

---

## Tech stack

| Layer | Choice |
|---|---|
| Language | **Rust** (2021 edition) |
| UI | [`egui` / `eframe`](https://github.com/emilk/egui) with an OpenGL (glow) backend |
| Parallelism | [`rayon`](https://github.com/rayon-rs/rayon) for the directory scan and search |
| Live updates | [`notify`](https://github.com/notify-rs/notify) file-system watcher |
| Windows APIs | [`windows-sys`](https://github.com/microsoft/windows-rs): shell icons, tray, global hotkey, drives, registry |
| Regex | [`regex`](https://github.com/rust-lang/regex) |

```
app/
├─ src/
│  ├─ scan.rs        parallel drive scanner and indexing rules
│  ├─ index.rs       compact in-memory index and on-disk cache
│  ├─ query.rs       query parser (operators, functions, wildcards)
│  ├─ search.rs      background search thread and sorting
│  ├─ watch.rs       live file-system updates
│  ├─ tray.rs        system tray and global hotkey
│  ├─ update.rs      update check, verified download and install (GitHub Releases)
│  ├─ cli.rs         command-line search (--query)
│  └─ ui*.rs         window, tabs, results table, inspector, palette
└─ assets/           icon and fonts
```

---

## Build from source

You need [Rust](https://rustup.rs) (stable).

```powershell
git clone https://github.com/lakmina456/QuickFind.git
cd QuickFind/app
cargo build --release
# result: app/target/release/QuickFind.exe
```

Run the unit tests with `cargo test`.

> The repo pins the GNU toolchain in `app/rust-toolchain.toml` so it builds without Visual Studio. The app icon is embedded in every Windows build (no `rc.exe` required). On a machine with the MSVC toolchain you can override it, for example `set RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`.

### Publishing a release

Day-to-day work lands on `develop`. Merging `develop` into `main` runs CI (`.github/workflows/ci.yml`) and the release workflow (`.github/workflows/release.yml`). That workflow picks the next version (a patch bump, unless `app/Cargo.toml` is already ahead of the latest tag), builds `QuickFind.exe`, the portable zip and the installer, signs them, writes `SHA256SUMS.txt`, and attaches everything to a GitHub Release. Running copies find that release through the in-app updater.

GitHub Actions must be allowed to push the version bump back to `main`. If branch protection blocks that, allow GitHub Actions to bypass, or the GitHub Release can publish while `main` still has the old version number.

A version tag still publishes the same way. The tag must match the version in `app/Cargo.toml` (the workflow stops if it doesn't, because the updater compares the two). The release script bumps both, commits and tags:

```powershell
.\scripts\release.ps1 0.2.0          # bump app/Cargo.toml + Cargo.lock, commit, tag v0.2.0
.\scripts\release.ps1 0.2.0 -Push    # ...and push the current branch and the tag
```

Do not merge to `main` and also push a tag for the same version.

Two more packages are built when their repository variables are set (Settings > Secrets and variables > Actions > Variables):

- `MSI_UPGRADE_CODE`: a new GUID (`[guid]::NewGuid()`) for the per-machine MSI. Keep it forever; changing it breaks upgrades. `MSI_MANUFACTURER` sets the publisher name shown in Apps (default `lakmina456`).
- `MSIX_PUBLISHER`: the subject of the signing certificate, exactly (for example `CN=Your Company, O=Your Company, C=LK`).

Each release also attaches `QuickFind-winget-manifests.zip`; submitting those to the winget catalog is a pull request you open on microsoft/winget-pkgs. The [administrator guide](docs/admin-guide.md) covers deploying the MSI, and links a draft [privacy statement](docs/PRIVACY.md) and [accessibility conformance report](docs/vpat-draft.md) for procurement.

The updater offers only the newest full release. Mark a GitHub release as a **pre-release** to keep it out of automatic updates. Keep the asset names `QuickFind.exe` (portable copies) and `QuickFind-Setup-<version>.exe` (installed copies): the updater looks for those names.

### Code signing

An unsigned installer makes Windows SmartScreen show **"Windows protected your PC / Unknown publisher"**, and antivirus tools treat it as suspicious. The release workflow signs `QuickFind.exe` and the setup with [Azure Artifact Signing](https://azure.microsoft.com/products/artifact-signing) (formerly Trusted Signing, about US$10/month) whenever these repository secrets are set:

| Secret | Value |
|---|---|
| `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET` | An Entra ID app registration with the **Artifact Signing Certificate Profile Signer** role on the signing account |
| `AZURE_SIGNING_ENDPOINT` | The account's region endpoint, for example `https://eus.codesigning.azure.net/` |
| `AZURE_SIGNING_ACCOUNT` | Signing account name |
| `AZURE_CERT_PROFILE` | Public Trust certificate profile name |

Without them the release still builds, with a warning that it is unsigned. Individual developers currently qualify for Artifact Signing only in the USA and Canada. Elsewhere, an open-source project can apply for free signing through the [SignPath Foundation](https://signpath.org), or buy an OV certificate from a cloud-signing CA such as SSL.com eSigner or Certum and replace the two signing steps. The installer script also accepts a sign command (`/DSign=...`, see `installer/QuickFind.iss`) for signing a local build.

Distribute the installer that the workflow builds and signs, not a local unsigned build. A newly signed app still gains SmartScreen reputation gradually over its first downloads. If Microsoft Defender reports a false positive, submit the file at <https://www.microsoft.com/wdsi/filesubmission>.

#### macOS signing and notarizing

Gatekeeper blocks an app that is not signed with a Developer ID and notarized by Apple. The release workflow's macOS job does both when these are set (an Apple Developer Program membership is needed):

| Secret or variable | Value |
|---|---|
| `MACOS_CERTIFICATE_P12`, `MACOS_CERTIFICATE_PASSWORD` (secrets) | The **Developer ID Application** certificate and key, exported as .p12 and base64-encoded |
| `MACOS_SIGN_IDENTITY` (secret) | Its name, for example `Developer ID Application: Example Ltd (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` (secrets) | The Apple account, team id and an app-specific password, for `notarytool` |
| `MACOS_BUNDLE_ID` (variable) | The app's reverse-DNS id, for example `com.example.QuickFind` |

Without them the macOS job still builds, with a warning that the package is unsigned. Linux packages are not signed; the `SHA256SUMS-linux.txt` asset lists their checksums. The Linux and macOS jobs wait for the Windows job, so a GitHub Release is never published without `QuickFind.exe` and `QuickFind-Setup-<version>.exe`.

---

## Roadmap

- [ ] NTFS MFT / USN-journal indexing for near-instant first scans (run as administrator)
- [ ] Code-signed releases
- [ ] Installer and `winget` package
- [ ] Optional search result previews for more file types

Ideas and bug reports are welcome. Open an [issue](https://github.com/lakmina456/QuickFind/issues).

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). How the code fits together is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and changes are listed in [CHANGELOG.md](CHANGELOG.md).

---

## Star history

If QuickFind saves you time, a ⭐ helps other people find it.

<a href="https://star-history.com/#lakmina456/QuickFind&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=lakmina456/QuickFind&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=lakmina456/QuickFind&type=Date" />
    <img alt="Star history chart" src="https://api.star-history.com/svg?repos=lakmina456/QuickFind&type=Date" />
  </picture>
</a>

<div align="center">
<sub>Made with Rust for Windows.</sub>
</div>
