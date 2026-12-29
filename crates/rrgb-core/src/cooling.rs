use serde::{Deserialize, Serialize};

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SensorAggregation {
    #[default]
    Max,
    Average,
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

    /// Evaluate piecewise-linear duty percentage for a given temperature.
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
        for win in pts.windows(2) {
            let (a, b) = (win[0], win[1]);
            if temp_c >= a.temp_c && temp_c <= b.temp_c {
                let span = (b.temp_c - a.temp_c).max(0.001);
                let t = (temp_c - a.temp_c) / span;
                return (a.duty_pct + (b.duty_pct - a.duty_pct) * t).clamp(0.0, 100.0);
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
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoolingSnapshot {
    pub sensors: Vec<SensorReading>,
    pub fans: Vec<FanChannelSnapshot>,
    pub curves: Vec<FanCurveConfig>,
    pub nvapi_available: bool,
    pub pawnio_available: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_curve_interpolates_and_clamps() {
        let curve = FanCurveConfig::default_balanced();
        assert_eq!(curve.sample_duty(20.0), 25.0);
        assert_eq!(curve.sample_duty(40.0), 35.0);
        assert_eq!(curve.sample_duty(60.0), 60.0);
        assert_eq!(curve.sample_duty(95.0), 100.0);
    }
}
