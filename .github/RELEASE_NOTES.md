## v0.2.4 更新

- **升级下载自动重试**：下载超时或中断时自动切换到 GitHub 官方备用下载接口，重新下载并校验文件大小与 SHA256。
- **下载失败可直接处理**：提供「重试下载」和「打开下载页」入口，不再将下载失败误显示为更新检测失败。
- 保留 v0.2.3 的 Node.js 22+ 自动准备、卸载状态检测和上游 macOS 签名修复。

## 从旧版升级

0.2.2 / 0.2.3 用户可在助手中检查更新，依次点击「立即升级」与「重启并完成升级」。**如果旧版下载超时，请手动下载本版，退出旧助手后运行；备用下载功能在升级到 v0.2.4 后生效。**0.2.0 / 0.2.1 用户请手动下载。升级保留本地配置、下载缓存和中文副本。

尚未使用 v0.2.3 签名修复的 Mac 用户，升级后请重新制作中文副本。

## 选择下载

- `windows-x64.zip`：Windows 便携包，解压后运行；同名 `.exe` 是可直接运行的程序，也用于软件内升级。
- `macos-apple-silicon.tar.gz`：Apple Silicon（M 系列）Mac。
- `macos-intel.tar.gz`：Intel Mac。

启动中文版所需的 **Node.js 22+ 由助手自动准备**，首次缺少运行时时需要联网。本页 `SHA256SUMS.txt` 可核对下载文件。请将助手放在可写目录中使用；Mac 请先移出安装映像。

## 平台支持与已知限制

Windows 已有本机中文副本启动实测。macOS 原生自动化验证与构建通过，真实 Claude 完整使用流程仍待实机验收。助手未提供受信任的发布签名或 Apple 公证；当前仅支持 ion-dist.asar 布局，部分文案仍为英文。原版更新后需要重新制作中文副本。

[使用教程](https://shibaweidu.github.io/claude-desktop-zh-cn/) · [兼容性说明](https://shibaweidu.github.io/claude-desktop-zh-cn/compatibility/)

独立社区项目，非 Anthropic 官方产品。AGPL-3.0-only；许可说明随包附带。
