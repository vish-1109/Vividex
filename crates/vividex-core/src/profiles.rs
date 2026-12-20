//! Pure-Rust playback presets, formatting, and adaptive rules (ported from `vividex_menu.lua`).

/// Tone-mapping option presented in the UI and sent to mpv `tone-mapping`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToneMappingOption {
    pub id: &'static str,
    pub label: &'static str,
    pub osd_label: &'static str,
}

pub const TONE_MAPPING_OPTIONS: &[ToneMappingOption] = &[
    ToneMappingOption { id: "auto", label: "Off / Auto (Default colors)", osd_label: "OFF (Default Colors)" },
    ToneMappingOption { id: "mobius", label: "Mobius (Balanced)", osd_label: "MOBIUS" },
    ToneMappingOption { id: "hable", label: "Hable (Filmic contrast)", osd_label: "HABLE" },
    ToneMappingOption { id: "reinhard", label: "Reinhard (Soft roll-off)", osd_label: "REINHARD" },
    ToneMappingOption { id: "bt.2446a", label: "BT.2446a (Broadcast)", osd_label: "BT.2446A" },
    ToneMappingOption { id: "bt.2390", label: "BT.2390 (HDR reference)", osd_label: "BT.2390" },
    ToneMappingOption { id: "spline", label: "Spline (Perceptual)", osd_label: "SPLINE" },
    ToneMappingOption { id: "clip", label: "Clip (Hard peak)", osd_label: "CLIP" },
];

pub const TONE_MAPPING_CYCLE: &[&str] = &["auto", "mobius", "hable", "reinhard", "bt.2446a"];

pub fn next_tone_mapping(current: &str) -> &'static ToneMappingOption {
    let idx = TONE_MAPPING_CYCLE
        .iter()
        .position(|&c| c == current)
        .map_or(0, |i| (i + 1) % TONE_MAPPING_CYCLE.len());
    let next_id = TONE_MAPPING_CYCLE[idx];
    TONE_MAPPING_OPTIONS
        .iter()
        .find(|o| o.id == next_id)
        .unwrap_or(&TONE_MAPPING_OPTIONS[0])
}

/// Audio enhancement profile applied via mpv `@vividex_audio` filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioProfile {
    pub id: &'static str,
    pub label: &'static str,
    pub short_name: &'static str,
    pub filter: &'static str,
}

pub const AUDIO_PROFILES: &[AudioProfile] = &[
    AudioProfile {
        id: "pure",
        label: "Off (Direct)",
        short_name: "Off (Direct)",
        filter: "",
    },
    AudioProfile {
        id: "bs2b_weak",
        label: "BS2B Weak (Subtle crossfeed)",
        short_name: "BS2B Weak",
        filter: "lavfi=[aformat=channel_layouts=stereo,bs2b=fcut=700:feed=45]",
    },
    AudioProfile {
        id: "bs2b_strong",
        label: "BS2B Strong (Warm crossfeed)",
        short_name: "BS2B Strong",
        filter: "lavfi=[aformat=channel_layouts=stereo,bs2b=fcut=650:feed=120]",
    },
    AudioProfile {
        id: "realistic_surround",
        label: "Realistic Surround (Crossfeed + Stage)",
        short_name: "Realistic Surround",
        filter: "lavfi=[aformat=channel_layouts=stereo,crossfeed=strength=0.65:range=0.85:slope=0.45:level_in=0.85,extrastereo=m=1.65]",
    },
    AudioProfile {
        id: "out_of_head",
        label: "Out of Head (Spatial depth)",
        short_name: "Out of Head",
        filter: "lavfi=[aformat=channel_layouts=stereo,haas=level_in=0.85:side_gain=1.6:left_delay=8.0:right_delay=12.0,bs2b=fcut=700:feed=60]",
    },
    AudioProfile {
        id: "surround_1",
        label: "Surround 1 (Wide stage)",
        short_name: "Surround 1",
        filter: "lavfi=[aformat=channel_layouts=stereo,extrastereo=m=2.0,haas=level_in=0.85:side_gain=1.4:left_delay=4.5:right_delay=7.0,bs2b=fcut=650:feed=75]",
    },
    AudioProfile {
        id: "surround_2",
        label: "Surround 2 (Theater wide)",
        short_name: "Surround 2",
        filter: "lavfi=[aformat=channel_layouts=stereo,extrastereo=m=2.5,haas=level_in=0.8:side_gain=1.9:left_delay=11.0:right_delay=16.5]",
    },
];

pub fn next_audio_profile(current_id: &str) -> &'static AudioProfile {
    let idx = AUDIO_PROFILES
        .iter()
        .position(|p| p.id == current_id)
        .map_or(0, |i| (i + 1) % AUDIO_PROFILES.len());
    &AUDIO_PROFILES[idx]
}

pub fn find_audio_profile(id: &str) -> Option<&'static AudioProfile> {
    AUDIO_PROFILES.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastRecoveryLevel {
    pub value: f64,
    pub label: &'static str,
}

pub const CONTRAST_RECOVERY_LEVELS: &[ContrastRecoveryLevel] = &[
    ContrastRecoveryLevel { value: 0.0, label: "Off" },
    ContrastRecoveryLevel { value: 0.3, label: "0.3 (Subtle)" },
    ContrastRecoveryLevel { value: 0.5, label: "0.5 (Medium)" },
    ContrastRecoveryLevel { value: 0.8, label: "0.8 (Strong)" },
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomPreset {
    pub scale: f64,
    pub label: &'static str,
}

pub const ZOOM_PRESETS: &[ZoomPreset] = &[
    ZoomPreset { scale: 1.00, label: "100% (Original)" },
    ZoomPreset { scale: 1.10, label: "110% (Slight crop)" },
    ZoomPreset { scale: 1.20, label: "120% (Medium crop)" },
    ZoomPreset { scale: 1.344, label: "134% (2.39:1 fill)" },
    ZoomPreset { scale: 1.50, label: "150% (Close-up)" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamQualityPreset {
    pub format: &'static str,
    pub label: &'static str,
}

pub const STREAM_QUALITY_PRESETS: &[StreamQualityPreset] = &[
    StreamQualityPreset { format: "bestvideo[height<=?1080]+bestaudio/best", label: "1080p FHD" },
    StreamQualityPreset { format: "bestvideo[height<=?720]+bestaudio/best", label: "720p HD" },
    StreamQualityPreset { format: "bestvideo[height<=?1440]+bestaudio/best", label: "1440p QHD" },
    StreamQualityPreset { format: "bestvideo+bestaudio/best", label: "Max (4K / 8K)" },
    StreamQualityPreset { format: "bestvideo[height<=?480]+bestaudio/best", label: "480p SD" },
    StreamQualityPreset { format: "bestaudio/best", label: "Audio only" },
];

pub const SUB_DELAY_PRESETS: &[(f64, &str)] = &[
    (0.0, "Reset (0.0s)"),
    (-2.0, "-2.0s"),
    (-1.0, "-1.0s"),
    (-0.5, "-0.5s"),
    (-0.2, "-200ms"),
    (-0.1, "-100ms"),
    (0.1, "+100ms"),
    (0.2, "+200ms"),
    (0.5, "+0.5s"),
    (1.0, "+1.0s"),
    (2.0, "+2.0s"),
];

pub const SUB_SCALE_PRESETS: &[(f64, &str)] = &[
    (0.70, "70%"),
    (0.85, "85%"),
    (1.00, "100%"),
    (1.15, "115%"),
    (1.30, "130%"),
    (1.50, "150%"),
];

pub const SUB_POS_PRESETS: &[(i64, &str)] = &[
    (100, "Bottom"),
    (90, "Low"),
    (78, "Raised"),
    (60, "Mid"),
    (10, "Top"),
];

pub const SPEED_PRESETS: &[(f64, &str)] = &[
    (0.5, "0.5×"),
    (0.75, "0.75×"),
    (1.0, "1×"),
    (1.25, "1.25×"),
    (1.5, "1.5×"),
    (2.0, "2×"),
];

pub const AUDIO_DELAY_PRESETS: &[(f64, &str)] = &[
    (-0.5, "-500ms"),
    (-0.2, "-200ms"),
    (-0.1, "-100ms"),
    (0.0, "0ms"),
    (0.1, "+100ms"),
    (0.2, "+200ms"),
    (0.5, "+500ms"),
];

pub const ASPECT_RATIO_PRESETS: &[(&str, &str)] = &[
    ("-1", "Auto"),
    ("16:9", "16:9"),
    ("4:3", "4:3"),
    ("2.39:1", "2.39:1"),
    ("1:1", "1:1"),
];

/// Inserts `item` at the front of `list`, deduplicating and capping at `max_items`.
pub fn push_recent_file(list: &mut Vec<String>, item: String, max_items: usize) {
    let trimmed = item.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    list.retain(|e| e != &trimmed);
    list.insert(0, trimmed);
    list.truncate(max_items);
}

/// Short readable label for a recent file path or stream URL.
pub fn recent_display_label(target: &str) -> String {
    if target.contains("://") {
        target.to_string()
    } else {
        std::path::Path::new(target)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| target.to_string())
    }
}

/// Converts mpv `video-zoom` (log2 scale) to linear scale.
pub fn scale_from_zoom(zoom: f64) -> f64 {
    2.0_f64.powf(zoom)
}

/// Converts a desired linear scale (clamped `0.5..=4.0`, snapped to `1.0`) to mpv `video-zoom`.
pub fn zoom_from_scale(scale: f64) -> (f64, i64, bool) {
    let clamped = scale.clamp(0.5, 4.0);
    if (clamped - 1.0).abs() < 0.02 {
        (0.0, 100, true)
    } else {
        let pct = (clamped * 100.0 + 0.5).floor() as i64;
        (clamped.log2(), pct, false)
    }
}

/// Steps current mpv `video-zoom` by a linear scale delta (`0.0` resets to `100%`).
pub fn step_zoom(current_zoom: f64, delta_scale: f64) -> (f64, i64, bool) {
    if delta_scale == 0.0 {
        (0.0, 100, true)
    } else {
        zoom_from_scale(scale_from_zoom(current_zoom) + delta_scale)
    }
}

pub const LOOP_CUTOFF_PRESETS: &[(f64, &str)] = &[
    (0.0, "Off"),
    (120.0, "≤ 2 min"),
    (300.0, "≤ 5 min"),
];

pub const HWDEC_PRESETS: &[(&str, &str)] = &[
    ("auto-safe", "Auto-safe"),
    ("vaapi", "VA-API"),
    ("no", "Software"),
];

pub const CACHE_BYTES_PRESETS: &[(&str, &str)] = &[
    ("256M", "256 MiB"),
    ("512M", "512 MiB"),
    ("1024M", "1 GiB"),
    ("2048M", "2 GiB"),
];

pub const READAHEAD_PRESETS: &[(i64, &str)] = &[
    (30, "30 s"),
    (60, "60 s"),
    (120, "120 s"),
];

pub const SCALE_PRESETS: &[(&str, &str)] = &[
    ("bilinear", "Bilinear (Fast)"),
    ("spline36", "Spline36 (Balanced)"),
    ("ewa_lanczossharp", "Lanczos (Ultra)"),
];

pub const FBO_FORMAT_PRESETS: &[(&str, &str)] = &[
    ("auto", "Auto"),
    ("rgb10_a2", "10-bit (Fast)"),
    ("rgba16f", "16-bit float (HQ)"),
];

pub const AUDIO_CHANNEL_PRESETS: &[(&str, &str)] = &[
    ("auto-safe", "Auto (Keep 5.1/7.1)"),
    ("stereo", "Stereo"),
];

pub const DEBLOCK_PRESETS: &[(&str, &str)] = &[
    ("auto", "Auto (4K skip)"),
    ("default", "Normal"),
    ("all", "Skip all"),
];

pub const FRAMEDROP_PRESETS: &[(&str, &str)] = &[
    ("vo", "VO"),
    ("no", "Off"),
];

pub const DECODER_THREAD_PRESETS: &[(&str, &str)] = &[
    ("0", "Auto"),
    ("2", "2"),
    ("4", "4"),
    ("8", "8"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformancePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub hwdec: &'static str,
    pub scale: &'static str,
    pub cscale: &'static str,
    pub dscale: &'static str,
    pub linear_downscaling: bool,
    pub sigmoid_upscaling: bool,
    pub correct_downscaling: bool,
    pub fbo_format: &'static str,
    pub hdr_compute_peak: bool,
    pub deblock_mode: &'static str,
    pub vd_threads: &'static str,
    pub framedrop: &'static str,
    pub cache_bytes: &'static str,
    pub readahead_secs: i64,
    pub audio_channels: &'static str,
}

pub const PERFORMANCE_PRESETS: &[PerformancePreset] = &[
    PerformancePreset {
        id: "auto",
        label: "Auto",
        description: "Balanced for most PCs and laptops — uses safe GPU decoding when supported, falls back to CPU.",
        hwdec: "auto-safe",
        scale: "spline36",
        cscale: "spline36",
        dscale: "spline36",
        linear_downscaling: false,
        sigmoid_upscaling: false,
        correct_downscaling: false,
        fbo_format: "auto",
        hdr_compute_peak: false,
        deblock_mode: "default",
        vd_threads: "0",
        framedrop: "vo",
        cache_bytes: "512M",
        readahead_secs: 60,
        audio_channels: "auto-safe",
    },
    PerformancePreset {
        id: "full",
        label: "Full Performance",
        description: "Maximum visual fidelity for modern discrete GPUs — high-precision scaling, FBO, HDR peaks, 2 GiB cache.",
        hwdec: "auto-safe",
        scale: "ewa_lanczossharp",
        cscale: "spline36",
        dscale: "spline36",
        linear_downscaling: true,
        sigmoid_upscaling: true,
        correct_downscaling: true,
        fbo_format: "rgba16f",
        hdr_compute_peak: true,
        deblock_mode: "default",
        vd_threads: "0",
        framedrop: "vo",
        cache_bytes: "2048M",
        readahead_secs: 120,
        audio_channels: "auto-safe",
    },
    PerformancePreset {
        id: "intel_legacy",
        label: "Intel Legacy (CPU)",
        description: "CPU decoding with lightweight bilinear scaling and 4K deblock skip — best for older Intel iGPUs without HEVC/AV1 HW decode.",
        hwdec: "no",
        scale: "bilinear",
        cscale: "bilinear",
        dscale: "bilinear",
        linear_downscaling: false,
        sigmoid_upscaling: false,
        correct_downscaling: false,
        fbo_format: "rgb10_a2",
        hdr_compute_peak: false,
        deblock_mode: "auto",
        vd_threads: "0",
        framedrop: "vo",
        cache_bytes: "1024M",
        readahead_secs: 60,
        audio_channels: "stereo",
    },
];

pub fn find_performance_preset(id: &str) -> Option<&'static PerformancePreset> {
    PERFORMANCE_PRESETS.iter().find(|p| p.id == id)
}

/// Auto-loop short clips, reels, and songs under `cutoff_secs` (`<= 0.0` disables auto-loop).
pub fn should_auto_loop_with_cutoff(duration_secs: f64, cutoff_secs: f64) -> bool {
    cutoff_secs > 0.0 && duration_secs > 0.0 && duration_secs < cutoff_secs
}

/// Auto-loop short clips, reels, and songs under 5 minutes; longer videos end cleanly.
pub fn should_auto_loop(duration_secs: f64) -> bool {
    should_auto_loop_with_cutoff(duration_secs, 300.0)
}

/// Skip H.264/HEVC deblocking loop filter only on 4K+ media for smooth 60fps playback.
pub fn should_skip_loop_filter(width: i64, height: i64) -> bool {
    width >= 3840 || height >= 2160
}

/// Formats playback timestamp as `MM:SS` or `HH:MM:SS` matching mpv's OSC convention.
pub fn format_time(secs: f64, duration: f64) -> String {
    let clamped = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    let total = clamped.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if (duration.is_finite() && duration >= 3600.0) || h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tone_mapping_cycle_starts_at_auto() {
        assert_eq!(next_tone_mapping("auto").id, "mobius");
        assert_eq!(next_tone_mapping("bt.2446a").id, "auto");
        assert_eq!(next_tone_mapping("unknown").id, "auto");
    }

    #[test]
    fn test_audio_profile_cycle_wraps() {
        assert_eq!(AUDIO_PROFILES.len(), 7);
        assert_eq!(next_audio_profile("pure").id, "bs2b_weak");
        assert_eq!(next_audio_profile("bs2b_weak").id, "bs2b_strong");
        assert_eq!(next_audio_profile("surround_2").id, "pure");
    }

    #[test]
    fn test_push_recent_file_dedups_and_caps() {
        let mut list = vec!["a.mkv".into(), "b.mkv".into()];
        push_recent_file(&mut list, "b.mkv".into(), 3);
        assert_eq!(list, vec!["b.mkv", "a.mkv"]);
        push_recent_file(&mut list, "c.mkv".into(), 3);
        push_recent_file(&mut list, "d.mkv".into(), 3);
        assert_eq!(list, vec!["d.mkv", "c.mkv", "b.mkv"]);
        assert_eq!(recent_display_label("/home/u/Movies/Film.mkv"), "Film.mkv");
    }

    #[test]
    fn test_zoom_math_clamps_and_snaps() {
        let (z, pct, reset) = step_zoom(0.0, 0.05);
        assert!(!reset);
        assert_eq!(pct, 105);
        assert!((scale_from_zoom(z) - 1.05).abs() < 1e-6);

        let (z_reset, pct_reset, is_reset) = zoom_from_scale(1.01);
        assert!(is_reset);
        assert_eq!(z_reset, 0.0);
        assert_eq!(pct_reset, 100);

        let (_, max_pct, _) = zoom_from_scale(9.0);
        assert_eq!(max_pct, 400);
    }

    #[test]
    fn test_auto_loop_and_4k_rules() {
        assert!(should_auto_loop(10.0));
        assert!(should_auto_loop(299.9));
        assert!(!should_auto_loop(300.0));
        assert!(!should_auto_loop(0.0));
        assert!(!should_auto_loop_with_cutoff(60.0, 0.0));
        assert!(should_auto_loop_with_cutoff(90.0, 120.0));
        assert!(!should_auto_loop_with_cutoff(150.0, 120.0));

        assert!(!should_skip_loop_filter(1920, 1080));
        assert!(should_skip_loop_filter(3840, 2160));
    }

    #[test]
    fn test_format_time() {
        assert_eq!(format_time(65.9, 600.0), "01:05");
        assert_eq!(format_time(65.0, 4000.0), "00:01:05");
        assert_eq!(format_time(-3.0, 120.0), "00:00");
    }

    #[test]
    fn test_performance_presets_use_auto_threads() {
        assert_eq!(PERFORMANCE_PRESETS.len(), 3);
        for p in PERFORMANCE_PRESETS {
            assert_eq!(p.vd_threads, "0", "preset {} should default to auto threads", p.id);
        }
        let auto = find_performance_preset("auto").expect("missing auto preset");
        assert_eq!(auto.hwdec, "auto-safe");
        assert_eq!(auto.fbo_format, "auto");
        assert_eq!(auto.audio_channels, "auto-safe");

        let full = find_performance_preset("full").expect("missing full preset");
        assert_eq!(full.scale, "ewa_lanczossharp");
        assert_eq!(full.fbo_format, "rgba16f");
        assert!(full.hdr_compute_peak);

        let legacy = find_performance_preset("intel_legacy").expect("missing intel_legacy preset");
        assert_eq!(legacy.hwdec, "no");
        assert_eq!(legacy.scale, "bilinear");
        assert_eq!(legacy.fbo_format, "rgb10_a2");
        assert_eq!(legacy.audio_channels, "stereo");
    }
}
