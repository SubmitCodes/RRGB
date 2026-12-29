use crate::client::{
    DaemonClient, current_ui_rss_bytes, launch_daemon_binary, open_url_in_browser,
};
use crate::theme::{
    self, BG_GROUND, POSITIVE, POSITIVE_BG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
    WARNING_BG,
};
use egui::{Align, Layout, Margin, RichText, Ui, Vec2};
use rrgb_core::{DaemonStateSnapshot, IpcRequest, WledHostConfig};

const PAWNIO_DOWNLOAD_URL: &str = "https://github.com/namazso/PawnIO.Setup/releases/latest";

#[derive(Default)]
pub struct SettingsViewState {
    pub wled_name: String,
    pub wled_ip: String,
    pub wled_leds: u32,
    pub status_banner: Option<String>,
}

pub fn show(
    ui: &mut Ui,
    state: &mut DaemonStateSnapshot,
    view: &mut SettingsViewState,
    client: &DaemonClient,
) {
    if view.wled_leds == 0 {
        view.wled_leds = 60;
    }

    theme::view_toolbar(ui, "Settings", |ui| {
        if theme::secondary_button(ui, "Rescan hardware").clicked() {
            client.send_and_refresh(IpcRequest::RescanDevices);
            view.status_banner = Some("Hardware rescan triggered".into());
        }
        if let Some(ref msg) = view.status_banner {
            ui.add_space(8.0);
            ui.label(RichText::new(msg).size(12.0).color(POSITIVE));
        }
    });

    egui::Frame::new()
        .fill(BG_GROUND)
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            let full_w = (ui.available_width() - 4.0).max(280.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // 1. Hardware Access & SMBus (PawnIO) Status Card
                    theme::panel_frame().show(ui, |ui| {
                        let inner_w = (full_w - 28.0).max(220.0);
                        ui.set_min_width(inner_w);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(theme::semibold("SMBus & RAM Access (PawnIO)", 13.5, TEXT_PRIMARY));
                            ui.add_space(8.0);
                            if state.system.smbus_available {
                                theme::status_badge(ui, "SMBus Active", POSITIVE, POSITIVE_BG);
                            } else if state.system.pawnio_installed {
                                theme::status_badge(ui, "Needs Admin", WARNING, WARNING_BG);
                            } else {
                                theme::status_badge(ui, "Driver Not Installed", WARNING, WARNING_BG);
                            }
                        });
                        ui.add_space(6.0);
                        let desc = if let Some(ref bus) = state.system.smbus_bus_name {
                            format!("Connected to {bus}. Corsair RGB RAM modules are discovered automatically.")
                        } else if !state.system.pawnio_installed {
                            "Install the signed, open-source PawnIO kernel driver to unlock SMBus control for Corsair Vengeance/Dominator RGB RAM and motherboard sensors.".into()
                        } else {
                            state
                                .system
                                .smbus_error
                                .clone()
                                .unwrap_or_else(|| "Restart the background daemon as Administrator so it can open PawnIO.".into())
                        };
                        ui.label(RichText::new(desc).size(12.5).color(TEXT_SECONDARY));

                        if !state.system.detected_ram.is_empty() {
                            ui.add_space(6.0);
                            let ram_summary: Vec<String> = state
                                .system
                                .detected_ram
                                .iter()
                                .map(|r| {
                                    format!(
                                        "{} {} ({} GB)",
                                        r.manufacturer,
                                        r.part_number,
                                        r.size_mb / 1024
                                    )
                                })
                                .collect();
                            ui.label(
                                RichText::new(format!("Detected RAM: {}", ram_summary.join("  ·  ")))
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        }

                        if !state.system.smbus_available {
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                if !state.system.pawnio_installed {
                                    if theme::primary_button(ui, "Download PawnIO Installer").clicked() {
                                        open_url_in_browser(PAWNIO_DOWNLOAD_URL);
                                        view.status_banner =
                                            Some("Opened PawnIO download page".into());
                                    }
                                }
                                if !state.system.daemon_elevated {
                                    if theme::secondary_button(ui, "Restart Daemon as Admin").clicked() {
                                        client.send(IpcRequest::ShutdownDaemon);
                                        std::thread::sleep(std::time::Duration::from_millis(250));
                                        launch_daemon_binary(true);
                                        std::thread::sleep(std::time::Duration::from_millis(600));
                                        client.reconnect_or_launch();
                                        view.status_banner =
                                            Some("Requested elevated daemon restart".into());
                                    }
                                }
                            });
                        }
                    });

                    ui.add_space(14.0);

                    // 2. Two-column responsive row: WLED left, Runtime diagnostics right
                    let stack = full_w < 680.0;
                    let gap = 14.0;
                    let left_w = if stack {
                        full_w
                    } else {
                        ((full_w - gap) * 0.54).floor().max(240.0)
                    };
                    let right_w = if stack {
                        full_w
                    } else {
                        (full_w - gap - left_w).max(220.0)
                    };

                    let mut hosts = state.config.wled_hosts.clone();
                    let mut wled_changed = false;

                    let draw_wled = |ui: &mut Ui,
                                     w: f32,
                                     hosts: &mut Vec<WledHostConfig>,
                                     wled_changed: &mut bool,
                                     view: &mut SettingsViewState| {
                        theme::panel_frame().show(ui, |ui| {
                            ui.set_min_width((w - 28.0).max(180.0));
                            ui.label(theme::semibold("WLED network strips", 13.5, TEXT_PRIMARY));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Stream UDP DRGB frames to ESP8266/ESP32 WLED strips")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(10.0);

                            let mut remove_idx = None;
                            for (i, h) in hosts.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}:{} · {} LEDs",
                                            h.name, h.host, h.port, h.led_count
                                        ))
                                        .monospace()
                                        .size(12.0)
                                        .color(TEXT_PRIMARY),
                                    );
                                    if ui.small_button("Remove").clicked() {
                                        remove_idx = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove_idx {
                                hosts.remove(i);
                                *wled_changed = true;
                            }

                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut view.wled_name)
                                        .hint_text("Name")
                                        .desired_width(96.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut view.wled_ip)
                                        .hint_text("192.168.1.50")
                                        .desired_width(110.0),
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
                                    *wled_changed = true;
                                }
                            });
                        });
                    };

                    let draw_diag = |ui: &mut Ui,
                                     w: f32,
                                     state: &DaemonStateSnapshot,
                                     view: &mut SettingsViewState,
                                     client: &DaemonClient| {
                        let daemon_mb = state.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
                        let ui_mb = current_ui_rss_bytes() as f64 / (1024.0 * 1024.0);
                        theme::panel_frame().show(ui, |ui| {
                            ui.set_min_width((w - 28.0).max(180.0));
                            ui.label(theme::semibold("Runtime", 13.5, TEXT_PRIMARY));
                            ui.add_space(10.0);
                            egui::Grid::new("metrics_grid")
                                .num_columns(2)
                                .spacing([20.0, 7.0])
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Daemon memory")
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("{daemon_mb:.1} MB"))
                                            .monospace()
                                            .size(12.5)
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("UI memory (when open)")
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("{ui_mb:.1} MB"))
                                            .monospace()
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Render cadence")
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{:.1} / {} FPS",
                                            state.metrics.actual_fps, state.metrics.target_fps
                                        ))
                                        .monospace()
                                        .size(12.5)
                                        .color(TEXT_PRIMARY),
                                    );
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Privileges")
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(if state.system.daemon_elevated {
                                            "Administrator"
                                        } else {
                                            "Standard user"
                                        })
                                        .size(12.5)
                                        .color(TEXT_PRIMARY),
                                    );
                                    ui.end_row();
                                });

                            ui.add_space(12.0);
                            if theme::danger_button(ui, "Stop background daemon").clicked() {
                                client.send(IpcRequest::ShutdownDaemon);
                                client.disconnect();
                                view.status_banner =
                                    Some("Daemon stopped and fans restored to Auto".into());
                            }
                        });
                    };

                    if stack {
                        draw_wled(ui, left_w, &mut hosts, &mut wled_changed, view);
                        ui.add_space(14.0);
                        draw_diag(ui, right_w, state, view, client);
                    } else {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| draw_wled(ui, left_w, &mut hosts, &mut wled_changed, view),
                            );
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| draw_diag(ui, right_w, state, view, client),
                            );
                        });
                    }

                    if wled_changed {
                        state.config.wled_hosts = hosts.clone();
                        client.send_and_refresh(IpcRequest::SetWledHosts(hosts));
                    }

                    ui.add_space(14.0);

                    // 3. Built-in native drivers inventory table
                    theme::panel_frame().show(ui, |ui| {
                        let inner_w = (full_w - 28.0).max(220.0);
                        ui.set_min_width(inner_w);
                        ui.label(theme::semibold("Built-in native drivers", 13.5, TEXT_PRIMARY));
                        ui.add_space(10.0);

                        egui::Grid::new("drivers_grid")
                            .num_columns(4)
                            .spacing([22.0, 7.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Vendor").size(11.5).color(TEXT_MUTED));
                                ui.label(RichText::new("Driver family").size(11.5).color(TEXT_MUTED));
                                ui.label(RichText::new("Transport").size(11.5).color(TEXT_MUTED));
                                ui.label(RichText::new("Capabilities").size(11.5).color(TEXT_MUTED));
                                ui.end_row();

                                for d in &state.builtin_drivers {
                                    ui.label(theme::semibold(&d.vendor, 12.5, TEXT_PRIMARY));
                                    ui.label(
                                        RichText::new(&d.name).size(12.5).color(TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(&d.transport)
                                            .monospace()
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(if d.supports_fans {
                                            "RGB · Fans"
                                        } else {
                                            "RGB"
                                        })
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                });
        });
}
