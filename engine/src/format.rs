use std::time::{Duration, SystemTime};

/// Format a byte count into a concise human-readable string (decimal SI units).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;
    const TB: f64 = 1_000_000_000_000.0;

    let b = bytes as f64;
    if bytes < 1_000 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

/// Format a normalized share in `[0.0, 1.0]` as a percentage label.
pub fn format_share(share: f64) -> String {
    let pct = (share * 100.0).clamp(0.0, 100.0);
    if pct == 0.0 {
        "0%".to_string()
    } else if pct < 0.1 {
        "<0.1%".to_string()
    } else if pct >= 10.0 {
        format!("{pct:.0}%")
    } else {
        format!("{pct:.1}%")
    }
}

/// Compute whole days elapsed since `modified`.
pub fn days_since(modified: SystemTime, now: SystemTime) -> i64 {
    let elapsed = now
        .duration_since(modified)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    (elapsed / 86_400) as i64
}

/// Format staleness in days as a short label.
pub fn format_age_days(days: i64) -> String {
    if days <= 0 {
        "今天".to_string()
    } else {
        format!("{days} 天前")
    }
}
