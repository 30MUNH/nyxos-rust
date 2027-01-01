use eframe::egui::{self, Color32 as Color, FontFamily, FontId};
pub const BG: Color = Color::from_rgb(31, 31, 35);
pub const PANEL: Color = Color::from_rgb(23, 23, 27);
pub const FIELD: Color = Color::from_rgb(45, 45, 51);
pub const LINE: Color = Color::from_rgb(62, 62, 69);
pub const HOVER: Color = Color::from_rgb(52, 52, 60);
pub const SELECTED: Color = Color::from_rgb(57, 48, 76);
pub const TEXT: Color = Color::from_rgb(240, 239, 245);
pub const SECONDARY: Color = Color::from_rgb(198, 197, 209);
pub const MUTED: Color = Color::from_rgb(162, 162, 175);
pub const ACCENT: Color = Color::from_rgb(202, 179, 255);
pub const PURPLE: Color = Color::from_rgb(111, 72, 199);
pub const GREEN: Color = Color::from_rgb(117, 220, 177);
pub const GOLD: Color = Color::from_rgb(245, 187, 110);
pub const RED: Color = Color::from_rgb(255, 147, 146);
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Geist Medium".into()))
}
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    egui_extras::install_image_loaders(ctx);
    let mut f = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("Geist", include_bytes!("../assets/Geist.ttf").as_slice()),
        (
            "Geist Medium",
            include_bytes!("../assets/Geist-SemiBold.ttf").as_slice(),
        ),
        (
            "Fallback",
            include_bytes!("../assets/DejaVuSans.ttf").as_slice(),
        ),
    ] {
        f.font_data
            .insert(name.into(), egui::FontData::from_static(bytes).into());
    }
    let normal = f.families.get_mut(&FontFamily::Proportional).unwrap();
    normal.insert(0, "Fallback".into());
    normal.insert(0, "Geist".into());
    let mut medium = normal.clone();
    medium[0] = "Geist Medium".into();
    f.families
        .insert(FontFamily::Name("Geist Medium".into()), medium);
    f.families
        .get_mut(&FontFamily::Monospace)
        .unwrap()
        .push("Fallback".into());
    ctx.set_fonts(f);
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8., 7.);
    style.spacing.button_padding = egui::vec2(10., 6.);
    style.spacing.interact_size.y = 29.;
    style.spacing.window_margin = egui::Margin::same(16);
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    // A blinking caret would redraw the full OpenGL scene even when idle.
    v.text_cursor.blink = false;
    for widget in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(8);
        widget.fg_stroke.color = TEXT;
        widget.bg_stroke = egui::Stroke::NONE;
        widget.expansion = 0.;
    }
    v.window_corner_radius = egui::CornerRadius::same(14);
    v.panel_fill = PANEL;
    v.window_fill = BG;
    v.extreme_bg_color = PANEL;
    v.widgets.inactive.weak_bg_fill = FIELD;
    v.widgets.inactive.bg_fill = FIELD;
    v.widgets.noninteractive.bg_stroke.color = LINE;
    v.widgets.noninteractive.fg_stroke.color = TEXT;
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.active.weak_bg_fill = SELECTED;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke.color = ACCENT;
    v.hyperlink_color = ACCENT;
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(15.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, bold(18.));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(12.5));
    ctx.set_global_style(style);
}
