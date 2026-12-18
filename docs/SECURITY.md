# Security model

This is QuickFind's threat model: what it protects, from whom, and what it deliberately does not
try to do. Report a vulnerability privately to the maintainer (see README) rather than in a public issue.

## What QuickFind is

A per-user desktop program. It reads file-system metadata to build an index, searches it in memory,
optionally reads file contents (`content:` searches, preview), and starts other programs on request
(open, open with, run as administrator). It runs with the signed-in user's rights. It has no
service, no listening port, and no shared machine-wide data.

## Assets

1. **The index** (`index.bin`): the names of every file the user can see. Names alone can be
   sensitive (project names, people, medical or legal folders).
2. **Search history and saved searches.**
3. **The user's session**: QuickFind starts programs and can ask for elevation, so a flaw that lets
   someone steer it could run code as the user.
4. **The update channel**: a compromised update would run on every installed copy.

## Trust boundaries and threats

| # | Boundary | Threat | Mitigation | Status |
|---|---|---|---|---|
| T1 | Disk to program | A damaged or crafted `index.bin` crashes the program or causes out-of-bounds reads | Versioned format, SHA-256 trailer, count and bounds checks against file size, folder-id checks; a bad file is moved to `index.bad` and rebuilt | Done (0.3) |
| T2 | Disk to program | Crafted `settings.txt`, `history.txt`, `bookmarks.txt`, `opened.json` | Line-based parsing with defaults for anything unknown; no code or paths are executed from them | Existing |
| T3 | File contents to program | Huge or hostile files during `content:` search or preview | Content search reads at most 2 MB and skips binary files; preview reads one small block of text (60 lines) and images up to 30 MB; Rust memory safety; panics are caught per search | Done (0.3) |
| T4 | Network to program | Tampered update, or a fake release | HTTPS through WinHTTP with the system certificate store; only `https://github.com/` (or the policy feed's own host) download URLs accepted; size and SHA-256 must match the digest GitHub publishes (or `SHA256SUMS.txt`) or the file is discarded; releases are Authenticode-signed and CI refuses unsigned releases the Authenticode signature is checked with WinVerifyTrust before running and must match the running copy's publisher | Done |
| T5 | Other processes | Another program posts the "show yourself" message to the tray window | The message only restores the window; it carries no data | Accepted |
| T6 | Other processes | A second copy started with crafted command-line options | Options only prefill a search, filter or sort; none run programs or change files | Existing |
| T7 | User to OS | "Run as administrator" or "Open as administrator" used by mistake | Windows UAC prompt is always shown; QuickFind never stores elevated credentials | Existing |
| T8 | Same machine, other users | Reading another user's index or history | Data lives under the user's own `%LOCALAPPDATA%`, protected by its default ACL | Existing |
| T9 | Elevated runs | When QuickFind runs as administrator, the index may include names from folders the normal user cannot open, and that index is then saved in the user's profile | Documented; machine-wide service with per-user filtering planned (E7) | Open |
| T10 | Supply chain | A vulnerable, yanked or wrongly licensed crate | `cargo deny` in CI and before each release; SBOM attached to each release | Done (0.3) |
| T11 | Logs | Paths in logs or crash reports passed on by users | Logs stay local; no automatic upload; DATA.md lists what they contain | Done (0.3) |
| T12 | Telemetry | Usage counts or crash reports reveal what a user has on disk | Off by default; HTTPS only, to a policy or build-time address; counts carry no names, text or identifier; paths removed from crash reports before sending; `DisableTelemetry` policy | Done |
| T13 | Custom actions | A file name adds arguments to a user's command, or an imported settings file brings a harmful command | Commands run directly with no shell; each word is filled in on its own, so a file name stays one argument; import says how many actions it brought and where to check them; at most 20 files per run; `DisableCustomActions` policy | Done |
| T14 | Content index | Document text kept on disk, or a broken document crashes the reader | Only for folders the user picks; stored in the user's profile like the name index; deleted when the list is emptied or `DisableContentSearch` is set; Office files unpacked in Rust; other formats go through the installed IFilters only for a short list of document types | Partial: a faulty third-party IFilter runs inside QuickFind and can crash it |

## Out of scope

- Malware already running as the same user: it can read the index and history directly, and
  replace files QuickFind reads. QuickFind does not try to hide data from the user's own account.
- Physical access and offline disk access: use BitLocker.
- Hiding file names from the user who can already see them in Explorer.

## Hardening still planned

- A machine-wide indexing service that returns only results the asking user may open (E7).
