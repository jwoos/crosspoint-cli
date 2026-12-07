# crosspoint-cli

Rust CLI for interacting with CrossPoint Reader e-ink devices over their
webserver interface (HTTP port 80, `crosspoint.local` by default or the IP
shown on the device screen).

## Capabilities

- `crosspoint status` — reachability probe (`GET /api/status`). Every
  `file`/`directory` command preflights it and fails fast with host, port,
  and timeout hints.
- `crosspoint file <cmd>` — `list`, `upload`, `download`, `rename`,
  `move`, `delete`.
- `crosspoint directory <cmd>` — `list`, `create`, `delete`. `delete`
  takes `--recursive` (depth-first clear; refuses bare `/`) and
  final-component globs, e.g. `"/Books/draft-*"` (quote them so the local
  shell passes them through).
- Timeouts: global `--timeout` (default 30s) for quick calls; 10-minute
  bulk timeout (same connect timeout) for `upload`/`download`.
- Safety/visibility: global `--dry-run` (reads run, mutations print what
  they would do); stderr logs at info by default (`RUST_LOG` overrides,
  `-v` for debug); `--via webdav` switches deletes to one WebDAV DELETE
  per path instead of `POST /delete`.

## Examples

```bash
crosspoint status --host 192.168.4.1
crosspoint file list --path /Books
crosspoint file upload book.epub --path /Books --overwrite
crosspoint directory delete "/Books/draft-*" --recursive
crosspoint --dry-run directory delete "/Books/draft-*" --recursive
```

Details: `documents/cli-spec.md`. Endpoint reference:
`documents/reference.md`. Changes: `documents/changelog.md`.
