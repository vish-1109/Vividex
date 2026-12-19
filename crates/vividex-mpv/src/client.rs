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
    /// Creates and initializes a new mpv client configured with Vividex performance defaults.
    pub fn new() -> Result<Self, String> {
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

        // Configure Vividex performance defaults before initialization
        client.set_option("vo", "libmpv")?;
        client.set_option("gpu-api", "opengl")?;
        client.set_option("keep-open", "yes")?;
        client.set_option("idle", "yes")?;

        // Haswell performance optimizations verified in Phase 0.6
        client.set_option("scale", "bilinear")?;
        client.set_option("cscale", "bilinear")?;
        client.set_option("dscale", "bilinear")?;
        client.set_option("dither", "fruit")?;
        client.set_option("tone-mapping", "auto")?; // Default to untouched original colors; T cycles HDR curves
        client.set_option("hdr-compute-peak", "no")?;
        client.set_option("framedrop", "vo")?;
        client.set_option("ao", "pipewire,pulse,alsa")?;
        client.set_option("audio-client-name", "Vividex")?;
        client.set_option("audio-channels", "stereo")?;
        client.set_option("audio-format", "float")?;
        client.set_option("audio-resample-filter-size", "32")?;
        client.set_option("audio-resample-cutoff", "0.99")?;
        client.set_option("volume-max", "200")?;
        client.set_option("audio-pitch-correction", "yes")?;
        client.set_option("sub-auto", "fuzzy")?;
        client.set_option("sub-codepage", "auto")?;

        // Online streaming & yt-dlp integration
        client.set_option("ytdl", "yes")?;
        client.set_option("ytdl-format", "bestvideo[height<=?1080]+bestaudio/best")?;

        // Automatic resume playback (save position, audio track, and subtitle state on quit)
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

        // Enable mpv native On-Screen Controller (OSC) with integrated window controls
        client.set_option("border", "no")?;
        client.set_option("title", "Vividex")?;
        client.set_option("osc", "yes")?;
        client.set_option("load-scripts", "yes")?;
        client.set_option("load-stats-overlay", "yes")?;
        client.set_option("input-cursor", "yes")?;
        client.set_option("cursor-autohide", "no")?; // egui owns cursor auto-hide; mpv's stalls vo=libmpv ~195ms per transition
        client.set_option("input-default-bindings", "yes")?;
        client.set_option(
            "script-opts",
            "osc-layout=bottombar,osc-seekbarstyle=bar,osc-deadzonesize=0,osc-minmousemove=1,osc-windowcontrols=yes,osc-windowcontrols_title=${media-title},osc-boxalpha=80,osc-hidetimeout=1000,osc-fadeduration=250,osc-menu_mbtn_left_command=script-binding vividex_menu/menu; script-message-to osc osc-hide",
        )?;

        // Ultra-performance Haswell optimizations (Core i5-4670, HD 4600, 19GB RAM)
        client.set_option("fbo-format", "rgb10_a2")?; // 10-bit color, 50% less memory bandwidth than 16-bit float
        client.set_option("opengl-pbo", "yes")?;      // Asynchronous PBO DMA texture transfer for 4K video
        client.set_option("linear-downscaling", "no")?; // Eliminate linear-light conversion shader pass
        client.set_option("sigmoid-upscaling", "no")?;   // Eliminate sigmoidal shader pass
        client.set_option("correct-downscaling", "no")?; // Eliminate texture sampling loop overhead
        client.set_option("vd-lavc-threads", "4")?;   // Exactly match 4 Haswell physical cores (avoids starving audio thread)
        client.set_option("vd-lavc-dr", "yes")?;      // Direct rendering (zero-copy decoder buffers)
        client.set_option("vd-lavc-fast", "yes")?;    // Vectorized AVX2 SIMD acceleration in libavcodec
        client.set_option("vd-lavc-skiploopfilter", "default")?; // Pristine deblocking for SDR/1080p; dynamic all on 4K 60fps
        client.set_option("vd-lavc-framedrop", "nonref")?;      // Instant catch-up on non-reference frames if a burst exceeds frame deadline
        client.set_option("demuxer-max-bytes", "1024M")?; // 1GB RAM read-ahead buffer (uses available 19GB RAM)
        client.set_option("demuxer-readahead-secs", "60")?; // Pre-buffer 60 seconds ahead in RAM
        client.set_option("demuxer-max-back-bytes", "150M")?; // Instant back-seeking cache
        client.set_option("video-timing-offset", "0")?; // Non-blocking render presentation

        // Enable IPC socket for test harness and automation (per-instance PID)
        let sock_name = format!("vividex_mpv_{}.sock", std::process::id());
        let sock_path = std::env::var("XDG_RUNTIME_DIR")
            .map(|r| std::path::PathBuf::from(r).join(&sock_name))
            .unwrap_or_else(|_| std::env::temp_dir().join(&sock_name));
        let _ = std::fs::remove_file(&sock_path);
        if let Some(sock_str) = sock_path.to_str() {
            let _ = client.set_option("input-ipc-server", sock_str);
        }

        // Deploy Vividex custom menu script containing Tone-Mapping, Cinema Audio Profiles, and Dolby Vision tools
        let script_content = include_str!("../../../scripts/vividex_menu.lua");
        let script_path = if let Ok(dir) = std::env::current_dir() {
            let p = dir.join("scripts/vividex_menu.lua");
            if p.exists() {
                Some(p)
            } else {
                let config_dir = std::env::var("XDG_CONFIG_HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|_| {
                        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                        std::path::PathBuf::from(home).join(".config")
                    })
                    .join("vividex/scripts");
                let _ = std::fs::create_dir_all(&config_dir);
                let target = config_dir.join("vividex_menu.lua");
                let _ = std::fs::write(&target, script_content);
                Some(target)
            }
        } else {
            None
        };

        let res = unsafe { mpv_initialize(handle) };
        if res < 0 {
            return Err(format!("Failed to initialize mpv (code {})", res));
        }

        // Load Vividex custom menu script containing Tone-Mapping, Headphone Crossfeed, and Dolby Vision tools
        if let Some(ref p) = script_path {
            if let Some(path_str) = p.to_str() {
                let _ = client.command(&["load-script", path_str]);
            }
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

        // Cinema Audio Enhancement Profile bindings
        let _ = client.command(&["keybind", "n", "script-binding vividex_menu/cycle-audio-profile"]);
        let _ = client.command(&["keybind", "Shift+N", "script-binding vividex_menu/select-audio-profile"]);
        let _ = client.command(&["keybind", "c", "script-binding vividex_menu/cycle-audio-profile"]);

        let _ = client.observe_property("pause", MPV_FORMAT_FLAG);
        let _ = client.observe_property("idle-active", MPV_FORMAT_FLAG);
        let _ = client.observe_property("fullscreen", MPV_FORMAT_FLAG);
        let _ = client.observe_property("media-title", MPV_FORMAT_STRING);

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
        assert_eq!(client.get_property_string("audio-channels"), Some("stereo".to_string()));
        assert_eq!(client.get_property_string("audio-format"), Some("float".to_string()));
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
}
