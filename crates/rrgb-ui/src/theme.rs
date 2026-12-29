use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText,
    Stroke, Visuals,
};
use std::path::Path;
use std::sync::Arc;

// RRGB Graphite & Copper-Ember Design System
// Tonal surface elevation carries the hierarchy — minimal borders, comfortable dark contrast.
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(17, 17, 20); // #111114
pub const BG_PAGE: Color32 = Color32::from_rgb(22, 22, 26); // #16161a
pub const BG_CARD: Color32 = Color32::from_rgb(31, 31, 37); // #1f1f25
pub const BG_WELL: Color32 = Color32::from_rgb(20, 20, 25); // #141419
pub const BG_RAISED: Color32 = Color32::from_rgb(42, 42, 51); // #2a2a33
pub const BG_HOVER: Color32 = Color32::from_rgb(52, 52, 63); // #34343f
pub const BG_ACTIVE: Color32 = Color32::from_rgb(62, 62, 74); // #3e3e4a

// Whisper-quiet opaque dividers (never invalid premultiplied alpha!)
pub const HAIRLINE: Color32 = Color32::from_rgb(40, 40, 49); // #282831
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgb(56, 56, 68); // #383844

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 240, 244); // #f0f0f4
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(168, 168, 180); // #a8a8b4
pub const TEXT_MUTED: Color32 = Color32::from_rgb(124, 124, 138); // #7c7c8a

// Signature RRGB copper-ember accent
pub const ACCENT: Color32 = Color32::from_rgb(224, 122, 61); // #e07a3d

// Muted semantic tones seated cleanly inside graphite
pub const POSITIVE: Color32 = Color32::from_rgb(76, 195, 138); // #4cc38a
pub const WARNING: Color32 = Color32::from_rgb(224, 165, 60); // #e0a53c
pub const NEGATIVE: Color32 = Color32::from_rgb(235, 92, 97); // #eb5c61
pub const DANGER_BG: Color32 = Color32::from_rgb(52, 30, 34); // #341e22

pub const RADIUS_CARD: u8 = 12;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_SMALL: u8 = 6;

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
    visuals.panel_fill = BG_PAGE;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = BG_CARD;
    visuals.code_bg_color = BG_WELL;

    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE_STRONG);
    visuals.window_shadow = Shadow {
        offset: [0, 14],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(135),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(115),
    };

    // Quiet graphite selection (never neon blocks)
    visuals.selection.bg_fill = BG_RAISED;
    visuals.selection.stroke = Stroke::NONE;
    visuals.hyperlink_color = ACCENT;

    // Non-interactive (separators, static frames)
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    // Default interactive controls — borderless raised chips for a clean, low-noise desktop look
    visuals.widgets.inactive.bg_fill = BG_RAISED;
    visuals.widgets.inactive.weak_bg_fill = BG_RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, HAIRLINE_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(20);
    style.spacing.slider_width = 160.0;
    style.spacing.combo_height = 220.0;
    style.interaction.tooltip_delay = 0.25;
    ctx.set_style(style);
}

fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load native Windows Segoe UI (regular + semibold) and Cascadia Mono / Consolas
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
    for path in [r"C:\Windows\Fonts\seguisb.ttf", r"C:\Windows\Fonts\segoeuib.ttf"] {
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

/// Clean elevated card — relies on soft surface elevation rather than harsh outline borders.
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(18))
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(semibold(label, 13.0, BG_PAGE))
            .fill(TEXT_PRIMARY)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT_PRIMARY).size(13.0))
            .fill(BG_RAISED)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

pub fn danger_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(semibold(label, 13.0, NEGATIVE))
            .fill(DANGER_BG)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(semibold(title, 24.0, TEXT_PRIMARY));
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(subtitle).size(13.5).color(TEXT_SECONDARY));
    }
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
