# Orbit

[English](../README.md) | [ไทย](README.th.md) | 简体中文 | [日本語](README.ja.md)

Orbit 是一款 Windows 环形菜单。在任意界面按下设定的鼠标或键盘触发键，向八个方向之一移动，
Orbit 就会执行该方向上的操作。

<img src="images/demo.gif" alt="按住触发键打开环形菜单，在分组上停留打开第二个菜单，在 Terminal 上松开即可启动" width="640">

## 功能

- 每个方向可以打开网站、应用或文件夹，按下快捷键，或粘贴一段文本，也可以调节音量、控制媒体播放、截图或锁定电脑。
- 分组（Group）会打开第二个环形菜单：Hold 模式下停留片刻，Toggle 模式下点击。点击或停留在第二个菜单的中心可返回。
- 音量和切歌选项在 Toggle 模式下不会关闭菜单，可以连续点击。在音量选项上按住按键或滚动滚轮可连续调节。
- 一个方向最多可以依次执行十个步骤，例如一次打开某个项目所需的全部内容。
- 粘贴的文本可以包含 `{date}`、`{time}` 和 `{clipboard}`。
- 触发方式可选：左键 + 右键、双击右键、中键、鼠标侧键、Ctrl/Alt/Shift 配合鼠标按键，或键盘快捷键。
  修饰键与鼠标按键的先后顺序不限。
- Hold 模式在松开时执行；Toggle 模式会保持菜单打开，直到你点击。两种模式都可以按 Esc 关闭，Toggle 模式下轻按 Alt 也可以关闭。
- 可以为指定应用设置单独的操作方案，也可以让 Orbit 在某些应用（例如游戏）中完全停用。

<img src="images/actions.png" alt="Actions 页面：3x3 网格，每个方向对应一个操作" width="720">

<img src="images/settings.png" alt="Settings 页面：触发方式、方向数量、半径和动画速度" width="720">

截图使用的是示例配置。程序界面目前只有英文。

## 安装

从[最新版本](https://github.com/babybank25/orbit/releases/latest)下载 zip，解压后运行 `Orbit.exe` 即可，无需安装。
需要 64 位 Windows 10 或 11，并安装 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。
exe 没有代码签名，首次运行时 Windows SmartScreen 可能会发出警告。

### 从源码构建

还需要以下环境：

- [Node.js](https://nodejs.org/) 20 或更高版本
- 使用 MSVC 工具链的 [Rust](https://rustup.rs/) 稳定版
- Visual Studio 2022 或 Build Tools，并勾选“使用 C++ 的桌面开发”

```powershell
npm ci
npm run build:release
```

生成的文件是 `src-tauri\target\release\Orbit.exe`，无需安装即可运行。
如果在 Git Bash 中链接失败，请改用“Developer PowerShell for VS 2022”：
Git Bash 自带的 `link` 命令会遮挡 MSVC 链接器。

如果要把程序分发给别人，请使用 `build:release` 构建。它会从 exe 中去除本机路径，
其中包含你的 Windows 用户名。

## 配置

设置保存在 `%APPDATA%\Orbit\config.json`，可在 Actions 页面导出和导入。
应用和文件夹路径支持环境变量，例如 `%USERPROFILE%\Downloads`，因此同一份配置可以用于多台电脑。

Orbit 0.1.1 及更早版本无法读取包含分组、多步骤或系统命令的配置：它们会恢复默认设置，并将原文件备份为 `config.corrupt.json`。

导出的配置包含你输入的全部内容，包括用于粘贴的文本。分享前请先检查。

## 隐私

Orbit 没有账号系统，也不收集使用数据。但请注意：

- 程序会安装全局鼠标和键盘钩子来识别触发键，不会记录按键内容。
- 添加网站时，程序会下载该网页、图标和预览图，并缓存到 `%APPDATA%\Orbit\previews`，应用图标也保存在这里。
- 样式和字体已内置，界面可离线使用。
- `%APPDATA%\Orbit\logs` 中的日志可能包含操作名称、网址、应用名称和本机路径，附到 issue 之前请先检查。

## 开发

```powershell
npm run tauri dev
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

代码结构见[英文版 README](../README.md#development)。

## 许可证

Copyright 2026 Anukul Kankarn。基于 [Apache License 2.0](../LICENSE) 发布。

你可以使用、修改和再分发 Orbit，包括商业用途。再分发时须附上许可证，
保留版权声明以及 [NOTICE](../NOTICE) 中的署名，并注明修改过的文件。
