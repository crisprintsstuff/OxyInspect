use eframe::egui::{self, Button, Color32, RichText, Sense, Stroke, StrokeKind, Ui, vec2};

pub const BG: Color32 = Color32::from_rgb(21, 22, 25);
pub const WELL: Color32 = Color32::from_rgb(30, 32, 36);
pub const BORDER: Color32 = Color32::from_rgb(60, 63, 73);
pub const TEXT: Color32 = Color32::from_rgb(234, 234, 241);
pub const MUTED: Color32 = Color32::from_rgb(170, 175, 185);
pub const ACCENT: Color32 = Color32::from_rgb(239, 151, 115);
pub const GREEN: Color32 = Color32::from_rgb(151, 206, 171);
pub const AMBER: Color32 = Color32::from_rgb(240, 190, 130);
pub const RED: Color32 = Color32::from_rgb(250, 139, 143);

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".into(),
        egui::FontData::from_static(include_bytes!("../../assets/Inter-Regular.ttf")).into(),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".into());
    ctx.set_fonts(fonts);
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = WELL;
    visuals.selection.bg_fill = Color32::from_rgb(112, 68, 52);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.corner_radius = egui::CornerRadius::same(6);
    }
    visuals.widgets.active.bg_stroke = Stroke::new(2.0, ACCENT);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 7.0);
        style.spacing.button_padding = vec2(11.0, 5.0);
    });
}

pub fn well() -> egui::Frame {
    egui::Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(10)
        .inner_margin(14)
}

pub fn primary(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).color(BG).strong())
        .fill(ACCENT)
        .min_size(vec2(110.0, 30.0))
}

pub fn brand(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10, Color32::from_rgb(59, 42, 37));
    let lens = rect.center() - vec2(2.4, 2.4);
    p.circle_stroke(lens, 7.5, Stroke::new(2.0, ACCENT));
    p.line_segment(
        [lens + vec2(5.3, 5.3), lens + vec2(11.0, 11.0)],
        Stroke::new(2.0, ACCENT),
    );
    p.rect_stroke(
        egui::Rect::from_center_size(lens, vec2(5.0, 5.0)),
        1,
        Stroke::new(1.0, ACCENT),
        StrokeKind::Inside,
    );
}

pub fn focus(ui: &Ui, response: &egui::Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            6,
            Stroke::new(2.0, ACCENT),
            StrokeKind::Inside,
        );
    }
}
