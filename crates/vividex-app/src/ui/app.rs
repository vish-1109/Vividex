//! Top-level Vividex application implementing the pure minimal mpv-native UI.

use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Stroke, Vec2};
use glow::HasContext;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vividex_core::{
    config, is_network_stream, is_subtitle_file, is_txt_subtitle_drop, Command, IpcServer,
    SleepInhibitor,
};
use vividex_mpv::{MpvClient, MpvEvent, MpvRenderContext, PropertyValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Idle,
    Loading,
    Playing,
    Paused,
    Eof,
}

pub struct VividexApp {
    client: Arc<MpvClient>,
    render_ctx: Arc<Mutex<Option<MpvRenderContext>>>,
    repaint_flag: Arc<AtomicBool>,
    current_media: Option<String>,
    pending_media: Option<String>,
    state: PlaybackState,
    mpv_paused: bool,
    observed_title: Option<String>,
    pending_subtitle: Option<PathBuf>,
    fullscreen: bool,
    maximized: bool,
    last_title: String,
    last_mouse_pos: Option<(i32, i32)>,
    last_mouse_activity: Instant,
    show_url_dialog: bool,
    url_dialog_just_opened: bool,
    url_input: String,
    theme_applied: bool,
    last_error: Option<String>,
    last_term_status: Instant,
    inhibitor: SleepInhibitor,
    _ipc_server: IpcServer,
    ipc_rx: std::sync::mpsc::Receiver<String>,
}

impl VividexApp {
    pub fn new(initial_target: Option<String>, egui_ctx: egui::Context) -> Result<Self, String> {
        let wake_ctx = egui_ctx.clone();
        let (ipc_server, ipc_rx) = IpcServer::start(Arc::new(move || {
            wake_ctx.request_repaint();
        }))?;
        let client = Arc::new(MpvClient::new()?);
        let render_ctx = Arc::new(Mutex::new(None));
        let repaint_flag = Arc::new(AtomicBool::new(false));

        let settings = config::load();
        let key_map = [
            ("volume", "volume"),
            ("mute", "mute"),
            ("video_zoom", "video-zoom"),
            ("sub_scale", "sub-scale"),
            ("sub_pos", "sub-pos"),
        ];
        for (conf_key, prop_name) in key_map {
            if let Some(val) = settings.get(conf_key) {
                let _ = client.set_property_string(prop_name, val);
            }
        }

        Ok(Self {
            client,
            render_ctx,
            repaint_flag,
            current_media: None,
            pending_media: initial_target,
            state: PlaybackState::Idle,
            mpv_paused: false,
            observed_title: None,
            pending_subtitle: None,
            fullscreen: false,
            maximized: false,
            last_title: "Vividex".to_string(),
            last_mouse_pos: None,
            last_mouse_activity: Instant::now(),
            show_url_dialog: false,
            url_dialog_just_opened: false,
            url_input: String::new(),
            theme_applied: false,
            last_error: None,
            last_term_status: Instant::now(),
            inhibitor: SleepInhibitor::new(),
            _ipc_server: ipc_server,
            ipc_rx,
        })
    }

    /// Executes a typed application command (shared by keyboard shortcuts, IPC, drops, and UI controls).
    pub fn execute(&mut self, cmd: Command, ctx: &egui::Context) {
        match cmd {
            Command::Load(target) => {
                self.load_media(target);
                self.client.play();
            }
            Command::AddSubtitle(path) => self.load_subtitle(path),
            Command::TogglePause => self.client.toggle_pause(),
            Command::SeekBack { large } => {
                let key = if large { "Shift+LEFT" } else { "LEFT" };
                let _ = self.client.command(&["keypress", key]);
            }
            Command::SeekForward { large } => {
                let key = if large { "Shift+RIGHT" } else { "RIGHT" };
                let _ = self.client.command(&["keypress", key]);
            }
            Command::SeekStepBack => {
                let _ = self.client.command(&["keypress", "UP"]);
            }
            Command::SeekStepForward => {
                let _ = self.client.command(&["keypress", "DOWN"]);
            }
            Command::VolumeDown => {
                let _ = self.client.command(&["keypress", "9"]);
            }
            Command::VolumeUp => {
                let _ = self.client.command(&["keypress", "0"]);
            }
            Command::ToggleMute => {
                let _ = self.client.command(&["keypress", "m"]);
            }
            Command::SpeedDown => {
                let _ = self.client.command(&["keypress", "["]);
            }
            Command::SpeedUp => {
                let _ = self.client.command(&["keypress", "]"]);
            }
            Command::SpeedReset => {
                let _ = self.client.command(&["keypress", "BS"]);
            }
            Command::ToggleSubVisibility => {
                let _ = self.client.command(&["keypress", "v"]);
            }
            Command::CycleSubTrack { reverse } => {
                let key = if reverse { "Shift+J" } else { "j" };
                let _ = self.client.command(&["keypress", key]);
            }
            Command::SubDelayDelta(delta) => {
                let _ = self.client.command(&["add", "sub-delay", &delta.to_string()]);
            }
            Command::ResetSubDelay => {
                let _ = self.client.command(&["set", "sub-delay", "0"]);
                let _ = self.client.command(&["show-text", "Sub delay: 0 ms (Reset)", "2000"]);
            }
            Command::SubScaleDelta(delta) => {
                let _ = self.client.command(&["add", "sub-scale", &delta.to_string()]);
            }
            Command::SubPosDelta(delta) => {
                let _ = self.client.command(&["add", "sub-pos", &delta.to_string()]);
            }
            Command::CycleAudioTrack => {
                let _ = self.client.command(&["keypress", "#"]);
            }
            Command::ToggleStatsOverlay { detailed } => {
                let key = if detailed { "I" } else { "i" };
                let _ = self.client.command(&["keypress", key]);
            }
            Command::CycleToneMapping => {
                let _ = self.client.command(&["script-binding", "vividex_menu/cycle-tone-mapping"]);
            }
            Command::CycleAudioProfile => {
                let _ = self.client.command(&["script-binding", "vividex_menu/cycle-audio-profile"]);
            }
            Command::SelectAudioProfile => {
                let _ = self.client.command(&["script-binding", "vividex_menu/select-audio-profile"]);
            }
            Command::ZoomIn => {
                let _ = self.client.command(&["script-binding", "vividex_menu/zoom-in"]);
            }
            Command::ZoomOut => {
                let _ = self.client.command(&["script-binding", "vividex_menu/zoom-out"]);
            }
            Command::ZoomReset => {
                let _ = self.client.command(&["script-binding", "vividex_menu/zoom-reset"]);
            }
            Command::ToggleFullscreen => self.toggle_fullscreen(),
            Command::OpenFileDialog => self.open_file_dialog(),
            Command::OpenSubtitleDialog => self.open_subtitle_dialog(),
            Command::OpenUrlDialog => {
                if !self.show_url_dialog {
                    self.show_url_dialog = true;
                    self.url_dialog_just_opened = true;
                }
            }
            Command::Quit => {
                self.client.clear_status_line();
                let _ = self.client.command(&["write-watch-later-config"]);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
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
            self.load_media(path.to_string_lossy().to_string());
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

    pub fn load_media(&mut self, target: String) {
        self.last_error = None;
        // Save watch-later state of previously active video before loading new one
        if self.state != PlaybackState::Idle {
            self.client.clear_status_line();
            let _ = self.client.command(&["write-watch-later-config"]);
        }
        if let Err(e) = self.client.load_file(&target) {
            eprintln!("[Vividex] Failed to load media '{}': {}", target, e);
            let err_msg = format!("Failed to load media: {}", e);
            self.last_error = Some(err_msg.clone());
            let _ = self.client.command(&["show-text", &err_msg, "3000"]);
        } else {
            if is_network_stream(&target) {
                let _ = self.client.command(&["show-text", "Connecting stream...", "3000"]);
            }
            self.current_media = Some(target);
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        // If user is typing in an input box (e.g. URL dialog), do not trigger player single-key shortcuts
        if ctx.wants_keyboard_input() {
            return;
        }

        // Global Paste (Ctrl+V): instantly play any copied video link
        for event in &ctx.input(|i| i.raw.events.clone()) {
            if let egui::Event::Paste(text) = event {
                let trimmed = text.trim();
                if is_network_stream(trimmed) {
                    self.load_media(trimmed.to_string());
                    return;
                }
            }
        }

        // U: Open URL / stream dialog
        if ctx.input(|i| i.key_pressed(Key::U)) && !self.show_url_dialog {
            self.execute(Command::OpenUrlDialog, ctx);
        }

        // Space: Toggle Play/Pause
        if ctx.input(|i| i.key_pressed(Key::Space)) {
            self.execute(Command::TogglePause, ctx);
        }

        // Left / Right arrow: Seek -5s / +5s (or -30s / +30s with Shift)
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
            let large = ctx.input(|i| i.modifiers.shift);
            self.execute(Command::SeekBack { large }, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
            let large = ctx.input(|i| i.modifiers.shift);
            self.execute(Command::SeekForward { large }, ctx);
        }

        // Up / Down arrow: Seek -60s / +60s
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            self.execute(Command::SeekStepBack, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
            self.execute(Command::SeekStepForward, ctx);
        }

        // 9 / 0: Volume down / up
        if ctx.input(|i| i.key_pressed(Key::Num9)) {
            self.execute(Command::VolumeDown, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::Num0)) {
            self.execute(Command::VolumeUp, ctx);
        }

        // M: Mute toggle
        if ctx.input(|i| i.key_pressed(Key::M)) {
            self.execute(Command::ToggleMute, ctx);
        }

        // [ / ]: Playback speed decrease / increase
        if ctx.input(|i| i.key_pressed(Key::OpenBracket)) {
            self.execute(Command::SpeedDown, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::CloseBracket)) {
            self.execute(Command::SpeedUp, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            self.execute(Command::SpeedReset, ctx);
        }

        // V: Cycle subtitle visibility
        if ctx.input(|i| i.key_pressed(Key::V)) {
            self.execute(Command::ToggleSubVisibility, ctx);
        }

        // J: Cycle subtitle tracks
        if ctx.input(|i| i.key_pressed(Key::J)) {
            let reverse = ctx.input(|i| i.modifiers.shift);
            self.execute(Command::CycleSubTrack { reverse }, ctx);
        }

        // Ctrl+S or Alt+S: Open subtitle file dialog
        if (ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt)) && ctx.input(|i| i.key_pressed(Key::S)) {
            self.execute(Command::OpenSubtitleDialog, ctx);
        }

        // Z: Subtitle delay -100ms (Shift+Z: scale -10%, Ctrl+Z: reset delay)
        if ctx.input(|i| i.key_pressed(Key::Z)) {
            let cmd = if ctx.input(|i| i.modifiers.ctrl) {
                Command::ResetSubDelay
            } else if ctx.input(|i| i.modifiers.shift) {
                Command::SubScaleDelta(-0.1)
            } else {
                Command::SubDelayDelta(-0.1)
            };
            self.execute(cmd, ctx);
        }

        // X: Subtitle delay +100ms (Shift+X: scale +10%, Ctrl+X: reset delay)
        if ctx.input(|i| i.key_pressed(Key::X)) {
            let cmd = if ctx.input(|i| i.modifiers.ctrl) {
                Command::ResetSubDelay
            } else if ctx.input(|i| i.modifiers.shift) {
                Command::SubScaleDelta(0.1)
            } else {
                Command::SubDelayDelta(0.1)
            };
            self.execute(cmd, ctx);
        }

        // Alt+Up / Alt+Down: Move subtitles vertically (sub-pos)
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowUp)) {
            self.execute(Command::SubPosDelta(-1), ctx);
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowDown)) {
            self.execute(Command::SubPosDelta(1), ctx);
        }

        // B: Cycle audio tracks
        if ctx.input(|i| i.key_pressed(Key::B)) {
            self.execute(Command::CycleAudioTrack, ctx);
        }

        // I: Toggle mpv stats overlay
        if ctx.input(|i| i.key_pressed(Key::I)) {
            let detailed = ctx.input(|i| i.modifiers.shift);
            self.execute(Command::ToggleStatsOverlay { detailed }, ctx);
        }

        // T: Cycle Tone-Mapping Curve (Off/Default -> Mobius -> Hable -> Reinhard -> BT.2446a)
        if ctx.input(|i| i.key_pressed(Key::T)) {
            self.execute(Command::CycleToneMapping, ctx);
        }

        // N or C: Cycle Cinema Audio Profiles (Pure -> Dialogue Boost -> Dynamic Normalizer -> JBL Cinema Impact)
        if ctx.input(|i| i.key_pressed(Key::N) || i.key_pressed(Key::C)) {
            let cmd = if ctx.input(|i| i.modifiers.shift) {
                Command::SelectAudioProfile
            } else {
                Command::CycleAudioProfile
            };
            self.execute(cmd, ctx);
        }

        // F or F11: Fullscreen toggle
        if ctx.input(|i| i.key_pressed(Key::F11) || i.key_pressed(Key::F)) {
            self.execute(Command::ToggleFullscreen, ctx);
        }

        // Escape: Exit fullscreen if currently fullscreen
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.fullscreen {
            self.execute(Command::ToggleFullscreen, ctx);
        }

        // O: Open file dialog
        if ctx.input(|i| i.key_pressed(Key::O)) && !self.show_url_dialog {
            self.execute(Command::OpenFileDialog, ctx);
        }

        // E: QMPlay2 Zoom in (Crop letterbox black bars)
        if ctx.input(|i| i.key_pressed(Key::E)) {
            self.execute(Command::ZoomIn, ctx);
        }

        // Q: QMPlay2 Zoom out (when Ctrl is not held)
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::Q)) {
            self.execute(Command::ZoomOut, ctx);
        }

        // R or Ctrl+0: Reset zoom to 100%
        if ctx.input(|i| i.key_pressed(Key::R) || (i.modifiers.ctrl && i.key_pressed(Key::Num0))) {
            self.execute(Command::ZoomReset, ctx);
        }

        // Ctrl+Q: Quit player
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::Q)) {
            self.execute(Command::Quit, ctx);
        }
    }

    fn toggle_fullscreen(&mut self) {
        let target = !self.fullscreen;
        let _ = self.client.set_property_bool("fullscreen", target);
    }

    fn render_idle_screen(&mut self, ui: &mut egui::Ui, rect: Rect, ctx: &egui::Context) {
        let center = rect.center();

        // If connecting to an online stream, show sleek glowing loading state
        let is_stream = self.current_media.as_ref().map_or(false, |m| is_network_stream(m));

        if is_stream {
            let stream_url = self.current_media.clone().unwrap_or_default();
            let domain = stream_url
                .split("://")
                .nth(1)
                .and_then(|s| s.split('/').next())
                .unwrap_or("web stream");

            let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            child_ui.vertical_centered(|ui| {
                ui.add_space(center.y - 44.0);
                ui.label(
                    egui::RichText::new("CONNECTING STREAM")
                        .size(16.0)
                        .strong()
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::INK),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(domain)
                        .size(12.5)
                        .monospace()
                        .color(GraphiteTheme::BODY),
                );
                ui.add_space(12.0);
                let spinner_time = ctx.input(|i| i.time);
                let dots = match (spinner_time * 2.5) as u64 % 4 {
                    0 => ".",
                    1 => "..",
                    2 => "...",
                    _ => "",
                };
                ui.label(
                    egui::RichText::new(format!("Buffering{}", dots))
                        .size(12.0)
                        .color(GraphiteTheme::MUTED),
                );
            });
            ctx.request_repaint_after(Duration::from_millis(150));
            return;
        }

        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if is_hovering {
            let drop_box = rect.shrink(28.0);
            ui.painter()
                .rect_filled(drop_box, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_SOFT);
            ui.painter().rect_stroke(
                drop_box,
                GraphiteTheme::RADIUS_NONE,
                Stroke::new(1.0_f32, GraphiteTheme::INK),
            );
            GraphiteTheme::draw_accent_stripe(
                ui.painter(),
                Rect::from_min_size(drop_box.min, Vec2::new(drop_box.width(), 4.0)),
            );

            let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(drop_box));
            child_ui.vertical_centered(|ui| {
                ui.add_space(drop_box.height() * 0.43);
                ui.label(
                    egui::RichText::new("DROP TO PLAY")
                        .size(18.0)
                        .strong()
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::INK),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Video file, subtitle, or stream shortcut.")
                        .size(12.5)
                        .color(GraphiteTheme::BODY),
                );
            });
            return;
        }

        // Flat, sharp-edged surface card with hairline border & 4px tricolor top stripe
        let card_size = Vec2::new(472.0, 240.0);
        let card_rect = Rect::from_center_size(center, card_size);

        ui.painter().rect_filled(
            card_rect,
            GraphiteTheme::RADIUS_NONE,
            GraphiteTheme::SURFACE_CARD,
        );
        ui.painter().rect_stroke(
            card_rect,
            GraphiteTheme::RADIUS_NONE,
            Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
        );
        GraphiteTheme::draw_accent_stripe(
            ui.painter(),
            Rect::from_min_size(card_rect.min, Vec2::new(card_rect.width(), 4.0)),
        );

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect));
        let mut btn_bottom = card_rect.min.y + 186.0;

        child_ui.vertical_centered(|ui| {
            // Minimal geometric play mark inside a sharp square frame
            let icon_rect = Rect::from_center_size(
                Pos2::new(center.x, card_rect.min.y + 50.0),
                Vec2::new(38.0, 38.0),
            );
            ui.painter().rect_filled(
                icon_rect,
                GraphiteTheme::RADIUS_NONE,
                GraphiteTheme::CANVAS,
            );
            ui.painter().rect_stroke(
                icon_rect,
                GraphiteTheme::RADIUS_NONE,
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );
            let ic = icon_rect.center();
            let tri = vec![
                Pos2::new(ic.x - 4.5, ic.y - 6.5),
                Pos2::new(ic.x - 4.5, ic.y + 6.5),
                Pos2::new(ic.x + 6.5, ic.y),
            ];
            ui.painter().add(egui::Shape::convex_polygon(
                tri,
                GraphiteTheme::INK,
                Stroke::NONE,
            ));

            ui.add_space(80.0);

            ui.label(
                egui::RichText::new("VIVIDEX")
                    .size(22.0)
                    .strong()
                    .extra_letter_spacing(1.5)
                    .color(GraphiteTheme::INK),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Drop a file or choose a source.")
                    .size(12.5)
                    .color(GraphiteTheme::BODY),
            );
            ui.add_space(20.0);

            // Sharp 0px uppercase buttons per DESIGN.md (white-outlined primary + hairline secondary)
            ui.horizontal(|ui| {
                let btn_w = 152.0;
                let gap = 12.0;
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space((card_size.x - (btn_w * 2.0 + gap)) * 0.5 - gap);

                let btn_file = egui::Button::new(
                    egui::RichText::new("OPEN FILE")
                        .size(12.5)
                        .strong()
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::INK),
                )
                .fill(GraphiteTheme::CANVAS)
                .stroke(Stroke::new(1.0_f32, GraphiteTheme::INK))
                .rounding(GraphiteTheme::RADIUS_NONE)
                .min_size(Vec2::new(btn_w, 38.0));

                let resp_file = ui.add(btn_file).on_hover_cursor(egui::CursorIcon::PointingHand);
                btn_bottom = resp_file.rect.max.y;

                if resp_file.clicked() {
                    self.execute(Command::OpenFileDialog, ctx);
                }

                let btn_url = egui::Button::new(
                    egui::RichText::new("OPEN URL")
                        .size(12.5)
                        .strong()
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::BODY_STRONG),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE))
                .rounding(GraphiteTheme::RADIUS_NONE)
                .min_size(Vec2::new(btn_w, 38.0));

                let resp_url = ui.add(btn_url).on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp_url.clicked() {
                    self.execute(Command::OpenUrlDialog, ctx);
                }
            });
        });

        // 2. Mathematically pixel-perfect centered shortcut chips placed cleanly below button
        let chips = [
            ("O", "Open"),
            ("Ctrl+V", "Paste"),
            ("U", "Stream"),
            ("F", "Fullscreen"),
            ("Space", "Pause"),
        ];

        let font_badge = egui::FontId::proportional(10.5);
        let font_label = egui::FontId::proportional(11.0);
        let color_key = GraphiteTheme::BODY_STRONG;
        let color_label = GraphiteTheme::MUTED;
        let color_bullet = GraphiteTheme::HAIRLINE;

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
            painter.rect_filled(
                badge_rect,
                GraphiteTheme::RADIUS_NONE,
                GraphiteTheme::SURFACE_SOFT,
            );
            painter.rect_stroke(
                badge_rect,
                GraphiteTheme::RADIUS_NONE,
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );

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

        if self.state == PlaybackState::Loading {
            painter.text(
                Pos2::new(center.x, card_rect.max.y + 22.0),
                egui::Align2::CENTER_CENTER,
                "Connecting stream…",
                egui::FontId::proportional(13.0),
                GraphiteTheme::STRIPE_BLUE,
            );
        } else if let Some(ref err) = self.last_error {
            painter.text(
                Pos2::new(center.x, card_rect.max.y + 22.0),
                egui::Align2::CENTER_CENTER,
                err,
                egui::FontId::proportional(12.5),
                GraphiteTheme::STRIPE_RED,
            );
        }
    }
}

impl eframe::App for VividexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Enforce Graphite dark theme styling once
        if !self.theme_applied {
            GraphiteTheme::apply(ctx);
            self.theme_applied = true;
        }

        // Handle incoming commands from secondary Vividex instances (single-instance playback)
        while let Ok(msg) = self.ipc_rx.try_recv() {
            if let Some(cmd) = Command::from_ipc_message(&msg) {
                self.execute(cmd, ctx);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }

        // Handle mpv keyboard shortcuts
        self.handle_keyboard_shortcuts(ctx);

        // Poll mpv internal events (handle shutdown, playback state transitions, property changes, or client messages)
        let events = self.client.poll_events();
        for event in events {
            match event {
                MpvEvent::Shutdown => {
                    self.client.clear_status_line();
                    let _ = self.client.command(&["write-watch-later-config"]);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                MpvEvent::StartFile => {
                    self.state = PlaybackState::Loading;
                }
                MpvEvent::FileLoaded => {
                    self.last_error = None;
                    self.state = if self.mpv_paused {
                        PlaybackState::Paused
                    } else {
                        PlaybackState::Playing
                    };
                    if let Some(p) = self.pending_subtitle.take() {
                        self.load_subtitle(p);
                    }
                }
                MpvEvent::EndFile(err) => {
                    self.state = PlaybackState::Eof;
                    self.pending_subtitle = None;
                    if let Some(msg) = err {
                        let full = format!("Playback failed: {}", msg);
                        eprintln!("[Vividex] {}", full);
                        self.last_error = Some(full);
                    }
                }
                MpvEvent::PropertyChange { name, value } => {
                    match (name.as_str(), value) {
                        ("pause", PropertyValue::Flag(v)) => {
                            self.mpv_paused = v;
                            if self.state == PlaybackState::Playing || self.state == PlaybackState::Paused {
                                self.state = if v { PlaybackState::Paused } else { PlaybackState::Playing };
                            }
                        }
                        ("idle-active", PropertyValue::Flag(v)) => {
                            if v {
                                self.state = PlaybackState::Idle;
                                self.current_media = None;
                            }
                        }
                        ("media-title", value) => {
                            self.observed_title = match value {
                                PropertyValue::Str(s) => Some(s),
                                _ => None,
                            };
                        }
                        ("fullscreen", PropertyValue::Flag(v)) => {
                            self.fullscreen = v;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(v));
                        }
                        _ => {}
                    }
                }
                MpvEvent::ClientMessage(args) => {
                    if let Some(cmd) = args.first() {
                        if cmd == "vividex-open-subtitles" {
                            self.open_subtitle_dialog();
                        } else if cmd == "vividex-open-url" {
                            self.show_url_dialog = true;
                            self.url_dialog_just_opened = true;
                        }
                    }
                }
                _ => {}
            }
        }

        // Sync sleep/idle inhibitor with active playback state
        self.inhibitor.set_active(self.state == PlaybackState::Playing);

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

        // Check if mpv render update callback signaled a new frame
        let needs_repaint = self.repaint_flag.swap(false, Ordering::AcqRel);

        if needs_repaint {
            ctx.request_repaint();
        } else if self.state == PlaybackState::Playing {
            // Non-blocking timer check: wakes up immediately on mpv callback without sleeping the thread
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.state == PlaybackState::Loading {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        if matches!(self.state, PlaybackState::Playing | PlaybackState::Paused)
            && self.last_term_status.elapsed() >= Duration::from_millis(500)
        {
            self.client.print_status_line();
            self.last_term_status = Instant::now();
        }

        // Handle file drop onto player window
        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped_files.is_empty() {
            let mut video_target = None;
            let mut sub_path = None;

            for file in dropped_files {
                if let Some(path) = file.path {
                    // Check if dragged file is a browser URL desktop shortcut
                    if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                        if let Ok(content) = std::fs::read_to_string(&path) {
                            for line in content.lines() {
                                if let Some(url) = line.strip_prefix("URL=") {
                                    video_target = Some(url.trim().to_string());
                                    break;
                                }
                            }
                        }
                    } else if is_subtitle_file(&path)
                        || is_txt_subtitle_drop(&path, self.state != PlaybackState::Idle)
                    {
                        if sub_path.is_none() {
                            sub_path = Some(path);
                        }
                    } else if video_target.is_none() {
                        video_target = Some(path.to_string_lossy().to_string());
                    }
                }
            }

            if let Some(target) = video_target {
                if let Some(s_path) = sub_path {
                    self.pending_subtitle = Some(s_path);
                }
                self.load_media(target);
            } else if let Some(s_path) = sub_path {
                if self.state == PlaybackState::Idle {
                    let _ = self.client.command(&[
                        "show-text",
                        "Please open a video before loading subtitles",
                        "3000",
                    ]);
                } else {
                    self.execute(Command::AddSubtitle(s_path), ctx);
                }
            }
        }

        // If render context is created and there is a pending target from CLI, load it now!
        if self.pending_media.is_some() {
            let has_render_ctx = {
                let guard = self.render_ctx.lock().unwrap();
                guard.is_some()
            };
            if has_render_ctx {
                if let Some(target) = self.pending_media.take() {
                    self.load_media(target);
                }
            } else {
                ctx.request_repaint();
            }
        }

        // Dynamic window title matching native mpv
        let target_title = if let Some(title) = self.observed_title.clone() {
            title
        } else if let Some(ref target) = self.current_media {
            if is_network_stream(target) {
                target.clone()
            } else {
                Path::new(target)
                    .file_name()
                    .map_or_else(|| "Vividex".to_string(), |n| n.to_string_lossy().to_string())
            }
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
                        self.toggle_fullscreen();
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
                } else if self.state != PlaybackState::Idle {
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
                let repaint_flag_clone = Arc::clone(&self.repaint_flag);

                let callback = egui_glow::CallbackFn::new(move |info, painter| {
                    let gl = painter.gl();

                    // Lazy initialization of MpvRenderContext on the OpenGL render thread
                    let mut guard = render_ctx_clone.lock().unwrap();
                    #[allow(unsafe_code)]
                    if guard.is_none() {
                        let wake_ctx = egui_ctx_clone.clone();
                        let on_update = Arc::new(move || {
                            wake_ctx.request_repaint();
                        });
                        match unsafe {
                            MpvRenderContext::new(
                                client_clone.raw_handle(),
                                on_update,
                                Arc::clone(&repaint_flag_clone),
                            )
                        } {
                            Ok(ctx) => {
                                *guard = Some(ctx);
                            }
                            Err(err) => {
                                eprintln!("[Vividex] Render context creation error: {}", err);
                                return;
                            }
                        }
                    }

                    #[allow(unsafe_code)]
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

                // When idle / loading / no media loaded:
                if self.state == PlaybackState::Idle {
                    self.render_idle_screen(ui, rect, ctx);
                } else if self.state == PlaybackState::Loading {
                    let is_stream = self.current_media.as_ref().map_or(false, |m| is_network_stream(m));
                    if is_stream {
                        self.render_idle_screen(ui, rect, ctx);
                    } else {
                        let center = rect.center();
                        ui.painter().text(
                            center,
                            egui::Align2::CENTER_CENTER,
                            "Loading…",
                            egui::FontId::proportional(19.0),
                            Color32::from_rgb(248, 250, 252),
                        );
                    }
                } else if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    let banner_w = 340.0;
                    let banner_h = 44.0;
                    let banner_rect = Rect::from_center_size(
                        Pos2::new(rect.center().x, rect.min.y + 60.0),
                        Vec2::new(banner_w, banner_h),
                    );
                    ui.painter().rect_filled(
                        banner_rect,
                        GraphiteTheme::RADIUS_NONE,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 235),
                    );
                    ui.painter().rect_stroke(
                        banner_rect,
                        GraphiteTheme::RADIUS_NONE,
                        Stroke::new(1.0_f32, GraphiteTheme::INK),
                    );
                    ui.painter().text(
                        banner_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "DROP SUBTITLE OR VIDEO TO LOAD",
                        egui::FontId::proportional(12.0),
                        GraphiteTheme::INK,
                    );
                }
            });

        // Floating Modal: Open Stream URL Dialog (DESIGN.md sharp 0px + 4px accent stripe)
        if self.show_url_dialog {
            let mut should_close = false;
            let mut submit_url = None;

            egui::Window::new("OPEN STREAM")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(452.0, 154.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(GraphiteTheme::CANVAS)
                        .stroke(Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE))
                        .rounding(GraphiteTheme::RADIUS_NONE)
                        .inner_margin(18.0),
                )
                .show(ctx, |ui| {
                    let win_rect = ui.max_rect().expand(18.0);
                    GraphiteTheme::draw_accent_stripe(
                        ui.painter(),
                        Rect::from_min_size(win_rect.min, Vec2::new(win_rect.width(), 4.0)),
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Paste a stream or direct video URL.")
                                .size(12.5)
                                .color(GraphiteTheme::BODY),
                        );
                        ui.add_space(10.0);

                        let text_edit = egui::TextEdit::singleline(&mut self.url_input)
                            .hint_text("https://...")
                            .desired_width(416.0)
                            .margin(egui::vec2(10.0, 8.0))
                            .font(egui::TextStyle::Monospace);
                        let response = ui.add(text_edit);

                        if self.url_dialog_just_opened {
                            response.request_focus();
                            self.url_dialog_just_opened = false;
                        }

                        ui.add_space(14.0);

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let play_btn = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("OPEN")
                                            .size(12.0)
                                            .color(GraphiteTheme::INK)
                                            .extra_letter_spacing(1.5)
                                            .strong(),
                                    )
                                    .fill(GraphiteTheme::CANVAS)
                                    .stroke(Stroke::new(1.0_f32, GraphiteTheme::INK))
                                    .rounding(GraphiteTheme::RADIUS_NONE)
                                    .min_size(egui::vec2(96.0, 34.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);

                            let enter_pressed = ui.input(|i| i.key_pressed(Key::Enter));
                            if play_btn.clicked() || enter_pressed {
                                let trimmed = self.url_input.trim().to_string();
                                if !trimmed.is_empty() {
                                    submit_url = Some(trimmed);
                                }
                            }

                            let cancel_btn = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("CANCEL")
                                            .size(12.0)
                                            .extra_letter_spacing(1.5)
                                            .color(GraphiteTheme::BODY),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE))
                                    .rounding(GraphiteTheme::RADIUS_NONE)
                                    .min_size(egui::vec2(92.0, 34.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);

                            let esc_pressed = ui.input(|i| i.key_pressed(Key::Escape));
                            if cancel_btn.clicked() || esc_pressed {
                                should_close = true;
                            }
                        });
                    });
                });

            if let Some(url) = submit_url {
                self.load_media(url);
                self.url_input.clear();
                self.show_url_dialog = false;
            } else if should_close {
                self.url_input.clear();
                self.show_url_dialog = false;
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        let pairs = [
            ("volume", format!("{:.3}", self.client.get_property_f64("volume").unwrap_or(100.0))),
            ("mute", if self.client.get_property_bool("mute") { "1".into() } else { "0".into() }),
            ("video_zoom", format!("{:.3}", self.client.get_property_f64("video-zoom").unwrap_or(0.0))),
            ("sub_scale", format!("{:.3}", self.client.get_property_f64("sub-scale").unwrap_or(1.0))),
            ("sub_pos", self.client.get_property_i64("sub-pos").unwrap_or(100).to_string()),
        ];
        let _ = config::save(&pairs);

        self.inhibitor.set_active(false);
        self.client.clear_status_line();
        let _ = self.client.command(&["write-watch-later-config"]);
        {
            let mut guard = self.render_ctx.lock().unwrap();
            *guard = None;
        }
        self.client.stop();
    }
}
