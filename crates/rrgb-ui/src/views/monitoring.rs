use crate::theme::{
    self, ACCENT, BG_GROUND, BG_WELL, BORDER_SUBTLE, NEGATIVE, POSITIVE, RADIUS_CONTROL,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use egui::{
    Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2,
};
use rrgb_core::{DaemonStateSnapshot, SensorReading};

const SERIES_COLORS: [Color32; 4] = [
    ACCENT,
    POSITIVE,
    Color32::from_rgb(245, 158, 11),
    Color32::from_rgb(167, 139, 250),
];

pub fn show(ui: &mut Ui, state: &DaemonStateSnapshot) {
    theme::view_toolbar(ui, "Monitoring", |ui| {
        ui.label(
            RichText::new(format!(
                "{} sensors · {} fans · 60s window",
                state.cooling.sensors.len(),
                state.cooling.fans.len()
            ))
            .monospace()
            .size(11.5)
            .color(TEXT_MUTED),
        );
    });

    egui::Frame::new()
        .fill(BG_GROUND)
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            let full_w = (ui.available_width() - 4.0).max(280.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Main unified 60s thermal trend chart with inline live legend
                    if !state.cooling.sensors.is_empty() {
                        theme::panel_frame().show(ui, |ui| {
                            let inner_w = (full_w - 28.0).max(240.0);
                            ui.set_min_width(inner_w);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(theme::semibold("Temperatures", 13.5, TEXT_PRIMARY));
                                ui.add_space(12.0);
                                for (idx, s) in state.cooling.sensors.iter().enumerate() {
                                    let col = SERIES_COLORS[idx % SERIES_COLORS.len()];
                                    let short = short_sensor_label(&s.name);
                                    let val_col = if s.value >= 80.0 {
                                        NEGATIVE
                                    } else if s.value >= 65.0 {
                                        WARNING
                                    } else {
                                        TEXT_PRIMARY
                                    };
                                    let (dr, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 3.2, col);
                                    ui.label(RichText::new(short).size(12.0).color(TEXT_SECONDARY));
                                    ui.label(
                                        RichText::new(format!("{:.1}°{}", s.value, s.unit))
                                            .monospace()
                                            .size(12.5)
                                            .color(val_col),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "({:.0}–{:.0}°)",
                                            s.min_val, s.max_val
                                        ))
                                        .monospace()
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                    );
                                    ui.add_space(12.0);
                                }
                            });
                            ui.add_space(10.0);
                            draw_multi_temp_chart(ui, inner_w, &state.cooling.sensors);
                        });
                        ui.add_space(14.0);
                    }

                    // Clean Fan Speeds Table
                    if !state.cooling.fans.is_empty() {
                        theme::panel_frame().show(ui, |ui| {
                            let inner_w = (full_w - 28.0).max(240.0);
                            ui.set_min_width(inner_w);
                            ui.label(theme::semibold("Fan telemetry", 13.5, TEXT_PRIMARY));
                            ui.add_space(10.0);

                            egui::Grid::new("monitoring_fans_table")
                                .num_columns(4)
                                .min_col_width((inner_w / 4.6).clamp(80.0, 180.0))
                                .spacing([20.0, 8.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Fan").size(11.5).color(TEXT_MUTED));
                                    ui.label(
                                        RichText::new("Controller").size(11.5).color(TEXT_MUTED),
                                    );
                                    ui.label(RichText::new("Speed").size(11.5).color(TEXT_MUTED));
                                    ui.label(RichText::new("Control").size(11.5).color(TEXT_MUTED));
                                    ui.end_row();

                                    for f in &state.cooling.fans {
                                        let short_name = theme::short_fan_title(
                                            &f.name,
                                            &f.source,
                                            f.settings.display_name.as_deref(),
                                        );
                                        ui.label(theme::semibold(short_name, 12.5, TEXT_PRIMARY));
                                        ui.label(
                                            RichText::new(&f.source)
                                                .size(12.5)
                                                .color(TEXT_SECONDARY),
                                        );
                                        let rpm = f
                                            .rpm
                                            .map(|r| format!("{} RPM", theme::format_rpm(r)))
                                            .unwrap_or_else(|| "—".into());
                                        ui.label(
                                            RichText::new(rpm)
                                                .monospace()
                                                .size(12.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                        let duty = f
                                            .current_duty_pct
                                            .or(f.target_duty_pct)
                                            .map(|d| format!("{d:.0}%"))
                                            .unwrap_or_else(|| "Auto".into());
                                        ui.label(
                                            RichText::new(duty)
                                                .monospace()
                                                .size(12.5)
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    } else if state.cooling.sensors.is_empty() {
                        theme::panel_frame().show(ui, |ui| {
                            ui.label(
                                RichText::new("Waiting for hardware sensors and fan controllers...")
                                    .size(13.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    }
                });
        });
}

fn short_sensor_label(name: &str) -> &str {
    if name.contains("Coolant") {
        "Coolant"
    } else if name.contains("RTX") || name.contains("GeForce") || name.contains("GPU") {
        "GPU Core"
    } else {
        name
    }
}

fn draw_multi_temp_chart(ui: &mut Ui, width: f32, sensors: &[SensorReading]) {
    let size = Vec2::new(width.max(220.0), 210.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        BG_WELL,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let pad_l = 36.0;
    let pad_r = 12.0;
    let pad_t = 12.0;
    let pad_b = 14.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );

    let min_y = 15.0_f32;
    let max_y = 95.0_f32;
    let span = max_y - min_y;

    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    for deg in [20, 40, 60, 80] {
        let y = plot.bottom() - ((deg as f32 - min_y) / span) * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{deg}°"),
            FontId::monospace(10.0),
            TEXT_MUTED,
        );
    }

    for (idx, s) in sensors.iter().enumerate() {
        if s.history.len() < 2 {
            continue;
        }
        let col = SERIES_COLORS[idx % SERIES_COLORS.len()];
        let n = s.history.len();
        let pts: Vec<Pos2> = s
            .history
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = plot.left() + (i as f32 / (n - 1) as f32) * plot.width();
                let y = plot.bottom() - ((v - min_y) / span).clamp(0.0, 1.0) * plot.height();
                Pos2::new(x, y)
            })
            .collect();

        if idx == 0 {
            let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 20);
            for win in pts.windows(2) {
                let poly = vec![
                    win[0],
                    win[1],
                    Pos2::new(win[1].x, plot.bottom()),
                    Pos2::new(win[0].x, plot.bottom()),
                ];
                painter.add(Shape::convex_polygon(poly, fill, Stroke::NONE));
            }
        }
        painter.add(Shape::line(pts, Stroke::new(1.8_f32, col)));
    }

    // Hover inspection crosshair
    if let Some(hover_pos) = resp.hover_pos() {
        if plot.contains(hover_pos) {
            let t = ((hover_pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
            painter.line_segment(
                [Pos2::new(hover_pos.x, plot.top()), Pos2::new(hover_pos.x, plot.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(238, 242, 247, 70)),
            );
            let mut tip_lines = Vec::new();
            for (idx, s) in sensors.iter().enumerate() {
                if s.history.len() >= 2 {
                    let i = ((s.history.len() - 1) as f32 * t).round() as usize;
                    let v = s.history[i.min(s.history.len() - 1)];
                    let y = plot.bottom() - ((v - min_y) / span).clamp(0.0, 1.0) * plot.height();
                    let col = SERIES_COLORS[idx % SERIES_COLORS.len()];
                    painter.circle_filled(Pos2::new(hover_pos.x, y), 3.5, col);
                    tip_lines.push(format!("{}: {:.1}°{}", short_sensor_label(&s.name), v, s.unit));
                }
            }
            if !tip_lines.is_empty() {
                let txt = tip_lines.join("  ·  ");
                let g = painter.layout_no_wrap(txt, FontId::monospace(10.5), TEXT_PRIMARY);
                let box_w = g.size().x + 12.0;
                let box_x = (hover_pos.x + 8.0)
                    .min(plot.right() - box_w - 4.0)
                    .max(plot.left() + 4.0);
                let pill = Rect::from_min_size(
                    Pos2::new(box_x, plot.top() + 4.0),
                    Vec2::new(box_w, g.size().y + 8.0),
                );
                painter.rect(
                    pill,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(15, 17, 21, 225),
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                    StrokeKind::Inside,
                );
                painter.galley(Pos2::new(pill.left() + 6.0, pill.top() + 4.0), g, TEXT_PRIMARY);
            }
        }
    }
}
