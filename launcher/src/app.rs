//! The window: the first start's setup, then Home, Settings, Updates and Help, and at the
//! bottom what is going on (an install, the game getting ready, a shader preload, the game).

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};

use crate::config::{self, Channel, Config, LastRun, WhenPlaying};
use crate::game::{self, Profile};
use crate::i18n::{Lang, T};
use crate::icons::{self, Icon};
use crate::install::{self, Latest};
use crate::session::{Phase, Session, Status};
use crate::system::Pc;
use crate::task::{State, Task, no_window};
use crate::theme::{
    self, ACCENT, ACCENT_2, DIM, GLASS, LIME, MINT, MUTED, R_INNER, R_PANEL, TEXT, TRACK,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Settings,
    Updates,
    Help,
}

#[derive(Clone)]
enum Lookup {
    Checking,
    Found(Latest),
    Failed(String),
}

type Shared<T> = Arc<Mutex<T>>;

struct Setup {
    step: usize,
    error: Option<&'static str>,
    dlss: bool,
    fsr: bool,
    d3d12: bool,
    extras_guessed: bool,
}

/// A start that ended before the game came up, with what it printed last.
struct Failed {
    code: Option<i32>,
    lines: Vec<String>,
}

pub struct App {
    cfg: Config,
    look: theme::Look,
    screen: Screen,
    pc: Shared<Option<Pc>>,
    latest: [Shared<Lookup>; 2],
    task: Option<Task>,
    details: bool,
    game: Option<Session>,
    failed: Option<Failed>,
    setup: Setup,
    copied_at: Option<f64>,
    cargo_version: Shared<Option<Option<String>>>,
    /// The window was hidden for the game: it comes back when the game ends.
    hidden: bool,
    /// What Settings ask for when the game opens was done for this session.
    applied: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::Stable => 0,
        Channel::Main => 1,
    }
}

fn open(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = Command::new(program).arg(path).spawn();
}

fn channel_name(t: &T, c: Channel) -> &'static str {
    match c {
        Channel::Stable => t.channel_stable,
        Channel::Main => t.channel_main,
    }
}

/// "1 h 05 min", "12 min", "40 s".
fn duration(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{} h {:02} min", s / 3600, s % 3600 / 60)
    } else if s >= 60 {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

/// "2026-11-29" as "29/11/2026".
fn day(iso: &str) -> String {
    let p: Vec<&str> = iso.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        iso.to_owned()
    }
}

/// 25000 as "25.000" / "25,000".
fn thousands(n: u64, lang: Lang) -> String {
    let sep = if lang == Lang::Es { '.' } else { ',' };
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

// ---- drawing helpers ---------------------------------------------------------------------------

fn semi(size: f32) -> FontId {
    FontId::new(size, theme::semibold())
}

fn bold(size: f32) -> FontId {
    FontId::new(size, theme::bold())
}

fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A child `Ui` inside `rect`, with `margin` inside it.
fn inside<R>(ui: &mut Ui, rect: Rect, margin: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect.shrink(margin))
            .layout(Layout::top_down(Align::Min)),
        add,
    )
    .inner
}

/// One line of text at `pos`, cut with "…" at `max_w`. Returns where it went.
fn line_at(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(10.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let rect = Rect::from_min_size(pos, galley.size());
    ui.painter().galley(pos, galley, color);
    rect
}

fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, TEXT)
        .size()
        .x
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(12.5).color(DIM)
}

fn heading(text: &str) -> RichText {
    RichText::new(text).font(bold(24.0)).color(Color32::WHITE)
}

fn section(text: &str) -> RichText {
    RichText::new(text).font(semi(16.0)).color(Color32::WHITE)
}

fn caps(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .font(semi(11.0))
        .color(Color32::from_rgb(0x8E, 0x7C, 0xA8))
        .extra_letter_spacing(1.2)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Pink: the one thing to do.
    Primary,
    /// White with a pink circle: Play.
    Hero,
    /// Dark glass with a light edge.
    Glass,
    /// Text that lights up under the pointer.
    Ghost,
}

/// A button with an optional icon, drawn to match the rest (egui's own buttons are square-ish
/// and take the colour emoji Windows has for symbols).
fn button_in(
    ui: &mut Ui,
    rect: Rect,
    salt: impl egui::AsIdSalt,
    icon: Option<Icon>,
    text: &str,
    kind: Kind,
    enabled: bool,
) -> Response {
    let id = ui.scope_id().with(salt);
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let radius = CornerRadius::same(255);
    let p = ui.painter();
    let (fill, edge, fg) = match kind {
        Kind::Primary => (
            if hover {
                Color32::from_rgb(0xFF, 0x5A, 0x9E)
            } else {
                ACCENT
            },
            Color32::from_white_alpha(60),
            Color32::WHITE,
        ),
        Kind::Hero => (
            if hover {
                Color32::from_rgb(0xFF, 0xF4, 0xF8)
            } else {
                Color32::WHITE
            },
            Color32::TRANSPARENT,
            Color32::from_rgb(0x2A, 0x0C, 0x33),
        ),
        Kind::Glass => (
            Color32::from_rgba_unmultiplied(24, 12, 38, if hover { 200 } else { 160 }),
            Color32::from_white_alpha(if hover { 80 } else { 50 }),
            Color32::WHITE,
        ),
        Kind::Ghost => (
            if hover {
                Color32::from_white_alpha(18)
            } else {
                Color32::TRANSPARENT
            },
            Color32::TRANSPARENT,
            MUTED,
        ),
    };
    let rect = if down { rect.shrink(1.0) } else { rect };
    p.rect_filled(rect, radius, fill);
    if edge != Color32::TRANSPARENT {
        p.rect_stroke(rect, radius, Stroke::new(1.0, edge), StrokeKind::Inside);
    }
    let h = rect.height();
    let size = if kind == Kind::Hero {
        19.0
    } else if h < 34.0 {
        13.5
    } else {
        14.5
    };
    let font = if kind == Kind::Hero {
        bold(size)
    } else {
        semi(size)
    };
    let tw = text_width(ui, text, font.clone());
    let (icon_w, gap) = match (icon, kind) {
        (None, _) => (0.0, 0.0),
        (Some(_), Kind::Hero) => (h - 16.0, 14.0),
        (Some(_), _) => (h * 0.42, 8.0),
    };
    let start = rect.center().x - (icon_w + gap + tw) / 2.0;
    if let Some(icon) = icon {
        if kind == Kind::Hero {
            let c = pos2(rect.left() + 8.0 + icon_w / 2.0, rect.center().y);
            p.circle_filled(c, icon_w / 2.0, ACCENT);
            icons::paint(
                p,
                Rect::from_center_size(c + vec2(1.5, 0.0), vec2(icon_w * 0.5, icon_w * 0.5)),
                icon,
                Color32::WHITE,
            );
        } else {
            icons::paint(
                p,
                Rect::from_center_size(
                    pos2(start + icon_w / 2.0, rect.center().y),
                    vec2(icon_w, icon_w),
                ),
                icon,
                fg,
            );
        }
    }
    let text_x = if kind == Kind::Hero && icon.is_some() {
        rect.left() + 8.0 + icon_w + gap + (rect.width() - 8.0 - icon_w - gap - tw) / 2.0 - 8.0
    } else {
        start + icon_w + gap
    };
    let color = if enabled { fg } else { fg.gamma_multiply(0.45) };
    p.text(
        pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        color,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// The width a button needs.
fn button_width(ui: &Ui, icon: bool, text: &str, h: f32, kind: Kind) -> f32 {
    let font = if kind == Kind::Hero {
        bold(19.0)
    } else if h < 34.0 {
        semi(13.5)
    } else {
        semi(14.5)
    };
    let icon_w = if !icon {
        0.0
    } else if kind == Kind::Hero {
        h - 16.0 + 14.0
    } else {
        h * 0.42 + 8.0
    };
    text_width(ui, text, font) + icon_w + if kind == Kind::Hero { 54.0 } else { h * 0.9 }
}

fn button(
    ui: &mut Ui,
    icon: Option<Icon>,
    text: &str,
    kind: Kind,
    h: f32,
    enabled: bool,
) -> Response {
    let w = button_width(ui, icon.is_some(), text, h, kind);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    button_in(ui, rect, ("button", text), icon, text, kind, enabled)
}

/// An iOS-style switch.
fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();
    let track = Color32::from_rgba_unmultiplied(18, 10, 30, 180).lerp_to_gamma(ACCENT, t);
    p.rect_filled(rect, CornerRadius::same(255), track);
    p.rect_stroke(
        rect,
        CornerRadius::same(255),
        Stroke::new(1.0, Color32::from_white_alpha(40)),
        StrokeKind::Inside,
    );
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    p.circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The segmented control (profiles, language): returns the index picked.
fn segmented(ui: &mut Ui, items: &[&str], selected: Option<usize>, width: f32) -> Option<usize> {
    let h = 40.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(255),
        Color32::from_rgba_unmultiplied(14, 8, 24, 150),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(255),
        Stroke::new(1.0, Color32::from_white_alpha(22)),
        StrokeKind::Inside,
    );
    let w = (rect.width() - 8.0) / items.len() as f32;
    let group = items.join("|");
    let mut picked = None;
    for (i, item) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(rect.left() + 4.0 + w * i as f32, rect.top() + 4.0),
            vec2(w, h - 8.0),
        );
        let resp = ui.interact(
            r,
            ui.scope_id().with(("segment", &group, i)),
            Sense::click(),
        );
        let on = selected == Some(i);
        let p = ui.painter();
        if on {
            p.rect_filled(
                r,
                CornerRadius::same(255),
                Color32::from_rgb(0x5A, 0x3C, 0x86),
            );
            p.rect_stroke(
                r,
                CornerRadius::same(255),
                Stroke::new(1.0, Color32::from_white_alpha(46)),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            p.rect_filled(r, CornerRadius::same(255), Color32::from_white_alpha(10));
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            *item,
            if on { semi(14.0) } else { regular(14.0) },
            if on { Color32::WHITE } else { MUTED },
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            picked = Some(i);
        }
    }
    picked
}

/// A thin bar; `None` is a stripe that moves (how far cannot be told).
fn bar(ui: &Ui, rect: Rect, fraction: Option<f32>, color: Color32) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), TRACK);
    match fraction {
        Some(f) => {
            let mut fill = rect;
            fill.set_width((rect.width() * f.clamp(0.0, 1.0)).max(rect.height()));
            p.rect_filled(fill, CornerRadius::same(4), color);
        }
        None => {
            let time = ui.input(|i| i.time) as f32;
            let len = rect.width() * 0.22;
            let x = rect.left() - len + (time * 0.45).fract() * (rect.width() + len);
            let s = Rect::from_min_max(
                pos2(x.max(rect.left()), rect.top()),
                pos2((x + len).min(rect.right()), rect.bottom()),
            );
            if s.width() > 0.0 {
                p.rect_filled(s, CornerRadius::same(4), color);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }
    }
}

/// The rounded square with an icon at the left of a card.
fn badge(ui: &Ui, rect: Rect, icon: Icon, bg: Color32, fg: Color32) {
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, Color32::from_white_alpha(22)),
        StrokeKind::Inside,
    );
    icons::paint(ui.painter(), rect.shrink(rect.width() * 0.26), icon, fg);
}

/// A row in a settings list: the name at the left, `add` at the right of it.
fn row<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.set_min_height(40.0);
        let (r, _) = ui.allocate_exact_size(vec2(190.0, 40.0), Sense::hover());
        ui.painter().text(
            r.left_center(),
            Align2::LEFT_CENTER,
            name,
            regular(14.0),
            MUTED,
        );
        add(ui)
    })
    .inner
}

// ---- the app -----------------------------------------------------------------------------------

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::style(&cc.egui_ctx);
        let mut cfg = Config::load();
        // F1 in the game saves the same settings: what it changed shows here.
        if let Some(saved) = game::read_settings()
            && saved != cfg.game()
        {
            cfg.custom = saved;
            cfg.profile = Profile::PRESETS
                .into_iter()
                .find(|p| p.game() == cfg.custom)
                .unwrap_or(Profile::Custom);
        }
        let pc: Shared<Option<Pc>> = Arc::default();
        {
            let (pc, ctx) = (pc.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || {
                *pc.lock().unwrap() = Some(Pc::detect());
                ctx.request_repaint();
            });
        }
        let mut app = App {
            look: theme::Look::new(&cc.egui_ctx),
            screen: Screen::Home,
            pc,
            latest: [
                Arc::new(Mutex::new(Lookup::Checking)),
                Arc::new(Mutex::new(Lookup::Checking)),
            ],
            task: None,
            details: false,
            game: None,
            failed: None,
            setup: Setup {
                step: 0,
                error: None,
                dlss: true,
                fsr: false,
                d3d12: false,
                extras_guessed: false,
            },
            copied_at: None,
            cargo_version: Arc::default(),
            hidden: false,
            applied: false,
            cfg,
        };
        app.check_updates(&cc.egui_ctx);
        app.check_cargo(&cc.egui_ctx);
        app
    }

    fn t(&self) -> &'static T {
        self.cfg.lang.t()
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        for channel in [Channel::Stable, Channel::Main] {
            let (slot, ctx) = (self.latest[idx(channel)].clone(), ctx.clone());
            *slot.lock().unwrap() = Lookup::Checking;
            std::thread::spawn(move || {
                let found = install::latest(channel).map_err(|e| format!("{e:#}"));
                *slot.lock().unwrap() = match found {
                    Ok(l) => Lookup::Found(l),
                    Err(e) => Lookup::Failed(e),
                };
                ctx.request_repaint();
            });
        }
    }

    fn check_cargo(&mut self, ctx: &egui::Context) {
        let (slot, ctx) = (self.cargo_version.clone(), ctx.clone());
        *slot.lock().unwrap() = None;
        std::thread::spawn(move || {
            *slot.lock().unwrap() = Some(install::cargo_version());
            ctx.request_repaint();
        });
    }

    fn latest_of(&self, c: Channel) -> Lookup {
        self.latest[idx(c)].lock().unwrap().clone()
    }

    fn pc(&self) -> Option<Pc> {
        self.pc.lock().unwrap().clone()
    }

    fn busy(&self) -> bool {
        self.task.as_ref().is_some_and(Task::is_running)
    }

    /// Whether the channel has a newer version than the one installed.
    fn update_for(&self, c: Channel) -> Option<Latest> {
        match self.latest_of(c) {
            Lookup::Found(l)
                if config::installed_version(c).as_deref() != Some(l.version.as_str()) =>
            {
                Some(l)
            }
            _ => None,
        }
    }

    fn set_profile(&mut self, p: Profile) {
        self.cfg.profile = p;
        self.cfg.save();
        let _ = game::write_settings(&self.cfg.game());
    }

    // ---- work ----------------------------------------------------------------------------------

    fn start_install(&mut self, ctx: &egui::Context, channel: Channel, extras: Vec<Vec<String>>) {
        if self.busy() {
            return;
        }
        let known = match self.latest_of(channel) {
            Lookup::Found(l) => Some(l),
            _ => None,
        };
        let title = format!("{} · {}", self.t().install, channel_name(self.t(), channel));
        let slot = self.latest[idx(channel)].clone();
        self.task = Some(Task::spawn(title, ctx, move |r| {
            let latest = match known {
                Some(l) => l,
                None => {
                    r.step("Asking GitHub for the newest version");
                    let l = install::latest(channel)?;
                    *slot.lock().unwrap() = Lookup::Found(l.clone());
                    l
                }
            };
            install::install(r, channel, &latest)?;
            for args in extras {
                if args[0] == "get-d3d12" && !install::needs_d3d12(channel) {
                    r.line("Direct3D 12 here already runs shader model 6.6: nothing to fetch.");
                    continue;
                }
                install::victory_command(r, channel, &args)?;
            }
            Ok(())
        }));
        self.details = false;
    }

    fn start_victory_command(&mut self, ctx: &egui::Context, title: &str, args: Vec<String>) {
        if self.busy() {
            return;
        }
        let channel = self.cfg.channel;
        self.task = Some(Task::spawn(title, ctx, move |r| {
            install::victory_command(r, channel, &args)
        }));
        self.details = false;
    }

    fn start_tools(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let (slot, ctx2) = (self.cargo_version.clone(), ctx.clone());
        self.task = Some(Task::spawn(self.t().install_tools, ctx, move |r| {
            let done = install::install_build_tools(r);
            *slot.lock().unwrap() = Some(install::cargo_version());
            ctx2.request_repaint();
            done
        }));
        self.details = true;
    }

    fn play(&mut self, ctx: &egui::Context) {
        let channel = self.cfg.channel;
        let exe = config::victory_exe(channel);
        if !exe.is_file() {
            self.start_install(ctx, channel, Vec::new());
            return;
        }
        let Some(game_exe) = self.cfg.game_exe.clone() else {
            return;
        };
        let _ = game::write_settings(&self.cfg.game());
        let args = game::play_args(&game_exe, self.cfg.preload_always, &self.cfg.extra_switches);
        let logs = config::logs_dir();
        let _ = std::fs::create_dir_all(&logs);
        let log = logs.join(format!("launcher-{}.log", now()));
        let Ok(out) = std::fs::File::create(&log) else {
            return;
        };
        let err = out.try_clone().ok();
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .current_dir(config::channel_dir(channel))
            .stdin(Stdio::null())
            .stdout(out);
        if let Some(err) = err {
            cmd.stderr(err);
        }
        // No console window: DLSS Enabler stays off in a process that has one (play-foxhound.ps1).
        no_window(&mut cmd);
        self.failed = None;
        self.details = false;
        self.applied = false;
        if let Ok(child) = cmd.spawn() {
            self.game = Some(Session::follow(child, log, now(), ctx));
        }
    }

    fn poll_game(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.game else { return };
        // The game is up: keep, hide or close the launcher, as Settings say.
        if !self.applied && run.status().phase == Phase::Running {
            self.applied = true;
            match self.cfg.when_playing {
                WhenPlaying::Keep => {}
                WhenPlaying::Hide => {
                    self.hidden = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                WhenPlaying::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        match run.child.try_wait() {
            Ok(Some(exit)) => {
                if self.hidden {
                    self.hidden = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                run.finish();
                // The tail reads what is left of the log.
                std::thread::sleep(Duration::from_millis(250));
                let status = run.status();
                let reached = status.phase == Phase::Running;
                self.cfg.last_run = Some(LastRun {
                    started: run.started_epoch,
                    seconds: run.started.elapsed().as_secs(),
                    code: exit.code(),
                    log: run.log.clone(),
                    reached,
                });
                if !reached && exit.code() != Some(0) {
                    let lines = status.lines.iter().rev().take(14).rev().cloned().collect();
                    self.failed = Some(Failed {
                        code: exit.code(),
                        lines,
                    });
                }
                self.game = None;
                // F1 may have changed the settings while playing.
                if let Some(saved) = game::read_settings()
                    && saved != self.cfg.game()
                {
                    self.cfg.custom = saved;
                    self.cfg.profile = Profile::PRESETS
                        .into_iter()
                        .find(|p| p.game() == self.cfg.custom)
                        .unwrap_or(Profile::Custom);
                }
                self.cfg.save();
            }
            Ok(None) => ctx.request_repaint_after(Duration::from_millis(500)),
            Err(_) => self.game = None,
        }
    }

    fn report(&self) -> String {
        let pc = self.pc().unwrap_or_default();
        let c = self.cfg.channel;
        let mut s = String::new();
        s += "### VIctory NVIDIA launcher report\n\n";
        s += &format!("- Launcher: {}\n", env!("CARGO_PKG_VERSION"));
        s += &format!(
            "- Channel: {:?}, installed {}\n",
            c,
            config::installed_version(c).unwrap_or_else(|| "none".into())
        );
        s += &format!(
            "- GPU: {} ({} MB)\n",
            pc.gpu.clone().unwrap_or_default(),
            pc.vram.unwrap_or(0)
        );
        s += &format!(
            "- RAM: {} MB\n- Windows: {}\n",
            pc.ram,
            pc.windows.clone().unwrap_or_default()
        );
        s += &format!(
            "- Settings: {}\n",
            self.cfg.game().summary(&crate::i18n::EN)
        );
        if let Some(g) = &self.cfg.game_exe {
            let args = game::play_args(g, self.cfg.preload_always, &self.cfg.extra_switches);
            s += &format!(
                "- Command: `{}`\n",
                game::command_line(&config::victory_exe(c), &args)
            );
        }
        if let Some(last) = &self.cfg.last_run {
            s += &format!(
                "- Last session: {} s, exit code {:?}, game reached: {}\n",
                last.seconds, last.code, last.reached
            );
            let text = std::fs::read_to_string(&last.log).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            let tail = &lines[lines.len().saturating_sub(80)..];
            s += "\n<details><summary>End of the last log</summary>\n\n```\n";
            s += &tail.join("\n");
            s += "\n```\n</details>\n";
        }
        if let Some(task) = &self.task {
            task.with(|j| {
                if let State::Failed(e) = &j.state {
                    s += &format!(
                        "\nLast task failed: {} — {e}\n```\n{}\n```\n",
                        j.title,
                        j.lines[j.lines.len().saturating_sub(30)..].join("\n")
                    );
                }
            });
        }
        s
    }
}

// ---- the window --------------------------------------------------------------------------------

impl eframe::App for App {
    /// Closing the launcher while the game is still being got ready (or a preload runs) ends
    /// that too: nothing is left working out of sight. A game that is up keeps running.
    fn on_exit(&mut self) {
        if let Some(run) = &mut self.game
            && run.status().phase != Phase::Running
        {
            run.stop();
        }
    }

    /// Runs also while the window is hidden (no `ui` then): the game's end is noticed here.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_game(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let screen = ui.max_rect();
        self.look.paint_background(ui, screen);

        if !self.cfg.set_up {
            self.setup_screen(ui, screen);
            let area = screen.shrink(20.0);
            if self.task.is_some() {
                let h = 96.0;
                self.activity(
                    ui,
                    screen,
                    Rect::from_min_max(pos2(area.left(), area.bottom() - h), area.max),
                );
            }
            return;
        }

        let outer = screen.shrink(20.0);
        let side = Rect::from_min_size(outer.min, vec2(224.0, outer.height()));
        let main = Rect::from_min_max(pos2(side.right() + 20.0, outer.top()), outer.max);
        self.look.glass(ui, screen, side, R_PANEL, GLASS);
        inside(ui, side, 16.0, |ui| self.sidebar(ui));

        let busy = self.task.is_some() || self.game.is_some() || self.failed.is_some();
        let act_h = if busy { 104.0 } else { 0.0 };
        let act = Rect::from_min_max(pos2(main.left(), main.bottom() - act_h), main.max);
        let body = Rect::from_min_max(
            main.min,
            pos2(
                main.right(),
                main.bottom() - if busy { act_h + 16.0 } else { 0.0 },
            ),
        );
        match self.screen {
            Screen::Home => self.home(ui, screen, main),
            Screen::Settings => self.page(ui, screen, body, |app, ui| app.settings(ui)),
            Screen::Updates => self.page(ui, screen, body, |app, ui| app.updates(ui)),
            Screen::Help => self.page(ui, screen, body, |app, ui| app.help(ui)),
        }
        if busy {
            self.activity(ui, screen, act);
        }
    }
}

impl App {
    fn sidebar(&mut self, ui: &mut Ui) {
        let t = self.t();
        let top = ui.max_rect();
        // Logo and name.
        let logo = Rect::from_min_size(top.min + vec2(4.0, 2.0), vec2(44.0, 44.0));
        ui.painter()
            .rect_filled(logo, CornerRadius::same(13), ACCENT);
        let half = Rect::from_min_max(pos2(logo.left(), logo.center().y), logo.max);
        ui.painter().rect_filled(
            half,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 13,
                se: 13,
            },
            ACCENT.lerp_to_gamma(ACCENT_2, 0.45),
        );
        let c = logo.center();
        ui.painter().add(egui::Shape::line(
            vec![
                c + vec2(-9.5, -8.0),
                c + vec2(0.0, 9.5),
                c + vec2(9.5, -8.0),
            ],
            Stroke::new(3.4, Color32::WHITE),
        ));
        ui.painter().text(
            pos2(logo.right() + 12.0, logo.top() + 3.0),
            Align2::LEFT_TOP,
            "VIctory",
            bold(19.0),
            Color32::WHITE,
        );
        let nv = egui::text::LayoutJob::single_section(
            "NVIDIA".into(),
            egui::TextFormat {
                font_id: semi(11.0),
                color: LIME,
                extra_letter_spacing: 3.0,
                ..Default::default()
            },
        );
        let g = ui.painter().layout_job(nv);
        ui.painter()
            .galley(pos2(logo.right() + 13.0, logo.top() + 27.0), g, LIME);
        ui.add_space(70.0);

        ui.label(caps(t.menu));
        ui.add_space(2.0);
        let badge_updates = self.update_for(self.cfg.channel).is_some()
            || !config::victory_exe(self.cfg.channel).is_file();
        for (screen, name, icon) in [
            (Screen::Home, t.home, Icon::Home),
            (Screen::Settings, t.settings, Icon::Settings),
            (Screen::Updates, t.updates, Icon::Download),
            (Screen::Help, t.help, Icon::Help),
        ] {
            let on = self.screen == screen;
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
            let p = ui.painter();
            if on {
                p.rect_filled(
                    rect,
                    CornerRadius::same(12),
                    Color32::from_rgba_unmultiplied(90, 60, 132, 150),
                );
                p.rect_stroke(
                    rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, Color32::from_white_alpha(34)),
                    StrokeKind::Inside,
                );
            } else if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(12), Color32::from_white_alpha(9));
            }
            let ir = Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(19.0, 19.0));
            icons::paint(p, ir, icon, if on { ACCENT } else { MUTED });
            p.text(
                rect.left_center() + vec2(46.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                if on { semi(14.5) } else { regular(14.5) },
                if on { Color32::WHITE } else { MUTED },
            );
            if screen == Screen::Updates && badge_updates {
                p.circle_filled(rect.right_center() - vec2(18.0, 0.0), 4.5, ACCENT_2);
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.screen = screen;
            }
        }

        // This PC, at the bottom.
        let pc = self.pc();
        let left = ui.available_rect_before_wrap();
        let card = Rect::from_min_max(pos2(left.left(), left.bottom() - 132.0), left.max);
        ui.painter().rect_filled(
            card,
            CornerRadius::same(R_INNER),
            Color32::from_rgba_unmultiplied(70, 46, 104, 110),
        );
        ui.painter().rect_stroke(
            card,
            CornerRadius::same(R_INNER),
            Stroke::new(1.0, Color32::from_white_alpha(22)),
            StrokeKind::Inside,
        );
        let inner = card.shrink(14.0);
        ui.painter().text(
            inner.left_top(),
            Align2::LEFT_TOP,
            t.your_pc.to_uppercase(),
            semi(11.0),
            Color32::from_rgb(0x8E, 0x7C, 0xA8),
        );
        let rows: Vec<(&str, String)> = match &pc {
            None => vec![
                (t.gpu, t.detecting.to_owned()),
                (t.ram, String::new()),
                (t.system, String::new()),
            ],
            Some(pc) => vec![
                (t.gpu, pc.gpu_line()),
                (t.ram, format!("{} GB", (pc.ram + 512) / 1024)),
                (
                    t.system,
                    pc.windows
                        .clone()
                        .unwrap_or_default()
                        .replace("Windows ", "Win "),
                ),
            ],
        };
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = inner.top() + 24.0 + i as f32 * 26.0;
            ui.painter().text(
                pos2(inner.left(), y + 8.0),
                Align2::LEFT_CENTER,
                *name,
                regular(13.0),
                DIM,
            );
            let w = text_width(ui, value, semi(13.0)).min(inner.width() - 70.0);
            line_at(
                ui,
                pos2(inner.right() - w, y),
                value,
                semi(13.0),
                TEXT,
                inner.width() - 70.0,
            );
        }
    }

    /// A screen in one big glass panel with a scroll bar.
    fn page(
        &mut self,
        ui: &mut Ui,
        screen: Rect,
        rect: Rect,
        body: impl FnOnce(&mut App, &mut Ui),
    ) {
        self.look.glass(ui, screen, rect, R_PANEL, GLASS);
        inside(ui, rect, 26.0, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 10.0);
                    body(self, ui)
                });
        });
    }

    // ---- Home ----

    fn home(&mut self, ui: &mut Ui, screen: Rect, main: Rect) {
        let t = self.t();
        let ctx = ui.ctx().clone();
        let channel = self.cfg.channel;
        let installed = config::victory_exe(channel).is_file();
        let busy = self.busy();

        // The hero, straight on the scene.
        let hero = Rect::from_min_size(
            main.min + vec2(10.0, 12.0),
            vec2(main.width() - 20.0, 250.0),
        );
        let status = self.game.as_ref().map(Session::status);
        let (word, dot) = match (&status, busy) {
            (Some(s), _) if s.phase == Phase::Running => (t.playing, MINT),
            (Some(s), _) if s.phase == Phase::Preloading => (t.preloading, ACCENT_2),
            (Some(_), _) => (t.getting_ready, ACCENT_2),
            (None, true) => (t.working, ACCENT_2),
            (None, false) if installed => (t.ready, MINT),
            _ => (t.not_installed, ACCENT_2),
        };
        // Status pill.
        let pw = text_width(ui, word, semi(12.5)) + 36.0;
        let pill = Rect::from_min_size(hero.min, vec2(pw, 28.0));
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(255),
            Color32::from_rgba_unmultiplied(20, 8, 32, 150),
        );
        ui.painter().rect_stroke(
            pill,
            CornerRadius::same(255),
            Stroke::new(1.0, Color32::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        ui.painter()
            .circle_filled(pill.left_center() + vec2(15.0, 0.0), 4.0, dot);
        ui.painter().text(
            pill.left_center() + vec2(26.0, 0.0),
            Align2::LEFT_CENTER,
            word,
            semi(12.5),
            Color32::WHITE,
        );
        // Title and what it plays with.
        let mut y = pill.bottom() + 14.0;
        for l in t.hero_title.lines() {
            ui.painter().text(
                pos2(hero.left() - 2.0, y),
                Align2::LEFT_TOP,
                l,
                bold(50.0),
                Color32::WHITE,
            );
            y += 56.0;
        }
        let summary = format!(
            "{}  ·  {}",
            self.cfg.profile.name(t),
            self.cfg.game().summary(t)
        );
        line_at(
            ui,
            pos2(hero.left(), y + 6.0),
            &summary,
            regular(15.0),
            Color32::from_rgb(0xF2, 0xDD, 0xF0),
            hero.width(),
        );
        // Buttons.
        let by = y + 42.0;
        let mut x = hero.left();
        {
            let text = if installed { t.play } else { t.install };
            let w = button_width(ui, true, text, 58.0, Kind::Hero).max(196.0);
            let r = Rect::from_min_size(pos2(x, by - 2.0), vec2(w, 58.0));
            let can = self.cfg.game_exe.is_some() && !busy && self.game.is_none();
            if button_in(ui, r, "play", Some(Icon::Play), text, Kind::Hero, can).clicked() {
                self.play(&ctx);
            }
            x = r.right() + 18.0;
            // Preload first, as a switch with its name.
            let sr = Rect::from_min_size(pos2(x, by + 15.0), vec2(42.0, 24.0));
            let mut pre = self.cfg.preload_always;
            let resp = ui.put(sr, |ui: &mut Ui| switch(ui, &mut pre));
            if resp.changed() {
                self.cfg.preload_always = pre;
                self.cfg.save();
            }
            resp.on_hover_text(t.preload_note);
            ui.painter().text(
                pos2(sr.right() + 10.0, sr.center().y),
                Align2::LEFT_CENTER,
                t.preload_first,
                semi(14.0),
                Color32::WHITE,
            );
        }

        // Three cards.
        let gap = 16.0;
        let cards_top = hero.bottom() + 24.0;
        let card_w = (main.width() - 2.0 * gap) / 3.0;
        let card_h = 92.0;
        let card = |i: usize| {
            Rect::from_min_size(
                pos2(main.left() + i as f32 * (card_w + gap), cards_top),
                vec2(card_w, card_h),
            )
        };

        // 1: version.
        let version = config::installed_version(channel);
        let value = format!(
            "{} · {}",
            channel_name(t, channel),
            version.clone().unwrap_or_else(|| t.none_yet.to_owned())
        );
        let sub = match self.latest_of(channel) {
            Lookup::Found(l) if version.as_deref() == Some(l.version.as_str()) => {
                t.published.replace("{}", &day(&l.date))
            }
            Lookup::Found(l) => format!("{}: {}", t.latest, l.version),
            Lookup::Checking => t.checking.to_owned(),
            Lookup::Failed(_) => t.offline.to_owned(),
        };
        self.card(
            ui,
            screen,
            card(0),
            Icon::Version,
            (0x3E, 0x2C, 0x62),
            MUTED,
            t.version,
            &value,
            &sub,
            None,
            None,
        );

        // 2: last session.
        let (value, sub) = match &self.cfg.last_run {
            None => (t.never_played.to_owned(), String::new()),
            Some(last) => {
                let how = match (last.code, last.reached) {
                    (Some(0), _) => t.ended_ok.to_owned(),
                    (_, false) => t.did_not_start.to_owned(),
                    (Some(c), _) => t.ended_code.replace("{}", &c.to_string()),
                    (None, _) => t.ended_code.replace("{}", "?"),
                };
                if last.reached || last.code == Some(0) {
                    (
                        t.played_for
                            .replace("{}", &duration(Duration::from_secs(last.seconds))),
                        how,
                    )
                } else {
                    (
                        t.did_not_start_short.to_owned(),
                        t.ended_code.replace(
                            "{}",
                            &last
                                .code
                                .map(|c| c.to_string())
                                .unwrap_or_else(|| "?".into()),
                        ),
                    )
                }
            }
        };
        let value = capitalise(&value);
        self.card(
            ui,
            screen,
            card(1),
            Icon::Pulse,
            (0x55, 0x22, 0x44),
            Color32::from_rgb(0xFF, 0x9C, 0xC4),
            t.last_run,
            &value,
            &sub,
            None,
            None,
        );

        // 3: updates.
        let update = self.update_for(channel);
        let free = !busy && self.game.is_none();
        let clicked = match &update {
            Some(l) => {
                let text = if installed { t.update } else { t.install };
                self.card(
                    ui,
                    screen,
                    card(2),
                    Icon::Download,
                    (0x55, 0x36, 0x16),
                    Color32::from_rgb(0xFF, 0xB3, 0x5C),
                    t.new_version,
                    &l.version,
                    &day(&l.date),
                    Some((text, Kind::Primary, free)),
                    None,
                )
            }
            None => {
                let value = match self.latest_of(channel) {
                    Lookup::Checking => t.checking,
                    Lookup::Failed(_) => t.offline,
                    Lookup::Found(_) => t.up_to_date,
                };
                self.card(
                    ui,
                    screen,
                    card(2),
                    Icon::Download,
                    (0x55, 0x36, 0x16),
                    Color32::from_rgb(0xFF, 0xB3, 0x5C),
                    t.updates,
                    value,
                    "",
                    None,
                    Some(Icon::Refresh),
                )
            }
        };
        if clicked {
            if update.is_some() {
                self.start_install(&ctx, channel, Vec::new());
            } else {
                self.check_updates(&ctx);
            }
        }

        // The profile.
        let prof = Rect::from_min_size(
            pos2(main.left(), cards_top + card_h + gap),
            vec2(main.width(), 108.0),
        );
        let room = main.bottom()
            - if self.task.is_some() || self.game.is_some() || self.failed.is_some() {
                120.0
            } else {
                0.0
            };
        if prof.bottom() <= room + 1.0 {
            self.look.glass(ui, screen, prof, R_PANEL, GLASS);
            inside(ui, prof, 18.0, |ui| {
                let r = ui.max_rect();
                ui.painter().text(
                    r.left_top(),
                    Align2::LEFT_TOP,
                    t.profile,
                    semi(15.0),
                    Color32::WHITE,
                );
                if let Some(pc) = self.pc() {
                    ui.painter().text(
                        r.right_top(),
                        Align2::RIGHT_TOP,
                        t.suggested.replace("{}", pc.recommended().name(t)),
                        regular(12.5),
                        DIM,
                    );
                }
                ui.add_space(28.0);
                let names: Vec<&str> = Profile::PRESETS.iter().map(|p| p.name(t)).collect();
                let selected = Profile::PRESETS.iter().position(|p| *p == self.cfg.profile);
                if let Some(i) = segmented(ui, &names, selected, ui.available_width()) {
                    self.set_profile(Profile::PRESETS[i]);
                }
            });
        }
    }

    /// One of the three cards: an icon, a name, a value and a line under it, and maybe a button.
    #[allow(clippy::too_many_arguments)]
    fn card(
        &self,
        ui: &mut Ui,
        screen: Rect,
        rect: Rect,
        icon: Icon,
        bg: (u8, u8, u8),
        fg: Color32,
        name: &str,
        value: &str,
        sub: &str,
        action: Option<(&str, Kind, bool)>,
        icon_action: Option<Icon>,
    ) -> bool {
        self.look.glass(ui, screen, rect, R_PANEL, GLASS);
        let b = Rect::from_min_size(
            pos2(rect.left() + 16.0, rect.center().y - 20.0),
            vec2(40.0, 40.0),
        );
        badge(ui, b, icon, Color32::from_rgb(bg.0, bg.1, bg.2), fg);
        let mut right = rect.right() - 16.0;
        let mut clicked = false;
        if let Some((text, kind, enabled)) = action {
            let w = button_width(ui, false, text, 32.0, kind);
            let br = Rect::from_min_size(pos2(right - w, rect.center().y - 16.0), vec2(w, 32.0));
            clicked = button_in(ui, br, ("card", name), None, text, kind, enabled).clicked();
            right = br.left() - 10.0;
        }
        if let Some(ic) = icon_action {
            let br = Rect::from_center_size(pos2(right - 18.0, rect.center().y), vec2(36.0, 36.0));
            let resp = button_in(ui, br, ("card-icon", name), None, "", Kind::Glass, true);
            icons::paint(ui.painter(), br.shrink(10.0), ic, MUTED);
            clicked = resp.on_hover_text(self.t().check).clicked();
            right = br.left() - 10.0;
        }
        let x = b.right() + 14.0;
        let w = right - x;
        let lines = if sub.is_empty() { 2.0 } else { 3.0 };
        let mut y = rect.center().y - lines * 19.0 / 2.0 - 1.0;
        line_at(ui, pos2(x, y), name, regular(12.5), DIM, w);
        y += 18.0;
        line_at(ui, pos2(x, y), value, semi(15.5), Color32::WHITE, w);
        y += 22.0;
        if !sub.is_empty() {
            line_at(ui, pos2(x, y), sub, regular(12.5), DIM, w);
        }
        clicked
    }

    // ---- what is going on, at the bottom ----

    fn activity(&mut self, ui: &mut Ui, screen: Rect, rect: Rect) {
        let t = self.t();
        let lang = self.cfg.lang;
        // What to show: the game first, then a failed start, then an install.
        struct View {
            icon: Icon,
            color: Color32,
            title: String,
            sub: String,
            progress: Option<Option<f32>>,
            right: String,
            lines: Vec<String>,
        }
        enum Act {
            None,
            Skip,
            Stop,
            Close,
            Copy,
        }
        let mut buttons: Vec<(&str, Act)> = Vec::new();
        let view = if let Some(run) = &self.game {
            let s: Status = run.status();
            let elapsed = duration(run.started.elapsed());
            match s.phase {
                Phase::Running => {
                    buttons.push((t.stop, Act::Stop));
                    View {
                        icon: Icon::Play,
                        color: MINT,
                        title: t.playing.to_owned(),
                        sub: t.playing_for.replace("{}", &elapsed),
                        progress: None,
                        right: String::new(),
                        lines: s.lines,
                    }
                }
                Phase::Preloading => {
                    let p = s
                        .preload
                        .clone()
                        .expect("a preload's state while preloading");
                    let (title, sub) = if p.skipped {
                        (t.preloading.to_owned(), t.skipping.to_owned())
                    } else {
                        let step = match p.step {
                            1 => t.step_translate,
                            2 => t.step_pipelines,
                            _ => t.step_library,
                        };
                        let mut sub = format!(
                            "{} · {}",
                            capitalise(&t.step_of.replace("{}", &p.step.to_string())),
                            step
                        );
                        if p.step == 1 && p.done > 0 {
                            sub += &format!(
                                " · {}",
                                t.shaders_so_far.replace("{}", &thousands(p.done, lang))
                            );
                        } else if p.total > 0 {
                            sub += &format!(
                                " · {} / {}",
                                thousands(p.done, lang),
                                thousands(p.total, lang)
                            );
                        }
                        (t.preloading.to_owned(), sub)
                    };
                    let mut right = p
                        .progress()
                        .map(|f| format!("{:.0} %", f * 100.0))
                        .unwrap_or_default();
                    if let Some(left) = p.left().filter(|l| l.as_secs() >= 5) {
                        right += &format!("  ·  {}", t.about_left.replace("{}", &duration(left)));
                    }
                    if !p.skipped {
                        buttons.push((t.skip, Act::Skip));
                    }
                    buttons.push((t.stop_short, Act::Stop));
                    View {
                        icon: Icon::Bolt,
                        color: ACCENT_2,
                        title,
                        sub,
                        progress: Some(p.progress()),
                        right,
                        lines: s.lines,
                    }
                }
                Phase::Starting => {
                    buttons.push((t.stop_short, Act::Stop));
                    View {
                        icon: Icon::Chip,
                        color: ACCENT_2,
                        title: format!("{} · {elapsed}", t.getting_ready),
                        sub: t.getting_ready_note.to_owned(),
                        progress: Some(None),
                        right: String::new(),
                        lines: s.lines,
                    }
                }
            }
        } else if let Some(f) = &self.failed {
            buttons.push((t.copy_report, Act::Copy));
            buttons.push((t.close, Act::Close));
            let last = f
                .lines
                .iter()
                .rev()
                .find(|l| !l.trim().is_empty())
                .cloned()
                .unwrap_or_default();
            let code = f.code.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
            View {
                icon: Icon::Help,
                color: ACCENT,
                title: t.did_not_start.to_owned(),
                sub: format!(
                    "{} · {last}",
                    capitalise(&t.ended_code.replace("{}", &code))
                ),
                progress: None,
                right: String::new(),
                lines: f.lines.clone(),
            }
        } else if let Some(task) = &self.task {
            let (title, step, progress, state, lines) = task.with(|j| {
                (
                    j.title.clone(),
                    j.step.clone(),
                    j.progress,
                    j.state.clone(),
                    j.lines.clone(),
                )
            });
            match &state {
                State::Running => View {
                    icon: Icon::Download,
                    color: ACCENT_2,
                    title,
                    sub: step,
                    progress: Some(progress),
                    right: progress
                        .map(|p| format!("{:.0} %", p * 100.0))
                        .unwrap_or_default(),
                    lines,
                },
                State::Done => {
                    buttons.push((t.close, Act::Close));
                    View {
                        icon: Icon::Check,
                        color: MINT,
                        title: format!("{title} · {}", t.done),
                        sub: step,
                        progress: Some(Some(1.0)),
                        right: String::new(),
                        lines,
                    }
                }
                State::Failed(e) => {
                    buttons.push((t.copy_report, Act::Copy));
                    buttons.push((t.close, Act::Close));
                    View {
                        icon: Icon::Help,
                        color: ACCENT,
                        title: format!("{title} · {}", t.failed),
                        sub: e.clone(),
                        progress: None,
                        right: String::new(),
                        lines,
                    }
                }
            }
        } else {
            return;
        };

        // The log, above, when asked for: in a layer of its own over everything else, so the
        // page under it neither shows through nor takes its clicks and scrolling, whichever
        // screen is open.
        if self.details {
            let h = 260.0_f32.min(rect.top() - screen.top() - 40.0);
            let d = Rect::from_min_max(
                pos2(rect.left(), rect.top() - h - 12.0),
                pos2(rect.right(), rect.top() - 12.0),
            );
            let look = &self.look;
            let text = view.lines.join("\n");
            egui::Area::new(egui::Id::unique("launcher-log"))
                .order(egui::Order::Foreground)
                .fixed_pos(d.min)
                .constrain(false)
                .sense(Sense::click_and_drag())
                .show(ui.ctx(), |ui| {
                    ui.set_min_size(d.size());
                    ui.set_max_size(d.size());
                    look.glass(
                        ui,
                        screen,
                        d,
                        R_INNER,
                        Color32::from_rgba_unmultiplied(16, 8, 28, 245),
                    );
                    inside(ui, d, 14.0, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("launcher-log-scroll")
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(text).monospace().size(12.0).color(MUTED),
                                    )
                                    .wrap(),
                                );
                            });
                    });
                });
        }

        self.look.glass(
            ui,
            screen,
            rect,
            R_PANEL,
            Color32::from_rgba_unmultiplied(32, 18, 52, 220),
        );
        let b = Rect::from_min_size(
            pos2(rect.left() + 18.0, rect.center().y - 22.0),
            vec2(44.0, 44.0),
        );
        badge(
            ui,
            b,
            view.icon,
            view.color.gamma_multiply(0.25),
            view.color,
        );

        // Buttons at the right: Details, then the view's own.
        let mut right = rect.right() - 18.0;
        let mut act = Act::None;
        let details_text = t.log;
        let mut all: Vec<(&str, Option<Act>, Kind)> = buttons
            .into_iter()
            .map(|(text, a)| (text, Some(a), Kind::Glass))
            .collect();
        all.insert(0, (details_text, None, Kind::Ghost));
        for (text, a, kind) in all.into_iter().rev() {
            let w = button_width(ui, false, text, 36.0, kind);
            let r = Rect::from_min_size(pos2(right - w, rect.center().y - 18.0), vec2(w, 36.0));
            let kind = if a.is_none() && self.details {
                Kind::Glass
            } else {
                kind
            };
            if button_in(ui, r, ("activity", text), None, text, kind, true).clicked() {
                match a {
                    Some(a) => act = a,
                    None => self.details = !self.details,
                }
            }
            right = r.left() - 8.0;
        }

        let x = b.right() + 16.0;
        let w = right - x - 12.0;
        let has_bar = view.progress.is_some();
        let top = rect.center().y - if has_bar { 26.0 } else { 20.0 };
        line_at(
            ui,
            pos2(x, top),
            &view.title,
            semi(15.5),
            Color32::WHITE,
            w - text_width(ui, &view.right, regular(12.5)) - 12.0,
        );
        if !view.right.is_empty() {
            ui.painter().text(
                pos2(x + w, top + 2.0),
                Align2::RIGHT_TOP,
                &view.right,
                regular(12.5),
                MUTED,
            );
        }
        line_at(ui, pos2(x, top + 22.0), &view.sub, regular(12.5), DIM, w);
        if let Some(progress) = view.progress {
            bar(
                ui,
                Rect::from_min_size(pos2(x, top + 44.0), vec2(w, 6.0)),
                progress,
                view.color,
            );
        }

        let ctx = ui.ctx().clone();
        match act {
            Act::None => {}
            Act::Skip => {
                if let Some(run) = &self.game {
                    run.skip_preload();
                }
            }
            Act::Stop => {
                if let Some(run) = &mut self.game {
                    run.stop();
                }
            }
            Act::Close => {
                self.failed = None;
                if !self.busy() {
                    self.task = None;
                }
                self.details = false;
            }
            Act::Copy => ctx.copy_text(self.report()),
        }
    }

    // ---- Settings ----

    fn settings(&mut self, ui: &mut Ui) {
        let t = self.t();
        let ctx = ui.ctx().clone();
        ui.label(heading(t.settings));
        ui.add_space(14.0);

        row(ui, t.language, |ui| {
            let sel = if self.cfg.lang == Lang::En { 0 } else { 1 };
            if let Some(i) = segmented(ui, &["English", "Español"], Some(sel), 240.0) {
                self.cfg.lang = if i == 0 { Lang::En } else { Lang::Es };
                self.cfg.save();
            }
        });
        row(ui, t.game_file, |ui| {
            let shown = self
                .cfg
                .game_exe
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let w = (ui.available_width() - 130.0).max(120.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
            line_at(
                ui,
                pos2(r.left(), r.center().y - 9.0),
                &shown,
                regular(13.5),
                TEXT,
                w - 8.0,
            );
            if button(ui, Some(Icon::Folder), t.change, Kind::Glass, 34.0, true).clicked()
                && let Some(p) = pick_game()
            {
                self.cfg.game_exe = Some(p);
                self.cfg.save();
            }
        });
        row(ui, t.profile, |ui| {
            let names: Vec<&str> = Profile::PRESETS.iter().map(|p| p.name(t)).collect();
            let selected = Profile::PRESETS.iter().position(|p| *p == self.cfg.profile);
            if let Some(i) = segmented(ui, &names, selected, 420.0) {
                self.set_profile(Profile::PRESETS[i]);
            }
        });
        ui.label(small(t.f1_note));
        ui.add_space(6.0);
        row(ui, t.when_playing, |ui| {
            let all = [WhenPlaying::Keep, WhenPlaying::Hide, WhenPlaying::Close];
            let sel = all.iter().position(|w| *w == self.cfg.when_playing);
            if let Some(i) = segmented(ui, &[t.keep_open, t.hide, t.close_launcher], sel, 420.0) {
                self.cfg.when_playing = all[i];
                self.cfg.save();
            }
        });
        ui.label(small(t.when_playing_note));

        ui.add_space(22.0);
        ui.label(section(t.shaders));
        ui.add_space(4.0);
        row(ui, t.preload_first, |ui| {
            let mut pre = self.cfg.preload_always;
            if switch(ui, &mut pre).changed() {
                self.cfg.preload_always = pre;
                self.cfg.save();
            }
        });
        ui.label(small(t.preload_note));
        ui.add_space(6.0);
        let installed = config::victory_exe(self.cfg.channel).is_file();
        if button(
            ui,
            None,
            t.clear_shaders,
            Kind::Glass,
            34.0,
            installed && !self.busy() && self.game.is_none(),
        )
        .clicked()
        {
            self.start_victory_command(&ctx, t.clear_shaders, vec!["clear-shaders".to_owned()]);
        }

        ui.add_space(22.0);
        ui.label(section(t.downloads));
        ui.add_space(4.0);
        if !installed {
            ui.label(small(t.install_first));
        }
        ui.horizontal_wrapped(|ui| {
            for (text, cmd) in [
                ("NVIDIA DLSS", "get-dlss"),
                ("AMD FSR 3", "get-fsr"),
                ("Direct3D 12", "get-d3d12"),
            ] {
                if button(
                    ui,
                    Some(Icon::Download),
                    text,
                    Kind::Glass,
                    34.0,
                    installed && !self.busy(),
                )
                .clicked()
                {
                    self.start_victory_command(&ctx, text, vec![cmd.to_owned()]);
                }
            }
            if self.cfg.expert
                && button(
                    ui,
                    Some(Icon::Download),
                    "MFG Unlocker",
                    Kind::Glass,
                    34.0,
                    installed && !self.busy(),
                )
                .on_hover_text(t.mfg_warning)
                .clicked()
            {
                self.start_victory_command(&ctx, t.get_mfg, vec!["get-mfg".to_owned()]);
            }
        });

        ui.add_space(22.0);
        ui.horizontal(|ui| {
            ui.label(section(t.expert_mode));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut on = self.cfg.expert;
                if switch(ui, &mut on).changed() {
                    self.cfg.expert = on;
                    self.cfg.save();
                }
            });
        });
        ui.label(small(t.expert_desc));
        if self.cfg.expert {
            ui.add_space(8.0);
            self.expert(ui);
        }
    }

    fn expert(&mut self, ui: &mut Ui) {
        let t = self.t();
        let mut g = self.cfg.game();
        let before = g.clone();
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(14, 8, 24, 120))
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(22)))
            .corner_radius(CornerRadius::same(R_INNER))
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                row(ui, t.console, |ui| {
                    if let Some(i) = segmented(
                        ui,
                        &["Series X", "Series S"],
                        Some(usize::from(g.series_s)),
                        260.0,
                    ) {
                        g.series_s = i == 1;
                    }
                });
                row(ui, t.resolution, |ui| {
                    ui.add_enabled_ui(!g.series_s, |ui| {
                        egui::ComboBox::from_id_salt("res")
                            .width(200.0)
                            .selected_text(game::res_label(&g.res))
                            .show_ui(ui, |ui| {
                                for r in game::RESOLUTIONS {
                                    ui.selectable_value(
                                        &mut g.res,
                                        r.to_owned(),
                                        game::res_label(r),
                                    );
                                }
                            });
                    });
                });
                row(ui, t.dlss, |ui| {
                    egui::ComboBox::from_id_salt("dlss")
                        .width(200.0)
                        .selected_text(game::dlss_label(&g.dlss, t))
                        .show_ui(ui, |ui| {
                            for d in game::DLSS_MODES {
                                ui.selectable_value(
                                    &mut g.dlss,
                                    d.to_owned(),
                                    game::dlss_label(d, t),
                                );
                            }
                        });
                });
                row(ui, t.framegen, |ui| {
                    let items = [t.off, "2x", "3x", "4x"];
                    let sel = match g.framegen {
                        0 => 0,
                        n => (n as usize - 1).min(3),
                    };
                    if let Some(i) = segmented(ui, &items, Some(sel), 300.0) {
                        g.framegen = if i == 0 { 0 } else { i as u32 + 1 };
                    }
                });
                row(ui, t.fg_type, |ui| {
                    ui.add_enabled_ui(g.framegen > 0, |ui| {
                        egui::ComboBox::from_id_salt("fg")
                            .width(200.0)
                            .selected_text(game::fg_label(&g.fg_type))
                            .show_ui(ui, |ui| {
                                for f in game::FG_TYPES {
                                    ui.selectable_value(
                                        &mut g.fg_type,
                                        f.to_owned(),
                                        game::fg_label(f),
                                    );
                                }
                            });
                    });
                });
                row(ui, t.fps_cap, |ui| {
                    let labels: Vec<String> = game::FPS_CAPS
                        .iter()
                        .map(|f| {
                            if *f == 1000 {
                                t.no_cap.to_owned()
                            } else {
                                f.to_string()
                            }
                        })
                        .collect();
                    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
                    let sel = game::FPS_CAPS.iter().position(|f| *f == g.fps);
                    if let Some(i) = segmented(ui, &items, sel, 420.0) {
                        g.fps = game::FPS_CAPS[i];
                    }
                });
                row(ui, t.extra_switches, |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.cfg.extra_switches)
                                .hint_text(t.extra_switches_hint)
                                .desired_width(ui.available_width().min(460.0))
                                .margin(egui::Margin::symmetric(10, 8)),
                        )
                        .changed()
                    {
                        self.cfg.save();
                    }
                });
                if let Some(pc) = self.pc()
                    && g.framegen > 0
                    && !pc.dlss_framegen()
                    && g.fg_type == "dlss"
                {
                    ui.label(
                        RichText::new(format!("{}: {}", pc.gpu_line(), t.mfg_warning))
                            .size(12.5)
                            .color(ACCENT_2),
                    );
                }

                if let Some(exe) = &self.cfg.game_exe {
                    ui.add_space(10.0);
                    let args =
                        game::play_args(exe, self.cfg.preload_always, &self.cfg.extra_switches);
                    let line = game::command_line(&config::victory_exe(self.cfg.channel), &args);
                    ui.label(caps(t.command));
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(8, 4, 14, 170))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&line).monospace().size(12.0).color(MUTED),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if button(ui, Some(Icon::Copy), t.copy, Kind::Glass, 34.0, true).clicked() {
                            ui.ctx().copy_text(line.clone());
                        }
                        if button(
                            ui,
                            Some(Icon::Back),
                            t.reset_recommended,
                            Kind::Ghost,
                            34.0,
                            true,
                        )
                        .clicked()
                        {
                            let p = self
                                .pc()
                                .map(|p| p.recommended())
                                .unwrap_or(Profile::Balanced);
                            self.cfg.extra_switches.clear();
                            self.set_profile(p);
                        }
                    });
                }
            });
        if g != before {
            self.cfg.custom = g;
            let p = Profile::PRESETS
                .into_iter()
                .find(|p| p.game() == self.cfg.custom)
                .unwrap_or(Profile::Custom);
            self.set_profile(p);
        }
    }

    // ---- Updates ----

    fn updates(&mut self, ui: &mut Ui) {
        let t = self.t();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.label(heading(t.updates));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, None, t.check, Kind::Glass, 34.0, true).clicked() {
                    self.check_updates(&ctx);
                }
            });
        });
        ui.add_space(14.0);
        for channel in [Channel::Stable, Channel::Main] {
            let on = self.cfg.channel == channel;
            let frame = egui::Frame::new()
                .fill(if on {
                    Color32::from_rgba_unmultiplied(90, 60, 132, 110)
                } else {
                    Color32::from_rgba_unmultiplied(14, 8, 24, 110)
                })
                .stroke(if on {
                    Stroke::new(1.5, ACCENT)
                } else {
                    Stroke::new(1.0, Color32::from_white_alpha(26))
                })
                .corner_radius(CornerRadius::same(R_INNER))
                .inner_margin(18);
            let resp = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui.painter().circle_stroke(r.center(), 9.0, Stroke::new(1.5, if on { ACCENT } else { MUTED }));
                    if on {
                        ui.painter().circle_filled(r.center(), 5.0, ACCENT);
                    }
                    ui.label(RichText::new(channel_name(t, channel)).font(semi(17.0)).color(Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let installed = config::installed_version(channel);
                        let newer = matches!(self.latest_of(channel), Lookup::Found(l) if installed.as_deref() != Some(l.version.as_str()));
                        let can = !self.busy() && self.game.is_none() && (channel == Channel::Stable || install::cargo().is_some());
                        let (text, kind) = if installed.is_none() { (t.install, Kind::Primary) } else if newer { (t.update, Kind::Primary) } else { (t.reinstall, Kind::Glass) };
                        if button(ui, None, text, kind, 36.0, can).clicked() {
                            self.cfg.channel = channel;
                            self.cfg.save();
                            self.start_install(&ctx, channel, Vec::new());
                        }
                    });
                });
                ui.add_space(2.0);
                let desc = match channel {
                    Channel::Stable => t.stable_desc,
                    Channel::Main => t.main_desc,
                };
                ui.label(RichText::new(desc).size(13.5).color(MUTED));
                ui.add_space(4.0);
                let installed = config::installed_version(channel).unwrap_or_else(|| t.none_yet.into());
                let latest = match self.latest_of(channel) {
                    Lookup::Found(l) => format!("{} ({})", l.version, day(&l.date)),
                    Lookup::Checking => t.checking.to_owned(),
                    Lookup::Failed(_) => t.offline.to_owned(),
                };
                let info = ui.label(small(&format!("{}: {installed}    ·    {}: {latest}", t.installed, t.latest)));
                if let Lookup::Failed(e) = self.latest_of(channel) {
                    info.on_hover_text(e);
                }
                if let Some(prev) = config::previous_version(channel)
                    && button(ui, Some(Icon::Back), &format!("{} ({prev})", t.restore_prev), Kind::Ghost, 32.0, !self.busy() && self.game.is_none()).clicked()
                {
                    let _ = install::restore_previous(channel);
                }
                if channel == Channel::Main {
                    ui.add_space(6.0);
                    let cargo = self.cargo_version.lock().unwrap().clone();
                    match cargo {
                        None => {
                            ui.label(small(t.checking));
                        }
                        Some(Some(v)) => {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                icons::paint(ui.painter(), r, Icon::Check, MINT);
                                ui.label(RichText::new(t.tools_found.replace("{}", &v)).size(13.0).color(MINT));
                            });
                        }
                        Some(None) => {
                            ui.label(RichText::new(t.main_needs_tools).size(13.0).color(ACCENT_2));
                            if button(ui, Some(Icon::Download), t.install_tools, Kind::Glass, 34.0, !self.busy()).clicked() {
                                self.start_tools(&ctx);
                            }
                        }
                    }
                    ui.label(small(t.build_time_note));
                }
            });
            if !on && resp.response.interact(Sense::click()).clicked() {
                self.cfg.channel = channel;
                self.cfg.save();
            }
            ui.add_space(12.0);
        }
    }

    // ---- Help ----

    fn help(&mut self, ui: &mut Ui) {
        let t = self.t();
        ui.label(heading(t.help));
        ui.add_space(6.0);
        ui.label(RichText::new(t.help_intro).size(14.0).color(MUTED));
        ui.add_space(12.0);
        let now = ui.input(|i| i.time);
        ui.horizontal_wrapped(|ui| {
            let copied = self.copied_at.is_some_and(|c| now - c < 2.0);
            let (icon, text) = if copied {
                (Icon::Check, t.report_copied)
            } else {
                (Icon::Copy, t.copy_report)
            };
            if button(ui, Some(icon), text, Kind::Primary, 38.0, true).clicked() {
                ui.ctx().copy_text(self.report());
                self.copied_at = Some(now);
            }
            if button(ui, Some(Icon::Folder), t.open_logs, Kind::Glass, 38.0, true).clicked() {
                open(&config::logs_dir());
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let base = format!("https://github.com/{}", install::REPO);
            for (text, url) in [
                (t.readme, format!("{base}#readme")),
                (
                    t.troubleshooting,
                    format!("{base}/blob/main/docs/troubleshooting.md"),
                ),
                (t.report_bug, format!("{base}/issues/new/choose")),
            ] {
                if button(ui, None, text, Kind::Ghost, 32.0, true).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
        });
        ui.add_space(14.0);
        for (q, a) in t.faq {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(14, 8, 24, 110))
                .stroke(Stroke::new(1.0, Color32::from_white_alpha(22)))
                .corner_radius(CornerRadius::same(R_INNER))
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::CollapsingHeader::new(
                        RichText::new(*q).font(semi(14.5)).color(Color32::WHITE),
                    )
                    .id_salt(q)
                    .show(ui, |ui| {
                        ui.label(RichText::new(*a).size(13.5).color(MUTED));
                    });
                });
            ui.add_space(8.0);
        }
    }

    // ---- first start ----

    fn setup_screen(&mut self, ui: &mut Ui, screen: Rect) {
        let t = self.t();
        let ctx = ui.ctx().clone();
        let card = Rect::from_center_size(
            screen.center() - vec2(0.0, 20.0),
            vec2(640.0, 470.0).min(screen.size() - vec2(40.0, 160.0)),
        );
        self.look.glass(ui, screen, card, R_PANEL, GLASS);
        if !self.setup.extras_guessed
            && let Some(pc) = self.pc()
        {
            self.setup.dlss = pc.nvidia_rtx();
            self.setup.fsr = !pc.dlss_framegen();
            self.setup.d3d12 = crate::system::windows_build().is_some_and(|b| b < 22000);
            self.setup.extras_guessed = true;
        }
        inside(ui, card, 30.0, |ui| {
            let r = ui.max_rect();
            ui.painter().text(
                r.left_top(),
                Align2::LEFT_TOP,
                "VIctory",
                bold(22.0),
                Color32::WHITE,
            );
            let w = text_width(ui, "VIctory", bold(22.0));
            ui.painter().text(
                r.left_top() + vec2(w + 8.0, 8.0),
                Align2::LEFT_TOP,
                "NVIDIA",
                semi(12.0),
                LIME,
            );
            let lr = Rect::from_min_size(pos2(r.right() - 120.0, r.top() - 4.0), vec2(120.0, 36.0));
            let sel = if self.cfg.lang == Lang::En { 0 } else { 1 };
            let pick = ui
                .scope_builder(UiBuilder::new().max_rect(lr), |ui| {
                    segmented(ui, &["EN", "ES"], Some(sel), 120.0)
                })
                .inner;
            if let Some(i) = pick {
                self.cfg.lang = if i == 0 { Lang::En } else { Lang::Es };
            }
            ui.add_space(44.0);
            ui.label(
                RichText::new(t.setup_title)
                    .font(bold(28.0))
                    .color(Color32::WHITE),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for i in 0..3 {
                    let (r, _) = ui.allocate_exact_size(
                        vec2(if i == self.setup.step { 30.0 } else { 10.0 }, 6.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same(3),
                        if i <= self.setup.step { ACCENT } else { TRACK },
                    );
                }
            });
            ui.add_space(18.0);

            match self.setup.step {
                0 => {
                    ui.label(
                        RichText::new(t.setup_step_game)
                            .font(semi(17.0))
                            .color(Color32::WHITE),
                    );
                    ui.label(RichText::new(t.setup_game_hint).size(13.5).color(MUTED));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if button(
                            ui,
                            Some(Icon::Folder),
                            t.choose_file,
                            Kind::Glass,
                            38.0,
                            true,
                        )
                        .clicked()
                            && let Some(p) = pick_game()
                        {
                            self.cfg.game_exe = Some(p);
                            self.setup.error = None;
                        }
                        if let Some(p) = &self.cfg.game_exe {
                            let w = ui.available_width();
                            let (r, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
                            line_at(
                                ui,
                                pos2(r.left() + 4.0, r.center().y - 9.0),
                                &p.display().to_string(),
                                regular(13.5),
                                MINT,
                                w - 8.0,
                            );
                        }
                    });
                    if let Some(e) = self.setup.error {
                        ui.label(RichText::new(e).size(13.0).color(ACCENT_2));
                    }
                }
                1 => {
                    ui.label(
                        RichText::new(t.setup_step_channel)
                            .font(semi(17.0))
                            .color(Color32::WHITE),
                    );
                    ui.add_space(4.0);
                    for (c, desc) in [
                        (Channel::Stable, t.stable_desc),
                        (Channel::Main, t.main_desc),
                    ] {
                        let on = self.cfg.channel == c;
                        let resp = egui::Frame::new()
                            .fill(if on {
                                Color32::from_rgba_unmultiplied(90, 60, 132, 120)
                            } else {
                                Color32::from_rgba_unmultiplied(14, 8, 24, 110)
                            })
                            .stroke(if on {
                                Stroke::new(1.5, ACCENT)
                            } else {
                                Stroke::new(1.0, Color32::from_white_alpha(24))
                            })
                            .corner_radius(CornerRadius::same(R_INNER))
                            .inner_margin(14)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                    ui.painter().circle_stroke(
                                        r.center(),
                                        8.0,
                                        Stroke::new(1.5, if on { ACCENT } else { MUTED }),
                                    );
                                    if on {
                                        ui.painter().circle_filled(r.center(), 4.5, ACCENT);
                                    }
                                    ui.label(
                                        RichText::new(channel_name(t, c))
                                            .font(semi(15.0))
                                            .color(Color32::WHITE),
                                    );
                                });
                                ui.label(RichText::new(desc).size(12.5).color(MUTED));
                            });
                        if resp
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.cfg.channel = c;
                        }
                        ui.add_space(6.0);
                    }
                }
                _ => {
                    ui.label(
                        RichText::new(t.setup_step_extras)
                            .font(semi(17.0))
                            .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    for (on, text) in [
                        (&mut self.setup.dlss, t.extra_dlss),
                        (&mut self.setup.fsr, t.extra_fsr),
                        (&mut self.setup.d3d12, t.extra_d3d12),
                    ] {
                        ui.horizontal(|ui| {
                            switch(ui, on);
                            ui.add(
                                egui::Label::new(RichText::new(text).size(13.5).color(TEXT)).wrap(),
                            );
                        });
                        ui.add_space(2.0);
                    }
                    ui.add_space(4.0);
                    ui.label(small(t.extras_note));
                    if self.cfg.channel == Channel::Main && install::cargo().is_none() {
                        ui.label(RichText::new(t.main_needs_tools).size(13.0).color(ACCENT_2));
                    }
                }
            }

            // Buttons at the bottom.
            let r = ui.max_rect();
            let last = self.setup.step == 2;
            let text = if last { t.finish } else { t.next };
            let w = button_width(ui, false, text, 44.0, Kind::Primary).max(150.0);
            let next = Rect::from_min_size(pos2(r.right() - w, r.bottom() - 44.0), vec2(w, 44.0));
            if button_in(
                ui,
                next,
                "setup-next",
                None,
                text,
                Kind::Primary,
                !self.busy(),
            )
            .clicked()
            {
                self.setup_next(&ctx);
            }
            if self.setup.step > 0 {
                let bw = button_width(ui, false, t.back, 44.0, Kind::Ghost);
                let back =
                    Rect::from_min_size(pos2(next.left() - bw - 8.0, next.top()), vec2(bw, 44.0));
                if button_in(ui, back, "setup-back", None, t.back, Kind::Ghost, true).clicked() {
                    self.setup.step -= 1;
                }
            }
        });
    }

    fn setup_next(&mut self, ctx: &egui::Context) {
        let t = self.t();
        match self.setup.step {
            0 => match &self.cfg.game_exe {
                Some(p)
                    if p.file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("game_scarlett_master.exe")) =>
                {
                    self.setup.step = 1
                }
                _ => self.setup.error = Some(t.wrong_file),
            },
            1 => self.setup.step = 2,
            _ => {
                let mut extras = Vec::new();
                if self.setup.d3d12 {
                    extras.push(vec!["get-d3d12".to_owned()]);
                }
                if self.setup.dlss {
                    extras.push(vec!["get-dlss".to_owned()]);
                }
                if self.setup.fsr {
                    extras.push(vec!["get-fsr".to_owned()]);
                }
                if let Some(pc) = self.pc()
                    && !game::settings_file().is_file()
                {
                    self.cfg.profile = pc.recommended();
                }
                self.cfg.set_up = true;
                self.cfg.save();
                let _ = game::write_settings(&self.cfg.game());
                let channel = self.cfg.channel;
                if channel == Channel::Main && install::cargo().is_none() {
                    self.screen = Screen::Updates;
                    self.start_tools(ctx);
                } else {
                    self.start_install(ctx, channel, extras);
                }
            }
        }
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn pick_game() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("game_scarlett_master.exe")
        .add_filter("game_scarlett_master.exe", &["exe"])
        .pick_file()
}
