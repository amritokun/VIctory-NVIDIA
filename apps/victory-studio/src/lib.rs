//! VIctory Studio: the games run through the layer, their profiles, what a running game does
//! (frame rate, frame times, the card), the switches the layer follows while it runs, the runs
//! recorded so far and the layer's log.


mod model;
mod probe;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText, Stroke};
use model::{Config, Game, Kind, Profile, SWITCHES, Summary};

/// What Studio was started with.
static ARGS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

const ACCENT: Color32 = Color32::from_rgb(255, 92, 138);
const GOOD: Color32 = Color32::from_rgb(90, 200, 140);
const WARN: Color32 = Color32::from_rgb(240, 180, 70);
const BAD: Color32 = Color32::from_rgb(235, 90, 90);
const PANEL: Color32 = Color32::from_rgb(24, 26, 32);
const CARD: Color32 = Color32::from_rgb(33, 36, 44);
const DIM: Color32 = Color32::from_rgb(140, 146, 160);

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Library,
    Live,
    Sessions,
    Logs,
}

/// A game's package and its pictures as textures.
#[derive(Clone)]
struct Art {
    package: model::Package,
    logo: Option<egui::TextureHandle>,
    splash: Option<egui::TextureHandle>,
}

/// A preload of a game's shaders under way: what it printed last, and how it ended.
#[derive(Default)]
struct PrepState {
    lines: Vec<String>,
    /// Whether it ended, and well.
    done: Option<bool>,
}

struct Prep {
    game: usize,
    marker: String,
    began: std::time::Instant,
    /// Minutes it took, once it is done.
    took: Option<f32>,
    state: Arc<Mutex<PrepState>>,
    child: Arc<Mutex<Option<std::process::Child>>>,
    /// The game is started when it is done.
    then_play: bool,
}

struct Studio {
    prep: Option<Prep>,
    /// Play preloads the shaders first where they are not preloaded yet.
    preload_first: bool,
    art: std::collections::HashMap<String, Art>,
    /// The details of a game just added are shown open.
    details: bool,
    config: Config,
    saved: Config,
    page: Page,
    live: Arc<Mutex<probe::Live>>,
    /// The live file's lines: what differs from the defaults.
    set: BTreeMap<String, String>,
    sessions: Vec<(std::path::PathBuf, Summary)>,
    shown: Option<(usize, Vec<f32>)>,
    log: Vec<String>,
    log_filter: String,
    log_problems: bool,
    log_read: std::time::Instant,
    /// The game and profile the run in progress was started with.
    started: Option<(String, String)>,
    notice: String,
}

impl Studio {
    fn new(cc: &eframe::CreationContext<'_>) -> Studio {
        style(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let live = probe::start(model::trace_file(), move || ctx.request_repaint());
        let config = Config::load();
        let set = BTreeMap::new();
        let _ = std::fs::write(model::live_file(), model::live_text(&set));
        let mut studio = Studio {
            prep: None,
            preload_first: true,
            art: std::collections::HashMap::new(),
            details: false,
            saved: config.clone(),
            config,
            page: Page::Library,
            live,
            set,
            sessions: Vec::new(),
            shown: None,
            log: Vec::new(),
            log_filter: String::new(),
            log_problems: false,
            log_read: std::time::Instant::now() - std::time::Duration::from_secs(60),
            started: None,
            notice: String::new(),
        };
        studio.read_sessions();
        // For starting it from a script: `--page live|sessions|logs`, `--set VICTORY_NAME=value`
        // (a live switch), `--play` (the chosen game and profile at once).
        let args: Vec<String> = ARGS.get().cloned().unwrap_or_default();
        let mut play = false;
        let mut i = 0;
        while i < args.len() {
            match (args[i].as_str(), args.get(i + 1)) {
                ("--page", Some(page)) => {
                    studio.page = match page.as_str() {
                        "live" => Page::Live,
                        "sessions" => Page::Sessions,
                        "logs" => Page::Logs,
                        _ => Page::Library,
                    };
                    i += 1;
                }
                ("--set", Some(pair)) => {
                    if let Some((name, value)) = pair.split_once('=') {
                        studio.set.insert(name.to_owned(), value.to_owned());
                    }
                    i += 1;
                }
                ("--play", _) => play = true,
                ("--preload", _) => {
                    let at = studio.config.game;
                    studio.prepare(at, false);
                }
                _ => {}
            }
            i += 1;
        }
        studio.write_live();
        if play {
            studio.play();
        }
        studio
    }

    fn read_sessions(&mut self) {
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(model::dir().join("sessions")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "json")
                    && let Some(summary) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Summary>(&t).ok())
                {
                    found.push((path.with_extension("csv"), summary));
                }
            }
        }
        found.sort_by(|a, b| b.1.when.cmp(&a.1.when));
        self.sessions = found;
    }

    /// The run that just ended is kept: its trace and what it came to.
    fn keep_session(&mut self) {
        let mut frames = model::intervals(&model::trace_file());
        if frames.len() < 300 {
            // No trace of the presents (a layer without `VICTORY_PRESENT_TRACE`): the frame
            // rate the window told each second, as that many frames of the second's mean.
            let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            frames = live.history.iter().filter(|s| s.fps >= 1.0).flat_map(|s| std::iter::repeat_n(1000.0 / s.fps, s.fps as usize)).collect();
        }
        if frames.len() < 300 {
            return;
        }
        let mut summary = model::summarise(&frames);
        let (game, profile) = self.started.take().unwrap_or_else(|| ("(started outside Studio)".into(), String::new()));
        let stamp = stamp();
        (summary.game, summary.profile, summary.when) = (game, profile, stamp.clone());
        let base = model::dir().join("sessions").join(stamp.replace([':', ' '], "-"));
        let _ = std::fs::copy(model::trace_file(), base.with_extension("csv"));
        if let Ok(text) = serde_json::to_string_pretty(&summary) {
            let _ = std::fs::write(base.with_extension("json"), text);
        }
        self.read_sessions();
        self.notice = format!("Session kept: {:.1} fps over {:.1} minutes.", summary.fps, summary.minutes);
    }

    fn play(&mut self) {
        let Some(game) = self.config.games.get(self.config.game).cloned() else { return };
        let Some(profile) = game.profiles.get(game.selected).cloned() else { return };
        let _ = std::fs::remove_file(model::trace_file());
        let _ = std::fs::remove_file(model::log_file());
        let _ = std::fs::write(model::live_file(), model::live_text(&self.set));
        let mut command = if game.launcher.trim().is_empty() {
            let mut c = std::process::Command::new(Self::runner(&game));
            c.args(["run", game.exe.trim(), "--console", game.console.trim(), "--execute"]);
            c
        } else {
            let mut c = std::process::Command::new("cmd.exe");
            c.arg("/c").arg(game.launcher.trim());
            c.args(profile.args.split_whitespace());
            c
        };
        command
            .env("VICTORY_HOT_AB", model::live_file())
            .env("VICTORY_PRESENT_TRACE", model::trace_file())
            .env("VICTORY_LOG_FILE", model::log_file())
            .envs(profile.env.iter());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // (A console of its own, minimised by the launcher or not: the layer's lines go to the log file too.)
            command.creation_flags(0x0000_0010);
        }
        match command.spawn() {
            Ok(_) => {
                self.started = Some((game.name.clone(), profile.name.clone()));
                self.notice = format!("Starting {} ({}).", game.name, profile.name);
                self.page = Page::Live;
            }
            Err(e) => self.notice = format!("Could not start {}: {e}", game.name),
        }
    }

    fn write_live(&mut self) {
        if std::fs::write(model::live_file(), model::live_text(&self.set)).is_err() {
            self.notice = "The live file could not be written.".into();
        }
    }
}

fn stamp() -> String {
    // (No clock crate: the time since 1970, as a date and time in UTC.)
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (mut y, mut d) = (1970u64, days);
    loop {
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let len = if leap { 366 } else { 365 };
        if d < len {
            break;
        }
        d -= len;
        y += 1;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0;
    while d >= months[m] {
        d -= months[m];
        m += 1;
    }
    format!("{y:04}-{:02}-{:02} {:02}:{:02}:{:02}", m + 1, d + 1, rest / 3600, rest % 3600 / 60, rest % 60)
}

fn style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(16, 17, 21);
    visuals.selection.bg_fill = ACCENT.linear_multiply(0.55);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(44, 48, 58));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(44, 48, 58);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 44, 54);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 58, 70);
    visuals.widgets.active.weak_bg_fill = ACCENT.linear_multiply(0.6);
    visuals.hyperlink_color = ACCENT;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    for (text, size) in [(egui::TextStyle::Body, 15.0), (egui::TextStyle::Button, 15.0), (egui::TextStyle::Heading, 24.0), (egui::TextStyle::Small, 12.5), (egui::TextStyle::Monospace, 13.5)] {
        if let Some(font) = style.text_styles.get_mut(&text) {
            font.size = size;
        }
    }
    });
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().fill(CARD).corner_radius(10.0).inner_margin(14.0).show(ui, add).inner
}

fn stat(ui: &mut egui::Ui, width: f32, label: &str, value: &str, colour: Color32) {
    card(ui, |ui| {
        ui.set_width(width);
        ui.vertical(|ui| {
            ui.label(RichText::new(label).color(DIM).small());
            ui.label(RichText::new(value).color(colour).size(26.0).strong());
        });
    });
}

/// The figures as cards of one width, in as many rows as the page's width asks for. (A row
/// that wraps by itself does not wrap cards: one too long widened the whole page past the
/// window, and everything under it was cut at the window's edge.)
fn stats(ui: &mut egui::Ui, all: &[(&str, String, Color32)]) {
    const LEAST: f32 = 150.0;
    const MARGIN: f32 = 14.0;
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width();
    let columns = (((room + gap) / (LEAST + gap)).floor() as usize).clamp(1, all.len().max(1));
    let outer = ((room - gap * (columns as f32 - 1.0)) / columns as f32).floor();
    for row in all.chunks(columns) {
        ui.horizontal(|ui| {
            for (label, value, colour) in row {
                stat(ui, outer - 2.0 * MARGIN, label, value, *colour);
            }
        });
    }
}

/// Frame intervals as a line, with marks at 16.7, 33.3 and 100 ms.
fn graph(ui: &mut egui::Ui, frames: &[f32], height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, Color32::from_rgb(16, 17, 21));
    let top = 120.0f32;
    let y_of = |ms: f32| rect.bottom() - (ms.min(top) / top) * rect.height();
    for (ms, text) in [(16.7, "60 fps"), (33.3, "30 fps"), (100.0, "10 fps")] {
        let y = y_of(ms);
        painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], Stroke::new(1.0, Color32::from_rgb(48, 52, 62)));
        painter.text(egui::pos2(rect.left() + 6.0, y - 2.0), egui::Align2::LEFT_BOTTOM, text, egui::FontId::proportional(11.0), DIM);
    }
    if frames.len() < 2 {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "no frames yet", egui::FontId::proportional(14.0), DIM);
        return;
    }
    // (One point a pixel: the longest frame of each stretch, so that no drop is hidden.)
    let columns = rect.width().max(2.0) as usize;
    let per = (frames.len() as f32 / columns as f32).max(1.0);
    let mut points = Vec::with_capacity(columns);
    let mut i = 0.0f32;
    while (i as usize) < frames.len() {
        let end = ((i + per) as usize).min(frames.len()).max(i as usize + 1);
        let worst = frames[i as usize..end].iter().copied().fold(0.0f32, f32::max);
        let x = rect.left() + (i / frames.len() as f32) * rect.width();
        points.push((egui::pos2(x, y_of(worst)), worst));
        i += per;
    }
    for pair in points.windows(2) {
        let colour = if pair[1].1 > 100.0 { BAD } else if pair[1].1 > 50.0 { WARN } else { ACCENT };
        painter.line_segment([pair[0].0, pair[1].0], Stroke::new(1.5, colour));
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (now, ended) = {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            (live.now.clone(), std::mem::take(&mut live.ended))
        };
        if ended {
            self.keep_session();
        }
        if self.config != self.saved {
            self.config.save();
            self.saved = self.config.clone();
        }

        egui::Panel::left("nav").exact_size(190.0).resizable(false).show(root, |ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("VIctory").size(26.0).strong().color(ACCENT));
            ui.label(RichText::new("Studio").size(15.0).color(DIM));
            ui.add_space(18.0);
            for (page, text) in [(Page::Library, "Library"), (Page::Live, "Live"), (Page::Sessions, "Sessions"), (Page::Logs, "Logs")] {
                let chosen = self.page == page;
                let label = RichText::new(text).size(16.0).color(if chosen { Color32::WHITE } else { DIM });
                if ui.add_sized([166.0, 36.0], egui::Button::new(label).selected(chosen)).clicked() {
                    self.page = page;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(12.0);
                if now.running {
                    ui.label(RichText::new(format!("{:.0} fps", now.fps)).size(22.0).strong().color(if now.fps >= 55.0 { GOOD } else if now.fps >= 30.0 { WARN } else { BAD }));
                    ui.label(RichText::new("game running").color(GOOD).small());
                } else {
                    ui.label(RichText::new("no game running").color(DIM).small());
                }
            });
        });

        egui::Panel::bottom("notice").show_separator_line(false).show(root, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.notice).color(DIM).small());
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(PANEL).inner_margin(22.0)).show(root, |ui| match self.page {
            Page::Library => self.library(ui, now.running),
            Page::Live => self.live_page(ui, &now),
            Page::Sessions => self.sessions_page(ui),
            Page::Logs => self.logs_page(ui),
        });
    }
}

impl Studio {
    /// The package's pictures for the game at `exe`, read once.
    fn art(&mut self, ctx: &egui::Context, exe: &str) -> Art {
        if let Some(art) = self.art.get(exe) {
            return art.clone();
        }
        let package = model::package(exe);
        let load = |path: &Option<std::path::PathBuf>, name: &str| -> Option<egui::TextureHandle> {
            let picture = image::open(path.as_ref()?).ok()?.to_rgba8();
            let size = [picture.width() as usize, picture.height() as usize];
            Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw()), egui::TextureOptions::LINEAR))
        };
        let art = Art { logo: load(&package.logo, &format!("logo:{exe}")), splash: load(&package.splash, &format!("splash:{exe}")), package };
        self.art.insert(exe.to_owned(), art.clone());
        art
    }

    fn library(&mut self, ui: &mut egui::Ui, running: bool) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.heading("Library");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("+ Add game").clicked() {
                    self.config.games.push(Game {
                        name: "New game".into(),
                        exe: String::new(),
                        console: "series-x".into(),
                        launcher: String::new(),
                        runner: String::new(),
                        profiles: vec![Profile { name: "Default".into(), note: String::new(), args: String::new(), env: BTreeMap::new() }],
                        selected: 0,
                        prepared: String::new(),
                    });
                    self.config.game = self.config.games.len() - 1;
                    self.details = true;
                }
            });
        });
        ui.add_space(6.0);
        if self.config.games.is_empty() {
            card(ui, |ui| ui.label("No games yet. Add one with its executable; Studio reads its name and artwork from the package and starts it through VIctory."));
            return;
        }
        let at = self.config.game.min(self.config.games.len() - 1);
        let mut play = false;
        let mut prepare = false;
        let mut remove = false;
        let ready = Self::prepared(&self.config.games[at]);
        let mut preload_first = self.preload_first;
        self.prep_ui(ui);
        egui::ScrollArea::vertical().show(ui, |ui| {
            // The shelf: a cover a game.
            ui.horizontal_wrapped(|ui| {
                for i in 0..self.config.games.len() {
                    let (name, exe) = (self.config.games[i].name.clone(), self.config.games[i].exe.clone());
                    let art = self.art(&ctx, &exe);
                    let chosen = at == i;
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(150.0, 196.0), egui::Sense::click());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 12.0, CARD);
                    let cover = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(138.0, 138.0));
                    match &art.logo {
                        Some(texture) => {
                            egui::Image::new(texture).corner_radius(8.0).paint_at(ui, cover);
                        }
                        None => {
                            // No picture: the game's initials on its own colour.
                            let hue = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
                            let colour = egui::ecolor::Hsva::new((hue % 360) as f32 / 360.0, 0.55, 0.55, 1.0);
                            painter.rect_filled(cover, 8.0, colour);
                            let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect();
                            painter.text(cover.center(), egui::Align2::CENTER_CENTER, initials, egui::FontId::proportional(44.0), Color32::WHITE);
                        }
                    }
                    painter.text(
                        egui::pos2(rect.center().x, rect.bottom() - 26.0),
                        egui::Align2::CENTER_CENTER,
                        if name.chars().count() > 18 { format!("{}…", name.chars().take(17).collect::<String>()) } else { name.clone() },
                        egui::FontId::proportional(13.5),
                        if chosen { Color32::WHITE } else { DIM },
                    );
                    if chosen || response.hovered() {
                        painter.rect_stroke(rect, 12.0, Stroke::new(if chosen { 2.0 } else { 1.0 }, ACCENT), egui::StrokeKind::Inside);
                    }
                    if response.clicked() {
                        self.config.game = i;
                    }
                }
            });
            ui.add_space(10.0);

            // The chosen game: its splash, its name and the button.
            let exe = self.config.games[at].exe.clone();
            let art = self.art(&ctx, &exe);
            let width = ui.available_width();
            let height = (width * 0.30).clamp(200.0, 340.0);
            let (hero, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
            let painter = ui.painter_at(hero);
            painter.rect_filled(hero, 14.0, CARD);
            if let Some(texture) = &art.splash {
                // (Cut to the banner's shape: the middle band of the picture.)
                let size = texture.size_vec2();
                let band = (size.x * hero.height() / hero.width()).min(size.y);
                let top = (size.y - band) * 0.38 / size.y;
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + band / size.y));
                egui::Image::new(texture).uv(uv).corner_radius(14.0).paint_at(ui, hero);
                // Darker towards the bottom, for the words on it.
                let shade = |a: u8| Color32::from_black_alpha(a);
                let mut mesh = egui::Mesh::default();
                let low = egui::Rect::from_min_max(egui::pos2(hero.left(), hero.top() + hero.height() * 0.35), hero.max);
                mesh.colored_vertex(low.left_top(), shade(0));
                mesh.colored_vertex(low.right_top(), shade(0));
                mesh.colored_vertex(low.right_bottom(), shade(215));
                mesh.colored_vertex(low.left_bottom(), shade(215));
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(egui::Shape::mesh(mesh));
            }
            let game = &mut self.config.games[at];
            painter.text(hero.left_bottom() + egui::vec2(24.0, -52.0), egui::Align2::LEFT_BOTTOM, &game.name, egui::FontId::proportional(34.0), Color32::WHITE);
            let profile = game.profiles.get(game.selected).map(|p| p.name.clone()).unwrap_or_default();
            let under = [art.package.publisher.as_str(), game.console.as_str(), profile.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ·  ");
            painter.text(hero.left_bottom() + egui::vec2(26.0, -24.0), egui::Align2::LEFT_BOTTOM, under, egui::FontId::proportional(15.0), Color32::from_rgb(214, 218, 228));
            let button = egui::Rect::from_min_size(hero.right_bottom() - egui::vec2(194.0, 78.0), egui::vec2(170.0, 54.0));
            let text = RichText::new(if running { "RUNNING" } else { "PLAY" }).size(21.0).strong().color(Color32::WHITE);
            if ui.put(button, egui::Button::new(text).fill(if running { Color32::from_rgb(70, 74, 86) } else { ACCENT }).corner_radius(10.0)).clicked() && !running {
                play = true;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ready {
                    ui.label(RichText::new("Shaders preloaded for this build and driver").color(GOOD));
                } else {
                    ui.label(RichText::new("Shaders not preloaded for this build and driver").color(WARN));
                }
                if ui.button(if ready { "Preload again" } else { "Preload now" }).clicked() {
                    prepare = true;
                }
                ui.checkbox(&mut preload_first, "Preload before Play when needed");
            });
            ui.add_space(8.0);

            ui.label(RichText::new("PROFILE").color(DIM).small());
            ui.horizontal_wrapped(|ui| {
                for i in 0..game.profiles.len() {
                    let chosen = game.selected == i;
                    let frame = egui::Frame::new().fill(if chosen { Color32::from_rgb(48, 40, 52) } else { CARD }).corner_radius(10.0).inner_margin(12.0).stroke(Stroke::new(1.0, if chosen { ACCENT } else { CARD }));
                    let clicked = ui
                        .allocate_ui(egui::vec2(286.0, 96.0), |ui| {
                            frame
                                .show(ui, |ui| {
                                    ui.set_width(260.0);
                                    ui.set_height(70.0);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&game.profiles[i].name).size(16.0).strong());
                                        if !game.profiles[i].note.is_empty() {
                                            ui.add(egui::Label::new(RichText::new(&game.profiles[i].note).color(DIM).small()).wrap());
                                        }
                                    });
                                })
                                .response
                                .interact(egui::Sense::click())
                                .clicked()
                        })
                        .inner;
                    if clicked {
                        game.selected = i;
                    }
                }
            });
            ui.add_space(8.0);
            let details = egui::CollapsingHeader::new("Game and profile details").open(self.details.then_some(true)).show(ui, |ui| {
                egui::Grid::new("details").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(&mut game.name).desired_width(420.0));
                    ui.end_row();
                    ui.label("Executable");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut game.exe).hint_text(r"C:\Games\Title\game.exe").desired_width(520.0));
                        if !art.package.name.is_empty() && game.name != art.package.name && ui.button(format!("Use \"{}\"", art.package.name)).clicked() {
                            game.name = art.package.name.clone();
                        }
                    });
                    ui.end_row();
                    ui.label("Console");
                    egui::ComboBox::from_id_salt("console").selected_text(game.console.clone()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut game.console, "series-x".into(), "series-x");
                        ui.selectable_value(&mut game.console, "series-s".into(), "series-s");
                    });
                    ui.end_row();
                    ui.label("Launcher script");
                    ui.add(egui::TextEdit::singleline(&mut game.launcher).hint_text("empty: victory run").desired_width(520.0));
                    ui.end_row();
                    ui.label("Layer executable");
                    ui.add(egui::TextEdit::singleline(&mut game.runner).hint_text("victory.exe").desired_width(520.0));
                    ui.end_row();
                    if let Some(profile) = game.profiles.get_mut(game.selected) {
                        ui.label("Profile name");
                        ui.add(egui::TextEdit::singleline(&mut profile.name).desired_width(320.0));
                        ui.end_row();
                        ui.label("Profile note");
                        ui.add(egui::TextEdit::singleline(&mut profile.note).desired_width(520.0));
                        ui.end_row();
                        ui.label("Launcher arguments");
                        ui.add(egui::TextEdit::singleline(&mut profile.args).desired_width(320.0));
                        ui.end_row();
                        ui.label("Variables");
                        let mut text: String = profile.env.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
                        if ui.add(egui::TextEdit::multiline(&mut text).hint_text("VICTORY_NAME=value, one a line").desired_rows(3).desired_width(520.0)).changed() {
                            profile.env = text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).filter(|(k, _)| !k.is_empty()).collect();
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("+ Profile").clicked() {
                        game.profiles.push(Profile { name: "New profile".into(), note: String::new(), args: String::new(), env: BTreeMap::new() });
                        game.selected = game.profiles.len() - 1;
                    }
                    if game.profiles.len() > 1 && ui.button("Remove profile").clicked() {
                        game.profiles.remove(game.selected);
                        game.selected = 0;
                    }
                    if ui.button(RichText::new("Remove game").color(BAD)).clicked() {
                        remove = true;
                    }
                });
            });
            if details.header_response.clicked() {
                self.details = false;
            }
        });
        if remove {
            self.config.games.remove(at);
            self.config.game = 0;
        }
        self.preload_first = preload_first;
        if prepare {
            self.prepare(at, false);
        }
        if play {
            // Shaders first, where the layer's build or the driver is new to this game.
            if self.prep.as_ref().is_some_and(|p| p.state.lock().unwrap_or_else(|e| e.into_inner()).done.is_none()) {
                self.notice = "A preload is under way.".into();
            } else if self.preload_first && !Self::prepared(&self.config.games[at]) {
                self.prepare(at, true);
            } else {
                self.prep = None;
                self.play();
            }
        }
    }

    fn live_page(&mut self, ui: &mut egui::Ui, now: &probe::Sample) {
        let (frames, history) = {
            let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            (live.frames.clone(), live.history.clone())
        };
        ui.horizontal(|ui| {
            ui.heading("Live");
            ui.label(RichText::new(if now.running { now.title.as_str() } else { "waiting for a game" }).color(DIM));
        });
        ui.add_space(4.0);
        let recent = &frames[frames.len().saturating_sub(2000)..];
        let summary = model::summarise(recent);
        let fps = if now.running { now.fps } else { 0.0 };
        stats(
            ui,
            &[
                ("FRAME RATE", format!("{fps:.0}"), if fps >= 55.0 { GOOD } else if fps >= 30.0 { WARN } else { BAD }),
                ("1% LOW", if recent.is_empty() { "-".into() } else { format!("{:.0}", summary.low1) }, Color32::WHITE),
                ("FRAME", if now.running { format!("{:.1} ms", now.ms) } else { "-".into() }, Color32::WHITE),
                ("DROPS >100 ms", format!("{}", summary.over_100), if summary.over_100 == 0 { GOOD } else { BAD }),
                ("DRAWS", format!("{}", now.draws), Color32::WHITE),
                ("CARD", format!("{:.0}%", now.card), Color32::WHITE),
                ("VIDEO MEMORY", format!("{:.1} GB", now.vram_gb), if now.vram_gb > 30.0 { BAD } else { Color32::WHITE }),
                ("POWER", format!("{:.0} W", now.watts), Color32::WHITE),
            ],
        );
        ui.add_space(6.0);
        ui.label(RichText::new(if recent.is_empty() { "FRAME TIMES (a layer that writes VICTORY_PRESENT_TRACE draws every frame here)" } else { "FRAME TIMES, LAST 2,000 FRAMES" }).color(DIM).small());
        graph(ui, recent, 150.0);
        if !history.is_empty() {
            let per_second: Vec<f32> = history.iter().map(|s| if s.fps > 0.0 { 1000.0 / s.fps } else { 0.0 }).collect();
            ui.label(RichText::new("WHOLE RUN, ONE POINT A SECOND").color(DIM).small());
            graph(ui, &per_second, 70.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("LIVE SWITCHES").color(DIM).small());
            ui.label(RichText::new("reach the running game within a second").color(DIM).small());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.set.is_empty(), egui::Button::new("Reset all to defaults")).clicked() {
                    self.set.clear();
                    self.write_live();
                }
            });
        });
        let mut changed = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut group = "";
            for switch in SWITCHES {
                if switch.group != group {
                    group = switch.group;
                    ui.add_space(6.0);
                    ui.label(RichText::new(group).size(16.0).strong());
                }
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        match switch.kind {
                            Kind::Toggle { default } => {
                                let mut on = self.set.get(switch.var).map_or(default, |v| v != "0" && (default || v == "1"));
                                if ui.checkbox(&mut on, RichText::new(switch.label).size(15.0)).changed() {
                                    if on == default {
                                        self.set.remove(switch.var);
                                    } else {
                                        self.set.insert(switch.var.into(), if on { "1" } else { "0" }.into());
                                    }
                                    changed = true;
                                }
                            }
                            Kind::Choice(choices) => {
                                ui.label(RichText::new(switch.label).size(15.0));
                                let current = self.set.get(switch.var).cloned().unwrap_or_else(|| choices[0].0.to_owned());
                                for (value, text) in choices {
                                    if ui.selectable_label(current == *value, *text).clicked() && current != *value {
                                        if *value == choices[0].0 {
                                            self.set.remove(switch.var);
                                        } else {
                                            self.set.insert(switch.var.into(), (*value).into());
                                        }
                                        changed = true;
                                    }
                                }
                            }
                            Kind::Number { default, min, max, step, unit } => {
                                ui.label(RichText::new(switch.label).size(15.0));
                                let mut value = self.set.get(switch.var).and_then(|v| v.parse::<i64>().ok()).unwrap_or(default);
                                if ui.add(egui::DragValue::new(&mut value).range(min..=max).speed(step as f64).suffix(format!(" {unit}"))).changed() {
                                    if value == default {
                                        self.set.remove(switch.var);
                                    } else {
                                        self.set.insert(switch.var.into(), value.to_string());
                                    }
                                    changed = true;
                                }
                                for quick in [default] {
                                    if ui.small_button(format!("{quick}")).clicked() {
                                        if quick == default {
                                            self.set.remove(switch.var);
                                        } else {
                                            self.set.insert(switch.var.into(), quick.to_string());
                                        }
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if self.set.contains_key(switch.var) {
                            ui.label(RichText::new("changed").color(WARN).small());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(switch.var).color(DIM).small().monospace());
                        });
                    });
                    if !switch.help.is_empty() {
                        ui.label(RichText::new(switch.help).color(DIM).small());
                    }
                });
            }
        });
        if changed {
            self.write_live();
        }
    }

    fn sessions_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Sessions");
        ui.label(RichText::new("Every run is kept when the game closes: its frame times and what they came to.").color(DIM));
        ui.add_space(6.0);
        if self.sessions.is_empty() {
            card(ui, |ui| ui.label("No sessions yet. Play a game from the Library and close it."));
            return;
        }
        if let Some((_, frames)) = &self.shown {
            graph(ui, frames, 160.0);
            ui.add_space(6.0);
        }
        let mut show = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, (_, s)) in self.sessions.iter().enumerate() {
                let chosen = self.shown.as_ref().is_some_and(|(at, _)| *at == i);
                let frame = egui::Frame::new().fill(CARD).corner_radius(10.0).inner_margin(12.0).stroke(Stroke::new(1.0, if chosen { ACCENT } else { CARD }));
                let clicked = frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&s.game).size(16.0).strong());
                            ui.label(RichText::new(&s.profile).color(DIM));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(format!("{} UTC  ·  {:.1} min", s.when, s.minutes)).color(DIM).small());
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{:.1} fps", s.fps)).size(20.0).strong().color(if s.fps >= 55.0 { GOOD } else if s.fps >= 30.0 { WARN } else { BAD }));
                            ui.label(format!("1% low {:.0}", s.low1));
                            ui.label(format!("median {:.1} ms", s.median_ms));
                            ui.label(format!("95th {:.1} ms", s.p95_ms));
                            ui.label(RichText::new(format!("over 50 ms: {}", s.over_50)).color(if s.over_50 == 0 { GOOD } else { WARN }));
                            ui.label(RichText::new(format!("over 100 ms: {}", s.over_100)).color(if s.over_100 == 0 { GOOD } else { BAD }));
                            ui.label(RichText::new(format!("over 300 ms: {}", s.over_300)).color(if s.over_300 == 0 { GOOD } else { BAD }));
                        });
                    })
                    .response
                    .interact(egui::Sense::click())
                    .clicked();
                if clicked {
                    show = Some(i);
                }
            }
        });
        if let Some(i) = show {
            self.shown = Some((i, model::intervals(&self.sessions[i].0)));
        }
    }

    fn logs_page(&mut self, ui: &mut egui::Ui) {
        if self.log_read.elapsed() > std::time::Duration::from_secs(2) {
            self.log_read = std::time::Instant::now();
            // (The end of the file: the layer writes megabytes a minute.)
            if let Ok(bytes) = std::fs::read(model::log_file()) {
                let tail = &bytes[bytes.len().saturating_sub(600_000)..];
                self.log = String::from_utf8_lossy(tail).lines().skip(1).map(str::to_owned).collect();
            }
        }
        ui.heading("Logs");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.log_filter).hint_text("filter").desired_width(320.0));
            ui.checkbox(&mut self.log_problems, "warnings and errors only");
            ui.label(RichText::new(model::log_file().display().to_string()).color(DIM).small());
        });
        let filter = self.log_filter.to_lowercase();
        let lines: Vec<&String> = self
            .log
            .iter()
            .filter(|l| (!self.log_problems || l.contains(" WARN ") || l.contains("ERROR")) && (filter.is_empty() || l.to_lowercase().contains(&filter)))
            .collect();
        egui::Frame::new().fill(Color32::from_rgb(16, 17, 21)).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
            egui::ScrollArea::both().stick_to_bottom(true).auto_shrink(false).show_rows(ui, 17.0, lines.len(), |ui, rows| {
                for line in &lines[rows] {
                    let colour = if line.contains("ERROR") { BAD } else if line.contains(" WARN ") { WARN } else { Color32::from_rgb(190, 196, 210) };
                    ui.label(RichText::new(line.as_str()).monospace().color(colour));
                }
            });
        });
    }
}

/// Opens Studio and returns when its window is closed. `args`: `--page`, `--set`, `--play`, `--preload`.
pub fn run(args: Vec<String>) -> Result<(), String> {
    ARGS.set(args).ok();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("VIctory Studio").with_inner_size([1180.0, 820.0]).with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("VIctory Studio", options, Box::new(|cc| Ok(Box::new(Studio::new(cc))))).map_err(|e| e.to_string())
}

impl Studio {
    /// The layer's executable for a game: its own, else the one beside Studio.
    fn runner(game: &Game) -> String {
        if !game.runner.trim().is_empty() {
            return game.runner.trim().to_owned();
        }
        // (Studio inside `victory.exe` runs games with itself.)
        let own = std::env::current_exe().ok();
        match &own {
            Some(exe) if exe.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("victory")) => exe.display().to_string(),
            Some(exe) => exe.parent().map_or("victory.exe".into(), |d| d.join("victory.exe").display().to_string()),
            None => "victory.exe".into(),
        }
    }

    /// Whether the game's shaders are preloaded for the layer's build and the driver as they are.
    fn prepared(game: &Game) -> bool {
        !game.prepared.is_empty() && game.prepared == model::prepared_for(&Self::runner(game))
    }

    /// Starts `victory preload` over the game's folder; what it prints is shown while it runs.
    fn prepare(&mut self, at: usize, then_play: bool) {
        let Some(game) = self.config.games.get(at) else { return };
        let runner = Self::runner(game);
        let Some(folder) = std::path::Path::new(game.exe.trim()).parent().map(|p| p.to_path_buf()) else {
            self.notice = "The game has no executable set.".into();
            return;
        };
        let mut command = std::process::Command::new(&runner);
        command.arg("preload").arg(&folder).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                self.notice = format!("The preload did not start ({runner}): {e}");
                return;
            }
        };
        let state = Arc::new(Mutex::new(PrepState::default()));
        let read = |pipe: Option<Box<dyn std::io::Read + Send>>, state: Arc<Mutex<PrepState>>| {
            let Some(pipe) = pipe else { return };
            let _ = std::thread::Builder::new().name("studio-preload".into()).spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                    // (Without the colours a console would show.)
                    let mut plain = String::new();
                    let mut chars = line.chars();
                    while let Some(c) = chars.next() {
                        if c == 27 as char {
                            for d in chars.by_ref() {
                                if d.is_ascii_alphabetic() {
                                    break;
                                }
                            }
                        } else {
                            plain.push(c);
                        }
                    }
                    let plain = plain.trim().to_owned();
                    // (The steps the preload names; not the layer's own log lines.)
                    if plain.is_empty() || plain.contains(" INFO ") || plain.contains(" WARN ") {
                        continue;
                    }
                    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                    state.lines.push(plain);
                    let extra = state.lines.len().saturating_sub(200);
                    state.lines.drain(..extra);
                }
            });
        };
        read(child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>), state.clone());
        read(child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>), state.clone());
        let child = Arc::new(Mutex::new(Some(child)));
        let (waiting, ended) = (child.clone(), state.clone());
        let _ = std::thread::Builder::new().name("studio-preload-wait".into()).spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let mut held = waiting.lock().unwrap_or_else(|e| e.into_inner());
                match held.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(Some(status))) => {
                        ended.lock().unwrap_or_else(|e| e.into_inner()).done = Some(status.success());
                        *held = None;
                        return;
                    }
                    Some(Ok(None)) => {}
                    // Stopped from the window, or gone.
                    _ => {
                        ended.lock().unwrap_or_else(|e| e.into_inner()).done.get_or_insert(false);
                        return;
                    }
                }
            }
        });
        self.notice = "Preloading shaders.".into();
        self.prep = Some(Prep { game: at, marker: model::prepared_for(&runner), began: std::time::Instant::now(), took: None, state, child, then_play });
    }

    /// The preload's card on the library page; the game is started behind it if that was asked.
    fn prep_ui(&mut self, ui: &mut egui::Ui) {
        let Some(prep) = &self.prep else { return };
        let (lines, done) = {
            let state = prep.state.lock().unwrap_or_else(|e| e.into_inner());
            (state.lines.iter().rev().take(6).rev().cloned().collect::<Vec<_>>(), state.done)
        };
        let minutes = prep.took.unwrap_or_else(|| prep.began.elapsed().as_secs_f32() / 60.0);
        let mut stop = false;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                match done {
                    None => {
                        ui.add(egui::Spinner::new().color(ACCENT));
                        ui.label(RichText::new(format!("Preloading shaders  ·  {minutes:.1} min")).size(17.0).strong());
                    }
                    Some(true) => {
                        ui.label(RichText::new(format!("Shaders preloaded in {minutes:.1} min")).size(17.0).strong().color(GOOD));
                    }
                    Some(false) => {
                        ui.label(RichText::new("The preload stopped; what it did is kept").size(17.0).strong().color(WARN));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if done.is_none() && ui.button("Stop").clicked() {
                        stop = true;
                    }
                });
            });
            ui.label(RichText::new("Every shader of the game is translated and its pipelines are built before it starts, so it does not stop to make them while you play. Needed once for each build of the layer and each graphics driver.").color(DIM).small());
            for line in &lines {
                ui.label(RichText::new(line).monospace().small().color(Color32::from_rgb(190, 196, 210)));
            }
        });
        ui.add_space(8.0);
        if stop && let Some(child) = prep.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = child.kill();
        }
        if let Some(ok) = done {
            let (at, marker, then_play) = (prep.game, prep.marker.clone(), prep.then_play);
            if let Some(prep) = &mut self.prep {
                if prep.took.is_none() {
                    self.notice = if ok { format!("Shaders preloaded in {minutes:.1} min.") } else { "The preload stopped.".into() };
                }
                prep.took.get_or_insert(minutes);
                prep.then_play = false;
            }
            if ok && let Some(game) = self.config.games.get_mut(at) {
                game.prepared = marker;
            }
            if then_play && ok {
                self.config.game = at;
                self.play();
            }
        }
    }
}
