# macOS preview implementation

Supported target layouts: Apple Silicon and Intel Claude.app with Contents/Resources/ion-dist.asar. Older directory-only layouts stop explicitly. Mirror remains Wangnov/claude-app-mirror, including SHA256 verification.

## Behavior

- Discover ~/Applications/Claude.app and /Applications/Claude.app; select a real application bundle manually. Read Info.plist version/identifier and Mach-O architecture. Show live original/managed process status.
- Store assistant settings, receipts, logs and managed backups in ~/Library/Application Support/ClaudeCnAssistant. Do not write Claude conversation/configuration files.
- Download the universal mirror DMG; mount read-only in a private temporary directory. Check mirror SHA256 again after mounting, bundle identity, compatible CPU, full Developer ID signature and Gatekeeper assessment. Reject downgrades and ad-hoc packages as originals.
- Ask before stopping Claude. Install to ~/Applications/Claude.app without sudo. A previous user application moves to ~/Applications/.ClaudeCnAssistant-backup-UUID/Claude.app. Existing system /Applications installation is retained. Select the updated user application afterward.
- Persist installation target/staging/backup paths before rename. On interruption, recheck the actual target; if missing, validate and restore the managed old bundle. Never claim success from launching an installer or from a saved target version alone.
- Clone the original with ditto to preserve executable permissions and framework links. Accept only bundle-internal links, never traverse links during validation/signing. Patch all Electron fuse tables in Electron Framework, including both universal slices. Add catalogs to ion-dist.asar and keep app.asar unchanged.
- Sign Mach-O files, then nested frameworks/apps/appex/xpc, then the outer bundle. Strip team-bound identity, keychain/app groups, push/beta permissions and the `com.apple.developer.`, `com.apple.vm.`, `com.apple.private.`, `com.apple.managed.` entitlement prefixes. Preserve normal Hardened Runtime/TCC/JIT and `com.apple.security.virtualization` permissions; add disable-library-validation for local signing. Remove embedded provisioning profiles and quarantine attributes from the copy only. Strictly verify the complete ad-hoc signature; macOS privacy/keychain access can require authorization again.
- Keep mutable launcher scripts and receipt outside Claude.app, so log/script updates do not invalidate bundle signatures. Check main executable, framework, ASAR hashes and signature before launch/recovery.
- Before launch or restoration, reject old copies with restricted entitlements or embedded provisioning profiles and ask the user to recreate the localized copy. Keep signature integrity checks separate so old backups and interrupted pre-switch transactions can still be retained for rebuilding. macOS process launch failures include a recreation hint.
- Launch through Node.js 22+ inspector injection, verify exact process executable path, close inspector after injection. The assistant automatically prepares a user-local Node runtime if needed; Finder launches also check /opt/homebrew/bin/node and /usr/local/bin/node.
- Backups/restoration reuse the existing journaled managed-directory switch. Restore only with Claude stopped, preserve replaced copies and reject corrupt receipts/resources or out-of-bundle links.

## Build and validation

GitHub Actions `macOS validation and preview` builds Apple Silicon and Intel artifacts on native macOS runners. Artifacts are tar.gz inside Actions artifact archives to preserve execute bits and symlinks. These are unsigned assistant previews, not notarized production releases.

On a Mac with Node 22+, Rust and Xcode command-line tools:

```sh
npm ci
npm run check
node --test tests/update-flow.test.cjs
node --test tests/localization-launch.test.cjs
cargo test -p assistant-core --locked
npm run desktop:build -- --bundles app --config '{"bundle":{"active":true}}'
```

Still requiring real Claude validation: mirror DMG Developer ID/Gatekeeper checks, first localized launch, UI translation coverage, permissions and keychain behavior, update with running original/copy, real backup restore after OS interruption. Automated fixture signing tests do not replace these checks. Do not describe this preview as production verified until these have passed.

Upstream signing fix adapted from CodexPlusPlus commit `594730a9e19f5308365daface81dd5e274868381`. Cross-platform tests cover entitlement filtering, nested signing targets and copy-only profile removal. The native macOS fixture test additionally checks old-copy rejection, quarantine cleanup, preserved source permissions, re-signing and execution. The native fixture checks passed on both Apple Silicon and Intel in [macOS validation run 50539003812](https://github.com/shibaweidu/claude-desktop-zh-cn/actions/runs/50539003812). The runnable fixture is compiled locally instead of re-signing an Apple platform executable. Real Claude validation remains subject to the limits listed above.
