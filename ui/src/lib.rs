//! UI of Dlanor: Orbital Ring (Direction 2) — concentric three-ring sunburst,
//! circular collector well, color-coded directory list, and dev artifact cleaner.

use bern::prelude::*;
use dlanor_protocol::dlanor::{self, ArtifactKind, CleanAgeFilter, TileTone};

style! {
    motion {
        snappy: spring(period: 0.20, damping: 0.88),
    }

    Button.crimson_action {
        background: color(light: "#D1384B", dark: "#D1384B"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 8,
        hover: scale(1.02, snappy),
        pressed: scale(0.97, snappy),
        disabled: background(color(light: "#E4E2DC", dark: "#2A2D34")) + foreground(color(light: "#90939B", dark: "#686D78")) + opacity(0.75),
        settle: snappy,
    }

    Button.dot_steel {
        background: color(light: "#4F6F88", dark: "#486880"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_teal {
        background: color(light: "#4E6E54", dark: "#47674D"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_amber {
        background: color(light: "#8C6736", dark: "#825F30"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_plum {
        background: color(light: "#6D5E85", dark: "#64567B"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_sage {
        background: color(light: "#925849", dark: "#885042"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_slate {
        background: color(light: "#646870", dark: "#585C64"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_rust {
        background: color(light: "#D1384B", dark: "#D1384B"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_dev {
        background: color(light: "#A8633C", dark: "#965432"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.dot_muted {
        background: color(light: "#9599A3", dark: "#51555E"),
        foreground: color(light: "#FFFFFF", dark: "#FFFFFF"),
        corner: 5,
    }

    Button.tile_slate {
        background: color(light: "#DCE4EE", dark: "#28323E"),
        foreground: color(light: "#1A222D", dark: "#E6ECF4"),
        corner: 8,
    }

    Button.tile_steel {
        background: color(light: "#D2E2F1", dark: "#22364A"),
        foreground: color(light: "#14273A", dark: "#E2EFFA"),
        corner: 8,
    }

    Button.tile_teal {
        background: color(light: "#D7E6D5", dark: "#273A29"),
        foreground: color(light: "#192C1B", dark: "#E4F1E3"),
        corner: 8,
    }

    Button.tile_sage {
        background: color(light: "#E6D8D4", dark: "#3D2B27"),
        foreground: color(light: "#311B17", dark: "#F5E7E3"),
        corner: 8,
    }

    Button.tile_amber {
        background: color(light: "#EDE1CA", dark: "#403421"),
        foreground: color(light: "#362712", dark: "#F6EBD8"),
        corner: 8,
    }

    Button.tile_plum {
        background: color(light: "#E3DAE9", dark: "#352A3E"),
        foreground: color(light: "#2A1B35", dark: "#EFE6F5"),
        corner: 8,
    }

    Button.tile_rust {
        background: color(light: "#D1384B", dark: "#B42B3C"),
        foreground: color(light: "#FFFFFF", dark: "#FFF2F4"),
        corner: 8,
    }

    Button.tile_dev {
        background: color(light: "#C97848", dark: "#8C4D27"),
        foreground: color(light: "#2B1406", dark: "#FFF1E6"),
        corner: 8,
    }

    Button.tile_muted {
        background: color(light: "#E7E8EC", dark: "#26282E"),
        foreground: color(light: "#4F5460", dark: "#A5ABB8"),
        corner: 8,
    }
}

#[bern::value]
pub enum SideTab {
    #[label(tr! { "zh-Hans" => "目录结构", "en" => "Directories" })]
    Dir,
    #[label(tr! { "zh-Hans" => "构建产物", "en" => "Build Artifacts" })]
    Dev,
}

#[bern::value]
pub enum VizMode {
    #[label(tr! { "zh-Hans" => "同心环", "en" => "Orbital" })]
    Orbital,
    #[label(tr! { "zh-Hans" => "柱状图", "en" => "Bars" })]
    Bars,
    #[label(tr! { "zh-Hans" => "测绘网格", "en" => "Treemap" })]
    Treemap,
}

#[bern::value]
pub enum SettingsTab {
    #[label(tr! { "zh-Hans" => "任务栏", "en" => "Status Bar" })]
    StatusBar,
    #[label(tr! { "zh-Hans" => "关于", "en" => "About" })]
    About,
}

#[bern::session]
pub struct SettingsDraft {
    #[initial(SettingsTab::StatusBar)]
    pub tab: SettingsTab,
}

#[bern::session]
pub struct DlanorDraft {
    #[initial(SideTab::Dir)]
    pub side_tab: SideTab,
    #[initial(VizMode::Orbital)]
    pub viz_mode: VizMode,
    pub scan_folder: MediaSource,
    pub dev_folder: MediaSource,
    #[initial(0.62)]
    pub split_ratio: f64,
    #[initial(ArtifactKind::All)]
    pub dev_kind: ArtifactKind,
    #[initial(CleanAgeFilter::All)]
    pub dev_age: CleanAgeFilter,
    pub hovered_path: String,
    pub well_open: bool,
}

#[component]
pub fn app(
    app: dlanor::Client,
    windows: AppWindows,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        WindowSet(handle: AppWindows, primary: main) {
            Window(
                id: main,
                title: tr! { "zh-Hans" => "Dlanor", "en" => "Dlanor" },
                initial: open,
                width: 1240,
                height: 780,
                min_width: 520,
                min_height: 480
            ) {
                root_shell(app: app, windows: windows)
            }
            Window(
                id: settings,
                title: tr! { "zh-Hans" => "设置", "en" => "Settings" },
                role: settings,
                initial: closed,
                width: 480,
                height: 580,
                min_width: 420,
                min_height: 460
            ) {
                settings_view(app: app)
            }
            Window(
                id: tray_panel,
                title: tr! { "zh-Hans" => "磁盘空间", "en" => "Disk Space" },
                initial: closed,
                width: 328,
                height: 296,
                chrome: borderless,
                always_on_top: true,
                skip_taskbar: true,
                hide_on_deactivate: true
            ) {
                tray_panel_view(app: app, windows: windows)
            }
            StatusItem(
                source: app.tray_icon_source,
                template: app.tray_icon_template,
                title: app.tray_title,
                panel: tray_panel,
                image: "assets/tray.svg",
                label: tr! { "zh-Hans" => "Dlanor 磁盘空间", "en" => "Dlanor Disk Space" },
                login_item: true,
                shown: app.tray_enabled
            ) {
                CommandItem(
                    id: tray_refresh,
                    label: tr! { "zh-Hans" => "刷新磁盘空间", "en" => "Refresh Disk Space" }
                ) => app.refresh_volumes()
                CommandItem(
                    id: tray_open_settings,
                    label: tr! { "zh-Hans" => "圆环设置…", "en" => "Ring Settings…" }
                ) => windows.settings.open()
            }
        }
    }
}

#[component]
pub fn root_shell(
    app: dlanor::Client,
    windows: AppWindows,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        Stack(align: top) {
            Stack(enabled: !draft.well_open) {
                Column(gap: 0) {
                    error_strip(app: app)
                    app_header(app: app, windows: windows)
                    Divider
                    if !app.has_scan || app.show_volumes {
                        volumes_landing(app: app)
                    } else {
                        Adaptive(id: main_adaptive) {
                            Layout(size: expanded) {
                                SplitPane(
                                    id: orbital_split,
                                    axis: horizontal,
                                    ratio: draft.split_ratio,
                                    min_first: 380,
                                    min_second: 300
                                ) {
                                    visualization_stage(app: app, is_compact: false)
                                    right_panel(app: app, show_reclaimable_footer: true)
                                }
                            }
                            Layout(size: compact) {
                                Column(gap: 0) {
                                    ScrollView {
                                        Column(gap: 0) {
                                            visualization_stage(app: app, is_compact: true)
                                            Divider
                                            right_panel(app: app, show_reclaimable_footer: false)
                                        }
                                    }
                                    if app.reclaimable_count > 0 {
                                        Divider
                                        reclaimable_footer(app: app)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if draft.well_open {
                Modal(width: 460, cover: compact) {
                    well_modal(app: app)
                } => draft.well_open.set(false)
            }

            if app.dev_focus_seq > 0 {
                Watch(value: app.dev_focus_seq) => draft.side_tab.set(SideTab::Dev)
            }

            if app.settings_focus_seq > 0 {
                Watch(value: app.settings_focus_seq) => windows.settings.open()
            }

            if app.notice_seq > 0 {
                Toast(content: app.last_notice, icon: "checkmark.circle", key: app.notice_seq)
            }

            if app.confirm_clean_open {
                Alert(
                    title: tr! { "zh-Hans" => "确认释放磁盘空间？", "en" => "Free Disk Space?" },
                    message: tr! {
                        "zh-Hans" => "将永久删除收集井中的 {count} 项，释放 {size}。",
                        "en" => "Permanently delete {count} items in collector and free {size}.";
                        count: app.collector_count,
                        size: app.collector_size_label
                    }
                ) {
                    AlertAction(
                        id: cancel_collector_clean,
                        label: tr! { "zh-Hans" => "取消", "en" => "Cancel" },
                        role: cancel
                    ) => app.cancel_clean_collector()
                    AlertAction(
                        id: confirm_collector_clean,
                        label: tr! { "zh-Hans" => "确认释放", "en" => "Delete" },
                        role: destructive
                    ) => app.confirm_clean_collector()
                } => app.cancel_clean_collector()
            }

            if app.confirm_dev_clean_open {
                Alert(
                    title: tr! { "zh-Hans" => "确认清理所选构建产物？", "en" => "Clean Selected Artifacts?" },
                    message: tr! {
                        "zh-Hans" => "将永久删除 {count} 个产物目录，释放 {size}。",
                        "en" => "Permanently delete {count} artifact folders and free {size}.";
                        count: app.dev_selected_count,
                        size: app.dev_selected_size_label
                    }
                ) {
                    AlertAction(
                        id: cancel_dev_clean,
                        label: tr! { "zh-Hans" => "取消", "en" => "Cancel" },
                        role: cancel
                    ) => app.cancel_clean_dev_selected()
                    AlertAction(
                        id: confirm_dev_clean,
                        label: tr! { "zh-Hans" => "确认释放", "en" => "Delete" },
                        role: destructive
                    ) => app.confirm_clean_dev_selected()
                } => app.cancel_clean_dev_selected()
            }
        }
    }
}

#[component]
pub fn error_strip(app: dlanor::Client) -> impl View {
    ui! {
        Column(gap: 0) {
            if app.needs_all_files_permission {
                Banner(
                    id: all_files_banner,
                    severity: warning,
                    title: tr! { "zh-Hans" => "需要所有文件访问权限", "en" => "All Files Access Required" },
                    content: tr! { "zh-Hans" => "授予存储权限后即可扫描手机文件夹占用。", "en" => "Grant storage permission to analyze device folders." }
                ) {
                    Button(
                        id: grant_all_files,
                        label: tr! { "zh-Hans" => "前往授权", "en" => "Allow Access" },
                        prominence: prominent
                    ) => app.request_all_files_permission()
                }
            }
            if app.error_message != "" {
                Banner(
                    id: error_banner,
                    severity: error,
                    content: app.error_message
                ) => app.dismiss_error()
            }
        }
    }
}

#[component]
pub fn app_header(
    app: dlanor::Client,
    windows: AppWindows,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        Row(gap: 10, padding_x: 16, height: 50, align: center) {
            if !app.has_scan || app.show_volumes {
                Image(
                    source: "assets/mark.png",
                    width: 24,
                    height: 24,
                    label: tr! { "zh-Hans" => "Dlanor", "en" => "Dlanor" }
                )
                Text(content: tr! { "zh-Hans" => "Dlanor", "en" => "Dlanor" }, style: title3)
                if app.has_scan {
                    Button(
                        id: landing_back_scan,
                        label: tr! { "zh-Hans" => "返回工作台", "en" => "Back to Workspace" },
                        icon: "arrow.left",
                        prominence: plain
                    ) => app.toggle_volumes()
                }
                Spacer
                IconButton(
                    id: header_refresh_vols,
                    icon: "arrow.clockwise",
                    label: tr! { "zh-Hans" => "刷新卷", "en" => "Refresh Volumes" },
                    prominence: plain
                ) => app.refresh_volumes()
                IconButton(
                    id: header_open_settings_landing,
                    icon: "gearshape",
                    label: tr! { "zh-Hans" => "设置", "en" => "Settings" },
                    prominence: plain
                ) => windows.settings.open()
            } else {
                Button(
                    id: header_volumes_btn,
                    label: tr! { "zh-Hans" => "卷总览", "en" => "Volumes" },
                    icon: "server.rack"
                ) => app.toggle_volumes()
                Button(
                    id: header_pick_folder,
                    label: tr! { "zh-Hans" => "选择文件夹…", "en" => "Folder…" },
                    icon: "folder",
                    pick: draft.scan_folder,
                    files: "folder"
                ) => app.scan_folder(draft.scan_folder)

                ScrollView(axis: horizontal, indicators: hidden) {
                    Row(gap: 4, align: center) {
                        ForEach(items: app.breadcrumbs, key: id) |crumb| {
                            if crumb.is_current {
                                Text(content: crumb.name, style: headline)
                            } else {
                                Row(gap: 4, align: center) {
                                    Button(
                                        id: crumb_btn,
                                        label: crumb.name
                                    ) {
                                        Text(content: crumb.name, style: callout, emphasis: secondary)
                                    } => app.navigate_to(crumb.path)
                                    Text(
                                        content: tr! { "zh-Hans" => "›", "en" => "›" },
                                        style: caption,
                                        emphasis: tertiary
                                    )
                                }
                            }
                        }
                    }
                }

                if app.scanning {
                    Progress(label: tr! { "zh-Hans" => "扫描中", "en" => "Scanning" })
                    Text(
                        content: tr! {
                            "zh-Hans" => "{files} 文件 · {size}",
                            "en" => "{files} files · {size}";
                            files: app.scanned_files,
                            size: app.current_size_label
                        },
                        style: callout,
                        emphasis: secondary
                    )
                    Button(
                        id: cancel_scan,
                        label: tr! { "zh-Hans" => "停止", "en" => "Stop" },
                        icon: "xmark.circle"
                    ) => app.cancel_scan()
                } else {
                    IconButton(
                        id: header_rescan,
                        icon: "arrow.clockwise",
                        label: tr! { "zh-Hans" => "重新扫描", "en" => "Rescan" },
                        prominence: plain
                    ) => app.scan_path(app.scan_root_path)
                    Text(content: app.current_size_label, style: headline)
                }
                IconButton(
                    id: header_open_settings_workspace,
                    icon: "gearshape",
                    label: tr! { "zh-Hans" => "设置", "en" => "Settings" },
                    prominence: plain
                ) => windows.settings.open()
            }
        }
    }
}

#[component]
pub fn tray_panel_view(app: dlanor::Client, windows: AppWindows) -> impl View {
    ui! {
        Column(gap: 0, padding: 14) {
            Row(gap: 12, padding_y: 4, align: center) {
                Image(
                    source: app.tray_preview_source,
                    label: app.tray_volume_name,
                    width: 48,
                    height: 48,
                    fit: contain
                )
                Column(gap: 2, align: leading) {
                    Row(gap: 6, align: center) {
                        Text(content: app.tray_volume_name, style: headline, lines: 1)
                        if app.tray_is_warning {
                            Badge(
                                content: tr! { "zh-Hans" => "空间紧张", "en" => "Low Space" },
                                tone: error
                            )
                        }
                    }
                    Text(
                        content: tr! {
                            "zh-Hans" => "{free} 可用",
                            "en" => "{free} free";
                            free: app.tray_free_label
                        },
                        style: title3
                    )
                    Text(
                        content: tr! {
                            "zh-Hans" => "{used} / {total} · {pct}",
                            "en" => "{used} / {total} · {pct}";
                            used: app.tray_used_label,
                            total: app.tray_total_label,
                            pct: app.tray_percent_label
                        },
                        style: caption,
                        emphasis: secondary,
                        lines: 1
                    )
                }
                Spacer
                IconButton(
                    id: tray_panel_refresh,
                    icon: "arrow.clockwise",
                    label: tr! { "zh-Hans" => "刷新", "en" => "Refresh" },
                    prominence: plain
                ) => app.refresh_volumes()
            }

            Divider

            ScrollView {
                Column(gap: 6, padding_y: 8) {
                    ForEach(items: app.volumes, key: id) |vol| {
                        Row(gap: 8, padding_x: 4, padding_y: 4, align: center) {
                            Button(id: tray_pick_vol, label: vol.name) {
                                Column(gap: 4, align: leading) {
                                    Row(gap: 6, align: center) {
                                        if vol.id == app.tray_volume_id {
                                            Label(title: vol.name, icon: "checkmark.circle.fill")
                                        } else {
                                            Label(title: vol.name, icon: "server.rack")
                                        }
                                        Spacer
                                    }
                                    Progress(value: vol.used_ratio)
                                    Text(
                                        content: vol.summary,
                                        style: caption,
                                        emphasis: secondary,
                                        lines: 1
                                    )
                                }
                            } => app.set_tray_volume(vol.id)
                        }
                    }
                }
            }

            Spacer
            Divider

            Row(gap: 8, padding_y: 8, align: center) {
                Button(
                    id: tray_panel_open_main,
                    label: tr! { "zh-Hans" => "打开 Dlanor", "en" => "Open Dlanor" },
                    prominence: prominent
                ) => windows.main.open()
                Button(
                    id: tray_panel_dev_clean,
                    label: tr! { "zh-Hans" => "清理缓存", "en" => "Dev Clean" }
                ) => app.quick_open_dev_clean()
                Spacer
                IconButton(
                    id: tray_panel_settings,
                    icon: "gearshape",
                    label: tr! { "zh-Hans" => "设置", "en" => "Settings" },
                    prominence: plain
                ) => windows.settings.open()
            }

            if app.dev_focus_seq > 0 {
                Watch(value: app.dev_focus_seq) => windows.main.open()
            }
        }
    }
}

#[component]
pub fn settings_view(app: dlanor::Client, #[session] settings: SettingsDraft) -> impl View {
    ui! {
        Tabs(id: settings_tabs, selection: settings.tab) {
            Tab(
                value: SettingsTab::StatusBar,
                label: tr! { "zh-Hans" => "任务栏", "en" => "Status Bar" },
                icon: "gearshape"
            ) {
                Column(gap: 0) {
                    Row(gap: 14, padding_x: 20, padding_y: 16, align: center) {
                        Image(
                            source: app.tray_preview_source,
                            label: app.tray_volume_name,
                            width: 48,
                            height: 48,
                            fit: contain
                        )
                        Column(gap: 2, align: leading) {
                            Text(content: app.tray_volume_name, style: headline, lines: 1)
                            Text(
                                content: tr! {
                                    "zh-Hans" => "已用 {pct} · 可用 {free}",
                                    "en" => "{pct} used · {free} free";
                                    pct: app.tray_percent_label,
                                    free: app.tray_free_label
                                },
                                style: callout,
                                emphasis: secondary
                            )
                        }
                        Spacer
                        Row(gap: 5, padding_x: 10, padding_y: 6, align: center) {
                            Image(
                                source: app.tray_icon_source,
                                label: app.tray_volume_name,
                                width: 18,
                                height: 18,
                                fit: contain
                            )
                            if app.tray_title != "" {
                                Text(content: app.tray_title, style: callout)
                            }
                        }
                    }

                    Divider

                    ScrollView {
                        Form {
                            Section(title: tr! { "zh-Hans" => "任务栏", "en" => "Status Bar" }) {
                                Switch(
                                    id: settings_tray_enabled,
                                    label: tr! { "zh-Hans" => "显示磁盘圆环", "en" => "Show Disk Ring" },
                                    checked: app.tray_enabled
                                ) => app.set_tray_enabled(app.tray_enabled)

                                Switch(
                                    id: settings_login_item,
                                    label: tr! { "zh-Hans" => "登录时自动启动", "en" => "Open at Login" },
                                    login_item: true
                                )

                                Picker(
                                    id: settings_tray_volume,
                                    label: tr! { "zh-Hans" => "监控磁盘", "en" => "Volume" },
                                    selected: app.tray_volume_id,
                                    items: app.volumes,
                                    key: id,
                                    item_label: name,
                                    style: menu
                                ) => app.set_tray_volume(app.tray_volume_id)

                                Picker(
                                    id: settings_tray_title_mode,
                                    label: tr! { "zh-Hans" => "附加文字", "en" => "Label" },
                                    selected: app.tray_title_mode,
                                    style: segmented
                                ) => app.set_tray_title_mode(app.tray_title_mode)
                            }

                            Section(title: tr! { "zh-Hans" => "圆环外观", "en" => "Ring Style" }) {
                                Picker(
                                    id: settings_ring_style,
                                    label: tr! { "zh-Hans" => "样式", "en" => "Shape" },
                                    selected: app.tray_ring_style,
                                    style: segmented
                                ) => app.set_tray_ring_style(app.tray_ring_style)

                                Picker(
                                    id: settings_color_mode,
                                    label: tr! { "zh-Hans" => "配色", "en" => "Color" },
                                    selected: app.tray_color_mode,
                                    style: segmented
                                ) => app.set_tray_color_mode(app.tray_color_mode)

                                Row(gap: 6, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "警戒阈值", "en" => "Alert Threshold" },
                                        style: callout
                                    )
                                    Spacer
                                    Switch(
                                        id: warn_75,
                                        label: tr! { "zh-Hans" => "75%", "en" => "75%" },
                                        checked: app.tray_warn_threshold == 75,
                                        style: button
                                    ) => app.set_tray_warn_threshold(75)
                                    Switch(
                                        id: warn_80,
                                        label: tr! { "zh-Hans" => "80%", "en" => "80%" },
                                        checked: app.tray_warn_threshold == 80,
                                        style: button
                                    ) => app.set_tray_warn_threshold(80)
                                    Switch(
                                        id: warn_85,
                                        label: tr! { "zh-Hans" => "85%", "en" => "85%" },
                                        checked: app.tray_warn_threshold == 85,
                                        style: button
                                    ) => app.set_tray_warn_threshold(85)
                                    Switch(
                                        id: warn_90,
                                        label: tr! { "zh-Hans" => "90%", "en" => "90%" },
                                        checked: app.tray_warn_threshold == 90,
                                        style: button
                                    ) => app.set_tray_warn_threshold(90)
                                    Switch(
                                        id: warn_95,
                                        label: tr! { "zh-Hans" => "95%", "en" => "95%" },
                                        checked: app.tray_warn_threshold == 95,
                                        style: button
                                    ) => app.set_tray_warn_threshold(95)
                                }
                            }
                        }
                    }
                }
            }

            Tab(
                value: SettingsTab::About,
                label: tr! { "zh-Hans" => "关于", "en" => "About" },
                icon: "info.circle"
            ) {
                Column(gap: 0) {
                    Row(gap: 14, padding_x: 20, padding_y: 18, align: center) {
                        Image(
                            source: "assets/mark.png",
                            width: 56,
                            height: 56,
                            label: tr! { "zh-Hans" => "Dlanor", "en" => "Dlanor" }
                        )
                        Column(gap: 3, align: leading) {
                            Row(gap: 8, align: center) {
                                Text(content: tr! { "zh-Hans" => "Dlanor", "en" => "Dlanor" }, style: title2)
                                Text(content: tr! { "zh-Hans" => "v0.1.0", "en" => "v0.1.0" }, style: callout, emphasis: secondary)
                            }
                            Text(
                                content: tr! {
                                    "zh-Hans" => "跨平台原生磁盘空间透视与构建产物清理工具",
                                    "en" => "Cross-platform native disk space visualizer & build artifact cleaner"
                                },
                                style: callout,
                                emphasis: secondary
                            )
                        }
                        Spacer
                    }

                    Divider

                    ScrollView {
                        Form {
                            Section {
                                Row(gap: 10, align: center) {
                                    Text(content: tr! { "zh-Hans" => "版本", "en" => "Version" }, style: body)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "0.1.0", "en" => "0.1.0" }, style: callout, emphasis: secondary)
                                }
                                Row(gap: 10, align: center) {
                                    Text(content: tr! { "zh-Hans" => "原生引擎", "en" => "Framework" }, style: body)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "Rust · Bern", "en" => "Rust · Bern" }, style: callout, emphasis: secondary)
                                }
                                Row(gap: 10, align: center) {
                                    Text(content: tr! { "zh-Hans" => "开源协议", "en" => "License" }, style: body)
                                    Spacer
                                    Text(content: tr! { "zh-Hans" => "MIT License", "en" => "MIT License" }, style: callout, emphasis: secondary)
                                }
                            }

                            Section(
                                footer: tr! {
                                    "zh-Hans" => "名字来自《海猫鸣泣之时》的德拉诺尔·A·诺克斯（Dlanor A. Knox），与其他同名作品或角色无关。",
                                    "en" => "Named after Dlanor A. Knox from Umineko When They Cry."
                                }
                            ) {
                                Button(
                                    id: about_open_github,
                                    label: tr! { "zh-Hans" => "GitHub 仓库", "en" => "GitHub Repository" },
                                    icon: "link",
                                    width: fill
                                ) => app.open_url("https://github.com/MCDFsteve/Dlanor")

                                Button(
                                    id: about_open_releases,
                                    label: tr! { "zh-Hans" => "版本发布与下载", "en" => "Releases & Downloads" },
                                    icon: "arrow.down.circle",
                                    width: fill
                                ) => app.open_url("https://github.com/MCDFsteve/Dlanor/releases")

                                Button(
                                    id: about_open_bern,
                                    label: tr! { "zh-Hans" => "Bern 框架", "en" => "Bern Framework" },
                                    icon: "globe",
                                    width: fill
                                ) => app.open_url("https://github.com/AimesSoft/Bern")
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn volumes_landing(app: dlanor::Client, #[session] draft: DlanorDraft) -> impl View {
    ui! {
        NativeView(
            id: orbital_landing,
            label: tr! { "zh-Hans" => "磁盘卷总览", "en" => "Storage Volumes" },
            swiftui: "volumes_landing.swiftui.swift",
            compose: "volumes_landing.compose.kt",
        ) {
            NativeValue(name: landing_json, value: app.landing_json)
            NativeText(name: free_space_label, content: tr! { "zh-Hans" => "可用空间", "en" => "Free Space" })
            NativeText(name: used_label, content: tr! { "zh-Hans" => "已用", "en" => "Used" })
            NativeText(name: free_label, content: tr! { "zh-Hans" => "可用", "en" => "Available" })
            NativeText(name: scan_prefix, content: tr! { "zh-Hans" => "扫描", "en" => "Scan" })
            NativeText(name: browse_folder_label, content: tr! { "zh-Hans" => "浏览文件夹…", "en" => "Browse…" })
            NativeText(name: shortcuts_title, content: tr! { "zh-Hans" => "快捷目录", "en" => "Shortcuts" })
            NativeText(name: drop_panel_title, content: tr! { "zh-Hans" => "文件夹投递与构建清理", "en" => "Folder Drop & Dev Clean" })
            NativeText(name: drop_zone_hint, content: tr! { "zh-Hans" => "拖入或点选文件夹", "en" => "Drop or Pick Folder" })
            NativeText(name: drop_zone_active, content: tr! { "zh-Hans" => "松开即可开始扫描", "en" => "Drop to Scan" })
            NativeText(name: dev_clean_title, content: tr! { "zh-Hans" => "构建产物快扫", "en" => "Quick Dev Clean" })
            NativeText(name: dev_clean_sub, content: tr! { "zh-Hans" => "target / node_modules / DerivedData", "en" => "target / node_modules / DerivedData" })
            NativeText(name: dev_clean_unscanned, content: tr! { "zh-Hans" => "立即扫描", "en" => "Scan Now" })
            NativeText(name: volumes_title, content: tr! { "zh-Hans" => "切换磁盘卷", "en" => "Volumes" })
            NativeText(name: no_volumes_label, content: tr! { "zh-Hans" => "未检测到存储卷", "en" => "No Storage Volumes" })

            NativeInput(
                id: scan_target_path,
                label: tr! { "zh-Hans" => "扫描路径", "en" => "Scan Path" },
                current: app.last_landing_path,
            ) => app.scan_path(app.last_landing_path)
            NativeAction(
                id: quick_dev_clean,
                label: tr! { "zh-Hans" => "构建产物快扫", "en" => "Quick Dev Clean" },
            ) => app.quick_open_dev_clean()
            NativeAction(
                id: refresh_vols,
                label: tr! { "zh-Hans" => "刷新卷", "en" => "Refresh Volumes" },
            ) => app.refresh_volumes()

            Fallback {
                ScrollView {
                    Column(gap: 18, padding_x: 24, padding_y: 20) {
                        Section {
                            Row(gap: 22, padding_x: 8, padding_y: 12, align: center) {
                                Image(
                                    source: app.tray_preview_source,
                                    label: app.tray_volume_name,
                                    width: 108,
                                    height: 108,
                                    fit: contain
                                )
                                Column(gap: 8, align: leading) {
                                    Row(gap: 10, align: center) {
                                        Text(content: app.tray_volume_name, style: title2, lines: 1)
                                        Text(content: app.tray_volume_path, style: code, emphasis: secondary, lines: 1)
                                        Spacer
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "已用 {pct}",
                                                "en" => "{pct} used";
                                                pct: app.tray_percent_label
                                            },
                                            style: callout,
                                            emphasis: secondary
                                        )
                                    }
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "已用 {used} / {total} · 可用 {free}",
                                            "en" => "Used {used} / {total} · {free} free";
                                            used: app.tray_used_label,
                                            total: app.tray_total_label,
                                            free: app.tray_free_label
                                        },
                                        style: subheadline,
                                        emphasis: secondary,
                                        lines: 1
                                    )
                                    Progress(value: app.tray_used_ratio)
                                    Row(gap: 10, padding_y: 4, align: center) {
                                        Spacer
                                        Button(
                                            id: landing_pick_folder,
                                            label: tr! { "zh-Hans" => "浏览文件夹…", "en" => "Browse…" },
                                            icon: "folder",
                                            pick: draft.scan_folder,
                                            files: "folder"
                                        ) => app.scan_folder(draft.scan_folder)
                                        Button(
                                            id: landing_scan_primary,
                                            label: tr! {
                                                "zh-Hans" => "扫描 {name}",
                                                "en" => "Scan {name}";
                                                name: app.tray_volume_name
                                            },
                                            icon: "magnifyingglass",
                                            prominence: prominent
                                        ) => app.scan_path(app.tray_volume_path)
                                    }
                                }
                            }
                            if app.has_multiple_volumes {
                                ForEach(items: app.volumes, key: id) |vol| {
                                    Button(id: scan_vol_row, label: vol.name, width: fill) {
                                        Row(gap: 10, padding_y: 4, align: center) {
                                            Label(title: vol.name, icon: "server.rack")
                                            Text(content: vol.path, style: code, emphasis: secondary, lines: 1)
                                            Spacer
                                            Text(content: vol.summary, style: caption, emphasis: secondary, lines: 1)
                                        }
                                    } => app.scan_path(vol.path)
                                }
                            }
                        }

                        Row(gap: 18, align: top) {
                            Section(title: tr! { "zh-Hans" => "快捷目录", "en" => "Shortcuts" }) {
                                ForEach(items: app.shortcuts, key: id) |sc| {
                                    Button(id: landing_shortcut_row, label: sc.name, width: fill) {
                                        Row(gap: 10, padding_y: 4, align: center) {
                                            Column(gap: 2, align: leading) {
                                                Text(content: sc.name, style: body, lines: 1)
                                                Text(content: sc.display_path, style: code, emphasis: secondary, lines: 1)
                                            }
                                            Spacer
                                            Text(content: tr! { "zh-Hans" => "扫描 ›", "en" => "Scan ›" }, style: caption, emphasis: secondary)
                                        }
                                    } => app.scan_path(sc.path)
                                }
                            }

                            Section(title: tr! { "zh-Hans" => "文件夹扫描与构建清理", "en" => "Folder Scan & Dev Clean" }) {
                                Button(id: landing_quick_dev, label: tr! { "zh-Hans" => "构建产物快扫", "en" => "Quick Dev Clean" }, width: fill) {
                                    Row(gap: 10, padding_y: 4, align: center) {
                                        Column(gap: 2, align: leading) {
                                            Text(content: tr! { "zh-Hans" => "构建产物快扫", "en" => "Quick Dev Clean" }, style: body)
                                            Text(content: tr! { "zh-Hans" => "target / node_modules / DerivedData", "en" => "target / node_modules / DerivedData" }, style: code, emphasis: secondary, lines: 1)
                                        }
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "立即扫描 ›", "en" => "Scan Now ›" }, style: callout)
                                    }
                                } => app.quick_open_dev_clean()
                                Button(
                                    id: landing_pick_folder_alt,
                                    label: tr! { "zh-Hans" => "选择指定文件夹…", "en" => "Pick Folder…" },
                                    width: fill,
                                    pick: draft.scan_folder,
                                    files: "folder"
                                ) {
                                    Row(gap: 10, padding_y: 6, align: center) {
                                        Text(content: tr! { "zh-Hans" => "选择指定文件夹…", "en" => "Pick Folder…" }, style: body)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "浏览 ›", "en" => "Browse ›" }, style: caption, emphasis: secondary)
                                    }
                                } => app.scan_folder(draft.scan_folder)
                                Button(
                                    id: landing_refresh_vols,
                                    label: tr! { "zh-Hans" => "刷新存储卷", "en" => "Refresh Volumes" },
                                    width: fill
                                ) {
                                    Row(gap: 10, padding_y: 6, align: center) {
                                        Text(content: tr! { "zh-Hans" => "刷新存储卷", "en" => "Refresh Volumes" }, style: body)
                                        Spacer
                                        Text(content: tr! { "zh-Hans" => "刷新 ›", "en" => "Refresh ›" }, style: caption, emphasis: secondary)
                                    }
                                } => app.refresh_volumes()
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn visualization_stage(
    app: dlanor::Client,
    is_compact: bool,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 8, padding_x: 14, padding_y: 10, align: center) {
                Picker(
                    id: viz_mode_picker,
                    label: tr! { "zh-Hans" => "视图模式", "en" => "View Mode" },
                    value: draft.viz_mode,
                    style: segmented,
                    label_hidden: true
                )
                Spacer
                if app.can_go_up {
                    Button(
                        id: viz_go_up,
                        label: tr! { "zh-Hans" => "返回上级", "en" => "Go Up" },
                        icon: "arrow.uturn.backward",
                        prominence: plain
                    ) => app.navigate_up()
                }
            }
            Divider
            match draft.viz_mode {
                VizMode::Orbital => {
                    orbital_ring_view(app: app, is_compact: is_compact, viz_mode_id: 0)
                }
                VizMode::Bars => {
                    orbital_ring_view(app: app, is_compact: is_compact, viz_mode_id: 1)
                }
                VizMode::Treemap => {
                    orbital_ring_view(app: app, is_compact: is_compact, viz_mode_id: 2)
                }
            }
        }
    }
}

#[component]
pub fn orbital_ring_view(
    app: dlanor::Client,
    is_compact: bool,
    viz_mode_id: i64,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        NativeView(
            id: orbital_ring,
            label: tr! { "zh-Hans" => "空间可视化视图", "en" => "Space Visualization" },
            swiftui: "orbital_ring.swiftui.swift",
            compose: "orbital_ring.compose.kt",
        ) {
            NativeValue(name: arcs_json, value: app.orbital_json)
            NativeValue(name: stage_items_json, value: app.stage_items_json)
            NativeValue(name: root_name, value: app.current_name)
            NativeValue(name: root_size, value: app.current_size_label)
            NativeValue(name: can_go_up, value: app.can_go_up)
            NativeValue(name: is_compact, value: is_compact)
            NativeValue(name: viz_mode_id, value: viz_mode_id)
            NativeValue(name: collector_count, value: app.collector_count)
            NativeValue(name: collector_size, value: app.collector_size_label)
            NativeValue(name: collector_ratio, value: app.collector_ratio)
            NativeText(name: well_title, content: tr! { "zh-Hans" => "收集井", "en" => "Collector" })
            NativeText(name: clean_label, content: tr! { "zh-Hans" => "清理", "en" => "Clean" })
            NativeText(name: empty_label, content: tr! { "zh-Hans" => "空目录", "en" => "Empty" })
            NativeText(name: back_hint, content: tr! { "zh-Hans" => "点击返回上级", "en" => "Tap to go up" })
            NativeText(name: rust_badge, content: tr! { "zh-Hans" => "Rust target", "en" => "Rust target" })
            NativeText(name: composition_title, content: tr! { "zh-Hans" => "空间构成", "en" => "Composition" })
            NativeText(name: other_items_prefix, content: tr! { "zh-Hans" => "其余", "en" => "Other" })
            NativeText(name: items_unit, content: tr! { "zh-Hans" => "项", "en" => "items" })
            NativeText(name: stage_hint, content: tr! { "zh-Hans" => "加入收集井", "en" => "Stage" })
            NativeText(name: unstaged_hint, content: tr! { "zh-Hans" => "移出收集井", "en" => "Unstage" })
            NativeDraft(name: hovered_path, value: draft.hovered_path)
            NativeInput(
                id: navigate_path,
                label: tr! { "zh-Hans" => "下钻目录", "en" => "Open Folder" },
                current: app.current_path,
            ) => app.navigate_to(app.current_path)
            NativeInput(
                id: stage_path,
                label: tr! { "zh-Hans" => "加入收集井", "en" => "Stage in Collector" },
                current: app.last_staged_path,
            ) => app.collector_toggle(app.last_staged_path)
            NativeAction(
                id: go_up,
                label: tr! { "zh-Hans" => "返回上级", "en" => "Go Up" },
                enabled: app.can_go_up,
            ) => app.navigate_up()
            NativeAction(
                id: open_well,
                label: tr! { "zh-Hans" => "查看收集井", "en" => "Open Collector" },
            ) => draft.well_open.set(true)
            NativeAction(
                id: clean_well,
                label: tr! { "zh-Hans" => "释放空间", "en" => "Clean Collector" },
                enabled: app.collector_count > 0,
            ) => app.request_clean_collector()

            Fallback {
                Column(gap: 8, padding: 12) {
                    if viz_mode_id == 1 {
                        ScrollView {
                            Column(gap: 8, padding: 4) {
                                ForEach(items: app.entries, key: id) |entry| {
                                    Row(gap: 8, align: center) {
                                        tone_dot(app: app, entry: entry)
                                        Button(id: fb_bar_open, label: entry.name, width: fill) {
                                            Column(gap: 4, align: leading) {
                                                Row(gap: 6, align: center) {
                                                    Text(content: entry.name, style: headline, lines: 1)
                                                    if entry.is_rust_target {
                                                        Badge(content: entry.tag, tone: error)
                                                    }
                                                    Spacer
                                                    Text(content: entry.size_label, style: callout)
                                                    Text(content: entry.share_label, style: caption, emphasis: secondary)
                                                }
                                                Progress(value: entry.share, label: entry.share_label)
                                            }
                                        } => app.navigate_to(entry.path)
                                        IconButton(
                                            id: fb_bar_stage,
                                            icon: "trash",
                                            label: tr! { "zh-Hans" => "加入/移出收集井", "en" => "Toggle Collector" },
                                            prominence: plain
                                        ) => app.collector_toggle(entry.path)
                                    }
                                }
                            }
                        }
                    } else {
                        ScaleBox(width: 640, height: 560) {
                            ForEach(items: app.tiles, key: id) |tile| {
                                Positioned(x: tile.x, y: tile.y, width: tile.w, height: tile.h) {
                                    fallback_tile(app: app, tile: tile)
                                }
                            }
                        }
                    }
                    Row(gap: 10, padding_x: 8, padding_y: 6, align: center) {
                        Button(
                            id: fb_open_well,
                            label: tr! {
                                "zh-Hans" => "收集井 · {count} 项 · {size}",
                                "en" => "Collector · {count} · {size}";
                                count: app.collector_count,
                                size: app.collector_size_label
                            },
                            icon: "trash"
                        ) => draft.well_open.set(true)
                        Spacer
                        Button(
                            id: fb_clean_well,
                            label: tr! { "zh-Hans" => "清理", "en" => "Clean" },
                            variant: crimson_action,
                            enabled: app.collector_count > 0
                        ) => app.request_clean_collector()
                    }
                }
            }
        }
    }
}

#[component]
pub fn right_panel(
    app: dlanor::Client,
    show_reclaimable_footer: bool,
    #[session] draft: DlanorDraft,
) -> impl View {
    ui! {
        Column(gap: 0) {
            Row(gap: 8, padding_x: 14, padding_y: 10, align: center) {
                Picker(
                    id: side_tab_picker,
                    label: tr! { "zh-Hans" => "面板", "en" => "Panel" },
                    value: draft.side_tab,
                    style: segmented,
                    label_hidden: true
                )
                Spacer
                if draft.side_tab == SideTab::Dir {
                    Row(gap: 6, align: center) {
                        if app.reclaimable_count > 0 {
                            Badge(
                                content: tr! {
                                    "zh-Hans" => "可释放 {n}",
                                    "en" => "{n} reclaimable";
                                    n: app.reclaimable_count
                                },
                                tone: error
                            )
                        }
                        Text(
                            content: tr! {
                                "zh-Hans" => "{n} 项",
                                "en" => "{n} items";
                                n: app.entry_count
                            },
                            style: caption,
                            emphasis: secondary
                        )
                    }
                } else if app.dev_rust_count > 0 {
                    Badge(
                        content: tr! {
                            "zh-Hans" => "Rust {n}",
                            "en" => "Rust {n}";
                            n: app.dev_rust_count
                        },
                        tone: error
                    )
                }
            }
            Divider
            match draft.side_tab {
                SideTab::Dir => { directory_panel(app: app, show_reclaimable_footer: show_reclaimable_footer) }
                SideTab::Dev => { dev_panel(app: app) }
            }
        }
    }
}

#[component]
pub fn directory_panel(app: dlanor::Client, show_reclaimable_footer: bool) -> impl View {
    ui! {
        Column(gap: 0) {
            ScrollView {
                Column(gap: 2, padding: 10) {
                    ForEach(items: app.entries, key: id) |entry| {
                        Row(gap: 8, padding_x: 8, padding_y: 6, align: center) {
                            tone_dot(app: app, entry: entry)
                            Button(id: dir_row_open, label: entry.name, width: fill) {
                                Row(gap: 6, align: center) {
                                    Text(content: entry.name, style: body, lines: 1)
                                    if entry.is_rust_target {
                                        Badge(content: entry.tag, tone: error)
                                    }
                                    Spacer
                                    Column(gap: 1, align: trailing) {
                                        Text(content: entry.size_label, style: callout, lines: 1)
                                        Text(content: entry.share_label, style: caption, emphasis: secondary, lines: 1)
                                    }
                                }
                                ContextMenu {
                                    MenuItem(id: dir_ctx_stage, label: tr! { "zh-Hans" => "加入/移出收集井", "en" => "Toggle Collector" }, icon: "trash") => app.collector_toggle(entry.path)
                                    MenuItem(id: dir_ctx_reveal, label: tr! { "zh-Hans" => "在文件管理器中显示", "en" => "Reveal in File Manager" }, icon: "folder") => app.open_in_file_manager(entry.path)
                                    MenuItem(id: dir_ctx_copy, label: tr! { "zh-Hans" => "复制路径", "en" => "Copy Path" }, icon: "square.on.square") => app.copy_path(entry.path)
                                }
                            } => app.navigate_to(entry.path)
                            if entry.in_collector {
                                IconButton(
                                    id: dir_stage_on,
                                    icon: "checkmark.circle",
                                    label: tr! { "zh-Hans" => "移出收集井", "en" => "Remove from Collector" },
                                    prominence: plain
                                ) => app.collector_toggle(entry.path)
                            } else {
                                IconButton(
                                    id: dir_stage_off,
                                    icon: "plus",
                                    label: tr! { "zh-Hans" => "加入收集井", "en" => "Add to Collector" },
                                    prominence: plain
                                ) => app.collector_toggle(entry.path)
                            }
                        }
                    }
                }
            }
            if show_reclaimable_footer && app.reclaimable_count > 0 {
                Divider
                reclaimable_footer(app: app)
            }
        }
    }
}

#[component]
pub fn reclaimable_footer(app: dlanor::Client) -> impl View {
    ui! {
        Row(gap: 10, padding_x: 14, padding_y: 10, align: center) {
            Column(gap: 1, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "可释放构建产物 · {count} 项",
                        "en" => "Reclaimable artifacts · {count}";
                        count: app.reclaimable_count
                    },
                    style: caption,
                    emphasis: secondary
                )
                Text(content: app.reclaimable_size_label, style: headline, color: status.error)
            }
            Spacer
            Button(
                id: stage_all_reclaimable_btn,
                label: tr! { "zh-Hans" => "全部加入收集井", "en" => "Stage All" },
                variant: crimson_action
            ) => app.stage_all_reclaimable()
        }
    }
}

#[component]
pub fn tone_dot(app: dlanor::Client, entry: dlanor::DirEntry) -> impl View {
    ui! {
        match entry.tone {
            TileTone::Steel => {
                Button(id: dot_btn_steel, label: entry.name, variant: dot_steel) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Teal => {
                Button(id: dot_btn_teal, label: entry.name, variant: dot_teal) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Amber => {
                Button(id: dot_btn_amber, label: entry.name, variant: dot_amber) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Plum => {
                Button(id: dot_btn_plum, label: entry.name, variant: dot_plum) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Sage => {
                Button(id: dot_btn_sage, label: entry.name, variant: dot_sage) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Slate => {
                Button(id: dot_btn_slate, label: entry.name, variant: dot_slate) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::RustAlert => {
                Button(id: dot_btn_rust, label: entry.name, variant: dot_rust) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::DevWarn => {
                Button(id: dot_btn_dev, label: entry.name, variant: dot_dev) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
            TileTone::Muted => {
                Button(id: dot_btn_muted, label: entry.name, variant: dot_muted) {
                    Column(width: 10, height: 10) { Spacer }
                } => app.navigate_to(entry.path)
            }
        }
    }
}

#[component]
pub fn dev_panel(app: dlanor::Client, #[session] draft: DlanorDraft) -> impl View {
    ui! {
        Column(gap: 0) {
            Column(gap: 8, padding: 12) {
                Flow(gap: 8) {
                    Button(
                        id: pick_dev_dir,
                        label: tr! { "zh-Hans" => "选择项目目录…", "en" => "Choose Folder…" },
                        icon: "folder",
                        pick: draft.dev_folder,
                        files: "folder"
                    ) => app.scan_dev_folder(draft.dev_folder)
                    if app.dev_scanned {
                        Button(
                            id: scan_dev_rescan,
                            label: tr! { "zh-Hans" => "重扫", "en" => "Rescan" },
                            icon: "arrow.clockwise"
                        ) => app.scan_dev_path(app.dev_root_path)
                    } else {
                        Button(
                            id: scan_dev_now,
                            label: tr! { "zh-Hans" => "扫描默认目录", "en" => "Scan Home" },
                            icon: "arrow.clockwise",
                            prominence: prominent
                        ) => app.scan_dev_path(app.dev_root_path)
                    }
                    Spacer
                    if app.dev_scanning {
                        Progress(label: tr! { "zh-Hans" => "扫描中", "en" => "Scanning" })
                    }
                }
                Flow(gap: 8) {
                    Picker(
                        id: dev_kind_picker,
                        label: tr! { "zh-Hans" => "类型", "en" => "Type" },
                        value: draft.dev_kind,
                        style: chips,
                        label_hidden: true
                    ) => app.set_dev_filter_kind(draft.dev_kind)
                    Spacer
                    Picker(
                        id: dev_age_picker,
                        label: tr! { "zh-Hans" => "时间", "en" => "Age" },
                        value: draft.dev_age,
                        style: menu
                    ) => app.set_dev_filter_age(draft.dev_age)
                }
                if app.dev_scanned {
                    Row(gap: 8, align: center) {
                        Text(
                            content: tr! {
                                "zh-Hans" => "{count} 项 · {size}",
                                "en" => "{count} · {size}";
                                count: app.dev_count,
                                size: app.dev_total_label
                            },
                            style: callout,
                            emphasis: secondary
                        )
                        Spacer
                        Button(
                            id: dev_select_all,
                            label: tr! { "zh-Hans" => "全选", "en" => "All" },
                            prominence: plain,
                            enabled: app.dev_count > 0
                        ) => app.select_all_dev_artifacts()
                        Button(
                            id: dev_clear_sel,
                            label: tr! { "zh-Hans" => "清空", "en" => "Clear" },
                            prominence: plain,
                            enabled: app.dev_selected_count > 0
                        ) => app.clear_dev_selection()
                        Button(
                            id: dev_to_collector,
                            label: tr! { "zh-Hans" => "入井", "en" => "Stage" },
                            enabled: app.dev_selected_count > 0
                        ) => app.add_selected_dev_to_collector()
                        Button(
                            id: dev_clean_now,
                            label: tr! {
                                "zh-Hans" => "清理 ({size})",
                                "en" => "Clean ({size})";
                                size: app.dev_selected_size_label
                            },
                            variant: crimson_action,
                            enabled: app.dev_selected_count > 0
                        ) => app.request_clean_dev_selected()
                    }
                }
            }
            Divider
            if !app.dev_scanned && !app.dev_scanning {
                Column(gap: 0) {
                    Spacer
                    EmptyState(
                        title: tr! { "zh-Hans" => "扫描构建产物", "en" => "Scan Build Artifacts" },
                        icon: "gearshape"
                    )
                    Spacer
                }
            } else if app.dev_scanned && app.dev_count == 0 {
                Column(gap: 0) {
                    Spacer
                    EmptyState(
                        title: tr! { "zh-Hans" => "没有匹配的构建产物", "en" => "No Matching Artifacts" },
                        icon: "checkmark.circle"
                    )
                    Spacer
                }
            } else {
                ScrollView {
                    Column(gap: 4, padding: 10) {
                        ForEach(items: app.dev_artifacts, key: id) |item| {
                            Row(gap: 8, padding_x: 8, padding_y: 6, align: center) {
                                Switch(
                                    id: dev_item_check,
                                    label: item.project_name,
                                    label_hidden: true,
                                    style: checkbox,
                                    checked: item.selected
                                ) => app.toggle_dev_artifact(item.id)
                                Column(gap: 2, align: leading) {
                                    Row(gap: 6, align: center) {
                                        Text(content: item.project_name, style: headline, lines: 1)
                                        if item.kind == ArtifactKind::Rust {
                                            Badge(content: item.kind_label, tone: error)
                                        } else {
                                            Badge(content: item.kind_label, tone: warning)
                                        }
                                        if item.in_collector {
                                            Badge(content: tr! { "zh-Hans" => "已入井", "en" => "Staged" }, tone: accent)
                                        }
                                    }
                                    Text(content: item.artifact_path, style: caption, emphasis: secondary, lines: 1)
                                }
                                Spacer
                                Column(gap: 2, align: trailing) {
                                    Text(content: item.size_label, style: callout)
                                    Text(content: item.age_label, style: caption, emphasis: secondary)
                                }
                                IconButton(
                                    id: dev_reveal,
                                    icon: "folder",
                                    label: tr! { "zh-Hans" => "打开位置", "en" => "Reveal" },
                                    prominence: plain
                                ) => app.open_in_file_manager(item.artifact_path)
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn well_modal(app: dlanor::Client, #[session] draft: DlanorDraft) -> impl View {
    ui! {
        Stack(align: top) {
            Canvas {
                Shape(kind: rect, fill: surface.raised)
            }
            Column(gap: 0, padding: 16) {
                Row(gap: 10, padding_y: 4, align: center) {
                    Text(
                        content: tr! {
                            "zh-Hans" => "收集井 · {count} 项 · {size}",
                            "en" => "Collector · {count} · {size}";
                            count: app.collector_count,
                            size: app.collector_size_label
                        },
                        style: title3
                    )
                    Spacer
                    IconButton(
                        id: close_well_modal,
                        icon: "xmark",
                        label: tr! { "zh-Hans" => "关闭", "en" => "Close" },
                        prominence: plain
                    ) => draft.well_open.set(false)
                }
                Divider
                if app.collector_count == 0 {
                    Column(height: 160) {
                        EmptyState(
                            title: tr! { "zh-Hans" => "收集井为空", "en" => "Collector Is Empty" },
                            icon: "trash"
                        )
                    }
                } else {
                    ScrollView {
                        Column(gap: 6, padding_y: 10) {
                            ForEach(items: app.collector, key: id) |item| {
                                Row(gap: 8, padding_x: 6, padding_y: 4, align: center) {
                                    Column(gap: 2, align: leading) {
                                        Row(gap: 6, align: center) {
                                            Text(content: item.name, style: headline, lines: 1)
                                            if item.is_rust_target {
                                                Badge(content: tr! { "zh-Hans" => "Rust target", "en" => "Rust target" }, tone: error)
                                            }
                                        }
                                        Text(content: item.path, style: caption, emphasis: secondary, lines: 1)
                                    }
                                    Spacer
                                    Text(content: item.size_label, style: callout)
                                    IconButton(
                                        id: well_remove_item,
                                        icon: "xmark.circle",
                                        label: tr! { "zh-Hans" => "移出", "en" => "Remove" },
                                        prominence: plain
                                    ) => app.collector_remove(item.id)
                                }
                            }
                        }
                    }
                    Divider
                    Row(gap: 10, padding_y: 10, align: center) {
                        Button(
                            id: well_clear_all,
                            label: tr! { "zh-Hans" => "清空", "en" => "Clear" }
                        ) => app.collector_clear()
                        Spacer
                        Button(
                            id: well_trigger_clean,
                            label: tr! { "zh-Hans" => "释放空间", "en" => "Free Space" },
                            variant: crimson_action
                        ) => app.request_clean_collector()
                    }
                }
            }
        }
    }
}

#[component]
pub fn fallback_tile(app: dlanor::Client, tile: dlanor::TreemapTile) -> impl View {
    ui! {
        match tile.tone {
            TileTone::Muted => {
                Button(id: fb_muted, label: tile.name, variant: tile_muted) {
                    fallback_tile_body(tile: tile)
                } => app.dismiss_error()
            }
            TileTone::Slate => {
                Button(id: fb_slate, label: tile.name, variant: tile_slate) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::Steel => {
                Button(id: fb_steel, label: tile.name, variant: tile_steel) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::Teal => {
                Button(id: fb_teal, label: tile.name, variant: tile_teal) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::Sage => {
                Button(id: fb_sage, label: tile.name, variant: tile_sage) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::Amber => {
                Button(id: fb_amber, label: tile.name, variant: tile_amber) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::Plum => {
                Button(id: fb_plum, label: tile.name, variant: tile_plum) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::RustAlert => {
                Button(id: fb_rust, label: tile.name, variant: tile_rust) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
            TileTone::DevWarn => {
                Button(id: fb_dev, label: tile.name, variant: tile_dev) {
                    fallback_tile_body(tile: tile)
                } => app.navigate_to(tile.path)
            }
        }
    }
}

#[component]
pub fn fallback_tile_body(tile: dlanor::TreemapTile) -> impl View {
    ui! {
        Column(width: tile.w, height: tile.h, padding: 8, gap: 2, align: leading) {
            if tile.show_label {
                Text(content: tile.name, style: headline, lines: 1)
            }
            if tile.show_size {
                Text(content: tile.size_label, style: caption, lines: 1)
            }
            Spacer
        }
    }
}
