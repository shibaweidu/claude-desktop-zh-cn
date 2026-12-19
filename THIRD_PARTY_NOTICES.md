# 来源与依赖

本项目采用 AGPL-3.0-only，全文见 LICENSE。

## 设计与开发参考

CodexPlusPlus：https://github.com/BigPizzaV3/CodexPlusPlus ，AGPL-3.0-only。2026-11-27 从其 main 下载的源码快照中移植：

- crates/codex-plus-core/src/claude_ion_asar.rs → crates/assistant-core/src/ion_asar.rs，保留 ASAR 词表、语言协商、完整性计算及测试。来源文件 SHA256：4EA74D2C639BF18487E6D7D8D70B8B648DE56A362D7CF92DE2F135CE0D59B78B；移植后格式化。
- assets/claude-localization/catalogs/ 下简体中文词表与 overrides → assets/localization/catalogs/。
- assets/claude-localization/page-shim.js → assets/localization/page-shim.js。
- Electron fuse 处理参考 claude_localization.rs，独立实现副本检查与两处 fuse 修改，不引入完整宿主、语音、扩展、Computer Use 或网关。

本地源码通过压缩快照取得，未取得可验证的提交 ID，因此以获取日期和源文件哈希记录；不伪造来源提交。hook.cjs、launch.cjs 与副本任务协调为本项目编写，启动界面需要提示副本的签名和 fuse 变化。

后续移植：已将 CodexPlusPlus [提交 594730a9e19f5308365daface81dd5e274868381](https://github.com/BigPizzaV3/CodexPlusPlus/commit/594730a9e19f5308365daface81dd5e274868381)（2026-12-12，AGPL-3.0-only）的 macOS 签名修复适配到本项目：

- `sign-copy.py` / `build-copy.py` 的受限权限规则、官方描述文件与隔离属性清理、嵌套 `.appex` / `.xpc` 签名以及旧副本启动检查 → `crates/assistant-core/src/macos/signing.rs` 与现有 Rust 签名、汉化流程。
- `inject-cn.js` 的 macOS 启动失败重制提示 → `assets/localization/launch.cjs`；本项目直接启动可执行文件，因此按进程启动错误、异常退出和连接失败提供提示。
- 本项目仅使用 ad-hoc 签名，继续严格校验签名，不引入上游针对本机自签证书的 `CSSMERR_TP_NOT_TRUSTED` 例外。词表与页面脚本未变更。

## 下载来源

Wangnov/claude-app-mirror：https://github.com/Wangnov/claude-app-mirror 。免费开源社区镜像，非 Anthropic 官方运营。使用其公益加速入口及 GitHub Releases 备用渠道；请求的 User-Agent 指向本项目真实公开仓库，按缓存间隔检查元数据并核对 SHA256。安装包及 Claude 商标属于各自权利人。

## 工程依赖

Tauri、Rust 依赖的精确版本见 Cargo.lock，前端依赖见 package-lock.json。Tauri API/CLI 采用 MIT 或 Apache-2.0；Vite、TypeScript、rfd、serde 等依赖许可证应在正式打包发布时随交付审计并保留对应声明。此文件不替代各依赖原始许可证。

## 仓库展示参考

仓库展示和文档组织参考 [javaht/claude-desktop-zh-cn](https://github.com/javaht/claude-desktop-zh-cn)。此项为展示参考，不表示本项目具有该项目的全部功能或兼容性，也未因此更改本项目的 AGPL-3.0-only 授权。Claude 名称和商标归其权利人所有。
