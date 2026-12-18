use crate::fast_fs::{
    FastFileLeaf, MAX_DIRECT_FILES, ScannedDirBatch, ShardedInodes, VolumeScope, read_dir_fast,
};
use crate::format::{format_bytes, format_share};
use crate::treemap::{
    COMPACT_HEIGHT, COMPACT_WIDTH, DESKTOP_HEIGHT, DESKTOP_WIDTH, TreemapInput, layout_treemap,
    pick_tone,
};
use dlanor_protocol::dlanor::{Crumb, DirEntry, TileTone, TreemapTile};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub type NodeId = u32;
pub const NO_NODE: NodeId = u32::MAX;

#[derive(Clone, Debug)]
pub struct FileLeaf {
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct DirNode {
    pub name: String,
    pub parent: NodeId,
    pub child_dirs: Vec<NodeId>,
    pub direct_files: Vec<FileLeaf>,
    pub small_files_bytes: u64,
    pub direct_files_bytes: u64,
    pub direct_file_count: u64,
    pub total_bytes: u64,
    pub is_rust_target: bool,
    pub is_dev_artifact: bool,
    pub alive: bool,
    /// Project marker bits captured during directory scan (used to classify children without extra syscalls).
    pub marker_bits: u8,
}

pub const MARKER_CARGO_TOML: u8 = 1 << 0;
pub const MARKER_PACKAGE_JSON: u8 = 1 << 1;
pub const MARKER_GRADLE: u8 = 1 << 2;
pub const MARKER_PYTHON: u8 = 1 << 3;
pub const MARKER_SWIFT_XCODE: u8 = 1 << 4;

impl DirNode {
    fn new(name: String, parent: NodeId) -> Self {
        Self {
            name,
            parent,
            child_dirs: Vec::new(),
            direct_files: Vec::new(),
            small_files_bytes: 0,
            direct_files_bytes: 0,
            direct_file_count: 0,
            total_bytes: 0,
            is_rust_target: false,
            is_dev_artifact: false,
            alive: true,
            marker_bits: 0,
        }
    }
}

/// Arena-indexed directory tree: zero `HashMap<PathBuf, ...>` overhead, O(1) parent-chain
/// size propagation via `u32` indices, and O(k) reclaimable artifact lookup.
#[derive(Clone, Debug)]
pub struct ScanTree {
    pub root: PathBuf,
    pub nodes: Vec<DirNode>,
    pub scanned_files: i64,
    /// Cached list of node IDs flagged as `is_rust_target` or `is_dev_artifact`
    /// so UI sync never has to DFS the entire tree.
    pub reclaimable_nodes: Vec<NodeId>,
    /// OS journal cursor captured at scan start (macOS `FSEventStreamEventId`).
    pub journal_cursor: u64,
    /// Primary volume `st_dev` when scanned (0 if unknown / virtual).
    pub root_dev: u64,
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

#[inline]
fn batch_marker_bits(batch: &ScannedDirBatch) -> u8 {
    let mut bits = 0u8;
    if batch.has_cargo_toml {
        bits |= MARKER_CARGO_TOML;
    }
    if batch.has_package_json {
        bits |= MARKER_PACKAGE_JSON;
    }
    if batch.has_gradle {
        bits |= MARKER_GRADLE;
    }
    if batch.has_python_marker {
        bits |= MARKER_PYTHON;
    }
    if batch.has_swift_or_xcode {
        bits |= MARKER_SWIFT_XCODE;
    }
    bits
}

#[inline]
fn classify_dir_from_markers(
    name: &str,
    parent_markers: u8,
    has_cargo_target_sig: bool,
) -> (bool, bool) {
    if name == "target" && (parent_markers & MARKER_CARGO_TOML) != 0 && has_cargo_target_sig {
        return (true, false);
    }
    let is_dev = match name {
        "node_modules" => (parent_markers & MARKER_PACKAGE_JSON) != 0,
        ".gradle" | "build" => (parent_markers & MARKER_GRADLE) != 0,
        ".venv" | "__pycache__" => (parent_markers & MARKER_PYTHON) != 0,
        "DerivedData" | ".build" => (parent_markers & MARKER_SWIFT_XCODE) != 0,
        _ => false,
    };
    (false, is_dev)
}

impl ScanTree {
    pub fn new(root: PathBuf) -> Self {
        let name = display_name(&root);
        let mut root_node = DirNode::new(name, NO_NODE);
        root_node.is_rust_target = is_verified_rust_target(&root);
        root_node.is_dev_artifact = !root_node.is_rust_target && is_other_dev_artifact(&root);
        let mut reclaimable_nodes = Vec::new();
        if root_node.is_rust_target || root_node.is_dev_artifact {
            reclaimable_nodes.push(0);
        }
        Self {
            root,
            nodes: vec![root_node],
            scanned_files: 0,
            reclaimable_nodes,
            journal_cursor: 0,
            root_dev: 0,
        }
    }

    #[inline]
    pub fn root_id(&self) -> NodeId {
        0
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> Option<&DirNode> {
        self.nodes.get(id as usize).filter(|n| n.alive)
    }

    #[inline]
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut DirNode> {
        self.nodes.get_mut(id as usize).filter(|n| n.alive)
    }

    /// Reconstruct the full filesystem path of `id` on demand.
    pub fn node_path(&self, id: NodeId) -> PathBuf {
        if id == 0 {
            return self.root.clone();
        }
        let mut parts: Vec<&str> = Vec::with_capacity(8);
        let mut cur = id;
        while cur != NO_NODE && cur != 0 {
            let Some(n) = self.nodes.get(cur as usize) else {
                break;
            };
            parts.push(&n.name);
            cur = n.parent;
        }
        let mut out = self.root.clone();
        for seg in parts.into_iter().rev() {
            out.push(seg);
        }
        out
    }

    /// Resolve a filesystem path to its `NodeId` in O(depth) without any HashMap.
    pub fn find_path(&self, target: &Path) -> Option<NodeId> {
        if target == self.root {
            return self.nodes.first().filter(|n| n.alive).map(|_| 0);
        }
        let rel = target.strip_prefix(&self.root).ok()?;
        let mut cur: NodeId = 0;
        for comp in rel.components() {
            let Component::Normal(seg) = comp else {
                continue;
            };
            let seg_str = seg.to_string_lossy();
            let node = self.node(cur)?;
            let next = node.child_dirs.iter().copied().find(|&cid| {
                self.nodes
                    .get(cid as usize)
                    .is_some_and(|c| c.alive && c.name == seg_str.as_ref())
            })?;
            cur = next;
        }
        Some(cur)
    }

    pub fn contains_dir(&self, path: &Path) -> bool {
        self.find_path(path).is_some()
    }

    /// Check whether `ancestor` is an ancestor of (or equal to) `node_id`.
    #[inline]
    pub fn is_descendant_of(&self, node_id: NodeId, ancestor: NodeId) -> bool {
        let mut cur = node_id;
        while cur != NO_NODE {
            if cur == ancestor {
                return true;
            }
            let Some(n) = self.nodes.get(cur as usize) else {
                break;
            };
            cur = n.parent;
        }
        false
    }

    /// Check whether any strict ancestor of `node_id` (down from `stop_at`) is already flagged reclaimable.
    pub fn has_reclaimable_ancestor(&self, node_id: NodeId, stop_at: NodeId) -> bool {
        let Some(start) = self.nodes.get(node_id as usize) else {
            return false;
        };
        let mut cur = start.parent;
        while cur != NO_NODE {
            if cur == stop_at {
                // Only check `stop_at` itself if `stop_at` is reclaimable and different from `node_id`.
                if let Some(n) = self.nodes.get(cur as usize)
                    && (n.is_rust_target || n.is_dev_artifact)
                {
                    return true;
                }
                break;
            }
            let Some(n) = self.nodes.get(cur as usize) else {
                break;
            };
            if n.is_rust_target || n.is_dev_artifact {
                return true;
            }
            cur = n.parent;
        }
        false
    }

    fn alloc_child(&mut self, parent_id: NodeId, name: String) -> NodeId {
        // Reuse existing alive child with same name if present.
        if let Some(parent) = self.nodes.get(parent_id as usize) {
            for &cid in &parent.child_dirs {
                if let Some(c) = self.nodes.get(cid as usize)
                    && c.alive
                    && c.name == name
                {
                    return cid;
                }
            }
        }
        let id = self.nodes.len() as NodeId;
        self.nodes.push(DirNode::new(name, parent_id));
        if let Some(parent) = self.nodes.get_mut(parent_id as usize) {
            parent.child_dirs.push(id);
        }
        id
    }

    pub fn ensure_dir_id(&mut self, dir: &Path) -> NodeId {
        if dir == self.root {
            return 0;
        }
        let Ok(rel) = dir.strip_prefix(&self.root) else {
            return 0;
        };
        let mut cur: NodeId = 0;
        for comp in rel.components() {
            let Component::Normal(seg) = comp else {
                continue;
            };
            let name = seg.to_string_lossy().into_owned();
            cur = self.alloc_child(cur, name);
        }
        cur
    }

    fn set_reclaimable_flags(&mut self, id: NodeId, is_rust: bool, is_dev: bool) {
        let Some(node) = self.nodes.get_mut(id as usize) else {
            return;
        };
        let was_reclaimable = node.is_rust_target || node.is_dev_artifact;
        let now_reclaimable = is_rust || is_dev;
        node.is_rust_target = is_rust;
        node.is_dev_artifact = is_dev;
        if now_reclaimable && !was_reclaimable {
            self.reclaimable_nodes.push(id);
        } else if !now_reclaimable && was_reclaimable {
            self.reclaimable_nodes.retain(|&nid| nid != id);
        }
    }

    #[inline]
    fn propagate_delta(&mut self, start_id: NodeId, delta: i128) {
        if delta == 0 {
            return;
        }
        let mut cur = start_id;
        while cur != NO_NODE {
            let Some(node) = self.nodes.get_mut(cur as usize) else {
                break;
            };
            if delta > 0 {
                node.total_bytes = node.total_bytes.saturating_add(delta as u64);
            } else {
                node.total_bytes = node.total_bytes.saturating_sub(delta.unsigned_abs() as u64);
            }
            cur = node.parent;
        }
    }

    /// Apply a scanned directory batch directly to `dir_id` and return newly allocated `(child_id, name)` pairs.
    pub fn apply_dir_batch(
        &mut self,
        dir_id: NodeId,
        batch: ScannedDirBatch,
    ) -> Vec<(NodeId, String)> {
        let parent_id = self
            .nodes
            .get(dir_id as usize)
            .map(|n| n.parent)
            .unwrap_or(NO_NODE);
        let parent_markers = if parent_id != NO_NODE {
            self.nodes
                .get(parent_id as usize)
                .map(|p| p.marker_bits)
                .unwrap_or(0)
        } else {
            0
        };
        let my_markers = batch_marker_bits(&batch);
        let my_name = self
            .nodes
            .get(dir_id as usize)
            .map(|n| n.name.clone())
            .unwrap_or_default();

        let (is_rust, is_dev) = if dir_id == 0 {
            let r = is_verified_rust_target(&self.root);
            let d = !r && is_other_dev_artifact(&self.root);
            (r, d)
        } else {
            classify_dir_from_markers(&my_name, parent_markers, batch.has_cargo_target_sig)
        };

        let (old_direct_bytes, old_file_count) = match self.nodes.get(dir_id as usize) {
            Some(n) => (n.direct_files_bytes, n.direct_file_count),
            None => return Vec::new(),
        };

        let new_direct_bytes = batch.total_direct_bytes;
        let new_file_count = batch.file_count;

        let direct_files: Vec<FileLeaf> = batch
            .top_files
            .into_iter()
            .map(|f: FastFileLeaf| FileLeaf {
                name: f.name,
                size_bytes: f.size_bytes,
            })
            .collect();

        if let Some(node) = self.nodes.get_mut(dir_id as usize) {
            node.direct_files = direct_files;
            node.small_files_bytes = batch.small_files_bytes;
            node.direct_files_bytes = new_direct_bytes;
            node.direct_file_count = new_file_count;
            node.marker_bits = my_markers;
        }
        self.set_reclaimable_flags(dir_id, is_rust, is_dev);

        self.scanned_files = self
            .scanned_files
            .saturating_sub(old_file_count as i64)
            .saturating_add(new_file_count as i64);

        let delta = new_direct_bytes as i128 - old_direct_bytes as i128;
        self.propagate_delta(dir_id, delta);

        let mut children_out = Vec::with_capacity(batch.subdirs.len());
        for sub_name in batch.subdirs {
            let cid = self.alloc_child(dir_id, sub_name.clone());
            children_out.push((cid, sub_name));
        }
        children_out
    }

    /// Add a single file (used by virtual/SAF `scan_bern_source` and tests).
    pub fn add_file(&mut self, file_path: &Path, size_bytes: u64) {
        self.scanned_files += 1;
        let Some(parent) = file_path.parent() else {
            return;
        };
        let dir_id = if parent.starts_with(&self.root) {
            self.ensure_dir_id(parent)
        } else {
            0
        };
        let fname = display_name(file_path);

        if let Some(node) = self.nodes.get_mut(dir_id as usize) {
            node.direct_files_bytes = node.direct_files_bytes.saturating_add(size_bytes);
            node.direct_file_count = node.direct_file_count.saturating_add(1);
            if size_bytes > 0 {
                let leaf = FileLeaf {
                    name: fname,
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
                        node.small_files_bytes =
                            node.small_files_bytes.saturating_add(leaf.size_bytes);
                    }
                }
            }
        }
        self.propagate_delta(dir_id, size_bytes as i128);
    }

    /// Tombstone and subtract a directory subtree by `NodeId`.
    pub fn remove_node(&mut self, target_id: NodeId) -> u64 {
        let Some(node) = self.nodes.get(target_id as usize) else {
            return 0;
        };
        if !node.alive {
            return 0;
        }
        let removed_bytes = node.total_bytes;
        let parent_id = node.parent;

        if parent_id != NO_NODE
            && let Some(parent) = self.nodes.get_mut(parent_id as usize)
        {
            parent.child_dirs.retain(|&c| c != target_id);
        }

        let mut stack = vec![target_id];
        let mut removed_files = 0u64;
        let mut any_reclaimable = false;
        while let Some(nid) = stack.pop() {
            if let Some(n) = self.nodes.get_mut(nid as usize)
                && n.alive
            {
                n.alive = false;
                removed_files = removed_files.saturating_add(n.direct_file_count);
                if n.is_rust_target || n.is_dev_artifact {
                    any_reclaimable = true;
                }
                stack.extend(n.child_dirs.iter().copied());
                n.child_dirs.clear();
                n.direct_files.clear();
                n.total_bytes = 0;
            }
        }

        if any_reclaimable {
            self.reclaimable_nodes
                .retain(|&nid| self.nodes.get(nid as usize).is_some_and(|n| n.alive));
        }

        self.scanned_files = (self.scanned_files - removed_files as i64).max(0);
        if parent_id != NO_NODE {
            self.propagate_delta(parent_id, -(removed_bytes as i128));
        }
        removed_bytes
    }

    /// Subtract and remove a deleted file or directory subtree without rescanning.
    pub fn remove_path(&mut self, target: &Path) -> u64 {
        if let Some(dir_id) = self.find_path(target) {
            return self.remove_node(dir_id);
        }

        // Otherwise check direct file leaf in its parent.
        let Some(parent) = target.parent() else {
            return 0;
        };
        let Some(parent_id) = self.find_path(parent) else {
            return 0;
        };
        let fname = display_name(target);
        let mut removed_bytes = 0u64;
        if let Some(parent_node) = self.nodes.get_mut(parent_id as usize)
            && let Some(pos) = parent_node
                .direct_files
                .iter()
                .position(|f| f.name == fname)
        {
            removed_bytes = parent_node.direct_files.remove(pos).size_bytes;
            parent_node.direct_files_bytes =
                parent_node.direct_files_bytes.saturating_sub(removed_bytes);
            parent_node.direct_file_count = parent_node.direct_file_count.saturating_sub(1);
            self.scanned_files = (self.scanned_files - 1).max(0);
        }
        if removed_bytes > 0 {
            self.propagate_delta(parent_id, -(removed_bytes as i128));
        }
        removed_bytes
    }

    /// Incrementally reconcile a single directory that changed (e.g. from macOS FSEvents).
    /// Re-reads only this directory (and any brand-new subtrees inside it) via `fast_fs`.
    pub fn patch_directory(&mut self, dir: &Path, scope: &VolumeScope) -> bool {
        if !dir.starts_with(&self.root) {
            return false;
        }
        // If the directory no longer exists, remove it from the tree.
        if !dir.is_dir() {
            if self.find_path(dir).is_some() {
                self.remove_path(dir);
                return true;
            }
            return false;
        }

        // Ensure all ancestors exist up to `dir`.
        let dir_id = self.ensure_dir_id(dir);
        let existing_children: HashMap<String, NodeId> = self
            .nodes
            .get(dir_id as usize)
            .map(|n| {
                n.child_dirs
                    .iter()
                    .filter_map(|&cid| {
                        self.nodes
                            .get(cid as usize)
                            .filter(|c| c.alive)
                            .map(|c| (c.name.clone(), cid))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let batch = read_dir_fast(dir, scope, None);
        let new_subdir_set: HashSet<&str> = batch.subdirs.iter().map(String::as_str).collect();

        // 1. Remove any child directories that disappeared on disk.
        let disappeared: Vec<NodeId> = existing_children
            .iter()
            .filter(|(name, _)| !new_subdir_set.contains(name.as_str()))
            .map(|(_, &cid)| cid)
            .collect();
        for cid in disappeared {
            self.remove_node(cid);
        }

        // 2. Apply updated direct files + markers to `dir_id`.
        let children = self.apply_dir_batch(dir_id, batch);

        // 3. Reclassify existing children against our possibly-updated marker bits,
        //    and recursively scan any brand-new subdirectories.
        let my_markers = self
            .nodes
            .get(dir_id as usize)
            .map(|n| n.marker_bits)
            .unwrap_or(0);
        let mut brand_new: Vec<(NodeId, PathBuf)> = Vec::new();
        for (cid, name) in children {
            if !existing_children.contains_key(&name) {
                brand_new.push((cid, dir.join(&name)));
            } else {
                let child_path = dir.join(&name);
                let has_sig = name == "target" && has_cargo_target_signature(&child_path);
                let (is_rust, is_dev) = classify_dir_from_markers(&name, my_markers, has_sig);
                self.set_reclaimable_flags(cid, is_rust, is_dev);
            }
        }

        if !brand_new.is_empty() {
            let cancel = AtomicBool::new(false);
            let inodes = ShardedInodes::new();
            for (cid, path) in brand_new {
                scan_subtree_sync(self, cid, path, scope, &inodes, &cancel);
            }
        }

        true
    }

    pub fn lookup_size(&self, target: &Path) -> Option<u64> {
        if let Some(dir_id) = self.find_path(target) {
            return self.node(dir_id).map(|n| n.total_bytes);
        }
        let parent = target.parent()?;
        let parent_id = self.find_path(parent)?;
        let parent_node = self.node(parent_id)?;
        let fname = display_name(target);
        parent_node
            .direct_files
            .iter()
            .find(|f| f.name == fname)
            .map(|f| f.size_bytes)
    }

    pub fn is_path_rust_target(&self, target: &Path) -> Option<bool> {
        let id = self.find_path(target)?;
        self.node(id).map(|n| n.is_rust_target)
    }

    pub fn parent_path_of(&self, target: &Path) -> Option<PathBuf> {
        let id = self.find_path(target)?;
        let node = self.node(id)?;
        if node.parent == NO_NODE {
            return None;
        }
        Some(self.node_path(node.parent))
    }

    pub fn build_view(
        &self,
        current: &Path,
        collector_paths: &HashSet<String>,
    ) -> Option<DirectoryView> {
        let dir_id = self.find_path(current).unwrap_or(0);
        let node = self.node(dir_id)?;
        let dir_path = self.node_path(dir_id);

        struct RawChild {
            name: String,
            path: String,
            size_bytes: u64,
            is_dir: bool,
            is_rust_target: bool,
            is_dev_artifact: bool,
        }

        let mut children: Vec<RawChild> =
            Vec::with_capacity(node.child_dirs.len() + node.direct_files.len());
        for &cid in &node.child_dirs {
            if let Some(child_node) = self.node(cid)
                && child_node.total_bytes > 0
            {
                let child_path = dir_path.join(&child_node.name);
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
                let file_path = dir_path.join(&file.name);
                children.push(RawChild {
                    name: file.name.clone(),
                    path: file_path.to_string_lossy().to_string(),
                    size_bytes: file.size_bytes,
                    is_dir: false,
                    is_rust_target: false,
                    is_dev_artifact: false,
                });
            }
        }

        children.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name.cmp(&b.name))
        });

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
        let mut cur = dir_id;
        while cur != NO_NODE {
            if let Some(n) = self.node(cur) {
                let p = self.node_path(cur);
                let p_str = p.to_string_lossy().to_string();
                breadcrumbs.push(Crumb {
                    id: p_str.clone(),
                    name: n.name.clone(),
                    path: p_str,
                    is_current: cur == dir_id,
                });
                cur = n.parent;
            } else {
                break;
            }
        }
        breadcrumbs.reverse();

        Some(DirectoryView {
            current_path: dir_path.to_string_lossy().to_string(),
            current_size_bytes: node.total_bytes as i64,
            current_size_label: format_bytes(node.total_bytes),
            can_go_up: dir_id != 0 && node.parent != NO_NODE,
            breadcrumbs,
            tiles,
            compact_tiles,
            entries,
        })
    }
}

fn scan_subtree_sync(
    tree: &mut ScanTree,
    start_id: NodeId,
    start_path: PathBuf,
    scope: &VolumeScope,
    inodes: &ShardedInodes,
    cancel: &AtomicBool,
) {
    let mut stack = vec![(start_id, start_path)];
    while let Some((dir_id, path)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let batch = read_dir_fast(&path, scope, Some(inodes));
        let children = tree.apply_dir_batch(dir_id, batch);
        for (cid, name) in children {
            stack.push((cid, path.join(name)));
        }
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

/// Synchronously scan a local filesystem root into a `ScanTree` (also used in tests & benchmarks).
pub fn scan_local_tree(root: &Path, cancel: &AtomicBool) -> Result<ScanTree, String> {
    let tree = Arc::new(Mutex::new(ScanTree::new(root.to_path_buf())));
    scan_local_streaming(root, cancel, &tree, || {})?;
    let guard = tree.lock().unwrap_or_else(|e| e.into_inner());
    Ok(guard.clone())
}

/// Work-stealing parallel local scan using OS-native bulk directory reads (`getattrlistbulk` on
/// macOS, `FindFirstFileExW` on Windows, `openat+fstatat` on Linux/Android) with time-throttled
/// UI progress notifications (at most once per 250ms, eliminating O(N^2) UI refresh storms).
pub fn scan_local_streaming<F>(
    root: &Path,
    cancel: &AtomicBool,
    shared_tree: &Arc<Mutex<ScanTree>>,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn() + Send + Sync,
{
    if !root.exists() {
        return Err(format!("路径不存在：{}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("不是有效目录：{}", root.display()));
    }

    let scope = VolumeScope::for_root(root);
    let journal_cursor = crate::index_cache::current_journal_cursor();
    {
        let mut guard = shared_tree.lock().unwrap_or_else(|e| e.into_inner());
        guard.root_dev = scope.primary_dev;
        guard.journal_cursor = journal_cursor;
    }

    let inodes = ShardedInodes::new();
    let start_instant = Instant::now();
    let last_wake_ms = AtomicU64::new(0);
    const WAKE_INTERVAL_MS: u64 = 250;

    #[allow(clippy::too_many_arguments)]
    fn visit_dir<'a, F>(
        dir_id: NodeId,
        path: PathBuf,
        scope: &'a VolumeScope,
        inodes: &'a ShardedInodes,
        cancel: &'a AtomicBool,
        shared_tree: &'a Arc<Mutex<ScanTree>>,
        start_instant: Instant,
        last_wake_ms: &'a AtomicU64,
        on_progress: &'a F,
        rayon_scope: &rayon::Scope<'a>,
    ) where
        F: Fn() + Send + Sync,
    {
        if cancel.load(Ordering::Relaxed) {
            return;
        }

        // All filesystem I/O happens completely lock-free on rayon worker threads!
        let batch = read_dir_fast(&path, scope, Some(inodes));

        let children = {
            let mut guard = shared_tree.lock().unwrap_or_else(|e| e.into_inner());
            guard.apply_dir_batch(dir_id, batch)
        };

        let elapsed_ms = start_instant.elapsed().as_millis() as u64;
        let prev = last_wake_ms.load(Ordering::Relaxed);
        if elapsed_ms.saturating_sub(prev) >= WAKE_INTERVAL_MS
            && last_wake_ms
                .compare_exchange(prev, elapsed_ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            on_progress();
        }

        if children.is_empty() || cancel.load(Ordering::Relaxed) {
            return;
        }

        // Process the last child inline to cut task-spawn overhead; spawn siblings for work stealing.
        let last_idx = children.len() - 1;
        for (idx, (cid, name)) in children.into_iter().enumerate() {
            let child_path = path.join(name);
            if idx == last_idx {
                visit_dir(
                    cid,
                    child_path,
                    scope,
                    inodes,
                    cancel,
                    shared_tree,
                    start_instant,
                    last_wake_ms,
                    on_progress,
                    rayon_scope,
                );
            } else {
                rayon_scope.spawn(move |s| {
                    visit_dir(
                        cid,
                        child_path,
                        scope,
                        inodes,
                        cancel,
                        shared_tree,
                        start_instant,
                        last_wake_ms,
                        on_progress,
                        s,
                    );
                });
            }
        }
    }

    rayon::scope(|s| {
        visit_dir(
            0,
            root.to_path_buf(),
            &scope,
            &inodes,
            cancel,
            shared_tree,
            start_instant,
            &last_wake_ms,
            &on_progress,
            s,
        );
    });

    on_progress();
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
    let mut batch = Vec::with_capacity(1024);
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
        if batch.len() >= 1024 {
            flush_batch(shared_tree, &mut batch);
            if last_tick.elapsed() >= std::time::Duration::from_millis(250) {
                last_tick = Instant::now();
                on_progress();
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_bytes(path: &Path, len: usize) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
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

        let crate_id = tree.find_path(&crate_dir).unwrap();
        let real_id = tree.find_path(&real_target).unwrap();
        let fake_id = tree.find_path(&fake_target).unwrap();
        assert!(tree.node(real_id).unwrap().is_rust_target);
        assert!(!tree.node(fake_id).unwrap().is_rust_target);

        let before_crate = tree.node(crate_id).unwrap().total_bytes;
        let real_size = tree.node(real_id).unwrap().total_bytes;
        assert!(real_size > 0);

        let removed = tree.remove_path(&real_target);
        assert_eq!(removed, real_size);
        assert!(tree.find_path(&real_target).is_none());
        assert_eq!(
            tree.node(crate_id).unwrap().total_bytes,
            before_crate - real_size
        );
    }

    #[test]
    fn incremental_patch_directory_reflects_added_and_deleted_files() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();
        let sub = root.join("work");
        write_bytes(&sub.join("a.bin"), 8192);

        let cancel = AtomicBool::new(false);
        let mut tree = scan_local_tree(root, &cancel).unwrap();
        let scope = VolumeScope::for_root(root);
        let initial_root_size = tree.node(0).unwrap().total_bytes;
        assert!(initial_root_size > 0);

        // Add a new large file and a new nested folder, then patch only `sub`.
        write_bytes(&sub.join("b.bin"), 32768);
        write_bytes(&sub.join("nested/c.bin"), 16384);
        assert!(tree.patch_directory(&sub, &scope));
        let grown_size = tree.node(0).unwrap().total_bytes;
        assert!(grown_size > initial_root_size);
        assert!(tree.find_path(&sub.join("nested")).is_some());

        // Delete `nested` and `b.bin`, then patch `sub` again.
        fs::remove_dir_all(sub.join("nested")).unwrap();
        fs::remove_file(sub.join("b.bin")).unwrap();
        assert!(tree.patch_directory(&sub, &scope));
        assert_eq!(tree.node(0).unwrap().total_bytes, initial_root_size);
        assert!(tree.find_path(&sub.join("nested")).is_none());
    }
}
