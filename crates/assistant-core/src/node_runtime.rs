//! User-local Node runtime. Never modifies PATH or installs a system package.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const ORIGIN: &str = "https://nodejs.org/dist";
const MAX_DOWNLOAD: u64 = 150 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeState {
    pub stage: String,
    pub message: String,
    pub downloaded: u64,
    pub total: u64,
}

pub struct NodeRuntime {
    root: PathBuf,
    gate: tokio::sync::Mutex<()>,
    state: Mutex<NodeState>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    version: String,
    sha256: String,
}

fn version(text: &str) -> Option<semver::Version> {
    let parsed = semver::Version::parse(text.trim().strip_prefix('v')?).ok()?;
    (parsed.major >= 22 && parsed.pre.is_empty()).then_some(parsed)
}

fn executable_name() -> &'static str {
    if cfg!(windows) {
        "node.exe"
    } else {
        "node"
    }
}

fn probe(path: &Path) -> Result<String> {
    // A file avoids blocking on full output pipes from a broken executable.
    let mut output = tempfile::tempfile()?;
    let mut command = Command::new(path);
    crate::hidden(&mut command);
    command
        .arg("--version")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .env_remove("ELECTRON_RUN_AS_NODE")
        .stdout(output.try_clone()?)
        .stderr(Stdio::null());
    let mut child = command.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Node.js 版本检测失败");
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Node.js 版本检测超时");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    output.seek(SeekFrom::Start(0))?;
    let mut text = String::new();
    output.take(1024).read_to_string(&mut text)?;
    version(&text).context("需要稳定版 Node.js 22 或更新版本")?;
    Ok(text.trim().to_owned())
}

fn digest(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn cached(root: &Path) -> Result<(PathBuf, String)> {
    let dir = root.join("runtime/node");
    let receipt: Receipt = serde_json::from_slice(&fs::read(dir.join("receipt.json"))?)?;
    ensure!(
        valid_hash(&receipt.sha256) && version(&receipt.version).is_some(),
        "运行时记录无效"
    );
    let path = dir.join(&receipt.sha256).join(executable_name());
    ensure!(digest(&path)? == receipt.sha256, "Node.js 文件校验失败");
    ensure!(probe(&path)? == receipt.version, "Node.js 版本与记录不符");
    Ok((path, receipt.version))
}

/// Used by the launcher too, so a failed background install never falls back to an old Node.
pub fn find_ready(root: &Path) -> Result<(PathBuf, String)> {
    if let Ok(ready) = cached(root) {
        return Ok(ready);
    }
    let mut candidates = Vec::new();
    if let Some(paths) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&paths)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(executable_name())),
        );
    }
    #[cfg(target_os = "macos")]
    candidates.extend([
        PathBuf::from("/opt/homebrew/bin/node"),
        PathBuf::from("/usr/local/bin/node"),
    ]);
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(dir).join("nodejs/node.exe"));
    }
    for path in candidates {
        if path.is_file() {
            if let Ok(v) = probe(&path) {
                return Ok((path, v));
            }
        }
    }
    bail!("Node.js 22+ 尚未准备好，请在运行环境提示中重试自动安装")
}

fn asset(version: &str, os: &str, arch: &str) -> Result<String> {
    ensure!(
        self::version(version).is_some_and(|v| v.major == 22),
        "Node.js 发布版本无效"
    );
    let arch = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => bail!("暂不支持此处理器的 Node.js 自动安装"),
    };
    match os {
        "windows" => Ok(format!("win-{arch}/node.exe")),
        "macos" => Ok(format!("node-{version}-darwin-{arch}.tar.gz")),
        _ => bail!("当前系统不支持 Node.js 自动安装"),
    }
}

fn checksum(text: &str, name: &str) -> Result<String> {
    let mut hashes = text.lines().filter_map(|line| {
        let parts: Vec<_> = line.split_whitespace().collect();
        (parts.len() == 2 && parts[1] == name && valid_hash(parts[0]))
            .then(|| parts[0].to_lowercase())
    });
    let hash = hashes.next().context("官方清单缺少运行时 SHA256")?;
    ensure!(hashes.next().is_none(), "官方清单包含重复记录");
    Ok(hash)
}

async fn metadata(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 4 * 1024 * 1024,
            "Node.js 元数据过大"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

impl NodeRuntime {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            gate: tokio::sync::Mutex::new(()),
            state: Mutex::new(NodeState {
                stage: "checking".into(),
                message: "正在检查 Node.js 运行环境…".into(),
                downloaded: 0,
                total: 0,
            }),
        }
    }
    pub fn state(&self) -> NodeState {
        self.state.lock().unwrap().clone()
    }
    fn update(&self, stage: &str, message: impl Into<String>, downloaded: u64, total: u64) {
        *self.state.lock().unwrap() = NodeState {
            stage: stage.into(),
            message: message.into(),
            downloaded,
            total,
        };
    }
    pub async fn ensure(&self) -> Result<PathBuf> {
        let _guard = self.gate.lock().await;
        self.update("checking", "正在检查 Node.js 运行环境…", 0, 0);
        let result = self.prepare().await;
        match result {
            Ok((path, v)) => {
                self.update("ready", format!("Node.js {v} 已就绪"), 0, 0);
                Ok(path)
            }
            Err(error) => {
                self.update("failed", format!("Node.js 自动准备失败：{error:#}。请检查网络后重试，或手动安装 Node.js 22+。"), 0, 0);
                Err(error)
            }
        }
    }
    async fn prepare(&self) -> Result<(PathBuf, String)> {
        let root = self.root.clone();
        if let Ok(ready) = tokio::task::spawn_blocking(move || find_ready(&root)).await? {
            return Ok(ready);
        }
        self.install().await
    }
    async fn install(&self) -> Result<(PathBuf, String)> {
        self.update(
            "downloading",
            "未检测到可用 Node.js，正在从官网下载运行时…",
            0,
            0,
        );
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()?;
        let releases: Vec<serde_json::Value> =
            serde_json::from_slice(&metadata(&client, &format!("{ORIGIN}/index.json")).await?)?;
        let v = releases
            .iter()
            .filter_map(|r| r["version"].as_str())
            .find(|v| version(v).is_some_and(|v| v.major == 22))
            .context("官方清单缺少 Node.js 22 稳定版")?
            .to_owned();
        let name = asset(&v, std::env::consts::OS, std::env::consts::ARCH)?;
        let sums = metadata(&client, &format!("{ORIGIN}/{v}/SHASUMS256.txt")).await?;
        let expected = checksum(std::str::from_utf8(&sums)?, &name)?;
        let dir = self.root.join("runtime/node");
        fs::create_dir_all(&dir)?;
        let mut download = tempfile::NamedTempFile::new_in(&dir)?;
        let mut response = client
            .get(format!("{ORIGIN}/{v}/{name}"))
            .send()
            .await?
            .error_for_status()?;
        let total = response.content_length().unwrap_or(0);
        ensure!(total <= MAX_DOWNLOAD, "Node.js 下载文件过大");
        let mut received = 0;
        let mut hash = Sha256::new();
        while let Some(chunk) = response.chunk().await? {
            received += chunk.len() as u64;
            ensure!(received <= MAX_DOWNLOAD, "Node.js 下载文件过大");
            hash.update(&chunk);
            download.write_all(&chunk)?;
            self.update(
                "downloading",
                format!("正在下载 Node.js {v}…"),
                received,
                total,
            );
        }
        ensure!(total == 0 || total == received, "Node.js 下载不完整");
        ensure!(
            format!("{:x}", hash.finalize()) == expected,
            "Node.js SHA256 校验失败，未安装下载文件"
        );
        download.as_file().sync_all()?;
        self.update(
            "installing",
            "校验通过，正在安装 Node.js 运行时…",
            received,
            total,
        );
        tokio::task::spawn_blocking(move || install_verified(&dir, download, &v, &name)).await?
    }
}

fn install_verified(
    dir: &Path,
    download: tempfile::NamedTempFile,
    v: &str,
    _name: &str,
) -> Result<(PathBuf, String)> {
    let mut binary = tempfile::NamedTempFile::new_in(dir)?;
    #[cfg(target_os = "macos")]
    {
        let prefix = _name
            .strip_suffix(".tar.gz")
            .context("无效 Node.js 压缩包名")?;
        let target = PathBuf::from(prefix).join("bin/node");
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(
            download.path(),
        )?));
        let mut found = false;
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.path()?.as_ref() != target {
                continue;
            }
            ensure!(
                !found && entry.header().entry_type().is_file() && entry.size() <= MAX_DOWNLOAD,
                "Node.js 压缩包中的可执行文件无效"
            );
            std::io::copy(&mut entry, &mut binary)?;
            found = true;
        }
        ensure!(found, "Node.js 压缩包缺少 bin/node");
        use std::os::unix::fs::PermissionsExt;
        binary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(target_os = "macos"))]
    std::io::copy(&mut fs::File::open(download.path())?, &mut binary)?;
    binary.as_file().sync_all()?;
    let hash = digest(binary.path())?;
    let destination = dir.join(&hash);
    fs::create_dir_all(&destination)?;
    let path = destination.join(executable_name());
    binary.persist(&path).map_err(|e| e.error)?;
    ensure!(probe(&path)? == v, "下载的 Node.js 版本与官方清单不符");
    let mut receipt = tempfile::NamedTempFile::new_in(dir)?;
    receipt.write_all(&serde_json::to_vec(&Receipt {
        version: v.into(),
        sha256: hash,
    })?)?;
    receipt.as_file().sync_all()?;
    receipt
        .persist(dir.join("receipt.json"))
        .map_err(|e| e.error)?;
    Ok((path, v.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_stable_node_22_or_newer() {
        for v in ["v22.0.0\n", "v24.13.0", "v23.1.0"] {
            assert!(version(v).is_some());
        }
        for v in ["v20.19.0", "v22.0.0-rc.1", "node 22", "v22.1.0/../../x"] {
            assert!(version(v).is_none());
        }
    }
    #[test]
    fn selects_platform_assets_and_rejects_unsupported_platforms() {
        assert_eq!(
            asset("v22.24.0", "windows", "x86_64").unwrap(),
            "win-x64/node.exe"
        );
        assert_eq!(
            asset("v22.24.0", "macos", "aarch64").unwrap(),
            "node-v22.24.0-darwin-arm64.tar.gz"
        );
        assert_eq!(
            asset("v22.24.0", "macos", "x86_64").unwrap(),
            "node-v22.24.0-darwin-x64.tar.gz"
        );
        assert!(asset("v22.24.0", "linux", "x86_64").is_err());
        assert!(asset("v22.24.0/../", "windows", "x86_64").is_err());
    }
    #[test]
    fn checksum_requires_exact_unique_filename_and_valid_hash() {
        let hash = "a".repeat(64);
        let line = format!("{hash}  win-x64/node.exe\n");
        assert_eq!(checksum(&line, "win-x64/node.exe").unwrap(), hash);
        assert!(checksum(&line, "win-arm64/node.exe").is_err());
        assert!(checksum(&(line.clone() + &line), "win-x64/node.exe").is_err());
        assert!(checksum("bad  win-x64/node.exe", "win-x64/node.exe").is_err());
    }
    #[test]
    fn corrupt_or_unsafe_cached_runtime_is_not_executed() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("runtime/node");
        fs::create_dir_all(&dir).unwrap();
        for hash in ["../outside".to_owned(), "a".repeat(64)] {
            fs::write(
                dir.join("receipt.json"),
                serde_json::to_vec(&Receipt {
                    version: "v22.24.0".into(),
                    sha256: hash,
                })
                .unwrap(),
            )
            .unwrap();
            assert!(cached(root.path()).is_err());
        }
    }
    // Explicit opt-in integration check: downloads only into an automatically cleaned temp directory.
    #[tokio::test]
    #[ignore = "requires access to nodejs.org"]
    async fn official_download_installs_and_reuses_verified_cache() {
        let root = tempfile::tempdir().unwrap();
        let service = NodeRuntime::new(root.path().to_owned());
        let ready = service.install().await.unwrap();
        assert_eq!(cached(root.path()).unwrap(), ready);
        assert_eq!(service.ensure().await.unwrap(), ready.0);
        assert_eq!(service.state().stage, "ready");
        fs::write(&ready.0, b"corrupt runtime").unwrap();
        assert!(cached(root.path()).is_err());
    }
}
