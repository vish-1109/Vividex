//! Native `egui` Settings modal (`PLAYBACK`, `PERFORMANCE`, `SHORTCUTS`, `ABOUT`)
//! backed by real `libmpv` options and persisted to `~/.config/vividex/settings.conf`.

use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;
use vividex_core::config;
use vividex_core::updater::{ReleaseInfo, CURRENT_VERSION};
use vividex_core::profiles::{
    find_performance_preset, AUDIO_CHANNEL_PRESETS, AUDIO_PROFILES, CACHE_BYTES_PRESETS,
    DEBLOCK_PRESETS, DECODER_THREAD_PRESETS, FBO_FORMAT_PRESETS, FRAMEDROP_PRESETS, HWDEC_PRESETS,
    LOOP_CUTOFF_PRESETS, PERFORMANCE_PRESETS, READAHEAD_PRESETS, SCALE_PRESETS,
    STREAM_QUALITY_PRESETS, TONE_MAPPING_OPTIONS,
};

#[derive(Debug, Clone, Default)]
pub enum UpdateUiState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    NoReleases,
    Available(ReleaseInfo),
    Updating(String),
    Installed(String),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Playback,
    Performance,
    Shortcuts,
    About,
}

/// Persisted user preferences applied on startup and live when edited.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub open: bool,
    pub tab: SettingsTab,
    // Playback defaults
    pub save_position: bool,
    pub loop_cutoff_secs: f64,
    pub ytdl_format: String,
    pub audio_profile: String,
    pub tone_mapping: String,
    // Performance
    pub hwdec: String,
    pub cache_bytes: String,
    pub readahead_secs: i64,
    pub scale: String,
    pub cscale: String,
    pub dscale: String,
    pub linear_downscaling: bool,
    pub sigmoid_upscaling: bool,
    pub correct_downscaling: bool,
    pub fbo_format: String,
    pub startup_fbo_format: String,
    pub hdr_compute_peak: bool,
    pub deblock_mode: String,
    pub framedrop: String,
    pub vd_threads: String,
    pub audio_channels: String,
    // About metadata & updater
    pub mpv_version: String,
    pub config_path: String,
    pub watch_later_path: String,
    pub update_state: UpdateUiState,
}

impl Default for SettingsState {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        let watch_later = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("APPDATA"))
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join("Vividex")
            .join("watch_later");
        #[cfg(not(target_os = "windows"))]
        let watch_later = std::env::var("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                std::path::PathBuf::from(home).join(".local/state")
            })
            .join("vividex/watch_later");
        Self {
            open: false,
            tab: SettingsTab::Playback,
            save_position: true,
            loop_cutoff_secs: 300.0,
            ytdl_format: "bestvideo[height<=?1080]+bestaudio/best".to_string(),
            audio_profile: "pure".to_string(),
            tone_mapping: "auto".to_string(),
            hwdec: "auto-safe".to_string(),
            cache_bytes: "512M".to_string(),
            readahead_secs: 60,
            scale: "spline36".to_string(),
            cscale: "spline36".to_string(),
            dscale: "spline36".to_string(),
            linear_downscaling: false,
            sigmoid_upscaling: false,
            correct_downscaling: false,
            fbo_format: "auto".to_string(),
            startup_fbo_format: "auto".to_string(),
            hdr_compute_peak: false,
            deblock_mode: "default".to_string(),
            framedrop: "vo".to_string(),
            vd_threads: "0".to_string(),
            audio_channels: "auto-safe".to_string(),
            mpv_version: "libmpv".to_string(),
            config_path: config::settings_path().display().to_string(),
            watch_later_path: watch_later.display().to_string(),
            update_state: UpdateUiState::default(),
        }
    }
}

impl SettingsState {
    pub fn load_from_map(&mut self, map: &HashMap<String, String>) {
        if let Some(v) = map.get("save_position") {
            self.save_position = matches!(v.as_str(), "yes" | "true" | "1");
        }
        if let Some(v) = map.get("loop_cutoff_secs").and_then(|s| s.parse::<f64>().ok()) {
            self.loop_cutoff_secs = v;
        }
        if let Some(v) = map.get("ytdl_format").filter(|s| !s.is_empty()) {
            self.ytdl_format = v.clone();
        }
        if let Some(v) = map.get("audio_profile").filter(|s| !s.is_empty()) {
            self.audio_profile = v.clone();
        }
        if let Some(v) = map.get("tone_mapping").filter(|s| !s.is_empty()) {
            self.tone_mapping = v.clone();
        }
        if let Some(v) = map.get("hwdec").filter(|s| !s.is_empty()) {
            self.hwdec = v.clone();
        }
        if let Some(v) = map.get("cache_bytes").filter(|s| !s.is_empty()) {
            self.cache_bytes = v.clone();
        }
        if let Some(v) = map.get("readahead_secs").and_then(|s| s.parse::<i64>().ok()) {
            self.readahead_secs = v;
        }
        if let Some(v) = map.get("scale").filter(|s| !s.is_empty()) {
            self.scale = v.clone();
        }
        if let Some(v) = map.get("cscale").filter(|s| !s.is_empty()) {
            self.cscale = v.clone();
        }
        if let Some(v) = map.get("dscale").filter(|s| !s.is_empty()) {
            self.dscale = v.clone();
        }
        if let Some(v) = map.get("linear_downscaling") {
            self.linear_downscaling = matches!(v.as_str(), "yes" | "true" | "1");
        }
        if let Some(v) = map.get("sigmoid_upscaling") {
            self.sigmoid_upscaling = matches!(v.as_str(), "yes" | "true" | "1");
        }
        if let Some(v) = map.get("correct_downscaling") {
            self.correct_downscaling = matches!(v.as_str(), "yes" | "true" | "1");
        }
        if let Some(v) = map.get("fbo_format").filter(|s| !s.is_empty()) {
            self.fbo_format = v.clone();
        }
        self.startup_fbo_format = self.fbo_format.clone();
        if let Some(v) = map.get("hdr_compute_peak") {
            self.hdr_compute_peak = matches!(v.as_str(), "yes" | "true" | "1");
        }
        if let Some(v) = map.get("deblock_mode").filter(|s| !s.is_empty()) {
            self.deblock_mode = v.clone();
        }
        if let Some(v) = map.get("framedrop").filter(|s| !s.is_empty()) {
            self.framedrop = v.clone();
        }
        if let Some(v) = map.get("vd_threads").filter(|s| !s.is_empty()) {
            self.vd_threads = v.clone();
        }
        if let Some(v) = map.get("audio_channels").filter(|s| !s.is_empty()) {
            self.audio_channels = v.clone();
        }
    }

    pub fn apply_preset(&mut self, id: &str) -> bool {
        let Some(p) = find_performance_preset(id) else {
            return false;
        };
        let fbo_changed = self.fbo_format != p.fbo_format;
        self.hwdec = p.hwdec.to_string();
        self.scale = p.scale.to_string();
        self.cscale = p.cscale.to_string();
        self.dscale = p.dscale.to_string();
        self.linear_downscaling = p.linear_downscaling;
        self.sigmoid_upscaling = p.sigmoid_upscaling;
        self.correct_downscaling = p.correct_downscaling;
        self.fbo_format = p.fbo_format.to_string();
        self.hdr_compute_peak = p.hdr_compute_peak;
        self.deblock_mode = p.deblock_mode.to_string();
        self.vd_threads = p.vd_threads.to_string();
        self.framedrop = p.framedrop.to_string();
        self.cache_bytes = p.cache_bytes.to_string();
        self.readahead_secs = p.readahead_secs;
        self.audio_channels = p.audio_channels.to_string();
        fbo_changed
    }

    pub fn active_preset_id(&self) -> &'static str {
        for p in PERFORMANCE_PRESETS {
            if self.hwdec == p.hwdec
                && self.scale == p.scale
                && self.cscale == p.cscale
                && self.dscale == p.dscale
                && self.linear_downscaling == p.linear_downscaling
                && self.sigmoid_upscaling == p.sigmoid_upscaling
                && self.correct_downscaling == p.correct_downscaling
                && self.fbo_format == p.fbo_format
                && self.hdr_compute_peak == p.hdr_compute_peak
                && self.deblock_mode == p.deblock_mode
                && self.vd_threads == p.vd_threads
                && self.framedrop == p.framedrop
                && self.cache_bytes == p.cache_bytes
                && self.readahead_secs == p.readahead_secs
                && self.audio_channels == p.audio_channels
            {
                return p.id;
            }
        }
        "custom"
    }

    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("save_position", if self.save_position { "yes".into() } else { "no".into() }),
            ("loop_cutoff_secs", format!("{:.0}", self.loop_cutoff_secs)),
            ("ytdl_format", self.ytdl_format.clone()),
            ("audio_profile", self.audio_profile.clone()),
            ("tone_mapping", self.tone_mapping.clone()),
            ("hwdec", self.hwdec.clone()),
            ("cache_bytes", self.cache_bytes.clone()),
            ("readahead_secs", self.readahead_secs.to_string()),
            ("scale", self.scale.clone()),
            ("cscale", self.cscale.clone()),
            ("dscale", self.dscale.clone()),
            ("linear_downscaling", if self.linear_downscaling { "yes".into() } else { "no".into() }),
            ("sigmoid_upscaling", if self.sigmoid_upscaling { "yes".into() } else { "no".into() }),
            ("correct_downscaling", if self.correct_downscaling { "yes".into() } else { "no".into() }),
            ("fbo_format", self.fbo_format.clone()),
            ("hdr_compute_peak", if self.hdr_compute_peak { "yes".into() } else { "no".into() }),
            ("deblock_mode", self.deblock_mode.clone()),
            ("framedrop", self.framedrop.clone()),
            ("vd_threads", self.vd_threads.clone()),
            ("audio_channels", self.audio_channels.clone()),
        ]
    }

    pub fn reset_defaults(&mut self) {
        let keep_open = self.open;
        let keep_tab = self.tab;
        let keep_mpv = self.mpv_version.clone();
        let keep_cfg = self.config_path.clone();
        let keep_wl = self.watch_later_path.clone();
        let keep_startup_fbo = self.startup_fbo_format.clone();
        let keep_upd = self.update_state.clone();
        *self = Self::default();
        self.open = keep_open;
        self.tab = keep_tab;
        self.mpv_version = keep_mpv;
        self.config_path = keep_cfg;
        self.watch_later_path = keep_wl;
        self.startup_fbo_format = keep_startup_fbo;
        self.update_state = keep_upd;
    }
}

#[derive(Debug, Default)]
pub struct SettingsOutput {
    pub changed: bool,
    pub fbo_restart_needed: bool,
    pub reset_defaults: bool,
    pub go_home: bool,
    pub check_updates: bool,
    pub install_update: Option<ReleaseInfo>,
    pub restart_app: bool,
    pub open_url: Option<String>,
    pub close: bool,
}

pub fn draw_settings(
    ctx: &egui::Context,
    is_playback: bool,
    status_msg: Option<&str>,
    state: &mut SettingsState,
    out: &mut SettingsOutput,
) {
    if !state.open {
        return;
    }

    // Dim backdrop scrim behind modal (clicking scrim closes modal)
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("settings_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (sr, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                sr,
                GraphiteTheme::RADIUS_NONE,
                Color32::from_rgba_unmultiplied(0, 0, 0, 200),
            );
            if resp.clicked() {
                out.close = true;
            }
        });

    let modal_w = (screen.width() - 48.0).clamp(380.0, 640.0);
    let modal_h = (screen.height() - 64.0).clamp(340.0, 560.0);
    let modal_rect = Rect::from_center_size(screen.center(), Vec2::new(modal_w, modal_h));

    egui::Area::new(egui::Id::new("settings_modal"))
        .order(egui::Order::Foreground)
        .fixed_pos(modal_rect.min)
        .show(ctx, |ui| {
            let (full_rect, _) = ui.allocate_exact_size(modal_rect.size(), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(full_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::CANVAS);
            painter.rect_stroke(full_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE));

            // Top accent stripe (2/3 blue + 1/3 red)
            let stripe_rect = Rect::from_min_size(
                Pos2::new(full_rect.min.x + 1.0, full_rect.min.y + 1.0),
                Vec2::new(full_rect.width() - 2.0, 3.0),
            );
            GraphiteTheme::draw_accent_stripe(painter, stripe_rect);

            // Header bar (`SETTINGS` + `×`)
            let hdr_rect = Rect::from_min_size(
                Pos2::new(full_rect.min.x, full_rect.min.y + 4.0),
                Vec2::new(full_rect.width(), 34.0),
            );
            painter.text(
                Pos2::new(hdr_rect.min.x + 16.0, hdr_rect.center().y),
                Align2::LEFT_CENTER,
                "SETTINGS",
                GraphiteTheme::display_font(12.0),
                GraphiteTheme::INK,
            );
            let close_rect = Rect::from_center_size(
                Pos2::new(hdr_rect.max.x - 18.0, hdr_rect.center().y),
                Vec2::new(28.0, 26.0),
            );
            let close_resp = ui
                .interact(close_rect, ui.id().with("settings_close"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if close_resp.hovered() {
                ui.painter().rect_filled(close_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::STRIPE_RED);
            }
            let cc = close_rect.center();
            let dx = 4.5;
            ui.painter().line_segment([Pos2::new(cc.x - dx, cc.y - dx), Pos2::new(cc.x + dx, cc.y + dx)], Stroke::new(1.25_f32, GraphiteTheme::INK));
            ui.painter().line_segment([Pos2::new(cc.x + dx, cc.y - dx), Pos2::new(cc.x - dx, cc.y + dx)], Stroke::new(1.25_f32, GraphiteTheme::INK));
            if close_resp.clicked() {
                out.close = true;
            }
            ui.painter().line_segment(
                [Pos2::new(hdr_rect.min.x, hdr_rect.max.y), Pos2::new(hdr_rect.max.x, hdr_rect.max.y)],
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );

            // 4-tab bar
            let tab_h = 34.0;
            let tabs_rect = Rect::from_min_size(
                Pos2::new(full_rect.min.x, hdr_rect.max.y),
                Vec2::new(full_rect.width(), tab_h),
            );
            let tabs = [
                (SettingsTab::Playback, "PLAYBACK"),
                (SettingsTab::Performance, "PERFORMANCE"),
                (SettingsTab::Shortcuts, "SHORTCUTS"),
                (SettingsTab::About, "ABOUT"),
            ];
            let tab_w = tabs_rect.width() / 4.0;
            for (idx, (tab, label)) in tabs.iter().enumerate() {
                let trect = Rect::from_min_size(
                    Pos2::new(tabs_rect.min.x + tab_w * idx as f32, tabs_rect.min.y),
                    Vec2::new(tab_w, tab_h),
                );
                let resp = ui
                    .interact(trect, ui.id().with(label), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let active = state.tab == *tab;
                if resp.hovered() && !active {
                    ui.painter().rect_filled(trect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_SOFT);
                }
                ui.painter().text(
                    trect.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    GraphiteTheme::display_font(10.5),
                    GraphiteTheme::INK,
                );
                if active {
                    ui.painter().line_segment(
                        [Pos2::new(trect.min.x + 12.0, trect.max.y - 1.0), Pos2::new(trect.max.x - 12.0, trect.max.y - 1.0)],
                        Stroke::new(2.0_f32, GraphiteTheme::INK),
                    );
                }
                if resp.clicked() {
                    state.tab = *tab;
                }
            }
            ui.painter().line_segment(
                [Pos2::new(tabs_rect.min.x, tabs_rect.max.y), Pos2::new(tabs_rect.max.x, tabs_rect.max.y)],
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );

            // Footer bar pinned strictly to bottom of modal
            let footer_h = 44.0;
            let ftr_rect = Rect::from_min_size(
                Pos2::new(full_rect.min.x, full_rect.max.y - footer_h),
                Vec2::new(full_rect.width(), footer_h),
            );
            ui.painter().line_segment(
                [Pos2::new(ftr_rect.min.x, ftr_rect.min.y), Pos2::new(ftr_rect.max.x, ftr_rect.min.y)],
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );
            if is_playback {
                let home_rect = Rect::from_center_size(
                    Pos2::new(ftr_rect.min.x + 56.0, ftr_rect.center().y),
                    Vec2::new(80.0, 26.0),
                );
                if footer_btn(ui, home_rect, "settings_ftr_home", "HOME", false) {
                    out.go_home = true;
                }
            }
            let done_rect = Rect::from_center_size(
                Pos2::new(ftr_rect.max.x - 52.0, ftr_rect.center().y),
                Vec2::new(72.0, 26.0),
            );
            if footer_btn(ui, done_rect, "settings_ftr_done", "DONE", true) {
                out.close = true;
            }
            let reset_rect = Rect::from_center_size(
                Pos2::new(done_rect.min.x - 74.0, ftr_rect.center().y),
                Vec2::new(132.0, 26.0),
            );
            if footer_btn(ui, reset_rect, "settings_ftr_reset", "RESET DEFAULTS", false) {
                out.reset_defaults = true;
            }
            if let Some(msg) = status_msg {
                let msg_left = if is_playback { ftr_rect.min.x + 108.0 } else { ftr_rect.min.x + 16.0 };
                let msg_max_w = (reset_rect.min.x - msg_left - 12.0).max(40.0);
                let mut job = egui::text::LayoutJob::single_section(
                    msg.to_string(),
                    egui::TextFormat {
                        font_id: GraphiteTheme::display_font(10.5),
                        color: GraphiteTheme::INK,
                        ..Default::default()
                    },
                );
                job.wrap = egui::text::TextWrapping {
                    max_width: msg_max_w,
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let g = ui.painter().layout_job(job);
                let bar_y = ftr_rect.center().y;
                ui.painter().rect_filled(
                    Rect::from_min_size(Pos2::new(msg_left, bar_y - 7.0), Vec2::new(2.0, 14.0)),
                    GraphiteTheme::RADIUS_NONE,
                    GraphiteTheme::STRIPE_BLUE,
                );
                ui.painter().galley(
                    Pos2::new(msg_left + 8.0, bar_y - g.size().y * 0.5),
                    g,
                    GraphiteTheme::INK,
                );
            }

            // Body spans to the right edge so the scrollbar sits flush against the modal border
            let body_rect = Rect::from_min_max(
                Pos2::new(full_rect.min.x + 13.0, tabs_rect.max.y + 10.0),
                Pos2::new(full_rect.max.x - 3.0, ftr_rect.min.y - 8.0),
            );
            let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body_rect));
            body_ui.set_clip_rect(body_rect);
            body_ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            egui::ScrollArea::vertical()
                .id_salt("vividex_settings_scroll")
                .auto_shrink([false, false])
                .max_height(body_rect.height())
                .show(&mut body_ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::Frame::none()
                        .inner_margin(egui::Margin { left: 3.0, right: 16.0, top: 2.0, bottom: 2.0 })
                        .show(ui, |ui| match state.tab {
                            SettingsTab::Playback => draw_playback_tab(ui, is_playback, state, out),
                            SettingsTab::Performance => draw_performance_tab(ui, state, out),
                            SettingsTab::Shortcuts => draw_shortcuts_tab(ui),
                            SettingsTab::About => draw_about_tab(ui, state, out),
                        });
                });
        });
}

fn draw_playback_tab(
    ui: &mut egui::Ui,
    is_playback: bool,
    state: &mut SettingsState,
    out: &mut SettingsOutput,
) {
    // Prominent Home action row at top of Playback tab
    sec_heading(ui, "SESSION");
    let row_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 32.0));
    let (_, resp) = ui.allocate_exact_size(row_rect.size(), Sense::click());
    let resp = if is_playback {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    let bg = if is_playback && resp.hovered() {
        GraphiteTheme::SURFACE_ELEVATED
    } else {
        GraphiteTheme::SURFACE_SOFT
    };
    ui.painter().rect_filled(row_rect, GraphiteTheme::RADIUS_NONE, bg);
    ui.painter().rect_stroke(row_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE));
    ui.painter().text(
        Pos2::new(row_rect.min.x + 12.0, row_rect.center().y),
        Align2::LEFT_CENTER,
        if is_playback {
            "Home — stop playback & return to start screen"
        } else {
            "Home — currently on start screen"
        },
        FontId::proportional(12.0),
        GraphiteTheme::INK,
    );
    if is_playback {
        ui.painter().text(
            Pos2::new(row_rect.max.x - 12.0, row_rect.center().y),
            Align2::RIGHT_CENTER,
            "GO HOME",
            GraphiteTheme::display_font(9.5),
            GraphiteTheme::INK,
        );
        if resp.clicked() {
            out.go_home = true;
        }
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    sec_heading(ui, "PLAYBACK DEFAULTS");
    ui.add_space(2.0);
    sec_heading(ui, "DEFAULT TONE-MAPPING  (T · HDR ONLY)");
    ui.horizontal_wrapped(|ui| {
        for t in TONE_MAPPING_OPTIONS {
            let active = state.tone_mapping == t.id;
            if choice_chip(ui, t.osd_label, active) && !active {
                state.tone_mapping = t.id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "DEFAULT AUDIO PROFILE  (N)");
    ui.horizontal_wrapped(|ui| {
        for p in AUDIO_PROFILES {
            let active = state.audio_profile == p.id;
            if choice_chip(ui, p.short_name, active) && !active {
                state.audio_profile = p.id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "DEFAULT STREAM QUALITY  (U)");
    ui.horizontal_wrapped(|ui| {
        for q in STREAM_QUALITY_PRESETS {
            let active = state.ytdl_format == q.format;
            if choice_chip(ui, q.label, active) && !active {
                state.ytdl_format = q.format.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    sec_heading(ui, "BEHAVIOR");
    ui.add_space(2.0);
    sec_heading(ui, "RESUME POSITION");
    ui.horizontal(|ui| {
        if choice_chip(ui, "On", state.save_position) && !state.save_position {
            state.save_position = true;
            out.changed = true;
        }
        if choice_chip(ui, "Off", !state.save_position) && state.save_position {
            state.save_position = false;
            out.changed = true;
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "AUTO-LOOP SHORT CLIPS  (L)");
    ui.horizontal_wrapped(|ui| {
        for &(secs, label) in LOOP_CUTOFF_PRESETS {
            let active = (state.loop_cutoff_secs - secs).abs() < 1.0;
            if choice_chip(ui, label, active) && !active {
                state.loop_cutoff_secs = secs;
                out.changed = true;
            }
        }
    });
}

fn draw_performance_tab(ui: &mut egui::Ui, state: &mut SettingsState, out: &mut SettingsOutput) {
    let active_preset = state.active_preset_id();
    sec_heading(ui, "PERFORMANCE PRESET");
    ui.horizontal_wrapped(|ui| {
        for p in PERFORMANCE_PRESETS {
            let active = active_preset == p.id;
            if choice_chip(ui, p.label, active) && !active {
                let fbo_changed = state.apply_preset(p.id);
                out.changed = true;
                if fbo_changed || state.fbo_format != state.startup_fbo_format {
                    out.fbo_restart_needed = true;
                }
            }
        }
        if active_preset == "custom" {
            let _ = choice_chip(ui, "Custom", true);
        }
    });
    let desc = find_performance_preset(active_preset)
        .map(|p| p.description)
        .unwrap_or("Custom mix of hardware decoding, scaling, precision, and cache options.");
    ui.label(
        egui::RichText::new(desc)
            .size(11.0)
            .color(GraphiteTheme::INK),
    );
    if state.fbo_format != state.startup_fbo_format {
        ui.label(
            egui::RichText::new("Restart Vividex to apply the new FBO precision.")
                .font(GraphiteTheme::display_font(10.5))
                .color(GraphiteTheme::INK),
        );
    }

    ui.add_space(6.0);
    sec_heading(ui, "HARDWARE DECODING");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in HWDEC_PRESETS {
            let active = state.hwdec == id;
            if choice_chip(ui, label, active) && !active {
                state.hwdec = id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "RAM CACHE LIMIT");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in CACHE_BYTES_PRESETS {
            let active = state.cache_bytes == id;
            if choice_chip(ui, label, active) && !active {
                state.cache_bytes = id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "READ-AHEAD BUFFER");
    ui.horizontal_wrapped(|ui| {
        for &(secs, label) in READAHEAD_PRESETS {
            let active = state.readahead_secs == secs;
            if choice_chip(ui, label, active) && !active {
                state.readahead_secs = secs;
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "SCALING FILTER");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in SCALE_PRESETS {
            let active = state.scale == id;
            if choice_chip(ui, label, active) && !active {
                state.scale = id.to_string();
                let sub = if id == "ewa_lanczossharp" { "spline36" } else { id };
                state.cscale = sub.to_string();
                state.dscale = sub.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "FBO COLOR PRECISION (RESTART)");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in FBO_FORMAT_PRESETS {
            let active = state.fbo_format == id;
            if choice_chip(ui, label, active) && !active {
                state.fbo_format = id.to_string();
                out.changed = true;
                out.fbo_restart_needed = state.fbo_format != state.startup_fbo_format;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "HIGH-PRECISION SHADER PASSES");
    ui.horizontal_wrapped(|ui| {
        let on = state.linear_downscaling && state.sigmoid_upscaling && state.correct_downscaling;
        if choice_chip(ui, "Off (Fast)", !on) && on {
            state.linear_downscaling = false;
            state.sigmoid_upscaling = false;
            state.correct_downscaling = false;
            out.changed = true;
        }
        if choice_chip(ui, "On (HQ)", on) && !on {
            state.linear_downscaling = true;
            state.sigmoid_upscaling = true;
            state.correct_downscaling = true;
            out.changed = true;
        }
        if choice_chip(ui, "HDR Peak Detect", state.hdr_compute_peak) {
            state.hdr_compute_peak = !state.hdr_compute_peak;
            out.changed = true;
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "4K DEBLOCKING LOOP FILTER");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in DEBLOCK_PRESETS {
            let active = state.deblock_mode == id;
            if choice_chip(ui, label, active) && !active {
                state.deblock_mode = id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "FRAME DROP");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in FRAMEDROP_PRESETS {
            let active = state.framedrop == id;
            if choice_chip(ui, label, active) && !active {
                state.framedrop = id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "DECODER THREADS");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in DECODER_THREAD_PRESETS {
            let active = state.vd_threads == id;
            if choice_chip(ui, label, active) && !active {
                state.vd_threads = id.to_string();
                out.changed = true;
            }
        }
    });

    ui.add_space(6.0);
    sec_heading(ui, "AUDIO CHANNELS");
    ui.horizontal_wrapped(|ui| {
        for &(id, label) in AUDIO_CHANNEL_PRESETS {
            let active = state.audio_channels == id;
            if choice_chip(ui, label, active) && !active {
                state.audio_channels = id.to_string();
                out.changed = true;
            }
        }
    });
}

fn draw_shortcuts_tab(ui: &mut egui::Ui) {
    let left_groups: &[(&str, &[(&str, &str)])] = &[
        (
            "PLAYBACK",
            &[
                ("Space / R-click", "Play / Pause"),
                ("Left / Right", "Seek ±5 s"),
                ("Up / Down", "Seek ±60 s"),
                ("[ / ] / BS", "Speed / reset"),
                ("L", "Repeat / A-B loop"),
                ("9 / 0 / Scroll", "Volume (±1%)"),
                ("M", "Mute / Unmute"),
            ],
        ),
        (
            "FILES & WINDOW",
            &[
                ("O", "Open local file"),
                ("U", "Open stream URL"),
                ("Ctrl+V", "Play pasted URL"),
                ("F / F11 / Dbl", "Fullscreen"),
                ("Esc", "Exit fullscreen / close"),
                ("Ctrl+Q", "Quit Vividex"),
            ],
        ),
    ];
    let right_groups: &[(&str, &[(&str, &str)])] = &[
        (
            "AUDIO & SUBTITLES",
            &[
                ("B", "Next audio track"),
                ("N / C", "Crossfeed profile"),
                ("J / Shift+J", "Next / prev sub track"),
                ("V", "Toggle subtitles"),
                ("Z / X", "Sub delay ±100 ms"),
                ("Shift+Z / X", "Subtitle size"),
                ("Alt+Up / Down", "Subtitle position"),
                ("Ctrl+S", "Load external sub"),
            ],
        ),
        (
            "VIDEO & VIEW",
            &[
                ("T", "Cycle tone-mapping"),
                ("I", "Playback stats"),
                ("E / Q", "Zoom in / out"),
                ("R / Ctrl+0", "Reset zoom"),
                ("S", "Take screenshot"),
            ],
        ),
    ];

    let total_w = ui.available_width();
    let gap = 28.0;
    let col_w = ((total_w - gap) * 0.5).max(160.0);

    ui.horizontal_top(|ui| {
        for (idx, groups) in [left_groups, right_groups].iter().enumerate() {
            ui.vertical(|ui| {
                ui.set_width(col_w);
                for (gi, &(heading, items)) in groups.iter().enumerate() {
                    if gi > 0 {
                        ui.add_space(12.0);
                    }
                    sec_heading(ui, heading);
                    ui.add_space(2.0);
                    for &(key, desc) in items {
                        shortcut_row(ui, col_w, desc, key);
                    }
                }
            });
            if idx == 0 {
                ui.add_space(gap);
            }
        }
    });
}

fn shortcut_row(ui: &mut egui::Ui, width: f32, desc: &str, key: &str) {
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    ui.painter().text(
        Pos2::new(row_rect.min.x, row_rect.center().y),
        Align2::LEFT_CENTER,
        desc,
        FontId::proportional(11.5),
        GraphiteTheme::INK,
    );
    ui.painter().text(
        Pos2::new(row_rect.max.x, row_rect.center().y),
        Align2::RIGHT_CENTER,
        key,
        FontId::monospace(10.5),
        GraphiteTheme::INK,
    );
    ui.painter().line_segment(
        [
            Pos2::new(row_rect.min.x, row_rect.max.y),
            Pos2::new(row_rect.max.x, row_rect.max.y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(60, 60, 60, 140)),
    );
}

fn draw_about_tab(ui: &mut egui::Ui, state: &SettingsState, out: &mut SettingsOutput) {
    let session = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_else(|_| "unknown".to_string())
        .to_ascii_uppercase();

    // Brand header block (inspired by clean desktop app About panels)
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
        GraphiteTheme::draw_logo(ui.painter(), icon_rect);
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Vividex Media Player")
                    .font(GraphiteTheme::display_font(16.0))
                    .color(GraphiteTheme::INK),
            );
            ui.label(
                egui::RichText::new("Hardware-accelerated desktop player  ·  Maintainer: Vishrut")
                    .size(11.5)
                    .color(GraphiteTheme::INK),
            );
        });
    });

    ui.add_space(10.0);
    ui.separator();
    about_row_kv(ui, "App Version", &format!("v{}", CURRENT_VERSION));
    ui.separator();
    about_row_kv(ui, "Playback Engine", &state.mpv_version);
    ui.separator();
    about_row_kv(ui, "UI / Renderer", "Pure Rust · eframe / egui (Glow OpenGL)");
    ui.separator();
    about_row_kv(ui, "Display Session", &session);
    ui.separator();
    about_row_kv(ui, "Settings File", &state.config_path);
    ui.separator();
    about_row_kv(ui, "Resume Data", &state.watch_later_path);
    ui.separator();

    // Updates row (live BitChord-style GitHub Releases updater)
    let (upd_status, busy) = match &state.update_state {
        UpdateUiState::Idle => (format!("Current: v{}", CURRENT_VERSION), false),
        UpdateUiState::Checking => ("Checking GitHub Releases…".to_string(), true),
        UpdateUiState::UpToDate => (format!("Vividex is up to date (v{})", CURRENT_VERSION), false),
        UpdateUiState::NoReleases => (format!("No releases published yet (v{})", CURRENT_VERSION), false),
        UpdateUiState::Available(info) => (format!("Update available: {}", info.tag), false),
        UpdateUiState::Updating(tag) => (format!("Downloading & verifying {}…", tag), true),
        UpdateUiState::Installed(tag) => (format!("Updated to {} — restart to finish", tag), false),
        UpdateUiState::Error(msg) => (msg.clone(), false),
    };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Updates").size(12.0).color(GraphiteTheme::INK));
            ui.label(egui::RichText::new(&upd_status).size(10.5).color(GraphiteTheme::INK));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            match &state.update_state {
                UpdateUiState::Idle => {
                    if choice_chip(ui, "Check for Updates", false) {
                        out.check_updates = true;
                    }
                }
                UpdateUiState::UpToDate | UpdateUiState::NoReleases => {
                    if choice_chip(ui, "Check Again", false) {
                        out.check_updates = true;
                    }
                }
                UpdateUiState::Error(_) => {
                    if choice_chip(ui, "Retry", false) {
                        out.check_updates = true;
                    }
                }
                UpdateUiState::Available(info) => {
                    if choice_chip(ui, "Update Now", true) {
                        out.install_update = Some(info.clone());
                    }
                    if choice_chip(ui, "Notes", false) {
                        out.open_url = Some(info.html_url.clone());
                    }
                }
                UpdateUiState::Installed(_) => {
                    if choice_chip(ui, "Restart Now", true) {
                        out.restart_app = true;
                    }
                }
                UpdateUiState::Checking | UpdateUiState::Updating(_) => {
                    let _ = busy;
                    ui.label(
                        egui::RichText::new("Working…")
                            .font(FontId::monospace(10.5))
                            .color(GraphiteTheme::INK),
                    );
                }
            }
        });
    });
    ui.separator();

    // Source & Support links
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Source & Support").size(12.0).color(GraphiteTheme::INK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if choice_chip(ui, "Report Issue", false) {
                out.open_url = Some("https://github.com/vish-1109/Vividex/issues".to_string());
            }
            if choice_chip(ui, "GitHub Repo", false) {
                out.open_url = Some("https://github.com/vish-1109/Vividex".to_string());
            }
        });
    });
}

fn about_row_kv(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(11.5).color(GraphiteTheme::INK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .font(FontId::monospace(10.5))
                    .color(GraphiteTheme::INK),
            );
        });
    });
}

fn sec_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(GraphiteTheme::display_font(9.5))
            .extra_letter_spacing(1.2)
            .color(GraphiteTheme::INK),
    );
}

fn choice_chip(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(if active { GraphiteTheme::display_font(11.0) } else { FontId::proportional(11.0) })
                .color(GraphiteTheme::INK),
        )
        .fill(if active { GraphiteTheme::SURFACE_ELEVATED } else { GraphiteTheme::SURFACE_SOFT })
        .stroke(Stroke::new(1.0_f32, if active { GraphiteTheme::STRIPE_BLUE } else { GraphiteTheme::HAIRLINE }))
        .rounding(GraphiteTheme::RADIUS_NONE)
        .min_size(Vec2::new(0.0, 26.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

fn footer_btn(ui: &mut egui::Ui, rect: Rect, id: &str, label: &str, primary: bool) -> bool {
    let resp = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let fill = if resp.hovered() {
        GraphiteTheme::SURFACE_ELEVATED
    } else if primary {
        GraphiteTheme::SURFACE_CARD
    } else {
        GraphiteTheme::CANVAS
    };
    let border = if primary || resp.hovered() {
        GraphiteTheme::INK
    } else {
        GraphiteTheme::HAIRLINE
    };
    ui.painter().rect_filled(rect, GraphiteTheme::RADIUS_NONE, fill);
    ui.painter().rect_stroke(rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, border));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        GraphiteTheme::display_font(9.5),
        GraphiteTheme::INK,
    );
    resp.clicked()
}
