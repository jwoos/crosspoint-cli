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
