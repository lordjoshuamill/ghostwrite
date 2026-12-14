//! The Ghostwrite app window (run as `ghostwrite.exe --settings`).
//! Everything here edits config.json, then tells the background app to reload.

use crate::config::{self, Config};
use crate::system;
use eframe::egui::{self, Color32, RichText};
use std::io::BufRead;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const ACCENT: Color32 = Color32::from_rgb(92, 84, 222);
const OK: Color32 = Color32::from_rgb(34, 150, 90);
const BAD: Color32 = Color32::from_rgb(200, 70, 60);
const MUTED: Color32 = Color32::from_gray(120);

/// Base models continue your text; chat models tend to answer it, which reads as off topic.
const RECOMMENDED: [(&str, &str); 3] = [
    ("qwen2.5:0.5b-base", "Best for suggestions on most PCs. Continues your writing. Fast. About 400 MB."),
    ("qwen2.5:1.5b", "Smarter but slower, and a chat model, so suggestions can drift. About 1 GB."),
    ("qwen2.5:3b", "Strongest, needs a powerful PC. A chat model. About 2 GB."),
];

/// The model the app recommends for autocomplete.
const BEST_MODEL: &str = "qwen2.5:0.5b-base";

const CARD_BORDER: Color32 = Color32::from_gray(226);
const PAGE_BG: Color32 = Color32::from_rgb(246, 246, 249);
const NAV_BG: Color32 = Color32::from_rgb(238, 238, 243);

/// A white rounded card, the building block of every page.
fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::default()
        .fill(Color32::WHITE)
        .stroke(egui::Stroke::new(1.0_f32, CARD_BORDER))
        .corner_radius(12.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// An on/off switch.
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = egui::vec2(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, ""));
    let t = ui.ctx().animate_bool(resp.id, *on);
    let off_col = Color32::from_gray(200);
    let bg = Color32::from_rgb(
        egui::lerp(off_col.r() as f32..=ACCENT.r() as f32, t) as u8,
        egui::lerp(off_col.g() as f32..=ACCENT.g() as f32, t) as u8,
        egui::lerp(off_col.b() as f32..=ACCENT.b() as f32, t) as u8,
    );
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, bg);
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, Color32::WHITE);
    resp
}

/// A settings row: title and description on the left, a switch on the right.
fn toggle_row(ui: &mut egui::Ui, title: &str, about: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(16.0).strong());
            if !about.is_empty() {
                ui.label(RichText::new(about).color(MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = toggle(ui, on).changed();
        });
    });
    changed
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Home,
    You,
    Apps,
    Model,
    Shortcuts,
    About,
}

enum Msg {
    Status { ollama_up: bool, models: Vec<String> },
    Pull { model: String, done: f32, status: String, finished: bool },
    Suggestion { for_text: String, text: Option<String> },
}

#[derive(PartialEq, Clone, Copy)]
pub enum Mode {
    Settings,
    Installer,
}

enum InstallState {
    Ready,
    Done,
    Failed(String),
}

pub fn run(mode: Mode) -> eframe::Result<()> {
    // Direct3D (via wgpu) works on almost every PC, including virtual machines.
    // If it can't start, try again in a new process with OpenGL (a window system
    // can only be started once per process).
    let use_gl = std::env::args().any(|a| a == "--gl");
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    let renderer = if use_gl { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu };
    // Pick the best graphics adapter, but accept Windows' built-in software one
    // (WARP) too, so the window opens even without a graphics driver.
    let selector: eframe::egui_wgpu::NativeAdapterSelectorMethod = std::sync::Arc::new(|adapters, surface| {
        use eframe::wgpu::DeviceType;
        let rank = |t: DeviceType| match t {
            DeviceType::DiscreteGpu => 0,
            DeviceType::IntegratedGpu => 1,
            DeviceType::VirtualGpu => 2,
            DeviceType::Other => 3,
            DeviceType::Cpu => 4,
        };
        adapters
            .iter()
            .filter(|a| surface.map_or(true, |s| a.is_surface_supported(s)))
            .min_by_key(|a| rank(a.get_info().device_type))
            .cloned()
            .ok_or_else(|| format!("none of the {} graphics adapters can draw to this window", adapters.len()))
    });
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(eframe::egui_wgpu::WgpuSetupCreateNew {
        native_adapter_selector: Some(selector),
        ..Default::default()
    });
    let options = eframe::NativeOptions {
        renderer,
        wgpu_options,
        viewport: {
            let v = egui::ViewportBuilder::default();
            let v = match mode {
                Mode::Settings => v
                    .with_title(system::SETTINGS_TITLE)
                    .with_inner_size([860.0, 600.0])
                    .with_min_inner_size([720.0, 480.0]),
                Mode::Installer => v
                    .with_title("Install Ghostwrite")
                    .with_inner_size([520.0, 440.0])
                    .with_resizable(false),
            };
            match icon {
                Some(i) => v.with_icon(std::sync::Arc::new(i)),
                None => v,
            }
        },
        ..Default::default()
    };
    let result = eframe::run_native(
        if mode == Mode::Installer { "Install Ghostwrite" } else { system::SETTINGS_TITLE },
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, mode)))),
    );
    if let Err(e) = &result {
        config::log(&format!("app window could not start with {renderer:?}: {e}"));
        if !use_gl {
            if let Ok(exe) = std::env::current_exe() {
                let first = if mode == Mode::Installer { "--install-window" } else { "--settings" };
                let _ = std::process::Command::new(exe).args([first, "--gl"]).spawn();
            }
        } else {
            system::error_box(
                "Ghostwrite",
                "The Ghostwrite window couldn't open on this PC. Suggestions still work; right-click the tray icon for settings.",
            );
        }
    }
    result
}

struct App {
    mode: Mode,
    logo: Option<egui::TextureHandle>,
    install_state: InstallState,
    want_desktop_icon: bool,
    want_autostart: bool,
    page: Page,
    cfg: Config,
    saved: Config,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    ollama_up: Option<bool>,
    models: Vec<String>,
    last_status: Instant,
    running: bool,
    autostart: bool,
    stats: config::Stats,

    pulling: Option<(String, f32, String)>,
    /// Model to switch to once its download finishes.
    switch_after_pull: Option<String>,

    try_text: String,
    try_changed: Option<Instant>,
    try_requested_for: String,
    try_suggestion: Option<String>,
    try_busy: bool,

    new_app: String,
    running_apps: Vec<String>,

    note_app: String,
    note_text: String,
    /// Sentences learning has kept, read from the encrypted file.
    kept: usize,
    confirm_forget: bool,
    web_apps: bool,
    web_apps_changed: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, mode: Mode) -> Self {
        Self::with_ctx(&cc.egui_ctx, mode)
    }

    fn with_ctx(ctx: &egui::Context, mode: Mode) -> Self {
        let mut visuals = egui::Visuals::light();
        visuals.selection.bg_fill = ACCENT;
        visuals.hyperlink_color = ACCENT;
        visuals.panel_fill = PAGE_BG;
        visuals.window_fill = Color32::WHITE;
        visuals.extreme_bg_color = Color32::WHITE;
        ctx.set_visuals(visuals);
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        for (_, font) in style.text_styles.iter_mut() {
            font.size *= 1.12;
        }
        ctx.set_style(style);

        let (tx, rx) = channel();
        let cfg = config::load();
        let logo = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok().map(|i| {
            let img = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
            ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)
        });
        let app = App {
            mode,
            logo,
            install_state: InstallState::Ready,
            want_desktop_icon: true,
            want_autostart: true,
            page: match std::env::var("GHOSTWRITE_PAGE").as_deref() {
                Ok("you") => Page::You,
                Ok("apps") => Page::Apps,
                Ok("model") => Page::Model,
                Ok("shortcuts") => Page::Shortcuts,
                Ok("general") => Page::About,
                _ => Page::Home,
            },
            saved: cfg.clone(),
            cfg,
            tx,
            rx,
            ollama_up: None,
            models: Vec::new(),
            last_status: Instant::now() - Duration::from_secs(60),
            running: system::background_running(),
            autostart: system::autostart_enabled(),
            stats: config::load_stats(),
            pulling: None,
            switch_after_pull: None,
            try_text: String::new(),
            try_changed: None,
            try_requested_for: String::new(),
            try_suggestion: None,
            try_busy: false,
            new_app: String::new(),
            running_apps: Vec::new(),
            note_app: String::new(),
            note_text: String::new(),
            kept: 0,
            confirm_forget: false,
            web_apps: system::web_apps_enabled(),
            web_apps_changed: false,
        };
        app
    }

    // ------------------------------------------------------------ background

    fn refresh_status(&mut self, ctx: &egui::Context) {
        if self.last_status.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.last_status = Instant::now();
        self.running = system::background_running();
        self.stats = config::load_stats();
        if self.page == Page::You {
            self.kept = crate::memory::count();
        }
        let url = self.cfg.ollama_url.trim_end_matches('/').to_string();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(2)).build();
            let (up, models) = match agent.get(&format!("{url}/api/tags")).call() {
                Ok(r) => {
                    let v: serde_json::Value = r.into_json().unwrap_or_default();
                    let models = v["models"]
                        .as_array()
                        .map(|a| a.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect())
                        .unwrap_or_default();
                    (true, models)
                }
                Err(_) => (false, Vec::new()),
            };
            let _ = tx.send(Msg::Status { ollama_up: up, models });
            ctx.request_repaint();
        });
    }

    fn start_pull(&mut self, model: &str, ctx: &egui::Context) {
        if self.pulling.is_some() {
            return;
        }
        self.pulling = Some((model.to_string(), 0.0, "Starting".into()));
        let url = format!("{}/api/pull", self.cfg.ollama_url.trim_end_matches('/'));
        let model = model.to_string();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |done: f32, status: String, finished: bool| {
                let _ = tx.send(Msg::Pull { model: model.clone(), done, status, finished });
                ctx.request_repaint();
            };
            let resp = ureq::post(&url).send_json(serde_json::json!({ "name": model, "stream": true }));
            match resp {
                Ok(r) => {
                    let reader = std::io::BufReader::new(r.into_reader());
                    for line in reader.lines().map_while(Result::ok) {
                        let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                        if let Some(err) = v["error"].as_str() {
                            send(0.0, format!("Failed: {err}"), true);
                            return;
                        }
                        let status = v["status"].as_str().unwrap_or("").to_string();
                        let done = match (v["completed"].as_f64(), v["total"].as_f64()) {
                            (Some(c), Some(t)) if t > 0.0 => (c / t) as f32,
                            _ => -1.0,
                        };
                        let finished = status == "success";
                        send(done, status, finished);
                        if finished {
                            return;
                        }
                    }
                    send(1.0, "success".into(), true);
                }
                Err(e) => send(0.0, format!("Failed: {e}"), true),
            }
        });
    }

    fn request_try(&mut self, ctx: &egui::Context) {
        let text = self.try_text.clone();
        self.try_requested_for = text.clone();
        self.try_busy = true;
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let llm = crate::llm::Llm::new(cfg);
            let s = llm.complete(&text, "", "", &[]);
            let _ = tx.send(Msg::Suggestion { for_text: text, text: s });
            ctx.request_repaint();
        });
    }

    fn handle_messages(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Status { ollama_up, models } => {
                    self.ollama_up = Some(ollama_up);
                    self.models = models;
                }
                Msg::Pull { model, done, status, finished } => {
                    if finished {
                        self.pulling = None;
                        if !status.starts_with("Failed") && self.switch_after_pull.as_deref() == Some(model.as_str()) {
                            self.cfg.model = model.clone();
                            self.switch_after_pull = None;
                        }
                        self.last_status = Instant::now() - Duration::from_secs(60);
                        if status.starts_with("Failed") {
                            self.pulling = Some((model, 0.0, status));
                        }
                    } else if let Some(p) = &mut self.pulling {
                        if done >= 0.0 {
                            p.1 = done;
                        }
                        p.2 = status;
                    }
                }
                Msg::Suggestion { for_text, text } => {
                    self.try_busy = false;
                    if for_text == self.try_text {
                        self.try_suggestion = text;
                    }
                }
            }
        }
    }

    fn save_if_changed(&mut self) {
        if self.cfg != self.saved {
            config::save(&self.cfg);
            self.saved = self.cfg.clone();
            system::notify_reload();
        }
    }

    fn model_installed(&self, name: &str) -> bool {
        self.models.iter().any(|m| m == name || m.strip_suffix(":latest") == Some(name))
    }

    // ----------------------------------------------------------------- pages

    fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ghostwrite").size(30.0).strong());
            ui.add_space(8.0);
            let (txt, col) = match (self.running, self.cfg.enabled) {
                (true, true) => ("On", OK),
                (true, false) => ("Paused", MUTED),
                (false, _) => ("Not running", BAD),
            };
            egui::Frame::default()
                .fill(col.gamma_multiply(0.14))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new(txt).color(col).size(14.0));
                });
        });
        ui.label(RichText::new("AI suggestions as you type, in any app. Everything stays on this PC.").color(MUTED));
        ui.add_space(6.0);

        card(ui, |ui| {
            toggle_row(ui, "Suggestions", "Show grey suggestions while you type in other apps.", &mut self.cfg.enabled);
            if !self.running {
                if ui.button("Start Ghostwrite").clicked() {
                    system::start_background();
                    self.last_status = Instant::now() - Duration::from_secs(60);
                }
            }
            ui.separator();
            ui.add_space(4.0);
            let check = |ui: &mut egui::Ui, good: Option<bool>, yes: &str, no: &str| {
                let (sym, col, text) = match good {
                    Some(true) => ("✔", OK, yes),
                    Some(false) => ("✖", BAD, no),
                    None => ("…", MUTED, "Checking"),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(sym).color(col).strong());
                    ui.label(text);
                });
            };
            check(ui, Some(self.running), "Ghostwrite is running in the background", "Ghostwrite isn't running");
            ui.horizontal(|ui| {
                check(ui, self.ollama_up, "Ollama is running", "Ollama isn't running.");
                if self.ollama_up == Some(false) {
                    if ui.button("Get Ollama").on_hover_text("Opens ollama.com/download. If it's installed, open Ollama from the Start menu instead.").clicked() {
                        system::open_url("https://ollama.com/download");
                    }
                }
            });
            let model = self.cfg.model.clone();
            let has_model = self.ollama_up.map(|up| up && self.model_installed(&model));
            ui.horizontal(|ui| {
                check(ui, has_model, &format!("Model {model} is downloaded"), &format!("Model {model} isn't downloaded"));
                if has_model == Some(false) && self.ollama_up == Some(true) && self.pulling.is_none() {
                    if ui.button("Download").clicked() {
                        self.start_pull(&model, ctx);
                    }
                }
            });
            self.pull_progress(ui);
            if !self.cfg.model.contains("base") && self.ollama_up == Some(true) {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!(
                        "Tip: {} is a chat model, so suggestions can wander off topic. {BEST_MODEL} is made to continue text.",
                        self.cfg.model
                    )).color(MUTED));
                    if self.model_installed(BEST_MODEL) {
                        if ui.button("Use it").clicked() {
                            self.cfg.model = BEST_MODEL.to_string();
                        }
                    } else if self.pulling.is_none() && ui.button("Download and use it").clicked() {
                        self.start_pull(BEST_MODEL, ctx);
                        self.switch_after_pull = Some(BEST_MODEL.to_string());
                    }
                });
            }
        });

        ui.add_space(4.0);
        ui.columns(2, |cols| {
            for (col, (n, label)) in cols.iter_mut().zip([(self.stats.today, "words completed today"), (self.stats.total, "words completed in total")]) {
                card(col, |ui| {
                    ui.label(RichText::new(n.to_string()).size(28.0).strong().color(ACCENT));
                    ui.label(RichText::new(label).color(MUTED));
                });
            }
        });

        ui.add_space(4.0);
        card(ui, |ui| self.try_it(ui, ctx));
    }

    fn try_it(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Try it").size(18.0).strong());
        ui.label(RichText::new("Type a sentence and pause. Tab takes the next word; the key above Tab takes it all.").color(MUTED));

        // Tab and the key above Tab accept, as they do in other apps.
        let mut accept_all = false;
        let mut accept_word = false;
        if self.try_suggestion.is_some() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                    accept_word = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Backtick) {
                    accept_all = true;
                }
            });
        }
        if let Some(s) = self.try_suggestion.clone() {
            if accept_all || accept_word {
                let (ins, rest) = if accept_all { (s, String::new()) } else { crate::text::next_word(&s) };
                self.try_text.push_str(&ins);
                self.try_requested_for = self.try_text.clone();
                self.try_suggestion = if rest.trim().is_empty() { None } else { Some(rest) };
            }
        }

        let edit = egui::TextEdit::multiline(&mut self.try_text)
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .hint_text("Dear team, I wanted to let you know that");
        let resp = ui.add(edit);
        if accept_all || accept_word {
            resp.request_focus();
        }
        if resp.changed() {
            self.try_changed = Some(Instant::now());
            if !self.try_text.starts_with(&self.try_requested_for) || self.try_requested_for.is_empty() {
                self.try_suggestion = None;
            } else if let Some(s) = &self.try_suggestion {
                // Typing along with the suggestion keeps the rest.
                let typed = &self.try_text[self.try_requested_for.len()..];
                self.try_suggestion = s.strip_prefix(typed).map(String::from).filter(|r| !r.trim().is_empty());
                self.try_requested_for = self.try_text.clone();
            }
        }
        if let Some(t) = self.try_changed {
            if t.elapsed() >= Duration::from_millis(self.cfg.debounce_ms as u64) && !self.try_busy {
                self.try_changed = None;
                if self.try_suggestion.is_none() && self.try_text.trim().chars().count() >= self.cfg.min_context_chars {
                    self.request_try(ctx);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if self.try_busy {
                ui.label(RichText::new("Thinking…").color(MUTED).italics());
            } else if let Some(s) = &self.try_suggestion {
                let tail: String = {
                    let n = self.try_text.chars().count();
                    self.try_text.chars().skip(n.saturating_sub(40)).collect()
                };
                ui.label(RichText::new(format!("…{}", tail.replace('\n', " "))));
                ui.label(RichText::new(s).color(Color32::from_gray(150)));
                ui.label(RichText::new("   Tab ↹").color(ACCENT).small());
            }
        });
    }

    fn pull_progress(&mut self, ui: &mut egui::Ui) {
        if let Some((m, done, status)) = &self.pulling {
            if status.starts_with("Failed") {
                ui.label(RichText::new(format!("{m}: {status}")).color(BAD));
                if ui.small_button("OK").clicked() {
                    self.pulling = None;
                }
            } else {
                ui.label(format!("Downloading {m}: {status}"));
                ui.add(egui::ProgressBar::new(*done).show_percentage());
            }
        }
    }

    fn you(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("You").size(26.0).strong());
        ui.label(RichText::new("Help suggestions sound like you. Everything here stays on this PC.").color(MUTED));
        ui.add_space(6.0);

        card(ui, |ui| {
            ui.label(RichText::new("About you").strong());
            ui.label(RichText::new("A few sentences about who you are and how you write. Every suggestion gets this note.").color(MUTED));
            ui.add(
                egui::TextEdit::multiline(&mut self.cfg.about_you)
                    .hint_text("I'm an architect in Lusaka. I write short, friendly messages in English and use British spelling.")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(400),
            );
            ui.label(RichText::new(format!("{} of 400 characters. Short notes work best.", self.cfg.about_you.chars().count())).small().color(MUTED));
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Notes for one app").strong());
            ui.label(RichText::new("Added to the note above in that app only, like \"Reply in English\" for WhatsApp or \"Formal, for clients\" for Outlook.").color(MUTED));
            ui.horizontal_wrapped(|ui| {
                let combo = egui::ComboBox::from_id_salt("note_app")
                    .width(180.0)
                    .selected_text(if self.note_app.is_empty() { "Pick an open app".to_string() } else { self.note_app.clone() })
                    .show_ui(ui, |ui| {
                        let mut picked = None;
                        for a in &self.running_apps {
                            if ui.selectable_label(false, a).clicked() {
                                picked = Some(a.clone());
                            }
                        }
                        picked
                    });
                if combo.response.clicked() {
                    self.running_apps = system::running_apps();
                }
                if let Some(Some(a)) = combo.inner {
                    self.note_app = a;
                }
                ui.add(egui::TextEdit::singleline(&mut self.note_text).hint_text("Reply in English").desired_width(220.0).char_limit(300));
                let app = self.note_app.trim().to_lowercase();
                let ok = !app.is_empty() && !self.note_text.trim().is_empty();
                if ui.add_enabled(ok, egui::Button::new("Add note")).clicked() {
                    let app = if app.ends_with(".exe") { app } else { format!("{app}.exe") };
                    self.cfg.app_notes.insert(app, self.note_text.trim().to_string());
                    self.note_text.clear();
                    self.note_app.clear();
                }
            });
            let mut remove = None;
            for (app, note) in &self.cfg.app_notes {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(app).strong());
                    ui.label(note);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Remove").clicked() {
                            remove = Some(app.clone());
                        }
                    });
                });
            }
            if let Some(a) = remove {
                self.cfg.app_notes.remove(&a);
            }
        });

        ui.add_space(6.0);
        card(ui, |ui| {
            let mut on = self.cfg.learning;
            if toggle_row(
                ui,
                "Learn from what you type",
                "Keeps sentences you finish (5 to 40 words) and shows the model a few similar ones, so it picks up your names, phrases and tone. Skips anything that looks like a password, code, number, email or link.",
                &mut on,
            ) {
                self.cfg.learning = on;
                if on {
                    self.kept = crate::memory::count();
                }
            }
            ui.label(
                RichText::new("Kept encrypted in your Windows account on this PC. Nothing is uploaded.")
                    .small()
                    .color(MUTED),
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(match self.kept {
                    0 => "Nothing learned yet.".to_string(),
                    1 => "1 sentence learned.".to_string(),
                    n => format!("{n} sentences learned."),
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.confirm_forget {
                        if ui.button(RichText::new("Yes, forget it all").color(BAD)).clicked() {
                            crate::memory::forget();
                            system::notify_reload();
                            self.kept = 0;
                            self.confirm_forget = false;
                        }
                        if ui.button("Keep it").clicked() {
                            self.confirm_forget = false;
                        }
                    } else if ui.add_enabled(self.kept > 0, egui::Button::new("Forget what it learned")).clicked() {
                        self.confirm_forget = true;
                    }
                });
            });
        });
    }

    fn apps(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Apps").size(26.0).strong());
        ui.label(RichText::new("Ghostwrite works in any app that shares its text with Windows. It stays off in the apps listed here. Password boxes are always skipped.").color(MUTED));
        ui.add_space(6.0);

        card(ui, |ui| {
            let mut on = self.web_apps;
            if toggle_row(
                ui,
                "WhatsApp, Teams and other web-based apps",
                "These apps keep their text to themselves unless accessibility is switched on for them. This switches it on for your Windows account. They may use a little more memory.",
                &mut on,
            ) {
                system::set_web_apps(on);
                self.web_apps = system::web_apps_enabled();
                self.web_apps_changed = true;
            }
            if self.web_apps_changed {
                ui.label(
                    RichText::new("Fully quit WhatsApp (and the other apps) and open them again for this to take effect. If they keep running in the tray, restarting your PC also works.")
                        .color(ACCENT),
                );
            }
        });
        ui.add_space(6.0);

        card(ui, |ui| {
            ui.label(RichText::new("Add an app").strong());
            ui.horizontal_wrapped(|ui| {
                let combo = egui::ComboBox::from_id_salt("running")
                    .width(200.0)
                    .selected_text("Pick an open app")
                    .show_ui(ui, |ui| {
                        let mut picked = None;
                        for a in &self.running_apps {
                            if ui.selectable_label(false, a).clicked() {
                                picked = Some(a.clone());
                            }
                        }
                        picked
                    });
                if combo.response.clicked() {
                    self.running_apps = system::running_apps();
                }
                if let Some(Some(a)) = combo.inner {
                    self.new_app = a;
                }
                ui.label("or type");
                ui.add(egui::TextEdit::singleline(&mut self.new_app).hint_text("notepad.exe").desired_width(150.0));
                let name = self.new_app.trim().to_lowercase();
                if ui.add_enabled(!name.is_empty(), egui::Button::new("Turn off here")).clicked() {
                    let name = if name.ends_with(".exe") { name } else { format!("{name}.exe") };
                    if !self.cfg.excluded_apps.contains(&name) {
                        self.cfg.excluded_apps.push(name);
                    }
                    self.new_app.clear();
                }
            });
        });

        ui.add_space(6.0);
        ui.label(RichText::new("Off in these apps").strong());
        let mut remove = None;
        card(ui, |ui| {
            for (i, a) in self.cfg.excluded_apps.iter().enumerate() {
                if a == "ghostwrite.exe" {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(a);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Turn back on").clicked() {
                            remove = Some(i);
                        }
                    });
                });
                ui.separator();
            }
        });
        if let Some(i) = remove {
            self.cfg.excluded_apps.remove(i);
        }
    }

    fn model(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Model").size(26.0).strong());
        ui.label(RichText::new("Suggestions come from a model running in Ollama on this PC. Nothing you type leaves it.").color(MUTED));
        ui.add_space(6.0);

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Using").strong());
                egui::ComboBox::from_id_salt("model")
                    .width(260.0)
                    .selected_text(self.cfg.model.clone())
                    .show_ui(ui, |ui| {
                        for m in self.models.clone() {
                            ui.selectable_value(&mut self.cfg.model, m.clone(), m);
                        }
                    });
            });
            if self.ollama_up == Some(false) {
                ui.label(RichText::new("Ollama isn't answering, so downloaded models can't be listed.").color(BAD));
            }
        });

        ui.add_space(6.0);
        ui.label(RichText::new("Recommended").strong());
        for (name, about) in RECOMMENDED {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name).strong());
                        ui.label(RichText::new(about).color(MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.cfg.model == name {
                            ui.label(RichText::new("In use").color(OK));
                        } else if self.model_installed(name) {
                            if ui.button("Use").clicked() {
                                self.cfg.model = name.to_string();
                            }
                        } else if ui
                            .add_enabled(self.pulling.is_none() && self.ollama_up == Some(true), egui::Button::new("Download"))
                            .clicked()
                        {
                            self.start_pull(name, ctx);
                            self.switch_after_pull = Some(name.to_string());
                        }
                    });
                });
            });
        }
        self.pull_progress(ui);

        ui.add_space(6.0);
        ui.label(RichText::new("How it suggests").strong());
        egui::Grid::new("tuning").num_columns(2).spacing([16.0, 12.0]).show(ui, |ui| {
            ui.label("Wait after typing");
            ui.add(egui::Slider::new(&mut self.cfg.debounce_ms, 80..=800).suffix(" ms"));
            ui.end_row();
            ui.label("Longest suggestion");
            ui.add(egui::Slider::new(&mut self.cfg.max_words, 1..=15).suffix(" words"));
            ui.end_row();
            ui.label("Creativity");
            ui.add(egui::Slider::new(&mut self.cfg.temperature, 0.0..=1.0).fixed_decimals(1));
            ui.end_row();
            ui.label("Use the app and window name");
            ui.checkbox(&mut self.cfg.app_context, "Helps suggestions fit (email, chat, notes). Stays on this PC.");
            ui.end_row();
            ui.label("Ollama address");
            ui.add(egui::TextEdit::singleline(&mut self.cfg.ollama_url).desired_width(260.0));
            ui.end_row();
        });
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Shortcuts").size(26.0).strong());
        ui.label(RichText::new("These work while grey text is showing. Otherwise your keys behave as usual.").color(MUTED));
        ui.add_space(6.0);
        card(ui, |ui| {
            egui::Grid::new("keys").num_columns(2).spacing([28.0, 14.0]).show(ui, |ui| {
                for (k, what) in [
                    ("Tab", "Take the next word"),
                    ("Key above Tab  ( ` )", "Take the whole suggestion"),
                    ("Esc", "Hide the suggestion"),
                    ("Ctrl + key above Tab", "Suggest now, without waiting"),
                    ("Shift + Tab", "A normal Tab"),
                    ("Click anywhere", "Hide the suggestion"),
                ] {
                    ui.label(RichText::new(k).monospace().strong());
                    ui.label(what);
                    ui.end_row();
                }
            });
        });
        ui.label(RichText::new("Changing these keys is planned for a later version.").color(MUTED));
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("General").size(26.0).strong());
        ui.add_space(6.0);
        card(ui, |ui| {
            let mut auto = self.autostart;
            if toggle_row(ui, "Start with Windows", "Open Ghostwrite in the background when you sign in.", &mut auto) {
                system::set_autostart(auto);
                self.autostart = system::autostart_enabled();
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Open log file").clicked() {
                    system::open_in_notepad(&config::log_path());
                }
                if ui.button("Open settings file").clicked() {
                    system::open_in_notepad(&config::config_path());
                }
            });
            ui.label(RichText::new("The log says why a suggestion did or didn't appear. It never records what you type.").color(MUTED));
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new("Privacy").strong());
            ui.label("Ghostwrite reads the text box you are typing in, sends it to Ollama on this PC, and shows the reply. It has no account, no cloud and no tracking. Password boxes are skipped.");
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Uninstall").size(16.0).strong());
                    ui.label(RichText::new("Removes Ghostwrite and its shortcuts. You can also do this in Windows Settings > Apps.").color(MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Uninstall…").clicked() {
                        let exe = crate::install::installed_exe();
                        let exe = if exe.exists() { exe } else { std::env::current_exe().unwrap_or(exe) };
                        let _ = std::process::Command::new(exe).arg("--uninstall").spawn();
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Updates").size(16.0).strong());
                    ui.label(RichText::new(format!("You have Ghostwrite {}.", system::version())).color(MUTED));
                    ui.label(RichText::new("Download Ghostwrite.zip from the latest release, open it and double-click Ghostwrite.exe. It updates in place and keeps your settings.").color(MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Get the latest version").clicked() {
                        system::open_url(system::RELEASES_URL);
                    }
                });
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Ghostwrite {} (working name). Prototype.", system::version())).color(MUTED));
    }
}

impl App {
    fn installer(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(PAGE_BG).inner_margin(egui::Margin::symmetric(28, 22)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(egui::Image::new((logo.id(), egui::vec2(56.0, 56.0))));
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Ghostwrite").size(28.0).strong());
                        ui.label(RichText::new("AI suggestions as you type, in any app.").color(MUTED));
                    });
                });
                ui.add_space(10.0);
                let updating = crate::install::is_installed();
                match &self.install_state {
                    InstallState::Ready | InstallState::Failed(_) => {
                        card(ui, |ui| {
                            toggle_row(ui, "Desktop icon", "Add Ghostwrite to your desktop.", &mut self.want_desktop_icon);
                            ui.separator();
                            toggle_row(ui, "Start with Windows", "Run quietly in the tray when you sign in.", &mut self.want_autostart);
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Suggestions come from Ollama on this PC. Ghostwrite will help you set it up if it's missing.").color(MUTED));
                        if let InstallState::Failed(e) = &self.install_state {
                            ui.label(RichText::new(format!("Couldn't install: {e}")).color(BAD));
                        }
                        ui.add_space(8.0);
                        if updating {
                            ui.label(RichText::new(format!("This will update your installed Ghostwrite to {}. Your settings stay.", system::version())).color(MUTED));
                        }
                        let label = if updating { "Update Ghostwrite" } else { "Install Ghostwrite" };
                        let btn = egui::Button::new(RichText::new(label).size(17.0).color(Color32::WHITE))
                            .fill(ACCENT)
                            .min_size(egui::vec2(ui.available_width(), 44.0));
                        if ui.add(btn).clicked() {
                            ctx.set_cursor_icon(egui::CursorIcon::Wait);
                            self.install_state = match crate::install::install(self.want_desktop_icon, self.want_autostart) {
                                Ok(()) => InstallState::Done,
                                Err(e) => InstallState::Failed(e),
                            };
                        }
                    }
                    InstallState::Done => {
                        card(ui, |ui| {
                            ui.label(RichText::new("✔ Ghostwrite is installed and running").size(17.0).color(OK));
                            ui.label("Find it on your desktop, in the Start menu, or in the tray near the clock.");
                        });
                        ui.add_space(8.0);
                        let btn = egui::Button::new(RichText::new("Open Ghostwrite").size(17.0).color(Color32::WHITE))
                            .fill(ACCENT)
                            .min_size(egui::vec2(ui.available_width(), 44.0));
                        if ui.add(btn).clicked() {
                            let _ = std::process::Command::new(crate::install::installed_exe()).arg("--settings").spawn();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

/// Draws every page of the app window and the install window without opening a
/// window, so a build machine with no graphics can still check that the UI works.
/// Run as `ghostwrite.exe --selftest`; the exit code is 0 when every page drew.
pub fn selftest() -> Result<(), String> {
    let run = |mode: Mode, pages: &[Page]| -> Result<(), String> {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, mode);
        for &p in pages {
            app.page = p;
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(860.0, 600.0))),
                    ..Default::default()
                };
                let out = ctx.run(input, |c| app.draw(c));
                if out.shapes.is_empty() {
                    return Err(format!("page drew nothing ({mode_name})", mode_name = if mode == Mode::Installer { "installer" } else { "settings" }));
                }
            }
        }
        Ok(())
    };
    run(Mode::Settings, &[Page::Home, Page::You, Page::Apps, Page::Model, Page::Shortcuts, Page::About])?;
    run(Mode::Installer, &[Page::Home])?;
    Ok(())
}

impl App {
    fn draw(&mut self, ctx: &egui::Context) {
        if self.mode == Mode::Installer {
            self.installer(ctx);
            return;
        }
        self.handle_messages();
        self.refresh_status(ctx);
        ctx.request_repaint_after(Duration::from_secs(3));

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(200.0)
            .frame(egui::Frame::default().fill(NAV_BG).inner_margin(egui::Margin::symmetric(12, 10)))
            .show(ctx, |ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(egui::Image::new((logo.id(), egui::vec2(28.0, 28.0))));
                    }
                    ui.label(RichText::new("Ghostwrite").size(20.0).strong().color(ACCENT));
                });
                ui.add_space(14.0);
                for (p, icon, label) in [
                    (Page::Home, "🏠", "Home"),
                    (Page::You, "👤", "You"),
                    (Page::Apps, "📋", "Apps"),
                    (Page::Model, "✨", "Model"),
                    (Page::Shortcuts, "⌨", "Shortcuts"),
                    (Page::About, "⚙", "General"),
                ] {
                    let selected = self.page == p;
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(176.0, 38.0), egui::Sense::click());
                    let fill = if selected {
                        ACCENT
                    } else if resp.hovered() {
                        Color32::from_gray(226)
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, 8.0, fill);
                    let col = if selected { Color32::WHITE } else { Color32::from_gray(50) };
                    ui.painter().text(
                        rect.left_center() + egui::vec2(14.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        format!("{icon}   {label}"),
                        egui::FontId::proportional(16.0),
                        col,
                    );
                    if resp.clicked() {
                        self.page = p;
                    }
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(PAGE_BG).inner_margin(egui::Margin::symmetric(24, 14)))
            .show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Leave room for the scroll bar so cards don't run under it.
                ui.set_max_width(ui.available_width() - 14.0);
                ui.add_space(8.0);
                match self.page {
                    Page::Home => self.home(ui, ctx),
                    Page::You => self.you(ui),
                    Page::Apps => self.apps(ui),
                    Page::Model => self.model(ui, ctx),
                    Page::Shortcuts => self.shortcuts(ui),
                    Page::About => self.about(ui),
                }
            });
        });

        // Save once a slider drag or click is finished, not on every frame of it,
        // and once you leave a text box, not on every key.
        let typing = ctx.memory(|m| m.focused().is_some());
        if !ctx.input(|i| i.pointer.any_down()) && !typing {
            self.save_if_changed();
        }
    }
}
