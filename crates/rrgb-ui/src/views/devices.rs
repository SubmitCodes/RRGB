use crate::client::DaemonClient;
use crate::theme::{
    self, ACCENT, BG_HOVER, BG_RAISED, NEGATIVE, POSITIVE, RADIUS_CONTROL, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
};
use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Ui, Vec2};
use rrgb_core::{DaemonStateSnapshot, DeviceStatus, IpcRequest, ParamValue, Rgb};

#[derive(Default)]
pub struct DevicesViewState {
    pub selected_device_id: Option<String>,
    pub selected_component_to_add: String,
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

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            theme::page_header(ui, "Devices", "Connected lighting controllers and peripherals");
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::secondary_button(ui, "Rescan hardware").clicked() {
                let _ = client.request(&IpcRequest::RescanDevices);
                *needs_refresh = true;
            }
        });
    });

    ui.add_space(20.0);

    let avail_w = ui.available_width();
    let list_w = (avail_w * 0.35).clamp(260.0, 380.0);
    let inspector_w = (avail_w - list_w - 16.0).max(320.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;

        // Left column: Device list
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, ui.available_height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(list_w - 36.0);
                    ui.label(theme::semibold(
                        format!("Detected ({})", state.devices.len()),
                        13.5,
                        TEXT_SECONDARY,
                    ));
                    ui.add_space(10.0);

                    if state.devices.is_empty() {
                        ui.label(theme::semibold("No supported hardware detected", 13.5, TEXT_PRIMARY));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Close conflicting vendor lighting suites (iCUE, Armoury Crate, MSI Center) and rescan.",
                            )
                            .size(12.5)
                            .color(TEXT_MUTED),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("devices_list_scroll")
                            .show(ui, |ui| {
                                for dev in &state.devices {
                                    let selected = view.selected_device_id.as_deref() == Some(&dev.id);
                                    let row_w = ui.available_width();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 54.0),
                                        Sense::click(),
                                    );
                                    let bg = if selected {
                                        BG_RAISED
                                    } else if resp.hovered() {
                                        BG_HOVER
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    if bg != Color32::TRANSPARENT {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(RADIUS_CONTROL),
                                            bg,
                                        );
                                    }
                                    if selected {
                                        let bar = Rect::from_min_size(
                                            Pos2::new(rect.left() + 3.0, rect.top() + 11.0),
                                            Vec2::new(2.5, rect.height() - 22.0),
                                        );
                                        ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
                                    }

                                    let dot_col = match &dev.status {
                                        DeviceStatus::Running => POSITIVE,
                                        DeviceStatus::Paused => WARNING,
                                        DeviceStatus::Error(_) => NEGATIVE,
                                    };
                                    ui.painter().circle_filled(
                                        Pos2::new(rect.left() + 16.0, rect.top() + 20.0),
                                        3.5,
                                        dot_col,
                                    );
                                    let name_font = if selected {
                                        FontId::new(13.5, theme::semibold_family())
                                    } else {
                                        FontId::proportional(13.5)
                                    };
                                    let max_name_w = (rect.width() - 40.0).max(60.0);
                                    let mut display_name = dev.name.clone();
                                    let mut galley = ui.painter().layout_no_wrap(
                                        display_name.clone(),
                                        name_font.clone(),
                                        TEXT_PRIMARY,
                                    );
                                    if galley.size().x > max_name_w {
                                        while display_name.chars().count() > 4 {
                                            display_name.pop();
                                            let candidate = format!("{display_name}…");
                                            let g = ui.painter().layout_no_wrap(
                                                candidate,
                                                name_font.clone(),
                                                TEXT_PRIMARY,
                                            );
                                            if g.size().x <= max_name_w {
                                                galley = g;
                                                break;
                                            }
                                        }
                                    }
                                    ui.painter().galley(
                                        Pos2::new(
                                            rect.left() + 28.0,
                                            rect.top() + 20.0 - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        TEXT_PRIMARY,
                                    );
                                    ui.painter().text(
                                        Pos2::new(rect.left() + 28.0, rect.top() + 37.0),
                                        egui::Align2::LEFT_CENTER,
                                        format!(
                                            "{}  ·  {:04X}:{:04X}",
                                            dev.vendor, dev.vendor_id, dev.product_id
                                        ),
                                        FontId::monospace(11.0),
                                        TEXT_MUTED,
                                    );

                                    if resp.clicked() {
                                        view.selected_device_id = Some(dev.id.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    }
                });
            },
        );

        // Right column: Selected device inspector
        ui.allocate_ui_with_layout(
            Vec2::new(inspector_w, ui.available_height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                let selected_dev = view
                    .selected_device_id
                    .as_deref()
                    .and_then(|id| state.devices.iter().find(|d| d.id == id));

                let Some(dev) = selected_dev else {
                    theme::card_frame().show(ui, |ui| {
                        ui.set_min_width(inspector_w - 36.0);
                        ui.label(
                            RichText::new("Select a device to inspect its channels and settings")
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                        );
                    });
                    return;
                };

                egui::ScrollArea::vertical()
                    .id_salt("device_inspector_scroll")
                    .show(ui, |ui| {
                        // Device summary card
                        theme::card_frame().show(ui, |ui| {
                            ui.set_min_width(inspector_w - 36.0);
                            ui.label(theme::semibold(&dev.name, 17.0, TEXT_PRIMARY));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}  ·  Driver {}  ·  {:04X}:{:04X}  ·  {} onboard LEDs",
                                    dev.vendor,
                                    dev.driver_name,
                                    dev.vendor_id,
                                    dev.product_id,
                                    dev.led_positions.len()
                                ))
                                .monospace()
                                .size(12.0)
                                .color(TEXT_MUTED),
                            );
                            if let DeviceStatus::Error(err) = &dev.status {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!("Error: {err}"))
                                        .size(13.0)
                                        .color(NEGATIVE),
                                );
                            }
                            if !dev.active_conflicts.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Conflicting process running: {}",
                                        dev.active_conflicts.join(", ")
                                    ))
                                    .size(13.0)
                                    .color(WARNING),
                                );
                            }
                        });

                        // ARGB Channels & connected components
                        if !dev.channels.is_empty() {
                            ui.add_space(16.0);
                            theme::card_frame().show(ui, |ui| {
                                ui.set_min_width(inspector_w - 36.0);
                                ui.label(theme::semibold(
                                    "ARGB channels & LED components",
                                    14.5,
                                    TEXT_PRIMARY,
                                ));
                                ui.add_space(12.0);
                                let total_ch = dev.channels.len();
                                for (ch_idx, ch) in dev.channels.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.label(theme::semibold(&ch.name, 13.5, TEXT_PRIMARY));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} / {} LEDs",
                                                    ch.total_leds, ch.max_leds
                                                ))
                                                .monospace()
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                            );
                                        });
                                    });
                                    ui.add_space(4.0);
                                    for (idx, comp) in ch.assigned_components.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("  {}  ·  {comp}", idx + 1))
                                                    .size(13.0)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.small_button("Remove").clicked() {
                                                        let mut next =
                                                            ch.assigned_components.clone();
                                                        next.remove(idx);
                                                        let _ = client.request(
                                                            &IpcRequest::SetChannelComponents {
                                                                device_id: dev.id.clone(),
                                                                channel_name: ch.name.clone(),
                                                                components: next,
                                                            },
                                                        );
                                                        *needs_refresh = true;
                                                    }
                                                },
                                            );
                                        });
                                    }
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(format!(
                                            "comp_add_{}_{}",
                                            dev.id, ch.name
                                        ))
                                        .selected_text(&view.selected_component_to_add)
                                        .width(240.0)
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
                                        if theme::secondary_button(ui, "Add component").clicked()
                                            && !view.selected_component_to_add.is_empty()
                                        {
                                            let mut next = ch.assigned_components.clone();
                                            next.push(view.selected_component_to_add.clone());
                                            let _ = client.request(
                                                &IpcRequest::SetChannelComponents {
                                                    device_id: dev.id.clone(),
                                                    channel_name: ch.name.clone(),
                                                    components: next,
                                                },
                                            );
                                            *needs_refresh = true;
                                        }
                                    });
                                    if ch_idx + 1 < total_ch {
                                        ui.add_space(12.0);
                                        ui.separator();
                                        ui.add_space(10.0);
                                    }
                                }
                            });
                        }

                        // Lighting settings
                        if !dev.parameters.is_empty() {
                            ui.add_space(16.0);
                            theme::card_frame().show(ui, |ui| {
                                ui.set_min_width(inspector_w - 36.0);
                                ui.label(theme::semibold("Lighting settings", 14.5, TEXT_PRIMARY));
                                ui.add_space(10.0);
                                egui::Grid::new(format!("dev_params_{}", dev.id))
                                    .num_columns(2)
                                    .spacing([24.0, 10.0])
                                    .show(ui, |ui| {
                                        for param in &dev.parameters {
                                            let current = dev
                                                .parameter_values
                                                .get(&param.property)
                                                .cloned()
                                                .or_else(|| param.default.clone())
                                                .unwrap_or_else(|| {
                                                    ParamValue::String(String::new())
                                                });
                                            let lbl = if param.label.is_empty() {
                                                &param.property
                                            } else {
                                                &param.label
                                            };
                                            ui.label(
                                                RichText::new(lbl)
                                                    .size(13.0)
                                                    .color(TEXT_SECONDARY),
                                            )
                                            .on_hover_text(&param.description);

                                            ui.horizontal(|ui| {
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
                                                        ui.label(
                                                            RichText::new(hex)
                                                                .monospace()
                                                                .size(12.0)
                                                                .color(TEXT_MUTED),
                                                        );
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
                                                                ui.selectable_value(
                                                                    &mut sel,
                                                                    opt.clone(),
                                                                    opt,
                                                                );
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
                                            ui.end_row();
                                        }
                                    });
                            });
                        }

                        if !dev.recent_logs.is_empty() {
                            ui.add_space(16.0);
                            theme::card_frame().show(ui, |ui| {
                                ui.set_min_width(inspector_w - 36.0);
                                ui.collapsing(
                                    RichText::new("Driver log").size(13.0).color(TEXT_SECONDARY),
                                    |ui| {
                                        for line in &dev.recent_logs {
                                            ui.label(
                                                RichText::new(line)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                    },
                                );
                            });
                        }
                    });
            },
        );
    });
}
