# Changelog

All notable changes tracked here. See `documents/init.md` for the goal.

## Unreleased

- `crosspoint status` probes `GET /api/status`; `file`/`directory` ops
  preflight it and fail fast with host/port/timeout hints.
  Global `--timeout` (default 5s). See `documents/cli-spec.md`.

## 0.1.0 — 2026-12-07

- Added `documents/init.md`, `reference.md`, `cli-spec.md`.
- Scaffolded Rust CLI with `crosspoint file <cmd>` and
  `crosspoint directory <cmd>` subcommands.
