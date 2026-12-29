use crate::client::DaemonClient;
use egui::{Color32, Pos2, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use rrgb_core::{
    CurvePoint, DaemonStateSnapshot, FanControlMode, FanCurveConfig, IpcRequest, SensorAggregation,
    SensorKind,
};

#[derive(Default)]
pub struct CoolingViewState {
    pub selected_curve_id: Option<String>,
    pub dragging_point: Option<usize>,
    pub new_curve_name: String,
}

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let cooling = &state.cooling;
    if view.selected_curve_id.is_none() {
        view.selected_curve_id = state.config.fan_curves.first().map(|c| c.id.clone());
    }

    ui.horizontal(|ui| {
        ui.heading("Cooling & Fan Control");
        ui.add_space(12.0);
        let nv_col = if cooling.nvapi_available {
            Color32::from_rgb(80, 200, 120)
        } else {
            Color32::from_gray(140)
        };
        ui.colored_label(
            nv_col,
            if cooling.nvapi_available {
                "NVAPI: Active"
            } else {
                "NVAPI: Not Detected"
            },
        );
        ui.separator();
        let pio_col = if cooling.pawnio_available {
            Color32::from_rgb(80, 200, 120)
        } else {
            Color32::from_rgb(220, 180, 80)
        };
        ui.colored_label(
            pio_col,
            if cooling.pawnio_available {
                "PawnIO MB Fans: Detected"
            } else {
                "PawnIO MB Fans: Optional (not installed)"
            },
        );
    });

    ui.add_space(8.0);

    // Live temperature sensors strip
    ui.group(|ui| {
        ui.label(RichText::new("Live Temperature Sensors").strong());
        ui.add_space(4.0);
        if cooling.sensors.is_empty() {
            ui.label(RichText::new("Waiting for sensor telemetry...").weak());
        } else {
            ui.horizontal_wrapped(|ui| {
                for s in &cooling.sensors {
                    ui.group(|ui| {
                        ui.label(RichText::new(&s.name).small().weak());
                        ui.label(
                            RichText::new(format!("{:.1} {}", s.value, s.unit))
                                .strong()
                                .size(18.0)
                                .color(temp_color(s.value)),
                        );
                    });
                }
            });
        }
    });

    ui.add_space(10.0);

    ui.columns(2, |cols| {
        // Left: Controllable fans list
        cols[0].heading("Fans");
        cols[0].add_space(4.0);

        if cooling.fans.is_empty() {
            cols[0].group(|ui| {
                ui.label("No controllable fans detected yet.");
                ui.label(
                    RichText::new(
                        "Supported out of the box: NVIDIA GPUs (NVAPI), Corsair Commander Core / XT, NZXT RGB & Fan Hubs.",
                    )
                    .weak()
                    .small(),
                );
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt("fans_scroll")
                .show(&mut cols[0], |ui| {
                    for fan in &cooling.fans {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&fan.name).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let rpm_str = fan
                                            .rpm
                                            .map(|r| format!("{r} RPM"))
                                            .unwrap_or_else(|| "-- RPM".into());
                                        let duty_str = fan
                                            .current_duty_pct
                                            .or(fan.target_duty_pct)
                                            .map(|d| format!("{d:.0}%"))
                                            .unwrap_or_else(|| "Auto".into());
                                        ui.label(
                                            RichText::new(format!("{rpm_str}  |  {duty_str}"))
                                                .monospace(),
                                        );
                                    },
                                );
                            });

                            if !fan.controllable {
                                ui.label(RichText::new("Read-only telemetry").weak().small());
                                return;
                            }

                            let mut mode = fan.mode.clone();
                            let mut changed = false;
                            ui.horizontal(|ui| {
                                let is_auto = matches!(mode, FanControlMode::Auto);
                                let is_fixed = matches!(mode, FanControlMode::Fixed { .. });
                                let is_curve = matches!(mode, FanControlMode::Curve { .. });

                                if ui.selectable_label(is_auto, "Auto").clicked() && !is_auto {
                                    mode = FanControlMode::Auto;
                                    changed = true;
                                }
                                if ui.selectable_label(is_fixed, "Fixed").clicked() && !is_fixed {
                                    mode = FanControlMode::Fixed {
                                        duty_pct: fan.current_duty_pct.unwrap_or(50.0).max(25.0),
                                    };
                                    changed = true;
                                }
                                if ui.selectable_label(is_curve, "Curve").clicked() && !is_curve {
                                    let default_curve = state
                                        .config
                                        .fan_curves
                                        .first()
                                        .map(|c| c.id.clone())
                                        .unwrap_or_else(|| "balanced".into());
                                    mode = FanControlMode::Curve {
                                        curve_id: default_curve,
                                    };
                                    changed = true;
                                }
                            });

                            match &mut mode {
                                FanControlMode::Auto => {}
                                FanControlMode::Fixed { duty_pct } => {
                                    if ui
                                        .add(
                                            egui::Slider::new(duty_pct, 0.0..=100.0)
                                                .suffix("%")
                                                .text("Duty"),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                                FanControlMode::Curve { curve_id } => {
                                    let before = curve_id.clone();
                                    let selected_name = state
                                        .config
                                        .fan_curves
                                        .iter()
                                        .find(|c| &c.id == curve_id)
                                        .map(|c| c.name.as_str())
                                        .unwrap_or(curve_id.as_str());
                                    egui::ComboBox::from_id_salt(format!("fan_curve_{}", fan.id))
                                        .selected_text(selected_name)
                                        .show_ui(ui, |ui| {
                                            for c in &state.config.fan_curves {
                                                ui.selectable_value(
                                                    curve_id,
                                                    c.id.clone(),
                                                    &c.name,
                                                );
                                            }
                                        });
                                    if *curve_id != before {
                                        changed = true;
                                    }
                                }
                            }

                            if changed {
                                let _ = client.request(&IpcRequest::SetFanMode {
                                    fan_id: fan.id.clone(),
                                    mode,
                                });
                                *needs_refresh = true;
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
        }

        // Right: Interactive Fan Curve Editor
        cols[1].heading("Fan Curve Editor");
        cols[1].add_space(4.0);

        cols[1].horizontal(|ui| {
            for c in &state.config.fan_curves {
                let selected = view.selected_curve_id.as_deref() == Some(&c.id);
                if ui.selectable_label(selected, &c.name).clicked() {
                    view.selected_curve_id = Some(c.id.clone());
                }
            }
        });

        cols[1].horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut view.new_curve_name)
                    .hint_text("New curve name")
                    .desired_width(130.0),
            );
            if ui.button("+ Add Curve").clicked() && !view.new_curve_name.trim().is_empty() {
                let name = view.new_curve_name.trim().to_string();
                let id = name.to_ascii_lowercase().replace(' ', "_");
                let mut curve = FanCurveConfig::default_balanced();
                curve.id = id.clone();
                curve.name = name;
                let _ = client.request(&IpcRequest::UpsertFanCurve(curve));
                view.selected_curve_id = Some(id);
                view.new_curve_name.clear();
                *needs_refresh = true;
            }
        });

        let selected_curve = view
            .selected_curve_id
            .as_deref()
            .and_then(|id| state.config.fan_curves.iter().find(|c| c.id == id))
            .cloned();

        let Some(mut curve) = selected_curve else {
            return;
        };

        let mut edited = false;

        cols[1].add_space(6.0);
        // Interactive curve graph
        let graph_size = Vec2::new(cols[1].available_width().max(260.0), 210.0);
        let (rect, resp) = cols[1].allocate_exact_size(graph_size, Sense::click_and_drag());
        let painter = cols[1].painter_at(rect);

        painter.rect_filled(rect, 4.0, Color32::from_rgb(18, 22, 28));
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0_f32, Color32::from_gray(70)),
            StrokeKind::Inside,
        );

        let to_screen = |temp: f32, duty: f32| {
            let x = rect.left() + (temp.clamp(0.0, 100.0) / 100.0) * rect.width();
            let y = rect.bottom() - (duty.clamp(0.0, 100.0) / 100.0) * rect.height();
            Pos2::new(x, y)
        };
        let from_screen = |pos: Pos2| {
            let temp = (((pos.x - rect.left()) / rect.width()) * 100.0).clamp(0.0, 100.0);
            let duty = (((rect.bottom() - pos.y) / rect.height()) * 100.0).clamp(0.0, 100.0);
            (temp.round(), duty.round())
        };

        // Grid lines
        for step in (20..=80).step_by(20) {
            let p_x = to_screen(step as f32, 0.0).x;
            painter.line_segment(
                [Pos2::new(p_x, rect.top()), Pos2::new(p_x, rect.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 130, 145, 35)),
            );
            let p_y = to_screen(0.0, step as f32).y;
            painter.line_segment(
                [Pos2::new(rect.left(), p_y), Pos2::new(rect.right(), p_y)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 130, 145, 35)),
            );
        }

        // Live sensor vertical marker
        let temp_sensors: Vec<_> = cooling
            .sensors
            .iter()
            .filter(|s| s.kind == SensorKind::Temperature)
            .collect();
        let active_temps: Vec<f32> = if curve.sensor_ids.is_empty() {
            temp_sensors.iter().map(|s| s.value).collect()
        } else {
            temp_sensors
                .iter()
                .filter(|s| curve.sensor_ids.contains(&s.id))
                .map(|s| s.value)
                .collect()
        };
        if !active_temps.is_empty() {
            let agg = match curve.aggregation {
                SensorAggregation::Max => active_temps.into_iter().reduce(f32::max).unwrap_or(40.0),
                SensorAggregation::Average => {
                    let n = active_temps.len() as f32;
                    active_temps.into_iter().sum::<f32>() / n
                }
            };
            let lx = to_screen(agg, 0.0).x;
            painter.line_segment(
                [Pos2::new(lx, rect.top()), Pos2::new(lx, rect.bottom())],
                Stroke::new(1.5_f32, Color32::from_rgb(240, 175, 65)),
            );
        }

        curve
            .points
            .sort_by(|a, b| a.temp_c.total_cmp(&b.temp_c));

        // Drag interaction on control points
        if resp.drag_started() {
            if let Some(ptr) = resp.interact_pointer_pos() {
                view.dragging_point = curve.points.iter().enumerate().find_map(|(i, pt)| {
                    (to_screen(pt.temp_c, pt.duty_pct).distance(ptr) <= 12.0).then_some(i)
                });
            }
        }
        if resp.dragged() {
            if let (Some(idx), Some(ptr)) = (view.dragging_point, resp.interact_pointer_pos()) {
                if let Some(pt) = curve.points.get_mut(idx) {
                    let (t, d) = from_screen(ptr);
                    pt.temp_c = t;
                    pt.duty_pct = d;
                    edited = true;
                }
            }
        }
        if resp.drag_stopped() {
            view.dragging_point = None;
        }

        // Draw polyline + points
        let poly: Vec<Pos2> = curve
            .points
            .iter()
            .map(|p| to_screen(p.temp_c, p.duty_pct))
            .collect();
        if poly.len() >= 2 {
            painter.add(egui::Shape::line(
                poly.clone(),
                Stroke::new(2.0_f32, Color32::from_rgb(0, 195, 240)),
            ));
        }
        for (i, pos) in poly.iter().enumerate() {
            let active = view.dragging_point == Some(i);
            painter.circle_filled(
                *pos,
                if active { 6.5 } else { 5.0 },
                if active {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(0, 215, 255)
                },
            );
        }

        cols[1].add_space(6.0);
        cols[1].horizontal(|ui| {
            if ui.small_button("+ Add Point").clicked() && curve.points.len() < 8 {
                curve.points.push(CurvePoint {
                    temp_c: 55.0,
                    duty_pct: 55.0,
                });
                edited = true;
            }
            if curve.points.len() > 2 && ui.small_button("- Remove Last").clicked() {
                curve.points.pop();
                edited = true;
            }
            if state.config.fan_curves.len() > 1
                && ui
                    .small_button(RichText::new("Delete Curve").color(Color32::from_rgb(235, 110, 110)))
                    .clicked()
            {
                let _ = client.request(&IpcRequest::DeleteFanCurve(curve.id.clone()));
                view.selected_curve_id = None;
                *needs_refresh = true;
                return;
            }
        });

        cols[1].add_space(6.0);
        cols[1].group(|ui| {
            ui.label(RichText::new("Temperature Sources (empty = Max of all)").small().strong());
            for s in &temp_sensors {
                let mut included = curve.sensor_ids.contains(&s.id);
                if ui
                    .checkbox(&mut included, format!("{} ({:.1} C)", s.name, s.value))
                    .changed()
                {
                    if included {
                        curve.sensor_ids.push(s.id.clone());
                    } else {
                        curve.sensor_ids.retain(|id| id != &s.id);
                    }
                    edited = true;
                }
            }
            ui.horizontal(|ui| {
                ui.label("Mix:");
                edited |= ui
                    .radio_value(&mut curve.aggregation, SensorAggregation::Max, "Max")
                    .changed();
                edited |= ui
                    .radio_value(&mut curve.aggregation, SensorAggregation::Average, "Average")
                    .changed();
            });
            edited |= ui
                .add(egui::Slider::new(&mut curve.hysteresis_c, 0.0..=10.0).text("Hysteresis (C)"))
                .changed();
            edited |= ui
                .add(
                    egui::Slider::new(&mut curve.ramp_up_pct_per_sec, 2.0..=50.0)
                        .text("Ramp Up (%/s)"),
                )
                .changed();
            edited |= ui
                .add(
                    egui::Slider::new(&mut curve.ramp_down_pct_per_sec, 1.0..=30.0)
                        .text("Ramp Down (%/s)"),
                )
                .changed();
        });

        if edited {
            let _ = client.request(&IpcRequest::UpsertFanCurve(curve));
            *needs_refresh = true;
        }
    });
}

fn temp_color(temp_c: f32) -> Color32 {
    if temp_c >= 80.0 {
        Color32::from_rgb(240, 90, 90)
    } else if temp_c >= 65.0 {
        Color32::from_rgb(240, 185, 75)
    } else {
        Color32::from_rgb(90, 210, 145)
    }
}
