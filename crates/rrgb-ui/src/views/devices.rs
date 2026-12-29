use crate::client::{DaemonClient, launch_daemon_binary, open_url_in_browser};
use crate::icons::{IconKind, icon_button, paint_icon};
use crate::theme::{
    self, ACCENT, ACCENT_BORDER, ACCENT_FILL, BG_CONTROL, BG_GROUND, BG_SHELL,
    BG_SURFACE, BG_WELL, BORDER_STRONG, BORDER_SUBTLE, NEGATIVE, POSITIVE, POSITIVE_BG,
    RADIUS_CONTROL, RADIUS_PANEL, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, WARNING,
    WARNING_BG,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use rrgb_core::{
    CanvasFrame, DaemonStateSnapshot, DeviceSnapshot, DeviceStatus, IpcRequest, ParamValue, Rgb,
};
use std::collections::HashSet;

const PAWNIO_DOWNLOAD_URL: &str = "https://github.com/namazso/PawnIO.Setup/releases/latest";

const QUICK_SWATCHES: [(&str, [u8; 3]); 8] = [
    ("White", [255, 255, 255]),
    ("Warm", [255, 200, 140]),
    ("Cobalt", [79, 140, 255]),
    ("Cyan", [34, 211, 238]),
    ("Emerald", [52, 211, 153]),
    ("Amber", [245, 158, 11]),
    ("Coral", [248, 113, 113]),
    ("Violet", [167, 139, 250]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceSelection {
    Connected(String),
    RamSetup,
}

#[derive(Default)]
pub struct DevicesViewState {
    pub selection: Option<DeviceSelection>,
    pub open_picker_channels: HashSet<String>,
    pub show_diagnostics: bool,
    pub status_toast: Option<String>,
}

fn sample_device_ribbon(
    dev: &DeviceSnapshot,
    canvas: &CanvasFrame,
    brightness: f32,
    paused: bool,
) -> Vec<Rgb> {
    let samples = 16usize;
    if paused || !dev.placement.enabled {
        return vec![Rgb::new(28, 32, 40); samples];
    }
    if dev
        .parameter_values
        .get("LightingMode")
        .and_then(|v| v.as_str())
        == Some("Forced")
    {
        let hex = dev
            .parameter_values
            .get("forcedColor")
            .and_then(|v| v.as_str())
            .unwrap_or("#4f8cff");
        let c = Rgb::from_hex(hex).unwrap_or(Rgb::new(79, 140, 255)).scale(brightness);
        return vec![c; samples];
    }

    let mut out = Vec::with_capacity(samples);
    if !dev.led_positions.is_empty() {
        let n = dev.led_positions.len();
        for i in 0..samples {
            let idx = (i * n) / samples;
            let pos = dev.led_positions[idx.min(n - 1)];
            out.push(canvas.sample_device_led(&dev.placement, dev.size, pos, brightness));
        }
    } else if let Some(first_sub) = dev.subdevices.first() {
        let n = first_sub.led_positions.len().max(1);
        for i in 0..samples {
            let idx = (i * n) / samples;
            let pos = first_sub
                .led_positions
                .get(idx.min(n - 1))
                .copied()
                .unwrap_or([0.0, 0.0]);
            out.push(canvas.sample_device_led(
                &first_sub.placement,
                first_sub.size,
                pos,
                brightness,
            ));
        }
    } else {
        for i in 0..samples {
            let x = (dev.placement.x - 16.0 + (i as f32 / samples as f32) * 32.0)
                .clamp(0.0, 319.0);
            out.push(canvas.sample_clamped(x, dev.placement.y).scale(brightness));
        }
    }
    out
}

fn total_device_leds(dev: &DeviceSnapshot) -> usize {
    let channel_sum: usize = dev.channels.iter().map(|c| c.total_leds as usize).sum();
    dev.led_positions.len() + channel_sum
}

fn short_component_name(label: &str) -> String {
    let lower = label.to_ascii_lowercase();
    if lower.contains("led strip") {
        return "LED Strip".into();
    }
    if lower.contains("aio pump") {
        return "AIO Pump".into();
    }
    if lower.contains("corsair sp/ml") {
        return "Fan (Corsair SP/ML)".into();
    }
    if lower.contains("corsair hd/ll") {
        return "Fan (Corsair HD/LL)".into();
    }
    if lower.contains("corsair ll/ql") {
        return "Fan (Corsair LL/QL)".into();
    }
    if lower.contains("corsair ql dual") {
        return "Fan (Corsair QL)".into();
    }
    if lower.contains("argb fan") {
        return "ARGB Fan".into();
    }
    label.to_string()
}

pub fn show(
    ui: &mut Ui,
    state: &mut DaemonStateSnapshot,
    canvas: &CanvasFrame,
    view: &mut DevicesViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    let has_ram_device = state.devices.iter().any(|d| d.device_type == "memory");
    let show_ram_setup_entry = !has_ram_device && !state.system.detected_ram.is_empty();

    // Ensure valid selection
    let selection_valid = match &view.selection {
        Some(DeviceSelection::Connected(id)) => state.devices.iter().any(|d| &d.id == id),
        Some(DeviceSelection::RamSetup) => show_ram_setup_entry,
        None => false,
    };
    if !selection_valid {
        view.selection = state
            .devices
            .first()
            .map(|d| DeviceSelection::Connected(d.id.clone()))
            .or_else(|| show_ram_setup_entry.then_some(DeviceSelection::RamSetup));
    }

    // Compact 40px top toolbar
    theme::view_toolbar(ui, "Devices", |ui| {
        if theme::secondary_button(ui, "Rescan").clicked() {
            client.send_and_refresh(IpcRequest::RescanDevices);
            view.status_toast = Some("Hardware scan started".into());
        }
        if let Some(ref toast) = view.status_toast {
            ui.add_space(6.0);
            ui.label(RichText::new(toast).size(12.0).color(POSITIVE));
        }
    });

    let avail = ui.available_size();
    let list_w = (avail.x * 0.30).clamp(220.0, 276.0);
    let right_w = (avail.x - list_w - 1.0).max(280.0);
    let pane_h = avail.y.max(200.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // LEFT PANE: Hardware Inventory List (flush surface, 1px right structural seam)
        ui.allocate_ui_with_layout(
            Vec2::new(list_w, pane_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::Frame::new()
                    .fill(BG_SHELL)
                    .inner_margin(Margin::symmetric(10, 12))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(list_w - 20.0, pane_h - 24.0));
                        egui::ScrollArea::vertical()
                            .id_salt("devices_left_list")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Connected ({})",
                                            state.devices.len()
                                        ))
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                    );
                                });
                                ui.add_space(6.0);

                                if state.devices.is_empty() {
                                    egui::Frame::new()
                                        .fill(BG_SURFACE)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            ui.label(theme::semibold(
                                                "No active controllers",
                                                12.5,
                                                TEXT_PRIMARY,
                                            ));
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(
                                                    "Close vendor apps (iCUE, Armoury Crate, SignalRGB) and click Rescan.",
                                                )
                                                .size(11.5)
                                                .color(TEXT_MUTED),
                                            );
                                        });
                                } else {
                                    for dev in &state.devices {
                                        let selected = view.selection
                                            == Some(DeviceSelection::Connected(dev.id.clone()));
                                        let ribbon = sample_device_ribbon(
                                            dev,
                                            canvas,
                                            state.config.brightness,
                                            state.config.paused,
                                        );
                                        if draw_device_list_row(ui, dev, selected, &ribbon)
                                            .clicked()
                                        {
                                            view.selection =
                                                Some(DeviceSelection::Connected(dev.id.clone()));
                                        }
                                        ui.add_space(4.0);
                                    }
                                }

                                if show_ram_setup_entry {
                                    ui.add_space(12.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Detected · Needs Driver")
                                                .size(11.5)
                                                .color(WARNING),
                                        );
                                    });
                                    ui.add_space(6.0);

                                    let selected = view.selection == Some(DeviceSelection::RamSetup);
                                    let ram_count = state.system.detected_ram.len();
                                    let first = &state.system.detected_ram[0];
                                    let ram_title = if !first.manufacturer.is_empty() {
                                        format!("{} Memory ({ram_count}×)", first.manufacturer)
                                    } else {
                                        format!("System RAM ({ram_count}×)")
                                    };
                                    let ram_sub = format!(
                                        "{} · {} GB",
                                        first.part_number,
                                        state
                                            .system
                                            .detected_ram
                                            .iter()
                                            .map(|r| r.size_mb)
                                            .sum::<u32>()
                                            / 1024
                                    );
                                    if draw_ram_setup_row(ui, &ram_title, &ram_sub, selected)
                                        .clicked()
                                    {
                                        view.selection = Some(DeviceSelection::RamSetup);
                                    }
                                }
                            });
                    });
            },
        );

        // Crisp 1px vertical divider between list and inspector
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, pane_h), Sense::hover());
        ui.painter().line_segment(
            [sep_rect.center_top(), sep_rect.center_bottom()],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // RIGHT PANE: Focused Device Workspace
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, pane_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::Frame::new()
                    .fill(BG_GROUND)
                    .inner_margin(Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(right_w - 40.0, pane_h - 32.0));
                        egui::ScrollArea::vertical()
                            .id_salt("device_workspace_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| match view.selection.clone() {
                                Some(DeviceSelection::RamSetup) => {
                                    draw_ram_setup_workspace(ui, state, client, view);
                                }
                                Some(DeviceSelection::Connected(sel_id)) => {
                                    let avail_comp = state.available_components.clone();
                                    let brightness = state.config.brightness;
                                    let paused = state.config.paused;
                                    if let Some(dev_idx) =
                                        state.devices.iter().position(|d| d.id == sel_id)
                                    {
                                        let ribbon = sample_device_ribbon(
                                            &state.devices[dev_idx],
                                            canvas,
                                            brightness,
                                            paused,
                                        );
                                        draw_device_workspace(
                                            ui,
                                            &mut state.devices[dev_idx],
                                            &avail_comp,
                                            &ribbon,
                                            view,
                                            client,
                                            mutated,
                                        );
                                    }
                                }
                                None => {
                                    ui.label(
                                        RichText::new("Select a device on the left to configure lighting and channels.")
                                            .size(13.0)
                                            .color(TEXT_MUTED),
                                    );
                                }
                            });
                    });
            },
        );
    });
}

fn draw_device_list_row(
    ui: &mut Ui,
    dev: &DeviceSnapshot,
    selected: bool,
    ribbon: &[Rgb],
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 56.0), Sense::click());

    if selected {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            ACCENT_FILL,
            Stroke::new(1.0_f32, ACCENT_BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_SURFACE);
    }

    let icon = IconKind::for_device_type(&dev.device_type, &dev.name);
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 20.0, rect.top() + 24.0),
        Vec2::splat(16.0),
    );
    let icon_col = if selected {
        ACCENT
    } else if !dev.placement.enabled {
        TEXT_MUTED
    } else {
        TEXT_SECONDARY
    };
    paint_icon(ui.painter(), icon_rect, icon, icon_col);

    // Status indicator dot (top right)
    let dot_col = match &dev.status {
        DeviceStatus::Running if dev.placement.enabled => POSITIVE,
        DeviceStatus::Running | DeviceStatus::Paused => TEXT_MUTED,
        DeviceStatus::Error(_) => NEGATIVE,
    };
    ui.painter()
        .circle_filled(Pos2::new(rect.right() - 12.0, rect.top() + 18.0), 3.0, dot_col);

    // Clean truncated title
    let font = if selected {
        FontId::new(12.5, theme::semibold_family())
    } else {
        FontId::proportional(12.5)
    };
    let max_name_w = (rect.width() - 56.0).max(50.0);
    let name_galley = truncate_galley(ui.painter(), &dev.name, font, TEXT_PRIMARY, max_name_w);
    ui.painter().galley(
        Pos2::new(rect.left() + 36.0, rect.top() + 10.0),
        name_galley,
        TEXT_PRIMARY,
    );

    // Clean human metadata (no hex VID:PID clutter)
    let leds = total_device_leds(dev);
    let sub = if !dev.placement.enabled {
        format!("{} · Off", dev.vendor)
    } else if leds > 0 {
        format!("{} · {} LEDs", dev.vendor, leds)
    } else {
        format!("{} · Add LEDs", dev.vendor)
    };
    ui.painter().text(
        Pos2::new(rect.left() + 36.0, rect.top() + 32.0),
        egui::Align2::LEFT_CENTER,
        sub,
        FontId::proportional(11.0),
        TEXT_MUTED,
    );

    // Signature live 3px LED ribbon along bottom of row
    let rib_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.bottom() - 8.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 5.0),
    );
    theme::paint_led_ribbon(ui.painter(), rib_rect, ribbon);

    resp
}

fn draw_ram_setup_row(ui: &mut Ui, title: &str, subtitle: &str, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::click());
    if selected {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            WARNING_BG,
            Stroke::new(1.0_f32, WARNING),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_SURFACE);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 20.0, rect.center().y),
        Vec2::splat(16.0),
    );
    paint_icon(ui.painter(), icon_rect, IconKind::Ram, WARNING);

    let max_w = (rect.width() - 48.0).max(50.0);
    let g = truncate_galley(
        ui.painter(),
        title,
        FontId::new(12.5, theme::semibold_family()),
        TEXT_PRIMARY,
        max_w,
    );
    ui.painter()
        .galley(Pos2::new(rect.left() + 36.0, rect.top() + 9.0), g, TEXT_PRIMARY);

    let sub_g = truncate_galley(
        ui.painter(),
        subtitle,
        FontId::proportional(11.0),
        WARNING,
        max_w,
    );
    ui.painter()
        .galley(Pos2::new(rect.left() + 36.0, rect.top() + 28.0), sub_g, WARNING);
    resp
}

fn draw_ram_setup_workspace(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    client: &DaemonClient,
    view: &mut DevicesViewState,
) {
    let sys = &state.system;

    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        paint_icon(ui.painter(), ir, IconKind::Ram, WARNING);
        ui.label(theme::semibold("RGB Memory (SMBus Setup)", 18.0, TEXT_PRIMARY));
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "RRGB detected your physical RAM modules via firmware tables, but Windows requires the signed PawnIO kernel driver to send RGB commands over the motherboard SMBus.",
        )
        .size(13.0)
        .color(TEXT_SECONDARY),
    );

    ui.add_space(16.0);

    // Detected sticks table
    theme::panel_frame().show(ui, |ui| {
        ui.set_min_width((ui.available_width() - 4.0).max(220.0));
        ui.label(theme::semibold("Detected memory sticks", 13.5, TEXT_PRIMARY));
        ui.add_space(10.0);
        egui::Grid::new("ram_sticks_grid")
            .num_columns(4)
            .spacing([20.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Slot").size(11.5).color(TEXT_MUTED));
                ui.label(RichText::new("Vendor").size(11.5).color(TEXT_MUTED));
                ui.label(RichText::new("Part number").size(11.5).color(TEXT_MUTED));
                ui.label(RichText::new("Spec").size(11.5).color(TEXT_MUTED));
                ui.end_row();

                for ram in &sys.detected_ram {
                    ui.label(RichText::new(&ram.slot).size(12.5).color(TEXT_SECONDARY));
                    ui.label(theme::semibold(&ram.manufacturer, 12.5, TEXT_PRIMARY));
                    ui.label(
                        RichText::new(&ram.part_number)
                            .monospace()
                            .size(12.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{} GB · {} MT/s", ram.size_mb / 1024, ram.speed_mts))
                            .monospace()
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.end_row();
                }
            });
    });

    ui.add_space(14.0);

    // Step-by-step actionable status
    theme::panel_frame().show(ui, |ui| {
        ui.set_min_width((ui.available_width() - 4.0).max(220.0));
        ui.label(theme::semibold("Enable RAM lighting", 13.5, TEXT_PRIMARY));
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            if sys.pawnio_installed {
                theme::status_badge(ui, "Installed", POSITIVE, POSITIVE_BG);
            } else {
                theme::status_badge(ui, "Required", WARNING, WARNING_BG);
            }
            ui.label(
                RichText::new("1. Signed PawnIO driver (open-source, Defender-clean SMBus access)")
                    .size(12.5)
                    .color(TEXT_PRIMARY),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if sys.daemon_elevated {
                theme::status_badge(ui, "Admin", POSITIVE, POSITIVE_BG);
            } else {
                theme::status_badge(ui, "Standard user", WARNING, WARNING_BG);
            }
            ui.label(
                RichText::new("2. Run rrgb-daemon with Administrator permission to open PawnIO")
                    .size(12.5)
                    .color(TEXT_PRIMARY),
            );
        });

        if let Some(ref err) = sys.smbus_error {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Current status: {err}")).size(12.0).color(TEXT_MUTED));
        }

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if !sys.pawnio_installed {
                if theme::primary_button(ui, "Download PawnIO Installer").clicked() {
                    open_url_in_browser(PAWNIO_DOWNLOAD_URL);
                    view.status_toast = Some("Opened PawnIO release page in browser".into());
                }
            }
            if !sys.daemon_elevated {
                if theme::secondary_button(ui, "Restart Daemon as Admin").clicked() {
                    client.send(IpcRequest::ShutdownDaemon);
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    launch_daemon_binary(true);
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    client.reconnect_or_launch();
                    view.status_toast = Some("Requested elevated daemon restart".into());
                }
            }
            if theme::secondary_button(ui, "Rescan RAM").clicked() {
                client.send_and_refresh(IpcRequest::RescanDevices);
                view.status_toast = Some("Rescanning SMBus memory controllers...".into());
            }
        });
    });
}

fn draw_device_workspace(
    ui: &mut Ui,
    dev: &mut DeviceSnapshot,
    available_components: &[rrgb_core::ComponentDef],
    ribbon: &[Rgb],
    view: &mut DevicesViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    let icon = IconKind::for_device_type(&dev.device_type, &dev.name);

    // 1. Clean Hero Strip (no raw driver/VID:PID clutter!)
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        paint_icon(ui.painter(), ir, icon, ACCENT);
        ui.label(theme::semibold(&dev.name, 17.5, TEXT_PRIMARY));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut enabled = dev.placement.enabled;
            if theme::toggle_switch(ui, &mut enabled)
                .on_hover_text("Enable or turn off lighting on this device")
                .changed()
            {
                dev.placement.enabled = enabled;
                client.send(IpcRequest::SetPlacement {
                    target_id: dev.id.clone(),
                    placement: dev.placement.clone(),
                });
                *mutated = true;
            }
            ui.add_space(6.0);
            if theme::secondary_button(ui, "Identify")
                .on_hover_text("Flash this physical device white/blue to locate it in your PC")
                .clicked()
            {
                client.send(IpcRequest::IdentifyDevice(dev.id.clone()));
                view.status_toast = Some(format!("Flashing {}", dev.name));
            }
        });
    });

    ui.add_space(8.0);

    // Full-width live LED output ribbon
    let rib_w = ui.available_width().max(120.0);
    let (rib_rect, _) = ui.allocate_exact_size(Vec2::new(rib_w, 6.0), Sense::hover());
    theme::paint_led_ribbon(ui.painter(), rib_rect, ribbon);

    // Alerts (only shown when actually present)
    if let DeviceStatus::Error(ref err) = dev.status {
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(theme::DANGER_BG)
            .stroke(Stroke::new(1.0_f32, NEGATIVE))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(RichText::new(err).size(12.5).color(NEGATIVE));
            });
    }
    if !dev.active_conflicts.is_empty() {
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(WARNING_BG)
            .stroke(Stroke::new(1.0_f32, WARNING))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Conflicting app running ({}). Close it if lighting flickers.",
                        dev.active_conflicts.join(", ")
                    ))
                    .size(12.5)
                    .color(WARNING),
                );
            });
    }

    ui.add_space(16.0);

    // 2. Clean Lighting Mode Control (Segmented: Follow Canvas | Solid Color)
    let has_lighting_mode = dev.parameters.iter().any(|p| p.property == "LightingMode");
    if has_lighting_mode {
        theme::panel_frame().show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 4.0).max(200.0));
            let current_mode = dev
                .parameter_values
                .get("LightingMode")
                .and_then(|v| v.as_str())
                .unwrap_or("Canvas")
                .to_string();
            let is_forced = current_mode == "Forced";

            ui.horizontal_wrapped(|ui| {
                ui.label(theme::semibold("Lighting source", 13.0, TEXT_PRIMARY));
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            if theme::segment_pill(ui, "Follow Canvas", !is_forced).clicked()
                                && is_forced
                            {
                                dev.parameter_values.insert(
                                    "LightingMode".into(),
                                    ParamValue::String("Canvas".into()),
                                );
                                client.send_and_refresh(IpcRequest::SetDeviceParam {
                                    device_id: dev.id.clone(),
                                    property: "LightingMode".into(),
                                    value: ParamValue::String("Canvas".into()),
                                });
                                *mutated = true;
                            }
                            if theme::segment_pill(ui, "Solid Override", is_forced).clicked()
                                && !is_forced
                            {
                                dev.parameter_values.insert(
                                    "LightingMode".into(),
                                    ParamValue::String("Forced".into()),
                                );
                                client.send_and_refresh(IpcRequest::SetDeviceParam {
                                    device_id: dev.id.clone(),
                                    property: "LightingMode".into(),
                                    value: ParamValue::String("Forced".into()),
                                });
                                *mutated = true;
                            }
                        });
                    });
            });

            if is_forced {
                ui.add_space(10.0);
                let hex = dev
                    .parameter_values
                    .get("forcedColor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("#4f8cff")
                    .to_string();
                let rgb = Rgb::from_hex(&hex).unwrap_or(Rgb::new(79, 140, 255));
                let mut arr = [rgb.r, rgb.g, rgb.b];
                let mut next_rgb: Option<Rgb> = None;

                ui.horizontal_wrapped(|ui| {
                    if ui.color_edit_button_srgb(&mut arr).changed() {
                        next_rgb = Some(Rgb::new(arr[0], arr[1], arr[2]));
                    }
                    ui.label(
                        RichText::new(&hex)
                            .monospace()
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    for (name, sw) in QUICK_SWATCHES {
                        let (sr, sresp) =
                            ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                        let is_cur = arr == sw;
                        ui.painter().rect(
                            sr,
                            CornerRadius::same(4),
                            Color32::from_rgb(sw[0], sw[1], sw[2]),
                            if is_cur {
                                Stroke::new(2.0_f32, Color32::WHITE)
                            } else {
                                Stroke::new(1.0_f32, BORDER_STRONG)
                            },
                            StrokeKind::Inside,
                        );
                        if sresp.on_hover_text(name).clicked() {
                            next_rgb = Some(Rgb::new(sw[0], sw[1], sw[2]));
                        }
                    }
                });

                if let Some(c) = next_rgb {
                    let next_hex = c.to_hex();
                    dev.parameter_values
                        .insert("forcedColor".into(), ParamValue::String(next_hex.clone()));
                    client.send(IpcRequest::SetDeviceParam {
                        device_id: dev.id.clone(),
                        property: "forcedColor".into(),
                        value: ParamValue::String(next_hex),
                    });
                    *mutated = true;
                }
            }
        });
        ui.add_space(14.0);
    }

    // 3. Visual ARGB Channels & Connected LED Devices
    if !dev.channels.is_empty() {
        ui.label(theme::semibold("Connected LED channels", 13.5, TEXT_PRIMARY));
        ui.add_space(8.0);

        for ch_idx in 0..dev.channels.len() {
            let ch = &mut dev.channels[ch_idx];
            let picker_key = format!("{}::{}", dev.id, ch.name);
            let picker_open = view.open_picker_channels.contains(&picker_key);

            theme::panel_frame().show(ui, |ui| {
                ui.set_min_width((ui.available_width() - 4.0).max(200.0));

                // Channel header + LED capacity bar
                ui.horizontal(|ui| {
                    ui.label(theme::semibold(&ch.name, 13.0, TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let add_lbl = if picker_open { "Done" } else { "+ Add LED device" };
                        let btn = if picker_open {
                            theme::primary_button(ui, add_lbl)
                        } else {
                            theme::secondary_button(ui, add_lbl)
                        };
                        if btn.clicked() {
                            if picker_open {
                                view.open_picker_channels.remove(&picker_key);
                            } else {
                                view.open_picker_channels.insert(picker_key.clone());
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("{} / {} LEDs", ch.total_leds, ch.max_leds))
                                .monospace()
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });

                // Slim usage progress bar
                ui.add_space(6.0);
                let bar_w = ui.available_width().max(60.0);
                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(bar_w, 4.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar_r, CornerRadius::same(2), BG_WELL);
                let fill_frac = if ch.max_leds > 0 {
                    (ch.total_leds as f32 / ch.max_leds as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if fill_frac > 0.0 {
                    let filled = Rect::from_min_size(
                        bar_r.min,
                        Vec2::new((bar_r.width() * fill_frac).max(4.0), bar_r.height()),
                    );
                    ui.painter().rect_filled(filled, CornerRadius::same(2), ACCENT);
                }

                ui.add_space(10.0);

                // Attached component chips
                let mut channel_changed = false;
                if ch.assigned_components.is_empty() {
                    ui.label(
                        RichText::new("No fans or LED strips configured on this header yet.")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                } else {
                    let mut remove_idx = None;
                    let mut dup_idx = None;
                    for (idx, comp_label) in ch.assigned_components.iter().enumerate() {
                        let led_count = available_components
                            .iter()
                            .find(|c| c.label() == comp_label)
                            .map(|c| c.led_count)
                            .unwrap_or(0);
                        let is_fan = comp_label.to_ascii_lowercase().contains("fan");

                        egui::Frame::new()
                            .fill(BG_WELL)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let (ic_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        ic_r,
                                        if is_fan {
                                            IconKind::Cooling
                                        } else {
                                            IconKind::LedStrip
                                        },
                                        TEXT_SECONDARY,
                                    );
                                    ui.label(
                                        RichText::new(format!("#{}", idx + 1))
                                            .monospace()
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        theme::semibold(
                                            short_component_name(comp_label),
                                            12.5,
                                            TEXT_PRIMARY,
                                        ),
                                    );
                                    if led_count > 0 {
                                        ui.label(
                                            RichText::new(format!("·  {led_count} LEDs"))
                                                .monospace()
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        );
                                    }

                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if icon_button(
                                                ui,
                                                IconKind::Close,
                                                TEXT_MUTED,
                                                "Remove component",
                                            )
                                            .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("+1")
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .fill(BG_CONTROL)
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(RADIUS_SMALL))
                                                    .min_size(Vec2::new(26.0, 22.0)),
                                                )
                                                .on_hover_text("Duplicate this component on the next port")
                                                .clicked()
                                            {
                                                dup_idx = Some(idx);
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                    if let Some(i) = remove_idx {
                        ch.assigned_components.remove(i);
                        channel_changed = true;
                    } else if let Some(i) = dup_idx {
                        let clone = ch.assigned_components[i].clone();
                        ch.assigned_components.push(clone);
                        channel_changed = true;
                    }
                }

                // Visual Quick-Add Component Picker (grouped chips, zero ComboBox hunting!)
                if picker_open {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(BG_GROUND)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(RADIUS_PANEL))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 4.0).max(160.0));
                            ui.label(
                                RichText::new("Click any preset to add it to this channel:")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for comp in available_components {
                                    let lbl = comp.label().to_string();
                                    let btn = ui.add(
                                        egui::Button::new(
                                            RichText::new(format!(
                                                "{} ({})",
                                                short_component_name(&lbl),
                                                comp.led_count
                                            ))
                                            .size(11.5)
                                            .color(TEXT_PRIMARY),
                                        )
                                        .fill(BG_CONTROL)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(RADIUS_SMALL))
                                        .min_size(Vec2::new(0.0, 26.0)),
                                    );
                                    if btn.clicked() {
                                        ch.assigned_components.push(lbl);
                                        channel_changed = true;
                                    }
                                }
                            });
                        });
                }

                if channel_changed {
                    ch.total_leds = ch
                        .assigned_components
                        .iter()
                        .filter_map(|l| available_components.iter().find(|c| c.label() == l))
                        .map(|c| c.led_count)
                        .sum::<u32>()
                        .min(ch.max_leds);
                    client.send_and_refresh(IpcRequest::SetChannelComponents {
                        device_id: dev.id.clone(),
                        channel_name: ch.name.clone(),
                        components: ch.assigned_components.clone(),
                    });
                    *mutated = true;
                }
            });
            ui.add_space(10.0);
        }
    }

    // 4. Driver-specific options (excluding LightingMode / forcedColor handled cleanly above)
    let extra_params: Vec<_> = dev
        .parameters
        .iter()
        .filter(|p| p.property != "LightingMode" && p.property != "forcedColor")
        .cloned()
        .collect();
    if !extra_params.is_empty() {
        theme::panel_frame().show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 4.0).max(200.0));
            ui.label(theme::semibold("Hardware options", 13.0, TEXT_PRIMARY));
            ui.add_space(8.0);
            egui::Grid::new(format!("dev_extra_params_{}", dev.id))
                .num_columns(2)
                .spacing([20.0, 8.0])
                .show(ui, |ui| {
                    for param in &extra_params {
                        let current = dev
                            .parameter_values
                            .get(&param.property)
                            .cloned()
                            .or_else(|| param.default.clone())
                            .unwrap_or_else(|| ParamValue::String(String::new()));
                        let lbl = if param.label.is_empty() {
                            &param.property
                        } else {
                            &param.label
                        };
                        ui.label(RichText::new(lbl).size(12.5).color(TEXT_SECONDARY))
                            .on_hover_text(&param.description);

                        ui.horizontal(|ui| {
                            match param.param_type.to_ascii_lowercase().as_str() {
                                "color" => {
                                    let hex = current.as_str().unwrap_or("#000000");
                                    let rgb = Rgb::from_hex(hex).unwrap_or(Rgb::BLACK);
                                    let mut c = [rgb.r, rgb.g, rgb.b];
                                    if ui.color_edit_button_srgb(&mut c).changed() {
                                        let next_hex = Rgb::new(c[0], c[1], c[2]).to_hex();
                                        dev.parameter_values.insert(
                                            param.property.clone(),
                                            ParamValue::String(next_hex.clone()),
                                        );
                                        client.send(IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(next_hex),
                                        });
                                        *mutated = true;
                                    }
                                    ui.label(
                                        RichText::new(hex)
                                            .monospace()
                                            .size(11.5)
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
                                            ui.selectable_value(&mut sel, opt.clone(), opt);
                                        }
                                    });
                                    if sel != before {
                                        dev.parameter_values.insert(
                                            param.property.clone(),
                                            ParamValue::String(sel.clone()),
                                        );
                                        client.send_and_refresh(IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(sel),
                                        });
                                        *mutated = true;
                                    }
                                }
                                "boolean" => {
                                    let mut b = current.as_bool().unwrap_or(false);
                                    if theme::toggle_switch(ui, &mut b).changed() {
                                        dev.parameter_values
                                            .insert(param.property.clone(), ParamValue::Bool(b));
                                        client.send_and_refresh(IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::Bool(b),
                                        });
                                        *mutated = true;
                                    }
                                }
                                _ => {
                                    let mut s = current.as_str().unwrap_or("").to_string();
                                    if ui.text_edit_singleline(&mut s).lost_focus() {
                                        dev.parameter_values.insert(
                                            param.property.clone(),
                                            ParamValue::String(s.clone()),
                                        );
                                        client.send_and_refresh(IpcRequest::SetDeviceParam {
                                            device_id: dev.id.clone(),
                                            property: param.property.clone(),
                                            value: ParamValue::String(s),
                                        });
                                        *mutated = true;
                                    }
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
        });
        ui.add_space(12.0);
    }

    // 5. Progressive Disclosure: Technical Info & Driver Log (hidden by default!)
    let diag_lbl = if view.show_diagnostics {
        "Hide technical details"
    } else {
        "Technical details & driver log"
    };
    if ui
        .add(
            egui::Button::new(RichText::new(diag_lbl).size(11.5).color(TEXT_MUTED))
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE),
        )
        .clicked()
    {
        view.show_diagnostics = !view.show_diagnostics;
    }

    if view.show_diagnostics {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width((ui.available_width() - 4.0).max(200.0));
                ui.label(
                    RichText::new(format!(
                        "Driver: {}  ·  ID: {:04X}:{:04X}  ·  Onboard LEDs: {}  ·  Key: {}",
                        dev.driver_name,
                        dev.vendor_id,
                        dev.product_id,
                        dev.led_positions.len(),
                        dev.id
                    ))
                    .monospace()
                    .size(11.0)
                    .color(TEXT_MUTED),
                );
                if !dev.recent_logs.is_empty() {
                    ui.add_space(6.0);
                    for line in &dev.recent_logs {
                        ui.label(RichText::new(line).monospace().size(11.0).color(TEXT_SECONDARY));
                    }
                }
            });
    }
}

fn truncate_galley(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    if galley.size().x <= max_w {
        return galley;
    }
    let mut trimmed = text.to_string();
    while trimmed.chars().count() > 4 {
        trimmed.pop();
        let candidate = format!("{trimmed}…");
        let g = painter.layout_no_wrap(candidate, font.clone(), color);
        if g.size().x <= max_w {
            return g;
        }
    }
    galley
}
