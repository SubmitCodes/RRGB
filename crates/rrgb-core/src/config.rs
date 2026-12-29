use crate::cooling::{CoolingProfile, FanControlMode, FanCurveConfig, FanSettings};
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WledHostConfig {
    pub name: String,
    pub host: String,
    #[serde(default = "default_wled_port")]
    pub port: u16,
    #[serde(default = "default_wled_leds")]
    pub led_count: u32,
}

fn default_wled_port() -> u16 {
    21324
}

fn default_wled_leds() -> u32 {
    60
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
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
    #[serde(default)]
    pub channel_components: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    pub wled_hosts: Vec<WledHostConfig>,
    #[serde(default = "default_fan_curves")]
    pub fan_curves: Vec<FanCurveConfig>,
    #[serde(default)]
    pub fan_modes: BTreeMap<String, FanControlMode>,
    #[serde(default = "default_cooling_profiles")]
    pub cooling_profiles: Vec<CoolingProfile>,
    #[serde(default = "default_profile_id")]
    pub active_cooling_profile: String,
    #[serde(default)]
    pub fan_settings: BTreeMap<String, FanSettings>,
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

fn default_fan_curves() -> Vec<FanCurveConfig> {
    vec![
        FanCurveConfig::default_balanced(),
        FanCurveConfig::default_quiet(),
        FanCurveConfig::default_max(),
        FanCurveConfig::default_pump(),
    ]
}

fn default_cooling_profiles() -> Vec<CoolingProfile> {
    vec![CoolingProfile::default()]
}

fn default_profile_id() -> String {
    "default".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            target_fps: default_target_fps(),
            brightness: default_brightness(),
            paused: false,
            suspend_blackout: true,
            active_effect: EffectConfig::default(),
            placements: BTreeMap::new(),
            device_params: BTreeMap::new(),
            channel_components: BTreeMap::new(),
            wled_hosts: Vec::new(),
            fan_curves: default_fan_curves(),
            fan_modes: BTreeMap::new(),
            cooling_profiles: default_cooling_profiles(),
            active_cooling_profile: default_profile_id(),
            fan_settings: BTreeMap::new(),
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
        if self.fan_curves.is_empty() {
            self.fan_curves = default_fan_curves();
        }
        if self.cooling_profiles.is_empty() {
            let mut def = CoolingProfile::default();
            def.fan_modes = self.fan_modes.clone();
            self.cooling_profiles.push(def);
        }
        if !self
            .cooling_profiles
            .iter()
            .any(|p| p.id == self.active_cooling_profile)
        {
            self.active_cooling_profile = self.cooling_profiles[0].id.clone();
        }
    }

    pub fn active_fan_modes(&self) -> &BTreeMap<String, FanControlMode> {
        self.cooling_profiles
            .iter()
            .find(|p| p.id == self.active_cooling_profile)
            .map(|p| &p.fan_modes)
            .unwrap_or(&self.fan_modes)
    }

    pub fn active_fan_modes_mut(&mut self) -> &mut BTreeMap<String, FanControlMode> {
        let active = self.active_cooling_profile.clone();
        if let Some(idx) = self.cooling_profiles.iter().position(|p| p.id == active) {
            return &mut self.cooling_profiles[idx].fan_modes;
        }
        &mut self.fan_modes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_toml() {
        let dir = std::env::temp_dir().join(format!("rrgb_cfg_v3_test_{}", std::process::id()));
        let path = dir.join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.target_fps = 45;
        cfg.brightness = 0.75;
        cfg.active_fan_modes_mut()
            .insert("gpu:0:fan0".into(), FanControlMode::Fixed { duty_pct: 60.0 });
        cfg.fan_settings.insert(
            "gpu:0:fan0".into(),
            FanSettings {
                display_name: Some("GPU Primary".into()),
                ..Default::default()
            },
        );
        cfg.save_to(&path).unwrap();
        let loaded = AppConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }
}
