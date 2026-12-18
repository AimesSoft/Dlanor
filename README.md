<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/icon/dlanor-dark.png">
  <img src="assets/icon/dlanor.png" width="112" alt="Dlanor 图标">
</picture>

<h1>Dlanor</h1>

<p><b>跨平台原生磁盘空间透视与构建产物清理工具，电脑和手机都能用。</b></p>

<p><sub>A cross-platform native disk space visualizer and build artifact cleaner built with Rust and Bern.</sub></p>

<p><sub>名字来自《海猫鸣泣之时》的德拉诺尔·A·诺克斯（Dlanor A. Knox），与其他同名作品或角色无关。</sub></p>

<p>
<img alt="Rust 1.100" src="https://img.shields.io/badge/Rust-1.100-CE422B?style=for-the-badge&logo=rust&logoColor=white">
<a href="https://github.com/AimesSoft/Bern"><img alt="Built with Bern" src="https://img.shields.io/badge/Built%20with-Bern-222222?style=for-the-badge"></a>
<a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-D1384B?style=for-the-badge"></a>
</p>

<p>
<img alt="macOS · SwiftUI" src="https://img.shields.io/badge/macOS-SwiftUI-555555?style=flat-square&logo=apple&logoColor=white">
<img alt="Windows · WinUI 3" src="https://img.shields.io/badge/Windows-WinUI%203-555555?style=flat-square&logo=windows11&logoColor=white">
<img alt="Linux · GTK 4" src="https://img.shields.io/badge/Linux-GTK%204-555555?style=flat-square&logo=gtk&logoColor=white">
<img alt="Linux · Qt 6" src="https://img.shields.io/badge/Linux-Qt%206-555555?style=flat-square&logo=qt&logoColor=white">
<img alt="Android · Jetpack Compose" src="https://img.shields.io/badge/Android-Compose-555555?style=flat-square&logo=android&logoColor=white">
</p>

</div>

## 界面展示 / Screenshots

全部为各平台原生工具链编译后的真实运行窗口截图（点击图片查看原图）：

<table>
<tr>
<th width="50%">macOS · SwiftUI</th>
<th width="50%">Windows · WinUI 3</th>
</tr>
<tr>
<td align="center"><a href="docs/screenshots/macos-landing.png"><img src="docs/screenshots/macos-landing.png" width="100%" alt="macOS 原生 SwiftUI 磁盘卷总览界面"></a></td>
<td align="center"><a href="docs/screenshots/windows-landing.png"><img src="docs/screenshots/windows-landing.png" width="100%" alt="Windows 11 原生 WinUI 3 磁盘卷总览界面"></a></td>
</tr>
<tr>
<th>Linux · GTK 4 (libadwaita)</th>
<th>Linux · Qt 6 (Quick / QML)</th>
</tr>
<tr>
<td align="center"><a href="docs/screenshots/linux-gtk-landing.png"><img src="docs/screenshots/linux-gtk-landing.png" width="100%" alt="Linux 原生 GTK 4 + libadwaita 磁盘卷总览界面"></a></td>
<td align="center"><a href="docs/screenshots/linux-qt-landing.png"><img src="docs/screenshots/linux-qt-landing.png" width="100%" alt="Linux 原生 Qt 6 Quick / QML 磁盘卷总览界面"></a></td>
</tr>
</table>

<p align="center">
  <a href="docs/screenshots/macos-orbital.png"><img src="docs/screenshots/macos-orbital.png" width="92%" alt="Dlanor 同心环（Orbital）磁盘空间透视与目录结构分析视图"></a><br>
  <sub>同心环（Orbital）空间透视视图：三层扇区占比、绯红高亮构建产物、目录结构下钻与中央收集井</sub>
</p>

## 新功能：任务栏磁盘圆环与迷你浮窗 / Status Bar Disk Ring

无需打开主窗口，在系统菜单栏 / 任务栏即可实时掌握磁盘剩余空间与占用压力：

- **三端桌面原生常驻**：支持 **macOS 菜单栏**（原生 `NSPopover` 锚定浮窗，不抢占主窗口焦点）、**Windows 系统托盘**（原生 WinUI 3 + Desktop Acrylic 浮窗）与 **Linux 状态栏**（StatusNotifierItem / `QSystemTrayIcon`），支持登录自启、关闭主窗口后后台常驻与 15 秒轻量级后台容量刷新。
- **左键迷你浮窗 · 右键快捷菜单**：左键点击状态栏磁盘圆环弹出锚定迷你浮窗，快速查看并切换当前监控卷、手动刷新、直达构建产物清理或打开主窗口；右键呼出原生菜单。
- **高度可定制圆环样式**：在独立「Dlanor 设置」窗口中实时预览并自定义：
  - **圆环样式**：`细环` / `标准` / `仪表弧`
  - **配色模式**：`自适应`（平时跟随系统单色，超出警戒阈值自动转红）/ `语义色` / `绯红`
  - **警戒阈值**：`75%` / `80%` / `85%` / `90%` / `95%`
  - **附加文字**：`仅圆环` / `剩余空间` / `已用占比`

<table>
<tr>
<th width="25%">macOS 迷你浮窗</th>
<th width="25%">macOS 圆环设置</th>
<th width="25%">Windows 托盘浮窗</th>
<th width="25%">Windows 圆环设置</th>
</tr>
<tr>
<td align="center"><a href="docs/screenshots/macos-tray-panel.png"><img src="docs/screenshots/macos-tray-panel.png" width="100%" alt="macOS 菜单栏任务栏迷你浮窗"></a></td>
<td align="center"><a href="docs/screenshots/macos-tray-settings.png"><img src="docs/screenshots/macos-tray-settings.png" width="100%" alt="macOS 任务栏圆环外观设置窗口"></a></td>
<td align="center"><a href="docs/screenshots/windows-tray-panel.png"><img src="docs/screenshots/windows-tray-panel.png" width="100%" alt="Windows 11 任务栏托盘迷你浮窗"></a></td>
<td align="center"><a href="docs/screenshots/windows-tray-settings.png"><img src="docs/screenshots/windows-tray-settings.png" width="100%" alt="Windows 11 任务栏圆环外观设置窗口"></a></td>
</tr>
</table>

## 核心功能 / Features

- **原生高速冷扫 + 聚焦级快照秒开**：
  - 底层调用各平台原生批量目录读取 API（macOS `getattrlistbulk(2)` + APFS Firmlink 桥接、Windows `FindFirstFileExW` 大缓冲、Linux / Android `opendir` + `fstatat`），结合 Arena 扁平索引树、`rayon` 工作窃取并行扫描与 64 分片硬链接去重，大幅提升百万级文件扫描吞吐。
  - 支持紧凑二进制索引快照持久化（`DLNRIDX1`），再次打开已扫描目录毫秒级秒开；macOS 端额外接入系统级 `FSEvents` 游标增量追踪，自动重放离线期间目录变动并实时热更新占用数据。
- **磁盘卷总览启动页**：集中展示本地挂载存储卷的已用/可用容量与占比，提供常用目录快捷入口、文件夹拖放/点选扫描以及构建产物快扫入口。
- **三种空间可视化视图**：支持在 **同心环（Orbital 三层扇区 + 中央收集井）**、**柱状图（Bars）** 与 **测绘网格（Squarified Treemap）** 之间自由切换；测绘网格自动聚合尾部小项，支持点击下钻与面包屑回退，并用醒目绯红高亮识别 Rust `target/` 与常见开发产物。
- **收集井 / 待清理篮（Collector）**：浏览目录时可将待清理文件夹或文件暂存至收集井，随时核对总占用比例与条目清单，经二次确认后多线程释放空间并即时局部刷新当前视图与快照（内置根目录与非法路径保护）。
- **构建产物与 Rust 工作区清理（Dev Clean）**：单趟并行发现 + 并行测算，内置 Rust Workspace 特征校验（避免工作区根目录与子 crate 的 `target/` 重复统计），支持按生态类型（`Rust`、`Node`、`Gradle`、`Xcode`、`Python`、`Flutter`、`CMake` 等）和未改动天数（7 天 / 30 天 / 90 天以上）筛选，可勾选直接清理或加入收集井。
- **五端原生体验与双语/主题**：基于 [Bern](https://github.com/AimesSoft/Bern) 直接编译为各平台原生控件（macOS SwiftUI、Windows WinUI 3、Linux GTK 4、Linux Qt 6 Quick / QML、Android Jetpack Compose Material 3；Android 支持所有文件访问权限申请），支持浅色 / 深色 / 跟随系统主题与简体中文 / English 双语界面，并内置 IPC 控制通道。

## 下载 / Download

前往 [Releases](https://github.com/AimesSoft/Dlanor/releases/latest) 下载对应系统的安装包：

| 平台 | 架构 / 形式 | 下载文件参考 |
| --- | --- | --- |
| macOS | Apple Silicon / Intel | `-macos-arm64` / `-macos-x64`（`.dmg`） |
| Windows | x64 / ARM64 | `-windows-x64` / `-windows-arm64`（`-setup.exe` 安装包与免安装 `.zip`） |
| Linux (GTK 4 / Qt 6) | x64 / ARM64 | `-linux-x64` / `-linux-arm64`（`.deb` 与 `.tar.gz`） |
| Android | arm64-v8a / armeabi-v7a / x86_64 | `-android`（`.apk`） |

> [!NOTE]
> 目前 macOS 与 Windows 发布包尚未配置商业开发者签名：macOS 首次打开如遇提示，可在「系统设置 › 隐私与安全性」中点击仍要打开；Windows 如弹出 SmartScreen 提示，可点击「更多信息 › 仍要运行」。

## 从源码构建 / Build from Source

Dlanor 基于 [Bern](https://github.com/AimesSoft/Bern) 构建。先安装与 `Cargo.toml` 相同提交版本的 `bern-cli`：

```sh
cargo install --locked --force --git https://github.com/AimesSoft/Bern.git --rev 6a58d82807afad077862c381c1a455759fa66409 bern-cli
```

获取仓库并运行测试、检查与启动应用：

```sh
git clone https://github.com/AimesSoft/Dlanor.git
cd Dlanor
cargo test --workspace --locked
bern check
bern run
```

构建或打包指定平台安装包（输出位于 `target/bern/dist`）：

```sh
bern package --target macos    # 或 windows / linux / linux_qt / android
```

如果需要配合本地并排放置的 Bern 源码仓库（`../Bern`）联合开发，可将本地覆盖示例复制为 `.cargo/config.toml`（已被 `.gitignore` 忽略）：

```sh
cp .cargo/config.local.example.toml .cargo/config.toml
```

## 开源协议与致谢 / License & Acknowledgments

基于 [MIT License](LICENSE) 开源。

- [Bern](https://github.com/AimesSoft/Bern)：跨平台 Rust 原生 UI 框架（无 WebView，直接生成 SwiftUI / WinUI 3 / GTK 4 / Qt 6 / Jetpack Compose 原生工程）
- [rayon](https://github.com/rayon-rs/rayon)：多线程工作窃取并行目录遍历与体积测算
- [sysinfo](https://github.com/GuillaumeGomez/sysinfo)：跨平台存储卷信息枚举
- [remove_dir_all](https://github.com/XAMPPRocky/remove_dir_all)：安全可靠的跨平台目录清理
