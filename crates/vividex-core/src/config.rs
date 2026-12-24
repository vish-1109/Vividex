use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn settings_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        return base.join("Vividex").join("settings.conf");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                PathBuf::from(home).join(".config")
            });
        base.join("vividex/settings.conf")
    }
}

pub fn load_from(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return map,
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn save_to(path: &Path, pairs: &[(&str, String)]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = String::from("# Vividex settings\n");
    for (k, v) in pairs {
        out.push_str(k);
        out.push('=');
        out.push_str(v);
        out.push('\n');
    }

    let tmp_path = match path.file_name() {
        Some(name) => {
            let mut tmp_name = name.to_os_string();
            tmp_name.push(".tmp");
            path.with_file_name(tmp_name)
        }
        None => PathBuf::from(format!("{}.tmp", path.display())),
    };

    if let Err(e) = fs::write(&tmp_path, out) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e.to_string());
    }

    Ok(())
}

pub fn load() -> HashMap<String, String> {
    load_from(&settings_path())
}

pub fn save(pairs: &[(&str, String)]) -> Result<(), String> {
    save_to(&settings_path(), pairs)
}

pub fn recent_files_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("APPDATA"))
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        return base.join("Vividex").join("recent.txt");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let base = std::env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                PathBuf::from(home).join(".local/state")
            });
        base.join("vividex/recent.txt")
    }
}

pub fn load_recent_files() -> Vec<String> {
    let Ok(content) = fs::read_to_string(recent_files_path()) else {
        return Vec::new();
    };
    content
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub fn save_recent_files(items: &[String]) -> Result<(), String> {
    let path = recent_files_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let out = items.join("\n");
    fs::write(path, out).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_temp_file(prefix: &str) -> PathBuf {
        let count = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        std::env::temp_dir().join(format!("vividex_test_{}_{}_{}.conf", prefix, pid, count))
    }

    #[test]
    fn test_round_trip() {
        let path = unique_temp_file("roundtrip");
        let pairs = [
            ("volume", "85.5".to_string()),
            ("mute", "1".to_string()),
            ("video_zoom", "0.25".to_string()),
            ("sub_scale", "1.2".to_string()),
            ("sub_pos", "95".to_string()),
        ];
        let save_res = save_to(&path, &pairs);
        assert!(save_res.is_ok(), "save_to failed: {:?}", save_res);

        let loaded = load_from(&path);
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.get("volume"), Some(&"85.5".to_string()));
        assert_eq!(loaded.get("mute"), Some(&"1".to_string()));
        assert_eq!(loaded.get("video_zoom"), Some(&"0.25".to_string()));
        assert_eq!(loaded.get("sub_scale"), Some(&"1.2".to_string()));
        assert_eq!(loaded.get("sub_pos"), Some(&"95".to_string()));
    }

    #[test]
    fn test_comments_and_blank_lines_skipped() {
        let path = unique_temp_file("comments");
        let content = "\n# Full line comment\n\nvolume = 70.0\n   # Indented comment\n\nmute = 0\n   \n";
        fs::write(&path, content).expect("write failed");

        let loaded = load_from(&path);
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("volume"), Some(&"70.0".to_string()));
        assert_eq!(loaded.get("mute"), Some(&"0".to_string()));
    }

    #[test]
    fn test_value_with_equals_round_trip() {
        let path = unique_temp_file("equals");
        let pairs = [("complex_opt", "key=val&flag=true".to_string())];
        let save_res = save_to(&path, &pairs);
        assert!(save_res.is_ok(), "save_to failed: {:?}", save_res);

        let loaded = load_from(&path);
        let _ = fs::remove_file(&path);

        assert_eq!(loaded.get("complex_opt"), Some(&"key=val&flag=true".to_string()));
    }

    #[test]
    fn test_missing_file_returns_empty_map() {
        let path = unique_temp_file("nonexistent");
        let _ = fs::remove_file(&path);
        let loaded = load_from(&path);
        assert!(loaded.is_empty());
    }
}
