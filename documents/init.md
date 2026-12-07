# Crosspoint CLI — Init

High-level goal: build a Rust CLI (`crosspoint`) that talks to
CrossPoint Reader devices over their webserver interface.

Scope for now:
- `crosspoint file <cmd>` — file ops (list, upload, download, rename, move, delete)
- `crosspoint directory <cmd>` — directory ops (list, create, delete)

Device API: HTTP port 80, host `crosspoint.local` by default (or device IP).
See `documents/reference.md` and `documents/cli-spec.md`.

Conventions:
- Keep `documents/` short and split by topic; cross-link freely.
- Atomic commits; track changes in `documents/changelog.md`.
- Keep `README.md` updated: high-level overview plus current capabilities.
- Tests are required: every behavior change ships with tests, and
  `cargo test` must pass before commit.
- Verify functionality by exercising it, but never make lasting changes:
  no creates, uploads, renames, moves, or deletes against a real device.
  Prefer local mock HTTP servers and pure unit tests; read-only probes
  (`status`, `list`) only, and only against a device the user approved.

Starting a session:
- Read this file, `documents/changelog.md` (history), and the specs
  (`cli-spec.md`, `reference.md`).
- If `documents/handoff.md` exists, read it and pick up its open threads.
  If not, load the context above, verify, then ask the user what to work on.
- Verify first: `DEVELOPER_DIR=/Library/Developer/CommandLineTools cargo test`
  (env works around the Xcode license link gate).
- Confirm the task before changing behavior.
