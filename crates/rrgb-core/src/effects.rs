use crate::canvas::CanvasFrame;
use crate::model::Rgb;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Configurable built-in native procedural effects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum EffectConfig {
    Solid {
        color: String,
    },
    RainbowWave {
        speed: f32,
        scale: f32,
        angle_deg: f32,
        saturation: f32,
    },
    LinearGradient {
        colors: Vec<String>,
        speed: f32,
        angle_deg: f32,
    },
    Breathing {
        colors: Vec<String>,
        speed: f32,
    },
}

impl Default for EffectConfig {
    fn default() -> Self {
        Self::RainbowWave {
            speed: 0.4,
            scale: 1.0,
            angle_deg: 25.0,
            saturation: 1.0,
        }
    }
}

impl EffectConfig {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Solid { .. } => "Solid Color",
            Self::RainbowWave { .. } => "Rainbow Wave",
            Self::LinearGradient { .. } => "Linear Gradient",
            Self::Breathing { .. } => "Breathing",
        }
    }
}

/// Extension boundary for native CPU/GPU/capture effect renderers.
pub trait EffectRenderer: Send {
    fn render(&mut self, time_secs: f64, frame: &mut CanvasFrame);
}

#[derive(Debug, Clone)]
pub struct BuiltInEffectRenderer {
    pub config: EffectConfig,
}

impl BuiltInEffectRenderer {
    pub fn new(config: EffectConfig) -> Self {
        Self { config }
    }
}

impl EffectRenderer for BuiltInEffectRenderer {
    fn render(&mut self, time_secs: f64, frame: &mut CanvasFrame) {
        frame.timestamp_secs = time_secs;
        let t = time_secs as f32;
        let w = frame.width.max(1) as f32;
        let h = frame.height.max(1) as f32;

        match &self.config {
            EffectConfig::Solid { color } => {
                let rgb = Rgb::from_hex(color).unwrap_or(Rgb::new(0, 155, 222));
                frame.fill(rgb);
            }
            EffectConfig::RainbowWave {
                speed,
                scale,
                angle_deg,
                saturation,
            } => {
                let rad = angle_deg.to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                let sc = scale.max(0.05);
                let sat = saturation.clamp(0.0, 1.0);
                let phase = t * speed;
                let dx = (cos_a * sc) / w;
                let dy = (sin_a * sc) / h;
                let width = frame.width as usize;
                for y in 0..frame.height {
                    let row_base = (y as f32) * dy - phase;
                    let row_off = (y as usize) * width * 3;
                    for x in 0..frame.width {
                        let hue = (row_base + (x as f32) * dx).rem_euclid(1.0);
                        let c = hsv_to_rgb(hue, sat, 1.0);
                        let idx = row_off + (x as usize) * 3;
                        frame.pixels[idx] = c.r;
                        frame.pixels[idx + 1] = c.g;
                        frame.pixels[idx + 2] = c.b;
                    }
                }
            }
            EffectConfig::LinearGradient {
                colors,
                speed,
                angle_deg,
            } => {
                let palette: Vec<Rgb> = colors
                    .iter()
                    .filter_map(|c| Rgb::from_hex(c))
                    .collect();
                let palette = if palette.is_empty() {
                    vec![Rgb::new(255, 0, 128), Rgb::new(0, 210, 255)]
                } else {
                    palette
                };
                if palette.len() == 1 {
                    frame.fill(palette[0]);
                    return;
                }
                let rad = angle_deg.to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                let phase = t * speed;
                let width = frame.width as usize;
                for y in 0..frame.height {
                    let ny = y as f32 / h;
                    let row_off = (y as usize) * width * 3;
                    for x in 0..frame.width {
                        let nx = x as f32 / w;
                        let u = (nx * cos_a + ny * sin_a + phase).rem_euclid(1.0);
                        let c = sample_palette_loop(&palette, u);
                        let idx = row_off + (x as usize) * 3;
                        frame.pixels[idx] = c.r;
                        frame.pixels[idx + 1] = c.g;
                        frame.pixels[idx + 2] = c.b;
                    }
                }
            }
            EffectConfig::Breathing { colors, speed } => {
                let palette: Vec<Rgb> = colors
                    .iter()
                    .filter_map(|c| Rgb::from_hex(c))
                    .collect();
                let palette = if palette.is_empty() {
                    vec![Rgb::new(0, 180, 255)]
                } else {
                    palette
                };
                let cycles = t * speed.max(0.05);
                let color_idx = (cycles.floor() as usize) % palette.len();
                let frac = cycles.fract();
                let intensity = 0.5 - 0.5 * (frac * TAU).cos();
                frame.fill(palette[color_idx].scale(intensity));
            }
        }
    }
}

fn sample_palette_loop(palette: &[Rgb], u: f32) -> Rgb {
    let n = palette.len();
    let scaled = u.rem_euclid(1.0) * n as f32;
    let i0 = (scaled.floor() as usize) % n;
    let i1 = (i0 + 1) % n;
    let frac = scaled.fract();
    palette[i0].lerp(palette[i1], frac)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let sector = h6.floor() as u32;
    let f = h6 - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Rgb::new(
        (r * 255.0).round().clamp(0.0, 255.0) as u8,
        (g * 255.0).round().clamp(0.0, 255.0) as u8,
        (b * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_effect_fills_entire_canvas() {
        let mut renderer = BuiltInEffectRenderer::new(EffectConfig::Solid {
            color: "#ff8800".into(),
        });
        let mut frame = CanvasFrame::new(32, 20);
        renderer.render(1.0, &mut frame);
        assert_eq!(frame.sample_clamped(0.0, 0.0), Rgb::new(255, 136, 0));
        assert_eq!(frame.sample_clamped(31.0, 19.0), Rgb::new(255, 136, 0));
    }

    #[test]
    fn rainbow_wave_varies_across_space_and_time() {
        let mut renderer = BuiltInEffectRenderer::new(EffectConfig::default());
        let mut frame_a = CanvasFrame::new(64, 32);
        let mut frame_b = CanvasFrame::new(64, 32);
        renderer.render(0.0, &mut frame_a);
        renderer.render(0.75, &mut frame_b);
        assert_ne!(
            frame_a.sample_clamped(0.0, 0.0),
            frame_a.sample_clamped(32.0, 16.0)
        );
        assert_ne!(
            frame_a.sample_clamped(10.0, 10.0),
            frame_b.sample_clamped(10.0, 10.0)
        );
    }

    #[test]
    fn breathing_reaches_peak_at_half_cycle() {
        let mut renderer = BuiltInEffectRenderer::new(EffectConfig::Breathing {
            colors: vec!["#00ff00".into()],
            speed: 1.0,
        });
        let mut frame = CanvasFrame::new(8, 8);
        renderer.render(0.0, &mut frame);
        assert_eq!(frame.sample_clamped(0.0, 0.0), Rgb::BLACK);
        renderer.render(0.5, &mut frame);
        assert_eq!(frame.sample_clamped(0.0, 0.0), Rgb::new(0, 255, 0));
    }
}
