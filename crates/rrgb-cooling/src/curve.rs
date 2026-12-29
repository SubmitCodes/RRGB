use rrgb_core::{FanCurveConfig, SensorAggregation, SensorKind, SensorReading};
use std::collections::HashMap;

/// Evaluates custom multi-point fan curves with mixed sensors, hysteresis, and ramp smoothing.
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

    /// Compute the next smoothed target duty cycle (`0.0..=100.0`) for `fan_id`.
    pub fn evaluate(
        &mut self,
        fan_id: &str,
        curve: &FanCurveConfig,
        sensors: &[SensorReading],
        dt_secs: f32,
    ) -> Option<f32> {
        let raw_temp = aggregate_temperature(curve, sensors)?;

        // Hysteresis: always respond immediately on rising temperature for safety,
        // hold steady when cooling down until temperature drops by `hysteresis_c`.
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

        let target = curve.sample_duty(effective_temp);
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
        Some(next)
    }
}

fn aggregate_temperature(curve: &FanCurveConfig, sensors: &[SensorReading]) -> Option<f32> {
    let temps: Vec<f32> = if curve.sensor_ids.is_empty() {
        sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature)
            .map(|s| s.value)
            .collect()
    } else {
        sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature && curve.sensor_ids.contains(&s.id))
            .map(|s| s.value)
            .collect()
    };

    if temps.is_empty() {
        return None;
    }
    match curve.aggregation {
        SensorAggregation::Max => temps.into_iter().reduce(f32::max),
        SensorAggregation::Average => {
            let n = temps.len() as f32;
            Some(temps.into_iter().sum::<f32>() / n)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rrgb_core::CurvePoint;

    fn temp_sensor(id: &str, val: f32) -> SensorReading {
        SensorReading {
            id: id.into(),
            name: id.into(),
            source: "Test".into(),
            kind: SensorKind::Temperature,
            value: val,
            unit: "C".into(),
        }
    }

    #[test]
    fn mixed_sensors_hysteresis_and_smoothing_behave_predictably() {
        let curve = FanCurveConfig {
            id: "test".into(),
            name: "Test".into(),
            sensor_ids: vec!["gpu".into(), "coolant".into()],
            aggregation: SensorAggregation::Max,
            points: vec![
                CurvePoint { temp_c: 30.0, duty_pct: 20.0 },
                CurvePoint { temp_c: 70.0, duty_pct: 100.0 },
            ],
            hysteresis_c: 3.0,
            ramp_up_pct_per_sec: 10.0,
            ramp_down_pct_per_sec: 5.0,
        };
        let mut engine = FanCurveEngine::new();

        // Initial reading: max(50, 35) = 50C -> 60%
        let d0 = engine
            .evaluate("f1", &curve, &[temp_sensor("gpu", 50.0), temp_sensor("coolant", 35.0)], 1.0)
            .unwrap();
        assert!((d0 - 60.0).abs() < 0.01);

        // Small drop by 2C (< 3C hysteresis) holds steady at 60%
        let d1 = engine
            .evaluate("f1", &curve, &[temp_sensor("gpu", 48.0), temp_sensor("coolant", 35.0)], 1.0)
            .unwrap();
        assert!((d1 - 60.0).abs() < 0.01);

        // Jump to 70C (target 100%), smoothed at +10%/s over 1s -> 70%
        let d2 = engine
            .evaluate("f1", &curve, &[temp_sensor("gpu", 70.0), temp_sensor("coolant", 35.0)], 1.0)
            .unwrap();
        assert!((d2 - 70.0).abs() < 0.01);

        // Drop to 30C (> 3C hysteresis, target 20%), smoothed at -5%/s over 1s -> 65%
        let d3 = engine
            .evaluate("f1", &curve, &[temp_sensor("gpu", 30.0), temp_sensor("coolant", 30.0)], 1.0)
            .unwrap();
        assert!((d3 - 65.0).abs() < 0.01);
    }
}
