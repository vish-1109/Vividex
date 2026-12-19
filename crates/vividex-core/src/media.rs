//! Media target and subtitle classification helpers shared across app frontends.

use std::path::Path;

pub fn is_network_stream(s: &str) -> bool {
    s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("ytdl://")
        || s.starts_with("rtmp://")
        || s.starts_with("rtsp://")
}

pub fn is_subtitle_file(path: &Path) -> bool {
    static SUB_EXTS: &[&str] = &[
        "srt", "ass", "ssa", "sub", "vtt", "idx", "sup", "smi", "sami", "rt", "lrc",
    ];
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SUB_EXTS.contains(&ext.to_lowercase().as_str()))
}

/// A `.txt` drop is treated as a subtitle only while media is already loaded/playing.
pub fn is_txt_subtitle_drop(path: &Path, is_active: bool) -> bool {
    is_active && path.extension().and_then(|e| e.to_str()) == Some("txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_network_stream() {
        assert!(is_network_stream("https://youtu.be/abc"));
        assert!(is_network_stream("http://example.com/v.mp4"));
        assert!(!is_network_stream("/tmp/movie.mkv"));
    }

    #[test]
    fn test_subtitle_classification_keeps_txt_context_aware() {
        assert!(is_subtitle_file(Path::new("movie.srt")));
        assert!(!is_subtitle_file(Path::new("notes.txt")));
        assert!(!is_txt_subtitle_drop(Path::new("notes.txt"), false));
        assert!(is_txt_subtitle_drop(Path::new("notes.txt"), true));
    }
}
