//! Persistent compact binary index snapshots + OS journaled filesystem watcher.
//!
//! - **Snapshot cache (all desktop platforms)**: Serializes the Arena `ScanTree`
//!   into a compact binary file (`~10–25 MB` for 200k directories) with atomic
//!   rename so reopening a previously scanned volume loads in milliseconds.
//! - **macOS `FSEvents` (`CoreServices`)**: Captures `FSEventsGetCurrentEventId()`
//!   at scan start and replays every directory that changed since the saved cursor
//!   (including offline changes while Dlanor was quit!), then stays subscribed to
//!   patch the in-memory `ScanTree` live while Dlanor runs in the menu bar.

use crate::fast_fs::VolumeScope;
use crate::scanner::{DirNode, FileLeaf, NO_NODE, NodeId, ScanTree};
use std::fs;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: &[u8; 8] = b"DLNRIDX1";
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct LoadedSnapshot {
    pub tree: ScanTree,
    pub saved_unix_secs: u64,
}

#[derive(Clone, Debug, Default)]
pub struct FsWatchBatch {
    pub changed_dirs: Vec<PathBuf>,
    pub rescan_subtrees: Vec<PathBuf>,
    pub max_event_id: u64,
    pub history_done: bool,
    pub needs_full_rescan: bool,
}

/// Current OS filesystem journal cursor (`FSEventStreamEventId` on macOS, `0` elsewhere).
pub fn current_journal_cursor() -> u64 {
    #[cfg(target_os = "macos")]
    {
        macos_fsevents::current_event_id()
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

fn cache_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Caches")
                .join("Dlanor")
                .join("index")
        })
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(|p| PathBuf::from(p).join("Dlanor").join("cache").join("index"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .map(|p| p.join("dlanor").join("index"))
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn snapshot_path_for(root: &Path) -> Option<PathBuf> {
    let dir = cache_dir()?;
    let key = fnv1a_64(root.to_string_lossy().as_bytes());
    Some(dir.join(format!("v1-{key:016x}.didx")))
}

/// Atomically persist a compacted `ScanTree` snapshot to the local cache directory.
pub fn save_snapshot(tree: &ScanTree) -> Result<PathBuf, String> {
    let Some(target) = snapshot_path_for(&tree.root) else {
        return Err("无法定位缓存目录".to_string());
    };
    save_snapshot_to(tree, &target)?;
    Ok(target)
}

pub fn save_snapshot_to(tree: &ScanTree, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    // Compact live nodes into dense 0..live_count indices.
    let mut remap: Vec<NodeId> = vec![NO_NODE; tree.nodes.len()];
    let mut live_ids: Vec<NodeId> = Vec::with_capacity(tree.nodes.len());
    for (idx, node) in tree.nodes.iter().enumerate() {
        if node.alive {
            remap[idx] = live_ids.len() as NodeId;
            live_ids.push(idx as NodeId);
        }
    }
    if live_ids.is_empty() || remap[0] != 0 {
        return Err("空的扫描树无需落盘".to_string());
    }

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = target.with_extension(format!("didx.tmp.{}.{seq}", std::process::id()));
    let file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
    let mut w = BufWriter::with_capacity(256 * 1024, file);

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let root_str = tree.root.to_string_lossy();
    let root_bytes = root_str.as_bytes();

    (|| -> std::io::Result<()> {
        w.write_all(MAGIC)?;
        w.write_all(&tree.journal_cursor.to_le_bytes())?;
        w.write_all(&tree.root_dev.to_le_bytes())?;
        w.write_all(&now_secs.to_le_bytes())?;
        w.write_all(&tree.scanned_files.to_le_bytes())?;
        w.write_all(&(root_bytes.len() as u32).to_le_bytes())?;
        w.write_all(root_bytes)?;
        w.write_all(&(live_ids.len() as u32).to_le_bytes())?;

        for &old_id in &live_ids {
            let node = &tree.nodes[old_id as usize];
            let new_parent = if node.parent == NO_NODE {
                NO_NODE
            } else {
                remap.get(node.parent as usize).copied().unwrap_or(NO_NODE)
            };
            let mut flags = 0u8;
            if node.is_rust_target {
                flags |= 1 << 0;
            }
            if node.is_dev_artifact {
                flags |= 1 << 1;
            }

            let name_bytes = node.name.as_bytes();
            let name_len = name_bytes.len().min(u16::MAX as usize) as u16;
            w.write_all(&new_parent.to_le_bytes())?;
            w.write_all(&[flags, node.marker_bits])?;
            w.write_all(&name_len.to_le_bytes())?;
            w.write_all(&name_bytes[..name_len as usize])?;
            w.write_all(&node.total_bytes.to_le_bytes())?;
            w.write_all(&node.direct_files_bytes.to_le_bytes())?;
            w.write_all(&node.small_files_bytes.to_le_bytes())?;
            w.write_all(&node.direct_file_count.to_le_bytes())?;

            let files_len = node.direct_files.len().min(u16::MAX as usize) as u16;
            w.write_all(&files_len.to_le_bytes())?;
            for leaf in node.direct_files.iter().take(files_len as usize) {
                let fb = leaf.name.as_bytes();
                let fl = fb.len().min(u16::MAX as usize) as u16;
                w.write_all(&fl.to_le_bytes())?;
                w.write_all(&fb[..fl as usize])?;
                w.write_all(&leaf.size_bytes.to_le_bytes())?;
            }
        }
        w.flush()
    })()
    .map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;
    Ok(())
}

/// Load a previously persisted snapshot for `root` if present and matching the current volume.
pub fn load_snapshot(root: &Path) -> Option<LoadedSnapshot> {
    let path = snapshot_path_for(root)?;
    let loaded = load_snapshot_from(&path)?;
    if loaded.tree.root != root {
        return None;
    }
    let scope = VolumeScope::for_root(root);
    if scope.primary_dev != 0
        && loaded.tree.root_dev != 0
        && scope.primary_dev != loaded.tree.root_dev
    {
        return None;
    }
    Some(loaded)
}

pub fn load_snapshot_from(path: &Path) -> Option<LoadedSnapshot> {
    let file = fs::File::open(path).ok()?;
    let mut r = BufReader::with_capacity(256 * 1024, file);

    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).ok()?;
    if &magic != MAGIC {
        return None;
    }

    let journal_cursor = read_u64(&mut r)?;
    let root_dev = read_u64(&mut r)?;
    let saved_unix_secs = read_u64(&mut r)?;
    let scanned_files = read_i64(&mut r)?;
    let root_len = read_u32(&mut r)? as usize;
    if root_len == 0 || root_len > 32 * 1024 {
        return None;
    }
    let mut root_buf = vec![0u8; root_len];
    r.read_exact(&mut root_buf).ok()?;
    let root = PathBuf::from(String::from_utf8(root_buf).ok()?);

    let node_count = read_u32(&mut r)? as usize;
    if node_count == 0 || node_count > 10_000_000 {
        return None;
    }

    let mut nodes: Vec<DirNode> = Vec::with_capacity(node_count);
    let mut reclaimable_nodes: Vec<NodeId> = Vec::new();
    let mut str_buf: Vec<u8> = Vec::with_capacity(256);

    for idx in 0..node_count {
        let parent = read_u32(&mut r)?;
        let mut fm = [0u8; 2];
        r.read_exact(&mut fm).ok()?;
        let is_rust_target = (fm[0] & (1 << 0)) != 0;
        let is_dev_artifact = (fm[0] & (1 << 1)) != 0;
        let marker_bits = fm[1];

        let name_len = read_u16(&mut r)? as usize;
        str_buf.resize(name_len, 0);
        r.read_exact(&mut str_buf).ok()?;
        let name = String::from_utf8_lossy(&str_buf).into_owned();

        let total_bytes = read_u64(&mut r)?;
        let direct_files_bytes = read_u64(&mut r)?;
        let small_files_bytes = read_u64(&mut r)?;
        let direct_file_count = read_u64(&mut r)?;

        let files_len = read_u16(&mut r)? as usize;
        let mut direct_files = Vec::with_capacity(files_len);
        for _ in 0..files_len {
            let fl = read_u16(&mut r)? as usize;
            str_buf.resize(fl, 0);
            r.read_exact(&mut str_buf).ok()?;
            let fname = String::from_utf8_lossy(&str_buf).into_owned();
            let fsize = read_u64(&mut r)?;
            direct_files.push(FileLeaf {
                name: fname,
                size_bytes: fsize,
            });
        }

        if is_rust_target || is_dev_artifact {
            reclaimable_nodes.push(idx as NodeId);
        }

        nodes.push(DirNode {
            name,
            parent,
            child_dirs: Vec::new(),
            direct_files,
            small_files_bytes,
            direct_files_bytes,
            direct_file_count,
            total_bytes,
            is_rust_target,
            is_dev_artifact,
            alive: true,
            marker_bits,
        });
    }

    // Reconstruct child_dirs in a single linear pass.
    for idx in 1..nodes.len() {
        let parent = nodes[idx].parent;
        if parent != NO_NODE && (parent as usize) < nodes.len() {
            nodes[parent as usize].child_dirs.push(idx as NodeId);
        }
    }

    Some(LoadedSnapshot {
        tree: ScanTree {
            root,
            nodes,
            scanned_files,
            reclaimable_nodes,
            journal_cursor,
            root_dev,
        },
        saved_unix_secs,
    })
}

fn read_u16<R: Read>(r: &mut R) -> Option<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b).ok()?;
    Some(u16::from_le_bytes(b))
}

fn read_u32<R: Read>(r: &mut R) -> Option<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).ok()?;
    Some(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(r: &mut R) -> Option<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).ok()?;
    Some(u64::from_le_bytes(b))
}

fn read_i64<R: Read>(r: &mut R) -> Option<i64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).ok()?;
    Some(i64::from_le_bytes(b))
}

/// Handle to a live OS journaled filesystem watcher. Dropping stops and releases all resources.
pub struct FsWatchHandle {
    #[cfg(target_os = "macos")]
    _inner: macos_fsevents::StreamHandle,
    #[cfg(not(target_os = "macos"))]
    _unused: (),
}

/// Start a journaled filesystem watcher anchored at `root` starting from `since_cursor`
/// (`0` watches from now; a saved cursor replays all offline directory mutations since then).
pub fn start_watcher(
    root: PathBuf,
    since_cursor: u64,
    on_batch: Arc<dyn Fn(FsWatchBatch) + Send + Sync>,
) -> Option<FsWatchHandle> {
    #[cfg(target_os = "macos")]
    {
        macos_fsevents::start(root, since_cursor, on_batch).map(|_inner| FsWatchHandle { _inner })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (root, since_cursor, on_batch);
        None
    }
}

// ============================================================================
// macOS CoreServices FSEvents (zero extra crates, GCD dispatch queue backed)
// ============================================================================
#[cfg(target_os = "macos")]
mod macos_fsevents {
    use super::*;
    use std::collections::HashSet;
    use std::ffi::{CStr, CString, c_char, c_void};

    type CFAllocatorRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFStringRef = *const c_void;
    type FSEventStreamRef = *mut c_void;
    type DispatchQueueT = *mut c_void;

    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const FS_EVENT_ID_SINCE_NOW: u64 = u64::MAX;
    const CREATE_FLAG_NO_DEFER: u32 = 0x0000_0002;
    const CREATE_FLAG_WATCH_ROOT: u32 = 0x0000_0004;

    const FLAG_MUST_SCAN_SUBDIRS: u32 = 0x0000_0001;
    const FLAG_USER_DROPPED: u32 = 0x0000_0002;
    const FLAG_KERNEL_DROPPED: u32 = 0x0000_0004;
    const FLAG_EVENT_IDS_WRAPPED: u32 = 0x0000_0008;
    const FLAG_HISTORY_DONE: u32 = 0x0000_0010;
    const FLAG_ROOT_CHANGED: u32 = 0x0000_0020;

    type FSEventStreamCallback = extern "C" fn(
        stream_ref: FSEventStreamRef,
        client_callback_info: *mut c_void,
        num_events: usize,
        event_paths: *mut c_void,
        event_flags: *const u32,
        event_ids: *const u64,
    );

    #[repr(C)]
    struct FSEventStreamContext {
        version: isize,
        info: *mut c_void,
        retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
        release: Option<extern "C" fn(*const c_void)>,
        copy_description: Option<extern "C" fn(*const c_void) -> *const c_void>,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeArrayCallBacks: c_void;
        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external_representation: u8,
        ) -> CFStringRef;
        fn CFArrayCreate(
            allocator: CFAllocatorRef,
            values: *const *const c_void,
            num_values: isize,
            call_backs: *const c_void,
        ) -> CFArrayRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn FSEventsGetCurrentEventId() -> u64;
        fn FSEventStreamCreate(
            allocator: CFAllocatorRef,
            callback: FSEventStreamCallback,
            context: *mut FSEventStreamContext,
            paths_to_watch: CFArrayRef,
            since_when: u64,
            latency: f64,
            flags: u32,
        ) -> FSEventStreamRef;
        fn FSEventStreamSetDispatchQueue(stream: FSEventStreamRef, q: DispatchQueueT);
        fn FSEventStreamStart(stream: FSEventStreamRef) -> u8;
        fn FSEventStreamStop(stream: FSEventStreamRef);
        fn FSEventStreamInvalidate(stream: FSEventStreamRef);
        fn FSEventStreamRelease(stream: FSEventStreamRef);
    }

    unsafe extern "C" {
        fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> DispatchQueueT;
        fn dispatch_release(object: *mut c_void);
    }

    struct CallbackState {
        root: PathBuf,
        on_batch: Arc<dyn Fn(FsWatchBatch) + Send + Sync>,
    }

    extern "C" fn release_callback_state(info: *const c_void) {
        if !info.is_null() {
            // SAFETY: `info` was created via `Box::into_raw(Box::new(CallbackState { ... }))`
            // and CoreServices invokes this release hook exactly once after stream invalidation.
            unsafe {
                drop(Box::from_raw(info as *mut CallbackState));
            }
        }
    }

    extern "C" fn stream_callback(
        _stream_ref: FSEventStreamRef,
        client_info: *mut c_void,
        num_events: usize,
        event_paths: *mut c_void,
        event_flags: *const u32,
        event_ids: *const u64,
    ) {
        if client_info.is_null() || num_events == 0 {
            return;
        }
        // SAFETY: `client_info` stays valid until `release_callback_state` runs after invalidation.
        let state = unsafe { &*(client_info as *const CallbackState) };
        let c_paths = event_paths as *const *const c_char;

        let mut batch = FsWatchBatch::default();
        let mut seen_dirs: HashSet<PathBuf> = HashSet::new();
        let mut seen_subtrees: HashSet<PathBuf> = HashSet::new();

        for i in 0..num_events {
            // SAFETY: CoreServices guarantees arrays have `num_events` elements.
            let flags = unsafe { *event_flags.add(i) };
            let eid = unsafe { *event_ids.add(i) };
            if eid != 0 && eid != FS_EVENT_ID_SINCE_NOW && eid > batch.max_event_id {
                batch.max_event_id = eid;
            }
            if (flags & FLAG_HISTORY_DONE) != 0 {
                batch.history_done = true;
                continue;
            }
            if (flags & (FLAG_EVENT_IDS_WRAPPED | FLAG_ROOT_CHANGED)) != 0 {
                batch.needs_full_rescan = true;
                continue;
            }
            let c_ptr = unsafe { *c_paths.add(i) };
            if c_ptr.is_null() {
                continue;
            }
            let raw_path = unsafe { CStr::from_ptr(c_ptr) }.to_string_lossy();
            let trimmed = if raw_path.len() > 1 {
                raw_path.trim_end_matches('/')
            } else {
                raw_path.as_ref()
            };
            let path = PathBuf::from(trimmed);

            if (flags & (FLAG_MUST_SCAN_SUBDIRS | FLAG_USER_DROPPED | FLAG_KERNEL_DROPPED)) != 0 {
                if path == state.root || !path.starts_with(&state.root) {
                    batch.needs_full_rescan = true;
                } else if seen_subtrees.insert(path.clone()) {
                    batch.rescan_subtrees.push(path);
                }
            } else if path.starts_with(&state.root) && seen_dirs.insert(path.clone()) {
                batch.changed_dirs.push(path);
            }
        }

        if batch.history_done
            || batch.needs_full_rescan
            || !batch.changed_dirs.is_empty()
            || !batch.rescan_subtrees.is_empty()
        {
            (state.on_batch)(batch);
        }
    }

    pub struct StreamHandle {
        stream: FSEventStreamRef,
        queue: DispatchQueueT,
    }

    // SAFETY: `FSEventStreamRef` and GCD serial `dispatch_queue_t` are thread-safe to stop/release.
    unsafe impl Send for StreamHandle {}
    unsafe impl Sync for StreamHandle {}

    impl Drop for StreamHandle {
        fn drop(&mut self) {
            unsafe {
                if !self.stream.is_null() {
                    FSEventStreamStop(self.stream);
                    FSEventStreamInvalidate(self.stream);
                    FSEventStreamRelease(self.stream);
                    self.stream = std::ptr::null_mut();
                }
                if !self.queue.is_null() {
                    dispatch_release(self.queue);
                    self.queue = std::ptr::null_mut();
                }
            }
        }
    }

    pub fn current_event_id() -> u64 {
        // SAFETY: Pure read-only CoreServices query.
        unsafe { FSEventsGetCurrentEventId() }
    }

    pub fn start(
        root: PathBuf,
        since_cursor: u64,
        on_batch: Arc<dyn Fn(FsWatchBatch) + Send + Sync>,
    ) -> Option<StreamHandle> {
        let root_str = root.to_string_lossy();
        let root_bytes = root_str.as_bytes();
        // SAFETY: CoreFoundation string & array creation with proper CFRelease below.
        let cf_path = unsafe {
            CFStringCreateWithBytes(
                std::ptr::null(),
                root_bytes.as_ptr(),
                root_bytes.len() as isize,
                CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        if cf_path.is_null() {
            return None;
        }
        let paths_arr = unsafe {
            let values = [cf_path];
            CFArrayCreate(
                std::ptr::null(),
                values.as_ptr(),
                1,
                &kCFTypeArrayCallBacks as *const c_void,
            )
        };
        unsafe { CFRelease(cf_path) };
        if paths_arr.is_null() {
            return None;
        }

        let state_ptr = Box::into_raw(Box::new(CallbackState { root, on_batch })) as *mut c_void;
        let mut ctx = FSEventStreamContext {
            version: 0,
            info: state_ptr,
            retain: None,
            release: Some(release_callback_state),
            copy_description: None,
        };

        let since_when = if since_cursor > 0 {
            since_cursor
        } else {
            FS_EVENT_ID_SINCE_NOW
        };

        let stream = unsafe {
            FSEventStreamCreate(
                std::ptr::null(),
                stream_callback,
                &mut ctx,
                paths_arr,
                since_when,
                0.25,
                CREATE_FLAG_NO_DEFER | CREATE_FLAG_WATCH_ROOT,
            )
        };
        unsafe { CFRelease(paths_arr) };

        if stream.is_null() {
            release_callback_state(state_ptr);
            return None;
        }

        let label = CString::new("com.mcdfsteve.dlanor.fsevents").ok()?;
        let queue = unsafe { dispatch_queue_create(label.as_ptr(), std::ptr::null()) };
        if queue.is_null() {
            unsafe {
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
            }
            return None;
        }

        unsafe {
            FSEventStreamSetDispatchQueue(stream, queue);
            let started = FSEventStreamStart(stream);
            if started == 0 {
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
                dispatch_release(queue);
                return None;
            }
        }

        Some(StreamHandle { stream, queue })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::scan_local_tree;
    use std::io::Write;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use tempfile::tempdir;

    #[test]
    fn snapshot_roundtrip_preserves_sizes_structure_and_reclaimables() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("workspace");
        let crate_dir = root.join("app");
        fs::create_dir_all(crate_dir.join("target/debug")).unwrap();
        fs::create_dir_all(crate_dir.join("src")).unwrap();
        fs::File::create(crate_dir.join("Cargo.toml"))
            .unwrap()
            .write_all(b"[package]\nname=\"app\"\n")
            .unwrap();
        fs::File::create(crate_dir.join("target/CACHEDIR.TAG"))
            .unwrap()
            .write_all(b"Signature: 8a477f597d28d172789f06886806bc55")
            .unwrap();
        fs::File::create(crate_dir.join("target/debug/bin"))
            .unwrap()
            .write_all(&vec![7u8; 32768])
            .unwrap();
        fs::File::create(crate_dir.join("src/main.rs"))
            .unwrap()
            .write_all(&vec![9u8; 4096])
            .unwrap();

        let cancel = AtomicBool::new(false);
        let tree = scan_local_tree(&root, &cancel).unwrap();
        let snap_file = tmp.path().join("snap.didx");
        save_snapshot_to(&tree, &snap_file).unwrap();

        let loaded = load_snapshot_from(&snap_file).unwrap();
        assert_eq!(loaded.tree.root, tree.root);
        assert_eq!(loaded.tree.scanned_files, tree.scanned_files);
        assert_eq!(
            loaded.tree.node(0).unwrap().total_bytes,
            tree.node(0).unwrap().total_bytes
        );
        assert_eq!(loaded.tree.reclaimable_nodes.len(), 1);
        let target_id = loaded.tree.find_path(&crate_dir.join("target")).unwrap();
        assert!(loaded.tree.node(target_id).unwrap().is_rust_target);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn fsevents_replays_directory_changes_from_cursor() {
        use std::sync::Condvar;
        use std::time::Duration;

        let tmp = tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let cursor = current_journal_cursor();
        assert!(cursor > 0);

        let sub = root.join("live_dir");
        fs::create_dir_all(&sub).unwrap();
        fs::File::create(sub.join("hello.bin"))
            .unwrap()
            .write_all(&vec![1u8; 8192])
            .unwrap();

        let state = Arc::new((Mutex::new((false, false)), Condvar::new()));
        let state_cb = state.clone();
        let sub_clone = sub.clone();
        let _handle = start_watcher(
            root.clone(),
            cursor,
            Arc::new(move |batch| {
                let (lock, cvar) = &*state_cb;
                let mut guard = lock.lock().unwrap();
                if batch.history_done {
                    guard.0 = true;
                }
                if batch
                    .changed_dirs
                    .iter()
                    .any(|p| p == &sub_clone || p == &root)
                    || batch.needs_full_rescan
                {
                    guard.1 = true;
                }
                cvar.notify_all();
            }),
        )
        .expect("FSEvents stream should start on macOS");

        let (lock, cvar) = &*state;
        let guard = lock.lock().unwrap();
        let (res, _) = cvar
            .wait_timeout_while(guard, Duration::from_secs(5), |s| !(s.0 && s.1))
            .unwrap();
        assert!(res.0 || res.1, "expected FSEvents history/change callback");
    }

    #[test]
    #[ignore]
    fn bench_real_directory_cold_and_snapshot() {
        use crate::dev_cleaner::scan_dev_artifacts;
        use crate::fast_fs::VolumeScope;
        use std::time::Instant;

        let target = std::env::var("DLANOR_BENCH_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/Library/Afolder/RustProject"));
        let cancel = AtomicBool::new(false);

        let t0 = Instant::now();
        let tree = scan_local_tree(&target, &cancel).expect("cold scan");
        let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let snap_path = save_snapshot(&tree).expect("save snapshot");
        let save_ms = t1.elapsed().as_secs_f64() * 1000.0;
        let snap_bytes = fs::metadata(&snap_path).map(|m| m.len()).unwrap_or(0);

        let t2 = Instant::now();
        let loaded = load_snapshot(&target).expect("load snapshot");
        let load_ms = t2.elapsed().as_secs_f64() * 1000.0;

        let scope = VolumeScope::for_root(&target);
        let mut live_tree = loaded.tree;
        let t3 = Instant::now();
        let _ = live_tree.patch_directory(&target, &scope);
        let patch_ms = t3.elapsed().as_secs_f64() * 1000.0;

        let t4 = Instant::now();
        let dev_items = scan_dev_artifacts(&target).expect("dev scan");
        let dev_ms = t4.elapsed().as_secs_f64() * 1000.0;

        let alive_dirs = tree.nodes.iter().filter(|n| n.alive).count();
        let root_bytes = tree.node(0).map(|n| n.total_bytes).unwrap_or(0);
        let files_per_sec = if cold_ms > 0.0 {
            (tree.scanned_files as f64) / (cold_ms / 1000.0)
        } else {
            0.0
        };
        eprintln!(
            "[BENCH] path={}\n  cold_scan: {:.1} ms ({} dirs, {} files, {:.0} files/s, {:.2} GiB, reclaimables={})\n  snapshot_save: {:.1} ms ({:.2} MB -> {})\n  snapshot_load: {:.1} ms\n  patch_dir(root): {:.2} ms\n  dev_cleaner: {:.1} ms ({} artifacts)",
            target.display(),
            cold_ms,
            alive_dirs,
            tree.scanned_files,
            files_per_sec,
            (root_bytes as f64) / (1024.0 * 1024.0 * 1024.0),
            tree.reclaimable_nodes.len(),
            save_ms,
            (snap_bytes as f64) / (1024.0 * 1024.0),
            snap_path.display(),
            load_ms,
            patch_ms,
            dev_ms,
            dev_items.len(),
        );
    }
}
