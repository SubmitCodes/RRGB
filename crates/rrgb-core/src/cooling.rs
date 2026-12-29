use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorKind {
    Temperature,
    FanRpm,
    DutyPercent,
    LoadPercent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorReading {
    pub id: String,
    pub name: String,
    pub source: String,
    pub kind: SensorKind,
    pub value: f32,
    pub unit: String,
    #[serde(default)]
    pub min_val: f32,
    #[serde(default)]
    pub max_val: f32,
    #[serde(default)]
    pub history: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SensorAggregation {
    #[default]
    Max,
    Average,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CurveType {
    #[default]
    Smooth,
    Linear,
    Stepped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SparklineStyle {
    #[default]
    Line,
    Area,
    Bar,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub temp_c: f32,
    pub duty_pct: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanCurveConfig {
    pub id: String,
    pub name: String,
    pub sensor_ids: Vec<String>,
    #[serde(default)]
    pub aggregation: SensorAggregation,
    #[serde(default)]
    pub curve_type: CurveType,
    pub points: Vec<CurvePoint>,
    #[serde(default = "default_hysteresis")]
    pub hysteresis_c: f32,
    #[serde(default = "default_ramp_up")]
    pub ramp_up_pct_per_sec: f32,
    #[serde(default = "default_ramp_down")]
    pub ramp_down_pct_per_sec: f32,
}

fn default_hysteresis() -> f32 {
    2.0
}
fn default_ramp_up() -> f32 {
    15.0
}
fn default_ramp_down() -> f32 {
    8.0
}

impl FanCurveConfig {
    pub fn default_balanced() -> Self {
        Self {
            id: "balanced".into(),
            name: "Balanced".into(),
            sensor_ids: Vec::new(),
            aggregation: SensorAggregation::Max,
            curve_type: CurveType::Smooth,
            points: vec![
                CurvePoint { temp_c: 30.0, duty_pct: 25.0 },
                CurvePoint { temp_c: 50.0, duty_pct: 45.0 },
                CurvePoint { temp_c: 70.0, duty_pct: 75.0 },
                CurvePoint { temp_c: 85.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 2.0,
            ramp_up_pct_per_sec: 15.0,
            ramp_down_pct_per_sec: 8.0,
        }
    }

    pub fn default_quiet() -> Self {
        Self {
            id: "quiet".into(),
            name: "Quiet".into(),
            sensor_ids: Vec::new(),
            aggregation: SensorAggregation::Max,
            curve_type: CurveType::Smooth,
            points: vec![
                CurvePoint { temp_c: 35.0, duty_pct: 20.0 },
                CurvePoint { temp_c: 60.0, duty_pct: 40.0 },
                CurvePoint { temp_c: 75.0, duty_pct: 65.0 },
                CurvePoint { temp_c: 88.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 3.0,
            ramp_up_pct_per_sec: 10.0,
            ramp_down_pct_per_sec: 5.0,
        }
    }

    pub fn default_max() -> Self {
        Self {
            id: "max".into(),
            name: "Max".into(),
            sensor_ids: Vec::new(),
            aggregation: SensorAggregation::Max,
            curve_type: CurveType::Linear,
            points: vec![
                CurvePoint { temp_c: 20.0, duty_pct: 100.0 },
                CurvePoint { temp_c: 80.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 1.0,
            ramp_up_pct_per_sec: 40.0,
            ramp_down_pct_per_sec: 20.0,
        }
    }

    pub fn default_pump() -> Self {
        Self {
            id: "pump".into(),
            name: "Pump".into(),
            sensor_ids: Vec::new(),
            aggregation: SensorAggregation::Max,
            curve_type: CurveType::Smooth,
            points: vec![
                CurvePoint { temp_c: 25.0, duty_pct: 65.0 },
                CurvePoint { temp_c: 45.0, duty_pct: 80.0 },
                CurvePoint { temp_c: 60.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 2.0,
            ramp_up_pct_per_sec: 20.0,
            ramp_down_pct_per_sec: 10.0,
        }
    }

    /// Evaluate duty percentage for `temp_c` according to `curve_type` (`Smooth`, `Linear`, `Stepped`).
    pub fn sample_duty(&self, temp_c: f32) -> f32 {
        if self.points.is_empty() {
            return 50.0;
        }
        let mut pts = self.points.clone();
        pts.sort_by(|a, b| a.temp_c.total_cmp(&b.temp_c));
        if temp_c <= pts[0].temp_c {
            return pts[0].duty_pct.clamp(0.0, 100.0);
        }
        let last = pts[pts.len() - 1];
        if temp_c >= last.temp_c {
            return last.duty_pct.clamp(0.0, 100.0);
        }

        for i in 0..pts.len() - 1 {
            let a = pts[i];
            let b = pts[i + 1];
            if temp_c >= a.temp_c && temp_c < b.temp_c {
                let span = (b.temp_c - a.temp_c).max(0.001);
                let t = ((temp_c - a.temp_c) / span).clamp(0.0, 1.0);
                return match self.curve_type {
                    CurveType::Stepped => a.duty_pct.clamp(0.0, 100.0),
                    CurveType::Linear => (a.duty_pct + (b.duty_pct - a.duty_pct) * t).clamp(0.0, 100.0),
                    CurveType::Smooth => {
                        // Smoothstep / monotone cubic Hermite interpolation (no overshoot)
                        let s = t * t * (3.0 - 2.0 * t);
                        (a.duty_pct + (b.duty_pct - a.duty_pct) * s).clamp(0.0, 100.0)
                    }
                };
            }
        }
        50.0
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum FanControlMode {
    #[default]
    Auto,
    Fixed {
        duty_pct: f32,
    },
    Curve {
        curve_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanSettings {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default = "default_accent_hex")]
    pub accent_color: String,
    #[serde(default)]
    pub sparkline_style: SparklineStyle,
    #[serde(default = "default_true_flag")]
    pub manual_enabled: bool,
    #[serde(default = "default_start_speed")]
    pub start_speed_pct: f32,
    #[serde(default = "default_stall_speed")]
    pub stall_speed_pct: f32,
    #[serde(default)]
    pub speed_offset_pct: f32,
    #[serde(default)]
    pub temp_offset_c: f32,
}

fn default_accent_hex() -> String {
    "#4f8cff".into()
}
fn default_true_flag() -> bool {
    true
}
fn default_start_speed() -> f32 {
    20.0
}
fn default_stall_speed() -> f32 {
    15.0
}

impl Default for FanSettings {
    fn default() -> Self {
        Self {
            display_name: None,
            accent_color: default_accent_hex(),
            sparkline_style: SparklineStyle::Line,
            manual_enabled: true,
            start_speed_pct: default_start_speed(),
            stall_speed_pct: default_stall_speed(),
            speed_offset_pct: 0.0,
            temp_offset_c: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoolingProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub fan_modes: BTreeMap<String, FanControlMode>,
}

impl Default for CoolingProfile {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Default".into(),
            fan_modes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FanChannelSnapshot {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub source: String,
    pub rpm: Option<u32>,
    pub current_duty_pct: Option<f32>,
    pub target_duty_pct: Option<f32>,
    pub mode: FanControlMode,
    pub controllable: bool,
    #[serde(default)]
    pub active_sensor_name: Option<String>,
    #[serde(default)]
    pub active_sensor_temp: Option<f32>,
    #[serde(default)]
    pub rpm_history: Vec<u32>,
    #[serde(default)]
    pub calibrating: bool,
    #[serde(default)]
    pub calibration_stage: Option<String>,
    #[serde(default)]
    pub settings: FanSettings,
}

impl FanChannelSnapshot {
    pub fn label(&self) -> &str {
        self.settings
            .display_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoolingSnapshot {
    pub sensors: Vec<SensorReading>,
    pub fans: Vec<FanChannelSnapshot>,
    pub curves: Vec<FanCurveConfig>,
    #[serde(default)]
    pub profiles: Vec<CoolingProfile>,
    #[serde(default)]
    pub active_profile_id: String,
    pub nvapi_available: bool,
    pub pawnio_available: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_curve_supports_linear_smooth_and_stepped() {
        let mut curve = FanCurveConfig::default_balanced();
        curve.curve_type = CurveType::Linear;
        assert_eq!(curve.sample_duty(20.0), 25.0);
        assert_eq!(curve.sample_duty(40.0), 35.0);
        assert_eq!(curve.sample_duty(95.0), 100.0);

        curve.curve_type = CurveType::Stepped;
        assert_eq!(curve.sample_duty(49.0), 25.0);
        assert_eq!(curve.sample_duty(50.0), 45.0);

        curve.curve_type = CurveType::Smooth;
        // Midpoint of symmetric smoothstep equals linear midpoint (35.0)
        assert!((curve.sample_duty(40.0) - 35.0).abs() < 0.01);
        // Quarter point is smoother (slower initial rise than linear 30.0)
        assert!(curve.sample_duty(35.0) < 30.0 && curve.sample_duty(35.0) > 25.0);
    }
}
