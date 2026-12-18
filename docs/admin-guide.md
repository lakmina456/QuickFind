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
| `DisableContentSearch` | 1 turns off content: searches |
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
  itself; it shows the release page only, and your deployment tool installs the update.

`DisableTelemetry`,
`TelemetryEndpoint` and `DisableCustomActions` are reserved for features planned for 1.0 and have no effect yet.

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

## Where data is kept

See [DATA.md](DATA.md) for every file and registry key QuickFind uses, and [SECURITY.md](SECURITY.md)
for the threat model.
