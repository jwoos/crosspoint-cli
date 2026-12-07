# Handoff — current state

Updated: 2026-12-07. HEAD: `36b762a` (docs: WebDAV delete transport).

## What's shipped

Rust CLI (`crosspoint`) for the CrossPoint Reader webserver API:
`status` preflight, `file` (list/upload/download/rename/move/delete),
`directory` (list/create/delete with `--recursive` + final-component globs),
global `--timeout` (30s; 10-min bulk for transfers), `--dry-run`,
stderr logging (`-v`), `--via api|webdav` for deletes.
Details: `documents/cli-spec.md`. History: `documents/changelog.md`.

## Verification

`cargo test`: 49 passed, zero warnings. All tests run against a local
mock server; no device is touched.
Env note: this shell needs `DEVELOPER_DIR=/Library/Developer/CommandLineTools`
to link (`sudo xcodebuild -license` fixes it permanently).

## Open threads (need the device)

Wipe stands at 94/100; six refusals remain, all device-side:
- Empty-name listing entries (now skipped with a warning) + "folder not
  empty" parents (Noah, Thomas) — invisible/hidden content suspected.
- "Empty" dirs that won't drop (Cahalan, Kingsolver) — hidden files or
  wedged entries suspected.
- File-level 500s (Lerner epub; Morgan mojibake name with control bytes,
  likely unaddressable via JSON API).
- `(not found)` on just-listed files (Kingsolver, Morgan) — stale/ghost
  listing entries suspected.

Pending experiment: `--via webdav` A/B against the form handler, e.g.
`crosspoint --via webdav file delete "<failing path>"`.
Suggested diagnostics: `file download` readability test on failing epubs,
web UI show-hidden-files or SD-mount `ls -la`, check whether the failing
book is open on the reader.
