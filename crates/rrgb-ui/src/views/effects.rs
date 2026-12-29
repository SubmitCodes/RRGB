use crate::client::DaemonClient;
use crate::theme::{
    self, ACCENT_BORDER, ACCENT_FILL, BG_CONTROL, BG_GROUND, BG_SHELL, BG_SURFACE, BG_WELL,
    BORDER_STRONG, BORDER_SUBTLE, RADIUS_CONTROL, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};
use rrgb_core::{DaemonStateSnapshot, EffectConfig, IpcRequest, Rgb};

const PRESET_SWATCHES: [(&str, [u8; 3]); 8] = [
    ("White", [255, 255, 255]),
    ("Warm", [255, 198, 138]),
    ("Cobalt", [79, 140, 255]),
    ("Cyan", [34, 211, 238]),
    ("Emerald", [52, 211, 153]),
    ("Amber", [245, 158, 11]),
    ("Coral", [248, 113, 113]),
    ("Violet", [167, 139, 250]),
];

pub fn show(
    ui: &mut Ui,
    state: &mut DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    // Compact 40px top toolbar with inline global brightness & FPS controls
    theme::view_toolbar(ui, "Effects", |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(340.0, 26.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new("Brightness").size(12.0).color(TEXT_MUTED));
                let mut brightness_pct = (state.config.brightness * 100.0).round();
                ui.spacing_mut().slider_width = 105.0;
                if ui
                    .add(
                        egui::Slider::new(&mut brightness_pct, 0.0..=100.0)
                            .suffix("%")
                            .fixed_decimals(0),
                    )
                    .changed()
                {
                    state.config.brightness = brightness_pct / 100.0;
                    client.send(IpcRequest::SetBrightness(state.config.brightness));
                    *mutated = true;
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Rate").size(12.0).color(TEXT_MUTED));
                let mut fps = state.config.target_fps;
                if ui
                    .add(egui::DragValue::new(&mut fps).range(10..=60).suffix(" FPS"))
                    .on_hover_text("Hardware lighting output frame rate")
                    .changed()
                {
                    state.config.target_fps = fps;
                    client.send(IpcRequest::SetTargetFps(fps));
                    *mutated = true;
                }
            },
        );
    });

    let avail = ui.available_size();
    let picker_w = (avail.x * 0.28).clamp(210.0, 260.0);
    let right_w = (avail.x - picker_w - 1.0).max(280.0);
    let pane_h = avail.y.max(200.0);

    let mut effect = state.config.active_effect.clone();
    let mut changed = false;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // LEFT PANE: Visual Effect Picker List
        ui.allocate_ui_with_layout(
            Vec2::new(picker_w, pane_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::Frame::new()
                    .fill(BG_SHELL)
                    .inner_margin(Margin::symmetric(10, 12))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(picker_w - 20.0, pane_h - 24.0));
                        ui.horizontal(|ui| {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Built-in effects").size(11.5).color(TEXT_MUTED));
                        });
                        ui.add_space(8.0);

                        let is_solid = matches!(effect, EffectConfig::Solid { .. });
                        let is_rainbow = matches!(effect, EffectConfig::RainbowWave { .. });
                        let is_gradient = matches!(effect, EffectConfig::LinearGradient { .. });
                        let is_breathing = matches!(effect, EffectConfig::Breathing { .. });

                        let solid_preview = match &effect {
                            EffectConfig::Solid { color } => {
                                let c = Rgb::from_hex(color).unwrap_or(Rgb::new(255, 255, 255));
                                vec![c; 8]
                            }
                            _ => vec![Rgb::new(238, 242, 247); 8],
                        };
                        if effect_tile(
                            ui,
                            "Solid color",
                            "Static uniform tone",
                            &solid_preview,
                            is_solid,
                        )
                        .clicked()
                            && !is_solid
                        {
                            effect = EffectConfig::Solid {
                                color: "#4f8cff".into(),
                            };
                            changed = true;
                        }
                        ui.add_space(6.0);

                        let rainbow_preview = vec![
                            Rgb::new(248, 92, 92),
                            Rgb::new(245, 158, 11),
                            Rgb::new(234, 210, 64),
                            Rgb::new(52, 211, 153),
                            Rgb::new(34, 211, 238),
                            Rgb::new(79, 140, 255),
                            Rgb::new(167, 139, 250),
                            Rgb::new(244, 114, 182),
                        ];
                        if effect_tile(
                            ui,
                            "Rainbow wave",
                            "Directional full spectrum",
                            &rainbow_preview,
                            is_rainbow,
                        )
                        .clicked()
                            && !is_rainbow
                        {
                            effect = EffectConfig::default();
                            changed = true;
                        }
                        ui.add_space(6.0);

                        let grad_preview = vec![
                            Rgb::new(79, 140, 255),
                            Rgb::new(66, 162, 248),
                            Rgb::new(50, 185, 242),
                            Rgb::new(34, 211, 238),
                            Rgb::new(43, 211, 195),
                            Rgb::new(52, 211, 153),
                        ];
                        if effect_tile(
                            ui,
                            "Linear gradient",
                            "Scrolling multi-stop blend",
                            &grad_preview,
                            is_gradient,
                        )
                        .clicked()
                            && !is_gradient
                        {
                            effect = EffectConfig::LinearGradient {
                                colors: vec!["#4f8cff".into(), "#22d3ee".into(), "#34d399".into()],
                                speed: 0.25,
                                angle_deg: 20.0,
                            };
                            changed = true;
                        }
                        ui.add_space(6.0);

                        let breath_preview = vec![
                            Rgb::new(24, 38, 66),
                            Rgb::new(48, 86, 155),
                            Rgb::new(79, 140, 255),
                            Rgb::new(138, 178, 255),
                            Rgb::new(79, 140, 255),
                            Rgb::new(48, 86, 155),
                            Rgb::new(24, 38, 66),
                        ];
                        if effect_tile(
                            ui,
                            "Breathing",
                            "Smooth rhythmic pulse",
                            &breath_preview,
                            is_breathing,
                        )
                        .clicked()
                            && !is_breathing
                        {
                            effect = EffectConfig::Breathing {
                                colors: vec!["#4f8cff".into(), "#a78bfa".into()],
                                speed: 0.35,
                            };
                            changed = true;
                        }
                    });
            },
        );

        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, pane_h), Sense::hover());
        ui.painter().line_segment(
            [sep_rect.center_top(), sep_rect.center_bottom()],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // RIGHT PANE: Live Preview Canvas + Parameters
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, pane_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::Frame::new()
                    .fill(BG_GROUND)
                    .inner_margin(Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(right_w - 40.0, pane_h - 32.0));
                        egui::ScrollArea::vertical()
                            .id_salt("effects_right_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // Live preview card (capped cleanly so params always fit below without needing window resize!)
                                let content_w = (right_w - 44.0).max(220.0);
                                let preview_h = (pane_h * 0.40).clamp(130.0, 240.0);
                                let preview_w = (preview_h * (320.0 / 200.0)).min(content_w);

                                theme::panel_frame().show(ui, |ui| {
                                    ui.set_min_width((content_w - 28.0).max(180.0));
                                    ui.horizontal(|ui| {
                                        ui.label(theme::semibold("Live output", 13.0, TEXT_PRIMARY));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let eff_name = match &effect {
                                                    EffectConfig::Solid { .. } => "Solid",
                                                    EffectConfig::RainbowWave { .. } => "Rainbow wave",
                                                    EffectConfig::LinearGradient { .. } => "Linear gradient",
                                                    EffectConfig::Breathing { .. } => "Breathing",
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{eff_name} · {:.0}%",
                                                        state.config.brightness * 100.0
                                                    ))
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(10.0);
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(preview_w.min(ui.available_width()), preview_h),
                                        Sense::hover(),
                                    );
                                    if let Some(tex) = preview_tex {
                                        ui.painter().image(
                                            tex.id(),
                                            rect,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::ZERO,
                                            BG_WELL,
                                        );
                                    }
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::ZERO,
                                        Stroke::new(1.0_f32, BORDER_STRONG),
                                        StrokeKind::Inside,
                                    );
                                });

                                ui.add_space(14.0);

                                // Parameters panel
                                theme::panel_frame().show(ui, |ui| {
                                    ui.set_min_width((content_w - 28.0).max(180.0));
                                    ui.label(theme::semibold("Parameters", 13.0, TEXT_PRIMARY));
                                    ui.add_space(10.0);
                                    ui.spacing_mut().slider_width =
                                        (ui.available_width() - 150.0).clamp(110.0, 280.0);

                                    match &mut effect {
                                        EffectConfig::Solid { color } => {
                                            let rgb = Rgb::from_hex(color)
                                                .unwrap_or(Rgb::new(79, 140, 255));
                                            let mut arr = [rgb.r, rgb.g, rgb.b];
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                ui.label(
                                                    RichText::new("Color")
                                                        .size(12.5)
                                                        .color(TEXT_SECONDARY),
                                                );
                                                if ui.color_edit_button_srgb(&mut arr).changed() {
                                                    *color =
                                                        Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                                                    changed = true;
                                                }
                                                ui.label(
                                                    RichText::new(color.as_str())
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(TEXT_MUTED),
                                                );
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                for (name, sw) in PRESET_SWATCHES {
                                                    let (sr, sresp) = ui.allocate_exact_size(
                                                        Vec2::splat(22.0),
                                                        Sense::click(),
                                                    );
                                                    let is_cur = arr == sw;
                                                    ui.painter().rect(
                                                        sr,
                                                        CornerRadius::same(4),
                                                        Color32::from_rgb(sw[0], sw[1], sw[2]),
                                                        if is_cur {
                                                            Stroke::new(2.0_f32, Color32::WHITE)
                                                        } else {
                                                            Stroke::new(1.0_f32, BORDER_STRONG)
                                                        },
                                                        StrokeKind::Inside,
                                                    );
                                                    if sresp.on_hover_text(name).clicked() {
                                                        *color =
                                                            Rgb::new(sw[0], sw[1], sw[2]).to_hex();
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        }
                                        EffectConfig::RainbowWave {
                                            speed,
                                            scale,
                                            angle_deg,
                                            saturation,
                                        } => {
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(speed, -2.0..=2.0)
                                                        .text("Speed"),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(scale, 0.2..=4.0)
                                                        .text("Scale"),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(angle_deg, 0.0..=360.0)
                                                        .suffix("°")
                                                        .text("Angle"),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(saturation, 0.0..=1.0)
                                                        .text("Saturation"),
                                                )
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
                                                .add(
                                                    egui::Slider::new(speed, -2.0..=2.0)
                                                        .text("Speed"),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(angle_deg, 0.0..=360.0)
                                                        .suffix("°")
                                                        .text("Angle"),
                                                )
                                                .changed();
                                        }
                                        EffectConfig::Breathing { colors, speed } => {
                                            changed |= edit_palette(ui, colors);
                                            ui.add_space(8.0);
                                            changed |= ui
                                                .add(
                                                    egui::Slider::new(speed, 0.05..=2.0)
                                                        .text("Cycles/sec"),
                                                )
                                                .changed();
                                        }
                                    }
                                });
                            });
                    });
            },
        );
    });

    if changed {
        state.config.active_effect = effect.clone();
        client.send(IpcRequest::SetEffect(effect));
        *mutated = true;
    }
}

fn effect_tile(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    preview_colors: &[Rgb],
    active: bool,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::click());

    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            ACCENT_FILL,
            Stroke::new(1.0_f32, ACCENT_BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_SURFACE);
    }

    let font = if active {
        FontId::new(12.5, theme::semibold_family())
    } else {
        FontId::proportional(12.5)
    };
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.top() + 16.0),
        egui::Align2::LEFT_CENTER,
        title,
        font,
        TEXT_PRIMARY,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.top() + 32.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(11.0),
        TEXT_MUTED,
    );

    let rib_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.bottom() - 8.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 4.5),
    );
    theme::paint_led_ribbon(ui.painter(), rib_rect, preview_colors);

    resp
}

fn edit_palette(ui: &mut Ui, colors: &mut Vec<String>) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Palette").size(12.5).color(TEXT_SECONDARY));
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
        if colors.len() < 6 {
            if ui
                .add(
                    egui::Button::new(RichText::new("+ Stop").size(11.5).color(TEXT_PRIMARY))
                        .fill(BG_CONTROL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(RADIUS_SMALL))
                        .min_size(Vec2::new(0.0, 22.0)),
                )
                .clicked()
            {
                colors.push("#ffffff".into());
                changed = true;
            }
        }
    });
    changed
}
