#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod client;
mod views;

use crate::client::DaemonClient;
use crate::views::{
    cooling::CoolingViewState, devices::DevicesViewState, layout::LayoutViewState,
    settings::SettingsViewState,
};
use eframe::egui;
use egui::{Color32, ColorImage, RichText, TextureHandle, TextureOptions};
use rrgb_core::{DaemonStateSnapshot, IpcRequest};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Devices,
    Layout,
    Effects,
    Cooling,
    Monitoring,
    Settings,
}

struct RrgbApp {
    client: DaemonClient,
    state: Option<DaemonStateSnapshot>,
    connection_error: Option<String>,
    tab: ActiveTab,
    devices_view: DevicesViewState,
    layout_view: LayoutViewState,
    cooling_view: CoolingViewState,
    settings_view: SettingsViewState,
    preview_tex: Option<TextureHandle>,
    last_state_poll: Instant,
    last_preview_poll: Instant,
}

impl RrgbApp {
    fn new() -> Self {
        let mut client = DaemonClient::default();
        let connection_error = client.ensure_connected_or_launch().err().map(|e| e.to_string());
        let state = if connection_error.is_none() {
            client.fetch_state().ok()
        } else {
            None
        };
        Self {
            client,
            state,
            connection_error,
            tab: ActiveTab::Devices,
            devices_view: DevicesViewState::default(),
            layout_view: LayoutViewState::default(),
            cooling_view: CoolingViewState::default(),
            settings_view: SettingsViewState::default(),
            preview_tex: None,
            last_state_poll: Instant::now(),
            last_preview_poll: Instant::now() - Duration::from_secs(1),
        }
    }

    fn refresh_state(&mut self) {
        match self.client.fetch_state() {
            Ok(s) => {
                self.state = Some(s);
                self.connection_error = None;
            }
            Err(e) => {
                self.connection_error = Some(e.to_string());
            }
        }
        self.last_state_poll = Instant::now();
    }

    fn refresh_preview(&mut self, ctx: &egui::Context) {
        if let Ok((w, h, rgb)) = self.client.fetch_preview(160, 100) {
            let img = ColorImage::from_rgb([w as usize, h as usize], &rgb);
            if let Some(tex) = &mut self.preview_tex {
                tex.set(img, TextureOptions::LINEAR);
            } else {
                self.preview_tex =
                    Some(ctx.load_texture("rrgb_preview", img, TextureOptions::LINEAR));
            }
        }
        self.last_preview_poll = Instant::now();
    }
}

impl eframe::App for RrgbApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut needs_refresh = false;

        if self.last_state_poll.elapsed() >= Duration::from_millis(1000) {
            self.refresh_state();
        }
        if matches!(self.tab, ActiveTab::Layout | ActiveTab::Effects)
            && self.client.is_connected()
            && self.last_preview_poll.elapsed() >= Duration::from_millis(66)
        {
            self.refresh_preview(ctx);
        }

        egui::SidePanel::left("nav_rail")
            .resizable(false)
            .exact_width(156.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("RRGB").strong().size(20.0));
                ui.label(RichText::new("Native Rust RGB & Fans").weak().small());
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                for (tab, label) in [
                    (ActiveTab::Devices, "Devices"),
                    (ActiveTab::Layout, "Layout Canvas"),
                    (ActiveTab::Effects, "Effects"),
                    (ActiveTab::Cooling, "Cooling"),
                    (ActiveTab::Monitoring, "Monitoring"),
                    (ActiveTab::Settings, "Settings"),
                ] {
                    if ui
                        .add_sized(
                            [140.0, 28.0],
                            egui::SelectableLabel::new(self.tab == tab, label),
                        )
                        .clicked()
                    {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }
            });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(ref st) = self.state {
                    let rss_mb = st.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
                    ui.colored_label(Color32::from_rgb(80, 200, 120), "Connected");
                    ui.separator();
                    ui.label(format!("Daemon: {rss_mb:.1} MB"));
                    ui.separator();
                    ui.label(format!("{:.0} FPS", st.metrics.actual_fps));
                    ui.separator();
                    ui.label(format!(
                        "{} devices | {} fans",
                        st.metrics.active_devices, st.metrics.active_fans
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lbl = if st.config.paused { "Resume" } else { "Pause" };
                        if ui.small_button(lbl).clicked() {
                            let _ = self
                                .client
                                .request(&IpcRequest::SetPaused(!st.config.paused));
                            needs_refresh = true;
                        }
                    });
                } else {
                    ui.colored_label(Color32::from_rgb(235, 95, 95), "Disconnected");
                    if ui.small_button("Reconnect / Start Daemon").clicked() {
                        self.connection_error = self
                            .client
                            .ensure_connected_or_launch()
                            .err()
                            .map(|e| e.to_string());
                        needs_refresh = true;
                    }
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(ref err) = self.connection_error {
                ui.colored_label(
                    Color32::from_rgb(235, 95, 95),
                    format!("Daemon connection: {err}"),
                );
                if ui.button("Retry Connection").clicked() {
                    self.connection_error = self
                        .client
                        .ensure_connected_or_launch()
                        .err()
                        .map(|e| e.to_string());
                    needs_refresh = true;
                }
                ui.add_space(8.0);
            }

            if let Some(state_snapshot) = self.state.clone() {
                match self.tab {
                    ActiveTab::Devices => views::devices::show(
                        ui,
                        &state_snapshot,
                        &mut self.devices_view,
                        &mut self.client,
                        &mut needs_refresh,
                    ),
                    ActiveTab::Layout => views::layout::show(
                        ui,
                        &state_snapshot,
                        self.preview_tex.as_ref(),
                        &mut self.layout_view,
                        &mut self.client,
                        &mut needs_refresh,
                    ),
                    ActiveTab::Effects => views::effects::show(
                        ui,
                        &state_snapshot,
                        self.preview_tex.as_ref(),
                        &mut self.client,
                        &mut needs_refresh,
                    ),
                    ActiveTab::Cooling => views::cooling::show(
                        ctx,
                        ui,
                        &state_snapshot,
                        &mut self.cooling_view,
                        &mut self.client,
                        &mut needs_refresh,
                    ),
                    ActiveTab::Monitoring => views::monitoring::show(ui, &state_snapshot),
                    ActiveTab::Settings => views::settings::show(
                        ui,
                        &state_snapshot,
                        &mut self.settings_view,
                        &mut self.client,
                        &mut needs_refresh,
                    ),
                }
            }
        });

        if needs_refresh {
            self.refresh_state();
        }

        let repaint_ms = if matches!(self.tab, ActiveTab::Layout | ActiveTab::Effects) {
            66
        } else {
            500
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.client.disconnect();
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RRGB")
            .with_inner_size([1160.0, 720.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("RRGB", options, Box::new(|_cc| Ok(Box::new(RrgbApp::new()))))
}
