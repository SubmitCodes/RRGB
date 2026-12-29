use crate::client::DaemonClient;
use crate::theme::{
    self, ACCENT, ACCENT_BORDER, ACCENT_FILL, BG_CONTROL, BG_GROUND, BG_SHELL, BG_SURFACE,
    BG_WELL, BORDER_STRONG, BORDER_SUBTLE, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};
use rrgb_core::{
    CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame, DaemonStateSnapshot, IpcRequest, LayoutPlacement,
};

pub struct LayoutViewState {
    pub selected_target_id: Option<String>,
    pub dragging_target: Option<String>,
    pub resizing_target: Option<String>,
    pub snap_to_grid: bool,
    pub show_leds: bool,
}

impl Default for LayoutViewState {
    fn default() -> Self {
        Self {
            selected_target_id: None,
            dragging_target: None,
            resizing_target: None,
            snap_to_grid: false,
            show_leds: true,
        }
    }
}

struct CanvasItem {
    target_id: String,
    label: String,
    size: [u32; 2],
    led_positions: Vec<[f32; 2]>,
    placement: LayoutPlacement,
    is_subdevice: bool,
}

fn short_canvas_label(raw: &str) -> String {
    let trimmed = raw
        .replace("RGB Hub (Ports 1-6) - ", "")
        .replace("ARGB Fan - ", "Fan ")
        .replace("LED Strip - ", "Strip ")
        .replace(" (Corsair SP/ML)", "")
        .replace(" (Corsair HD/LL Inner)", "")
        .replace("NVIDIA GeForce ", "");
    if trimmed.chars().count() > 24 {
        let mut s: String = trimmed.chars().take(23).collect();
        s.push('…');
        s
    } else {
        trimmed
    }
}

fn apply_placement_optimistic(
    state: &mut DaemonStateSnapshot,
    target_id: &str,
    pl: LayoutPlacement,
) {
    state.config.placements.insert(target_id.to_string(), pl.clone());
    if let Some((dev_id, sub_id)) = target_id.split_once("::") {
        if let Some(dev) = state.devices.iter_mut().find(|d| d.id == dev_id) {
            if let Some(sub) = dev.subdevices.iter_mut().find(|s| s.id == sub_id) {
                sub.placement = pl;
            }
        }
    } else if let Some(dev) = state.devices.iter_mut().find(|d| d.id == target_id) {
        dev.placement = pl;
    }
}

pub fn show(
    ui: &mut Ui,
    state: &mut DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    view: &mut LayoutViewState,
    client: &DaemonClient,
    mutated: &mut bool,
) {
    // Compact 40px top toolbar
    theme::view_toolbar(ui, "Spatial layout", |ui| {
        if theme::secondary_button(ui, "Auto-arrange")
            .on_hover_text("Neatly space all devices across the lighting canvas without overlap")
            .clicked()
        {
            client.send_and_refresh(IpcRequest::AutoArrangeLayout);
            *mutated = true;
        }
        ui.add_space(6.0);
        if theme::segment_pill(ui, "LEDs", view.show_leds).clicked() {
            view.show_leds = !view.show_leds;
        }
        ui.add_space(4.0);
        if theme::segment_pill(ui, "Snap", view.snap_to_grid).clicked() {
            view.snap_to_grid = !view.snap_to_grid;
        }
    });

    // Build flat list of arrangeable canvas items
    let mut items = Vec::new();
    for dev in &state.devices {
        items.push(CanvasItem {
            target_id: dev.id.clone(),
            label: dev.name.clone(),
            size: dev.size,
            led_positions: dev.led_positions.clone(),
            placement: dev.placement.clone(),
            is_subdevice: false,
        });
        for sub in &dev.subdevices {
            items.push(CanvasItem {
                target_id: format!("{}::{}", dev.id, sub.id),
                label: sub.name.clone(),
                size: sub.size,
                led_positions: sub.led_positions.clone(),
                placement: sub.placement.clone(),
                is_subdevice: true,
            });
        }
    }

    if let Some(ref sel) = view.selected_target_id {
        if !items.iter().any(|i| &i.target_id == sel) {
            view.selected_target_id = None;
        }
    }
    if view.selected_target_id.is_none() {
        view.selected_target_id = items.first().map(|i| i.target_id.clone());
    }

    let avail = ui.available_size();
    let inspector_w = (avail.x * 0.28).clamp(228.0, 272.0);
    let canvas_pane_w = (avail.x - inspector_w - 1.0).max(260.0);
    let pane_h = avail.y.max(200.0);

    let mut pending_update: Option<(String, LayoutPlacement)> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // LEFT PANE: Full-height interactive 320x200 Spatial Canvas
        ui.allocate_ui_with_layout(
            Vec2::new(canvas_pane_w, pane_h),
            Layout::top_down(Align::Center),
            |ui| {
                egui::Frame::new()
                    .fill(BG_GROUND)
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        let inner_w = (canvas_pane_w - 32.0).max(200.0);
                        let inner_h = (pane_h - 32.0).max(160.0);
                        let aspect = CANVAS_WIDTH as f32 / CANVAS_HEIGHT as f32;
                        let (draw_w, draw_h) = if inner_w / inner_h > aspect {
                            (inner_h * aspect, inner_h)
                        } else {
                            (inner_w, inner_w / aspect)
                        };

                        let pad_y = ((inner_h - draw_h) * 0.5).max(0.0);
                        if pad_y > 0.0 {
                            ui.add_space(pad_y);
                        }

                        let (canvas_rect, response) =
                            ui.allocate_exact_size(Vec2::new(draw_w, draw_h), Sense::click_and_drag());
                        let painter = ui.painter_at(canvas_rect);

                        // Background preview with comfortable dimming veil so boxes stay crisp even on solid #FFFFFF
                        painter.rect_filled(canvas_rect, CornerRadius::ZERO, BG_WELL);
                        if let Some(tex) = preview_tex {
                            painter.image(
                                tex.id(),
                                canvas_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            painter.rect_filled(
                                canvas_rect,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(12, 15, 20, 96),
                            );
                        }

                        // Subtle architectural 20-unit grid
                        let sx = canvas_rect.width() / CANVAS_WIDTH as f32;
                        let sy = canvas_rect.height() / CANVAS_HEIGHT as f32;
                        let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 18);
                        for gx in (20..CANVAS_WIDTH).step_by(20) {
                            let x = canvas_rect.left() + gx as f32 * sx;
                            painter.line_segment(
                                [Pos2::new(x, canvas_rect.top()), Pos2::new(x, canvas_rect.bottom())],
                                Stroke::new(1.0_f32, grid_col),
                            );
                        }
                        for gy in (20..CANVAS_HEIGHT).step_by(20) {
                            let y = canvas_rect.top() + gy as f32 * sy;
                            painter.line_segment(
                                [Pos2::new(canvas_rect.left(), y), Pos2::new(canvas_rect.right(), y)],
                                Stroke::new(1.0_f32, grid_col),
                            );
                        }
                        painter.rect_stroke(
                            canvas_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0_f32, BORDER_STRONG),
                            StrokeKind::Inside,
                        );

                        let to_screen = |cx: f32, cy: f32| {
                            Pos2::new(canvas_rect.left() + cx * sx, canvas_rect.top() + cy * sy)
                        };

                        // Smart hit-testing: check resize handle on selected item first, then smallest area box under pointer
                        if response.drag_started() || response.clicked() {
                            if let Some(ptr) = response.interact_pointer_pos() {
                                let mut grabbed_handle = false;
                                if response.drag_started() {
                                    if let Some(ref sel_id) = view.selected_target_id {
                                        if let Some(item) =
                                            items.iter().find(|i| &i.target_id == sel_id)
                                        {
                                            let r = item_screen_rect(item, &to_screen, sx, sy);
                                            let handle = Rect::from_center_size(
                                                r.right_bottom(),
                                                Vec2::splat(16.0),
                                            );
                                            if handle.contains(ptr) {
                                                view.resizing_target = Some(sel_id.clone());
                                                grabbed_handle = true;
                                            }
                                        }
                                    }
                                }

                                if !grabbed_handle {
                                    let mut best: Option<(String, f32)> = None;
                                    for item in &items {
                                        let rect = item_screen_rect(item, &to_screen, sx, sy);
                                        if rect.contains(ptr) {
                                            let area = rect.width() * rect.height();
                                            if best.as_ref().map(|(_, a)| area < *a).unwrap_or(true) {
                                                best = Some((item.target_id.clone(), area));
                                            }
                                        }
                                    }
                                    if let Some((hit_id, _)) = best {
                                        view.selected_target_id = Some(hit_id.clone());
                                        if response.drag_started() {
                                            view.dragging_target = Some(hit_id);
                                        }
                                    }
                                }
                            }
                        }

                        // Smooth 60+ FPS direct canvas resize
                        if response.dragged() {
                            if let Some(ref resize_id) = view.resizing_target.clone() {
                                if let Some(item) =
                                    items.iter_mut().find(|i| &i.target_id == resize_id)
                                {
                                    let delta = response.drag_delta();
                                    let base = item.size[0].max(item.size[1]).max(1) as f32;
                                    let dscale = (delta.x / sx + delta.y / sy) / (base * 1.4);
                                    item.placement.scale =
                                        (item.placement.scale + dscale).clamp(1.0, 20.0);
                                    pending_update =
                                        Some((resize_id.clone(), item.placement.clone()));
                                }
                            } else if let Some(ref drag_id) = view.dragging_target.clone() {
                                if let Some(item) =
                                    items.iter_mut().find(|i| &i.target_id == drag_id)
                                {
                                    let delta = response.drag_delta();
                                    let mut nx = (item.placement.x + delta.x / sx)
                                        .clamp(0.0, CANVAS_WIDTH as f32);
                                    let mut ny = (item.placement.y + delta.y / sy)
                                        .clamp(0.0, CANVAS_HEIGHT as f32);
                                    if view.snap_to_grid {
                                        nx = (nx / 10.0).round() * 10.0;
                                        ny = (ny / 10.0).round() * 10.0;
                                    }
                                    item.placement.x = nx;
                                    item.placement.y = ny;
                                    pending_update =
                                        Some((drag_id.clone(), item.placement.clone()));
                                }
                            }
                        }

                        if response.drag_stopped() {
                            view.dragging_target = None;
                            view.resizing_target = None;
                        }

                        // Draw unselected boxes first, then selected item cleanly on top
                        let mut order: Vec<usize> = (0..items.len()).collect();
                        order.sort_by_key(|&idx| {
                            view.selected_target_id.as_deref() == Some(&items[idx].target_id)
                        });

                        for idx in order {
                            let item = &items[idx];
                            let selected =
                                view.selected_target_id.as_deref() == Some(&item.target_id);
                            let rect = item_screen_rect(item, &to_screen, sx, sy);
                            let fill = if !item.placement.enabled {
                                Color32::from_rgba_unmultiplied(15, 17, 21, 165)
                            } else if selected {
                                Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 44)
                            } else {
                                Color32::from_rgba_unmultiplied(18, 22, 29, 108)
                            };
                            let border = if selected {
                                Stroke::new(2.0_f32, ACCENT)
                            } else {
                                Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(220, 228, 240, 140),
                                )
                            };
                            painter.rect(
                                rect,
                                CornerRadius::same(RADIUS_SMALL),
                                fill,
                                border,
                                StrokeKind::Inside,
                            );

                            if view.show_leds {
                                for pos in &item.led_positions {
                                    let [cx, cy] = CanvasFrame::project_point(
                                        &item.placement,
                                        item.size,
                                        *pos,
                                    );
                                    let p = to_screen(cx, cy);
                                    painter.circle_filled(
                                        p,
                                        3.0,
                                        Color32::from_rgba_unmultiplied(12, 14, 18, 180),
                                    );
                                    painter.circle_filled(
                                        p,
                                        1.9,
                                        Color32::from_rgba_unmultiplied(245, 248, 255, 235),
                                    );
                                }
                            }

                            // Crisp dark pill label
                            let short_lbl = short_canvas_label(&item.label);
                            let galley = painter.layout_no_wrap(
                                short_lbl,
                                FontId::proportional(10.5),
                                TEXT_PRIMARY,
                            );
                            let pw = galley.size().x + 8.0;
                            let ph = galley.size().y + 3.0;
                            let px = (rect.left() + 4.0).clamp(
                                canvas_rect.left() + 4.0,
                                (canvas_rect.right() - pw - 4.0).max(canvas_rect.left() + 4.0),
                            );
                            let py = (rect.top() + 4.0).clamp(
                                canvas_rect.top() + 4.0,
                                (canvas_rect.bottom() - ph - 4.0).max(canvas_rect.top() + 4.0),
                            );
                            let pill = Rect::from_min_size(Pos2::new(px, py), Vec2::new(pw, ph));
                            painter.rect_filled(
                                pill,
                                CornerRadius::same(3),
                                Color32::from_rgba_unmultiplied(15, 17, 21, 215),
                            );
                            painter.galley(
                                Pos2::new(pill.left() + 4.0, pill.top() + 1.5),
                                galley,
                                TEXT_PRIMARY,
                            );

                            // Bottom-right corner resize handle on selected item
                            if selected {
                                let handle = Rect::from_center_size(
                                    rect.right_bottom(),
                                    Vec2::splat(9.0),
                                );
                                painter.rect(
                                    handle,
                                    CornerRadius::same(2),
                                    Color32::WHITE,
                                    Stroke::new(1.5_f32, ACCENT),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                    });
            },
        );

        // 1px vertical seam separating canvas from right inspector
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, pane_h), Sense::hover());
        ui.painter().line_segment(
            [sep_rect.center_top(), sep_rect.center_bottom()],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );

        // RIGHT PANE: Scrollable Layers + Transform Inspector (NEVER clips!)
        ui.allocate_ui_with_layout(
            Vec2::new(inspector_w, pane_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                egui::Frame::new()
                    .fill(BG_SHELL)
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(inspector_w - 24.0, pane_h - 24.0));
                        egui::ScrollArea::vertical()
                            .id_salt("layout_right_inspector")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(theme::semibold("Layers", 12.5, TEXT_PRIMARY));
                                ui.add_space(6.0);

                                if items.is_empty() {
                                    ui.label(
                                        RichText::new("No active devices")
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                } else {
                                    for item in &items {
                                        let sel = view.selected_target_id.as_deref()
                                            == Some(&item.target_id);
                                        let rw = ui.available_width();
                                        let (rr, rresp) = ui.allocate_exact_size(
                                            Vec2::new(rw, 23.0),
                                            Sense::click(),
                                        );
                                        if sel {
                                            ui.painter().rect(
                                                rr,
                                                CornerRadius::same(RADIUS_SMALL),
                                                ACCENT_FILL,
                                                Stroke::new(1.0_f32, ACCENT_BORDER),
                                                StrokeKind::Inside,
                                            );
                                        } else if rresp.hovered() {
                                            ui.painter().rect_filled(
                                                rr,
                                                CornerRadius::same(RADIUS_SMALL),
                                                BG_SURFACE,
                                            );
                                        }
                                        let indent = if item.is_subdevice { 14.0 } else { 6.0 };
                                        let dot_col = if item.placement.enabled {
                                            if sel { ACCENT } else { TEXT_SECONDARY }
                                        } else {
                                            TEXT_MUTED
                                        };
                                        ui.painter().circle_filled(
                                            Pos2::new(rr.left() + indent + 3.0, rr.center().y),
                                            2.6,
                                            dot_col,
                                        );
                                        let lbl = short_canvas_label(&item.label);
                                        ui.painter().text(
                                            Pos2::new(rr.left() + indent + 11.0, rr.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            lbl,
                                            FontId::proportional(11.5),
                                            if sel { TEXT_PRIMARY } else { TEXT_SECONDARY },
                                        );
                                        if rresp.clicked() {
                                            view.selected_target_id = Some(item.target_id.clone());
                                        }
                                        ui.add_space(2.0);
                                    }
                                }

                                // Selected Layer Transform Inspector
                                if let Some(ref sel_id) = view.selected_target_id.clone() {
                                    if let Some(item) = items.iter().find(|i| &i.target_id == sel_id)
                                    {
                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);

                                        let mut pl = item.placement.clone();
                                        let mut edited = false;

                                        ui.horizontal(|ui| {
                                            ui.label(theme::semibold("Transform", 12.5, TEXT_PRIMARY));
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    edited |= theme::toggle_switch(
                                                        ui,
                                                        &mut pl.enabled,
                                                    )
                                                    .changed();
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new(short_canvas_label(&item.label))
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.add_space(8.0);

                                        let slider_w = (ui.available_width() - 78.0).max(74.0);
                                        ui.spacing_mut().slider_width = slider_w;

                                        egui::Grid::new("layout_transform_grid")
                                            .num_columns(2)
                                            .spacing([8.0, 6.0])
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("X")
                                                        .size(11.5)
                                                        .color(TEXT_SECONDARY),
                                                );
                                                edited |= ui
                                                    .add(
                                                        egui::Slider::new(
                                                            &mut pl.x,
                                                            0.0..=CANVAS_WIDTH as f32,
                                                        )
                                                        .fixed_decimals(0),
                                                    )
                                                    .changed();
                                                ui.end_row();

                                                ui.label(
                                                    RichText::new("Y")
                                                        .size(11.5)
                                                        .color(TEXT_SECONDARY),
                                                );
                                                edited |= ui
                                                    .add(
                                                        egui::Slider::new(
                                                            &mut pl.y,
                                                            0.0..=CANVAS_HEIGHT as f32,
                                                        )
                                                        .fixed_decimals(0),
                                                    )
                                                    .changed();
                                                ui.end_row();

                                                ui.label(
                                                    RichText::new("Scale")
                                                        .size(11.5)
                                                        .color(TEXT_SECONDARY),
                                                );
                                                edited |= ui
                                                    .add(
                                                        egui::Slider::new(&mut pl.scale, 1.0..=20.0)
                                                            .fixed_decimals(1),
                                                    )
                                                    .changed();
                                                ui.end_row();

                                                ui.label(
                                                    RichText::new("Angle")
                                                        .size(11.5)
                                                        .color(TEXT_SECONDARY),
                                                );
                                                edited |= ui
                                                    .add(
                                                        egui::Slider::new(
                                                            &mut pl.rotation_deg,
                                                            0.0..=360.0,
                                                        )
                                                        .suffix("°")
                                                        .fixed_decimals(0),
                                                    )
                                                    .changed();
                                                ui.end_row();
                                            });

                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Center")
                                                            .size(11.5)
                                                            .color(TEXT_PRIMARY),
                                                    )
                                                    .fill(BG_CONTROL)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(RADIUS_SMALL))
                                                    .min_size(Vec2::new(72.0, 24.0)),
                                                )
                                                .clicked()
                                            {
                                                pl.x = CANVAS_WIDTH as f32 * 0.5;
                                                pl.y = CANVAS_HEIGHT as f32 * 0.5;
                                                edited = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Reset scale")
                                                            .size(11.5)
                                                            .color(TEXT_PRIMARY),
                                                    )
                                                    .fill(BG_CONTROL)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(RADIUS_SMALL))
                                                    .min_size(Vec2::new(82.0, 24.0)),
                                                )
                                                .clicked()
                                            {
                                                pl.scale = 5.0;
                                                pl.rotation_deg = 0.0;
                                                edited = true;
                                            }
                                        });

                                        if edited {
                                            pending_update = Some((sel_id.clone(), pl));
                                        }
                                    }
                                }
                            });
                    });
            },
        );
    });

    if let Some((target_id, pl)) = pending_update {
        apply_placement_optimistic(state, &target_id, pl.clone());
        client.send(IpcRequest::SetPlacement {
            target_id,
            placement: pl,
        });
        *mutated = true;
    }
}

fn item_screen_rect(
    item: &CanvasItem,
    to_screen: &impl Fn(f32, f32) -> Pos2,
    sx: f32,
    sy: f32,
) -> Rect {
    let w = (item.size[0].max(1) as f32 * item.placement.scale).max(20.0);
    let h = (item.size[1].max(1) as f32 * item.placement.scale).max(16.0);
    let center = to_screen(item.placement.x, item.placement.y);
    Rect::from_center_size(center, Vec2::new(w * sx, h * sy))
}
