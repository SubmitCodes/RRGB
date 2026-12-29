use crate::client::{DaemonClient, current_ui_rss_bytes};
use egui::{Color32, RichText, Ui};
use rrgb_core::{AppConfig, DaemonStateSnapshot, IpcRequest};
use std::path::PathBuf;

#[derive(Default)]
pub struct SettingsViewState {
    pub new_plugin_dir: String,
    pub new_component_dir: String,
    pub status_banner: Option<String>,
}

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    view: &mut SettingsViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    ui.heading("Settings & Diagnostics");
    ui.add_space(8.0);

    let mut plugin_dirs = state.config.plugin_dirs.clone();
    let mut component_dirs = state.config.component_dirs.clone();
    let mut dirs_changed = false;

    ui.group(|ui| {
        ui.label(RichText::new("SignalRGB-Compatible Plugin & Component Sources").strong());
        ui.label(
            RichText::new(
                "RRGB does not bundle proprietary third-party plugins. Point it at any local or community plugin directory.",
            )
            .weak(),
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            if ui.button("Detect Local SignalRGB Folders").clicked() {
                let (det_p, det_c) = AppConfig::detect_local_signalrgb_dirs();
                if det_p.is_empty() && det_c.is_empty() {
                    view.status_banner = Some("No local SignalRGB installation detected.".into());
                } else {
                    for p in det_p {
                        if !plugin_dirs.contains(&p) {
                            plugin_dirs.push(p);
                        }
                    }
                    for c in det_c {
                        if !component_dirs.contains(&c) {
                            component_dirs.push(c);
                        }
                    }
                    dirs_changed = true;
                    view.status_banner = Some("Detected local SignalRGB directories and reloaded plugins.".into());
                }
            }
            if ui.button("Reload Plugins Now").clicked() {
                let _ = client.request(&IpcRequest::ReloadPlugins);
                *needs_refresh = true;
                view.status_banner = Some("Plugin scan triggered.".into());
            }
        });

        if let Some(msg) = &view.status_banner {
            ui.colored_label(Color32::from_rgb(90, 200, 140), msg);
        }

        ui.add_space(8.0);
        ui.label(RichText::new("Plugin Directories (.js)").strong());
        let mut remove_p = None;
        for (i, dir) in plugin_dirs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(dir.display().to_string());
                if ui.small_button("Remove").clicked() {
                    remove_p = Some(i);
                }
            });
        }
        if let Some(i) = remove_p {
            plugin_dirs.remove(i);
            dirs_changed = true;
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut view.new_plugin_dir);
            if ui.button("Add Plugin Dir").clicked() && !view.new_plugin_dir.trim().is_empty() {
                plugin_dirs.push(PathBuf::from(view.new_plugin_dir.trim()));
                view.new_plugin_dir.clear();
                dirs_changed = true;
            }
        });

        ui.add_space(8.0);
        ui.label(RichText::new("Component Directories (.json)").strong());
        let mut remove_c = None;
        for (i, dir) in component_dirs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(dir.display().to_string());
                if ui.small_button("Remove").clicked() {
                    remove_c = Some(i);
                }
            });
        }
        if let Some(i) = remove_c {
            component_dirs.remove(i);
            dirs_changed = true;
        }
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut view.new_component_dir);
            if ui.button("Add Component Dir").clicked() && !view.new_component_dir.trim().is_empty() {
                component_dirs.push(PathBuf::from(view.new_component_dir.trim()));
                view.new_component_dir.clear();
                dirs_changed = true;
            }
        });
    });

    if dirs_changed {
        let _ = client.request(&IpcRequest::SetPluginDirs {
            plugin_dirs,
            component_dirs,
        });
        *needs_refresh = true;
    }

    ui.add_space(12.0);

    // Live memory & performance diagnostics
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

                ui.label("Active HID Devices");
                ui.label(RichText::new(state.metrics.active_devices.to_string()).monospace());
                ui.end_row();

                ui.label("Plugins Indexed");
                ui.label(
                    RichText::new(format!(
                        "{} HID | {} deferred | {} errors",
                        state.metrics.loaded_plugins,
                        state.metrics.deferred_plugins,
                        state.metrics.failed_plugins
                    ))
                    .monospace(),
                );
                ui.end_row();

                ui.label("LED Components Loaded");
                ui.label(RichText::new(state.metrics.loaded_components.to_string()).monospace());
                ui.end_row();
            });
    });

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new("Stop Background Daemon").color(Color32::from_rgb(235, 110, 110)))
            .clicked()
        {
            let _ = client.request(&IpcRequest::ShutdownDaemon);
            client.disconnect();
            view.status_banner = Some("Daemon shutdown requested.".into());
        }
    });
}
