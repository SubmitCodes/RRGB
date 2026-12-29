use crate::theme::{BG_HOVER, RADIUS_SMALL};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub enum IconKind {
    Devices,
    Layout,
    Effects,
    Cooling,
    Monitoring,
    Settings,
    Curve,
    Calibrate,
    Customize,
    ChevronDown,
    ChevronUp,
}

/// Draw a clean 16x16 1.5px-stroke vector line icon in the given color.
pub fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;

    match kind {
        IconKind::Devices => {
            let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.35));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for offset in [-r * 0.35, r * 0.35] {
                painter.line_segment([Pos2::new(c.x + offset, box_r.top() - 2.5), Pos2::new(c.x + offset, box_r.top())], stroke);
                painter.line_segment([Pos2::new(c.x + offset, box_r.bottom()), Pos2::new(c.x + offset, box_r.bottom() + 2.5)], stroke);
                painter.line_segment([Pos2::new(box_r.left() - 2.5, c.y + offset), Pos2::new(box_r.left(), c.y + offset)], stroke);
                painter.line_segment([Pos2::new(box_r.right(), c.y + offset), Pos2::new(box_r.right() + 2.5, c.y + offset)], stroke);
            }
        }
        IconKind::Layout => {
            let outer = Rect::from_center_size(c, Vec2::splat(r * 1.8));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([Pos2::new(outer.left(), c.y - 1.0), Pos2::new(outer.right(), c.y - 1.0)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - 1.0), Pos2::new(c.x, outer.bottom())], stroke);
        }
        IconKind::Effects => {
            let mut pts = Vec::with_capacity(13);
            for i in 0..=12 {
                let t = i as f32 / 12.0;
                let x = c.x - r + t * r * 2.0;
                let y = c.y - (t * TAU).sin() * (r * 0.55);
                pts.push(Pos2::new(x, y));
            }
            painter.add(Shape::line(pts, stroke));
        }
        IconKind::Cooling => {
            painter.circle_stroke(c, r * 0.28, stroke);
            for i in 0..3 {
                let a = (i as f32 / 3.0) * TAU - std::f32::consts::FRAC_PI_2;
                let a2 = a + 0.55;
                let p0 = Pos2::new(c.x + a.cos() * r * 0.3, c.y + a.sin() * r * 0.3);
                let p1 = Pos2::new(c.x + a.cos() * r * 0.95, c.y + a.sin() * r * 0.95);
                let p2 = Pos2::new(c.x + a2.cos() * r * 0.8, c.y + a2.sin() * r * 0.8);
                painter.add(Shape::line(vec![p0, p1, p2], stroke));
            }
        }
        IconKind::Monitoring => {
            let pts = vec![
                Pos2::new(c.x - r, c.y + r * 0.1),
                Pos2::new(c.x - r * 0.45, c.y + r * 0.1),
                Pos2::new(c.x - r * 0.15, c.y - r * 0.65),
                Pos2::new(c.x + r * 0.2, c.y + r * 0.55),
                Pos2::new(c.x + r * 0.5, c.y - r * 0.15),
                Pos2::new(c.x + r, c.y - r * 0.15),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        IconKind::Settings => {
            for (dy, knob_x) in [(-r * 0.55, -r * 0.25), (0.0, r * 0.3), (r * 0.55, -r * 0.1)] {
                let y = c.y + dy;
                painter.line_segment([Pos2::new(c.x - r, y), Pos2::new(c.x + r, y)], stroke);
                painter.circle_filled(Pos2::new(c.x + knob_x, y), 2.1, color);
            }
        }
        IconKind::Curve => {
            let pts = vec![
                Pos2::new(c.x - r, c.y + r * 0.65),
                Pos2::new(c.x - r * 0.3, c.y + r * 0.5),
                Pos2::new(c.x + r * 0.3, c.y - r * 0.25),
                Pos2::new(c.x + r, c.y - r * 0.7),
            ];
            painter.add(Shape::line(pts, stroke));
            painter.circle_filled(Pos2::new(c.x - r * 0.3, c.y + r * 0.5), 1.8, color);
            painter.circle_filled(Pos2::new(c.x + r * 0.3, c.y - r * 0.25), 1.8, color);
        }
        IconKind::Calibrate => {
            painter.circle_stroke(c, r * 0.78, stroke);
            painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y - r * 0.55)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y + r * 0.55), Pos2::new(c.x, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x - r * 0.55, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x + r * 0.55, c.y), Pos2::new(c.x + r, c.y)], stroke);
        }
        IconKind::Customize => {
            let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.65));
            painter.rect_stroke(box_r, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.circle_filled(Pos2::new(c.x - r * 0.3, c.y - r * 0.25), 1.5, color);
            painter.circle_filled(Pos2::new(c.x + r * 0.3, c.y - r * 0.25), 1.5, color);
            painter.circle_filled(Pos2::new(c.x, c.y + r * 0.3), 1.5, color);
        }
        IconKind::ChevronDown => {
            let pts = vec![
                Pos2::new(c.x - r * 0.65, c.y - r * 0.25),
                Pos2::new(c.x, c.y + r * 0.4),
                Pos2::new(c.x + r * 0.65, c.y - r * 0.25),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        IconKind::ChevronUp => {
            let pts = vec![
                Pos2::new(c.x - r * 0.65, c.y + r * 0.25),
                Pos2::new(c.x, c.y - r * 0.4),
                Pos2::new(c.x + r * 0.65, c.y + r * 0.25),
            ];
            painter.add(Shape::line(pts, stroke));
        }
    }
}

/// Quiet 28x28 borderless icon button with subtle surface hover and tooltip.
pub fn icon_button(ui: &mut Ui, kind: IconKind, color: Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), BG_HOVER);
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
    let fg = if resp.hovered() {
        crate::theme::TEXT_PRIMARY
    } else {
        color
    };
    paint_icon(ui.painter(), icon_rect, kind, fg);
    resp.on_hover_text(tooltip)
}
