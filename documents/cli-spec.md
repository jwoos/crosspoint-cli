# CLI Spec

Global: `crosspoint [--host <host>] [--port <port>] <file|directory> ...`
- Default host `crosspoint.local`, port `80`.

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
- `delete <path>...` → `POST /delete` (empty dirs only per device)

Notes: credential stores (`/.crosspoint/*.json`), `System Volume Information`,
`XTCache` are protected by the device. Non-empty dir delete is rejected.
See `documents/reference.md`.
