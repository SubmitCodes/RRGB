use egui::{Color32, Pos2, RichText, Sense, Shape, Stroke, Ui, Vec2};
use rrgb_core::DaemonStateSnapshot;

pub fn show(ui: &mut Ui, state: &DaemonStateSnapshot) {
    ui.heading("Hardware Monitoring");
    ui.label(
        RichText::new("Live 60-second telemetry history for GPU, liquid cooling, and fan channels.")
            .weak(),
    );
    ui.add_space(10.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.label(RichText::new("Temperature Sensors").strong());
        ui.add_space(6.0);

        if state.cooling.sensors.is_empty() {
            ui.label(RichText::new("No temperature sensors detected yet.").weak());
        } else {
            for s in &state.cooling.sensors {
                let accent = if s.value >= 80.0 {
                    Color32::from_rgb(240, 90, 90)
                } else if s.value >= 65.0 {
                    Color32::from_rgb(240, 185, 75)
                } else {
                    Color32::from_rgb(65, 195, 235)
                };

                egui::Frame::group(ui.style())
                    .fill(Color32::from_rgb(17, 21, 30))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 62)))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&s.name).strong());
                                ui.label(RichText::new(&s.source).weak().small());
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.1} {}", s.value, s.unit))
                                        .strong()
                                        .size(20.0)
                                        .color(accent),
                                );
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Min {:.1}  |  Max {:.1}",
                                        s.min_val, s.max_val
                                    ))
                                    .weak()
                                    .small()
                                    .monospace(),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        draw_float_sparkline(ui, &s.history, 0.0, 100.0, accent);
                    });
                ui.add_space(6.0);
            }
        }

        ui.add_space(12.0);
        ui.label(RichText::new("Fan Speeds (RPM)").strong());
        ui.add_space(6.0);

        for f in &state.cooling.fans {
            let hist_f32: Vec<f32> = f.rpm_history.iter().map(|&r| r as f32).collect();
            let max_v = hist_f32
                .iter()
                .copied()
                .reduce(f32::max)
                .unwrap_or(2000.0)
                .max(1500.0);
            let accent = Color32::from_rgb(80, 200, 145);

            egui::Frame::group(ui.style())
                .fill(Color32::from_rgb(17, 21, 30))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 62)))
                .corner_radius(8.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(f.label()).strong());
                        ui.label(RichText::new(&f.source).weak().small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let rpm = f
                                .rpm
                                .map(|r| format!("{r} RPM"))
                                .unwrap_or_else(|| "-- RPM".into());
                            ui.label(RichText::new(rpm).strong().monospace().color(accent));
                        });
                    });
                    ui.add_space(4.0);
                    draw_float_sparkline(ui, &hist_f32, 0.0, max_v, accent);
                });
            ui.add_space(6.0);
        }
    });
}

fn draw_float_sparkline(ui: &mut Ui, history: &[f32], min_y: f32, max_y: f32, accent: Color32) {
    let size = Vec2::new(ui.available_width().max(200.0), 42.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(13, 16, 23));

    if history.len() < 2 {
        return;
    }
    let span = (max_y - min_y).max(1.0);
    let n = history.len();
    let pts: Vec<Pos2> = history
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = rect.left() + (i as f32 / (n - 1) as f32) * rect.width();
            let y = rect.bottom() - 3.0 - ((v - min_y) / span).clamp(0.0, 1.0) * (rect.height() - 6.0);
            Pos2::new(x, y)
        })
        .collect();
    painter.add(Shape::line(pts, Stroke::new(1.8_f32, accent)));
}
