# Provenance

This file records where QuickFind's design and code came from. It is a factual record for the
project owner and their lawyer, not a legal statement. Any clean-room or non-infringement statement
is for the owner to make after legal review.

## What the repository used to hold

Up to version 0.2.1 the repository also held the working files of a study of another Windows
file-search program (its installed executable was examined without running it):

- `investigation.cany/` (evidence, findings, journals), `capture/`, `checks/`, `inbox/`, `pinned/`
- `craft.json`, `feed.json`, `questions.json`, `usage.json`, `build-activity.log`, `agent-session.jsonl`
- `app/MECHANICS.md` and `app/mechanics.json`, a sheet of observed behaviour with addresses in that program
- reference screenshots of that program in `app/shots/` (the rest of that folder, development screenshots, was removed in the clean-up too)
- source comments that pointed to function addresses in that program

## What changed on the `enterprise-plan` branch

- The earlier WPF prototype in `app/dotnet/` was removed; the Rust app replaced it. A copy is kept outside the repository with the other removed files.

- All of the files above were removed from the working tree. A copy is kept outside the repository
  for the owner's records.
- Source comments that referred to the other program or its addresses were reworded to describe
  QuickFind's own behaviour.
- `.gitignore` now keeps these files out.

## What is still open (owner's decisions)

1. **Git history.** The removed files are still in the repository's history on GitHub. Purging them
   needs a history rewrite and a force push, which changes every commit id and affects anyone with a
   clone. Whether to do this is the owner's call, ideally with their lawyer.
2. **Behavioural overlap.** Parts of QuickFind's search syntax, command-line options and size bands
   were modelled on the other program's documented and observed behaviour, and the study notes list
   functions from its executable. This record cannot show how closely any QuickFind code follows
   them. Whether any remaining overlap (code, names, syntax, defaults) needs changing is for legal
   review.
3. **Statement.** If a clean-room statement is wanted for customers, it should be written and signed
   by the owner after that review.

## Third-party assets

- Fonts: Instrument Sans and JetBrains Mono, both under the SIL Open Font License 1.1.
- Rust crates: see `app/Cargo.lock`; licence checks run in CI with `cargo deny` (see `app/deny.toml`).
