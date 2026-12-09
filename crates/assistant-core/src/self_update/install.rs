use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Deserialize)]
pub(super) struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub stage: String,
    pub downloaded: u64,
    pub total: u64,
    pub version: String,
}
#[derive(Serialize, Deserialize)]
struct Plan {
    target: PathBuf,
    payload: PathBuf,
    backup: PathBuf,
    executable_hash: String,
}
pub(super) struct Prepared {
    directory: tempfile::TempDir,
    plan: Plan,
}
const MAX_PACKAGE: u64 = 200 * 1024 * 1024;
const HELPER: &str = if cfg!(windows) {
    "assistant-update-helper.exe"
} else {
    "assistant-update-helper"
};

fn hash_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn executable(root: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        root.join("Contents/MacOS/claude-cn-assistant")
    } else {
        root.into()
    }
}
fn target() -> Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    #[cfg(target_os = "macos")]
    {
        let app = exe
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .context("请从 Applications 中运行助手")?;
        ensure!(
            app.extension().is_some_and(|ext| ext == "app") && executable(app) == exe,
            "请将助手应用移出安装映像后再升级"
        );
        return Ok(app.into());
    }
    #[cfg(not(target_os = "macos"))]
    Ok(exe)
}
fn asset_name(version: &str) -> Result<String> {
    let suffix = if cfg!(all(windows, target_arch = "x86_64")) {
        "windows-x64.exe"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-apple-silicon.tar.gz"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-intel.tar.gz"
    } else {
        anyhow::bail!("此平台暂不支持助手内升级");
    };
    Ok(format!("ClaudeDesktop-CN-Assistant-v{version}-{suffix}"))
}
fn expected_hash(asset: &Asset) -> Result<&str> {
    let digest = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .context("发布文件缺少 SHA256，暂不能自动升级")?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "发布文件 SHA256 无效"
    );
    ensure!(
        asset.size > 0 && asset.size <= MAX_PACKAGE,
        "升级文件大小无效"
    );
    Ok(digest)
}
fn package_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("ClaudeCnAssistant/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() < 5
                && url.scheme() == "https"
                && matches!(
                    url.host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.error("升级文件重定向不受信任")
            }
        }))
        .build()?)
}

impl SelfUpdater {
    pub async fn download(&self, notify: impl Fn(UpdateProgress)) -> Result<UpdateProgress> {
        let _guard = self.download_gate.try_lock().context("升级包正在下载")?;
        *self.pending.lock().unwrap() = None;
        let body = self.release_body().await?;
        let info = parse_release(&body, env!("CARGO_PKG_VERSION"))?;
        ensure!(info.available, "当前已是最新版本，无需升级");
        let release: Release = serde_json::from_slice(&body)?;
        let name = asset_name(&info.latest_version)?;
        let asset = release
            .assets
            .iter()
            .find(|a| a.name == name)
            .context("此版本尚未提供本机平台的直接升级包")?;
        let expected = expected_hash(asset)?;
        let target = target()?;
        let directory = tempfile::Builder::new()
            .prefix(".claude-assistant-update-")
            .tempdir_in(target.parent().context("程序目录无效")?)
            .context("无法写入程序所在目录，请将助手移到可写目录后重试")?;
        let package = directory.path().join("package");
        let mut output = fs::File::create(&package)?;
        let mut progress = UpdateProgress {
            stage: "downloading".into(),
            downloaded: 0,
            total: asset.size,
            version: info.latest_version.clone(),
        };
        notify(progress.clone());
        let url = format!(
            "{REPOSITORY}/releases/download/v{}/{name}",
            info.latest_version
        );
        let mut response = package_client()?
            .get(url)
            .send()
            .await?
            .error_for_status()?;
        let mut last = Instant::now();
        while let Some(chunk) = response.chunk().await? {
            progress.downloaded += chunk.len() as u64;
            ensure!(progress.downloaded <= asset.size, "升级文件大小超过预期");
            output.write_all(&chunk)?;
            if last.elapsed() >= Duration::from_millis(150) {
                notify(progress.clone());
                last = Instant::now();
            }
        }
        output.sync_all()?;
        drop(output);
        ensure!(
            progress.downloaded == asset.size,
            "升级文件未下载完整，请重试"
        );
        progress.stage = "verifying".into();
        notify(progress.clone());
        ensure!(
            hash_file(&package)?.eq_ignore_ascii_case(expected),
            "升级文件 SHA256 不匹配，未替换当前程序"
        );
        let payload = unpack(&package, directory.path(), &info.latest_version)?;
        let plan = Plan {
            executable_hash: hash_file(&executable(&payload))?,
            target,
            payload,
            backup: directory.path().join("previous"),
        };
        fs::copy(std::env::current_exe()?, directory.path().join(HELPER))?;
        fs::write(
            directory.path().join("plan.json"),
            serde_json::to_vec(&plan)?,
        )?;
        *self.pending.lock().unwrap() = Some(Prepared { directory, plan });
        progress.stage = "ready".into();
        notify(progress.clone());
        Ok(progress)
    }
    pub fn start_install(&self) -> Result<()> {
        let mut pending = self.pending.lock().unwrap();
        let prepared = pending.as_ref().context("请先下载并校验升级包")?;
        ensure!(
            hash_file(&executable(&prepared.plan.payload))? == prepared.plan.executable_hash,
            "升级包已变化，请重新下载"
        );
        let mut command = Command::new(prepared.directory.path().join(HELPER));
        command
            .arg("--apply-assistant-update")
            .arg(prepared.directory.path().join("plan.json"));
        quiet(&mut command);
        command
            .spawn()
            .context("无法启动更新程序，当前助手未退出")?;
        // The helper owns this directory until replacement and restart finish.
        let _ = pending.take().unwrap().directory.keep();
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
fn unpack(package: &Path, root: &Path, _version: &str) -> Result<PathBuf> {
    let mut header = [0; 2];
    fs::File::open(package)?.read_exact(&mut header)?;
    ensure!(&header == b"MZ", "升级包不是 Windows 可执行程序");
    let payload = root.join("payload.exe");
    fs::rename(package, &payload)?;
    Ok(payload)
}
#[cfg(target_os = "macos")]
fn unpack(package: &Path, root: &Path, version: &str) -> Result<PathBuf> {
    let extract = root.join("extracted");
    fs::create_dir(&extract)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(package)?));
    let mut total = 0u64;
    for (count, entry) in archive.entries()?.enumerate() {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        ensure!(
            count < 5000
                && path.components().all(|c| matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )),
            "升级包路径无效"
        );
        ensure!(
            entry.header().entry_type().is_file() || entry.header().entry_type().is_dir(),
            "升级包包含不支持的链接"
        );
        total = total.checked_add(entry.size()).context("升级包过大")?;
        ensure!(total <= MAX_PACKAGE * 3, "升级包解压大小超过限制");
        ensure!(entry.unpack_in(&extract)?, "升级包路径越界");
    }
    let apps: Vec<_> = fs::read_dir(&extract)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .collect();
    ensure!(apps.len() == 1, "升级包必须包含唯一助手应用");
    let payload = apps[0].clone();
    let plist = crate::macos::plist(&payload.join("Contents/Info.plist"))?;
    ensure!(
        plist["CFBundleIdentifier"] == "community.claudecn.assistant"
            && plist["CFBundleShortVersionString"] == version,
        "升级应用身份或版本不匹配"
    );
    ensure!(executable(&payload).is_file(), "升级应用缺少主程序");
    Ok(payload)
}
fn quiet(command: &mut Command) {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
}
fn verify_plan(root: &Path, plan: &Plan) -> Result<()> {
    ensure!(
        root.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(".claude-assistant-update-")),
        "更新目录无效"
    );
    ensure!(
        plan.target.parent() == root.parent() && plan.target != root,
        "更新目标不在程序目录"
    );
    ensure!(
        plan.backup == root.join("previous") && !plan.backup.exists(),
        "备份位置无效或已存在"
    );
    ensure!(
        plan.payload.canonicalize()?.starts_with(root) && plan.payload != root,
        "升级包位置无效"
    );
    ensure!(
        !fs::symlink_metadata(&plan.target)?.file_type().is_symlink(),
        "更新目标不能是符号链接"
    );
    ensure!(
        hash_file(&executable(&plan.payload))? == plan.executable_hash,
        "升级程序校验失败"
    );
    Ok(())
}
fn replace_and_launch(plan: &Plan, launch: impl Fn(&Path) -> Result<()>) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match fs::rename(&plan.target, &plan.backup) {
            Ok(()) => break,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(250)),
            Err(e) => return Err(e).context("旧程序无法移动，未进行替换"),
        }
    }
    if let Err(error) = fs::rename(&plan.payload, &plan.target) {
        fs::rename(&plan.backup, &plan.target).context("恢复旧程序失败，旧程序仍保留在更新目录")?;
        return Err(error.into());
    }
    if let Err(error) = launch(&plan.target) {
        fs::rename(&plan.target, &plan.payload)
            .context("新版无法启动且仍被占用，旧程序保留在更新目录")?;
        fs::rename(&plan.backup, &plan.target).context("恢复旧程序失败，旧程序保留在更新目录")?;
        return Err(error).context("新版未能启动，已恢复旧程序");
    }
    Ok(())
}
fn apply(root: &Path) -> Result<()> {
    let bytes = fs::read(root.join("plan.json"))?;
    ensure!(bytes.len() < 64 * 1024, "更新计划过大");
    let mut plan: Plan = serde_json::from_slice(&bytes)?;
    plan.target = plan.target.canonicalize()?;
    plan.payload = plan.payload.canonicalize()?;
    plan.backup = plan
        .backup
        .parent()
        .context("备份目录无效")?
        .canonicalize()?
        .join(plan.backup.file_name().context("备份文件名无效")?);
    verify_plan(root, &plan)?;
    // The parent requests a normal app exit immediately after launching us.
    std::thread::sleep(Duration::from_secs(2));
    let ready = root.join("ready");
    let result = replace_and_launch(&plan, |target| {
        let mut command = Command::new(executable(target));
        command.arg("--assistant-update-ready").arg(&ready);
        quiet(&mut command);
        let mut child = command.spawn()?;
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            if ready.is_file() {
                return Ok(());
            }
            if child.try_wait()?.is_some() {
                anyhow::bail!("新版启动提前退出");
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("新版启动超时");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    if result.is_err() && plan.target.exists() && !plan.backup.exists() {
        let mut command = Command::new(executable(&plan.target));
        quiet(&mut command);
        let _ = command.spawn();
    }
    result
}
pub fn run_helper_if_requested() -> bool {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_none_or(|a| a != "--apply-assistant-update") {
        return false;
    }
    let result = (|| {
        let exe = std::env::current_exe()?.canonicalize()?;
        ensure!(
            exe.file_name().is_some_and(|n| n == HELPER),
            "更新辅助程序路径无效"
        );
        let root = exe.parent().context("更新辅助目录无效")?;
        ensure!(
            args.get(2)
                .and_then(|p| PathBuf::from(p).canonicalize().ok())
                == Some(root.join("plan.json")),
            "更新计划路径无效"
        );
        let result = apply(root);
        fs::write(
            root.join("result.log"),
            match &result {
                Ok(()) => "升级完成".into(),
                Err(e) => format!("{e:#}"),
            },
        )?;
        result
    })();
    if let Err(error) = result {
        if let Ok(root) = crate::data_dir() {
            let _ = fs::write(
                root.join("assistant-update-error.log"),
                format!("{error:#}"),
            );
        }
    }
    true
}
pub fn mark_ready() -> Result<()> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "--assistant-update-ready") {
        let ready = args.get(2).map(PathBuf::from).context("缺少升级确认路径")?;
        ensure!(
            ready.file_name().is_some_and(|n| n == "ready")
                && ready
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|n| n.to_string_lossy().starts_with(".claude-assistant-update-")),
            "升级确认路径无效"
        );
        fs::write(ready, b"ready")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_archive_checks_identity_and_rejects_links() {
        for linked in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let package = dir.path().join("package");
            let encoder = flate2::write::GzEncoder::new(
                fs::File::create(&package).unwrap(),
                flate2::Compression::default(),
            );
            let mut archive = tar::Builder::new(encoder);
            let plist = br#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>community.claudecn.assistant</string><key>CFBundleShortVersionString</key><string>0.2.2</string></dict></plist>"#;
            for (path, data) in [
                ("Assistant.app/Contents/Info.plist", plist.as_slice()),
                (
                    "Assistant.app/Contents/MacOS/claude-cn-assistant",
                    b"fixture".as_slice(),
                ),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                archive.append_data(&mut header, path, data).unwrap();
            }
            if linked {
                let mut header = tar::Header::new_gnu();
                header.set_size(0);
                header.set_mode(0o777);
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_link_name("/tmp").unwrap();
                header.set_cksum();
                archive
                    .append_data(&mut header, "Assistant.app/link", std::io::empty())
                    .unwrap();
            }
            archive.into_inner().unwrap().finish().unwrap();
            assert_eq!(unpack(&package, dir.path(), "0.2.2").is_ok(), !linked);
        }
    }
    #[test]
    fn digest_and_size_are_mandatory() {
        let mut asset = Asset {
            name: "update".into(),
            size: 1,
            digest: None,
        };
        assert!(expected_hash(&asset).is_err());
        asset.digest = Some(format!("sha256:{}", "a".repeat(64)));
        assert!(expected_hash(&asset).is_ok());
        asset.size = MAX_PACKAGE + 1;
        assert!(expected_hash(&asset).is_err());
    }
    #[test]
    fn failed_new_launch_restores_old_program_and_preserves_new_payload() {
        let root = tempfile::tempdir().unwrap();
        let plan = Plan {
            target: root.path().join("app"),
            payload: root.path().join("payload"),
            backup: root.path().join("backup"),
            executable_hash: String::new(),
        };
        fs::write(&plan.target, b"old").unwrap();
        fs::write(&plan.payload, b"new").unwrap();
        assert!(replace_and_launch(&plan, |_| anyhow::bail!("launch failed")).is_err());
        assert_eq!(fs::read(&plan.target).unwrap(), b"old");
        assert_eq!(fs::read(&plan.payload).unwrap(), b"new");
        assert!(!plan.backup.exists());
        replace_and_launch(&plan, |_| Ok(())).unwrap();
        assert_eq!(fs::read(&plan.target).unwrap(), b"new");
        assert_eq!(fs::read(&plan.backup).unwrap(), b"old");
    }
}
