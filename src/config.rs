//! App config (`~/.config/llm-watch/config.toml`).
//!
//! API keys must NEVER live here (design anti-goal) — they are stored only in
//! the codexbar CLI's own config via `codexbar config set-api-key`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralCfg,
    pub providers: ProvidersCfg,
    pub window: WindowCfg,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowCfg {
    /// Last saved top-left X coordinate of the overlay window (X11 root coordinates).
    pub x: Option<i32>,
    /// Last saved top-left Y coordinate of the overlay window (X11 root coordinates).
    pub y: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralCfg {
    pub usage_interval_secs: u64,
    pub cost_interval_secs: u64,
    pub warn_percent: f64,
    pub critical_percent: f64,
    pub codexbar_path: String,
    pub autostart: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProvidersCfg {
    pub enabled: Vec<String>,
    /// Explicitly selected provider for the top-bar badge (`None` = Overview/tightest).
    pub selected: Option<String>,
    /// Preferred rate-window label per provider for the top-bar badge (`"auto"` / absent = tightest).
    pub tray_window: BTreeMap<String, String>,
}

impl Default for GeneralCfg {
    fn default() -> Self {
        Self {
            usage_interval_secs: 90,
            cost_interval_secs: 900,
            warn_percent: 80.0,
            critical_percent: 95.0,
            codexbar_path: "codexbar".to_string(),
            autostart: false,
        }
    }
}

impl Default for ProvidersCfg {
    fn default() -> Self {
        Self {
            enabled: vec![
                "antigravity".into(),
                "zai".into(),
                "claude".into(),
                "gemini".into(),
            ],
            selected: None,
            tray_window: BTreeMap::new(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: GeneralCfg::default(),
            providers: ProvidersCfg::default(),
            window: WindowCfg::default(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                tracing::warn!(%e, path = %path.display(), "corrupt config — using defaults");
                Config::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Err(e) => {
                tracing::warn!(%e, path = %path.display(), "unreadable config — using defaults");
                Config::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::other(format!("serialize config: {e}")))?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmpfile(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "llm-watch-cfg-test-{tag}-{}-{}.toml",
            std::process::id(),
            fastrand::u64(..)
        ));
        p
    }

    #[test]
    fn roundtrip_preserves_values() {
        let path = tmpfile("roundtrip");
        let mut cfg = Config::default();
        cfg.general.usage_interval_secs = 45;
        cfg.general.warn_percent = 70.0;
        cfg.providers.enabled = vec!["antigravity".into()];
        cfg.save(&path).expect("save");
        let loaded = Config::load(&path);
        assert_eq!(loaded, cfg);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = tmpfile("missing");
        let loaded = Config::load(&path);
        assert_eq!(loaded, Config::default());
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        let path = tmpfile("corrupt");
        std::fs::write(&path, "not toml ]").unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded, Config::default());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn partial_file_fills_defaults() {
        let path = tmpfile("partial");
        std::fs::write(&path, "[general]\nusage_interval_secs = 45\n").unwrap();
        let loaded = Config::load(&path);
        assert_eq!(loaded.general.usage_interval_secs, 45);
        assert_eq!(loaded.general.cost_interval_secs, 900);
        assert_eq!(loaded.general.warn_percent, 80.0);
        assert_eq!(loaded.general.codexbar_path, "codexbar");
        assert_eq!(
            loaded.providers.enabled,
            vec![
                "antigravity".to_string(),
                "zai".into(),
                "claude".into(),
                "gemini".into()
            ]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn defaults_match_design_doc() {
        let cfg = Config::default();
        assert_eq!(cfg.general.usage_interval_secs, 90);
        assert_eq!(cfg.general.cost_interval_secs, 900);
        assert_eq!(cfg.general.warn_percent, 80.0);
        assert_eq!(cfg.general.critical_percent, 95.0);
        assert_eq!(
            cfg.providers.enabled,
            ["antigravity", "zai", "claude", "gemini"]
        );
        assert_eq!(cfg.providers.selected, None);
        assert!(cfg.providers.tray_window.is_empty());
        assert_eq!(cfg.window, WindowCfg::default());
    }

    #[test]
    fn roundtrip_preserves_window_position() {
        let path = tmpfile("window-pos");
        let mut cfg = Config::default();
        cfg.window.x = Some(1320);
        cfg.window.y = Some(64);
        cfg.save(&path).expect("save");
        let loaded = Config::load(&path);
        assert_eq!(loaded.window.x, Some(1320));
        assert_eq!(loaded.window.y, Some(64));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn roundtrip_preserves_selection_and_tray_windows() {
        let path = tmpfile("selection");
        let mut cfg = Config::default();
        cfg.providers.selected = Some("zai".into());
        cfg.providers
            .tray_window
            .insert("antigravity".into(), "Gemini 5-hour".into());
        cfg.save(&path).expect("save");
        let loaded = Config::load(&path);
        assert_eq!(loaded, cfg);
        assert_eq!(loaded.providers.selected.as_deref(), Some("zai"));
        assert_eq!(
            loaded.providers.tray_window.get("antigravity").map(String::as_str),
            Some("Gemini 5-hour")
        );
        let _ = std::fs::remove_file(&path);
    }
}
