//! Native `egui` titlebar, mpv `bottombar`-style OSC replica, and Vividex settings menu.

use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use vividex_core::profiles::{
    format_time, recent_display_label, scale_from_zoom, ASPECT_RATIO_PRESETS, AUDIO_DELAY_PRESETS,
    AUDIO_PROFILES, CONTRAST_RECOVERY_LEVELS, SPEED_PRESETS, STREAM_QUALITY_PRESETS,
    SUB_DELAY_PRESETS, SUB_POS_PRESETS, SUB_SCALE_PRESETS, TONE_MAPPING_OPTIONS, ZOOM_PRESETS,
};
use vividex_core::Command;
use vividex_mpv::TrackInfo;

pub const TITLEBAR_H: f32 = 34.0;
pub const BOTTOMBAR_H: f32 = 46.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuTab {
    #[default]
    Subtitles,
    Audio,
    Video,
    Stream,
}

/// Snapshot of playback/control state sampled for rendering the OSC and menu.
#[derive(Debug, Clone)]
pub struct OscState {
    pub paused: bool,
    pub time_pos: f64,
    pub duration: f64,
    pub cache_time: f64,
    pub volume: f64,
    pub muted: bool,
    pub show_remaining: bool,
    pub dragging_seek: bool,
    pub drag_seek_pos: f64,
    pub menu_open: bool,
    pub menu_tab: MenuTab,
    pub stats_open: bool,
    pub current_tone_mapping: String,
    pub current_audio_profile: String,
    pub current_contrast_recovery: f64,
    pub current_zoom: f64,
    pub current_ytdl_format: String,
    pub current_sub_delay: f64,
    pub current_sub_scale: f64,
    pub sub_visible: bool,
    pub sub_pos: i64,
    pub sub_box: bool,
    pub speed: f64,
    pub audio_delay: f64,
    pub aspect_ratio: String,
    pub brightness: i64,
    pub contrast: i64,
    pub saturation: i64,
    pub gamma: i64,
    pub always_on_top: bool,
    pub repeat_label: String,
    pub recent_files: Vec<String>,
    pub audio_tracks: Vec<TrackInfo>,
    pub sub_tracks: Vec<TrackInfo>,
}

impl Default for OscState {
    fn default() -> Self {
        Self {
            paused: false,
            time_pos: 0.0,
            duration: 0.0,
            cache_time: 0.0,
            volume: 100.0,
            muted: false,
            show_remaining: false,
            dragging_seek: false,
            drag_seek_pos: 0.0,
            menu_open: false,
            menu_tab: MenuTab::Subtitles,
            stats_open: false,
            current_tone_mapping: "auto".to_string(),
            current_audio_profile: "pure".to_string(),
            current_contrast_recovery: 0.0,
            current_zoom: 0.0,
            current_ytdl_format: "bestvideo[height<=?1080]+bestaudio/best".to_string(),
            current_sub_delay: 0.0,
            current_sub_scale: 1.0,
            sub_visible: true,
            sub_pos: 100,
            sub_box: false,
            speed: 1.0,
            audio_delay: 0.0,
            aspect_ratio: "-1".to_string(),
            brightness: 0,
            contrast: 0,
            saturation: 0,
            gamma: 0,
            always_on_top: false,
            repeat_label: "Off".to_string(),
            recent_files: Vec::new(),
            audio_tracks: Vec::new(),
            sub_tracks: Vec::new(),
        }
    }
}

/// Actions produced by the titlebar, bottombar OSC, or menu for `VividexApp` to apply.
#[derive(Debug, Default)]
pub struct OscOutput {
    pub commands: Vec<Command>,
    pub pointer_over_ui: bool,
    pub minimize: bool,
    pub toggle_maximize: bool,
    pub close: bool,
    pub start_drag: bool,
    pub open_settings: bool,
}

fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = (f32::from(c.a()) * alpha.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Draws the top window titlebar with title on the left and `—` `□` `×` controls on the right.
pub fn draw_titlebar(
    ui: &mut egui::Ui,
    rect: Rect,
    title: &str,
    maximized: bool,
    fullscreen: bool,
    always_on_top: bool,
    alpha: f32,
    solid_shell: bool,
    out: &mut OscOutput,
) {
    if alpha <= 0.005 {
        return;
    }

    let bar_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), TITLEBAR_H));
    if ui.rect_contains_pointer(bar_rect) {
        out.pointer_over_ui = true;
    }

    let bg_alpha = if solid_shell { 1.0 } else { 0.78 * alpha };
    let bg = with_alpha(GraphiteTheme::CANVAS, bg_alpha);
    let fg = with_alpha(GraphiteTheme::INK, alpha);
    let fg_dim = with_alpha(GraphiteTheme::BODY_STRONG, alpha);
    let hairline = with_alpha(GraphiteTheme::HAIRLINE, if solid_shell { 1.0 } else { 0.75 * alpha });

    let btn_w = 42.0;
    let controls_w = btn_w * 3.0;
    let controls_min_x = bar_rect.max.x - controls_w;
    let open_w = if solid_shell { 0.0 } else { 62.0 };
    let gear_w = 38.0;
    let pin_w = if solid_shell { 0.0 } else { 34.0 };
    let open_min_x = controls_min_x - open_w;
    let gear_min_x = open_min_x - gear_w;
    let pin_min_x = gear_min_x - pin_w;
    let drag_max_x = pin_min_x;

    // Background & bottom hairline
    ui.painter().rect_filled(bar_rect, GraphiteTheme::RADIUS_NONE, bg);
    ui.painter().line_segment(
        [
            Pos2::new(bar_rect.min.x, bar_rect.max.y - 0.5),
            Pos2::new(bar_rect.max.x, bar_rect.max.y - 0.5),
        ],
        Stroke::new(1.0_f32, hairline),
    );
    if solid_shell {
        GraphiteTheme::draw_accent_stripe(
            ui.painter(),
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width(), 2.0)),
        );
    }

    // Draggable title region (left of Settings + OPEN + window buttons)
    let drag_rect = Rect::from_min_max(bar_rect.min, Pos2::new(drag_max_x, bar_rect.max.y));
    let drag_resp = ui.interact(
        drag_rect,
        ui.id().with("vividex_titlebar_drag"),
        Sense::click_and_drag(),
    );
    if drag_resp.drag_started() && !fullscreen {
        out.start_drag = true;
    }
    if drag_resp.double_clicked() {
        if fullscreen {
            out.commands.push(Command::ToggleFullscreen);
        } else {
            out.toggle_maximize = true;
        }
    }

    // Title text on the left (bold display font for idle shell, clean sans during playback)
    let font = if solid_shell {
        GraphiteTheme::display_font(12.0)
    } else {
        FontId::proportional(13.0)
    };
    let title_pos = Pos2::new(bar_rect.min.x + 14.0, bar_rect.center().y);
    let max_title_w = (drag_rect.width() - 28.0).max(40.0);
    let mut job = egui::text::LayoutJob::single_section(
        title.to_string(),
        egui::TextFormat {
            font_id: font,
            color: if solid_shell { fg_dim } else { fg },
            extra_letter_spacing: if solid_shell { 1.5 } else { 0.0 },
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_title_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        Pos2::new(title_pos.x, title_pos.y - galley.size().y * 0.5),
        galley,
        fg,
    );

    // Always-on-top pin button (during playback, left of gear)
    if !solid_shell {
        let pin_rect = Rect::from_min_size(
            Pos2::new(pin_min_x, bar_rect.min.y),
            Vec2::new(pin_w, TITLEBAR_H),
        );
        let pin_resp = ui
            .interact(pin_rect, ui.id().with("win_pin"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if pin_resp.hovered() {
            ui.painter().rect_filled(
                pin_rect,
                GraphiteTheme::RADIUS_NONE,
                with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha),
            );
        }
        let pin_col = if always_on_top {
            with_alpha(GraphiteTheme::STRIPE_BLUE, alpha)
        } else {
            fg
        };
        draw_pin_icon(ui.painter(), pin_rect.center(), always_on_top, pin_col);
        if pin_resp.clicked() {
            out.commands.push(Command::ToggleAlwaysOnTop);
        }
    }

    // Settings gear button (shown on BOTH idle shell and playback titlebar)
    {
        let gear_rect = Rect::from_min_size(
            Pos2::new(gear_min_x, bar_rect.min.y),
            Vec2::new(gear_w, TITLEBAR_H),
        );
        let gear_resp = ui
            .interact(gear_rect, ui.id().with("win_settings"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if gear_resp.hovered() {
            ui.painter().rect_filled(
                gear_rect,
                GraphiteTheme::RADIUS_NONE,
                with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha),
            );
        }
        draw_gear_icon(ui.painter(), gear_rect.center(), fg);
        if gear_resp.clicked() {
            out.open_settings = true;
        }
    }

    // Playback `OPEN` button (left of window controls, fades with titlebar)
    if !solid_shell {
        let open_rect = Rect::from_min_size(
            Pos2::new(open_min_x, bar_rect.min.y),
            Vec2::new(open_w, TITLEBAR_H),
        );
        let open_resp = ui
            .interact(open_rect, ui.id().with("win_open"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if open_resp.hovered() {
            ui.painter().rect_filled(
                open_rect,
                GraphiteTheme::RADIUS_NONE,
                with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha),
            );
        }
        ui.painter().line_segment(
            [
                Pos2::new(controls_min_x, bar_rect.min.y + 8.0),
                Pos2::new(controls_min_x, bar_rect.max.y - 8.0),
            ],
            Stroke::new(1.0_f32, hairline),
        );
        let mut open_job = egui::text::LayoutJob::single_section(
            "OPEN".to_string(),
            egui::TextFormat {
                font_id: GraphiteTheme::display_font(10.0),
                color: fg,
                extra_letter_spacing: 0.9,
                ..Default::default()
            },
        );
        open_job.wrap.max_rows = 1;
        let open_galley = ui.painter().layout_job(open_job);
        ui.painter().galley(
            Pos2::new(
                open_rect.center().x - open_galley.size().x * 0.5,
                open_rect.center().y - open_galley.size().y * 0.5,
            ),
            open_galley,
            fg,
        );
        if open_resp.clicked() {
            out.commands.push(Command::OpenFileDialog);
        }
    }

    // Window control buttons: Minimize, Maximize/Restore, Close
    let btns = [
        ("win_min", 0),
        ("win_max", 1),
        ("win_close", 2),
    ];
    for (id_name, idx) in btns {
        let bx = controls_min_x + btn_w * idx as f32;
        let brect = Rect::from_min_size(Pos2::new(bx, bar_rect.min.y), Vec2::new(btn_w, TITLEBAR_H));
        let resp = ui
            .interact(brect, ui.id().with(id_name), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() {
            let hover_bg = if idx == 2 {
                with_alpha(GraphiteTheme::STRIPE_RED, alpha)
            } else {
                with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha)
            };
            ui.painter().rect_filled(brect, GraphiteTheme::RADIUS_NONE, hover_bg);
        }

        let c = brect.center();
        let stroke = Stroke::new(1.25_f32, fg);
        match idx {
            0 => {
                ui.painter().line_segment(
                    [Pos2::new(c.x - 5.0, c.y + 0.5), Pos2::new(c.x + 5.0, c.y + 0.5)],
                    stroke,
                );
            }
            1 => {
                if maximized || fullscreen {
                    // Restore icon: two overlapping crisp squares
                    let back = Rect::from_center_size(Pos2::new(c.x + 1.5, c.y - 1.5), Vec2::splat(7.5));
                    let front = Rect::from_center_size(Pos2::new(c.x - 1.5, c.y + 1.5), Vec2::splat(7.5));
                    ui.painter().rect_stroke(back, GraphiteTheme::RADIUS_NONE, stroke);
                    ui.painter().rect_filled(front, GraphiteTheme::RADIUS_NONE, if resp.hovered() { with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha) } else { bg });
                    ui.painter().rect_stroke(front, GraphiteTheme::RADIUS_NONE, stroke);
                } else {
                    let sq = Rect::from_center_size(c, Vec2::splat(9.5));
                    ui.painter().rect_stroke(sq, GraphiteTheme::RADIUS_NONE, stroke);
                }
            }
            _ => {
                ui.painter().line_segment(
                    [Pos2::new(c.x - 4.5, c.y - 4.5), Pos2::new(c.x + 4.5, c.y + 4.5)],
                    stroke,
                );
                ui.painter().line_segment(
                    [Pos2::new(c.x + 4.5, c.y - 4.5), Pos2::new(c.x - 4.5, c.y + 4.5)],
                    stroke,
                );
            }
        }

        if resp.clicked() {
            match idx {
                0 => out.minimize = true,
                1 => {
                    if fullscreen {
                        out.commands.push(Command::ToggleFullscreen);
                    } else {
                        out.toggle_maximize = true;
                    }
                }
                _ => out.close = true,
            }
        }
    }
}

/// Draws the bottom OSC control bar matching mpv's `bottombar` layout in sharp `#000` style.
pub fn draw_bottombar(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut OscState,
    fullscreen: bool,
    alpha: f32,
    out: &mut OscOutput,
) {
    if alpha <= 0.005 {
        return;
    }

    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.max.y - BOTTOMBAR_H),
        rect.max,
    );
    if ui.rect_contains_pointer(bar_rect) {
        out.pointer_over_ui = true;
    }

    let bg = with_alpha(GraphiteTheme::CANVAS, 0.80 * alpha);
    let fg = with_alpha(GraphiteTheme::INK, alpha);
    let fg_muted = with_alpha(GraphiteTheme::BODY, alpha);
    let hairline = with_alpha(GraphiteTheme::HAIRLINE, 0.80 * alpha);

    ui.painter().rect_filled(bar_rect, GraphiteTheme::RADIUS_NONE, bg);
    ui.painter().line_segment(
        [
            Pos2::new(bar_rect.min.x, bar_rect.min.y + 0.5),
            Pos2::new(bar_rect.max.x, bar_rect.min.y + 0.5),
        ],
        Stroke::new(1.0_f32, hairline),
    );

    let cy = bar_rect.center().y;
    let btn_size = Vec2::new(34.0, 32.0);
    let mut lx = bar_rect.min.x + 8.0;

    // 1. Play / Pause
    let play_rect = Rect::from_center_size(Pos2::new(lx + 17.0, cy), btn_size);
    let play_resp = ui
        .interact(play_rect, ui.id().with("osc_play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if play_resp.hovered() {
        ui.painter().rect_filled(play_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    let pc = play_rect.center();
    if state.paused {
        let tri = vec![
            Pos2::new(pc.x - 4.5, pc.y - 6.5),
            Pos2::new(pc.x - 4.5, pc.y + 6.5),
            Pos2::new(pc.x + 6.5, pc.y),
        ];
        ui.painter().add(Shape::convex_polygon(tri, fg, Stroke::NONE));
    } else {
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(pc.x - 5.0, pc.y - 6.0), Vec2::new(3.5, 12.0)),
            GraphiteTheme::RADIUS_NONE,
            fg,
        );
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(pc.x + 1.5, pc.y - 6.0), Vec2::new(3.5, 12.0)),
            GraphiteTheme::RADIUS_NONE,
            fg,
        );
    }
    if play_resp.clicked() {
        out.commands.push(Command::TogglePause);
    }
    lx += 36.0;

    // 2. Skip -5s / +5s
    let back_rect = Rect::from_center_size(Pos2::new(lx + 15.0, cy), Vec2::new(30.0, 32.0));
    let back_resp = ui
        .interact(back_rect, ui.id().with("osc_back"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if back_resp.hovered() {
        ui.painter().rect_filled(back_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    let bc = back_rect.center();
    ui.painter().add(Shape::convex_polygon(
        vec![Pos2::new(bc.x + 4.0, bc.y - 5.0), Pos2::new(bc.x + 4.0, bc.y + 5.0), Pos2::new(bc.x - 3.5, bc.y)],
        fg,
        Stroke::NONE,
    ));
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(bc.x - 5.5, bc.y - 5.0), Vec2::new(2.0, 10.0)),
        GraphiteTheme::RADIUS_NONE,
        fg,
    );
    if back_resp.clicked() {
        out.commands.push(Command::SeekBack { large: false });
    }
    lx += 32.0;

    let fwd_rect = Rect::from_center_size(Pos2::new(lx + 15.0, cy), Vec2::new(30.0, 32.0));
    let fwd_resp = ui
        .interact(fwd_rect, ui.id().with("osc_fwd"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if fwd_resp.hovered() {
        ui.painter().rect_filled(fwd_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    let fc = fwd_rect.center();
    ui.painter().add(Shape::convex_polygon(
        vec![Pos2::new(fc.x - 4.0, fc.y - 5.0), Pos2::new(fc.x - 4.0, fc.y + 5.0), Pos2::new(fc.x + 3.5, fc.y)],
        fg,
        Stroke::NONE,
    ));
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(fc.x + 3.5, fc.y - 5.0), Vec2::new(2.0, 10.0)),
        GraphiteTheme::RADIUS_NONE,
        fg,
    );
    if fwd_resp.clicked() {
        out.commands.push(Command::SeekForward { large: false });
    }
    lx += 38.0;

    // 3. Current time
    let display_pos = if state.dragging_seek { state.drag_seek_pos } else { state.time_pos };
    let time_font = FontId::monospace(11.5);
    let time_str = format_time(display_pos, state.duration);
    let time_w = if state.duration >= 3600.0 || display_pos >= 3600.0 { 62.0 } else { 44.0 };
    ui.painter().text(
        Pos2::new(lx + time_w * 0.5, cy),
        Align2::CENTER_CENTER,
        &time_str,
        time_font.clone(),
        fg,
    );
    lx += time_w + 10.0;

    // Right cluster (laid out right-to-left): Fullscreen, Menu, Volume bar + Mute, Sub, Audio, Duration
    let mut rx = bar_rect.max.x - 8.0;

    // Fullscreen button
    let fs_rect = Rect::from_center_size(Pos2::new(rx - 17.0, cy), btn_size);
    let fs_resp = ui
        .interact(fs_rect, ui.id().with("osc_fs"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if fs_resp.hovered() {
        ui.painter().rect_filled(fs_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    draw_fullscreen_icon(ui.painter(), fs_rect.center(), fullscreen, Stroke::new(1.3_f32, fg));
    if fs_resp.clicked() {
        out.commands.push(Command::ToggleFullscreen);
    }
    rx -= 36.0;

    // Menu button (≡)
    let menu_rect = Rect::from_center_size(Pos2::new(rx - 17.0, cy), btn_size);
    let menu_resp = ui
        .interact(menu_rect, ui.id().with("osc_menu"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if menu_resp.hovered() || state.menu_open {
        ui.painter().rect_filled(menu_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    let mc = menu_rect.center();
    let mstroke = Stroke::new(1.4_f32, if state.menu_open { with_alpha(GraphiteTheme::STRIPE_BLUE, alpha) } else { fg });
    for dy in [-4.5_f32, 0.0, 4.5] {
        ui.painter().line_segment(
            [Pos2::new(mc.x - 6.0, mc.y + dy), Pos2::new(mc.x + 6.0, mc.y + dy)],
            mstroke,
        );
    }
    if menu_resp.clicked() {
        state.menu_open = !state.menu_open;
    }
    rx -= 40.0;

    // Screenshot button (beside menu `≡`) — captures active tone-mapped frame
    let shot_rect = Rect::from_center_size(Pos2::new(rx - 15.0, cy), Vec2::new(30.0, 32.0));
    let shot_resp = ui
        .interact(shot_rect, ui.id().with("osc_screenshot"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if shot_resp.hovered() {
        ui.painter().rect_filled(shot_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    draw_camera_icon(ui.painter(), shot_rect.center(), fg);
    if shot_resp.clicked() {
        out.commands.push(Command::TakeScreenshot);
    }
    rx -= 34.0;

    // Inline volume slider (64px wide, sharp 0px)
    let vol_bar_w = 60.0;
    let vol_hit = Rect::from_center_size(Pos2::new(rx - vol_bar_w * 0.5, cy), Vec2::new(vol_bar_w, 24.0));
    let vol_resp = ui
        .interact(vol_hit, ui.id().with("osc_vol_bar"), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let vol_track = Rect::from_center_size(vol_hit.center(), Vec2::new(vol_bar_w, 3.0));
    ui.painter().rect_filled(vol_track, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::HAIRLINE, alpha));
    let vol_frac = if state.muted { 0.0 } else { (state.volume / 100.0).clamp(0.0, 1.0) as f32 };
    let vol_fill = Rect::from_min_max(
        vol_track.min,
        Pos2::new(vol_track.min.x + vol_track.width() * vol_frac, vol_track.max.y),
    );
    ui.painter().rect_filled(vol_fill, GraphiteTheme::RADIUS_NONE, fg);
    if (vol_resp.clicked() || vol_resp.dragged()) && vol_resp.interact_pointer_pos().is_some() {
        if let Some(pos) = vol_resp.interact_pointer_pos() {
            let frac = f64::from(((pos.x - vol_track.min.x) / vol_track.width()).clamp(0.0, 1.0));
            let new_vol = (frac * 100.0).round();
            state.volume = new_vol;
            out.commands.push(Command::SetVolume(new_vol));
        }
    }
    rx -= vol_bar_w + 4.0;

    // Mute button
    let mute_rect = Rect::from_center_size(Pos2::new(rx - 15.0, cy), Vec2::new(30.0, 32.0));
    let mute_resp = ui
        .interact(mute_rect, ui.id().with("osc_mute"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if mute_resp.hovered() {
        ui.painter().rect_filled(mute_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    draw_volume_icon(ui.painter(), mute_rect.center(), state.muted || state.volume <= 0.0, fg);
    if mute_resp.clicked() {
        out.commands.push(Command::ToggleMute);
    }
    rx -= 34.0;

    // Subtitles shortcut button (`SUB`) — toggles menu closed if already on SUBS tab
    let sub_active = state.menu_open && state.menu_tab == MenuTab::Subtitles;
    let sub_rect = Rect::from_center_size(Pos2::new(rx - 19.0, cy), Vec2::new(36.0, 26.0));
    let sub_resp = ui
        .interact(sub_rect, ui.id().with("osc_sub"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if sub_resp.hovered() || sub_active {
        ui.painter().rect_filled(sub_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    if sub_active {
        ui.painter().line_segment(
            [Pos2::new(sub_rect.min.x + 4.0, sub_rect.max.y - 1.0), Pos2::new(sub_rect.max.x - 4.0, sub_rect.max.y - 1.0)],
            Stroke::new(2.0_f32, with_alpha(GraphiteTheme::STRIPE_BLUE, alpha)),
        );
    }
    ui.painter().text(sub_rect.center(), Align2::CENTER_CENTER, "SUB", GraphiteTheme::display_font(10.5), fg);
    if sub_resp.clicked() {
        if sub_active {
            state.menu_open = false;
        } else {
            state.menu_open = true;
            state.menu_tab = MenuTab::Subtitles;
        }
    }
    rx -= 40.0;

    // Audio shortcut button (`AUD`) — toggles menu closed if already on AUDIO tab
    let aud_active = state.menu_open && state.menu_tab == MenuTab::Audio;
    let aud_rect = Rect::from_center_size(Pos2::new(rx - 19.0, cy), Vec2::new(36.0, 26.0));
    let aud_resp = ui
        .interact(aud_rect, ui.id().with("osc_aud"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if aud_resp.hovered() || aud_active {
        ui.painter().rect_filled(aud_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));
    }
    if aud_active {
        ui.painter().line_segment(
            [Pos2::new(aud_rect.min.x + 4.0, aud_rect.max.y - 1.0), Pos2::new(aud_rect.max.x - 4.0, aud_rect.max.y - 1.0)],
            Stroke::new(2.0_f32, with_alpha(GraphiteTheme::STRIPE_BLUE, alpha)),
        );
    }
    ui.painter().text(aud_rect.center(), Align2::CENTER_CENTER, "AUD", GraphiteTheme::display_font(10.5), fg);
    if aud_resp.clicked() {
        if aud_active {
            state.menu_open = false;
        } else {
            state.menu_open = true;
            state.menu_tab = MenuTab::Audio;
        }
    }
    rx -= 44.0;

    // Duration / Remaining time (clickable to toggle)
    let dur_str = if state.show_remaining && state.duration > 0.0 {
        format!("-{}", format_time((state.duration - display_pos).max(0.0), state.duration))
    } else {
        format_time(state.duration, state.duration)
    };
    let dur_w = if state.duration >= 3600.0 { 68.0 } else { 50.0 };
    let dur_rect = Rect::from_center_size(Pos2::new(rx - dur_w * 0.5, cy), Vec2::new(dur_w, 24.0));
    let dur_resp = ui
        .interact(dur_rect, ui.id().with("osc_dur"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().text(dur_rect.center(), Align2::CENTER_CENTER, &dur_str, time_font, fg_muted);
    if dur_resp.clicked() {
        state.show_remaining = !state.show_remaining;
    }
    rx -= dur_w + 10.0;

    // 4. Seekbar (sharp mpv `bar` style between time-pos and duration)
    if rx > lx + 24.0 {
        let seek_hit = Rect::from_min_max(
            Pos2::new(lx, bar_rect.min.y + 6.0),
            Pos2::new(rx, bar_rect.max.y - 6.0),
        );
        let seek_resp = ui
            .interact(seek_hit, ui.id().with("osc_seek"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);

        let track_h = if seek_resp.hovered() || state.dragging_seek { 6.0 } else { 4.0 };
        let track = Rect::from_center_size(seek_hit.center(), Vec2::new(seek_hit.width(), track_h));
        ui.painter().rect_filled(track, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::SURFACE_ELEVATED, alpha));

        if state.duration > 0.0 {
            // Cached / buffered range
            if state.cache_time > display_pos {
                let cfrac = (state.cache_time / state.duration).clamp(0.0, 1.0) as f32;
                let crect = Rect::from_min_max(
                    track.min,
                    Pos2::new(track.min.x + track.width() * cfrac, track.max.y),
                );
                ui.painter().rect_filled(crect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::MUTED, 0.55 * alpha));
            }

            // Played progress bar in Vividex accent blue
            let pfrac = (display_pos / state.duration).clamp(0.0, 1.0) as f32;
            let prect = Rect::from_min_max(
                track.min,
                Pos2::new(track.min.x + track.width() * pfrac, track.max.y),
            );
            ui.painter().rect_filled(prect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::STRIPE_BLUE, alpha));

            // Crisp sharp scrub marker on hover/drag
            if seek_resp.hovered() || state.dragging_seek {
                let hx = prect.max.x;
                ui.painter().rect_filled(
                    Rect::from_center_size(Pos2::new(hx, track.center().y), Vec2::new(3.0, 12.0)),
                    GraphiteTheme::RADIUS_NONE,
                    fg,
                );
            }

            // Hover timestamp tooltip directly above pointer
            if seek_resp.hovered() {
                if let Some(hover_pos) = seek_resp.hover_pos() {
                    let hfrac = f64::from(((hover_pos.x - track.min.x) / track.width()).clamp(0.0, 1.0));
                    let hlabel = format_time(hfrac * state.duration, state.duration);
                    let tip_rect = Rect::from_center_size(
                        Pos2::new(hover_pos.x.clamp(track.min.x + 26.0, track.max.x - 26.0), bar_rect.min.y - 16.0),
                        Vec2::new(if state.duration >= 3600.0 { 64.0 } else { 48.0 }, 22.0),
                    );
                    ui.painter().rect_filled(tip_rect, GraphiteTheme::RADIUS_NONE, with_alpha(GraphiteTheme::CANVAS, 0.92 * alpha));
                    ui.painter().rect_stroke(tip_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, hairline));
                    ui.painter().text(tip_rect.center(), Align2::CENTER_CENTER, &hlabel, FontId::monospace(10.5), fg);
                }
            }

            // Seeking interaction (drag = fast keyframe seek, release/click = exact seek)
            if let Some(pos) = seek_resp.interact_pointer_pos() {
                let frac = f64::from(((pos.x - track.min.x) / track.width()).clamp(0.0, 1.0));
                let target = frac * state.duration;
                if seek_resp.dragged() {
                    state.dragging_seek = true;
                    state.drag_seek_pos = target;
                    out.commands.push(Command::SeekAbsolute { seconds: target, exact: false });
                } else if seek_resp.clicked() {
                    state.dragging_seek = false;
                    out.commands.push(Command::SeekAbsolute { seconds: target, exact: true });
                }
            }
            if seek_resp.drag_stopped() && state.dragging_seek {
                let target = state.drag_seek_pos;
                state.dragging_seek = false;
                out.commands.push(Command::SeekAbsolute { seconds: target, exact: true });
            }
        }
    }
}

/// Draws the sharp `#000` native `egui` Vividex menu anchored above the bottom bar.
pub fn draw_menu(ui: &mut egui::Ui, rect: Rect, state: &mut OscState, out: &mut OscOutput) {
    if !state.menu_open {
        return;
    }

    let menu_w = 368.0;
    let max_h = (rect.height() - TITLEBAR_H - BOTTOMBAR_H - 16.0).max(240.0);
    let target_h = match state.menu_tab {
        MenuTab::Video => 540.0_f32,
        MenuTab::Subtitles => {
            let track_rows = if state.sub_tracks.is_empty() { 1 } else { state.sub_tracks.len() + 1 };
            366.0 + (track_rows.min(6) as f32) * 29.0
        }
        MenuTab::Audio => {
            let track_rows = state.audio_tracks.len().max(1);
            406.0 + (track_rows.min(5) as f32) * 29.0
        }
        MenuTab::Stream => {
            let recent_rows = state.recent_files.len().min(6);
            310.0 + if recent_rows == 0 { 0.0 } else { 26.0 + (recent_rows as f32) * 28.0 }
        }
    };
    let menu_h = target_h.min(max_h);
    let menu_rect = Rect::from_min_size(
        Pos2::new(
            (rect.max.x - menu_w - 10.0).max(rect.min.x + 8.0),
            (rect.max.y - BOTTOMBAR_H - menu_h - 6.0).max(rect.min.y + TITLEBAR_H + 6.0),
        ),
        Vec2::new(menu_w, menu_h),
    );
    if ui.rect_contains_pointer(menu_rect) {
        out.pointer_over_ui = true;
    }

    ui.painter().rect_filled(menu_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::CANVAS);
    ui.painter().rect_stroke(menu_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE));
    GraphiteTheme::draw_accent_stripe(
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(menu_rect.min.x + 1.0, menu_rect.min.y + 1.0),
            Vec2::new(menu_rect.width() - 2.0, 3.0),
        ),
    );

    let inner = Rect::from_min_max(
        Pos2::new(menu_rect.min.x + 12.0, menu_rect.min.y + 10.0),
        Pos2::new(menu_rect.max.x - 12.0, menu_rect.max.y - 10.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);

    // Tab strip (4 equal-width sharp tabs with 2px white active underline per DESIGN.md)
    child.horizontal(|ui| {
        let tabs = [
            (MenuTab::Subtitles, "SUBS"),
            (MenuTab::Audio, "AUDIO"),
            (MenuTab::Video, "VIDEO"),
            (MenuTab::Stream, "MEDIA"),
        ];
        let tab_w = (inner.width() - 12.0) / 4.0;
        for (tab, label) in tabs {
            let active = state.menu_tab == tab;
            let resp = ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(label)
                            .font(GraphiteTheme::display_font(11.0))
                            .extra_letter_spacing(1.2)
                            .color(GraphiteTheme::INK),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .rounding(GraphiteTheme::RADIUS_NONE)
                    .min_size(Vec2::new(tab_w, 26.0)),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if active {
                ui.painter().line_segment(
                    [
                        Pos2::new(resp.rect.min.x + 4.0, resp.rect.max.y),
                        Pos2::new(resp.rect.max.x - 4.0, resp.rect.max.y),
                    ],
                    Stroke::new(2.0_f32, GraphiteTheme::INK),
                );
            }
            if resp.clicked() {
                state.menu_tab = tab;
            }
        }
    });

    child.add_space(2.0);
    child.separator();
    child.add_space(2.0);

    egui::ScrollArea::vertical()
        .id_salt("vividex_menu_scroll")
        .show(&mut child, |ui| {
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(3.0, 2.0))
                .show(ui, |ui| match state.menu_tab {
            MenuTab::Subtitles => {
                section_label(ui, "SUBTITLE TRACKS (J)");
                if state.sub_tracks.is_empty() {
                    ui.label(
                        egui::RichText::new("No subtitle tracks")
                            .size(11.5)
                            .color(GraphiteTheme::MUTED),
                    );
                } else {
                    let off_active = !state.sub_visible || state.sub_tracks.iter().all(|t| !t.selected);
                    if menu_row(ui, "Off", None, off_active) {
                        state.sub_visible = false;
                        for t in &mut state.sub_tracks {
                            t.selected = false;
                        }
                        out.commands.push(Command::SetSubTrack(None));
                    }
                    let mut picked = None;
                    for t in &state.sub_tracks {
                        let active = state.sub_visible && t.selected;
                        if menu_row(ui, &t.display_label(), None, active) {
                            picked = Some(t.id);
                        }
                    }
                    if let Some(id) = picked {
                        state.sub_visible = true;
                        for t in &mut state.sub_tracks {
                            t.selected = t.id == id;
                        }
                        out.commands.push(Command::SetSubTrack(Some(id)));
                    }
                }
                ui.add_space(6.0);
                if menu_row(ui, "Load external subtitle", Some("Ctrl+S"), false) {
                    out.commands.push(Command::OpenSubtitleDialog);
                    state.menu_open = false;
                }
                ui.add_space(8.0);
                section_label(ui, "SUBTITLE DELAY");
                ui.horizontal_wrapped(|ui| {
                    for &(val, label) in SUB_DELAY_PRESETS {
                        let active = (state.current_sub_delay - val).abs() < 0.03;
                        if chip_btn(ui, label, active) {
                            state.current_sub_delay = val;
                            out.commands.push(Command::SetSubDelay(val));
                        }
                    }
                });
                ui.add_space(8.0);
                section_label(ui, "SUBTITLE SIZE (Shift+Z/X)");
                ui.horizontal_wrapped(|ui| {
                    for &(val, label) in SUB_SCALE_PRESETS {
                        let active = (state.current_sub_scale - val).abs() < 0.04;
                        if chip_btn(ui, label, active) {
                            state.current_sub_scale = val;
                            out.commands.push(Command::SetSubScale(val));
                        }
                    }
                });
                ui.add_space(8.0);
                section_label(ui, "SUBTITLE POSITION (Alt+Up/Down)");
                ui.horizontal_wrapped(|ui| {
                    for &(pos, label) in SUB_POS_PRESETS {
                        let active = (state.sub_pos - pos).abs() <= 4;
                        if chip_btn(ui, label, active) {
                            state.sub_pos = pos;
                            out.commands.push(Command::SetSubPos(pos));
                        }
                    }
                });
                ui.add_space(6.0);
                if menu_row(ui, "Background box", None, state.sub_box) {
                    state.sub_box = !state.sub_box;
                    out.commands.push(Command::ToggleSubBox);
                }
            }
            MenuTab::Audio => {
                section_label(ui, "AUDIO TRACKS (B)");
                if state.audio_tracks.is_empty() {
                    ui.label(
                        egui::RichText::new("No audio tracks")
                            .size(11.5)
                            .color(GraphiteTheme::MUTED),
                    );
                } else {
                    let mut picked = None;
                    for t in &state.audio_tracks {
                        if menu_row(ui, &t.display_label(), None, t.selected) {
                            picked = Some(t.id);
                        }
                    }
                    if let Some(id) = picked {
                        for t in &mut state.audio_tracks {
                            t.selected = t.id == id;
                        }
                        out.commands.push(Command::SetAudioTrack(id));
                    }
                }
                ui.add_space(6.0);
                if menu_row(ui, if state.muted { "Unmute" } else { "Mute" }, Some("M"), state.muted) {
                    out.commands.push(Command::ToggleMute);
                }
                ui.add_space(8.0);
                section_label(ui, "AUDIO DELAY");
                ui.horizontal_wrapped(|ui| {
                    for &(val, label) in AUDIO_DELAY_PRESETS {
                        let active = (state.audio_delay - val).abs() < 0.03;
                        if chip_btn(ui, label, active) {
                            state.audio_delay = val;
                            out.commands.push(Command::SetAudioDelay(val));
                        }
                    }
                });
                ui.add_space(8.0);
                section_label(ui, "CROSSFEED & SURROUND (N)");
                for p in AUDIO_PROFILES {
                    let active = state.current_audio_profile == p.id;
                    if menu_row(ui, p.label, None, active) {
                        state.current_audio_profile = p.id.to_string();
                        out.commands.push(Command::SetAudioProfile(p.id));
                    }
                }
            }
            MenuTab::Video => {
                section_label(ui, "SPEED ([ / ] / BS)");
                ui.horizontal_wrapped(|ui| {
                    for &(spd, label) in SPEED_PRESETS {
                        let active = (state.speed - spd).abs() < 0.03;
                        if chip_btn(ui, label, active) {
                            state.speed = spd;
                            out.commands.push(Command::SetSpeed(spd));
                        }
                    }
                });
                ui.add_space(6.0);
                if menu_row(ui, &format!("Repeat: {}", state.repeat_label), Some("L"), state.repeat_label != "Off") {
                    out.commands.push(Command::CycleRepeatMode);
                }
                ui.add_space(8.0);
                section_label(ui, "ASPECT RATIO");
                ui.horizontal_wrapped(|ui| {
                    for &(id, label) in ASPECT_RATIO_PRESETS {
                        let active = state.aspect_ratio == id;
                        if chip_btn(ui, label, active) {
                            state.aspect_ratio = id.to_string();
                            out.commands.push(Command::SetAspectRatio(id));
                        }
                    }
                });
                ui.add_space(8.0);
                section_label(ui, "TONE-MAPPING (T)");
                for opt in TONE_MAPPING_OPTIONS {
                    let active = state.current_tone_mapping == opt.id;
                    if menu_row(ui, opt.label, None, active) {
                        state.current_tone_mapping = opt.id.to_string();
                        out.commands.push(Command::SetToneMapping(opt.id));
                    }
                }
                ui.add_space(8.0);
                section_label(ui, "HDR CONTRAST RECOVERY");
                ui.horizontal_wrapped(|ui| {
                    for lvl in CONTRAST_RECOVERY_LEVELS {
                        let active = (state.current_contrast_recovery - lvl.value).abs() < 0.05;
                        if chip_btn(ui, lvl.label, active) {
                            state.current_contrast_recovery = lvl.value;
                            out.commands.push(Command::SetContrastRecovery(lvl.value));
                        }
                    }
                });
                ui.add_space(8.0);
                section_label(ui, "COLOR ADJUSTMENTS");
                let mut eq_changed = false;
                eq_changed |= eq_slider(ui, "Brightness", &mut state.brightness);
                eq_changed |= eq_slider(ui, "Contrast", &mut state.contrast);
                eq_changed |= eq_slider(ui, "Saturation", &mut state.saturation);
                eq_changed |= eq_slider(ui, "Gamma", &mut state.gamma);
                if eq_changed {
                    out.commands.push(Command::SetColorEq {
                        brightness: state.brightness,
                        contrast: state.contrast,
                        saturation: state.saturation,
                        gamma: state.gamma,
                    });
                }
                if state.brightness != 0 || state.contrast != 0 || state.saturation != 0 || state.gamma != 0 {
                    if chip_btn(ui, "Reset Color", false) {
                        state.brightness = 0;
                        state.contrast = 0;
                        state.saturation = 0;
                        state.gamma = 0;
                        out.commands.push(Command::ResetColorEq);
                    }
                }
                ui.add_space(8.0);
                section_label(ui, "ZOOM & CROP (E / Q / R)");
                let cur_scale = scale_from_zoom(state.current_zoom);
                ui.horizontal_wrapped(|ui| {
                    for zp in ZOOM_PRESETS {
                        let short = match zp.scale {
                            s if (s - 1.0).abs() < 0.01 => "100%",
                            s if (s - 1.1).abs() < 0.01 => "110%",
                            s if (s - 1.2).abs() < 0.01 => "120%",
                            s if (s - 1.344).abs() < 0.01 => "134% Fill",
                            _ => "150%",
                        };
                        let active = (cur_scale - zp.scale).abs() < 0.04;
                        if chip_btn(ui, short, active) {
                            state.current_zoom = zp.scale.log2();
                            out.commands.push(Command::SetZoomScale(zp.scale));
                        }
                    }
                });
                ui.add_space(6.0);
                if menu_row(ui, "Stats overlay", Some("I"), state.stats_open) {
                    out.commands.push(Command::ToggleStatsOverlay { detailed: false });
                }
                if menu_row(ui, "Take screenshot", Some("S"), false) {
                    out.commands.push(Command::TakeScreenshot);
                    state.menu_open = false;
                }
            }
            MenuTab::Stream => {
                if menu_row(ui, "Open local file", Some("O"), false) {
                    out.commands.push(Command::OpenFileDialog);
                    state.menu_open = false;
                }
                if menu_row(ui, "Open stream URL", Some("U"), false) {
                    out.commands.push(Command::OpenUrlDialog);
                    state.menu_open = false;
                }
                if !state.recent_files.is_empty() {
                    ui.add_space(8.0);
                    section_label(ui, "RECENT FILES");
                    let mut load_target = None;
                    for item in state.recent_files.iter().take(6) {
                        let lbl = recent_display_label(item);
                        if menu_row(ui, &lbl, None, false) {
                            load_target = Some(item.clone());
                        }
                    }
                    if let Some(target) = load_target {
                        out.commands.push(Command::Load(target));
                        state.menu_open = false;
                    }
                }
                ui.add_space(8.0);
                section_label(ui, "STREAM QUALITY (U)");
                for q in STREAM_QUALITY_PRESETS {
                    let active = state.current_ytdl_format == q.format;
                    if menu_row(ui, q.label, None, active) {
                        state.current_ytdl_format = q.format.to_string();
                        out.commands.push(Command::SetStreamQuality(q.format));
                    }
                }
            }
        });
        });
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(GraphiteTheme::display_font(10.0))
            .extra_letter_spacing(1.2)
            .color(GraphiteTheme::INK),
    );
}

/// Sharp left-aligned menu row with a 3px blue active bar (no missing Unicode dot glyphs).
fn menu_row(ui: &mut egui::Ui, label: &str, shortcut: Option<&str>, active: bool) -> bool {
    let desired = Vec2::new(ui.available_width(), 26.0);
    let (row_rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    let bg = if active {
        GraphiteTheme::SURFACE_CARD
    } else if resp.hovered() {
        GraphiteTheme::SURFACE_ELEVATED
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(row_rect, GraphiteTheme::RADIUS_NONE, bg);

    if active {
        ui.painter().rect_filled(
            Rect::from_min_size(row_rect.min, Vec2::new(3.0, row_rect.height())),
            GraphiteTheme::RADIUS_NONE,
            GraphiteTheme::STRIPE_BLUE,
        );
    }

    let text_color = if active || resp.hovered() {
        GraphiteTheme::INK
    } else {
        GraphiteTheme::BODY_STRONG
    };
    let right_pad = if shortcut.is_some() { 58.0 } else { 12.0 };
    let max_label_w = (row_rect.width() - 12.0 - right_pad).max(40.0);
    let mut job = egui::text::LayoutJob::single_section(
        label.to_string(),
        egui::TextFormat {
            font_id: FontId::proportional(12.0),
            color: text_color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_label_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        Pos2::new(row_rect.min.x + 12.0, row_rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );

    if let Some(sc) = shortcut {
        ui.painter().text(
            Pos2::new(row_rect.max.x - 10.0, row_rect.center().y),
            Align2::RIGHT_CENTER,
            sc,
            FontId::monospace(10.5),
            GraphiteTheme::MUTED,
        );
    }

    resp.clicked()
}

fn chip_btn(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(11.0)
                .color(if active { GraphiteTheme::INK } else { GraphiteTheme::BODY }),
        )
        .fill(if active { GraphiteTheme::SURFACE_ELEVATED } else { GraphiteTheme::SURFACE_SOFT })
        .stroke(Stroke::new(1.0_f32, if active { GraphiteTheme::INK } else { GraphiteTheme::HAIRLINE }))
        .rounding(GraphiteTheme::RADIUS_NONE)
        .min_size(Vec2::new(0.0, 24.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

fn draw_fullscreen_icon(painter: &egui::Painter, c: Pos2, fullscreen: bool, stroke: Stroke) {
    let d = 5.5;
    let l = 3.5;
    if fullscreen {
        // Exit fullscreen (inward corners)
        let pts = [
            (Pos2::new(c.x - d, c.y - 2.0), Pos2::new(c.x - 2.0, c.y - 2.0), Pos2::new(c.x - 2.0, c.y - d)),
            (Pos2::new(c.x + d, c.y - 2.0), Pos2::new(c.x + 2.0, c.y - 2.0), Pos2::new(c.x + 2.0, c.y - d)),
            (Pos2::new(c.x - d, c.y + 2.0), Pos2::new(c.x - 2.0, c.y + 2.0), Pos2::new(c.x - 2.0, c.y + d)),
            (Pos2::new(c.x + d, c.y + 2.0), Pos2::new(c.x + 2.0, c.y + 2.0), Pos2::new(c.x + 2.0, c.y + d)),
        ];
        for (a, b, e) in pts {
            painter.line_segment([a, b], stroke);
            painter.line_segment([b, e], stroke);
        }
    } else {
        // Enter fullscreen (outward corners)
        let pts = [
            (Pos2::new(c.x - d, c.y - d + l), Pos2::new(c.x - d, c.y - d), Pos2::new(c.x - d + l, c.y - d)),
            (Pos2::new(c.x + d - l, c.y - d), Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d, c.y - d + l)),
            (Pos2::new(c.x - d, c.y + d - l), Pos2::new(c.x - d, c.y + d), Pos2::new(c.x - d + l, c.y + d)),
            (Pos2::new(c.x + d - l, c.y + d), Pos2::new(c.x + d, c.y + d), Pos2::new(c.x + d, c.y + d - l)),
        ];
        for (a, b, e) in pts {
            painter.line_segment([a, b], stroke);
            painter.line_segment([b, e], stroke);
        }
    }
}

fn eq_slider(ui: &mut egui::Ui, label: &str, value: &mut i64) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(11.0)
                .color(GraphiteTheme::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{:+}", *value))
                    .font(FontId::monospace(10.5))
                    .color(GraphiteTheme::INK),
            );
            let mut v = *value;
            if ui
                .add(
                    egui::Slider::new(&mut v, -100..=100)
                        .show_value(false)
                        .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.4 }),
                )
                .changed()
            {
                *value = v;
                changed = true;
            }
        });
    });
    changed
}

fn draw_pin_icon(painter: &egui::Painter, c: Pos2, active: bool, color: Color32) {
    let stroke = Stroke::new(1.25_f32, color);
    let head = Rect::from_center_size(Pos2::new(c.x, c.y - 3.5), Vec2::new(7.0, 4.0));
    if active {
        painter.rect_filled(head, GraphiteTheme::RADIUS_NONE, color);
    } else {
        painter.rect_stroke(head, GraphiteTheme::RADIUS_NONE, stroke);
    }
    painter.line_segment([Pos2::new(c.x - 4.5, c.y + 0.5), Pos2::new(c.x + 4.5, c.y + 0.5)], stroke);
    painter.line_segment([Pos2::new(c.x, c.y + 0.5), Pos2::new(c.x, c.y + 5.5)], stroke);
}

fn draw_camera_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.2_f32, color);
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + 1.0), Vec2::new(13.0, 9.0));
    painter.rect_stroke(body, GraphiteTheme::RADIUS_NONE, stroke);
    painter.line_segment(
        [Pos2::new(c.x - 3.0, c.y - 3.5), Pos2::new(c.x - 2.0, c.y - 5.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - 2.0, c.y - 5.5), Pos2::new(c.x + 2.0, c.y - 5.5)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + 2.0, c.y - 5.5), Pos2::new(c.x + 3.0, c.y - 3.5)],
        stroke,
    );
    painter.circle_stroke(Pos2::new(c.x, c.y + 1.0), 2.3, stroke);
}

fn draw_gear_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.2_f32, color);
    let r_inner = 2.6_f32;
    let r_ring = 4.6_f32;
    let r_tooth = 6.2_f32;
    painter.circle_stroke(c, r_inner, stroke);
    painter.circle_stroke(c, r_ring, stroke);
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(ang.cos(), ang.sin());
        painter.line_segment([c + dir * r_ring, c + dir * r_tooth], stroke);
    }
}

fn draw_volume_icon(painter: &egui::Painter, c: Pos2, muted: bool, color: Color32) {
    let speaker = vec![
        Pos2::new(c.x - 6.0, c.y - 2.5),
        Pos2::new(c.x - 3.0, c.y - 2.5),
        Pos2::new(c.x + 0.5, c.y - 5.5),
        Pos2::new(c.x + 0.5, c.y + 5.5),
        Pos2::new(c.x - 3.0, c.y + 2.5),
        Pos2::new(c.x - 6.0, c.y + 2.5),
    ];
    painter.add(Shape::convex_polygon(speaker, color, Stroke::NONE));
    let stroke = Stroke::new(1.3_f32, color);
    if muted {
        painter.line_segment([Pos2::new(c.x + 2.5, c.y - 2.5), Pos2::new(c.x + 6.5, c.y + 2.5)], stroke);
        painter.line_segment([Pos2::new(c.x + 6.5, c.y - 2.5), Pos2::new(c.x + 2.5, c.y + 2.5)], stroke);
    } else {
        painter.line_segment([Pos2::new(c.x + 3.0, c.y - 2.5), Pos2::new(c.x + 3.0, c.y + 2.5)], stroke);
        painter.line_segment([Pos2::new(c.x + 5.8, c.y - 4.5), Pos2::new(c.x + 5.8, c.y + 4.5)], stroke);
    }
}
