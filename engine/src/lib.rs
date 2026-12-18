//! Core engine of Dlanor: storage volume listing, multi-threaded treemap
//! scanning, Rust workspace & multi-ecosystem artifact detection, collector
//! staging, and safe parallel deletion.

pub mod deleter;
pub mod dev_cleaner;
pub mod fast_fs;
pub mod format;
pub mod index_cache;
pub mod orbital;
pub mod scanner;
pub mod tray_ring;
pub mod treemap;
pub mod volumes;

use bern::CommandError;
use bern::prelude::MediaSource;
use dlanor_protocol::dlanor::{
    self, ArtifactKind, CleanAgeFilter, CollectorItem, State, TrayColorMode, TrayRingStyle,
    TrayTitleMode, Volume,
};
use fast_fs::VolumeScope;
use scanner::{
    ScanTree, display_name, is_verified_rust_target, scan_bern_source, scan_local_streaming,
};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tray_ring::{RingColorMode, RingStyle, TraySettings, TrayTitleMode as EngineTitleMode};

struct TrayPngCache {
    ring: Vec<u8>,
    preview: Vec<u8>,
}

static TRAY_PNG_CACHE: OnceLock<Arc<Mutex<TrayPngCache>>> = OnceLock::new();
static TRAY_SERVE_REGISTERED: OnceLock<()> = OnceLock::new();

fn tray_png_cache() -> Arc<Mutex<TrayPngCache>> {
    TRAY_PNG_CACHE
        .get_or_init(|| {
            Arc::new(Mutex::new(TrayPngCache {
                ring: Vec::new(),
                preview: Vec::new(),
            }))
        })
        .clone()
}

fn ensure_tray_scheme_registered() {
    TRAY_SERVE_REGISTERED.get_or_init(|| {
        let cache = tray_png_cache();
        bern::files::serve("dlanor-tray", move |url| {
            let bytes = {
                let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                if url.contains("/preview") || url.starts_with("dlanor-tray://preview") {
                    guard.preview.clone()
                } else {
                    guard.ring.clone()
                }
            };
            if bytes.is_empty() {
                Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "tray icon not rendered yet",
                ))
            } else {
                Ok(Box::new(Cursor::new(bytes)) as Box<dyn std::io::Read + Send>)
            }
        });
    });
}

fn proto_to_ring_style(style: &TrayRingStyle) -> RingStyle {
    match style {
        TrayRingStyle::Minimal => RingStyle::Minimal,
        TrayRingStyle::Bold => RingStyle::Bold,
        TrayRingStyle::Gauge => RingStyle::Gauge,
    }
}

fn ring_style_to_proto(style: RingStyle) -> TrayRingStyle {
    match style {
        RingStyle::Minimal => TrayRingStyle::Minimal,
        RingStyle::Bold => TrayRingStyle::Bold,
        RingStyle::Gauge => TrayRingStyle::Gauge,
    }
}

fn proto_to_color_mode(mode: &TrayColorMode) -> RingColorMode {
    match mode {
        TrayColorMode::Adaptive => RingColorMode::Adaptive,
        TrayColorMode::Semantic => RingColorMode::Semantic,
        TrayColorMode::Accent => RingColorMode::Accent,
    }
}

fn color_mode_to_proto(mode: RingColorMode) -> TrayColorMode {
    match mode {
        RingColorMode::Adaptive => TrayColorMode::Adaptive,
        RingColorMode::Semantic => TrayColorMode::Semantic,
        RingColorMode::Accent => TrayColorMode::Accent,
    }
}

fn proto_to_title_mode(mode: &TrayTitleMode) -> EngineTitleMode {
    match mode {
        TrayTitleMode::IconOnly => EngineTitleMode::IconOnly,
        TrayTitleMode::FreeSpace => EngineTitleMode::FreeSpace,
        TrayTitleMode::UsedPercent => EngineTitleMode::UsedPercent,
    }
}

fn title_mode_to_proto(mode: EngineTitleMode) -> TrayTitleMode {
    match mode {
        EngineTitleMode::IconOnly => TrayTitleMode::IconOnly,
        EngineTitleMode::FreeSpace => TrayTitleMode::FreeSpace,
        EngineTitleMode::UsedPercent => TrayTitleMode::UsedPercent,
    }
}

#[derive(Clone, PartialEq, Eq)]
struct TrayRenderKey {
    ratio_bucket: i32,
    style: RingStyle,
    color_mode: RingColorMode,
    warn_threshold: i64,
    is_template: bool,
}

struct RuntimeData {
    tree: Arc<Mutex<ScanTree>>,
    current_dir: PathBuf,
    scanning: bool,
    dev_scanning: bool,
    dev_scanned: bool,
    dev_root_path: String,
    dev_all: Vec<dev_cleaner::DetectedArtifact>,
    dev_selected: HashSet<String>,
    dev_filter_kind: ArtifactKind,
    dev_filter_age: CleanAgeFilter,
    collector: Vec<CollectorItem>,
    error_message: String,
    last_notice: String,
    notice_seq: i64,
    dirty: bool,
    pending_volumes: Option<Vec<Volume>>,
    fs_watcher: Option<index_cache::FsWatchHandle>,
}

pub struct DlanorEngine {
    state: State,
    runtime: Arc<Mutex<RuntimeData>>,
    scan_cancel: Option<Arc<AtomicBool>>,
    scan_generation: Arc<AtomicU64>,
    tray_settings: TraySettings,
    tray_icon_seq: u64,
    last_tray_render: Option<TrayRenderKey>,
    monitor_started: AtomicBool,
}

impl Default for DlanorEngine {
    fn default() -> Self {
        ensure_tray_scheme_registered();
        let volumes = volumes::list_volumes();
        let tray_settings = TraySettings::load();
        let needs_all_files = needs_all_files_permission();
        let default_dev_root = volumes::default_home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let initial_shortcuts = volumes::list_shortcuts(Path::new(&default_dev_root));
        let initial_landing = volumes::build_landing_json(
            &volumes,
            Path::new(&default_dev_root),
            false,
            0,
            0,
        );

        let has_multiple_volumes = volumes.len() > 1;
        let state = State {
            volumes,
            has_multiple_volumes,
            shortcuts: initial_shortcuts,
            needs_all_files_permission: needs_all_files,
            has_scan: false,
            show_volumes: false,
            scanning: false,
            scanned_files: 0,
            scan_root_name: String::new(),
            scan_root_path: String::new(),
            current_name: String::new(),
            current_path: String::new(),
            current_size_label: format::format_bytes(0),
            current_size_bytes: 0,
            breadcrumbs: Vec::new(),
            tiles: Vec::new(),
            compact_tiles: Vec::new(),
            orbital_json: "[]".to_string(),
            stage_items_json: "[]".to_string(),
            landing_json: initial_landing,
            last_staged_path: String::new(),
            last_landing_path: String::new(),
            dev_focus_seq: 0,
            entries: Vec::new(),
            entry_count: 0,
            can_go_up: false,
            reclaimable_count: 0,
            reclaimable_bytes: 0,
            reclaimable_size_label: format::format_bytes(0),
            dev_scanning: false,
            dev_scanned: false,
            dev_root_path: default_dev_root.clone(),
            dev_filter_kind: ArtifactKind::All,
            dev_filter_age: CleanAgeFilter::All,
            dev_artifacts: Vec::new(),
            dev_total_bytes: 0,
            dev_total_label: format::format_bytes(0),
            dev_count: 0,
            dev_rust_count: 0,
            dev_rust_size_label: format::format_bytes(0),
            dev_selected_count: 0,
            dev_selected_size_label: format::format_bytes(0),
            collector: Vec::new(),
            collector_count: 0,
            collector_bytes: 0,
            collector_ratio: 0.0,
            collector_size_label: format::format_bytes(0),
            cleaning: false,
            confirm_clean_open: false,
            confirm_dev_clean_open: false,
            last_notice: String::new(),
            notice_seq: 0,
            error_message: String::new(),
            tray_enabled: tray_settings.enabled,
            tray_volume_id: tray_settings.volume_id.clone(),
            tray_ring_style: ring_style_to_proto(tray_settings.ring_style),
            tray_color_mode: color_mode_to_proto(tray_settings.color_mode),
            tray_warn_threshold: tray_settings.warn_threshold,
            tray_title_mode: title_mode_to_proto(tray_settings.title_mode),
            tray_icon_source: MediaSource {
                url: "dlanor-tray://ring?v=0".to_string(),
            },
            tray_preview_source: MediaSource {
                url: "dlanor-tray://preview?v=0".to_string(),
            },
            tray_icon_template: true,
            tray_title: String::new(),
            tray_volume_name: String::new(),
            tray_volume_path: String::new(),
            tray_free_label: format::format_bytes(0),
            tray_used_label: format::format_bytes(0),
            tray_total_label: format::format_bytes(0),
            tray_percent_label: "0.0%".to_string(),
            tray_used_ratio: 0.0,
            tray_is_warning: false,
            settings_focus_seq: 0,
        };

        let runtime = Arc::new(Mutex::new(RuntimeData {
            tree: Arc::new(Mutex::new(ScanTree::new(PathBuf::from("/")))),
            current_dir: PathBuf::from("/"),
            scanning: false,
            dev_scanning: false,
            dev_scanned: false,
            dev_root_path: default_dev_root,
            dev_all: Vec::new(),
            dev_selected: HashSet::new(),
            dev_filter_kind: ArtifactKind::All,
            dev_filter_age: CleanAgeFilter::All,
            collector: Vec::new(),
            error_message: String::new(),
            last_notice: String::new(),
            notice_seq: 0,
            dirty: false,
            pending_volumes: None,
            fs_watcher: None,
        }));

        let mut engine = Self {
            state,
            runtime,
            scan_cancel: None,
            scan_generation: Arc::new(AtomicU64::new(0)),
            tray_settings,
            tray_icon_seq: 0,
            last_tray_render: None,
            monitor_started: AtomicBool::new(false),
        };
        engine.refresh_tray_state();
        engine
    }
}

fn needs_all_files_permission() -> bool {
    #[cfg(target_os = "android")]
    {
        !bern::platform::all_files_allowed()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

impl DlanorEngine {
    fn sync_state_from_runtime(&mut self) {
        let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        let collector_paths: HashSet<String> =
            rt.collector.iter().map(|c| c.path.clone()).collect();

        let tree_arc = rt.tree.clone();
        let current_dir = rt.current_dir.clone();

        {
            let tree = tree_arc.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(view) = tree.build_view(&current_dir, &collector_paths) {
                let is_seeded =
                    self.state.has_scan || rt.scanning || tree.scanned_files > 0 || !view.entries.is_empty();
                self.state.has_scan = is_seeded;
                self.state.scanned_files = tree.scanned_files;
                self.state.scan_root_name = display_name(&tree.root);
                self.state.scan_root_path = tree.root.to_string_lossy().to_string();
                self.state.current_name = display_name(Path::new(&view.current_path));
                self.state.current_path = view.current_path;
                self.state.current_size_bytes = view.current_size_bytes;
                self.state.current_size_label = view.current_size_label;
                self.state.can_go_up = view.can_go_up;
                self.state.breadcrumbs = view.breadcrumbs;
                self.state.tiles = view.tiles;
                self.state.compact_tiles = view.compact_tiles;
                self.state.orbital_json = if is_seeded {
                    orbital::build_orbital_json(&tree, &current_dir, &collector_paths)
                } else {
                    "[]".to_string()
                };
                self.state.stage_items_json = if is_seeded {
                    orbital::build_stage_items_json(&tree, &current_dir, &collector_paths)
                } else {
                    "[]".to_string()
                };
                self.state.entry_count = view.entries.len() as i64;
                self.state.entries = view.entries;

                if is_seeded {
                    let reclaimable = orbital::collect_reclaimable_in_subtree(&tree, &current_dir);
                    let total_reclaimable: u64 = reclaimable.iter().map(|r| r.2).sum();
                    self.state.reclaimable_count = reclaimable.len() as i64;
                    self.state.reclaimable_bytes = total_reclaimable as i64;
                    self.state.reclaimable_size_label = format::format_bytes(total_reclaimable);
                } else {
                    self.state.reclaimable_count = 0;
                    self.state.reclaimable_bytes = 0;
                    self.state.reclaimable_size_label = format::format_bytes(0);
                }
            }
        }

        self.state.scanning = rt.scanning;
        self.state.dev_scanning = rt.dev_scanning;
        self.state.dev_scanned = rt.dev_scanned;
        self.state.dev_root_path = rt.dev_root_path.clone();
        self.state.dev_filter_kind = rt.dev_filter_kind.clone();
        self.state.dev_filter_age = rt.dev_filter_age.clone();

        let (visible, dev_total, rust_count, rust_bytes, sel_count, sel_bytes) =
            dev_cleaner::filter_and_project(
                &rt.dev_all,
                rt.dev_filter_kind.clone(),
                rt.dev_filter_age.clone(),
                &rt.dev_selected,
                &collector_paths,
            );
        self.state.dev_count = visible.len() as i64;
        self.state.dev_artifacts = visible;
        self.state.dev_total_bytes = dev_total as i64;
        self.state.dev_total_label = format::format_bytes(dev_total);
        self.state.dev_rust_count = rust_count as i64;
        self.state.dev_rust_size_label = format::format_bytes(rust_bytes);
        self.state.dev_selected_count = sel_count as i64;
        self.state.dev_selected_size_label = format::format_bytes(sel_bytes);

        let collector_bytes: u64 = rt
            .collector
            .iter()
            .map(|c| c.size_bytes.max(0) as u64)
            .sum();
        let root_total = self.state.current_size_bytes.max(1) as f64;
        self.state.collector = rt.collector.clone();
        self.state.collector_count = rt.collector.len() as i64;
        self.state.collector_bytes = collector_bytes as i64;
        self.state.collector_ratio = (collector_bytes as f64 / root_total).clamp(0.0, 1.0);
        self.state.collector_size_label = format::format_bytes(collector_bytes);

        self.state.error_message = rt.error_message.clone();
        self.state.last_notice = rt.last_notice.clone();
        self.state.notice_seq = rt.notice_seq;
        let pending_volumes = rt.pending_volumes.take();
        rt.dirty = false;
        drop(rt);
        if let Some(vols) = pending_volumes {
            self.state.has_multiple_volumes = vols.len() > 1;
            self.state.volumes = vols;
        }
        self.state.landing_json = volumes::build_landing_json(
            &self.state.volumes,
            Path::new(&self.state.dev_root_path),
            self.state.dev_scanned,
            self.state.dev_count as usize,
            self.state.dev_total_bytes.max(0) as u64,
        );
        self.refresh_tray_state();
    }

    fn ensure_volume_monitor_started(&self) {
        if self.monitor_started.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some(waker) = bern::wake::waker() else {
            self.monitor_started.store(false, Ordering::Release);
            return;
        };
        let runtime = self.runtime.clone();
        let mut last_snapshot: Vec<(String, i64, i64, i64)> = self
            .state
            .volumes
            .iter()
            .map(|v| (v.id.clone(), v.total_bytes, v.used_bytes, v.free_bytes))
            .collect();

        let _ = std::thread::Builder::new()
            .name("dlanor-volume-monitor".to_string())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(15));
                    let vols = volumes::list_volumes();
                    let snapshot: Vec<(String, i64, i64, i64)> = vols
                        .iter()
                        .map(|v| (v.id.clone(), v.total_bytes, v.used_bytes, v.free_bytes))
                        .collect();
                    if snapshot != last_snapshot {
                        last_snapshot = snapshot;
                        {
                            let mut rt = runtime.lock().unwrap_or_else(|e| e.into_inner());
                            rt.pending_volumes = Some(vols);
                            rt.dirty = true;
                        }
                        waker.wake();
                    }
                }
            });
    }

    fn selected_tray_volume(&self) -> Option<&Volume> {
        if !self.tray_settings.volume_id.is_empty()
            && let Some(found) = self
                .state
                .volumes
                .iter()
                .find(|v| v.id == self.tray_settings.volume_id)
        {
            return Some(found);
        }
        self.state
            .volumes
            .iter()
            .find(|v| v.path == "/" || v.path.eq_ignore_ascii_case("C:\\"))
            .or_else(|| self.state.volumes.iter().find(|v| v.total_bytes > 0))
            .or_else(|| self.state.volumes.first())
    }

    fn refresh_tray_state(&mut self) {
        let (vol_id, vol_name, vol_path, used, total, free, ratio) =
            if let Some(v) = self.selected_tray_volume() {
                (
                    v.id.clone(),
                    v.name.clone(),
                    v.path.clone(),
                    v.used_bytes.max(0) as u64,
                    v.total_bytes.max(0) as u64,
                    v.free_bytes.max(0) as u64,
                    v.used_ratio.clamp(0.0, 1.0),
                )
            } else {
                (
                    String::new(),
                    "系统卷".to_string(),
                    "/".to_string(),
                    0u64,
                    0u64,
                    0u64,
                    0.0_f64,
                )
            };

        let pct = ratio * 100.0;
        let warn_threshold = self.tray_settings.warn_threshold.clamp(60, 98);
        let is_warning = total > 0 && pct >= warn_threshold as f64;
        let is_template = tray_ring::is_template_icon(ratio, &self.tray_settings);

        self.state.tray_enabled = self.tray_settings.enabled;
        self.state.tray_volume_id = if self.tray_settings.volume_id.is_empty() {
            vol_id
        } else {
            self.tray_settings.volume_id.clone()
        };
        self.state.tray_ring_style = ring_style_to_proto(self.tray_settings.ring_style);
        self.state.tray_color_mode = color_mode_to_proto(self.tray_settings.color_mode);
        self.state.tray_warn_threshold = warn_threshold;
        self.state.tray_title_mode = title_mode_to_proto(self.tray_settings.title_mode);
        self.state.tray_icon_template = is_template;
        self.state.tray_volume_name = vol_name;
        self.state.tray_volume_path = vol_path;
        self.state.tray_free_label = format::format_bytes(free);
        self.state.tray_used_label = format::format_bytes(used);
        self.state.tray_total_label = format::format_bytes(total);
        self.state.tray_percent_label = format!("{pct:.1}%");
        self.state.tray_used_ratio = ratio;
        self.state.tray_is_warning = is_warning;
        self.state.tray_title = match self.tray_settings.title_mode {
            EngineTitleMode::IconOnly => String::new(),
            EngineTitleMode::FreeSpace => {
                if total > 0 {
                    tray_ring::format_compact_bytes(free)
                } else {
                    String::new()
                }
            }
            EngineTitleMode::UsedPercent => {
                if total > 0 {
                    format!("{:.0}%", pct)
                } else {
                    String::new()
                }
            }
        };

        let render_key = TrayRenderKey {
            ratio_bucket: (ratio * 400.0).round() as i32,
            style: self.tray_settings.ring_style,
            color_mode: self.tray_settings.color_mode,
            warn_threshold,
            is_template,
        };
        if self.last_tray_render.as_ref() != Some(&render_key) {
            let ring_png = tray_ring::render_ring_png(ratio, &self.tray_settings, 44, is_template);
            let preview_png = tray_ring::render_ring_png(ratio, &self.tray_settings, 128, false);
            {
                let cache = tray_png_cache();
                let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                guard.ring = ring_png;
                guard.preview = preview_png;
            }
            self.tray_icon_seq = self.tray_icon_seq.wrapping_add(1);
            self.state.tray_icon_source = MediaSource {
                url: format!("dlanor-tray://ring?v={}", self.tray_icon_seq),
            };
            self.state.tray_preview_source = MediaSource {
                url: format!("dlanor-tray://preview?v={}", self.tray_icon_seq),
            };
            self.last_tray_render = Some(render_key);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn attach_live_watcher(
        runtime: Arc<Mutex<RuntimeData>>,
        tree: Arc<Mutex<ScanTree>>,
        root: PathBuf,
        since_cursor: u64,
        scan_gen: u64,
        generation: Arc<AtomicU64>,
        cancel: Arc<AtomicBool>,
        waker: Option<bern::wake::Waker>,
    ) {
        let scope = VolumeScope::for_root(&root);
        let last_save = Arc::new(Mutex::new(Instant::now()));
        let rescan_in_flight = Arc::new(AtomicBool::new(false));
        let root_for_cb = root.clone();
        let runtime_for_cb = runtime.clone();
        let tree_for_cb = tree.clone();
        let gen_for_cb = generation.clone();
        let cancel_for_cb = cancel.clone();
        let waker_for_cb = waker.clone();

        let handle = index_cache::start_watcher(
            root.clone(),
            since_cursor,
            Arc::new(move |batch| {
                if gen_for_cb.load(Ordering::Relaxed) != scan_gen
                    || cancel_for_cb.load(Ordering::Relaxed)
                {
                    return;
                }

                if batch.needs_full_rescan {
                    // Journal wrapped or root changed: run a silent background cold rescan
                    // while keeping the existing cached view responsive.
                    if !rescan_in_flight.swap(true, Ordering::AcqRel) {
                        let r_root = root_for_cb.clone();
                        let r_rt = runtime_for_cb.clone();
                        let r_tree = tree_for_cb.clone();
                        let r_gen = gen_for_cb.clone();
                        let r_cancel = cancel_for_cb.clone();
                        let r_waker = waker_for_cb.clone();
                        let r_flag = rescan_in_flight.clone();
                        let _ = std::thread::Builder::new()
                            .name("dlanor-bg-rescan".into())
                            .spawn(move || {
                                let fresh = Arc::new(Mutex::new(ScanTree::new(r_root.clone())));
                                let ok = scan_local_streaming(&r_root, &r_cancel, &fresh, || {});
                                if ok.is_ok()
                                    && !r_cancel.load(Ordering::Relaxed)
                                    && r_gen.load(Ordering::Relaxed) == scan_gen
                                {
                                    let fresh_tree =
                                        fresh.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                    let _ = index_cache::save_snapshot(&fresh_tree);
                                    {
                                        let mut dst =
                                            r_tree.lock().unwrap_or_else(|e| e.into_inner());
                                        *dst = fresh_tree;
                                    }
                                    {
                                        let mut rt = r_rt.lock().unwrap_or_else(|e| e.into_inner());
                                        rt.dirty = true;
                                    }
                                    if let Some(ref w) = r_waker {
                                        w.wake();
                                    }
                                }
                                r_flag.store(false, Ordering::Release);
                            });
                    }
                    return;
                }

                let mut mutated = false;
                let mut paths_to_patch = batch.changed_dirs;
                paths_to_patch.extend(batch.rescan_subtrees);

                if !paths_to_patch.is_empty() || batch.max_event_id > 0 {
                    let mut guard = tree_for_cb.lock().unwrap_or_else(|e| e.into_inner());
                    for dir in &paths_to_patch {
                        if guard.patch_directory(dir, &scope) {
                            mutated = true;
                        }
                    }
                    if batch.max_event_id > guard.journal_cursor {
                        guard.journal_cursor = batch.max_event_id;
                    }
                }

                if mutated {
                    {
                        let mut rt = runtime_for_cb.lock().unwrap_or_else(|e| e.into_inner());
                        rt.dirty = true;
                    }
                    if let Some(ref w) = waker_for_cb {
                        w.wake();
                    }
                }

                // Persist snapshot right after offline history replay or debounced every 5s.
                let should_save = batch.history_done
                    || (mutated && {
                        let mut t = last_save.lock().unwrap_or_else(|e| e.into_inner());
                        if t.elapsed() >= Duration::from_secs(5) {
                            *t = Instant::now();
                            true
                        } else {
                            false
                        }
                    });
                if should_save {
                    let snap = tree_for_cb.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let _ = std::thread::Builder::new()
                        .name("dlanor-save-index".into())
                        .spawn(move || {
                            let _ = index_cache::save_snapshot(&snap);
                        });
                }
            }),
        );

        if generation.load(Ordering::Relaxed) == scan_gen {
            let mut rt = runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.fs_watcher = handle;
        }
    }

    fn start_local_scan(&mut self, root: PathBuf) -> Result<(), CommandError> {
        if !root.exists() || !root.is_dir() {
            return Err(CommandError::new(
                "invalid_path",
                format!("无效目录：{}", root.display()),
            ));
        }

        // If the user explicitly clicked Refresh while already viewing this root,
        // force a fresh cold scan; otherwise try instant Spotlight-style snapshot load + FSEvents catch-up.
        let force_cold = self.state.has_scan
            && !self.state.show_volumes
            && Path::new(&self.state.scan_root_path) == root.as_path();

        if let Some(prev) = self.scan_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }

        let scan_gen = self.scan_generation.fetch_add(1, Ordering::AcqRel) + 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());
        let waker = bern::wake::waker();

        // Instant Spotlight-style cache hit path!
        if !force_cold
            && let Some(loaded) = index_cache::load_snapshot(&root)
        {
            let cursor = loaded.tree.journal_cursor;
            let cached_tree = Arc::new(Mutex::new(loaded.tree));
            {
                let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
                rt.fs_watcher = None;
                rt.tree = cached_tree.clone();
                rt.current_dir = root.clone();
                rt.scanning = false;
                rt.error_message.clear();
                rt.dirty = true;
            }
            self.state.has_scan = true;
            self.state.show_volumes = false;
            self.sync_state_from_runtime();

            // On macOS, attach FSEvents from saved cursor to replay any offline changes in milliseconds
            // and keep updating live! On platforms without persistent journal cursors, run a silent
            // background refresh while the user immediately browses the cached tree.
            #[cfg(target_os = "macos")]
            {
                Self::attach_live_watcher(
                    self.runtime.clone(),
                    cached_tree,
                    root,
                    cursor,
                    scan_gen,
                    self.scan_generation.clone(),
                    cancel,
                    waker,
                );
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = cursor;
                let runtime_bg = self.runtime.clone();
                let gen_bg = self.scan_generation.clone();
                let _ = std::thread::Builder::new()
                    .name("dlanor-bg-refresh".into())
                    .spawn(move || {
                        let fresh = Arc::new(Mutex::new(ScanTree::new(root.clone())));
                        let ok = scan_local_streaming(&root, &cancel, &fresh, || {});
                        if ok.is_ok()
                            && !cancel.load(Ordering::Relaxed)
                            && gen_bg.load(Ordering::Relaxed) == scan_gen
                        {
                            let snap = fresh.lock().unwrap_or_else(|e| e.into_inner()).clone();
                            let _ = index_cache::save_snapshot(&snap);
                            {
                                let mut rt = runtime_bg.lock().unwrap_or_else(|e| e.into_inner());
                                rt.tree = fresh;
                                rt.dirty = true;
                            }
                            if let Some(ref w) = waker {
                                w.wake();
                            }
                        }
                    });
            }
            return Ok(());
        }

        // Cold scan path (first-ever scan or explicit Refresh): parallel OS-native bulk scan.
        let new_tree = Arc::new(Mutex::new(ScanTree::new(root.clone())));
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.fs_watcher = None;
            rt.tree = new_tree.clone();
            rt.current_dir = root.clone();
            rt.scanning = true;
            rt.error_message.clear();
            rt.dirty = true;
        }
        self.state.has_scan = true;
        self.state.show_volumes = false;
        self.sync_state_from_runtime();

        let runtime_bg = self.runtime.clone();
        let gen_bg = self.scan_generation.clone();
        let waker_for_progress = waker.clone();

        std::thread::Builder::new()
            .name("dlanor-scan".into())
            .spawn(move || {
                let res = scan_local_streaming(&root, &cancel, &new_tree, move || {
                    if let Some(ref w) = waker_for_progress {
                        w.wake();
                    }
                });
                let completed_cleanly = res.is_ok()
                    && !cancel.load(Ordering::Relaxed)
                    && gen_bg.load(Ordering::Relaxed) == scan_gen;
                {
                    let mut rt = runtime_bg.lock().unwrap_or_else(|e| e.into_inner());
                    if gen_bg.load(Ordering::Relaxed) == scan_gen {
                        rt.scanning = false;
                        if let Err(err) = res {
                            rt.error_message = err;
                        }
                        rt.dirty = true;
                    }
                }
                if let Some(ref w) = waker {
                    w.wake();
                }

                if completed_cleanly {
                    let (snap, cursor) = {
                        let guard = new_tree.lock().unwrap_or_else(|e| e.into_inner());
                        (guard.clone(), guard.journal_cursor)
                    };
                    let _ = index_cache::save_snapshot(&snap);
                    Self::attach_live_watcher(
                        runtime_bg,
                        new_tree,
                        root,
                        cursor,
                        scan_gen,
                        gen_bg,
                        cancel,
                        waker,
                    );
                }
            })
            .map_err(|e| CommandError::new("scan_failed", e.to_string()))?;

        Ok(())
    }

    fn start_source_scan(&mut self, source: MediaSource) -> Result<(), CommandError> {
        if let Some(local) = bern::files::file_path(&source.url) {
            return self.start_local_scan(local);
        }

        if let Some(prev) = self.scan_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        self.scan_generation.fetch_add(1, Ordering::AcqRel);
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());

        let root_name = source.file_name().unwrap_or_else(|| "Folder".to_string());
        let virtual_root = PathBuf::from(format!("/{root_name}"));
        let new_tree = Arc::new(Mutex::new(ScanTree::new(virtual_root.clone())));
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.fs_watcher = None;
            rt.tree = new_tree.clone();
            rt.current_dir = virtual_root;
            rt.scanning = true;
            rt.error_message.clear();
            rt.dirty = true;
        }
        self.state.has_scan = true;
        self.state.show_volumes = false;
        self.sync_state_from_runtime();

        let runtime_bg = self.runtime.clone();
        let waker = bern::wake::waker();
        let url = source.url;

        std::thread::Builder::new()
            .name("dlanor-saf-scan".into())
            .spawn(move || {
                let res = scan_bern_source(&url, root_name, &cancel, &new_tree, || {
                    if let Some(ref w) = waker {
                        w.wake();
                    }
                });
                {
                    let mut rt = runtime_bg.lock().unwrap_or_else(|e| e.into_inner());
                    rt.scanning = false;
                    if let Err(err) = res {
                        rt.error_message = err;
                    }
                    rt.dirty = true;
                }
                if let Some(ref w) = waker {
                    w.wake();
                }
            })
            .map_err(|e| CommandError::new("scan_failed", e.to_string()))?;

        Ok(())
    }

    fn start_dev_scan(&mut self, root: PathBuf) -> Result<(), CommandError> {
        if !root.exists() || !root.is_dir() {
            return Err(CommandError::new(
                "invalid_path",
                format!("无效扫描目录：{}", root.display()),
            ));
        }

        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.dev_scanning = true;
            rt.dev_root_path = root.to_string_lossy().to_string();
            rt.error_message.clear();
            rt.dirty = true;
        }
        self.sync_state_from_runtime();

        let runtime_bg = self.runtime.clone();
        let waker = bern::wake::waker();

        std::thread::Builder::new()
            .name("dlanor-dev-scan".into())
            .spawn(move || {
                let res = dev_cleaner::scan_dev_artifacts(&root);
                {
                    let mut rt = runtime_bg.lock().unwrap_or_else(|e| e.into_inner());
                    rt.dev_scanning = false;
                    rt.dev_scanned = true;
                    match res {
                        Ok(list) => {
                            let valid_ids: HashSet<String> =
                                list.iter().map(|a| a.id.clone()).collect();
                            rt.dev_selected.retain(|id| valid_ids.contains(id));
                            rt.dev_all = list;
                        }
                        Err(err) => {
                            rt.error_message = err;
                        }
                    }
                    rt.dirty = true;
                }
                if let Some(ref w) = waker {
                    w.wake();
                }
            })
            .map_err(|e| CommandError::new("scan_failed", e.to_string()))?;

        Ok(())
    }

    fn execute_delete(&mut self, targets: Vec<(PathBuf, u64)>) -> Result<(), CommandError> {
        if targets.is_empty() {
            return Ok(());
        }
        for (path, _) in &targets {
            deleter::validate_delete_target(path)
                .map_err(|msg| CommandError::new("delete_refused", msg))?;
        }

        let report = deleter::delete_targets(&targets);
        let deleted_set: HashSet<PathBuf> = report.deleted_paths.iter().cloned().collect();
        let deleted_str_set: HashSet<String> = deleted_set
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let tree_arc = rt.tree.clone();
            let snap_after_delete = {
                let mut tree = tree_arc.lock().unwrap_or_else(|e| e.into_inner());
                for p in &report.deleted_paths {
                    tree.remove_path(p);
                }
                if !tree.contains_dir(&rt.current_dir) {
                    rt.current_dir = tree.root.clone();
                }
                if !report.deleted_paths.is_empty() && tree.root.is_dir() {
                    Some(tree.clone())
                } else {
                    None
                }
            };
            if let Some(snap) = snap_after_delete {
                let _ = std::thread::Builder::new()
                    .name("dlanor-save-after-delete".into())
                    .spawn(move || {
                        let _ = index_cache::save_snapshot(&snap);
                    });
            }
            rt.collector.retain(|c| !deleted_str_set.contains(&c.path));
            rt.dev_all
                .retain(|a| !deleted_str_set.contains(&a.artifact_path));
            rt.dev_selected
                .retain(|id| !deleted_str_set.contains(id));

            if !report.deleted_paths.is_empty() {
                rt.notice_seq += 1;
                rt.last_notice = format!(
                    "已清理 {} 项，释放 {}",
                    report.deleted_paths.len(),
                    format::format_bytes(report.freed_bytes)
                );
            }
            if !report.errors.is_empty() {
                rt.error_message = report.errors.join("；");
            }
            rt.dirty = true;
        }

        self.state.volumes = volumes::list_volumes();
        self.state.has_multiple_volumes = self.state.volumes.len() > 1;
        self.sync_state_from_runtime();

        if report.deleted_paths.is_empty() && !report.errors.is_empty() {
            return Err(CommandError::new("delete_failed", report.errors.join("; ")));
        }
        Ok(())
    }

    fn resolve_entry_info(&self, path: &Path) -> (String, u64, bool) {
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        let name = display_name(path);
        let path_str = path.to_string_lossy().to_string();

        if let Some(dev_item) = rt.dev_all.iter().find(|a| a.artifact_path == path_str) {
            return (
                format!("{} · target", dev_item.project_name),
                dev_item.size_bytes,
                dev_item.kind == ArtifactKind::Rust,
            );
        }

        let tree = rt.tree.lock().unwrap_or_else(|e| e.into_inner());
        let size = tree
            .lookup_size(path)
            .unwrap_or_else(|| dev_cleaner::measure_dir_on_disk(path));
        let is_rust = tree
            .is_path_rust_target(path)
            .unwrap_or_else(|| is_verified_rust_target(path));
        (name, size, is_rust)
    }
}

impl dlanor::Engine for DlanorEngine {
    fn state(&self) -> &State {
        &self.state
    }

    fn wake(&mut self) {
        self.ensure_volume_monitor_started();
        self.state.needs_all_files_permission = needs_all_files_permission();
        self.sync_state_from_runtime();
    }
}

impl dlanor::Commands for DlanorEngine {
    fn refresh_volumes(&mut self) -> Result<(), CommandError> {
        self.state.volumes = volumes::list_volumes();
        self.state.has_multiple_volumes = self.state.volumes.len() > 1;
        self.state.shortcuts = volumes::list_shortcuts(Path::new(&self.state.dev_root_path));
        self.state.needs_all_files_permission = needs_all_files_permission();
        self.state.landing_json = volumes::build_landing_json(
            &self.state.volumes,
            Path::new(&self.state.dev_root_path),
            self.state.dev_scanned,
            self.state.dev_count as usize,
            self.state.dev_total_bytes.max(0) as u64,
        );
        self.refresh_tray_state();
        Ok(())
    }

    fn toggle_volumes(&mut self) -> Result<(), CommandError> {
        if self.state.has_scan {
            self.state.show_volumes = !self.state.show_volumes;
        } else {
            self.state.show_volumes = false;
        }
        Ok(())
    }

    fn request_all_files_permission(&mut self) -> Result<(), CommandError> {
        bern::platform::ask_all_files()?;
        self.state.needs_all_files_permission = needs_all_files_permission();
        Ok(())
    }

    fn scan_path(&mut self, path: String) -> Result<(), CommandError> {
        self.start_local_scan(PathBuf::from(path))
    }

    fn scan_folder(&mut self, folder: MediaSource) -> Result<(), CommandError> {
        self.start_source_scan(folder)
    }

    fn cancel_scan(&mut self) -> Result<(), CommandError> {
        if let Some(cancel) = self.scan_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.scan_generation.fetch_add(1, Ordering::AcqRel);
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.fs_watcher = None;
            rt.scanning = false;
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn navigate_to(&mut self, path: String) -> Result<(), CommandError> {
        if path.is_empty() {
            return Ok(());
        }
        let target = PathBuf::from(&path);
        enum TargetKind {
            Dir,
            File,
            Missing,
        }
        let kind = {
            let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let tree = rt.tree.lock().unwrap_or_else(|e| e.into_inner());
            if tree.contains_dir(&target) {
                TargetKind::Dir
            } else if tree.lookup_size(&target).is_some() {
                TargetKind::File
            } else {
                TargetKind::Missing
            }
        };
        match kind {
            TargetKind::Dir => {
                {
                    let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
                    rt.current_dir = target;
                }
                self.sync_state_from_runtime();
                Ok(())
            }
            TargetKind::File => self.collector_toggle(path),
            TargetKind::Missing => Err(CommandError::new(
                "invalid_path",
                format!("目录不在当前扫描结果中：{}", path),
            )),
        }
    }

    fn navigate_up(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let parent = {
                let tree = rt.tree.lock().unwrap_or_else(|e| e.into_inner());
                tree.parent_path_of(&rt.current_dir)
            };
            if let Some(parent_path) = parent {
                rt.current_dir = parent_path;
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn open_in_file_manager(&mut self, path: String) -> Result<(), CommandError> {
        if path.is_empty() {
            return Ok(());
        }
        bern::platform::open_path(Path::new(&path))
    }

    fn copy_path(&mut self, path: String) -> Result<(), CommandError> {
        if path.is_empty() {
            return Ok(());
        }
        bern::platform::copy_text(&path)?;
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.notice_seq += 1;
            rt.last_notice = format!("已复制路径：{path}");
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn collector_toggle(&mut self, path: String) -> Result<(), CommandError> {
        if path.is_empty() {
            return Ok(());
        }
        let already = {
            let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.collector.iter().any(|c| c.path == path)
        };
        if already {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.collector.retain(|c| c.path != path);
        } else {
            let (name, size_bytes, is_rust_target) = self.resolve_entry_info(Path::new(&path));
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            if !rt.collector.iter().any(|c| c.path == path) {
                rt.collector.push(CollectorItem {
                    id: path.clone(),
                    name,
                    path,
                    size_label: format::format_bytes(size_bytes),
                    size_bytes: size_bytes as i64,
                    is_rust_target,
                });
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn collector_remove(&mut self, id: String) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.collector.retain(|c| c.id != id);
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn collector_clear(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.collector.clear();
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn request_clean_collector(&mut self) -> Result<(), CommandError> {
        if !self.state.collector.is_empty() {
            self.state.confirm_clean_open = true;
        }
        Ok(())
    }

    fn cancel_clean_collector(&mut self) -> Result<(), CommandError> {
        self.state.confirm_clean_open = false;
        Ok(())
    }

    fn confirm_clean_collector(&mut self) -> Result<(), CommandError> {
        self.state.confirm_clean_open = false;
        let targets: Vec<(PathBuf, u64)> = {
            let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.collector
                .iter()
                .map(|c| (PathBuf::from(&c.path), c.size_bytes.max(0) as u64))
                .collect()
        };
        self.execute_delete(targets)
    }

    fn scan_dev_path(&mut self, path: String) -> Result<(), CommandError> {
        self.start_dev_scan(PathBuf::from(path))
    }

    fn scan_dev_folder(&mut self, folder: MediaSource) -> Result<(), CommandError> {
        let local = bern::files::file_path(&folder.url).ok_or_else(|| {
            CommandError::new("invalid_path", "开发产物扫描仅支持本地目录")
        })?;
        self.start_dev_scan(local)
    }

    fn quick_open_dev_clean(&mut self) -> Result<(), CommandError> {
        let dev_root = PathBuf::from(&self.state.dev_root_path);
        let root = if dev_root.exists() && dev_root.is_dir() {
            dev_root
        } else if let Some(home) = volumes::default_home_dir() {
            home
        } else if let Some(vol) = self.state.volumes.first() {
            PathBuf::from(&vol.path)
        } else {
            return Err(CommandError::new("invalid_path", "没有可用的扫描目录"));
        };

        self.state.dev_focus_seq += 1;
        if !self.state.has_scan {
            self.start_local_scan(root.clone())?;
        } else {
            self.state.show_volumes = false;
        }
        self.start_dev_scan(root)
    }

    fn set_dev_filter_kind(&mut self, kind: ArtifactKind) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.dev_filter_kind = kind;
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn set_dev_filter_age(&mut self, age: CleanAgeFilter) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.dev_filter_age = age;
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn toggle_dev_artifact(&mut self, id: String) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            if !rt.dev_selected.remove(&id) {
                rt.dev_selected.insert(id);
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn select_all_dev_artifacts(&mut self) -> Result<(), CommandError> {
        let visible_ids: Vec<String> = self
            .state
            .dev_artifacts
            .iter()
            .map(|a| a.id.clone())
            .collect();
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            for id in visible_ids {
                rt.dev_selected.insert(id);
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn clear_dev_selection(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.dev_selected.clear();
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn add_selected_dev_to_collector(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let items: Vec<CollectorItem> = rt
                .dev_all
                .iter()
                .filter(|a| rt.dev_selected.contains(&a.id))
                .map(|a| CollectorItem {
                    id: a.artifact_path.clone(),
                    name: format!("{} · {}", a.project_name, a.kind_label),
                    path: a.artifact_path.clone(),
                    size_label: format::format_bytes(a.size_bytes),
                    size_bytes: a.size_bytes as i64,
                    is_rust_target: a.kind == ArtifactKind::Rust,
                })
                .collect();
            for item in items {
                if !rt.collector.iter().any(|c| c.path == item.path) {
                    rt.collector.push(item);
                }
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn stage_all_reclaimable(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            let items = {
                let tree = rt.tree.lock().unwrap_or_else(|e| e.into_inner());
                orbital::collect_reclaimable_in_subtree(&tree, &rt.current_dir)
            };
            let mut added = 0usize;
            for (path, label, bytes, is_rust) in items {
                let path_str = path.to_string_lossy().to_string();
                if !rt.collector.iter().any(|c| c.path == path_str) {
                    rt.collector.push(CollectorItem {
                        id: path_str.clone(),
                        name: label,
                        path: path_str,
                        size_label: format::format_bytes(bytes),
                        size_bytes: bytes as i64,
                        is_rust_target: is_rust,
                    });
                    added += 1;
                }
            }
            if added > 0 {
                rt.notice_seq += 1;
                rt.last_notice = format!("已将 {added} 项构建产物加入收集井");
            }
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn request_clean_dev_selected(&mut self) -> Result<(), CommandError> {
        if self.state.dev_selected_count > 0 {
            self.state.confirm_dev_clean_open = true;
        }
        Ok(())
    }

    fn cancel_clean_dev_selected(&mut self) -> Result<(), CommandError> {
        self.state.confirm_dev_clean_open = false;
        Ok(())
    }

    fn confirm_clean_dev_selected(&mut self) -> Result<(), CommandError> {
        self.state.confirm_dev_clean_open = false;
        let targets: Vec<(PathBuf, u64)> = {
            let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.dev_all
                .iter()
                .filter(|a| rt.dev_selected.contains(&a.id))
                .map(|a| (PathBuf::from(&a.artifact_path), a.size_bytes))
                .collect()
        };
        self.execute_delete(targets)
    }

    fn dismiss_error(&mut self) -> Result<(), CommandError> {
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.error_message.clear();
        }
        self.sync_state_from_runtime();
        Ok(())
    }

    fn set_tray_enabled(&mut self, enabled: bool) -> Result<(), CommandError> {
        self.tray_settings.enabled = enabled;
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn set_tray_volume(&mut self, volume_id: String) -> Result<(), CommandError> {
        self.tray_settings.volume_id = volume_id;
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn set_tray_ring_style(&mut self, style: TrayRingStyle) -> Result<(), CommandError> {
        self.tray_settings.ring_style = proto_to_ring_style(&style);
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn set_tray_color_mode(&mut self, mode: TrayColorMode) -> Result<(), CommandError> {
        self.tray_settings.color_mode = proto_to_color_mode(&mode);
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn set_tray_warn_threshold(&mut self, threshold: i64) -> Result<(), CommandError> {
        self.tray_settings.warn_threshold = threshold.clamp(60, 98);
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn set_tray_title_mode(&mut self, mode: TrayTitleMode) -> Result<(), CommandError> {
        self.tray_settings.title_mode = proto_to_title_mode(&mode);
        self.tray_settings.save();
        self.refresh_tray_state();
        Ok(())
    }

    fn open_settings(&mut self) -> Result<(), CommandError> {
        self.state.settings_focus_seq += 1;
        Ok(())
    }

    fn open_url(&mut self, url: String) -> Result<(), CommandError> {
        if !bern::platform::can_open_https(&url) {
            return Err(CommandError::new("invalid_url", format!("不支持的链接：{url}")));
        }
        bern::platform::open_https(&url)
    }
}
