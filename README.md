<div align="center">

<h1>Dlanor</h1>

<p><b>跨平台原生磁盘空间透视与构建产物清理工具，电脑和手机都能用。</b></p>

<p><sub>A cross-platform native disk space visualizer and build artifact cleaner built with Rust and Bern.</sub></p>

<p><sub>名字来自《海猫鸣泣之时》的德拉诺尔·A·诺克斯（Dlanor A. Knox），与其他同名作品或角色无关。</sub></p>

<p>
<img alt="Rust 1.99" src="https://img.shields.io/badge/Rust-1.99-CE422B?style=for-the-badge&logo=rust&logoColor=white">
<a href="https://github.com/AimesSoft/Bern"><img alt="Built with Bern" src="https://img.shields.io/badge/Built%20with-Bern-222222?style=for-the-badge"></a>
<a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-D1384B?style=for-the-badge"></a>
</p>

<p>
<img alt="macOS · SwiftUI" src="https://img.shields.io/badge/macOS-SwiftUI-555555?style=flat-square&logo=apple&logoColor=white">
<img alt="Windows · WinUI 3" src="https://img.shields.io/badge/Windows-WinUI%203-555555?style=flat-square&logo=windows11&logoColor=white">
<img alt="Linux · GTK 4" src="https://img.shields.io/badge/Linux-GTK%204-555555?style=flat-square&logo=gtk&logoColor=white">
<img alt="Android · Jetpack Compose" src="https://img.shields.io/badge/Android-Compose-555555?style=flat-square&logo=android&logoColor=white">
</p>

</div>

## 核心功能 / Features

- **磁盘卷总览启动页**：集中展示本地挂载存储卷的已用/可用容量与占比，提供常用目录快捷入口、文件夹拖放/点选扫描以及构建产物快扫入口。
- **三种空间可视化视图**：支持在 **同心环（Orbital 三层扇区 + 中央收集井）**、**柱状图（Bars）** 与 **测绘网格（Squarified Treemap）** 之间自由切换；测绘网格自动聚合尾部小项，支持点击下钻与面包屑回退，并用醒目红色高亮识别 Rust `target/` 与常见开发产物。
- **收集井 / 待清理篮（Collector）**：浏览目录时可将待清理文件夹或文件暂存至收集井，随时核对总占用比例与条目清单，经二次确认后多线程释放空间并即时局部刷新当前视图（内置根目录与非法路径保护）。
- **构建产物与 Rust 工作区清理（Dev Clean）**：结合 `kondo-lib` 与专用 Rust Workspace 特征校验（避免工作区根目录与子 crate 的 `target/` 重复统计），支持按生态类型（`Rust`、`Node`、`Gradle`、`Xcode`、`Python`、`其他`）和未改动天数（7 天 / 30 天 / 90 天以上）筛选，可勾选直接清理或加入收集井。
- **四端原生体验与双语/主题**：基于 [Bern](https://github.com/AimesSoft/Bern) 直接编译为各平台原生控件（macOS SwiftUI、Windows WinUI 3、Linux GTK 4、Android Jetpack Compose Material 3；Android 支持所有文件访问权限申请），支持浅色 / 深色 / 跟随系统主题与简体中文 / English 双语界面，并内置 IPC 控制通道。

## 下载 / Download

前往 [Releases](https://github.com/MCDFsteve/Dlanor/releases/latest) 下载对应系统的安装包：

| 平台 | 架构 / 形式 | 下载文件参考 |
| --- | --- | --- |
| macOS | Apple Silicon / Intel | `-macos-arm64` / `-macos-x64`（`.dmg`） |
| Windows | x64 / ARM64 | `-windows-x64` / `-windows-arm64`（`-setup.exe` 安装包与免安装 `.zip`） |
| Linux | x64 / ARM64 | `-linux-x64` / `-linux-arm64`（`.deb` 与 `.tar.gz`） |
| Android | arm64-v8a / armeabi-v7a / x86_64 | `-android`（`.apk`） |

> [!NOTE]
> 目前 macOS 与 Windows 发布包尚未配置商业开发者签名：macOS 首次打开如遇提示，可在「系统设置 › 隐私与安全性」中点击仍要打开；Windows 如弹出 SmartScreen 提示，可点击「更多信息 › 仍要运行」。

## 从源码构建 / Build from Source

Dlanor 基于 [Bern](https://github.com/AimesSoft/Bern) 构建。先安装与 `Cargo.toml` 相同提交版本的 `bern-cli`：

```sh
cargo install --locked --force --git https://github.com/AimesSoft/Bern.git --rev e5836f39d958cf2be337eeb42d3543baf7490801 bern-cli
```

获取仓库并运行测试、检查与启动应用：

```sh
git clone https://github.com/MCDFsteve/Dlanor.git
cd Dlanor
cargo test --workspace --locked
bern check
bern run
```

构建或打包指定平台安装包（输出位于 `target/bern/dist`）：

```sh
bern package --target macos    # 或 windows / linux / android
```

如果需要配合本地并排放置的 Bern 源码仓库（`../Bern`）联合开发，可将本地覆盖示例复制为 `.cargo/config.toml`（已被 `.gitignore` 忽略）：

```sh
cp .cargo/config.local.example.toml .cargo/config.toml
```

## 开源协议与致谢 / License & Acknowledgments

基于 [MIT License](LICENSE) 开源。

- [Bern](https://github.com/AimesSoft/Bern)：跨平台 Rust 原生 UI 框架（无 WebView，直接生成 SwiftUI / WinUI 3 / GTK 4 / Jetpack Compose 原生工程）
- [jwalk](https://github.com/Byron/jwalk) & [rayon](https://github.com/rayon-rs/rayon)：高速并发目录遍历与统计
- [sysinfo](https://github.com/GuillaumeGomez/sysinfo)：跨平台存储卷信息枚举
- [kondo](https://github.com/tbillington/kondo) (`kondo-lib`)：多生态项目构建产物识别
- [filesize](https://github.com/thomas-hiron/filesize-rs) & [remove_dir_all](https://github.com/XAMPPRocky/remove_dir_all)：实际磁盘占用估算与安全目录删除
