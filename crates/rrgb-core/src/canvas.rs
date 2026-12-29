use crate::model::{LayoutPlacement, Rgb};

pub const CANVAS_WIDTH: u32 = 320;
pub const CANVAS_HEIGHT: u32 = 200;

/// Immutable snapshot of a rendered 2D RGB canvas frame.
#[derive(Debug, Clone)]
pub struct CanvasFrame {
    pub width: u32,
    pub height: u32,
    /// Packed RGB bytes (`width * height * 3`).
    pub pixels: Vec<u8>,
    pub timestamp_secs: f64,
}

impl Default for CanvasFrame {
    fn default() -> Self {
        Self::new(CANVAS_WIDTH, CANVAS_HEIGHT)
    }
}

impl CanvasFrame {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize) * 3;
        Self {
            width,
            height,
            pixels: vec![0; len],
            timestamp_secs: 0.0,
        }
    }

    pub fn fill(&mut self, color: Rgb) {
        for chunk in self.pixels.chunks_exact_mut(3) {
            chunk[0] = color.r;
            chunk[1] = color.g;
            chunk[2] = color.b;
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Rgb) {
        if x < self.width && y < self.height {
            let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 3;
            self.pixels[idx] = color.r;
            self.pixels[idx + 1] = color.g;
            self.pixels[idx + 2] = color.b;
        }
    }

    #[inline]
    pub fn sample_clamped(&self, x: f32, y: f32) -> Rgb {
        if self.width == 0 || self.height == 0 {
            return Rgb::BLACK;
        }
        let cx = x.round().clamp(0.0, (self.width - 1) as f32) as usize;
        let cy = y.round().clamp(0.0, (self.height - 1) as f32) as usize;
        let idx = (cy * (self.width as usize) + cx) * 3;
        Rgb::new(self.pixels[idx], self.pixels[idx + 1], self.pixels[idx + 2])
    }

    /// Project a device-local LED coordinate `(lx, ly)` onto the 2D canvas using
    /// `placement` (where `(x, y)` is the device center in canvas space) and sample RGB.
    pub fn project_point(
        placement: &LayoutPlacement,
        device_size: [u32; 2],
        led_pos: [f32; 2],
    ) -> [f32; 2] {
        let w = device_size[0].max(1) as f32;
        let h = device_size[1].max(1) as f32;
        // Local offset from device center
        let dx = (led_pos[0] + 0.5 - w * 0.5) * placement.scale;
        let dy = (led_pos[1] + 0.5 - h * 0.5) * placement.scale;

        let rad = placement.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let rx = dx * cos_r - dy * sin_r;
        let ry = dx * sin_r + dy * cos_r;

        [placement.x + rx, placement.y + ry]
    }

    pub fn sample_device_led(
        &self,
        placement: &LayoutPlacement,
        device_size: [u32; 2],
        led_pos: [f32; 2],
        brightness: f32,
    ) -> Rgb {
        if !placement.enabled || brightness <= 0.0 {
            return Rgb::BLACK;
        }
        let [cx, cy] = Self::project_point(placement, device_size, led_pos);
        self.sample_clamped(cx, cy).scale(brightness)
    }

    /// Produce a downscaled packed RGB buffer for low-bandwidth IPC preview streaming.
    pub fn downscale_rgb(&self, target_w: u32, target_h: u32, brightness: f32) -> Vec<u8> {
        let tw = target_w.max(1);
        let th = target_h.max(1);
        let mut out = Vec::with_capacity((tw as usize) * (th as usize) * 3);
        let sx = self.width as f32 / tw as f32;
        let sy = self.height as f32 / th as f32;
        for y in 0..th {
            let src_y = (y as f32 + 0.5) * sy;
            for x in 0..tw {
                let src_x = (x as f32 + 0.5) * sx;
                let c = self.sample_clamped(src_x, src_y).scale(brightness);
                out.push(c.r);
                out.push(c.g);
                out.push(c.b);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_projection_handles_translation_scale_and_rotation() {
        let mut frame = CanvasFrame::new(320, 200);
        frame.fill(Rgb::BLACK);
        // Mark a specific pixel at (180, 100) red
        frame.set_pixel(180, 100, Rgb::new(255, 0, 0));

        // 10x1 device centered at (160, 100) with scale 4.0:
        // local x=9.5 -> dx = (9.5 + 0.5 - 5.0) * 4.0 = +20.0 -> canvas (180, 100)
        let placement = LayoutPlacement {
            x: 160.0,
            y: 100.0,
            scale: 4.0,
            rotation_deg: 0.0,
            enabled: true,
        };
        let sampled = frame.sample_device_led(&placement, [10, 1], [9.5, 0.0], 1.0);
        assert_eq!(sampled, Rgb::new(255, 0, 0));

        // Brightness scaling
        let dimmed = frame.sample_device_led(&placement, [10, 1], [9.5, 0.0], 0.5);
        assert_eq!(dimmed, Rgb::new(128, 0, 0));

        // 90 degree rotation maps +20 on X to +20 on Y -> (160, 120)
        frame.set_pixel(160, 120, Rgb::new(0, 255, 0));
        let rotated = LayoutPlacement {
            rotation_deg: 90.0,
            ..placement
        };
        let sampled_rot = frame.sample_device_led(&rotated, [10, 1], [9.5, 0.0], 1.0);
        assert_eq!(sampled_rot, Rgb::new(0, 255, 0));

        // Disabled placement always returns black
        let disabled = LayoutPlacement {
            enabled: false,
            ..placement
        };
        assert_eq!(
            frame.sample_device_led(&disabled, [10, 1], [9.5, 0.0], 1.0),
            Rgb::BLACK
        );
    }

    #[test]
    fn downscale_rgb_produces_expected_length() {
        let mut frame = CanvasFrame::new(320, 200);
        frame.fill(Rgb::new(100, 200, 50));
        let small = frame.downscale_rgb(80, 50, 0.5);
        assert_eq!(small.len(), 80 * 50 * 3);
        assert_eq!(&small[0..3], &[50, 100, 25]);
    }
}
