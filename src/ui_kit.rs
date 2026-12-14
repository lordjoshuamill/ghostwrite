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

/// The accent, the same blue as Slate's.
pub const ACCENT: Color32 = Color32::from_rgb(0, 113, 227);

pub struct Pal {
    pub bg: Color32,
    pub sidebar: Color32,
    /// Frosted panels: see-through, so the backdrop shows through softly.
    pub group: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub ok: Color32,
    pub bad: Color32,
    pub warn: Color32,
    /// Grey fill for quiet buttons and fields.
    pub control: Color32,
    pub control_hover: Color32,
    pub field: Color32,
    pub switch_on: Color32,
    pub switch_off: Color32,
    pub shadow: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn pal() -> Pal {
    if dark() {
        Pal {
            bg: Color32::from_rgb(22, 22, 24),
            sidebar: rgba(36, 36, 40, 0.55),
            group: rgba(255, 255, 255, 0.022),
            hairline: rgba(255, 255, 255, 0.09),
            text: Color32::from_rgb(245, 245, 247),
            muted: Color32::from_rgb(161, 161, 166),
            faint: Color32::from_rgb(110, 110, 115),
            accent: Color32::from_rgb(10, 132, 255),
            accent_hover: Color32::from_rgb(64, 156, 255),
            ok: Color32::from_rgb(48, 209, 88),
            bad: Color32::from_rgb(255, 69, 58),
            warn: Color32::from_rgb(255, 159, 10),
            control: rgba(120, 120, 128, 0.24),
            control_hover: rgba(120, 120, 128, 0.36),
            field: rgba(0, 0, 0, 0.22),
            switch_on: Color32::from_rgb(48, 209, 88),
            switch_off: Color32::from_rgb(57, 57, 61),
            shadow: Color32::from_black_alpha(70),
        }
    } else {
        Pal {
            bg: Color32::from_rgb(245, 245, 247),
            sidebar: rgba(250, 250, 252, 0.55),
            group: rgba(255, 255, 255, 0.72),
            hairline: rgba(0, 0, 0, 0.08),
            text: Color32::from_rgb(29, 29, 31),
            muted: Color32::from_rgb(110, 110, 115),
            faint: Color32::from_rgb(161, 161, 166),
            accent: ACCENT,
            accent_hover: Color32::from_rgb(0, 119, 237),
            ok: Color32::from_rgb(36, 138, 61),
            bad: Color32::from_rgb(255, 59, 48),
            warn: Color32::from_rgb(201, 52, 0),
            control: rgba(120, 120, 128, 0.12),
            control_hover: rgba(120, 120, 128, 0.20),
            field: rgba(255, 255, 255, 0.85),
            switch_on: Color32::from_rgb(52, 199, 89),
            switch_off: Color32::from_rgb(229, 229, 234),
            shadow: Color32::from_black_alpha(12),
        }
    }
}

// ----------------------------------------------------------------- backdrop --

/// Paints the window's backdrop: one calm, flat colour. The frosted panels
/// sit on it like cards. Call before any panel is drawn.
pub fn paint_backdrop(ctx: &egui::Context) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.rect_filled(ctx.screen_rect(), 0.0, pal().bg);
}

// --------------------------------------------------------------------- logo --

/// The pixel ghost, 12 cells wide and 13 tall.
const GHOST: [&str; 13] = [
    "....####....",
    "..########..",
    ".##########.",
    ".##########.",
    "############",
    "###..##..###",
    "###..##..###",
    "############",
    "############",
    "############",
    "############",
    "############",
    "#.##.##.##.#",
];

/// Draws the Ghostwrite logo (a white pixel ghost on a charcoal tile) in
/// `rect`, drawn as shapes so it stays sharp at any size.
pub fn logo(painter: &egui::Painter, rect: Rect) {
    let size = rect.width().min(rect.height());
    let tile = Rect::from_center_size(rect.center(), Vec2::splat(size));
    painter.rect_filled(tile, size * 0.225, Color32::from_rgb(29, 29, 31));
    if dark() {
        // A faint edge so the tile doesn't sink into the dark window.
        painter.rect_stroke(tile, size * 0.225, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(28)), egui::StrokeKind::Inside);
    }
    let cell = size * 0.68 / 13.0;
    let origin = tile.center() - Vec2::new(6.0 * cell, 6.5 * cell);
    for (y, row) in GHOST.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c == b'#' {
                let min = origin + Vec2::new(x as f32 * cell, y as f32 * cell);
                // A hair of overlap so neighbouring cells don't show seams.
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(cell + 0.4)), 0.0, Color32::WHITE);
            }
        }
    }
}

/// Places the logo in the layout at `size` points.
pub fn logo_ui(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    logo(ui.painter(), rect);
    resp
}

// ---------------------------------------------------------- page entrance --

static PAGE_START: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GROUP_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Starts the entrance of a new page: its panels fade in one after another.
pub fn start_page(ctx: &egui::Context) {
    PAGE_START.store(ctx.input(|i| i.time).to_bits(), Ordering::Relaxed);
}

/// Opacity for the next panel on the page.
fn entrance(ui: &Ui) -> f32 {
    let idx = GROUP_INDEX.fetch_add(1, Ordering::Relaxed) as f64;
    let now = ui.ctx().input(|i| i.time);
    let start = f64::from_bits(PAGE_START.load(Ordering::Relaxed));
    let t = (((now - start) - idx * 0.05) / 0.32).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    1.0 - (1.0 - t).powi(3)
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
    GROUP_INDEX.store(0, Ordering::Relaxed);
}

/// Follows the Appearance setting: "light", "dark", or Windows' own ("system").
/// GHOSTWRITE_THEME still wins, for screenshots and testing.
pub fn set_appearance(ctx: &egui::Context, appearance: &str) {
    let pick = std::env::var("GHOSTWRITE_THEME").unwrap_or_else(|_| appearance.to_string());
    let pref = match pick.as_str() {
        "dark" => egui::ThemePreference::Dark,
        "light" => egui::ThemePreference::Light,
        _ => egui::ThemePreference::System,
    };
    ctx.options_mut(|o| o.theme_preference = pref);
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

/// A small spaced-out capital heading above a group.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(strong(title.to_uppercase(), 12.0).color(pal().muted).extra_letter_spacing(0.7));
    });
    ui.add_space(4.0);
}

fn glass() -> egui::Frame {
    let p = pal();
    egui::Frame::default()
        .fill(p.group)
        .stroke(Stroke::new(0.8_f32, p.hairline))
        .corner_radius(16.0)
        .shadow(Shadow { offset: [0, 2], blur: 12, spread: 0, color: p.shadow })
}

/// A frosted, rounded panel holding rows, like a grouped list. Panels fade in
/// one after another when a page opens.
pub fn group<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let a = entrance(ui);
    ui.scope(|ui| {
        ui.multiply_opacity(a);
        glass()
            .inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 4 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                add(ui)
            })
            .inner
    })
    .inner
}

/// A frosted panel with normal padding for free-form content.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let a = entrance(ui);
    ui.scope(|ui| {
        ui.multiply_opacity(a);
        glass()
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            })
            .inner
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
    let bg = lerp_color(p.switch_off, p.switch_on, t);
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

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Quiet,
    Danger,
}

/// A rounded button that lightens on hover and dips slightly when pressed.
fn button(ui: &mut Ui, text: &str, kind: Kind, size: f32, wide: bool) -> Response {
    let p = pal();
    let font = FontId::new(size, if kind == Kind::Quiet { FontFamily::Proportional } else { semibold_family() });
    let text_col = match kind {
        Kind::Primary => Color32::WHITE,
        Kind::Quiet => p.text,
        Kind::Danger => p.bad,
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, text_col);
    let h = if wide { 46.0 } else { 32.0 };
    let w = if wide { ui.available_width() } else { galley.size().x + 30.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let enabled = ui.is_enabled();
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("hover"), enabled && resp.hovered(), 0.12);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), enabled && resp.is_pointer_button_down_on(), 0.08);
    let (base, over) = match kind {
        Kind::Primary => (p.accent, p.accent_hover),
        Kind::Quiet => (p.control, p.control_hover),
        Kind::Danger => (p.control, rgba(255, 59, 48, if dark() { 0.22 } else { 0.12 })),
    };
    let mut fill = lerp_color(base, over, hover);
    let mut col = text_col;
    if !enabled {
        fill = p.control;
        col = p.faint;
    }
    let r = rect.shrink(1.5 * press);
    let radius = if wide { 14.0 } else { 10.0 };
    if kind == Kind::Primary && enabled {
        ui.painter().rect_filled(r.translate(Vec2::new(0.0, 1.0)), radius, Color32::from_black_alpha(18));
    }
    ui.painter().rect_filled(r, radius, fill);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::new(size - press * 0.4, if kind == Kind::Quiet { FontFamily::Proportional } else { semibold_family() }), col);
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, col);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The main action of a page, in the accent colour.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Kind::Primary, 14.0, false)
}

/// A wide button for windows with one big action.
pub fn primary_wide(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Kind::Primary, 16.0, true)
}

/// A quiet grey button.
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Kind::Quiet, 14.0, false)
}

/// A quiet button with red text, for actions that remove things.
pub fn destructive(ui: &mut Ui, text: &str) -> Response {
    button(ui, text, Kind::Danger, 14.0, false)
}

/// Picks one of a few options, with a thumb that glides to the chosen one.
/// Returns true when the choice changed.
pub fn segmented(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str]) -> bool {
    let p = pal();
    let font = FontId::proportional(13.5);
    let seg_w = options
        .iter()
        .map(|o| ui.painter().layout_no_wrap(o.to_string(), font.clone(), p.text).size().x + 28.0)
        .fold(0.0f32, f32::max);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(seg_w * options.len() as f32 + 4.0, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, p.control);
    let x = ui.ctx().animate_value_with_time(egui::Id::new(id), *selected as f32, 0.2);
    let thumb = Rect::from_min_size(Pos2::new(rect.left() + 2.0 + x * seg_w, rect.top() + 2.0), Vec2::new(seg_w, 28.0));
    ui.painter().rect_filled(thumb.translate(Vec2::new(0.0, 1.0)), 7.0, Color32::from_black_alpha(20));
    ui.painter().rect_filled(thumb, 7.0, if dark() { Color32::from_rgb(99, 99, 102) } else { Color32::WHITE });
    let mut changed = false;
    for (i, o) in options.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + 2.0 + i as f32 * seg_w, rect.top() + 2.0), Vec2::new(seg_w, 28.0));
        let resp = ui.interact(r, egui::Id::new(id).with(i), Sense::click());
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let f = if *selected == i { FontId::new(13.5, semibold_family()) } else { font.clone() };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *o, f, p.text);
    }
    changed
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
