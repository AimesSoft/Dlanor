use crate::format::{format_bytes, format_share};
use crate::treemap::{COMPACT_HEIGHT, COMPACT_WIDTH, DESKTOP_HEIGHT, DESKTOP_WIDTH, TreemapInput, layout_treemap, pick_tone};
use dlanor_protocol::dlanor::{Crumb, DirEntry, TileTone, TreemapTile};
use filesize::PathExt;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_DIRECT_FILES: usize = 128;

#[derive(Clone, Debug)]
pub struct FileLeaf {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct DirNode {
    pub name: String,
    pub parent: Option<PathBuf>,
    pub child_dirs: Vec<PathBuf>,
    pub direct_files: Vec<FileLeaf>,
    pub small_files_bytes: u64,
    pub total_bytes: u64,
    pub is_rust_target: bool,
    pub is_dev_artifact: bool,
}

#[derive(Clone, Debug)]
pub struct ScanTree {
    pub root: PathBuf,
    pub nodes: HashMap<PathBuf, DirNode>,
    pub scanned_files: i64,
}

#[derive(Clone, Debug)]
pub struct DirectoryView {
    pub current_path: String,
    pub current_size_bytes: i64,
    pub current_size_label: String,
    pub can_go_up: bool,
    pub breadcrumbs: Vec<Crumb>,
    pub tiles: Vec<TreemapTile>,
    pub compact_tiles: Vec<TreemapTile>,
    pub entries: Vec<DirEntry>,
}

/// Check whether a directory is a genuine Cargo `target/` folder.
/// Requires both a sibling `Cargo.toml` and Cargo build signatures inside `dir`.
pub fn is_verified_rust_target(dir: &Path) -> bool {
    if dir.file_name().and_then(|n| n.to_str()) != Some("target") {
        return false;
    }
    let Some(parent) = dir.parent() else {
        return false;
    };
    if !parent.join("Cargo.toml").is_file() {
        return false;
    }
    has_cargo_target_signature(dir)
}

/// Check whether `dir` contains unmistakable Cargo `target/` artifacts.
pub fn has_cargo_target_signature(dir: &Path) -> bool {
    if dir.join("CACHEDIR.TAG").is_file() || dir.join(".rustc_info.json").is_file() {
        return true;
    }
    dir.join("debug").is_dir() || dir.join("release").is_dir() || dir.join("deps").is_dir()
}

/// Check whether a directory looks like a well-known dev artifact directory
/// (other than Rust `target/`, which has its own dedicated check).
pub fn is_other_dev_artifact(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Some(parent) = dir.parent() else {
        return false;
    };
    match name {
        "node_modules" => parent.join("package.json").is_file(),
        ".gradle" | "build" => {
            parent.join("build.gradle").is_file() || parent.join("build.gradle.kts").is_file()
        }
        ".venv" | "__pycache__" => {
            parent.join("pyproject.toml").is_file()
                || parent.join("requirements.txt").is_file()
                || parent.join("setup.py").is_file()
        }
        "DerivedData" | ".build" => {
            parent.join("Package.swift").is_file() || has_xcode_project(parent)
        }
        _ => false,
    }
}

fn has_xcode_project(dir: &Path) -> bool {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|s| s.ends_with(".xcodeproj") || s.ends_with(".xcworkspace"))
        })
}

impl ScanTree {
    pub fn new(root: PathBuf) -> Self {
        let name = display_name(&root);
        let mut nodes = HashMap::new();
        nodes.insert(
            root.clone(),
            DirNode {
                name,
                parent: None,
                child_dirs: Vec::new(),
                direct_files: Vec::new(),
                small_files_bytes: 0,
                total_bytes: 0,
                is_rust_target: is_verified_rust_target(&root),
                is_dev_artifact: is_other_dev_artifact(&root),
            },
        );
        Self {
            root,
            nodes,
            scanned_files: 0,
        }
    }

    pub fn ensure_dir(&mut self, dir: &Path) {
        if self.nodes.contains_key(dir) {
            return;
        }
        let mut chain = Vec::new();
        let mut cur = dir.to_path_buf();
        while !self.nodes.contains_key(&cur) {
            chain.push(cur.clone());
            if cur == self.root {
                break;
            }
            match cur.parent() {
                Some(p) => cur = p.to_path_buf(),
                None => break,
            }
        }

        for path in chain.into_iter().rev() {
            if self.nodes.contains_key(&path) {
                continue;
            }
            let parent = if path == self.root {
                None
            } else {
                path.parent().map(Path::to_path_buf)
            };
            if let Some(ref parent_path) = parent
                && let Some(parent_node) = self.nodes.get_mut(parent_path)
            {
                parent_node.child_dirs.push(path.clone());
            }
            let is_rust_target = is_verified_rust_target(&path);
            let is_dev_artifact = !is_rust_target && is_other_dev_artifact(&path);
            self.nodes.insert(
                path.clone(),
                DirNode {
                    name: display_name(&path),
                    parent,
                    child_dirs: Vec::new(),
                    direct_files: Vec::new(),
                    small_files_bytes: 0,
                    total_bytes: 0,
                    is_rust_target,
                    is_dev_artifact,
                },
            );
        }
    }

    pub fn add_file(&mut self, file_path: &Path, size_bytes: u64) {
        self.scanned_files += 1;
        let Some(parent) = file_path.parent() else {
            return;
        };
        let parent_buf = if parent.starts_with(&self.root) {
            parent.to_path_buf()
        } else {
            self.root.clone()
        };
        self.ensure_dir(&parent_buf);

        if let Some(node) = self.nodes.get_mut(&parent_buf) {
            let leaf = FileLeaf {
                name: display_name(file_path),
                path: file_path.to_path_buf(),
                size_bytes,
            };
            if node.direct_files.len() < MAX_DIRECT_FILES {
                node.direct_files.push(leaf);
            } else {
                let mut min_idx = 0;
                for i in 1..node.direct_files.len() {
                    if node.direct_files[i].size_bytes < node.direct_files[min_idx].size_bytes {
                        min_idx = i;
                    }
                }
                if leaf.size_bytes > node.direct_files[min_idx].size_bytes {
                    let evicted = std::mem::replace(&mut node.direct_files[min_idx], leaf);
                    node.small_files_bytes =
                        node.small_files_bytes.saturating_add(evicted.size_bytes);
                } else {
                    node.small_files_bytes = node.small_files_bytes.saturating_add(leaf.size_bytes);
                }
            }
        }

        // Propagate size up to root.
        let mut cursor = Some(parent_buf);
        while let Some(path) = cursor {
            if let Some(node) = self.nodes.get_mut(&path) {
                node.total_bytes = node.total_bytes.saturating_add(size_bytes);
                cursor = node.parent.clone();
            } else {
                break;
            }
        }
    }

    /// Subtract and remove a deleted file or directory subtree without rescanning.
    pub fn remove_path(&mut self, target: &Path) -> u64 {
        if let Some(node) = self.nodes.get(target).cloned() {
            let removed_bytes = node.total_bytes;
            if let Some(ref parent_path) = node.parent
                && let Some(parent_node) = self.nodes.get_mut(parent_path)
            {
                parent_node.child_dirs.retain(|c| c != target);
            }
            // Remove subtree recursively.
            let mut stack = vec![target.to_path_buf()];
            while let Some(dir) = stack.pop() {
                if let Some(removed) = self.nodes.remove(&dir) {
                    stack.extend(removed.child_dirs);
                }
            }
            // Subtract from ancestors.
            let mut cursor = node.parent;
            while let Some(p) = cursor {
                if let Some(anc) = self.nodes.get_mut(&p) {
                    anc.total_bytes = anc.total_bytes.saturating_sub(removed_bytes);
                    cursor = anc.parent.clone();
                } else {
                    break;
                }
            }
            return removed_bytes;
        }

        // Otherwise check direct file leaf in its parent.
        let Some(parent) = target.parent() else {
            return 0;
        };
        let mut removed_bytes = 0;
        if let Some(parent_node) = self.nodes.get_mut(parent)
            && let Some(pos) = parent_node
                .direct_files
                .iter()
                .position(|f| f.path == target)
        {
            removed_bytes = parent_node.direct_files.remove(pos).size_bytes;
        }
        if removed_bytes > 0 {
            let mut cursor = Some(parent.to_path_buf());
            while let Some(p) = cursor {
                if let Some(anc) = self.nodes.get_mut(&p) {
                    anc.total_bytes = anc.total_bytes.saturating_sub(removed_bytes);
                    cursor = anc.parent.clone();
                } else {
                    break;
                }
            }
        }
        removed_bytes
    }

    pub fn lookup_size(&self, target: &Path) -> Option<u64> {
        if let Some(node) = self.nodes.get(target) {
            return Some(node.total_bytes);
        }
        let parent = target.parent()?;
        let parent_node = self.nodes.get(parent)?;
        parent_node
            .direct_files
            .iter()
            .find(|f| f.path == target)
            .map(|f| f.size_bytes)
    }

    pub fn build_view(
        &self,
        current: &Path,
        collector_paths: &HashSet<String>,
    ) -> Option<DirectoryView> {
        let dir_path = if self.nodes.contains_key(current) {
            current
        } else {
            &self.root
        };
        let node = self.nodes.get(dir_path)?;

        struct RawChild {
            name: String,
            path: String,
            size_bytes: u64,
            is_dir: bool,
            is_rust_target: bool,
            is_dev_artifact: bool,
        }

        let mut children: Vec<RawChild> = Vec::new();
        for child_path in &node.child_dirs {
            if let Some(child_node) = self.nodes.get(child_path)
                && child_node.total_bytes > 0
            {
                children.push(RawChild {
                    name: child_node.name.clone(),
                    path: child_path.to_string_lossy().to_string(),
                    size_bytes: child_node.total_bytes,
                    is_dir: true,
                    is_rust_target: child_node.is_rust_target,
                    is_dev_artifact: child_node.is_dev_artifact,
                });
            }
        }
        for file in &node.direct_files {
            if file.size_bytes > 0 {
                children.push(RawChild {
                    name: file.name.clone(),
                    path: file.path.to_string_lossy().to_string(),
                    size_bytes: file.size_bytes,
                    is_dir: false,
                    is_rust_target: false,
                    is_dev_artifact: false,
                });
            }
        }

        children.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));

        let total = node.total_bytes.max(1);
        let mut treemap_inputs = Vec::with_capacity(children.len() + 1);
        let mut entries = Vec::with_capacity(children.len());

        let mut palette_idx = 0usize;
        for item in children {
            let tone = pick_tone(palette_idx, item.is_rust_target, item.is_dev_artifact);
            if !item.is_rust_target && !item.is_dev_artifact {
                palette_idx += 1;
            }
            let share = item.size_bytes as f64 / total as f64;
            let tag = if item.is_rust_target {
                "Rust target".to_string()
            } else if item.is_dev_artifact {
                "构建产物".to_string()
            } else if item.is_dir {
                "文件夹".to_string()
            } else {
                "文件".to_string()
            };
            let in_collector = collector_paths.contains(&item.path);

            treemap_inputs.push(TreemapInput {
                id: item.path.clone(),
                name: item.name.clone(),
                path: item.path.clone(),
                size_bytes: item.size_bytes,
                is_dir: item.is_dir,
                is_rust_target: item.is_rust_target,
                is_dev_artifact: item.is_dev_artifact,
                tone: tone.clone(),
            });
            entries.push(DirEntry {
                id: item.path.clone(),
                name: item.name,
                path: item.path,
                size_label: format_bytes(item.size_bytes),
                share_label: format_share(share),
                tag,
                size_bytes: item.size_bytes as i64,
                share,
                is_dir: item.is_dir,
                is_rust_target: item.is_rust_target,
                in_collector,
                tone,
            });
        }

        if node.small_files_bytes > 0 {
            treemap_inputs.push(TreemapInput {
                id: format!("{}::__small__", dir_path.display()),
                name: "散落小文件".to_string(),
                path: String::new(),
                size_bytes: node.small_files_bytes,
                is_dir: false,
                is_rust_target: false,
                is_dev_artifact: false,
                tone: TileTone::Muted,
            });
        }

        let tiles = layout_treemap(
            &treemap_inputs,
            node.total_bytes,
            DESKTOP_WIDTH,
            DESKTOP_HEIGHT,
            collector_paths,
        );
        let compact_tiles = layout_treemap(
            &treemap_inputs,
            node.total_bytes,
            COMPACT_WIDTH,
            COMPACT_HEIGHT,
            collector_paths,
        );

        let mut breadcrumbs = Vec::new();
        let mut cursor = Some(dir_path.to_path_buf());
        while let Some(p) = cursor {
            if let Some(n) = self.nodes.get(&p) {
                let is_current = p == dir_path;
                breadcrumbs.push(Crumb {
                    id: p.to_string_lossy().to_string(),
                    name: n.name.clone(),
                    path: p.to_string_lossy().to_string(),
                    is_current,
                });
                cursor = n.parent.clone();
            } else {
                break;
            }
        }
        breadcrumbs.reverse();

        Some(DirectoryView {
            current_path: dir_path.to_string_lossy().to_string(),
            current_size_bytes: node.total_bytes as i64,
            current_size_label: format_bytes(node.total_bytes),
            can_go_up: dir_path != self.root && node.parent.is_some(),
            breadcrumbs,
            tiles,
            compact_tiles,
            entries,
        })
    }
}

pub fn display_name(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s == "/" {
        return "/".to_string();
    }
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| s.to_string())
}

/// Synchronously scan a local filesystem root into a `ScanTree` (also used in tests).
pub fn scan_local_tree(root: &Path, cancel: &AtomicBool) -> Result<ScanTree, String> {
    let tree = Arc::new(Mutex::new(ScanTree::new(root.to_path_buf())));
    scan_local_streaming(root, cancel, &tree, || {})?;
    let guard = tree.lock().unwrap_or_else(|e| e.into_inner());
    Ok(guard.clone())
}

/// Stream a local directory scan into `shared_tree`, invoking `on_progress` periodically.
pub fn scan_local_streaming<F>(
    root: &Path,
    cancel: &AtomicBool,
    shared_tree: &Arc<Mutex<ScanTree>>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(),
{
    if !root.exists() {
        return Err(format!("路径不存在：{}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("不是有效目录：{}", root.display()));
    }

    let root_buf = root.to_path_buf();
    let scanning_fs_root = root_buf == Path::new("/");

    #[cfg(unix)]
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();

    let walker = jwalk::WalkDir::new(&root_buf)
        .skip_hidden(false)
        .follow_links(false)
        .process_read_dir(move |_depth, _path, _state, children| {
            children.retain(|res| {
                let Ok(entry) = res else { return false };
                if scanning_fs_root {
                    let p = entry.path();
                    if should_skip_root_subdir(&p) {
                        return false;
                    }
                }
                true
            });
        });

    let mut batch: Vec<(PathBuf, u64)> = Vec::with_capacity(1024);
    let mut last_tick = Instant::now();

    for item in walker {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entry) = item else {
            continue;
        };
        let ft = entry.file_type();
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            // Ensure empty directories are also represented when not gigantic.
            if entry.depth() <= 3 {
                let mut guard = shared_tree.lock().unwrap_or_else(|e| e.into_inner());
                guard.ensure_dir(&path);
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 && !seen_inodes.insert((meta.dev(), meta.ino())) {
                continue;
            }
        }

        let size_bytes = path.size_on_disk_fast(&meta).unwrap_or_else(|_| meta.len());
        batch.push((path, size_bytes));

        if batch.len() >= 1024 || last_tick.elapsed() >= Duration::from_millis(150) {
            flush_batch(shared_tree, &mut batch);
            last_tick = Instant::now();
            on_progress();
        }
    }

    if !batch.is_empty() {
        flush_batch(shared_tree, &mut batch);
        on_progress();
    }

    Ok(())
}

/// Scan a Bern `MediaSource` URL when it isn't a direct local `file://` path
/// (e.g. Android SAF `content://` tree URI).
pub fn scan_bern_source<F>(
    source_url: &str,
    root_name: String,
    cancel: &AtomicBool,
    shared_tree: &Arc<Mutex<ScanTree>>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(),
{
    let entries = bern::files::walk(source_url, |_| !cancel.load(Ordering::Relaxed))
        .map_err(|e| e.message)?;
    let virtual_root = PathBuf::from(format!("/{root_name}"));
    {
        let mut guard = shared_tree.lock().unwrap_or_else(|e| e.into_inner());
        *guard = ScanTree::new(virtual_root.clone());
    }
    let mut batch = Vec::with_capacity(512);
    let mut last_tick = Instant::now();
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if entry.folder {
            continue;
        }
        let rel = entry.path.trim_start_matches('/');
        batch.push((virtual_root.join(rel), entry.size));
        if batch.len() >= 512 || last_tick.elapsed() >= Duration::from_millis(150) {
            flush_batch(shared_tree, &mut batch);
            last_tick = Instant::now();
            on_progress();
        }
    }
    if !batch.is_empty() {
        flush_batch(shared_tree, &mut batch);
        on_progress();
    }
    Ok(())
}

fn flush_batch(shared_tree: &Arc<Mutex<ScanTree>>, batch: &mut Vec<(PathBuf, u64)>) {
    let mut guard = shared_tree.lock().unwrap_or_else(|e| e.into_inner());
    for (p, size) in batch.drain(..) {
        guard.add_file(&p, size);
    }
}

fn should_skip_root_subdir(path: &Path) -> bool {
    let s = path.to_string_lossy();
    #[cfg(target_os = "macos")]
    if s == "/System/Volumes" || s == "/Volumes" || s == "/dev" {
        return true;
    }
    #[cfg(target_os = "linux")]
    if s == "/proc" || s == "/sys" || s == "/dev" || s == "/run" || s == "/snap" {
        return true;
    }
    let _ = s;
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_bytes(path: &Path, len: usize) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(&vec![b'x'; len]).unwrap();
    }

    #[test]
    fn scans_nested_dirs_detects_real_rust_target_and_updates_on_remove() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // Real Rust project with Cargo.toml + target/CACHEDIR.TAG
        let crate_dir = root.join("my_crate");
        write_bytes(&crate_dir.join("Cargo.toml"), 64);
        let real_target = crate_dir.join("target");
        write_bytes(&real_target.join("CACHEDIR.TAG"), 32);
        write_bytes(&real_target.join("debug").join("artifact.bin"), 8192);
        write_bytes(&crate_dir.join("src").join("main.rs"), 128);

        // Fake `target/` without Cargo.toml must NOT be flagged as Rust target
        let fake_dir = root.join("other_dir");
        let fake_target = fake_dir.join("target");
        write_bytes(&fake_target.join("CACHEDIR.TAG"), 32);
        write_bytes(&fake_target.join("data.bin"), 4096);

        let cancel = AtomicBool::new(false);
        let mut tree = scan_local_tree(root, &cancel).unwrap();

        let root_view = tree.build_view(root, &HashSet::new()).unwrap();
        assert!(root_view.current_size_bytes > 0);

        let crate_node = tree.nodes.get(&crate_dir).unwrap();
        let real_node = tree.nodes.get(&real_target).unwrap();
        let fake_node = tree.nodes.get(&fake_target).unwrap();
        assert!(real_node.is_rust_target);
        assert!(!fake_node.is_rust_target);

        let before_crate = crate_node.total_bytes;
        let real_size = real_node.total_bytes;
        assert!(real_size > 0);

        let removed = tree.remove_path(&real_target);
        assert_eq!(removed, real_size);
        assert!(!tree.nodes.contains_key(&real_target));
        assert_eq!(
            tree.nodes.get(&crate_dir).unwrap().total_bytes,
            before_crate - real_size
        );
    }
}
