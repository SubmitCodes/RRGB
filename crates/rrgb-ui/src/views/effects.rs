use crate::client::DaemonClient;
use egui::{RichText, TextureHandle, Ui};
use rrgb_core::{DaemonStateSnapshot, EffectConfig, IpcRequest, Rgb};

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    ui.heading("Effects & Global Lighting");
    ui.add_space(8.0);

    // Global controls
    ui.group(|ui| {
        ui.horizontal(|ui| {
            let mut brightness_pct = (state.config.brightness * 100.0).round();
            ui.label("Brightness");
            if ui
                .add(egui::Slider::new(&mut brightness_pct, 0.0..=100.0).suffix("%"))
                .changed()
            {
                let _ = client.request(&IpcRequest::SetBrightness(brightness_pct / 100.0));
                *needs_refresh = true;
            }

            ui.separator();

            let mut fps = state.config.target_fps;
            ui.label("Target FPS");
            if ui.add(egui::Slider::new(&mut fps, 10..=60)).changed() {
                let _ = client.request(&IpcRequest::SetTargetFps(fps));
                *needs_refresh = true;
            }

            ui.separator();

            let pause_label = if state.config.paused {
                "Resume Lighting"
            } else {
                "Pause Lighting"
            };
            if ui.button(pause_label).clicked() {
                let _ = client.request(&IpcRequest::SetPaused(!state.config.paused));
                *needs_refresh = true;
            }
        });
    });

    ui.add_space(10.0);

    // Effect selector
    let mut effect = state.config.active_effect.clone();
    let mut changed = false;

    ui.horizontal(|ui| {
        let is_solid = matches!(effect, EffectConfig::Solid { .. });
        let is_rainbow = matches!(effect, EffectConfig::RainbowWave { .. });
        let is_gradient = matches!(effect, EffectConfig::LinearGradient { .. });
        let is_breathing = matches!(effect, EffectConfig::Breathing { .. });

        if ui.selectable_label(is_solid, "Solid Color").clicked() && !is_solid {
            effect = EffectConfig::Solid {
                color: "#00a8e8".into(),
            };
            changed = true;
        }
        if ui.selectable_label(is_rainbow, "Rainbow Wave").clicked() && !is_rainbow {
            effect = EffectConfig::default();
            changed = true;
        }
        if ui.selectable_label(is_gradient, "Linear Gradient").clicked() && !is_gradient {
            effect = EffectConfig::LinearGradient {
                colors: vec!["#ff2e88".into(), "#00c8ff".into()],
                speed: 0.25,
                angle_deg: 20.0,
            };
            changed = true;
        }
        if ui.selectable_label(is_breathing, "Breathing").clicked() && !is_breathing {
            effect = EffectConfig::Breathing {
                colors: vec!["#00c8ff".into(), "#7c4dff".into()],
                speed: 0.35,
            };
            changed = true;
        }
    });

    ui.add_space(8.0);

    ui.group(|ui| match &mut effect {
        EffectConfig::Solid { color } => {
            ui.horizontal(|ui| {
                ui.label("Color:");
                let rgb = Rgb::from_hex(color).unwrap_or(Rgb::new(0, 168, 232));
                let mut arr = [rgb.r, rgb.g, rgb.b];
                if ui.color_edit_button_srgb(&mut arr).changed() {
                    *color = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                    changed = true;
                }
                ui.label(RichText::new(color.as_str()).monospace());
            });
        }
        EffectConfig::RainbowWave {
            speed,
            scale,
            angle_deg,
            saturation,
        } => {
            changed |= ui
                .add(egui::Slider::new(speed, -2.0..=2.0).text("Speed"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(scale, 0.2..=4.0).text("Scale"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(angle_deg, 0.0..=360.0).text("Angle (deg)"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(saturation, 0.0..=1.0).text("Saturation"))
                .changed();
        }
        EffectConfig::LinearGradient {
            colors,
            speed,
            angle_deg,
        } => {
            changed |= edit_palette(ui, colors);
            changed |= ui
                .add(egui::Slider::new(speed, -2.0..=2.0).text("Speed"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(angle_deg, 0.0..=360.0).text("Angle (deg)"))
                .changed();
        }
        EffectConfig::Breathing { colors, speed } => {
            changed |= edit_palette(ui, colors);
            changed |= ui
                .add(egui::Slider::new(speed, 0.05..=2.0).text("Speed (cycles/s)"))
                .changed();
        }
    });

    if changed {
        let _ = client.request(&IpcRequest::SetEffect(effect));
        *needs_refresh = true;
    }

    if let Some(tex) = preview_tex {
        ui.add_space(12.0);
        ui.label(RichText::new("Live Canvas Preview").weak());
        let avail_w = ui.available_width().min(560.0);
        let size = egui::vec2(avail_w, avail_w * (200.0 / 320.0));
        ui.image((tex.id(), size));
    }
}

fn edit_palette(ui: &mut Ui, colors: &mut Vec<String>) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label("Palette:");
        let mut remove_idx = None;
        let can_remove = colors.len() > 1;
        for (i, hex) in colors.iter_mut().enumerate() {
            let rgb = Rgb::from_hex(hex).unwrap_or(Rgb::new(255, 255, 255));
            let mut arr = [rgb.r, rgb.g, rgb.b];
            if ui.color_edit_button_srgb(&mut arr).changed() {
                *hex = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                changed = true;
            }
            if can_remove && ui.small_button("x").clicked() {
                remove_idx = Some(i);
            }
        }
        if let Some(i) = remove_idx {
            colors.remove(i);
            changed = true;
        }
        if colors.len() < 6 && ui.small_button("+ Color").clicked() {
            colors.push("#ffffff".into());
            changed = true;
        }
    });
    changed
}
