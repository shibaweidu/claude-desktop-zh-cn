## v0.2.1 更新

- 助手自身自动检测正式版更新：启动时检查、运行期间每 6 小时检查，可手动重试，有新版提示前往升级。
- 右上角 GitHub 按钮改为本项目仓库。
- 修复备份移动失败后的残留记录阻塞重试，以及旧脚本版本不匹配阻止重新制作的问题。

**从旧版升级：** 0.2.0 没有此检测功能，请手动下载本页对应平台的软件包，退出旧助手后解压运行新版。本地配置和汉化副本保留。此后有新版本会提示前往发布页，不会自动覆盖程序。

Claude Desktop 汉化助手：独立中文副本、指定镜像下载与更新、暂停续传、运行状态和备份恢复。

## 选择下载

- `windows-x64.zip`：Windows x64，解压后运行。
- `macos-apple-silicon.tar.gz`：Apple Silicon（M 系列）Mac。
- `macos-intel.tar.gz`：Intel Mac。

启动中文版需要 **Node.js 22+**。请用本页 `SHA256SUMS.txt` 核对下载文件。

## 使用

打开助手 → 检测本机原版或从指定镜像安装 → 制作中文副本 → 启动中文版。原版更新后需重新制作中文副本。

[平台教程与 FAQ](https://shibaweidu.github.io/claude-desktop-zh-cn/) · [兼容性说明](https://shibaweidu.github.io/claude-desktop-zh-cn/compatibility/)

## 平台支持与已知限制

Windows 已有本机资源制作和启动注入实测。macOS 原生自动化测试与构建通过，真实 Claude 完整流程仍待实机验收。助手安装包未提供受信任的发布签名／Apple 公证。当前仅支持 ion-dist.asar 布局，部分文案仍为英文；不提供 Linux 或 Windows ARM64 助手。安装确认不等于无人值守静默安装。

这是社区工具，不属于 Anthropic 官方产品。使用 AGPL-3.0-only；来源与授权说明随包附带，完整源码位于本 Release 对应标签。
