use crate::theme::{BG_CONTROL_HOVER, RADIUS_SMALL, TEXT_PRIMARY};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum IconKind {
    // Navigation
    Devices,
    Layout,
    Effects,
    Cooling,
    Monitoring,
    Settings,
    // Hardware types
    Motherboard,
    Gpu,
    Ram,
    FanHub,
    LedStrip,
    // Actions
    Curve,
    Calibrate,
    Customize,
    Identify,
    Refresh,
    AutoArrange,
    Plus,
    Close,
    ChevronDown,
    ChevronUp,
    Warning,
}

impl IconKind {
    pub fn for_device_type(device_type: &str, name: &str) -> Self {
        let dt = device_type.to_ascii_lowercase();
        let nm = name.to_ascii_lowercase();
        if dt.contains("gpu") || nm.contains("rtx") || nm.contains("gtx") || nm.contains("radeon") {
            Self::Gpu
        } else if dt.contains("memory") || dt.contains("dram") || dt.contains("ram") {
            Self::Ram
        } else if dt.contains("motherboard") || nm.contains("motherboard") || nm.contains("aura") {
            Self::Motherboard
        } else if dt.contains("strip") || dt.contains("wled") || nm.contains("wled") {
            Self::LedStrip
        } else {
            Self::FanHub
        }
    }
}

/// Draw a clean 16x16 1.5px-stroke vector line icon in the given color.
pub fn paint_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;

    match kind {
        IconKind::Devices | IconKind::Motherboard => {
            let box_r = Rect::from_center_size(c, Vec2::splat(r * 1.35));
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for offset in [-r * 0.35, r * 0.35] {
                painter.line_segment(
                    [Pos2::new(c.x + offset, box_r.top() - 2.4), Pos2::new(c.x + offset, box_r.top())],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x + offset, box_r.bottom()), Pos2::new(c.x + offset, box_r.bottom() + 2.4)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(box_r.left() - 2.4, c.y + offset), Pos2::new(box_r.left(), c.y + offset)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(box_r.right(), c.y + offset), Pos2::new(box_r.right() + 2.4, c.y + offset)],
                    stroke,
                );
            }
        }
        IconKind::Gpu => {
            let card = Rect::from_center_size(c, Vec2::new(r * 2.0, r * 1.25));
            painter.rect_stroke(card, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.circle_stroke(Pos2::new(c.x - r * 0.38, c.y), r * 0.32, stroke);
            painter.circle_stroke(Pos2::new(c.x + r * 0.38, c.y), r * 0.32, stroke);
        }
        IconKind::Ram => {
            let stick = Rect::from_center_size(c, Vec2::new(r * 2.0, r * 1.1));
            painter.rect_stroke(stick, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for i in [-0.55_f32, 0.0, 0.55] {
                painter.line_segment(
                    [
                        Pos2::new(c.x + r * i, stick.top() + 2.0),
                        Pos2::new(c.x + r * i, stick.bottom() - 2.0),
                    ],
                    stroke,
                );
            }
            painter.line_segment(
                [
                    Pos2::new(stick.left() + 2.0, stick.bottom() + 2.2),
                    Pos2::new(stick.right() - 2.0, stick.bottom() + 2.2),
                ],
                stroke,
            );
        }
        IconKind::FanHub => {
            let outer = Rect::from_center_size(c, Vec2::splat(r * 1.8));
            painter.rect_stroke(outer, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.circle_stroke(c, r * 0.42, stroke);
            painter.circle_filled(c, 1.5, color);
        }
        IconKind::LedStrip => {
            let bar = Rect::from_center_size(c, Vec2::new(r * 2.0, r * 0.72));
            painter.rect_stroke(bar, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for i in [-0.55_f32, 0.0, 0.55] {
                painter.circle_filled(Pos2::new(c.x + r * i, c.y), 1.4, color);
            }
        }
        IconKind::Layout => {
            let outer = Rect::from_center_size(c, Vec2::splat(r * 1.8));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(outer.left(), c.y - 1.0), Pos2::new(outer.right(), c.y - 1.0)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - 1.0), Pos2::new(c.x, outer.bottom())],
                stroke,
            );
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
                painter.circle_filled(Pos2::new(c.x + knob_x, y), 2.0, color);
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
        IconKind::Identify => {
            painter.circle_stroke(c, r * 0.42, stroke);
            for i in 0..8 {
                let a = (i as f32 / 8.0) * TAU;
                painter.line_segment(
                    [
                        Pos2::new(c.x + a.cos() * r * 0.68, c.y + a.sin() * r * 0.68),
                        Pos2::new(c.x + a.cos() * r * 1.0, c.y + a.sin() * r * 1.0),
                    ],
                    stroke,
                );
            }
        }
        IconKind::Refresh => {
            let mut pts = Vec::with_capacity(14);
            for i in 0..=12 {
                let a = -0.3 + (i as f32 / 12.0) * (TAU * 0.78);
                pts.push(Pos2::new(c.x + a.cos() * r * 0.78, c.y + a.sin() * r * 0.78));
            }
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + r * 0.75, c.y - r * 0.24);
            painter.line_segment([tip, Pos2::new(tip.x - 3.5, tip.y - 2.5)], stroke);
            painter.line_segment([tip, Pos2::new(tip.x + 1.5, tip.y - 4.0)], stroke);
        }
        IconKind::AutoArrange => {
            let s = r * 0.72;
            for (dx, dy) in [(-s * 0.65, -s * 0.65), (s * 0.65, -s * 0.65), (-s * 0.65, s * 0.65), (s * 0.65, s * 0.65)] {
                painter.rect_stroke(
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(s)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Inside,
                );
            }
        }
        IconKind::Plus => {
            painter.line_segment([Pos2::new(c.x - r * 0.7, c.y), Pos2::new(c.x + r * 0.7, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - r * 0.7), Pos2::new(c.x, c.y + r * 0.7)], stroke);
        }
        IconKind::Close => {
            let d = r * 0.6;
            painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], stroke);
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
        IconKind::Warning => {
            let pts = vec![
                Pos2::new(c.x, c.y - r * 0.85),
                Pos2::new(c.x + r * 0.9, c.y + r * 0.75),
                Pos2::new(c.x - r * 0.9, c.y + r * 0.75),
                Pos2::new(c.x, c.y - r * 0.85),
            ];
            painter.add(Shape::line(pts, stroke));
            painter.line_segment([Pos2::new(c.x, c.y - r * 0.2), Pos2::new(c.x, c.y + r * 0.25)], stroke);
            painter.circle_filled(Pos2::new(c.x, c.y + r * 0.5), 1.0, color);
        }
    }
}

/// Quiet 26x26 borderless icon button with subtle hover fill and tooltip.
pub fn icon_button(ui: &mut Ui, kind: IconKind, color: Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), BG_CONTROL_HOVER);
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
    let fg = if resp.hovered() { TEXT_PRIMARY } else { color };
    paint_icon(ui.painter(), icon_rect, kind, fg);
    resp.on_hover_text(tooltip)
}
