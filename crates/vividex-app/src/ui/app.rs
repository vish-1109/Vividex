//! Top-level Vividex application implementing the pure minimal mpv-native UI.

use crate::ui::osc::{self, MenuTab, OscOutput, OscState};
use crate::ui::settings::{self, SettingsOutput, SettingsState, UpdateUiState};
use crate::ui::stats::{self, StatsState, Toast};
use crate::ui::theme::GraphiteTheme;
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Stroke, Vec2};
use glow::HasContext;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vividex_core::profiles::{
    find_audio_profile, next_audio_profile, next_tone_mapping, push_recent_file,
    recent_display_label, should_auto_loop_with_cutoff, should_skip_loop_filter, step_zoom,
    zoom_from_scale, TONE_MAPPING_OPTIONS,
};
use vividex_core::cli::CliOptions;
use vividex_core::updater::{self, UpdateCheck};
use vividex_core::{
    config, is_network_stream, is_subtitle_file, is_txt_subtitle_drop, Command, IpcServer,
    SleepInhibitor,
};
use vividex_mpv::{MpvClient, MpvEvent, MpvRenderContext, PropertyValue};

enum UpdateEvent {
    CheckDone { res: UpdateCheck, silent: bool },
    InstallDone(Result<String, String>),
}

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
    last_mouse_activity: Instant,
    osc: OscState,
    settings: SettingsState,
    stats: StatsState,
    toast: Option<Toast>,
    ab_loop_stage: u8,
    last_osc_poll: Instant,
    show_url_dialog: bool,
    url_dialog_just_opened: bool,
    url_input: String,
    last_error: Option<String>,
    last_term_status: Instant,
    inhibitor: SleepInhibitor,
    _ipc_server: Option<IpcServer>,
    ipc_rx: std::sync::mpsc::Receiver<String>,
    update_rx: Option<std::sync::mpsc::Receiver<UpdateEvent>>,
}

impl VividexApp {
    pub fn new(
        initial_target: Option<String>,
        cli_opts: CliOptions,
        egui_ctx: egui::Context,
    ) -> Result<Self, String> {
        GraphiteTheme::apply(&egui_ctx);
        let wake_ctx = egui_ctx.clone();
        let (ipc_server, ipc_rx) = IpcServer::start(Arc::new(move || {
            wake_ctx.request_repaint();
        }))?;
        let settings_map = config::load();
        let mut settings = SettingsState::default();
        settings.load_from_map(&settings_map);

        let client = Arc::new(MpvClient::new_with_fbo(&settings.fbo_format)?);
        let render_ctx = Arc::new(Mutex::new(None));
        let repaint_flag = Arc::new(AtomicBool::new(false));
        if let Some(v) = client.get_property_string("mpv-version") {
            settings.mpv_version = v;
        }
        let key_map = [
            ("volume", "volume"),
            ("mute", "mute"),
            ("video_zoom", "video-zoom"),
            ("sub_scale", "sub-scale"),
            ("sub_pos", "sub-pos"),
        ];
        for (conf_key, prop_name) in key_map {
            if let Some(val) = settings_map.get(conf_key) {
                let normalized = if conf_key == "mute" {
                    match val.as_str() {
                        "1" => "yes",
                        "0" => "no",
                        other => other,
                    }
                } else {
                    val.as_str()
                };
                let _ = client.set_property_string(prop_name, normalized);
            }
        }

        let mut osc = OscState::default();
        osc.current_ytdl_format = settings.ytdl_format.clone();
        osc.current_audio_profile = settings.audio_profile.clone();
        osc.current_tone_mapping = settings.tone_mapping.clone();
        osc.recent_files = config::load_recent_files();
        let initial_sub = cli_opts.sub_file.clone();

        let startup_rx = {
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = egui_ctx.clone();
            std::thread::spawn(move || {
                let res = updater::check_for_updates();
                let _ = tx.send(UpdateEvent::CheckDone { res, silent: true });
                wake.request_repaint();
            });
            rx
        };

        let mut app = Self {
            client,
            render_ctx,
            repaint_flag,
            current_media: None,
            pending_media: initial_target,
            state: PlaybackState::Idle,
            mpv_paused: false,
            observed_title: None,
            pending_subtitle: initial_sub,
            fullscreen: false,
            maximized: false,
            last_title: "Vividex".to_string(),
            last_mouse_activity: Instant::now(),
            osc,
            settings,
            stats: StatsState::default(),
            toast: None,
            ab_loop_stage: 0,
            last_osc_poll: Instant::now(),
            show_url_dialog: false,
            url_dialog_just_opened: false,
            url_input: String::new(),
            last_error: None,
            last_term_status: Instant::now(),
            inhibitor: SleepInhibitor::new(),
            _ipc_server: Some(ipc_server),
            ipc_rx,
            update_rx: Some(startup_rx),
        };
        app.apply_settings_to_mpv();
        // Apply per-launch CLI overrides on top of saved user settings
        if cli_opts.no_resume {
            let _ = app.client.set_property_string("resume-playback", "no");
        }
        if let Some(fs) = cli_opts.fullscreen {
            let _ = app.client.set_property_bool("fullscreen", fs);
        }
        if let Some(ontop) = cli_opts.ontop {
            app.osc.always_on_top = ontop;
            let level = if ontop { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            egui_ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        }
        if let Some(paused) = cli_opts.paused {
            let _ = app.client.set_property_bool("pause", paused);
        }
        if let Some(ref loop_val) = cli_opts.loop_file {
            let _ = app.client.set_property_string("loop-file", loop_val);
            app.osc.repeat_label = if loop_val == "no" { "Off".to_string() } else { "Loop file".to_string() };
        }
        if let Some(ref start) = cli_opts.start {
            let _ = app.client.set_property_string("start", start);
        }
        if let Some(spd) = cli_opts.speed {
            let _ = app.client.set_property_f64("speed", spd);
            app.osc.speed = spd;
        }
        if let Some(vol) = cli_opts.volume {
            app.client.set_volume(vol);
            app.osc.volume = vol;
        }
        if let Some(mute) = cli_opts.mute {
            app.client.set_mute(mute);
            app.osc.muted = mute;
        }
        if let Some(ref sid) = cli_opts.sid {
            let _ = app.client.set_property_string("sid", sid);
        }
        if let Some(ref aid) = cli_opts.aid {
            let _ = app.client.set_property_string("aid", aid);
        }
        if let Some(ref tm) = cli_opts.tone_mapping {
            let _ = app.client.set_property_string("tone-mapping", tm);
            app.osc.current_tone_mapping = tm.clone();
        }
        if let Some(ref ap) = cli_opts.audio_profile {
            app.apply_audio_profile(ap);
        }
        if let Some(ref hw) = cli_opts.hwdec {
            let _ = app.client.set_property_string("hwdec", hw);
        }
        if let Some(ref fmt) = cli_opts.ytdl_format {
            let _ = app.client.set_property_string("ytdl-format", fmt);
            app.osc.current_ytdl_format = fmt.clone();
        }
        for (k, v) in &cli_opts.mpv_opts {
            if let Err(e) = app.client.set_property_string(k, v) {
                eprintln!("[Vividex] Failed applying --mpv-opt {}={}: {}", k, v, e);
            }
        }
        Ok(app)
    }

    fn apply_settings_to_mpv(&self) {
        let s = &self.settings;
        let _ = self.client.set_property_string("save-position-on-quit", if s.save_position { "yes" } else { "no" });
        let _ = self.client.set_property_string("ytdl-format", &s.ytdl_format);
        let _ = self.client.set_property_string("tone-mapping", &s.tone_mapping);
        if let Some(profile) = find_audio_profile(&s.audio_profile) {
            if profile.filter.is_empty() {
                let _ = self.client.command(&["af", "remove", "@vividex_audio"]);
            } else {
                let spec = format!("@vividex_audio:{}", profile.filter);
                let _ = self.client.command(&["af", "set", &spec]);
            }
        }
        let _ = self.client.set_property_string("hwdec", &s.hwdec);
        let _ = self.client.set_property_string("demuxer-max-bytes", &s.cache_bytes);
        let _ = self.client.set_property_string("demuxer-readahead-secs", &s.readahead_secs.to_string());
        let _ = self.client.set_property_string("scale", &s.scale);
        let _ = self.client.set_property_string("cscale", &s.cscale);
        let _ = self.client.set_property_string("dscale", &s.dscale);
        let _ = self.client.set_property_string("linear-downscaling", if s.linear_downscaling { "yes" } else { "no" });
        let _ = self.client.set_property_string("sigmoid-upscaling", if s.sigmoid_upscaling { "yes" } else { "no" });
        let _ = self.client.set_property_string("correct-downscaling", if s.correct_downscaling { "yes" } else { "no" });
        let _ = self.client.set_property_string("hdr-compute-peak", if s.hdr_compute_peak { "yes" } else { "no" });
        let _ = self.client.set_property_string("framedrop", &s.framedrop);
        let _ = self.client.set_property_string("vd-lavc-threads", &s.vd_threads);
        let _ = self.client.set_property_string("audio-channels", &s.audio_channels);
        if self.state != PlaybackState::Idle {
            self.apply_adaptive_playback_rules();
        } else if s.deblock_mode != "auto" {
            let _ = self.client.set_property_string("vd-lavc-skiploopfilter", &s.deblock_mode);
        }
    }

    fn save_settings(&self) {
        let mut pairs = vec![
            ("volume", format!("{:.3}", self.client.get_property_f64("volume").unwrap_or(100.0))),
            ("mute", if self.client.get_property_bool("mute") { "yes".into() } else { "no".into() }),
            ("video_zoom", format!("{:.3}", self.client.get_property_f64("video-zoom").unwrap_or(0.0))),
            ("sub_scale", format!("{:.3}", self.client.get_property_f64("sub-scale").unwrap_or(1.0))),
            ("sub_pos", self.client.get_property_i64("sub-pos").unwrap_or(100).to_string()),
        ];
        pairs.extend(self.settings.to_pairs());
        let _ = config::save(&pairs);
    }

    fn go_home(&mut self) {
        if self.state != PlaybackState::Idle {
            if self.settings.save_position {
                let _ = self.client.command(&["write-watch-later-config"]);
            }
            self.client.clear_status_line();
            self.client.stop();
        }
        self.current_media = None;
        self.observed_title = None;
        self.pending_media = None;
        self.pending_subtitle = None;
        self.last_error = None;
        self.mpv_paused = false;
        self.state = PlaybackState::Idle;
        self.osc.menu_open = false;
        self.osc.audio_tracks.clear();
        self.osc.sub_tracks.clear();
        self.stats.open = false;
        self.osc.stats_open = false;
        self.settings.open = false;
        self.inhibitor.set_active(false);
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
                self.refresh_osc_props();
            }
            Command::VolumeUp => {
                let _ = self.client.command(&["keypress", "0"]);
                self.refresh_osc_props();
            }
            Command::SetVolume(vol) => {
                self.client.set_volume(vol);
                self.osc.volume = vol;
            }
            Command::ToggleMute => {
                let _ = self.client.command(&["keypress", "m"]);
                self.osc.muted = self.client.get_property_bool("mute");
            }
            Command::SeekAbsolute { seconds, exact } => {
                let mode = if exact { "absolute+exact" } else { "absolute+keyframes" };
                let _ = self.client.command(&["seek", &format!("{:.3}", seconds), mode]);
                self.osc.time_pos = seconds;
            }
            Command::SpeedDown => {
                let _ = self.client.command(&["keypress", "["]);
            }
            Command::SpeedUp => {
                let _ = self.client.command(&["keypress", "]"]);
            }
            Command::SpeedReset => {
                let _ = self.client.set_property_f64("speed", 1.0);
                self.osc.speed = 1.0;
                self.show_toast("Speed: 1.00×", 1800);
            }
            Command::SetSpeed(spd) => {
                let _ = self.client.set_property_f64("speed", spd);
                self.osc.speed = spd;
                self.show_toast(format!("Speed: {:.2}×", spd), 1800);
            }
            Command::ToggleSubVisibility => {
                let _ = self.client.command(&["keypress", "v"]);
                self.refresh_tracks();
            }
            Command::CycleSubTrack { reverse } => {
                let key = if reverse { "Shift+J" } else { "j" };
                let _ = self.client.command(&["keypress", key]);
                self.refresh_tracks();
            }
            Command::SubDelayDelta(delta) => {
                let _ = self.client.command(&["add", "sub-delay", &delta.to_string()]);
                self.osc.current_sub_delay += delta;
            }
            Command::SetSubDelay(val) => {
                let _ = self.client.set_property_f64("sub-delay", val);
                self.osc.current_sub_delay = val;
                let msg = if val == 0.0 {
                    "Sub delay: 0 ms (Reset)".to_string()
                } else {
                    format!("Sub delay: {:+.0} ms", val * 1000.0)
                };
                self.show_toast(msg, 2000);
            }
            Command::ResetSubDelay => {
                let _ = self.client.set_property_f64("sub-delay", 0.0);
                self.osc.current_sub_delay = 0.0;
                self.show_toast("Sub delay: 0 ms (Reset)", 2000);
            }
            Command::SubScaleDelta(delta) => {
                let _ = self.client.command(&["add", "sub-scale", &delta.to_string()]);
                self.osc.current_sub_scale = (self.osc.current_sub_scale + delta).max(0.1);
            }
            Command::SetSubScale(val) => {
                let _ = self.client.set_property_f64("sub-scale", val);
                self.osc.current_sub_scale = val;
                let msg = format!("Sub scale: {:.0}%", val * 100.0);
                self.show_toast(msg, 2000);
            }
            Command::SubPosDelta(delta) => {
                let _ = self.client.command(&["add", "sub-pos", &delta.to_string()]);
                self.osc.sub_pos = self.client.get_property_i64("sub-pos").unwrap_or(self.osc.sub_pos);
            }
            Command::SetSubPos(pos) => {
                let _ = self.client.set_property_string("sub-pos", &pos.to_string());
                self.osc.sub_pos = pos;
                self.show_toast(format!("Sub position: {}%", pos), 1800);
            }
            Command::ToggleSubBox => {
                let col = if self.osc.sub_box { "#CC000000" } else { "#00000000" };
                let _ = self.client.set_property_string("sub-back-color", col);
                let style = if self.osc.sub_box { "opaque-box" } else { "outline-and-shadow" };
                let _ = self.client.set_property_string("sub-border-style", style);
                self.show_toast(
                    if self.osc.sub_box { "Subtitle box: On" } else { "Subtitle box: Off" },
                    1800,
                );
            }
            Command::SetAudioDelay(val) => {
                let _ = self.client.set_property_f64("audio-delay", val);
                self.osc.audio_delay = val;
                let msg = if val == 0.0 {
                    "Audio delay: 0 ms (Reset)".to_string()
                } else {
                    format!("Audio delay: {:+.0} ms", val * 1000.0)
                };
                self.show_toast(msg, 2000);
            }
            Command::CycleAudioTrack => {
                let _ = self.client.command(&["keypress", "#"]);
                self.refresh_tracks();
            }
            Command::SetAudioTrack(id) => {
                let _ = self.client.set_property_string("aid", &id.to_string());
                self.refresh_tracks();
                if let Some(t) = self.osc.audio_tracks.iter().find(|t| t.id == id) {
                    let msg = format!("Audio: {}", t.display_label());
                    self.show_toast(msg, 2200);
                }
            }
            Command::SetSubTrack(opt) => {
                match opt {
                    Some(id) => {
                        let _ = self.client.set_property_string("sid", &id.to_string());
                        let _ = self.client.set_property_bool("sub-visibility", true);
                        self.refresh_tracks();
                        if let Some(t) = self.osc.sub_tracks.iter().find(|t| t.id == id) {
                            let msg = format!("Subtitles: {}", t.display_label());
                            self.show_toast(msg, 2200);
                        }
                    }
                    None => {
                        let _ = self.client.set_property_string("sid", "no");
                        self.refresh_tracks();
                        self.show_toast("Subtitles: Off", 2000);
                    }
                }
            }
            Command::ToggleStatsOverlay { detailed: _ } => {
                self.stats.open = !self.stats.open;
                self.osc.stats_open = self.stats.open;
                if self.stats.open {
                    self.stats.refresh(&self.client);
                }
            }
            Command::CycleToneMapping => {
                let cur = self.client.get_property_string("tone-mapping").unwrap_or_else(|| "auto".to_string());
                let next = next_tone_mapping(&cur);
                let _ = self.client.set_property_string("tone-mapping", next.id);
                self.osc.current_tone_mapping = next.id.to_string();
                let msg = format!("Tone-Mapping: {}", next.osd_label);
                self.show_toast(msg, 2500);
            }
            Command::SetToneMapping(id) => {
                let _ = self.client.set_property_string("tone-mapping", id);
                self.osc.current_tone_mapping = id.to_string();
                let label = TONE_MAPPING_OPTIONS
                    .iter()
                    .find(|o| o.id == id)
                    .map_or(id, |o| o.osd_label);
                let msg = format!("Tone-Mapping: {}", label);
                self.show_toast(msg, 2500);
            }
            Command::SetContrastRecovery(val) => {
                let _ = self.client.set_property_f64("hdr-contrast-recovery", val);
                self.osc.current_contrast_recovery = val;
                let msg = if val > 0.0 {
                    format!("HDR Contrast Recovery: {:.1}", val)
                } else {
                    "HDR Contrast Recovery: Disabled".to_string()
                };
                self.show_toast(msg, 2500);
            }
            Command::SetAspectRatio(ratio) => {
                let _ = self.client.set_property_string("video-aspect-override", ratio);
                self.osc.aspect_ratio = ratio.to_string();
                let label = if ratio == "-1" { "Auto" } else { ratio };
                self.show_toast(format!("Aspect Ratio: {}", label), 2000);
            }
            Command::SetColorEq { brightness, contrast, saturation, gamma } => {
                let _ = self.client.set_property_string("brightness", &brightness.to_string());
                let _ = self.client.set_property_string("contrast", &contrast.to_string());
                let _ = self.client.set_property_string("saturation", &saturation.to_string());
                let _ = self.client.set_property_string("gamma", &gamma.to_string());
                self.osc.brightness = brightness;
                self.osc.contrast = contrast;
                self.osc.saturation = saturation;
                self.osc.gamma = gamma;
            }
            Command::ResetColorEq => {
                for prop in ["brightness", "contrast", "saturation", "gamma"] {
                    let _ = self.client.set_property_string(prop, "0");
                }
                self.osc.brightness = 0;
                self.osc.contrast = 0;
                self.osc.saturation = 0;
                self.osc.gamma = 0;
                self.show_toast("Color adjustments reset", 1800);
            }
            Command::CycleRepeatMode => {
                self.ab_loop_stage = (self.ab_loop_stage + 1) % 4;
                match self.ab_loop_stage {
                    0 => {
                        let _ = self.client.set_property_string("loop-file", "no");
                        let _ = self.client.set_property_string("ab-loop-a", "no");
                        let _ = self.client.set_property_string("ab-loop-b", "no");
                        self.osc.repeat_label = "Off".to_string();
                        self.show_toast("Repeat: Off", 1800);
                    }
                    1 => {
                        let _ = self.client.set_property_string("ab-loop-a", "no");
                        let _ = self.client.set_property_string("ab-loop-b", "no");
                        let _ = self.client.set_property_string("loop-file", "inf");
                        self.osc.repeat_label = "Loop file".to_string();
                        self.show_toast("Repeat: Loop file", 1800);
                    }
                    2 => {
                        let pos = self.client.get_time_pos().unwrap_or(0.0);
                        let _ = self.client.set_property_string("loop-file", "no");
                        let _ = self.client.set_property_f64("ab-loop-a", pos);
                        let _ = self.client.set_property_string("ab-loop-b", "no");
                        self.osc.repeat_label = "A-B (set B)".to_string();
                        self.show_toast("A-B Loop: A set (press L for B)", 2200);
                    }
                    _ => {
                        let pos = self.client.get_time_pos().unwrap_or(0.0);
                        let _ = self.client.set_property_f64("ab-loop-b", pos);
                        self.osc.repeat_label = "A-B Loop".to_string();
                        self.show_toast("A-B Loop: Active", 1800);
                    }
                }
            }
            Command::TakeScreenshot => self.take_screenshot(),
            Command::ToggleAlwaysOnTop => {
                self.osc.always_on_top = !self.osc.always_on_top;
                let level = if self.osc.always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                };
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                self.show_toast(
                    if self.osc.always_on_top { "Always on top: On" } else { "Always on top: Off" },
                    1800,
                );
            }
            Command::CycleAudioProfile => {
                let next = next_audio_profile(&self.osc.current_audio_profile);
                self.apply_audio_profile(next.id);
            }
            Command::SetAudioProfile(id) => {
                self.apply_audio_profile(id);
            }
            Command::SelectAudioProfile => {
                self.osc.menu_open = true;
                self.osc.menu_tab = MenuTab::Audio;
            }
            Command::SetStreamQuality(fmt) => {
                let _ = self.client.set_property_string("ytdl-format", fmt);
                self.osc.current_ytdl_format = fmt.to_string();
                self.show_toast("Stream quality updated", 2500);
            }
            Command::ZoomIn => self.apply_zoom_result(step_zoom(self.osc.current_zoom, 0.05)),
            Command::ZoomOut => self.apply_zoom_result(step_zoom(self.osc.current_zoom, -0.05)),
            Command::SetZoomScale(scale) => self.apply_zoom_result(zoom_from_scale(scale)),
            Command::ZoomReset => self.apply_zoom_result(step_zoom(self.osc.current_zoom, 0.0)),
            Command::ToggleFullscreen => self.toggle_fullscreen(),
            Command::OpenFileDialog => self.open_file_dialog(),
            Command::OpenSubtitleDialog => self.open_subtitle_dialog(),
            Command::OpenUrlDialog => {
                if !self.show_url_dialog {
                    self.show_url_dialog = true;
                    self.url_dialog_just_opened = true;
                }
            }
            Command::OpenSettings => {
                self.settings.open = !self.settings.open;
            }
            Command::GoHome => {
                self.go_home();
            }
            Command::Quit => {
                self.client.clear_status_line();
                let _ = self.client.command(&["write-watch-later-config"]);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn take_screenshot(&mut self) {
        if self.state == PlaybackState::Idle {
            return;
        }
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into());
        let dir = PathBuf::from(home).join("Pictures/Vividex");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.show_toast(format!("Screenshot failed: {}", e), 3000);
            return;
        }
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let file_name = format!("vividex_{}.png", secs);
        let full_path = dir.join(&file_name);
        let path_str = full_path.to_string_lossy().to_string();
        // `subtitles` captures exact native resolution with active tone-mapping, color EQ, and subtitles (no stretching or egui chrome).
        match self.client.command(&["screenshot-to-file", &path_str, "subtitles"]) {
            Ok(()) => self.show_toast(format!("Saved: ~/Pictures/Vividex/{}", file_name), 2600),
            Err(e) => self.show_toast(format!("Screenshot failed: {}", e), 3000),
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>, duration_ms: u64) {
        self.toast = Some(Toast::new(msg, duration_ms));
    }

    fn apply_audio_profile(&mut self, id: &str) {
        if let Some(profile) = find_audio_profile(id) {
            self.osc.current_audio_profile = profile.id.to_string();
            if profile.filter.is_empty() {
                let _ = self.client.command(&["af", "remove", "@vividex_audio"]);
            } else {
                let spec = format!("@vividex_audio:{}", profile.filter);
                let _ = self.client.command(&["af", "set", &spec]);
            }
            let msg = format!("Audio Profile: {}", profile.short_name);
            self.show_toast(msg, 2500);
        }
    }

    fn apply_zoom_result(&mut self, (new_zoom, pct, is_reset): (f64, i64, bool)) {
        self.osc.current_zoom = new_zoom;
        let _ = self.client.set_property_f64("video-zoom", new_zoom);
        if is_reset {
            let _ = self.client.set_property_f64("video-pan-x", 0.0);
            let _ = self.client.set_property_f64("video-pan-y", 0.0);
            self.show_toast("Zoom: 100% (Original)", 2000);
        } else {
            let extra = if (132..=138).contains(&pct) {
                " (Crop 2.39:1 / Fill)"
            } else {
                ""
            };
            let msg = format!("Zoom: {}%{}", pct, extra);
            self.show_toast(msg, 2000);
        }
    }

    fn refresh_tracks(&mut self) {
        let all = self.client.get_tracks();
        self.osc.audio_tracks = all.iter().filter(|t| t.track_type == "audio").cloned().collect();
        self.osc.sub_tracks = all.iter().filter(|t| t.track_type == "sub").cloned().collect();
        self.osc.sub_visible = self.client.get_property_bool("sub-visibility");
    }

    fn refresh_osc_props(&mut self) {
        self.osc.paused = self.mpv_paused;
        if let Some(pos) = self.client.get_time_pos() {
            self.osc.time_pos = pos;
        }
        if let Some(dur) = self.client.get_duration() {
            self.osc.duration = dur;
        }
        if let Some(cache) = self.client.get_property_f64("demuxer-cache-time") {
            self.osc.cache_time = cache;
        }
        self.osc.volume = self.client.get_volume();
        self.osc.muted = self.client.get_property_bool("mute");
        self.osc.current_zoom = self.client.get_property_f64("video-zoom").unwrap_or(self.osc.current_zoom);
        self.osc.current_sub_delay = self.client.get_property_f64("sub-delay").unwrap_or(self.osc.current_sub_delay);
        self.osc.current_sub_scale = self.client.get_property_f64("sub-scale").unwrap_or(self.osc.current_sub_scale);
        if self.osc.menu_open {
            self.refresh_tracks();
        }
        self.last_osc_poll = Instant::now();
    }

    fn apply_adaptive_playback_rules(&self) {
        if let Some(dur) = self.client.get_duration() {
            let mode = if should_auto_loop_with_cutoff(dur, self.settings.loop_cutoff_secs) {
                "inf"
            } else {
                "no"
            };
            let _ = self.client.set_property_string("loop-file", mode);
        }
        let skip = match self.settings.deblock_mode.as_str() {
            "default" => "default",
            "all" => "all",
            _ => {
                let w = self.client.get_property_i64("width").unwrap_or(0);
                let h = self.client.get_property_i64("height").unwrap_or(0);
                if should_skip_loop_filter(w, h) { "all" } else { "default" }
            }
        };
        let _ = self.client.set_property_string("vd-lavc-skiploopfilter", skip);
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
            self.show_toast(err_msg, 3000);
        } else {
            let _ = self.client.set_property_bool("sub-visibility", true);
            self.refresh_tracks();
            let msg = format!("Subtitle Loaded: {}", file_name);
            self.show_toast(msg, 3000);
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
            self.show_toast(err_msg, 3000);
        } else {
            if is_network_stream(&target) {
                self.show_toast("Connecting stream...", 3000);
            }
            push_recent_file(&mut self.osc.recent_files, target.clone(), 8);
            let _ = config::save_recent_files(&self.osc.recent_files);
            self.current_media = Some(target);
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        // Escape closes Settings modal cleanly before other actions
        if self.settings.open {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.settings.open = false;
            }
            return;
        }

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

        // I: Toggle native stats overlay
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

        // L: Cycle Repeat / A-B Loop
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::L)) {
            self.execute(Command::CycleRepeatMode, ctx);
        }

        // S: Take screenshot with active tone-mapping
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::S)) {
            self.execute(Command::TakeScreenshot, ctx);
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

        child_ui.vertical_centered(|ui| {
            // Official Vividex logo mark (shared with Settings > About and desktop icon)
            let icon_rect = Rect::from_center_size(
                Pos2::new(center.x, card_rect.min.y + 50.0),
                Vec2::new(42.0, 42.0),
            );
            GraphiteTheme::draw_logo(ui.painter(), icon_rect);

            ui.add_space(80.0);

            ui.label(
                egui::RichText::new("VIVIDEX")
                    .font(GraphiteTheme::display_font(22.0))
                    .extra_letter_spacing(1.8)
                    .color(GraphiteTheme::INK),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Drop a file or choose a source.")
                    .size(12.5)
                    .color(GraphiteTheme::BODY),
            );
            ui.add_space(20.0);
        });

        // Mathematically dead-centered primary & secondary actions (0px radius, exact symmetry)
        let btn_w = 152.0;
        let btn_h = 38.0;
        let btn_gap = 12.0;
        let btn_y = card_rect.min.y + 148.0;
        let btn_pair_x = center.x - (btn_w * 2.0 + btn_gap) * 0.5;
        let file_rect = Rect::from_min_size(Pos2::new(btn_pair_x, btn_y), Vec2::new(btn_w, btn_h));
        let url_rect = Rect::from_min_size(
            Pos2::new(btn_pair_x + btn_w + btn_gap, btn_y),
            Vec2::new(btn_w, btn_h),
        );
        let btn_bottom = file_rect.max.y;

        let resp_file = ui
            .put(
                file_rect,
                egui::Button::new(
                    egui::RichText::new("OPEN FILE")
                        .font(GraphiteTheme::display_font(12.0))
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::INK),
                )
                .fill(GraphiteTheme::CANVAS)
                .stroke(Stroke::new(1.0_f32, GraphiteTheme::INK))
                .rounding(GraphiteTheme::RADIUS_NONE)
                .min_size(Vec2::new(btn_w, btn_h)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp_file.clicked() {
            self.execute(Command::OpenFileDialog, ctx);
        }

        let resp_url = ui
            .put(
                url_rect,
                egui::Button::new(
                    egui::RichText::new("OPEN URL")
                        .font(GraphiteTheme::display_font(12.0))
                        .extra_letter_spacing(1.5)
                        .color(GraphiteTheme::INK),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE))
                .rounding(GraphiteTheme::RADIUS_NONE)
                .min_size(Vec2::new(btn_w, btn_h)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp_url.clicked() {
            self.execute(Command::OpenUrlDialog, ctx);
        }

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
            let badge_w = key_w + 14.0; // 7px left and right padding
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
                GraphiteTheme::INK,
            );
        } else if let Some(ref err) = self.last_error {
            painter.text(
                Pos2::new(center.x, card_rect.max.y + 22.0),
                egui::Align2::CENTER_CENTER,
                err,
                egui::FontId::proportional(12.5),
                GraphiteTheme::INK,
            );
        } else if !self.osc.recent_files.is_empty() {
            let count = self.osc.recent_files.len().min(4);
            let hdr_h = 26.0;
            let row_h = 28.0;
            let box_rect = Rect::from_min_size(
                Pos2::new(card_rect.min.x, card_rect.max.y + 14.0),
                Vec2::new(card_rect.width(), hdr_h + (count as f32) * row_h),
            );
            ui.painter().rect_filled(box_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_SOFT);
            ui.painter().rect_stroke(box_rect, GraphiteTheme::RADIUS_NONE, Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE));
            GraphiteTheme::draw_accent_stripe(
                ui.painter(),
                Rect::from_min_size(box_rect.min, Vec2::new(box_rect.width(), 2.0)),
            );

            // Header bar (`RECENT` + `CLEAR`)
            let hdr_rect = Rect::from_min_size(box_rect.min, Vec2::new(box_rect.width(), hdr_h));
            ui.painter().text(
                Pos2::new(hdr_rect.min.x + 12.0, hdr_rect.center().y + 1.0),
                egui::Align2::LEFT_CENTER,
                "RECENT",
                GraphiteTheme::display_font(9.5),
                GraphiteTheme::INK,
            );
            let clear_rect = Rect::from_center_size(
                Pos2::new(hdr_rect.max.x - 28.0, hdr_rect.center().y + 1.0),
                Vec2::new(46.0, 18.0),
            );
            let clear_resp = ui
                .interact(clear_rect, ui.id().with("home_recent_clear"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if clear_resp.hovered() {
                ui.painter().rect_filled(clear_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_ELEVATED);
            }
            ui.painter().text(
                clear_rect.center(),
                egui::Align2::CENTER_CENTER,
                "CLEAR",
                GraphiteTheme::display_font(8.5),
                GraphiteTheme::INK,
            );
            ui.painter().line_segment(
                [Pos2::new(hdr_rect.min.x, hdr_rect.max.y), Pos2::new(hdr_rect.max.x, hdr_rect.max.y)],
                Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
            );

            let clear_all = clear_resp.clicked();
            let mut open_recent = None;
            let mut y = hdr_rect.max.y;
            for (idx, item) in self.osc.recent_files.iter().take(4).enumerate() {
                let row_rect = Rect::from_min_size(
                    Pos2::new(box_rect.min.x + 1.0, y),
                    Vec2::new(box_rect.width() - 2.0, row_h),
                );
                let resp = ui
                    .interact(row_rect, ui.id().with(("home_recent", item.as_str())), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(row_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_ELEVATED);
                    ui.painter().rect_filled(
                        Rect::from_min_size(row_rect.min, Vec2::new(3.0, row_rect.height())),
                        GraphiteTheme::RADIUS_NONE,
                        GraphiteTheme::STRIPE_BLUE,
                    );
                }
                let lbl = recent_display_label(item);
                let mut job = egui::text::LayoutJob::single_section(
                    lbl,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(11.5),
                        color: GraphiteTheme::INK,
                        ..Default::default()
                    },
                );
                job.wrap = egui::text::TextWrapping {
                    max_width: row_rect.width() - 24.0,
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let g = ui.painter().layout_job(job);
                ui.painter().galley(
                    Pos2::new(row_rect.min.x + 12.0, row_rect.center().y - g.size().y * 0.5),
                    g,
                    GraphiteTheme::INK,
                );
                if idx + 1 < count {
                    ui.painter().line_segment(
                        [Pos2::new(row_rect.min.x, row_rect.max.y), Pos2::new(row_rect.max.x, row_rect.max.y)],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(60, 60, 60, 140)),
                    );
                }
                if resp.clicked() {
                    open_recent = Some(item.clone());
                }
                y += row_h;
            }
            if clear_all {
                self.osc.recent_files.clear();
                let _ = config::save_recent_files(&self.osc.recent_files);
            } else if let Some(path) = open_recent {
                self.load_media(path);
            }
        }
    }
}

impl eframe::App for VividexApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll background self-updater events without blocking playback/UI
        if let Some(rx) = self.update_rx.as_ref() {
            if let Ok(evt) = rx.try_recv() {
                match evt {
                    UpdateEvent::CheckDone { res, silent } => match res {
                        UpdateCheck::UpToDate { current } => {
                            self.settings.update_state = UpdateUiState::UpToDate;
                            if !silent {
                                self.show_toast(format!("Up to date (v{})", current), 2400);
                            }
                        }
                        UpdateCheck::NoReleases { current } => {
                            self.settings.update_state = UpdateUiState::NoReleases;
                            if !silent {
                                self.show_toast(format!("No releases published yet (v{})", current), 2800);
                            }
                        }
                        UpdateCheck::Available(info) => {
                            let tag = info.tag.clone();
                            self.settings.update_state = UpdateUiState::Available(info);
                            self.show_toast(format!("Update available: {} — Settings > About", tag), 4000);
                        }
                        UpdateCheck::Error(err) => {
                            if !silent {
                                self.settings.update_state = UpdateUiState::Error(err.clone());
                                self.show_toast(err, 3000);
                            }
                        }
                    },
                    UpdateEvent::InstallDone(res) => match res {
                        Ok(tag) => {
                            self.settings.update_state = UpdateUiState::Installed(tag.clone());
                            self.show_toast(format!("Updated to {} — restart now", tag), 4000);
                        }
                        Err(err) => {
                            self.settings.update_state = UpdateUiState::Error(err.clone());
                            self.show_toast(err, 3500);
                        }
                    },
                }
                self.update_rx = None;
            }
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
                    self.apply_adaptive_playback_rules();
                    self.refresh_osc_props();
                    self.refresh_tracks();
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
                            self.osc.paused = v;
                            if self.state == PlaybackState::Playing || self.state == PlaybackState::Paused {
                                self.state = if v { PlaybackState::Paused } else { PlaybackState::Playing };
                            }
                        }
                        ("duration", PropertyValue::Double(d)) => {
                            self.osc.duration = d;
                            let mode = if should_auto_loop_with_cutoff(d, self.settings.loop_cutoff_secs) { "inf" } else { "no" };
                            let _ = self.client.set_property_string("loop-file", mode);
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
                    self.show_toast("Please open a video before loading subtitles", 3000);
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
        let mut deferred_osc_output = OscOutput::default();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK).inner_margin(0.0))
            .show(ctx, |ui| {
                let available_size = ui.available_size();
                let (rect, response) = ui.allocate_exact_size(available_size, Sense::click_and_drag());

                let mut edge_resize_cursor = None;

                // Edge resizing when borderless (not fullscreen and not maximized)
                if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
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
                }

                // Track pointer activity for OSC & cursor auto-hide (1000ms hold, 250ms fade)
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

                        let is_playback = matches!(self.state, PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Eof);
                let elapsed = self.last_mouse_activity.elapsed();
                let osc_alpha = if !is_playback {
                    1.0
                } else if self.osc.menu_open || self.osc.dragging_seek {
                    1.0
                } else if elapsed <= Duration::from_millis(1000) {
                    1.0
                } else {
                    let fade_ms = (elapsed.as_secs_f32() * 1000.0) - 1000.0;
                    (1.0 - fade_ms / 250.0).clamp(0.0, 1.0)
                };

                if is_playback && (osc_alpha > 0.01 || self.osc.menu_open) {
                    if self.last_osc_poll.elapsed() >= Duration::from_millis(100) {
                        self.refresh_osc_props();
                    }
                    if osc_alpha > 0.0 && osc_alpha < 1.0 {
                        ctx.request_repaint_after(Duration::from_millis(16));
                    } else if !self.osc.menu_open && !self.osc.dragging_seek {
                        ctx.request_repaint_after(Duration::from_millis(1000).saturating_sub(elapsed).max(Duration::from_millis(16)));
                    }
                }

                if is_playback && self.stats.open && self.stats.last_poll.elapsed() >= Duration::from_millis(250) {
                    self.stats.refresh(&self.client);
                }
                if is_playback && self.stats.open {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }

                // Cursor management: Edge resize > Auto-hide only when OSC is fully hidden during playback
                if let Some(cursor) = edge_resize_cursor {
                    ctx.set_cursor_icon(cursor);
                } else if is_playback && osc_alpha <= 0.01 && !self.osc.menu_open && !self.osc.dragging_seek {
                    ctx.set_cursor_icon(egui::CursorIcon::None);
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
                            GraphiteTheme::display_font(18.0),
                            GraphiteTheme::INK,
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
                        GraphiteTheme::display_font(11.5),
                        GraphiteTheme::INK,
                    );
                }

                // Native egui Titlebar (always visible on shell; fades with OSC during playback)
                if is_playback {
                    osc::draw_titlebar(
                        ui,
                        rect,
                        &self.last_title,
                        self.maximized,
                        self.fullscreen,
                        self.osc.always_on_top,
                        osc_alpha,
                        false,
                        &mut deferred_osc_output,
                    );
                    osc::draw_bottombar(
                        ui,
                        rect,
                        &mut self.osc,
                        self.fullscreen,
                        osc_alpha,
                        &mut deferred_osc_output,
                    );
                    osc::draw_menu(ui, rect, &mut self.osc, &mut deferred_osc_output);
                    stats::draw_stats(ui, rect, &mut self.stats, &mut deferred_osc_output.pointer_over_ui);
                    self.osc.stats_open = self.stats.open;

                    // Keep OSC & cursor awake while hovering titlebar, bottombar, or menu
                    if deferred_osc_output.pointer_over_ui {
                        self.last_mouse_activity = Instant::now();
                    }

                    // Double-click, right-click, and scroll wheel act on the video surface only
                    // (never when hovering titlebar, bottombar, OSC menu, stats, or open modals).
                    let modal_open = self.settings.open || self.show_url_dialog;
                    if !deferred_osc_output.pointer_over_ui && !modal_open {
                        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                        if scroll_y > 4.0 {
                            let _ = self.client.command(&["keypress", "WHEEL_UP"]);
                            self.osc.volume = self.client.get_volume();
                        } else if scroll_y < -4.0 {
                            let _ = self.client.command(&["keypress", "WHEEL_DOWN"]);
                            self.osc.volume = self.client.get_volume();
                        }
                        if response.double_clicked() {
                            deferred_osc_output.commands.push(Command::ToggleFullscreen);
                        }
                        if response.clicked() && self.osc.menu_open {
                            self.osc.menu_open = false;
                        }
                        if response.secondary_clicked() {
                            deferred_osc_output.commands.push(Command::TogglePause);
                        }
                    }
                } else {
                    osc::draw_titlebar(
                        ui,
                        rect,
                        "VIVIDEX",
                        self.maximized,
                        self.fullscreen,
                        self.osc.always_on_top,
                        1.0,
                        true,
                        &mut deferred_osc_output,
                    );
                }
                if !self.settings.open {
                    stats::draw_toast(ui, rect, &mut self.toast, ctx);
                }
            });

        // Apply actions emitted by titlebar / OSC / menu
        if deferred_osc_output.start_drag {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if deferred_osc_output.minimize {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if deferred_osc_output.toggle_maximize {
            self.maximized = !self.maximized;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
        }
        if deferred_osc_output.open_settings {
            self.settings.open = !self.settings.open;
        }
        if deferred_osc_output.close {
            self.execute(Command::Quit, ctx);
        }
        for cmd in deferred_osc_output.commands {
            self.execute(cmd, ctx);
        }

        // Floating Modal: Settings (`PLAYBACK`, `PERFORMANCE`, `SHORTCUTS`, `ABOUT`)
        if self.settings.open {
            let is_pb = matches!(self.state, PlaybackState::Playing | PlaybackState::Paused | PlaybackState::Eof);
            let status_msg = self.toast.as_ref().filter(|t| t.alpha() > 0.01).map(|t| t.message.clone());
            if self.toast.as_ref().is_some_and(|t| t.alpha() <= 0.01) {
                self.toast = None;
            }
            let mut s_out = SettingsOutput::default();
            if status_msg.is_some() {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            settings::draw_settings(ctx, is_pb, status_msg.as_deref(), &mut self.settings, &mut s_out);
            if s_out.reset_defaults {
                self.settings.reset_defaults();
                self.osc.current_ytdl_format = self.settings.ytdl_format.clone();
                self.osc.current_audio_profile = self.settings.audio_profile.clone();
                self.osc.current_tone_mapping = self.settings.tone_mapping.clone();
                self.apply_settings_to_mpv();
                self.save_settings();
                self.show_toast("Settings reset to defaults", 2400);
            } else if s_out.changed {
                self.osc.current_ytdl_format = self.settings.ytdl_format.clone();
                self.osc.current_audio_profile = self.settings.audio_profile.clone();
                self.osc.current_tone_mapping = self.settings.tone_mapping.clone();
                self.apply_settings_to_mpv();
                self.save_settings();
                if s_out.fbo_restart_needed {
                    self.show_toast("Saved — restart to apply FBO precision", 3200);
                } else {
                    self.show_toast("Settings saved", 1600);
                }
            }
            if s_out.check_updates && self.update_rx.is_none() {
                self.settings.update_state = UpdateUiState::Checking;
                let (tx, rx) = std::sync::mpsc::channel();
                let wake = ctx.clone();
                std::thread::spawn(move || {
                    let res = updater::check_for_updates();
                    let _ = tx.send(UpdateEvent::CheckDone { res, silent: false });
                    wake.request_repaint();
                });
                self.update_rx = Some(rx);
            }
            if let Some(release) = s_out.install_update {
                if self.update_rx.is_none() {
                    self.settings.update_state = UpdateUiState::Updating(release.tag.clone());
                    let (tx, rx) = std::sync::mpsc::channel();
                    let wake = ctx.clone();
                    std::thread::spawn(move || {
                        let res = updater::download_and_install(&release);
                        let _ = tx.send(UpdateEvent::InstallDone(res));
                        wake.request_repaint();
                    });
                    self.update_rx = Some(rx);
                }
            }
            if s_out.restart_app {
                self.save_settings();
                if self.settings.save_position {
                    let _ = self.client.command(&["write-watch-later-config"]);
                }
                // Release the single-instance IPC socket BEFORE spawning the updated binary.
                self._ipc_server = None;
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if let Some(url) = s_out.open_url {
                open_url_in_browser(&url);
            }
            if s_out.go_home {
                self.go_home();
            } else if s_out.close {
                self.settings.open = false;
            }
        }

        // Floating Modal: Open Stream URL Dialog (DESIGN.md sharp 0px + 3px accent stripe)
        if self.show_url_dialog {
            let mut should_close = false;
            let mut submit_url = None;

            // Dim scrim below the modal (Middle order), dialog rendered above (Foreground order)
            let screen_rect = ctx.screen_rect();
            let scrim_rect = Rect::from_min_max(
                Pos2::new(screen_rect.min.x, screen_rect.min.y + osc::TITLEBAR_H),
                screen_rect.max,
            );
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                egui::Id::new("url_dialog_scrim"),
            ))
            .rect_filled(
                scrim_rect,
                GraphiteTheme::RADIUS_NONE,
                Color32::from_rgba_unmultiplied(0, 0, 0, 195),
            );

            egui::Window::new("OPEN STREAM")
                .order(egui::Order::Foreground)
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(452.0, 166.0))
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(GraphiteTheme::CANVAS)
                        .stroke(Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE))
                        .rounding(GraphiteTheme::RADIUS_NONE)
                        .inner_margin(0.0),
                )
                .show(ctx, |ui| {
                    let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(452.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(hdr_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::SURFACE_SOFT);
                    ui.painter().line_segment(
                        [
                            Pos2::new(hdr_rect.min.x, hdr_rect.max.y - 0.5),
                            Pos2::new(hdr_rect.max.x, hdr_rect.max.y - 0.5),
                        ],
                        Stroke::new(1.0_f32, GraphiteTheme::HAIRLINE),
                    );
                    GraphiteTheme::draw_accent_stripe(
                        ui.painter(),
                        Rect::from_min_size(hdr_rect.min, Vec2::new(hdr_rect.width(), 3.0)),
                    );
                    ui.painter().text(
                        Pos2::new(hdr_rect.min.x + 16.0, hdr_rect.center().y + 1.0),
                        egui::Align2::LEFT_CENTER,
                        "OPEN STREAM",
                        GraphiteTheme::display_font(11.5),
                        GraphiteTheme::INK,
                    );
                    let x_rect = Rect::from_min_size(
                        Pos2::new(hdr_rect.max.x - 36.0, hdr_rect.min.y),
                        Vec2::new(36.0, 34.0),
                    );
                    let x_resp = ui
                        .interact(x_rect, ui.id().with("url_modal_close"), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if x_resp.hovered() {
                        ui.painter().rect_filled(x_rect, GraphiteTheme::RADIUS_NONE, GraphiteTheme::STRIPE_RED);
                    }
                    let xc = x_rect.center();
                    let xs = Stroke::new(1.25_f32, GraphiteTheme::INK);
                    ui.painter().line_segment([Pos2::new(xc.x - 4.0, xc.y - 4.0), Pos2::new(xc.x + 4.0, xc.y + 4.0)], xs);
                    ui.painter().line_segment([Pos2::new(xc.x + 4.0, xc.y - 4.0), Pos2::new(xc.x - 4.0, xc.y + 4.0)], xs);
                    if x_resp.clicked() {
                        should_close = true;
                    }

                    egui::Frame::none()
                        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Paste a stream or direct video URL.")
                                        .size(12.5)
                                        .color(GraphiteTheme::BODY),
                                );
                                ui.add_space(10.0);

                                let text_edit = egui::TextEdit::singleline(&mut self.url_input)
                                    .hint_text("https://...")
                                    .desired_width(ui.available_width())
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
                                                    .font(GraphiteTheme::display_font(12.0))
                                                    .color(GraphiteTheme::INK)
                                                    .extra_letter_spacing(1.5),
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
                                                    .font(GraphiteTheme::display_font(12.0))
                                                    .extra_letter_spacing(1.5)
                                                    .color(GraphiteTheme::INK),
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
        self.save_settings();

        self.inhibitor.set_active(false);
        self.client.clear_status_line();
        if self.settings.save_position {
            let _ = self.client.command(&["write-watch-later-config"]);
        }
        {
            let mut guard = self.render_ctx.lock().unwrap();
            *guard = None;
        }
        self.client.stop();
    }
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
