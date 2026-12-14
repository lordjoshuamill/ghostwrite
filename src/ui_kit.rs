//! Ghostwrite's look: fonts, colours, and the few controls every page is built
//! from. Light and dark follow the Windows setting.
//!
//! The style is calm and quiet: one typeface (Inter), soft grouped panels with a
//! hint of shadow, hairline separators, and a single accent colour.

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout, Margin, Pos2, Rect,
    Response, RichText, Sense, Shadow, Stroke, Theme, Ui, Vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

static DARK: AtomicBool = AtomicBool::new(false);

/// The brand colour, taken from the app icon.
pub const ACCENT: Color32 = Color32::from_rgb(94, 88, 230);

pub struct Pal {
    pub bg: Color32,
    pub sidebar: Color32,
    pub group: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub field: Color32,
    pub switch_off: Color32,
    pub shadow: Color32,
}

pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn pal() -> Pal {
    if dark() {
        Pal {
            bg: Color32::from_rgb(28, 28, 31),
            sidebar: Color32::from_rgb(36, 36, 40),
            group: Color32::from_rgb(44, 44, 48),
            hairline: Color32::from_rgb(60, 60, 66),
            text: Color32::from_rgb(242, 242, 247),
            muted: Color32::from_rgb(152, 152, 160),
            faint: Color32::from_rgb(110, 110, 118),
            accent: Color32::from_rgb(124, 118, 255),
            ok: Color32::from_rgb(52, 199, 110),
            bad: Color32::from_rgb(255, 99, 88),
            warn: Color32::from_rgb(255, 176, 50),
            control: Color32::from_rgb(58, 58, 64),
            control_hover: Color32::from_rgb(70, 70, 77),
            field: Color32::from_rgb(34, 34, 38),
            switch_off: Color32::from_rgb(72, 72, 80),
            shadow: Color32::from_black_alpha(60),
        }
    } else {
        Pal {
            bg: Color32::from_rgb(245, 245, 247),
            sidebar: Color32::from_rgb(236, 236, 240),
            group: Color32::WHITE,
            hairline: Color32::from_rgb(229, 229, 234),
            text: Color32::from_rgb(29, 29, 31),
            muted: Color32::from_rgb(110, 110, 115),
            faint: Color32::from_rgb(160, 160, 166),
            accent: ACCENT,
            ok: Color32::from_rgb(36, 160, 84),
            bad: Color32::from_rgb(224, 64, 52),
            warn: Color32::from_rgb(214, 136, 0),
            control: Color32::from_rgb(233, 233, 238),
            control_hover: Color32::from_rgb(222, 222, 229),
            field: Color32::WHITE,
            switch_off: Color32::from_rgb(214, 214, 220),
            shadow: Color32::from_black_alpha(14),
        }
    }
}

// ------------------------------------------------------------------- fonts --

const SEMIBOLD: &str = "semibold";
const DISPLAY: &str = "display";

fn semibold_family() -> FontFamily {
    FontFamily::Name(SEMIBOLD.into())
}
fn display_family() -> FontFamily {
    FontFamily::Name(DISPLAY.into())
}

/// Text in the semibold weight.
pub fn strong(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(semibold_family()).size(size)
}

/// Large titles.
pub fn display(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(display_family()).size(size)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal().muted)
}

pub fn small_muted(text: impl Into<String>) -> RichText {
    RichText::new(text).color(pal().muted).size(12.5)
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "inter", include_bytes!("../assets/fonts/Inter-Regular.otf"));
    add(&mut fonts, "inter-semibold", include_bytes!("../assets/fonts/Inter-SemiBold.otf"));
    add(&mut fonts, "inter-display", include_bytes!("../assets/fonts/InterDisplay-SemiBold.otf"));
    // egui's own fonts stay behind ours for symbols and emoji.
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| {
        let mut v = vec![first.to_owned()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with("inter"));
    fonts.families.insert(semibold_family(), with("inter-semibold"));
    fonts.families.insert(display_family(), with("inter-display"));
    ctx.set_fonts(fonts);
}

// ------------------------------------------------------------------- style --

fn style_for(theme: Theme, base: &egui::Style) -> egui::Style {
    let was = dark();
    DARK.store(theme == Theme::Dark, Ordering::Relaxed);
    let p = pal();
    DARK.store(was, Ordering::Relaxed);

    let mut s = base.clone();
    let mut v = if theme == Theme::Dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.group;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.control;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.5_f32, p.accent);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0_f32, p.hairline);
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: p.shadow.gamma_multiply(2.0) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: p.shadow.gamma_multiply(2.0) };
    v.slider_trailing_fill = true;
    for (w, fill) in [
        (&mut v.widgets.noninteractive, p.group),
        (&mut v.widgets.inactive, p.control),
        (&mut v.widgets.hovered, p.control_hover),
        (&mut v.widgets.active, p.control_hover),
        (&mut v.widgets.open, p.control_hover),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.0;
        w.fg_stroke = Stroke::new(1.0_f32, p.text);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    s.visuals = v;

    s.spacing.item_spacing = Vec2::new(10.0, 8.0);
    s.spacing.button_padding = Vec2::new(14.0, 6.0);
    s.spacing.interact_size = Vec2::new(40.0, 30.0);
    s.spacing.slider_width = 220.0;
    s.spacing.combo_width = 220.0;
    s.spacing.text_edit_width = 260.0;
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.dormant_handle_opacity = 0.0;
    scroll.dormant_background_opacity = 0.0;
    s.spacing.scroll = scroll;
    use egui::TextStyle::*;
    s.text_styles = [
        (Small, FontId::proportional(12.0)),
        (Body, FontId::proportional(14.5)),
        (Button, FontId::proportional(14.5)),
        (Heading, FontId::new(22.0, display_family())),
        (Monospace, FontId::monospace(13.0)),
    ]
    .into();
    s
}

/// Sets fonts and both themes once at start.
pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    let base = (*ctx.style()).clone();
    ctx.set_style_of(Theme::Light, style_for(Theme::Light, &base));
    ctx.set_style_of(Theme::Dark, style_for(Theme::Dark, &base));
    // GHOSTWRITE_THEME=dark or light forces one, for screenshots and testing.
    let pref = match std::env::var("GHOSTWRITE_THEME").as_deref() {
        Ok("dark") => egui::ThemePreference::Dark,
        Ok("light") => egui::ThemePreference::Light,
        _ => egui::ThemePreference::System,
    };
    ctx.options_mut(|o| o.theme_preference = pref);
    begin_frame(ctx);
}

/// Picks up a change of the Windows light or dark setting. Call every frame.
pub fn begin_frame(ctx: &egui::Context) {
    DARK.store(ctx.theme() == Theme::Dark, Ordering::Relaxed);
}

// ---------------------------------------------------------------- controls --

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add_space(6.0);
    ui.label(display(title, 30.0));
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(muted(subtitle).size(15.0));
    }
    ui.add_space(14.0);
}

/// A small heading above a group.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(strong(title, 13.0).color(pal().muted));
    });
    ui.add_space(2.0);
}

/// A rounded panel holding rows, like a grouped list.
pub fn group<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal();
    egui::Frame::default()
        .fill(p.group)
        .stroke(Stroke::new(1.0_f32, if dark() { p.hairline } else { Color32::from_black_alpha(10) }))
        .corner_radius(12.0)
        .shadow(Shadow { offset: [0, 1], blur: 6, spread: 0, color: p.shadow })
        .inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 4 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .inner
}

/// A panel with normal padding for free-form content.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal();
    egui::Frame::default()
        .fill(p.group)
        .stroke(Stroke::new(1.0_f32, if dark() { p.hairline } else { Color32::from_black_alpha(10) }))
        .corner_radius(12.0)
        .shadow(Shadow { offset: [0, 1], blur: 6, spread: 0, color: p.shadow })
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A hairline between rows of a group.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, pal().hairline));
}

/// One row of a group: title and an optional line under it on the left, a
/// control on the right, centred on the row's height.
pub fn row(ui: &mut Ui, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    let id = ui.id().with(("row", title));
    // The control's width from the last frame decides how wide the text can be.
    let right_w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(110.0);
    let w = ui.available_width();
    let text_w = (w - right_w - 16.0).max(140.0);
    let title_font = FontId::proportional(15.0);
    let sub_font = FontId::proportional(13.0);
    let title_h = ui.fonts(|f| f.row_height(&title_font));
    let sub_h = if subtitle.is_empty() {
        0.0
    } else {
        ui.fonts(|f| f.layout(subtitle.to_owned(), sub_font.clone(), Color32::WHITE, text_w).size().y) + 2.0
    };
    let pad = 13.0;
    let h = (pad * 2.0 + title_h + sub_h).max(48.0);
    ui.allocate_ui_with_layout(Vec2::new(w, h), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(h);
        ui.allocate_ui_with_layout(Vec2::new(text_w, h), Layout::top_down(Align::Min), |ui| {
            ui.set_min_width(text_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(((h - title_h - sub_h) / 2.0).max(0.0));
            ui.label(RichText::new(title).font(title_font.clone()));
            if !subtitle.is_empty() {
                ui.add(egui::Label::new(RichText::new(subtitle).font(sub_font.clone()).color(pal().muted)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let start = ui.cursor().right();
            right(ui);
            let used = (start - ui.min_rect().left()).max(0.0);
            ui.ctx().data_mut(|d| d.insert_temp(id, used));
        });
    });
}

/// A row with a switch. Returns true when the switch was flipped.
pub fn switch_row(ui: &mut Ui, title: &str, subtitle: &str, on: &mut bool) -> bool {
    let mut changed = false;
    row(ui, title, subtitle, |ui| changed = switch(ui, on).changed());
    changed
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = pal();
    let size = Vec2::new(42.0, 25.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, ""));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    let bg = lerp_color(p.switch_off, p.accent, t);
    let radius = rect.height() / 2.0;
    let painter = ui.painter();
    painter.rect_filled(rect, radius, bg);
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    let knob = Pos2::new(x, rect.center().y);
    painter.circle_filled(knob + Vec2::new(0.0, 1.0), radius - 2.0, Color32::from_black_alpha(30));
    painter.circle_filled(knob, radius - 2.5, Color32::WHITE);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| egui::lerp(x as f32..=y as f32, t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// A filled button in the accent colour, for the main action of a page.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let p = pal();
    let b = egui::Button::new(strong(text, 14.5).color(Color32::WHITE))
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(8.0)
        .min_size(Vec2::new(0.0, 32.0));
    let r = ui.add(b);
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A wide primary button with centred text, for windows with one big action.
pub fn primary_wide(ui: &mut Ui, text: &str) -> Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let fill = lerp_color(p.accent, p.accent.gamma_multiply(0.85), hover * 0.6);
    ui.painter().rect_filled(rect, 10.0, fill);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::new(16.0, semibold_family()), Color32::WHITE);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A quiet grey button.
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).size(14.0)).min_size(Vec2::new(0.0, 30.0)))
}

/// A quiet button with red text, for actions that remove things.
pub fn destructive(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).size(14.0).color(pal().bad)).min_size(Vec2::new(0.0, 30.0)))
}

/// A small rounded label, like "On" or "In use".
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    pill(ui, text, FontId::new(12.5, semibold_family()), color, color.gamma_multiply(if dark() { 0.22 } else { 0.12 }), None, 9.0, 3.0, 20.0);
}

/// Text in a rounded box, sized to fit, that never stretches with the row.
#[allow(clippy::too_many_arguments)]
fn pill(ui: &mut Ui, text: &str, font: FontId, color: Color32, fill: Color32, stroke: Option<Stroke>, px: f32, py: f32, radius: f32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size() + Vec2::new(px * 2.0, py * 2.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, radius, fill);
    if let Some(st) = stroke {
        ui.painter().rect_stroke(rect, radius, st, egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.min + Vec2::new(px, py), galley, color);
}

/// A slim progress bar.
pub fn progress(ui: &mut Ui, done: f32) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, p.control);
    let mut fill = rect;
    fill.set_width(rect.width() * done.clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, 3.0, p.accent);
}

/// A key cap, like "Tab".
pub fn keycap(ui: &mut Ui, key: &str) {
    let p = pal();
    pill(ui, key, FontId::new(13.0, semibold_family()), p.text, p.control, Some(Stroke::new(1.0_f32, p.hairline)), 9.0, 4.0, 6.0);
}

// ------------------------------------------------------------------- icons --

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Home,
    Person,
    Grid,
    Sparkle,
    Keyboard,
    Sliders,
}

impl Icon {
    /// The tile colour behind the icon in the sidebar.
    pub fn tint(self) -> Color32 {
        match self {
            Icon::Home => Color32::from_rgb(94, 88, 230),
            Icon::Person => Color32::from_rgb(255, 149, 0),
            Icon::Grid => Color32::from_rgb(48, 176, 199),
            Icon::Sparkle => Color32::from_rgb(191, 90, 242),
            Icon::Keyboard => Color32::from_rgb(142, 142, 147),
            Icon::Sliders => Color32::from_rgb(99, 110, 130),
        }
    }
}

/// Draws a simple line icon in `rect`.
pub fn draw_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let w = rect.width();
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x * w, rect.top() + y * rect.height());
    match icon {
        Icon::Home => {
            painter.add(egui::Shape::line(vec![at(0.18, 0.50), at(0.5, 0.20), at(0.82, 0.50)], s));
            painter.add(egui::Shape::line(
                vec![at(0.28, 0.42), at(0.28, 0.80), at(0.72, 0.80), at(0.72, 0.42)],
                s,
            ));
            painter.add(egui::Shape::line(vec![at(0.44, 0.80), at(0.44, 0.60), at(0.56, 0.60), at(0.56, 0.80)], s));
        }
        Icon::Person => {
            painter.circle_stroke(at(0.5, 0.36), 0.15 * w, s);
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 16.0);
                    at(0.5 - 0.28 * a.cos(), 0.84 - 0.24 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
        }
        Icon::Grid => {
            for (x, y) in [(0.22, 0.22), (0.54, 0.22), (0.22, 0.54), (0.54, 0.54)] {
                let r = Rect::from_min_size(at(x, y), Vec2::splat(0.24 * w));
                painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Inside);
            }
        }
        Icon::Sparkle => {
            let c = at(0.46, 0.54);
            let (big, small) = (0.32 * w, 0.08 * w);
            let star = |c: Pos2, big: f32, small: f32| {
                vec![
                    c + Vec2::new(0.0, -big),
                    c + Vec2::new(small, -small),
                    c + Vec2::new(big, 0.0),
                    c + Vec2::new(small, small),
                    c + Vec2::new(0.0, big),
                    c + Vec2::new(-small, small),
                    c + Vec2::new(-big, 0.0),
                    c + Vec2::new(-small, -small),
                ]
            };
            painter.add(egui::Shape::convex_polygon(star(c, big, small), color, Stroke::NONE));
            painter.add(egui::Shape::convex_polygon(star(at(0.76, 0.24), 0.13 * w, 0.035 * w), color, Stroke::NONE));
        }
        Icon::Keyboard => {
            let r = Rect::from_min_max(at(0.14, 0.28), at(0.86, 0.74));
            painter.rect_stroke(r, 3.0, s, egui::StrokeKind::Inside);
            for (i, x) in [0.3, 0.43, 0.56, 0.69].iter().enumerate() {
                let _ = i;
                painter.circle_filled(at(*x, 0.44), 0.035 * w, color);
            }
            painter.line_segment([at(0.34, 0.6), at(0.66, 0.6)], s);
        }
        Icon::Sliders => {
            for (y, k) in [(0.3, 0.64), (0.5, 0.36), (0.7, 0.58)] {
                painter.line_segment([at(0.18, y), at(0.82, y)], s);
                painter.circle_filled(at(k, y), 0.08 * w, color);
            }
        }
    }
}

/// A sidebar entry: coloured icon tile and label, highlighted when selected.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && !selected, 0.1);
    // The selected page's highlight is drawn by the sidebar, so it can slide.
    let fill = if selected {
        Color32::TRANSPARENT
    } else {
        lerp_color(Color32::TRANSPARENT, if dark() { Color32::from_white_alpha(14) } else { Color32::from_black_alpha(10) }, hover)
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let tile = Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(22.0));
    let tile_col = if selected { Color32::from_white_alpha(46) } else { icon.tint() };
    ui.painter().rect_filled(tile, 6.0, tile_col);
    draw_icon(ui.painter(), tile.shrink(3.0), icon, Color32::WHITE);
    ui.painter().text(
        Pos2::new(tile.right() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::new(14.5, if selected { semibold_family() } else { FontFamily::Proportional }),
        if selected { Color32::WHITE } else { p.text },
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A big number with a label under it.
pub fn stat(ui: &mut Ui, value: &str, label: &str) {
    ui.vertical(|ui| {
        ui.label(display(value, 30.0));
        ui.label(small_muted(label).size(13.0));
    });
}
