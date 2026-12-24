#![allow(dead_code)]
//! Safe wrapper around mpv_handle for player commands, options, and property queries.

use crate::ffi::*;
use std::ffi::{c_void, CStr, CString};
use std::io::{IsTerminal, Write};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub struct MpvClient {
    handle: *mut mpv_handle,
    status_line_active: AtomicBool,
    last_error_log: Mutex<Option<String>>,
}

// mpv_handle is safe to send between threads when using thread-safe client API calls.
unsafe impl Send for MpvClient {}
unsafe impl Sync for MpvClient {}

#[derive(Debug, Clone)]
pub enum PropertyValue {
    Flag(bool),
    Double(f64),
    Str(String),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub id: i64,
    pub track_type: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<i64>,
    pub selected: bool,
    pub external: bool,
}

impl TrackInfo {
    /// Human-readable single-line label for menus and toasts.
    pub fn display_label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(title) = self.title.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(title.trim().to_string());
        }
        if let Some(lang) = self.lang.as_deref().filter(|s| !s.trim().is_empty()) {
            let lang_clean = lang.trim();
            if parts.iter().all(|p| !p.eq_ignore_ascii_case(lang_clean)) {
                parts.push(lang_clean.to_string());
            }
        }
        if parts.is_empty() {
            parts.push(format!("Track {}", self.id));
        }
        if let Some(codec) = self.codec.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(codec.trim().to_ascii_uppercase());
        }
        if self.track_type == "audio" {
            if let Some(ch) = self.channels.filter(|&c| c > 0) {
                parts.push(format!("{}ch", ch));
            }
        }
        if self.external {
            parts.push("EXT".to_string());
        }
        parts.join(" · ")
    }
}

#[derive(Debug, Clone)]
pub enum MpvEvent {
    Shutdown,
    StartFile,
    FileLoaded,
    EndFile(Option<String>),
    ClientMessage(Vec<String>),
    PropertyChange { name: String, value: PropertyValue },
    Other(mpv_event_id),
}

impl MpvClient {
    /// Creates and initializes a new mpv client with Vividex's default `Auto` preset.
    pub fn new() -> Result<Self, String> {
        Self::new_with_fbo("auto")
    }

    /// Creates and initializes a new mpv client using the requested OpenGL `fbo-format`.
    pub fn new_with_fbo(fbo_format: &str) -> Result<Self, String> {
        let handle = unsafe { mpv_create() };
        if handle.is_null() {
            return Err("Failed to create mpv instance".to_string());
        }

        // Stream mpv's diagnostic, track, and error messages so terminal launches match mpv output.
        unsafe { mpv_request_log_messages(handle, b"info\0".as_ptr() as *const std::os::raw::c_char) };

        let client = Self {
            handle,
            status_line_active: AtomicBool::new(false),
            last_error_log: Mutex::new(None),
        };

        // Configure Vividex cross-platform `Auto` defaults before initialization
        client.set_option("vo", "libmpv")?;
        client.set_option("gpu-api", "opengl")?;
        client.set_option("keep-open", "yes")?;
        client.set_option("idle", "yes")?;
        client.set_option("hwdec", "auto-safe")?;

        client.set_option("scale", "spline36")?;
        client.set_option("cscale", "spline36")?;
        client.set_option("dscale", "spline36")?;
        client.set_option("dither", "fruit")?;
        client.set_option("tone-mapping", "auto")?; // Default to untouched original colors; T cycles HDR curves
        client.set_option("hdr-compute-peak", "no")?;
        client.set_option("framedrop", "vo")?;
        client.set_option("ao", "pipewire,pulse,alsa")?;
        client.set_option("audio-client-name", "Vividex")?;
        client.set_option("audio-channels", "auto-safe")?;
        client.set_option("audio-format", "float")?;
        client.set_option("audio-resample-filter-size", "32")?;
        client.set_option("audio-resample-cutoff", "0.99")?;
        client.set_option("volume-max", "200")?;
        client.set_option("audio-pitch-correction", "yes")?;
        client.set_option("sub-auto", "fuzzy")?;
        client.set_option("sub-codepage", "auto")?;
        client.set_option("screenshot-format", "png")?;
        client.set_option("screenshot-tag-colorspace", "yes")?;

        // Online streaming & yt-dlp integration
        client.set_option("ytdl", "yes")?;
        client.set_option("ytdl-format", "bestvideo[height<=?1080]+bestaudio/best")?;

        // Automatic resume playback (save position, audio track, and subtitle state on quit)
        #[cfg(target_os = "windows")]
        let state_dir = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("APPDATA"))
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join("Vividex")
            .join("watch_later");
        #[cfg(not(target_os = "windows"))]
        let state_dir = std::env::var("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                std::path::PathBuf::from(home).join(".local/state")
            })
            .join("vividex/watch_later");
        let _ = std::fs::create_dir_all(&state_dir);
        if let Some(state_str) = state_dir.to_str() {
            let _ = client.set_option("watch-later-directory", state_str);
        }
        client.set_option("save-position-on-quit", "yes")?;
        client.set_option("write-filename-in-watch-later-config", "yes")?;

        // Disable mpv's Lua OSC and stats overlay; Vividex renders native egui equivalents.
        client.set_option("border", "no")?;
        client.set_option("title", "Vividex")?;
        client.set_option("osc", "no")?;
        client.set_option("load-scripts", "yes")?; // Needed for built-in ytdl_hook
        client.set_option("load-stats-overlay", "no")?;
        client.set_option("osd-font", "Noto Sans")?;
        client.set_option("osd-bold", "no")?;
        client.set_option("osd-font-size", "28")?;
        client.set_option("osd-color", "#FFFFFFFF")?;
        client.set_option("osd-border-color", "#E6000000")?;
        client.set_option("osd-border-size", "1.5")?;
        client.set_option("osd-shadow-offset", "0")?;
        client.set_option("osd-margin-y", "44")?;
        client.set_option("osd-bar-h", "1.0")?;
        client.set_option("osd-bar-w", "32")?;
        client.set_option("osd-bar-border-size", "0")?;
        client.set_option("osd-back-color", "#D9000000")?;
        client.set_option("sub-font", "Noto Sans")?;
        client.set_option("input-cursor", "yes")?;
        client.set_option("cursor-autohide", "no")?; // egui owns cursor auto-hide; mpv's stalls vo=libmpv ~195ms per transition
        client.set_option("input-default-bindings", "yes")?;

        // Balanced playback defaults (overridden live from Settings presets)
        client.set_option("fbo-format", fbo_format)?;
        client.set_option("opengl-pbo", "yes")?;
        client.set_option("linear-downscaling", "no")?;
        client.set_option("sigmoid-upscaling", "no")?;
        client.set_option("correct-downscaling", "no")?;
        client.set_option("vd-lavc-threads", "0")?;
        client.set_option("vd-lavc-dr", "yes")?;
        client.set_option("vd-lavc-fast", "yes")?;
        client.set_option("vd-lavc-skiploopfilter", "default")?;
        client.set_option("vd-lavc-framedrop", "nonref")?;
        client.set_option("demuxer-max-bytes", "512M")?;
        client.set_option("demuxer-readahead-secs", "60")?;
        client.set_option("demuxer-max-back-bytes", "150M")?;
        client.set_option("video-timing-offset", "0")?;

        // Enable IPC socket / named pipe for test harness and automation (per-instance PID)
        #[cfg(target_os = "windows")]
        {
            let pipe = format!(r"\\.\pipe\vividex_mpv_{}", std::process::id());
            let _ = client.set_option("input-ipc-server", &pipe);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let sock_name = format!("vividex_mpv_{}.sock", std::process::id());
            let sock_path = std::env::var("XDG_RUNTIME_DIR")
                .map(|r| std::path::PathBuf::from(r).join(&sock_name))
                .unwrap_or_else(|_| std::env::temp_dir().join(&sock_name));
            let _ = std::fs::remove_file(&sock_path);
            if let Some(sock_str) = sock_path.to_str() {
                let _ = client.set_option("input-ipc-server", sock_str);
            }
        }

        let res = unsafe { mpv_initialize(handle) };
        if res < 0 {
            return Err(format!("Failed to initialize mpv (code {})", res));
        }

        // Unbind mpv's internal double-click binding so that Vividex window management
        // coordinates fullscreen toggles without double-toggle race conditions.
        let _ = client.command(&["keybind", "MBTN_LEFT_DBL", "ignore"]);

        // Scroll wheel adjusts volume by exactly 1% per notch
        let _ = client.command(&["keybind", "WHEEL_UP", "add volume 1"]);
        let _ = client.command(&["keybind", "WHEEL_DOWN", "add volume -1"]);

        // Subtitle bindings for direct mpv input handling
        let _ = client.command(&["keybind", "Ctrl+s", "script-message vividex-open-subtitles"]);
        let _ = client.command(&["keybind", "z", "add sub-delay -0.1"]);
        let _ = client.command(&["keybind", "x", "add sub-delay 0.1"]);
        let _ = client.command(&["keybind", "Shift+Z", "add sub-scale 0.1"]);
        let _ = client.command(&["keybind", "Shift+X", "add sub-scale -0.1"]);

        // Online streaming URL prompt bindings
        let _ = client.command(&["keybind", "u", "script-message vividex-open-url"]);
        let _ = client.command(&["keybind", "U", "script-message vividex-open-url"]);

        let _ = client.observe_property("pause", MPV_FORMAT_FLAG);
        let _ = client.observe_property("idle-active", MPV_FORMAT_FLAG);
        let _ = client.observe_property("fullscreen", MPV_FORMAT_FLAG);
        let _ = client.observe_property("media-title", MPV_FORMAT_STRING);
        let _ = client.observe_property("duration", MPV_FORMAT_DOUBLE);

        Ok(client)
    }

    pub fn raw_handle(&self) -> *mut mpv_handle {
        self.handle
    }

    pub fn observe_property(&self, name: &str, format: mpv_format) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let res = unsafe { mpv_observe_property(self.handle, 0, c_name.as_ptr(), format) };
        if res < 0 {
            Err(format!("mpv_observe_property('{}') failed: {}", name, res))
        } else {
            Ok(())
        }
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let c_val = CString::new(value).map_err(|e| e.to_string())?;
        let res = unsafe {
            mpv_set_option_string(self.handle, c_name.as_ptr(), c_val.as_ptr())
        };
        if res < 0 {
            Err(format!("mpv_set_option_string('{}', '{}') failed: {}", name, value, res))
        } else {
            Ok(())
        }
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let c_val = CString::new(value).map_err(|e| e.to_string())?;
        let res = unsafe {
            mpv_set_property_string(self.handle, c_name.as_ptr(), c_val.as_ptr())
        };
        if res < 0 {
            Err(format!("mpv_set_property_string('{}', '{}') failed: {}", name, value, res))
        } else {
            Ok(())
        }
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let c_strings: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const std::os::raw::c_char> = c_strings.iter().map(|cs| cs.as_ptr()).collect();
        ptrs.push(ptr::null());

        let res = unsafe { mpv_command(self.handle, ptrs.as_ptr()) };
        if res < 0 {
            Err(format!("mpv_command failed with code {}", res))
        } else {
            Ok(())
        }
    }

    pub fn load_file(&self, path: &str) -> Result<(), String> {
        let res = self.command(&["loadfile", path, "replace"]);
        let _ = self.set_property_bool("ao-mute", false);
        res
    }

    pub fn play(&self) {
        let _ = self.set_property_bool("pause", false);
    }

    pub fn pause(&self) {
        let _ = self.set_property_bool("pause", true);
    }

    pub fn toggle_pause(&self) {
        let is_paused = self.get_paused();
        let _ = self.set_property_bool("pause", !is_paused);
    }

    pub fn stop(&self) {
        let _ = self.command(&["stop"]);
    }

    pub fn seek(&self, seconds: f64, exact: bool) {
        let mode = if exact { "exact" } else { "relative" };
        let sec_str = format!("{:.3}", seconds);
        let _ = self.command(&["seek", &sec_str, mode]);
    }

    pub fn seek_absolute(&self, seconds: f64) {
        let sec_str = format!("{:.3}", seconds);
        let _ = self.command(&["seek", &sec_str, "absolute"]);
    }

    pub fn set_property_bool(&self, name: &str, val: bool) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let mut int_val: i32 = if val { 1 } else { 0 };
        let res = unsafe {
            mpv_set_property(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                std::ptr::from_mut(&mut int_val).cast::<c_void>(),
            )
        };
        if res < 0 {
            Err(format!("set_property_bool('{}') failed: {}", name, res))
        } else {
            Ok(())
        }
    }

    pub fn get_property_bool(&self, name: &str) -> bool {
        let Ok(c_name) = CString::new(name) else { return false };
        let mut val: i32 = 0;
        let res = unsafe {
            mpv_get_property(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                std::ptr::from_mut(&mut val).cast::<c_void>(),
            )
        };
        res >= 0 && val != 0
    }

    pub fn get_property_f64(&self, name: &str) -> Option<f64> {
        let c_name = CString::new(name).ok()?;
        let mut val: f64 = 0.0;
        let res = unsafe {
            mpv_get_property(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                std::ptr::from_mut(&mut val).cast::<c_void>(),
            )
        };
        if res >= 0 {
            Some(val)
        } else {
            None
        }
    }

    pub fn get_property_string(&self, name: &str) -> Option<String> {
        let c_name = CString::new(name).ok()?;
        let c_val = unsafe { mpv_get_property_string(self.handle, c_name.as_ptr()) };
        if c_val.is_null() {
            None
        } else {
            let res = unsafe { CStr::from_ptr(c_val).to_string_lossy().into_owned() };
            unsafe { mpv_free(c_val as *mut c_void) };
            Some(res)
        }
    }

    pub fn set_property_f64(&self, name: &str, val: f64) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let mut float_val = val;
        let res = unsafe {
            mpv_set_property(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                std::ptr::from_mut(&mut float_val).cast::<c_void>(),
            )
        };
        if res < 0 {
            Err(format!("set_property_f64('{}') failed: {}", name, res))
        } else {
            Ok(())
        }
    }

    pub fn get_paused(&self) -> bool {
        self.get_property_bool("pause")
    }

    pub fn get_idle_active(&self) -> bool {
        self.get_property_bool("idle-active")
    }

    pub fn get_time_pos(&self) -> Option<f64> {
        self.get_property_f64("time-pos")
    }

    pub fn get_duration(&self) -> Option<f64> {
        self.get_property_f64("duration")
    }

    pub fn get_volume(&self) -> f64 {
        self.get_property_f64("volume").unwrap_or(100.0)
    }

    pub fn set_volume(&self, vol: f64) {
        let _ = self.set_property_f64("volume", vol.clamp(0.0, 150.0));
    }

    pub fn get_mute(&self) -> bool {
        self.get_property_bool("mute")
    }

    pub fn set_mute(&self, mute: bool) {
        let _ = self.set_property_bool("mute", mute);
    }

    pub fn get_media_title(&self) -> Option<String> {
        let c_name = CString::new("media-title").ok()?;
        let ptr = unsafe { mpv_get_property_string(self.handle, c_name.as_ptr()) };
        if ptr.is_null() {
            None
        } else {
            let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
            unsafe { mpv_free(ptr as *mut c_void) };
            Some(s)
        }
    }

    pub fn get_dropped_frames(&self) -> (i64, i64) {
        let total = self.get_property_i64("frame-drop-count").unwrap_or(0);
        let dec = self.get_property_i64("decoder-frame-drop-count").unwrap_or(0);
        (total, dec)
    }

    pub fn get_avsync(&self) -> Option<f64> {
        self.get_property_f64("avsync")
    }

    pub fn get_estimated_fps(&self) -> Option<f64> {
        self.get_property_f64("estimated-vf-fps")
    }

    pub fn cycle_subtitles(&self) {
        let _ = self.command(&["cycle", "sub"]);
    }

    pub fn cycle_audio(&self) {
        let _ = self.command(&["cycle", "audio"]);
    }

    /// Queries mpv's active audio and subtitle tracks safely via scalar properties.
    pub fn get_tracks(&self) -> Vec<TrackInfo> {
        let count = self.get_property_i64("track-list/count").unwrap_or(0);
        let mut tracks = Vec::new();
        for i in 0..count {
            let prefix = format!("track-list/{}", i);
            let Some(track_type) = self.get_property_string(&format!("{}/type", prefix)) else {
                continue;
            };
            if track_type != "audio" && track_type != "sub" {
                continue;
            }
            let Some(id) = self.get_property_i64(&format!("{}/id", prefix)) else {
                continue;
            };
            tracks.push(TrackInfo {
                id,
                track_type,
                title: self.get_property_string(&format!("{}/title", prefix)),
                lang: self.get_property_string(&format!("{}/lang", prefix)),
                codec: self.get_property_string(&format!("{}/codec", prefix)),
                channels: self.get_property_i64(&format!("{}/demux-channel-count", prefix)),
                selected: self.get_property_bool(&format!("{}/selected", prefix)),
                external: self.get_property_bool(&format!("{}/external", prefix)),
            });
        }
        tracks
    }

    pub fn get_property_i64(&self, name: &str) -> Option<i64> {
        let c_name = CString::new(name).ok()?;
        let mut val: i64 = 0;
        let res = unsafe {
            mpv_get_property(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_INT64,
                std::ptr::from_mut(&mut val).cast::<c_void>(),
            )
        };
        if res >= 0 {
            Some(val)
        } else {
            None
        }
    }

    pub fn clear_status_line(&self) {
        if self.status_line_active.swap(false, Ordering::AcqRel) {
            print!("\r\x1b[2K");
            let _ = std::io::stdout().flush();
        }
    }

    pub fn print_status_line(&self) {
        if !std::io::stdout().is_terminal() {
            return;
        }
        let Some(pos) = self.get_time_pos() else {
            return;
        };
        let paused = if self.get_paused() { "(Paused) " } else { "" };
        let fmt_time = |secs: f64| -> String {
            let s = secs.max(0.0) as u64;
            format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
        };
        let mut line = format!("\r\x1b[2K{}AV: {}", paused, fmt_time(pos));
        if let Some(dur) = self.get_duration().filter(|&d| d > 0.0) {
            let pct = ((pos / dur) * 100.0).clamp(0.0, 100.0) as u64;
            line.push_str(&format!(" / {} ({}%)", fmt_time(dur), pct));
        }
        if let Some(cache_s) = self.get_property_f64("demuxer-cache-duration").filter(|&c| c > 0.0) {
            line.push_str(&format!(" Cache: {:.0}s", cache_s));
        }
        print!("{}", line);
        let _ = std::io::stdout().flush();
        self.status_line_active.store(true, Ordering::Release);
    }

    pub fn poll_events(&self) -> Vec<MpvEvent> {
        let mut events = Vec::new();
        loop {
            let event = unsafe { mpv_wait_event(self.handle, 0.0) };
            if event.is_null() {
                break;
            }
            let id = unsafe { (*event).event_id };
            if id == MPV_EVENT_NONE {
                break;
            }
            if id == MPV_EVENT_LOG_MESSAGE {
                let data = unsafe { (*event).data };
                if !data.is_null() {
                    let msg = unsafe { &*(data as *const mpv_event_log_message) };
                    let prefix = if msg.prefix.is_null() {
                        ""
                    } else {
                        unsafe { CStr::from_ptr(msg.prefix) }.to_str().unwrap_or("")
                    };
                    let level = if msg.level.is_null() {
                        ""
                    } else {
                        unsafe { CStr::from_ptr(msg.level) }.to_str().unwrap_or("")
                    };
                    let text = if msg.text.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(msg.text) }.to_string_lossy().into_owned()
                    };
                    if !text.is_empty() {
                        self.clear_status_line();
                        if matches!(level, "fatal" | "error") {
                            let trimmed = text.trim();
                            if !trimmed.starts_with("Failed to recognize file format")
                                && !trimmed.starts_with("youtube-dl failed")
                            {
                                let mut guard = self.last_error_log.lock().unwrap();
                                if guard.is_none() {
                                    // Keep the concise first line/sentence without noisy doc URLs
                                    let short = trimmed.split(" See  http").next().unwrap_or(trimmed);
                                    *guard = Some(short.chars().take(120).collect());
                                }
                            }
                        }
                        let line = if prefix == "cplayer" || prefix.is_empty() {
                            text
                        } else {
                            format!("[{}] {}", prefix, text)
                        };
                        if matches!(level, "fatal" | "error" | "warn") {
                            eprint!("{}", line);
                        } else {
                            print!("{}", line);
                        }
                    }
                }
                continue;
            }
            if id == MPV_EVENT_SHUTDOWN {
                self.clear_status_line();
                events.push(MpvEvent::Shutdown);
            } else if id == MPV_EVENT_START_FILE {
                *self.last_error_log.lock().unwrap() = None;
                events.push(MpvEvent::StartFile);
            } else if id == MPV_EVENT_FILE_LOADED {
                events.push(MpvEvent::FileLoaded);
            } else if id == MPV_EVENT_END_FILE {
                self.clear_status_line();
                let data = unsafe { (*event).data };
                let err = if !data.is_null() {
                    let ef = unsafe { &*(data as *const mpv_event_end_file) };
                    if ef.reason == MPV_END_FILE_REASON_ERROR {
                        let detailed = self.last_error_log.lock().unwrap().take();
                        let msg = detailed.unwrap_or_else(|| {
                            let ptr = unsafe { mpv_error_string(ef.error) };
                            if ptr.is_null() {
                                format!("error code {}", ef.error)
                            } else {
                                unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
                            }
                        });
                        Some(msg)
                    } else {
                        None
                    }
                } else {
                    None
                };
                events.push(MpvEvent::EndFile(err));
            } else if id == MPV_EVENT_PROPERTY_CHANGE {
                let data = unsafe { (*event).data };
                if !data.is_null() {
                    let prop = unsafe { &*(data as *const mpv_event_property) };
                    if !prop.name.is_null() {
                        let name = unsafe { CStr::from_ptr(prop.name) }
                            .to_string_lossy()
                            .into_owned();
                        let value = if prop.data.is_null() {
                            PropertyValue::Unavailable
                        } else {
                            match prop.format {
                                MPV_FORMAT_FLAG => {
                                    PropertyValue::Flag(unsafe { *(prop.data as *const i32) } != 0)
                                }
                                MPV_FORMAT_DOUBLE => {
                                    PropertyValue::Double(unsafe { *(prop.data as *const f64) })
                                }
                                MPV_FORMAT_STRING => {
                                    let str_ptr =
                                        unsafe { *(prop.data as *const *const std::os::raw::c_char) };
                                    if str_ptr.is_null() {
                                        PropertyValue::Unavailable
                                    } else {
                                        let s = unsafe { CStr::from_ptr(str_ptr) }
                                            .to_string_lossy()
                                            .into_owned();
                                        PropertyValue::Str(s)
                                    }
                                }
                                _ => PropertyValue::Unavailable,
                            }
                        };
                        events.push(MpvEvent::PropertyChange { name, value });
                    }
                }
            } else if id == MPV_EVENT_CLIENT_MESSAGE {
                let data = unsafe { (*event).data };
                if !data.is_null() {
                    let c_msg = unsafe { &*(data as *const mpv_event_client_message) };
                    let mut args = Vec::new();
                    if c_msg.num_args > 0 && !c_msg.args.is_null() {
                        for i in 0..c_msg.num_args as isize {
                            let arg_ptr = unsafe { *c_msg.args.offset(i) };
                            if !arg_ptr.is_null() {
                                let s = unsafe { CStr::from_ptr(arg_ptr).to_string_lossy().into_owned() };
                                args.push(s);
                            }
                        }
                    }
                    events.push(MpvEvent::ClientMessage(args));
                }
            } else {
                events.push(MpvEvent::Other(id));
            }
        }
        events
    }
}

impl Drop for MpvClient {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                mpv_terminate_destroy(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mpv_client_initialization() {
        let client = MpvClient::new();
        assert!(client.is_ok(), "MpvClient::new() failed: {:?}", client.err());
    }

    #[test]
    fn test_mpv_audio_options() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(client.get_property_string("audio-channels"), Some("auto-safe".to_string()));
        assert_eq!(client.get_property_string("audio-format"), Some("float".to_string()));
    }

    #[test]
    fn test_mpv_auto_preset_defaults() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(client.get_property_string("hwdec"), Some("auto-safe".to_string()));
        assert_eq!(client.get_property_string("scale"), Some("spline36".to_string()));
        assert_eq!(client.get_property_string("vd-lavc-threads"), Some("0".to_string()));
        assert_eq!(client.get_property_string("fbo-format"), Some("auto".to_string()));
        assert_eq!(client.get_property_string("demuxer-max-bytes"), Some("536870912".to_string()));
    }

    #[test]
    fn test_mpv_all_fbo_formats_initialize() {
        for fmt in ["auto", "rgb10_a2", "rgba16f"] {
            let client = MpvClient::new_with_fbo(fmt);
            assert!(client.is_ok(), "MpvClient::new_with_fbo('{}') failed: {:?}", fmt, client.err());
        }
    }

    #[test]
    fn test_mpv_screenshot_options() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(client.get_property_string("screenshot-format"), Some("png".to_string()));
        assert_eq!(client.get_property_string("screenshot-tag-colorspace"), Some("yes".to_string()));
    }

    #[test]
    fn test_mpv_wheel_volume_step_is_one_percent() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        client.set_volume(50.0);
        client.command(&["keypress", "WHEEL_UP"]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let _ = client.poll_events();
        assert_eq!(client.get_volume(), 51.0);
        client.command(&["keypress", "WHEEL_DOWN"]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let _ = client.poll_events();
        assert_eq!(client.get_volume(), 50.0);
    }

    #[test]
    fn test_mpv_cursor_autohide_disabled() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(
            client.get_property_string("cursor-autohide"),
            Some("no".to_string()),
            "cursor-autohide must be disabled under vo=libmpv (egui owns cursor auto-hide)"
        );
    }

    #[test]
    fn test_mpv_lua_osc_disabled() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(
            client.get_property_string("osc"),
            Some("no".to_string()),
            "mpv built-in Lua OSC must be disabled when native egui OSC is active"
        );
    }

    #[test]
    fn test_mpv_lua_stats_disabled() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(
            client.get_property_string("load-stats-overlay"),
            Some("no".to_string()),
            "mpv built-in Lua stats overlay must be disabled when native egui stats are active"
        );
    }

    #[test]
    fn test_mpv_osd_font_configured() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert_eq!(client.get_property_string("osd-font"), Some("Noto Sans".to_string()));
        assert_eq!(client.get_property_string("sub-font"), Some("Noto Sans".to_string()));
    }

    #[test]
    fn test_mpv_get_tracks_empty_when_idle() {
        let client = MpvClient::new().expect("Failed to create mpv client");
        assert!(client.get_tracks().is_empty());
    }

    #[test]
    fn test_track_display_label() {
        let audio = TrackInfo {
            id: 1,
            track_type: "audio".into(),
            title: Some("Tamil Original".into()),
            lang: Some("tam".into()),
            codec: Some("eac3".into()),
            channels: Some(6),
            selected: true,
            external: false,
        };
        assert_eq!(audio.display_label(), "Tamil Original · tam · EAC3 · 6ch");

        let sub = TrackInfo {
            id: 2,
            track_type: "sub".into(),
            title: None,
            lang: None,
            codec: Some("subrip".into()),
            channels: None,
            selected: false,
            external: true,
        };
        assert_eq!(sub.display_label(), "Track 2 · SUBRIP · EXT");
    }
}
