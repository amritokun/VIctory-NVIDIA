//! Work done off the window's thread (downloads, builds, victory.exe's own commands), with
//! progress and output lines the window shows while it runs.

use std::io::{BufRead, BufReader, Read};

use eframe::egui;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Lines kept for the details view and the report.
const KEEP: usize = 400;

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Running,
    Done,
    Failed(String),
}

pub struct Job {
    pub title: String,
    pub step: String,
    /// 0..1 where it is known.
    pub progress: Option<f32>,
    pub lines: Vec<String>,
    pub state: State,
}

/// A job the window watches.
#[derive(Clone)]
pub struct Task(Arc<Mutex<Job>>);

impl Task {
    /// Runs `work` on its own thread. `ctx` is asked to repaint whenever something changes.
    pub fn spawn(
        title: impl Into<String>,
        ctx: &egui::Context,
        work: impl FnOnce(&Reporter) -> anyhow::Result<()> + Send + 'static,
    ) -> Self {
        let job = Arc::new(Mutex::new(Job {
            title: title.into(),
            step: String::new(),
            progress: None,
            lines: Vec::new(),
            state: State::Running,
        }));
        let reporter = Reporter {
            job: job.clone(),
            ctx: ctx.clone(),
        };
        std::thread::spawn(move || {
            let result = work(&reporter);
            let mut job = reporter.job.lock().unwrap();
            job.state = match result {
                Ok(()) => State::Done,
                Err(e) => {
                    let text = format!("{e:#}");
                    job.lines.push(format!("error: {text}"));
                    State::Failed(text)
                }
            };
            drop(job);
            reporter.ctx.request_repaint();
        });
        Task(job)
    }

    pub fn with<R>(&self, f: impl FnOnce(&Job) -> R) -> R {
        f(&self.0.lock().unwrap())
    }

    pub fn is_running(&self) -> bool {
        self.with(|j| j.state == State::Running)
    }
}

/// What the work uses to say how it goes.
pub struct Reporter {
    job: Arc<Mutex<Job>>,
    ctx: egui::Context,
}

impl Reporter {
    pub fn step(&self, step: impl Into<String>) {
        let step = step.into();
        self.line(format!("== {step}"));
        let mut job = self.job.lock().unwrap();
        job.step = step;
        job.progress = None;
        drop(job);
        self.ctx.request_repaint();
    }

    pub fn progress(&self, p: Option<f32>) {
        self.job.lock().unwrap().progress = p;
        self.ctx.request_repaint();
    }

    pub fn line(&self, line: impl Into<String>) {
        let mut job = self.job.lock().unwrap();
        job.lines.push(line.into());
        if job.lines.len() > KEEP {
            let extra = job.lines.len() - KEEP;
            job.lines.drain(..extra);
        }
        drop(job);
        self.ctx.request_repaint();
    }

    /// Runs a program, its output (both streams) going to the lines and to `on_line`.
    pub fn run(&self, cmd: &mut Command, mut on_line: impl FnMut(&str)) -> anyhow::Result<()> {
        no_window(cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| anyhow::anyhow!("could not start {:?}: {e}", cmd.get_program()))?;
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let pipe = |r: Box<dyn Read + Send>, tx: std::sync::mpsc::Sender<String>| {
            std::thread::spawn(move || {
                for line in BufReader::new(r).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            })
        };
        let a = pipe(Box::new(child.stdout.take().unwrap()), tx.clone());
        let b = pipe(Box::new(child.stderr.take().unwrap()), tx);
        for line in rx {
            on_line(&line);
            self.line(line);
        }
        let _ = (a.join(), b.join());
        let status = child.wait()?;
        anyhow::ensure!(
            status.success(),
            "{:?} ended with {status}",
            cmd.get_program()
        );
        Ok(())
    }
}

/// No console window for a program started from the launcher.
pub fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// A program's first output line, or nothing if it does not run.
pub fn output_line(program: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    no_window(&mut cmd);
    let out = cmd.stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(str::to_owned)
}
