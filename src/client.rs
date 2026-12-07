use anyhow::{Context, Result, bail};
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

#[derive(Clone)]
pub struct Client {
    base: String,
    http: reqwest::blocking::Client,
    /// Long-timeout client for bulk transfers (upload/download), where the
    /// quick-API timeout would kill multi-MB book transfers over slow Wi-Fi.
    bulk: reqwest::blocking::Client,
}

/// Cap for bulk transfers (upload/download) since reqwest's timeout is total.
const BULK_TIMEOUT_SECS: u64 = 600;

impl Client {
    pub fn new_with_timeout(host: &str, port: u16, timeout_secs: u64) -> Self {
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
        Ok(res.json().context("invalid /api/status JSON")?)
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
        Ok(res.json().context("invalid /api/files JSON")?)
    }

    pub fn mkdir(&self, name: &str, path: &str) -> Result<String> {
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
        Ok(body)
    }

    pub fn rename(&self, path: &str, name: &str) -> Result<String> {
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
        Ok(body)
    }

    pub fn move_file(&self, path: &str, dest: &str) -> Result<String> {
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
        Ok(body)
    }

    pub fn delete(&self, paths: &[String]) -> Result<String> {
        let res = if paths.len() == 1 {
            self.http
                .post(format!("{}/delete", self.base))
                .form(&[("path", &paths[0])])
                .send()
                .context("POST /delete failed")?
        } else {
            let json = serde_json::to_string(paths).context("invalid paths")?;
            self.http
                .post(format!("{}/delete", self.base))
                .form(&[("paths", &json)])
                .send()
                .context("POST /delete failed")?
        };
        let status = res.status();
        let body = res.text().unwrap_or_default();
        if !status.is_success() {
            bail!("delete failed: HTTP {status}: {body}");
        }
        Ok(body)
    }

    pub fn upload(&self, local: &str, dest_dir: &str, overwrite: bool) -> Result<String> {
        let file_name = Path::new(local)
            .file_name()
            .context("local path has no file name")?
            .to_string_lossy()
            .to_string();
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
        Ok(body)
    }

    pub fn download(&self, remote_path: &str, output: Option<&str>) -> Result<String> {
        let res = self
            .bulk
            .get(format!("{}/download", self.base))
            .query(&[("path", remote_path)])
            .send()
            .context("GET /download failed")?;
        if !res.status().is_success() {
            bail!("download failed: HTTP {}", res.status());
        }
        let out = match output {
            Some(o) => o.to_string(),
            None => Path::new(remote_path)
                .file_name()
                .context("remote path has no file name; pass --output")?
                .to_string_lossy()
                .to_string(),
        };
        let mut file = std::fs::File::create(&out).with_context(|| format!("cannot create {out}"))?;
        let mut res = res;
        std::io::copy(&mut res, &mut file).context("failed writing download")?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;
    use serde_json::json;

    fn test_client(server: &MockServer) -> Client {
        Client::new_with_timeout("127.0.0.1", server.port(), 5)
    }

    #[test]
    fn base_url_format() {
        let c = Client::new_with_timeout("crosspoint.local", 80, 5);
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
    fn delete_single_uses_path_field() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/delete")
                .body_includes("path=%2Fa.txt");
            then.status(200).body("deleted");
        });
        let body = test_client(&server)
            .delete(&["/a.txt".to_string()])
            .unwrap();
        assert_eq!(mock.calls(), 1);
        assert_eq!(body, "deleted");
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

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("crosspoint-test-{}-{name}", std::process::id()))
    }

    #[test]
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
}
