use crate::client::DaemonClient;
use crate::theme::{
    self, ACCENT, BG_HOVER, BG_RAISED, BG_WELL, RADIUS_CONTROL, RADIUS_SMALL, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, Ui, Vec2};
use rrgb_core::{DaemonStateSnapshot, EffectConfig, IpcRequest, Rgb};

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    theme::page_header(
        ui,
        "Effects",
        "Native procedural lighting and global output controls",
    );
    ui.add_space(20.0);

    let avail_w = ui.available_width();

    // Full-width global lighting strip
    theme::card_frame().show(ui, |ui| {
        ui.set_min_width((avail_w - 36.0).max(240.0));
        ui.horizontal_wrapped(|ui| {
            let mut brightness_pct = (state.config.brightness * 100.0).round();
            ui.label(RichText::new("Brightness").size(13.0).color(TEXT_SECONDARY));
            if ui
                .add(egui::Slider::new(&mut brightness_pct, 0.0..=100.0).suffix("%"))
                .changed()
            {
                let _ = client.request(&IpcRequest::SetBrightness(brightness_pct / 100.0));
                *needs_refresh = true;
            }

            ui.add_space(24.0);
            let mut fps = state.config.target_fps;
            ui.label(RichText::new("Frame rate").size(13.0).color(TEXT_SECONDARY));
            if ui
                .add(egui::Slider::new(&mut fps, 10..=60).suffix(" FPS"))
                .changed()
            {
                let _ = client.request(&IpcRequest::SetTargetFps(fps));
                *needs_refresh = true;
            }
        });
    });

    ui.add_space(16.0);

    let mut effect = state.config.active_effect.clone();
    let mut changed = false;

    // Clean borderless segmented effect picker
    egui::Frame::new()
        .fill(BG_WELL)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let is_solid = matches!(effect, EffectConfig::Solid { .. });
                let is_rainbow = matches!(effect, EffectConfig::RainbowWave { .. });
                let is_gradient = matches!(effect, EffectConfig::LinearGradient { .. });
                let is_breathing = matches!(effect, EffectConfig::Breathing { .. });

                if segment_button(ui, "Solid color", is_solid).clicked() && !is_solid {
                    effect = EffectConfig::Solid {
                        color: "#e07a3d".into(),
                    };
                    changed = true;
                }
                if segment_button(ui, "Rainbow wave", is_rainbow).clicked() && !is_rainbow {
                    effect = EffectConfig::default();
                    changed = true;
                }
                if segment_button(ui, "Linear gradient", is_gradient).clicked() && !is_gradient {
                    effect = EffectConfig::LinearGradient {
                        colors: vec!["#e07a3d".into(), "#f4c95d".into()],
                        speed: 0.25,
                        angle_deg: 20.0,
                    };
                    changed = true;
                }
                if segment_button(ui, "Breathing", is_breathing).clicked() && !is_breathing {
                    effect = EffectConfig::Breathing {
                        colors: vec!["#e07a3d".into(), "#f0f0f4".into()],
                        speed: 0.35,
                    };
                    changed = true;
                }
            });
        });

    ui.add_space(16.0);

    // Full-width split view: parameters left, live canvas preview right (the bright visual moment)
    let gap = 16.0;
    let params_w = (avail_w * 0.40).clamp(280.0, 420.0);
    let preview_w = (avail_w - params_w - gap).max(260.0);

    let effect_title = match &effect {
        EffectConfig::Solid { .. } => "Solid color",
        EffectConfig::RainbowWave { .. } => "Rainbow wave",
        EffectConfig::LinearGradient { .. } => "Linear gradient",
        EffectConfig::Breathing { .. } => "Breathing",
    };

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        ui.allocate_ui_with_layout(
            Vec2::new(params_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width((params_w - 36.0).max(200.0));
                    ui.label(theme::semibold(effect_title, 15.0, TEXT_PRIMARY));
                    ui.add_space(12.0);

                    match &mut effect {
                        EffectConfig::Solid { color } => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Color").size(13.0).color(TEXT_SECONDARY));
                                let rgb = Rgb::from_hex(color).unwrap_or(Rgb::new(224, 122, 61));
                                let mut arr = [rgb.r, rgb.g, rgb.b];
                                if ui.color_edit_button_srgb(&mut arr).changed() {
                                    *color = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                                    changed = true;
                                }
                                ui.label(
                                    RichText::new(color.as_str())
                                        .monospace()
                                        .size(12.0)
                                        .color(TEXT_MUTED),
                                );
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
                                .add(egui::Slider::new(angle_deg, 0.0..=360.0).text("Angle"))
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
                            ui.add_space(8.0);
                            changed |= ui
                                .add(egui::Slider::new(speed, -2.0..=2.0).text("Speed"))
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(angle_deg, 0.0..=360.0).text("Angle"))
                                .changed();
                        }
                        EffectConfig::Breathing { colors, speed } => {
                            changed |= edit_palette(ui, colors);
                            ui.add_space(8.0);
                            changed |= ui
                                .add(egui::Slider::new(speed, 0.05..=2.0).text("Cycles/sec"))
                                .changed();
                        }
                    }
                });
            },
        );

        ui.allocate_ui_with_layout(
            Vec2::new(preview_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width((preview_w - 36.0).max(200.0));
                    ui.label(theme::semibold("Live output", 15.0, TEXT_PRIMARY));
                    ui.add_space(12.0);
                    if let Some(tex) = preview_tex {
                        let w = (preview_w - 36.0).max(200.0);
                        let h = w * (200.0 / 320.0);
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                });
            },
        );
    });

    if changed {
        let _ = client.request(&IpcRequest::SetEffect(effect));
        *needs_refresh = true;
    }
}

fn segment_button(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
    let font = if active {
        FontId::new(13.0, theme::semibold_family())
    } else {
        FontId::proportional(13.0)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_PRIMARY);
    let pad_x = if active { 14.0 } else { 12.0 };
    let dot_space = if active { 12.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + pad_x * 2.0 + dot_space, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let fill = if active {
        BG_RAISED
    } else if resp.hovered() {
        BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), fill);
    }

    let text_x = if active {
        ui.painter()
            .circle_filled(Pos2::new(rect.left() + 12.0, rect.center().y), 3.0, ACCENT);
        rect.left() + 22.0
    } else {
        rect.left() + pad_x
    };
    let col = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
    ui.painter().text(
        Pos2::new(text_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        col,
    );

    resp
}

fn edit_palette(ui: &mut Ui, colors: &mut Vec<String>) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Palette").size(13.0).color(TEXT_SECONDARY));
        let mut remove_idx = None;
        let can_remove = colors.len() > 1;
        for (i, hex) in colors.iter_mut().enumerate() {
            let rgb = Rgb::from_hex(hex).unwrap_or(Rgb::new(255, 255, 255));
            let mut arr = [rgb.r, rgb.g, rgb.b];
            if ui.color_edit_button_srgb(&mut arr).changed() {
                *hex = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                changed = true;
            }
            if can_remove && ui.small_button("×").clicked() {
                remove_idx = Some(i);
            }
        }
        if let Some(i) = remove_idx {
            colors.remove(i);
            changed = true;
        }
        if colors.len() < 6 && ui.small_button("Add").clicked() {
            colors.push("#ffffff".into());
            changed = true;
        }
    });
    changed
}
