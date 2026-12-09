## v0.2.2 更新

- 移除界面、仓库首页、文档站和首页截图中的下载来源说明。
- 支持软件内升级：发现新版本 → 立即升级 → 下载与 SHA256 校验 → 重启并完成升级。
- 适用 Windows x64、macOS Apple Silicon / Intel。升级保留本地配置和中文副本；新版未能启动时尝试恢复旧程序。
- 下载、安装或汉化任务进行中时，不会直接重启助手。
- 包含未完成切换记录的自动处理和旧脚本阻塞重新制作的修复。

## 从旧版升级

0.2.0 / 0.2.1 尚无完整的软件内升级功能，请先手动下载本版，退出旧助手后解压运行。之后可在软件界面完成升级。

## 选择下载

- `windows-x64.zip`：Windows 便携包，解压后运行；同名 `.exe` 是可直接运行的程序，也用于软件内升级。
- `macos-apple-silicon.tar.gz`：Apple Silicon（M 系列）Mac。
- `macos-intel.tar.gz`：Intel Mac。

启动中文版需要 **Node.js 22+**。本页 `SHA256SUMS.txt` 可核对下载文件。请将助手放在可写目录中使用；Mac 请先移出安装映像。

## 平台支持与已知限制

Windows 已有本机中文副本启动实测。macOS 原生自动化验证与构建通过，真实 Claude 完整使用流程仍待实机验收。助手未提供受信任的发布签名或 Apple 公证；当前仅支持 ion-dist.asar 布局，部分文案仍为英文。原版更新后需要重新制作中文副本。

[使用教程](https://shibaweidu.github.io/claude-desktop-zh-cn/) · [兼容性说明](https://shibaweidu.github.io/claude-desktop-zh-cn/compatibility/)

独立社区项目，非 Anthropic 官方产品。AGPL-3.0-only；许可说明随包附带。
