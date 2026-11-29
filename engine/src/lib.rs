//! Core engine of Dlanor: storage volume listing, multi-threaded treemap
//! scanning, Rust workspace & multi-ecosystem artifact detection, collector
//! staging, and safe parallel deletion.

pub mod deleter;
pub mod dev_cleaner;
pub mod format;
pub mod orbital;
pub mod scanner;
pub mod treemap;
pub mod volumes;

use bern::CommandError;
use bern::prelude::MediaSource;
use dlanor_protocol::dlanor::{
    self, ArtifactKind, CleanAgeFilter, CollectorItem, State,
};
use scanner::{ScanTree, display_name, is_verified_rust_target, scan_bern_source, scan_local_streaming};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
}

pub struct DlanorEngine {
    state: State,
    runtime: Arc<Mutex<RuntimeData>>,
    scan_cancel: Option<Arc<AtomicBool>>,
}

impl Default for DlanorEngine {
    fn default() -> Self {
        let volumes = volumes::list_volumes();
        let needs_all_files = needs_all_files_permission();
        let default_dev_root = volumes::default_home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let initial_landing = volumes::build_landing_json(
            &volumes,
            Path::new(&default_dev_root),
            false,
            0,
            0,
        );

        let state = State {
            volumes,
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
        }));

        Self {
            state,
            runtime,
            scan_cancel: None,
        }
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
        rt.dirty = false;
        drop(rt);
        self.state.landing_json = volumes::build_landing_json(
            &self.state.volumes,
            Path::new(&self.state.dev_root_path),
            self.state.dev_scanned,
            self.state.dev_count as usize,
            self.state.dev_total_bytes.max(0) as u64,
        );
    }

    fn start_local_scan(&mut self, root: PathBuf) -> Result<(), CommandError> {
        if !root.exists() || !root.is_dir() {
            return Err(CommandError::new(
                "invalid_path",
                format!("无效目录：{}", root.display()),
            ));
        }

        if let Some(prev) = self.scan_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());

        let new_tree = Arc::new(Mutex::new(ScanTree::new(root.clone())));
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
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
        let waker = bern::wake::waker();

        std::thread::Builder::new()
            .name("dlanor-scan".into())
            .spawn(move || {
                let res = scan_local_streaming(&root, &cancel, &new_tree, || {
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

    fn start_source_scan(&mut self, source: MediaSource) -> Result<(), CommandError> {
        if let Some(local) = bern::files::file_path(&source.url) {
            return self.start_local_scan(local);
        }

        if let Some(prev) = self.scan_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());

        let root_name = source.file_name().unwrap_or_else(|| "Folder".to_string());
        let virtual_root = PathBuf::from(format!("/{root_name}"));
        let new_tree = Arc::new(Mutex::new(ScanTree::new(virtual_root.clone())));
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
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
            {
                let mut tree = tree_arc.lock().unwrap_or_else(|e| e.into_inner());
                for p in &report.deleted_paths {
                    tree.remove_path(p);
                }
                if !tree.nodes.contains_key(&rt.current_dir) {
                    rt.current_dir = tree.root.clone();
                }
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
            .nodes
            .get(path)
            .map(|n| n.is_rust_target)
            .unwrap_or_else(|| is_verified_rust_target(path));
        (name, size, is_rust)
    }
}

impl dlanor::Engine for DlanorEngine {
    fn state(&self) -> &State {
        &self.state
    }

    fn wake(&mut self) {
        self.state.needs_all_files_permission = needs_all_files_permission();
        self.sync_state_from_runtime();
    }
}

impl dlanor::Commands for DlanorEngine {
    fn refresh_volumes(&mut self) -> Result<(), CommandError> {
        self.state.volumes = volumes::list_volumes();
        self.state.needs_all_files_permission = needs_all_files_permission();
        self.state.landing_json = volumes::build_landing_json(
            &self.state.volumes,
            Path::new(&self.state.dev_root_path),
            self.state.dev_scanned,
            self.state.dev_count as usize,
            self.state.dev_total_bytes.max(0) as u64,
        );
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
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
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
            if tree.nodes.contains_key(&target) {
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
                tree.nodes
                    .get(&rt.current_dir)
                    .and_then(|n| n.parent.clone())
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
}
