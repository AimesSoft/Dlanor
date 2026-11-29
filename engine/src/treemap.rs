use crate::format::{format_bytes, format_share};
use dlanor_protocol::dlanor::{TileTone, TreemapTile};
use std::collections::HashSet;

pub const DESKTOP_WIDTH: f64 = 640.0;
pub const DESKTOP_HEIGHT: f64 = 560.0;
pub const COMPACT_WIDTH: f64 = 360.0;
pub const COMPACT_HEIGHT: f64 = 360.0;

const TILE_GAP: f64 = 5.0;
const MAX_VISIBLE_ITEMS: usize = 24;
const MIN_SHARE_THRESHOLD: f64 = 0.012;

#[derive(Clone, Debug)]
pub struct TreemapInput {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub is_rust_target: bool,
    pub is_dev_artifact: bool,
    pub tone: TileTone,
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Debug)]
struct LayoutNode {
    input: TreemapInput,
    is_aggregate: bool,
    area: f64,
}

/// Build a single-level DaisyDisk-style squarified treemap layout.
pub fn layout_treemap(
    items: &[TreemapInput],
    total_bytes: u64,
    width: f64,
    height: f64,
    collector_paths: &HashSet<String>,
) -> Vec<TreemapTile> {
    if items.is_empty() || total_bytes == 0 || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }

    let mut sorted: Vec<TreemapInput> = items.iter().filter(|i| i.size_bytes > 0).cloned().collect();
    sorted.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.name.cmp(&b.name)));
    if sorted.is_empty() {
        return Vec::new();
    }

    let mut primary = Vec::new();
    let mut tail_items = Vec::new();

    for (idx, item) in sorted.into_iter().enumerate() {
        let share = item.size_bytes as f64 / total_bytes as f64;
        if idx < MAX_VISIBLE_ITEMS && (idx == 0 || share >= MIN_SHARE_THRESHOLD) {
            primary.push(item);
        } else {
            tail_items.push(item);
        }
    }

    if tail_items.len() == 1 && primary.len() < MAX_VISIBLE_ITEMS {
        primary.extend(tail_items.drain(..));
    }

    let tail_count = tail_items.len();
    let tail_bytes: u64 = tail_items.iter().map(|i| i.size_bytes).sum();

    let total_area = width * height;
    let displayed_sum: u64 = primary
        .iter()
        .map(|i| i.size_bytes)
        .sum::<u64>()
        .saturating_add(tail_bytes);
    if displayed_sum == 0 {
        return Vec::new();
    }

    let mut nodes: Vec<LayoutNode> = primary
        .into_iter()
        .map(|input| {
            let area = (input.size_bytes as f64 / displayed_sum as f64) * total_area;
            LayoutNode {
                input,
                is_aggregate: false,
                area,
            }
        })
        .collect();

    if tail_bytes > 0 {
        let agg_name = format!("其余 {tail_count} 项");
        let area = (tail_bytes as f64 / displayed_sum as f64) * total_area;
        nodes.push(LayoutNode {
            input: TreemapInput {
                id: "__aggregate__".to_string(),
                name: agg_name,
                path: String::new(),
                size_bytes: tail_bytes,
                is_dir: false,
                is_rust_target: false,
                is_dev_artifact: false,
                tone: TileTone::Muted,
            },
            is_aggregate: true,
            area,
        });
    }

    let bounds = Rect {
        x: 0.0,
        y: 0.0,
        w: width,
        h: height,
    };
    let mut placed: Vec<(LayoutNode, Rect)> = Vec::with_capacity(nodes.len());
    squarify(&nodes, bounds, &mut placed);

    placed
        .into_iter()
        .filter_map(|(node, rect)| {
            let pad = TILE_GAP * 0.5;
            let x = (rect.x + pad).round();
            let y = (rect.y + pad).round();
            let w = (rect.w - TILE_GAP).max(4.0).round();
            let h = (rect.h - TILE_GAP).max(4.0).round();
            if rect.w <= 2.0 || rect.h <= 2.0 {
                return None;
            }
            let share = node.input.size_bytes as f64 / total_bytes as f64;
            let show_label = w >= 64.0 && h >= 32.0;
            let show_size = w >= 64.0 && h >= 50.0;
            let in_collector = !node.is_aggregate && collector_paths.contains(&node.input.path);

            Some(TreemapTile {
                id: node.input.id,
                name: node.input.name,
                path: node.input.path,
                size_label: format_bytes(node.input.size_bytes),
                share_label: format_share(share),
                size_bytes: node.input.size_bytes as i64,
                share,
                x,
                y,
                w,
                h,
                is_dir: node.input.is_dir,
                is_aggregate: node.is_aggregate,
                is_rust_target: node.input.is_rust_target,
                in_collector,
                tone: node.input.tone,
                show_label,
                show_size,
            })
        })
        .collect()
}

fn squarify(nodes: &[LayoutNode], bounds: Rect, out: &mut Vec<(LayoutNode, Rect)>) {
    if nodes.is_empty() || bounds.w <= 0.0 || bounds.h <= 0.0 {
        return;
    }
    if nodes.len() == 1 {
        out.push((nodes[0].clone(), bounds));
        return;
    }

    let short_side = bounds.w.min(bounds.h);
    let mut row_end = 1;
    let mut best = worst_aspect(&nodes[..1], short_side);

    while row_end < nodes.len() {
        let candidate = worst_aspect(&nodes[..=row_end], short_side);
        if candidate <= best {
            best = candidate;
            row_end += 1;
        } else {
            break;
        }
    }

    let (row, rest) = nodes.split_at(row_end);
    let row_area: f64 = row.iter().map(|n| n.area).sum();
    let horizontal = bounds.w >= bounds.h;

    if horizontal {
        let row_w = (row_area / bounds.h).min(bounds.w);
        let mut cur_y = bounds.y;
        for (i, node) in row.iter().enumerate() {
            let h = if i + 1 == row.len() {
                (bounds.y + bounds.h - cur_y).max(0.0)
            } else if row_area > 0.0 {
                bounds.h * (node.area / row_area)
            } else {
                0.0
            };
            out.push((
                node.clone(),
                Rect {
                    x: bounds.x,
                    y: cur_y,
                    w: row_w,
                    h,
                },
            ));
            cur_y += h;
        }
        let rem = Rect {
            x: bounds.x + row_w,
            y: bounds.y,
            w: (bounds.w - row_w).max(0.0),
            h: bounds.h,
        };
        squarify(rest, rem, out);
    } else {
        let row_h = (row_area / bounds.w).min(bounds.h);
        let mut cur_x = bounds.x;
        for (i, node) in row.iter().enumerate() {
            let w = if i + 1 == row.len() {
                (bounds.x + bounds.w - cur_x).max(0.0)
            } else if row_area > 0.0 {
                bounds.w * (node.area / row_area)
            } else {
                0.0
            };
            out.push((
                node.clone(),
                Rect {
                    x: cur_x,
                    y: bounds.y,
                    w,
                    h: row_h,
                },
            ));
            cur_x += w;
        }
        let rem = Rect {
            x: bounds.x,
            y: bounds.y + row_h,
            w: bounds.w,
            h: (bounds.h - row_h).max(0.0),
        };
        squarify(rest, rem, out);
    }
}

fn worst_aspect(row: &[LayoutNode], short_side: f64) -> f64 {
    if row.is_empty() || short_side <= 0.0 {
        return f64::INFINITY;
    }
    let sum: f64 = row.iter().map(|n| n.area).sum();
    if sum <= 0.0 {
        return f64::INFINITY;
    }
    let mut max_a = 0.0_f64;
    let mut min_a = f64::INFINITY;
    for node in row {
        if node.area > 0.0 {
            max_a = max_a.max(node.area);
            min_a = min_a.min(node.area);
        }
    }
    if min_a == f64::INFINITY || min_a <= 0.0 {
        return f64::INFINITY;
    }
    let s2 = sum * sum;
    let w2 = short_side * short_side;
    ((w2 * max_a) / s2).max(s2 / (w2 * min_a))
}

/// Assign a restrained, low-saturation palette tone by index and flags.
pub fn pick_tone(index: usize, is_rust_target: bool, is_dev_artifact: bool) -> TileTone {
    if is_rust_target {
        return TileTone::RustAlert;
    }
    if is_dev_artifact {
        return TileTone::DevWarn;
    }
    match index % 6 {
        0 => TileTone::Steel,
        1 => TileTone::Teal,
        2 => TileTone::Amber,
        3 => TileTone::Plum,
        4 => TileTone::Sage,
        _ => TileTone::Slate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_input(id: &str, size: u64, is_rust_target: bool) -> TreemapInput {
        TreemapInput {
            id: id.to_string(),
            name: id.to_string(),
            path: format!("/tmp/{id}"),
            size_bytes: size,
            is_dir: true,
            is_rust_target,
            is_dev_artifact: false,
            tone: pick_tone(0, is_rust_target, false),
        }
    }

    #[test]
    fn layout_conserves_total_and_stays_in_bounds_without_overlap() {
        let items = vec![
            make_input("a", 500, false),
            make_input("target", 300, true),
            make_input("c", 120, false),
            make_input("d", 80, false),
        ];
        let total = 1000;
        let collector = HashSet::new();

        for (cw, ch) in [
            (DESKTOP_WIDTH, DESKTOP_HEIGHT),
            (COMPACT_WIDTH, COMPACT_HEIGHT),
        ] {
            let tiles = layout_treemap(&items, total, cw, ch, &collector);
            assert_eq!(tiles.len(), 4);
            let sum: i64 = tiles.iter().map(|t| t.size_bytes).sum();
            assert_eq!(sum, total as i64);

            for t in &tiles {
                assert!(t.x >= 0.0 && t.y >= 0.0);
                assert!(t.w > 0.0 && t.h > 0.0);
                assert!(t.x + t.w <= cw + 1.0);
                assert!(t.y + t.h <= ch + 1.0);
            }
            for i in 0..tiles.len() {
                for j in (i + 1)..tiles.len() {
                    let a = &tiles[i];
                    let b = &tiles[j];
                    let overlap_x = a.x < b.x + b.w && a.x + a.w > b.x;
                    let overlap_y = a.y < b.y + b.h && a.y + a.h > b.y;
                    assert!(!(overlap_x && overlap_y), "tiles overlapped: {a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn aggregates_tiny_tail_items() {
        let mut items = Vec::new();
        for i in 0..6 {
            items.push(make_input(&format!("big_{i}"), 1_000_000, false));
        }
        for i in 0..10 {
            items.push(make_input(&format!("tiny_{i}"), 1_000, false));
        }
        let total: u64 = items.iter().map(|i| i.size_bytes).sum();
        let tiles = layout_treemap(&items, total, DESKTOP_WIDTH, DESKTOP_HEIGHT, &HashSet::new());
        let agg: Vec<_> = tiles.iter().filter(|t| t.is_aggregate).collect();
        assert_eq!(agg.len(), 1);
        assert_eq!(agg[0].size_bytes, 10_000);
        assert_eq!(agg[0].tone, TileTone::Muted);
    }

    #[test]
    fn aggregates_tiny_items_even_within_first_six() {
        let items = vec![
            make_input("dominant", 990_000, false),
            make_input("tiny_a", 2_500, false),
            make_input("tiny_b", 2_500, false),
            make_input("tiny_c", 2_500, false),
            make_input("tiny_d", 2_500, false),
        ];
        let total: u64 = items.iter().map(|i| i.size_bytes).sum();
        let tiles = layout_treemap(&items, total, DESKTOP_WIDTH, DESKTOP_HEIGHT, &HashSet::new());
        assert_eq!(tiles.len(), 2);
        let agg: Vec<_> = tiles.iter().filter(|t| t.is_aggregate).collect();
        assert_eq!(agg.len(), 1);
        assert_eq!(agg[0].size_bytes, 10_000);
        assert_eq!(agg[0].name, "其余 4 项");
    }
}
