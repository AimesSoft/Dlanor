use crate::format::{days_since, format_age_days, format_bytes};
use crate::scanner::has_cargo_target_signature;
use dlanor_protocol::dlanor::{ArtifactKind, CleanAgeFilter, DevArtifact};
use filesize::PathExt;
use kondo_lib::{ProjectType, ScanOptions, scan};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct DetectedArtifact {
    pub id: String,
    pub project_name: String,
    pub project_path: String,
    pub artifact_path: String,
    pub kind_label: String,
    pub kind: ArtifactKind,
    pub size_bytes: u64,
    pub days_stale: i64,
    pub is_workspace: bool,
}

/// Scan `root` for Cargo `target/` directories (with strict workspace awareness
/// and signature verification) plus multi-ecosystem build artifacts via `kondo-lib`.
pub fn scan_dev_artifacts(root: &Path) -> Result<Vec<DetectedArtifact>, String> {
    if !root.exists() || !root.is_dir() {
        return Err(format!("无效扫描目录：{}", root.display()));
    }

    let now = SystemTime::now();
    let mut found: Vec<DetectedArtifact> = Vec::new();
    let mut seen_artifact_paths: HashSet<PathBuf> = HashSet::new();

    // 1. Dedicated Cargo workspace-aware scan (catches nested crates too while avoiding double-counting).
    scan_cargo_targets(root, now, &mut seen_artifact_paths, &mut found);

    // 2. Multi-ecosystem detection powered by `kondo-lib`.
    // `kondo_lib::scan` skips depth-0 roots whose directory name begins with `.`
    // (such as hidden folders or `tempfile::tempdir()` `.tmp*` roots), so step
    // into immediate non-hidden children when `root` itself is dot-prefixed.
    let options = ScanOptions {
        follow_symlinks: false,
        same_file_system: true,
    };
    let kondo_roots: Vec<PathBuf> = if root
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
    {
        fs::read_dir(root)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| !n.starts_with('.'))
            })
            .collect()
    } else {
        vec![root.to_path_buf()]
    };
    for scan_root in kondo_roots {
        for project_res in scan(&scan_root, &options) {
            let Ok(project) = project_res else {
                continue;
            };
            if matches!(project.project_type, ProjectType::Cargo) {
                // Already handled with workspace-aware verification above.
                continue;
            }
            let kind = map_kondo_kind(&project.project_type);
            let kind_label = project.type_name().to_string();
            let project_name = project
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| project.path.to_string_lossy().to_string());
            let project_path_str = project.path.to_string_lossy().to_string();
            let modified = project_last_modified(&project.path);
            let days_stale = days_since(modified, now);

            for rel_dir in project.artifact_dirs() {
                let art_path = project.path.join(rel_dir);
                if !art_path.is_dir() {
                    continue;
                }
                let canon = fs::canonicalize(&art_path).unwrap_or_else(|_| art_path.clone());
                if !seen_artifact_paths.insert(canon) {
                    continue;
                }
                let size_bytes = measure_dir_on_disk(&art_path);
                if size_bytes == 0 {
                    continue;
                }
                let art_str = art_path.to_string_lossy().to_string();
                found.push(DetectedArtifact {
                    id: art_str.clone(),
                    project_name: project_name.clone(),
                    project_path: project_path_str.clone(),
                    artifact_path: art_str,
                    kind_label: kind_label.clone(),
                    kind: kind.clone(),
                    size_bytes,
                    days_stale,
                    is_workspace: false,
                });
            }
        }
    }

    found.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.project_name.cmp(&b.project_name))
    });
    Ok(found)
}

fn scan_cargo_targets(
    root: &Path,
    now: SystemTime,
    seen_artifact_paths: &mut HashSet<PathBuf>,
    out: &mut Vec<DetectedArtifact>,
) {
    let walker = jwalk::WalkDir::new(root)
        .skip_hidden(true)
        .follow_links(false)
        .process_read_dir(|_depth, _path, _state, children| {
            children.retain(|res| {
                let Ok(entry) = res else { return false };
                if entry.file_type().is_dir() {
                    let name = entry.file_name().to_string_lossy();
                    if matches!(
                        name.as_ref(),
                        "target" | "node_modules" | ".git" | "build" | ".gradle" | "Pods"
                    ) {
                        return false;
                    }
                }
                true
            });
        });

    for entry in walker.into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.file_name().to_str() != Some("Cargo.toml") {
            continue;
        }
        let manifest_path = entry.path();
        let Some(project_dir) = manifest_path.parent() else {
            continue;
        };
        let target_dir = project_dir.join("target");
        if !target_dir.is_dir() || !has_cargo_target_signature(&target_dir) {
            continue;
        }

        let canon = fs::canonicalize(&target_dir).unwrap_or_else(|_| target_dir.clone());
        if !seen_artifact_paths.insert(canon) {
            continue;
        }

        let (pkg_name, is_workspace) = inspect_cargo_manifest(&manifest_path, project_dir);
        let size_bytes = measure_dir_on_disk(&target_dir);
        if size_bytes == 0 {
            continue;
        }

        let modified = rust_project_last_modified(project_dir);
        let days_stale = days_since(modified, now);
        let art_str = target_dir.to_string_lossy().to_string();

        out.push(DetectedArtifact {
            id: art_str.clone(),
            project_name: pkg_name,
            project_path: project_dir.to_string_lossy().to_string(),
            artifact_path: art_str,
            kind_label: if is_workspace {
                "Rust 工作区".to_string()
            } else {
                "Rust".to_string()
            },
            kind: ArtifactKind::Rust,
            size_bytes,
            days_stale,
            is_workspace,
        });
    }
}

fn inspect_cargo_manifest(manifest_path: &Path, project_dir: &Path) -> (String, bool) {
    let fallback = project_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "cargo-project".to_string());

    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return (fallback, false);
    };
    let Ok(parsed) = raw.parse::<toml::Value>() else {
        return (fallback, false);
    };
    let is_workspace = parsed.get("workspace").is_some();
    let name = parsed
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_string)
        .unwrap_or(fallback);
    (name, is_workspace)
}

fn rust_project_last_modified(project_dir: &Path) -> SystemTime {
    let mut latest = fs::metadata(project_dir)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);

    for rel in ["Cargo.lock", "Cargo.toml", "src"] {
        let p = project_dir.join(rel);
        if let Ok(meta) = fs::metadata(&p)
            && let Ok(m) = meta.modified()
            && m > latest
        {
            latest = m;
        }
    }
    let src_dir = project_dir.join("src");
    if src_dir.is_dir() {
        for entry in jwalk::WalkDir::new(&src_dir)
            .max_depth(3)
            .into_iter()
            .flatten()
        {
            if let Ok(meta) = entry.metadata()
                && let Ok(m) = meta.modified()
                && m > latest
            {
                latest = m;
            }
        }
    }
    latest
}

fn project_last_modified(project_dir: &Path) -> SystemTime {
    let mut latest = fs::metadata(project_dir)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);

    for entry in jwalk::WalkDir::new(project_dir)
        .max_depth(2)
        .skip_hidden(true)
        .process_read_dir(|_d, _p, _s, children| {
            children.retain(|res| {
                res.as_ref().is_ok_and(|e| {
                    let name = e.file_name().to_string_lossy();
                    !matches!(name.as_ref(), "node_modules" | "target" | "build" | ".gradle")
                })
            });
        })
        .into_iter()
        .flatten()
    {
        if let Ok(meta) = entry.metadata()
            && let Ok(m) = meta.modified()
            && m > latest
        {
            latest = m;
        }
    }
    latest
}

pub fn measure_dir_on_disk(dir: &Path) -> u64 {
    let mut total = 0u64;
    #[cfg(unix)]
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();

    for entry in jwalk::WalkDir::new(dir)
        .skip_hidden(false)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        let ft = entry.file_type();
        if !ft.is_file() || ft.is_symlink() {
            continue;
        }
        let path = entry.path();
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
        total = total.saturating_add(path.size_on_disk_fast(&meta).unwrap_or_else(|_| meta.len()));
    }
    total
}

fn map_kondo_kind(project_type: &ProjectType) -> ArtifactKind {
    match project_type {
        ProjectType::Cargo => ArtifactKind::Rust,
        ProjectType::Node | ProjectType::Turborepo => ArtifactKind::Node,
        ProjectType::Gradle => ArtifactKind::Gradle,
        ProjectType::Swift | ProjectType::Cocoapods => ArtifactKind::Xcode,
        ProjectType::Python | ProjectType::Jupyter | ProjectType::Pixi => ArtifactKind::Python,
        _ => ArtifactKind::Other,
    }
}

pub fn filter_and_project(
    all: &[DetectedArtifact],
    kind_filter: ArtifactKind,
    age_filter: CleanAgeFilter,
    selected_ids: &HashSet<String>,
    collector_paths: &HashSet<String>,
) -> (Vec<DevArtifact>, u64, usize, u64, usize, u64) {
    let min_days = match age_filter {
        CleanAgeFilter::All => 0,
        CleanAgeFilter::Days7 => 7,
        CleanAgeFilter::Days30 => 30,
        CleanAgeFilter::Days90 => 90,
    };

    let mut visible = Vec::new();
    let mut total_bytes = 0u64;
    let mut rust_count = 0usize;
    let mut rust_bytes = 0u64;
    let mut selected_count = 0usize;
    let mut selected_bytes = 0u64;

    for item in all {
        if kind_filter != ArtifactKind::All && item.kind != kind_filter {
            continue;
        }
        if item.days_stale < min_days {
            continue;
        }
        total_bytes = total_bytes.saturating_add(item.size_bytes);
        if item.kind == ArtifactKind::Rust {
            rust_count += 1;
            rust_bytes = rust_bytes.saturating_add(item.size_bytes);
        }
        let selected = selected_ids.contains(&item.id);
        if selected {
            selected_count += 1;
            selected_bytes = selected_bytes.saturating_add(item.size_bytes);
        }
        visible.push(DevArtifact {
            id: item.id.clone(),
            project_name: item.project_name.clone(),
            project_path: item.project_path.clone(),
            artifact_path: item.artifact_path.clone(),
            kind_label: item.kind_label.clone(),
            size_label: format_bytes(item.size_bytes),
            age_label: format_age_days(item.days_stale),
            kind: item.kind.clone(),
            size_bytes: item.size_bytes as i64,
            days_stale: item.days_stale,
            is_workspace: item.is_workspace,
            selected,
            in_collector: collector_paths.contains(&item.artifact_path),
        });
    }

    (
        visible,
        total_bytes,
        rust_count,
        rust_bytes,
        selected_count,
        selected_bytes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_file(path: &Path, content: &[u8]) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(content).unwrap();
    }

    #[test]
    fn detects_rust_workspace_without_double_count_and_filters() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // Workspace with member sharing root target/
        let ws = root.join("demo_ws");
        write_file(
            &ws.join("Cargo.toml"),
            b"[workspace]\nmembers = [\"crates/a\"]\n",
        );
        write_file(
            &ws.join("crates/a/Cargo.toml"),
            b"[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
        );
        write_file(&ws.join("target/CACHEDIR.TAG"), b"Signature: 8a477f597d28d172789f06886806bc55");
        write_file(&ws.join("target/debug/liba.rlib"), &[1u8; 4096]);

        // Fake target without Cargo.toml
        write_file(&root.join("plain/target/CACHEDIR.TAG"), b"fake");
        write_file(&root.join("plain/target/blob.bin"), &[2u8; 4096]);

        // Node project
        let web = root.join("web_app");
        write_file(&web.join("package.json"), b"{\"name\":\"web\"}");
        write_file(&web.join("node_modules/pkg/index.js"), &[3u8; 4096]);

        let artifacts = scan_dev_artifacts(root).unwrap();
        let rust_items: Vec<_> = artifacts
            .iter()
            .filter(|a| a.kind == ArtifactKind::Rust)
            .collect();
        let node_items: Vec<_> = artifacts
            .iter()
            .filter(|a| a.kind == ArtifactKind::Node)
            .collect();

        assert_eq!(rust_items.len(), 1);
        assert!(rust_items[0].is_workspace);
        assert_eq!(node_items.len(), 1);

        let (only_rust, _, r_cnt, _, _, _) = filter_and_project(
            &artifacts,
            ArtifactKind::Rust,
            CleanAgeFilter::All,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(only_rust.len(), 1);
        assert_eq!(r_cnt, 1);

        let (stale_90, _, _, _, _, _) = filter_and_project(
            &artifacts,
            ArtifactKind::All,
            CleanAgeFilter::Days90,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert!(stale_90.is_empty());
    }
}
