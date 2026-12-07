use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Deserialize)]
pub struct DeviceStatus {
    pub version: String,
    #[serde(default, rename = "firmwareFamily")]
    pub firmware_family: Option<String>,
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub rssi: Option<i64>,
    #[serde(default, rename = "freeHeap")]
    pub free_heap: Option<u64>,
    #[serde(default)]
    pub uptime: Option<u64>,
    #[serde(default)]
    pub device: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    #[serde(rename = "isDirectory")]
    pub is_directory: bool,
    #[serde(rename = "isEpub")]
    pub is_epub: bool,
}

/// Join a device dir path and an entry name from GET /api/files.
fn join_child(parent: &str, name: &str) -> String {
    format!("{}/{}", parent.trim_end_matches('/'), name)
}

/// One resolved delete target. Literals assume a dir (proven by listing in
/// recursive mode); glob matches carry the dir-ness seen in the listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteTarget {
    pub path: String,
    pub is_dir: bool,
}

/// If `pattern` holds glob meta (`*?[{`), split into parent dir + file-name
/// glob. Meta is only supported in the final component; the dir portion is
/// listed verbatim. Returns `None` for literal paths.
pub(crate) fn split_glob(
    pattern: &str,
) -> Result<Option<(String, globset::GlobMatcher)>> {
    const META: [char; 4] = ['*', '?', '[', '{'];
    let pattern = pattern.trim().trim_end_matches('/');
    if !pattern.contains(META) {
        return Ok(None);
    }
    let (parent, file_pat) = match pattern.rfind('/') {
        Some(i) => pattern.split_at(i),
        None => bail!("glob pattern must be absolute: {pattern}"),
    };
    let parent = if parent.is_empty() { "/" } else { parent };
    if parent.contains(META) {
        bail!("glob meta in directory portion is not supported: {pattern}");
    }
    let file_pat = file_pat.trim_start_matches('/');
    let matcher = globset::Glob::new(file_pat)
        .with_context(|| format!("invalid glob pattern: {pattern}"))?
        .compile_matcher();
    Ok(Some((parent.to_string(), matcher)))
}

/// Normalize a dir path for recursion; the device root can never be a target.
fn normalize_dir(path: &str) -> Result<String> {
    let dir = path.trim().trim_end_matches('/');
    if dir.is_empty() {
        bail!("refusing to recursively delete the device root \"/\"");
    }
    if !dir.starts_with('/') {
        bail!("directory path must be absolute: {path}");
    }
    Ok(dir.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Via {
    /// POST /delete with the `paths` JSON-array form.
    Api,
    /// One WebDAV DELETE per path (different firmware code path).
    Webdav,
}

#[derive(Clone)]
pub struct Client {
    base: String,
    http: reqwest::blocking::Client,
    /// Long-timeout client for bulk transfers (upload/download), where the
    /// quick-API timeout would kill multi-MB book transfers over slow Wi-Fi.
    bulk: reqwest::blocking::Client,
    dry_run: bool,
    via: Via,
}

/// Cap for bulk transfers (upload/download) since reqwest's timeout is total.
const BULK_TIMEOUT_SECS: u64 = 600;

impl Client {
    pub fn new_with_timeout(host: &str, port: u16, timeout_secs: u64, dry_run: bool, via: Via) -> Self {
        let short = Duration::from_secs(timeout_secs.max(1));
        let http = reqwest::blocking::Client::builder()
            .timeout(short)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        let bulk = reqwest::blocking::Client::builder()
            .connect_timeout(short)
            .timeout(Duration::from_secs(BULK_TIMEOUT_SECS))
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        Self {
            base: format!("http://{host}:{port}"),
            http,
            bulk,
            dry_run,
            via,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    /// Reachability probe: GET /api/status.
    pub fn status(&self) -> Result<DeviceStatus> {
        let res = self
            .http
            .get(format!("{}/api/status", self.base))
            .send()
            .context("GET /api/status failed")?;
        if !res.status().is_success() {
            bail!("status failed: HTTP {}", res.status());
        }
        let status: DeviceStatus = res.json().context("invalid /api/status JSON")?;
        tracing::info!("GET /api/status -> version {}", status.version);
        Ok(status)
    }

    pub fn list(&self, path: &str) -> Result<Vec<FileEntry>> {
        let res = self
            .http
            .get(format!("{}/api/files", self.base))
            .query(&[("path", path)])
            .send()
            .context("GET /api/files failed")?;
        if !res.status().is_success() {
            bail!("list failed: HTTP {}", res.status());
        }
        let entries: Vec<FileEntry> = res.json().context("invalid /api/files JSON")?;
        tracing::info!("GET /api/files path={path} -> {} entries", entries.len());
        Ok(entries)
    }

    pub fn mkdir(&self, name: &str, path: &str) -> Result<String> {
        if self.dry_run {
            return Ok(format!("dry-run: would create dir {name} in {path}"));
        }
        let res = self
            .http
            .post(format!("{}/mkdir", self.base))
            .form(&[("name", name), ("path", path)])
            .send()
            .context("POST /mkdir failed")?;
        let status = res.status();
        let body = res.text().unwrap_or_default();
        if !status.is_success() {
            bail!("mkdir failed: HTTP {status}: {body}");
        }
        tracing::info!("POST /mkdir name={name} path={path}");
        Ok(body)
    }

    pub fn rename(&self, path: &str, name: &str) -> Result<String> {
        if self.dry_run {
            return Ok(format!("dry-run: would rename {path} to {name}"));
        }
        let res = self
            .http
            .post(format!("{}/rename", self.base))
            .form(&[("path", path), ("name", name)])
            .send()
            .context("POST /rename failed")?;
        let status = res.status();
        let body = res.text().unwrap_or_default();
        if !status.is_success() {
            bail!("rename failed: HTTP {status}: {body}");
        }
        tracing::info!("POST /rename {path} -> {name}");
        Ok(body)
    }

    pub fn move_file(&self, path: &str, dest: &str) -> Result<String> {
        if self.dry_run {
            return Ok(format!("dry-run: would move {path} to {dest}"));
        }
        let res = self
            .http
            .post(format!("{}/move", self.base))
            .form(&[("path", path), ("dest", dest)])
            .send()
            .context("POST /move failed")?;
        let status = res.status();
        let body = res.text().unwrap_or_default();
        if !status.is_success() {
            bail!("move failed: HTTP {status}: {body}");
        }
        tracing::info!("POST /move {path} -> {dest}");
        Ok(body)
    }

    /// Delete paths via the configured transport (`--via`): the `paths`
    /// JSON-array form, or one WebDAV DELETE per path.
    pub fn delete(&self, paths: &[String]) -> Result<String> {
        if self.dry_run {
            return Ok(format!(
                "dry-run: would delete {} path(s): {}",
                paths.len(),
                paths.join(", ")
            ));
        }
        match self.via {
            Via::Api => self.delete_via_api(paths),
            Via::Webdav => self.delete_via_dav(paths),
        }
    }

    fn delete_via_api(&self, paths: &[String]) -> Result<String> {
        let json = serde_json::to_string(paths).context("invalid paths")?;
        let res = self
            .http
            .post(format!("{}/delete", self.base))
            .form(&[("paths", &json)])
            .send()
            .context("POST /delete failed")?;
        let status = res.status();
        // The firmware appends "; " to error bodies; trim it so aggregated
        // multi-failure reports stay readable.
        let body: String = res
            .text()
            .unwrap_or_default()
            .trim_end_matches(&[';', ' ', '\n', '\r', '\t'][..])
            .to_owned();
        if !status.is_success() {
            bail!("delete failed: HTTP {status}: {body}");
        }
        tracing::info!("POST /delete ({} path(s))", paths.len());
        Ok(body)
    }

    /// Percent-encode a device path segment-wise for WebDAV request lines.
    /// Everything outside unreserved characters is escaped, so `,`, `&`,
    /// spaces, CJK, and control bytes travel as raw `%XX` octets.
    fn dav_url(&self, path: &str) -> String {
        const SEGMENT: &percent_encoding::AsciiSet =
            &percent_encoding::NON_ALPHANUMERIC
                .remove(b'-')
                .remove(b'_')
                .remove(b'.')
                .remove(b'~');
        let encoded: Vec<String> = path
            .split('/')
            .map(|seg| {
                percent_encoding::utf8_percent_encode(seg, SEGMENT).to_string()
            })
            .collect();
        format!("{}{}", self.base, encoded.join("/"))
    }

    /// One WebDAV DELETE per path. Success is any 2xx (typically 204).
    fn delete_via_dav(&self, paths: &[String]) -> Result<String> {
        for p in paths {
            let url = self.dav_url(p);
            let res = self
                .http
                .delete(&url)
                .send()
                .with_context(|| format!("WebDAV DELETE {p} failed"))?;
            let status = res.status();
            let body = res.text().unwrap_or_default();
            if !status.is_success() {
                bail!("WebDAV DELETE {p} failed: HTTP {status}: {body}");
            }
            tracing::info!("WebDAV DELETE {p}");
        }
        Ok(format!("WebDAV DELETE ({} path(s))", paths.len()))
    }

    /// Depth-first delete of a directory tree. The device only deletes empty
    /// folders, so contents (files and subdirs) go first, then the dir itself.
    /// Child failures don't abort siblings; they're aggregated into the
    /// returned error so one bad entry can't sink the whole tree.
    pub fn remove_dir_all(&self, path: &str) -> Result<String> {
        let dir = normalize_dir(path)?;
        tracing::debug!("entering {dir}");
        let mut files = 0;
        let mut dirs = 0;
        let mut errors: Vec<String> = Vec::new();
        for entry in self.list(&dir)? {
            if entry.name.trim().is_empty() {
                tracing::warn!(
                    "skipping unnamed entry in {dir} (device listed an empty name)"
                );
                continue;
            }
            let child = join_child(&dir, &entry.name);
            let outcome: Result<()> = if entry.is_directory {
                self.remove_dir_all(&child).map(|_| ())
            } else {
                self.delete(std::slice::from_ref(&child)).map(|_| ())
            };
            match outcome {
                Ok(()) => {
                    if entry.is_directory {
                        dirs += 1;
                    } else {
                        files += 1;
                    }
                }
                Err(e) => errors.push(format!("{child}: {e:#}")),
            }
        }
        match self.delete(std::slice::from_ref(&dir)) {
            Ok(_) => dirs += 1,
            Err(e) => errors.push(format!("{dir}: {e:#}")),
        }
        if errors.is_empty() {
            Ok(if self.dry_run {
                format!("dry-run: would remove {dir}: {files} file(s), {dirs} dir(s)")
            } else {
                format!("removed {dir}: {files} file(s), {dirs} dir(s)")
            })
        } else {
            Err(anyhow!(
                "partially removed {dir} ({files} file(s), {dirs} dir(s)): {}",
                errors.join("; ")
            ))
        }
    }

    /// Delete resolved targets. Non-recursive is one batched POST; recursive
    /// walks each target but continues past failures and reports them all.
    /// Returns Err (non-zero exit) if anything failed.
    pub fn delete_targets(
        &self,
        targets: &[DeleteTarget],
        recursive: bool,
    ) -> Result<String> {
        if !recursive {
            let all: Vec<String> = targets.iter().map(|t| t.path.clone()).collect();
            return self.delete(&all);
        }
        let mut ok = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for t in targets {
            let outcome = if t.is_dir {
                self.remove_dir_all(&t.path)
            } else {
                self.delete(std::slice::from_ref(&t.path))
            };
            match outcome {
                Ok(msg) => {
                    tracing::info!("{msg}");
                    ok += 1;
                }
                Err(e) => {
                    tracing::error!("failed {}: {:#}", t.path, e);
                    failures.push(format!("{}: {e:#}", t.path));
                }
            }
        }
        if failures.is_empty() {
            Ok(format!("removed {ok} target(s)"))
        } else {
            Err(anyhow!(
                "removed {ok} target(s), {} failed: {}",
                failures.len(),
                failures.join("; ")
            ))
        }
    }

    /// Resolve `directory delete` args to concrete targets. Args with glob
    /// meta in the final component are expanded against a parent-dir listing;
    /// literals pass through (assumed dirs). A glob with no matches is an
    /// error. Note: a root-level glob (`/*`) with `--recursive` wipes the
    /// device — that is explicit user intent.
    pub fn resolve_delete_targets(
        &self,
        patterns: &[String],
    ) -> Result<Vec<DeleteTarget>> {
        let mut targets = Vec::new();
        for pattern in patterns {
            match split_glob(pattern)? {
                None => targets.push(DeleteTarget {
                    path: pattern.clone(),
                    is_dir: true,
                }),
                Some((parent, matcher)) => {
                    let before = targets.len();
                    for entry in self.list(&parent)? {
                        if entry.name.trim().is_empty() {
                            tracing::warn!(
                                "skipping unnamed entry in {parent} (device listed an empty name)"
                            );
                            continue;
                        }
                        if matcher.is_match(&entry.name) {
                            targets.push(DeleteTarget {
                                path: join_child(&parent, &entry.name),
                                is_dir: entry.is_directory,
                            });
                        }
                    }
                    let matched = targets.len() - before;
                    if matched == 0 {
                        bail!("no matches for pattern: {pattern}");
                    }
                    tracing::info!(
                        "pattern {pattern:?} matched {matched} target(s) in {parent}"
                    );
                }
            }
        }
        targets.sort_by(|a, b| a.path.cmp(&b.path));
        targets.dedup_by(|a, b| a.path == b.path);
        Ok(targets)
    }

    pub fn upload(&self, local: &str, dest_dir: &str, overwrite: bool) -> Result<String> {
        let file_name = Path::new(local)
            .file_name()
            .context("local path has no file name")?
            .to_string_lossy()
            .to_string();
        let len = std::fs::metadata(local)
            .with_context(|| format!("cannot read local file: {local}"))?
            .len();
        if self.dry_run {
            return Ok(format!(
                "dry-run: would upload {local} ({len} bytes) to {dest_dir} (overwrite={overwrite})"
            ));
        }
        let part = reqwest::blocking::multipart::Part::file(local)
            .with_context(|| format!("cannot read local file: {local}"))?
            .file_name(file_name);
        let form = reqwest::blocking::multipart::Form::new().part("file", part);
        let overwrite = if overwrite { "1" } else { "0" };
        let res = self
            .bulk
            .post(format!("{}/upload", self.base))
            .query(&[("path", dest_dir), ("overwrite", overwrite)])
            .multipart(form)
            .send()
            .context("POST /upload failed")?;
        let status = res.status();
        let body = res.text().unwrap_or_default();
        if !status.is_success() {
            bail!("upload failed: HTTP {status}: {body}");
        }
        tracing::info!("POST /upload {local} -> {dest_dir} (overwrite={overwrite})");
        Ok(body)
    }

    pub fn download(&self, remote_path: &str, output: Option<&str>) -> Result<String> {
        let out = match output {
            Some(o) => o.to_string(),
            None => Path::new(remote_path)
                .file_name()
                .context("remote path has no file name; pass --output")?
                .to_string_lossy()
                .to_string(),
        };
        if self.dry_run {
            return Ok(format!("dry-run: would download {remote_path} to {out}"));
        }
        let res = self
            .bulk
            .get(format!("{}/download", self.base))
            .query(&[("path", remote_path)])
            .send()
            .context("GET /download failed")?;
        if !res.status().is_success() {
            bail!("download failed: HTTP {}", res.status());
        }
        let mut file = std::fs::File::create(&out).with_context(|| format!("cannot create {out}"))?;
        let mut res = res;
        let bytes = std::io::copy(&mut res, &mut file).context("failed writing download")?;
        tracing::info!("GET /download {remote_path} -> {out} ({bytes} bytes)");
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;
    use serde_json::json;

    fn test_client(server: &MockServer) -> Client {
        Client::new_with_timeout("127.0.0.1", server.port(), 5, false, Via::Api)
    }

    fn dry_client(server: &MockServer) -> Client {
        Client::new_with_timeout("127.0.0.1", server.port(), 5, true, Via::Api)
    }

    fn dav_client(server: &MockServer) -> Client {
        Client::new_with_timeout("127.0.0.1", server.port(), 5, false, Via::Webdav)
    }

    #[test]
    fn base_url_format() {
        let c = Client::new_with_timeout("crosspoint.local", 80, 5, false, Via::Api);
        assert_eq!(c.base_url(), "http://crosspoint.local:80");
    }

    #[test]
    fn status_parses_full_payload() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(GET).path("/api/status");
            then.status(200).json_body(json!({
                "version": "1.0.0",
                "firmwareFamily": "crosspoint",
                "ip": "192.168.1.100",
                "mode": "STA",
                "rssi": -45,
                "freeHeap": 123456,
                "uptime": 3600,
                "device": "X4"
            }));
        });
        let s = test_client(&server).status().unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(s.version, "1.0.0");
        assert_eq!(s.firmware_family.as_deref(), Some("crosspoint"));
        assert_eq!(s.ip.as_deref(), Some("192.168.1.100"));
        assert_eq!(s.mode.as_deref(), Some("STA"));
        assert_eq!(s.rssi, Some(-45));
        assert_eq!(s.free_heap, Some(123456));
        assert_eq!(s.uptime, Some(3600));
        assert_eq!(s.device.as_deref(), Some("X4"));
    }

    #[test]
    fn status_tolerates_minimal_payload() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/api/status");
            then.status(200).json_body(json!({"version": "9.9.9"}));
        });
        let s = test_client(&server).status().unwrap();
        assert_eq!(s.version, "9.9.9");
        assert!(s.device.is_none() && s.mode.is_none());
    }

    #[test]
    fn status_errors_on_http_failure() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/api/status");
            then.status(500);
        });
        let err = test_client(&server).status().unwrap_err();
        assert!(format!("{err:#}").contains("status failed"));
    }

    #[test]
    fn list_parses_entries_and_sends_path() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Books");
            then.status(200).json_body(json!([
                {"name": "MyBook.epub", "size": 1234567, "isDirectory": false, "isEpub": true},
                {"name": "Notes", "size": 0, "isDirectory": true, "isEpub": false}
            ]));
        });
        let entries = test_client(&server).list("/Books").unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "MyBook.epub");
        assert!(entries[0].is_epub && !entries[0].is_directory);
        assert!(entries[1].is_directory && !entries[1].is_epub);
    }

    #[test]
    fn list_errors_on_http_failure() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/api/files");
            then.status(404);
        });
        let err = test_client(&server).list("/").unwrap_err();
        assert!(format!("{err:#}").contains("list failed"));
    }

    #[test]
    fn mkdir_sends_form_fields() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/mkdir")
                .body_includes("name=NewFolder")
                .body_includes("path=%2F");
            then.status(200).body("created");
        });
        let body = test_client(&server).mkdir("NewFolder", "/").unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "created");
    }

    #[test]
    fn rename_sends_form_fields() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/rename")
                .body_includes("path=%2FBooks%2Fold.epub")
                .body_includes("name=new.epub");
            then.status(200).body("renamed");
        });
        let body = test_client(&server)
            .rename("/Books/old.epub", "new.epub")
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "renamed");
    }

    #[test]
    fn move_sends_form_fields() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/move")
                .body_includes("path=%2FBooks%2Fmybook.epub")
                .body_includes("dest=%2FRead");
            then.status(200).body("moved");
        });
        let body = test_client(&server)
            .move_file("/Books/mybook.epub", "/Read")
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "moved");
    }

    #[test]
    fn delete_always_uses_paths_json_field() {
        let server = MockServer::start();
        let array = server.mock(|when, then| {
            when.method(POST).path("/delete").body_includes("paths=");
            then.status(200).body("deleted");
        });
        let single = server.mock(|when, then| {
            when.method(POST)
                .path("/delete")
                .body_includes("path=%2F");
            then.status(200).body("deleted");
        });
        let body = test_client(&server)
            .delete(&["/a.txt".to_string()])
            .unwrap();
        assert_eq!(array.calls(), 1);
        assert_eq!(single.calls(), 0);
        assert_eq!(body, "deleted");
    }

    #[test]
    fn delete_transmits_comma_names_intact() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/delete")
                .body_includes("Cahalan");
            then.status(200).body("deleted");
        });
        let body = test_client(&server)
            .delete(&["/Cahalan, Susannah".to_string()])
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "deleted");
    }

    #[test]
    fn dav_url_encodes_segments() {
        let c = Client::new_with_timeout("h", 80, 5, false, Via::Api);
        assert_eq!(c.dav_url("/a.txt"), "http://h:80/a.txt");
        assert_eq!(
            c.dav_url("/Morgan, Richard/a b.epub"),
            "http://h:80/Morgan%2C%20Richard/a%20b.epub"
        );
        assert_eq!(c.dav_url("/x/é"), "http://h:80/x/%C3%A9");
    }

    #[test]
    fn delete_via_webdav_sends_one_delete_per_path() {
        let server = MockServer::start();
        let first = server.mock(|when, then| {
            when.method(DELETE).path("/a.txt");
            then.status(204);
        });
        let second = server.mock(|when, then| {
            when.method(DELETE).path("/B/c.txt");
            then.status(204);
        });
        let msg = dav_client(&server)
            .delete(&["/a.txt".to_string(), "/B/c.txt".to_string()])
            .unwrap();
        assert_eq!(first.calls(), 1);
        assert_eq!(second.calls(), 1);
        assert!(msg.contains("WebDAV DELETE") && msg.contains("2 path(s)"));
    }

    #[test]
    fn delete_via_webdav_reports_http_errors() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(DELETE).path("/gone.txt");
            then.status(404).body("nope");
        });
        let err = dav_client(&server)
            .delete(&["/gone.txt".to_string()])
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("WebDAV DELETE") && msg.contains("404"));
    }

    #[test]
    fn dry_run_skips_webdav_delete() {
        let server = MockServer::start();
        let dav = server.mock(|when, then| {
            when.method(DELETE);
            then.status(204);
        });
        let c = Client::new_with_timeout("127.0.0.1", server.port(), 5, true, Via::Webdav);
        let msg = c.delete(&["/a.txt".to_string()]).unwrap();
        assert!(msg.contains("dry-run"));
        assert_eq!(dav.calls(), 0);
    }

    #[test]
    fn delete_multi_uses_paths_json_field() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST).path("/delete").body_includes("paths=");
            then.status(200).body("deleted 2");
        });
        let body = test_client(&server)
            .delete(&["/a.txt".to_string(), "/b.txt".to_string()])
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "deleted 2");
    }

    #[test]
    fn delete_errors_include_device_body() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(400).body("not empty");
        });
        let err = test_client(&server)
            .delete(&["/Docs".to_string()])
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("delete failed") && msg.contains("not empty"));
    }

    #[test]
    fn delete_trims_device_error_padding() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(500)
                .body("Failed to delete some items: /X (deletion failed); ");
        });
        let err = test_client(&server)
            .delete(&["/X".to_string()])
            .unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.ends_with("(deletion failed)"));
        assert!(!msg.contains("; ;"));
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("crosspoint-test-{}-{name}", std::process::id()))
    }    #[test]
    fn upload_sends_file_and_overwrite_flag() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/upload")
                .query_param("path", "/Books")
                .query_param("overwrite", "1");
            then.status(200)
                .body("File uploaded successfully: book.txt");
        });
        let local = temp_path("upload.txt");
        std::fs::write(&local, "book contents").unwrap();
        let body = test_client(&server)
            .upload(local.to_str().unwrap(), "/Books", true)
            .unwrap();
        let _ = std::fs::remove_file(&local);
        assert_eq!(mock.calls(), 1);
        assert!(body.contains("File uploaded successfully"));
    }

    #[test]
    fn download_writes_body_to_output() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(GET)
                .path("/download")
                .query_param("path", "/Books/a.txt");
            then.status(200).body("hello device");
        });
        let out = temp_path("download.txt");
        let _ = std::fs::remove_file(&out);
        let saved = test_client(&server)
            .download("/Books/a.txt", Some(out.to_str().unwrap()))
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(saved, out.to_str().unwrap());
        assert_eq!(std::fs::read(&out).unwrap(), b"hello device");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn join_child_handles_root_and_nested_parents() {
        assert_eq!(join_child("/", "a.txt"), "/a.txt");
        assert_eq!(join_child("/Books", "a.txt"), "/Books/a.txt");
        assert_eq!(join_child("/Books/", "Sub"), "/Books/Sub");
    }

    #[test]
    fn normalize_dir_accepts_explicit_folders() {
        assert_eq!(normalize_dir("/Docs").unwrap(), "/Docs");
        assert_eq!(normalize_dir("/Docs/").unwrap(), "/Docs");
    }

    #[test]
    fn normalize_dir_rejects_root_and_relative() {
        assert!(normalize_dir("/").is_err());
        assert!(normalize_dir("").is_err());
        assert!(normalize_dir("Docs").is_err());
    }

    #[test]
    fn remove_dir_all_deletes_depth_first() {
        let server = MockServer::start();
        let list_docs = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs");
            then.status(200).json_body(json!([
                {"name": "Sub", "size": 0, "isDirectory": true, "isEpub": false},
                {"name": "a.txt", "size": 3, "isDirectory": false, "isEpub": false}
            ]));
        });
        let list_sub = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs/Sub");
            then.status(200).json_body(json!([
                {"name": "b.txt", "size": 3, "isDirectory": false, "isEpub": false}
            ]));
        });
        let deletes = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        let summary = test_client(&server).remove_dir_all("/Docs").unwrap();
        assert_eq!(list_docs.calls(), 1);
        assert_eq!(list_sub.calls(), 1);
        // b.txt, Sub, a.txt, Docs — files, subdir, then the dir itself.
        assert_eq!(deletes.calls(), 4);
        assert!(summary.contains("/Docs") && summary.contains("1 file(s)"));
    }

    #[test]
    fn remove_dir_all_refuses_root_without_touching_device() {
        let server = MockServer::start();
        let lists = server.mock(|when, then| {
            when.method(GET).path("/api/files");
            then.status(200).json_body(json!([]));
        });
        let deletes = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        for root in ["/", "", "   "] {
            assert!(test_client(&server).remove_dir_all(root).is_err());
        }
        assert_eq!(lists.calls(), 0);
        assert_eq!(deletes.calls(), 0);
    }

    #[test]
    fn split_glob_passes_literals_through() {
        assert!(split_glob("/Docs").unwrap().is_none());
        assert!(split_glob("/").unwrap().is_none());
    }

    #[test]
    fn split_glob_splits_parent_and_file_pattern() {
        let (parent, matcher) = split_glob("/Books/draft-*").unwrap().unwrap();
        assert_eq!(parent, "/Books");
        assert!(matcher.is_match("draft-1.epub"));
        assert!(!matcher.is_match("final.epub"));
    }

    #[test]
    fn split_glob_rejects_relative_and_dir_meta() {
        assert!(split_glob("draft-*").is_err());
        assert!(split_glob("/Bo*/draft-*").is_err());
        assert!(split_glob("/Books/[").is_err());
    }

    #[test]
    fn resolve_literal_needs_no_http() {
        let server = MockServer::start();
        let lists = server.mock(|when, then| {
            when.method(GET).path("/api/files");
            then.status(200).json_body(json!([]));
        });
        let targets = test_client(&server)
            .resolve_delete_targets(&["/Docs".to_string()])
            .unwrap();
        assert_eq!(
            targets,
            vec![DeleteTarget {
                path: "/Docs".to_string(),
                is_dir: true
            }]
        );
        assert_eq!(lists.calls(), 0);
    }

    #[test]
    fn resolve_glob_expands_against_parent_listing() {
        let server = MockServer::start();
        let lists = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Books");
            then.status(200).json_body(json!([
                {"name": "draft-1.epub", "size": 10, "isDirectory": false, "isEpub": true},
                {"name": "draft-notes", "size": 0, "isDirectory": true, "isEpub": false},
                {"name": "final.epub", "size": 20, "isDirectory": false, "isEpub": true}
            ]));
        });
        let targets = test_client(&server)
            .resolve_delete_targets(&["/Books/draft-*".to_string()])
            .unwrap();
        assert_eq!(lists.calls(), 1);
        assert_eq!(
            targets,
            vec![
                DeleteTarget {
                    path: "/Books/draft-1.epub".to_string(),
                    is_dir: false
                },
                DeleteTarget {
                    path: "/Books/draft-notes".to_string(),
                    is_dir: true
                },
            ]
        );
    }

    #[test]
    fn resolve_glob_with_no_matches_is_an_error() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET).path("/api/files");
            then.status(200).json_body(json!([]));
        });
        let err = test_client(&server)
            .resolve_delete_targets(&["/Books/draft-*".to_string()])
            .unwrap_err();
        assert!(format!("{err:#}").contains("no matches"));
    }

    #[test]
    fn resolve_root_glob_expands_when_allowed() {
        let server = MockServer::start();
        let lists = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/");
            then.status(200).json_body(json!([
                {"name": "Books", "size": 0, "isDirectory": true, "isEpub": false},
                {"name": "a.txt", "size": 3, "isDirectory": false, "isEpub": false}
            ]));
        });
        let targets = test_client(&server)
            .resolve_delete_targets(&["/*".to_string()])
            .unwrap();
        assert_eq!(lists.calls(), 1);
        assert_eq!(
            targets,
            vec![
                DeleteTarget {
                    path: "/Books".to_string(),
                    is_dir: true
                },
                DeleteTarget {
                    path: "/a.txt".to_string(),
                    is_dir: false
                },
            ]
        );
    }

    #[test]
    fn remove_dir_all_continues_past_child_failure() {
        // Failing mock first: httpmock serves the first matching mock, so
        // the "bad" deletes 500 while everything else succeeds.
        let server = MockServer::start();
        let failing = server.mock(|when, then| {
            when.method(POST)
                .path("/delete")
                .body_includes("bad");
            then.status(500).body("boom");
        });
        let ok = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs");
            then.status(200).json_body(json!([
                {"name": "bad", "size": 0, "isDirectory": true, "isEpub": false}
            ]));
        });
        server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs/bad");
            then.status(200).json_body(json!([
                {"name": "x.txt", "size": 1, "isDirectory": false, "isEpub": false}
            ]));
        });
        let err = test_client(&server).remove_dir_all("/Docs").unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("partially removed") && msg.contains("x.txt"));
        // x.txt, /Docs/bad, and /Docs were all attempted despite failures.
        assert_eq!(failing.calls(), 2);
        assert_eq!(ok.calls(), 1);
    }

    #[test]
    fn delete_targets_continues_across_targets() {
        let server = MockServer::start();
        let failing = server.mock(|when, then| {
            when.method(POST)
                .path("/delete")
                .body_includes("Bad");
            then.status(500).body("boom");
        });
        let ok = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        for dir in ["/Good", "/Bad"] {
            server.mock(move |when, then| {
                when.method(GET)
                    .path("/api/files")
                    .query_param("path", dir);
                then.status(200).json_body(json!([]));
            });
        }
        let targets = vec![
            DeleteTarget {
                path: "/Good".to_string(),
                is_dir: true,
            },
            DeleteTarget {
                path: "/Bad".to_string(),
                is_dir: true,
            },
        ];
        let err = test_client(&server)
            .delete_targets(&targets, true)
            .unwrap_err();
        assert!(format!("{err:#}").contains("/Bad"));
        // /Good was still removed even though /Bad failed.
        assert_eq!(ok.calls(), 1);
        assert_eq!(failing.calls(), 1);
    }

    #[test]
    fn remove_dir_all_skips_empty_names() {
        let server = MockServer::start();
        let deletes = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs");
            then.status(200).json_body(json!([
                {"name": "", "size": 0, "isDirectory": false, "isEpub": false},
                {"name": "a.txt", "size": 3, "isDirectory": false, "isEpub": false}
            ]));
        });
        let summary = test_client(&server).remove_dir_all("/Docs").unwrap();
        // a.txt + /Docs only: no doomed delete of "/Docs/" was attempted.
        assert_eq!(deletes.calls(), 2);
        assert!(summary.contains("1 file(s)"));
    }

    #[test]
    fn resolve_glob_skips_empty_names() {
        let server = MockServer::start();
        server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/B");
            then.status(200).json_body(json!([
                {"name": "", "size": 0, "isDirectory": false, "isEpub": false},
                {"name": "x", "size": 0, "isDirectory": true, "isEpub": false}
            ]));
        });
        let targets = test_client(&server)
            .resolve_delete_targets(&["/B/*".to_string()])
            .unwrap();
        assert_eq!(
            targets,
            vec![DeleteTarget {
                path: "/B/x".to_string(),
                is_dir: true
            }]
        );
    }

    #[test]
    fn dry_run_delete_makes_no_requests() {
        let server = MockServer::start();
        let deletes = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        let msg = dry_client(&server)
            .delete(&["/a.txt".to_string(), "/b.txt".to_string()])
            .unwrap();
        assert!(msg.contains("dry-run") && msg.contains("/a.txt"));
        assert_eq!(deletes.calls(), 0);
    }

    #[test]
    fn dry_run_mkdir_rename_move_make_no_requests() {
        let server = MockServer::start();
        let posts = server.mock(|when, then| {
            when.method(POST);
            then.status(200).body("ok");
        });
        let c = dry_client(&server);
        assert!(c.mkdir("N", "/").unwrap().contains("dry-run"));
        assert!(c.rename("/a", "b").unwrap().contains("dry-run"));
        assert!(c.move_file("/a", "/D").unwrap().contains("dry-run"));
        assert_eq!(posts.calls(), 0);
    }

    #[test]
    fn dry_run_upload_checks_file_but_skips_http() {
        let server = MockServer::start();
        let uploads = server.mock(|when, then| {
            when.method(POST).path("/upload");
            then.status(200).body("uploaded");
        });
        let local = temp_path("dryrun.txt");
        std::fs::write(&local, "contents").unwrap();
        let msg = dry_client(&server)
            .upload(local.to_str().unwrap(), "/Books", false)
            .unwrap();
        let _ = std::fs::remove_file(&local);
        assert!(msg.contains("dry-run") && msg.contains("8 bytes"));
        assert_eq!(uploads.calls(), 0);
    }

    #[test]
    fn dry_run_download_writes_nothing() {
        let server = MockServer::start();
        let downloads = server.mock(|when, then| {
            when.method(GET).path("/download");
            then.status(200).body("bytes");
        });
        let out = temp_path("dryrun-out.txt");
        let _ = std::fs::remove_file(&out);
        let msg = dry_client(&server)
            .download("/Books/a.txt", Some(out.to_str().unwrap()))
            .unwrap();
        assert!(msg.contains("dry-run"));
        assert_eq!(downloads.calls(), 0);
        assert!(!out.exists());
    }

    #[test]
    fn dry_run_remove_dir_all_lists_but_never_deletes() {
        let server = MockServer::start();
        let lists = server.mock(|when, then| {
            when.method(GET)
                .path("/api/files")
                .query_param("path", "/Docs");
            then.status(200).json_body(json!([
                {"name": "a.txt", "size": 3, "isDirectory": false, "isEpub": false}
            ]));
        });
        let deletes = server.mock(|when, then| {
            when.method(POST).path("/delete");
            then.status(200).body("deleted");
        });
        let summary = dry_client(&server).remove_dir_all("/Docs").unwrap();
        assert_eq!(lists.calls(), 1);
        assert_eq!(deletes.calls(), 0);
        assert!(summary.contains("dry-run") && summary.contains("/Docs"));
    }
}
