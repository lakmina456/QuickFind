# Design: one index per machine (plan item E7)

Status: **designed, not built.** The service needs a Windows machine with several user
accounts to develop and test against, which this work could not run. Everything below is
the agreed shape so the build can start without rework.

## Problem

Each user builds a full index of every fixed drive in their own profile. On a terminal
server with 50 users that is 50 full scans at every login and about 50 copies of the
index in memory (roughly 290 MB each, from the README benchmark).

## Shape

- **QuickFind Index service** (`QuickFindSvc`), a Windows service running as
  `LocalSystem`, installed only by the per-machine MSI (property `MACHINESERVICE=1`).
  It owns the scan, the NTFS change journal catch-up (`usn.rs`, P1) and the watcher, and
  keeps one index in memory.
- **The app** stays per user. At start it tries the service's pipe; when the service
  answers, the app does not scan, watch or keep its own index, and sends each search to
  the service. When the pipe is missing, the app works exactly as today.
- **The pipe:** `\\.\pipe\QuickFind.Index`, with a security descriptor that allows
  `Authenticated Users` to connect and nobody else. Requests and replies are length-prefixed
  JSON: `{query, sort, limit, offset}` in, `{total, rows:[{path, size, mtime, attrib}]}` out.
  The query string is parsed by the same `query.rs` inside the service.

## Permission trimming

A user must only see entries their own account could list.

1. The service calls `ImpersonateNamedPipeClient`, then `OpenThreadToken` and
   `RevertToSelf`, so it holds the caller's token for the rest of the request.
2. Results are trimmed by **folder**, not by file: for each distinct parent folder in a
   result page, `AccessCheck` against the folder's security descriptor for
   `FILE_LIST_DIRECTORY`. Folder answers are cached per (user SID, folder) for 5 minutes
   and dropped when the watcher sees a security change (`FILE_NOTIFY_CHANGE_SECURITY`).
3. Paging asks for more rows until the page is full or the index runs out, so trimming
   never shows a short page with "more" left.
4. Counts shown to the user (`total`) are counted after trimming, so no one learns how
   many hidden files match.

Security descriptors are read with `GetFileSecurityW` and cached by folder; one descriptor
read per folder per change keeps the cost close to the cost of the scan itself.

## What stays per user

History, bookmarks, settings, content-search folders (F1, read with the user's own rights
inside the app, never by the service) and the launcher. Content search over a service
index runs in the app, which opens each file as the user.

## Policies (ADMX)

- `UseMachineIndex` (on, off, not configured): off forces the per-user index even when the
  service is installed.
- The existing `ScanRoots` and `ExcludePaths` policies apply to the service.

## Risks

- A bug in trimming leaks file names across users. The trimming code gets its own test
  suite with fixture ACLs (deny ACEs, inherited ACEs, owner rights, `Everyone` read).
- The service runs as SYSTEM: it opens no file contents, takes no paths from clients
  except the query text, and refuses requests larger than 64 KB.

## Work, in order

1. Split `index.rs`/`scan.rs`/`search.rs` so they compile into a second binary
   (`quickfind-service.exe`) without egui.
2. Pipe server and client, with the app falling back to its own index.
3. Trimming with the folder cache, and its tests.
4. MSI component, `MACHINESERVICE` property, service recovery options.
5. Load test with 50 simulated sessions on one machine.
