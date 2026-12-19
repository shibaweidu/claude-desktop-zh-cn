use super::*;

pub(super) fn endpoints(version: &str, name: &str, id: u64) -> Vec<String> {
    let direct = format!("{REPOSITORY}/releases/download/v{version}/{name}");
    let mut urls = vec![direct.clone()];
    if id > 0 {
        // Only accept the numeric ID from release metadata; never trust a supplied URL.
        let api = format!(
            "https://api.github.com/repos/shibaweidu/claude-desktop-zh-cn/releases/assets/{id}"
        );
        for attempt in 1..=2 {
            urls.push(format!(
                "{api}?download=1&attempt={attempt}&request={}",
                uuid::Uuid::new_v4()
            ));
        }
    } else {
        urls.push(direct);
    }
    urls
}

fn network_error(error: reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        anyhow::anyhow!("连接或下载超时")
    } else if error.is_connect() {
        anyhow::anyhow!("无法连接下载服务器")
    } else if let Some(status) = error.status() {
        anyhow::anyhow!("下载服务器返回 HTTP {}", status.as_u16())
    } else {
        anyhow::anyhow!("下载连接中断")
    }
}

async fn transfer(
    client: &reqwest::Client,
    url: &str,
    package: &Path,
    progress: &mut UpdateProgress,
    notify: &impl Fn(UpdateProgress),
) -> Result<()> {
    let mut response = client
        .get(url)
        .header("Accept", "application/octet-stream")
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(network_error)?
        .error_for_status()
        .map_err(network_error)?;
    ensure!(
        response
            .content_length()
            .is_none_or(|size| size == progress.total),
        "升级文件大小与发布记录不一致"
    );
    let mut output = fs::File::create(package)?;
    progress.stage = "downloading".into();
    notify(progress.clone());
    let mut last = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        progress.downloaded += chunk.len() as u64;
        ensure!(
            progress.downloaded <= progress.total,
            "升级文件大小超过预期"
        );
        output.write_all(&chunk)?;
        if last.elapsed() >= Duration::from_millis(150) {
            notify(progress.clone());
            last = Instant::now();
        }
    }
    ensure!(progress.downloaded == progress.total, "升级文件未下载完整");
    output.sync_all()?;
    Ok(())
}

pub(super) async fn download_package(
    client: &reqwest::Client,
    urls: &[String],
    package: &Path,
    expected: &str,
    progress: &mut UpdateProgress,
    notify: &impl Fn(UpdateProgress),
) -> Result<()> {
    let mut failures = Vec::new();
    for (attempt, url) in urls.iter().enumerate() {
        progress.downloaded = 0;
        progress.stage = if attempt == 0 {
            "downloading"
        } else {
            "retrying"
        }
        .into();
        notify(progress.clone());
        if attempt > 1 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        match transfer(client, url, package, progress, notify).await {
            Ok(()) => {
                progress.stage = "verifying".into();
                notify(progress.clone());
                ensure!(
                    hash_file(package)?.eq_ignore_ascii_case(expected),
                    "升级文件 SHA256 不匹配，未替换当前程序"
                );
                return Ok(());
            }
            Err(error) => failures.push(error.to_string()),
        }
    }
    anyhow::bail!(
        "自动下载未完成（{}）。请稍后重试，或打开发布页手动下载；当前程序未被替换。",
        failures.join("；")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    fn server(body: &[u8], length: usize) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/asset", listener.local_addr().unwrap());
        let body = body.to_vec();
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let n = socket.read(&mut request).unwrap();
            assert!(String::from_utf8_lossy(&request[..n])
                .to_lowercase()
                .contains("accept: application/octet-stream"));
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        });
        (url, worker)
    }
    fn progress(size: usize) -> UpdateProgress {
        UpdateProgress {
            stage: String::new(),
            downloaded: 0,
            total: size as u64,
            version: "0.2.3".into(),
        }
    }
    #[test]
    fn fallback_uses_official_numeric_asset_api_only() {
        let urls = endpoints("0.2.3", "update.exe", 123);
        assert_eq!(urls.len(), 3);
        assert!(urls[0].starts_with(REPOSITORY));
        for url in &urls[1..] {
            assert!(url.starts_with(
                "https://api.github.com/repos/shibaweidu/claude-desktop-zh-cn/releases/assets/123?"
            ));
        }
        assert_ne!(urls[1], urls[2]);
        assert_eq!(endpoints("0.2.3", "update.exe", 0).len(), 2);
    }
    #[tokio::test]
    async fn interrupted_download_restarts_on_fallback_and_verifies_digest() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("package");
        let body = b"MZ verified package";
        let (broken, first) = server(&body[..3], body.len());
        let (working, second) = server(body, body.len());
        let events = std::sync::Mutex::new(Vec::new());
        let mut state = progress(body.len());
        download_package(
            &reqwest::Client::new(),
            &[broken, working],
            &package,
            &format!("{:x}", Sha256::digest(body)),
            &mut state,
            &|p| events.lock().unwrap().push((p.stage, p.downloaded)),
        )
        .await
        .unwrap();
        first.join().unwrap();
        second.join().unwrap();
        assert_eq!(fs::read(package).unwrap(), body);
        assert_eq!(state.downloaded, body.len() as u64);
        assert!(events.lock().unwrap().contains(&("retrying".into(), 0)));
    }
    #[tokio::test]
    async fn complete_but_corrupted_download_is_never_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let body = b"wrong package";
        let (url, worker) = server(body, body.len());
        let mut state = progress(body.len());
        let error = download_package(
            &reqwest::Client::new(),
            &[url],
            &dir.path().join("package"),
            &"a".repeat(64),
            &mut state,
            &|_| {},
        )
        .await
        .unwrap_err();
        worker.join().unwrap();
        assert!(error.to_string().contains("SHA256"));
    }
    #[tokio::test]
    #[ignore = "requires GitHub network access"]
    async fn live_official_asset_api_download_passes_release_digest() {
        let service = SelfUpdater::new().unwrap();
        let body = service.release_body().await.unwrap();
        let release: Release = serde_json::from_slice(&body).unwrap();
        let version = release.tag_name.strip_prefix('v').unwrap();
        let name = asset_name(version).unwrap();
        let asset = release.assets.iter().find(|a| a.name == name).unwrap();
        assert!(asset.id > 0);
        let urls = endpoints(version, &name, asset.id);
        let dir = tempfile::tempdir().unwrap();
        let mut state = progress(asset.size as usize);
        download_package(
            &package_client().unwrap(),
            &urls[1..2],
            &dir.path().join("package"),
            expected_hash(asset).unwrap(),
            &mut state,
            &|_| {},
        )
        .await
        .unwrap();
        assert_eq!(state.downloaded, asset.size);
    }
}
