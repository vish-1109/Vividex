//! Top-level Vividex application implementing the pure minimal mpv-native UI.

use crate::mpv::{MpvClient, MpvEvent, MpvRenderContext};
use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Stroke, Vec2};
use glow::HasContext;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct VividexApp {
    client: Arc<MpvClient>,
    render_ctx: Arc<Mutex<Option<MpvRenderContext>>>,
    current_file: Option<PathBuf>,
    pending_file: Option<PathBuf>,
    fullscreen: bool,
    maximized: bool,
    last_title: String,
    last_mouse_pos: Option<(i32, i32)>,
    last_mouse_activity: Instant,
}

impl VividexApp {
    pub fn new(initial_file: Option<PathBuf>) -> Result<Self, String> {
        let client = Arc::new(MpvClient::new()?);
        let render_ctx = Arc::new(Mutex::new(None));

        Ok(Self {
            client,
            render_ctx,
            current_file: None,
            pending_file: initial_file,
            fullscreen: false,
            maximized: false,
            last_title: "Vividex".to_string(),
            last_mouse_pos: None,
            last_mouse_activity: Instant::now(),
        })
    }

    pub fn is_subtitle_file(path: &Path) -> bool {
        static SUB_EXTS: &[&str] = &[
            "srt", "ass", "ssa", "sub", "vtt", "idx", "sup", "smi", "sami", "rt", "txt", "lrc",
        ];
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| SUB_EXTS.contains(&ext.to_lowercase().as_str()))
            .unwrap_or(false)
    }

    pub fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open Video File")
            .add_filter(
                "Video Files",
                &["mkv", "mp4", "webm", "avi", "mov", "ts", "m4v", "flv", "wmv", "mpg", "mpeg", "vob", "iso"],
            )
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.load_media(path);
        }
    }

    pub fn open_subtitle_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Select Subtitle File")
            .add_filter(
                "Subtitle Files",
                &[
                    "srt", "ass", "ssa", "sub", "vtt", "idx", "sup", "smi", "sami", "rt", "txt", "lrc",
                ],
            )
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.load_subtitle(path);
        }
    }

    pub fn load_subtitle(&mut self, path: PathBuf) {
        let path_str = path.to_string_lossy().to_string();
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "external".to_string());

        if let Err(e) = self.client.command(&["sub-add", &path_str, "select"]) {
            eprintln!("[Vividex] Failed to load subtitle '{}': {}", path_str, e);
            let err_msg = format!("Failed to load subtitle: {}", e);
            let _ = self.client.command(&["show-text", &err_msg, "3000"]);
        } else {
            let _ = self.client.set_property_bool("sub-visibility", true);
            let msg = format!("Subtitle Loaded: {}", file_name);
            let _ = self.client.command(&["show-text", &msg, "3000"]);
        }
    }

    pub fn load_media(&mut self, path: PathBuf) {
        if let Some(path_str) = path.to_str() {
            // Save watch-later state of previously active video before loading new one
            if !self.client.get_idle_active() {
                let _ = self.client.command(&["write-watch-later-config"]);
            }
            if let Err(e) = self.client.load_file(path_str) {
                eprintln!("[Vividex] Failed to load file '{}': {}", path_str, e);
            } else {
                self.current_file = Some(path);
            }
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        // Space: Toggle Play/Pause
        if ctx.input(|i| i.key_pressed(Key::Space)) {
            self.client.toggle_pause();
        }

        // Left / Right arrow: Seek -5s / +5s (or -30s / +30s with Shift)
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
            if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["keypress", "Shift+LEFT"]);
            } else {
                let _ = self.client.command(&["keypress", "LEFT"]);
            }
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
            if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["keypress", "Shift+RIGHT"]);
            } else {
                let _ = self.client.command(&["keypress", "RIGHT"]);
            }
        }

        // Up / Down arrow: Seek -60s / +60s
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            let _ = self.client.command(&["keypress", "UP"]);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
            let _ = self.client.command(&["keypress", "DOWN"]);
        }

        // 9 / 0: Volume down / up
        if ctx.input(|i| i.key_pressed(Key::Num9)) {
            let _ = self.client.command(&["keypress", "9"]);
        }
        if ctx.input(|i| i.key_pressed(Key::Num0)) {
            let _ = self.client.command(&["keypress", "0"]);
        }

        // M: Mute toggle
        if ctx.input(|i| i.key_pressed(Key::M)) {
            let _ = self.client.command(&["keypress", "m"]);
        }

        // [ / ]: Playback speed decrease / increase
        if ctx.input(|i| i.key_pressed(Key::OpenBracket)) {
            let _ = self.client.command(&["keypress", "["]);
        }
        if ctx.input(|i| i.key_pressed(Key::CloseBracket)) {
            let _ = self.client.command(&["keypress", "]"]);
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            let _ = self.client.command(&["keypress", "BS"]);
        }

        // V: Cycle subtitle visibility
        if ctx.input(|i| i.key_pressed(Key::V)) {
            let _ = self.client.command(&["keypress", "v"]);
        }

        // J: Cycle subtitle tracks
        if ctx.input(|i| i.key_pressed(Key::J)) {
            if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["keypress", "Shift+J"]);
            } else {
                let _ = self.client.command(&["keypress", "j"]);
            }
        }

        // Ctrl+S or Alt+S: Open subtitle file dialog
        if (ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt)) && ctx.input(|i| i.key_pressed(Key::S)) {
            self.open_subtitle_dialog();
        }

        // Z: Subtitle delay -100ms (Shift+Z: scale -10%, Ctrl+Z: reset delay)
        if ctx.input(|i| i.key_pressed(Key::Z)) {
            if ctx.input(|i| i.modifiers.ctrl) {
                let _ = self.client.command(&["set", "sub-delay", "0"]);
                let _ = self.client.command(&["show-text", "Sub delay: 0 ms (Reset)", "2000"]);
            } else if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["add", "sub-scale", "-0.1"]);
            } else {
                let _ = self.client.command(&["add", "sub-delay", "-0.1"]);
            }
        }

        // X: Subtitle delay +100ms (Shift+X: scale +10%, Ctrl+X: reset delay)
        if ctx.input(|i| i.key_pressed(Key::X)) {
            if ctx.input(|i| i.modifiers.ctrl) {
                let _ = self.client.command(&["set", "sub-delay", "0"]);
                let _ = self.client.command(&["show-text", "Sub delay: 0 ms (Reset)", "2000"]);
            } else if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["add", "sub-scale", "0.1"]);
            } else {
                let _ = self.client.command(&["add", "sub-delay", "0.1"]);
            }
        }

        // Alt+Up / Alt+Down: Move subtitles vertically (sub-pos)
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowUp)) {
            let _ = self.client.command(&["add", "sub-pos", "-1"]);
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowDown)) {
            let _ = self.client.command(&["add", "sub-pos", "1"]);
        }

        // B: Cycle audio tracks
        if ctx.input(|i| i.key_pressed(Key::B)) {
            let _ = self.client.command(&["keypress", "#"]);
        }

        // I: Toggle mpv stats overlay
        if ctx.input(|i| i.key_pressed(Key::I)) {
            if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["keypress", "I"]);
            } else {
                let _ = self.client.command(&["keypress", "i"]);
            }
        }

        // T: Cycle Tone-Mapping Curve (Mobius -> Hable -> Reinhard -> BT.2446a)
        if ctx.input(|i| i.key_pressed(Key::T)) {
            let _ = self.client.command(&["script-binding", "vividex_menu/cycle-tone-mapping"]);
        }

        // N or C: Cycle Cinema Audio Profiles (Pure -> Dialogue Boost -> Dynamic Normalizer -> JBL Cinema Impact)
        if ctx.input(|i| i.key_pressed(Key::N) || i.key_pressed(Key::C)) {
            if ctx.input(|i| i.modifiers.shift) {
                let _ = self.client.command(&["script-binding", "vividex_menu/select-audio-profile"]);
            } else {
                let _ = self.client.command(&["script-binding", "vividex_menu/cycle-audio-profile"]);
            }
        }

        // F or F11: Fullscreen toggle
        if ctx.input(|i| i.key_pressed(Key::F11) || i.key_pressed(Key::F)) {
            self.toggle_fullscreen(ctx);
        }

        // Escape: Exit fullscreen if currently fullscreen
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.fullscreen {
            self.toggle_fullscreen(ctx);
        }

        // O: Open file dialog
        if ctx.input(|i| i.key_pressed(Key::O)) {
            self.open_file_dialog();
        }

        // E: QMPlay2 Zoom in (Crop letterbox black bars)
        if ctx.input(|i| i.key_pressed(Key::E)) {
            let _ = self.client.command(&["script-binding", "vividex_menu/zoom-in"]);
        }

        // Q: QMPlay2 Zoom out (when Ctrl is not held)
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::Q)) {
            let _ = self.client.command(&["script-binding", "vividex_menu/zoom-out"]);
        }

        // R or Ctrl+0: Reset zoom to 100%
        if ctx.input(|i| i.key_pressed(Key::R) || (i.modifiers.ctrl && i.key_pressed(Key::Num0))) {
            let _ = self.client.command(&["script-binding", "vividex_menu/zoom-reset"]);
        }

        // Ctrl+Q: Quit player
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::Q)) {
            let _ = self.client.command(&["write-watch-later-config"]);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        let _ = self.client.set_property_bool("fullscreen", self.fullscreen);
    }

    fn render_idle_screen(&mut self, ui: &mut egui::Ui, rect: Rect, ctx: &egui::Context) {
        let center = rect.center();
        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if is_hovering {
            // Drag-over active target with cyan glow
            let drop_box = rect.shrink(32.0);
            ui.painter().rect_filled(drop_box, 16.0, Color32::from_rgba_unmultiplied(14, 165, 233, 28));
            ui.painter().rect_stroke(
                drop_box,
                16.0,
                Stroke::new(2.5, Color32::from_rgb(56, 189, 248)),
            );

            let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(drop_box));
            child_ui.vertical_centered(|ui| {
                ui.add_space(drop_box.height() * 0.36);
                ui.label(
                    egui::RichText::new("📥")
                        .size(46.0)
                        .color(Color32::from_rgb(56, 189, 248)),
                );
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Drop video to play immediately")
                        .size(20.0)
                        .strong()
                        .color(Color32::from_rgb(240, 249, 255)),
                );
            });
            return;
        }

        // Clean Glassmorphic Hero Card
        let card_size = Vec2::new(450.0, 232.0);
        let card_rect = Rect::from_center_size(center, card_size);

        // Card background & subtle border
        ui.painter().rect_filled(
            card_rect,
            16.0,
            Color32::from_rgba_unmultiplied(14, 17, 26, 245),
        );
        ui.painter().rect_stroke(
            card_rect,
            16.0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(59, 130, 246, 60)),
        );

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect));
        let mut btn_bottom = card_rect.min.y + 176.0;

        child_ui.vertical_centered(|ui| {
            // Emblem squircle at top
            let icon_rect = Rect::from_center_size(
                Pos2::new(center.x, card_rect.min.y + 42.0),
                Vec2::new(44.0, 44.0),
            );
            ui.painter().rect_filled(icon_rect, 12.0, Color32::from_rgb(20, 26, 40));
            ui.painter().rect_stroke(
                icon_rect,
                12.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(59, 130, 246, 140)),
            );
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "▶",
                egui::FontId::proportional(19.0),
                Color32::from_rgb(56, 189, 248),
            );

            // Balanced vertical gap between logo squircle and VIVIDEX title
            ui.add_space(72.0);

            // App branding
            ui.label(
                egui::RichText::new("V I V I D E X")
                    .size(19.0)
                    .strong()
                    .color(Color32::from_rgb(248, 250, 252)),
            );
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new("Hardware-Accelerated Player")
                    .size(12.0)
                    .color(Color32::from_rgb(148, 163, 184)),
            );
            ui.add_space(16.0);

            // Sleek CTA Button
            let btn = egui::Button::new(
                egui::RichText::new("📂  Choose Video File")
                    .size(13.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(37, 99, 235))
            .stroke(Stroke::new(1.0, Color32::from_rgb(59, 130, 246)))
            .rounding(egui::Rounding::same(18.0))
            .min_size(Vec2::new(210.0, 36.0));

            let btn_response = ui.add(btn);
            btn_bottom = btn_response.rect.max.y;

            if btn_response.clicked() {
                self.open_file_dialog();
            }
        });

        // 2. Mathematically pixel-perfect centered shortcut chips placed cleanly below button
        let chips = [
            ("O", "Open"),
            ("Space", "Pause"),
            ("F", "Fullscreen"),
            ("I", "Stats"),
        ];

        let font_badge = egui::FontId::proportional(10.5);
        let font_label = egui::FontId::proportional(11.0);
        let color_key = Color32::from_rgb(226, 232, 240);
        let color_label = Color32::from_rgb(148, 163, 184);
        let color_bullet = Color32::from_rgb(71, 85, 105);

        let painter = ui.painter();

        struct ChipLayout<'a> {
            key: &'a str,
            label: &'a str,
            badge_w: f32,
            total_w: f32,
        }

        let mut chip_layouts = Vec::new();
        let mut total_row_w = 0.0;
        let bullet_spacing = 8.0;
        let bullet_w = painter
            .layout_no_wrap("•".to_string(), font_label.clone(), color_bullet)
            .size()
            .x;

        for (i, (key, label)) in chips.iter().enumerate() {
            let key_w = painter
                .layout_no_wrap(key.to_string(), font_badge.clone(), color_key)
                .size()
                .x;
            let badge_w = key_w + 12.0; // 6px left and right padding
            let label_w = painter
                .layout_no_wrap(label.to_string(), font_label.clone(), color_label)
                .size()
                .x;
            let total_w = badge_w + 5.0 + label_w; // 5px between badge and text

            chip_layouts.push(ChipLayout {
                key,
                label,
                badge_w,
                total_w,
            });

            total_row_w += total_w;
            if i < chips.len() - 1 {
                total_row_w += bullet_spacing * 2.0 + bullet_w;
            }
        }

        // Exact 15px gap below Choose Video File button
        let row_y = btn_bottom + 15.0 + 8.5;
        let mut cursor_x = center.x - (total_row_w / 2.0);

        for (i, chip) in chip_layouts.iter().enumerate() {
            // Badge background & subtle outline
            let badge_rect = Rect::from_min_size(
                Pos2::new(cursor_x, row_y - 8.0),
                Vec2::new(chip.badge_w, 17.0),
            );
            painter.rect_filled(badge_rect, 4.0, Color32::from_rgb(28, 34, 48));
            painter.rect_stroke(badge_rect, 4.0, Stroke::new(1.0, Color32::from_rgb(51, 65, 85)));

            // Key text
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                chip.key,
                font_badge.clone(),
                color_key,
            );

            // Label text
            let label_pos = Pos2::new(cursor_x + chip.badge_w + 5.0, row_y + 0.5);
            painter.text(
                label_pos,
                egui::Align2::LEFT_CENTER,
                chip.label,
                font_label.clone(),
                color_label,
            );

            cursor_x += chip.total_w;

            // Bullet separator
            if i < chip_layouts.len() - 1 {
                cursor_x += bullet_spacing;
                let bullet_pos = Pos2::new(cursor_x + bullet_w / 2.0, row_y + 0.5);
                painter.text(
                    bullet_pos,
                    egui::Align2::CENTER_CENTER,
                    "•",
                    font_label.clone(),
                    color_bullet,
                );
                cursor_x += bullet_w + bullet_spacing;
            }
        }
    }
}

impl eframe::App for VividexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Enforce Graphite dark theme styling
        GraphiteTheme::apply(ctx);

        // Handle mpv keyboard shortcuts
        self.handle_keyboard_shortcuts(ctx);

        // Poll mpv internal events (handle shutdown or client script messages)
        let events = self.client.poll_events();
        for event in events {
            match event {
                MpvEvent::Shutdown => {
                    let _ = self.client.command(&["write-watch-later-config"]);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                MpvEvent::ClientMessage(args) => {
                    if let Some(cmd) = args.first() {
                        if cmd == "vividex-open-subtitles" {
                            self.open_subtitle_dialog();
                        }
                    }
                }
                _ => {}
            }
        }

        // Sync minimize state from mpv window controls
        if self.client.get_property_bool("window-minimized") {
            let _ = self.client.set_property_bool("window-minimized", false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Sync maximize state from mpv window controls
        let mpv_max = self.client.get_property_bool("window-maximized");
        if mpv_max != self.maximized {
            self.maximized = mpv_max;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
        }

        // Bidirectional sync between mpv (e.g. clicked OSC fullscreen button) and eframe window
        let mpv_fs = self.client.get_property_bool("fullscreen");
        if mpv_fs != self.fullscreen {
            self.fullscreen = mpv_fs;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }

        // Check if mpv render update callback signaled a new frame
        let needs_repaint = {
            let guard = self.render_ctx.lock().unwrap();
            guard.as_ref().map_or(false, |r| r.check_and_clear_repaint())
        };

        if needs_repaint {
            ctx.request_repaint();
        } else if !self.client.get_idle_active() && !self.client.get_paused() {
            // Video is playing, but no new frame was decoded this cycle.
            // Sleep 1ms to yield the CPU and prevent busy-spinning against the 75Hz display refresh.
            std::thread::sleep(Duration::from_millis(1));
        }

        // Handle file drop onto player window
        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped_files.is_empty() {
            let mut video_path = None;
            let mut sub_path = None;

            for file in dropped_files {
                if let Some(path) = file.path {
                    if Self::is_subtitle_file(&path) {
                        if sub_path.is_none() {
                            sub_path = Some(path);
                        }
                    } else if video_path.is_none() {
                        video_path = Some(path);
                    }
                }
            }

            if let Some(v_path) = video_path {
                self.load_media(v_path);
                if let Some(s_path) = sub_path {
                    self.load_subtitle(s_path);
                }
            } else if let Some(s_path) = sub_path {
                if self.client.get_idle_active() {
                    let _ = self.client.command(&[
                        "show-text",
                        "Please open a video before loading subtitles",
                        "3000",
                    ]);
                } else {
                    self.load_subtitle(s_path);
                }
            }
        }

        // If render context is created and there is a pending file from CLI, load it now!
        let has_render_ctx = {
            let guard = self.render_ctx.lock().unwrap();
            guard.is_some()
        };
        if has_render_ctx {
            if let Some(path) = self.pending_file.take() {
                self.load_media(path);
            }
        }

        // Dynamic window title matching native mpv
        let target_title = if let Some(title) = self.client.get_media_title() {
            title
        } else if let Some(ref path) = self.current_file {
            path.file_name().map_or_else(
                || "Vividex".to_string(),
                |n| n.to_string_lossy().to_string(),
            )
        } else {
            "Vividex".to_string()
        };

        if target_title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(target_title.clone()));
            let _ = self.client.set_property_string("title", &target_title);
            self.last_title = target_title;
        }

        // Pure edge-to-edge CentralPanel (no OS title bar, no border)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK).inner_margin(0.0))
            .show(ctx, |ui| {
                let available_size = ui.available_size();
                let (rect, response) = ui.allocate_exact_size(available_size, Sense::click_and_drag());

                let ppp = ctx.pixels_per_point();
                let mut edge_resize_cursor = None;

                // Mouse interaction & edge resizing / dragging for borderless window
                if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                    let px_x = ((pos.x - rect.min.x) * ppp).round() as i32;
                    let px_y = ((pos.y - rect.min.y) * ppp).round() as i32;

                    // Forward mouse position to mpv OSC only on movement
                    if self.last_mouse_pos != Some((px_x, px_y)) {
                        self.last_mouse_pos = Some((px_x, px_y));
                        let _ = self.client.command(&["mouse", &px_x.to_string(), &px_y.to_string()]);
                    }

                    // 1. Edge resizing when borderless (not fullscreen and not maximized)
                    if !self.fullscreen && !self.maximized {
                        let edge_m = 6.0;
                        let on_l = pos.x < rect.min.x + edge_m;
                        let on_r = pos.x > rect.max.x - edge_m;
                        let on_t = pos.y < rect.min.y + edge_m;
                        let on_b = pos.y > rect.max.y - edge_m;

                        let resize_dir = match (on_l, on_r, on_t, on_b) {
                            (true, false, true, false) => Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNorthWest)),
                            (false, true, true, false) => Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNorthEast)),
                            (true, false, false, true) => Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeSouthWest)),
                            (false, true, false, true) => Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeSouthEast)),
                            (true, false, false, false) => Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeWest)),
                            (false, true, false, false) => Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeEast)),
                            (false, false, true, false) => Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeNorth)),
                            (false, false, false, true) => Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeSouth)),
                            _ => None,
                        };

                        if let Some((dir, cursor)) = resize_dir {
                            edge_resize_cursor = Some(cursor);
                            if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                            }
                        }
                    }

                    // 2. Drag window by the top integrated title bar (when not fullscreen)
                    // Top bar is height 32. Right side has _ [] X (width ~90).
                    let is_window_controls = pos.y < rect.min.y + 32.0 && pos.x >= rect.max.x - 90.0;
                    if !self.fullscreen && pos.y < rect.min.y + 32.0 && !is_window_controls {
                        if ctx.input(|i| i.pointer.is_decidedly_dragging() && i.pointer.primary_down()) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                    }

                    // 3. Double click anywhere in the window (except on _ [] X controls) toggles fullscreen
                    if !is_window_controls && response.double_clicked() {
                        self.toggle_fullscreen(ctx);
                    }
                } else if self.last_mouse_pos.is_some() {
                    self.last_mouse_pos = None;
                    let _ = self.client.command(&["keypress", "MOUSE_LEAVE"]);
                }

                // Forward mouse clicks to mpv
                if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
                    let _ = self.client.command(&["keydown", "MBTN_LEFT"]);
                }
                if ctx.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
                    let _ = self.client.command(&["keyup", "MBTN_LEFT"]);
                }

                if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) {
                    let _ = self.client.command(&["keydown", "MBTN_RIGHT"]);
                }
                if ctx.input(|i| i.pointer.button_released(egui::PointerButton::Secondary)) {
                    let _ = self.client.command(&["keyup", "MBTN_RIGHT"]);
                }

                if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle)) {
                    let _ = self.client.command(&["keydown", "MBTN_MID"]);
                }
                if ctx.input(|i| i.pointer.button_released(egui::PointerButton::Middle)) {
                    let _ = self.client.command(&["keyup", "MBTN_MID"]);
                }

                // Forward scroll wheel
                let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                if scroll_y > 4.0 {
                    let _ = self.client.command(&["keypress", "WHEEL_UP"]);
                } else if scroll_y < -4.0 {
                    let _ = self.client.command(&["keypress", "WHEEL_DOWN"]);
                }

                // If mouse is moving or buttons are pressed, update activity timer & request repaint
                let pointer_active = ctx.input(|i| {
                    i.pointer.delta() != Vec2::ZERO
                        || i.pointer.any_down()
                        || i.pointer.any_pressed()
                        || i.pointer.any_released()
                });
                if pointer_active {
                    self.last_mouse_activity = Instant::now();
                    ctx.request_repaint();
                }

                // Cursor management: Edge resize cursor > Auto-hide after 1s during video playback > Default
                if let Some(cursor) = edge_resize_cursor {
                    ctx.set_cursor_icon(cursor);
                } else if !self.client.get_idle_active() {
                    let elapsed = self.last_mouse_activity.elapsed();
                    if elapsed > Duration::from_millis(1000) {
                        ctx.set_cursor_icon(egui::CursorIcon::None);
                    } else {
                        ctx.set_cursor_icon(egui::CursorIcon::Default);
                        ctx.request_repaint_after(Duration::from_millis(1000).saturating_sub(elapsed));
                    }
                } else {
                    ctx.set_cursor_icon(egui::CursorIcon::Default);
                }

                // Render OpenGL Video via PaintCallback
                let client_clone = Arc::clone(&self.client);
                let render_ctx_clone = Arc::clone(&self.render_ctx);
                let egui_ctx_clone = ctx.clone();

                let callback = egui_glow::CallbackFn::new(move |info, painter| {
                    let gl = painter.gl();

                    // Lazy initialization of MpvRenderContext on the OpenGL render thread
                    let mut guard = render_ctx_clone.lock().unwrap();
                    if guard.is_none() {
                        match unsafe { MpvRenderContext::new(client_clone.raw_handle(), egui_ctx_clone.clone()) } {
                            Ok(ctx) => {
                                *guard = Some(ctx);
                            }
                            Err(err) => {
                                eprintln!("[Vividex] Render context creation error: {}", err);
                                return;
                            }
                        }
                    }

                    if !client_clone.get_idle_active() {
                        if let Some(ref render_ctx) = *guard {
                            let bound_fbo = unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) };
                            let screen_w = info.screen_size_px[0] as i32;
                            let screen_h = info.screen_size_px[1] as i32;

                            let vp = info.viewport_in_pixels();
                            let vp_x = vp.left_px;
                            let vp_y = vp.from_bottom_px;
                            let vp_w = vp.width_px;
                            let vp_h = vp.height_px;

                            unsafe {
                                gl.viewport(vp_x, vp_y, vp_w, vp_h);
                                render_ctx.render(bound_fbo, screen_w, screen_h);
                                render_ctx.report_swap();

                                gl.enable(glow::BLEND);
                                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                                gl.disable(glow::DEPTH_TEST);
                                gl.disable(glow::CULL_FACE);
                                gl.viewport(0, 0, screen_w, screen_h);
                            }
                        }
                    }
                });

                ui.painter().add(egui::PaintCallback {
                    rect,
                    callback: Arc::new(callback),
                });

                // When idle / no media loaded: show modern, sleek glassmorphic idle screen
                if self.current_file.is_none() || self.client.get_idle_active() {
                    self.render_idle_screen(ui, rect, ctx);
                } else if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    let banner_w = 340.0;
                    let banner_h = 44.0;
                    let banner_rect = Rect::from_center_size(
                        Pos2::new(rect.center().x, rect.min.y + 60.0),
                        Vec2::new(banner_w, banner_h),
                    );
                    ui.painter().rect_filled(
                        banner_rect,
                        10.0,
                        Color32::from_rgba_unmultiplied(15, 23, 42, 230),
                    );
                    ui.painter().rect_stroke(
                        banner_rect,
                        10.0,
                        Stroke::new(1.5, Color32::from_rgb(56, 189, 248)),
                    );
                    ui.painter().text(
                        banner_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "📥 Drop subtitle or video to load",
                        egui::FontId::proportional(15.0),
                        Color32::from_rgb(240, 249, 255),
                    );
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        let _ = self.client.command(&["write-watch-later-config"]);
        {
            let mut guard = self.render_ctx.lock().unwrap();
            *guard = None;
        }
        self.client.stop();
    }
}
