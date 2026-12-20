//! Device I/O off the UI thread. One command at a time; each command opens the
//! mouse afresh (unplug / replug needs nothing special), except while a live
//! effect runs: then the mouse stays open (and locked) and every command uses it.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui;
use t50_control::backup;
use t50_control::device::Mouse;
use t50_proto::effects::{self, Effect, Inputs, Output};
use t50_proto::image::{Image, Settings, EDIT_LEN, FULL_LEN, STAGES};
use t50_proto::live;
use t50_proto::mem::{self, Frame, Status, Step};

/// Effect frame interval (the mouse's colours have 16 levels per channel; 20 fps is plenty).
const TICK: Duration = Duration::from_millis(50);
/// Every this many ticks all six stage colours are re-sent, so a DPI-button
/// stage change picks up the effect colour within ~0.4 s.
const ALL_STAGES_EVERY: u64 = 8;

pub enum Cmd {
    /// One pass over the editable area (settings + layer-1 key table).
    Read,
    /// `Mouse::write_settings`: re-read touched blocks, replay edits, back up, write, verify.
    Write { image: Box<Image>, base: Box<Settings>, edit: Box<Settings> },
    /// Full checked read saved to the backups folder.
    Backup,
    /// Send live frames once (lab). Nothing is saved.
    Live(Vec<Frame>),
    /// Start an effect (`stage` = active DPI stage) or stop it (`None`).
    Effect(Option<(Effect, u8)>),
    /// Reload the saved settings on the mouse (apply strobe), e.g. after lab frames.
    Restore,
    /// Status report only (active button group), polled while connected. Quiet.
    Status,
}

impl Cmd {
    /// Long commands mark the worker busy; live / effect / restore are instant.
    fn busy_text(&self) -> Option<&'static str> {
        match self {
            Cmd::Read => Some("Reading the mouse"),
            Cmd::Write { .. } => Some("Saving to the mouse"),
            Cmd::Backup => Some("Backing up"),
            Cmd::Live(_) | Cmd::Effect(_) | Cmd::Restore | Cmd::Status => None,
        }
    }
}

pub enum Reply {
    Loaded { image: Image, status: Status, pid: u16, ms: u128 },
    /// `image`: what is now on the mouse.
    Written { blocks: usize, backup: Option<PathBuf>, image: Image, ms: u128 },
    BackedUp(PathBuf),
    /// Live frames sent / saved lighting restored.
    LiveOk,
    /// The running effect ended (`Some` = because of this error).
    EffectStopped(Option<String>),
    /// Status poll result (`None` = the read failed; not worth a message).
    Status(Option<Status>),
    NotFound,
    Error(String),
}

pub struct Worker {
    tx: Option<Sender<Cmd>>,
    rx: Receiver<Reply>,
    busy: Option<&'static str>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn spawn(ctx: egui::Context) -> Worker {
        let (tx, cmd_rx) = channel::<Cmd>();
        let (reply_tx, rx) = channel::<Reply>();
        let thread = std::thread::Builder::new()
            .name("t50-device".into())
            .spawn(move || Engine::default().run(cmd_rx, reply_tx, ctx))
            .expect("device thread");
        Worker { tx: Some(tx), rx, busy: None, thread: Some(thread) }
    }

    pub fn busy(&self) -> Option<&'static str> {
        self.busy
    }

    /// Long commands are ignored while one is running (the UI greys its buttons out).
    pub fn send(&mut self, cmd: Cmd) {
        let busy = cmd.busy_text();
        if busy.is_some() && self.busy.is_some() {
            return;
        }
        if let Some(tx) = &self.tx {
            if tx.send(cmd).is_ok() && busy.is_some() {
                self.busy = busy;
            }
        }
    }

    pub fn poll(&mut self) -> Option<Reply> {
        let r = self.rx.try_recv().ok();
        if matches!(r, Some(Reply::Loaded { .. } | Reply::Written { .. } | Reply::BackedUp(_) | Reply::NotFound | Reply::Error(_))) {
            self.busy = None;
        }
        r
    }
}

impl Drop for Worker {
    /// Closing the channel ends the device thread, which restores the saved
    /// lighting if an effect was running. Wait for it so that happens before exit.
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Default)]
struct Engine {
    /// Open while an effect runs.
    held: Option<Mouse>,
    effect: Option<(Effect, u8, Instant)>,
    tick: u64,
    last: Option<Output>,
    cpu: CpuLoad,
}

impl Engine {
    fn run(mut self, cmds: Receiver<Cmd>, replies: Sender<Reply>, ctx: egui::Context) {
        loop {
            let cmd = if self.effect.is_some() {
                match cmds.recv_timeout(TICK) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match cmds.recv() {
                    Ok(c) => Some(c),
                    Err(_) => break,
                }
            };
            let mut reply = cmd.map(|c| self.handle(c));
            if self.effect.is_some() {
                if let Err(e) = self.step() {
                    self.stop_effect();
                    reply = Some(Reply::EffectStopped(Some(e.to_string())));
                }
            }
            if let Some(r) = reply {
                if replies.send(r).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        }
        self.stop_effect();
    }

    /// Runs `f` with the held mouse, or opens one for this command.
    fn with_mouse<T>(&mut self, f: impl FnOnce(&Mouse) -> std::io::Result<T>) -> Result<T, Reply> {
        let opened;
        let mouse = match &self.held {
            Some(m) => m,
            None => {
                opened = match Mouse::open() {
                    Ok(m) => m,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Reply::NotFound),
                    Err(e) => return Err(Reply::Error(format!("could not open the mouse: {e}"))),
                };
                &opened
            }
        };
        f(mouse).map_err(|e| {
            crate::log::line(format!("device: {e}"));
            Reply::Error(e.to_string())
        })
    }

    fn handle(&mut self, cmd: Cmd) -> Reply {
        let started = Instant::now();
        let result = match cmd {
            // Running already: swap the settings in place (sliders send many of these).
            Cmd::Effect(Some((effect, stage))) if self.held.is_some() && self.effect.is_some() => {
                let same_kind = self.effect.as_ref().is_some_and(|(e, _, _)| e.index() == effect.index());
                let start = self.effect.as_ref().map(|(_, _, t)| *t).filter(|_| same_kind).unwrap_or_else(Instant::now);
                self.effect = Some((effect, stage, start));
                self.last = None;
                return Reply::LiveOk;
            }
            Cmd::Effect(spec) => {
                self.stop_effect();
                if let Some((effect, stage)) = spec {
                    match Mouse::open() {
                        Ok(m) => {
                            crate::log::line(format!("effect start: {}", effect.name()));
                            self.held = Some(m);
                            self.effect = Some((effect, stage, Instant::now()));
                            return Reply::LiveOk;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Reply::NotFound,
                        Err(e) => return Reply::EffectStopped(Some(format!("could not open the mouse: {e}"))),
                    }
                }
                return Reply::EffectStopped(None);
            }
            Cmd::Live(frames) => self.with_mouse(|m| {
                for f in &frames {
                    m.run(&[Step::Set(*f)])?;
                }
                Ok(Reply::LiveOk)
            }),
            Cmd::Restore => self.with_mouse(|m| m.run(&mem::apply_plan()).map(|_| Reply::LiveOk)),
            Cmd::Read => self.with_mouse(|m| {
                let image = m.read_image(EDIT_LEN)?;
                let status = m.status()?;
                let ms = started.elapsed().as_millis();
                crate::log::line(format!("read PID {:04X}, plausible {}, {ms} ms", m.info.pid, image.plausible()));
                Ok(Reply::Loaded { image, status, pid: m.info.pid, ms })
            }),
            Cmd::Write { image, base, edit } => self.with_mouse(|m| {
                let out = m.write_settings(&image, &base, &edit, &mut |l| crate::log::line(l))?;
                let ms = started.elapsed().as_millis();
                crate::log::line(format!("write: {} block(s), {ms} ms", out.blocks));
                Ok(Reply::Written { blocks: out.blocks, backup: out.backup, image: out.image, ms })
            }),
            // Read only: leaves a running effect's frame state alone.
            Cmd::Status => {
                return match self.with_mouse(|m| m.status()) {
                    Ok(st) => Reply::Status(Some(st)),
                    Err(Reply::NotFound) => Reply::NotFound,
                    Err(_) => Reply::Status(None),
                };
            }
            Cmd::Backup => {
                self.with_mouse(|m| m.read_image_checked(FULL_LEN).and_then(|img| backup::save(&img, None)).map(Reply::BackedUp))
            }
        };
        // A write ends with apply, which reloads the saved lighting: redraw the effect fully.
        self.last = None;
        result.unwrap_or_else(|r| r)
    }

    /// One effect frame: sends only what changed, plus all stage colours every few ticks.
    fn step(&mut self) -> std::io::Result<()> {
        let (Some((effect, stage, started)), Some(mouse)) = (&self.effect, &self.held) else { return Ok(()) };
        let inputs = Inputs { cpu: self.cpu.sample() };
        let out = effects::render(effect, started.elapsed().as_millis() as u64, inputs);
        // `%` rather than `is_multiple_of` (needs Rust 1.87+; the user's toolchain may be older).
        #[allow(clippy::manual_is_multiple_of)]
        let refresh = self.tick % ALL_STAGES_EVERY == 0;
        let mut frames: Vec<Frame> = Vec::new();
        if refresh || self.last.map(|l| l.led) != Some(out.led) {
            frames.push(out.led.frame());
        }
        if refresh {
            frames.extend((0..STAGES as u8).map(|s| live::dpi_color_frame(s, out.color)));
        } else if self.last.map(|l| l.color) != Some(out.color) {
            frames.push(live::dpi_color_frame(*stage, out.color));
        }
        for f in &frames {
            mouse.run(&[Step::Set(*f)])?;
        }
        self.last = Some(out);
        self.tick += 1;
        Ok(())
    }

    /// Ends the effect and reloads the saved lighting.
    fn stop_effect(&mut self) {
        if self.effect.take().is_some() {
            crate::log::line("effect stop");
        }
        if let Some(m) = self.held.take() {
            let _ = m.run(&mem::apply_plan());
        }
        self.last = None;
        self.tick = 0;
    }
}

/// System-wide CPU load from `GetSystemTimes`, sampled at most twice a second.
#[derive(Default)]
struct CpuLoad {
    prev: Option<(u64, u64)>,
    at: Option<Instant>,
    value: f32,
}

impl CpuLoad {
    fn sample(&mut self) -> f32 {
        if self.at.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
            return self.value;
        }
        self.at = Some(Instant::now());
        if let Some((idle, total)) = system_times() {
            if let Some((pi, pt)) = self.prev {
                let (di, dt) = (idle.saturating_sub(pi), total.saturating_sub(pt));
                if dt > 0 {
                    let now = 1.0 - di as f32 / dt as f32;
                    // Light smoothing so the colour does not flicker.
                    self.value = self.value * 0.5 + now.clamp(0.0, 1.0) * 0.5;
                }
            }
            self.prev = Some((idle, total));
        }
        self.value
    }
}

/// (idle, kernel + user) in 100 ns units.
#[cfg(any(windows, feature = "check-win"))]
fn system_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 3];
    let [idle, kernel, user] = &mut t;
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let v = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    // Kernel time includes idle time.
    Some((v(&t[0]), v(&t[1]) + v(&t[2])))
}

#[cfg(not(any(windows, feature = "check-win")))]
fn system_times() -> Option<(u64, u64)> {
    None
}
