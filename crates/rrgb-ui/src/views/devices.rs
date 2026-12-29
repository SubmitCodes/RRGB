use crate::client::DaemonClient;
use egui::{Color32, RichText, Ui};
use rrgb_core::{
    DaemonStateSnapshot, DeviceStatus, IpcRequest, ParamValue, PluginLoadStatus, Rgb,
};

#[derive(Default)]
pub struct DevicesViewState {
    pub selected_device_id: Option<String>,
    pub selected_component_to_add: String,
    pub show_diagnostics: bool,
}

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    view: &mut DevicesViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    if view.selected_device_id.is_none() {
        view.selected_device_id = state.devices.first().map(|d| d.id.clone());
    }
    if view.selected_component_to_add.is_empty() {
        if let Some(first) = state.available_components.first() {
            view.selected_component_to_add = first.label().to_string();
        }
    }

    ui.columns(2, |cols| {
        // Left column: Device list + plugin diagnostics summary
        cols[0].heading("Connected Devices");
        cols[0].add_space(6.0);

        if state.devices.is_empty() {
            cols[0].group(|ui| {
                ui.label("No matched USB HID devices are active yet.");
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Go to Settings -> Detect Local SignalRGB Folders (or add a custom plugin folder) and click Reload Plugins.",
                    )
                    .weak(),
                );
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt("devices_list")
                .max_height(380.0)
                .show(&mut cols[0], |ui| {
                    for dev in &state.devices {
                        let selected = view.selected_device_id.as_deref() == Some(&dev.id);
                        let (status_label, status_color) = match &dev.status {
                            DeviceStatus::Running => ("OK", Color32::from_rgb(80, 200, 120)),
                            DeviceStatus::Paused => ("PAUSED", Color32::from_rgb(220, 180, 70)),
                            DeviceStatus::Error(_) => ("ERR", Color32::from_rgb(235, 90, 90)),
                        };

                        let resp = ui.selectable_label(
                            selected,
                            format!(
                                "[{}] {}  ({:04X}:{:04X})",
                                status_label, dev.name, dev.vendor_id, dev.product_id
                            ),
                        );
                        if !dev.active_conflicts.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "  Conflict: {}",
                                    dev.active_conflicts.join(", ")
                                ))
                                .color(Color32::from_rgb(235, 165, 70))
                                .small(),
                            );
                        }
                        let _ = status_color;
                        if resp.clicked() {
                            view.selected_device_id = Some(dev.id.clone());
                        }
                    }
                });
        }

        cols[0].add_space(12.0);
        cols[0].separator();
        cols[0].horizontal(|ui| {
            ui.checkbox(&mut view.show_diagnostics, "Show Plugin Scan Diagnostics");
            ui.label(
                RichText::new(format!(
                    "{} HID / {} deferred / {} errors",
                    state.metrics.loaded_plugins,
                    state.metrics.deferred_plugins,
                    state.metrics.failed_plugins
                ))
                .weak()
                .small(),
            );
        });

        if view.show_diagnostics {
            egui::ScrollArea::vertical()
                .id_salt("plugin_diag_list")
                .max_height(200.0)
                .show(&mut cols[0], |ui| {
                    for d in &state.diagnostics {
                        let (tag, col) = match &d.status {
                            PluginLoadStatus::Loaded => ("HID", Color32::from_rgb(90, 195, 130)),
                            PluginLoadStatus::Deferred(_) => {
                                ("DEFERRED", Color32::from_rgb(175, 175, 195))
                            }
                            PluginLoadStatus::Error(_) => ("ERR", Color32::from_rgb(235, 95, 95)),
                        };
                        let label = d
                            .name
                            .as_deref()
                            .or_else(|| d.file_path.file_name().and_then(|n| n.to_str()))
                            .unwrap_or("plugin");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tag).color(col).monospace().small());
                            ui.label(label);
                        });
                    }
                });
        }

        // Right column: Selected device inspector
        cols[1].heading("Device Inspector");
        cols[1].add_space(6.0);

        let selected_dev = view
            .selected_device_id
            .as_deref()
            .and_then(|id| state.devices.iter().find(|d| d.id == id));

        let Some(dev) = selected_dev else {
            cols[1].label(RichText::new("Select a device to inspect its parameters and channels.").weak());
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("device_inspector")
            .show(&mut cols[1], |ui| {
                ui.group(|ui| {
                    ui.label(RichText::new(&dev.name).strong().size(16.0));
                    ui.label(
                        RichText::new(format!(
                            "Type: {} | VID:PID {:04X}:{:04X} | Grid {}x{} | {} LEDs",
                            dev.device_type,
                            dev.vendor_id,
                            dev.product_id,
                            dev.size[0],
                            dev.size[1],
                            dev.led_positions.len()
                        ))
                        .weak(),
                    );
                    if let DeviceStatus::Error(err) = &dev.status {
                        ui.colored_label(Color32::from_rgb(235, 95, 95), format!("Error: {err}"));
                    }
                    if !dev.active_conflicts.is_empty() {
                        ui.colored_label(
                            Color32::from_rgb(235, 175, 70),
                            format!(
                                "Conflicting processes running: {} (may block HID access)",
                                dev.active_conflicts.join(", ")
                            ),
                        );
                    }
                });

                // Channels & Components assignment
                if !dev.channels.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("ARGB Channels & Components").strong());
                    for ch in &dev.channels {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&ch.name).strong());
                                ui.label(
                                    RichText::new(format!(
                                        "({} / {} LEDs)",
                                        ch.total_leds, ch.max_leds
                                    ))
                                    .weak(),
                                );
                            });
                            for (idx, comp) in ch.assigned_components.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(format!("  - {comp}"));
                                    if ui.small_button("Remove").clicked() {
                                        let mut next = ch.assigned_components.clone();
                                        next.remove(idx);
                                        let _ = client.request(&IpcRequest::SetChannelComponents {
                                            device_id: dev.id.clone(),
                                            channel_name: ch.name.clone(),
                                            components: next,
                                        });
                                        *needs_refresh = true;
                                    }
                                });
                            }
                            if !state.available_components.is_empty() {
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt(format!("comp_add_{}", ch.name))
                                        .selected_text(&view.selected_component_to_add)
                                        .show_ui(ui, |ui| {
                                            for c in &state.available_components {
                                                let lbl = c.label().to_string();
                                                ui.selectable_value(
                                                    &mut view.selected_component_to_add,
                                                    lbl.clone(),
                                                    format!("{} ({} LEDs)", lbl, c.led_count),
                                                );
                                            }
                                        });
                                    if ui.button("Add Component").clicked()
                                        && !view.selected_component_to_add.is_empty()
                                    {
                                        let mut next = ch.assigned_components.clone();
                                        next.push(view.selected_component_to_add.clone());
                                        let _ = client.request(&IpcRequest::SetChannelComponents {
                                            device_id: dev.id.clone(),
                                            channel_name: ch.name.clone(),
                                            components: next,
                                        });
                                        *needs_refresh = true;
                                    }
                                });
                            }
                        });
                    }
                }

                // Dynamic ControllableParameters
                if !dev.parameters.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Controllable Parameters").strong());
                    for param in &dev.parameters {
                        let current = dev
                            .parameter_values
                            .get(&param.property)
                            .cloned()
                            .or_else(|| param.default.clone())
                            .unwrap_or_else(|| ParamValue::String(String::new()));

                        ui.horizontal(|ui| {
                            let lbl = if param.label.is_empty() {
                                &param.property
                            } else {
                                &param.label
                            };
                            ui.label(lbl).on_hover_text(&param.description);

                            match param.param_type.to_ascii_lowercase().as_str() {
                                "color" => {
                                    let hex = current.as_str().unwrap_or("#000000");
                                    let rgb = Rgb::from_hex(hex).unwrap_or(Rgb::BLACK);
                                    let mut c = [rgb.r, rgb.g, rgb.b];
                                    if ui.color_edit_button_srgb(&mut c).changed() {
                                        let next_hex = Rgb::new(c[0], c[1], c[2]).to_hex();
                                        let _ = client.request(&IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(next_hex),
                                        });
                                        *needs_refresh = true;
                                    }
                                    ui.label(RichText::new(hex).monospace().weak());
                                }
                                "combobox" => {
                                    let mut sel = current.as_str().unwrap_or("").to_string();
                                    let before = sel.clone();
                                    egui::ComboBox::from_id_salt(format!(
                                        "param_{}_{}",
                                        dev.id, param.property
                                    ))
                                    .selected_text(&sel)
                                    .show_ui(ui, |ui| {
                                        for opt in &param.values {
                                            ui.selectable_value(&mut sel, opt.clone(), opt);
                                        }
                                    });
                                    if sel != before {
                                        let _ = client.request(&IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(sel),
                                        });
                                        *needs_refresh = true;
                                    }
                                }
                                "boolean" => {
                                    let mut b = current.as_bool().unwrap_or(false);
                                    if ui.checkbox(&mut b, "").changed() {
                                        let _ = client.request(&IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::Bool(b),
                                        });
                                        *needs_refresh = true;
                                    }
                                }
                                "number" => {
                                    let mut v = current.as_f64().unwrap_or(0.0);
                                    let min = param.min.unwrap_or(0.0);
                                    let max = param.max.unwrap_or(100.0);
                                    if ui.add(egui::Slider::new(&mut v, min..=max)).changed() {
                                        let _ = client.request(&IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::Number(v),
                                        });
                                        *needs_refresh = true;
                                    }
                                }
                                _ => {
                                    let mut s = current.as_str().unwrap_or("").to_string();
                                    if ui.text_edit_singleline(&mut s).lost_focus() {
                                        let _ = client.request(&IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(s),
                                        });
                                        *needs_refresh = true;
                                    }
                                }
                            }
                        });
                    }
                }

                if !dev.recent_logs.is_empty() {
                    ui.add_space(10.0);
                    ui.collapsing("Recent Plugin Logs", |ui| {
                        for line in &dev.recent_logs {
                            ui.label(RichText::new(line).monospace().small().weak());
                        }
                    });
                }
            });
    });
}
