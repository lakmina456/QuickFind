# Changelog

All notable changes to QuickFind. Versions follow [semantic versioning](https://semver.org).

## Unreleased

### Added
- While drives are scanned, the Windows taskbar button shows a progress bar and the title says Scanning, so the work is visible when QuickFind is minimized or in the background. A search that takes a moment, content reading and index catch-up use the same bar.

### Fixed
- Ctrl+A and Ctrl+C in the search box select and copy the query. With the result list focused they still select every result and copy the full path.

## 0.3.1

27 December 2026

### Fixed
- Clicking Update downloads and installs the new version inside QuickFind. The browser is not opened.
- A GitHub Release is published only after the Windows files are attached, so the updater can install them.
- CI format, Clippy and cargo-deny checks pass again. Unsigned Windows and macOS packages can be released when signing secrets are not configured.
- The v0.3.0 GitHub Release had no Windows files, because the Windows job refused to build unsigned. This release attaches `QuickFind.exe` and `QuickFind-Setup-0.3.1.exe`.

## 0.3.0

### Added
- Search from the command line: `QuickFind.exe --query "..."` prints matches, or JSON with `--json`.
- Pinned saved searches, opened with `Ctrl+1` to `Ctrl+9`, with import and export as JSON.
- Suggestions from earlier searches while typing; history can be kept, kept for this session only, or turned off.
- Zip is built in, and the last rename or move can be undone with `Ctrl+Z`.
- A welcome page on first start, with example searches.
- Zoom is remembered, and the theme can follow Windows.
- "Fit columns to results", and long folder paths shortened in the middle.
- Dates follow the Windows regional format.
- The global hotkey can be changed in Options.
- Log files, crash reports and Windows event log entries.
- Group Policy settings for managed PCs.
- Continuous integration, a supply-chain check and an SBOM in each release.
- Docs: data locations, threat model, architecture, contributing guide.
- Windows, Linux and macOS builds checked in continuous integration, with a search benchmark.
- Group Policy and Intune can lock settings, which Options shows with a lock; ADMX templates included.
- Updates are checked for a valid signature before they run; policy can turn updates off, pin a version or point to an internal feed.
- A per-machine MSI with documented properties, plus MSIX and winget templates.
- Screen reader names for every control, and a keyboard focus ring.
- Close spellings when few files match, and files you open often rank first.
- The hotkey opens a compact search box with the top 8 results (Tab for the full window).
- Drag results out to Explorer, Outlook or Teams.
- Word, Excel, PowerPoint and Outlook previews through the Windows preview handlers.
- Windows 11 snap layouts on the maximize button, and rounded window corners.
- Options has eight pages, a settings search, and settings export and import.
- Usage counts and crash reports that are off by default, can be turned on in Options > Privacy, show exactly what is sent, and can be forced off by policy.
- A draft privacy statement and accessibility conformance report (VPAT) for procurement.
- Your own actions, such as Open in VS Code, in the right-click menu and command palette.
- Search by picture size, song length, artist, album, author and title (`width:>1920`, `duration:>3:00`, `artist:...`).
- Folders you choose are read ahead of time, so `content:` answers at once, including Word, Excel, PowerPoint and PDF.
- Search in QuickFind on the File Explorer folder menu, and a jump from the launcher to a result's folder in an Open or Save dialog.
- Running as administrator, QuickFind catches up from the NTFS change journal at start instead of walking every drive.
- macOS (universal .dmg, Full Disk Access prompt, Homebrew cask) and Linux (.deb, .rpm, AppImage, .tar.gz, Flatpak manifest) packaging in the release workflow.
- Designs for a machine-wide index service and a file-share agent (not built yet).

### Changed
- The Windows installer now installs for all users under Program Files, asks a running copy to quit before upgrade, migrates away from the old per-user install, and can remove settings on uninstall.
- The status bar and empty screens say plainly what QuickFind is doing.
- The saved file list is checked before use; a damaged one is set aside and rebuilt.
- A crash inside one search no longer breaks later searches.
- Content search reads at most 2 MB of each file.
- Full releases refuse to build unsigned.
- Rename refuses to overwrite an existing file.
- A quieter, denser main window: one search row, flat file-type filters, neutral greys with the accent kept for focus and selection, more results on screen, and file names given the room before folder paths.
- Windows uses Segoe UI and the Windows 11 icons, so sizes and dates line up in columns.
- Size and date filters are dropdowns beside the file types, and each shows its choice.
- Search tabs appear once there are two or more; the inspector and row height are icon buttons.
- Narrow windows leave out whole columns instead of cutting them off.
- When Windows misses file changes, the affected folder is read again and the status bar says the index is catching up.
- Each file uses 8 bytes less memory, and memory is handed back to Windows while QuickFind is hidden.

### Fixed
- The Options window laid its settings out in one long row that ran off the screen.
- Icons were missing on computers without the Segoe icon font (Linux, macOS).

### Removed
- The old WPF prototype and development screenshots.
- Study files about another program (kept outside the repository).

## 0.2.1

The last release before the enterprise plan. See the GitHub Releases page for earlier notes.
