use crate::client::DaemonClient;
use crate::icons::{IconKind, icon_button};
use crate::theme::{
    self, ACCENT, BG_CONTROL, BG_GROUND, BG_SURFACE, BG_WELL, BORDER_STRONG, BORDER_SUBTLE,
    POSITIVE, RADIUS_CONTROL, RADIUS_PANEL, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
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
        || fan.settings.accent_color.eq_ignore_ascii_case("#e07a3d")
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
    state: &mut DaemonStateSnapshot,
    view: &mut CoolingViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    // Compact 40px top toolbar with profile picker & live backend badges
    let active_profile_name = state
        .cooling
        .profiles
        .iter()
        .find(|p| p.id == state.cooling.active_profile_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Default".into());
    let profiles_clone = state.cooling.profiles.clone();
    let active_profile_id = state.cooling.active_profile_id.clone();
    let nvapi_ok = state.cooling.nvapi_available;

    theme::view_toolbar(ui, "Cooling", |ui| {
        if theme::secondary_button(ui, "+ Profile").clicked() {
            view.new_profile_open = !view.new_profile_open;
        }
        ui.add_space(4.0);
        egui::ComboBox::from_id_salt("cooling_profile_combo")
            .selected_text(&active_profile_name)
            .width(136.0)
            .show_ui(ui, |ui| {
                for prof in &profiles_clone {
                    if ui
                        .selectable_label(prof.id == active_profile_id, &prof.name)
                        .clicked()
                    {
                        state.cooling.active_profile_id = prof.id.clone();
                        client.send_and_refresh(IpcRequest::SetActiveCoolingProfile(prof.id.clone()));
                        *mutated = true;
                    }
                }
            });
        ui.label(RichText::new("Profile").size(12.0).color(TEXT_MUTED));
        ui.add_space(12.0);

        let nv_txt = if nvapi_ok { "NVAPI" } else { "NVAPI off" };
        ui.label(RichText::new(nv_txt).size(11.5).color(TEXT_MUTED));
        let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        ui.painter().circle_filled(
            dot_r.center(),
            3.0,
            if nvapi_ok { POSITIVE } else { TEXT_MUTED },
        );
    });

    egui::Frame::new()
        .fill(BG_GROUND)
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            if view.new_profile_open {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut view.new_profile_name)
                            .hint_text("New cooling profile name")
                            .desired_width(180.0),
                    );
                    if theme::primary_button(ui, "Create").clicked()
                        && !view.new_profile_name.trim().is_empty()
                    {
                        client.send_and_refresh(IpcRequest::CreateCoolingProfile(
                            view.new_profile_name.trim().to_string(),
                        ));
                        view.new_profile_name.clear();
                        view.new_profile_open = false;
                        *mutated = true;
                    }
                    if theme::secondary_button(ui, "Cancel").clicked() {
                        view.new_profile_open = false;
                    }
                });
                ui.add_space(12.0);
            }

            if state.cooling.fans.is_empty() {
                theme::panel_frame().show(ui, |ui| {
                    ui.label(theme::semibold("No fan controllers detected", 13.5, TEXT_PRIMARY));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "RRGB automatically detects NVIDIA GPU fans via NVAPI and USB fan hubs (Corsair Commander Core, NZXT).",
                        )
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    );
                });
                return;
            }

            let gap = 12.0;
            let avail_w = (ui.available_width() - 6.0).max(260.0);
            let cols = if avail_w >= 960.0 {
                3
            } else if avail_w >= 580.0 {
                2
            } else {
                1
            };
            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
                .floor()
                .max(240.0);

            let fans_snap = state.cooling.fans.clone();
            let curves_snap = state.config.fan_curves.clone();

            egui::ScrollArea::vertical()
                .id_salt("cooling_cards_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for row in fans_snap.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for fan in row {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(card_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        draw_fan_card(
                                            ui,
                                            fan,
                                            card_w,
                                            &curves_snap,
                                            view,
                                            client,
                                            mutated,
                                        );
                                    },
                                );
                            }
                        });
                        ui.add_space(gap);
                    }
                });
        });

    draw_curve_modal(ctx, state, view, client, mutated);
    draw_appearance_modal(ctx, view, client, mutated);
}

#[allow(clippy::too_many_arguments)]
fn draw_fan_card(
    ui: &mut Ui,
    fan: &FanChannelSnapshot,
    card_w: f32,
    curves: &[FanCurveConfig],
    view: &mut CoolingViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    let accent = fan_accent(fan);
    let expanded = view.expanded_fans.contains(&fan.id);
    let title = theme::short_fan_title(&fan.name, &fan.source, fan.settings.display_name.as_deref());
    let is_auto = matches!(fan.mode, FanControlMode::Auto);

    let mode_label = match &fan.mode {
        FanControlMode::Auto => "Auto".to_string(),
        FanControlMode::Fixed { duty_pct } => format!("Fixed {duty_pct:.0}%"),
        FanControlMode::Curve { curve_id } => curves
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

    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            let inner_w = (card_w - 28.0).max(180.0);
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);

            // Row 1: Title + compact icon controls
            let actions_w = if fan.controllable { 112.0 } else { 56.0 };
            let title_w = (inner_w - actions_w - 6.0).max(70.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(title_w, 26.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(theme::semibold(&title, 14.0, TEXT_PRIMARY)).truncate(),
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
                    if icon_button(ui, chev, TEXT_MUTED, "Offsets & manual override").clicked() {
                        if expanded {
                            view.expanded_fans.remove(&fan.id);
                        } else {
                            view.expanded_fans.insert(fan.id.clone());
                        }
                    }
                    if icon_button(ui, IconKind::Customize, TEXT_MUTED, "Rename & appearance")
                        .clicked()
                    {
                        view.appearance_modal = Some(AppearanceModalState {
                            fan_id: fan.id.clone(),
                            display_name: title.clone(),
                            accent_hex: if fan.settings.accent_color.eq_ignore_ascii_case("#009bde")
                                || fan.settings.accent_color.eq_ignore_ascii_case("#e07234")
                                || fan.settings.accent_color.eq_ignore_ascii_case("#e07a3d")
                            {
                                "#4f8cff".into()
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
                            "Auto-calibrate stall & start speeds",
                        )
                        .clicked()
                        {
                            client.send_and_refresh(IpcRequest::CalibrateFan(fan.id.clone()));
                            *mutated = true;
                        }
                        if icon_button(ui, IconKind::Curve, TEXT_SECONDARY, "Edit fan curve")
                            .clicked()
                        {
                            open_curve_modal(fan, &title, curves, view);
                        }
                    }
                });
            });

            // Row 2: Subtitle
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{} · {} · {}", fan.source, mode_label, sensor_short))
                        .size(11.5)
                        .color(TEXT_MUTED),
                )
                .truncate(),
            );

            ui.add_space(10.0);

            // Row 3: Telemetry — RPM + Ring gauge
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let rpm_txt = fan
                            .rpm
                            .map(theme::format_rpm)
                            .unwrap_or_else(|| "—".into());
                        ui.label(theme::semibold(rpm_txt, 25.0, TEXT_PRIMARY));
                        ui.vertical(|ui| {
                            ui.add_space(9.0);
                            ui.label(RichText::new("RPM").size(11.0).color(TEXT_MUTED));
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

            ui.add_space(10.0);

            // Row 4: Recessed RPM sparkline
            if fan.calibrating {
                egui::Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(10, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w - 20.0);
                        ui.label(
                            RichText::new(
                                fan.calibration_stage
                                    .as_deref()
                                    .unwrap_or("Calibrating fan speeds..."),
                            )
                            .size(12.0)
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

            // Row 5 (Optional): Expanded drawer
            if expanded {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                if let FanControlMode::Curve { curve_id } = &fan.mode {
                    if let Some(curve) = curves.iter().find(|c| &c.id == curve_id) {
                        draw_mini_curve_preview(ui, inner_w, curve, fan.active_sensor_temp, accent);
                        ui.add_space(10.0);
                    }
                }

                let mut settings = fan.settings.clone();
                let mut changed = false;

                egui::Grid::new(format!("fan_offsets_{}", fan.id))
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Start speed").size(11.5).color(TEXT_SECONDARY));
                        ui.label(RichText::new("Stall speed").size(11.5).color(TEXT_SECONDARY));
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

                        ui.label(RichText::new("Speed offset").size(11.5).color(TEXT_SECONDARY));
                        ui.label(RichText::new("Temp offset").size(11.5).color(TEXT_SECONDARY));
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
                ui.horizontal(|ui| {
                    changed |= theme::toggle_switch(ui, &mut settings.manual_enabled).changed();
                    ui.label(RichText::new("Manual control").size(12.0).color(TEXT_PRIMARY));
                });

                if changed {
                    client.send_and_refresh(IpcRequest::UpdateFanSettings {
                        fan_id: fan.id.clone(),
                        settings,
                    });
                    *mutated = true;
                }
            }
        });
}

fn open_curve_modal(
    fan: &FanChannelSnapshot,
    title: &str,
    curves: &[FanCurveConfig],
    view: &mut CoolingViewState,
) {
    let (preset_id, fixed_mode, fixed_duty, curve) = match &fan.mode {
        FanControlMode::Curve { curve_id } => {
            let c = curves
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
            let c = curves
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
    let size = Vec2::splat(50.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = 21.0;

    painter.circle_stroke(center, radius, Stroke::new(3.0_f32, BG_CONTROL));

    let (frac, arc_col) = match duty_pct {
        Some(d) => ((d / 100.0).clamp(0.0, 1.0), accent),
        None => (
            temp_c.map(|t| (t / 95.0).clamp(0.0, 1.0)).unwrap_or(0.0),
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150),
        ),
    };

    let segs = 36;
    let active_segs = ((segs as f32) * frac).round() as usize;
    if active_segs >= 1 {
        let mut pts = Vec::with_capacity(active_segs + 1);
        for i in 0..=active_segs {
            let a =
                -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * std::f32::consts::TAU;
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
        Pos2::new(center.x, center.y - 5.0),
        egui::Align2::CENTER_CENTER,
        top_text,
        FontId::new(11.5, theme::semibold_family()),
        TEXT_PRIMARY,
    );
    let bot_text = duty_pct
        .map(|d| format!("{d:.0}%"))
        .unwrap_or_else(|| "Auto".into());
    painter.text(
        Pos2::new(center.x, center.y + 7.5),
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
    let size = Vec2::new(width, 40.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        BG_WELL,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    if history.len() < 2 {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Collecting telemetry...",
            FontId::proportional(11.0),
            TEXT_MUTED,
        );
        return;
    }

    let mid_y = rect.center().y;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 6.0, mid_y),
            Pos2::new(rect.right() - 6.0, mid_y),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
    );

    let max_rpm = (*history.iter().max().unwrap_or(&1500)).max(1500) as f32;
    let n = history.len();
    let pad_x = 6.0;
    let pad_y = 6.0;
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
            let fill =
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), wash_alpha);
            for win in pts.windows(2) {
                let poly = vec![
                    win[0],
                    win[1],
                    Pos2::new(win[1].x, rect.bottom() - pad_y),
                    Pos2::new(win[0].x, rect.bottom() - pad_y),
                ];
                painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
            }
            painter.add(Shape::line(pts, Stroke::new(1.6_f32, accent)));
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
    let size = Vec2::new(width, 46.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        BG_WELL,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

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
    client: &DaemonClient,
    mutated: &mut bool,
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
        .default_size([600.0, 440.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let temp_sensors: Vec<_> = state
                .cooling
                .sensors
                .iter()
                .filter(|s| s.kind == SensorKind::Temperature)
                .collect();

            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Sensor").size(11.5).color(TEXT_SECONDARY));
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
                        .width(175.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    modal.curve.sensor_ids.is_empty(),
                                    "Max of all sensors",
                                )
                                .clicked()
                            {
                                modal.curve.sensor_ids.clear();
                                modal.curve.aggregation = SensorAggregation::Max;
                            }
                            for s in &temp_sensors {
                                let selected = modal.curve.sensor_ids.len() == 1
                                    && modal.curve.sensor_ids[0] == s.id;
                                if ui
                                    .selectable_label(
                                        selected,
                                        format!("{} ({:.0}°C)", s.name, s.value),
                                    )
                                    .clicked()
                                {
                                    modal.curve.sensor_ids = vec![s.id.clone()];
                                }
                            }
                        });
                });

                ui.add_space(10.0);

                ui.vertical(|ui| {
                    ui.label(RichText::new("Preset").size(11.5).color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    let preset_text = if modal.fixed_mode {
                        "Fixed speed".to_string()
                    } else {
                        modal.curve.name.clone()
                    };
                    egui::ComboBox::from_id_salt("modal_preset_combo")
                        .selected_text(preset_text)
                        .width(136.0)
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
                            if ui
                                .selectable_label(modal.fixed_mode, "Fixed speed")
                                .clicked()
                            {
                                modal.fixed_mode = true;
                                modal.selected_preset_id = "__fixed__".into();
                            }
                            if ui
                                .selectable_label(false, "New custom preset...")
                                .clicked()
                            {
                                modal.creating_custom = true;
                            }
                        });
                });

                ui.add_space(10.0);

                if !modal.fixed_mode {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Interpolation").size(11.5).color(TEXT_SECONDARY));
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
                            .desired_width(170.0),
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

            ui.add_space(10.0);

            if modal.fixed_mode {
                egui::Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Slider::new(&mut modal.fixed_duty, 0.0..=100.0)
                                .suffix("%")
                                .text("Fixed duty cycle"),
                        );
                    });
            } else {
                let graph_size = Vec2::new(ui.available_width().max(300.0), 220.0);
                let (rect, resp) = ui.allocate_exact_size(graph_size, Sense::click_and_drag());
                let painter = ui.painter_at(rect);

                painter.rect(
                    rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    BG_WELL,
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                    StrokeKind::Inside,
                );

                let pad_l = 36.0;
                let pad_r = 14.0;
                let pad_t = 14.0;
                let pad_b = 22.0;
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

                let fill = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 28);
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
                    painter.circle_filled(p, 4.8, POSITIVE);
                    let pill_pos = Pos2::new(
                        p.x.clamp(plot.left() + 44.0, plot.right() - 44.0),
                        (p.y - 18.0).max(plot.top() + 12.0),
                    );
                    let pill = Rect::from_center_size(pill_pos, Vec2::new(82.0, 20.0));
                    painter.rect(
                        pill,
                        CornerRadius::same(RADIUS_SMALL),
                        BG_CONTROL,
                        Stroke::new(1.0_f32, BORDER_STRONG),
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

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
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
                    ui.add_space(8.0);
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.hysteresis_c)
                            .range(0.0..=10.0)
                            .prefix("Hysteresis ")
                            .suffix(" °C"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut modal.curve.ramp_up_pct_per_sec)
                            .range(2.0..=50.0)
                            .prefix("Up ")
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

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if theme::secondary_button(ui, "Reset to Auto").clicked() {
                    set_auto = true;
                    close_modal = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary_button(ui, "Apply to fan").clicked() {
                        apply_one = true;
                        close_modal = true;
                    }
                    if theme::secondary_button(ui, "Apply to all").clicked() {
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
        client.send_and_refresh(IpcRequest::SetFanMode {
            fan_id: modal.fan_id.clone(),
            mode: FanControlMode::Auto,
        });
        *mutated = true;
    } else if apply_one || apply_all {
        let mode = if modal.fixed_mode {
            FanControlMode::Fixed {
                duty_pct: modal.fixed_duty,
            }
        } else {
            client.send(IpcRequest::UpsertFanCurve(modal.curve.clone()));
            FanControlMode::Curve {
                curve_id: modal.curve.id.clone(),
            }
        };
        if apply_all {
            client.send_and_refresh(IpcRequest::ApplyFanModeToAll(mode));
        } else {
            client.send_and_refresh(IpcRequest::SetFanMode {
                fan_id: modal.fan_id.clone(),
                mode,
            });
        }
        *mutated = true;
    }

    if close_modal {
        view.curve_modal = None;
    }
}

fn draw_appearance_modal(
    ctx: &egui::Context,
    view: &mut CoolingViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    let Some(modal) = &mut view.appearance_modal else {
        return;
    };

    let mut close = false;
    let mut save = false;

    egui::Window::new(format!("Fan appearance · {}", modal.display_name))
        .collapsible(false)
        .resizable(false)
        .default_size([360.0, 230.0])
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(RichText::new("Display name").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.text_edit_singleline(&mut modal.display_name);

            ui.add_space(10.0);
            ui.label(RichText::new("Accent color").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let rgb = Rgb::from_hex(&modal.accent_hex).unwrap_or(Rgb::new(79, 140, 255));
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

            ui.add_space(10.0);
            ui.label(RichText::new("Sparkline style").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Line, "Line");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Area, "Area");
                ui.selectable_value(&mut modal.sparkline_style, SparklineStyle::Bar, "Bar");
            });

            ui.add_space(14.0);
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
        client.send_and_refresh(IpcRequest::UpdateFanSettings {
            fan_id: modal.fan_id.clone(),
            settings,
        });
        if modal.apply_color_to_all {
            client.send_and_refresh(IpcRequest::ApplyFanAccentToAll(modal.accent_hex.clone()));
        }
        *mutated = true;
    }

    if close {
        view.appearance_modal = None;
    }
}
