# Where QuickFind keeps data

Everything is stored per user, under `%LOCALAPPDATA%\QuickFind` (usually
`C:\Users\<name>\AppData\Local\QuickFind`). If `LOCALAPPDATA` is not set, the user's temp folder is used
instead. Nothing is written to the program folder, to `HKLM`, or to other users' profiles.
On macOS the folder is `~/Library/Application Support/QuickFind`, and on Linux `$XDG_DATA_HOME/quickfind`
(usually `~/.local/share/quickfind`); the file names below are the same.

| File or key | What it holds | Sensitive? | How to remove |
|---|---|---|---|
| `index.bin` | Names, sizes, dates and attributes of every file and folder on the indexed drives, with a SHA-256 checksum | Yes: reveals file names | Delete the file; it is rebuilt on next start |
| `index.bad` | A damaged index set aside on load, kept for diagnosis | Same as `index.bin` | Delete |
| `content.idx` | Present only when folders are chosen under Options → Search → Read ahead of time: the paths and modification times of files in those folders and every word found in them | Yes: reveals document text | Remove the folders from the list (the file is deleted), or delete it |
| `journal.txt` | Present only when QuickFind runs as administrator on NTFS: each drive's change-journal number and position at the previous save, so the next start reads only what changed | No | Delete; the next start walks the drives |
| `settings.txt` | Options, window layout, columns, hotkey, excluded folders | Low (folder paths) | Delete to reset |
| `history.txt` | Recent searches (up to the history limit) | Medium: search terms | Options, or delete |
| `opened.json` | Up to 500 files opened from QuickFind, with how often and when, to rank them first | Medium: file paths | Kept, kept for the session or not at all, with search history; Clear history empties it |
| `bookmarks.txt` | Saved searches | Medium | Delete |
| `logs\quickfind.log` (+ `.1` to `.3`) | Start-up, indexing timings, warnings and errors; 1 MB each, 4 files at most | Low: may contain paths | Delete the folder |
| `logs\crash-*.txt` | Panic message, thread and stack trace; 10 kept | Low: may contain paths | Delete |
| `logs\crashed.flag` | Marks that the last run crashed, so the next start says so | No | Removed on next start |
| `last-build.txt` | Timings from `--build-index` diagnostics runs only | Low | Delete |
| `%TEMP%\QuickFind-update\` | A downloaded update, kept only after its SHA-256 matched the release | No | Removed after the update or on next start |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\QuickFind` | Present only when "Start with Windows" is on | No | Turn the option off |
| `HKLM` / `HKCU\Software\Policies\QuickFind` | Administrator policies; QuickFind only reads them | No | Group Policy |
| Application event log, source `QuickFind` | Warnings and errors (unless the DisableEventLog policy is set) | Low | Event Viewer |

## What leaves the machine

- **Update check:** a request to `api.github.com` for the latest release of the QuickFind repository,
  shortly after start and once a day while running, and the download of an update when the user chooses
  it. The request carries a User-Agent with the program name and version, nothing about the user or
  their files. Policy `DisableUpdates` stops it.
- **Usage counts, only if the user turns them on** (Options → Privacy, off by default): once a day
  while QuickFind runs, a JSON message with the program version, the operating system name and five
  counters (searches started, launcher opens, files opened, drag-outs, previews). It holds no file
  names, search text, paths, user or machine name, and no identifier, so two reports cannot be linked.
  "Show what is sent" on the same page shows the exact message.
- **Crash reports, only if the user turns them on:** a minute after start, each crash report in the
  logs folder is sent once with every drive, UNC and home-folder path replaced by `<path>`, then renamed
  to `crash-….sent.txt`.
- Both go only to the address set by policy `TelemetryEndpoint` or built into the copy
  (`QF_TELEMETRY_ENDPOINT` at build time), only over HTTPS. A copy with neither sends nothing and shows
  the two options greyed out. Policy `DisableTelemetry` turns both off and locks them.
- **Nothing else.**

## Uninstall

The installer removes the program. To remove all data as well, delete `%LOCALAPPDATA%\QuickFind`.
