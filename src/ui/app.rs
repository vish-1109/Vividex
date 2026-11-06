//! Top-level Vividex application implementing the eframe::App lifecycle.

use crate::mpv::{MpvClient, MpvRenderContext};
use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke, Vec2};
use glow::HasContext;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct VividexApp {
    client: Arc<MpvClient>,
    render_ctx: Arc<Mutex<Option<MpvRenderContext>>>,
    current_file: Option<PathBuf>,
    pending_file: Option<PathBuf>,
    is_seeking: bool,
    seek_target: f64,
    last_mouse_move: Instant,
    fullscreen: bool,
    error_message: Option<String>,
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
            is_seeking: false,
            seek_target: 0.0,
            last_mouse_move: Instant::now(),
            fullscreen: false,
            error_message: None,
        })
    }

    pub fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Video Files", &["mkv", "mp4", "webm", "avi", "mov", "ts", "m4v"])
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.load_media(path);
        }
    }

    pub fn load_media(&mut self, path: PathBuf) {
        if let Some(path_str) = path.to_str() {
            if let Err(e) = self.client.load_file(path_str) {
                self.error_message = Some(format!("Failed to load file: {}", e));
            } else {
                self.current_file = Some(path);
                self.error_message = None;
            }
        }
    }

    fn format_timestamp(seconds: f64) -> String {
        let total_secs = seconds.max(0.0) as u64;
        let hours = total_secs / 3600;
        let mins = (total_secs % 3600) / 60;
        let secs = total_secs % 60;
        if hours > 0 {
            format!("{:02}:{:02}:{:02}", hours, mins, secs)
        } else {
            format!("{:02}:{:02}", mins, secs)
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        // Space: Toggle Play/Pause
        if ctx.input(|i| i.key_pressed(Key::Space)) {
            self.client.toggle_pause();
        }

        // Left / Right: Seek -5s / +5s (or -30s / +30s with Shift)
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
            let delta = if ctx.input(|i| i.modifiers.shift) { -30.0 } else { -5.0 };
            self.client.seek(delta, false);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
            let delta = if ctx.input(|i| i.modifiers.shift) { 30.0 } else { 5.0 };
            self.client.seek(delta, false);
        }

        // Up / Down: Volume +5% / -5%
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            let current = self.client.get_volume();
            self.client.set_volume(current + 5.0);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
            let current = self.client.get_volume();
            self.client.set_volume(current - 5.0);
        }

        // M: Mute toggle
        if ctx.input(|i| i.key_pressed(Key::M)) {
            let muted = self.client.get_mute();
            self.client.set_mute(!muted);
        }

        // F or F11: Fullscreen toggle
        if ctx.input(|i| i.key_pressed(Key::F11) || i.key_pressed(Key::F)) {
            self.toggle_fullscreen(ctx);
        }

        // V: Cycle Subtitles
        if ctx.input(|i| i.key_pressed(Key::V)) {
            self.client.cycle_subtitles();
        }

        // B: Cycle Audio Track
        if ctx.input(|i| i.key_pressed(Key::B)) {
            self.client.cycle_audio();
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }
}

impl eframe::App for VividexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Apply Graphite Dark theme
        GraphiteTheme::apply(ctx);

        // Handle keyboard shortcuts
        self.handle_keyboard_shortcuts(ctx);

        // Poll mpv events
        let _ = self.client.poll_events();

        // Check if mpv render update callback signaled a new frame
        let needs_repaint = {
            let guard = self.render_ctx.lock().unwrap();
            guard.as_ref().map_or(false, |r| r.check_and_clear_repaint())
        };
        if needs_repaint {
            ctx.request_repaint();
        }

        // If render context is created and there is a pending file, load it now!
        let has_render_ctx = {
            let guard = self.render_ctx.lock().unwrap();
            guard.is_some()
        };
        if has_render_ctx {
            if let Some(path) = self.pending_file.take() {
                self.load_media(path);
            }
        }

        // Keep repainting if video is actively playing
        if !self.client.get_paused() && !self.client.get_idle_active() && self.current_file.is_some() {
            ctx.request_repaint();
        }

        // Mouse activity tracking for auto-hiding controls
        let mouse_moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down());
        if mouse_moved {
            self.last_mouse_move = Instant::now();
        }
        let controls_visible = !self.fullscreen
            || self.last_mouse_move.elapsed().as_secs_f32() < 3.0
            || self.client.get_paused()
            || self.client.get_idle_active();

        // Top Header Panel
        if !self.fullscreen || controls_visible {
            egui::TopBottomPanel::top("top_panel")
                .frame(egui::Frame::none().fill(GraphiteTheme::BG_BASE).inner_margin(8.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        // Brand Icon & Title
                        ui.label(
                            egui::RichText::new("▶ Vividex")
                                .color(GraphiteTheme::ACCENT_PRIMARY)
                                .strong()
                                .size(16.0),
                        );

                        ui.separator();

                        // Current File or Status
                        let title_text = if let Some(title) = self.client.get_media_title() {
                            title
                        } else if let Some(ref path) = self.current_file {
                            path.file_name().map_or_else(
                                || "Unknown Video".to_string(),
                                |n| n.to_string_lossy().to_string(),
                            )
                        } else {
                            "No media loaded".to_string()
                        };

                        ui.label(
                            egui::RichText::new(title_text)
                                .color(GraphiteTheme::TEXT_PRIMARY)
                                .size(13.0),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // Fullscreen toggle button
                            let fs_label = if self.fullscreen { "🗗 Restore" } else { "⛶ Fullscreen" };
                            if ui.button(fs_label).clicked() {
                                self.toggle_fullscreen(ctx);
                            }

                            // Open File Button
                            if ui.button("📂 Open Video").clicked() {
                                self.open_file_dialog();
                            }
                        });
                    });
                });
        }

        // Bottom Controls Panel
        if controls_visible {
            egui::TopBottomPanel::bottom("bottom_controls")
                .frame(egui::Frame::none().fill(GraphiteTheme::BG_SURFACE).inner_margin(12.0))
                .show(ctx, |ui| {
                    let time_pos = self.client.get_time_pos().unwrap_or(0.0);
                    let duration = self.client.get_duration().unwrap_or(0.0);

                    // Timeline Scrubber
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(Self::format_timestamp(time_pos))
                                .color(GraphiteTheme::TEXT_MUTED)
                                .size(12.0),
                        );

                        let mut seek_val = if self.is_seeking {
                            self.seek_target
                        } else {
                            time_pos
                        };

                        let max_duration = duration.max(1.0);
                        let slider = egui::Slider::new(&mut seek_val, 0.0..=max_duration)
                            .show_value(false)
                            .trailing_fill(true);

                        let slider_response = ui.add_sized([ui.available_width() - 80.0, 14.0], slider);

                        if slider_response.drag_started() {
                            self.is_seeking = true;
                        }
                        if self.is_seeking {
                            self.seek_target = seek_val;
                        }
                        if slider_response.drag_stopped() {
                            self.is_seeking = false;
                            self.client.seek_absolute(seek_val);
                        }

                        ui.label(
                            egui::RichText::new(Self::format_timestamp(duration))
                                .color(GraphiteTheme::TEXT_MUTED)
                                .size(12.0),
                        );
                    });

                    ui.add_space(4.0);

                    // Playback Action Bar
                    ui.horizontal(|ui| {
                        // Play / Pause Button
                        let is_paused = self.client.get_paused();
                        let play_btn_text = if is_paused { "▶ Play" } else { "⏸ Pause" };
                        if ui.button(egui::RichText::new(play_btn_text).strong().size(13.0)).clicked() {
                            self.client.toggle_pause();
                        }

                        // Stop Button
                        if ui.button("⏹ Stop").clicked() {
                            self.client.stop();
                            self.current_file = None;
                        }

                        // Seek relative shortcuts
                        if ui.button("⏪ -10s").clicked() {
                            self.client.seek(-10.0, false);
                        }
                        if ui.button("⏩ +10s").clicked() {
                            self.client.seek(10.0, false);
                        }

                        ui.separator();

                        // Volume Control
                        let muted = self.client.get_mute();
                        let vol_icon = if muted { "🔇" } else { "🔊" };
                        if ui.button(vol_icon).clicked() {
                            self.client.set_mute(!muted);
                        }

                        let mut volume = self.client.get_volume();
                        let vol_slider = egui::Slider::new(&mut volume, 0.0..=130.0)
                            .show_value(true)
                            .suffix("%");
                        let vol_response = ui.add_sized([100.0, 14.0], vol_slider);
                        if vol_response.changed() {
                            self.client.set_volume(volume);
                        }

                        // Telemetry / Drop counters
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (total_drops, dec_drops) = self.client.get_dropped_frames();
                            let avsync = self.client.get_avsync().unwrap_or(0.0) * 1000.0;
                            let fps = self.client.get_estimated_fps().unwrap_or(0.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Drops: {} (Dec: {}) | A/V: {:+.1}ms | {:.1} fps",
                                    total_drops, dec_drops, avsync, fps
                                ))
                                .color(if total_drops > 0 { Color32::KHAKI } else { GraphiteTheme::TEXT_MUTED })
                                .size(11.0),
                            );
                        });
                    });
                });
        }

        // Central Video Viewport
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let available_size = ui.available_size();
                let (rect, response) = ui.allocate_exact_size(available_size, Sense::click_and_drag());

                // Double click toggles fullscreen
                if response.double_clicked() {
                    self.toggle_fullscreen(ctx);
                } else if response.clicked() {
                    self.client.toggle_pause();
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
                            // Query the active framebuffer binding from OpenGL
                            let bound_fbo = unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) };
                            let screen_w = info.screen_size_px[0] as i32;
                            let screen_h = info.screen_size_px[1] as i32;

                            // Calculate physical pixel coordinates for the viewport
                            let vp = info.viewport_in_pixels();
                            let vp_x = vp.left_px;
                            let vp_y = vp.from_bottom_px;
                            let vp_w = vp.width_px;
                            let vp_h = vp.height_px;

                            unsafe {
                                // Set viewport to the allocated widget rectangle
                                gl.viewport(vp_x, vp_y, vp_w, vp_h);

                                // Render video frame directly to the current framebuffer
                                render_ctx.render(bound_fbo, screen_w, screen_h);

                                // Report frame swap completion to calibrate mpv A/V clock
                                render_ctx.report_swap();

                                // Restore standard egui OpenGL state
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

                // If no file is loaded, show welcoming open-file button on top
                if self.current_file.is_none() || self.client.get_idle_active() {
                    let center = rect.center();
                    let card_size = Vec2::new(320.0, 180.0);
                    let card_rect = Rect::from_center_size(center, card_size);

                    ui.painter().rect_filled(card_rect, 8.0, GraphiteTheme::BG_SURFACE);
                    ui.painter().rect_stroke(card_rect, 8.0, Stroke::new(1.0, GraphiteTheme::BORDER_MUTED));

                    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(card_rect));
                    child_ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(
                            egui::RichText::new("▶ Vividex Media Player")
                                .strong()
                                .size(18.0)
                                .color(GraphiteTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new("Hardware-optimized 4K & HDR playback")
                                .size(12.0)
                                .color(GraphiteTheme::TEXT_MUTED),
                        );
                        ui.add_space(20.0);
                        if ui.button(egui::RichText::new("📂 Open Video File").strong().size(14.0)).clicked() {
                            self.open_file_dialog();
                        }
                    });
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        // Safe ordered shutdown
        // 1. Destroy mpv render context
        {
            let mut guard = self.render_ctx.lock().unwrap();
            *guard = None;
        }
        // 2. Stop client
        self.client.stop();
    }
}
