# Reference

- Webserver API Endpoints (source of truth):
  `https://crosspointreader.com/docs#webserver-endpoints`
- Raw markdown:
  `https://raw.githubusercontent.com/crosspoint-reader/crosspoint-reader/master/docs/webserver-endpoints.md`
- Local summary: `documents/api-summary.md`

Key endpoints used by the CLI:
- `GET /api/files?path=` — list
- `GET /download?path=` — download
- `POST /upload?path=&overwrite=` (multipart `file=`) — upload
- `POST /mkdir` (`name`, `path`) — create dir
- `POST /rename` (`path`, `name`) — rename file
- `POST /move` (`path`, `dest`) — move file
- `POST /delete` (`path` | `paths` JSON array) — delete file or empty dir

Defaults: HTTP port 80, host `crosspoint.local` (or device IP).
WebSocket (port 81), WebDAV, UDP discovery (port 8134) are out of scope for now.
