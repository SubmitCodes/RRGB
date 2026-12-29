use crate::theme::{
    self, ACCENT, BG_WELL, NEGATIVE, POSITIVE, RADIUS_CONTROL, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING,
};
use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use rrgb_core::{DaemonStateSnapshot, SensorReading};

const SERIES_COLORS: [Color32; 4] = [
    ACCENT,
    POSITIVE,
    Color32::from_rgb(122, 162, 232),
    Color32::from_rgb(209, 162, 92),
];

pub fn show(ui: &mut Ui, state: &DaemonStateSnapshot) {
    theme::page_header(ui, "Monitoring", "60-second thermal and fan speed telemetry");
    ui.add_space(20.0);

    let full_w = (ui.available_width() - 6.0).max(320.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Stat row: clean borderless numeric summary cards
        if !state.cooling.sensors.is_empty() {
            let cols = state.cooling.sensors.len().clamp(1, 4);
            let gap = 16.0;
            let card_w = ((full_w - gap * (cols as f32 - 1.0)) / cols as f32)
                .floor()
                .max(200.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (idx, s) in state.cooling.sensors.iter().enumerate() {
                    let dot_col = SERIES_COLORS[idx % SERIES_COLORS.len()];
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let val_col = if s.value >= 80.0 {
                                NEGATIVE
                            } else if s.value >= 65.0 {
                                WARNING
                            } else {
                                TEXT_PRIMARY
                            };
                            theme::card_frame().show(ui, |ui| {
                                ui.set_min_width(card_w - 36.0);
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.5, dot_col);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&s.name)
                                                .size(13.0)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.add_space(8.0);
                                ui.label(theme::semibold(
                                    format!("{:.1}°{}", s.value, s.unit),
                                    30.0,
                                    val_col,
                                ));
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Min {:.1}°  ·  Max {:.1}°",
                                        s.min_val, s.max_val
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                            });
                        },
                    );
                }
            });
            ui.add_space(16.0);
        }

        // One main unified 60s temperature chart (the bright craft moment)
        if !state.cooling.sensors.is_empty() {
            theme::card_frame().show(ui, |ui| {
                let inner_w = (full_w - 36.0).max(260.0);
                ui.set_min_width(inner_w);
                ui.horizontal(|ui| {
                    ui.label(theme::semibold("Temperature history", 15.0, TEXT_PRIMARY));
                    ui.add_space(6.0);
                    ui.label(RichText::new("Last 60s").size(12.5).color(TEXT_MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (idx, s) in state.cooling.sensors.iter().enumerate().rev() {
                            let col = SERIES_COLORS[idx % SERIES_COLORS.len()];
                            let short = if s.name.contains("Coolant") {
                                "Coolant"
                            } else if s.name.contains("RTX") || s.name.contains("GeForce") {
                                "GPU Core"
                            } else {
                                s.name.as_str()
                            };
                            ui.label(
                                RichText::new(format!("{short}  {:.1}°", s.value))
                                    .monospace()
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                            let (dot_r, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(dot_r.center(), 3.5, col);
                            if idx > 0 {
                                ui.add_space(12.0);
                            }
                        }
                    });
                });
                ui.add_space(12.0);
                draw_multi_temp_chart(ui, inner_w, &state.cooling.sensors);
            });
            ui.add_space(16.0);
        }

        // Clean Fan Speeds Table (varied visual hierarchy beneath the main chart)
        if !state.cooling.fans.is_empty() {
            theme::card_frame().show(ui, |ui| {
                let inner_w = (full_w - 36.0).max(260.0);
                ui.set_min_width(inner_w);
                ui.label(theme::semibold("Fan speeds", 15.0, TEXT_PRIMARY));
                ui.add_space(12.0);

                egui::Grid::new("monitoring_fans_table")
                    .num_columns(4)
                    .min_col_width(110.0)
                    .spacing([28.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Fan").size(12.0).color(TEXT_MUTED));
                        ui.label(RichText::new("Controller").size(12.0).color(TEXT_MUTED));
                        ui.label(RichText::new("Speed").size(12.0).color(TEXT_MUTED));
                        ui.label(RichText::new("Duty").size(12.0).color(TEXT_MUTED));
                        ui.end_row();

                        for f in &state.cooling.fans {
                            let short_name = theme::short_fan_title(
                                &f.name,
                                &f.source,
                                f.settings.display_name.as_deref(),
                            );
                            ui.label(theme::semibold(short_name, 13.0, TEXT_PRIMARY));
                            ui.label(RichText::new(&f.source).size(13.0).color(TEXT_SECONDARY));
                            let rpm = f
                                .rpm
                                .map(|r| format!("{} RPM", theme::format_rpm(r)))
                                .unwrap_or_else(|| "—".into());
                            ui.label(RichText::new(rpm).monospace().size(13.0).color(TEXT_PRIMARY));
                            let duty = f
                                .current_duty_pct
                                .or(f.target_duty_pct)
                                .map(|d| format!("{d:.0}%"))
                                .unwrap_or_else(|| "Auto".into());
                            ui.label(RichText::new(duty).monospace().size(13.0).color(TEXT_SECONDARY));
                            ui.end_row();
                        }
                    });
            });
        }
    });
}

fn draw_multi_temp_chart(ui: &mut Ui, width: f32, sensors: &[SensorReading]) {
    let size = Vec2::new(width.max(240.0), 196.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);

    // Borderless recessed chart surface
    painter.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_WELL);

    let pad_l = 38.0;
    let pad_r = 14.0;
    let pad_t = 14.0;
    let pad_b = 14.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );

    let min_y = 15.0_f32;
    let max_y = 95.0_f32;
    let span = max_y - min_y;

    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 11);
    for deg in [20, 40, 60, 80] {
        let y = plot.bottom() - ((deg as f32 - min_y) / span) * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
        painter.text(
            Pos2::new(plot.left() - 8.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{deg}°"),
            FontId::monospace(10.5),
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

        // Subtle translucent area wash for the lead series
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
        painter.add(Shape::line(pts, Stroke::new(2.0_f32, col)));
    }
}
