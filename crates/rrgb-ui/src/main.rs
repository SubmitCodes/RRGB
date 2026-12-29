#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod client;
mod icons;
mod theme;
mod views;

use crate::client::DaemonClient;
use crate::icons::{IconKind, paint_icon};
use crate::theme::{
    ACCENT, BG_PAGE, BG_RAISED, BG_SIDEBAR, HAIRLINE, NEGATIVE, POSITIVE, RADIUS_CONTROL,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::views::{
    cooling::CoolingViewState, devices::DevicesViewState, layout::LayoutViewState,
    settings::SettingsViewState,
};
use eframe::egui;
use egui::{
    Color32, ColorImage, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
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
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);

        let mut client = DaemonClient::default();
        let connection_error = client.ensure_connected_or_launch().err().map(|e| e.to_string());
        let state = if connection_error.is_none() {
            client.fetch_state().ok()
        } else {
            None
        };

        let initial_tab = match std::env::args()
            .skip_while(|a| a != "--tab")
            .nth(1)
            .as_deref()
        {
            Some("layout") => ActiveTab::Layout,
            Some("effects") => ActiveTab::Effects,
            Some("cooling") => ActiveTab::Cooling,
            Some("monitoring") => ActiveTab::Monitoring,
            Some("settings") => ActiveTab::Settings,
            _ => ActiveTab::Devices,
        };

        Self {
            client,
            state,
            connection_error,
            tab: initial_tab,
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

fn nav_row(ui: &mut egui::Ui, icon: IconKind, label: &str, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());

    let bg = if active {
        Color32::from_rgb(33, 33, 41)
    } else if resp.hovered() {
        Color32::from_rgb(26, 26, 32)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }

    // Signature copper indicator bar on active navigation row
    if active {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.top() + 9.0),
            Vec2::new(2.5, rect.height() - 18.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
    }

    let icon_rect =
        Rect::from_center_size(Pos2::new(rect.left() + 22.0, rect.center().y), Vec2::splat(16.0));
    let icon_col = if active { ACCENT } else { TEXT_MUTED };
    paint_icon(ui.painter(), icon_rect, icon, icon_col);

    let text_col = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
    let font = if active {
        FontId::new(14.0, theme::semibold_family())
    } else {
        FontId::proportional(14.0)
    };
    ui.painter().text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        text_col,
    );

    resp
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

        // Left graphite navigation rail — single quiet right hairline, zero boxed borders
        let side_resp = egui::SidePanel::left("nav_rail")
            .resizable(false)
            .exact_width(220.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(14, 20)),
            )
            .show(ctx, |ui| {
                // Flat geometric wordmark
                ui.horizontal(|ui| {
                    let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_center_size(mark_rect.center(), Vec2::splat(16.0)),
                        CornerRadius::same(4),
                        ACCENT,
                    );
                    ui.painter().rect_filled(
                        Rect::from_center_size(mark_rect.center(), Vec2::splat(6.0)),
                        CornerRadius::same(1),
                        BG_SIDEBAR,
                    );
                    ui.add_space(6.0);
                    ui.label(theme::semibold("RRGB", 17.0, TEXT_PRIMARY));
                });

                ui.add_space(24.0);

                ui.label(RichText::new("Lighting").size(12.0).color(TEXT_MUTED));
                ui.add_space(6.0);
                for (tab, icon, label) in [
                    (ActiveTab::Devices, IconKind::Devices, "Devices"),
                    (ActiveTab::Layout, IconKind::Layout, "Layout"),
                    (ActiveTab::Effects, IconKind::Effects, "Effects"),
                ] {
                    if nav_row(ui, icon, label, self.tab == tab).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(20.0);
                ui.label(RichText::new("Thermals").size(12.0).color(TEXT_MUTED));
                ui.add_space(6.0);
                for (tab, icon, label) in [
                    (ActiveTab::Cooling, IconKind::Cooling, "Cooling"),
                    (ActiveTab::Monitoring, IconKind::Monitoring, "Monitoring"),
                ] {
                    if nav_row(ui, icon, label, self.tab == tab).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(20.0);
                ui.label(RichText::new("System").size(12.0).color(TEXT_MUTED));
                ui.add_space(6.0);
                if nav_row(ui, IconKind::Settings, "Settings", self.tab == ActiveTab::Settings)
                    .clicked()
                {
                    self.tab = ActiveTab::Settings;
                }
            });

        // Subtle single vertical hairline separating sidebar from content
        let side_rect = side_resp.response.rect;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("nav_divider"),
        ))
        .line_segment(
            [
                Pos2::new(side_rect.right(), side_rect.top()),
                Pos2::new(side_rect.right(), side_rect.bottom()),
            ],
            Stroke::new(1.0_f32, HAIRLINE),
        );

        // Quiet bottom telemetry strip — single top hairline, zero boxed borders
        let status_resp = egui::TopBottomPanel::bottom("status_bar")
            .exact_height(38.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(ref st) = self.state {
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            3.5,
                            if st.config.paused { TEXT_MUTED } else { POSITIVE },
                        );
                        ui.label(
                            RichText::new(if st.config.paused { "Paused" } else { "Daemon active" })
                                .size(12.5)
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(12.0);

                        let rss_mb = st.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
                        ui.label(
                            RichText::new(format!(
                                "{rss_mb:.1} MB  ·  {:.0} FPS  ·  {} devices  ·  {} fans",
                                st.metrics.actual_fps,
                                st.metrics.active_devices,
                                st.metrics.active_fans
                            ))
                            .monospace()
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let lbl = if st.config.paused {
                                "Resume lighting"
                            } else {
                                "Pause lighting"
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lbl).size(12.0).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_RAISED)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                            {
                                let _ = self
                                    .client
                                    .request(&IpcRequest::SetPaused(!st.config.paused));
                                needs_refresh = true;
                            }
                        });
                    } else {
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 3.5, NEGATIVE);
                        ui.label(RichText::new("Daemon offline").size(12.5).color(NEGATIVE));
                        ui.add_space(8.0);
                        if theme::secondary_button(ui, "Start daemon").clicked() {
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

        let bar_rect = status_resp.response.rect;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("status_divider"),
        ))
        .line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.top()),
                Pos2::new(bar_rect.right(), bar_rect.top()),
            ],
            Stroke::new(1.0_f32, HAIRLINE),
        );

        // Main content viewport (28px comfortable page margins on #16161a graphite)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_PAGE)
                    .inner_margin(Margin::symmetric(28, 24)),
            )
            .show(ctx, |ui| {
                if let Some(err) = self.connection_error.clone() {
                    theme::card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Daemon connection: {err}"))
                                    .size(13.0)
                                    .color(NEGATIVE),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::secondary_button(ui, "Retry").clicked() {
                                    self.connection_error = self
                                        .client
                                        .ensure_connected_or_launch()
                                        .err()
                                        .map(|e| e.to_string());
                                    needs_refresh = true;
                                }
                            });
                        });
                    });
                    ui.add_space(16.0);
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
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Waiting for RRGB background daemon...")
                                .size(14.0)
                                .color(TEXT_MUTED),
                        );
                    });
                }
            });

        if needs_refresh {
            self.refresh_state();
        }

        let repaint_interval = if matches!(self.tab, ActiveTab::Layout | ActiveTab::Effects) {
            Duration::from_millis(66)
        } else {
            Duration::from_millis(500)
        };
        ctx.request_repaint_after(repaint_interval);
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([920.0, 620.0])
            .with_title("RRGB"),
        ..Default::default()
    };

    eframe::run_native(
        "RRGB",
        options,
        Box::new(|cc| Ok(Box::new(RrgbApp::new(cc)))),
    )
}
