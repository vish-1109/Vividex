//! Native `egui` playback stats overlay and OSD toast matching Vividex's flat `#000` design.

use crate::ui::osc::TITLEBAR_H;
use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::time::{Duration, Instant};
use vividex_mpv::MpvClient;

/// Ephemeral notification banner rendered in pure-Rust `egui` instead of mpv `show-text`.
#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub shown_at: Instant,
    pub duration: Duration,
}

impl Toast {
    pub fn new(message: impl Into<String>, duration_ms: u64) -> Self {
        Self {
            message: message.into(),
            shown_at: Instant::now(),
            duration: Duration::from_millis(duration_ms),
        }
    }

    pub fn alpha(&self) -> f32 {
        let elapsed = self.shown_at.elapsed();
        if elapsed >= self.duration {
            return 0.0;
        }
        let remaining = self.duration.saturating_sub(elapsed).as_secs_f32();
        (remaining / 0.25).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Default, Clone)]
pub struct StatsData {
    // File
    pub file: String,
    pub size: Option<String>,
    pub format: Option<String>,
    pub cache: Option<String>,
    // Display
    pub vo: Option<String>,
    pub av_sync: Option<String>,
    pub dropped: String,
    pub output_res: Option<String>,
    // Video
    pub video_codec: Option<String>,
    pub fps: Option<String>,
    pub resolution: Option<String>,
    pub pixel_info: Option<String>,
    pub color_info: Option<String>,
    pub video_bitrate: Option<String>,
    // Audio
    pub audio_codec: Option<String>,
    pub ao: Option<String>,
    pub audio_device: Option<String>,
    pub ao_volume: Option<String>,
    pub audio_format: Option<String>,
    pub sample_rate: Option<String>,
    pub audio_bitrate: Option<String>,
}

impl StatsData {
    pub fn sample(client: &MpvClient) -> Self {
        let file = client
            .get_property_string("filename")
            .or_else(|| client.get_media_title())
            .unwrap_or_default();

        let size = client.get_property_i64("file-size").filter(|&b| b > 0).map(format_bytes);
        let format = client.get_property_string("file-format").filter(|s| !s.is_empty());

        let cache_bytes = client
            .get_property_i64("demuxer-cache-state/fw-bytes")
            .or_else(|| client.get_property_i64("cache-used").map(|kb| kb * 1024));
        let cache_secs = client.get_property_f64("demuxer-cache-duration");
        let cache = match (cache_bytes, cache_secs) {
            (Some(b), Some(s)) if b > 0 || s > 0.0 => Some(format!("{}  ({:.1} s)", format_bytes(b), s)),
            (None, Some(s)) if s > 0.0 => Some(format!("{:.1} s", s)),
            (Some(b), None) if b > 0 => Some(format_bytes(b)),
            _ => None,
        };

        let vo = client.get_property_string("current-vo").filter(|s| !s.is_empty());
        let av_sync = client.get_avsync().map(|v| format!("{:+.4}", v));
        let (out_drop, dec_drop) = client.get_dropped_frames();
        let dropped = format!("{} (decoder)   {} (output)", dec_drop, out_drop);

        let ow = client.get_property_i64("osd-dimensions/w").unwrap_or(0);
        let oh = client.get_property_i64("osd-dimensions/h").unwrap_or(0);
        let ml = client.get_property_i64("osd-dimensions/ml").unwrap_or(0);
        let mt = client.get_property_i64("osd-dimensions/mt").unwrap_or(0);
        let mr = client.get_property_i64("osd-dimensions/mr").unwrap_or(0);
        let mb = client.get_property_i64("osd-dimensions/mb").unwrap_or(0);
        let rw = (ow - ml - mr).max(0);
        let rh = (oh - mt - mb).max(0);
        let output_res = if rw > 0 && rh > 0 {
            Some(format!("{} x {}  [x: {}, y: {}, w: {}, h: {}]", rw, rh, ml, mt, rw, rh))
        } else {
            None
        };

        let video_codec = client.get_property_string("video-codec").filter(|s| !s.is_empty());
        let fps = client
            .get_property_f64("container-fps")
            .or_else(|| client.get_estimated_fps())
            .filter(|&f| f > 0.0)
            .map(|f| format!("{:.3} fps", f));

        let vw = client.get_property_i64("video-params/w").or_else(|| client.get_property_i64("width")).unwrap_or(0);
        let vh = client.get_property_i64("video-params/h").or_else(|| client.get_property_i64("height")).unwrap_or(0);
        let aspect = client.get_property_f64("video-params/aspect").filter(|&a| a > 0.0);
        let resolution = if vw > 0 && vh > 0 {
            match aspect {
                Some(a) => Some(format!("{} x {}  ({:.2}:1)", vw, vh, a)),
                None => Some(format!("{} x {}", vw, vh)),
            }
        } else {
            None
        };

        let mut pix_parts = Vec::new();
        if let Some(pf) = client.get_property_string("video-params/pixelformat").filter(|s| !s.is_empty()) {
            pix_parts.push(pf);
        }
        if let Some(lv) = client.get_property_string("video-params/colorlevels").filter(|s| !s.is_empty()) {
            pix_parts.push(format!("levels: {}", lv));
        }
        if let Some(cl) = client.get_property_string("video-params/chroma-location").filter(|s| !s.is_empty()) {
            pix_parts.push(format!("chroma: {}", cl));
        }
        let pixel_info = if pix_parts.is_empty() { None } else { Some(pix_parts.join("   ")) };

        let mut col_parts = Vec::new();
        if let Some(cm) = client.get_property_string("video-params/colormatrix").filter(|s| !s.is_empty()) {
            col_parts.push(format!("matrix: {}", cm));
        }
        if let Some(pr) = client.get_property_string("video-params/primaries").filter(|s| !s.is_empty()) {
            col_parts.push(format!("primaries: {}", pr));
        }
        if let Some(tr) = client.get_property_string("video-params/gamma").filter(|s| !s.is_empty()) {
            col_parts.push(format!("transfer: {}", tr));
        }
        let color_info = if col_parts.is_empty() { None } else { Some(col_parts.join("   ")) };

        let video_bitrate = client
            .get_property_f64("video-bitrate")
            .filter(|&b| b > 0.0)
            .map(format_bitrate);

        let audio_codec = client.get_property_string("audio-codec").filter(|s| !s.is_empty());
        let ao = client.get_property_string("current-ao").filter(|s| !s.is_empty());
        let audio_device = client.get_property_string("audio-device").filter(|s| !s.is_empty());
        let ao_volume = client.get_property_f64("ao-volume").map(|v| format!("{:.0}%", v));

        let ch = client.get_property_i64("audio-params/channel-count");
        let af_in = client.get_property_string("audio-params/format").filter(|s| !s.is_empty());
        let af_out = client.get_property_string("audio-out-params/format").filter(|s| !s.is_empty());
        let mut aud_parts = Vec::new();
        if let Some(c) = ch {
            aud_parts.push(format!("{} ch", c));
        }
        match (af_in, af_out) {
            (Some(i), Some(o)) if i != o => aud_parts.push(format!("{} -> {}", i, o)),
            (Some(i), _) => aud_parts.push(i),
            _ => {}
        }
        let audio_format = if aud_parts.is_empty() { None } else { Some(aud_parts.join("   ")) };

        let sample_rate = client
            .get_property_i64("audio-params/samplerate")
            .filter(|&r| r > 0)
            .map(|r| format!("{} Hz", r));
        let audio_bitrate = client
            .get_property_f64("audio-bitrate")
            .filter(|&b| b > 0.0)
            .map(format_bitrate);

        Self {
            file,
            size,
            format,
            cache,
            vo,
            av_sync,
            dropped,
            output_res,
            video_codec,
            fps,
            resolution,
            pixel_info,
            color_info,
            video_bitrate,
            audio_codec,
            ao,
            audio_device,
            ao_volume,
            audio_format,
            sample_rate,
            audio_bitrate,
        }
    }
}

pub struct StatsState {
    pub open: bool,
    pub data: StatsData,
    pub last_poll: Instant,
}

impl Default for StatsState {
    fn default() -> Self {
        Self {
            open: false,
            data: StatsData::default(),
            last_poll: Instant::now(),
        }
    }
}

impl StatsState {
    pub fn refresh(&mut self, client: &MpvClient) {
        self.data = StatsData::sample(client);
        self.last_poll = Instant::now();
    }
}

fn format_bytes(bytes: i64) -> String {
    let b = bytes.max(0) as f64;
    if b >= 1_073_741_824.0 {
        format!("{:.3} GiB", b / 1_073_741_824.0)
    } else if b >= 1_048_576.0 {
        format!("{:.2} MiB", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.1} KiB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn format_bitrate(bps: f64) -> String {
    if bps >= 1_000_000.0 {
        format!("{:.3} Mbps", bps / 1_000_000.0)
    } else {
        format!("{:.0} kbps", bps / 1_000.0)
    }
}

/// Draws the sharp, flat stats panel cleanly below the titlebar.
pub fn draw_stats(
    ui: &mut egui::Ui,
    screen: Rect,
    state: &mut StatsState,
    pointer_over_ui: &mut bool,
) {
    if !state.open {
        return;
    }

    let max_w = (screen.width() - 32.0).clamp(320.0, 560.0);
    let panel_x = screen.min.x + 16.0;
    let panel_y = screen.min.y + TITLEBAR_H + 12.0;
    let header_h = 30.0;

    // Collect rows cleanly so panel height fits its exact content with zero clipping.
    let d = &state.data;
    let mut sections: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();

    let mut file_rows = Vec::new();
    if !d.file.is_empty() {
        file_rows.push(("File", d.file.as_str()));
    }
    if let Some(s) = d.size.as_deref() {
        file_rows.push(("Size", s));
    }
    if let Some(f) = d.format.as_deref() {
        file_rows.push(("Format", f));
    }
    if let Some(c) = d.cache.as_deref() {
        file_rows.push(("Cache", c));
    }
    if !file_rows.is_empty() {
        sections.push(("FILE", file_rows));
    }

    let mut disp_rows = Vec::new();
    if let Some(v) = d.vo.as_deref() {
        disp_rows.push(("Display", v));
    }
    if let Some(a) = d.av_sync.as_deref() {
        disp_rows.push(("A-V Sync", a));
    }
    disp_rows.push(("Dropped", d.dropped.as_str()));
    if let Some(r) = d.output_res.as_deref() {
        disp_rows.push(("Output", r));
    }
    sections.push(("DISPLAY", disp_rows));

    let mut vid_rows = Vec::new();
    if let Some(c) = d.video_codec.as_deref() {
        vid_rows.push(("Codec", c));
    }
    if let Some(f) = d.fps.as_deref() {
        vid_rows.push(("Frame Rate", f));
    }
    if let Some(r) = d.resolution.as_deref() {
        vid_rows.push(("Resolution", r));
    }
    if let Some(p) = d.pixel_info.as_deref() {
        vid_rows.push(("Format", p));
    }
    if let Some(c) = d.color_info.as_deref() {
        vid_rows.push(("Color", c));
    }
    if let Some(b) = d.video_bitrate.as_deref() {
        vid_rows.push(("Bitrate", b));
    }
    if !vid_rows.is_empty() {
        sections.push(("VIDEO", vid_rows));
    }

    let mut aud_rows = Vec::new();
    if let Some(c) = d.audio_codec.as_deref() {
        aud_rows.push(("Codec", c));
    }
    if let Some(a) = d.ao.as_deref() {
        aud_rows.push(("Output", a));
    }
    if let Some(dev) = d.audio_device.as_deref() {
        aud_rows.push(("Device", dev));
    }
    if let Some(vol) = d.ao_volume.as_deref() {
        aud_rows.push(("AO Volume", vol));
    }
    if let Some(fmt) = d.audio_format.as_deref() {
        aud_rows.push(("Channels", fmt));
    }
    if let Some(sr) = d.sample_rate.as_deref() {
        aud_rows.push(("Sample Rate", sr));
    }
    if let Some(br) = d.audio_bitrate.as_deref() {
        aud_rows.push(("Bitrate", br));
    }
    if !aud_rows.is_empty() {
        sections.push(("AUDIO", aud_rows));
    }

    let row_h = 18.0;
    let sec_head_h = 18.0;
    let sec_gap = 8.0;
    let body_h: f32 = sections
        .iter()
        .map(|(_, rows)| sec_head_h + (rows.len() as f32) * row_h + sec_gap)
        .sum::<f32>()
        + 12.0;
    let panel_h = (header_h + body_h).min((screen.height() - TITLEBAR_H - 72.0).max(120.0));
    let panel_rect = Rect::from_min_size(Pos2::new(panel_x, panel_y), Vec2::new(max_w, panel_h));

    if ui.input(|i| i.pointer.hover_pos().is_some_and(|p| panel_rect.contains(p))) {
        *pointer_over_ui = true;
    }

    let painter = ui.painter();
    painter.rect_filled(panel_rect, GraphiteTheme::RADIUS_NONE, Color32::from_rgba_unmultiplied(0, 0, 0, 232));
    painter.rect_stroke(panel_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE));
    GraphiteTheme::draw_accent_stripe(
        painter,
        Rect::from_min_size(panel_rect.min, Vec2::new(panel_rect.width(), 2.0)),
    );

    // Header bar
    let header_rect = Rect::from_min_size(panel_rect.min + Vec2::new(0.0, 2.0), Vec2::new(panel_rect.width(), header_h - 2.0));
    painter.text(
        Pos2::new(header_rect.min.x + 12.0, header_rect.center().y),
        Align2::LEFT_CENTER,
        "PLAYBACK STATS",
        GraphiteTheme::display_font(10.5),
        GraphiteTheme::INK,
    );
    painter.line_segment(
        [
            Pos2::new(panel_rect.min.x, panel_rect.min.y + header_h),
            Pos2::new(panel_rect.max.x, panel_rect.min.y + header_h),
        ],
        Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
    );

    // Close button (`×`)
    let close_rect = Rect::from_center_size(
        Pos2::new(header_rect.max.x - 16.0, header_rect.center().y),
        Vec2::new(24.0, 22.0),
    );
    let close_resp = ui
        .interact(close_rect, ui.id().with("stats_close"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if close_resp.hovered() {
        ui.painter().rect_filled(close_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_ELEVATED);
    }
    let cc = close_rect.center();
    let d_x = 4.0;
    ui.painter().line_segment(
        [Pos2::new(cc.x - d_x, cc.y - d_x), Pos2::new(cc.x + d_x, cc.y + d_x)],
        Stroke::new(1.25_f32, GraphiteTheme::INK),
    );
    ui.painter().line_segment(
        [Pos2::new(cc.x + d_x, cc.y - d_x), Pos2::new(cc.x - d_x, cc.y + d_x)],
        Stroke::new(1.25_f32, GraphiteTheme::INK),
    );
    if close_resp.clicked() {
        state.open = false;
        return;
    }

    // Body content (clipped safely to panel rect)
    let body_rect = Rect::from_min_max(
        Pos2::new(panel_rect.min.x + 12.0, panel_rect.min.y + header_h + 8.0),
        Pos2::new(panel_rect.max.x - 12.0, panel_rect.max.y - 6.0),
    );
    let body_painter = ui.painter().with_clip_rect(body_rect);
    let key_col_w = 96.0;
    let val_max_w = (body_rect.width() - key_col_w).max(100.0);
    let sec_font = GraphiteTheme::display_font(9.5);
    let mono_font = FontId::monospace(11.0);
    let mut y = body_rect.min.y;

    for (title, rows) in sections {
        body_painter.text(
            Pos2::new(body_rect.min.x, y + 6.0),
            Align2::LEFT_CENTER,
            title,
            sec_font.clone(),
            GraphiteTheme::INK,
        );
        body_painter.line_segment(
            [
                Pos2::new(body_rect.min.x + 56.0, y + 6.0),
                Pos2::new(body_rect.max.x, y + 6.0),
            ],
            Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
        );
        y += sec_head_h;

        for (label, value) in rows {
            body_painter.text(
                Pos2::new(body_rect.min.x, y + row_h * 0.5),
                Align2::LEFT_CENTER,
                label,
                mono_font.clone(),
                GraphiteTheme::INK,
            );
            let truncated = truncate_to_width(&body_painter, value, &mono_font, val_max_w);
            body_painter.text(
                Pos2::new(body_rect.min.x + key_col_w, y + row_h * 0.5),
                Align2::LEFT_CENTER,
                truncated,
                mono_font.clone(),
                GraphiteTheme::INK,
            );
            y += row_h;
        }
        y += sec_gap;
    }
}

fn truncate_to_width(painter: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), GraphiteTheme::INK);
    if galley.size().x <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 4 {
        chars.pop();
        let mut s: String = chars.iter().collect();
        s.push('…');
        if painter.layout_no_wrap(s.clone(), font.clone(), GraphiteTheme::INK).size().x <= max_w {
            return s;
        }
    }
    text.to_string()
}

/// Draws the top-right ephemeral toast notification cleanly below the titlebar.
pub fn draw_toast(ui: &egui::Ui, screen: Rect, toast: &mut Option<Toast>, ctx: &egui::Context) {
    let Some(t) = toast.as_ref() else {
        return;
    };
    let alpha = t.alpha();
    if alpha <= 0.01 {
        *toast = None;
        return;
    }
    let a = (alpha * 255.0).round() as u8;
    let bg_a = (alpha * 238.0).round() as u8;
    let fg = Color32::from_rgba_unmultiplied(255, 255, 255, a);
    let border = Color32::from_rgba_unmultiplied(60, 60, 60, a);
    let accent = Color32::from_rgba_unmultiplied(28, 105, 212, a);

    let font = GraphiteTheme::display_font(11.5);
    let galley = ui.painter().layout_no_wrap(t.message.clone(), font.clone(), fg);
    let pad_x = 14.0;
    let h = 32.0;
    let w = (galley.size().x + pad_x * 2.0 + 4.0).min(screen.width() - 32.0);
    let rect = Rect::from_min_size(
        Pos2::new(screen.max.x - 16.0 - w, screen.min.y + TITLEBAR_H + 12.0),
        Vec2::new(w, h),
    );

    let p = ui.painter();
    p.rect_filled(rect, GraphiteTheme::RADIUS_NONE, Color32::from_rgba_unmultiplied(0, 0, 0, bg_a));
    p.rect_stroke(rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, border));
    p.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
        GraphiteTheme::RADIUS_NONE,
        accent,
    );
    p.text(
        Pos2::new(rect.min.x + pad_x + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        &t.message,
        font,
        fg,
    );

    ctx.request_repaint_after(Duration::from_millis(32));
}
