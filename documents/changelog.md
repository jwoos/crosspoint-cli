# Changelog

All notable changes tracked here. See `documents/init.md` for the goal.

## Unreleased

- `crosspoint status` probes `GET /api/status`; `file`/`directory` ops
  preflight it and fail fast with host/port/timeout hints.
  Global `--timeout` default 30s for quick API calls; upload/download use a
  10-minute bulk timeout. See `documents/cli-spec.md`.
- Guiding prompt (`documents/init.md`) now requires tests for behavior
  changes and side-effect-free verification (no device mutations).
- Backfilled mock-server tests (24 green, no device touched).
- `directory delete --recursive` clears non-empty dirs depth-first;
  refuses `/`.
- `directory delete` expands final-component globs (`"/Books/draft-*"`)
  against a parent listing; 32 tests green.
- Root-level recursive glob (`/* --recursive`) is allowed (wipes device);
  bare `/` is still refused.
- `--dry-run` on all mutating commands (reads run, mutations skipped with a
  message); stderr request logging (info default, `-v` debug); 38 tests green.
- Deletes use the `paths` JSON-array form; recursive runs continue past
  failures and report all of them (44 tests green).
- Unnamed listing entries are skipped with a warning; firmware `"; "`
  error padding is trimmed from aggregated reports (44 tests green).
- `--via webdav` transport for deletes: one WebDAV DELETE per path
  instead of POST /delete (49 tests green).
- Added `documents/handoff.md` (current state + open device-side threads).
- Guiding prompt requires keeping `README.md` updated with overview and
  capabilities; `README.md` rewritten accordingly.

## 0.1.0 — 2026-12-07

- Added `documents/init.md`, `reference.md`, `cli-spec.md`.
- Scaffolded Rust CLI with `crosspoint file <cmd>` and
  `crosspoint directory <cmd>` subcommands.
