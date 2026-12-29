#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod client;
mod icons;
mod theme;
mod views;

use crate::client::DaemonClient;
use crate::icons::{IconKind, paint_icon};
use crate::theme::{
    ACCENT, ACCENT_BORDER, ACCENT_FILL, BG_CONTROL, BG_CONTROL_HOVER, BG_GROUND, BG_SHELL,
    BORDER_SUBTLE, NEGATIVE, POSITIVE, RADIUS_CONTROL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::views::{
    cooling::CoolingViewState, devices::DevicesViewState, layout::LayoutViewState,
    settings::SettingsViewState,
};
use eframe::egui;
use egui::{
    ColorImage, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Vec2,
};
use rrgb_core::{
    BuiltInEffectRenderer, CanvasFrame, DaemonStateSnapshot, EffectConfig, EffectRenderer,
    IpcRequest, Rgb,
};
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
    tab: ActiveTab,
    devices_view: DevicesViewState,
    layout_view: LayoutViewState,
    cooling_view: CoolingViewState,
    settings_view: SettingsViewState,
    // Local 60 FPS procedural preview engine (zero IPC traffic!)
    local_canvas: CanvasFrame,
    preview_tex: Option<TextureHandle>,
    effect_epoch: Instant,
    last_preview_render: Instant,
    // Suppresses stale background snapshots for 250ms right after local optimistic drags
    last_local_mutation: Instant,
}

impl RrgbApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);

        let client = DaemonClient::spawn(cc.egui_ctx.clone());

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
            state: None,
            tab: initial_tab,
            devices_view: DevicesViewState::default(),
            layout_view: LayoutViewState::default(),
            cooling_view: CoolingViewState::default(),
            settings_view: SettingsViewState::default(),
            local_canvas: CanvasFrame::default(),
            preview_tex: None,
            effect_epoch: Instant::now(),
            last_preview_render: Instant::now() - Duration::from_secs(1),
            last_local_mutation: Instant::now() - Duration::from_secs(10),
        }
    }

    fn update_local_preview(&mut self, ctx: &egui::Context) -> bool {
        let Some(ref st) = self.state else {
            return false;
        };
        let is_animated = !st.config.paused && !matches!(st.config.active_effect, EffectConfig::Solid { .. });
        let need_canvas = matches!(self.tab, ActiveTab::Devices | ActiveTab::Layout | ActiveTab::Effects);
        if !need_canvas {
            return false;
        }

        // Render local procedural canvas in <0.1ms (no Named Pipe round-trip, no JSON!)
        let min_step = if is_animated {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(120)
        };
        if self.last_preview_render.elapsed() >= min_step || self.preview_tex.is_none() {
            if st.config.paused {
                self.local_canvas.fill(Rgb::BLACK);
            } else {
                let mut renderer = BuiltInEffectRenderer::new(st.config.active_effect.clone());
                renderer.render(self.effect_epoch.elapsed().as_secs_f64(), &mut self.local_canvas);
            }

            if matches!(self.tab, ActiveTab::Layout | ActiveTab::Effects) {
                let rgb = self
                    .local_canvas
                    .downscale_rgb(160, 100, if st.config.paused { 0.0 } else { st.config.brightness });
                let img = ColorImage::from_rgb([160, 100], &rgb);
                if let Some(tex) = &mut self.preview_tex {
                    tex.set(img, TextureOptions::LINEAR);
                } else {
                    self.preview_tex =
                        Some(ctx.load_texture("rrgb_local_preview", img, TextureOptions::LINEAR));
                }
            }
            self.last_preview_render = Instant::now();
        }
        is_animated
    }
}

fn nav_row(
    ui: &mut egui::Ui,
    icon: IconKind,
    label: &str,
    active: bool,
    compact: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());

    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            ACCENT_FILL,
            Stroke::new(1.0_f32, ACCENT_BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), BG_CONTROL);
    }

    let icon_col = if active { ACCENT } else { TEXT_MUTED };
    if compact {
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        paint_icon(ui.painter(), icon_rect, icon, icon_col);
        return resp.on_hover_text(label);
    }

    let icon_rect =
        Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::splat(15.0));
    paint_icon(ui.painter(), icon_rect, icon, icon_col);

    let font = if active {
        FontId::new(13.0, theme::semibold_family())
    } else {
        FontId::proportional(13.0)
    };
    ui.painter().text(
        Pos2::new(rect.left() + 34.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );

    resp
}

impl eframe::App for RrgbApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Pull latest state snapshot from background IPC worker without ever blocking UI thread
        if let Some(fresh) = self.client.take_newer_state() {
            let preserve_optimistic =
                self.last_local_mutation.elapsed() < Duration::from_millis(280)
                    || self.layout_view.dragging_target.is_some()
                    || self.layout_view.resizing_target.is_some();

            if preserve_optimistic {
                if let Some(ref mut cur) = self.state {
                    // Merge fresh telemetry/metrics while keeping optimistic user edits smooth
                    cur.metrics = fresh.metrics;
                    cur.cooling.sensors = fresh.cooling.sensors;
                    cur.cooling.fans = fresh.cooling.fans;
                    cur.system = fresh.system;
                } else {
                    self.state = Some(fresh);
                }
            } else {
                self.state = Some(fresh);
            }
        }

        let is_animating_effect = self.update_local_preview(ctx);
        let win_w = ctx.screen_rect().width();
        let compact_rail = win_w < 860.0;
        let rail_w = if compact_rail { 54.0 } else { 184.0 };

        // Left Slate Navigation Rail (auto-collapses cleanly on smaller windows)
        let side_resp = egui::SidePanel::left("nav_rail")
            .resizable(false)
            .exact_width(rail_w)
            .frame(
                egui::Frame::new()
                    .fill(BG_SHELL)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(if compact_rail { 9 } else { 10 }, 12)),
            )
            .show(ctx, |ui| {
                // Brand row
                if compact_rail {
                    let (mark_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
                    paint_brand_mark(ui.painter(), mark_rect.center());
                } else {
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let (mark_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        paint_brand_mark(ui.painter(), mark_rect.center());
                        ui.add_space(4.0);
                        ui.label(theme::semibold("RRGB", 15.0, TEXT_PRIMARY));
                    });
                }

                ui.add_space(16.0);

                if !compact_rail {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new("Lighting").size(11.0).color(TEXT_MUTED));
                    });
                    ui.add_space(4.0);
                }
                for (tab, icon, label) in [
                    (ActiveTab::Devices, IconKind::Devices, "Devices"),
                    (ActiveTab::Layout, IconKind::Layout, "Layout"),
                    (ActiveTab::Effects, IconKind::Effects, "Effects"),
                ] {
                    if nav_row(ui, icon, label, self.tab == tab, compact_rail).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(14.0);
                if !compact_rail {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new("Thermals").size(11.0).color(TEXT_MUTED));
                    });
                    ui.add_space(4.0);
                }
                for (tab, icon, label) in [
                    (ActiveTab::Cooling, IconKind::Cooling, "Cooling"),
                    (ActiveTab::Monitoring, IconKind::Monitoring, "Monitoring"),
                ] {
                    if nav_row(ui, icon, label, self.tab == tab, compact_rail).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(14.0);
                if !compact_rail {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new("System").size(11.0).color(TEXT_MUTED));
                    });
                    ui.add_space(4.0);
                }
                if nav_row(
                    ui,
                    IconKind::Settings,
                    "Settings",
                    self.tab == ActiveTab::Settings,
                    compact_rail,
                )
                .clicked()
                {
                    self.tab = ActiveTab::Settings;
                }
            });

        // 1px vertical seam separating rail from workspace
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
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // Compact 30px native status strip
        let status_resp = egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_SHELL)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(12, 3)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(ref mut st) = self.state {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            3.2,
                            if st.config.paused { TEXT_MUTED } else { POSITIVE },
                        );
                        ui.label(
                            RichText::new(if st.config.paused { "Paused" } else { "Active" })
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(8.0);

                        let rss_mb = st.metrics.rss_bytes as f64 / (1024.0 * 1024.0);
                        ui.label(
                            RichText::new(format!(
                                "{rss_mb:.1} MB · {:.0} FPS · {} devices · {} fans",
                                st.metrics.actual_fps,
                                st.metrics.active_devices,
                                st.metrics.active_fans
                            ))
                            .monospace()
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let lbl = if st.config.paused { "Resume" } else { "Pause" };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lbl).size(11.5).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_CONTROL)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(Vec2::new(56.0, 20.0)),
                                )
                                .clicked()
                            {
                                st.config.paused = !st.config.paused;
                                self.client.send_and_refresh(IpcRequest::SetPaused(st.config.paused));
                                self.last_local_mutation = Instant::now();
                            }
                        });
                    } else {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 3.2, NEGATIVE);
                        let msg = self
                            .client
                            .connection_error()
                            .unwrap_or_else(|| "Connecting to daemon...".into());
                        ui.label(RichText::new(msg).size(11.5).color(TEXT_SECONDARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Start daemon").size(11.5).color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_CONTROL_HOVER)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(Vec2::new(0.0, 20.0)),
                                )
                                .clicked()
                            {
                                self.client.reconnect_or_launch();
                            }
                        });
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
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // Full-bleed central workspace (each view owns its own compact toolbar & split planes)
        let mut mutated_locally = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_GROUND).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                if let Some(ref mut state) = self.state {
                    match self.tab {
                        ActiveTab::Devices => views::devices::show(
                            ui,
                            state,
                            &self.local_canvas,
                            &mut self.devices_view,
                            &self.client,
                            &mut mutated_locally,
                        ),
                        ActiveTab::Layout => views::layout::show(
                            ui,
                            state,
                            self.preview_tex.as_ref(),
                            &mut self.layout_view,
                            &self.client,
                            &mut mutated_locally,
                        ),
                        ActiveTab::Effects => views::effects::show(
                            ui,
                            state,
                            self.preview_tex.as_ref(),
                            &self.client,
                            &mut mutated_locally,
                        ),
                        ActiveTab::Cooling => views::cooling::show(
                            ctx,
                            ui,
                            state,
                            &mut self.cooling_view,
                            &self.client,
                            &mut mutated_locally,
                        ),
                        ActiveTab::Monitoring => views::monitoring::show(ui, state),
                        ActiveTab::Settings => views::settings::show(
                            ui,
                            state,
                            &mut self.settings_view,
                            &self.client,
                        ),
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Starting RRGB background engine...")
                                .size(13.5)
                                .color(TEXT_MUTED),
                        );
                    });
                }
            });

        if mutated_locally {
            self.last_local_mutation = Instant::now();
            self.last_preview_render = Instant::now() - Duration::from_secs(1);
            ctx.request_repaint();
        } else if is_animating_effect
            && matches!(self.tab, ActiveTab::Devices | ActiveTab::Layout | ActiveTab::Effects)
        {
            // Smooth 60 FPS animation for live previews & device LED ribbons
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

fn paint_brand_mark(painter: &egui::Painter, center: Pos2) {
    let outer = Rect::from_center_size(center, Vec2::splat(16.0));
    painter.rect_filled(outer, CornerRadius::same(4), ACCENT);
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(6.0)),
        CornerRadius::same(1),
        BG_SHELL,
    );
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 660.0])
            .with_min_inner_size([780.0, 520.0])
            .with_title("RRGB"),
        ..Default::default()
    };

    eframe::run_native(
        "RRGB",
        options,
        Box::new(|cc| Ok(Box::new(RrgbApp::new(cc)))),
    )
}
