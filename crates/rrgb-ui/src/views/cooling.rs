use crate::client::DaemonClient;
use egui::{Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use rrgb_core::{
    CurvePoint, CurveType, DaemonStateSnapshot, FanChannelSnapshot, FanControlMode, FanCurveConfig,
    FanSettings, IpcRequest, Rgb, SensorAggregation, SensorKind, SparklineStyle,
};
use std::collections::HashSet;

#[derive(Default)]
pub struct CoolingViewState {
    pub expanded_fans: HashSet<String>,
    pub new_profile_open: bool,
    pub new_profile_name: String,
    pub curve_modal: Option<CurveModalState>,
    pub appearance_modal: Option<AppearanceModalState>,
}

pub struct CurveModalState {
    pub fan_id: String,
    pub fan_label: String,
    pub selected_preset_id: String,
    pub fixed_mode: bool,
    pub fixed_duty: f32,
    pub curve: FanCurveConfig,
    pub dragging_point: Option<usize>,
    pub custom_name: String,
    pub creating_custom: bool,
}

pub struct AppearanceModalState {
    pub fan_id: String,
    pub display_name: String,
    pub accent_hex: String,
    pub sparkline_style: SparklineStyle,
    pub apply_color_to_all: bool,
}

pub fn show(
    ctx: &egui::Context,
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let cooling = &state.cooling;

    // Top bar: Cooling Profile selector + New Profile + Hardware status
    ui.horizontal(|ui| {
        let active_name = cooling
            .profiles
            .iter()
            .find(|p| p.id == cooling.active_profile_id)
            .map(|p| p.name.as_str())
            .unwrap_or("Default");

        egui::ComboBox::from_id_salt("cooling_profile_combo")
            .selected_text(active_name)
            .width(150.0)
            .show_ui(ui, |ui| {
                for prof in &cooling.profiles {
                    if ui
                        .selectable_label(prof.id == cooling.active_profile_id, &prof.name)
                        .clicked()
                    {
                        let _ = client.request(&IpcRequest::SetActiveCoolingProfile(prof.id.clone()));
                        *needs_refresh = true;
                    }
                }
            });

        if ui.button("+ New Profile").clicked() {
            view.new_profile_open = !view.new_profile_open;
        }

        if view.new_profile_open {
            ui.add(
                egui::TextEdit::singleline(&mut view.new_profile_name)
                    .hint_text("Profile name")
                    .desired_width(120.0),
            );
            if ui.button("Create").clicked() && !view.new_profile_name.trim().is_empty() {
                let _ = client.request(&IpcRequest::CreateCoolingProfile(
                    view.new_profile_name.trim().to_string(),
                ));
                view.new_profile_name.clear();
                view.new_profile_open = false;
                *needs_refresh = true;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let pio_col = if cooling.pawnio_available {
                Color32::from_rgb(80, 200, 120)
            } else {
                Color32::from_gray(145)
            };
            ui.colored_label(
                pio_col,
                if cooling.pawnio_available {
                    "MB SuperIO: PawnIO"
                } else {
                    "MB SuperIO: Optional"
                },
            );
            ui.separator();
            let nv_col = if cooling.nvapi_available {
                Color32::from_rgb(80, 200, 120)
            } else {
                Color32::from_gray(145)
            };
            ui.colored_label(
                nv_col,
                if cooling.nvapi_available {
                    "NVAPI: Active"
                } else {
                    "NVAPI: Off"
                },
            );
        });
    });

    ui.add_space(10.0);

    if cooling.fans.is_empty() {
        ui.group(|ui| {
            ui.label("No fans detected yet.");
            ui.label(
                RichText::new(
                    "Detected automatically: NVIDIA GPUs (NVAPI), Corsair Commander Core / XT, NZXT RGB & Fan Hubs.",
                )
                .weak(),
            );
        });
        return;
    }

    // Responsive multi-column Fan Card Grid (matches SignalRGB's card layout)
    let avail_w = ui.available_width();
    let cols = if avail_w >= 1120.0 {
        4
    } else if avail_w >= 780.0 {
        3
    } else {
        2
    };
    let card_gap = 10.0;
    let card_w = ((avail_w - card_gap * (cols as f32 - 1.0)) / cols as f32).max(220.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        for row in cooling.fans.chunks(cols) {
            ui.horizontal_top(|ui| {
                for fan in row {
                    draw_fan_card(ui, fan, card_w, state, view, client, needs_refresh);
                    ui.add_space(card_gap);
                }
            });
            ui.add_space(card_gap);
        }
    });

    // Fan Curve Modal Window
    draw_curve_modal(ctx, state, view, client, needs_refresh);

    // Fan Appearance / Rename Modal Window
    draw_appearance_modal(ctx, view, client, needs_refresh);
}

#[allow(clippy::too_many_arguments)]
fn draw_fan_card(
    ui: &mut Ui,
    fan: &FanChannelSnapshot,
    width: f32,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let accent_rgb = Rgb::from_hex(&fan.settings.accent_color).unwrap_or(Rgb::new(0, 155, 222));
    let accent = Color32::from_rgb(accent_rgb.r, accent_rgb.g, accent_rgb.b);
    let expanded = view.expanded_fans.contains(&fan.id);

    let preset_label = match &fan.mode {
        FanControlMode::Auto => "Auto".to_string(),
        FanControlMode::Fixed { duty_pct } => format!("Fixed ({duty_pct:.0}%)"),
        FanControlMode::Curve { curve_id } => state
            .config
            .fan_curves
            .iter()
            .find(|c| &c.id == curve_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| curve_id.clone()),
    };

    let frame = egui::Frame::group(ui.style())
        .fill(Color32::from_rgb(17, 21, 30))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 62)))
        .corner_radius(8.0)
        .inner_margin(12.0);

    frame.show(ui, |ui| {
        ui.set_width(width - 26.0);

        // Card header: Display Name + action buttons
        ui.horizontal(|ui| {
            ui.label(RichText::new(fan.label()).strong().size(15.0).color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let arrow = if expanded { "^" } else { "v" };
                if ui.small_button(arrow).on_hover_text("Expand advanced settings").clicked() {
                    if expanded {
                        view.expanded_fans.remove(&fan.id);
                    } else {
                        view.expanded_fans.insert(fan.id.clone());
                    }
                }
                if ui.small_button("Style").on_hover_text("Rename & customize appearance").clicked() {
                    view.appearance_modal = Some(AppearanceModalState {
                        fan_id: fan.id.clone(),
                        display_name: fan.label().to_string(),
                        accent_hex: fan.settings.accent_color.clone(),
                        sparkline_style: fan.settings.sparkline_style,
                        apply_color_to_all: false,
                    });
                }
                if fan.controllable {
                    if ui
                        .small_button("Cal")
                        .on_hover_text("Calibrate start & stall speeds")
                        .clicked()
                    {
                        let _ = client.request(&IpcRequest::CalibrateFan(fan.id.clone()));
                        *needs_refresh = true;
                    }
                    if ui.small_button("Curve").on_hover_text("Edit fan curve").clicked() {
                        let (preset_id, fixed_mode, fixed_duty, curve) = match &fan.mode {
                            FanControlMode::Curve { curve_id } => {
                                let c = state
                                    .config
                                    .fan_curves
                                    .iter()
                                    .find(|c| &c.id == curve_id)
                                    .cloned()
                                    .unwrap_or_else(FanCurveConfig::default_balanced);
                                (c.id.clone(), false, 50.0, c)
                            }
                            FanControlMode::Fixed { duty_pct } => (
                                "__fixed__".into(),
                                true,
                                *duty_pct,
                                FanCurveConfig::default_balanced(),
                            ),
                            FanControlMode::Auto => {
                                let c = state
                                    .config
                                    .fan_curves
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(FanCurveConfig::default_balanced);
                                (c.id.clone(), false, 50.0, c)
                            }
                        };
                        view.curve_modal = Some(CurveModalState {
                            fan_id: fan.id.clone(),
                            fan_label: fan.label().to_string(),
                            selected_preset_id: preset_id,
                            fixed_mode,
                            fixed_duty,
                            curve,
                            dragging_point: None,
                            custom_name: String::new(),
                            creating_custom: false,
                        });
                    }
                }
            });
        });

        let sensor_short = fan
            .active_sensor_name
            .as_deref()
            .unwrap_or("Auto Sensor");
        ui.label(
            RichText::new(format!("{}  |  {}  |  {}", fan.source, preset_label, sensor_short))
                .weak()
                .small(),
        );
        ui.add_space(6.0);

        // Big RPM readout + circular duty/temp ring gauge
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let rpm_txt = fan
                        .rpm
                        .map(|r| r.to_string())
                        .unwrap_or_else(|| "--".into());
                    ui.label(
                        RichText::new(rpm_txt)
                            .strong()
                            .size(26.0)
                            .color(Color32::WHITE),
                    );
                    ui.label(RichText::new("RPM").weak().small());
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let duty = fan.current_duty_pct.or(fan.target_duty_pct).unwrap_or(0.0);
                draw_ring_gauge(ui, duty, fan.active_sensor_temp, accent);
            });
        });

        ui.add_space(6.0);

        // Live RPM sparkline or calibration status
        if fan.calibrating {
            ui.group(|ui| {
                ui.label(
                    RichText::new(
                        fan.calibration_stage
                            .as_deref()
                            .unwrap_or("Calibrating fan..."),
                    )
                    .color(accent)
                    .small(),
                );
            });
        } else {
            draw_rpm_sparkline(ui, &fan.rpm_history, accent, fan.settings.sparkline_style);
        }

        // Expandable advanced controls drawer
        if expanded {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            if let FanControlMode::Curve { curve_id } = &fan.mode {
                if let Some(curve) = state.config.fan_curves.iter().find(|c| &c.id == curve_id) {
                    draw_mini_curve_preview(ui, curve, fan.active_sensor_temp, accent);
                    ui.add_space(6.0);
                }
            }

            let mut settings = fan.settings.clone();
            let mut changed = false;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("START SPEED").weak().small());
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.start_speed_pct)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .changed();
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("STALL SPEED").weak().small());
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.stall_speed_pct)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .changed();
                });
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("SPEED OFFSET").weak().small());
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.speed_offset_pct)
                                .range(-25.0..=25.0)
                                .suffix("%"),
                        )
                        .changed();
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("TEMP OFFSET").weak().small());
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.temp_offset_c)
                                .range(-15.0..=15.0)
                                .suffix(" C"),
                        )
                        .changed();
                });
            });

            ui.add_space(6.0);
            changed |= ui
                .checkbox(&mut settings.manual_enabled, "Enable Manual Control")
                .changed();

            if changed {
                let _ = client.request(&IpcRequest::UpdateFanSettings {
                    fan_id: fan.id.clone(),
                    settings,
                });
                *needs_refresh = true;
            }
        }
    });
}

fn draw_ring_gauge(ui: &mut Ui, duty_pct: f32, temp_c: Option<f32>, accent: Color32) {
    let size = Vec2::splat(48.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = 20.0;

    // Background track
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(3.5_f32, Color32::from_rgb(38, 46, 62)),
    );

    // Duty arc
    let frac = (duty_pct / 100.0).clamp(0.0, 1.0);
    let segs = 28;
    let active_segs = ((segs as f32) * frac).round() as usize;
    if active_segs >= 1 {
        let mut pts = Vec::with_capacity(active_segs + 1);
        for i in 0..=active_segs {
            let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * std::f32::consts::TAU;
            pts.push(Pos2::new(
                center.x + radius * a.cos(),
                center.y + radius * a.sin(),
            ));
        }
        painter.add(Shape::line(pts, Stroke::new(3.5_f32, accent)));
    }

    let top_text = temp_c
        .map(|t| format!("{t:.0}°"))
        .unwrap_or_else(|| "--".into());
    painter.text(
        Pos2::new(center.x, center.y - 5.0),
        egui::Align2::CENTER_CENTER,
        top_text,
        egui::FontId::proportional(11.0),
        Color32::WHITE,
    );
    painter.text(
        Pos2::new(center.x, center.y + 7.0),
        egui::Align2::CENTER_CENTER,
        format!("{duty_pct:.0}%"),
        egui::FontId::proportional(9.5),
        Color32::from_gray(170),
    );
}

fn draw_rpm_sparkline(ui: &mut Ui, history: &[u32], accent: Color32, style: SparklineStyle) {
    let size = Vec2::new(ui.available_width().max(120.0), 46.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 4.0, Color32::from_rgb(13, 16, 23));

    if history.len() < 2 {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Waiting for data...",
            egui::FontId::proportional(10.5),
            Color32::from_gray(110),
        );
        return;
    }

    let max_rpm = (*history.iter().max().unwrap_or(&1500)).max(1500) as f32;
    let n = history.len();

    match style {
        SparklineStyle::Bar => {
            let bw = (rect.width() / n as f32).max(2.0);
            for (i, &rpm) in history.iter().enumerate() {
                let h = (rpm as f32 / max_rpm) * (rect.height() - 6.0);
                let x = rect.left() + i as f32 * bw;
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - h - 2.0),
                    Pos2::new((x + bw - 1.0).max(x + 1.0), rect.bottom() - 2.0),
                );
                painter.rect_filled(bar, 1.0, accent);
            }
        }
        SparklineStyle::Line | SparklineStyle::Area => {
            let mut pts = Vec::with_capacity(n);
            for (i, &rpm) in history.iter().enumerate() {
                let x = rect.left() + (i as f32 / (n - 1) as f32) * rect.width();
                let y = rect.bottom() - 3.0 - (rpm as f32 / max_rpm) * (rect.height() - 8.0);
                pts.push(Pos2::new(x, y));
            }
            if style == SparklineStyle::Area {
                let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45);
                for win in pts.windows(2) {
                    let poly = vec![
                        win[0],
                        win[1],
                        Pos2::new(win[1].x, rect.bottom() - 2.0),
                        Pos2::new(win[0].x, rect.bottom() - 2.0),
                    ];
                    painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
                }
            }
            painter.add(Shape::line(pts, Stroke::new(1.8_f32, accent)));
        }
    }
}

fn draw_mini_curve_preview(
    ui: &mut Ui,
    curve: &FanCurveConfig,
    live_temp: Option<f32>,
    accent: Color32,
) {
    let size = Vec2::new(ui.available_width().max(120.0), 54.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(13, 16, 23));

    let to_pt = |t: f32, d: f32| {
        let x = rect.left() + (t / 95.0).clamp(0.0, 1.0) * rect.width();
        let y = rect.bottom() - 3.0 - (d / 100.0).clamp(0.0, 1.0) * (rect.height() - 6.0);
        Pos2::new(x, y)
    };

    let mut pts = Vec::with_capacity(48);
    for step in 0..=47 {
        let t = (step as f32 / 47.0) * 95.0;
        pts.push(to_pt(t, curve.sample_duty(t)));
    }
    painter.add(Shape::line(pts, Stroke::new(1.6_f32, accent)));

    if let Some(t) = live_temp {
        let d = curve.sample_duty(t);
        let p = to_pt(t, d);
        painter.circle_filled(p, 3.5, Color32::WHITE);
    }
}

fn draw_curve_modal(
    ctx: &egui::Context,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let Some(modal) = &mut view.curve_modal else {
        return;
    };

    let mut close_modal = false;
    let mut apply_one = false;
    let mut apply_all = false;

    egui::Window::new(format!("Fan Curve — {}", modal.fan_label))
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 440.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let temp_sensors: Vec<_> = state
                .cooling
                .sensors
                .iter()
                .filter(|s| s.kind == SensorKind::Temperature)
                .collect();

            // Top row: Temperature Sensor | Preset | Curve Type
            ui.horizontal(|ui| {
                // Temperature sensor dropdown
                ui.vertical(|ui| {
                    ui.label(RichText::new("TEMPERATURE SENSOR").weak().small());
                    let current_sensor_label = if modal.curve.sensor_ids.is_empty() {
                        "Max of All Sensors".to_string()
                    } else if modal.curve.sensor_ids.len() == 1 {
                        temp_sensors
                            .iter()
                            .find(|s| s.id == modal.curve.sensor_ids[0])
                            .map(|s| format!("{} ({:.0} C)", s.name, s.value))
                            .unwrap_or_else(|| modal.curve.sensor_ids[0].clone())
                    } else {
                        format!("{} mixed sensors", modal.curve.sensor_ids.len())
                    };
                    egui::ComboBox::from_id_salt("modal_sensor_combo")
                        .selected_text(current_sensor_label)
                        .width(190.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(modal.curve.sensor_ids.is_empty(), "Max of All Sensors")
                                .clicked()
                            {
                                modal.curve.sensor_ids.clear();
                                modal.curve.aggregation = SensorAggregation::Max;
                            }
                            for s in &temp_sensors {
                                let selected = modal.curve.sensor_ids.len() == 1
                                    && modal.curve.sensor_ids[0] == s.id;
                                if ui
                                    .selectable_label(selected, format!("{} ({:.0} C)", s.name, s.value))
                                    .clicked()
                                {
                                    modal.curve.sensor_ids = vec![s.id.clone()];
                                }
                            }
                        });
                });

                ui.add_space(10.0);

                // Preset dropdown
                ui.vertical(|ui| {
                    ui.label(RichText::new("PRESET").weak().small());
                    let preset_text = if modal.fixed_mode {
                        "Fixed".to_string()
                    } else {
                        modal.curve.name.clone()
                    };
                    egui::ComboBox::from_id_salt("modal_preset_combo")
                        .selected_text(preset_text)
                        .width(145.0)
                        .show_ui(ui, |ui| {
                            for c in &state.config.fan_curves {
                                if ui
                                    .selectable_label(
                                        !modal.fixed_mode && modal.selected_preset_id == c.id,
                                        &c.name,
                                    )
                                    .clicked()
                                {
                                    modal.fixed_mode = false;
                                    modal.selected_preset_id = c.id.clone();
                                    modal.curve = c.clone();
                                }
                            }
                            if ui.selectable_label(modal.fixed_mode, "Fixed").clicked() {
                                modal.fixed_mode = true;
                                modal.selected_preset_id = "__fixed__".into();
                            }
                            if ui.selectable_label(false, "+ Create Custom").clicked() {
                                modal.creating_custom = true;
                            }
                        });
                });

                ui.add_space(10.0);

                // Curve Type segmented control: Smooth | Linear | Stepped
                if !modal.fixed_mode {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("CURVE TYPE").weak().small());
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut modal.curve.curve_type,
                                CurveType::Smooth,
                                "Smooth",
                            );
                            ui.selectable_value(
                                &mut modal.curve.curve_type,
                                CurveType::Linear,
                                "Linear",
                            );
                            ui.selectable_value(
                                &mut modal.curve.curve_type,
                                CurveType::Stepped,
                                "Stepped",
                            );
                        });
                    });
                }
            });

            if modal.creating_custom {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.custom_name)
                            .hint_text("Custom preset name")
                            .desired_width(160.0),
                    );
                    if ui.button("Save New Preset").clicked()
                        && !modal.custom_name.trim().is_empty()
                    {
                        let name = modal.custom_name.trim().to_string();
                        let id = name.to_ascii_lowercase().replace(' ', "_");
                        modal.curve.id = id.clone();
                        modal.curve.name = name;
                        modal.selected_preset_id = id;
                        modal.fixed_mode = false;
                        modal.creating_custom = false;
                        modal.custom_name.clear();
                    }
                });
            }

            ui.add_space(10.0);

            if modal.fixed_mode {
                ui.group(|ui| {
                    ui.add(
                        egui::Slider::new(&mut modal.fixed_duty, 0.0..=100.0)
                            .suffix("%")
                            .text("Fixed Fan Duty"),
                    );
                });
            } else {
                // Interactive large curve graph (0..90 C x 0..100%)
                let graph_size = Vec2::new(ui.available_width().max(320.0), 230.0);
                let (rect, resp) = ui.allocate_exact_size(graph_size, Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                painter.rect_filled(rect, 6.0, Color32::from_rgb(13, 17, 25));
                painter.rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(42, 52, 70)),
                    StrokeKind::Inside,
                );

                let to_screen = |t: f32, d: f32| {
                    let x = rect.left() + (t.clamp(0.0, 90.0) / 90.0) * rect.width();
                    let y = rect.bottom() - (d.clamp(0.0, 100.0) / 100.0) * rect.height();
                    Pos2::new(x, y)
                };
                let from_screen = |p: Pos2| {
                    let t = (((p.x - rect.left()) / rect.width()) * 90.0).clamp(0.0, 90.0);
                    let d = (((rect.bottom() - p.y) / rect.height()) * 100.0).clamp(0.0, 100.0);
                    (t.round(), d.round())
                };

                // Grid lines + labels
                for pct in (25..=75).step_by(25) {
                    let y = to_screen(0.0, pct as f32).y;
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 135, 160, 35)),
                    );
                    painter.text(
                        Pos2::new(rect.left() + 4.0, y - 2.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{pct}%"),
                        egui::FontId::proportional(10.0),
                        Color32::from_gray(120),
                    );
                }
                for deg in (20..=80).step_by(20) {
                    let x = to_screen(deg as f32, 0.0).x;
                    painter.line_segment(
                        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 135, 160, 35)),
                    );
                    painter.text(
                        Pos2::new(x + 3.0, rect.bottom() - 3.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{deg}°C"),
                        egui::FontId::proportional(10.0),
                        Color32::from_gray(120),
                    );
                }

                modal
                    .curve
                    .points
                    .sort_by(|a, b| a.temp_c.total_cmp(&b.temp_c));

                if resp.drag_started() {
                    if let Some(ptr) = resp.interact_pointer_pos() {
                        modal.dragging_point = modal.curve.points.iter().enumerate().find_map(|(i, pt)| {
                            (to_screen(pt.temp_c, pt.duty_pct).distance(ptr) <= 13.0).then_some(i)
                        });
                    }
                }
                if resp.dragged() {
                    if let (Some(idx), Some(ptr)) = (modal.dragging_point, resp.interact_pointer_pos()) {
                        if let Some(pt) = modal.curve.points.get_mut(idx) {
                            let (t, d) = from_screen(ptr);
                            pt.temp_c = t;
                            pt.duty_pct = d;
                        }
                    }
                }
                if resp.drag_stopped() {
                    modal.dragging_point = None;
                }

                // Sampled smooth/linear/stepped curve + subtle area fill
                let accent = Color32::from_rgb(56, 152, 236);
                let fill = Color32::from_rgba_unmultiplied(56, 152, 236, 40);
                let mut curve_pts = Vec::with_capacity(91);
                for deg in 0..=90 {
                    let t = deg as f32;
                    curve_pts.push(to_screen(t, modal.curve.sample_duty(t)));
                }
                for win in curve_pts.windows(2) {
                    let quad = vec![
                        win[0],
                        win[1],
                        Pos2::new(win[1].x, rect.bottom()),
                        Pos2::new(win[0].x, rect.bottom()),
                    ];
                    painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
                }
                painter.add(Shape::line(curve_pts, Stroke::new(2.2_f32, accent)));

                // Draggable control points
                for (i, pt) in modal.curve.points.iter().enumerate() {
                    let p = to_screen(pt.temp_c, pt.duty_pct);
                    let active = modal.dragging_point == Some(i);
                    painter.circle_filled(p, if active { 6.5 } else { 5.0 }, accent);
                    painter.circle_stroke(p, if active { 6.5 } else { 5.0 }, Stroke::new(1.5_f32, Color32::WHITE));
                }

                // Live current temp indicator dot + pill tooltip
                let live_t = if modal.curve.sensor_ids.is_empty() {
                    temp_sensors.iter().map(|s| s.value).reduce(f32::max)
                } else {
                    temp_sensors
                        .iter()
                        .filter(|s| modal.curve.sensor_ids.contains(&s.id))
                        .map(|s| s.value)
                        .reduce(f32::max)
                };
                if let Some(t) = live_t {
                    let d = modal.curve.sample_duty(t);
                    let p = to_screen(t, d);
                    painter.circle_filled(p, 5.5, Color32::WHITE);
                    let pill_pos = Pos2::new(
                        p.x.clamp(rect.left() + 45.0, rect.right() - 45.0),
                        (p.y - 22.0).max(rect.top() + 14.0),
                    );
                    let pill_rect = Rect::from_center_size(pill_pos, Vec2::new(78.0, 20.0));
                    painter.rect_filled(pill_rect, 4.0, Color32::from_rgb(24, 34, 52));
                    painter.rect_stroke(
                        pill_rect,
                        4.0,
                        Stroke::new(1.0_f32, accent),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        pill_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{t:.0}°C · {d:.0}%"),
                        egui::FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.small_button("+ Add Point").clicked() && modal.curve.points.len() < 8 {
                        modal.curve.points.push(CurvePoint {
                            temp_c: 55.0,
                            duty_pct: 55.0,
                        });
                    }
                    if modal.curve.points.len() > 2 && ui.small_button("- Remove Point").clicked() {
                        modal.curve.points.pop();
                    }
                    ui.separator();
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.hysteresis_c)
                            .range(0.0..=10.0)
                            .prefix("Hyst: ")
                            .suffix(" C"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.ramp_up_pct_per_sec)
                            .range(2.0..=50.0)
                            .prefix("Up: ")
                            .suffix("%/s"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.ramp_down_pct_per_sec)
                            .range(1.0..=30.0)
                            .prefix("Down: ")
                            .suffix("%/s"),
                    );
                });
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Apply to This Fan").clicked() {
                    apply_one = true;
                    close_modal = true;
                }
                if ui.button("Apply to All Fans").clicked() {
                    apply_all = true;
                    close_modal = true;
                }
                if ui.button("Cancel").clicked() {
                    close_modal = true;
                }
            });
        });

    if apply_one || apply_all {
        let mode = if modal.fixed_mode {
            FanControlMode::Fixed {
                duty_pct: modal.fixed_duty,
            }
        } else {
            let _ = client.request(&IpcRequest::UpsertFanCurve(modal.curve.clone()));
            FanControlMode::Curve {
                curve_id: modal.curve.id.clone(),
            }
        };
        if apply_all {
            let _ = client.request(&IpcRequest::ApplyFanModeToAll(mode));
        } else {
            let _ = client.request(&IpcRequest::SetFanMode {
                fan_id: modal.fan_id.clone(),
                mode,
            });
        }
        *needs_refresh = true;
    }

    if close_modal {
        view.curve_modal = None;
    }
}

fn draw_appearance_modal(
    ctx: &egui::Context,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let Some(modal) = &mut view.appearance_modal else {
        return;
    };

    let mut close = false;
    let mut save = false;

    egui::Window::new(format!("Fan Appearance — {}", modal.display_name))
        .collapsible(false)
        .resizable(false)
        .default_size([360.0, 220.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("DISPLAY NAME").weak().small());
            ui.text_edit_singleline(&mut modal.display_name);

            ui.add_space(8.0);
            ui.label(RichText::new("ACCENT COLOR").weak().small());
            ui.horizontal(|ui| {
                let rgb = Rgb::from_hex(&modal.accent_hex).unwrap_or(Rgb::new(0, 155, 222));
                let mut arr = [rgb.r, rgb.g, rgb.b];
                if ui.color_edit_button_srgb(&mut arr).changed() {
                    modal.accent_hex = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                }
                ui.label(RichText::new(&modal.accent_hex).monospace());
                ui.checkbox(&mut modal.apply_color_to_all, "Apply to All");
            });

            ui.add_space(8.0);
            ui.label(RichText::new("SPARKLINE STYLE").weak().small());
            ui.horizontal(|ui| {
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Line, "Line");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Area, "Area");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Bar, "Bar");
            });

            ui.add_space(12.0);
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Save Changes").clicked() {
                    save = true;
                    close = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });

    if save {
        let settings = FanSettings {
            display_name: Some(modal.display_name.trim().to_string()).filter(|s| !s.is_empty()),
            accent_color: modal.accent_hex.clone(),
            sparkline_style: modal.sparkline_style,
            ..Default::default()
        };
        let _ = client.request(&IpcRequest::UpdateFanSettings {
            fan_id: modal.fan_id.clone(),
            settings,
        });
        if modal.apply_color_to_all {
            let _ = client.request(&IpcRequest::ApplyFanAccentToAll(modal.accent_hex.clone()));
        }
        *needs_refresh = true;
    }

    if close {
        view.appearance_modal = None;
    }
}
