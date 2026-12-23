//! Finds the newest release on GitHub and downloads files from it.

use anyhow::{Context, ensure};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/spoerkfabian-oss/Ambiton/releases/latest";
/// Files from anywhere else are ignored.
const DOWNLOADS: &str = "https://github.com/spoerkfabian-oss/Ambiton/releases/download/";
const MAX_DOWNLOAD_BYTES: u64 = 500_000_000;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Release {
    pub(super) build: u64,
    pub(super) notes: String,
    pub(super) assets: Vec<Asset>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Asset {
    pub(super) name: String,
    pub(super) url: String,
    /// Lower-case hex, as published by GitHub.
    pub(super) sha256: String,
}

impl Release {
    pub(super) fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Reads GitHub's answer. Files without a checksum or from another address are
/// left out, so they can never be installed.
fn parse_release(json: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let build = v["tag_name"]
        .as_str()?
        .strip_prefix("build-")?
        .parse()
        .ok()?;
    let assets = v["assets"]
        .as_array()?
        .iter()
        .filter_map(|a| {
            let url = a["browser_download_url"].as_str()?;
            url.starts_with(DOWNLOADS).then_some(())?;
            Some(Asset {
                name: a["name"].as_str()?.to_owned(),
                url: url.to_owned(),
                sha256: a["digest"]
                    .as_str()?
                    .strip_prefix("sha256:")?
                    .to_ascii_lowercase(),
            })
        })
        .collect();
    Some(Release {
        build,
        notes: v["body"].as_str().unwrap_or_default().trim().to_owned(),
        assets,
    })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent("Ambiton")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Per read, not in total: a slow download may take its time, but a dead
        // connection must not block forever, or Cancel would have no effect.
        .timeout_per_read(Some(Duration::from_secs(20)))
        .build()
        .into()
}

pub(super) fn fetch_latest() -> anyhow::Result<Release> {
    let body = agent()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_to_string()?;
    parse_release(&body).context("the newest release is not an Ambiton build")
}

#[derive(Default)]
pub(super) struct Progress {
    pub(super) done: AtomicU64,
    pub(super) total: AtomicU64,
    pub(super) cancel: AtomicBool,
}

/// Downloads `asset` to `file` and checks it. A bad download is deleted.
pub(super) fn download(asset: &Asset, file: &Path, progress: &Progress) -> anyhow::Result<()> {
    let result = download_unchecked(asset, file, progress);
    if result.is_err() {
        let _ = std::fs::remove_file(file);
    }
    result
}

fn download_unchecked(asset: &Asset, file: &Path, progress: &Progress) -> anyhow::Result<()> {
    let mut response = agent().get(&asset.url).call()?;
    let total = response.body().content_length().unwrap_or(0);
    progress.total.store(total, Ordering::Relaxed);
    let mut body = response
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD_BYTES)
        .reader();
    let mut out = std::fs::File::create(file)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 16];
    loop {
        ensure!(!progress.cancel.load(Ordering::Relaxed), "cancelled");
        let n = body.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
    }
    out.sync_all()?;
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(
        got == asset.sha256,
        "the download is damaged (wrong checksum), please try again"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_release_and_drops_untrusted_files() {
        let json = r#"{"tag_name": "build-42", "body": "Fix\n", "assets": [
            {"name": "good", "digest": "sha256:ABC", "browser_download_url":
             "https://github.com/spoerkfabian-oss/Ambiton/releases/download/build-42/good"},
            {"name": "no checksum", "digest": null, "browser_download_url":
             "https://github.com/spoerkfabian-oss/Ambiton/releases/download/build-42/x"},
            {"name": "elsewhere", "digest": "sha256:ABC",
             "browser_download_url": "https://example.com/x"}]}"#;
        let r = parse_release(json).unwrap();
        assert_eq!((r.build, r.notes.as_str()), (42, "Fix"));
        assert_eq!(r.assets.len(), 1);
        assert_eq!(r.assets[0].sha256, "abc");
        assert!(parse_release(&json.replace("build-42", "v1.0")).is_none());
        assert!(parse_release("not json").is_none());
    }
}
