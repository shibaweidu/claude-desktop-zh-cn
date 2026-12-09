//! Read-only update discovery for the assistant itself, separate from Claude packages.
use anyhow::{ensure, Context, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
mod install;
pub use install::{mark_ready, run_helper_if_requested, UpdateProgress};

pub const REPOSITORY: &str = "https://github.com/shibaweidu/claude-desktop-zh-cn";
pub const RELEASE_PAGE: &str = "https://github.com/shibaweidu/claude-desktop-zh-cn/releases/latest";
const ENDPOINT: &str =
    "https://api.github.com/repos/shibaweidu/claude-desktop-zh-cn/releases/latest";
const LIMIT: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    assets: Vec<install::Asset>,
}
fn parse_release(body: &[u8], current: &str) -> Result<UpdateInfo> {
    let release: Release = serde_json::from_slice(body).context("助手版本信息格式无效")?;
    ensure!(
        !release.draft && !release.prerelease,
        "暂未发布可用的正式版本"
    );
    let latest = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .context("助手发布版本号无效")?;
    ensure!(latest.pre.is_empty(), "暂未发布可用的正式版本");
    let current_version = Version::parse(current)?;
    Ok(UpdateInfo {
        available: latest.cmp_precedence(&current_version).is_gt(),
        current_version: current.into(),
        latest_version: latest.to_string(),
    })
}

pub struct SelfUpdater {
    client: reqwest::Client,
    // Serialize requests and throttle repeated clicks, including failed requests.
    cache: tokio::sync::Mutex<Option<(Instant, std::result::Result<UpdateInfo, String>)>>,
    pending: std::sync::Mutex<Option<install::Prepared>>,
    download_gate: tokio::sync::Mutex<()>,
}
impl SelfUpdater {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent(concat!("ClaudeCnAssistant/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            cache: tokio::sync::Mutex::new(None),
            pending: std::sync::Mutex::new(None),
            download_gate: tokio::sync::Mutex::new(()),
        })
    }
    pub async fn check(&self) -> std::result::Result<UpdateInfo, String> {
        let mut cache = self.cache.lock().await;
        if let Some((at, result)) = &*cache {
            if at.elapsed() < Duration::from_secs(60) {
                return result.clone();
            }
        }
        let result = self.fetch().await.map_err(|e| format!("{e:#}"));
        *cache = Some((Instant::now(), result.clone()));
        result
    }
    async fn fetch(&self) -> Result<UpdateInfo> {
        let body = self.release_body().await?;
        parse_release(&body, env!("CARGO_PKG_VERSION"))
    }
    async fn release_body(&self) -> Result<Vec<u8>> {
        let mut response = self
            .client
            .get(ENDPOINT)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .context("无法连接助手更新服务，请稍后重试")?;
        ensure!(
            response.status().is_success(),
            "助手更新服务返回 HTTP {}，请稍后重试",
            response.status()
        );
        ensure!(
            response.content_length().unwrap_or(0) <= LIMIT as u64,
            "助手版本信息过大"
        );
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(body.len() + chunk.len() <= LIMIT, "助手版本信息过大");
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false}))
            .unwrap()
    }
    #[test]
    fn uses_numeric_semver_and_never_suggests_a_downgrade() {
        assert!(
            parse_release(&release("v0.10.0"), "0.9.0")
                .unwrap()
                .available
        );
        assert!(
            !parse_release(&release("v0.2.1"), "0.2.1")
                .unwrap()
                .available
        );
        assert!(
            !parse_release(&release("v0.2.0"), "0.2.1")
                .unwrap()
                .available
        );
        assert!(
            !parse_release(&release("v0.2.1+build2"), "0.2.1+build1")
                .unwrap()
                .available
        );
        assert!(
            parse_release(&release("v0.2.1"), "0.2.1-preview.1")
                .unwrap()
                .available
        );
    }
    #[test]
    fn rejects_unpublished_preview_and_invalid_versions() {
        for tag in ["v0.2.0-preview.3", "latest", "v0.2"] {
            assert!(parse_release(&release(tag), "0.2.1").is_err());
        }
        for flag in ["draft", "prerelease"] {
            let mut value: serde_json::Value = serde_json::from_slice(&release("v1.0.0")).unwrap();
            value[flag] = true.into();
            assert!(parse_release(&serde_json::to_vec(&value).unwrap(), "0.2.1").is_err());
        }
        assert!(parse_release(b"not json", "0.2.1").is_err());
    }
}
