use crate::format::format_bytes;
use dlanor_protocol::dlanor::{Shortcut, Volume};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use sysinfo::Disks;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingVolume {
    pub id: String,
    pub name: String,
    pub path: String,
    pub total_bytes: i64,
    pub used_bytes: i64,
    pub free_bytes: i64,
    pub used_label: String,
    pub total_label: String,
    pub free_label: String,
    pub used_percent_label: String,
    pub used_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingShortcut {
    pub id: String,
    pub name: String,
    pub path: String,
    pub display_path: String,
    pub icon_kind: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingDevSummary {
    pub scanned: bool,
    pub count: usize,
    pub total_bytes: u64,
    pub total_label: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingPayload {
    pub volumes: Vec<LandingVolume>,
    pub shortcuts: Vec<LandingShortcut>,
    pub dev_summary: LandingDevSummary,
}

/// Discover quick-access user directories (Home, Downloads, Projects/Documents)
/// across macOS, Windows, and localized Linux desktops.
pub fn list_shortcuts(dev_root: &Path) -> Vec<Shortcut> {
    let mut shortcuts = Vec::new();
    let mut seen_paths = HashSet::new();
    if let Some(home) = default_home_dir() {
        let mut push_shortcut = |id: &str, name: &str, p: &Path, display: String, icon_kind: &str| {
            if p.exists() && p.is_dir() {
                let s = p.to_string_lossy().to_string();
                if seen_paths.insert(s.clone()) {
                    shortcuts.push(Shortcut {
                        id: id.to_string(),
                        name: name.to_string(),
                        path: s,
                        display_path: display,
                        icon_kind: icon_kind.to_string(),
                    });
                }
            }
        };

        push_shortcut("home", "主目录", &home, "~".to_string(), "home");

        for dl in ["Downloads", "下载"] {
            let p = home.join(dl);
            if p.exists() && p.is_dir() {
                push_shortcut("downloads", "下载", &p, format!("~/{dl}"), "downloads");
                break;
            }
        }

        let mut code_pushed = false;
        for candidate in ["RustProject", "Projects", "Code", "src", "workspace", "Developer"] {
            let p = home.join(candidate);
            if p.exists() && p.is_dir() {
                push_shortcut(
                    "code",
                    "开发仓库",
                    &p,
                    format!("~/{candidate}"),
                    "code",
                );
                code_pushed = true;
                break;
            }
        }
        if !code_pushed && dev_root.exists() && dev_root.is_dir() && dev_root != home {
            let display = dev_root
                .strip_prefix(&home)
                .map(|rel| format!("~/{}", rel.display()))
                .unwrap_or_else(|_| dev_root.to_string_lossy().to_string());
            push_shortcut("code", "工作目录", dev_root, display, "code");
        }

        for doc in ["Documents", "文档"] {
            let doc_dir = home.join(doc);
            if doc_dir.exists() && doc_dir.is_dir() {
                let doc_str = doc_dir.to_string_lossy().to_string();
                if shortcuts.len() < 4 && seen_paths.insert(doc_str.clone()) {
                    shortcuts.push(Shortcut {
                        id: "documents".to_string(),
                        name: "文档".to_string(),
                        path: doc_str,
                        display_path: format!("~/{doc}"),
                        icon_kind: "folder".to_string(),
                    });
                }
                break;
            }
        }
    }
    shortcuts
}

/// Build JSON payload for the Orbital Gauge landing page using real system volumes
/// and existing user directories (never fabricating unscanned artifact sizes).
pub fn build_landing_json(
    volumes: &[Volume],
    dev_root: &Path,
    dev_scanned: bool,
    dev_count: usize,
    dev_total_bytes: u64,
) -> String {
    let landing_vols: Vec<LandingVolume> = volumes
        .iter()
        .map(|v| {
            let used = v.used_bytes.max(0) as u64;
            let total = v.total_bytes.max(0) as u64;
            let free = v.free_bytes.max(0) as u64;
            let pct = (v.used_ratio.clamp(0.0, 1.0)) * 100.0;
            LandingVolume {
                id: v.id.clone(),
                name: v.name.clone(),
                path: v.path.clone(),
                total_bytes: v.total_bytes,
                used_bytes: v.used_bytes,
                free_bytes: v.free_bytes,
                used_label: format_bytes(used),
                total_label: format_bytes(total),
                free_label: format_bytes(free),
                used_percent_label: format!("{pct:.1}%"),
                used_ratio: v.used_ratio.clamp(0.0, 1.0),
            }
        })
        .collect();

    let shortcuts: Vec<LandingShortcut> = list_shortcuts(dev_root)
        .into_iter()
        .map(|s| LandingShortcut {
            id: s.id,
            name: s.name,
            path: s.path,
            display_path: s.display_path,
            icon_kind: s.icon_kind,
        })
        .collect();

    let payload = LandingPayload {
        volumes: landing_vols,
        shortcuts,
        dev_summary: LandingDevSummary {
            scanned: dev_scanned,
            count: dev_count,
            total_bytes: if dev_scanned { dev_total_bytes } else { 0 },
            total_label: if dev_scanned {
                format_bytes(dev_total_bytes)
            } else {
                String::new()
            },
        },
    };

    serde_json::to_string(&payload).unwrap_or_else(|_| {
        r#"{"volumes":[],"shortcuts":[],"devSummary":{"scanned":false,"count":0,"totalBytes":0,"totalLabel":""}}"#.to_string()
    })
}

/// List user-facing storage volumes, filtering out virtual/system mounts.
pub fn list_volumes() -> Vec<Volume> {
    let mut seen_paths = HashSet::new();
    let mut volumes = Vec::new();

    if let Ok(disks) = Disks::new_with_refreshed_list() {
        for disk in disks.iter() {
            let mount = disk.mount_point();
            let mount_str = mount.to_string_lossy().to_string();
            if should_skip_mount(&mount_str, &disk.file_system().to_string_lossy()) {
                continue;
            }
            if !seen_paths.insert(mount_str.clone()) {
                continue;
            }

            let total = disk.total_space();
            if total == 0 {
                continue;
            }
            let free = disk.available_space().min(total);
            let used = total.saturating_sub(free);
            let used_ratio = (used as f64 / total as f64).clamp(0.0, 1.0);

            let raw_name = disk.name().to_string_lossy().trim().to_string();
            let name = if raw_name.is_empty() {
                if mount_str == "/" {
                    "系统卷".to_string()
                } else {
                    mount_str.clone()
                }
            } else {
                raw_name
            };

            let summary = format!(
                "已用 {} / {} · 可用 {}",
                format_bytes(used),
                format_bytes(total),
                format_bytes(free)
            );

            volumes.push(Volume {
                id: mount_str.clone(),
                name,
                path: mount_str,
                total_bytes: total as i64,
                used_bytes: used as i64,
                free_bytes: free as i64,
                used_ratio,
                summary,
            });
        }
    }

    #[cfg(target_os = "android")]
    {
        let internal = "/storage/emulated/0";
        if Path::new(internal).exists() && !seen_paths.contains(internal) {
            volumes.insert(
                0,
                Volume {
                    id: internal.to_string(),
                    name: "内部存储".to_string(),
                    path: internal.to_string(),
                    total_bytes: 0,
                    used_bytes: 0,
                    free_bytes: 0,
                    used_ratio: 0.0,
                    summary: internal.to_string(),
                },
            );
        }
    }

    // Also keep a quick-access user home shortcut if volumes list ended up empty.
    if volumes.is_empty()
        && let Some(home) = default_home_dir()
    {
        let path_str = home.to_string_lossy().to_string();
        volumes.push(Volume {
            id: path_str.clone(),
            name: home
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path_str.clone()),
            path: path_str.clone(),
            total_bytes: 0,
            used_bytes: 0,
            free_bytes: 0,
            used_ratio: 0.0,
            summary: path_str,
        });
    }

    volumes
}

pub fn default_home_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(std::path::PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(std::path::PathBuf::from)
    }
}

fn should_skip_mount(mount: &str, fs_name: &str) -> bool {
    let fs_lower = fs_name.to_ascii_lowercase();
    if matches!(
        fs_lower.as_str(),
        "tmpfs"
            | "devtmpfs"
            | "squashfs"
            | "overlay"
            | "proc"
            | "sysfs"
            | "devfs"
            | "autofs"
            | "cgroup"
            | "cgroup2"
    ) {
        return true;
    }

    #[cfg(target_os = "macos")]
    {
        if mount.starts_with("/System/Volumes/") {
            return true;
        }
    }

    #[cfg(target_os = "linux")]
    {
        if mount.starts_with("/snap")
            || mount.starts_with("/boot")
            || mount.starts_with("/proc")
            || mount.starts_with("/sys")
            || mount.starts_with("/dev")
            || mount.starts_with("/run")
        {
            return true;
        }
    }

    let _ = Path::new(mount);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_json_contains_real_volume_and_shortcuts() {
        let vols = vec![Volume {
            id: "/".to_string(),
            name: "Macintosh HD".to_string(),
            path: "/".to_string(),
            total_bytes: 2_000_000_000_000,
            used_bytes: 1_692_000_000_000,
            free_bytes: 308_000_000_000,
            used_ratio: 0.846,
            summary: "已用 1.69 TB / 2.00 TB · 可用 308.00 GB".to_string(),
        }];
        let json = build_landing_json(&vols, Path::new("/"), false, 0, 0);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["volumes"][0]["name"], "Macintosh HD");
        assert_eq!(v["volumes"][0]["usedPercentLabel"], "84.6%");
        assert_eq!(v["devSummary"]["scanned"], false);
        assert_eq!(v["devSummary"]["totalBytes"], 0);
        assert_eq!(v["devSummary"]["totalLabel"], "");
    }
}
