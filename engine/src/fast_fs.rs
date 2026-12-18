//! Platform-native high-throughput directory scanning primitives.
//!
//! - **macOS (APFS/HFS+)**: `getattrlistbulk(2)` fetches entry name, object type,
//!   device id, inode, link count, allocated blocks, and logical length for dozens
//!   of entries in a single kernel call (eliminating per-file `lstat`).
//! - **Windows (NTFS/ReFS)**: `FindFirstFileExW` with `FindExInfoBasic` and
//!   `FIND_FIRST_EX_LARGE_FETCH` reads attributes and file sizes in bulk.
//! - **Linux / Android**: `opendir`/`readdir` paired with `dir_fd`-relative
//!   `fstatat(..., AT_SYMLINK_NOFOLLOW)` inside worker threads.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAX_DIRECT_FILES: usize = 64;

#[derive(Clone, Debug)]
pub struct FastFileLeaf {
    pub name: String,
    pub size_bytes: u64,
}

/// Result of reading a single directory's immediate children without recursion.
#[derive(Clone, Debug, Default)]
pub struct ScannedDirBatch {
    pub subdirs: Vec<String>,
    pub top_files: Vec<FastFileLeaf>,
    pub small_files_bytes: u64,
    pub total_direct_bytes: u64,
    pub file_count: u64,
    pub has_cargo_toml: bool,
    pub has_package_json: bool,
    pub has_gradle: bool,
    pub has_python_marker: bool,
    pub has_swift_or_xcode: bool,
    pub has_cargo_target_sig: bool,
    pub has_pubspec_yaml: bool,
    pub has_cmake_lists: bool,
}

impl ScannedDirBatch {
    #[inline]
    fn record_file(&mut self, name: String, size_bytes: u64) {
        self.file_count += 1;
        self.total_direct_bytes = self.total_direct_bytes.saturating_add(size_bytes);

        // Classify project / artifact markers in-memory (zero extra syscalls).
        match name.as_str() {
            "Cargo.toml" => self.has_cargo_toml = true,
            "CACHEDIR.TAG" | ".rustc_info.json" => self.has_cargo_target_sig = true,
            "package.json" => self.has_package_json = true,
            "build.gradle" | "build.gradle.kts" => self.has_gradle = true,
            "pyproject.toml" | "requirements.txt" | "setup.py" => self.has_python_marker = true,
            "Package.swift" => self.has_swift_or_xcode = true,
            "pubspec.yaml" => self.has_pubspec_yaml = true,
            "CMakeLists.txt" => self.has_cmake_lists = true,
            _ => {}
        }

        if size_bytes == 0 {
            return;
        }
        if self.top_files.len() < MAX_DIRECT_FILES {
            self.top_files.push(FastFileLeaf { name, size_bytes });
        } else {
            let mut min_idx = 0;
            for i in 1..self.top_files.len() {
                if self.top_files[i].size_bytes < self.top_files[min_idx].size_bytes {
                    min_idx = i;
                }
            }
            if size_bytes > self.top_files[min_idx].size_bytes {
                let evicted = std::mem::replace(
                    &mut self.top_files[min_idx],
                    FastFileLeaf { name, size_bytes },
                );
                self.small_files_bytes =
                    self.small_files_bytes.saturating_add(evicted.size_bytes);
            } else {
                self.small_files_bytes = self.small_files_bytes.saturating_add(size_bytes);
            }
        }
    }

    #[inline]
    fn record_dir(&mut self, name: String) {
        match name.as_str() {
            "debug" | "release" | "deps" => self.has_cargo_target_sig = true,
            _ if name.ends_with(".xcodeproj") || name.ends_with(".xcworkspace") => {
                self.has_swift_or_xcode = true;
            }
            _ => {}
        }
        self.subdirs.push(name);
    }
}

/// Allowed device IDs when scanning a root so we stay on one physical volume
/// while properly bridging macOS APFS firmlinks (`/` -> `/System/Volumes/Data`).
#[derive(Clone, Copy, Debug, Default)]
pub struct VolumeScope {
    pub primary_dev: u64,
    pub secondary_dev: Option<u64>,
    pub scanning_fs_root: bool,
}

impl VolumeScope {
    pub fn for_root(root: &Path) -> Self {
        let scanning_fs_root = root == Path::new("/");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let primary_dev = std::fs::symlink_metadata(root).map(|m| m.dev()).unwrap_or(0);
            #[cfg(target_os = "macos")]
            let secondary_dev = if scanning_fs_root {
                std::fs::symlink_metadata("/System/Volumes/Data")
                    .ok()
                    .map(|m| m.dev())
                    .filter(|&d| d != primary_dev)
            } else {
                None
            };
            #[cfg(not(target_os = "macos"))]
            let secondary_dev = None;
            Self {
                primary_dev,
                secondary_dev,
                scanning_fs_root,
            }
        }
        #[cfg(not(unix))]
        {
            Self {
                primary_dev: 0,
                secondary_dev: None,
                scanning_fs_root,
            }
        }
    }

    #[inline]
    pub fn allows_dev(&self, dev: u64) -> bool {
        if self.primary_dev == 0 || dev == 0 {
            return true;
        }
        dev == self.primary_dev || self.secondary_dev == Some(dev)
    }

    #[inline]
    pub fn should_skip_subdir(&self, parent: &Path, child_name: &str) -> bool {
        if !self.scanning_fs_root {
            return false;
        }
        #[cfg(target_os = "macos")]
        {
            if parent == Path::new("/") {
                return matches!(child_name, "Volumes" | "dev" | "net" | "home");
            }
            if parent == Path::new("/System") && child_name == "Volumes" {
                return true;
            }
        }
        #[cfg(target_os = "linux")]
        {
            if parent == Path::new("/") {
                return matches!(child_name, "proc" | "sys" | "dev" | "run" | "snap");
            }
        }
        let _ = (parent, child_name);
        false
    }
}

/// 64-shard hardlink inode deduplicator. Only touched when `nlink > 1`.
pub struct ShardedInodes {
    shards: Vec<Mutex<HashSet<(u64, u64)>>>,
}

impl ShardedInodes {
    pub fn new() -> Self {
        let mut shards = Vec::with_capacity(64);
        for _ in 0..64 {
            shards.push(Mutex::new(HashSet::new()));
        }
        Self { shards }
    }

    /// Returns `true` if this `(dev, ino)` has NOT been seen before (i.e. should be counted).
    #[inline]
    pub fn mark_and_check(&self, dev: u64, ino: u64) -> bool {
        let idx = (ino as usize) & 63;
        let mut guard = self.shards[idx].lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((dev, ino))
    }
}

impl Default for ShardedInodes {
    fn default() -> Self {
        Self::new()
    }
}

/// Read a single directory's immediate entries using the fastest OS-native bulk call.
pub fn read_dir_fast(
    dir: &Path,
    scope: &VolumeScope,
    seen_inodes: Option<&ShardedInodes>,
) -> ScannedDirBatch {
    #[cfg(target_os = "macos")]
    {
        read_dir_macos_bulk(dir, scope, seen_inodes)
    }
    #[cfg(target_os = "windows")]
    {
        read_dir_windows_bulk(dir, scope)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        read_dir_unix_fstatat(dir, scope, seen_inodes)
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        read_dir_fallback(dir, scope)
    }
}

/// Fast parallel disk-usage measurement of a single directory subtree.
pub fn measure_dir_fast(dir: &Path) -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};

    if !dir.is_dir() {
        return 0;
    }
    let scope = VolumeScope::for_root(dir);
    let inodes = ShardedInodes::new();
    let total = AtomicU64::new(0);

    fn walk_dir<'a>(
        path: PathBuf,
        scope: &'a VolumeScope,
        inodes: &'a ShardedInodes,
        total: &'a AtomicU64,
        rayon_scope: &rayon::Scope<'a>,
    ) {
        let batch = read_dir_fast(&path, scope, Some(inodes));
        if batch.total_direct_bytes > 0 {
            total.fetch_add(batch.total_direct_bytes, Ordering::Relaxed);
        }
        for name in batch.subdirs {
            let child = path.join(name);
            rayon_scope.spawn(move |s| {
                walk_dir(child, scope, inodes, total, s);
            });
        }
    }

    rayon::scope(|s| {
        walk_dir(dir.to_path_buf(), &scope, &inodes, &total, s);
    });

    total.load(Ordering::Relaxed)
}

// ============================================================================
// macOS: getattrlistbulk(2)
// ============================================================================
#[cfg(target_os = "macos")]
mod macos_bulk {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    const ATTR_BIT_MAP_COUNT: u16 = 5;
    const ATTR_CMN_NAME: u32 = 0x0000_0001;
    const ATTR_CMN_DEVID: u32 = 0x0000_0002;
    const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
    const ATTR_CMN_FILEID: u32 = 0x0200_0000;
    const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;

    const ATTR_FILE_LINKCOUNT: u32 = 0x0000_0001;
    const ATTR_FILE_ALLOCSIZE: u32 = 0x0000_0004;
    const ATTR_FILE_DATALENGTH: u32 = 0x0000_0200;

    const VREG: u32 = 1;
    const VDIR: u32 = 2;

    const BULK_BUF_SIZE: usize = 128 * 1024;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AttrList {
        bitmapcount: u16,
        reserved: u16,
        commonattr: u32,
        volattr: u32,
        dirattr: u32,
        fileattr: u32,
        forkattr: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AttributeSet {
        commonattr: u32,
        volattr: u32,
        dirattr: u32,
        fileattr: u32,
        forkattr: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AttrReference {
        attr_dataoffset: i32,
        attr_length: u32,
    }

    unsafe extern "C" {
        fn getattrlistbulk(
            dirfd: libc::c_int,
            attrlist: *mut AttrList,
            attrbuf: *mut libc::c_void,
            bufsize: libc::size_t,
            options: u64,
        ) -> libc::c_int;
    }

    thread_local! {
        static BULK_BUF: RefCell<Vec<u8>> = RefCell::new(vec![0u8; BULK_BUF_SIZE]);
    }

    pub fn read_dir_macos_bulk(
        dir: &Path,
        scope: &VolumeScope,
        seen_inodes: Option<&ShardedInodes>,
    ) -> ScannedDirBatch {
        let mut out = ScannedDirBatch::default();

        let Ok(c_path) = CString::new(dir.as_os_str().as_bytes()) else {
            return out;
        };

        // SAFETY: `c_path` is a valid NUL-terminated path; `O_CLOEXEC` prevents fd leaks.
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return out;
        }

        let mut attrlist = AttrList {
            bitmapcount: ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: ATTR_CMN_RETURNED_ATTRS
                | ATTR_CMN_NAME
                | ATTR_CMN_DEVID
                | ATTR_CMN_OBJTYPE
                | ATTR_CMN_FILEID,
            volattr: 0,
            dirattr: 0,
            fileattr: ATTR_FILE_LINKCOUNT | ATTR_FILE_ALLOCSIZE | ATTR_FILE_DATALENGTH,
            forkattr: 0,
        };

        BULK_BUF.with(|cell| {
            let mut buf = cell.borrow_mut();
            loop {
                // SAFETY: `fd` is a valid open directory fd, `attrlist` and `buf` are valid.
                let count = unsafe {
                    getattrlistbulk(
                        fd,
                        &mut attrlist,
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                        0,
                    )
                };
                if count <= 0 {
                    break;
                }

                let buf_len = buf.len();
                let mut offset = 0usize;

                for _ in 0..count {
                    if offset + 4 > buf_len {
                        break;
                    }
                    // SAFETY: Bounds checked above; `read_unaligned` handles 4-byte alignment.
                    let entry_len = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr().add(offset) as *const u32)
                    } as usize;
                    if entry_len < 4 || offset + entry_len > buf_len {
                        break;
                    }

                    let rec_end = offset + entry_len;
                    let mut cur = offset + 4;

                    if cur + std::mem::size_of::<AttributeSet>() > rec_end {
                        offset = rec_end;
                        continue;
                    }
                    // SAFETY: Bounds checked against `rec_end`.
                    let returned = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const AttributeSet)
                    };
                    cur += std::mem::size_of::<AttributeSet>();

                    // Canonical bit order for commonattr: NAME -> DEVID -> OBJTYPE -> FILEID
                    let mut name_str: Option<String> = None;
                    if (returned.commonattr & ATTR_CMN_NAME) != 0 {
                        if cur + std::mem::size_of::<AttrReference>() > rec_end {
                            offset = rec_end;
                            continue;
                        }
                        let ref_pos = cur;
                        // SAFETY: Bounds checked.
                        let aref = unsafe {
                            std::ptr::read_unaligned(
                                buf.as_ptr().add(ref_pos) as *const AttrReference
                            )
                        };
                        cur += std::mem::size_of::<AttrReference>();
                        if aref.attr_dataoffset >= 0 && aref.attr_length > 0 {
                            let name_start = ref_pos.saturating_add(aref.attr_dataoffset as usize);
                            let name_end = name_start.saturating_add(aref.attr_length as usize);
                            if name_end <= rec_end {
                                let raw = &buf[name_start..name_end];
                                let trimmed = match raw.iter().position(|&b| b == 0) {
                                    Some(nul) => &raw[..nul],
                                    None => raw,
                                };
                                if !trimmed.is_empty() && trimmed != b"." && trimmed != b".." {
                                    name_str = Some(String::from_utf8_lossy(trimmed).into_owned());
                                }
                            }
                        }
                    }

                    let mut dev_id: u64 = 0;
                    if (returned.commonattr & ATTR_CMN_DEVID) != 0 {
                        if cur + 4 > rec_end {
                            offset = rec_end;
                            continue;
                        }
                        // SAFETY: Bounds checked.
                        let raw_dev = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const i32)
                        };
                        dev_id = raw_dev as u64;
                        cur += 4;
                    }

                    let mut obj_type: u32 = 0;
                    if (returned.commonattr & ATTR_CMN_OBJTYPE) != 0 {
                        if cur + 4 > rec_end {
                            offset = rec_end;
                            continue;
                        }
                        // SAFETY: Bounds checked.
                        obj_type = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const u32)
                        };
                        cur += 4;
                    }

                    let mut file_id: u64 = 0;
                    if (returned.commonattr & ATTR_CMN_FILEID) != 0 {
                        if cur + 8 > rec_end {
                            offset = rec_end;
                            continue;
                        }
                        // SAFETY: Bounds checked.
                        file_id = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const u64)
                        };
                        cur += 8;
                    }

                    // Canonical bit order for fileattr: LINKCOUNT (0x1) -> ALLOCSIZE (0x4) -> DATALENGTH (0x200)
                    let mut nlink: u32 = 1;
                    if (returned.fileattr & ATTR_FILE_LINKCOUNT) != 0 && cur + 4 <= rec_end {
                        // SAFETY: Bounds checked.
                        nlink = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const u32)
                        };
                        cur += 4;
                    }

                    let mut alloc_size: Option<u64> = None;
                    if (returned.fileattr & ATTR_FILE_ALLOCSIZE) != 0 && cur + 8 <= rec_end {
                        // SAFETY: Bounds checked.
                        let v = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const i64)
                        };
                        if v >= 0 {
                            alloc_size = Some(v as u64);
                        }
                        cur += 8;
                    }

                    let mut data_len: u64 = 0;
                    if (returned.fileattr & ATTR_FILE_DATALENGTH) != 0 && cur + 8 <= rec_end {
                        // SAFETY: Bounds checked.
                        let v = unsafe {
                            std::ptr::read_unaligned(buf.as_ptr().add(cur) as *const i64)
                        };
                        if v >= 0 {
                            data_len = v as u64;
                        }
                    }

                    offset = rec_end;

                    let Some(name) = name_str else {
                        continue;
                    };

                    if obj_type == VDIR {
                        if !scope.allows_dev(dev_id) || scope.should_skip_subdir(dir, &name) {
                            continue;
                        }
                        out.record_dir(name);
                    } else if obj_type == VREG {
                        if !scope.allows_dev(dev_id) {
                            continue;
                        }
                        if nlink > 1
                            && file_id != 0
                            && let Some(inodes) = seen_inodes
                            && !inodes.mark_and_check(dev_id, file_id)
                        {
                            continue;
                        }
                        // Prefer physical allocated size (handles sparse & dataless iCloud files accurately).
                        let size_bytes = alloc_size.unwrap_or(data_len);
                        out.record_file(name, size_bytes);
                    }
                }
            }
        });

        // SAFETY: `fd` was opened above.
        unsafe {
            libc::close(fd);
        }

        out
    }
}

#[cfg(target_os = "macos")]
use macos_bulk::read_dir_macos_bulk;

// ============================================================================
// Linux / Android: opendir + dir_fd-relative fstatat
// ============================================================================
#[cfg(all(unix, not(target_os = "macos")))]
fn read_dir_unix_fstatat(
    dir: &Path,
    scope: &VolumeScope,
    seen_inodes: Option<&ShardedInodes>,
) -> ScannedDirBatch {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;

    let mut out = ScannedDirBatch::default();
    let Ok(c_path) = CString::new(dir.as_os_str().as_bytes()) else {
        return out;
    };

    // SAFETY: `c_path` is a valid NUL-terminated path.
    let dir_ptr = unsafe { libc::opendir(c_path.as_ptr()) };
    if dir_ptr.is_null() {
        return out;
    }
    // SAFETY: `dir_ptr` is non-null.
    let dir_fd = unsafe { libc::dirfd(dir_ptr) };

    loop {
        // SAFETY: `dir_ptr` is a valid `DIR*` stream owned exclusively by this call.
        let dent = unsafe { libc::readdir(dir_ptr) };
        if dent.is_null() {
            break;
        }
        // SAFETY: `d_name` is a NUL-terminated C string inside `dirent`.
        let name_cstr = unsafe { CStr::from_ptr((*dent).d_name.as_ptr()) };
        let name_bytes = name_cstr.to_bytes();
        if name_bytes.is_empty() || name_bytes == b"." || name_bytes == b".." {
            continue;
        }
        let d_type = unsafe { (*dent).d_type };
        if d_type == libc::DT_LNK {
            continue;
        }

        let name = String::from_utf8_lossy(name_bytes).into_owned();
        if d_type == libc::DT_DIR && scope.should_skip_subdir(dir, &name) {
            continue;
        }

        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `dir_fd` and `name_cstr` are valid; `AT_SYMLINK_NOFOLLOW` avoids symlink traversal.
        let rc = unsafe {
            libc::fstatat(
                dir_fd,
                name_cstr.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if rc != 0 {
            continue;
        }

        let mode = st.st_mode & libc::S_IFMT;
        if mode == libc::S_IFLNK {
            continue;
        }
        let dev_id = st.st_dev as u64;
        if !scope.allows_dev(dev_id) {
            continue;
        }

        if mode == libc::S_IFDIR {
            if scope.should_skip_subdir(dir, &name) {
                continue;
            }
            out.record_dir(name);
        } else if mode == libc::S_IFREG {
            let ino = st.st_ino as u64;
            if st.st_nlink > 1
                && let Some(inodes) = seen_inodes
                && !inodes.mark_and_check(dev_id, ino)
            {
                continue;
            }
            let blocks_bytes = (st.st_blocks.max(0) as u64).saturating_mul(512);
            let logical_bytes = st.st_size.max(0) as u64;
            let size_bytes = if blocks_bytes > 0 {
                blocks_bytes
            } else {
                logical_bytes
            };
            out.record_file(name, size_bytes);
        }
    }

    // SAFETY: `dir_ptr` was opened above.
    unsafe {
        libc::closedir(dir_ptr);
    }

    out
}

// ============================================================================
// Windows: FindFirstFileExW (FindExInfoBasic + FIND_FIRST_EX_LARGE_FETCH)
// ============================================================================
#[cfg(target_os = "windows")]
mod win_bulk {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    const INVALID_HANDLE_VALUE: isize = -1;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const FIND_EX_INFO_BASIC: i32 = 1;
    const FIND_EX_SEARCH_NAME_MATCH: i32 = 0;
    const FIND_FIRST_EX_LARGE_FETCH: u32 = 2;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct Win32FindDataW {
        file_attributes: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        file_size_high: u32,
        file_size_low: u32,
        reserved0: u32,
        reserved1: u32,
        file_name: [u16; 260],
        alternate_file_name: [u16; 14],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FindFirstFileExW(
            file_name: *const u16,
            info_level_id: i32,
            find_file_data: *mut Win32FindDataW,
            search_op: i32,
            search_filter: *const std::ffi::c_void,
            additional_flags: u32,
        ) -> isize;
        fn FindNextFileW(find_file: isize, find_file_data: *mut Win32FindDataW) -> i32;
        fn FindClose(find_file: isize) -> i32;
    }

    pub fn read_dir_windows_bulk(dir: &Path, _scope: &VolumeScope) -> ScannedDirBatch {
        let mut out = ScannedDirBatch::default();

        let mut wide: Vec<u16> = OsStr::new(dir).encode_wide().collect();
        if !wide.ends_with(&[b'\\' as u16]) && !wide.ends_with(&[b'/' as u16]) {
            wide.push(b'\\' as u16);
        }
        wide.push(b'*' as u16);
        wide.push(0);

        let mut data: Win32FindDataW = unsafe { std::mem::zeroed() };
        let handle = unsafe {
            FindFirstFileExW(
                wide.as_ptr(),
                FIND_EX_INFO_BASIC,
                &mut data,
                FIND_EX_SEARCH_NAME_MATCH,
                std::ptr::null(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return out;
        }

        loop {
            let len = data
                .file_name
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.file_name.len());
            let name_slice = &data.file_name[..len];
            let is_dots = (len == 1 && name_slice[0] == b'.' as u16)
                || (len == 2 && name_slice[0] == b'.' as u16 && name_slice[1] == b'.' as u16);

            if !is_dots && (data.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
                let name = std::ffi::OsString::from_wide(name_slice)
                    .to_string_lossy()
                    .into_owned();
                if (data.file_attributes & FILE_ATTRIBUTE_DIRECTORY) != 0 {
                    out.record_dir(name);
                } else {
                    let size = ((data.file_size_high as u64) << 32) | (data.file_size_low as u64);
                    out.record_file(name, size);
                }
            }

            if unsafe { FindNextFileW(handle, &mut data) } == 0 {
                break;
            }
        }

        unsafe {
            FindClose(handle);
        }
        out
    }
}

#[cfg(target_os = "windows")]
use win_bulk::read_dir_windows_bulk;

#[cfg(not(any(unix, target_os = "windows")))]
fn read_dir_fallback(dir: &Path, scope: &VolumeScope) -> ScannedDirBatch {
    let mut out = ScannedDirBatch::default();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if ft.is_dir() {
            if !scope.should_skip_subdir(dir, &name) {
                out.record_dir(name);
            }
        } else if ft.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.record_file(name, size);
        }
    }
    out
}
