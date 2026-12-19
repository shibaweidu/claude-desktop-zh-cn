//! Adapted from CodexPlusPlus 594730a9 (AGPL-3.0-only), macOS local-signing policy.
use super::*;

fn restricted(key: &str) -> bool {
    matches!(
        key,
        "com.apple.application-identifier"
            | "com.apple.developer.team-identifier"
            | "com.apple.developer.associated-domains"
            | "com.apple.security.application-groups"
            | "keychain-access-groups"
            | "aps-environment"
            | "beta-reports-active"
    ) || [
        "com.apple.developer.",
        "com.apple.vm.",
        "com.apple.private.",
        "com.apple.managed.",
    ]
    .iter()
    .any(|prefix| key.starts_with(prefix))
}

pub(super) fn sanitize(entitlements: &mut Value) -> Result<()> {
    let obj = entitlements.as_object_mut().context("签名权限格式无效")?;
    obj.retain(|key, _| !restricted(key));
    obj.insert(
        "com.apple.security.cs.disable-library-validation".into(),
        Value::Bool(true),
    );
    Ok(())
}

fn check_entitlements(entitlements: &Value, target: &Path) -> Result<()> {
    let obj = entitlements.as_object().context("签名权限格式无效")?;
    let keys: Vec<_> = obj.keys().filter(|key| restricted(key)).cloned().collect();
    ensure!(
        keys.is_empty(),
        "副本 {} 仍包含本地签名不支持的权限（{}），请重新制作中文副本",
        target.display(),
        keys.join(", ")
    );
    Ok(())
}

pub(super) fn entitlements(target: &Path) -> Result<Value> {
    let bytes = run(
        "/usr/bin/codesign",
        &[
            "--display".as_ref(),
            "--entitlements".as_ref(),
            ":-".as_ref(),
            "--xml".as_ref(),
            target.as_os_str(),
        ],
    )?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(serde_json::json!({}));
    }
    let temp = tempfile::NamedTempFile::new()?;
    fs::write(temp.path(), bytes)?;
    plist(temp.path())
}

// The full tree is validated before mutating anything; symlinks are never traversed.
pub(super) fn remove_profiles(bundle: &Path) -> Result<()> {
    for file in tree_files(bundle)? {
        if file
            .file_name()
            .is_some_and(|name| name == "embedded.provisionprofile")
        {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

pub(super) fn clear_quarantine(bundle: &Path) -> Result<()> {
    tree_files(bundle)?;
    // xattr -dr may report missing attributes on files which never had quarantine.
    if let Err(error) = run(
        "/usr/bin/xattr",
        &[
            "-dr".as_ref(),
            "com.apple.quarantine".as_ref(),
            bundle.as_os_str(),
        ],
    ) {
        let remaining = run("/usr/bin/xattr", &["-r".as_ref(), bundle.as_os_str()])?;
        ensure!(
            !String::from_utf8_lossy(&remaining).contains("com.apple.quarantine"),
            "无法清理中文副本的隔离属性：{error:#}"
        );
    }
    Ok(())
}

pub(super) fn targets(bundle: &Path) -> Result<Vec<PathBuf>> {
    use std::io::Read;
    let bundle = bundle.canonicalize()?;
    let mut loose = Vec::new();
    let mut bundles = std::collections::BTreeSet::new();
    for path in tree_files(&bundle)? {
        let mut magic = [0u8; 4];
        if fs::File::open(&path)?.read(&mut magic)? == 4
            && matches!(
                magic,
                [0xcf, 0xfa, 0xed, 0xfe]
                    | [0xfe, 0xed, 0xfa, 0xcf]
                    | [0xce, 0xfa, 0xed, 0xfe]
                    | [0xfe, 0xed, 0xfa, 0xce]
                    | [0xca, 0xfe, 0xba, 0xbe]
                    | [0xbe, 0xba, 0xfe, 0xca]
                    | [0xca, 0xfe, 0xba, 0xbf]
                    | [0xbf, 0xba, 0xfe, 0xca]
            )
        {
            loose.push(path.clone());
        }
        for parent in path.ancestors().skip(1).take_while(|p| *p != bundle) {
            if parent
                .extension()
                .is_some_and(|s| s == "framework" || s == "app" || s == "appex" || s == "xpc")
            {
                bundles.insert(parent.to_path_buf());
            }
        }
    }
    loose.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    let mut nested: Vec<_> = bundles.into_iter().collect();
    nested.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    loose.extend(nested);
    loose.push(bundle);
    Ok(loose)
}

/// Separate from signature integrity: old backups must remain available for rebuilding.
pub(super) fn check_launch_policy(bundle: &Path) -> Result<()> {
    for file in tree_files(bundle)? {
        ensure!(
            !file
                .file_name()
                .is_some_and(|name| name == "embedded.provisionprofile"),
            "中文副本仍包含官方签名描述文件，请重新制作中文副本"
        );
    }
    for target in targets(bundle)? {
        check_entitlements(&entitlements(&target)?, &target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_all_upstream_restricted_keys_but_preserves_runtime_permissions() {
        let removed = [
            "com.apple.application-identifier",
            "com.apple.developer.team-identifier",
            "com.apple.developer.associated-domains",
            "com.apple.security.application-groups",
            "keychain-access-groups",
            "aps-environment",
            "beta-reports-active",
            "com.apple.developer.new-capability",
            "com.apple.vm.networking",
            "com.apple.private.test",
            "com.apple.managed.test",
        ];
        let kept = [
            "com.apple.security.virtualization",
            "com.apple.security.cs.allow-jit",
            "com.apple.security.device.audio-input",
            "com.apple.security.network.client",
        ];
        let mut ent = serde_json::json!({});
        for key in removed.iter().chain(kept.iter()) {
            ent[*key] = Value::Bool(true);
        }
        assert!(check_entitlements(&ent, Path::new("Old.app"))
            .unwrap_err()
            .to_string()
            .contains("重新制作"));
        sanitize(&mut ent).unwrap();
        for key in removed {
            assert!(ent.get(key).is_none(), "{key}");
        }
        for key in kept {
            assert_eq!(ent[key], true, "{key}");
        }
        assert_eq!(
            ent["com.apple.security.cs.disable-library-validation"],
            true
        );
        check_entitlements(&ent, Path::new("New.app")).unwrap();
        assert!(sanitize(&mut Value::Null).is_err());
    }

    #[test]
    fn removes_only_profiles_in_copy_and_includes_nested_appex_and_xpc() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Original.app");
        let copy = dir.path().join("Copy.app");
        for root in [&source, &copy] {
            for rel in [
                "Contents",
                "Contents/PlugIns/Ext.appex/Contents",
                "Contents/XPCServices/Helper.xpc/Contents",
            ] {
                let path = root.join(rel);
                fs::create_dir_all(&path).unwrap();
                fs::write(path.join("embedded.provisionprofile"), b"official-profile").unwrap();
                fs::write(path.join("binary"), [0xcf, 0xfa, 0xed, 0xfe]).unwrap();
            }
        }
        remove_profiles(&copy).unwrap();
        assert_eq!(tree_files(&source).unwrap().len(), 6);
        assert_eq!(tree_files(&copy).unwrap().len(), 3);
        let signed = targets(&copy).unwrap();
        for ext in ["appex", "xpc"] {
            let index = signed
                .iter()
                .position(|p| p.extension().is_some_and(|e| e == ext))
                .unwrap();
            assert!(signed[..index]
                .iter()
                .any(|p| p.starts_with(&signed[index])));
        }
        assert_eq!(signed.last().unwrap(), &copy.canonicalize().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn outside_links_block_profile_cleanup_before_any_deletion() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("Copy.app");
        fs::create_dir(&copy).unwrap();
        fs::write(copy.join("embedded.provisionprofile"), b"profile").unwrap();
        std::os::unix::fs::symlink(dir.path(), copy.join("outside")).unwrap();
        assert!(remove_profiles(&copy).is_err());
        assert!(copy.join("embedded.provisionprofile").exists());
    }
}
