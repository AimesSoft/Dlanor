use crate::volumes::default_home_dir;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DeleteReport {
    pub deleted_paths: Vec<PathBuf>,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
}

/// Validate that a path is safe to delete (Knox's Decalogue guard).
pub fn validate_delete_target(path: &Path) -> Result<PathBuf, String> {
    let raw = path.as_os_str();
    if raw.is_empty() {
        return Err("路径为空".to_string());
    }
    if !path.exists() {
        return Err(format!("路径不存在：{}", path.display()));
    }

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

    // Refuse filesystem root (`/` or `C:\`).
    if canonical.parent().is_none() {
        return Err(format!("禁止删除根目录：{}", canonical.display()));
    }

    // Refuse Windows drive roots (`C:\`, `D:\`) even if canonicalized with \\?\.
    #[cfg(windows)]
    {
        let s = canonical.to_string_lossy();
        let trimmed = s.trim_start_matches(r"\\?\");
        if trimmed.len() <= 3 && trimmed.as_bytes().get(1) == Some(&b':') {
            return Err(format!("禁止删除盘符根目录：{}", trimmed));
        }
    }

    // Refuse the user's home directory itself.
    if let Some(home) = default_home_dir() {
        let canon_home = fs::canonicalize(&home).unwrap_or(home);
        if canonical == canon_home {
            return Err("禁止删除用户主目录".to_string());
        }
    }

    // Refuse critical OS top-level directories.
    #[cfg(unix)]
    {
        const PROTECTED: &[&str] = &[
            "/System",
            "/Library",
            "/Applications",
            "/Users",
            "/bin",
            "/sbin",
            "/usr",
            "/etc",
            "/var",
            "/opt",
            "/home",
            "/root",
            "/storage",
            "/storage/emulated",
            "/storage/emulated/0",
        ];
        let s = canonical.to_string_lossy();
        if PROTECTED.iter().any(|p| *p == s) {
            return Err(format!("禁止删除系统关键目录：{}", canonical.display()));
        }
    }

    #[cfg(windows)]
    {
        let lower = canonical.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(r":\windows")
            || lower.ends_with(r":\program files")
            || lower.ends_with(r":\program files (x86)")
            || lower.ends_with(r":\users")
        {
            return Err(format!("禁止删除系统关键目录：{}", canonical.display()));
        }
    }

    Ok(canonical)
}

/// Remove a set of files/directories in parallel after safety validation.
pub fn delete_targets(items: &[(PathBuf, u64)]) -> DeleteReport {
    let results: Vec<Result<(PathBuf, u64), String>> = items
        .par_iter()
        .map(|(path, expected_bytes)| {
            let safe = validate_delete_target(path)?;
            let meta = fs::symlink_metadata(&safe)
                .map_err(|e| format!("无法读取 {}：{e}", safe.display()))?;
            if meta.is_dir() {
                clear_readonly_on_windows(&safe);
                remove_dir_all::remove_dir_all(&safe)
                    .map_err(|e| format!("删除目录失败 {}：{e}", safe.display()))?;
            } else {
                clear_file_readonly(&safe);
                fs::remove_file(&safe)
                    .map_err(|e| format!("删除文件失败 {}：{e}", safe.display()))?;
            }
            Ok((path.clone(), *expected_bytes))
        })
        .collect();

    let mut report = DeleteReport {
        deleted_paths: Vec::new(),
        freed_bytes: 0,
        errors: Vec::new(),
    };
    for res in results {
        match res {
            Ok((p, bytes)) => {
                report.deleted_paths.push(p);
                report.freed_bytes = report.freed_bytes.saturating_add(bytes);
            }
            Err(err) => report.errors.push(err),
        }
    }
    report
}

fn clear_file_readonly(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

#[cfg(windows)]
fn clear_readonly_on_windows(dir: &Path) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if let Ok(meta) = fs::symlink_metadata(&cur) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(&cur, perms);
            }
            if meta.file_type().is_symlink() {
                continue;
            }
        }
        if let Ok(entries) = fs::read_dir(&cur) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(meta) = fs::symlink_metadata(&p) {
                    let mut perms = meta.permissions();
                    if perms.readonly() {
                        perms.set_readonly(false);
                        let _ = fs::set_permissions(&p, perms);
                    }
                    if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
                        stack.push(p);
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn clear_readonly_on_windows(_dir: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn refuses_root_and_missing_paths() {
        assert!(validate_delete_target(Path::new("")).is_err());
        assert!(validate_delete_target(Path::new("/")).is_err());
        assert!(validate_delete_target(Path::new("/definitely/missing/dlanor_path")).is_err());
    }

    #[test]
    fn deletes_target_while_preserving_sources() {
        let tmp = tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let target = proj.join("target");
        let src = proj.join("src");
        fs::create_dir_all(target.join("debug")).unwrap();
        fs::create_dir_all(&src).unwrap();

        let mut cargo = fs::File::create(proj.join("Cargo.toml")).unwrap();
        cargo.write_all(b"[package]\nname = \"proj\"\n").unwrap();
        let mut main_rs = fs::File::create(src.join("main.rs")).unwrap();
        main_rs.write_all(b"fn main() {}\n").unwrap();
        let mut bin = fs::File::create(target.join("debug/out.bin")).unwrap();
        bin.write_all(&[9u8; 2048]).unwrap();

        let report = delete_targets(&[(target.clone(), 2048)]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.deleted_paths, vec![target.clone()]);
        assert_eq!(report.freed_bytes, 2048);
        assert!(!target.exists());
        assert!(proj.join("Cargo.toml").is_file());
        assert!(src.join("main.rs").is_file());
    }
}
