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
    ToggleMute,
    /// Adjust playback speed.
    SpeedDown,
    SpeedUp,
    SpeedReset,
    /// Subtitle controls.
    ToggleSubVisibility,
    CycleSubTrack { reverse: bool },
    SubDelayDelta(f64),
    ResetSubDelay,
    SubScaleDelta(f64),
    SubPosDelta(i32),
    /// Track selection and overlays.
    CycleAudioTrack,
    ToggleStatsOverlay { detailed: bool },
    /// Vividex script actions (tone-mapping, audio profiles, zoom).
    CycleToneMapping,
    CycleAudioProfile,
    SelectAudioProfile,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Window and app lifecycle.
    ToggleFullscreen,
    OpenFileDialog,
    OpenSubtitleDialog,
    OpenUrlDialog,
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
