use crate::state::AppSettings;
use std::fs;
use std::path::PathBuf;

pub fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("spacialmuse").join("config.json")
}

pub fn load_settings() -> AppSettings {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(&path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{LyricStyle, PlayerStyle};

    #[test]
    fn settings_round_trip_json() {
        let mut s = AppSettings::default();
        s.player_style = PlayerStyle::Arc;
        s.lyric_style = LyricStyle::Fisheye;
        s.timing_offsets_ms.insert("artist::track".into(), -150);
        let json = serde_json::to_string(&s).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.player_style, PlayerStyle::Arc);
        assert_eq!(parsed.lyric_style, LyricStyle::Fisheye);
        assert_eq!(parsed.timing_offsets_ms.get("artist::track"), Some(&-150));
    }
}
