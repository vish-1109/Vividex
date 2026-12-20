//! Typed command layer shared across keyboard shortcuts, menus, IPC, and future native OSC controls.

use std::path::PathBuf;

/// Playback, subtitle, audio, and window actions supported by Vividex.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Load a local file path or network stream URL in the active window.
    Load(String),
    /// Add and select an external subtitle file.
    AddSubtitle(PathBuf),
    /// Toggle play/pause state.
    TogglePause,
    /// Seek forward or backward using mpv key steps (`true` = large/shift step).
    SeekBack { large: bool },
    SeekForward { large: bool },
    SeekStepBack,
    SeekStepForward,
    /// Adjust volume or mute state.
    VolumeDown,
    VolumeUp,
    SetVolume(f64),
    ToggleMute,
    /// Seek directly to an absolute timestamp (seconds).
    SeekAbsolute { seconds: f64, exact: bool },
    /// Adjust playback speed.
    SpeedDown,
    SpeedUp,
    SpeedReset,
    SetSpeed(f64),
    /// Subtitle controls.
    ToggleSubVisibility,
    CycleSubTrack { reverse: bool },
    SubDelayDelta(f64),
    SetSubDelay(f64),
    ResetSubDelay,
    SubScaleDelta(f64),
    SetSubScale(f64),
    SubPosDelta(i32),
    SetSubPos(i64),
    ToggleSubBox,
    /// Audio delay & track selection.
    SetAudioDelay(f64),
    CycleAudioTrack,
    SetAudioTrack(i64),
    SetSubTrack(Option<i64>),
    ToggleStatsOverlay { detailed: bool },
    /// Color, audio, stream quality, aspect, repeat, and zoom actions.
    CycleToneMapping,
    SetToneMapping(&'static str),
    SetContrastRecovery(f64),
    SetAspectRatio(&'static str),
    SetColorEq {
        brightness: i64,
        contrast: i64,
        saturation: i64,
        gamma: i64,
    },
    ResetColorEq,
    CycleRepeatMode,
    TakeScreenshot,
    ToggleAlwaysOnTop,
    CycleAudioProfile,
    SetAudioProfile(&'static str),
    SelectAudioProfile,
    SetStreamQuality(&'static str),
    ZoomIn,
    ZoomOut,
    SetZoomScale(f64),
    ZoomReset,
    /// Window and app lifecycle.
    ToggleFullscreen,
    OpenFileDialog,
    OpenSubtitleDialog,
    OpenUrlDialog,
    OpenSettings,
    GoHome,
    Quit,
}

impl Command {
    /// Parses a single-instance IPC message line (`OPEN:<target>` or `FOCUS`).
    pub fn from_ipc_message(msg: &str) -> Option<Self> {
        let trimmed = msg.trim();
        if let Some(target) = trimmed.strip_prefix("OPEN:") {
            if target.is_empty() {
                None
            } else {
                Some(Self::Load(target.to_string()))
            }
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_ipc_open_message() {
        assert_eq!(
            Command::from_ipc_message("OPEN:/tmp/movie.mkv"),
            Some(Command::Load("/tmp/movie.mkv".to_string()))
        );
        assert_eq!(
            Command::from_ipc_message("  OPEN:https://example.com/v.mp4\n"),
            Some(Command::Load("https://example.com/v.mp4".to_string()))
        );
    }

    #[test]
    fn test_from_ipc_focus_or_empty_returns_none() {
        assert_eq!(Command::from_ipc_message("FOCUS"), None);
        assert_eq!(Command::from_ipc_message("OPEN:"), None);
        assert_eq!(Command::from_ipc_message("   "), None);
    }
}
