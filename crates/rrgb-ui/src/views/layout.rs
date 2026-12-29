use crate::client::DaemonClient;
use crate::theme::{
    self, ACCENT, BG_WELL, RADIUS_CONTROL, RADIUS_SMALL, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle,
    Ui, Vec2,
};
use rrgb_core::{
    CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame, DaemonStateSnapshot, IpcRequest, LayoutPlacement,
};
use std::time::{Duration, Instant};

pub struct LayoutViewState {
    pub selected_target_id: Option<String>,
    pub dragging_target: Option<String>,
    pub local_override: Option<(String, LayoutPlacement)>,
    pub last_ipc_push: Instant,
}

impl Default for LayoutViewState {
    fn default() -> Self {
        Self {
            selected_target_id: None,
            dragging_target: None,
            local_override: None,
            last_ipc_push: Instant::now() - Duration::from_secs(1),
        }
    }
}

struct CanvasItem {
    target_id: String,
    label: String,
    size: [u32; 2],
    led_positions: Vec<[f32; 2]>,
    placement: LayoutPlacement,
}

fn short_canvas_label(raw: &str) -> String {
    let trimmed = raw
        .replace("RGB Hub (Ports 1-6) - ", "")
        .replace("ARGB Fan - ", "Fan ")
        .replace(" (Corsair SP/ML)", "")
        .replace(" (Corsair HD/LL Inner)", "")
        .replace("NVIDIA GeForce ", "");
    if trimmed.chars().count() > 26 {
        let mut s: String = trimmed.chars().take(25).collect();
        s.push('…');
        s
    } else {
        trimmed
    }
}

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    view: &mut LayoutViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    theme::page_header(
        ui,
        "Spatial layout",
        "Position and scale devices on the 320×200 lighting canvas",
    );
    ui.add_space(20.0);

    let mut items = Vec::new();
    for dev in &state.devices {
        items.push(CanvasItem {
            target_id: dev.id.clone(),
            label: dev.name.clone(),
            size: dev.size,
            led_positions: dev.led_positions.clone(),
            placement: dev.placement.clone(),
        });
        for sub in &dev.subdevices {
            items.push(CanvasItem {
                target_id: format!("{}::{}", dev.id, sub.id),
                label: sub.name.clone(),
                size: sub.size,
                led_positions: sub.led_positions.clone(),
                placement: sub.placement.clone(),
            });
        }
    }

    if let Some((ref id, ref pl)) = view.local_override {
        if let Some(it) = items.iter_mut().find(|i| &i.target_id == id) {
            it.placement = pl.clone();
        }
    }

    let avail = ui.available_size();
    let max_w = (avail.x - 4.0).max(320.0);
    let max_h = (avail.y - 96.0).max(200.0);
    let aspect = CANVAS_WIDTH as f32 / CANVAS_HEIGHT as f32;
    let (draw_w, draw_h) = if max_w / max_h > aspect {
        (max_h * aspect, max_h)
    } else {
        (max_w, max_w / aspect)
    };

    let (canvas_rect, response) =
        ui.allocate_exact_size(Vec2::new(draw_w, draw_h), Sense::click_and_drag());
    let painter = ui.painter_at(canvas_rect);

    if let Some(tex) = preview_tex {
        painter.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(canvas_rect, CornerRadius::same(RADIUS_CONTROL), BG_WELL);
    }

    let sx = canvas_rect.width() / CANVAS_WIDTH as f32;
    let sy = canvas_rect.height() / CANVAS_HEIGHT as f32;
    let to_screen = |cx: f32, cy: f32| {
        Pos2::new(canvas_rect.left() + cx * sx, canvas_rect.top() + cy * sy)
    };

    if response.drag_started() || response.clicked() {
        if let Some(ptr) = response.interact_pointer_pos() {
            let mut hit = None;
            for item in items.iter().rev() {
                let rect = item_screen_rect(item, &to_screen, sx, sy);
                if rect.contains(ptr) {
                    hit = Some(item.target_id.clone());
                    break;
                }
            }
            view.selected_target_id = hit.clone();
            if response.drag_started() {
                view.dragging_target = hit;
            }
        }
    }

    if response.dragged() {
        if let Some(ref drag_id) = view.dragging_target.clone() {
            if let Some(item) = items.iter_mut().find(|i| &i.target_id == drag_id) {
                let delta = response.drag_delta();
                item.placement.x =
                    (item.placement.x + delta.x / sx).clamp(0.0, CANVAS_WIDTH as f32);
                item.placement.y =
                    (item.placement.y + delta.y / sy).clamp(0.0, CANVAS_HEIGHT as f32);
                view.local_override = Some((drag_id.clone(), item.placement.clone()));

                if view.last_ipc_push.elapsed() >= Duration::from_millis(33) {
                    let _ = client.request(&IpcRequest::SetPlacement {
                        target_id: drag_id.clone(),
                        placement: item.placement.clone(),
                    });
                    view.last_ipc_push = Instant::now();
                }
            }
        }
    }

    if response.drag_stopped() {
        if let Some((drag_id, pl)) = view.local_override.take() {
            let _ = client.request(&IpcRequest::SetPlacement {
                target_id: drag_id,
                placement: pl,
            });
            *needs_refresh = true;
        }
        view.dragging_target = None;
    }

    for item in &items {
        let selected = view.selected_target_id.as_deref() == Some(&item.target_id);
        let rect = item_screen_rect(item, &to_screen, sx, sy);
        let fill = if !item.placement.enabled {
            Color32::from_rgba_unmultiplied(15, 15, 19, 150)
        } else if selected {
            Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 44)
        } else {
            Color32::from_rgba_unmultiplied(15, 15, 19, 86)
        };
        let border = if selected {
            Stroke::new(2.0_f32, ACCENT)
        } else {
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 245, 248, 160))
        };
        painter.rect(rect, CornerRadius::same(RADIUS_SMALL), fill, border, StrokeKind::Inside);

        for pos in &item.led_positions {
            let [cx, cy] = CanvasFrame::project_point(&item.placement, item.size, *pos);
            let p = to_screen(cx, cy);
            painter.circle_filled(p, 3.3, Color32::from_rgba_unmultiplied(15, 15, 19, 170));
            painter.circle_filled(p, 2.2, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
        }

        // Legible dark backing pill behind each device label
        let short_lbl = short_canvas_label(&item.label);
        let font = FontId::proportional(11.0);
        let galley = painter.layout_no_wrap(short_lbl, font, TEXT_PRIMARY);
        let pill_w = galley.size().x + 10.0;
        let pill_h = galley.size().y + 4.0;
        let pill_x = (rect.left() + 4.0).clamp(
            canvas_rect.left() + 4.0,
            (canvas_rect.right() - pill_w - 4.0).max(canvas_rect.left() + 4.0),
        );
        let pill_y = (rect.top() + 4.0).clamp(
            canvas_rect.top() + 4.0,
            (canvas_rect.bottom() - pill_h - 4.0).max(canvas_rect.top() + 4.0),
        );
        let pill = Rect::from_min_size(Pos2::new(pill_x, pill_y), Vec2::new(pill_w, pill_h));
        painter.rect_filled(
            pill,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(16, 16, 20, 205),
        );
        painter.galley(Pos2::new(pill.left() + 5.0, pill.top() + 2.0), galley, TEXT_PRIMARY);
    }

    ui.add_space(16.0);
    theme::card_frame().show(ui, |ui| {
        ui.set_min_width((draw_w - 36.0).max(240.0));
        if let Some(sel_id) = view.selected_target_id.clone() {
            if let Some(item) = items.iter().find(|i| i.target_id == sel_id) {
                let mut pl = item.placement.clone();
                let mut edited = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::semibold(&item.label, 13.5, TEXT_PRIMARY));
                    ui.add_space(12.0);
                    edited |= ui
                        .add(egui::Slider::new(&mut pl.x, 0.0..=CANVAS_WIDTH as f32).text("X"))
                        .changed();
                    edited |= ui
                        .add(egui::Slider::new(&mut pl.y, 0.0..=CANVAS_HEIGHT as f32).text("Y"))
                        .changed();
                    edited |= ui
                        .add(egui::Slider::new(&mut pl.scale, 1.0..=24.0).text("Scale"))
                        .changed();
                    edited |= ui
                        .add(egui::Slider::new(&mut pl.rotation_deg, 0.0..=360.0).text("Angle"))
                        .changed();
                    edited |= ui.checkbox(&mut pl.enabled, "Enabled").changed();
                });
                if edited {
                    let _ = client.request(&IpcRequest::SetPlacement {
                        target_id: sel_id,
                        placement: pl,
                    });
                    *needs_refresh = true;
                }
            }
        } else if items.is_empty() {
            ui.label(RichText::new("No active devices to arrange").size(13.0).color(TEXT_MUTED));
        } else {
            ui.label(
                RichText::new("Click any device box above to adjust position, scale, or rotation")
                    .size(13.0)
                    .color(TEXT_SECONDARY),
            );
        }
    });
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
