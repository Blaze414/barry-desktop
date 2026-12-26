use crate::parse::{Device, Handheld};
use crate::theme::{self, Fit, Size};
use crate::worker::{self, Ev, Job, Kind};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout, Margin, Painter,
    Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2, ViewportCommand, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

// Mac-style palette: system greys, system blue, three text roles. Follows the system appearance.
#[derive(Clone, Copy)]
struct Pal {
    bg: Color32, side: Color32, group: Color32, log: Color32,
    text: Color32, text2: Color32, muted: Color32,
    accent: Color32, on_accent: Color32, red: Color32, ok: Color32,
    hair: Color32, soft: Color32, sel: Color32,
}
const DARK_PAL: Pal = Pal {
    bg: Color32::from_rgb(0x1e, 0x1e, 0x20), side: Color32::from_rgb(0x28, 0x28, 0x2a),
    group: Color32::from_rgb(0x2a, 0x2a, 0x2d), log: Color32::from_rgb(0x19, 0x19, 0x1b),
    text: Color32::from_rgb(0xec, 0xec, 0xee), text2: Color32::from_rgb(0xbd, 0xbd, 0xc2),
    muted: Color32::from_rgb(0x9a, 0x9a, 0xa0),
    accent: Color32::from_rgb(0x0a, 0x72, 0xe8), on_accent: Color32::WHITE, red: Color32::from_rgb(0xff, 0x6a, 0x5f),
    ok: Color32::from_rgb(0x32, 0xd7, 0x4b),
    hair: Color32::from_rgba_premultiplied(24, 24, 24, 24), soft: Color32::from_rgba_premultiplied(20, 20, 20, 20),
    sel: Color32::from_rgba_premultiplied(30, 30, 30, 30),
};
const LIGHT_PAL: Pal = Pal {
    bg: Color32::from_rgb(0xf4, 0xf4, 0xf6), side: Color32::from_rgb(0xe6, 0xe6, 0xe9),
    group: Color32::from_rgb(0xff, 0xff, 0xff), log: Color32::from_rgb(0xeb, 0xeb, 0xee),
    text: Color32::from_rgb(0x1d, 0x1d, 0x1f), text2: Color32::from_rgb(0x4c, 0x4c, 0x52),
    muted: Color32::from_rgb(0x66, 0x66, 0x6c),
    accent: Color32::from_rgb(0x0a, 0x72, 0xe8), on_accent: Color32::WHITE, red: Color32::from_rgb(0xd7, 0x2f, 0x24),
    ok: Color32::from_rgb(0x24, 0x9a, 0x3c),
    hair: Color32::from_rgba_premultiplied(0, 0, 0, 28), soft: Color32::from_rgba_premultiplied(0, 0, 0, 14),
    sel: Color32::from_rgba_premultiplied(0, 0, 0, 24),
};
static DARK: AtomicBool = AtomicBool::new(true);
const MAC: bool = cfg!(target_os = "macos");
const WIN: bool = cfg!(target_os = "windows");
fn c() -> Pal {
    let dark = DARK.load(Ordering::Relaxed);
    let mut p = if dark { DARK_PAL } else { LIGHT_PAL };
    if WIN { // Windows 11 accent: light blue with dark text on dark, deep blue with white text on light
        p.accent = if dark { Color32::from_rgb(0x60, 0xcd, 0xff) } else { Color32::from_rgb(0x00, 0x67, 0xc0) };
        p.on_accent = if dark { Color32::from_rgb(0x00, 0x00, 0x00) } else { Color32::WHITE };
    }
    p
}
// Platform metrics: Mac controls are 24 high with 6 radius; Windows 11 controls are 32 with 4, cards 8.
fn btn_h() -> f32 { if WIN { 32.0 } else { 24.0 } }
fn ctl_r() -> u8 { if WIN { 4 } else { 6 } }
fn grp_r() -> u8 { if WIN { 8 } else { 10 } }
fn mod_key() -> &'static str { if MAC { "\u{2318}" } else { "Ctrl+" } }

#[derive(Clone, Copy, PartialEq)]
enum Page { Device, Apps, Themes, Screenshot, Backup }

impl Page {
    const ALL: [(Page, &'static str); 5] = [
        (Page::Device, "Device"), (Page::Apps, "Apps"), (Page::Themes, "Themes"),
        (Page::Screenshot, "Screenshot"), (Page::Backup, "Backup"),
    ];
}

pub struct App {
    tx: Sender<Job>,
    rx: Receiver<Ev>,
    page: Page,
    busy: Option<&'static str>,
    device: Option<Device>,
    hh: Option<Handheld>,
    checked: bool,
    last_poll: std::time::Instant,
    recheck: bool,
    /// Background checks queued or running. They do not make the window look busy; jobs finish in order, so the
    /// first `Done` after one is queued belongs to it.
    probes: u32,
    setup: Vec<String>,
    /// Theme backups in the themes folder, and the screen size each was drawn for (read once per path).
    mac_themes: Vec<(String, PathBuf)>,
    sizes: std::collections::HashMap<PathBuf, Option<Size>>,
    info: String,
    modules: Vec<(String, String)>,
    theme: Option<String>,
    log: Vec<(Kind, String)>,
    picks: Vec<PathBuf>,
    module_sel: Option<String>,
    theme_sel: Option<String>, // None = active theme
    shot: Option<(egui::TextureHandle, image::RgbaImage)>,
    backups: Vec<(String, u64)>,
    confirm: Option<(String, Job)>,
    log_open: bool,
    save_dir: PathBuf,
    shot_name: String,
}

fn dir_has_files(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(false)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        apply_visuals(&cc.egui_ctx, cc.egui_ctx.theme() == egui::Theme::Dark);
        let (jtx, jrx) = channel();
        let (etx, erx) = channel();
        worker::spawn(jrx, etx, cc.egui_ctx.clone());
        let mut a = App {
            tx: jtx, rx: erx, page: Page::Device, busy: None, device: None, hh: None, checked: false, last_poll: std::time::Instant::now(), recheck: false, probes: 0, setup: vec![], mac_themes: vec![], sizes: Default::default(),
            info: String::new(), modules: vec![], theme: None, log: vec![], picks: vec![],
            module_sel: None, theme_sel: None, shot: None, backups: vec![], confirm: None, log_open: true,
            save_dir: load_save_dir(), shot_name: "blackberry-screenshot".into(),
        };
        a.scan_backups();
        a.start(Job::Refresh);
        a
    }

    fn start(&mut self, job: Job) {
        if self.busy.is_some() { return; }
        worker::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed); // a fresh job never inherits an old Cancel
        if matches!(job, Job::Probe) { self.probes += 1; let _ = self.tx.send(job); return; }
        if matches!(job, Job::Refresh) { self.theme = None; }
        self.busy = Some(job.label());
        let _ = self.tx.send(job);
    }

    fn scan_backups(&mut self) {
        let mut v: Vec<(String, u64)> = std::fs::read_dir(worker::backups_dir())
            .into_iter().flatten().flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tar.gz"))
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().map(|m| m.len()).unwrap_or(0)))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        self.backups = v;
        let mut t: Vec<(String, PathBuf)> = std::fs::read_dir(worker::themes_dir()).into_iter().flatten().flatten()
            .filter(|e| e.path().is_dir() && e.file_name() != "snapshots")
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect();
        t.sort();
        for (_, p) in &t { self.sizes.entry(p.clone()).or_insert_with(|| theme::size_of_package(p)); }
        self.mac_themes = t;
    }

    /// Screen size of the connected phone, read from its built-in theme module.
    fn phone_screen(&self) -> Option<Size> { theme::screen_from_modules(&self.modules) }

    /// How a package on this Mac relates to the phone, as words and a colour.
    fn fit_badge(&mut self, path: &PathBuf) -> (String, egui::Color32) {
        let size = *self.sizes.entry(path.clone()).or_insert_with(|| theme::size_of_package(path));
        match theme::fit(self.phone_screen(), size) {
            Fit::Fits => ("Fits this phone".into(), c().ok),
            Fit::Other((w, h)) => (format!("Made for {w}×{h}"), c().red),
            Fit::Unknown if size.is_some() => ("Connect the phone to check".into(), c().muted),
            Fit::Unknown => ("Size not stated".into(), c().muted),
        }
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Ev::Log(k, s) => { if k == Kind::Err { self.log_open = true; } self.log.push((k, s)); if self.log.len() > 2000 { self.log.drain(..500); } }
                Ev::Identify(d) => { self.device = d; self.checked = true; }
                Ev::Model(h) => self.hh = h,
                Ev::Info(s) => self.info = s,
                Ev::Modules(m) => {
                    if let Some(s) = &self.module_sel { if !m.iter().any(|x| &x.0 == s) { self.module_sel = None; } }
                    self.modules = m;
                }
                Ev::Theme(t) => self.theme = Some(t),
                Ev::Shot(p) => match image::open(&p) {
                    Ok(img) => {
                        let rgba = img.to_rgba8();
                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                        let tex = ctx.load_texture("shot", ci, egui::TextureOptions::LINEAR);
                        self.shot = Some((tex, rgba));
                        self.shot_name = p.file_stem().map(|s| s.to_string_lossy().replace("barry-desktop-", "blackberry-")).unwrap_or_else(|| "blackberry-screenshot".into());
                    }
                    Err(e) => self.log.push((Kind::Err, format!("could not read the screenshot: {e}"))),
                },
                Ev::Setup(p) => self.setup = p,
                Ev::Probe(d) => {
                    // someone plugged the phone in or out (or swapped it): do a full Refresh once idle
                    if d.as_ref().map(|d| &d.pin) != self.device.as_ref().map(|d| &d.pin) { self.recheck = true; }
                }
                Ev::Done if self.probes > 0 => {
                    self.probes -= 1;
                    self.last_poll = std::time::Instant::now();
                    if self.busy.is_none() && std::mem::take(&mut self.recheck) { self.start(Job::Refresh); }
                }
                Ev::Done => {
                    self.checked = true; // a cancelled first check must not leave the page on "Checking"
                    if self.busy == Some(Job::ThemeBackup(None).label()) { self.sizes.clear(); } // a re-backup replaces the files
                    self.busy = None;
                    worker::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
                    self.last_poll = std::time::Instant::now();
                    self.scan_backups();
                    if std::mem::take(&mut self.recheck) { self.start(Job::Refresh); }
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let dark = ctx.theme() == egui::Theme::Dark;
        if dark != DARK.load(Ordering::Relaxed) { apply_visuals(ctx, dark); }
        self.drain(ctx);
        if self.busy.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.log.push((Kind::Note, "A command is still running. Wait for it to finish before quitting".into()));
            self.log_open = true;
        }
        if ctx.input(|i| i.modifiers.command && (i.key_pressed(egui::Key::Q) || i.key_pressed(egui::Key::W))) {
            ctx.send_viewport_cmd(ViewportCommand::Close); // goes through the guard above
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R)) { self.start(Job::Refresh); }
        // Notice a phone being plugged in or pulled out without being asked: a quiet identify every 20 s while idle.
        const POLL: std::time::Duration = std::time::Duration::from_secs(20);
        if self.checked && self.busy.is_none() && self.probes == 0 && self.confirm.is_none() {
            if self.last_poll.elapsed() >= POLL { self.last_poll = std::time::Instant::now(); self.start(Job::Probe); }
            ctx.request_repaint_after(POLL);
        }
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5];
        for (i, k) in keys.iter().enumerate() {
            if ctx.input(|inp| inp.modifiers.command && inp.key_pressed(*k)) { self.page = Page::ALL[i].0; }
        }

        egui::SidePanel::left("nav").exact_width(220.0).resizable(false)
            .frame(egui::Frame::new().fill(c().side).inner_margin(Margin::symmetric(12, 0)))
            .show(ctx, |ui| self.sidebar(ui));
        // hairline between sidebar and content
        let sr = ctx.available_rect();
        ctx.layer_painter(egui::LayerId::background()).vline(sr.left(), sr.y_range(), Stroke::new(1.0, c().hair));

        egui::TopBottomPanel::top("toolbar").exact_height(52.0).resizable(false)
            .frame(egui::Frame::new().fill(c().bg).inner_margin(Margin::symmetric(20, 0)))
            .show(ctx, |ui| self.toolbar(ui));

        let log_panel = egui::TopBottomPanel::bottom("log");
        let log_panel = if self.log_open { log_panel.resizable(true).default_height(132.0).height_range(88.0..=420.0) }
            else { log_panel.resizable(false).exact_height(36.0) };
        log_panel
            .frame(egui::Frame::new().fill(c().log).inner_margin(Margin::symmetric(20, 0)))
            .show(ctx, |ui| self.log_panel(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(c().bg).inner_margin(Margin::symmetric(20, 0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let col = 600.0_f32;
                    let pad = ((ui.available_width() - col) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(col.min(ui.available_width()));
                            ui.add_space(20.0);
                            for m in &self.setup {
                                ui.label(RichText::new(m).size(12.0).color(c().red));
                                ui.add_space(8.0);
                            }
                            match self.page {
                                Page::Device => self.page_device(ui),
                                Page::Apps => self.page_apps(ui),
                                Page::Themes => self.page_themes(ui),
                                Page::Screenshot => self.page_shot(ui),
                                Page::Backup => self.page_backup(ui),
                            }
                            ui.add_space(24.0);
                        });
                    });
                });
            });

        self.confirm_window(ctx);
    }
}

// ---------- chrome ----------

impl App {
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let top = if MAC { 44.0 } else { 12.0 };
        if MAC {
            // Title-bar strip: the traffic lights sit here, and it drags the window.
            let strip = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 44.0));
            if ui.interact(strip, ui.id().with("drag"), Sense::click_and_drag()).drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        ui.add_space(top);
        // Device header, like the BlackBerry status line: LED, model, PIN.
        let title = match &self.device {
            Some(d) => match &self.hh { // what the phone reports about itself
                Some(h) => format!("BlackBerry {}", h.model),
                None => d.desc.trim_start_matches("RIM ").to_string(),
            },
            None => "No phone".to_string(),
        };
        let (dot, sub, subcol) = match (self.busy, &self.device) {
            (Some(b), _) => (c().accent, b.to_string(), c().text2),
            (None, Some(d)) => (c().ok, d.pin.clone(), c().text2),
            (None, None) if self.checked => (c().muted, "Plug in a BlackBerry".to_string(), c().muted),
            _ => (c().muted, "Checking".to_string(), c().muted),
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        ui.painter().circle_filled(pos2(r.left() + 12.0, r.top() + 12.0), 4.0, dot);
        ui.painter().text(pos2(r.left() + 24.0, r.top() + 12.0), Align2::LEFT_CENTER, title, FontId::proportional(13.0), c().text);
        let sub_font = if self.device.is_some() && self.busy.is_none() { FontId::monospace(11.0) } else { FontId::proportional(11.0) };
        ui.painter().text(pos2(r.left() + 24.0, r.top() + 30.0), Align2::LEFT_CENTER, sub, sub_font, subcol);
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, (p, name)) in Page::ALL.iter().enumerate() {
            if nav_row(ui, *p, name, i + 1, self.page == *p).clicked() { self.page = *p; }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(12.0);
            let idle = self.busy.is_none();
            let w = ui.available_width();
            let (rr, rresp) = ui.allocate_exact_size(vec2(w, btn_h()), if idle { Sense::click() } else { Sense::hover() });
            if idle && rresp.hovered() { ui.painter().rect_filled(rr, ctl_r(), c().soft); }
            ui.painter().text(pos2(rr.left() + 8.0, rr.center().y), Align2::LEFT_CENTER, "Reset USB", FontId::proportional(12.0),
                if idle { c().text2 } else { c().muted });
            if rresp.clicked() {
                self.confirm = Some((
                    "Runs breset. Use it when the phone says \"requested mode not supported\" or a command hangs.".into(),
                    Job::ResetUsb));
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        if MAC && ui.interact(full, ui.id().with("drag"), Sense::click_and_drag()).drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let name = Page::ALL.iter().find(|(p, _)| *p == self.page).map(|x| x.1).unwrap_or("");
        let idle = self.busy.is_none();
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(name).size(15.0).color(c().text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(idle, button("Refresh")).clicked() { self.start(Job::Refresh); }
                if !idle && ui.add(button("Cancel")).clicked() { worker::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed); }
            });
        });
        ui.painter().hline(full.x_range(), full.bottom(), Stroke::new(1.0_f32, c().hair));
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        let (hr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let cc = pos2(hr.left() + 5.0, hr.center().y);
        let st = Stroke::new(1.5_f32, c().text2);
        if self.log_open {
            ui.painter().line_segment([cc + vec2(-4.0, -2.0), cc + vec2(0.0, 2.0)], st);
            ui.painter().line_segment([cc + vec2(0.0, 2.0), cc + vec2(4.0, -2.0)], st);
        } else {
            ui.painter().line_segment([cc + vec2(-2.0, -4.0), cc + vec2(2.0, 0.0)], st);
            ui.painter().line_segment([cc + vec2(2.0, 0.0), cc + vec2(-2.0, 4.0)], st);
        }
        ui.painter().text(pos2(hr.left() + 20.0, hr.center().y), Align2::LEFT_CENTER, "Output", FontId::proportional(12.0), c().text2);
        if resp.clicked() { self.log_open = !self.log_open; }
        if !self.log_open { return; }
        if ui.put(Rect::from_min_size(pos2(hr.right() - 48.0, hr.top() + 6.0), vec2(48.0, 24.0)),
            egui::Button::new(RichText::new("Clear").size(12.0).color(c().muted)).frame(false)).clicked() { self.log.clear(); }
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if self.log.is_empty() {
                ui.label(RichText::new("Commands and Barry's own messages appear here").monospace().size(11.0).color(c().muted));
            }
            for (k, s) in &self.log {
                let col = match k { Kind::Cmd => c().muted, Kind::Out => c().text2, Kind::Err => c().red, Kind::Note => c().text };
                ui.label(RichText::new(s).monospace().size(11.0).color(col));
            }
        });
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some((msg, job)) = self.confirm.clone() else { return };
        let mut go = false;
        let mut cancel = false;
        let m = egui::Modal::new(egui::Id::new("confirm"))
            .frame(egui::Frame::new().fill(c().group).stroke(Stroke::new(1.0_f32, c().hair)).corner_radius(12)
                .inner_margin(Margin::same(20)))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(msg).size(13.0).color(c().text));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary_button("Continue")).clicked() { go = true; }
                    if ui.add(button("Cancel")).clicked() { cancel = true; }
                });
            });
        // Enter confirms only when no button has keyboard focus: with focus on Cancel it would run the job anyway
        if ctx.memory(|m| m.focused().is_none()) && ctx.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
        if go { self.confirm = None; self.start(job); }
        else if cancel || m.should_close() { self.confirm = None; }
    }
}

// ---------- pages ----------

impl App {
    fn page_device(&mut self, ui: &mut egui::Ui) {
        // Moment: the phone, centered above the facts.
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 280.0), Sense::hover());
        draw_phone(ui.painter(), Rect::from_center_size(r.center(), vec2(156.0, 280.8)), self.device.as_ref());
        ui.add_space(16.0);
        let idle = self.busy.is_none();
        match &self.device {
            Some(d) => {
                section(ui, "Phone", false);
                group(ui, |ui| {
                    row(ui, 36.0, |ui| { label(ui, "PIN"); value_r(ui, |ui| {
                        ui.label(RichText::new(&d.pin).monospace().size(13.0).color(c().text));
                    }); });
                    sep(ui);
                    for (name, val) in [
                        ("Model", self.hh.as_ref().map(|h| format!("BlackBerry {}", h.model))),
                        ("OS", self.hh.as_ref().map(|h| h.os.clone())),
                        ("Platform", self.hh.as_ref().map(|h| h.platform.clone()).filter(|v| !v.is_empty())),
                        ("Screen", self.phone_screen().map(|(w, h)| format!("{w}×{h}"))),
                    ] {
                        sep(ui);
                        row(ui, 36.0, |ui| { label(ui, name); value_r(ui, |ui| {
                            match val {
                                Some(v) => ui.label(RichText::new(v).size(13.0).color(c().text2)),
                                None => ui.label(RichText::new(format!("{name} unknown")).size(13.0).color(c().muted)),
                            };
                        }); });
                    }
                    for (name, key) in [("Java VM", "VM Version:"), ("Hardware ID", "Hardware Id:")] {
                        if let Some(v) = info_field(&self.info, key) {
                            sep(ui);
                            row(ui, 36.0, |ui| { label(ui, name); value_r(ui, |ui| {
                                ui.label(RichText::new(v).monospace().size(13.0).color(c().text2));
                            }); });
                        }
                    }
                });
            }
            None if self.checked => {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No phone found").size(15.0).color(c().text));
                    ui.add_space(4.0);
                    ui.label(RichText::new("Plug in a BlackBerry with a data cable and unlock it").size(12.0).color(c().muted));
                    ui.add_space(12.0);
                    if ui.add_enabled(idle, primary_button("Check again")).clicked() { self.start(Job::Refresh); }
                });
            }
            None => { ui.vertical_centered(|ui| { ui.label(RichText::new("Checking").size(13.0).color(c().muted)); }); }
        }
    }

    fn page_apps(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        section(ui, &format!("On the phone, {}", self.modules.len()), false);
        group(ui, |ui| {
            if self.modules.is_empty() {
                row(ui, 36.0, |ui| { ui.label(RichText::new("No modules listed. Connect the phone and press Refresh").size(13.0).color(c().muted)); });
            }
            let n = self.modules.len();
            if !self.modules.is_empty() { egui::ScrollArea::vertical().max_height(256.0).id_salt("mods").auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, (m, v)) in self.modules.iter().enumerate() {
                    let sel = self.module_sel.as_deref() == Some(m.as_str());
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                    if sel { ui.painter().rect_filled(r.expand2(vec2(6.0, -2.0)), 6, c().sel); }
                    else if resp.hovered() { ui.painter().rect_filled(r.expand2(vec2(6.0, -2.0)), 6, c().soft); }
                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, m, FontId::proportional(13.0), c().text);
                    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, v, FontId::monospace(11.0), c().muted);
                    if resp.clicked() { self.module_sel = Some(m.clone()); }
                    let _ = (i, n);
                }
            }); }
        });
        ui.add_space(8.0);
        actions(ui, |ui| {
            if ui.add_enabled(idle && self.module_sel.is_some(), button("Save module…")).clicked() {
                if let Some(dest) = rfd::FileDialog::new().set_title("Save the module into this folder").pick_folder() {
                    let module = self.module_sel.clone().unwrap();
                    let over = dir_has_files(&dest);
                    let msg = format!(
                        "Saves {module} as .cod files into {}. Files with the same names are overwritten{}.",
                        dest.display(), if over { " (this folder is not empty)" } else { "" });
                    self.confirm = Some((msg, Job::SaveModule { module, dest }));
                }
            }
        });

        section(ui, "Install", true);
        group(ui, |ui| {
            if self.picks.is_empty() {
                row(ui, 36.0, |ui| { ui.label(RichText::new("A .jad, .alx, a folder, or the .cod files of an app").size(13.0).color(c().muted)); });
            }
            let mut first = true;
            for p in self.picks.clone() {
                let p = &p;
                if !first { sep(ui); }
                first = false;
                let badge = if is_theme_pick(p) { Some(self.fit_badge(p)) } else { None };
                row(ui, 32.0, |ui| {
                    ui.label(RichText::new(p.display().to_string()).monospace().size(11.0).color(c().text2));
                    if let Some((t, col)) = badge { value_r(ui, |ui| { ui.label(RichText::new(t).size(12.0).color(col)); }); }
                });
            }
        });
        ui.add_space(8.0);
        actions(ui, |ui| {
            if ui.add_enabled(idle && !self.picks.is_empty(), primary_button("Install on phone")).clicked() {
                let p = std::mem::take(&mut self.picks);
                self.start(Job::Install(p));
            }
            if ui.add_enabled(idle, button("Add folder…")).clicked() {
                if let Some(f) = rfd::FileDialog::new().pick_folder() { self.picks.push(f); }
            }
            if ui.add_enabled(idle, button("Add files…")).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("BlackBerry app", &["jad", "alx", "cod"]).pick_files() {
                    self.picks.extend(f);
                }
            }
            if !self.picks.is_empty() && ui.add_enabled(idle, button("Clear")).clicked() { self.picks.clear(); }
        });
    }

    fn page_themes(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        section(ui, "Active theme", false);
        group(ui, |ui| {
            row(ui, 36.0, |ui| {
                ui.label(RichText::new(self.theme.as_deref().unwrap_or("Not read yet")).monospace().size(12.0)
                    .color(if self.theme.is_some() { c().text } else { c().muted }));
                value_r(ui, |ui| { if ui.add_enabled(idle, button("Read from phone")).clicked() { self.start(Job::ThemeCurrent); } });
            });
        });
        caption(ui, "To switch themes, use Options, Display, Screen Display on the phone. USB writes get overwritten");

        section(ui, "Back up", true);
        group(ui, |ui| {
            row(ui, 36.0, |ui| {
                let cur = self.theme_sel.clone().unwrap_or_else(|| "Active theme".into());
                egui::ComboBox::from_id_salt("tsel").selected_text(cur).width(300.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.theme_sel, None, "Active theme");
                    for (m, _) in &self.modules { ui.selectable_value(&mut self.theme_sel, Some(m.clone()), m); }
                });
                value_r(ui, |ui| {
                    if ui.add_enabled(idle, primary_button("Back up")).clicked() { self.start(Job::ThemeBackup(self.theme_sel.clone())); }
                });
            });
        });
        caption(ui, &format!("Saved to {}. Built-in net_rim themes are refused", tilde(&worker::themes_dir())));

        section(ui, "On this Mac", true);
        let themes = self.mac_themes.clone();
        group(ui, |ui| {
            if themes.is_empty() {
                row(ui, 36.0, |ui| { ui.label(RichText::new("No theme backups yet").size(13.0).color(c().muted)); });
            }
            for (i, (name, path)) in themes.iter().enumerate() {
                if i > 0 { sep(ui); }
                let (text, col) = self.fit_badge(path);
                row(ui, 36.0, |ui| {
                    ui.label(RichText::new(name).monospace().size(12.0).color(c().text));
                    value_r(ui, |ui| {
                        if ui.add_enabled(idle, button("Restore…")).clicked() {
                            self.confirm = Some((format!("Restore {name} to the phone? {text}. This path is untested on the phone."),
                                Job::ThemeRestore(path.clone())));
                        }
                        ui.label(RichText::new(text).size(12.0).color(col));
                    });
                });
            }
        });
        caption(ui, "Fit compares the screen size a theme was drawn for with this phone's screen");

        section(ui, "Restore", true);
        group(ui, |ui| {
            row(ui, 36.0, |ui| {
                label(ui, "Backup folder");
                ui.label(RichText::new("untested on the phone").size(12.0).color(c().red));
                value_r(ui, |ui| {
                    if ui.add_enabled(idle, button("Choose…")).clicked() {
                        if let Some(d) = rfd::FileDialog::new().set_directory(worker::themes_dir()).pick_folder() {
                            self.confirm = Some((format!("Restore {} to the phone? This path is untested on the phone.", d.display()),
                                Job::ThemeRestore(d)));
                        }
                    }
                });
            });
        });
    }

    fn page_shot(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        // Moment: the capture sits in a bezel like the real screen (480x360 at 0.8).
        let (w, h) = (384.0, 288.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h + 32.0), Sense::hover());
        let bz = Rect::from_center_size(r.center(), vec2(w + 32.0, h + 32.0));
        let p = ui.painter();
        p.rect_filled(bz, 20, Color32::from_rgb(0x0a, 0x0a, 0x0b));
        p.rect_stroke(bz, 20, Stroke::new(1.5, Color32::from_rgb(0x44, 0x44, 0x4a)), StrokeKind::Inside);
        let s = Rect::from_center_size(bz.center(), vec2(w, h));
        match &self.shot {
            Some((t, _)) => { p.image(t.id(), s, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
            None => {
                p.rect_filled(s, 4, Color32::from_rgb(0x05, 0x05, 0x06));
                p.text(s.center(), Align2::CENTER_CENTER, "No capture yet", FontId::proportional(13.0), Color32::from_rgb(0x74, 0x74, 0x7b));
            }
        }
        ui.add_space(16.0);
        actions(ui, |ui| {
            if ui.add_enabled(idle, primary_button("Take screenshot")).clicked() { self.start(Job::Screenshot); }
            if ui.add_enabled(self.shot.is_some(), button("Save as PNG…")).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_directory(&self.save_dir)
                    .set_file_name(format!("{}.png", self.shot_name)).save_file() {
                    if let Some((_, img)) = &self.shot {
                        match img.save(&path) {
                            Ok(_) => {
                                self.log.push((Kind::Note, format!("saved {}", path.display())));
                                if let Some(d) = path.parent() { self.save_dir = d.to_path_buf(); store_save_dir(&self.save_dir); }
                            }
                            Err(e) => self.log.push((Kind::Err, format!("could not save PNG: {e}"))),
                        }
                    }
                }
            }
        });
        self.save_folder_row(ui);
    }

    fn save_folder_row(&mut self, ui: &mut egui::Ui) {
        section(ui, "Save screenshots to", true);
        group(ui, |ui| {
            row(ui, 36.0, |ui| {
                let home = std::env::var("HOME").unwrap_or_default();
                let shown = self.save_dir.display().to_string().replacen(&home, "~", 1);
                ui.label(RichText::new(shown).monospace().size(12.0).color(c().text2));
                value_r(ui, |ui| {
                    if ui.add(button("Change…")).clicked() {
                        if let Some(d) = rfd::FileDialog::new().set_title("Default folder for saved screenshots").set_directory(&self.save_dir).pick_folder() {
                            self.save_dir = d; store_save_dir(&self.save_dir);
                        }
                    }
                });
            });
        });
        caption(ui, "Save as PNG opens here and always lets you pick another folder or name");
    }

    fn page_backup(&mut self, ui: &mut egui::Ui) {
        let idle = self.busy.is_none();
        section(ui, "Full backup", false);
        group(ui, |ui| {
            row(ui, 36.0, |ui| {
                label(ui, "Every database on the phone");
                value_r(ui, |ui| { if ui.add_enabled(idle, primary_button("Back up")).clicked() { self.start(Job::FullBackup(self.device.as_ref().map(|d| d.pin.clone()).unwrap_or_else(|| "device".into()))); } });
            });
        });
        caption(ui, &format!("One .tar.gz in {}, checked with gzip -t. Barry's format, not a Desktop Manager .ipd. It can take several minutes", tilde(&worker::backups_dir())));
        section(ui, &format!("Existing backups, {}", self.backups.len()), true);
        group(ui, |ui| {
            if self.backups.is_empty() {
                row(ui, 36.0, |ui| { ui.label(RichText::new("None yet").size(13.0).color(c().muted)); });
            }
            for (i, (n, sz)) in self.backups.iter().enumerate() {
                if i > 0 { sep(ui); }
                row(ui, 36.0, |ui| {
                    ui.label(RichText::new(n).monospace().size(12.0).color(c().text));
                    value_r(ui, |ui| {
                        ui.label(RichText::new(format!("{:.1} MB", *sz as f64 / 1_048_576.0)).monospace().size(11.0).color(c().muted));
                    });
                });
            }
        });
    }
}

// ---------- parts ----------

fn section(ui: &mut egui::Ui, t: &str, gap: bool) {
    if gap { ui.add_space(20.0); }
    ui.horizontal(|ui| { ui.add_space(12.0); ui.label(RichText::new(t).size(12.0).color(c().text2)); });
    ui.add_space(4.0);
}
/// A folder or .cod/.jad/.alx pick that looks like a theme (BlackBerry themes are modules named *theme*).
fn is_theme_pick(p: &std::path::Path) -> bool {
    let has_cod = |d: &std::path::Path| std::fs::read_dir(d).into_iter().flatten().flatten()
        .any(|e| e.file_name().to_string_lossy().to_lowercase().contains("theme") && e.path().extension().is_some_and(|x| x == "cod"));
    if p.is_dir() { has_cod(p) } else { p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("theme")) && p.extension().is_some_and(|x| x == "cod") }
}

fn tilde(p: &std::path::Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    p.display().to_string().replacen(&home, "~", 1)
}

fn caption(ui: &mut egui::Ui, t: &str) {
    ui.add_space(8.0);
    ui.horizontal(|ui| { ui.add_space(12.0); ui.add(egui::Label::new(RichText::new(t).size(11.0).color(c().muted)).wrap()); });
}
fn group(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let out = egui::Frame::new().fill(c().group).stroke(Stroke::new(1.0_f32, c().hair)).corner_radius(grp_r())
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| { ui.set_width(ui.available_width()); ui.spacing_mut().item_spacing.y = 0.0; add(ui); });
    // BlackBerry chrome: a 1px light edge along the top of every grouped surface (dark theme only)
    if DARK.load(Ordering::Relaxed) {
        let r = out.response.rect;
        let inset = grp_r() as f32;
        ui.painter().hline((r.left() + inset)..=(r.right() - inset), r.top() + 1.0, Stroke::new(1.0_f32, Color32::from_white_alpha(22)));
    }
}
fn row(ui: &mut egui::Ui, h: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), h), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(h);
        add(ui);
    });
}
fn label(ui: &mut egui::Ui, t: &str) { ui.label(RichText::new(t).size(13.0).color(c().text)); }
fn value_r(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}
fn sep(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0, c().hair);
}

fn button(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t).size(13.0).color(c().text))
        .fill(c().soft).stroke(Stroke::new(1.0, c().hair)).corner_radius(ctl_r()).min_size(vec2(0.0, btn_h()))
}
fn primary_button(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t).size(13.0).color(c().on_accent))
        .fill(c().accent).corner_radius(ctl_r()).min_size(vec2(0.0, btn_h()))
}

fn nav_row(ui: &mut egui::Ui, p: Page, name: &str, n: usize, sel: bool) -> egui::Response {
    let h = if WIN { 36.0 } else { 28.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if sel { ui.painter().rect_filled(r, ctl_r(), c().sel); }
    else if resp.hovered() { ui.painter().rect_filled(r, ctl_r(), c().soft); }
    if WIN && sel { // Fluent: accent pill on the left edge of the selected row
        ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 2.0, r.center().y), vec2(3.0, 16.0)), 2, c().accent);
    }
    nav_icon(ui.painter(), p, pos2(r.left() + 16.0, r.center().y), if sel { c().accent } else { c().text2 });
    ui.painter().text(pos2(r.left() + 32.0, r.center().y), Align2::LEFT_CENTER, name,
        FontId::proportional(13.0), c().text);
    // shortcut keycap (Cmd+N / Ctrl+N), the BlackBerry keyboard habit
    let cap = format!("{}{}", mod_key(), n);
    let g = ui.painter().layout_no_wrap(cap, FontId::proportional(10.0), c().text2);
    let kw = g.size().x + 10.0;
    let kr = Rect::from_center_size(pos2(r.right() - 8.0 - kw / 2.0, r.center().y), vec2(kw, 16.0));
    ui.painter().rect_stroke(kr, 4, Stroke::new(1.0_f32, c().hair), StrokeKind::Inside);
    ui.painter().galley(kr.center() - g.size() / 2.0, g, c().text2);
    resp
}

/// 16px line icons, 1.5 stroke, drawn from primitives (no icon font on macOS to rely on).
fn nav_icon(p: &Painter, page: Page, ctr: Pos2, col: Color32) {
    let s = Stroke::new(1.5, col);
    let rr = |w: f32, h: f32, o: Vec2, r: u8| p.rect_stroke(Rect::from_center_size(ctr + o, vec2(w, h)), r, s, StrokeKind::Middle);
    match page {
        Page::Device => {
            rr(9.0, 14.0, Vec2::ZERO, 2);
            p.line_segment([ctr + vec2(-1.5, 4.5), ctr + vec2(1.5, 4.5)], s);
        }
        Page::Apps => for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] { rr(5.0, 5.0, vec2(dx, dy), 1); },
        Page::Themes => {
            p.circle_stroke(ctr, 6.5, s);
            for (dx, dy) in [(-2.5, -1.5), (1.0, -3.0), (3.0, 1.0)] { p.circle_filled(ctr + vec2(dx, dy), 1.0, col); }
        }
        Page::Screenshot => {
            rr(14.0, 10.0, vec2(0.0, 1.0), 2);
            p.circle_stroke(ctr + vec2(0.0, 1.0), 2.5, s);
        }
        Page::Backup => {
            p.line_segment([ctr + vec2(-6.0, 1.0), ctr + vec2(-6.0, 6.0)], s);
            p.line_segment([ctr + vec2(-6.0, 6.0), ctr + vec2(6.0, 6.0)], s);
            p.line_segment([ctr + vec2(6.0, 6.0), ctr + vec2(6.0, 1.0)], s);
            p.line_segment([ctr + vec2(0.0, -6.0), ctr + vec2(0.0, 2.5)], s);
            p.line_segment([ctr + vec2(-3.0, -0.5), ctr + vec2(0.0, 2.5)], s);
            p.line_segment([ctr + vec2(3.0, -0.5), ctr + vec2(0.0, 2.5)], s);
        }
    }
}

/// BlackBerry Bold 9780 front, drawn in a 100 x 180 box (real body 60 x 109 mm): silver trim, earpiece grille and LED,
/// 4:3 screen, Call / Menu / trackpad / Back / End, then the four-row QWERTY with its legends on a smile curve.
/// Keep in sync with make_icon.py. Hardware, so fixed colours in both themes.
fn draw_phone(p: &Painter, r: Rect, dev: Option<&Device>) {
    let sc = r.width() / 100.0;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * sc;
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let trim = Color32::from_rgb(0x9a, 0x9a, 0xa2);
    let body = Color32::from_rgb(0x0b, 0x0b, 0x0c);
    let part = Color32::from_rgb(0x15, 0x15, 0x18);
    let ridge = Color32::from_rgb(0x58, 0x58, 0x60);
    let white = Color32::from_rgb(0xf0, 0xf0, 0xf2);
    let dim = Color32::from_rgb(0xb4, 0xb4, 0xba);
    let on = dev.is_some();
    let _ = (body, trim, part);
    // side keys first, so the body overlaps their roots: volume rocker and convenience key right, convenience key left
    for (y0, y1) in [(44.0, 52.0), (55.0, 63.0), (70.0, 76.0)] { p.rect_filled(rect(98.4, y0, 101.2, y1), 0.9 * sc, Color32::from_rgb(0xb4, 0xb5, 0xbd)); }
    p.rect_filled(rect(-1.2, 52.0, 1.6, 60.0), 0.9 * sc, Color32::from_rgb(0xb4, 0xb5, 0xbd));
    vgrad(p, r, 13.0 * sc, CHROME); // polished chrome edge, a heavier bright chin
    vgrad(p, Rect::from_min_max(r.min + vec2(2.0, 1.7) * sc, r.max - vec2(2.0, 4.4) * sc), 11.2 * sc,
          &[(0.0, Color32::from_rgb(0x23, 0x23, 0x27)), (0.03, Color32::from_rgb(0x16, 0x16, 0x19)), (0.45, Color32::from_rgb(0x0c, 0x0c, 0x0e)), (1.0, Color32::from_rgb(0x09, 0x09, 0x0a))]); // black face with a soft top-edge light
    // slightly curved sides catch light
    p.rect_filled(rect(1.5, 14.0, 5.2, 166.0), 1.8 * sc, Color32::from_rgb(0x1a, 0x1a, 0x1e));
    p.rect_filled(rect(94.8, 14.0, 98.5, 166.0), 1.8 * sc, Color32::from_rgb(0x1a, 0x1a, 0x1e));
    // forehead: earpiece grille, LED, seam
    vgrad(p, rect(33.0, 6.2, 67.0, 12.8), 3.0 * sc, &[(0.0, Color32::from_rgb(0xb9, 0xba, 0xc1)), (0.5, Color32::from_rgb(0x7d, 0x7e, 0x86)), (1.0, Color32::from_rgb(0x55, 0x56, 0x5d))]); // chrome rim
    p.rect_filled(rect(34.1, 7.3, 65.9, 11.7), 2.2 * sc, Color32::from_rgb(0x05, 0x05, 0x06));
    if sc >= 1.2 { for j in 0..3 { for i in 0..18 { p.circle_filled(at(36.4 + i as f32 * 1.7, 8.4 + j as f32 * 1.2), 0.34 * sc, Color32::from_rgb(0x84, 0x85, 0x8d)); } } }
    p.circle_filled(at(26.5, 9.4), 1.15 * sc, Color32::from_rgb(0x6a, 0x6b, 0x73)); p.circle_filled(at(26.5, 9.4), 0.85 * sc, Color32::from_rgb(0x08, 0x08, 0x0a)); // light and proximity sensors
    p.circle_filled(at(21.5, 9.4), 0.6 * sc, Color32::from_rgb(0x4b, 0x4c, 0x53)); p.circle_filled(at(21.5, 9.4), 0.38 * sc, Color32::from_rgb(0x07, 0x07, 0x08));
    p.rect_filled(rect(74.6, 7.2, 78.6, 11.6), 1.1 * sc, Color32::from_rgb(0x0a, 0x0a, 0x0b)); // LED well
    p.rect_filled(rect(75.4, 7.8, 77.8, 11.0), 0.8 * sc, if on { DARK_PAL.ok } else { Color32::from_rgb(0x38, 0x38, 0x3c) });
    p.line_segment([at(3.0, 23.0), at(97.0, 23.0)], Stroke::new(1.0_f32, Color32::from_rgb(0x22, 0x22, 0x26)));
    // screen, 84 x 63 = 4:3, in a thick glossy bezel. Off with no phone; lit home screen when the Mac sees one.
    let screen = rect(8.0, 30.0, 92.0, 93.0);
    vgrad(p, screen.expand(2.6 * sc), 3.4 * sc, &[(0.0, Color32::from_rgb(0x1e, 0x1e, 0x22)), (0.5, Color32::from_rgb(0x0a, 0x0a, 0x0c)), (1.0, Color32::from_rgb(0x05, 0x05, 0x06))]);
    p.rect_stroke(screen.expand(2.6 * sc), 3.4 * sc, Stroke::new(1.0_f32, Color32::from_rgb(0x3a, 0x3a, 0x40)), StrokeKind::Inside);
    if on { home_screen(p, screen, sc); } else { p.rect_filled(screen, 0.8 * sc, Color32::from_rgb(0x05, 0x05, 0x06)); }
    match dev {
        Some(d) => {
            let pill = Rect::from_center_size(screen.center(), vec2(70.0 * sc * 0.6, 11.0 * sc * 0.5));
            p.rect_filled(pill.expand2(vec2(4.0, 1.0)), 4.0, Color32::from_black_alpha(170));
            p.text(screen.center(), Align2::CENTER_CENTER, &d.pin, FontId::monospace(13.0), Color32::from_rgb(0xec, 0xec, 0xee));
        }
        None => { p.text(screen.center(), Align2::CENTER_CENTER, "No phone", FontId::proportional(12.0), Color32::from_rgb(0x9a, 0x9a, 0xa0)); }
    }
    // hardware keys: Call, Menu, trackpad, Back, End
    let cy = 108.0;
    for (x0, x1) in [(4.0, 22.0), (22.0, 40.0), (60.0, 78.0), (78.0, 96.0)] {
        let (top, bot) = if x0 == 78.0 { (Color32::from_rgb(0x3a, 0x15, 0x18), Color32::from_rgb(0x1c, 0x0b, 0x0c)) } else { (Color32::from_rgb(0x2c, 0x2c, 0x31), Color32::from_rgb(0x12, 0x12, 0x14)) }; // End sits on a red-tinted tile
        let k = rect(x0 + 0.4, 100.0, x1 - 0.4, 116.0);
        vgrad(p, k, 3.2 * sc, &[(0.0, top), (1.0, bot)]);
        vgrad(p, rect(x0 + 1.2, 100.8, x1 - 1.2, 104.4), 2.0 * sc, &[(0.0, Color32::from_white_alpha(34)), (1.0, Color32::from_white_alpha(2))]); // gloss
        p.rect_stroke(k, 3.2 * sc, Stroke::new(1.0_f32, Color32::from_white_alpha(26)), StrokeKind::Inside);
    }
    let st = |c: Color32, w: f32| Stroke::new(w * sc, c);
    // Call: yellow-green handset line
    let g = Color32::from_rgb(0xc4, 0xdd, 0x2c);
    p.line_segment([at(8.5, cy - 1.0), at(8.5, cy + 0.6)], st(g, 1.1)); p.line_segment([at(8.5, cy + 0.6), at(10.0, cy + 2.0)], st(g, 1.1));
    p.line_segment([at(10.0, cy + 2.0), at(16.0, cy + 2.0)], st(g, 1.1)); p.line_segment([at(16.0, cy + 2.0), at(17.5, cy + 0.6)], st(g, 1.1));
    p.line_segment([at(17.5, cy + 0.6), at(17.5, cy - 1.0)], st(g, 1.1));
    // Menu: dot-matrix mark
    for (gx, gy) in [(0.0, 0.0), (1.0, 0.0), (2.0, 0.35), (0.0, 1.0), (1.0, 1.0), (2.0, 1.35), (1.0, 2.0), (0.0, 2.0), (2.0, 2.35)] {
        p.rect_filled(Rect::from_min_size(at(27.0 + gx * 1.7, cy - 2.7 + gy * 1.7), vec2(1.25 * sc, 1.25 * sc)), 0.25 * sc, white);
    }
    // trackpad: rounded square with a silver ring
    vgrad(p, rect(43.0, cy - 7.0, 57.0, cy + 7.0), 3.8 * sc, CHROME);
    vgrad(p, rect(43.9, cy - 6.1, 56.1, cy + 6.1), 3.0 * sc, &[(0.0, Color32::from_rgb(0x2a, 0x2a, 0x30)), (1.0, Color32::from_rgb(0x0a, 0x0a, 0x0c))]);
    vgrad(p, rect(44.8, cy - 5.2, 55.2, cy + 5.2), 2.4 * sc, &[(0.0, Color32::from_rgb(0x20, 0x20, 0x26)), (0.5, Color32::from_rgb(0x0b, 0x0b, 0x0d)), (1.0, Color32::from_rgb(0x05, 0x05, 0x06))]); // optical lens
    vgrad(p, rect(46.2, cy - 4.4, 53.8, cy - 1.0), 1.8 * sc, &[(0.0, Color32::from_white_alpha(70)), (1.0, Color32::from_white_alpha(4))]);
    // Back: return arrow
    let a = |x: f32, y: f32| at(69.0 + x, cy + y);
    for (p0, p1) in [((-3.5, -1.0), (2.5, -1.0)), ((2.5, -1.0), (4.0, 0.5)), ((4.0, 0.5), (2.5, 2.2)), ((2.5, 2.2), (-1.5, 2.2)), ((-3.5, -1.0), (-1.8, -2.6)), ((-3.5, -1.0), (-1.8, 0.6))] {
        p.line_segment([a(p0.0, p0.1), a(p1.0, p1.1)], st(white, 0.9));
    }
    // End: red hang-up arc over a power ring
    let rd = Color32::from_rgb(0xe8, 0x2c, 0x2c);
    for (p0, p1) in [((-4.5, -0.4), (-4.5, -2.0)), ((-4.5, -2.0), (-3.0, -3.0)), ((-3.0, -3.0), (3.0, -3.0)), ((3.0, -3.0), (4.5, -2.0)), ((4.5, -2.0), (4.5, -0.4))] {
        p.line_segment([at(87.0 + p0.0, cy + p0.1), at(87.0 + p1.0, cy + p1.1)], st(rd, 1.1));
    }
    p.circle_stroke(at(87.0, cy + 2.0), 1.9 * sc, st(rd, 0.9));
    // keyboard
    let rows: [&[(&str, &str, f32)]; 4] = [
        &[("Q", "#", 1.0), ("W", "1", 1.0), ("E", "2", 1.0), ("R", "3", 1.0), ("T", "(", 1.0), ("Y", ")", 1.0), ("U", "_", 1.0), ("I", "-", 1.0), ("O", "+", 1.0), ("P", "@", 1.0)],
        &[("A", "*", 1.0), ("S", "4", 1.0), ("D", "5", 1.0), ("F", "6", 1.0), ("G", "/", 1.0), ("H", ":", 1.0), ("J", ";", 1.0), ("K", "'", 1.0), ("L", "\"", 1.0), ("DEL", "", 1.0)],
        &[("alt", "", 1.0), ("Z", "7", 1.0), ("X", "8", 1.0), ("C", "9", 1.0), ("V", "?", 1.0), ("B", "!", 1.0), ("N", ",", 1.0), ("M", ".", 1.0), ("$", "", 1.0), ("ENTER", "", 1.0)],
        &[("SHL", "", 1.3), ("0", "", 1.0), ("space", "", 3.2), ("sym", "", 1.2), ("SHR", "", 1.3)], // real bottom row: 8 columns, inset one key each side
    ];
    let (kx0, kw_total, pitch_y, kh) = (5.2_f32, 89.6_f32, 12.8_f32, 11.0_f32);
    let col = kw_total / 10.0;
    let curve = |cx: f32| 1.3 * (1.0 - ((cx - 50.0) / 45.0).powi(2)); // centre sits lower: a smile
    for (ri, row) in rows.iter().enumerate() {
        let y0 = 121.0 + ri as f32 * pitch_y;
        let pts: Vec<Pos2> = (0..=12).map(|i| { let x = 5.0 + i as f32 * 7.5; at(x, y0 - 0.9 + curve(x)) }).collect();
        p.add(egui::Shape::line(pts, Stroke::new(0.8_f32, ridge)));
        let mut x = kx0 + if ri == 3 { col } else { 0.0 };
        for (main, sec, w) in row.iter() {
            let kw = col * w - 0.9;
            let cx = x + kw / 2.0;
            let y = y0 + curve(cx);
            let k = rect(x, y, x + kw, y + kh);
            p.rect_filled(k.expand(0.5 * sc), 2.8 * sc, Color32::from_black_alpha(170)); // shade in the gaps
            vgrad(p, k, 2.5 * sc, &[(0.0, Color32::from_rgb(0x20, 0x20, 0x24)), (1.0, Color32::from_rgb(0x06, 0x06, 0x07))]); // body, darker lower edge
            p.rect_stroke(k, 2.5 * sc, Stroke::new(1.0_f32, Color32::from_white_alpha(34)), StrokeKind::Inside); // rim glint
            // domed cap with a top highlight
            let cap = Rect::from_min_max(k.min + vec2(0.7 * sc, 0.55 * sc), pos2(k.max.x - 0.7 * sc, k.min.y + 9.0 * sc));
            vgrad(p, cap, 2.1 * sc, &[(0.0, Color32::from_rgb(0x45, 0x45, 0x4c)), (0.4, Color32::from_rgb(0x2b, 0x2b, 0x30)), (1.0, Color32::from_rgb(0x18, 0x18, 0x1b))]);
            vgrad(p, Rect::from_min_max(cap.min + vec2(0.9 * sc, 0.4 * sc), pos2(cap.max.x - 0.9 * sc, cap.min.y + 2.4 * sc)), 1.0 * sc, &[(0.0, Color32::from_white_alpha(70)), (1.0, Color32::from_white_alpha(4))]);
            let seg = |pts: &[(f32, f32)], ox: f32, oy: f32, c: Color32, w: f32| {
                for pr in pts.windows(2) { p.line_segment([at(ox + pr[0].0, oy + pr[0].1), at(ox + pr[1].0, oy + pr[1].1)], st(c, w)); }
            };
            match *main {
                "ENTER" => {
                    seg(&[(2.4, -2.4), (2.4, 0.6), (-2.4, 0.6)], cx, y + 5.6, white, 0.7);
                    seg(&[(-1.0, -0.6), (-2.4, 0.6), (-1.0, 1.8)], cx, y + 5.6, white, 0.7);
                }
                "SHL" | "SHR" => {
                    let (ax, tx) = if *main == "SHL" { (-3.6, 1.2) } else { (3.6, -1.2) };
                    seg(&[(0.0, 3.6), (0.0, -0.6)], cx + ax, y + 5.6, white, 0.7);
                    seg(&[(-1.2, 0.6), (0.0, -0.6), (1.2, 0.6)], cx + ax, y + 5.6, white, 0.7);
                    p.text(at(cx + tx, y + 6.2), Align2::CENTER_CENTER, "aA", FontId::proportional(3.4 * sc), white);
                }
                "DEL" => {
                    p.text(at(cx, y + 3.8), Align2::CENTER_CENTER, "del", FontId::proportional(3.0 * sc), white);
                    seg(&[(2.6, 0.0), (-2.6, 0.0)], cx, y + 7.8, white, 0.6);
                    seg(&[(-1.4, -1.1), (-2.6, 0.0), (-1.4, 1.1)], cx, y + 7.8, white, 0.6);
                }
                m if m.len() > 1 => { p.text(at(cx, y + 5.6), Align2::CENTER_CENTER, m, FontId::proportional(3.4 * sc), white); }
                m => {
                    p.text(at(cx + 1.3, y + 6.9), Align2::CENTER_CENTER, m, FontId::proportional(4.6 * sc), white);
                    if sc >= 2.2 && !sec.is_empty() { p.text(at(x + 0.9, y + 0.7), Align2::LEFT_TOP, *sec, FontId::proportional(3.2 * sc), dim); }
                    if m == "$" { // speaker mark
                        seg(&[(0.0, -0.8), (1.2, -0.8), (2.6, -1.8), (2.6, 1.8), (1.2, 0.8), (0.0, 0.8), (0.0, -0.8)], x + kw - 5.4, y + 3.0, dim, 0.5);
                    }
                }
            }
            x += col * w;
        }
    }
}

/// Generic home screen: dusk sky over dark rocks, status bar, clock and date, a dock of six tiles with the first selected.
fn home_screen(p: &Painter, s: Rect, sc: f32) {
    let p = &p.with_clip_rect(s.intersect(p.clip_rect())); // rocks and streak must not spill past the glass
    let h = s.height();
    let at = |fx: f32, fy: f32| pos2(s.left() + s.width() * fx, s.top() + h * fy);
    let sky = [(0.0, Color32::from_rgb(0x10, 0x1c, 0x3a)), (0.25, Color32::from_rgb(0x1f, 0x2f, 0x5c)), (0.45, Color32::from_rgb(0x4b, 0x44, 0x74)),
               (0.62, Color32::from_rgb(0xa8, 0x5a, 0x5a)), (0.70, Color32::from_rgb(0xe4, 0x83, 0x3f)), (0.75, Color32::from_rgb(0xf6, 0xbb, 0x62)), (1.0, Color32::from_rgb(0x0d, 0x0b, 0x0a))];
    vgrad(p, s, 0.9 * sc, &sky);
    let rock = Color32::from_rgb(0x17, 0x12, 0x0f);
    for (x, y, half) in [(0.10, 0.70, 0.14), (0.30, 0.65, 0.16), (0.55, 0.68, 0.15), (0.82, 0.69, 0.16), (0.0, 0.80, 0.14), (0.45, 0.75, 0.2), (0.95, 0.76, 0.12)] {
        p.add(egui::Shape::convex_polygon(vec![at(x - half, 0.82), at(x, y), at(x + half, 0.82)], rock, Stroke::NONE));
    }
    p.rect_filled(Rect::from_min_max(at(0.0, 0.80), at(1.0, 1.0)), 0.9 * sc, rock);
    p.rect_filled(Rect::from_min_max(at(0.0, 0.0), at(1.0, 4.6 / 63.0)), 0.9 * sc, Color32::from_black_alpha(120)); // status bar
    for k in 0..4 { let x = s.left() + (2.0 + k as f32 * 1.2) * sc; p.rect_filled(Rect::from_min_max(pos2(x, s.top() + (3.4 - (k + 1) as f32 * 0.6) * sc), pos2(x + 0.8 * sc, s.top() + 3.4 * sc)), 0.0, Color32::from_rgb(0xe8, 0xe8, 0xec)); }
    p.rect_filled(Rect::from_min_size(pos2(s.right() - 8.0 * sc, s.top() + 1.6 * sc), vec2(5.0 * sc, 1.8 * sc)), 0.4 * sc, Color32::from_rgb(0xe8, 0xe8, 0xec));
    p.add(egui::Shape::convex_polygon(vec![at(0.0, 0.0), at(0.50, 0.0), at(0.22, 0.74), at(0.0, 0.74)], Color32::from_white_alpha(20), Stroke::NONE)); // reflection streak
    p.text(pos2(s.center().x, s.top() + h * 0.22), Align2::CENTER_CENTER, "12:21", FontId::proportional(9.5 * sc), Color32::WHITE);
    if sc >= 1.2 { p.text(pos2(s.center().x, s.top() + h * 0.345), Align2::CENTER_CENTER, "Sun 27 Dec", FontId::proportional(3.2 * sc), Color32::from_rgb(0xdc, 0xdc, 0xe4)); }
    for i in 0..6 {
        let x = s.left() + 3.2 * sc + i as f32 * 13.4 * sc;
        let t = Rect::from_min_size(pos2(x, s.bottom() - 14.6 * sc), vec2(11.0 * sc, 10.2 * sc));
        if i == 0 {
            vgrad(p, t.expand(0.5 * sc), 2.4 * sc, &[(0.0, Color32::from_rgb(0x6a, 0xa5, 0xf0)), (1.0, Color32::from_rgb(0x2f, 0x6f, 0xd0))]);
            p.rect_stroke(t.expand(0.5 * sc), 2.4 * sc, Stroke::new(1.0_f32, Color32::from_white_alpha(200)), StrokeKind::Inside);
            p.rect_filled(Rect::from_center_size(t.center(), vec2(5.8 * sc, 4.2 * sc)), 0.5 * sc, Color32::from_white_alpha(235));
        } else {
            vgrad(p, t, 2.2 * sc, &[(0.0, Color32::from_rgb(0x39, 0x41, 0x4f)), (1.0, Color32::from_rgb(0x1e, 0x24, 0x2e))]);
            p.circle_filled(t.center(), 2.2 * sc, Color32::from_rgba_unmultiplied(0xaa, 0xb2, 0xc0, 150));
        }
    }
}

const CHROME: &[(f32, Color32)] = &[
    (0.0, Color32::from_rgb(0xf6, 0xf6, 0xf9)), (0.02, Color32::from_rgb(0xdc, 0xdd, 0xe3)), (0.10, Color32::from_rgb(0xb4, 0xb5, 0xbd)),
    (0.40, Color32::from_rgb(0x9a, 0x9b, 0xa3)), (0.66, Color32::from_rgb(0x8a, 0x8b, 0x93)), (0.88, Color32::from_rgb(0xb3, 0xb4, 0xbc)),
    (0.955, Color32::from_rgb(0x7e, 0x7f, 0x87)), (1.0, Color32::from_rgb(0x2a, 0x2a, 0x2f)),
];

fn grad_at(stops: &[(f32, Color32)], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let k = if w[1].0 > w[0].0 { (t - w[0].0) / (w[1].0 - w[0].0) } else { 0.0 };
            return w[0].1.lerp_to_gamma(w[1].1, k);
        }
    }
    stops.last().map_or(Color32::TRANSPARENT, |s| s.1)
}

/// A rounded rectangle filled with a top-to-bottom gradient: repainted in thin bands, each clipped to its slice, so the
/// corners stay exact. egui has no gradient fill with rounding.
fn vgrad(p: &Painter, r: Rect, rounding: f32, stops: &[(f32, Color32)]) {
    let n = ((r.height() / 2.0).ceil() as usize).clamp(3, 48);
    let bounds = p.clip_rect();
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let slice = Rect::from_min_max(pos2(r.left() - 2.0, r.top() + r.height() * t0), pos2(r.right() + 2.0, r.top() + r.height() * t1 + 0.6));
        p.with_clip_rect(slice.intersect(bounds)).rect_filled(r, rounding, grad_at(stops, (t0 + t1) / 2.0));
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let (ui_font, mono_font) = if WIN {
        ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\consola.ttf")
    } else {
        ("/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/SFNSMono.ttf")
    };
    for (name, path, fam) in [
        ("sf", ui_font, FontFamily::Proportional),
        ("sfmono", mono_font, FontFamily::Monospace),
    ] {
        if let Ok(b) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_owned(b)));
            fonts.families.get_mut(&fam).unwrap().insert(0, name.into());
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_visuals(ctx: &egui::Context, dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
    let k = c();
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = k.bg;
    v.window_fill = k.group;
    v.extreme_bg_color = k.bg;
    v.faint_bg_color = k.side;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.selection.bg_fill = k.accent.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, k.text);
    v.hyperlink_color = k.accent;
    let r = CornerRadius::same(ctl_r());
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, k.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, k.hair);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.fg_stroke = Stroke::new(1.0_f32, k.text);
        w.bg_stroke = Stroke::new(1.0_f32, k.hair);
    }
    v.widgets.inactive.bg_fill = k.soft;
    v.widgets.inactive.weak_bg_fill = k.soft;
    v.widgets.hovered.bg_fill = k.sel;
    v.widgets.hovered.weak_bg_fill = k.sel;
    v.widgets.active.bg_fill = k.sel;
    v.widgets.active.weak_bg_fill = k.sel;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 4.0);
        s.spacing.interact_size.y = btn_h();
        s.visuals.interact_cursor = None;
        s.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(15.0));
    });
}

/// A right-aligned button row of exactly one control height (a bare right_to_left layout would swallow the page's remaining height).
fn actions(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), btn_h()), Layout::right_to_left(Align::Center), add);
}

/// One `Label:   value` line from `bjavaloader deviceinfo` (format confirmed on the 9780). All-zero values are not shown:
/// this phone reports "OS Version: 0.0.0.0", which says nothing.
fn info_field(info: &str, key: &str) -> Option<String> {
    info.lines().find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().to_string()))
        .filter(|v| !v.is_empty() && !v.chars().all(|c| c == '0' || c == '.' || c == 'x'))
}

/// Default screenshot folder: remembered in ~/Library/Application Support/Barry/save_dir.txt, else the Desktop.
fn settings_file() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/Barry/save_dir.txt")
}
fn load_save_dir() -> PathBuf {
    std::fs::read_to_string(settings_file()).ok().map(|s| PathBuf::from(s.trim())).filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Desktop"))
}
fn store_save_dir(d: &std::path::Path) {
    let f = settings_file();
    if let Some(parent) = f.parent() { let _ = std::fs::create_dir_all(parent); }
    let _ = std::fs::write(f, d.to_string_lossy().as_bytes());
}
