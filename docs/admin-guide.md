# QuickFind administrator guide

This guide is for IT teams that deploy and manage QuickFind on many PCs. It grows as the
enterprise plan lands; installer switches and the privacy statement are added in later steps.

## Policies

QuickFind reads its policies at start from:

- `HKLM\Software\Policies\QuickFind` (computer), then
- `HKCU\Software\Policies\QuickFind` (user).

When both set a value, the computer value wins. A value set by policy overrides the user's own
setting, shows greyed in Options with the note "Set by your organization (policy *Name*)", and is
never written into the user's settings file, so the user's choice comes back if the policy is removed.
Options has a **Reload** button that reads the policies again without a restart.

On macOS and Linux the same names are read from `/etc/quickfind/policy.json`, for example:

```json
{ "DisableUpdates": true, "Hotkey": "Ctrl+Alt+F", "ExcludeFolders": "/srv/private;node_modules" }
```

| Name | What it does |
|---|---|
| `DisableUpdates` | 1 turns off update checks and in-app updates |
| `UpdateFeedUrl` | Address of an internal update feed (same JSON as GitHub's latest-release API) |
| `PinVersion` | Never offer a version other than this one |
| `DisableContentSearch` | 1 turns off content: searches and the background reading of chosen folders, and deletes the content index |
| `DisableHistory` | 1 stops keeping search history |
| `Hotkey` | Global hotkey, e.g. Ctrl+Alt+Space; empty turns it off |
| `ExcludeFolders` | Folders left out of the index, separated by ; |
| `DrivesOff` | Drives left out of the index, e.g. D:;E: |
| `IncludeRemovable` | 1 indexes USB and network drives, 0 never does |
| `StartWithWindows` | 1 or 0 forces Start with Windows on or off |
| `DisableEventLog` | 1 stops writing errors to the Application event log |
| `DisableTelemetry` | 1 forces telemetry and crash upload off |
| `TelemetryEndpoint` | Address that receives opt-in telemetry and crash reports |
| `DisableCustomActions` | 1 hides user-defined actions |

### Updates on managed PCs

- `DisableUpdates` stops every check, download and install, including **Check now**.
- `UpdateFeedUrl` points QuickFind at an internal https address that answers like GitHub's
  latest-release API (`tag_name`, `body`, `html_url`, `published_at`, and `assets` with `name`,
  `browser_download_url`, `size` and `digest`). Downloads are accepted only from GitHub or from that
  feed's own host.
- `PinVersion` offers only that version (it can also move a copy back to it).
- Before an update runs, Windows checks its Authenticode signature. It must be valid and come from
  the same publisher as the running copy (release builds carry the publisher's name, from the
  `QUICKFIND_PUBLISHER` repository variable).
- A copy in Program Files that our own setup did not install (for example from an MSI) never replaces
  itself. The Software Update window says this copy cannot install the release, and your deployment
  tool installs the update.

`DisableCustomActions` set to 1 hides the custom actions users define in Options → Advanced and stops them from running.

### Usage counts and crash reports

Both are off by default and each user chooses in Options → Privacy. They can only be turned on when
there is somewhere to send them: set `TelemetryEndpoint` to an `https://` address that accepts a JSON
`POST` (any 2xx answer counts as received). Set `DisableTelemetry` to 1 to turn both off for everyone;
the options then show as locked. [DATA.md](DATA.md) lists exactly what each message holds.

Switches are `REG_DWORD` 1 or 0; text values are `REG_SZ`. `ExcludeFolders` and `DrivesOff`
are added to the user's own lists; the user can add more but cannot remove these.

### Group Policy and Intune templates

The repository's `admx/` folder holds `QuickFind.admx` and `en-US/QuickFind.adml`.

- **Group Policy:** copy `QuickFind.admx` to `%SystemRoot%\PolicyDefinitions` (or the domain's
  central store) and `QuickFind.adml` to its `en-US` folder. The settings appear under
  *Computer Configuration* and *User Configuration* > *Administrative Templates* > *QuickFind*.
- **Intune:** *Devices* > *Configuration* > *Import ADMX*, upload both files, then create a
  profile from *Templates* > *Imported Administrative templates*.

### Registry example

```
reg add "HKLM\Software\Policies\QuickFind" /v DisableUpdates /t REG_DWORD /d 1 /f
reg add "HKLM\Software\Policies\QuickFind" /v ExcludeFolders /t REG_SZ /d "C:\Restricted;node_modules" /f
```

## Copying a known-good setup

Set QuickFind up on one PC, then use **Tools → Options → Advanced → Export settings…**. The file is
plain text (`key=value` lines) and holds every option except what belongs to that PC alone (a skipped
update and whether the welcome page was seen). On another PC, **Import settings…** reads it back;
anything your policy sets still wins over the imported value. To roll the file out without a click,
copy it to `%LOCALAPPDATA%\QuickFind\settings.txt` before the first start.

## Installing on many PCs

Each release can carry four packages:

| Package | Installs to | Best for |
|---|---|---|
| `QuickFind-<version>-x64.msi` | Program Files, every user | Intune, Configuration Manager, Group Policy software install |
| `QuickFind-<version>-x64.msix` | Per user, managed by Windows | Intune line-of-business app, Microsoft Store for Business |
| `QuickFind-Setup-<version>.exe` | The user's own folder | People installing it themselves, winget |
| `QuickFind-windows-x64.zip` | Anywhere | Portable use |

The MSI and MSIX are built only when the release workflow has the repository variables
`MSI_UPGRADE_CODE` and `MSIX_PUBLISHER` set (see the README's release section).

### MSI properties

```
msiexec /i QuickFind-0.3.0-x64.msi /qn AUTOSTART=1 UPDATES=0 HOTKEY="Ctrl+Alt+F" EXPLORERMENU=0
```

| Property | Default | Effect |
|---|---|---|
| `AUTOSTART` | `0` | `1` starts QuickFind for every user at sign-in (HKLM Run key). |
| `UPDATES` | `1` | `0` writes the `DisableUpdates` policy, so the app never checks for updates. |
| `HOTKEY` | empty | Writes the `Hotkey` policy with these keys, for example `Ctrl+Alt+F`. |
| `EXPLORERMENU` | `1` | `0` leaves out "Search in QuickFind" on folders and drives in File Explorer. On Windows 11 it sits under Show more options. |

A copy installed by the MSI never replaces itself: it lives in Program Files, so updates come
from your deployment tool. Uninstall with `msiexec /x QuickFind-0.3.0-x64.msi /qn` or from
Settings > Apps. Settings and the saved file list stay in each user's own folder (see below).

### winget

```
winget install lakmina456.QuickFind
```

The release attaches `QuickFind-winget-manifests.zip` with the manifests for that version. Once
they are in the winget catalog, `winget upgrade` keeps copies up to date.

## Where data is kept

See [DATA.md](DATA.md) for every file and registry key QuickFind uses, and [SECURITY.md](SECURITY.md)
for the threat model.

## Documents for procurement

- [Privacy statement (draft)](PRIVACY.md)
- [Accessibility conformance report (draft)](vpat-draft.md)
- [Data handling](DATA.md) and [threat model](SECURITY.md)

## Planned for larger deployments

Two pieces are designed but not built yet. Neither is in this release.

- **One index per machine** for terminal servers and shared PCs, with each user seeing only what their account can open: [design](design/machine-service.md).
- **A file-server agent** that indexes shares once and answers clients, trimmed to each user's rights: [design](design/share-agent.md).
