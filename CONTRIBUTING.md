# Contributing to QuickFind

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Reporting a bug

Open an issue with:

- Your Windows version and how you run QuickFind (portable exe or installer)
- What you searched for and what you expected
- The newest file in `%LOCALAPPDATA%\QuickFind\logs`, if there is one (check it for file names you'd rather not share)

For a security problem, follow [docs/SECURITY.md](docs/SECURITY.md) instead of opening a public issue.

## Making a change

Day-to-day work lands on `develop`. `main` is the released branch: merging `develop` into `main` runs CI and publishes a new version.

1. Fork the repo and create a branch from `develop`: `git checkout -b feature/my-idea`
2. Keep each commit to one change, with a message that says what it does.
3. Before you push, run local CI. The pre-push hook runs the same checks and blocks the push if any fail:

   ```
   .\scripts\install-hooks.ps1
   .\scripts\ci-local.ps1
   ```

   Those checks are the ones in `.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, the ignored search benchmark, and `cargo deny --all-features check`.

4. Open a pull request against `develop` that says what changed for someone using the app.

## Code style

- `rustfmt` settings live in `app/rustfmt.toml`.
- No new warnings; CI treats clippy warnings as errors.
- Keep the window thread free of disk and network work.
- New dependencies must pass `cargo deny check` (licences in `app/deny.toml`).
- Text people see in the app should be plain and short.

## Architecture

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the parts fit together.
