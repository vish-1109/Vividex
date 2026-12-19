//! Visual theme tokens implementing `DESIGN.md` (sharp 0px geometry, pure black canvas, flat elevation).

use egui::{Color32, Rounding, Stroke, Style, Visuals};

pub struct GraphiteTheme;

impl GraphiteTheme {
    pub const CANVAS: Color32 = Color32::from_rgb(0, 0, 0); // #000000
    pub const SURFACE_SOFT: Color32 = Color32::from_rgb(13, 13, 13); // #0d0d0d
    pub const SURFACE_CARD: Color32 = Color32::from_rgb(26, 26, 26); // #1a1a1a
    pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(38, 38, 38); // #262626
    pub const HAIRLINE: Color32 = Color32::from_rgb(60, 60, 60); // #3c3c3c

    pub const INK: Color32 = Color32::from_rgb(255, 255, 255); // #ffffff
    pub const BODY_STRONG: Color32 = Color32::from_rgb(230, 230, 230); // #e6e6e6
    pub const BODY: Color32 = Color32::from_rgb(187, 187, 187); // #bbbbbb
    pub const MUTED: Color32 = Color32::from_rgb(126, 126, 126); // #7e7e7e

    // Vividex accent stripe — 2/3 blue, 1/3 red — strictly for thin 4px dividers, never fills/buttons.
    pub const STRIPE_BLUE: Color32 = Color32::from_rgb(28, 105, 212); // #1c69d4
    pub const STRIPE_RED: Color32 = Color32::from_rgb(226, 39, 24); // #e22718

    pub const RADIUS_NONE: Rounding = Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: 0.0 };

    pub fn apply(ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(Self::INK);

        // Flat elevation: pure black canvas, hairline borders, zero drop shadows
        visuals.panel_fill = Self::CANVAS;
        visuals.window_fill = Self::CANVAS;
        visuals.window_stroke = Stroke::new(1.0_f32, Self::HAIRLINE);
        visuals.window_rounding = Self::RADIUS_NONE;
        visuals.window_shadow = egui::epaint::Shadow::NONE;
        visuals.popup_shadow = egui::epaint::Shadow::NONE;

        visuals.widgets.noninteractive.bg_fill = Self::SURFACE_SOFT;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Self::HAIRLINE);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Self::BODY);
        visuals.widgets.noninteractive.rounding = Self::RADIUS_NONE;

        visuals.widgets.inactive.bg_fill = Self::SURFACE_CARD;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Self::HAIRLINE);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Self::INK);
        visuals.widgets.inactive.rounding = Self::RADIUS_NONE;

        visuals.widgets.hovered.bg_fill = Self::SURFACE_ELEVATED;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Self::INK);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Self::INK);
        visuals.widgets.hovered.rounding = Self::RADIUS_NONE;

        visuals.widgets.active.bg_fill = Self::INK;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Self::INK);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Self::CANVAS);
        visuals.widgets.active.rounding = Self::RADIUS_NONE;

        visuals.selection.bg_fill = Self::STRIPE_BLUE;
        visuals.selection.stroke = Stroke::new(1.0_f32, Self::INK);

        let mut style = Style::default();
        style.visuals = visuals;
        style.interaction.selectable_labels = false;
        ctx.set_style(style);
    }

    /// Draws the thin 4px tricolor divider stripe from `DESIGN.md`.
    pub fn draw_accent_stripe(painter: &egui::Painter, rect: egui::Rect) {
        let seg = rect.width() / 3.0;
        let colors = [Self::STRIPE_BLUE, Self::STRIPE_BLUE, Self::STRIPE_RED];
        for (i, color) in colors.into_iter().enumerate() {
            let x0 = rect.min.x + seg * i as f32;
            let x1 = if i == 2 { rect.max.x } else { x0 + seg };
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(x0, rect.min.y),
                    egui::pos2(x1, rect.max.y),
                ),
                Self::RADIUS_NONE,
                color,
            );
        }
    }
}
