use crate::client::DaemonClient;
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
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

pub fn show(
    ui: &mut Ui,
    state: &DaemonStateSnapshot,
    preview_tex: Option<&TextureHandle>,
    view: &mut LayoutViewState,
    client: &mut DaemonClient,
    needs_refresh: &mut bool,
) {
    ui.heading("2D Spatial Canvas Layout");
    ui.label(
        RichText::new(
            "Drag devices and subdevices on the 320x200 virtual canvas to position their LEDs in real time.",
        )
        .weak(),
    );
    ui.add_space(6.0);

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

    // Apply smooth local drag override before next state refresh arrives
    if let Some((ref id, ref pl)) = view.local_override {
        if let Some(it) = items.iter_mut().find(|i| &i.target_id == id) {
            it.placement = pl.clone();
        }
    }

    let avail = ui.available_size();
    let max_w = (avail.x - 8.0).max(320.0);
    let max_h = (avail.y - 110.0).max(200.0);
    let aspect = CANVAS_WIDTH as f32 / CANVAS_HEIGHT as f32;
    let (draw_w, draw_h) = if max_w / max_h > aspect {
        (max_h * aspect, max_h)
    } else {
        (max_w, max_w / aspect)
    };

    let (canvas_rect, response) = ui.allocate_exact_size(Vec2::new(draw_w, draw_h), Sense::click_and_drag());
    let painter = ui.painter_at(canvas_rect);

    // Background or live preview texture
    if let Some(tex) = preview_tex {
        painter.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(canvas_rect, 4.0, Color32::from_rgb(20, 22, 28));
    }
    painter.rect_stroke(
        canvas_rect,
        4.0,
        Stroke::new(1.0_f32, Color32::from_gray(75)),
        StrokeKind::Inside,
    );

    let sx = canvas_rect.width() / CANVAS_WIDTH as f32;
    let sy = canvas_rect.height() / CANVAS_HEIGHT as f32;
    let to_screen = |cx: f32, cy: f32| Pos2::new(canvas_rect.left() + cx * sx, canvas_rect.top() + cy * sy);

    // Pointer interaction: select and drag boxes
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
                item.placement.x = (item.placement.x + delta.x / sx).clamp(0.0, CANVAS_WIDTH as f32);
                item.placement.y = (item.placement.y + delta.y / sy).clamp(0.0, CANVAS_HEIGHT as f32);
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

    // Paint device overlays and LED points
    for item in &items {
        let selected = view.selected_target_id.as_deref() == Some(&item.target_id);
        let rect = item_screen_rect(item, &to_screen, sx, sy);
        let fill = if !item.placement.enabled {
            Color32::from_rgba_unmultiplied(40, 40, 45, 110)
        } else if selected {
            Color32::from_rgba_unmultiplied(0, 190, 235, 55)
        } else {
            Color32::from_rgba_unmultiplied(20, 24, 30, 80)
        };
        let border = if selected {
            Stroke::new(2.0_f32, Color32::from_rgb(0, 215, 255))
        } else {
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(220, 230, 240, 160))
        };
        painter.rect_filled(rect, 3.0, fill);
        painter.rect_stroke(rect, 3.0, border, StrokeKind::Inside);

        for pos in &item.led_positions {
            let [cx, cy] = CanvasFrame::project_point(&item.placement, item.size, *pos);
            painter.circle_filled(to_screen(cx, cy), 2.5, Color32::from_rgba_unmultiplied(255, 255, 255, 200));
        }

        painter.text(
            Pos2::new(rect.left() + 4.0, rect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            &item.label,
            egui::FontId::proportional(11.0),
            Color32::WHITE,
        );
    }

    // Selected placement transform controls
    ui.add_space(8.0);
    if let Some(sel_id) = view.selected_target_id.clone() {
        if let Some(item) = items.iter().find(|i| i.target_id == sel_id) {
            let mut pl = item.placement.clone();
            let mut edited = false;
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&item.label).strong());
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
                        .add(egui::Slider::new(&mut pl.rotation_deg, 0.0..=360.0).text("Rot"))
                        .changed();
                    edited |= ui.checkbox(&mut pl.enabled, "Enabled").changed();
                });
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
        ui.label(RichText::new("No active devices to arrange on the canvas yet.").weak());
    } else {
        ui.label(RichText::new("Click any device box above to edit scale, rotation, or enabled state.").weak());
    }
}

fn item_screen_rect(
    item: &CanvasItem,
    to_screen: &impl Fn(f32, f32) -> Pos2,
    sx: f32,
    sy: f32,
) -> Rect {
    let w = (item.size[0].max(1) as f32 * item.placement.scale).max(16.0);
    let h = (item.size[1].max(1) as f32 * item.placement.scale).max(12.0);
    let center = to_screen(item.placement.x, item.placement.y);
    Rect::from_center_size(center, Vec2::new(w * sx, h * sy))
}
