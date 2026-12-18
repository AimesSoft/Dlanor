## Dlanor 0.1.0

首个跨平台原生正式预览版，覆盖 **macOS（SwiftUI）**、**Windows（WinUI 3）**、**Linux（GTK 4 & Qt 6 双原生 UI 端）** 与 **Android（Jetpack Compose）**。

### 核心亮点
- **任务栏磁盘圆环与迷你浮窗**：在 macOS 菜单栏（原生 `NSPopover`）、Windows 系统托盘（WinUI 3 Acrylic）与 Linux 状态栏常驻实时抗锯齿磁盘占用圆环；左键弹出锚定浮窗快速切换卷/清理，右键打开快捷菜单；独立设置窗支持实时预览调节圆环样式（细环 / 标准 / 仪表弧）、配色模式（自适应 / 语义色 / 绯红）、警戒阈值与附加文字。
- **原生批量高速冷扫 + 聚焦级快照秒开**：内置各平台原生批量目录读取（macOS `getattrlistbulk(2)` + APFS Firmlink 桥接、Windows `FindFirstFileExW` 大缓冲、Linux/Android `opendir` + `fstatat`）、Arena 扁平索引树与多线程工作窃取扫描；支持紧凑二进制索引快照（`DLNRIDX1`）毫秒级秒开，macOS 端接入系统 `FSEvents` 游标实现离线变更重放与实时热更新。
- **三种空间可视化与构建产物清理**：同心环（Orbital）/ 柱状图 / 测绘网格自由切换，配套收集井二次确认安全清理与单趟并行开发产物清理（Rust Workspace / Node / Gradle / Xcode / Python / Flutter / CMake）。
- **全新圆盘赤针图标与全宽原生首页**：全平台统一应用浅色/深色图标（macOS Liquid Glass `.icon`、Windows `.ico`、Linux `hicolor`、Android 自适应图标），五端原生全宽铺满界面。

### 安装包说明
| 平台 | 架构 / UI 端 | 附件参考 |
| --- | --- | --- |
| macOS | Apple Silicon / Intel（SwiftUI） | `*-macos-arm64.dmg` / `*-macos-x64.dmg` |
| Windows | x64 / ARM64（WinUI 3） | `*-windows-x64*` / `*-windows-arm64*` |
| Linux (GTK 4) | x64 / ARM64（GTK 4 + libadwaita） | `*-linux-amd64.deb` / `*-linux-arm64.deb` / `.tar.gz` |
| Linux (Qt 6) | x64 / ARM64（Qt 6 Quick / QML） | `*-linux-amd64-qt.deb` / `*-linux-arm64-qt.deb` / `-qt.tar.gz` |
| Android | arm64-v8a / armeabi-v7a / x86_64（Compose） | `*-android*.apk` |
