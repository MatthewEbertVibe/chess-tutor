//! Colours, fonts and the few controls the app is drawn with.

use eframe::egui::{
    self, Align, Button, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout,
    Margin, Response, RichText, Role, Sense, Stroke, TextEdit, TextStyle, Ui, Vec2, WidgetInfo, vec2,
};

use crate::coach::review::Grade;

/// A wooden board in a dim room.
pub const BG: Color32 = Color32::from_rgb(0x16, 0x18, 0x1B);
pub const PANEL: Color32 = Color32::from_rgb(0x1F, 0x22, 0x26);
pub const RAISED: Color32 = Color32::from_rgb(0x2B, 0x2F, 0x34);
pub const LINE: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x46);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEA, 0xE4);
pub const MUTED: Color32 = Color32::from_rgb(0xA0, 0xA6, 0xAC);
pub const ACCENT: Color32 = Color32::from_rgb(0x4F, 0xA3, 0x7A);
pub const LIGHT: Color32 = Color32::from_rgb(0xEA, 0xD9, 0xB9);
pub const DARK: Color32 = Color32::from_rgb(0xA9, 0x80, 0x5A);
pub const GLOW: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x4E);
pub const IVORY: Color32 = Color32::from_rgb(0xEC, 0xE7, 0xDB);
const ON_ACCENT: Color32 = Color32::from_rgb(0x0D, 0x15, 0x12);

pub fn grade_color(grade: Grade) -> Color32 {
    match grade {
        Grade::Brilliant => Color32::from_rgb(0x1F, 0xC8, 0xC0),
        Grade::Great => Color32::from_rgb(0x4C, 0x8D, 0xF0),
        Grade::Best => Color32::from_rgb(0x3F, 0xB9, 0x6B),
        Grade::Excellent => Color32::from_rgb(0x8F, 0xCB, 0x4E),
        Grade::Good => Color32::from_rgb(0xA3, 0xBF, 0x9A),
        Grade::Book => Color32::from_rgb(0xA8, 0x93, 0xE6),
        Grade::Inaccuracy => Color32::from_rgb(0xF5, 0xC8, 0x42),
        Grade::Mistake => Color32::from_rgb(0xF2, 0x8F, 0x3B),
        Grade::Miss => Color32::from_rgb(0xEE, 0x7A, 0xB4),
        Grade::Blunder => Color32::from_rgb(0xEE, 0x50, 0x4A),
    }
}

/// The family for headings and labels.
fn strong_family() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// Sets the theme, and uses Windows' own interface font where there is one.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(strong_family(), fallback);
    let folder = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".to_owned());
    for (family, file) in [(FontFamily::Proportional, "segoeui.ttf"), (strong_family(), "seguisb.ttf")] {
        if let Ok(bytes) = std::fs::read(format!("{folder}/Fonts/{file}")) {
            fonts.font_data.insert(file.to_owned(), FontData::from_owned(bytes).into());
            fonts.families.entry(family).or_default().insert(0, file.to_owned());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
        style.text_styles.insert(TextStyle::Button, FontId::new(13.0, strong_family()));
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 7.0);
        style.spacing.interact_size.y = 32.0;
        let visuals = &mut style.visuals;
        visuals.panel_fill = BG;
        visuals.override_text_color = Some(TEXT);
        visuals.text_edit_bg_color = Some(BG);
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.5);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, RAISED),
            (&mut visuals.widgets.hovered, Color32::from_rgb(0x36, 0x3B, 0x42)),
            (&mut visuals.widgets.active, Color32::from_rgb(0x40, 0x46, 0x4E)),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.expansion = 0.0;
            widget.corner_radius = CornerRadius::same(7);
        }
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    });
}

pub fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, strong_family()))
}

pub fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

pub fn button(ui: &mut Ui, label: &str) -> bool {
    ui.button(label).clicked()
}

/// The button that matters most.
pub fn main_button(ui: &mut Ui, label: &str) -> bool {
    ui.add(Button::new(strong(label, 13.0).color(ON_ACCENT)).fill(ACCENT)).clicked()
}

/// A button without a box.
pub fn quiet_button(ui: &mut Ui, label: &str) -> bool {
    ui.add(Button::new(strong(label, 13.0).color(MUTED)).frame_when_inactive(false)).clicked()
}

/// One choice out of several.
pub fn choice(ui: &mut Ui, label: &str, on: bool, width: f32) -> bool {
    let button = Button::new(strong(label, 13.0).color(if on { TEXT } else { MUTED }));
    let button = if on { button.fill(LINE) } else { button.frame_when_inactive(false) };
    ui.add(button.min_size(vec2(width, 32.0))).clicked()
}

/// A labelled on/off row.
pub fn toggle(ui: &mut Ui, label: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, label));
    let painter = ui.painter();
    painter.text(rect.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), TEXT);
    let track = egui::Rect::from_min_size(rect.right_center() - vec2(38.0, 11.0), vec2(38.0, 22.0));
    let slide = ui.ctx().animate_bool(response.id, on);
    painter.rect_filled(track, 11.0, LINE.lerp_to_gamma(ACCENT, slide));
    painter.circle_filled(track.left_center() + vec2(11.0 + 16.0 * slide, 0.0), 8.0, IVORY);
    if response.has_focus() {
        painter.rect_stroke(track.expand(2.0), 13.0, Stroke::new(1.0, TEXT), egui::StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A field beside a button that Enter presses too.
pub fn field_row(ui: &mut Ui, hint: &str, text: &mut String, label: &str, main: bool) -> bool {
    at_right(ui, |ui| {
        let pressed = if main { main_button(ui, label) } else { button(ui, label) };
        let entered = field(ui, hint, text);
        pressed || entered.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
    })
}

pub fn field(ui: &mut Ui, hint: &str, text: &mut String) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
        let edit = TextEdit::singleline(text).hint_text(RichText::new(hint).color(MUTED));
        ui.add(edit.margin(Margin::symmetric(10, 7)).desired_width(f32::INFINITY))
    })
    .inner
}

pub fn panel(margin: i8) -> Frame {
    Frame::new().fill(PANEL).corner_radius(9).inner_margin(margin)
}

/// A panel that scrolls, `height` tall.
pub fn list<R>(ui: &mut Ui, name: &str, height: f32, content: impl FnOnce(&mut Ui) -> R) {
    panel(8).show(ui, |ui| {
        let height = (height - 16.0).max(40.0);
        egui::ScrollArea::vertical().id_salt(name).auto_shrink(false).max_height(height).show(ui, content);
    });
}

/// A row of a list with a title and a quieter second line.
pub fn list_row(ui: &mut Ui, title: &str, detail: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    if ui.is_rect_visible(rect) {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 6.0, RAISED);
        }
        let line = |text: &str, y: f32, font: FontId, color| {
            let galley = egui::WidgetText::from(RichText::new(text).font(font).color(color)).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                rect.width() - 20.0,
                TextStyle::Body,
            );
            ui.painter().galley(rect.min + vec2(10.0, y), galley, color);
        };
        line(title, 4.0, FontId::new(13.5, strong_family()), TEXT);
        line(detail, 23.0, FontId::proportional(12.0), MUTED);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Lays content out from the right edge.
pub fn at_right<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let size: Vec2 = vec2(ui.available_width(), 32.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content).inner
}
