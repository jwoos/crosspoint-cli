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
