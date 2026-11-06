//! Graphite dark visual theme for Vividex.

use egui::{Color32, Stroke, Style, Visuals};

pub struct GraphiteTheme;

impl GraphiteTheme {
    pub const BG_BASE: Color32 = Color32::from_rgb(14, 17, 23); // #0e1117
    pub const BG_SURFACE: Color32 = Color32::from_rgb(20, 24, 34); // #141822
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 34, 48); // #1c2230
    pub const BORDER_MUTED: Color32 = Color32::from_rgb(43, 50, 69); // #2b3245
    pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(59, 130, 246); // #3b82f6
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(96, 165, 250); // #60a5fa
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(248, 250, 252); // #f8fafc
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184); // #94a3b8

    pub fn apply(ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(Self::TEXT_PRIMARY);

        // Window & Panel backgrounds
        visuals.panel_fill = Self::BG_SURFACE;
        visuals.window_fill = Self::BG_BASE;
        visuals.window_stroke = Stroke::new(1.0, Self::BORDER_MUTED);

        // Widget styling
        visuals.widgets.noninteractive.bg_fill = Self::BG_SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Self::BORDER_MUTED);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Self::TEXT_MUTED);

        visuals.widgets.inactive.bg_fill = Self::BG_ELEVATED;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Self::BORDER_MUTED);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, Self::TEXT_PRIMARY);

        visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 46, 64);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Self::ACCENT_HOVER);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Self::TEXT_PRIMARY);

        visuals.widgets.active.bg_fill = Self::ACCENT_PRIMARY;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, Self::ACCENT_PRIMARY);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);

        visuals.selection.bg_fill = Self::ACCENT_PRIMARY;
        visuals.selection.stroke = Stroke::new(1.0, Self::ACCENT_HOVER);

        let mut style = Style::default();
        style.visuals = visuals;
        ctx.set_style(style);
    }
}
