# CLI Spec

Global: `crosspoint [--host <host>] [--port <port>] [--timeout <secs>] [--dry-run] [--via api|webdav] [-v] <status|file|directory> ...`
- Default host `crosspoint.local`, port `80`, timeout `30s` (quick API calls).
- Upload/download use a 10-minute bulk timeout with the same connect timeout,
  so book transfers over slow Wi-Fi aren't killed mid-stream.
- Logs go to stderr (info by default, `RUST_LOG` overrides, `-v` for debug);
  results stay on stdout.
- `--dry-run`: reads still run (status preflight, listings for glob/recursive
  expansion) but no mutation is sent; each skipped action prints what it
  would have done.
- Every `file`/`directory` op first probes `GET /api/status` and fails fast
  with a clear message when the device is unreachable.

## `crosspoint status`

- `status` → `GET /api/status` (reachability probe; prints version/device/mode/ip).

## `crosspoint file <cmd>`

- `list [--path /]` → `GET /api/files?path=`
- `upload <local> [--path /] [--overwrite]` → `POST /upload`
- `download <remote-path> [--output <local>]` → `GET /download?path=`
- `rename --path <p> --name <n>` → `POST /rename`
- `move --path <p> --dest <dir>` → `POST /move`
- `delete <path>...` → `POST /delete` (`path` or `paths`)

## `crosspoint directory <cmd>`

- `list [--path /]` → `GET /api/files?path=` (dirs filtered client-side)
- `create --name <n> [--path /]` → `POST /mkdir`
- `delete <path>... [--recursive]` → `POST /delete` with the `paths`
  JSON-array form (unambiguous for names with `,` `&` etc.). Empty dirs
  only per device; `--recursive` clears contents depth-first first, refuses
  `/`. Recursive runs continue past failures and report all of them at the
  end (non-zero exit).
  Args with glob meta in the final component (`*?[{`) are expanded against
  a parent-dir listing, e.g. `"/Books/draft-*"`; quote them so the local
  shell passes them through. Meta in the dir portion and no-match patterns
  are errors. A root-level glob with `--recursive` (`/*`) wipes the device.
  Entries the device lists with empty names are skipped with a warning
  (they can never be addressed for deletion).
- Deletes default to `POST /delete`; `--via webdav` sends one WebDAV
  `DELETE /<url-encoded-path>` per path instead (different firmware code
  path — useful when the form handler rejects a path).

Notes: credential stores (`/.crosspoint/*.json`), `System Volume Information`,
`XTCache` are protected by the device. Non-empty dir delete is rejected.
See `documents/reference.md`.
