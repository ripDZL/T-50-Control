//! The window: header (mouse + Apply), page menu, pages, status bar.
//! Edits live in `edit`; `base` is what the mouse held when last read.
//! Apply sends both to the worker, which replays only the edited fields.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Ui};
use t50_proto::button::{self, Button};
use t50_proto::effects::{Effect, Rgb};
use t50_proto::image::{self, Image, Led, Settings, STAGES};
use t50_proto::live::{self, LiveLed};
use t50_proto::keytable::{self, KeyAction, MEDIA_CODE};
use t50_proto::mem::Status;
use t50_proto::{dpi, image::polling_hz};

use crate::store::{Renderer, Store};
use crate::theme::{self, pal, Page, ThemeId, UiFont};
use crate::worker::{Cmd, Reply, Worker};

/// Hardware positions shown (the T-50 has 9 buttons; 10-12 exist in memory only).
const SHOWN_BUTTONS: usize = 9;
/// Button picker columns (every assignable code appears once; test `groups_cover_assignable_codes`).
const BUTTON_GROUPS: &[(&str, &[u8])] = &[
    ("Mouse", &[0x01, 0x02, 0x03, 0x04, 0x05, 0x08, 0x09, 0x07, 0x00]),
    ("DPI, lighting, profiles", &[0x06, 0x0B, 0x0C, 0x10, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A]),
];
const RETRY: Duration = Duration::from_secs(3);
const STATUS_POLL: Duration = Duration::from_secs(2);
/// Project links (About card).
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new/choose");
/// Sidebar logo ("Open Core", made by tools/brand/brand.py).
const LOGO: &[u8] = include_bytes!("../res/t50-logo.png");

#[derive(PartialEq)]
enum Conn {
    Searching,
    Missing,
    Ready,
}

struct Device {
    /// Full image as last read (settings area refreshed after each write).
    image: Image,
    base: Settings,
    status: Status,
    pid: u16,
}

pub struct App {
    /// `--demo`: built-in image, no device I/O.
    demo: bool,
    worker: Worker,
    store: Store,
    page: Page,
    conn: Conn,
    /// A read came back implausible: stop retrying on a timer until Reload.
    halted: bool,
    last_try: Instant,
    dev: Option<Device>,
    edit: Option<Settings>,
    msg: String,
    msg_error: bool,
    backups: Option<Vec<(PathBuf, u64, u64)>>,
    /// Effect being edited on the Effects page / the one running on the mouse.
    effect: Effect,
    running: Option<Effect>,
    lab: LiveLed,
    lab_color: Rgb,
    lab_auto: bool,
    /// Windows pointer settings (None off Windows or if unreadable).
    pointer: Option<crate::sys::Pointer>,
    /// Buttons page: position picked on the diagram / row hovered last frame (lights its marker).
    button_focus: Option<usize>,
    button_hover: Option<usize>,
    /// Buttons page: group shown (0 = A, 1 = B); follows the mouse's active group
    /// until the page has unsaved edits.
    group: usize,
    /// Last status poll (active button group).
    status_polled: Instant,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let args: Vec<String> = std::env::args().collect();
        let demo = args.iter().any(|a| a == "--demo");
        let mut store = Store::load();
        for a in &args {
            if let Some(t) = a.strip_prefix("--theme=").and_then(ThemeId::from_arg) {
                store.theme = t;
            }
        }
        theme::apply(ctx, store.theme, store.font);
        let mut worker = Worker::spawn(ctx.clone());
        if !demo {
            worker.send(Cmd::Read);
        }
        let page = args.iter().find_map(|a| a.strip_prefix("--tab=").and_then(Page::from_arg)).unwrap_or(Page::Dpi);
        let mut app = App {
            demo,
            worker,
            store,
            page,
            conn: Conn::Searching,
            halted: false,
            last_try: Instant::now(),
            dev: None,
            edit: None,
            msg: "Looking for the mouse".into(),
            msg_error: false,
            backups: None,
            effect: Effect::default_for(0, [[255; 3]; 6]),
            running: None,
            button_focus: None,
            button_hover: None,
            group: 0,
            status_polled: Instant::now(),
            lab: LiveLed::solid(7),
            lab_color: [255, 0, 0],
            lab_auto: false,
            pointer: crate::sys::pointer(),
        };
        if demo {
            let image = Image::new(crate::demo::IMAGE.to_vec()).expect("demo image");
            let mut base = image.settings();
            // The dump has the LEDs off; show an effect so the Lighting page has something to edit.
            base.led.set_effect(Some(3));
            // Factory mode button (profile loop) in both groups; the dump's were user changes.
            for g in 0..image::GROUPS {
                base.buttons[g][8].code = PROFILE_LOOP;
            }
            app.dev = Some(Device { image, base, status: Status([7, 0, 0x6A, 0x09, 0x4A, 0, 0x03, 0x2B]), pid: 0x1440 });
            app.edit = Some(base);
            app.conn = Conn::Ready;
            app.msg = "Demo mode: built-in memory image, nothing is sent to a mouse".into();
        }
        app
    }

    fn say(&mut self, text: impl Into<String>, error: bool) {
        self.msg = text.into();
        self.msg_error = error;
        crate::log::line(&self.msg);
    }

    fn dirty(&self) -> bool {
        matches!((&self.dev, &self.edit), (Some(d), Some(e)) if d.base != *e)
    }

    fn page_dirty(&self, page: Page) -> bool {
        let (Some(d), Some(e)) = (&self.dev, &self.edit) else { return false };
        let b = &d.base;
        match page {
            Page::Dpi => {
                b.dpi_codes != e.dpi_codes
                    || b.dpi_enabled != e.dpi_enabled
                    || b.dpi_level != e.dpi_level
                    || b.dpi_colors != e.dpi_colors
                    || b.polling != e.polling
                    || b.fire_time != e.fire_time
            }
            Page::Buttons => b.buttons != e.buttons || b.actions != e.actions,
            Page::Lighting => b.led != e.led || b.user_colors != e.user_colors,
            Page::Effects | Page::Backups | Page::Settings => false,
        }
    }

    /// Reasons Apply would be refused (checked before anything is sent).
    fn problems(e: &Settings) -> Option<&'static str> {
        if !e.buttons[0][..SHOWN_BUTTONS].iter().any(|b| b.code == 0x01) {
            return Some("Keep at least one button on Left click in group A.");
        }
        if !e.buttons[1][..SHOWN_BUTTONS].iter().any(|b| b.code == 0x01) {
            return Some("Keep at least one button on Left click in group B.");
        }
        if !e.dpi_enabled.iter().any(|on| *on) {
            return Some("Keep at least one DPI stage on.");
        }
        if !e.dpi_enabled[e.dpi_level as usize] {
            return Some("The active DPI stage is switched off.");
        }
        None
    }

    fn poll_device(&mut self) {
        if self.demo {
            return;
        }
        while let Some(reply) = self.worker.poll() {
            match reply {
                Reply::Loaded { image, status, pid, ms } => {
                    if !image.plausible() {
                        self.conn = Conn::Missing;
                        self.halted = true;
                        self.dev = None;
                        self.edit = None;
                        self.say("The read looked wrong (bad header); nothing was written. Close other mouse software, then press Reload.", true);
                        continue;
                    }
                    let base = image.settings();
                    self.edit = Some(base);
                    self.group = active_group(&status);
                    self.dev = Some(Device { image, base, status, pid });
                    self.conn = Conn::Ready;
                    self.say(format!("Connected (PID {pid:04X}), read in {:.1} s", ms as f32 / 1000.0), false);
                }
                Reply::Written { blocks, backup, image, ms } => {
                    if let Some(d) = &mut self.dev {
                        d.image = image;
                        d.base = d.image.settings();
                        self.edit = Some(d.base);
                    }
                    self.backups = None;
                    let secs = ms as f32 / 1000.0;
                    match (blocks, backup) {
                        (0, _) => self.say("Nothing to save: the mouse already has these settings.", false),
                        (n, Some(p)) => self.say(
                            format!("Saved in {secs:.1} s ({n} block{} verified). Backup: {}", if n == 1 { "" } else { "s" }, file_name(&p)),
                            false,
                        ),
                        (n, None) => self.say(format!("Saved in {secs:.1} s ({n} blocks)."), false),
                    }
                }
                Reply::BackedUp(p) => {
                    self.backups = None;
                    self.say(format!("Backup saved: {}", file_name(&p)), false);
                }
                Reply::NotFound => {
                    let was = self.conn == Conn::Ready;
                    self.conn = Conn::Missing;
                    self.dev = None;
                    self.edit = None;
                    if was || self.msg.starts_with("Looking") {
                        self.say("No T-50 found. Plug it in; T-50 Control keeps looking.", false);
                    }
                }
                Reply::LiveOk => {}
                Reply::Status(Some(st)) => {
                    let follow = !self.page_dirty(Page::Buttons);
                    if let Some(d) = &mut self.dev {
                        if active_group(&d.status) != active_group(&st) && follow {
                            self.group = active_group(&st);
                        }
                        d.status = st;
                    }
                }
                Reply::Status(None) => {}
                Reply::EffectStopped(err) => {
                    self.running = None;
                    match err {
                        Some(e) => self.say(format!("Effect stopped: {e}"), true),
                        None => self.say("Effect stopped; the saved lighting is back.", false),
                    }
                }
                Reply::Error(e) => self.say(e, true),
            }
            self.last_try = Instant::now();
        }
        if self.conn != Conn::Ready && !self.halted && self.worker.busy().is_none() && self.last_try.elapsed() >= RETRY {
            self.last_try = Instant::now();
            self.worker.send(Cmd::Read);
        }
    }

    fn apply(&mut self) {
        let (Some(d), Some(e)) = (&self.dev, &self.edit) else { return };
        if let Some(p) = Self::problems(e) {
            self.say(p, true);
            return;
        }
        if self.demo {
            let e = *e;
            if let Some(d) = &mut self.dev {
                d.base = e;
            }
            self.say("Demo mode: changes kept in memory only.", false);
            return;
        }
        self.worker.send(Cmd::Write { image: Box::new(d.image.clone()), base: Box::new(d.base), edit: Box::new(*e) });
    }
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// GPU renderer (eframe + OpenGL); the software renderer calls the same two methods.
impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.input_hook(raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }
}

impl App {
    /// Keeps the font atlas small (2048 is plenty for this UI).
    pub fn input_hook(&mut self, raw_input: &mut egui::RawInput) {
        raw_input.max_texture_side = Some(raw_input.max_texture_side.map_or(2048, |m| m.min(2048)));
    }

    /// One UI frame.
    pub fn frame(&mut self, ctx: &egui::Context) {
        self.poll_device();
        if self.conn != Conn::Ready || self.worker.busy().is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if !self.demo {
            // The mode button under the mouse switches button groups: keep the page in step.
            if self.status_polled.elapsed() >= STATUS_POLL {
                self.status_polled = Instant::now();
                self.worker.send(Cmd::Status);
            }
            ctx.request_repaint_after(STATUS_POLL);
        }
        egui::TopBottomPanel::top("top").frame(theme::chrome_frame(egui::Margin::symmetric(16, 8))).show(ctx, |ui| self.header(ui));
        egui::TopBottomPanel::bottom("status").frame(theme::chrome_frame(egui::Margin::symmetric(16, 5))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let busy = self.worker.busy().map(|b| format!("{b}..."));
                theme::status_line(ui, busy.as_deref().unwrap_or(&self.msg), busy.is_none() && self.msg_error);
            });
        });
        egui::SidePanel::left("nav").resizable(false).exact_width(196.0).frame(theme::chrome_frame(egui::Margin::symmetric(10, 14))).show(ctx, |ui| {
            let mut page = self.page;
            let ready = self.conn == Conn::Ready;
            theme::nav(ui, &mut page, |p| self.page_dirty(p), |p| ready || matches!(p, Page::Backups | Page::Settings));
            self.page = page;
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).small().color(pal().muted));
                ui.label(theme::strong("T-50 Control"));
                ui.add_space(6.0);
                // The logo fills the sidebar's width (square, rounded by the artwork itself).
                let side = ui.available_width().min(176.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                crate::picture::paint(ui, "t50-logo", LOGO, rect);
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().bg).inner_margin(egui::Margin::symmetric(24, 18))).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| self.page_ui(ui));
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        let p = pal();
        let busy = self.worker.busy().is_some();
        ui.horizontal(|ui| {
            let (color, state) = match self.conn {
                Conn::Ready => (p.accent, "Connected"),
                Conn::Searching => (p.muted, "Looking..."),
                Conn::Missing => (p.disabled, "Not connected"),
            };
            theme::pill(ui, color, "ZELOTES T-50", state, false);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = self.conn == Conn::Ready && !busy;
                if theme::primary_button(ui, ready && self.dirty(), "Apply").on_hover_text("Write the changes to the mouse (a backup is saved first)").clicked() {
                    self.apply();
                }
                if ui.add_enabled(ready && self.dirty(), egui::Button::new("Revert")).clicked() {
                    self.edit = self.dev.as_ref().map(|d| d.base);
                    self.say("Changes discarded.", false);
                }
                if ui.add_enabled(!busy, egui::Button::new("Reload")).on_hover_text("Read the mouse again (discards unsaved changes)").clicked() {
                    self.halted = false;
                    self.worker.send(Cmd::Read);
                }
                if self.dirty() {
                    ui.label(RichText::new("Unsaved changes").color(p.unsaved));
                }
            });
        });
    }

    fn page_ui(&mut self, ui: &mut Ui) {
        match self.page {
            Page::Backups => return self.backups_page(ui),
            Page::Settings => return self.settings_page(ui),
            _ => {}
        }
        if self.conn != Conn::Ready || self.edit.is_none() {
            return no_mouse(ui, self.conn == Conn::Searching);
        }
        match self.page {
            Page::Dpi => self.dpi_page(ui),
            Page::Buttons => self.buttons_page(ui),
            Page::Lighting => self.lighting_page(ui),
            Page::Effects => self.effects_page(ui),
            _ => {}
        }
    }
}

fn no_mouse(ui: &mut Ui, searching: bool) {
    let p = pal();
    ui.add_space(60.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(if searching { "Looking for the mouse" } else { "Plug in your T-50" }).text_style(egui::TextStyle::Heading).color(p.text));
        ui.label(RichText::new("Connect the ZELOTES T-50 by USB. T-50 Control finds it on its own; close the official Gaming Mouse software first.").color(p.muted));
    });
}

/// Colour swatch editor for one stored colour (nibbles R, G, B; 0 = full).
fn colour_edit(ui: &mut Ui, nibbles: &mut [u8; 3]) -> bool {
    let mut rgb = nibbles.map(image::nibble_to_channel);
    let r = egui::color_picker::color_edit_button_srgb(ui, &mut rgb);
    if r.changed() {
        let q = rgb.map(image::channel_to_nibble);
        if q != *nibbles {
            *nibbles = q;
            return true;
        }
    }
    false
}

fn swatch_text(n: [u8; 3]) -> String {
    let c = n.map(image::nibble_to_channel);
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Device pages.
impl App {
    fn dpi_page(&mut self, ui: &mut Ui) {
        theme::page_header(ui, "DPI & polling", "Six DPI stages. The mouse's DPI button steps through the stages that are on.");
        let Some(e) = self.edit.as_mut() else { return };
        theme::card(ui, |ui| {
            theme::section(ui, "Stages");
            theme::help(ui, "Active = the stage the mouse uses now. Colours are what the mouse's DPI light shows for each stage.");
            ui.add_space(6.0);
            egui::Grid::new("stages").num_columns(5).spacing([18.0, 10.0]).show(ui, |ui| {
                ui.label(theme::strong("Stage"));
                ui.label(theme::strong("On"));
                ui.label(theme::strong("DPI"));
                ui.label("");
                ui.label(theme::strong("Colour"));
                ui.end_row();
                for st in 0..STAGES {
                    ui.radio_value(&mut e.dpi_level, st as u8, format!("{}", st + 1)).on_hover_text("Make this the active stage");
                    theme::switch(ui, &mut e.dpi_enabled[st]);
                    let code = e.dpi_codes[st];
                    let mut idx = dpi::TABLE.iter().position(|(c, _)| *c == code).unwrap_or(0);
                    let slider = egui::Slider::new(&mut idx, 0..=dpi::TABLE.len() - 1).show_value(false);
                    if ui.add_sized([theme::setting_slider_width(ui).min(320.0), 22.0], slider).changed() {
                        e.dpi_codes[st] = dpi::TABLE[idx].0;
                    }
                    let shown = dpi::dpi_of(e.dpi_codes[st]).map(|d| format!("{d} DPI")).unwrap_or(format!("code {code}"));
                    ui.label(RichText::new(shown).color(pal().text_body));
                    ui.horizontal(|ui| {
                        colour_edit(ui, &mut e.dpi_colors[st]);
                        ui.label(RichText::new(swatch_text(e.dpi_colors[st])).small().color(pal().muted));
                    });
                    ui.end_row();
                }
            });
            if !e.dpi_enabled[e.dpi_level as usize] {
                theme::note(ui, "The active stage is off: turn it on or pick another active stage.");
            }
        });
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::setting(ui, "Polling rate", "How often the mouse reports to the PC.", |ui| {
                for hz in [125u16, 250, 500, 1000] {
                    let raw = image::polling_raw(hz).unwrap_or(0);
                    if ui.selectable_label(e.polling == raw, format!("{hz} Hz")).clicked() {
                        e.polling = raw;
                    }
                }
                if polling_hz(e.polling).is_none() {
                    ui.label(RichText::new(format!("(mouse has raw value {})", e.polling)).color(pal().muted));
                }
            });
            ui.add_space(8.0);
            theme::setting(ui, "Fire interval", "For Rapid fire and Double click buttons (0-300).", |ui| {
                ui.add(egui::DragValue::new(&mut e.fire_time).range(0..=300));
            });
        });
        self.pointer_card(ui);
    }

    /// Windows settings, applied at once (not part of Apply / the mouse).
    fn pointer_card(&mut self, ui: &mut Ui) {
        let Some(mut p) = self.pointer else { return };
        let before = p;
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section(ui, "Windows pointer");
            theme::help(ui, "Windows settings for every mouse (the official software's Sensitivity and Scroll speed). They change at once.");
            ui.add_space(4.0);
            let w = theme::setting_slider_width(ui);
            theme::setting(ui, "Pointer speed", "Windows default 10.", |ui| {
                ui.spacing_mut().slider_width = w;
                ui.add(egui::Slider::new(&mut p.speed, 1..=20));
            });
            theme::setting(ui, "Scroll lines", "Lines per wheel notch. Windows default 3.", |ui| {
                ui.spacing_mut().slider_width = w;
                if p.scroll_lines > 100 {
                    ui.label("One screen at a time");
                    if ui.button("Use lines").clicked() {
                        p.scroll_lines = 3;
                    }
                } else {
                    ui.add(egui::Slider::new(&mut p.scroll_lines, 1..=20));
                }
            });
            theme::setting(ui, "Enhance pointer precision", "Windows acceleration. Most players turn it off.", |ui| {
                let mut on = p.precision();
                if theme::switch(ui, &mut on).changed() {
                    p.accel = crate::sys::precision_accel(p.accel, on);
                }
            });
        });
        if p != before {
            let ok = (p.speed == before.speed || crate::sys::set_pointer_speed(p.speed))
                && (p.scroll_lines == before.scroll_lines || crate::sys::set_scroll_lines(p.scroll_lines))
                && (p.accel == before.accel || crate::sys::set_pointer_accel(p.accel));
            if ok {
                self.pointer = Some(p);
            } else {
                self.pointer = crate::sys::pointer();
                self.say("Windows refused the pointer setting.", true);
            }
        }
    }

    fn buttons_page(&mut self, ui: &mut Ui) {
        theme::page_header(ui, "Buttons", "What each button does. Keyboard keys and macros are shown but not editable yet.");
        let Some(d) = self.dev.as_ref() else { return };
        let Some(e) = self.edit.as_mut() else { return };
        let focus = &mut self.button_focus;
        let hover = &mut self.button_hover;
        let active = active_group(&d.status);
        let g = &mut self.group;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in GROUP_NAMES.iter().enumerate() {
                    let text = if i == active { format!("{name}, active") } else { name.to_string() };
                    ui.selectable_value(g, i, text);
                }
            });
            theme::help(ui, "The mode button under the mouse (button 9) switches groups; the light flashes red for A, blue for B. Each group has its own buttons.");
            ui.add_space(6.0);
            let g = *g;
            ui.horizontal_top(|ui| {
                let labels: Vec<String> = (1..=SHOWN_BUTTONS).map(|pos| describe_edit(e, g, pos)).collect();
                let active: Vec<usize> = focus.iter().chain(hover.iter()).copied().collect();
                let ev = crate::mousemap::show(ui, egui::vec2(266.0, 382.0), &active, &labels);
                if let Some(pos) = ev.clicked {
                    *focus = if *focus == Some(pos) { None } else { Some(pos) };
                }
                let marker_hover = ev.hovered;
                *hover = None;
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    egui::Grid::new("buttons").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                        for pos in 1..=SHOWN_BUTTONS {
                            let lit = *focus == Some(pos) || marker_hover == Some(pos);
                            let name = RichText::new(format!("Button {pos}")).strong().color(if lit { pal().accent } else { pal().text });
                            let label = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
                            if label.clicked() {
                                *focus = if *focus == Some(pos) { None } else { Some(pos) };
                            }
                            let current = describe_edit(e, g, pos);
                            let b = &mut e.buttons[g][pos - 1];
                            let actions = &mut e.actions;
                            // All choices at once, in columns (one long list hid the media keys below the fold).
                            egui::ComboBox::from_id_salt(("btn", g, pos)).width(240.0).height(560.0).selected_text(current).show_ui(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal_top(|ui| {
                                    for (title, codes) in BUTTON_GROUPS {
                                        ui.vertical(|ui| {
                                            ui.set_min_width(150.0);
                                            ui.label(RichText::new(*title).small().color(pal().muted));
                                            for code in *codes {
                                                ui.selectable_value(&mut b.code, *code, button::label(*code));
                                            }
                                        });
                                    }
                                    // Media keys need the key-action table (always read by the app).
                                    if let Some(acts) = actions.as_mut().map(|a| &mut a[g]) {
                                        ui.vertical(|ui| {
                                            ui.set_min_width(150.0);
                                            ui.label(RichText::new("Media").small().color(pal().muted));
                                            for (usage, label) in keytable::MEDIA {
                                                let on = b.code == MEDIA_CODE && acts[pos - 1].consumer() == *usage;
                                                if ui.selectable_label(on, *label).clicked() {
                                                    b.code = MEDIA_CODE;
                                                    acts[pos - 1] = KeyAction::media(*usage, acts[pos - 1]);
                                                }
                                            }
                                        });
                                    }
                                });
                            });
                            // Pointer anywhere on the row (name or picker) lights the marker next frame.
                            if ui.rect_contains_pointer(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), label.rect.y_range())) {
                                *hover = Some(pos);
                            }
                            ui.end_row();
                        }
                    });
                    theme::help(ui, "Numbers match the drawing. Click a number or a button name to mark it.");
                    if !e.buttons[g][..SHOWN_BUTTONS].iter().any(|b| b.code == 0x01) {
                        theme::note(ui, "No button in this group is set to Left click. Apply is blocked until one is.");
                    }
                    if e.buttons[g][8].code != PROFILE_LOOP {
                        theme::note(
                            ui,
                            "Button 9 (the mode button under the mouse) isn't Profile loop in this group. If you switch groups with it, set it back to Profile loop.",
                        );
                    }
                });
            });
        });
        for layer in image::GROUPS..image::LAYERS {
            let btns = d.image.layer_buttons(layer);
            if btns.iter().all(|b| b.code == 0) {
                continue;
            }
            ui.add_space(12.0);
            theme::card(ui, |ui| {
                theme::section(ui, &format!("Layer {} (read only)", layer + 1));
                theme::help(ui, "Stored on the mouse but not used by the T-50's two groups.");
                ui.add_space(4.0);
                egui::Grid::new(("layer", layer)).num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                    for (i, b) in btns.iter().enumerate().take(SHOWN_BUTTONS) {
                        ui.label(format!("Button {}", i + 1));
                        ui.label(RichText::new(describe(&d.image, layer, i + 1, *b)).color(pal().text_body));
                        ui.end_row();
                    }
                });
            });
        }
    }

    fn lighting_page(&mut self, ui: &mut Ui) {
        theme::page_header(ui, "Lighting", "Effect names from the official software. Apply, then watch the mouse.");
        let Some(e) = self.edit.as_mut() else { return };
        theme::card(ui, |ui| {
            let w = theme::setting_slider_width(ui);
            theme::setting(ui, "Effect", "Off is stored as speed 7, as the official software does.", |ui| {
                let shown = match e.led.effect() {
                    None => "Off".to_string(),
                    Some(t) => image::EFFECTS.get(t as usize).map(|n| n.to_string()).unwrap_or(format!("Mode {t} (unknown)")),
                };
                // Two columns: one list of 14 does not fit below the box.
                egui::ComboBox::from_id_salt("effect").width(220.0).height(560.0).selected_text(shown).show_ui(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let choices: Vec<(Option<u8>, &str)> =
                        std::iter::once((None, "Off")).chain(image::EFFECTS.iter().enumerate().map(|(t, n)| (Some(t as u8), *n))).collect();
                    let (left, right) = choices.split_at(choices.len().div_ceil(2));
                    ui.horizontal_top(|ui| {
                        for column in [left, right] {
                            ui.vertical(|ui| {
                                ui.set_min_width(170.0);
                                for (effect, name) in column {
                                    if ui.selectable_label(e.led.effect() == *effect, *name).clicked() {
                                        e.led.set_effect(*effect);
                                    }
                                }
                            });
                        }
                    });
                });
            });
            // Controls follow the official software: each effect uses only some of them.
            let fx = e.led.effect();
            let speed_on = fx.is_some_and(Led::uses_speed);
            let bright_on = fx.is_some_and(Led::uses_brightness);
            theme::setting(ui, "Speed", if speed_on { "0-5 (official default 2)." } else { "Not used by this effect." }, |ui| {
                ui.spacing_mut().slider_width = w;
                let mut v = e.led.speed.min(5);
                if ui.add_enabled(speed_on, egui::Slider::new(&mut v, 0..=5)).changed() {
                    e.led.speed = v;
                }
            });
            theme::setting(ui, "Brightness", if bright_on { "0-7 (official default 4)." } else { "Not used by this effect." }, |ui| {
                ui.spacing_mut().slider_width = w;
                ui.add_enabled(bright_on, egui::Slider::new(&mut e.led.brightness, 0..=7));
            });
            if bright_on && e.led.brightness == 0 {
                theme::note(ui, "Brightness 0 may leave the lights dark.");
            }
            let dirs = fx.map(Led::directions).unwrap_or(&[]);
            if !dirs.is_empty() {
                theme::setting(ui, "Direction", "Which way the light flows.", |ui| {
                    for d in dirs {
                        ui.selectable_value(&mut e.led.direction, *d, image::DIRECTIONS[*d as usize]);
                    }
                });
            }
            if fx.is_some_and(Led::uses_symmetry) {
                theme::setting(ui, "Symmetry", "Mirror the flow on both sides.", |ui| {
                    theme::switch(ui, &mut e.led.symmetry);
                });
            }
            theme::setting(ui, "Colours in cycle", "Which of the 7 colours a cycling effect uses.", |ui| {
                for i in 0..7 {
                    let mut on = e.led.cycle_mask & (1 << i) != 0;
                    if ui.selectable_label(on, format!("{}", i + 1)).clicked() {
                        on = !on;
                        e.led.cycle_mask = (e.led.cycle_mask & !(1 << i)) | (on as u8) << i;
                    }
                }
            });
        });
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section(ui, "Effect colours");
            theme::help(ui, "Colours 1-6 used by the lighting effects (the mouse stores 4 bits per channel).");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (i, c) in e.user_colors.iter_mut().enumerate() {
                    ui.label(format!("{}", i + 1));
                    colour_edit(ui, c);
                    ui.add_space(10.0);
                }
            });
        });
    }
}

/// Group names as on the mouse's light (official software: Office / Game).
const GROUP_NAMES: [&str; image::GROUPS] = ["Group A (red)", "Group B (blue)"];
/// Firmware code of "Profile loop" (the mode button's factory function).
const PROFILE_LOOP: u8 = 0x16;

/// Button group the mouse uses now (status byte 6 bits 2-3; groups beyond B shown as A).
fn active_group(st: &Status) -> usize {
    (st.profile() as usize).min(image::GROUPS - 1)
}

/// Function name for an edited button of group `g` (payload from the edited key-action entry).
fn describe_edit(e: &Settings, g: usize, pos: usize) -> String {
    let b = e.buttons[g][pos - 1];
    match (b.code, e.actions.as_ref().map(|a| &a[g])) {
        (MEDIA_CODE, Some(a)) => keytable::media_label(a[pos - 1].consumer())
            .map(|l| format!("Media: {l}"))
            .unwrap_or(format!("Media: usage {:#05x}", a[pos - 1].consumer())),
        (0x0D | 0x0E, Some(a)) if a[pos - 1].key() == 0xFF => format!("{} (none set)", button::label(b.code)),
        (0x0D | 0x0E, Some(a)) => format!("{} (key {:#04x})", button::label(b.code), a[pos - 1].key()),
        (0x1E | 0x1F, Some(a)) => format!("{} at {:#05x}", button::label(b.code), a[pos - 1].macro_addr()),
        _ => button::label(b.code).to_string(),
    }
}

/// 8-bit colour button.
fn rgb_edit(ui: &mut Ui, c: &mut Rgb) -> bool {
    egui::color_picker::color_edit_button_srgb(ui, c).changed()
}

/// Seconds slider for a period stored in ms.
fn seconds(ui: &mut Ui, ms: &mut u32, range: std::ops::RangeInclusive<f32>) {
    let mut s = *ms as f32 / 1000.0;
    if ui.add(egui::Slider::new(&mut s, range).suffix(" s").max_decimals(2)).changed() {
        *ms = (s * 1000.0).round() as u32;
    }
}

/// Labels for raw firmware modes in the lab (0-11 official, 13 used by the hidden music page).
fn raw_mode_label(m: u8) -> String {
    match m {
        0..=11 => format!("{m} {}", image::EFFECTS[m as usize]),
        13 => "13 (music page only)".to_string(),
        _ => format!("{m} (unknown)"),
    }
}

/// Effects page: app-driven effects and the live lab. Live frames only, nothing saved.
impl App {
    fn effects_page(&mut self, ui: &mut Ui) {
        theme::page_header(
            ui,
            "Effects",
            "Run by T-50 Control while it is open. Nothing is saved to the mouse.",
        );
        let stage = self.dev.as_ref().map(|d| d.base.dpi_level).unwrap_or(0);
        let user: [Rgb; 6] = self.dev.as_ref().map(|d| d.base.user_colors.map(|n| n.map(image::nibble_to_channel))).unwrap_or([[255; 3]; 6]);
        let w = theme::setting_slider_width(ui);
        let mut start = false;
        let mut stop = false;
        theme::card(ui, |ui| {
            theme::section(ui, "Effect");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (i, name) in Effect::NAMES.iter().enumerate() {
                    if ui.selectable_label(self.effect.index() == i, *name).clicked() && self.effect.index() != i {
                        self.effect = Effect::default_for(i, user);
                    }
                }
            });
            ui.add_space(8.0);
            match &mut self.effect {
                Effect::Rainbow { period_ms, brightness } => {
                    theme::setting(ui, "Cycle time", "One trip around the colour wheel.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        seconds(ui, period_ms, 1.0..=30.0);
                    });
                    theme::setting(ui, "Brightness", "0-7.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        ui.add(egui::Slider::new(brightness, 0..=7));
                    });
                }
                Effect::Breathe { color, period_ms } => {
                    theme::setting(ui, "Colour", "", |ui| {
                        rgb_edit(ui, color);
                    });
                    theme::setting(ui, "Breath time", "One fade in and out.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        seconds(ui, period_ms, 1.0..=12.0);
                    });
                }
                Effect::Cycle { colors, count, hold_ms, brightness } => {
                    theme::setting(ui, "Colours", "Starts from the mouse's effect colours.", |ui| {
                        for c in colors.iter_mut().take(*count as usize) {
                            rgb_edit(ui, c);
                        }
                    });
                    theme::setting(ui, "How many", "", |ui| {
                        ui.add(egui::Slider::new(count, 1..=6));
                    });
                    theme::setting(ui, "Hold", "Time on each colour.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        seconds(ui, hold_ms, 0.1..=10.0);
                    });
                    theme::setting(ui, "Brightness", "0-7.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        ui.add(egui::Slider::new(brightness, 0..=7));
                    });
                }
                Effect::Strobe { color, period_ms } => {
                    theme::setting(ui, "Colour", "", |ui| {
                        rgb_edit(ui, color);
                    });
                    theme::setting(ui, "Flash time", "One on + off.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        seconds(ui, period_ms, 0.1..=3.0);
                    });
                }
                Effect::CpuLoad { brightness } => {
                    theme::help(ui, "Green when the PC is idle, yellow at half load, red when it is busy.");
                    theme::setting(ui, "Brightness", "0-7.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        ui.add(egui::Slider::new(brightness, 0..=7));
                    });
                }
                Effect::Chase { color, period_ms, brightness } => {
                    theme::note(ui, "Experimental: lights one LED at a time using the LED mask from the official music page. Tell me what the mouse does.");
                    theme::setting(ui, "Colour", "", |ui| {
                        rgb_edit(ui, color);
                    });
                    theme::setting(ui, "Lap time", "", |ui| {
                        ui.spacing_mut().slider_width = w;
                        seconds(ui, period_ms, 0.2..=5.0);
                    });
                    theme::setting(ui, "Brightness", "0-7.", |ui| {
                        ui.spacing_mut().slider_width = w;
                        ui.add(egui::Slider::new(brightness, 0..=7));
                    });
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| match self.running {
                Some(r) => {
                    ui.label(RichText::new(format!("Running: {}", r.name())).color(pal().accent));
                    if ui.button("Stop").clicked() {
                        stop = true;
                    }
                }
                None => {
                    if theme::primary_button(ui, self.conn == Conn::Ready, "Start").clicked() {
                        start = true;
                    }
                }
            });
        });
        // Live tweaks: a running effect follows the sliders.
        if let Some(r) = self.running {
            if r != self.effect {
                self.running = Some(self.effect);
                self.worker.send(Cmd::Effect(Some((self.effect, stage))));
            }
        }
        if start && self.demo {
            self.say("Demo mode: effects need the mouse.", false);
        } else if start {
            self.running = Some(self.effect);
            self.worker.send(Cmd::Effect(Some((self.effect, stage))));
            self.say(format!("{} running. It stops when you close T-50 Control.", self.effect.name()), false);
        }
        if stop {
            self.worker.send(Cmd::Effect(None));
        }
        ui.add_space(12.0);
        self.lab_card(ui, w);
    }

    /// Raw live frames for exploring the firmware: hidden modes, the LED mask, the level nibble.
    fn lab_card(&mut self, ui: &mut Ui, w: f32) {
        let enabled = self.conn == Conn::Ready && self.running.is_none();
        let before = (self.lab, self.lab_color);
        let mut send = false;
        let mut restore = false;
        theme::card(ui, |ui| {
            theme::section(ui, "Live lab (experimental)");
            theme::help(
                ui,
                "Sends the official live lighting command straight to the mouse, nothing saved. For exploring what the official app hides: modes 12-15, the 10-LED mask, the level value.",
            );
            if self.running.is_some() {
                theme::note(ui, "Stop the running effect to use the lab.");
            }
            ui.add_enabled_ui(enabled, |ui| {
                let l = &mut self.lab;
                theme::setting(ui, "Mode", "Firmware mode 0-15.", |ui| {
                    egui::ComboBox::from_id_salt("lab_mode").width(220.0).height(560.0).selected_text(raw_mode_label(l.mode)).show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for m in 0..16u8 {
                            ui.selectable_value(&mut l.mode, m, raw_mode_label(m));
                        }
                    });
                    ui.checkbox(&mut l.flag, "Flag");
                });
                theme::setting(ui, "Speed", "0-7 (7 = off).", |ui| {
                    ui.spacing_mut().slider_width = w;
                    ui.add(egui::Slider::new(&mut l.speed, 0..=7));
                });
                theme::setting(ui, "Brightness", "0-7.", |ui| {
                    ui.spacing_mut().slider_width = w;
                    ui.add(egui::Slider::new(&mut l.brightness, 0..=7));
                });
                theme::setting(ui, "Direction / symmetry", "", |ui| {
                    for d in 0..4u8 {
                        ui.selectable_value(&mut l.direction, d, image::DIRECTIONS[d as usize]);
                    }
                    ui.checkbox(&mut l.symmetry, "Symmetry");
                });
                theme::setting(ui, "Level", "0-15. Official value 5; the music page sweeps it with mode 6.", |ui| {
                    ui.spacing_mut().slider_width = w;
                    ui.add(egui::Slider::new(&mut l.level, 0..=15));
                });
                theme::setting(ui, "LEDs", "10-bit mask from the music page.", |ui| {
                    for i in 0..10 {
                        let on = l.leds & (1 << i) != 0;
                        if ui.selectable_label(on, format!("{}", i + 1)).clicked() {
                            l.leds ^= 1 << i;
                        }
                    }
                    if ui.button("All").clicked() {
                        l.leds = live::ALL_LEDS;
                    }
                    if ui.button("None").clicked() {
                        l.leds = 0;
                    }
                });
                theme::setting(ui, "Colour", "Sent to all six DPI stages (shown by Light on).", |ui| {
                    rgb_edit(ui, &mut self.lab_color);
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, enabled, "Send").clicked() {
                        send = true;
                    }
                    ui.checkbox(&mut self.lab_auto, "Send on every change");
                    if ui.button("Restore saved lighting").clicked() {
                        restore = true;
                    }
                });
            });
        });
        if self.demo && send {
            self.say("Demo mode: the lab needs the mouse.", false);
        } else if !self.demo && enabled && (send || (self.lab_auto && (self.lab, self.lab_color) != before)) {
            let color = t50_proto::effects::rgb_to_nibbles(self.lab_color);
            let mut frames = vec![self.lab.frame()];
            frames.extend((0..STAGES as u8).map(|s| live::dpi_color_frame(s, color)));
            self.worker.send(Cmd::Live(frames));
        }
        if restore && !self.demo {
            self.worker.send(Cmd::Restore);
            self.say("Saved lighting restored.", false);
        }
    }
}

/// Function name, with the payload for key / media / macro codes.
fn describe(img: &Image, layer: usize, pos: usize, b: Button) -> String {
    let base = button::label(b.code).to_string();
    let Some(k) = img.key_action(layer, pos) else { return base };
    match b.code {
        0x0F => keytable::media_label(k.consumer()).map(|l| format!("Media: {l}")).unwrap_or(format!("Media: usage {:#05x}", k.consumer())),
        0x0D | 0x0E if k.key() == 0xFF => format!("{base} (none set)"),
        0x0D | 0x0E => format!("{base} (key {:#04x})", k.key()),
        0x1E | 0x1F => format!("{base} at {:#05x}", k.macro_addr()),
        _ => base,
    }
}

/// Backups and Settings.
impl App {
    fn backups_page(&mut self, ui: &mut Ui) {
        theme::page_header(ui, "Backups", "A backup of the mouse's memory is saved before every write.");
        let dir = t50_control::backup::dir();
        let ready = self.conn == Conn::Ready && self.worker.busy().is_none();
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new("Back up now")).clicked() {
                    self.worker.send(Cmd::Backup);
                }
                if ui.button("Open folder").clicked() {
                    crate::sys::open_folder(&dir);
                }
                if ui.button("Refresh list").clicked() {
                    self.backups = None;
                }
            });
            theme::help(ui, dir.display().to_string());
        });
        ui.add_space(12.0);
        let list = self.backups.get_or_insert_with(t50_control::backup::list).clone();
        theme::card(ui, |ui| {
            theme::section(ui, "Saved backups");
            theme::help(ui, "Load puts a backup's settings into the editor; press Apply to write them. Header, macros and key tables are never written.");
            ui.add_space(6.0);
            if list.is_empty() {
                ui.label(RichText::new("No backups yet.").color(pal().muted));
            }
            let mut load: Option<PathBuf> = None;
            egui::Grid::new("backups").num_columns(3).spacing([18.0, 6.0]).striped(true).show(ui, |ui| {
                for (path, secs, bytes) in list.iter().take(50) {
                    ui.label(file_name(path));
                    ui.label(RichText::new(format!("{} bytes, {}", bytes, age(*secs))).color(pal().muted));
                    if ui.add_enabled(self.edit.is_some(), egui::Button::new("Load")).clicked() {
                        load = Some(path.clone());
                    }
                    ui.end_row();
                }
            });
            if let Some(path) = load {
                match t50_control::backup::load(&path) {
                    Ok(img) if img.plausible() => {
                        let mut s = img.settings();
                        // Older backups (settings area only) carry no key-action table: keep the current one.
                        if s.actions.is_none() {
                            s.actions = self.dev.as_ref().and_then(|d| d.base.actions);
                        }
                        self.edit = Some(s);
                        self.say(format!("Loaded {}: review the pages, then Apply.", file_name(&path)), false);
                    }
                    Ok(_) => self.say("That file is not a T-50 backup.", true),
                    Err(e) => self.say(format!("Could not read {}: {e}", file_name(&path)), true),
                }
            }
        });
    }

    fn settings_page(&mut self, ui: &mut Ui) {
        theme::page_header(ui, "Settings", "How T-50 Control looks. Saved on this PC.");
        let mut changed = false;
        theme::card(ui, |ui| {
            theme::setting(ui, "Theme", "", |ui| {
                egui::ComboBox::from_id_salt("theme").selected_text(self.store.theme.name()).show_ui(ui, |ui| {
                    for t in ThemeId::ALL {
                        changed |= ui.selectable_value(&mut self.store.theme, t, t.name()).changed();
                    }
                });
            });
            theme::setting(ui, "Font", "", |ui| {
                let shown = self.store.font.map(|f| f.name().to_string()).unwrap_or(format!("Theme default ({})", self.store.theme.font().name()));
                egui::ComboBox::from_id_salt("font").width(240.0).selected_text(shown).show_ui(ui, |ui| {
                    changed |= ui.selectable_value(&mut self.store.font, None, "Theme default").changed();
                    for f in UiFont::ALL {
                        changed |= ui.selectable_value(&mut self.store.font, Some(f), f.name()).changed();
                    }
                });
            });
            let now = if crate::soft::active() {
                format!("Takes effect after a restart. Now: processor, {:.1} ms per frame.", crate::soft::last_frame_ms())
            } else {
                "Takes effect after a restart. Now: graphics card.".to_string()
            };
            theme::setting(ui, "Drawing", &now, |ui| {
                changed |= ui.radio_value(&mut self.store.renderer, Renderer::Software, "Processor").changed();
                changed |= ui.radio_value(&mut self.store.renderer, Renderer::Gpu, "Graphics card").changed();
            });
        });
        if changed {
            theme::apply(ui.ctx(), self.store.theme, self.store.font);
            self.store.save();
        }
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section(ui, "About");
            ui.label(theme::strong(format!("T-50 Control {}", env!("CARGO_PKG_VERSION"))));
            ui.label(
                RichText::new("Open-source app for the ZELOTES T-50 mouse, MIT licence. Not made by or affiliated with ZELOTES.")
                    .color(pal().text_body),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if theme::primary_button(ui, true, "Check for updates").on_hover_text(RELEASES).clicked() {
                    crate::sys::open_url(RELEASES);
                }
                for (label, url) in [("GitHub", REPO), ("Website", env!("CARGO_PKG_HOMEPAGE")), ("Report a problem", ISSUES)] {
                    if ui.button(label).on_hover_text(url).clicked() {
                        crate::sys::open_url(url);
                    }
                }
            });
            theme::help(
                ui,
                "New versions are published on GitHub Releases. T-50 Control never checks by itself: it makes no network connections.",
            );
        });
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section(ui, "Mouse");
            match &self.dev {
                Some(d) => {
                    let h = d.image.header();
                    ui.label(format!("VID {:04X}  PID {:04X}  (header PID {:04X})", h.vid, d.pid, h.pid));
                    ui.label(format!(
                        "Active button group {}  large memory {}",
                        ["A", "B", "C", "D"][d.status.profile() as usize & 3],
                        d.status.large_memory()
                    ));
                    ui.label(RichText::new(format!("Status {}", t50_control::device::hex(&d.status.0))).monospace().color(pal().muted));
                }
                None => {
                    ui.label(RichText::new("Not connected").color(pal().muted));
                }
            }
            theme::help(ui, format!("Log and settings: {}", t50_control::backup::data_dir().display()));
        });
    }
}

fn age(secs: u64) -> String {
    let now = t50_control::backup::stamp();
    let d = now.saturating_sub(secs);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86_399 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t50_proto::button::Button;
    use t50_proto::image::EDIT_LEN;

    fn settings() -> Settings {
        let mut s = Image::new(vec![0; EDIT_LEN]).unwrap().settings();
        s.buttons[0][0] = Button { code: 1, react_en: true, react_type: 1 };
        s.buttons[1][0] = Button { code: 1, react_en: true, react_type: 1 };
        s.dpi_enabled = [true; STAGES];
        s
    }

    #[test]
    fn apply_guards() {
        let ok = settings();
        assert_eq!(App::problems(&ok), None);
        let mut no_left = ok;
        no_left.buttons[0][0].code = 0x04;
        assert!(App::problems(&no_left).is_some());
        let mut no_left_b = ok;
        no_left_b.buttons[1][0].code = 0x04;
        assert!(App::problems(&no_left_b).is_some(), "group B needs a left click too");
        let mut off = ok;
        off.dpi_enabled[0] = false;
        assert!(App::problems(&off).is_some(), "active stage off");
        let mut none = ok;
        none.dpi_enabled = [false; STAGES];
        none.dpi_level = 0;
        assert!(App::problems(&none).is_some());
        let mut left_on_10 = ok;
        left_on_10.buttons[0][0].code = 0x02;
        left_on_10.buttons[0][10].code = 0x01;
        assert!(App::problems(&left_on_10).is_some(), "button 11 is not a real button");
    }

    #[test]
    fn groups_cover_assignable_codes() {
        let mut grouped: Vec<u8> = BUTTON_GROUPS.iter().flat_map(|(_, c)| c.iter().copied()).collect();
        grouped.sort();
        let mut assignable: Vec<u8> = button::CODES.iter().filter(|(_, _, a)| *a).map(|(c, _, _)| *c).collect();
        assignable.sort();
        assert_eq!(grouped, assignable);
    }

    #[test]
    fn ages() {
        let now = t50_control::backup::stamp();
        assert_eq!(age(now), "just now");
        assert_eq!(age(now - 120), "2 min ago");
        assert_eq!(age(now - 3 * 86_400), "3 days ago");
    }
}
