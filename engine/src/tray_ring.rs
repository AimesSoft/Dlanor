//! Antialiased disk-usage ring PNG renderer and persistent tray settings
//! for Dlanor's status bar / system tray monitor.

use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::path::PathBuf;

/// Visual geometry style of the taskbar / menu bar disk ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RingStyle {
    /// Clean thin circular ring.
    Minimal,
    /// High-legibility medium-bold circular ring.
    Bold,
    /// 270-degree open-bottom orbital gauge arc.
    Gauge,
}

/// Color mode of the taskbar / menu bar disk ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RingColorMode {
    /// Monochrome template icon that follows the system bar, switching to
    /// crimson alert color automatically when usage reaches the warn threshold.
    Adaptive,
    /// Always colored by usage severity (emerald / amber / crimson).
    Semantic,
    /// Always colored in Dlanor's signature crimson accent.
    Accent,
}

/// Optional compact text displayed next to the ring on platforms that support
/// it (macOS menu bar) and appended to the tooltip elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayTitleMode {
    IconOnly,
    FreeSpace,
    UsedPercent,
}

/// Persistent user preferences for the tray ring and background monitor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TraySettings {
    pub enabled: bool,
    /// Target volume id (mount point). Empty means automatically track the
    /// primary / system volume.
    pub volume_id: String,
    pub ring_style: RingStyle,
    pub color_mode: RingColorMode,
    /// Usage percentage (60..=98) at which warning state triggers.
    pub warn_threshold: i64,
    pub title_mode: TrayTitleMode,
}

impl Default for TraySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume_id: String::new(),
            ring_style: RingStyle::Bold,
            color_mode: RingColorMode::Adaptive,
            warn_threshold: 85,
            title_mode: TrayTitleMode::IconOnly,
        }
    }
}

impl TraySettings {
    pub fn clamped(mut self) -> Self {
        self.warn_threshold = self.warn_threshold.clamp(60, 98);
        self
    }

    pub fn load() -> Self {
        let Some(path) = settings_file_path() else {
            return Self::default();
        };
        let raw = std::fs::read_to_string(&path).or_else(|_| {
            legacy_settings_file_path()
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
                .and_then(std::fs::read_to_string)
        });
        let Ok(raw) = raw else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .map(Self::clamped)
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = settings_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.clone().clamped()) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn settings_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("com.aimessoft.dlanor")
                .join("settings.json"),
        )
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(base).join("Dlanor").join("settings.json"))
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("dlanor").join("settings.json"));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("dlanor")
                .join("settings.json"),
        )
    }
}

fn legacy_settings_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("com.mcdfsteve.dlanor")
                .join("settings.json"),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Whether the rendered tray icon should be treated as a system monochrome
/// template image (following light/dark status bar foreground).
pub fn is_template_icon(used_ratio: f64, settings: &TraySettings) -> bool {
    let pct = used_ratio.clamp(0.0, 1.0) * 100.0;
    let warning = pct >= settings.warn_threshold.clamp(60, 98) as f64;
    matches!(settings.color_mode, RingColorMode::Adaptive) && !warning
}

/// Format compact disk free space for tight status bar display (decimal SI units,
/// matching `format::format_bytes`, e.g. `365G`, `1.5T`).
pub fn format_compact_bytes(bytes: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;
    const TB: f64 = 1_000_000_000_000.0;
    let b = bytes as f64;
    if b >= TB {
        let v = b / TB;
        if v >= 10.0 {
            format!("{v:.0}T")
        } else {
            format!("{v:.1}T")
        }
    } else if b >= GB {
        let v = b / GB;
        if v >= 10.0 {
            format!("{v:.0}G")
        } else {
            format!("{v:.1}G")
        }
    } else if b >= MB {
        format!("{:.0}M", b / MB)
    } else if b >= KB {
        format!("{:.0}K", b / KB)
    } else {
        format!("{bytes}B")
    }
}

/// Render an antialiased ring PNG suitable for either a system status icon
/// (`size = 44`, `for_template` respected) or a larger in-app preview
/// (`size = 128`, `for_template = false`).
pub fn render_ring_png(
    used_ratio: f64,
    settings: &TraySettings,
    size: u32,
    for_template: bool,
) -> Vec<u8> {
    let size = size.clamp(16, 256);
    let ratio = used_ratio.clamp(0.0, 1.0);
    let pct = ratio * 100.0;
    let warn_pct = settings.warn_threshold.clamp(60, 98) as f64;
    let caution_pct = (warn_pct - 15.0).max(50.0);
    let is_warning = pct >= warn_pct;

    let (fg_rgb, track_rgb, track_alpha) = if for_template {
        // Pure monochrome alpha mask: backends tint this to white/black.
        ([0u8, 0, 0], [0u8, 0, 0], 0.28_f64)
    } else {
        let fg = match settings.color_mode {
            RingColorMode::Adaptive => {
                if is_warning {
                    [209u8, 56, 75] // Dlanor crimson alert (#D1384B)
                } else {
                    [79u8, 111, 136] // Slate-steel neutral for in-app preview
                }
            }
            RingColorMode::Semantic => {
                if is_warning {
                    [209u8, 56, 75] // Crimson alert
                } else if pct >= caution_pct {
                    [217u8, 130, 43] // Warm amber
                } else {
                    [47u8, 158, 102] // Healthy emerald
                }
            }
            RingColorMode::Accent => [209u8, 56, 75],
        };
        let track = if is_warning {
            [209u8, 56, 75]
        } else {
            [140u8, 146, 156]
        };
        (fg, track, 0.26_f64)
    };

    // Geometry in normalized [-1, 1] coordinates.
    let (radius, half_thick, start_angle, max_sweep) = match settings.ring_style {
        RingStyle::Minimal => (0.74_f64, 0.115_f64, -FRAC_PI_2, TAU),
        RingStyle::Bold => (0.71_f64, 0.195_f64, -FRAC_PI_2, TAU),
        RingStyle::Gauge => (0.73_f64, 0.165_f64, 0.75 * PI, 1.5 * PI),
    };

    // Ensure tiny non-zero usage still renders a small visible cap.
    let active_sweep = if ratio <= 0.001 {
        0.0
    } else {
        (ratio * max_sweep).max(0.06)
    };

    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let inv_size = 2.0 / (size as f64);
    const SUB: usize = 4;
    const SUB_F: f64 = SUB as f64;
    const INV_SAMPLES: f64 = 1.0 / ((SUB * SUB) as f64);

    let full_circle = (max_sweep - TAU).abs() < 1e-4;
    let is_full_fill = full_circle && active_sweep >= TAU - 1e-3;

    // Precompute rounded endcap centers.
    let start_cap = (radius * start_angle.cos(), radius * start_angle.sin());
    let track_end_angle = start_angle + max_sweep;
    let track_end_cap = (
        radius * track_end_angle.cos(),
        radius * track_end_angle.sin(),
    );
    let fill_end_angle = start_angle + active_sweep.min(max_sweep);
    let fill_end_cap = (radius * fill_end_angle.cos(), radius * fill_end_angle.sin());

    for py in 0..size {
        for px in 0..size {
            let mut sum_r = 0.0_f64;
            let mut sum_g = 0.0_f64;
            let mut sum_b = 0.0_f64;
            let mut sum_a = 0.0_f64;

            for sy in 0..SUB {
                let ny = ((py as f64) + (sy as f64 + 0.5) / SUB_F) * inv_size - 1.0;
                for sx in 0..SUB {
                    let nx = ((px as f64) + (sx as f64 + 0.5) / SUB_F) * inv_size - 1.0;

                    let dist = (nx * nx + ny * ny).sqrt();
                    let radial_ok = (dist - radius).abs() <= half_thick;
                    let rel_angle = (ny.atan2(nx) - start_angle).rem_euclid(TAU);

                    let in_track = if full_circle {
                        radial_ok
                    } else {
                        (radial_ok && rel_angle <= max_sweep)
                            || point_in_disc(nx, ny, start_cap, half_thick)
                            || point_in_disc(nx, ny, track_end_cap, half_thick)
                    };

                    let in_fill = if active_sweep <= 0.0 {
                        false
                    } else if is_full_fill {
                        radial_ok
                    } else {
                        (radial_ok && rel_angle <= active_sweep)
                            || point_in_disc(nx, ny, start_cap, half_thick)
                            || point_in_disc(nx, ny, fill_end_cap, half_thick)
                    };

                    // Optional subtle warning center dot in Bold/Minimal when at
                    // or above threshold and not a template icon.
                    let in_warn_dot =
                        is_warning && !for_template && (nx * nx + ny * ny) <= 0.16 * 0.16;

                    if in_fill || in_warn_dot {
                        sum_r += fg_rgb[0] as f64;
                        sum_g += fg_rgb[1] as f64;
                        sum_b += fg_rgb[2] as f64;
                        sum_a += 1.0;
                    } else if in_track {
                        sum_r += (track_rgb[0] as f64) * track_alpha;
                        sum_g += (track_rgb[1] as f64) * track_alpha;
                        sum_b += (track_rgb[2] as f64) * track_alpha;
                        sum_a += track_alpha;
                    }
                }
            }

            let out_a = (sum_a * INV_SAMPLES).clamp(0.0, 1.0);
            let idx = ((py * size + px) * 4) as usize;
            if out_a > 1e-4 {
                let denom = sum_a;
                rgba[idx] = (sum_r / denom).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = (sum_g / denom).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = (sum_b / denom).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    encode_rgba_png(size, size, &rgba)
}

#[inline]
fn point_in_disc(x: f64, y: f64, center: (f64, f64), r: f64) -> bool {
    let dx = x - center.0;
    let dy = y - center.1;
    dx * dx + dy * dy <= r * r
}

/// Minimal zero-dependency valid RGBA PNG encoder using uncompressed zlib/DEFLATE
/// stored blocks. At 44×44 the resulting PNG is ~8 KB and encodes in microseconds.
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_len = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_len + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0u8); // filter type 0 (None)
        let start = y * row_len;
        raw.extend_from_slice(&rgba[start..start + row_len]);
    }

    // Wrap raw scanlines in a valid zlib stream with stored DEFLATE blocks.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: no dict, check bits valid (0x7801 % 31 == 0)

    let mut offset = 0usize;
    while offset < raw.len() {
        let remain = raw.len() - offset;
        let block_len = remain.min(65535);
        let is_final = offset + block_len == raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len = block_len as u16;
        let nlen = !len;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&nlen.to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + block_len]);
        offset += block_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type: RGBA
    ihdr[10] = 0; // compression
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + byte as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_png_for_all_styles_and_modes() {
        for style in [RingStyle::Minimal, RingStyle::Bold, RingStyle::Gauge] {
            for mode in [
                RingColorMode::Adaptive,
                RingColorMode::Semantic,
                RingColorMode::Accent,
            ] {
                let settings = TraySettings {
                    ring_style: style,
                    color_mode: mode,
                    ..TraySettings::default()
                };
                let tpl = is_template_icon(0.62, &settings);
                let png = render_ring_png(0.62, &settings, 44, tpl);
                assert!(png.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));
                assert!(png.len() > 100);
            }
        }
    }

    #[test]
    fn adaptive_mode_disables_template_when_warning() {
        let settings = TraySettings {
            color_mode: RingColorMode::Adaptive,
            warn_threshold: 85,
            ..TraySettings::default()
        };
        assert!(is_template_icon(0.70, &settings));
        assert!(!is_template_icon(0.86, &settings));
    }

    #[test]
    fn compact_bytes_formats_cleanly() {
        assert_eq!(format_compact_bytes(365_000_000_000), "365G");
        assert_eq!(format_compact_bytes(1_500_000_000_000), "1.5T");
    }
}
