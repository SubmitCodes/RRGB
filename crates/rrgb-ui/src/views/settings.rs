use crate::client::{DaemonClient, current_ui_rss_bytes};
use crate::theme::{self, POSITIVE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use egui::{Align, Layout, RichText, Ui, Vec2};
use rrgb_core::{DaemonStateSnapshot, IpcRequest, WledHostConfig};

#[derive(Default)]
pub struct SettingsViewState {
    pub wled_name: String,
    pub wled_ip: String,
    pub wled_leds: u32,
    pub status_banner: Option<String>,
}

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    view: &mut SettingsViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    if view.wled_leds == 0 {
        view.wled_leds = 60;
    }

    theme::page_header(
        ui,
        "Settings",
        "Built-in hardware drivers, WLED strips, and runtime diagnostics",
    );
    ui.add_space(20.0);

    let full_w = (ui.available_width() - 6.0).max(320.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Full-width built-in standalone drivers table
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width((full_w - 36.0).max(240.0));
            ui.horizontal(|ui| {
                ui.label(theme::semibold("Built-in native drivers", 15.0, TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::secondary_button(ui, "Rescan hardware").clicked() {
                        let _ = client.request(&IpcRequest::RescanDevices);
                        *needs_refresh = true;
                        view.status_banner = Some("Hardware rescan triggered".into());
                    }
                });
            });
            ui.add_space(12.0);

            egui::Grid::new("drivers_grid")
                .num_columns(4)
                .spacing([28.0, 9.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Vendor").size(12.0).color(TEXT_MUTED));
                    ui.label(RichText::new("Driver family").size(12.0).color(TEXT_MUTED));
                    ui.label(RichText::new("Transport").size(12.0).color(TEXT_MUTED));
                    ui.label(RichText::new("Capabilities").size(12.0).color(TEXT_MUTED));
                    ui.end_row();

                    for d in &state.builtin_drivers {
                        ui.label(theme::semibold(&d.vendor, 13.0, TEXT_PRIMARY));
                        ui.label(RichText::new(&d.name).size(13.0).color(TEXT_SECONDARY));
                        ui.label(RichText::new(&d.transport).monospace().size(12.0).color(TEXT_MUTED));
                        ui.label(
                            RichText::new(if d.supports_fans { "RGB · Fans" } else { "RGB" })
                                .size(12.5)
                                .color(TEXT_SECONDARY),
                        );
                        ui.end_row();
                    }
                });
        });

        ui.add_space(16.0);

        // Balanced full-width 2-column row: WLED left, Runtime diagnostics right
        let gap = 16.0;
        let left_w = ((full_w - gap) * 0.54).floor().max(260.0);
        let right_w = (full_w - gap - left_w).max(240.0);

        let mut hosts = state.config.wled_hosts.clone();
        let mut wled_changed = false;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    theme::card_frame().show(ui, |ui| {
                        ui.set_min_width((left_w - 36.0).max(200.0));
                        ui.label(theme::semibold("WLED network strips", 15.0, TEXT_PRIMARY));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Stream UDP DRGB frames to ESP8266/ESP32 WLED controllers")
                                .size(12.5)
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(12.0);

                        let mut remove_idx = None;
                        for (i, h) in hosts.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}  ·  {}:{}  ·  {} LEDs",
                                        h.name, h.host, h.port, h.led_count
                                    ))
                                    .monospace()
                                    .size(12.5)
                                    .color(TEXT_PRIMARY),
                                );
                                if ui.small_button("Remove").clicked() {
                                    remove_idx = Some(i);
                                }
                            });
                        }
                        if let Some(i) = remove_idx {
                            hosts.remove(i);
                            wled_changed = true;
                        }

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut view.wled_name)
                                    .hint_text("Name")
                                    .desired_width(110.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut view.wled_ip)
                                    .hint_text("192.168.1.50")
                                    .desired_width(120.0),
                            );
                            ui.add(
                                egui::DragValue::new(&mut view.wled_leds)
                                    .range(1..=490)
                                    .suffix(" LEDs"),
                            );
                            if theme::secondary_button(ui, "Add host").clicked()
                                && !view.wled_ip.trim().is_empty()
                            {
                                let name = if view.wled_name.trim().is_empty() {
                                    format!("WLED {}", view.wled_ip.trim())
                                } else {
                                    view.wled_name.trim().to_string()
                                };
                                hosts.push(WledHostConfig {
                                    name,
                                    host: view.wled_ip.trim().to_string(),
                                    port: 21324,
                                    led_count: view.wled_leds,
                                });
                                view.wled_name.clear();
                                view.wled_ip.clear();
                                wled_changed = true;
                            }
                        });
                    });
                },
            );

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    let daemon_mb = state.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
                    let ui_mb = current_ui_rss_bytes() as f64 / (1024.0 * 1024.0);
                    theme::card_frame().show(ui, |ui| {
                        ui.set_min_width((right_w - 36.0).max(200.0));
                        ui.label(theme::semibold("Runtime diagnostics", 15.0, TEXT_PRIMARY));
                        ui.add_space(12.0);
                        egui::Grid::new("metrics_grid")
                            .num_columns(2)
                            .spacing([24.0, 9.0])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Daemon memory")
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("{daemon_mb:.1} MB"))
                                        .monospace()
                                        .size(13.0)
                                        .color(TEXT_PRIMARY),
                                );
                                ui.end_row();

                                ui.label(
                                    RichText::new("UI window memory")
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("{ui_mb:.1} MB (0 MB closed)"))
                                        .monospace()
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.end_row();

                                ui.label(
                                    RichText::new("Render loop")
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{:.1} / {} FPS",
                                        state.metrics.actual_fps, state.metrics.target_fps
                                    ))
                                    .monospace()
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                                );
                                ui.end_row();

                                ui.label(
                                    RichText::new("Active hardware")
                                        .size(13.0)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} devices · {} fans · {} sensors",
                                        state.metrics.active_devices,
                                        state.metrics.active_fans,
                                        state.metrics.active_sensors
                                    ))
                                    .monospace()
                                    .size(12.5)
                                    .color(TEXT_PRIMARY),
                                );
                                ui.end_row();
                            });

                        if let Some(msg) = &view.status_banner {
                            ui.add_space(10.0);
                            ui.label(RichText::new(msg).size(12.5).color(POSITIVE));
                        }

                        ui.add_space(14.0);
                        if theme::danger_button(ui, "Stop background daemon").clicked() {
                            let _ = client.request(&IpcRequest::ShutdownDaemon);
                            client.disconnect();
                            view.status_banner =
                                Some("Daemon stopped and fans restored to Auto".into());
                        }
                    });
                },
            );
        });

        if wled_changed {
            let _ = client.request(&IpcRequest::SetWledHosts(hosts));
            *needs_refresh = true;
        }
    });
}
