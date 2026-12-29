use crate::effects::EffectConfig;
use crate::model::{LayoutPlacement, ParamValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub plugin_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub component_dirs: Vec<PathBuf>,
    #[serde(default = "default_target_fps")]
    pub target_fps: u32,
    #[serde(default = "default_brightness")]
    pub brightness: f32,
    #[serde(default)]
    pub paused: bool,
    #[serde(default = "default_true")]
    pub suspend_blackout: bool,
    #[serde(default)]
    pub active_effect: EffectConfig,
    #[serde(default)]
    pub placements: BTreeMap<String, LayoutPlacement>,
    #[serde(default)]
    pub device_params: BTreeMap<String, BTreeMap<String, ParamValue>>,
    /// `device_id -> channel_name -> list of component DisplayName labels`.
    #[serde(default)]
    pub channel_components: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

fn default_target_fps() -> u32 {
    30
}

fn default_brightness() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            plugin_dirs: Vec::new(),
            component_dirs: Vec::new(),
            target_fps: default_target_fps(),
            brightness: default_brightness(),
            paused: false,
            suspend_blackout: true,
            active_effect: EffectConfig::default(),
            placements: BTreeMap::new(),
            device_params: BTreeMap::new(),
            channel_components: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("RRGB")
            .join("config.toml")
    }

    pub fn load_or_default(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let mut cfg: Self = toml::from_str(&raw)?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn normalize(&mut self) {
        self.target_fps = self.target_fps.clamp(10, 60);
        self.brightness = self.brightness.clamp(0.0, 1.0);
    }

    /// Detect local SignalRGB plugin and component directories on Windows without
    /// bundling any third-party files. Returns `(plugin_dirs, component_dirs)`.
    pub fn detect_local_signalrgb_dirs() -> (Vec<PathBuf>, Vec<PathBuf>) {
        let mut plugin_dirs = Vec::new();
        let mut component_dirs = Vec::new();

        if let Some(local_app) = dirs::data_local_dir() {
            let vortx = local_app.join("VortxEngine");
            if let Ok(entries) = fs::read_dir(&vortx) {
                let mut app_dirs: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok().map(|d| d.path()))
                    .filter(|p| {
                        p.is_dir()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.starts_with("app-"))
                    })
                    .collect();
                app_dirs.sort();
                if let Some(latest) = app_dirs.last() {
                    let plugins = latest.join("Signal-x64").join("Plugins");
                    let components = latest.join("Signal-x64").join("Components");
                    if plugins.is_dir() {
                        plugin_dirs.push(plugins);
                    }
                    if components.is_dir() {
                        component_dirs.push(components);
                    }
                }
            }
        }

        if let Some(docs) = dirs::document_dir() {
            let user_plugins = docs.join("WhirlwindFX").join("Plugins");
            let user_components = docs.join("WhirlwindFX").join("Components");
            if user_plugins.is_dir() {
                plugin_dirs.push(user_plugins);
            }
            if user_components.is_dir() {
                component_dirs.push(user_components);
            }
        }

        (plugin_dirs, component_dirs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_toml() {
        let dir = std::env::temp_dir().join(format!("rrgb_cfg_test_{}", std::process::id()));
        let path = dir.join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.target_fps = 45;
        cfg.brightness = 0.75;
        cfg.plugin_dirs.push(PathBuf::from(r"C:\Plugins"));
        cfg.placements.insert(
            "dev1".into(),
            LayoutPlacement {
                x: 42.5,
                y: 88.0,
                scale: 6.0,
                rotation_deg: 15.0,
                enabled: true,
            },
        );
        cfg.device_params
            .entry("dev1".into())
            .or_default()
            .insert("LightingMode".into(), ParamValue::String("Forced".into()));

        cfg.save_to(&path).unwrap();
        let loaded = AppConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }
}
