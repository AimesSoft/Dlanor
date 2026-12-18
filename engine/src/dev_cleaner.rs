use crate::fast_fs::{VolumeScope, measure_dir_fast, read_dir_fast};
use crate::format::{days_since, format_age_days, format_bytes};
use crate::scanner::has_cargo_target_signature;
use dlanor_protocol::dlanor::{ArtifactKind, CleanAgeFilter, DevArtifact};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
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

struct CandidateArtifact {
    project_name: String,
    project_dir: PathBuf,
    artifact_dir: PathBuf,
    kind_label: String,
    kind: ArtifactKind,
    is_workspace: bool,
}

/// Single-pass parallel scan for Cargo `target/` (with strict workspace awareness and
/// signature verification) and multi-ecosystem build artifacts (Node, Gradle, Xcode/Swift,
/// Python, Flutter/Dart, CMake), followed by parallel `fast_fs` size measurement.
pub fn scan_dev_artifacts(root: &Path) -> Result<Vec<DetectedArtifact>, String> {
    if !root.exists() || !root.is_dir() {
        return Err(format!("无效扫描目录：{}", root.display()));
    }

    let now = SystemTime::now();
    let scope = VolumeScope::for_root(root);
    let candidates: Mutex<Vec<CandidateArtifact>> = Mutex::new(Vec::new());

    fn discover_dir<'a>(
        dir: PathBuf,
        depth: usize,
        scope: &'a VolumeScope,
        candidates: &'a Mutex<Vec<CandidateArtifact>>,
        rayon_scope: &rayon::Scope<'a>,
    ) {
        let batch = read_dir_fast(&dir, scope, None);
        let subdir_set: HashSet<&str> = batch.subdirs.iter().map(String::as_str).collect();
        let mut local: Vec<CandidateArtifact> = Vec::new();
        let default_name = || {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| dir.to_string_lossy().into_owned())
        };

        // 1. Rust Cargo (workspace-aware + verified target signature)
        if batch.has_cargo_toml && subdir_set.contains("target") {
            let target_dir = dir.join("target");
            if has_cargo_target_signature(&target_dir) {
                let (pkg_name, is_workspace) = inspect_cargo_manifest(&dir.join("Cargo.toml"), &dir);
                local.push(CandidateArtifact {
                    project_name: pkg_name,
                    project_dir: dir.clone(),
                    artifact_dir: target_dir,
                    kind_label: if is_workspace {
                        "Rust 工作区".to_string()
                    } else {
                        "Rust".to_string()
                    },
                    kind: ArtifactKind::Rust,
                    is_workspace,
                });
            }
        }

        // 2. Node / JS / TS
        if batch.has_package_json {
            let pname = default_name();
            for rel in ["node_modules", ".next", ".nuxt", ".turbo", ".svelte-kit"] {
                if subdir_set.contains(rel) {
                    local.push(CandidateArtifact {
                        project_name: pname.clone(),
                        project_dir: dir.clone(),
                        artifact_dir: dir.join(rel),
                        kind_label: "Node".to_string(),
                        kind: ArtifactKind::Node,
                        is_workspace: false,
                    });
                }
            }
        }

        // 3. Gradle / Android / JVM
        if batch.has_gradle {
            let pname = default_name();
            for rel in ["build", ".gradle"] {
                if subdir_set.contains(rel) {
                    local.push(CandidateArtifact {
                        project_name: pname.clone(),
                        project_dir: dir.clone(),
                        artifact_dir: dir.join(rel),
                        kind_label: "Gradle".to_string(),
                        kind: ArtifactKind::Gradle,
                        is_workspace: false,
                    });
                }
            }
        }

        // 4. Swift / Xcode
        if batch.has_swift_or_xcode {
            let pname = default_name();
            for rel in [".build", "DerivedData", "Pods"] {
                if subdir_set.contains(rel) {
                    local.push(CandidateArtifact {
                        project_name: pname.clone(),
                        project_dir: dir.clone(),
                        artifact_dir: dir.join(rel),
                        kind_label: "Xcode".to_string(),
                        kind: ArtifactKind::Xcode,
                        is_workspace: false,
                    });
                }
            }
        }

        // 5. Python
        if batch.has_python_marker {
            let pname = default_name();
            for rel in [".venv", "venv", "__pycache__", ".pytest_cache", ".mypy_cache"] {
                if subdir_set.contains(rel) {
                    local.push(CandidateArtifact {
                        project_name: pname.clone(),
                        project_dir: dir.clone(),
                        artifact_dir: dir.join(rel),
                        kind_label: "Python".to_string(),
                        kind: ArtifactKind::Python,
                        is_workspace: false,
                    });
                }
            }
        }

        // 6. Flutter / Dart & CMake
        if batch.has_pubspec_yaml {
            let pname = default_name();
            for rel in ["build", ".dart_tool"] {
                if subdir_set.contains(rel) {
                    local.push(CandidateArtifact {
                        project_name: pname.clone(),
                        project_dir: dir.clone(),
                        artifact_dir: dir.join(rel),
                        kind_label: "Flutter".to_string(),
                        kind: ArtifactKind::Other,
                        is_workspace: false,
                    });
                }
            }
        } else if batch.has_cmake_lists && !batch.has_gradle && subdir_set.contains("build") {
            let build_dir = dir.join("build");
            if build_dir.join("CMakeCache.txt").is_file() {
                local.push(CandidateArtifact {
                    project_name: default_name(),
                    project_dir: dir.clone(),
                    artifact_dir: build_dir,
                    kind_label: "CMake".to_string(),
                    kind: ArtifactKind::Other,
                    is_workspace: false,
                });
            }
        }

        if !local.is_empty() {
            let mut guard = candidates.lock().unwrap_or_else(|e| e.into_inner());
            guard.extend(local);
        }

        // Prune descending into artifact / VCS / hidden directories for speed.
        let mut next_dirs = Vec::new();
        for sub in batch.subdirs {
            if depth > 0 && sub.starts_with('.') {
                continue;
            }
            if is_pruned_dev_subdir(&sub) {
                continue;
            }
            next_dirs.push(dir.join(sub));
        }

        if next_dirs.is_empty() {
            return;
        }
        let last_idx = next_dirs.len() - 1;
        for (idx, child) in next_dirs.into_iter().enumerate() {
            if idx == last_idx {
                discover_dir(child, depth + 1, scope, candidates, rayon_scope);
            } else {
                rayon_scope.spawn(move |s| {
                    discover_dir(child, depth + 1, scope, candidates, s);
                });
            }
        }
    }

    rayon::scope(|s| {
        discover_dir(root.to_path_buf(), 0, &scope, &candidates, s);
    });

    // Deduplicate by canonical path before parallel sizing.
    let raw_candidates = candidates.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut seen: HashSet<PathBuf> = HashSet::with_capacity(raw_candidates.len());
    let mut unique: Vec<CandidateArtifact> = Vec::with_capacity(raw_candidates.len());
    for cand in raw_candidates {
        let canon = fs::canonicalize(&cand.artifact_dir).unwrap_or_else(|_| cand.artifact_dir.clone());
        if seen.insert(canon) {
            unique.push(cand);
        }
    }

    // Measure every artifact directory & compute staleness in parallel across CPU cores!
    let mut found: Vec<DetectedArtifact> = unique
        .into_par_iter()
        .filter_map(|cand| {
            let size_bytes = measure_dir_fast(&cand.artifact_dir);
            if size_bytes == 0 {
                return None;
            }
            let modified = if cand.kind == ArtifactKind::Rust {
                rust_project_last_modified(&cand.project_dir)
            } else {
                project_last_modified(&cand.project_dir)
            };
            let days_stale = days_since(modified, now);
            let art_str = cand.artifact_dir.to_string_lossy().into_owned();
            Some(DetectedArtifact {
                id: art_str.clone(),
                project_name: cand.project_name,
                project_path: cand.project_dir.to_string_lossy().into_owned(),
                artifact_path: art_str,
                kind_label: cand.kind_label,
                kind: cand.kind,
                size_bytes,
                days_stale,
                is_workspace: cand.is_workspace,
            })
        })
        .collect();

    found.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.project_name.cmp(&b.project_name))
    });
    Ok(found)
}

#[inline]
fn is_pruned_dev_subdir(name: &str) -> bool {
    matches!(
        name,
        "target"
            | "node_modules"
            | ".git"
            | "build"
            | ".gradle"
            | "Pods"
            | "DerivedData"
            | ".build"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".next"
            | ".nuxt"
            | ".turbo"
            | ".dart_tool"
            | ".svelte-kit"
            | "dist"
            | "out"
            | ".Trash"
    )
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
        scan_mtime_bounded(&src_dir, 2, &mut latest);
    }
    latest
}

fn project_last_modified(project_dir: &Path) -> SystemTime {
    let mut latest = fs::metadata(project_dir)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    scan_mtime_bounded(project_dir, 2, &mut latest);
    latest
}

fn scan_mtime_bounded(dir: &Path, depth_left: usize, latest: &mut SystemTime) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten().take(128) {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || is_pruned_dev_subdir(&name_str) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if let Ok(m) = meta.modified()
                && m > *latest
            {
                *latest = m;
            }
            if depth_left > 1 && meta.is_dir() {
                scan_mtime_bounded(&entry.path(), depth_left - 1, latest);
            }
        }
    }
}

pub fn measure_dir_on_disk(dir: &Path) -> u64 {
    measure_dir_fast(dir)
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
        write_file(
            &ws.join("target/CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55",
        );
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
