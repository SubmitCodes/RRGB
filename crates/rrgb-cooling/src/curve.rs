use rrgb_core::{FanCurveConfig, FanSettings, SensorAggregation, SensorKind, SensorReading};
use std::collections::HashMap;

/// Evaluates custom multi-point fan curves with mixed sensors, hysteresis, offsets, and ramp smoothing.
#[derive(Default)]
pub struct FanCurveEngine {
    last_temp: HashMap<String, f32>,
    last_duty: HashMap<String, f32>,
}

impl FanCurveEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_fan(&mut self, fan_id: &str) {
        self.last_temp.remove(fan_id);
        self.last_duty.remove(fan_id);
    }

    /// Compute the next smoothed target duty cycle (`0.0..=100.0`) and effective sensor temp.
    pub fn evaluate(
        &mut self,
        fan_id: &str,
        curve: &FanCurveConfig,
        settings: &FanSettings,
        sensors: &[SensorReading],
        dt_secs: f32,
    ) -> Option<(f32, f32, String)> {
        let (base_temp, sensor_label) = aggregate_temperature(curve, sensors)?;
        let raw_temp = (base_temp + settings.temp_offset_c).clamp(0.0, 120.0);

        let effective_temp = match self.last_temp.get(fan_id).copied() {
            None => {
                self.last_temp.insert(fan_id.to_string(), raw_temp);
                raw_temp
            }
            Some(prev) => {
                let hyst = curve.hysteresis_c.max(0.0);
                if raw_temp > prev || (prev - raw_temp) >= hyst {
                    self.last_temp.insert(fan_id.to_string(), raw_temp);
                    raw_temp
                } else {
                    prev
                }
            }
        };

        let mut target = (curve.sample_duty(effective_temp) + settings.speed_offset_pct).clamp(0.0, 100.0);
        if target > 0.0 && target < settings.start_speed_pct {
            target = settings.start_speed_pct.clamp(0.0, 100.0);
        }

        let dt = dt_secs.clamp(0.05, 5.0);
        let next = match self.last_duty.get(fan_id).copied() {
            None => target,
            Some(prev) => {
                if target > prev {
                    let max_step = curve.ramp_up_pct_per_sec.max(1.0) * dt;
                    (prev + max_step).min(target)
                } else {
                    let max_step = curve.ramp_down_pct_per_sec.max(1.0) * dt;
                    (prev - max_step).max(target)
                }
            }
        }
        .clamp(0.0, 100.0);

        self.last_duty.insert(fan_id.to_string(), next);
        Some((next, raw_temp, sensor_label))
    }
}

pub fn aggregate_temperature(
    curve: &FanCurveConfig,
    sensors: &[SensorReading],
) -> Option<(f32, String)> {
    let matched: Vec<&SensorReading> = if curve.sensor_ids.is_empty() {
        sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature)
            .collect()
    } else {
        sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature && curve.sensor_ids.contains(&s.id))
            .collect()
    };

    if matched.is_empty() {
        return None;
    }
    let label = if matched.len() == 1 {
        matched[0].name.clone()
    } else {
        match curve.aggregation {
            SensorAggregation::Max => "Max Sensor".into(),
            SensorAggregation::Average => "Avg Sensors".into(),
        }
    };
    let val = match curve.aggregation {
        SensorAggregation::Max => matched.iter().map(|s| s.value).reduce(f32::max)?,
        SensorAggregation::Average => {
            let n = matched.len() as f32;
            matched.iter().map(|s| s.value).sum::<f32>() / n
        }
    };
    Some((val, label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rrgb_core::{CurvePoint, CurveType};

    fn temp_sensor(id: &str, val: f32) -> SensorReading {
        SensorReading {
            id: id.into(),
            name: id.into(),
            source: "Test".into(),
            kind: SensorKind::Temperature,
            value: val,
            unit: "C".into(),
            min_val: val,
            max_val: val,
            history: vec![val],
        }
    }

    #[test]
    fn mixed_sensors_hysteresis_and_smoothing_behave_predictably() {
        let curve = FanCurveConfig {
            id: "test".into(),
            name: "Test".into(),
            sensor_ids: vec!["gpu".into(), "coolant".into()],
            aggregation: SensorAggregation::Max,
            curve_type: CurveType::Linear,
            points: vec![
                CurvePoint { temp_c: 30.0, duty_pct: 20.0 },
                CurvePoint { temp_c: 70.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 3.0,
            ramp_up_pct_per_sec: 10.0,
            ramp_down_pct_per_sec: 5.0,
        };
        let settings = FanSettings {
            start_speed_pct: 0.0,
            ..Default::default()
        };
        let mut engine = FanCurveEngine::new();

        let (d0, _, _) = engine
            .evaluate(
                "f1",
                &curve,
                &settings,
                &[temp_sensor("gpu", 50.0), temp_sensor("coolant", 35.0)],
                1.0,
            )
            .unwrap();
        assert!((d0 - 60.0).abs() < 0.01);

        let (d1, _, _) = engine
            .evaluate(
                "f1",
                &curve,
                &settings,
                &[temp_sensor("gpu", 48.0), temp_sensor("coolant", 35.0)],
                1.0,
            )
            .unwrap();
        assert!((d1 - 60.0).abs() < 0.01);

        let (d2, _, _) = engine
            .evaluate(
                "f1",
                &curve,
                &settings,
                &[temp_sensor("gpu", 70.0), temp_sensor("coolant", 35.0)],
                1.0,
            )
            .unwrap();
        assert!((d2 - 70.0).abs() < 0.01);

        let (d3, _, _) = engine
            .evaluate(
                "f1",
                &curve,
                &settings,
                &[temp_sensor("gpu", 30.0), temp_sensor("coolant", 30.0)],
                1.0,
            )
            .unwrap();
        assert!((d3 - 65.0).abs() < 0.01);
    }
}
