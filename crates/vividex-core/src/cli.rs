//! mpv-style CLI argument parser (supports `--opt=val`, `--opt val`, `--no-opt`, and `--`).

use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CliOptions {
    pub help: bool,
    pub version: bool,
    pub check_update: bool,
    pub target: Option<String>,
    pub fullscreen: Option<bool>,
    pub ontop: Option<bool>,
    pub paused: Option<bool>,
    pub loop_file: Option<String>,
    pub start: Option<String>,
    pub speed: Option<f64>,
    pub volume: Option<f64>,
    pub mute: Option<bool>,
    pub sub_file: Option<PathBuf>,
    pub sid: Option<String>,
    pub aid: Option<String>,
    pub tone_mapping: Option<String>,
    pub audio_profile: Option<String>,
    pub hwdec: Option<String>,
    pub ytdl_format: Option<String>,
    pub no_resume: bool,
    /// Raw pass-through `key=val` options forwarded directly to `libmpv`.
    pub mpv_opts: Vec<(String, String)>,
}

impl CliOptions {
    /// Returns true if any per-launch playback/window/engine override flag was supplied.
    pub fn has_playback_overrides(&self) -> bool {
        self.fullscreen.is_some()
            || self.ontop.is_some()
            || self.paused.is_some()
            || self.loop_file.is_some()
            || self.start.is_some()
            || self.speed.is_some()
            || self.volume.is_some()
            || self.mute.is_some()
            || self.sub_file.is_some()
            || self.sid.is_some()
            || self.aid.is_some()
            || self.tone_mapping.is_some()
            || self.audio_profile.is_some()
            || self.hwdec.is_some()
            || self.ytdl_format.is_some()
            || self.no_resume
            || !self.mpv_opts.is_empty()
    }
}

/// Formats help text matching `mpv`'s concise CLI style.
pub fn help_text(version: &str) -> String {
    format!(
        "\
Vividex Media Player v{version}
Usage: vividex [options] [file|URL]

General:
  -h, --help                 Show this help and exit
  -V, --version              Print version and exit
      --check-update         Check GitHub Releases for updates and exit
      --mpv-opt=key=value    Pass any raw libmpv option through

Playback:
      --start=<time>         Start at timestamp (SS, MM:SS, or HH:MM:SS)
      --speed=<factor>       Playback speed (e.g. 0.5, 1.25, 2.0)
      --pause / --no-pause   Start paused or playing
      --loop[=inf|no|yes|N]  Loop the opened file
      --no-resume            Do not resume from saved watch-later position

Video & Window:
  -f, --fs, --fullscreen     Start in fullscreen (--no-fs to disable)
      --ontop / --no-ontop   Keep window always on top
      --tone-mapping=<id>    HDR curve (auto, mobius, hable, reinhard, ...)
      --hwdec=<mode>         Hardware decoding (auto-safe, vaapi, no)

Audio & Subtitles:
      --volume=<0..200>      Initial volume percentage
      --mute / --no-mute     Initial mute state
      --aid=<id|no|auto>     Select audio track
      --audio-profile=<id>   Crossfeed preset (pure, bs2b_weak, bs2b_strong, ...)
      --sid=<id|no|auto>     Select subtitle track
      --sub-file=<path>      Load an external subtitle file (--sub=<path>)

Streaming:
      --ytdl-format=<fmt>    Override yt-dlp format selector

Use '--' before a filename that starts with '-'.
"
    )
}

/// Parses `SS`, `MM:SS`, or `HH:MM:SS` (optional fractional seconds) into seconds.
pub fn parse_timestamp(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => parts[0].parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0),
        2 => {
            let m = parts[0].parse::<f64>().ok()?;
            let sec = parts[1].parse::<f64>().ok()?;
            if m >= 0.0 && sec >= 0.0 && sec < 60.0 {
                Some(m * 60.0 + sec)
            } else {
                None
            }
        }
        3 => {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let sec = parts[2].parse::<f64>().ok()?;
            if h >= 0.0 && m >= 0.0 && m < 60.0 && sec >= 0.0 && sec < 60.0 {
                Some(h * 3600.0 + m * 60.0 + sec)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Parses CLI arguments (excluding `argv[0]`).
pub fn parse_args<I, S>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let items: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut opts = CliOptions::default();
    let mut i = 0;
    let mut end_of_opts = false;

    while i < items.len() {
        let arg = &items[i];
        i += 1;

        if end_of_opts || !arg.starts_with('-') || arg == "-" {
            if opts.target.is_none() {
                opts.target = Some(arg.clone());
            } else {
                return Err(format!("Unexpected extra argument: '{}'", arg));
            }
            continue;
        }

        if arg == "--" {
            end_of_opts = true;
            continue;
        }

        // Split `--key=value` if present
        let (flag, inline_val) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (arg.as_str(), None),
        };

        let take_val = |flag: &str, inline: Option<&str>, i: &mut usize, items: &[String]| -> Result<String, String> {
            if let Some(v) = inline {
                Ok(v.to_string())
            } else if *i < items.len() {
                let v = items[*i].clone();
                *i += 1;
                Ok(v)
            } else {
                Err(format!("Option '{}' requires a value", flag))
            }
        };

        match flag {
            "-h" | "--help" => opts.help = true,
            "-V" | "--version" => opts.version = true,
            "--check-update" => opts.check_update = true,
            "-f" | "--fs" | "--fullscreen" => opts.fullscreen = Some(true),
            "--no-fs" | "--no-fullscreen" => opts.fullscreen = Some(false),
            "--ontop" => opts.ontop = Some(true),
            "--no-ontop" => opts.ontop = Some(false),
            "--pause" => opts.paused = Some(true),
            "--no-pause" => opts.paused = Some(false),
            "--mute" => opts.mute = Some(true),
            "--no-mute" => opts.mute = Some(false),
            "--no-resume" | "--no-resume-playback" => opts.no_resume = true,
            "--loop" | "--loop-file" => {
                let v = inline_val.unwrap_or("inf");
                opts.loop_file = Some(v.to_string());
            }
            "--no-loop" | "--no-loop-file" => opts.loop_file = Some("no".to_string()),
            "--start" => {
                let v = take_val(flag, inline_val, &mut i, &items)?;
                if parse_timestamp(&v).is_none() {
                    return Err(format!("Invalid timestamp for --start: '{}'", v));
                }
                opts.start = Some(v);
            }
            "--speed" => {
                let v = take_val(flag, inline_val, &mut i, &items)?;
                let spd = v
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && (0.1..=4.0).contains(n))
                    .ok_or_else(|| format!("Invalid speed (expected 0.1..=4.0): '{}'", v))?;
                opts.speed = Some(spd);
            }
            "--volume" => {
                let v = take_val(flag, inline_val, &mut i, &items)?;
                let vol = v
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && (0.0..=200.0).contains(n))
                    .ok_or_else(|| format!("Invalid volume (expected 0..=200): '{}'", v))?;
                opts.volume = Some(vol);
            }
            "--sub-file" | "--sub" => {
                let v = take_val(flag, inline_val, &mut i, &items)?;
                opts.sub_file = Some(PathBuf::from(v));
            }
            "--sid" => {
                opts.sid = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--aid" => {
                opts.aid = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--tone-mapping" => {
                opts.tone_mapping = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--audio-profile" => {
                opts.audio_profile = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--hwdec" => {
                opts.hwdec = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--ytdl-format" => {
                opts.ytdl_format = Some(take_val(flag, inline_val, &mut i, &items)?);
            }
            "--mpv-opt" => {
                let v = take_val(flag, inline_val, &mut i, &items)?;
                let (k, val) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--mpv-opt expects key=value, got '{}'", v))?;
                if k.trim().is_empty() {
                    return Err(format!("Empty option key in --mpv-opt '{}'", v));
                }
                opts.mpv_opts.push((k.trim().to_string(), val.to_string()));
            }
            other => {
                return Err(format!("Unknown option: '{}'. Run 'vividex --help' for usage.", other));
            }
        }
    }

    Ok(opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_flags_and_target() {
        let opts = parse_args([
            "-f",
            "--start=01:02:03",
            "--speed",
            "1.25",
            "--volume=80",
            "--mute",
            "--loop",
            "--sub-file=/tmp/a.srt",
            "--audio-profile=bs2b_strong",
            "--tone-mapping=hable",
            "--hwdec=vaapi",
            "--sid=2",
            "--aid=1",
            "--no-resume",
            "--mpv-opt=deband=yes",
            "/tmp/movie.mkv",
        ])
        .expect("valid args should parse");

        assert_eq!(opts.fullscreen, Some(true));
        assert_eq!(opts.start.as_deref(), Some("01:02:03"));
        assert_eq!(opts.speed, Some(1.25));
        assert_eq!(opts.volume, Some(80.0));
        assert_eq!(opts.mute, Some(true));
        assert_eq!(opts.loop_file.as_deref(), Some("inf"));
        assert_eq!(opts.sub_file, Some(PathBuf::from("/tmp/a.srt")));
        assert_eq!(opts.audio_profile.as_deref(), Some("bs2b_strong"));
        assert_eq!(opts.tone_mapping.as_deref(), Some("hable"));
        assert_eq!(opts.hwdec.as_deref(), Some("vaapi"));
        assert_eq!(opts.sid.as_deref(), Some("2"));
        assert_eq!(opts.aid.as_deref(), Some("1"));
        assert!(opts.no_resume);
        assert_eq!(opts.mpv_opts, vec![("deband".to_string(), "yes".to_string())]);
        assert_eq!(opts.target.as_deref(), Some("/tmp/movie.mkv"));
    }

    #[test]
    fn test_negated_flags_and_double_dash() {
        let opts = parse_args(["--no-fs", "--no-ontop", "--no-pause", "--no-mute", "--", "-weird.mkv"])
            .expect("negated flags and -- should parse");
        assert_eq!(opts.fullscreen, Some(false));
        assert_eq!(opts.ontop, Some(false));
        assert_eq!(opts.paused, Some(false));
        assert_eq!(opts.mute, Some(false));
        assert_eq!(opts.target.as_deref(), Some("-weird.mkv"));
    }

    #[test]
    fn test_unknown_and_invalid_options_error() {
        assert!(parse_args(["--typo"]).is_err());
        assert!(parse_args(["--speed=9.0"]).is_err());
        assert!(parse_args(["--volume=300"]).is_err());
        assert!(parse_args(["--start=99:99:99"]).is_err());
        assert!(parse_args(["--mpv-opt=missing_eq"]).is_err());
        assert!(parse_args(["a.mkv", "b.mkv"]).is_err());
    }

    #[test]
    fn test_parse_timestamp_formats() {
        assert_eq!(parse_timestamp("45"), Some(45.0));
        assert_eq!(parse_timestamp("02:30"), Some(150.0));
        assert_eq!(parse_timestamp("01:02:03.5"), Some(3723.5));
        assert_eq!(parse_timestamp("1:65"), None);
        assert_eq!(parse_timestamp("-5"), None);
    }

    #[test]
    fn test_meta_flags() {
        assert!(parse_args(["-h"]).unwrap().help);
        assert!(parse_args(["--help"]).unwrap().help);
        assert!(parse_args(["-V"]).unwrap().version);
        assert!(parse_args(["--version"]).unwrap().version);
        assert!(parse_args(["--check-update"]).unwrap().check_update);
    }
}
