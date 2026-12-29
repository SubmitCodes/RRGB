use crate::client::DaemonClient;
use crate::icons::{IconKind, icon_button};
use crate::theme::{
    self, ACCENT, BG_CARD, BG_RAISED, BG_WELL, HAIRLINE_STRONG, POSITIVE, RADIUS_CARD,
    RADIUS_CONTROL, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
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

fn fan_accent(fan: &FanChannelSnapshot) -> Color32 {
    if fan.settings.accent_color.eq_ignore_ascii_case("#009bde")
        || fan.settings.accent_color.eq_ignore_ascii_case("#e07234")
    {
        return ACCENT;
    }
    Rgb::from_hex(&fan.settings.accent_color)
        .map(|c| Color32::from_rgb(c.r, c.g, c.b))
        .unwrap_or(ACCENT)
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

    // Header row: page title + quiet hardware status with live indicator dot
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            theme::page_header(ui, "Cooling", "Fan speeds, custom thermal curves, and calibration");
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let pio_txt = if cooling.pawnio_available {
                "SuperIO ready"
            } else {
                "SuperIO optional"
            };
            ui.label(RichText::new(pio_txt).size(12.5).color(TEXT_MUTED));
            ui.label(RichText::new("·").size(12.5).color(TEXT_MUTED));
            let nv_txt = if cooling.nvapi_available {
                "NVAPI ready"
            } else {
                "NVAPI unavailable"
            };
            ui.label(RichText::new(nv_txt).size(12.5).color(TEXT_SECONDARY));
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(
                dot_rect.center(),
                3.5,
                if cooling.nvapi_available {
                    POSITIVE
                } else {
                    TEXT_MUTED
                },
            );
        });
    });

    ui.add_space(18.0);

    // Profile toolbar (4px grid)
    ui.horizontal(|ui| {
        ui.label(RichText::new("Profile").size(13.0).color(TEXT_SECONDARY));
        let active_name = cooling
            .profiles
            .iter()
            .find(|p| p.id == cooling.active_profile_id)
            .map(|p| p.name.as_str())
            .unwrap_or("Default");

        egui::ComboBox::from_id_salt("cooling_profile_combo")
            .selected_text(active_name)
            .width(160.0)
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

        if theme::secondary_button(ui, "New profile").clicked() {
            view.new_profile_open = !view.new_profile_open;
        }

        if view.new_profile_open {
            ui.add(
                egui::TextEdit::singleline(&mut view.new_profile_name)
                    .hint_text("Profile name")
                    .desired_width(140.0),
            );
            if theme::primary_button(ui, "Create").clicked()
                && !view.new_profile_name.trim().is_empty()
            {
                let _ = client.request(&IpcRequest::CreateCoolingProfile(
                    view.new_profile_name.trim().to_string(),
                ));
                view.new_profile_name.clear();
                view.new_profile_open = false;
                *needs_refresh = true;
            }
        }
    });

    ui.add_space(18.0);

    if cooling.fans.is_empty() {
        theme::card_frame().show(ui, |ui| {
            ui.label(theme::semibold("No fan controllers detected", 14.0, TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "RRGB detects NVIDIA GPU fans via NVAPI and USB fan hubs (Corsair Commander Core, NZXT) automatically.",
                )
                .size(13.0)
                .color(TEXT_SECONDARY),
            );
        });
        return;
    }

    // Strict responsive column grid — EVERY card runs in an explicit vertical Layout::top_down!
    let gap = 16.0;
    let avail_w = (ui.available_width() - 10.0).max(320.0);
    let cols = if avail_w >= 1160.0 {
        3
    } else if avail_w >= 680.0 {
        2
    } else {
        1
    };
    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
        .floor()
        .max(280.0);

    egui::ScrollArea::vertical()
        .id_salt("cooling_cards_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for row in cooling.fans.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for fan in row {
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                draw_fan_card(ui, fan, card_w, state, view, client, needs_refresh);
                            },
                        );
                    }
                });
                ui.add_space(gap);
            }
        });

    draw_curve_modal(ctx, state, view, client, needs_refresh);
    draw_appearance_modal(ctx, view, client, needs_refresh);
}

#[allow(clippy::too_many_arguments)]
fn draw_fan_card(
    ui: &mut Ui,
    fan: &FanChannelSnapshot,
    card_w: f32,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    let accent = fan_accent(fan);
    let expanded = view.expanded_fans.contains(&fan.id);
    let title = theme::short_fan_title(&fan.name, &fan.source, fan.settings.display_name.as_deref());
    let is_auto = matches!(fan.mode, FanControlMode::Auto);

    let mode_label = match &fan.mode {
        FanControlMode::Auto => "Auto".to_string(),
        FanControlMode::Fixed { duty_pct } => format!("Fixed {duty_pct:.0}%"),
        FanControlMode::Curve { curve_id } => state
            .config
            .fan_curves
            .iter()
            .find(|c| &c.id == curve_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| curve_id.clone()),
    };

    let sensor_short = fan
        .active_sensor_name
        .as_deref()
        .map(shorten_sensor_name)
        .unwrap_or_else(|| "Auto".into());

    // Borderless elevated card
    let frame = egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(18));

    frame.show(ui, |ui| {
        let inner_w = (card_w - 36.0).max(200.0);
        ui.set_min_width(inner_w);
        ui.set_max_width(inner_w);

        // Row 1: Title (left) + Borderless icon actions (right)
        let actions_w = if fan.controllable { 120.0 } else { 60.0 };
        let title_w = (inner_w - actions_w - 8.0).max(80.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(title_w, 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(theme::semibold(&title, 15.5, TEXT_PRIMARY)).truncate(),
                    );
                },
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let chev = if expanded {
                    IconKind::ChevronUp
                } else {
                    IconKind::ChevronDown
                };
                if icon_button(ui, chev, TEXT_MUTED, "Advanced offsets & manual toggle").clicked() {
                    if expanded {
                        view.expanded_fans.remove(&fan.id);
                    } else {
                        view.expanded_fans.insert(fan.id.clone());
                    }
                }
                if icon_button(ui, IconKind::Customize, TEXT_MUTED, "Rename & appearance").clicked()
                {
                    view.appearance_modal = Some(AppearanceModalState {
                        fan_id: fan.id.clone(),
                        display_name: title.clone(),
                        accent_hex: if fan.settings.accent_color.eq_ignore_ascii_case("#009bde")
                            || fan.settings.accent_color.eq_ignore_ascii_case("#e07234")
                        {
                            "#e07a3d".into()
                        } else {
                            fan.settings.accent_color.clone()
                        },
                        sparkline_style: fan.settings.sparkline_style,
                        apply_color_to_all: false,
                    });
                }
                if fan.controllable {
                    if icon_button(
                        ui,
                        IconKind::Calibrate,
                        TEXT_MUTED,
                        "Calibrate start & stall speeds",
                    )
                    .clicked()
                    {
                        let _ = client.request(&IpcRequest::CalibrateFan(fan.id.clone()));
                        *needs_refresh = true;
                    }
                    if icon_button(ui, IconKind::Curve, TEXT_SECONDARY, "Edit fan curve").clicked()
                    {
                        open_curve_modal(fan, &title, state, view);
                    }
                }
            });
        });

        // Row 2: Subtitle (controller · mode · sensor)
        ui.add(
            egui::Label::new(
                RichText::new(format!("{}  ·  {}  ·  {}", fan.source, mode_label, sensor_short))
                    .size(12.0)
                    .color(TEXT_MUTED),
            )
            .truncate(),
        );

        ui.add_space(14.0);

        // Row 3: Telemetry — crisp Semibold RPM on left, clean ring gauge on right
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let rpm_txt = fan
                        .rpm
                        .map(theme::format_rpm)
                        .unwrap_or_else(|| "—".into());
                    ui.label(theme::semibold(rpm_txt, 28.0, TEXT_PRIMARY));
                    ui.vertical(|ui| {
                        ui.add_space(11.0);
                        ui.label(RichText::new("RPM").size(12.0).color(TEXT_MUTED));
                    });
                });
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let duty = if is_auto {
                    None
                } else {
                    fan.current_duty_pct.or(fan.target_duty_pct)
                };
                draw_ring_gauge(ui, duty, fan.active_sensor_temp, accent);
            });
        });

        ui.add_space(14.0);

        // Row 4: Borderless recessed sparkline well
        if fan.calibrating {
            egui::Frame::new()
                .fill(BG_WELL)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::symmetric(12, 14))
                .show(ui, |ui| {
                    ui.set_min_width(inner_w - 24.0);
                    ui.label(
                        RichText::new(
                            fan.calibration_stage
                                .as_deref()
                                .unwrap_or("Calibrating fan speeds..."),
                        )
                        .size(12.5)
                        .color(accent),
                    );
                });
        } else {
            draw_rpm_sparkline(
                ui,
                inner_w,
                &fan.rpm_history,
                accent,
                fan.settings.sparkline_style,
            );
        }

        // Row 5 (Optional): Expanded drawer with mini curve & aligned 2x2 offset controls
        if expanded {
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(12.0);

            if let FanControlMode::Curve { curve_id } = &fan.mode {
                if let Some(curve) = state.config.fan_curves.iter().find(|c| &c.id == curve_id) {
                    draw_mini_curve_preview(ui, inner_w, curve, fan.active_sensor_temp, accent);
                    ui.add_space(12.0);
                }
            }

            let mut settings = fan.settings.clone();
            let mut changed = false;

            egui::Grid::new(format!("fan_offsets_{}", fan.id))
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Start speed").size(12.0).color(TEXT_SECONDARY));
                    ui.label(RichText::new("Stall speed").size(12.0).color(TEXT_SECONDARY));
                    ui.end_row();

                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.start_speed_pct)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.stall_speed_pct)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .changed();
                    ui.end_row();

                    ui.label(RichText::new("Speed offset").size(12.0).color(TEXT_SECONDARY));
                    ui.label(RichText::new("Temp offset").size(12.0).color(TEXT_SECONDARY));
                    ui.end_row();

                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.speed_offset_pct)
                                .range(-25.0..=25.0)
                                .suffix("%"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut settings.temp_offset_c)
                                .range(-15.0..=15.0)
                                .suffix(" °C"),
                        )
                        .changed();
                    ui.end_row();
                });

            ui.add_space(8.0);
            changed |= ui
                .checkbox(
                    &mut settings.manual_enabled,
                    RichText::new("Enable manual control").size(13.0).color(TEXT_PRIMARY),
                )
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

fn open_curve_modal(
    fan: &FanChannelSnapshot,
    title: &str,
    state: &DaemonStateSnapshot,
    view: &mut CoolingViewState,
) {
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
        fan_label: title.to_string(),
        selected_preset_id: preset_id,
        fixed_mode,
        fixed_duty,
        curve,
        dragging_point: None,
        custom_name: String::new(),
        creating_custom: false,
    });
}

fn shorten_sensor_name(name: &str) -> String {
    if name.contains("Coolant") {
        "Coolant".into()
    } else if name.contains("RTX") || name.contains("GPU") || name.contains("GeForce") {
        "GPU Core".into()
    } else if name.contains("CPU") {
        "CPU".into()
    } else {
        name.to_string()
    }
}

fn draw_ring_gauge(ui: &mut Ui, duty_pct: Option<f32>, temp_c: Option<f32>, accent: Color32) {
    let size = Vec2::splat(54.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = 23.0;

    painter.circle_stroke(center, radius, Stroke::new(3.0_f32, BG_RAISED));

    // When controlled manually/by curve, draw duty arc; when Auto, draw subtle thermal load arc
    let (frac, arc_col) = match duty_pct {
        Some(d) => ((d / 100.0).clamp(0.0, 1.0), accent),
        None => (
            temp_c.map(|t| (t / 95.0).clamp(0.0, 1.0)).unwrap_or(0.0),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 145),
        ),
    };

    let segs = 36;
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
        painter.add(Shape::line(pts, Stroke::new(3.0_f32, arc_col)));
    }

    let top_text = temp_c
        .map(|t| format!("{t:.0}°"))
        .unwrap_or_else(|| "—".into());
    painter.text(
        Pos2::new(center.x, center.y - 5.5),
        egui::Align2::CENTER_CENTER,
        top_text,
        FontId::new(12.0, theme::semibold_family()),
        TEXT_PRIMARY,
    );
    let bot_text = duty_pct
        .map(|d| format!("{d:.0}%"))
        .unwrap_or_else(|| "Auto".into());
    painter.text(
        Pos2::new(center.x, center.y + 8.0),
        egui::Align2::CENTER_CENTER,
        bot_text,
        FontId::proportional(9.5),
        TEXT_MUTED,
    );
}

fn draw_rpm_sparkline(
    ui: &mut Ui,
    width: f32,
    history: &[u32],
    accent: Color32,
    style: SparklineStyle,
) {
    let size = Vec2::new(width, 46.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    // Borderless recessed well
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_WELL);

    if history.len() < 2 {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Collecting telemetry...",
            FontId::proportional(11.5),
            TEXT_MUTED,
        );
        return;
    }

    // Whisper 4% midline (proper unmultiplied alpha!)
    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left() + 8.0, mid_y), Pos2::new(rect.right() - 8.0, mid_y)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
    );

    let max_rpm = (*history.iter().max().unwrap_or(&1500)).max(1500) as f32;
    let n = history.len();
    let pad_x = 8.0;
    let pad_y = 7.0;
    let plot_w = (rect.width() - pad_x * 2.0).max(1.0);
    let plot_h = (rect.height() - pad_y * 2.0).max(1.0);

    match style {
        SparklineStyle::Bar => {
            let bw = (plot_w / n as f32).max(2.0);
            for (i, &rpm) in history.iter().enumerate() {
                let h = ((rpm as f32 / max_rpm) * plot_h).max(1.5);
                let x = rect.left() + pad_x + i as f32 * bw;
                let bar = Rect::from_min_max(
                    Pos2::new(x, rect.bottom() - pad_y - h),
                    Pos2::new((x + bw - 1.5).max(x + 1.0), rect.bottom() - pad_y),
                );
                painter.rect_filled(bar, CornerRadius::same(1), accent);
            }
        }
        SparklineStyle::Line | SparklineStyle::Area => {
            let mut pts = Vec::with_capacity(n);
            for (i, &rpm) in history.iter().enumerate() {
                let x = rect.left() + pad_x + (i as f32 / (n - 1) as f32) * plot_w;
                let y = rect.bottom() - pad_y - (rpm as f32 / max_rpm) * plot_h;
                pts.push(Pos2::new(x, y));
            }
            let wash_alpha = if style == SparklineStyle::Area { 34 } else { 14 };
            let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), wash_alpha);
            for win in pts.windows(2) {
                let poly = vec![
                    win[0],
                    win[1],
                    Pos2::new(win[1].x, rect.bottom() - pad_y),
                    Pos2::new(win[0].x, rect.bottom() - pad_y),
                ];
                painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
            }
            painter.add(Shape::line(pts, Stroke::new(1.8_f32, accent)));
        }
    }
}

fn draw_mini_curve_preview(
    ui: &mut Ui,
    width: f32,
    curve: &FanCurveConfig,
    live_temp: Option<f32>,
    accent: Color32,
) {
    let size = Vec2::new(width, 52.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_WELL);

    let to_pt = |t: f32, d: f32| {
        let x = rect.left() + 8.0 + (t / 95.0).clamp(0.0, 1.0) * (rect.width() - 16.0);
        let y = rect.bottom() - 6.0 - (d / 100.0).clamp(0.0, 1.0) * (rect.height() - 12.0);
        Pos2::new(x, y)
    };

    let mut pts = Vec::with_capacity(48);
    for step in 0..=47 {
        let t = (step as f32 / 47.0) * 95.0;
        pts.push(to_pt(t, curve.sample_duty(t)));
    }
    painter.add(Shape::line(pts, Stroke::new(1.8_f32, accent)));

    if let Some(t) = live_temp {
        let p = to_pt(t, curve.sample_duty(t));
        painter.circle_filled(p, 3.5, TEXT_PRIMARY);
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
    let mut set_auto = false;

    egui::Window::new(format!("Fan curve · {}", modal.fan_label))
        .collapsible(false)
        .resizable(true)
        .default_size([640.0, 470.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let temp_sensors: Vec<_> = state
                .cooling
                .sensors
                .iter()
                .filter(|s| s.kind == SensorKind::Temperature)
                .collect();

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Temperature sensor").size(12.0).color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    let current_sensor_label = if modal.curve.sensor_ids.is_empty() {
                        "Max of all sensors".to_string()
                    } else if modal.curve.sensor_ids.len() == 1 {
                        temp_sensors
                            .iter()
                            .find(|s| s.id == modal.curve.sensor_ids[0])
                            .map(|s| format!("{} ({:.0}°C)", shorten_sensor_name(&s.name), s.value))
                            .unwrap_or_else(|| modal.curve.sensor_ids[0].clone())
                    } else {
                        format!("{} mixed sensors", modal.curve.sensor_ids.len())
                    };
                    egui::ComboBox::from_id_salt("modal_sensor_combo")
                        .selected_text(current_sensor_label)
                        .width(190.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(modal.curve.sensor_ids.is_empty(), "Max of all sensors")
                                .clicked()
                            {
                                modal.curve.sensor_ids.clear();
                                modal.curve.aggregation = SensorAggregation::Max;
                            }
                            for s in &temp_sensors {
                                let selected = modal.curve.sensor_ids.len() == 1
                                    && modal.curve.sensor_ids[0] == s.id;
                                if ui
                                    .selectable_label(selected, format!("{} ({:.0}°C)", s.name, s.value))
                                    .clicked()
                                {
                                    modal.curve.sensor_ids = vec![s.id.clone()];
                                }
                            }
                        });
                });

                ui.add_space(12.0);

                ui.vertical(|ui| {
                    ui.label(RichText::new("Preset").size(12.0).color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    let preset_text = if modal.fixed_mode {
                        "Fixed speed".to_string()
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
                            if ui.selectable_label(modal.fixed_mode, "Fixed speed").clicked() {
                                modal.fixed_mode = true;
                                modal.selected_preset_id = "__fixed__".into();
                            }
                            if ui.selectable_label(false, "New custom preset...").clicked() {
                                modal.creating_custom = true;
                            }
                        });
                });

                ui.add_space(12.0);

                if !modal.fixed_mode {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Interpolation").size(12.0).color(TEXT_SECONDARY));
                        ui.add_space(4.0);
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
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.custom_name)
                            .hint_text("Preset name")
                            .desired_width(180.0),
                    );
                    if theme::primary_button(ui, "Create preset").clicked()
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

            ui.add_space(12.0);

            if modal.fixed_mode {
                egui::Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Slider::new(&mut modal.fixed_duty, 0.0..=100.0)
                                .suffix("%")
                                .text("Fixed duty cycle"),
                        );
                    });
            } else {
                let graph_size = Vec2::new(ui.available_width().max(320.0), 240.0);
                let (rect, resp) = ui.allocate_exact_size(graph_size, Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_WELL);

                let pad_l = 36.0;
                let pad_r = 14.0;
                let pad_t = 16.0;
                let pad_b = 24.0;
                let plot = Rect::from_min_max(
                    Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
                    Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
                );

                let to_screen = |t: f32, d: f32| {
                    let x = plot.left() + (t.clamp(0.0, 90.0) / 90.0) * plot.width();
                    let y = plot.bottom() - (d.clamp(0.0, 100.0) / 100.0) * plot.height();
                    Pos2::new(x, y)
                };
                let from_screen = |p: Pos2| {
                    let t = (((p.x - plot.left()) / plot.width()) * 90.0).clamp(0.0, 90.0);
                    let d = (((plot.bottom() - p.y) / plot.height()) * 100.0).clamp(0.0, 100.0);
                    (t.round(), d.round())
                };

                let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
                for pct in (0..=100).step_by(25) {
                    let y = to_screen(0.0, pct as f32).y;
                    painter.line_segment(
                        [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                        Stroke::new(1.0_f32, grid_col),
                    );
                    painter.text(
                        Pos2::new(plot.left() - 6.0, y),
                        egui::Align2::RIGHT_CENTER,
                        format!("{pct}%"),
                        FontId::monospace(10.0),
                        TEXT_MUTED,
                    );
                }
                for deg in (0..=90).step_by(15) {
                    let x = to_screen(deg as f32, 0.0).x;
                    painter.line_segment(
                        [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                        Stroke::new(1.0_f32, grid_col),
                    );
                    painter.text(
                        Pos2::new(x, plot.bottom() + 6.0),
                        egui::Align2::CENTER_TOP,
                        format!("{deg}°"),
                        FontId::monospace(10.0),
                        TEXT_MUTED,
                    );
                }

                modal
                    .curve
                    .points
                    .sort_by(|a, b| a.temp_c.total_cmp(&b.temp_c));

                if resp.drag_started() {
                    if let Some(ptr) = resp.interact_pointer_pos() {
                        modal.dragging_point =
                            modal.curve.points.iter().enumerate().find_map(|(i, pt)| {
                                (to_screen(pt.temp_c, pt.duty_pct).distance(ptr) <= 13.0)
                                    .then_some(i)
                            });
                    }
                }
                if resp.dragged() {
                    if let (Some(idx), Some(ptr)) =
                        (modal.dragging_point, resp.interact_pointer_pos())
                    {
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

                let fill = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 30);
                let mut curve_pts = Vec::with_capacity(91);
                for deg in 0..=90 {
                    let t = deg as f32;
                    curve_pts.push(to_screen(t, modal.curve.sample_duty(t)));
                }
                for win in curve_pts.windows(2) {
                    let quad = vec![
                        win[0],
                        win[1],
                        Pos2::new(win[1].x, plot.bottom()),
                        Pos2::new(win[0].x, plot.bottom()),
                    ];
                    painter.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
                }
                painter.add(Shape::line(curve_pts, Stroke::new(2.0_f32, ACCENT)));

                for (i, pt) in modal.curve.points.iter().enumerate() {
                    let p = to_screen(pt.temp_c, pt.duty_pct);
                    let active = modal.dragging_point == Some(i);
                    painter.circle_filled(p, if active { 6.0 } else { 4.5 }, ACCENT);
                    painter.circle_stroke(
                        p,
                        if active { 6.0 } else { 4.5 },
                        Stroke::new(1.5_f32, TEXT_PRIMARY),
                    );
                }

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
                    painter.circle_filled(p, 5.0, POSITIVE);
                    let pill_pos = Pos2::new(
                        p.x.clamp(plot.left() + 44.0, plot.right() - 44.0),
                        (p.y - 20.0).max(plot.top() + 12.0),
                    );
                    let pill = Rect::from_center_size(pill_pos, Vec2::new(82.0, 20.0));
                    painter.rect(
                        pill,
                        CornerRadius::same(RADIUS_SMALL),
                        BG_RAISED,
                        Stroke::new(1.0_f32, HAIRLINE_STRONG),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        pill.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{t:.0}°C · {d:.0}%"),
                        FontId::monospace(10.5),
                        TEXT_PRIMARY,
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if theme::secondary_button(ui, "Add point").clicked()
                        && modal.curve.points.len() < 8
                    {
                        modal.curve.points.push(CurvePoint {
                            temp_c: 55.0,
                            duty_pct: 55.0,
                        });
                    }
                    if modal.curve.points.len() > 2
                        && theme::secondary_button(ui, "Remove point").clicked()
                    {
                        modal.curve.points.pop();
                    }
                    ui.add_space(12.0);
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.hysteresis_c)
                            .range(0.0..=10.0)
                            .prefix("Hysteresis ")
                            .suffix(" °C"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.ramp_up_pct_per_sec)
                            .range(2.0..=50.0)
                            .prefix("Ramp up ")
                            .suffix("%/s"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.ramp_down_pct_per_sec)
                            .range(1.0..=30.0)
                            .prefix("Down ")
                            .suffix("%/s"),
                    );
                });
            }

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if theme::secondary_button(ui, "Reset to Auto").clicked() {
                    set_auto = true;
                    close_modal = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary_button(ui, "Apply to this fan").clicked() {
                        apply_one = true;
                        close_modal = true;
                    }
                    if theme::secondary_button(ui, "Apply to all fans").clicked() {
                        apply_all = true;
                        close_modal = true;
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        close_modal = true;
                    }
                });
            });
        });

    if set_auto {
        let _ = client.request(&IpcRequest::SetFanMode {
            fan_id: modal.fan_id.clone(),
            mode: FanControlMode::Auto,
        });
        *needs_refresh = true;
    } else if apply_one || apply_all {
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

    egui::Window::new(format!("Fan appearance · {}", modal.display_name))
        .collapsible(false)
        .resizable(false)
        .default_size([380.0, 240.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("Display name").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.text_edit_singleline(&mut modal.display_name);

            ui.add_space(12.0);
            ui.label(RichText::new("Accent color").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let rgb = Rgb::from_hex(&modal.accent_hex).unwrap_or(Rgb::new(224, 122, 61));
                let mut arr = [rgb.r, rgb.g, rgb.b];
                if ui.color_edit_button_srgb(&mut arr).changed() {
                    modal.accent_hex = Rgb::new(arr[0], arr[1], arr[2]).to_hex();
                }
                ui.label(
                    RichText::new(&modal.accent_hex)
                        .monospace()
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(8.0);
                ui.checkbox(&mut modal.apply_color_to_all, "Apply to all fans");
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Sparkline style").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Line, "Line");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Area, "Area");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Bar, "Bar");
            });

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::primary_button(ui, "Save").clicked() {
                    save = true;
                    close = true;
                }
                if theme::secondary_button(ui, "Cancel").clicked() {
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
