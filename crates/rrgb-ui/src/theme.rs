use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, Visuals,
};
use std::path::Path;
use std::sync::Arc;

// RRGB Native Windows Slate Design System
// Grounded obsidian-slate planes, crisp 1px structural seams, restrained cobalt-steel control accent,
// and live hardware LED color ribbons as the product's unmistakable signature.
pub const BG_SHELL: Color32 = Color32::from_rgb(15, 17, 21); // #0f1115 (sidebar & chrome)
pub const BG_GROUND: Color32 = Color32::from_rgb(20, 23, 29); // #14171d (main workspace)
pub const BG_SURFACE: Color32 = Color32::from_rgb(27, 31, 39); // #1b1f27 (panels & cards)
pub const BG_WELL: Color32 = Color32::from_rgb(16, 19, 24); // #101318 (recessed wells & plots)
pub const BG_CONTROL: Color32 = Color32::from_rgb(35, 40, 51); // #232833 (buttons & inputs)
pub const BG_CONTROL_HOVER: Color32 = Color32::from_rgb(44, 51, 65); // #2c3341
pub const BG_CONTROL_ACTIVE: Color32 = Color32::from_rgb(53, 62, 79); // #353e4f

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(36, 42, 53); // #242a35
pub const BORDER_STRONG: Color32 = Color32::from_rgb(52, 61, 77); // #343d4d

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 247); // #eef2f7
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(157, 167, 183); // #9da7b7
pub const TEXT_MUTED: Color32 = Color32::from_rgb(111, 122, 140); // #6f7a8c

// Crisp Windows-native control accent (distinct from SignalRGB cyan)
pub const ACCENT: Color32 = Color32::from_rgb(79, 140, 255); // #4f8cff
pub const ACCENT_FILL: Color32 = Color32::from_rgb(30, 44, 68); // #1e2c44 (selected surface tint)
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(66, 114, 204); // #4272cc

pub const POSITIVE: Color32 = Color32::from_rgb(52, 211, 153); // #34d399
pub const POSITIVE_BG: Color32 = Color32::from_rgb(22, 46, 40);
pub const WARNING: Color32 = Color32::from_rgb(245, 158, 11); // #f59e0b
pub const WARNING_BG: Color32 = Color32::from_rgb(51, 39, 22);
pub const NEGATIVE: Color32 = Color32::from_rgb(248, 113, 113); // #f87171
pub const DANGER_BG: Color32 = Color32::from_rgb(56, 28, 32);

pub const RADIUS_PANEL: u8 = 8;
pub const RADIUS_CONTROL: u8 = 6;
pub const RADIUS_SMALL: u8 = 4;

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, semibold_family()))
        .color(color)
}

pub fn apply_theme(ctx: &egui::Context) {
    install_windows_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_GROUND;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.code_bg_color = BG_WELL;

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };

    visuals.selection.bg_fill = ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = ACCENT;

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = BG_CONTROL;
    visuals.widgets.inactive.weak_bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = BG_CONTROL_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_CONTROL_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.slider_width = 140.0;
    style.spacing.combo_height = 220.0;
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    style.interaction.tooltip_delay = 0.2;
    ctx.set_style(style);
}

fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let mut loaded_regular = false;
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\SegUIVar.ttf",
    ] {
        if Path::new(path).exists() {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("win_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "win_ui".to_owned());
                loaded_regular = true;
                break;
            }
        }
    }

    let mut semibold_stack = Vec::new();
    for path in [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
    ] {
        if Path::new(path).exists() {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "win_ui_sb".to_owned(),
                    Arc::new(FontData::from_owned(bytes)),
                );
                semibold_stack.push("win_ui_sb".to_owned());
                break;
            }
        }
    }
    if loaded_regular {
        semibold_stack.push("win_ui".to_owned());
    }
    if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional).cloned() {
        for f in default_prop {
            if !semibold_stack.contains(&f) {
                semibold_stack.push(f);
            }
        }
    }
    fonts.families.insert(semibold_family(), semibold_stack);

    for path in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if Path::new(path).exists() {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("win_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
                fonts
                    .families
                    .entry(FontFamily::Monospace)
                    .or_default()
                    .insert(0, "win_mono".to_owned());
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// Clean elevated surface frame with subtle 1px slate seam.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_PANEL))
        .inner_margin(Margin::same(14))
}

pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(semibold(label, 12.5, Color32::WHITE))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

pub fn secondary_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT_PRIMARY).size(12.5))
            .fill(BG_CONTROL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(semibold(label, 12.5, NEGATIVE))
            .fill(DANGER_BG)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(94, 42, 48)))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

/// Compact native Windows-style segmented button inside a dark well.
pub fn segment_pill(ui: &mut Ui, label: &str, active: bool) -> Response {
    let font = if active {
        FontId::new(12.5, semibold_family())
    } else {
        FontId::proportional(12.5)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_PRIMARY);
    let size = Vec2::new(galley.size().x + 22.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(RADIUS_SMALL),
            ACCENT_FILL,
            Stroke::new(1.0_f32, ACCENT_BORDER),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), BG_CONTROL);
    }

    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );
    resp
}

/// Compact toggle switch (native Windows Fluent style) for device/feature on/off states.
pub fn toggle_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(34.0, 18.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired_size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let how_on = ui.ctx().animate_bool_responsive(resp.id, *on);
    let radius = rect.height() * 0.5;
    let track_col = Color32::from_rgb(
        (BG_CONTROL.r() as f32 + (ACCENT.r() as f32 - BG_CONTROL.r() as f32) * how_on) as u8,
        (BG_CONTROL.g() as f32 + (ACCENT.g() as f32 - BG_CONTROL.g() as f32) * how_on) as u8,
        (BG_CONTROL.b() as f32 + (ACCENT.b() as f32 - BG_CONTROL.b() as f32) * how_on) as u8,
    );
    let border = if *on { ACCENT } else { BORDER_STRONG };
    ui.painter().rect(
        rect,
        CornerRadius::same(radius as u8),
        track_col,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    ui.painter().circle_filled(
        Pos2::new(knob_x, rect.center().y),
        radius - 3.0,
        if *on { Color32::WHITE } else { TEXT_SECONDARY },
    );
    resp
}

/// Compact 40px native top toolbar strip inside a view — keeps vertical space focused on work.
pub fn view_toolbar(ui: &mut Ui, title: &str, right_actions: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(BG_GROUND)
        .inner_margin(Margin::symmetric(20, 10))
        .show(ui, |ui| {
            ui.set_min_height(28.0);
            ui.horizontal(|ui| {
                ui.label(semibold(title, 16.5, TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    right_actions(ui);
                });
            });
        });
    let rect = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top()),
            Pos2::new(rect.right(), rect.top()),
        ],
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );
}

/// Signature RRGB detail: live multi-LED preview strip sampled from real rendered RGB colors.
pub fn paint_led_ribbon(painter: &egui::Painter, rect: Rect, colors: &[rrgb_core::Rgb]) {
    painter.rect_filled(rect, CornerRadius::same(2), BG_WELL);
    if colors.is_empty() {
        return;
    }
    let n = colors.len();
    let seg_w = rect.width() / n as f32;
    for (i, c) in colors.iter().enumerate() {
        let x0 = rect.left() + i as f32 * seg_w;
        let x1 = if i + 1 == n {
            rect.right()
        } else {
            x0 + seg_w + 0.5
        };
        let r = Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom()));
        painter.rect_filled(
            r,
            if i == 0 {
                CornerRadius {
                    nw: 2,
                    sw: 2,
                    ne: 0,
                    se: 0,
                }
            } else if i + 1 == n {
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 2,
                    se: 2,
                }
            } else {
                CornerRadius::ZERO
            },
            Color32::from_rgb(c.r, c.g, c.b),
        );
    }
}

pub fn status_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(semibold(text, 11.0, fg));
        });
}

pub fn format_rpm(rpm: u32) -> String {
    if rpm >= 1000 {
        format!("{},{:03}", rpm / 1000, rpm % 1000)
    } else {
        rpm.to_string()
    }
}

pub fn short_fan_title(name: &str, source: &str, custom: Option<&str>) -> String {
    if let Some(c) = custom.filter(|s| !s.trim().is_empty()) {
        return c.to_string();
    }
    name.strip_prefix(source)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
        .to_string()
}
