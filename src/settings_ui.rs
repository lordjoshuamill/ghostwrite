//! The Ghostwrite app window (run as `ghostwrite.exe --settings`).
//! Everything here edits config.json, then tells the background app to reload.

use crate::config::{self, Config};
use crate::system;
use crate::ui_kit::*;
use eframe::egui::{self, Color32, RichText};
use std::io::BufRead;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};



/// The model the app recommends for autocomplete.
const BEST_MODEL: &str = "qwen2.5:0.5b-base";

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
    Status { ollama_up: bool, models: Vec<(String, u64)> },
    Deleted { model: String, ok: bool },
    UpdateChecked(Result<Option<crate::update::Release>, String>),
    UpdateProgress(f32),
    UpdateDownloaded(Result<std::path::PathBuf, String>),
    Pull { model: String, done: f32, status: String, finished: bool },
    Suggestion { for_text: String, text: Option<String> },
    Hf { query: String, res: Result<Vec<crate::library::HfModel>, String> },
}

#[derive(PartialEq, Clone, Copy)]
pub enum Mode {
    Settings,
    Installer,
}

enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(crate::update::Release),
    Downloading(f32),
    Installing,
    Failed(String),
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
                    // GHOSTWRITE_SIZE=1400x900 opens it larger, for screenshots.
                    .with_inner_size(
                        std::env::var("GHOSTWRITE_SIZE")
                            .ok()
                            .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])))
                            .unwrap_or([1060.0, 740.0]),
                    )
                    .with_min_inner_size([780.0, 540.0]),
                Mode::Installer => v
                    .with_title("Install Ghostwrite")
                    .with_inner_size([480.0, 560.0])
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
    install_state: InstallState,
    want_desktop_icon: bool,
    want_autostart: bool,
    page: Page,
    cfg: Config,
    saved: Config,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    ollama_up: Option<bool>,
    /// Downloaded models and their sizes in bytes.
    models: Vec<(String, u64)>,
    refreshing: bool,
    /// When the list of open apps was last read.
    running_apps_at: Option<Instant>,
    confirm_remove: Option<String>,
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
    /// The log viewer on the General page: open or not, its text, when it was read.
    log_open: bool,
    log_text: String,
    log_read_at: Option<Instant>,
    /// When Copy was last pressed, to say "Copied" for a moment.
    log_copied: Option<Instant>,
    update: UpdateState,
    /// When the page last changed, for its fade-in.
    page_since: Instant,
    opened_at: Instant,
    /// The check started on its own when the window opened (stays quiet if it fails).
    update_auto: bool,
    update_started: bool,
    /// Set to 1 to pause the running download, 2 to cancel it.
    pull_ctl: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    /// A paused download and how far it got.
    paused: Option<(String, f32)>,
    /// Library: 0 for Ghostwrite's picks, 1 for Hugging Face.
    lib_source: usize,
    lib_query: String,
    lib_sel: usize,
    lib_changed: Option<Instant>,
    hf: Option<Result<Vec<crate::library::HfModel>, String>>,
    hf_for: Option<String>,
    hf_busy: bool,
    /// Show search results that are too big or not for writing.
    hf_show_all: bool,
    /// The welcome walkthrough's step, while it's showing.
    welcome: Option<usize>,
    welcome_since: Instant,
    /// 1.0 when moving forward through the walkthrough, -1.0 going back.
    welcome_dir: f32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, mode: Mode) -> Self {
        Self::with_ctx(&cc.egui_ctx, mode)
    }

    fn with_ctx(ctx: &egui::Context, mode: Mode) -> Self {
        crate::ui_kit::setup(ctx);

        let (tx, rx) = channel();
        let cfg = config::load();
        crate::ui_kit::set_appearance(ctx, &cfg.appearance);
        let mut app = App {
            mode,
            install_state: InstallState::Ready,
            want_desktop_icon: true,
            want_autostart: true,
            page: match std::env::var("GHOSTWRITE_PAGE").as_deref() {
                Ok("you") => Page::You,
                Ok("apps") => Page::Apps,
                Ok("model") | Ok("model-hf") => Page::Model,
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
            refreshing: false,
            running_apps_at: None,
            confirm_remove: None,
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
            log_open: false,
            log_text: String::new(),
            log_read_at: None,
            log_copied: None,
            update: UpdateState::Idle,
            page_since: Instant::now(),
            opened_at: Instant::now(),
            update_auto: false,
            update_started: false,
            welcome: match std::env::var("GHOSTWRITE_PAGE").as_deref() {
                Ok(p) if p.starts_with("welcome") => p[7..].parse().ok().or(Some(0)),
                _ => None,
            },
            welcome_since: Instant::now(),
            welcome_dir: 1.0,
            pull_ctl: None,
            paused: None,
            lib_source: if std::env::var("GHOSTWRITE_PAGE").as_deref() == Ok("model-hf") { 1 } else { 0 },
            lib_query: String::new(),
            lib_sel: 0,
            lib_changed: None,
            hf: None,
            hf_for: None,
            hf_busy: false,
            hf_show_all: false,
        };
        // Someone new sees the welcome walkthrough first.
        if mode == Mode::Settings && !app.cfg.onboarded && app.welcome.is_none() && std::env::var("GHOSTWRITE_PAGE").is_err() {
            app.welcome = Some(0);
        }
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
                        .map(|a| {
                            a.iter()
                                .filter_map(|m| Some((m["name"].as_str()?.to_string(), m["size"].as_u64().unwrap_or(0))))
                                .collect()
                        })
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
        let start = match &self.paused {
            Some((m, d)) if m == model => *d,
            _ => 0.0,
        };
        self.paused = None;
        self.pulling = Some((model.to_string(), start, "Starting".into()));
        let ctl = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        self.pull_ctl = Some(ctl.clone());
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
                        // Stopping reading closes the connection, which stops
                        // Ollama. It keeps what it has, so a later pull resumes.
                        match ctl.load(std::sync::atomic::Ordering::Relaxed) {
                            1 => return send(-1.0, "Paused".into(), true),
                            2 => return send(-1.0, "Cancelled".into(), true),
                            _ => {}
                        }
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

    fn remove_model(&mut self, model: &str, ctx: &egui::Context) {
        let url = format!("{}/api/delete", self.cfg.ollama_url.trim_end_matches('/'));
        let model = model.to_string();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let ok = ureq::delete(&url)
                .timeout(Duration::from_secs(20))
                .send_json(serde_json::json!({ "model": model, "name": model }))
                .is_ok();
            let _ = tx.send(Msg::Deleted { model, ok });
            ctx.request_repaint();
        });
    }

    fn refresh_now(&mut self, ctx: &egui::Context) {
        self.refreshing = true;
        self.last_status = Instant::now() - Duration::from_secs(60);
        self.refresh_status(ctx);
    }

    fn check_for_update(&mut self, ctx: &egui::Context, auto: bool) {
        self.update = UpdateState::Checking;
        self.update_auto = auto;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::UpdateChecked(crate::update::check()));
            ctx.request_repaint();
        });
    }

    fn start_update(&mut self, rel: crate::update::Release, ctx: &egui::Context) {
        self.update = UpdateState::Downloading(0.0);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = 0.0f32;
            let res = crate::update::download(&rel, |p| {
                if p - last >= 0.01 || p >= 1.0 {
                    last = p;
                    let _ = tx.send(Msg::UpdateProgress(p));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(Msg::UpdateDownloaded(res));
            ctx.request_repaint();
        });
    }

    fn handle_messages(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::UpdateChecked(res) => {
                    self.update = match res {
                        Ok(Some(rel)) => UpdateState::Available(rel),
                        Ok(None) => UpdateState::UpToDate,
                        Err(_) if self.update_auto => UpdateState::Idle,
                        Err(e) => UpdateState::Failed(format!("Couldn't check: {e}.")),
                    };
                }
                Msg::UpdateProgress(p) => {
                    if let UpdateState::Downloading(_) = self.update {
                        self.update = UpdateState::Downloading(p);
                    }
                }
                Msg::UpdateDownloaded(res) => {
                    self.update = match res.and_then(|path| crate::update::install(&path)) {
                        Ok(()) => UpdateState::Installing,
                        Err(e) => UpdateState::Failed(format!("Couldn't update: {e}.")),
                    };
                }
                Msg::Deleted { model, ok } => {
                    if !ok {
                        self.pulling = Some((model, 0.0, "Failed: Ollama couldn't remove it".into()));
                    }
                    self.last_status = Instant::now() - Duration::from_secs(60);
                }
                Msg::Status { ollama_up, models } => {
                    self.refreshing = false;
                    self.ollama_up = Some(ollama_up);
                    self.models = models;
                }
                Msg::Pull { model, done, status, finished } => {
                    if finished && status == "Paused" {
                        let got = self.pulling.as_ref().map(|p| p.1).unwrap_or(0.0);
                        self.pulling = None;
                        self.pull_ctl = None;
                        self.paused = Some((model, got));
                    } else if finished && status == "Cancelled" {
                        self.pulling = None;
                        self.pull_ctl = None;
                        if self.switch_after_pull.as_deref() == Some(model.as_str()) {
                            self.switch_after_pull = None;
                        }
                    } else if finished {
                        self.pulling = None;
                        self.pull_ctl = None;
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
                Msg::Hf { query, res } => {
                    self.hf_busy = false;
                    if query == self.lib_query.trim() {
                        self.hf = Some(res);
                        self.lib_sel = 0;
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
        self.models.iter().any(|(m, _)| m == name || m.strip_suffix(":latest") == Some(name))
    }

    // ----------------------------------------------------------------- pages

    fn status_text(&self) -> (&'static str, &'static str, Color32) {
        let p = pal();
        match (self.running, self.cfg.enabled) {
            (true, true) => ("On", "Suggestions appear as you type in other apps.", p.ok),
            (true, false) => ("Paused", "Turn it on to see suggestions again.", p.warn),
            (false, _) => ("Not running", "The background part of Ghostwrite isn't running.", p.bad),
        }
    }

    fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = pal();
        if let UpdateState::Available(rel) = &self.update {
            let rel = rel.clone();
            group(ui, |ui| {
                row(
                    ui,
                    "A new version is ready",
                    &format!("Build {}. It installs in a few seconds and keeps your settings.", rel.build),
                    |ui| {
                        if primary(ui, "Update now").clicked() {
                            self.start_update(rel.clone(), ctx);
                            self.page = Page::About;
                            self.page_since = Instant::now();
                            crate::ui_kit::start_page(ctx);
                        }
                    },
                );
            });
            ui.add_space(12.0);
        }
        let (state, line, col) = self.status_text();
        // A calm hero, like Slate's: the logo, where things
        // stand in one line, and the one action that matters.
        let a = ctx.animate_bool_with_time(egui::Id::new("hero-in"), true, 0.4);
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(84.0, 84.0), egui::Sense::hover());
            let size = 76.0 + 4.0 * a;
            crate::ui_kit::logo(ui.painter(), egui::Rect::from_center_size(rect.center(), egui::vec2(size, size)));
            ui.add_space(10.0);
            let title = match state {
                "On" => "Ghostwrite is on.",
                "Paused" => "Ghostwrite is paused.",
                _ => "Ghostwrite isn't running.",
            };
            ui.label(display(title, 32.0));
            ui.add_space(8.0);
            // Status pill with a coloured dot.
            let galley = ui.painter().layout_no_wrap(line.to_string(), egui::FontId::proportional(13.5), pal().muted);
            let (pill, _) = ui.allocate_exact_size(galley.size() + egui::vec2(40.0, 14.0), egui::Sense::hover());
            ui.painter().rect_filled(pill, pill.height() / 2.0, pal().control);
            ui.painter().circle_filled(egui::pos2(pill.left() + 15.0, pill.center().y), 4.0, col);
            ui.painter().galley(egui::pos2(pill.left() + 27.0, pill.center().y - galley.size().y / 2.0), galley, pal().muted);
            ui.add_space(14.0);
            if !self.running {
                if primary(ui, "Start Ghostwrite").clicked() {
                    system::start_background();
                    self.last_status = Instant::now() - Duration::from_secs(60);
                }
            } else if self.cfg.enabled {
                if secondary(ui, "Pause suggestions").clicked() {
                    self.cfg.enabled = false;
                }
            } else if primary(ui, "Turn suggestions on").clicked() {
                self.cfg.enabled = true;
            }
            ui.add_space(6.0);
        });

        section(ui, "Status");
        group(ui, |ui| {
            row_icon(
                ui,
                Icon::Bolt,
                "Ghostwrite",
                if self.running { "Running in the background" } else { "Not running" },
                |ui| {
                    if self.running {
                        badge(ui, "Ready", p.ok);
                    } else {
                        badge(ui, "Stopped", p.bad);
                    }
                },
            );
            divider(ui);
            let ollama_line = match self.ollama_up {
                Some(true) => "Running on this PC",
                Some(false) => "Not answering. Open Ollama from the Start menu, or get it here.",
                None => "Checking…",
            };
            row_icon(ui, Icon::Chip, "Ollama", ollama_line, |ui| match self.ollama_up {
                Some(true) => badge(ui, "Ready", p.ok),
                Some(false) => {
                    if primary(ui, "Get Ollama").clicked() {
                        system::open_url("https://ollama.com/download");
                    }
                }
                None => badge(ui, "Checking", p.muted),
            });
            divider(ui);
            let model = self.cfg.model.clone();
            let has_model = self.ollama_up.map(|up| up && self.model_installed(&model));
            let model_line = match has_model {
                Some(true) => format!("{model} is downloaded"),
                Some(false) => format!("{model} isn't downloaded yet"),
                None => model.clone(),
            };
            row_icon(ui, Icon::Cube, "Model", &model_line, |ui| match has_model {
                Some(true) => badge(ui, "Ready", p.ok),
                Some(false) => {
                    if self.ollama_up == Some(true)
                        && self.pulling.is_none()
                        && primary(ui, "Download").clicked()
                    {
                        self.start_pull(&model, ctx);
                    }
                }
                None => {}
            });
            if self.pulling.is_some() || self.paused.is_some() {
                divider(ui);
                self.pull_progress(ui, ctx);
            }
            if !self.cfg.model.contains("base") && self.ollama_up == Some(true) {
                divider(ui);
                let tip = format!("{} is a chat model, so suggestions can wander off topic. {BEST_MODEL} is made to continue your writing.", self.cfg.model);
                row_icon(ui, Icon::Sparkle, "Better suggestions", &tip, |ui| {
                    if self.model_installed(BEST_MODEL) {
                        if primary(ui, "Use it").clicked() {
                            self.cfg.model = BEST_MODEL.to_string();
                        }
                    } else if self.pulling.is_none() && primary(ui, "Get it").clicked() {
                        self.start_pull(BEST_MODEL, ctx);
                        self.switch_after_pull = Some(BEST_MODEL.to_string());
                    }
                });
            }
        });

        section(ui, "Words completed");
        panel(ui, |ui| {
            ui.columns(2, |cols| {
                // Numbers count up when the window opens.
                let warm = self.opened_at.elapsed().as_secs_f32() > 0.15;
                let today = ctx.animate_value_with_time(egui::Id::new("stat-today"), if warm { self.stats.today as f32 } else { 0.0 }, 0.7);
                let total = ctx.animate_value_with_time(egui::Id::new("stat-total"), if warm { self.stats.total as f32 } else { 0.0 }, 0.9);
                stat(&mut cols[0], &(today.round() as u64).to_string(), "Today");
                stat(&mut cols[1], &(total.round() as u64).to_string(), "All time");
            });
        });

        section(ui, "Try it");
        panel(ui, |ui| self.try_it(ui, ctx));
    }

    fn try_it(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = pal();
        let n = self.cfg.tab_words.clamp(1, 3);
        let tab_says = if n == 1 { "Tab takes the next word".to_string() } else { format!("Tab takes the next {n} words") };
        ui.label(muted(format!("Type a sentence and pause. {tab_says}, Ctrl + Right arrow takes one, and the key above Tab takes it all.")));
        ui.add_space(8.0);

        // Tab and the key above Tab accept, as they do in other apps.
        let mut accept_all = false;
        let mut accept_word = false;
        let mut take = n;
        if self.try_suggestion.is_some() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                    accept_word = true;
                }
                if i.consume_key(egui::Modifiers::CTRL, egui::Key::ArrowRight) {
                    accept_word = true;
                    take = 1;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Backtick) {
                    accept_all = true;
                }
            });
        }
        if let Some(s) = self.try_suggestion.clone() {
            if accept_all || accept_word {
                let (ins, rest) = if accept_all { (s, String::new()) } else { crate::text::next_words(&s, take) };
                self.try_text.push_str(&ins);
                self.try_requested_for = self.try_text.clone();
                self.try_suggestion = if rest.trim().is_empty() { None } else { Some(rest) };
            }
        }

        let edit = egui::TextEdit::multiline(&mut self.try_text)
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(15.0))
            .hint_text("Dear team, I wanted to let you know that");
        let resp = text_field(ui, edit);
        if accept_all || accept_word {
            resp.request_focus();
            // Put the cursor after the words just taken, as typing them would.
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                let end = egui::text::CCursor::new(self.try_text.chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                state.store(ui.ctx(), resp.id);
            }
            ui.ctx().request_repaint();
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
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if self.try_busy {
                ui.label(muted("Thinking…").italics());
            } else if let Some(s) = &self.try_suggestion {
                let tail: String = {
                    let n = self.try_text.chars().count();
                    self.try_text.chars().skip(n.saturating_sub(40)).collect()
                };
                ui.label(RichText::new(format!("…{}", tail.replace('\n', " "))).size(15.0));
                ui.label(RichText::new(s).size(15.0).color(p.faint));
                ui.add_space(10.0);
                keycap(ui, "Tab");
            } else {
                ui.label(small_muted("Suggestions show here."));
            }
        });
    }

    fn stop_pull(&mut self, how: u8) {
        if let Some(c) = &self.pull_ctl {
            c.store(how, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The download in progress or paused, with Pause, Resume and Cancel.
    fn pull_progress(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = pal();
        let mut clear = false;
        let mut resume = None;
        let mut cancel_paused = false;
        if let Some((m, done, status)) = self.pulling.clone() {
            ui.add_space(10.0);
            if status.starts_with("Failed") {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Couldn't download {m}. {status}")).color(p.bad));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary(ui, "OK").clicked() {
                            clear = true;
                        }
                    });
                });
            } else {
                let stopping = self.pull_ctl.as_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed) != 0).unwrap_or(false);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    icon_tile(ui.painter(), r, Icon::Download);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(format!("Downloading {m}"));
                        let what = if stopping { "Stopping…".to_string() } else { format!("{:.0}%", done * 100.0) };
                        ui.label(small_muted(what));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(!stopping, |ui| {
                            if destructive(ui, "Cancel").clicked() {
                                self.stop_pull(2);
                            }
                            if secondary(ui, "Pause").clicked() {
                                self.stop_pull(1);
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                progress(ui, done);
            }
            ui.add_space(10.0);
        } else if let Some((m, done)) = self.paused.clone() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                icon_tile(ui.painter(), r, Icon::Download);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(format!("{m} is paused"));
                    ui.label(small_muted(format!("{:.0}% done. Resume carries on where it stopped.", done * 100.0)));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if destructive(ui, "Cancel").clicked() {
                        cancel_paused = true;
                    }
                    if primary(ui, "Resume").clicked() {
                        resume = Some(m.clone());
                    }
                });
            });
            ui.add_space(8.0);
            progress(ui, done);
            ui.add_space(10.0);
        }
        if clear {
            self.pulling = None;
        }
        if cancel_paused {
            self.paused = None;
        }
        if let Some(m) = resume {
            self.start_pull(&m, ctx);
        }
    }

    /// The list of open apps, read again every few seconds while it's used.
    fn open_apps(&mut self) -> Vec<String> {
        if self.running_apps_at.map(|t| t.elapsed() > Duration::from_secs(5)).unwrap_or(true) {
            self.running_apps = system::running_apps();
            self.running_apps_at = Some(Instant::now());
        }
        self.running_apps.clone()
    }

    fn downloading(&self) -> bool {
        self.pulling.as_ref().map(|p| !p.2.starts_with("Failed")).unwrap_or(false)
    }

    fn you(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "You", "Help suggestions sound like you. Everything here stays on this PC.");

        section(ui, "About you");
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                icon_tile(ui.painter(), r, Icon::Person);
                ui.add(egui::Label::new(muted("A few sentences about who you are and how you write. Every suggestion gets this note.")).wrap());
            });
            ui.add_space(10.0);
            text_field(
                ui,
                egui::TextEdit::multiline(&mut self.cfg.about_you)
                    .hint_text("I'm a designer. I write short, friendly messages and use British spelling.")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(400),
            );
            ui.add_space(6.0);
            ui.label(small_muted(format!("{} of 400 characters. Short notes work best.", self.cfg.about_you.chars().count())));
        });

        section(ui, "Notes for one app");
        panel(ui, |ui| {
            ui.label(muted("Added in that app only, like \"Reply in English\" for WhatsApp or \"Formal, for clients\" for Outlook."));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let apps = self.open_apps();
                let shown = if self.note_app.is_empty() { "Choose an app".to_string() } else { self.note_app.clone() };
                if let Some(i) = dropdown(ui, "note_app", &shown, &apps, 190.0) {
                    self.note_app = apps[i].clone();
                }
                text_field(ui, egui::TextEdit::singleline(&mut self.note_text).hint_text("Reply in English").desired_width(220.0).char_limit(300));
                let app = self.note_app.trim().to_lowercase();
                let ok = !app.is_empty() && !self.note_text.trim().is_empty();
                if ui.add_enabled_ui(ok, |ui| primary(ui, "Add")).inner.clicked() {
                    let app = if app.ends_with(".exe") { app } else { format!("{app}.exe") };
                    self.cfg.app_notes.insert(app, self.note_text.trim().to_string());
                    self.note_text.clear();
                    self.note_app.clear();
                }
            });
        });
        if !self.cfg.app_notes.is_empty() {
            ui.add_space(8.0);
            let mut remove = None;
            group(ui, |ui| {
                let n = self.cfg.app_notes.len();
                for (i, (app, note)) in self.cfg.app_notes.iter().enumerate() {
                    let name = crate::text::friendly_app_name(app);
                    let title = if name.is_empty() { app.clone() } else { name };
                    row_icon(ui, Icon::Note, &title, note, |ui| {
                        if secondary(ui, "Remove").clicked() {
                            remove = Some(app.clone());
                        }
                    });
                    if i + 1 < n {
                        divider(ui);
                    }
                }
            });
            if let Some(a) = remove {
                self.cfg.app_notes.remove(&a);
            }
        }

        section(ui, "Learning");
        group(ui, |ui| {
            let mut on = self.cfg.learning;
            let mut flipped = false;
            row_icon(
                ui,
                Icon::Sparkle,
                "Learn from what you type",
                "Keeps sentences you finish and shows the model a few similar ones, so it picks up your names, phrases and tone. Skips anything that looks like a password, number, email or link.",
                |ui| flipped = switch(ui, &mut on).changed(),
            );
            if flipped {
                self.cfg.learning = on;
                if on {
                    self.kept = crate::memory::count();
                }
            }
            divider(ui);
            let kept = match self.kept {
                0 => "Nothing learned yet".to_string(),
                1 => "1 sentence learned".to_string(),
                n => format!("{n} sentences learned"),
            };
            row_icon(ui, Icon::Lock, &kept, "Encrypted with your Windows account on this PC. Nothing is uploaded.", |ui| {
                if self.confirm_forget {
                    if destructive(ui, "Forget it all").clicked() {
                        crate::memory::forget();
                        system::notify_reload();
                        self.kept = 0;
                        self.confirm_forget = false;
                    }
                    if secondary(ui, "Cancel").clicked() {
                        self.confirm_forget = false;
                    }
                } else if ui.add_enabled_ui(self.kept > 0, |ui| destructive(ui, "Forget…")).inner.clicked() {
                    self.confirm_forget = true;
                }
            });
        });
    }

    fn apps(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        page_header(ui, "Apps", "Ghostwrite works in any app that shares its text with Windows. Password boxes are always skipped.");

        section(ui, "Web-based apps");
        group(ui, |ui| {
            let mut on = self.web_apps;
            let mut flipped = false;
            row_icon(
                ui,
                Icon::Globe,
                "WhatsApp, Teams and other web-based apps",
                "These apps keep their text to themselves unless accessibility is switched on for them. This turns it on for your Windows account. They may use a little more memory.",
                |ui| flipped = switch(ui, &mut on).changed(),
            );
            if flipped {
                system::set_web_apps(on);
                self.web_apps = system::web_apps_enabled();
                self.web_apps_changed = true;
            }
            if self.web_apps_changed {
                divider(ui);
                ui.add_space(10.0);
                ui.add(egui::Label::new(
                    RichText::new("Fully quit those apps, including from the tray, and open them again. Restarting your PC also works.")
                        .color(p.accent),
                ).wrap());
                ui.add_space(10.0);
            }
        });

        section(ui, "Turn off in an app");
        panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let apps = self.open_apps();
                let shown = if self.new_app.is_empty() { "Choose an open app".to_string() } else { self.new_app.clone() };
                if let Some(i) = dropdown(ui, "running", &shown, &apps, 210.0) {
                    self.new_app = apps[i].clone();
                }
                ui.label(muted("or type"));
                text_field(ui, egui::TextEdit::singleline(&mut self.new_app).hint_text("notepad.exe").desired_width(150.0));
                let name = self.new_app.trim().to_lowercase();
                if ui.add_enabled_ui(!name.is_empty(), |ui| primary(ui, "Turn off")).inner.clicked() {
                    let name = if name.ends_with(".exe") { name } else { format!("{name}.exe") };
                    if !self.cfg.excluded_apps.contains(&name) {
                        self.cfg.excluded_apps.push(name);
                    }
                    self.new_app.clear();
                }
            });
        });

        section(ui, "Off in these apps");
        let mut remove = None;
        let shown: Vec<(usize, String)> = self
            .cfg
            .excluded_apps
            .iter()
            .enumerate()
            .filter(|(_, a)| a.as_str() != "ghostwrite.exe")
            .map(|(i, a)| (i, a.clone()))
            .collect();
        group(ui, |ui| {
            if shown.is_empty() {
                row(ui, "None", "Ghostwrite works everywhere it can.", |_| {});
            }
            for (k, (i, a)) in shown.iter().enumerate() {
                let name = crate::text::friendly_app_name(a);
                row_icon(ui, Icon::Window, if name.is_empty() { a } else { &name }, a, |ui| {
                    if secondary(ui, "Turn back on").clicked() {
                        remove = Some(*i);
                    }
                });
                if k + 1 < shown.len() {
                    divider(ui);
                }
            }
        });
        if let Some(i) = remove {
            self.cfg.excluded_apps.remove(i);
        }
    }

    fn model(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = pal();
        page_header(ui, "Model", "Suggestions come from a model running in Ollama on this PC. Nothing you type leaves it.");

        section(ui, "In use");
        group(ui, |ui| {
            let line = match self.ollama_up {
                Some(false) => "Ollama isn't answering, so downloaded models can't be listed.",
                _ if self.models.is_empty() => "No models downloaded yet. Pick one from the library below.",
                _ => "Every suggestion comes from this model.",
            };
            row_icon(ui, Icon::Cube, "Model in use", line, |ui| {
                if self.refreshing {
                    ui.add(egui::Spinner::new().size(18.0).color(p.accent));
                } else if icon_button(ui, Icon::Refresh, "Look for models downloaded since this window opened").clicked() {
                    self.refresh_now(ctx);
                }
                let names: Vec<String> = self.models.iter().map(|(m, _)| m.clone()).collect();
                if let Some(i) = dropdown(ui, "model", &self.cfg.model.clone(), &names, 230.0) {
                    self.cfg.model = names[i].clone();
                }
            });
            let models = self.models.clone();
            for (name, size) in models {
                divider(ui);
                let kind = if name.contains("base") { "Continues your writing" } else { "Chat model" };
                let about = format!("{} · {}", human_size(size), kind);
                let in_use = self.cfg.model == name || self.cfg.model == name.trim_end_matches(":latest");
                row_lead(ui, Lead::Family(Family::of(&name)), &name, &about, |ui| {
                    if in_use {
                        badge(ui, "In use", p.accent);
                    } else if self.confirm_remove.as_deref() == Some(name.as_str()) {
                        if destructive(ui, "Delete").clicked() {
                            self.remove_model(&name, ctx);
                            self.confirm_remove = None;
                        }
                        if secondary(ui, "Keep").clicked() {
                            self.confirm_remove = None;
                        }
                    } else {
                        if icon_button(ui, Icon::Trash, "Delete it from this PC to free space").clicked() {
                            self.confirm_remove = Some(name.clone());
                        }
                        if secondary(ui, "Use").clicked() {
                            self.cfg.model = name.clone();
                        }
                    }
                });
            }
            if self.pulling.is_some() || self.paused.is_some() {
                divider(ui);
                self.pull_progress(ui, ctx);
            }
        });

        section(ui, "Library");
        self.library(ui, ctx);

        section(ui, "How it suggests");
        group(ui, |ui| {
            row_icon(ui, Icon::Clock, "Wait after typing", "How long you pause before a suggestion appears.", |ui| {
                let mut v = self.cfg.debounce_ms as f32;
                if slider(ui, &mut v, 80.0..=800.0, 10.0, &format!("{} ms", self.cfg.debounce_ms)) {
                    self.cfg.debounce_ms = v as u32;
                }
            });
            divider(ui);
            row_icon(ui, Icon::Lines, "Longest suggestion", "", |ui| {
                let mut v = self.cfg.max_words as f32;
                let label = if self.cfg.max_words == 1 { "1 word".to_string() } else { format!("{} words", self.cfg.max_words) };
                if slider(ui, &mut v, 1.0..=15.0, 1.0, &label) {
                    self.cfg.max_words = v as usize;
                }
            });
            divider(ui);
            row_icon(ui, Icon::Dial, "Creativity", "Low keeps suggestions safe and predictable.", |ui| {
                let label = format!("{:.1}", self.cfg.temperature);
                slider(ui, &mut self.cfg.temperature, 0.0..=1.0, 0.1, &label);
            });
            divider(ui);
            row_icon(ui, Icon::Window, "Use the app and window name", "Helps suggestions fit an email, a chat or notes. Stays on this PC.", |ui| {
                switch(ui, &mut self.cfg.app_context);
            });
            divider(ui);
            row_icon(ui, Icon::Globe, "Ollama address", "Where Ollama listens on this PC.", |ui| {
                text_field(ui, egui::TextEdit::singleline(&mut self.cfg.ollama_url).desired_width(200.0));
            });
        });
    }

    /// The model library: Ghostwrite's picks from the Ollama library, or a
    /// search of GGUF models on Hugging Face, in a list you can move through
    /// with the arrow keys.
    fn library(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = pal();
        // Search bar and source switch.
        let mut search_resp = None;
        ui.horizontal(|ui| {
            let seg_w = 248.0;
            let w = ui.available_width() - seg_w - 12.0;
            let hint = if self.lib_source == 0 { "Search Ghostwrite's picks" } else { "Search Hugging Face, like qwen or gemma" };
            let r = search_field(ui, &mut self.lib_query, hint, w);
            if r.changed() {
                self.lib_changed = Some(Instant::now());
                self.lib_sel = 0;
            }
            search_resp = Some(r);
            ui.add_space(4.0);
            if segmented(ui, "lib-source", &mut self.lib_source, &["Picks", "Hugging Face"]) {
                self.lib_sel = 0;
                self.lib_changed = Some(Instant::now() - Duration::from_secs(5));
            }
        });
        ui.add_space(10.0);

        // Hugging Face searches wait for a short pause in typing. With an
        // empty search box the tab shows the models picked for Ghostwrite.
        let q_trim = self.lib_query.trim().to_string();
        if self.lib_source == 1 && !q_trim.is_empty() {
            let due = self.lib_changed.map(|t| t.elapsed() >= Duration::from_millis(400)).unwrap_or(true);
            if self.hf_for.as_deref() != Some(q_trim.as_str()) && due && !self.hf_busy {
                self.hf_busy = true;
                self.hf_for = Some(q_trim.clone());
                self.hf_show_all = false;
                let q = q_trim.clone();
                let tx = self.tx.clone();
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let res = crate::library::search_hf(&q);
                    let _ = tx.send(Msg::Hf { query: q, res });
                    ctx2.request_repaint();
                });
            } else if !due {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        // What to list, with headings that say who each group is for.
        use crate::library::Group;
        let q = q_trim.to_lowercase();
        let mut items: Vec<LibItem> = Vec::new();
        let mut note: Option<String> = None;
        let mut hidden = 0usize;
        if self.lib_source == 0 {
            for pick in crate::library::PICKS.iter() {
                let hay = format!("{} {} {}", pick.name, pick.maker, pick.about).to_lowercase();
                if q.is_empty() || hay.contains(&q) {
                    let mut details = pick.tags.iter().copied().filter(|t| *t != "Recommended").collect::<Vec<_>>();
                    details.push(pick.size);
                    items.push(LibItem {
                        name: pick.name.into(),
                        title: pick.name.into(),
                        sub: format!("{} · {}", pick.maker, pick.about),
                        details: details.join("  ·  "),
                        recommended: pick.tags.contains(&"Recommended"),
                        group: Some(pick.group),
                    });
                }
            }
            // Any Ollama model name typed in the search can be downloaded too.
            let typed = q_trim.as_str();
            let looks_like_name = !typed.is_empty() && !typed.contains(' ');
            if looks_like_name && !crate::library::allowed(typed) {
                note = Some("Meta's Llama models aren't offered in Ghostwrite.".into());
            } else if looks_like_name && !items.iter().any(|i| i.name == typed) {
                items.push(LibItem {
                    name: typed.into(),
                    title: typed.into(),
                    sub: "Download it by this name from the Ollama library.".into(),
                    details: String::new(),
                    recommended: false,
                    group: None,
                });
            }
            if items.is_empty() && note.is_none() {
                note = Some("No picks match. Try Hugging Face for thousands more.".into());
            }
        } else if q.is_empty() {
            for p in crate::library::HF_PICKS.iter() {
                let (author, short) = p.id.split_once('/').unwrap_or(("", p.id));
                items.push(LibItem {
                    name: format!("hf.co/{}", p.id),
                    title: short.trim_end_matches("-GGUF").trim_end_matches("-gguf").to_string(),
                    sub: format!("{author} · {}", p.about),
                    details: p.size.into(),
                    recommended: false,
                    group: Some(p.group),
                });
            }
        } else {
            match &self.hf {
                _ if self.hf_busy => note = Some("Searching Hugging Face…".into()),
                None => note = Some("Searching Hugging Face…".into()),
                Some(Err(e)) => note = Some(format!("Couldn't search: {e}.")),
                Some(Ok(list)) => {
                    for m in list {
                        let fit = crate::library::fit(&m.id);
                        if fit.unsuitable && !self.hf_show_all {
                            hidden += 1;
                            continue;
                        }
                        let (author, short) = m.id.split_once('/').unwrap_or(("", m.id.as_str()));
                        items.push(LibItem {
                            name: m.ollama_name(),
                            title: short.trim_end_matches("-GGUF").trim_end_matches("-gguf").to_string(),
                            sub: format!("{author} · {} downloads", crate::library::short_count(m.downloads)),
                            details: fit.note.clone(),
                            recommended: false,
                            group: None,
                        });
                    }
                    if items.is_empty() && hidden == 0 {
                        note = Some("Nothing found. Try a shorter name, like qwen or gemma.".into());
                    } else if items.is_empty() {
                        note = Some("Everything found is too big for live suggestions or isn't a writing model.".into());
                    }
                }
            }
        }

        // Grouped models are listed group by group; the rest keep their order.
        items.sort_by_key(|i| i.group.map(|g| g as u8).unwrap_or(9));

        // Arrow keys move through the list while the search box has focus;
        // Enter downloads or switches to the selected model.
        let mut enter = false;
        if search_resp.map(|r| r.has_focus()).unwrap_or(false) && !items.is_empty() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    self.lib_sel = (self.lib_sel + 1).min(items.len() - 1);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    self.lib_sel = self.lib_sel.saturating_sub(1);
                }
                if i.key_pressed(egui::Key::Enter) {
                    enter = true;
                }
            });
        }
        self.lib_sel = self.lib_sel.min(items.len().saturating_sub(1));

        let can_pull = !self.downloading() && self.ollama_up == Some(true);
        let mut pull: Option<String> = None;
        let mut use_model: Option<String> = None;
        let mut show_all = false;
        group(ui, |ui| {
            if let Some(n) = &note {
                row(ui, n, "", |_| {});
            }
            let mut last_group: Option<Group> = None;
            for (k, it) in items.iter().enumerate() {
                if it.group.is_some() && it.group != last_group {
                    if let Some(g) = it.group {
                        list_heading(ui, g.title());
                    }
                    last_group = it.group;
                } else if k > 0 {
                    divider(ui);
                }
                let name = &it.name;
                let installed = self.model_installed(name);
                let in_use = self.cfg.model == *name;
                let this_pulling = self.pulling.as_ref().map(|x| &x.0 == name && !x.2.starts_with("Failed")).unwrap_or(false);
                let top = ui.cursor().top();
                let left = ui.cursor().left();
                let w = ui.available_width();
                let slot = ui.painter().add(egui::Shape::Noop);
                let selected = k == self.lib_sel;
                row_lead(ui, Lead::Family(Family::of(name)), &it.title, &it.sub, |ui| {
                    // The action shows only on the row you're on, as in Raycast;
                    // the other rows stay quiet.
                    if in_use {
                        badge(ui, "In use", p.accent);
                    } else if installed {
                        if selected && text_button(ui, "Use").clicked() {
                            use_model = Some(name.clone());
                        } else if !selected {
                            badge(ui, "Downloaded", p.ok);
                        }
                    } else if this_pulling {
                        let d = self.pulling.as_ref().map(|x| x.1).unwrap_or(0.0);
                        accessory(ui, &format!("{:.0}%", d * 100.0), p.accent);
                    } else if selected {
                        if can_pull {
                            if text_button(ui, "Download").clicked() {
                                pull = Some(name.clone());
                            }
                        } else if self.ollama_up != Some(true) {
                            accessory(ui, "Open Ollama to download", p.muted);
                        }
                    }
                    if !it.details.is_empty() {
                        accessory(ui, &it.details, p.muted);
                    }
                    if it.recommended {
                        accessory(ui, "Recommended", p.accent);
                    }
                });
                let rect = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(left + w, ui.cursor().top()));
                let resp = ui.interact(rect, ui.id().with(("lib-row", k)), egui::Sense::hover());
                if resp.hovered() {
                    self.lib_sel = k;
                }
                if selected {
                    // A neutral highlight, as in Raycast, instead of a blue block.
                    let tint = if dark() { Color32::from_white_alpha(3) } else { Color32::from_black_alpha(5) };
                    ui.painter().set(slot, egui::Shape::rect_filled(rect.expand2(egui::vec2(10.0, -2.0)), 10.0, tint));
                }
                if enter && selected {
                    if installed && !in_use {
                        use_model = Some(name.clone());
                    } else if !installed && can_pull {
                        pull = Some(name.clone());
                    }
                }
            }
            if hidden > 0 {
                divider(ui);
                let what = if hidden == 1 { "1 more result is".to_string() } else { format!("{hidden} more results are") };
                row(ui, &format!("{what} hidden"), "Too big to suggest as you type, or not made for writing.", |ui| {
                    if text_button(ui, "Show them").clicked() {
                        show_all = true;
                    }
                });
            }
        });
        if show_all {
            self.hf_show_all = true;
        }
        if self.lib_source == 1 && q.is_empty() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(small_muted("Picked for Ghostwrite: small writing models that answer fast. Search to see everything else."));
            });
        }
        if !items.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(small_muted("Move"));
                keycap(ui, "↑");
                keycap(ui, "↓");
                ui.add_space(10.0);
                ui.label(small_muted("Download or use"));
                keycap(ui, "Enter");
            });
        }
        if let Some(m) = use_model {
            self.cfg.model = m;
        }
        if let Some(m) = pull {
            self.start_pull(&m, ctx);
            self.switch_after_pull = Some(m);
        }
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Shortcuts", "Pick the keys you like. The take and hide keys only work while grey text is showing; otherwise your keys behave as usual.");
        let n = self.cfg.tab_words.clamp(1, 3);
        let tab_what = match n {
            1 => "Take the next word",
            2 => "Take the next 2 words",
            _ => "Take the next 3 words",
        };
        // (setting value, label shown) for each choice.
        const WORD: &[(&str, &str)] = &[("tab", "Tab"), ("right", "Right arrow"), ("backtick", "` (above Tab)")];
        const ALL: &[(&str, &str)] = &[("backtick", "` (above Tab)"), ("shift_tab", "Shift + Tab"), ("end", "End")];
        const NOW: &[(&str, &str)] = &[("ctrl_backtick", "Ctrl + `"), ("ctrl_space", "Ctrl + Space"), ("alt_slash", "Alt + /")];
        const REWRITE: &[(&str, &str)] = &[("ctrl_shift_space", "Ctrl + Shift + Space"), ("alt_shift_r", "Alt + Shift + R"), ("off", "Off")];
        fn picker(ui: &mut egui::Ui, id: &str, value: &mut String, choices: &[(&str, &str)]) {
            let current = choices.iter().find(|(v, _)| v == value).map(|(_, l)| *l).unwrap_or(choices[0].1);
            let items: Vec<String> = choices.iter().map(|(_, l)| l.to_string()).collect();
            if let Some(i) = dropdown(ui, id, current, &items, 190.0) {
                *value = choices[i].0.to_string();
            }
        }
        group(ui, |ui| {
            row(ui, tab_what, "", |ui| picker(ui, "key-word", &mut self.cfg.key_take_word, WORD));
            divider(ui);
            row(ui, "Take the whole suggestion", "", |ui| picker(ui, "key-all", &mut self.cfg.key_take_all, ALL));
            divider(ui);
            row(ui, "Suggest now, without waiting", "In an empty chat box, this drafts the start of a reply.", |ui| {
                picker(ui, "key-now", &mut self.cfg.key_suggest_now, NOW)
            });
            divider(ui);
            row(ui, "Rewrite", "Select text, or stop at the end of a sentence, and press this. Take the new version with your take key.", |ui| {
                picker(ui, "key-rewrite", &mut self.cfg.key_rewrite, REWRITE)
            });
            divider(ui);
            let fixed: [(&str, &[&str]); 3] = [
                ("Take one word at a time", &["Ctrl", "\u{2192}"]),
                ("Hide the suggestion", &["Esc"]),
                ("Hide by clicking", &["Click"]),
            ];
            for (k, (what, keys)) in fixed.iter().enumerate() {
                row(ui, what, "", |ui| {
                    for key in keys.iter().rev() {
                        keycap(ui, key);
                    }
                });
                if k + 1 < fixed.len() {
                    divider(ui);
                }
            }
        });
        // One key can't do two jobs.
        if self.cfg.key_take_word == self.cfg.key_take_all {
            self.cfg.key_take_all = if self.cfg.key_take_word == "backtick" { "shift_tab".into() } else { "backtick".into() };
        }
        ui.add_space(8.0);
        ui.label(small_muted("` is the key above Tab, left of 1. Presses of your take key right after you take words stay in Ghostwrite for a moment, so pressing it quickly never jumps to another box or app. For a normal Tab while grey text shows, press Esc first."));

        section(ui, "Typing");
        group(ui, |ui| {
            switch_row_icon(
                ui,
                Icon::Bolt,
                "Next suggestion right away",
                "After you take a whole suggestion, the next one appears without waiting for a pause.",
                &mut self.cfg.chain,
            );
            divider(ui);
            switch_row_icon(
                ui,
                Icon::Note,
                "Reply starters",
                "Press Suggest now in an empty chat box and Ghostwrite drafts an opening line from the messages on screen.",
                &mut self.cfg.reply_starter,
            );
            divider(ui);
            switch_row_icon(
                ui,
                Icon::Moon,
                "Go quiet where I keep skipping",
                "After 25 skipped suggestions in a row in one app, Ghostwrite stops there until you turn it back on from the tray.",
                &mut self.cfg.quiet_when_ignored,
            );
            divider(ui);
            switch_row_icon(
                ui,
                Icon::Sparkle,
                "Emoji shortcuts",
                "Type :fire: or :thumbsup: and a space, and it becomes the emoji. Backspace straight after puts the text back.",
                &mut self.cfg.emoji,
            );
        });

        section(ui, "Tab");
        group(ui, |ui| {
            let mut pick = n - 1;
            row_icon(ui, Icon::Keyboard, "Words per Tab", "How many words each Tab press takes. Ctrl + Right arrow always takes one.", |ui| {
                if segmented(ui, "tab-words", &mut pick, &["1", "2", "3"]) {
                    self.cfg.tab_words = pick + 1;
                }
            });
        });

        section(ui, "Look");
        group(ui, |ui| {
            switch_row_icon(ui, Icon::Keyboard, "Show the take key", "A small key after each suggestion, as a reminder of how to take it.", &mut self.cfg.key_hint);
        });
    }

    /// The newest lines of the log, newest at the bottom, read again every two seconds.
    fn log_viewer(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        if self.log_read_at.is_none_or(|t| t.elapsed().as_secs_f32() > 2.0) {
            self.log_text = config::recent_log(300).replace("\r\n", "\n");
            self.log_read_at = Some(Instant::now());
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
        divider(ui);
        ui.add_space(8.0);
        let text = if self.log_text.trim().is_empty() { "Nothing logged yet." } else { self.log_text.as_str() };
        egui::ScrollArea::vertical()
            .id_salt("log-viewer")
            .max_height(260.0)
            .stick_to_bottom(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).monospace().size(11.5).color(p.text))
                        .wrap()
                        .selectable(true),
                );
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(small_muted("Shows the newest 300 lines. Copy takes the newest 600."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary(ui, "Clear").clicked() {
                    config::clear_log();
                    self.log_read_at = None;
                }
                if secondary(ui, "Open the whole file").clicked() {
                    system::open_in_notepad(&config::log_path());
                }
            });
        });
        ui.add_space(8.0);
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "General", "");
        group(ui, |ui| {
            let mut pick = match self.cfg.appearance.as_str() {
                "light" => 1,
                "dark" => 2,
                _ => 0,
            };
            row_icon(ui, Icon::Moon, "Appearance", "Follow Windows, or always light or dark.", |ui| {
                if segmented(ui, "appearance", &mut pick, &["System", "Light", "Dark"]) {
                    self.cfg.appearance = ["system", "light", "dark"][pick].to_string();
                    crate::ui_kit::set_appearance(ui.ctx(), &self.cfg.appearance);
                }
            });
            divider(ui);
            let mut auto = self.autostart;
            let mut flipped = false;
            row_icon(ui, Icon::Power, "Start with Windows", "Open Ghostwrite in the background when you sign in.", |ui| flipped = switch(ui, &mut auto).changed());
            if flipped {
                system::set_autostart(auto);
                self.autostart = system::autostart_enabled();
            }
            divider(ui);
            row_icon(
                ui,
                Icon::Check,
                "Fix typos as you type",
                "When you finish a word with a space, full stop or comma, a clear typo is corrected. Press Backspace straight after to put your word back.",
                |ui| {
                    switch(ui, &mut self.cfg.autocorrect);
                },
            );
            divider(ui);
            row_icon(ui, Icon::Globe, "Spelling", "Used for typo fixes and suggestions. British English turns color into colour.", |ui| {
                const SPELL: &[(&str, &str)] = &[("system", "Windows language"), ("en-GB", "British English"), ("en-US", "American English")];
                let current = SPELL.iter().find(|(v, _)| *v == self.cfg.spelling).map(|(_, l)| *l).unwrap_or(SPELL[0].1);
                let items: Vec<String> = SPELL.iter().map(|(_, l)| l.to_string()).collect();
                if let Some(i) = dropdown(ui, "spelling", current, &items, 190.0) {
                    self.cfg.spelling = SPELL[i].0.to_string();
                }
            });
            divider(ui);
            if nav_row(ui, Icon::Info, "Welcome tour", "The short introduction from your first day.").clicked() {
                self.welcome = Some(0);
                self.welcome_since = Instant::now();
                self.welcome_dir = 1.0;
            }
        });

        section(ui, "Updates");
        let ctx = ui.ctx().clone();
        group(ui, |ui| {
            let title = format!("Ghostwrite {}", system::version());
            let (line, done) = match &self.update {
                UpdateState::Idle => ("Updates download and install from here, and keep your settings.".to_string(), None),
                UpdateState::Checking => ("Checking for a new version…".to_string(), None),
                UpdateState::UpToDate => ("You have the latest version.".to_string(), None),
                UpdateState::Available(r) => (format!("Build {} is ready to install.", r.build), None),
                UpdateState::Downloading(d) => (format!("Downloading… {:.0}%", d * 100.0), Some(*d)),
                UpdateState::Installing => ("Installing. Ghostwrite will reopen in a moment.".to_string(), None),
                UpdateState::Failed(e) => (e.clone(), None),
            };
            let mut check = false;
            let mut install = None;
            row_icon(ui, Icon::Download, &title, &line, |ui| match &self.update {
                UpdateState::Idle | UpdateState::Failed(_) => {
                    if secondary(ui, "Check for updates").clicked() {
                        check = true;
                    }
                }
                UpdateState::UpToDate => {
                    if secondary(ui, "Check again").clicked() {
                        check = true;
                    }
                    badge(ui, "Up to date", pal().ok);
                }
                UpdateState::Available(r) => {
                    if primary(ui, "Update now").clicked() {
                        install = Some(r.clone());
                    }
                }
                UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Installing => {
                    ui.add(egui::Spinner::new().size(18.0).color(pal().accent));
                }
            });
            if let Some(d) = done {
                progress(ui, d);
                ui.add_space(12.0);
            }
            divider(ui);
            switch_row_icon(
                ui,
                Icon::Refresh,
                "Check for updates on its own",
                "Every few hours Ghostwrite looks for a new build and tells you with a Windows notification. Click it to install.",
                &mut self.cfg.auto_update,
            );
            if check {
                self.check_for_update(&ctx, false);
            }
            if let Some(r) = install {
                self.start_update(r, &ctx);
            }
        });

        section(ui, "Help");
        group(ui, |ui| {
            let mut copy = false;
            let mut toggle = false;
            let copied = self.log_copied.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0);
            row_icon(ui, Icon::Lines, "Log", "Says why a suggestion did or didn't appear, with the date and time. It never records what you type.", |ui| {
                if secondary(ui, if self.log_open { "Hide" } else { "Show" }).clicked() {
                    toggle = true;
                }
                if secondary(ui, if copied { "Copied" } else { "Copy" }).clicked() {
                    copy = true;
                }
            });
            if toggle {
                self.log_open = !self.log_open;
                self.log_read_at = None;
            }
            if copy {
                // The newest 600 lines: enough to see what went wrong, small enough to paste in a chat.
                ui.ctx().copy_text(config::recent_log(600));
                self.log_copied = Some(Instant::now());
            }
            if self.log_open {
                self.log_viewer(ui);
            }
            divider(ui);
            row_icon(ui, Icon::Sliders, "Settings file", "Everything on these pages, as a file you can edit.", |ui| {
                if secondary(ui, "Open").clicked() {
                    system::open_in_notepad(&config::config_path());
                }
            });
        });

        section(ui, "Privacy");
        panel(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(
                "Ghostwrite reads the text box you're typing in, sends it to Ollama on this PC, and shows the reply. There's no account, no cloud and no tracking. Password boxes are skipped.",
            ).size(14.5)).wrap());
        });

        ui.add_space(14.0);
        group(ui, |ui| {
            row(ui, "Uninstall Ghostwrite", "Removes Ghostwrite and its shortcuts. Windows Settings > Apps works too.", |ui| {
                if destructive(ui, "Uninstall…").clicked() {
                    let exe = crate::install::installed_exe();
                    let exe = if exe.exists() { exe } else { std::env::current_exe().unwrap_or(exe) };
                    let _ = std::process::Command::new(exe).arg("--uninstall").spawn();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        ui.add_space(16.0);
    }
}

impl App {
    fn installer(&mut self, ctx: &egui::Context) {
        crate::ui_kit::begin_frame(ctx);
        crate::ui_kit::paint_backdrop(ctx);
        let p = pal();
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::symmetric(32, 26)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    crate::ui_kit::logo_ui(ui, 72.0);
                    ui.add_space(8.0);
                    ui.label(display("Ghostwrite", 28.0));
                    ui.label(muted("AI suggestions as you type, in any app.").size(15.0));
                });
                ui.add_space(18.0);
                let updating = crate::install::is_installed();
                match &self.install_state {
                    InstallState::Ready | InstallState::Failed(_) => {
                        group(ui, |ui| {
                            switch_row_icon(ui, Icon::Home, "Desktop icon", "Add Ghostwrite to your desktop.", &mut self.want_desktop_icon);
                            divider(ui);
                            switch_row_icon(ui, Icon::Power, "Start with Windows", "Run quietly in the tray when you sign in.", &mut self.want_autostart);
                        });
                        ui.add_space(10.0);
                        let note = if updating {
                            format!("This updates Ghostwrite to {}. Your settings stay.", system::version())
                        } else {
                            "Suggestions come from Ollama on this PC. Ghostwrite helps you set it up if it's missing.".to_string()
                        };
                        ui.add(egui::Label::new(small_muted(note).size(13.0)).wrap());
                        if let InstallState::Failed(e) = &self.install_state {
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(RichText::new(format!("Couldn't install: {e}")).color(p.bad)).wrap());
                        }
                        ui.add_space(14.0);
                        let label = if updating { "Update Ghostwrite" } else { "Install Ghostwrite" };
                        if primary_wide(ui, label).clicked() {
                            ctx.set_cursor_icon(egui::CursorIcon::Wait);
                            self.install_state = match crate::install::install(self.want_desktop_icon, self.want_autostart) {
                                Ok(()) => InstallState::Done,
                                Err(e) => InstallState::Failed(e),
                            };
                        }
                    }
                    InstallState::Done => {
                        panel(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                                ui.painter().circle_filled(rect.center(), 22.0, p.ok);
                                let c = rect.center();
                                ui.painter().add(egui::Shape::line(
                                    vec![c + egui::vec2(-9.0, 0.0), c + egui::vec2(-3.0, 7.0), c + egui::vec2(10.0, -7.0)],
                                    egui::Stroke::new(3.0_f32, Color32::WHITE),
                                ));
                                ui.add_space(8.0);
                                ui.label(strong(if updating { "Ghostwrite is up to date" } else { "Ghostwrite is ready" }, 17.0));
                                ui.label(muted("Find it on your desktop, in the Start menu, or in the tray near the clock."));
                            });
                        });
                        ui.add_space(14.0);
                        if primary_wide(ui, "Open Ghostwrite").clicked() {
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
        app.welcome = None;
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
    // Every step of the welcome walkthrough.
    for step in 0..WELCOME_STEPS {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, Mode::Settings);
        app.welcome = Some(step);
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(860.0, 600.0))),
                ..Default::default()
            };
            let out = ctx.run(input, |c| app.draw(c));
            if out.shapes.is_empty() {
                return Err(format!("welcome step {step} drew nothing"));
            }
        }
    }
    Ok(())
}

impl App {
    fn draw(&mut self, ctx: &egui::Context) {
        if self.mode == Mode::Installer {
            self.installer(ctx);
            return;
        }
        crate::ui_kit::begin_frame(ctx);
        crate::ui_kit::paint_backdrop(ctx);
        let p = pal();
        self.handle_messages();
        self.refresh_status(ctx);
        if !self.update_started {
            self.update_started = true;
            self.check_for_update(ctx, true);
        }
        ctx.request_repaint_after(Duration::from_secs(3));

        if let Some(step) = self.welcome {
            self.welcome(ctx, step);
            let typing = ctx.memory(|m| m.focused().is_some());
            if !ctx.input(|i| i.pointer.any_down()) && !typing {
                self.save_if_changed();
            }
            return;
        }

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(220.0)
            .frame(egui::Frame::default().fill(p.sidebar).stroke(egui::Stroke::new(0.8_f32, p.hairline)).inner_margin(egui::Margin { left: 12, right: 12, top: 16, bottom: 12 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    crate::ui_kit::logo_ui(ui, 30.0);
                    ui.label(strong("Ghostwrite", 17.0));
                });
                ui.add_space(18.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                let pages = [Page::Home, Page::You, Page::Apps, Page::Model, Page::Shortcuts, Page::About];
                let idx = pages.iter().position(|x| *x == self.page).unwrap_or(0) as f32;
                // The highlight slides to the chosen page.
                let top = ui.cursor().top();
                let y = ctx.animate_value_with_time(egui::Id::new("nav-highlight"), top + idx * 36.0, 0.18);
                let hl = egui::Rect::from_min_size(egui::pos2(ui.cursor().left(), y), egui::vec2(ui.available_width(), 34.0));
                ui.painter().rect_filled(hl, 8.0, crate::ui_kit::selection_fill());
                for (pg, icon, label) in [
                    (Page::Home, Icon::Home, "Home"),
                    (Page::You, Icon::Person, "You"),
                    (Page::Apps, Icon::Grid, "Apps"),
                    (Page::Model, Icon::Sparkle, "Model"),
                    (Page::Shortcuts, Icon::Keyboard, "Shortcuts"),
                    (Page::About, Icon::Sliders, "General"),
                ] {
                    if nav_item(ui, icon, label, self.page == pg).clicked() && self.page != pg {
                        self.page = pg;
                        self.page_since = Instant::now();
                        crate::ui_kit::start_page(ctx);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(small_muted(format!("Version {}", system::version())));
                    });
                });
            });

        // A slim bar along the bottom, as in Raycast: where things stand on the
        // left, the keys that matter on the right.
        egui::TopBottomPanel::bottom("footer")
            .exact_height(40.0)
            .frame(egui::Frame::default().fill(p.sidebar).stroke(egui::Stroke::new(0.8_f32, p.hairline)).inner_margin(egui::Margin::symmetric(18, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (state, _, col) = self.status_text();
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, col);
                    ui.label(RichText::new(state).size(13.0).color(p.text));
                    ui.label(small_muted(format!("·  {}", self.cfg.model)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Raycast's way: the action's name, then its key.
                        ui.spacing_mut().item_spacing.x = 6.0;
                        keycap(ui, "`");
                        ui.label(small_muted("Take it all"));
                        ui.add_space(12.0);
                        keycap(ui, "Tab");
                        ui.label(small_muted("Take a word"));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::TRANSPARENT).inner_margin(egui::Margin { left: 28, right: 12, top: 18, bottom: 0 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // A comfortable reading width, centred in a wide window,
                    // with room for the scroll bar.
                    let avail = ui.available_width() - 16.0;
                    let w = avail.min(880.0);
                    let pad = ((avail - w) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                    ui.set_width(w);
                    // A new page fades in and settles up into place.
                    let t = (self.page_since.elapsed().as_secs_f32() / 0.22).min(1.0);
                    let ease = 1.0 - (1.0 - t).powi(3);
                    if t < 1.0 {
                        ctx.request_repaint();
                    }
                    ui.add_space(8.0 + 10.0 * (1.0 - ease));
                    match self.page {
                        Page::Home => self.home(ui, ctx),
                        Page::You => self.you(ui),
                        Page::Apps => self.apps(ui),
                        Page::Model => self.model(ui, ctx),
                        Page::Shortcuts => self.shortcuts(ui),
                        Page::About => self.about(ui),
                    }
                    ui.add_space(24.0);
                    });
                    });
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

/// "398 MB", "4.6 GB".
fn human_size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else {
        format!("{:.0} MB", mb)
    }
}

/// One model in the library list.
struct LibItem {
    /// The name Ollama downloads it by.
    name: String,
    title: String,
    sub: String,
    /// Quiet details on the right, like "Fast  ·  398 MB".
    details: String,
    recommended: bool,
    /// The heading it's listed under, if any.
    group: Option<crate::library::Group>,
}

// ------------------------------------------------------------------ welcome --

/// How many steps the welcome walkthrough has.
const WELCOME_STEPS: usize = 5;

impl App {
    /// The first-run walkthrough: what Ghostwrite does, how to take a
    /// suggestion, getting the model, a few choices, and a first try.
    fn welcome(&mut self, ctx: &egui::Context, step: usize) {
        let p = pal();
        let mut go: Option<usize> = None;
        let mut finish = false;
        let ready = self.ollama_up == Some(true) && self.model_installed(&self.cfg.model.clone());

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::symmetric(32, 22)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // Skip, top right, on every step but the last.
                if step + 1 < WELCOME_STEPS {
                    let skip = egui::Rect::from_min_size(egui::pos2(full.right() - 70.0, full.top()), egui::vec2(70.0, 28.0));
                    let r = ui.put(skip, egui::Label::new(RichText::new("Skip").color(p.muted).size(14.0)).sense(egui::Sense::click()));
                    if r.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        finish = true;
                    }
                }

                // The step's content, in a centred column, gliding in from the side.
                let t = (self.welcome_since.elapsed().as_secs_f32() / 0.32).min(1.0);
                if t < 1.0 {
                    ctx.request_repaint();
                }
                let ease = 1.0 - (1.0 - t).powi(3);
                let col_w = full.width().min(520.0);
                let footer_h = 92.0;
                let body = egui::Rect::from_min_max(
                    egui::pos2(full.center().x - col_w / 2.0 + 28.0 * (1.0 - ease) * self.welcome_dir, full.top() + 30.0),
                    egui::pos2(full.center().x + col_w / 2.0 + 28.0 * (1.0 - ease) * self.welcome_dir, full.bottom() - footer_h),
                );
                let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Center)));
                body_ui.multiply_opacity(ease);
                egui::ScrollArea::vertical().id_salt(("welcome", step)).auto_shrink([false, false]).show(&mut body_ui, |ui| {
                    ui.set_width(col_w);
                    ui.vertical_centered(|ui| match step {
                        0 => self.welcome_hello(ui),
                        1 => self.welcome_how(ui),
                        2 => self.welcome_model(ui, ctx, ready),
                        3 => self.welcome_yours(ui),
                        _ => self.welcome_try(ui, ctx, ready),
                    });
                });

                // Footer: dots for the steps, Back and the main button.
                let foot = egui::Rect::from_min_max(egui::pos2(full.center().x - col_w / 2.0, full.bottom() - footer_h + 20.0), egui::pos2(full.center().x + col_w / 2.0, full.bottom()));
                let mut foot_ui = ui.new_child(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::top_down(egui::Align::Center)));
                welcome_dots(&mut foot_ui, step);
                foot_ui.add_space(16.0);
                foot_ui.horizontal(|ui| {
                    if step > 0 {
                        if secondary(ui, "Back").clicked() {
                            go = Some(step - 1);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = match step {
                            0 => "Get started",
                            2 if !ready => "Set up later",
                            s if s + 1 == WELCOME_STEPS => "Start writing",
                            _ => "Continue",
                        };
                        if primary(ui, label).clicked() {
                            if step + 1 >= WELCOME_STEPS {
                                finish = true;
                            } else {
                                go = Some(step + 1);
                            }
                        }
                    });
                });
            });

        if let Some(next) = go {
            self.welcome_dir = if next > step { 1.0 } else { -1.0 };
            self.welcome = Some(next);
            self.welcome_since = Instant::now();
        }
        if finish {
            self.welcome = None;
            self.cfg.onboarded = true;
            self.page = Page::Home;
            self.page_since = Instant::now();
            crate::ui_kit::start_page(ctx);
        }
    }

    fn welcome_hello(&mut self, ui: &mut egui::Ui) {
        ui.add_space(36.0);
        // The ghost floats gently.
        let time = ui.ctx().input(|i| i.time) as f32;
        ui.ctx().request_repaint();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(112.0, 112.0), egui::Sense::hover());
        let lift = (time * 1.6).sin() * 3.0;
        crate::ui_kit::logo(ui.painter(), egui::Rect::from_center_size(rect.center() + egui::vec2(0.0, lift), egui::vec2(96.0, 96.0)));
        ui.add_space(22.0);
        ui.label(display("Welcome to Ghostwrite", 32.0));
        ui.add_space(10.0);
        ui.add(egui::Label::new(muted("As you type, Ghostwrite suggests how your sentence might go, in grey, right where you're writing. It works in almost any app.").size(16.0)).wrap());
        ui.add_space(22.0);
        group(ui, |ui| {
            row_icon(ui, Icon::Lock, "Private by design", "The AI runs on this PC. What you type is never sent anywhere.", |_| {});
            divider(ui);
            row_icon(ui, Icon::Keyboard, "Yours to steer", "Take a suggestion with one key, or keep typing to ignore it.", |_| {});
        });
    }

    fn welcome_how(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        ui.label(display("How it works", 30.0));
        ui.add_space(8.0);
        ui.add(egui::Label::new(muted("Pause for a moment and a suggestion appears. Take it, or carry on typing.").size(15.5)).wrap());
        ui.add_space(20.0);
        welcome_demo(ui);
        ui.add_space(20.0);
        group(ui, |ui| {
            let rows: [(&str, &[&str]); 3] = [
                ("Take the next word", &["Tab"]),
                ("Take the whole suggestion", &["`"]),
                ("Hide it", &["Esc"]),
            ];
            for (k, (what, keys)) in rows.iter().enumerate() {
                row(ui, what, "", |ui| {
                    for key in keys.iter().rev() {
                        keycap(ui, key);
                    }
                });
                if k + 1 < rows.len() {
                    divider(ui);
                }
            }
        });
        ui.add_space(8.0);
        ui.label(small_muted("` is the key above Tab, left of 1."));
    }

    fn welcome_model(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, ready: bool) {
        let p = pal();
        ui.add_space(20.0);
        ui.label(display("Set up the AI", 30.0));
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                muted("Ghostwrite uses Ollama, a free app that runs AI models on your own PC, and a small model made for continuing sentences.").size(15.5),
            )
            .wrap(),
        );
        ui.add_space(20.0);
        let model = self.cfg.model.clone();
        let pulling = self.pulling.as_ref().map(|(m, _, _)| m == &model).unwrap_or(false);
        group(ui, |ui| {
            // Step one: Ollama.
            let (ollama_sub, ollama_ok) = match self.ollama_up {
                None => ("Checking…", false),
                Some(true) => ("Running on this PC.", true),
                Some(false) => ("Not found. Install it, open it, then check again.", false),
            };
            row_icon(ui, Icon::Chip, "Ollama", ollama_sub, |ui| {
                if ollama_ok {
                    welcome_check(ui);
                } else if self.ollama_up == Some(false) {
                    if secondary(ui, "Check again").clicked() {
                        self.refresh_now(ctx);
                    }
                    if primary(ui, "Get Ollama").clicked() {
                        system::open_url("https://ollama.com/download");
                    }
                }
            });
            divider(ui);
            // Step two: the model.
            let have = self.model_installed(&model);
            let sub = if have {
                format!("{model} is ready.")
            } else if model == BEST_MODEL {
                format!("{model}, about 400 MB. Small and fast.")
            } else {
                format!("{model} isn't downloaded yet.")
            };
            row_icon(ui, Icon::Cube, "The writing model", &sub, |ui| {
                if have {
                    welcome_check(ui);
                } else if !pulling {
                    ui.add_enabled_ui(self.ollama_up == Some(true) && self.pulling.is_none(), |ui| {
                        if primary(ui, "Download").clicked() {
                            self.start_pull(&model, ctx);
                        }
                    });
                }
            });
        });
        if pulling || self.paused.as_ref().map(|(m, _)| m == &model).unwrap_or(false) {
            self.pull_progress(ui, ctx);
        }
        ui.add_space(12.0);
        if ready {
            ui.label(RichText::new("All set. Suggestions are ready to go.").color(p.ok));
        } else {
            ui.add(egui::Label::new(small_muted("You can also do this later from the Model page.")).wrap());
        }
    }

    fn welcome_yours(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        ui.label(display("Make it yours", 30.0));
        ui.add_space(8.0);
        ui.add(egui::Label::new(muted("A few choices. You can change any of them later.").size(15.5)).wrap());
        ui.add_space(20.0);
        group(ui, |ui| {
            switch_row_icon(ui, Icon::Check, "Fix typos as I type", "A clear typo is corrected when you finish the word. Backspace puts it back.", &mut self.cfg.autocorrect);
            divider(ui);
            switch_row_icon(ui, Icon::Sparkle, "Learn how I write", "Learns from sentences you finish, kept encrypted on this PC.", &mut self.cfg.learning);
        });
        ui.add_space(16.0);
        panel(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.label(strong("About you", 15.0));
            ui.add_space(2.0);
            ui.add(egui::Label::new(small_muted("Optional. A sentence or two that every suggestion takes into account.")).wrap());
            ui.add_space(8.0);
            text_field(
                ui,
                egui::TextEdit::multiline(&mut self.cfg.about_you)
                    .hint_text("I'm a designer. I write short, friendly messages and use British spelling.")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .char_limit(400),
            );
        }));
    }

    fn welcome_try(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, ready: bool) {
        ui.add_space(20.0);
        ui.label(display("Give it a try", 30.0));
        ui.add_space(8.0);
        if ready {
            ui.add(egui::Label::new(muted("Start a sentence below and pause. This works the same way in your other apps.").size(15.5)).wrap());
            ui.add_space(18.0);
            panel(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| self.try_it(ui, ctx)));
        } else {
            ui.add(egui::Label::new(muted("Once Ollama and the model are ready, suggestions start on their own. You can finish setting up now or later from the Model page.").size(15.5)).wrap());
            ui.add_space(14.0);
            if secondary(ui, "Set up the AI").clicked() {
                self.welcome = Some(2);
                self.welcome_since = Instant::now();
                self.welcome_dir = -1.0;
            }
        }
        ui.add_space(18.0);
        group(ui, |ui| {
            row_icon(ui, Icon::Info, "Find Ghostwrite later", "It runs quietly in the tray near the clock. Open it from there or the Start menu.", |_| {});
        });
    }
}

/// One dot per step; the current one stretches into a pill.
fn welcome_dots(ui: &mut egui::Ui, step: usize) {
    let p = pal();
    let gap = 8.0;
    let widths: Vec<f32> = (0..WELCOME_STEPS)
        .map(|i| 7.0 + 15.0 * ui.ctx().animate_bool_with_time(egui::Id::new(("welcome-dot", i)), i == step, 0.25))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * (WELCOME_STEPS as f32 - 1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, 7.0), egui::Sense::hover());
    let mut x = rect.left();
    for (i, w) in widths.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w, 7.0));
        let col = if i == step { p.accent } else { p.faint.gamma_multiply(0.45) };
        ui.painter().rect_filled(r, 3.5, col);
        x += w + gap;
    }
}

/// A small green tick.
fn welcome_check(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
    let c = rect.center();
    ui.painter().circle_filled(c, 11.0, pal().ok);
    ui.painter().add(egui::Shape::line(
        vec![c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.5, 4.0), c + egui::vec2(5.5, -4.0)],
        egui::Stroke::new(2.2_f32, Color32::WHITE),
    ));
}

/// A looping demo of a suggestion: text is typed, grey text appears, and Tab
/// takes it a word at a time.
fn welcome_demo(ui: &mut egui::Ui) {
    let p = pal();
    let typed = "Thanks for sending the plans over. I'll";
    let words = [" have", " a look", " tonight."];
    let time = ui.ctx().input(|i| i.time) as f32;
    ui.ctx().request_repaint();
    let t = time % 7.0;
    // 0 to 2.2 s: typing. 2.2 s: the suggestion fades in. 3.2, 3.9 and 4.6 s: Tab.
    let shown_chars = ((t / 2.2).min(1.0) * typed.chars().count() as f32) as usize;
    let mut solid: String = typed.chars().take(shown_chars).collect();
    let taken = [3.2, 3.9, 4.6].iter().filter(|&&k| t >= k).count();
    for w in words.iter().take(taken) {
        solid.push_str(w);
    }
    let ghost: String = if t >= 2.2 { words[taken.min(words.len())..].concat() } else { String::new() };
    let ghost_alpha = ((t - 2.2) / 0.35).clamp(0.0, 1.0);
    let caption = if t < 2.2 {
        "You type as usual…"
    } else if t < 3.2 {
        "…pause, and a suggestion appears in grey."
    } else if t < 5.0 {
        "Tab takes it one word at a time."
    } else {
        "Done, without typing the rest."
    };
    let pressing = [3.2_f32, 3.9, 4.6].iter().any(|k| t >= *k && t < *k + 0.25);

    panel(ui, |ui| {
        let font = egui::FontId::proportional(17.0);
        let mut job = egui::text::LayoutJob::default();
        job.append(&solid, 0.0, egui::TextFormat { font_id: font.clone(), color: p.text, ..Default::default() });
        job.append(&ghost, 0.0, egui::TextFormat { font_id: font.clone(), color: p.faint.gamma_multiply(ghost_alpha), ..Default::default() });
        job.wrap.max_width = ui.available_width();
        let galley = ui.fonts(|f| f.layout_job(job));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), galley.size().y.max(48.0)), egui::Sense::hover());
        let origin = rect.left_top() + egui::vec2(0.0, (rect.height() - galley.size().y) / 2.0);
        // Blinking caret after the typed text.
        let cursor = galley.pos_from_ccursor(egui::text::CCursor::new(solid.chars().count()));
        if (time * 2.0).fract() < 0.6 {
            let x = origin.x + cursor.min.x;
            ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x, origin.y + cursor.min.y + 2.0), egui::vec2(1.6, cursor.height() - 4.0)), 0.0, p.accent);
        }
        ui.painter().galley(origin, galley, p.text);
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let cap = ui.painter().layout_no_wrap(caption.to_string(), egui::FontId::proportional(13.5), p.muted);
        let key_w = 46.0;
        ui.add_space(((w - cap.size().x - key_w - 10.0) / 2.0).max(0.0));
        // A Tab key that lights up when the demo presses it.
        let (k, _) = ui.allocate_exact_size(egui::vec2(key_w, 24.0), egui::Sense::hover());
        let lit = ui.ctx().animate_bool_with_time(egui::Id::new("demo-tab"), pressing, 0.1);
        ui.painter().rect_filled(k.shrink(lit), 6.0, lerp_color(p.control, p.accent, lit));
        ui.painter().rect_stroke(k.shrink(lit), 6.0, egui::Stroke::new(1.0_f32, p.hairline), egui::StrokeKind::Inside);
        let kt = ui.painter().layout_no_wrap("Tab".into(), egui::FontId::proportional(12.5), lerp_color(p.text, Color32::WHITE, lit));
        ui.painter().galley(k.center() - kt.size() / 2.0, kt, p.text);
        ui.add_space(10.0);
        ui.label(RichText::new(caption).color(p.muted).size(13.5));
    });
}
