//! Visual theme tokens and system font loading (`#000000` canvas, sharp 0px geometry, pure white text).

use egui::{Color32, FontData, FontDefinitions, FontFamily, Rounding, Stroke, Style, Visuals};

pub struct GraphiteTheme;

impl GraphiteTheme {
    pub const CANVAS: Color32 = Color32::from_rgb(0, 0, 0); // #000000
    pub const SURFACE_SOFT: Color32 = Color32::from_rgb(13, 13, 13); // #0d0d0d
    pub const SURFACE_CARD: Color32 = Color32::from_rgb(26, 26, 26); // #1a1a1a
    pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(38, 38, 38); // #262626
    pub const HAIRLINE: Color32 = Color32::from_rgb(60, 60, 60); // #3c3c3c

    // Pure white text everywhere for maximum legibility on pure black.
    pub const INK: Color32 = Color32::from_rgb(255, 255, 255); // #ffffff
    pub const BODY_STRONG: Color32 = Self::INK;
    pub const BODY: Color32 = Self::INK;
    pub const MUTED: Color32 = Self::INK;

    // Vividex accent stripe — 2/3 blue, 1/3 red — strictly for thin dividers & active markers.
    pub const STRIPE_BLUE: Color32 = Color32::from_rgb(28, 105, 212); // #1c69d4
    pub const STRIPE_RED: Color32 = Color32::from_rgb(226, 39, 24); // #e22718

    pub const RADIUS_NONE: Rounding = Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: 0.0 };

    /// Bold geometric sans font family for headings, tabs, and uppercase buttons.
    pub fn display_font(size: f32) -> egui::FontId {
        egui::FontId::new(size, FontFamily::Name("display".into()))
    }

    pub fn apply(ctx: &egui::Context) {
        Self::install_fonts(ctx);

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
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Self::INK);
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

    fn install_fonts(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();

        let ui_candidates = [
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ];
        if let Some(bytes) = ui_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert("vividex_sans".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "vividex_sans".to_owned());
        }

        let bold_candidates = [
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ];
        let mut display_stack = Vec::new();
        if let Some(bytes) = bold_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert("vividex_bold".to_owned(), FontData::from_owned(bytes).into());
            display_stack.push("vividex_bold".to_owned());
        }
        if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
            for f in prop {
                if !display_stack.contains(f) {
                    display_stack.push(f.clone());
                }
            }
        }
        fonts
            .families
            .insert(FontFamily::Name("display".into()), display_stack);

        let mono_candidates = [
            "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        ];
        if let Some(bytes) = mono_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert("vividex_mono".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "vividex_mono".to_owned());
        }

        ctx.set_fonts(fonts);
    }

    /// Draws the seamless 2/3 blue + 1/3 red accent stripe.
    pub fn draw_accent_stripe(painter: &egui::Painter, rect: egui::Rect) {
        let split_x = (rect.min.x + rect.width() * (2.0 / 3.0)).round();
        painter.rect_filled(
            egui::Rect::from_min_max(rect.min, egui::pos2(split_x, rect.max.y)),
            Self::RADIUS_NONE,
            Self::STRIPE_BLUE,
        );
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(split_x, rect.min.y), rect.max),
            Self::RADIUS_NONE,
            Self::STRIPE_RED,
        );
    }

    /// Draws the official Vividex logo mark (dark tile, hairline border, 2/3 blue + 1/3 red stripe, white play mark).
    pub fn draw_logo(painter: &egui::Painter, rect: egui::Rect) {
        painter.rect_filled(rect, Self::RADIUS_NONE, Self::SURFACE_CARD);
        painter.rect_stroke(rect, Self::RADIUS_NONE, Stroke::new(1.0_f32, Self::HAIRLINE));
        Self::draw_accent_stripe(
            painter,
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), (rect.height() * 0.055).max(2.0))),
        );
        let c = rect.center();
        let half_h = rect.height() * 0.175;
        let left_x = c.x - rect.width() * 0.125;
        let right_x = c.x + rect.width() * 0.175;
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(left_x, c.y - half_h),
                egui::pos2(left_x, c.y + half_h),
                egui::pos2(right_x, c.y),
            ],
            Self::INK,
            Stroke::NONE,
        ));
    }
}
