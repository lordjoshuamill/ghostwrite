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
    /// Opaque fill for menus that float above everything.
    pub solid: Color32,
    /// The unfilled part of a slider's track.
    pub track: Color32,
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
            solid: Color32::from_rgb(44, 44, 48),
            track: rgba(255, 255, 255, 0.16),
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
            solid: Color32::from_rgb(255, 255, 255),
            track: rgba(0, 0, 0, 0.10),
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
    v.window_fill = p.solid;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.control;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.5_f32, p.accent);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(14);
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
    row_with(ui, None, title, subtitle, right);
}

/// What sits at the front of a row: an icon tile, or a model family's tile.
#[derive(Clone, Copy)]
pub enum Lead {
    Icon(Icon),
    Family(Family),
}

/// A row with a model family's tile in front, as model marketplaces show a
/// maker's mark beside each model.
pub fn row_lead(ui: &mut Ui, lead: Lead, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    row_with_lead(ui, Some(lead), title, subtitle, right);
}

/// A row with a small coloured icon tile in front, like Apple's settings.
pub fn row_icon(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    row_with(ui, Some(icon), title, subtitle, right);
}

fn row_with(ui: &mut Ui, icon: Option<Icon>, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    row_with_lead(ui, icon.map(Lead::Icon), title, subtitle, right);
}

fn row_with_lead(ui: &mut Ui, icon: Option<Lead>, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    let id = ui.id().with(("row", title));
    // The control's width from the last frame decides how wide the text can be.
    let right_w: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(110.0);
    let w = ui.available_width();
    let lead = if icon.is_some() { 42.0 } else { 0.0 };
    let text_w = (w - right_w - 16.0 - lead).max(140.0);
    let title_font = FontId::proportional(15.0);
    let sub_font = FontId::proportional(13.0);
    let title_h = ui.fonts(|f| f.row_height(&title_font));
    let sub_h = if subtitle.is_empty() {
        0.0
    } else {
        ui.fonts(|f| f.layout(subtitle.to_owned(), sub_font.clone(), Color32::WHITE, text_w).size().y) + 2.0
    };
    let pad = 13.0;
    let h = (pad * 2.0 + title_h + sub_h).max(52.0);
    ui.allocate_ui_with_layout(Vec2::new(w, h), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(h);
        if let Some(lead) = icon {
            let (r, _) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
            match lead {
                Lead::Icon(icon) => icon_tile(ui.painter(), r, icon),
                Lead::Family(f) => family_tile(ui.painter(), r, f),
            }
            ui.add_space(12.0 - ui.spacing().item_spacing.x);
        }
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

/// A row you click to go somewhere, with a chevron on the right.
pub fn nav_row(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) -> Response {
    let top = ui.cursor().top();
    let left = ui.cursor().left();
    let w = ui.available_width();
    // Hover fill goes behind the row, so it's drawn into a slot made first.
    let slot = ui.painter().add(egui::Shape::Noop);
    row_icon(ui, icon, title, subtitle, |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
        chevron(ui.painter(), r, pal().faint);
    });
    let rect = Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + w, ui.cursor().top()));
    let resp = ui.interact(rect, ui.id().with(("nav_row", title)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    if hover > 0.0 {
        let tint = if dark() { Color32::from_white_alpha(10) } else { Color32::from_black_alpha(8) };
        ui.painter().set(slot, egui::Shape::rect_filled(rect.expand2(Vec2::new(10.0, 0.0)), 10.0, tint.gamma_multiply(hover)));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn chevron(painter: &egui::Painter, r: Rect, color: Color32) {
    let c = r.center();
    painter.add(egui::Shape::line(
        vec![c + Vec2::new(-2.5, -5.0), c + Vec2::new(2.5, 0.0), c + Vec2::new(-2.5, 5.0)],
        Stroke::new(1.8_f32, color),
    ));
}

/// A row with an icon and a switch. Returns true when the switch was flipped.
pub fn switch_row_icon(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str, on: &mut bool) -> bool {
    let mut changed = false;
    row_icon(ui, icon, title, subtitle, |ui| changed = switch(ui, on).changed());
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
        // Like Apple's: the same button, quietly faded.
        if kind == Kind::Primary {
            fill = p.accent.gamma_multiply(0.38);
            col = Color32::from_white_alpha(190);
        } else {
            fill = p.control.gamma_multiply(0.7);
            col = p.muted;
        }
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
/// A quiet status: a small coloured dot and plain text, no box around it.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.0), pal().muted);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 14.0, galley.size().y), Sense::hover());
    ui.painter().circle_filled(Pos2::new(rect.left() + 3.5, rect.center().y), 3.5, color);
    ui.painter().galley(Pos2::new(rect.left() + 14.0, rect.top()), galley, pal().muted);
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
    let fill = if dark() { Color32::from_white_alpha(5) } else { Color32::from_black_alpha(9) };
    pill(ui, key, FontId::new(11.5, semibold_family()), p.text.gamma_multiply(0.75), fill, None, 6.0, 2.5, 5.0);
}


// ------------------------------------------------------------ apple controls --

/// A slim Apple-style slider: a thin track, a white knob with a soft shadow,
/// and the value as quiet text beside it. Returns true when the value changed.
pub fn slider(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f32, label: &str) -> bool {
    let p = pal();
    let (lo, hi) = (*range.start(), *range.end());
    let track_w = 190.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(track_w, 28.0), Sense::click_and_drag());
    let knob_r = 10.0;
    let x0 = rect.left() + knob_r;
    let x1 = rect.right() - knob_r;
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let mut v = lo + t * (hi - lo);
            if step > 0.0 {
                v = (v / step).round() * step;
            }
            v = v.clamp(lo, hi);
            if (v - *value).abs() > f32::EPSILON {
                *value = v;
                changed = true;
            }
        }
    }
    let t = if hi > lo { ((*value - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
    let cy = rect.center().y;
    let track = Rect::from_min_max(Pos2::new(x0, cy - 2.0), Pos2::new(x1, cy + 2.0));
    ui.painter().rect_filled(track, 2.0, p.track);
    let kx = egui::lerp(x0..=x1, t);
    ui.painter().rect_filled(Rect::from_min_max(track.min, Pos2::new(kx, track.max.y)), 2.0, p.accent);
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.1);
    let knob = Pos2::new(kx, cy);
    let r = knob_r + press * 1.0;
    ui.painter().circle_filled(knob + Vec2::new(0.0, 1.5), r + 0.5, Color32::from_black_alpha(if dark() { 70 } else { 28 }));
    ui.painter().circle_filled(knob, r, Color32::WHITE);
    ui.painter().circle_stroke(knob, r, Stroke::new(0.6_f32, Color32::from_black_alpha(if dark() { 0 } else { 20 })));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.add_space(4.0);
    ui.label(RichText::new(label).color(p.muted).size(14.0));
    changed
}

/// A text box drawn the Apple way: a soft rounded field, and a blue ring
/// around it while you type.
pub fn text_field(ui: &mut Ui, edit: egui::TextEdit<'_>) -> Response {
    field_frame(ui, Margin::symmetric(11, 8), None, None, |ui| ui.add(edit.frame(false).margin(Margin::ZERO)))
}

/// A search box with a magnifying glass.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let edit = egui::TextEdit::singleline(text).hint_text(hint).desired_width(width - 48.0).frame(false).margin(Margin::ZERO);
    field_frame(ui, Margin { left: 36, right: 12, top: 9, bottom: 9 }, Some(Icon::Search), Some(width), |ui| ui.add(edit))
}

fn field_frame(ui: &mut Ui, margin: Margin, icon: Option<Icon>, width: Option<f32>, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let p = pal();
    let slot = ui.painter().add(egui::Shape::Noop);
    // In a row, a field would stretch to the row's full height, so it gets a
    // box of the size it had last frame instead.
    let (resp, r) = if ui.layout().is_horizontal() {
        let id = ui.id().with(("field", ui.next_auto_id()));
        let mut size: Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(Vec2::new(220.0, 36.0));
        if let Some(w) = width {
            size.x = w;
        }
        let out = ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| egui::Frame::NONE.inner_margin(margin).show(ui, add));
        let r = out.inner.response.rect;
        ui.ctx().data_mut(|d| d.insert_temp(id, r.size()));
        (out.inner.inner, r)
    } else {
        let out = egui::Frame::NONE.inner_margin(margin).show(ui, add);
        (out.inner, out.response.rect)
    };
    let focus = ui.ctx().animate_bool_with_time(resp.id.with("focus"), resp.has_focus(), 0.14);
    let fill = if icon.is_some() { p.control } else { p.field };
    let edge = if icon.is_some() { Color32::TRANSPARENT } else { p.hairline };
    let mut shapes = vec![egui::Shape::rect_filled(r, 10.0, fill)];
    shapes.push(egui::Shape::rect_stroke(r, 10.0, Stroke::new(1.0_f32, lerp_color(edge, p.accent, focus)), egui::StrokeKind::Inside));
    if focus > 0.0 {
        shapes.push(egui::Shape::rect_stroke(r.expand(1.5), 11.5, Stroke::new(3.0_f32, p.accent.gamma_multiply(0.28 * focus)), egui::StrokeKind::Outside));
    }
    ui.painter().set(slot, egui::Shape::Vec(shapes));
    if let Some(icon) = icon {
        let glass = Rect::from_center_size(Pos2::new(r.left() + 19.0, r.center().y), Vec2::splat(15.0));
        draw_icon(ui.painter(), glass, icon, p.muted);
    }
    // Clicking anywhere on the field starts typing.
    let whole = ui.interact(r, resp.id.with("whole"), Sense::click());
    if whole.clicked() {
        resp.request_focus();
    }
    if whole.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    resp
}

/// A pop-up button with a menu, like Slate's site picker: the chosen item has
/// a tick, and the item under the pointer lights up in blue. Returns the index
/// picked this frame.
pub fn dropdown(ui: &mut Ui, id: &str, current: &str, items: &[String], width: f32) -> Option<usize> {
    let p = pal();
    let font = FontId::proportional(14.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(rect, 9.0, lerp_color(p.control, p.control_hover, hover));
    let shown = if current.is_empty() { "Choose" } else { current };
    let galley = ui.painter().layout(shown.to_owned(), font.clone(), p.text, width - 40.0);
    ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0), galley, p.text);
    // Up and down chevrons, as on a Mac pop-up button.
    let c = Pos2::new(rect.right() - 16.0, rect.center().y);
    let s = Stroke::new(1.5_f32, p.muted);
    ui.painter().add(egui::Shape::line(vec![c + Vec2::new(-3.5, -2.0), c + Vec2::new(0.0, -5.5), c + Vec2::new(3.5, -2.0)], s));
    ui.painter().add(egui::Shape::line(vec![c + Vec2::new(-3.5, 2.0), c + Vec2::new(0.0, 5.5), c + Vec2::new(3.5, 2.0)], s));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let popup_id = ui.make_persistent_id(("dropdown", id));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let mut picked = None;
    egui::popup::popup_below_widget(ui, popup_id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(width.max(200.0) - 12.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        if items.is_empty() {
            ui.label(small_muted("Nothing here yet."));
        }
        for (i, item) in items.iter().enumerate() {
            let (r, ir) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
            let on = ir.hovered();
            if on {
                ui.painter().rect_filled(r, 8.0, p.accent);
            }
            let col = if on { Color32::WHITE } else { p.text };
            ui.painter().text(Pos2::new(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, item, FontId::new(14.0, semibold_family()), col);
            if item == current {
                let t = Pos2::new(r.right() - 18.0, r.center().y);
                ui.painter().add(egui::Shape::line(
                    vec![t + Vec2::new(-5.0, 0.0), t + Vec2::new(-1.5, 3.5), t + Vec2::new(5.0, -4.0)],
                    Stroke::new(2.0_f32, if on { Color32::WHITE } else { p.accent }),
                ));
            }
            if on {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if ir.clicked() {
                picked = Some(i);
            }
        }
    });
    picked
}

/// A round button showing only an icon, such as Refresh.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
    ui.painter().circle_filled(rect.center(), 16.0 - press, lerp_color(p.control, p.control_hover, hover));
    draw_icon(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(16.0)), icon, p.text);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tip)
}

/// A row's quiet detail, like "Fast" or "398 MB", as plain grey text.
pub fn accessory(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(13.0).color(color));
}

/// A text-only action that shows a soft fill when you point at it, like the
/// actions in Raycast's lists.
pub fn text_button(ui: &mut Ui, text: &str) -> Response {
    let p = pal();
    let enabled = ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::new(13.5, semibold_family()), p.accent);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(20.0, 10.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id, enabled && resp.hovered(), 0.12);
    if hover > 0.0 {
        ui.painter().rect_filled(rect, 8.0, p.accent.gamma_multiply(0.14 * hover));
    }
    let col = if enabled { p.accent } else { p.faint };
    ui.painter().galley(rect.min + Vec2::new(10.0, 5.0), galley, col);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A rounded rectangle filled with a diagonal gradient from `a` (top left) to
/// `b` (bottom right), like Slate's icon tiles.
pub fn gradient_rect(painter: &egui::Painter, rect: Rect, radius: f32, a: Color32, b: Color32) {
    let mut pts = Vec::new();
    let corners = [
        (Pos2::new(rect.right() - radius, rect.top() + radius), -90.0f32),
        (Pos2::new(rect.right() - radius, rect.bottom() - radius), 0.0),
        (Pos2::new(rect.left() + radius, rect.bottom() - radius), 90.0),
        (Pos2::new(rect.left() + radius, rect.top() + radius), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=6 {
            let ang = (start + 15.0 * i as f32).to_radians();
            pts.push(c + Vec2::new(ang.cos(), ang.sin()) * radius);
        }
    }
    let span = rect.width() + rect.height();
    let col = |pt: Pos2| lerp_color(a, b, ((pt.x - rect.left()) + (pt.y - rect.top())) / span);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), col(rect.center()));
    for pt in &pts {
        mesh.colored_vertex(*pt, col(*pt));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A model family, told from the model's name, for its tile in the library.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Family {
    Qwen,
    Gemma,
    Phi,
    SmolLm,
    Granite,
    Mistral,
    DeepSeek,
    Other(char),
}

impl Family {
    pub fn of(name: &str) -> Family {
        let l = name.to_lowercase();
        let base = l.rsplit('/').next().unwrap_or(&l);
        if base.contains("qwen") {
            Family::Qwen
        } else if base.contains("gemma") {
            Family::Gemma
        } else if base.contains("phi") {
            Family::Phi
        } else if base.contains("smollm") {
            Family::SmolLm
        } else if base.contains("granite") {
            Family::Granite
        } else if base.contains("mistral") || base.contains("ministral") {
            Family::Mistral
        } else if base.contains("deepseek") {
            Family::DeepSeek
        } else {
            Family::Other(base.chars().find(|c| c.is_alphabetic()).unwrap_or('?').to_ascii_uppercase())
        }
    }

    /// The tile's letter and colours.
    fn look(self) -> (char, Color32, Color32) {
        let c = |r, g, b| Color32::from_rgb(r, g, b);
        match self {
            Family::Qwen => ('Q', c(139, 124, 255), c(98, 72, 230)),
            Family::Gemma => ('G', c(90, 160, 255), c(36, 100, 230)),
            Family::Phi => ('P', c(80, 200, 190), c(20, 140, 150)),
            Family::SmolLm => ('S', c(255, 196, 70), c(245, 140, 20)),
            Family::Granite => ('G', c(120, 140, 170), c(70, 85, 115)),
            Family::Mistral => ('M', c(255, 150, 80), c(235, 90, 40)),
            Family::DeepSeek => ('D', c(90, 120, 255), c(50, 70, 210)),
            Family::Other(ch) => (ch, c(174, 174, 178), c(110, 110, 115)),
        }
    }
}

/// A model family's tile: its letter in white on its colour.
pub fn family_tile(painter: &egui::Painter, rect: Rect, f: Family) {
    let (ch, a, b) = f.look();
    gradient_rect(painter, rect, rect.width() * 0.27, a, b);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, ch, FontId::new(rect.height() * 0.52, semibold_family()), Color32::WHITE);
}

/// A small heading between groups of rows inside one list.
pub fn list_heading(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(strong(text, 12.5).color(pal().muted));
    ui.add_space(4.0);
}

/// The icon in its coloured tile.
pub fn icon_tile(painter: &egui::Painter, rect: Rect, icon: Icon) {
    let (a, b) = icon.tint_pair();
    gradient_rect(painter, rect, rect.width() * 0.27, a, b);
    draw_icon(painter, Rect::from_center_size(rect.center(), rect.size() * 0.62), icon, Color32::WHITE);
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
    Clock,
    Lines,
    Dial,
    Window,
    Globe,
    Download,
    Search,
    Refresh,
    Chip,
    Moon,
    Power,
    Check,
    Lock,
    Bolt,
    Cube,
    Info,
    Note,
    Trash,
}

impl Icon {
    /// The top-left and bottom-right colours of the icon's tile.
    pub fn tint_pair(self) -> (Color32, Color32) {
        let c = |r, g, b| Color32::from_rgb(r, g, b);
        let blue = (c(74, 168, 255), c(28, 76, 214));
        let sky = (c(90, 200, 250), c(0, 122, 255));
        let orange = (c(255, 191, 58), c(255, 149, 0));
        let pink = (c(255, 94, 122), c(255, 45, 85));
        let green = (c(95, 224, 122), c(40, 180, 75));
        let indigo = (c(125, 122, 255), c(88, 86, 214));
        let teal = (c(102, 222, 214), c(32, 160, 170));
        let grey = (c(174, 174, 178), c(110, 110, 115));
        match self {
            Icon::Home => blue,
            Icon::Person | Icon::Note => orange,
            Icon::Grid | Icon::Window => teal,
            Icon::Sparkle | Icon::Cube => indigo,
            Icon::Keyboard | Icon::Sliders | Icon::Info => grey,
            Icon::Clock | Icon::Lines => sky,
            Icon::Dial | Icon::Bolt => pink,
            Icon::Globe | Icon::Download | Icon::Refresh | Icon::Search => blue,
            Icon::Chip => indigo,
            Icon::Moon => indigo,
            Icon::Power | Icon::Check | Icon::Lock => green,
            Icon::Trash => pink,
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
        Icon::Clock => {
            painter.circle_stroke(at(0.5, 0.5), 0.33 * w, s);
            painter.add(egui::Shape::line(vec![at(0.5, 0.3), at(0.5, 0.5), at(0.65, 0.6)], s));
        }
        Icon::Lines => {
            for (y, x) in [(0.3, 0.8), (0.5, 0.8), (0.7, 0.55)] {
                painter.line_segment([at(0.2, y), at(x, y)], s);
            }
        }
        Icon::Dial => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
                    at(0.5 + 0.32 * a.cos(), 0.64 + 0.32 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([at(0.5, 0.64), at(0.66, 0.42)], s);
            painter.circle_filled(at(0.5, 0.64), 0.06 * w, color);
        }
        Icon::Window => {
            painter.rect_stroke(Rect::from_min_max(at(0.16, 0.22), at(0.84, 0.78)), 2.5, s, egui::StrokeKind::Inside);
            painter.line_segment([at(0.16, 0.38), at(0.84, 0.38)], s);
        }
        Icon::Globe => {
            painter.circle_stroke(at(0.5, 0.5), 0.33 * w, s);
            painter.line_segment([at(0.17, 0.5), at(0.83, 0.5)], s);
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI * (-0.5 + i as f32 / 16.0);
                    at(0.5 + 0.14 * a.cos(), 0.5 + 0.33 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts.clone(), s));
            painter.add(egui::Shape::line(pts.iter().map(|q| Pos2::new(2.0 * at(0.5, 0.5).x - q.x, q.y)).collect(), s));
        }
        Icon::Download => {
            painter.line_segment([at(0.5, 0.18), at(0.5, 0.62)], s);
            painter.add(egui::Shape::line(vec![at(0.32, 0.46), at(0.5, 0.64), at(0.68, 0.46)], s));
            painter.add(egui::Shape::line(vec![at(0.2, 0.66), at(0.2, 0.8), at(0.8, 0.8), at(0.8, 0.66)], s));
        }
        Icon::Search => {
            painter.circle_stroke(at(0.44, 0.44), 0.24 * w, s);
            painter.line_segment([at(0.62, 0.62), at(0.82, 0.82)], s);
        }
        Icon::Refresh => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = (-60.0 + 290.0 * i as f32 / 20.0f32).to_radians();
                    at(0.5 + 0.3 * a.cos(), 0.5 + 0.3 * a.sin())
                })
                .collect();
            let end = *pts.last().unwrap();
            painter.add(egui::Shape::line(pts, s));
            painter.add(egui::Shape::line(vec![end + Vec2::new(-0.16 * w, -0.02 * w), end, end + Vec2::new(0.0, -0.16 * w)], s));
        }
        Icon::Chip => {
            painter.rect_stroke(Rect::from_min_max(at(0.28, 0.28), at(0.72, 0.72)), 2.5, s, egui::StrokeKind::Inside);
            for k in [0.4, 0.6] {
                painter.line_segment([at(k, 0.14), at(k, 0.28)], s);
                painter.line_segment([at(k, 0.72), at(k, 0.86)], s);
                painter.line_segment([at(0.14, k), at(0.28, k)], s);
                painter.line_segment([at(0.72, k), at(0.86, k)], s);
            }
        }
        Icon::Moon => {
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = (40.0 + 280.0 * i as f32 / 24.0f32).to_radians();
                    at(0.48 + 0.32 * a.cos(), 0.52 + 0.32 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            let inner: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = (220.0 - 160.0 * i as f32 / 16.0f32).to_radians();
                    at(0.72 + 0.22 * a.cos(), 0.36 + 0.22 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(inner, s));
        }
        Icon::Power => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = (-50.0 + 280.0 * i as f32 / 20.0f32).to_radians();
                    at(0.5 + 0.3 * a.cos(), 0.54 + 0.3 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([at(0.5, 0.16), at(0.5, 0.5)], s);
        }
        Icon::Check => {
            painter.add(egui::Shape::line(vec![at(0.22, 0.52), at(0.42, 0.72), at(0.8, 0.3)], s));
        }
        Icon::Lock => {
            painter.rect_stroke(Rect::from_min_max(at(0.24, 0.46), at(0.76, 0.84)), 2.5, s, egui::StrokeKind::Inside);
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                    at(0.5 + 0.17 * a.cos(), 0.38 + 0.17 * a.sin())
                })
                .collect();
            let mut v = vec![at(0.33, 0.46)];
            v.extend(pts);
            v.push(at(0.67, 0.46));
            painter.add(egui::Shape::line(v, s));
        }
        Icon::Bolt => {
            painter.add(egui::Shape::closed_line(
                vec![at(0.58, 0.12), at(0.28, 0.54), at(0.5, 0.54), at(0.42, 0.88), at(0.72, 0.44), at(0.5, 0.44)],
                s,
            ));
        }
        Icon::Cube => {
            let (t, l, r, m, b) = (at(0.5, 0.16), at(0.2, 0.32), at(0.8, 0.32), at(0.5, 0.48), at(0.5, 0.86));
            painter.add(egui::Shape::closed_line(vec![t, r, m, l], s));
            painter.add(egui::Shape::line(vec![l, at(0.2, 0.68), b, at(0.8, 0.68), r], s));
            painter.line_segment([m, b], s);
        }
        Icon::Info => {
            painter.circle_stroke(at(0.5, 0.5), 0.33 * w, s);
            painter.circle_filled(at(0.5, 0.34), 0.045 * w, color);
            painter.line_segment([at(0.5, 0.46), at(0.5, 0.68)], s);
        }
        Icon::Trash => {
            painter.line_segment([at(0.18, 0.28), at(0.82, 0.28)], s);
            painter.add(egui::Shape::line(vec![at(0.38, 0.28), at(0.4, 0.16), at(0.6, 0.16), at(0.62, 0.28)], s));
            painter.add(egui::Shape::line(vec![at(0.26, 0.28), at(0.31, 0.84), at(0.69, 0.84), at(0.74, 0.28)], s));
            painter.line_segment([at(0.44, 0.42), at(0.45, 0.7)], s);
            painter.line_segment([at(0.56, 0.42), at(0.55, 0.7)], s);
        }
        Icon::Note => {
            painter.rect_stroke(Rect::from_min_max(at(0.22, 0.16), at(0.78, 0.84)), 2.5, s, egui::StrokeKind::Inside);
            for y in [0.36, 0.5, 0.64] {
                painter.line_segment([at(0.34, y), at(0.66, y)], s);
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
    let (a, b) = icon.tint_pair();
    gradient_rect(ui.painter(), tile, 6.0, a, b);
    draw_icon(ui.painter(), tile.shrink(3.0), icon, Color32::WHITE);
    ui.painter().text(
        Pos2::new(tile.right() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::new(14.5, if selected { semibold_family() } else { FontFamily::Proportional }),
        p.text,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The sidebar's highlight for the chosen page: a neutral tint, as in Raycast.
pub fn selection_fill() -> Color32 {
    if dark() {
        Color32::from_white_alpha(20)
    } else {
        Color32::from_black_alpha(14)
    }
}

/// A big number with a label under it.
pub fn stat(ui: &mut Ui, value: &str, label: &str) {
    ui.vertical(|ui| {
        ui.label(display(value, 30.0));
        ui.label(small_muted(label).size(13.0));
    });
}
