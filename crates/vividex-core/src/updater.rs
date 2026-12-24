//! Self-updater backed by GitHub Releases (HTTPS-only, mandatory SHA-256 verification, atomic swap).
//!
//! Uses system `curl`, `sha256sum`, and `tar` so Vividex ships zero extra HTTP/TLS crate bloat.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_SLUG: &str = "vish-1109/Vividex";
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/vish-1109/Vividex/releases/latest";
pub const RELEASES_URL_PREFIX: &str = "https://github.com/vish-1109/Vividex/releases/download/";
pub const ASSET_NAME: &str = "vividex-linux-x86_64.tar.gz";
pub const CHECKSUMS_ASSET: &str = "SHA256SUMS";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub html_url: String,
    pub asset_url: String,
    pub checksums_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate { current: String },
    NoReleases { current: String },
    Available(ReleaseInfo),
    Error(String),
}

/// Parses a `MAJOR.MINOR.PATCH` string (optional leading `v`). Rejects pre-releases/garbage.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let s = raw.trim().strip_prefix('v').or_else(|| raw.trim().strip_prefix('V')).unwrap_or(raw.trim());
    let mut parts = s.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Restricts downloads strictly to Vividex's own HTTPS GitHub Releases origin.
pub fn is_trusted_download_url(url: &str) -> bool {
    url.starts_with(RELEASES_URL_PREFIX) && !url.contains("..") && !url.contains('\n') && !url.contains('\r')
}

/// Extracts the 64-hex SHA-256 digest for `asset_name` from a `SHA256SUMS` file.
pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let raw_name = parts.next()?;
        let clean_name = raw_name
            .strip_prefix('*')
            .unwrap_or(raw_name)
            .strip_prefix("./")
            .unwrap_or(raw_name.strip_prefix('*').unwrap_or(raw_name));
        if clean_name == asset_name
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Parses the minimal subset of a GitHub Releases API JSON response without external crates.
pub fn parse_release_json(json: &str) -> Result<ReleaseInfo, String> {
    let tag = find_json_string(json, "tag_name")
        .ok_or_else(|| "Release response is missing tag_name".to_string())?;
    let html_url = find_json_string(json, "html_url")
        .unwrap_or_else(|| format!("https://github.com/{}/releases", REPO_SLUG));

    let assets_slice = find_json_array(json, "assets")
        .ok_or_else(|| "Release response is missing assets list".to_string())?;

    let mut asset_url = None;
    let mut checksums_url = None;
    for obj in split_top_level_objects(assets_slice) {
        let Some(name) = find_json_string(obj, "name") else {
            continue;
        };
        let Some(url) = find_json_string(obj, "browser_download_url") else {
            continue;
        };
        if name == ASSET_NAME {
            asset_url = Some(url);
        } else if name == CHECKSUMS_ASSET {
            checksums_url = Some(url);
        }
    }

    let asset_url = asset_url
        .ok_or_else(|| format!("Release {} does not include {}", tag, ASSET_NAME))?;
    let checksums_url = checksums_url
        .ok_or_else(|| format!("Release {} is missing {} (refusing unverified update)", tag, CHECKSUMS_ASSET))?;

    if !is_trusted_download_url(&asset_url) || !is_trusted_download_url(&checksums_url) {
        return Err("Untrusted release download URL rejected".to_string());
    }

    Ok(ReleaseInfo {
        tag,
        html_url,
        asset_url,
        checksums_url,
    })
}

/// Queries GitHub Releases for a newer published version of Vividex.
pub fn check_for_updates() -> UpdateCheck {
    let out = ProcessCommand::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "15",
            "-H",
            "User-Agent: Vividex-Updater",
            "-H",
            "Accept: application/vnd.github+json",
            "-w",
            "\n%{http_code}",
            RELEASES_API_URL,
        ])
        .output();

    let output = match out {
        Ok(o) => o,
        Err(e) => return UpdateCheck::Error(format!("curl unavailable: {}", e)),
    };
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return UpdateCheck::Error(if err.is_empty() {
            "Network error checking updates".to_string()
        } else {
            err
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let (body, code_str) = match stdout.rsplit_once('\n') {
        Some((b, c)) => (b, c.trim()),
        None => return UpdateCheck::Error("Invalid HTTP response".to_string()),
    };

    match code_str {
        "404" => UpdateCheck::NoReleases {
            current: CURRENT_VERSION.to_string(),
        },
        "200" => match parse_release_json(body) {
            Ok(info) => {
                if is_newer_version(CURRENT_VERSION, &info.tag) {
                    UpdateCheck::Available(info)
                } else {
                    UpdateCheck::UpToDate {
                        current: CURRENT_VERSION.to_string(),
                    }
                }
            }
            Err(e) => UpdateCheck::Error(e),
        },
        "403" | "429" => UpdateCheck::Error("GitHub API rate limit reached — try later".to_string()),
        other => UpdateCheck::Error(format!("GitHub returned HTTP {}", other)),
    }
}

/// Returns whether `exe` looks like a cargo build tree binary rather than an installed app.
pub fn is_dev_binary_path(exe: &Path) -> bool {
    let s = exe.to_string_lossy();
    s.contains("/target/debug/") || s.contains("/target/release/")
}

/// Downloads, SHA-256 verifies, extracts, and atomically replaces the installed `vividex` binary.
#[cfg(not(unix))]
pub fn download_and_install(_release: &ReleaseInfo) -> Result<String, String> {
    Err("In-app updates are not implemented on Windows yet — download the latest release from GitHub.".to_string())
}

/// Downloads, SHA-256 verifies, extracts, and atomically replaces the installed `vividex` binary.
#[cfg(unix)]
pub fn download_and_install(release: &ReleaseInfo) -> Result<String, String> {
    if !is_trusted_download_url(&release.asset_url) || !is_trusted_download_url(&release.checksums_url) {
        return Err("Untrusted release download URL rejected".to_string());
    }

    let current_exe = std::env::current_exe().map_err(|e| format!("Cannot locate executable: {}", e))?;
    if is_dev_binary_path(&current_exe) {
        return Err("Running from cargo target/; install via ./install.sh to enable self-update".to_string());
    }
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "Executable has no parent directory".to_string())?;

    let cache_root = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".cache")
        });
    let work_dir = cache_root.join(format!("vividex/update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work_dir);
    fs::create_dir_all(&work_dir).map_err(|e| format!("Cannot create update dir: {}", e))?;

    let result = (|| -> Result<String, String> {
        let sums_path = work_dir.join(CHECKSUMS_ASSET);
        let tar_path = work_dir.join(ASSET_NAME);
        curl_download(&release.checksums_url, &sums_path)?;
        curl_download(&release.asset_url, &tar_path)?;

        let sums_text = fs::read_to_string(&sums_path)
            .map_err(|e| format!("Failed reading checksums: {}", e))?;
        let expected_hash = parse_sha256sums(&sums_text, ASSET_NAME)
            .ok_or_else(|| format!("SHA-256 entry missing for {}", ASSET_NAME))?;
        let actual_hash = compute_sha256(&tar_path)?;
        if actual_hash != expected_hash {
            return Err("SHA-256 verification failed — update aborted".to_string());
        }

        let extract_dir = work_dir.join("extract");
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
        let tar_status = ProcessCommand::new("tar")
            .args([
                "-xzf",
                &tar_path.to_string_lossy(),
                "-C",
                &extract_dir.to_string_lossy(),
            ])
            .status()
            .map_err(|e| format!("tar failed: {}", e))?;
        if !tar_status.success() {
            return Err("Failed to extract release archive".to_string());
        }

        let extracted_bin = find_binary(&extract_dir, "vividex")
            .ok_or_else(|| "Release archive did not contain 'vividex' binary".to_string())?;

        // Stage next to target binary so rename(2) is atomic on the same filesystem.
        let staged_path = install_dir.join(format!(".vividex.new.{}", std::process::id()));
        fs::copy(&extracted_bin, &staged_path)
            .map_err(|e| format!("Failed staging update: {}", e))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&staged_path).map_err(|e| e.to_string())?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&staged_path, perms).map_err(|e| e.to_string())?;
        }

        if let Err(e) = fs::rename(&staged_path, &current_exe) {
            let _ = fs::remove_file(&staged_path);
            return Err(format!("Failed installing update: {}", e));
        }

        Ok(release.tag.clone())
    })();

    let _ = fs::remove_dir_all(&work_dir);
    result
}

#[cfg(unix)]
fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    let status = ProcessCommand::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--max-time",
            "180",
            "-H",
            "User-Agent: Vividex-Updater",
            "-o",
            &dest.to_string_lossy(),
            url,
        ])
        .status()
        .map_err(|e| format!("curl download failed: {}", e))?;
    if !status.success() {
        return Err("Download failed — check connection and try again".to_string());
    }
    Ok(())
}

#[cfg(unix)]
fn compute_sha256(path: &Path) -> Result<String, String> {
    let output = ProcessCommand::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| format!("sha256sum unavailable: {}", e))?;
    if !output.status.success() {
        return Err("Failed computing SHA-256 checksum".to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let hash = text
        .split_whitespace()
        .next()
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| "Unexpected sha256sum output".to_string())?;
    Ok(hash.to_ascii_lowercase())
}

#[cfg(unix)]
fn find_binary(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_binary(&p, name) {
                return Some(found);
            }
        }
    }
    None
}

// --- Minimal JSON helpers (zero external crate bloat) ---

fn parse_json_string(s: &str, start_quote: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.get(start_quote) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start_quote + 1;
    while i < bytes.len() {
        let ch = s[i..].chars().next()?;
        i += ch.len_utf8();
        match ch {
            '"' => return Some((out, i)),
            '\\' => {
                let esc = s[i..].chars().next()?;
                i += esc.len_utf8();
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn find_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut search_from = 0;
    while let Some(rel) = json[search_from..].find(&needle) {
        let pos = search_from + rel + needle.len();
        let rest = json[pos..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_start = json.len() - after_colon.trim_start().len();
            if let Some((val, _)) = parse_json_string(json, val_start) {
                return Some(val);
            }
        }
        search_from = pos;
    }
    None
}

fn find_json_array<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\"", key);
    let pos = json.find(&needle)? + needle.len();
    let rest = json[pos..].trim_start().strip_prefix(':')?.trim_start();
    if !rest.starts_with('[') {
        return None;
    }
    let mut depth = 0_i32;
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[1..idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_objects(slice: &str) -> Vec<&str> {
    let mut objs = Vec::new();
    let mut depth = 0_i32;
    let mut start = None;
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in slice.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    start = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start.take() {
                        objs.push(&slice[s..=idx]);
                    }
                }
            }
            _ => {}
        }
    }
    objs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("1.10.3"), Some((1, 10, 3)));
        assert_eq!(parse_semver("0.2.0-rc1"), None);
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("v0.1.9", "v0.1.10"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
    }

    #[test]
    fn test_trusted_download_url() {
        assert!(is_trusted_download_url(
            "https://github.com/vish-1109/Vividex/releases/download/v0.2.0/vividex-linux-x86_64.tar.gz"
        ));
        assert!(!is_trusted_download_url("http://github.com/vish-1109/Vividex/releases/download/v0.2.0/a.tar.gz"));
        assert!(!is_trusted_download_url("https://evil.example/vividex-linux-x86_64.tar.gz"));
        assert!(!is_trusted_download_url(
            "https://github.com/vish-1109/Vividex/releases/download/../other/a.tar.gz"
        ));
    }

    #[test]
    fn test_parse_sha256sums() {
        let valid_hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let content = format!(
            "# checksums\n{}  other.tar.gz\n{} *./{}\n",
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            valid_hash.to_ascii_uppercase(),
            ASSET_NAME
        );
        assert_eq!(parse_sha256sums(&content, ASSET_NAME), Some(valid_hash.to_string()));
        assert_eq!(parse_sha256sums("tooshort  vividex-linux-x86_64.tar.gz\n", ASSET_NAME), None);
    }

    #[test]
    fn test_parse_release_json() {
        let sample = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/vish-1109/Vividex/releases/tag/v0.2.0",
            "body": "Contains \"escaped\" quotes and {braces}",
            "assets": [
                {
                    "name": "vividex-linux-x86_64.tar.gz",
                    "browser_download_url": "https://github.com/vish-1109/Vividex/releases/download/v0.2.0/vividex-linux-x86_64.tar.gz"
                },
                {
                    "name": "SHA256SUMS",
                    "browser_download_url": "https://github.com/vish-1109/Vividex/releases/download/v0.2.0/SHA256SUMS"
                }
            ]
        }"#;
        let info = parse_release_json(sample).expect("valid release JSON should parse");
        assert_eq!(info.tag, "v0.2.0");
        assert!(info.asset_url.ends_with(ASSET_NAME));
        assert!(info.checksums_url.ends_with(CHECKSUMS_ASSET));
    }

    #[test]
    fn test_parse_release_json_rejects_missing_checksums() {
        let sample = r#"{
            "tag_name": "v0.2.0",
            "assets": [
                {
                    "name": "vividex-linux-x86_64.tar.gz",
                    "browser_download_url": "https://github.com/vish-1109/Vividex/releases/download/v0.2.0/vividex-linux-x86_64.tar.gz"
                }
            ]
        }"#;
        assert!(parse_release_json(sample).is_err());
    }

    #[test]
    fn test_is_dev_binary_path() {
        assert!(is_dev_binary_path(Path::new("/home/u/Vividex/target/release/vividex")));
        assert!(is_dev_binary_path(Path::new("/home/u/Vividex/target/debug/vividex")));
        assert!(!is_dev_binary_path(Path::new("/home/u/.local/bin/vividex")));
    }
}
