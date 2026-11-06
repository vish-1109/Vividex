//! Top-level Vividex application implementing the pure minimal mpv-native UI.

use crate::mpv::{MpvClient, MpvRenderContext};
use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke, Vec2};
use glow::HasContext;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct VividexApp {
    client: Arc<MpvClient>,
    render_ctx: Arc<Mutex<Option<MpvRenderContext>>>,
    current_file: Option<PathBuf>,
    pending_file: Option<PathBuf>,
    fullscreen: bool,
    last_title: String,
    last_mouse_pos: Option<(i32, i32)>,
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
            last_title: "Vividex".to_string(),
            last_mouse_pos: None,
        })
    }

    pub fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Video Files", &["mkv", "mp4", "webm", "avi", "mov", "ts", "m4v", "flv", "wmv"])
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.load_media(path);
        }
    }

    pub fn load_media(&mut self, path: PathBuf) {
        if let Some(path_str) = path.to_str() {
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

        // F or F11: Fullscreen toggle
        if ctx.input(|i| i.key_pressed(Key::F11) || i.key_pressed(Key::F)) {
            self.toggle_fullscreen(ctx);
        }

        // O: Open file dialog
        if ctx.input(|i| i.key_pressed(Key::O)) {
            self.open_file_dialog();
        }

        // Q: Quit player
        if ctx.input(|i| i.key_pressed(Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        let _ = self.client.set_property_bool("fullscreen", self.fullscreen);
    }
}

impl eframe::App for VividexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Enforce Graphite dark theme styling
        GraphiteTheme::apply(ctx);

        // Handle mpv keyboard shortcuts
        self.handle_keyboard_shortcuts(ctx);

        // Poll mpv internal events
        let _ = self.client.poll_events();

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
            for file in dropped_files {
                if let Some(path) = file.path {
                    self.load_media(path);
                    break;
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
            self.last_title = target_title;
        }

        // Pure edge-to-edge CentralPanel (no top panel, no bottom panel)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK).inner_margin(0.0))
            .show(ctx, |ui| {
                let available_size = ui.available_size();
                let (rect, response) = ui.allocate_exact_size(available_size, Sense::click_and_drag());

                let ppp = ctx.pixels_per_point();

                // Forward mouse position to mpv OSC only on movement
                if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                    let px_x = ((pos.x - rect.min.x) * ppp).round() as i32;
                    let px_y = ((pos.y - rect.min.y) * ppp).round() as i32;
                    if self.last_mouse_pos != Some((px_x, px_y)) {
                        self.last_mouse_pos = Some((px_x, px_y));
                        let _ = self.client.command(&["mouse", &px_x.to_string(), &px_y.to_string()]);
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

                // Double click toggles fullscreen
                if response.double_clicked() {
                    self.toggle_fullscreen(ctx);
                }

                // If mouse is moving or buttons are pressed, request repaint for smooth OSC animation
                let pointer_active = ctx.input(|i| {
                    i.pointer.delta() != Vec2::ZERO
                        || i.pointer.any_down()
                        || i.pointer.any_pressed()
                        || i.pointer.any_released()
                });
                if pointer_active {
                    ctx.request_repaint();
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

                // When idle / no media loaded: show clean minimal mpv-style placeholder
                if self.current_file.is_none() || self.client.get_idle_active() {
                    let center = rect.center();
                    let card_size = Vec2::new(360.0, 160.0);
                    let card_rect = Rect::from_center_size(center, card_size);

                    ui.painter().rect_filled(card_rect, 10.0, Color32::from_rgb(18, 18, 20));
                    ui.painter().rect_stroke(card_rect, 10.0, Stroke::new(1.0, Color32::from_rgb(38, 38, 42)));

                    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect));
                    child_ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            egui::RichText::new("Vividex Media Player")
                                .strong()
                                .size(17.0)
                                .color(Color32::from_rgb(235, 235, 240)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Drop a video file here or press O to open")
                                .size(12.0)
                                .color(Color32::from_rgb(140, 140, 150)),
                        );
                        ui.add_space(18.0);
                        if ui.button(egui::RichText::new("📂 Open Video File").strong().size(13.0)).clicked() {
                            self.open_file_dialog();
                        }
                    });
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        {
            let mut guard = self.render_ctx.lock().unwrap();
            *guard = None;
        }
        self.client.stop();
    }
}
