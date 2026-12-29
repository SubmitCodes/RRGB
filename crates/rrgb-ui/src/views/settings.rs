use crate::client::{DaemonClient, current_ui_rss_bytes};
use egui::{Color32, RichText, Ui};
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

    ui.heading("Settings & Built-in Drivers");
    ui.add_space(8.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Built-in standalone drivers table
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Built-in Native Rust Drivers (100% Standalone)").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Rescan Hardware").clicked() {
                        let _ = client.request(&IpcRequest::RescanDevices);
                        *needs_refresh = true;
                        view.status_banner = Some("Hardware rescan triggered.".into());
                    }
                });
            });
            ui.add_space(4.0);
            egui::Grid::new("drivers_grid")
                .num_columns(4)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Vendor").strong());
                    ui.label(RichText::new("Driver Family").strong());
                    ui.label(RichText::new("Transport").strong());
                    ui.label(RichText::new("Capabilities").strong());
                    ui.end_row();

                    for d in &state.builtin_drivers {
                        ui.label(&d.vendor);
                        ui.label(&d.name);
                        ui.label(RichText::new(&d.transport).weak());
                        ui.label(if d.supports_fans {
                            "RGB + Fans"
                        } else {
                            "RGB"
                        });
                        ui.end_row();
                    }
                });
        });

        ui.add_space(10.0);

        // Optional WLED network strips
        let mut hosts = state.config.wled_hosts.clone();
        let mut wled_changed = false;
        ui.group(|ui| {
            ui.label(RichText::new("WLED Network Strips (UDP DRGB)").strong());
            let mut remove_idx = None;
            for (i, h) in hosts.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{} — {}:{} ({} LEDs)", h.name, h.host, h.port, h.led_count));
                    if ui.small_button("Remove").clicked() {
                        remove_idx = Some(i);
                    }
                });
            }
            if let Some(i) = remove_idx {
                hosts.remove(i);
                wled_changed = true;
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut view.wled_name)
                        .hint_text("Name (e.g. Desk)")
                        .desired_width(120.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut view.wled_ip)
                        .hint_text("IP (192.168.1.50)")
                        .desired_width(130.0),
                );
                ui.add(egui::DragValue::new(&mut view.wled_leds).range(1..=490).suffix(" LEDs"));
                if ui.button("Add WLED").clicked() && !view.wled_ip.trim().is_empty() {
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

        if wled_changed {
            let _ = client.request(&IpcRequest::SetWledHosts(hosts));
            *needs_refresh = true;
        }

        ui.add_space(10.0);

        // Live runtime metrics
        let daemon_mb = state.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
        let ui_mb = current_ui_rss_bytes() as f64 / (1024.0 * 1024.0);
        ui.group(|ui| {
            ui.label(RichText::new("Live Runtime Metrics").strong());
            ui.add_space(4.0);
            egui::Grid::new("metrics_grid")
                .num_columns(2)
                .spacing([24.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Daemon RAM (RSS)");
                    ui.label(RichText::new(format!("{daemon_mb:.1} MB")).monospace());
                    ui.end_row();

                    ui.label("UI Window RAM (RSS)");
                    ui.label(RichText::new(format!("{ui_mb:.1} MB (0 MB when closed)")).monospace());
                    ui.end_row();

                    ui.label("Render Loop FPS");
                    ui.label(
                        RichText::new(format!(
                            "{:.1} / {} FPS",
                            state.metrics.actual_fps, state.metrics.target_fps
                        ))
                        .monospace(),
                    );
                    ui.end_row();

                    ui.label("Active RGB Devices");
                    ui.label(RichText::new(state.metrics.active_devices.to_string()).monospace());
                    ui.end_row();

                    ui.label("Active Fans / Sensors");
                    ui.label(
                        RichText::new(format!(
                            "{} fans | {} sensors",
                            state.metrics.active_fans, state.metrics.active_sensors
                        ))
                        .monospace(),
                    );
                    ui.end_row();
                });
        });

        if let Some(msg) = &view.status_banner {
            ui.add_space(6.0);
            ui.colored_label(Color32::from_rgb(90, 200, 140), msg);
        }

        ui.add_space(10.0);
        if ui
            .button(RichText::new("Stop Background Daemon").color(Color32::from_rgb(235, 110, 110)))
            .clicked()
        {
            let _ = client.request(&IpcRequest::ShutdownDaemon);
            client.disconnect();
            view.status_banner = Some("Daemon shutdown requested (all fans restored to Auto).".into());
        }
    });
}
