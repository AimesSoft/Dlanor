use crate::format::{format_bytes, format_share};
use crate::scanner::{NodeId, ScanTree, display_name};
use crate::treemap::pick_tone;
use dlanor_protocol::dlanor::TileTone;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const MAX_RING1_ITEMS: usize = 12;
const MIN_RING1_SHARE: f64 = 0.01;
const MIN_SUBTREE_SHARE: f64 = 0.02;

#[derive(Clone, Copy)]
struct ShadeTriplet {
    r1: &'static str,
    r2: &'static str,
    r3: &'static str,
}

const PALETTE_LIGHT: [ShadeTriplet; 6] = [
    ShadeTriplet { r1: "#4F6F88", r2: "#6F8EA6", r3: "#95AFC2" },
    ShadeTriplet { r1: "#4E6E54", r2: "#709176", r3: "#96B29B" },
    ShadeTriplet { r1: "#8C6736", r2: "#AC8754", r3: "#C7A87C" },
    ShadeTriplet { r1: "#6D5E85", r2: "#8B7CA3", r3: "#ADA1C0" },
    ShadeTriplet { r1: "#925849", r2: "#B07667", r3: "#CA9B8E" },
    ShadeTriplet { r1: "#646870", r2: "#82868F", r3: "#A5A9B1" },
];

const PALETTE_DARK: [ShadeTriplet; 6] = [
    ShadeTriplet { r1: "#486880", r2: "#61829B", r3: "#7E9CB4" },
    ShadeTriplet { r1: "#47674D", r2: "#5F8166", r3: "#7C9B82" },
    ShadeTriplet { r1: "#825F30", r2: "#9C7848", r3: "#B49467" },
    ShadeTriplet { r1: "#64567B", r2: "#7E6F96", r3: "#9A8CB0" },
    ShadeTriplet { r1: "#885042", r2: "#A26859", r3: "#BA8678" },
    ShadeTriplet { r1: "#585C64", r2: "#71767F", r3: "#8D929C" },
];

const MUTED_LIGHT: ShadeTriplet = ShadeTriplet { r1: "#9599A3", r2: "#A9ADB6", r3: "#BFC3CB" };
const MUTED_DARK: ShadeTriplet = ShadeTriplet { r1: "#51555E", r2: "#636770", r3: "#777B84" };
const RUST_LIGHT: ShadeTriplet = ShadeTriplet { r1: "#D1384B", r2: "#D1384B", r3: "#DF6271" };
const RUST_DARK: ShadeTriplet = ShadeTriplet { r1: "#D1384B", r2: "#D1384B", r3: "#DF6271" };
const DEV_LIGHT: ShadeTriplet = ShadeTriplet { r1: "#A8633C", r2: "#C27D56", r3: "#D49B7A" };
const DEV_DARK: ShadeTriplet = ShadeTriplet { r1: "#965432", r2: "#B06D49", r3: "#C78B6A" };

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbitalArc {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_label: String,
    pub share_label: String,
    pub depth: u8,
    pub start_deg: f64,
    pub end_deg: f64,
    pub color_light: String,
    pub color_dark: String,
    pub is_dir: bool,
    pub is_rust_target: bool,
    pub in_collector: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub size_label: String,
    pub share: f64,
    pub share_label: String,
    pub color_light: String,
    pub color_dark: String,
    pub tile_light: String,
    pub tile_dark: String,
    pub is_dir: bool,
    pub is_rust_target: bool,
    pub is_aggregate: bool,
    pub in_collector: bool,
}

#[derive(Clone, Debug)]
struct RawChild {
    name: String,
    path: Option<PathBuf>,
    node_id: Option<NodeId>,
    size_bytes: u64,
    is_dir: bool,
    is_rust_target: bool,
    is_dev_artifact: bool,
    is_aggregate: bool,
}

pub fn build_orbital_arcs(
    tree: &ScanTree,
    current: &Path,
    collector_paths: &HashSet<String>,
) -> Vec<OrbitalArc> {
    let dir_id = tree.find_path(current).unwrap_or(0);
    let Some(root_node) = tree.node(dir_id) else {
        return Vec::new();
    };
    if root_node.total_bytes == 0 {
        return Vec::new();
    }

    let ring1_raw = collect_sorted_children(tree, dir_id);
    if ring1_raw.is_empty() {
        return Vec::new();
    }

    let grouped1 = group_ring_items(ring1_raw, root_node.total_bytes, MAX_RING1_ITEMS, MIN_RING1_SHARE);
    let alloc1 = allocate_angles(&grouped1, 0.0, 360.0);

    let mut out = Vec::new();
    let mut palette_idx = 0usize;

    for (raw1, s1, e1) in alloc1 {
        let cur_palette_idx = palette_idx;
        if !raw1.is_rust_target && !raw1.is_dev_artifact && !raw1.is_aggregate {
            palette_idx += 1;
        }
        let (c1_light, c1_dark) = pick_colors(
            cur_palette_idx,
            1,
            raw1.is_rust_target,
            raw1.is_dev_artifact,
            raw1.is_aggregate,
        );
        let path_str1 = raw1
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let share1 = raw1.size_bytes as f64 / root_node.total_bytes as f64;
        let id1 = if path_str1.is_empty() {
            format!("agg_1_{}", raw1.name)
        } else {
            path_str1.clone()
        };

        out.push(OrbitalArc {
            id: id1,
            name: raw1.name.clone(),
            path: path_str1.clone(),
            size_label: format_bytes(raw1.size_bytes),
            share_label: format_share(share1),
            depth: 1,
            start_deg: s1,
            end_deg: e1,
            color_light: c1_light.to_string(),
            color_dark: c1_dark.to_string(),
            is_dir: raw1.is_dir,
            is_rust_target: raw1.is_rust_target,
            in_collector: !path_str1.is_empty() && collector_paths.contains(&path_str1),
        });

        let span1 = e1 - s1;
        let Some(child_id1) = raw1.node_id else {
            continue;
        };
        if !raw1.is_dir || span1 < 5.0 || raw1.size_bytes == 0 {
            continue;
        }

        let ring2_raw = collect_sorted_children(tree, child_id1);
        if ring2_raw.is_empty() {
            continue;
        }
        let grouped2 = group_ring_items(ring2_raw, raw1.size_bytes, 8, MIN_SUBTREE_SHARE);
        let alloc2 = allocate_angles(&grouped2, s1, e1);

        for (raw2, s2, e2) in alloc2 {
            let (c2_light, c2_dark) = pick_colors(
                cur_palette_idx,
                2,
                raw2.is_rust_target,
                raw2.is_dev_artifact,
                raw2.is_aggregate,
            );
            let path_str2 = raw2
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let share2 = raw2.size_bytes as f64 / root_node.total_bytes as f64;
            let id2 = if path_str2.is_empty() {
                format!("agg_2_{}_{}", raw1.name, raw2.name)
            } else {
                path_str2.clone()
            };

            out.push(OrbitalArc {
                id: id2,
                name: raw2.name.clone(),
                path: path_str2.clone(),
                size_label: format_bytes(raw2.size_bytes),
                share_label: format_share(share2),
                depth: 2,
                start_deg: s2,
                end_deg: e2,
                color_light: c2_light.to_string(),
                color_dark: c2_dark.to_string(),
                is_dir: raw2.is_dir,
                is_rust_target: raw2.is_rust_target,
                in_collector: !path_str2.is_empty() && collector_paths.contains(&path_str2),
            });

            let span2 = e2 - s2;
            let Some(child_id2) = raw2.node_id else {
                continue;
            };
            if !raw2.is_dir || span2 < 6.0 || raw2.size_bytes == 0 {
                continue;
            }

            let ring3_raw = collect_sorted_children(tree, child_id2);
            if ring3_raw.is_empty() {
                continue;
            }
            let grouped3 = group_ring_items(ring3_raw, raw2.size_bytes, 6, 0.04);
            let alloc3 = allocate_angles(&grouped3, s2, e2);

            for (raw3, s3, e3) in alloc3 {
                let (c3_light, c3_dark) = pick_colors(
                    cur_palette_idx,
                    3,
                    raw3.is_rust_target,
                    raw3.is_dev_artifact,
                    raw3.is_aggregate,
                );
                let path_str3 = raw3
                    .path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                let share3 = raw3.size_bytes as f64 / root_node.total_bytes as f64;
                let id3 = if path_str3.is_empty() {
                    format!("agg_3_{}_{}", raw2.name, raw3.name)
                } else {
                    path_str3.clone()
                };

                out.push(OrbitalArc {
                    id: id3,
                    name: raw3.name.clone(),
                    path: path_str3.clone(),
                    size_label: format_bytes(raw3.size_bytes),
                    share_label: format_share(share3),
                    depth: 3,
                    start_deg: s3,
                    end_deg: e3,
                    color_light: c3_light.to_string(),
                    color_dark: c3_dark.to_string(),
                    is_dir: raw3.is_dir,
                    is_rust_target: raw3.is_rust_target,
                    in_collector: !path_str3.is_empty() && collector_paths.contains(&path_str3),
                });
            }
        }
    }

    out
}

pub fn build_orbital_json(
    tree: &ScanTree,
    current: &Path,
    collector_paths: &HashSet<String>,
) -> String {
    let arcs = build_orbital_arcs(tree, current, collector_paths);
    serde_json::to_string(&arcs).unwrap_or_else(|_| "[]".to_string())
}

/// Build sorted direct-children summary JSON for bar-chart & live-treemap views.
pub fn build_stage_items_json(
    tree: &ScanTree,
    current: &Path,
    collector_paths: &HashSet<String>,
) -> String {
    let dir_id = tree.find_path(current).unwrap_or(0);
    let Some(root_node) = tree.node(dir_id) else {
        return "[]".to_string();
    };
    if root_node.total_bytes == 0 {
        return "[]".to_string();
    }

    let items = collect_sorted_children(tree, dir_id);
    let mut out = Vec::with_capacity(items.len());
    let mut palette_idx = 0usize;

    for raw in items {
        let tone = if raw.is_aggregate {
            TileTone::Muted
        } else {
            let t = pick_tone(palette_idx, raw.is_rust_target, raw.is_dev_artifact);
            if !raw.is_rust_target && !raw.is_dev_artifact {
                palette_idx += 1;
            }
            t
        };
        let (color_triplets_l, color_triplets_d) = tone_triplets(&tone);
        let (tile_light, tile_dark) = tile_surface_colors(&tone);
        let path_str = raw
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let share = raw.size_bytes as f64 / root_node.total_bytes as f64;
        let id = if path_str.is_empty() {
            format!("agg_stage_{}", raw.name)
        } else {
            path_str.clone()
        };
        out.push(StageItem {
            id,
            name: raw.name,
            path: path_str.clone(),
            size_bytes: raw.size_bytes,
            size_label: format_bytes(raw.size_bytes),
            share,
            share_label: format_share(share),
            color_light: color_triplets_l.r1.to_string(),
            color_dark: color_triplets_d.r1.to_string(),
            tile_light: tile_light.to_string(),
            tile_dark: tile_dark.to_string(),
            is_dir: raw.is_dir,
            is_rust_target: raw.is_rust_target,
            is_aggregate: raw.is_aggregate,
            in_collector: !path_str.is_empty() && collector_paths.contains(&path_str),
        });
    }

    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}

/// Collect verifiable Rust `target/` and dev build artifact folders under `current`
/// in O(k) using `tree.reclaimable_nodes` (no full-tree DFS!).
pub fn collect_reclaimable_in_subtree(
    tree: &ScanTree,
    current: &Path,
) -> Vec<(PathBuf, String, u64, bool)> {
    let start_id = tree.find_path(current).unwrap_or(0);
    let mut found = Vec::new();
    for &nid in &tree.reclaimable_nodes {
        let Some(node) = tree.node(nid) else {
            continue;
        };
        if node.total_bytes == 0 {
            continue;
        }
        if !tree.is_descendant_of(nid, start_id) {
            continue;
        }
        // Match previous behavior: don't report nested artifacts inside a reclaimable ancestor.
        if nid != start_id && tree.has_reclaimable_ancestor(nid, start_id) {
            continue;
        }
        let dir = tree.node_path(nid);
        let parent_name = dir
            .parent()
            .map(display_name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| node.name.clone());
        let label = format!("{parent_name} · {}", node.name);
        found.push((dir, label, node.total_bytes, node.is_rust_target));
    }
    found.sort_by_key(|a| std::cmp::Reverse(a.2));
    found
}

fn collect_sorted_children(tree: &ScanTree, dir_id: NodeId) -> Vec<RawChild> {
    let Some(node) = tree.node(dir_id) else {
        return Vec::new();
    };
    let dir_path = tree.node_path(dir_id);
    let mut list = Vec::with_capacity(node.child_dirs.len() + node.direct_files.len() + 1);
    for &cid in &node.child_dirs {
        if let Some(child_node) = tree.node(cid)
            && child_node.total_bytes > 0
        {
            list.push(RawChild {
                name: child_node.name.clone(),
                path: Some(dir_path.join(&child_node.name)),
                node_id: Some(cid),
                size_bytes: child_node.total_bytes,
                is_dir: true,
                is_rust_target: child_node.is_rust_target,
                is_dev_artifact: child_node.is_dev_artifact,
                is_aggregate: false,
            });
        }
    }
    for file in &node.direct_files {
        if file.size_bytes > 0 {
            list.push(RawChild {
                name: file.name.clone(),
                path: Some(dir_path.join(&file.name)),
                node_id: None,
                size_bytes: file.size_bytes,
                is_dir: false,
                is_rust_target: false,
                is_dev_artifact: false,
                is_aggregate: false,
            });
        }
    }
    if node.small_files_bytes > 0 {
        list.push(RawChild {
            name: "散落小文件".to_string(),
            path: None,
            node_id: None,
            size_bytes: node.small_files_bytes,
            is_dir: false,
            is_rust_target: false,
            is_dev_artifact: false,
            is_aggregate: true,
        });
    }
    list.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    list
}

fn group_ring_items(
    items: Vec<RawChild>,
    parent_bytes: u64,
    max_items: usize,
    min_share: f64,
) -> Vec<RawChild> {
    if items.is_empty() || parent_bytes == 0 {
        return Vec::new();
    }
    let mut primary = Vec::new();
    let mut tail = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        let share = item.size_bytes as f64 / parent_bytes as f64;
        if idx < max_items && (idx == 0 || share >= min_share) {
            primary.push(item);
        } else {
            tail.push(item);
        }
    }
    if tail.len() == 1 && primary.len() < max_items {
        primary.extend(tail);
    } else if !tail.is_empty() {
        let count = tail.len();
        let sum: u64 = tail.iter().map(|i| i.size_bytes).sum();
        if sum > 0 {
            primary.push(RawChild {
                name: format!("其余 {count} 项"),
                path: None,
                node_id: None,
                size_bytes: sum,
                is_dir: false,
                is_rust_target: false,
                is_dev_artifact: false,
                is_aggregate: true,
            });
        }
    }
    primary
}

fn allocate_angles(items: &[RawChild], start_deg: f64, end_deg: f64) -> Vec<(&RawChild, f64, f64)> {
    let total_span = end_deg - start_deg;
    if items.is_empty() || total_span <= 0.0 {
        return Vec::new();
    }
    let min_arc = (2.4_f64).min(total_span / (items.len() as f64 * 2.5));
    let total_size: u64 = items.iter().map(|i| i.size_bytes).sum();
    let reserved = min_arc * items.len() as f64;
    let distributable = (total_span - reserved).max(0.0);

    let mut out = Vec::with_capacity(items.len());
    let mut cursor = start_deg;
    for (idx, item) in items.iter().enumerate() {
        let share = if total_size > 0 {
            (item.size_bytes as f64 / total_size as f64) * distributable
        } else {
            distributable / items.len() as f64
        };
        let s = cursor;
        let e = if idx + 1 == items.len() {
            end_deg
        } else {
            cursor + min_arc + share
        };
        cursor = e;
        out.push((item, s, e));
    }
    out
}

fn tile_surface_colors(tone: &TileTone) -> (&'static str, &'static str) {
    match tone {
        TileTone::Steel => ("#DCE5EE", "#222E3B"),
        TileTone::Teal => ("#DCE7DE", "#223126"),
        TileTone::Amber => ("#EDE3D2", "#352C1F"),
        TileTone::Plum => ("#E4DFEC", "#2C2638"),
        TileTone::Sage => ("#E9DDD9", "#342420"),
        TileTone::Slate => ("#E3E5E9", "#24272D"),
        TileTone::RustAlert => ("#D1384B", "#D1384B"),
        TileTone::DevWarn => ("#EEDCD2", "#3B261C"),
        TileTone::Muted => ("#E8E9EC", "#282A30"),
    }
}

fn tone_triplets(tone: &TileTone) -> (ShadeTriplet, ShadeTriplet) {
    match tone {
        TileTone::Steel => (PALETTE_LIGHT[0], PALETTE_DARK[0]),
        TileTone::Teal => (PALETTE_LIGHT[1], PALETTE_DARK[1]),
        TileTone::Amber => (PALETTE_LIGHT[2], PALETTE_DARK[2]),
        TileTone::Plum => (PALETTE_LIGHT[3], PALETTE_DARK[3]),
        TileTone::Sage => (PALETTE_LIGHT[4], PALETTE_DARK[4]),
        TileTone::Slate => (PALETTE_LIGHT[5], PALETTE_DARK[5]),
        TileTone::RustAlert => (RUST_LIGHT, RUST_DARK),
        TileTone::DevWarn => (DEV_LIGHT, DEV_DARK),
        TileTone::Muted => (MUTED_LIGHT, MUTED_DARK),
    }
}

fn pick_colors(
    palette_idx: usize,
    depth: u8,
    is_rust_target: bool,
    is_dev_artifact: bool,
    is_aggregate: bool,
) -> (&'static str, &'static str) {
    let tone = if is_aggregate {
        TileTone::Muted
    } else {
        pick_tone(palette_idx, is_rust_target, is_dev_artifact)
    };
    let (light, dark) = tone_triplets(&tone);
    match depth {
        1 => (light.r1, dark.r1),
        2 => (light.r2, dark.r2),
        _ => (light.r3, dark.r3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::scan_local_tree;
    use std::fs;
    use std::io::Write;
    use std::sync::atomic::AtomicBool;
    use tempfile::tempdir;

    fn write_bytes(path: &Path, len: usize) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(&vec![b'a'; len]).unwrap();
    }

    #[test]
    fn builds_three_ring_orbital_json_with_crimson_rust_target() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        let proj = root.join("Bern");
        write_bytes(&proj.join("Cargo.toml"), 64);
        write_bytes(&proj.join("target/CACHEDIR.TAG"), 32);
        write_bytes(&proj.join("target/debug/deps/lib.rlib"), 40_000);
        write_bytes(&proj.join("target/release/app"), 12_000);
        write_bytes(&root.join("Assets/video.mov"), 20_000);

        let cancel = AtomicBool::new(false);
        let tree = scan_local_tree(root, &cancel).unwrap();

        let arcs = build_orbital_arcs(&tree, root, &HashSet::new());
        let ring1: Vec<_> = arcs.iter().filter(|a| a.depth == 1).collect();
        assert_eq!(ring1.len(), 2);
        assert!((ring1.first().unwrap().start_deg - 0.0).abs() < 1e-6);
        assert!((ring1.last().unwrap().end_deg - 360.0).abs() < 1e-6);

        let rust_ring2: Vec<_> = arcs
            .iter()
            .filter(|a| a.depth == 2 && a.is_rust_target)
            .collect();
        assert_eq!(rust_ring2.len(), 1);
        assert_eq!(rust_ring2[0].color_light, "#D1384B");

        let ring3: Vec<_> = arcs.iter().filter(|a| a.depth == 3).collect();
        assert!(!ring3.is_empty());

        let json = build_orbital_json(&tree, root, &HashSet::new());
        assert!(json.contains("\"startDeg\""));
        assert!(json.contains("#D1384B"));

        let reclaimable = collect_reclaimable_in_subtree(&tree, root);
        assert_eq!(reclaimable.len(), 1);
        assert!(reclaimable[0].3);
    }

    #[test]
    fn ring1_colors_match_directory_entry_tones() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();
        write_bytes(&root.join("Cargo.toml"), 64);
        write_bytes(&root.join("target/CACHEDIR.TAG"), 32);
        write_bytes(&root.join("target/bin"), 90_000);
        for (idx, name) in ["d0", "d1", "d2", "d3", "d4", "d5"].iter().enumerate() {
            write_bytes(&root.join(name).join("data.bin"), 40_000 - idx * 3_000);
        }

        let cancel = AtomicBool::new(false);
        let tree = scan_local_tree(root, &cancel).unwrap();
        let view = tree.build_view(root, &HashSet::new()).unwrap();
        let arcs = build_orbital_arcs(&tree, root, &HashSet::new());

        for entry in &view.entries {
            let arc = arcs
                .iter()
                .find(|a| a.depth == 1 && a.path == entry.path)
                .unwrap_or_else(|| panic!("missing ring 1 arc for {}", entry.name));
            let expected_light = tone_triplets(&entry.tone).0.r1;
            assert_eq!(
                arc.color_light, expected_light,
                "mismatch for {} ({:?})",
                entry.name, entry.tone
            );
        }
    }

    #[test]
    fn stage_items_json_matches_tones_and_conserves_share() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();
        write_bytes(&root.join("Cargo.toml"), 64);
        write_bytes(&root.join("target/CACHEDIR.TAG"), 32);
        write_bytes(&root.join("target/bin"), 90_000);
        write_bytes(&root.join("src/main.rs"), 30_000);
        write_bytes(&root.join("README.md"), 10_000);

        let cancel = AtomicBool::new(false);
        let tree = scan_local_tree(root, &cancel).unwrap();
        let view = tree.build_view(root, &HashSet::new()).unwrap();
        let raw_json = build_stage_items_json(&tree, root, &HashSet::new());
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&raw_json).unwrap();

        assert_eq!(parsed.len(), view.entries.len());
        let mut prev_bytes = u64::MAX;
        let mut share_sum = 0.0;
        for item in &parsed {
            let bytes = item["sizeBytes"].as_u64().unwrap();
            assert!(bytes <= prev_bytes);
            prev_bytes = bytes;
            share_sum += item["share"].as_f64().unwrap();
        }
        assert!((share_sum - 1.0).abs() < 1e-6);

        let target_item = parsed.iter().find(|v| v["name"] == "target").unwrap();
        assert_eq!(target_item["isRustTarget"], true);
        assert_eq!(target_item["colorLight"], "#D1384B");
        assert_eq!(target_item["tileLight"], "#D1384B");

        for entry in &view.entries {
            let item = parsed
                .iter()
                .find(|v| v["path"] == entry.path)
                .unwrap_or_else(|| panic!("missing stage item for {}", entry.name));
            assert_eq!(
                item["colorLight"].as_str().unwrap(),
                tone_triplets(&entry.tone).0.r1
            );
        }
    }
}
