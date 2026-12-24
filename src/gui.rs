//! The window. The work is done in threads (engine.rs, fastboot.rs), which tell it through a channel.
use crate::{cli, engine::{self, Job, STEPS}, fastboot::{self, State}, firmware, kit, languages, stop::{CANCEL, R, Stop, other}, texts::{EN, FR, Texts, fill}};
use eframe::egui::{self, Align, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, vec2};
use std::{path::{Path, PathBuf}, sync::{Arc, atomic::Ordering, mpsc}, time::{Duration, Instant}};

const INK: Color32 = Color32::from_rgb(0x23, 0x21, 0x1d);
const SOFT: Color32 = Color32::from_rgb(0x6b, 0x66, 0x5c);
const PAPER: Color32 = Color32::from_rgb(0xf7, 0xf5, 0xf1);
const LINE: Color32 = Color32::from_rgb(0xe3, 0xdf, 0xd6);
const EDGE: Color32 = Color32::from_rgb(0x9a, 0x94, 0x88);
const ORANGE: Color32 = Color32::from_rgb(0xbf, 0x53, 0x22);
const TINT: Color32 = Color32::from_rgb(0xfb, 0xf0, 0xea);
const GREEN: Color32 = Color32::from_rgb(0x2c, 0x6b, 0x3f);
const RED: Color32 = Color32::from_rgb(0xa3, 0x34, 0x1f);
const DARK: Color32 = Color32::from_rgb(0x24, 0x22, 0x1e);
const DIM: Color32 = Color32::from_rgb(0xa8, 0xa2, 0x95);
const DRIVER: &str = "https://developer.android.com/studio/run/win-usb";

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum Page { Welcome, Files, Language, Phone, Prepare, Install, Done }
use Page::*;
const PAGES: [Page; 7] = [Welcome, Files, Language, Phone, Prepare, Install, Done];

enum Said {
    Ios(Option<PathBuf>),
    Factory(Option<PathBuf>),
    Folder(Option<PathBuf>),
    Phone(R<Option<State>>),
    Unlocked(R<()>),
    Step(&'static str, Option<f64>),
    Made(R<(PathBuf, PathBuf)>),
    Wrote(u64, u64),
    Installed(R<()>),
}
#[derive(Clone, Copy, PartialEq)]
enum Ask { Unlock, Stop, Leave, Erase, Wait }

/// what the images depend on
#[derive(Clone, PartialEq)]
struct Wanted {
    work: String,
    ios: Option<PathBuf>,
    factory: Option<PathBuf>,
    blocks: u64,
    language: String,
    region: String,
}

struct Window {
    t: &'static Texts,
    page: Page,
    say: mpsc::Sender<Said>,
    said: mpsc::Receiver<Said>,
    agree: bool,
    ios: (bool, Option<PathBuf>), // (the user's own, the file)
    factory: (bool, Option<PathBuf>),
    work: String,
    room: Option<(String, u64, u64, Instant)>, // (of which folder, free, needed, when)
    language: &'static str,
    region: String,
    zone: String,
    search: String,
    phone: R<Option<State>>,
    busy: bool, // a question to the phone is under way
    unlocking: bool,
    looked: Option<Instant>,
    making: bool,
    steps: Vec<(Option<f64>, bool, Option<Instant>)>, // (how much, done, since when)
    images: Option<(PathBuf, PathBuf, Wanted)>,
    why: Option<Stop>,
    writing: Option<(u64, u64)>,
    ask: Option<Ask>,
    temporary: Option<u64>, // bytes that can be deleted at the end
    check: Option<(PathBuf, u32)>,
}

/// this program's own folder: the phone's keys, the window's settings
pub fn data() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let at = |name: &str, usual: PathBuf| std::env::var_os(name).filter(|v| !v.is_empty()).map_or(usual, PathBuf::from);
    let base = if cfg!(windows) { at("APPDATA", home.join("AppData/Roaming")) } else if cfg!(target_os = "macos") { home.join("Library/Application Support") } else { at("XDG_DATA_HOME", home.join(".local/share")) };
    base.join("HakiOS-Pixel8-Installer")
}

// ---- pieces of the window

fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(semi(15.0))
}
fn soft(text: impl Into<String>) -> RichText {
    RichText::new(text).color(SOFT)
}
fn card<T>(ui: &mut Ui, inside: impl FnOnce(&mut Ui) -> T) -> T {
    Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(Margin::symmetric(18, 15)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        inside(ui)
    }).inner
}
fn main_button(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).font(semi(15.0)).color(Color32::WHITE)).fill(ORANGE).stroke(Stroke::NONE).min_size(vec2(128.0, 40.0))
}
fn button(text: &str) -> Button<'_> {
    Button::new(text).min_size(vec2(96.0, 40.0))
}
fn tick(ui: &Ui, c: Pos2, r: f32, color: Color32) {
    ui.painter().line(vec![c + vec2(-0.42 * r, 0.02 * r), c + vec2(-0.1 * r, 0.34 * r), c + vec2(0.46 * r, -0.32 * r)], Stroke::new(1.9, color));
}
/// a mark in front of a line, its place given back
fn mark(ui: &mut Ui, size: f32) -> Pos2 {
    ui.allocate_exact_size(Vec2::splat(size), Sense::hover()).0.center()
}
/// title and explanation, side by side with a sign
fn point(ui: &mut Ui, color: Color32, title: &str, more: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 13.0;
        let c = mark(ui, 21.0);
        ui.painter().circle_filled(c, 4.0, color);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(strong(title));
            ui.label(soft(more));
        });
    });
}
fn bar(ui: &mut Ui, part: Option<f64>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    ui.painter().rect_filled(r, 4, LINE);
    let (from, to) = match part {
        Some(p) => (0.0, ui.ctx().animate_value_with_time(ui.scope_id().with("bar"), p.clamp(0.0, 1.0) as f32, 0.3)),
        None => {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            let x = (ui.input(|i| i.time) * 0.55 % 1.0) as f32 * 1.3 - 0.3;
            (x.max(0.0), (x + 0.3).min(1.0))
        }
    };
    if to > from {
        ui.painter().rect_filled(Rect::from_min_max(r.lerp_inside(vec2(from, 0.0)), r.lerp_inside(vec2(to, 1.0))), 4, ORANGE);
    }
}
fn trouble(ui: &mut Ui, title: &str, more: &str) {
    Frame::new().fill(Color32::from_rgb(0xfc, 0xee, 0xea)).stroke(Stroke::new(1.0, Color32::from_rgb(0xec, 0xc6, 0xbb))).corner_radius(12).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(strong(title).color(RED));
        ui.label(more);
    });
}
/// One of two ways, its whole line a button: a ring, words, and softer ones after them or at the right.
fn way(ui: &mut Ui, chosen: bool, text: &str, more: &str, right: &str) -> bool {
    let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    a.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, format!("{text}, {more}{right}")));
    let p = ui.painter();
    if chosen || a.hovered() || a.has_focus() {
        p.rect(r, 8, if chosen { TINT } else { PAPER }, if a.has_focus() { Stroke::new(1.5, ORANGE) } else { Stroke::NONE }, StrokeKind::Inside);
    }
    let c = Pos2::new(r.left() + 20.0, r.center().y);
    p.circle(c, 8.0, Color32::WHITE, Stroke::new(1.5, if chosen { ORANGE } else { EDGE }));
    if chosen {
        p.circle_filled(c, 4.2, ORANGE);
    }
    let end = p.text(Pos2::new(r.left() + 40.0, c.y), Align2::LEFT_CENTER, text, FontId::proportional(15.0), INK);
    p.text(Pos2::new(end.right() + 10.0, c.y), Align2::LEFT_CENTER, more, FontId::proportional(13.0), SOFT);
    p.text(Pos2::new(r.right() - 14.0, c.y), Align2::RIGHT_CENTER, right, FontId::proportional(13.0), SOFT);
    a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn style(c: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [("regular", &include_bytes!("../assets/Inter-Regular.ttf")[..]), ("semibold", &include_bytes!("../assets/Inter-SemiBold.ttf")[..])] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    let mut others = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(FontFamily::Name("semi".into()), [vec!["semibold".into()], others.clone()].concat());
    others.insert(0, "regular".into());
    fonts.families.insert(FontFamily::Proportional, others);
    c.set_fonts(fonts);
    c.set_theme(egui::Theme::Light);
    c.all_styles_mut(|s| {
        for (t, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 13.0)] {
            s.text_styles.insert(t, FontId::proportional(size));
        }
        s.text_styles.insert(TextStyle::Heading, semi(27.0));
        s.spacing.item_spacing = vec2(10.0, 9.0);
        s.spacing.button_padding = vec2(16.0, 9.0);
        s.spacing.interact_size.y = 38.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        *v = egui::Visuals::light();
        v.override_text_color = None;
        (v.panel_fill, v.window_fill, v.extreme_bg_color) = (PAPER, Color32::WHITE, Color32::WHITE);
        (v.window_corner_radius, v.menu_corner_radius) = (CornerRadius::same(14), CornerRadius::same(10));
        v.window_stroke = Stroke::new(1.0, LINE);
        v.hyperlink_color = ORANGE;
        v.selection.bg_fill = Color32::from_rgb(0xf3, 0xd3, 0xc3);
        v.selection.stroke = Stroke::new(1.5, ORANGE);
        let w = &mut v.widgets;
        for (x, fill, edge) in [(&mut w.noninteractive, PAPER, LINE), (&mut w.inactive, Color32::WHITE, Color32::from_rgb(0xcf, 0xca, 0xbe)), (&mut w.hovered, Color32::WHITE, EDGE), (&mut w.active, PAPER, ORANGE), (&mut w.open, Color32::WHITE, EDGE)] {
            (x.bg_fill, x.weak_bg_fill, x.bg_stroke, x.fg_stroke) = (fill, fill, Stroke::new(1.0, edge), Stroke::new(1.5, INK));
            (x.corner_radius, x.expansion) = (CornerRadius::same(8), 0.0);
        }
    });
}

// ----

impl Window {
    fn new(c: &egui::Context, check: Option<(usize, &'static Texts, PathBuf)>) -> Window {
        style(c);
        let (say, said) = mpsc::channel();
        let locale = sys_locale::get_locale().unwrap_or_default();
        let saved: serde_json::Value = std::fs::read(data().join("window.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let (language, region) = languages::nearest(&locale);
        let mut w = Window {
            t: Texts::of(saved["language"].as_str().unwrap_or(&locale)), page: Welcome, say, said, agree: false, ios: (false, None), factory: (false, None),
            work: saved["work"].as_str().map_or_else(|| std::env::home_dir().unwrap_or_default().join("iOS-Pixel8").to_string_lossy().into_owned(), |s| s.into()),
            room: None, language, region, zone: iana_time_zone::get_timezone().unwrap_or("UTC".into()), search: String::new(), phone: Ok(None), busy: false, unlocking: false, looked: None,
            making: false, steps: vec![(None, false, None); STEPS.len()], images: None, why: None, writing: None, ask: None, temporary: None, check: None,
        };
        if let Some((n, t, path)) = check {
            // (pictures of the pages, for tests: nothing runs behind them)
            let page = PAGES.get(n).copied().unwrap_or(if n == 8 { Prepare } else { Install });
            (w.t, w.page, w.check, w.agree, w.busy) = (t, page, Some((path, 0)), true, true);
            (w.work, w.language, w.region, w.zone) = (if cfg!(windows) { r"C:\iOS-Pixel8".into() } else { "/home/user/iOS-Pixel8".into() }, "fr", "FR".into(), "Europe/Paris".into());
            w.phone = Ok(Some(State { unlocked: false, blocks: engine::BLOCKS }));
            if page == Prepare {
                w.making = true;
                (0..4).for_each(|i| w.steps[i] = (Some(1.0), true, None));
                w.steps[4] = (Some(0.42), false, Instant::now().checked_sub(Duration::from_secs(120)));
            }
            match n {
                7 => w.ask = Some(Ask::Erase),
                8 => (w.making, w.why) = (false, Some(Stop::new("e_net").with("host", "updates.cdn-apple.com").with("why", "timeout"))),
                9 => w.writing = Some((37, 100)),
                _ => {}
            }
            w.temporary = Some(24_300_000_000);
        }
        w
    }
    fn save(&self) {
        let d = data();
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("window.json"), serde_json::json!({"language": self.t.code(), "work": self.work}).to_string());
    }
    /// f() in a thread; what it gives comes back to hear()
    fn later(&self, c: &egui::Context, f: impl FnOnce(&(dyn Fn(Said) + Sync)) + Send + 'static) {
        let (say, c) = (self.say.clone(), c.clone());
        std::thread::spawn(move || f(&|m| {
            let _ = say.send(m);
            c.request_repaint();
        }));
    }
    fn state(&self) -> Option<&State> {
        self.phone.as_ref().ok()?.as_ref()
    }
    fn wanted(&self) -> Wanted {
        let own = |f: &(bool, Option<PathBuf>)| f.1.clone().filter(|_| f.0);
        Wanted { work: self.work.clone(), ios: own(&self.ios), factory: own(&self.factory), blocks: self.state().map_or(0, |s| s.blocks), language: self.language.into(), region: self.region.clone() }
    }

    fn go(&mut self, c: &egui::Context, page: Page) {
        (self.page, self.why, self.looked) = (page, None, None);
        if page == Prepare {
            if self.images.as_ref().is_some_and(|i| i.2 == self.wanted()) {
                self.page = Install;
            } else {
                self.prepare(c);
            }
        }
    }

    fn hear(&mut self, c: &egui::Context) {
        while let Ok(m) = self.said.try_recv() {
            match m {
                Said::Ios(f) if f.is_some() => self.ios = (true, f),
                Said::Factory(f) if f.is_some() => self.factory = (true, f),
                Said::Folder(Some(f)) => {
                    self.work = if f.ends_with("iOS-Pixel8") { f } else { f.join("iOS-Pixel8") }.to_string_lossy().into_owned();
                    self.save();
                }
                Said::Ios(_) | Said::Factory(_) | Said::Folder(_) => {}
                Said::Phone(r) => (self.phone, self.busy, self.looked) = (r, false, Some(Instant::now())),
                Said::Unlocked(r) => {
                    (self.busy, self.unlocking, self.looked) = (false, false, Some(Instant::now()));
                    self.why = r.err();
                }
                Said::Step(step, part) => {
                    let now = STEPS.iter().position(|s| *s == step).unwrap();
                    for (i, s) in self.steps.iter_mut().enumerate().take(now + 1) {
                        if i < now || part == Some(1.0) {
                            *s = (Some(1.0), true, None);
                        } else {
                            *s = (part, false, s.2.filter(|_| part != Some(0.0)).or(Some(Instant::now())));
                        }
                    }
                }
                Said::Made(r) => {
                    self.making = false;
                    match r {
                        Ok((a, b)) => {
                            self.images = Some((a, b, self.wanted()));
                            self.page = Install;
                        }
                        Err(e) => self.why = Some(e),
                    }
                    if self.ask == Some(Ask::Leave) {
                        self.ask = None;
                    }
                }
                Said::Wrote(a, b) => self.writing = Some((a, b)),
                Said::Installed(r) => {
                    self.writing = None;
                    match r {
                        Ok(()) => {
                            self.temporary = Some(engine::size(Path::new(&self.work)));
                            self.page = Done;
                        }
                        Err(e) => self.why = Some(e),
                    }
                }
            }
        }
        if self.page == Phone && !self.busy {
            let wait = Duration::from_millis(if self.why.is_some() { 15000 } else { 1500 }).saturating_sub(self.looked.map_or(Duration::MAX, |t| t.elapsed()));
            if wait.is_zero() {
                (self.busy, self.why) = (true, None);
                self.later(c, |say| say(Said::Phone(fastboot::find().and_then(|p| p.map(|mut p| p.check()).transpose()))));
            } else {
                c.request_repaint_after(wait);
            }
        }
    }

    fn prepare(&mut self, c: &egui::Context) {
        CANCEL.store(false, Ordering::Relaxed);
        (self.why, self.images, self.making) = (None, None, true);
        self.steps.fill((None, false, None));
        self.save();
        let w = self.wanted();
        let place = |f: Option<PathBuf>, web: &str| f.map_or(web.into(), |f| f.to_string_lossy().into_owned());
        let job = Job { work: w.work.into(), phone: data().join("phone"), ios: place(w.ios, engine::IOS_URL), factory: place(w.factory, firmware::URL), blocks: w.blocks, zone: self.zone.clone(), language: (w.language, w.region), fixed: None };
        let (say, c) = (self.say.clone(), c.clone());
        std::thread::spawn(move || {
            let tell = |m| {
                let _ = say.send(m);
                c.request_repaint();
            };
            let last = std::sync::Mutex::new(Instant::now());
            // (a failure this program did not foresee stops the work, not the window)
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine::run(&job, &|step, part| {
                let mut l = last.lock().unwrap();
                if part.is_none_or(|p| p == 0.0 || p == 1.0) || l.elapsed().as_millis() > 100 {
                    *l = Instant::now();
                    tell(Said::Step(step, part));
                }
                if CANCEL.load(Ordering::Relaxed) { Err(Stop::new("cancelled")) } else { Ok(()) }
            })));
            tell(Said::Made(r.unwrap_or_else(|_| Err(other(cli::last_panic())))));
        });
    }
    fn install(&mut self, c: &egui::Context) {
        let Some((userdata, boot, w)) = self.images.clone() else { return };
        (self.why, self.writing) = (None, Some((0, 0)));
        self.later(c, move |say| {
            let last = std::sync::Mutex::new(Instant::now());
            let run = || fastboot::find()?.ok_or_else(|| Stop::new("e_gone"))?.install(&userdata, &boot, w.blocks, &|a, b| {
                let mut l = last.lock().unwrap();
                if l.elapsed().as_millis() > 100 {
                    *l = Instant::now();
                    say(Said::Wrote(a, b));
                }
                Ok(())
            });
            say(Said::Installed(run()));
        });
    }

    // ---- the side, with the way to go

    fn side(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.label(RichText::new(t.title).font(semi(18.0)).color(Color32::WHITE));
        ui.add_space(26.0);
        for (i, (p, name)) in PAGES.iter().zip([t.s_welcome, t.s_files, t.s_language, t.s_phone, t.s_prepare, t.s_install, t.s_done]).enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
            let (c, now, past) = (Pos2::new(r.left() + 13.0, r.center().y), *p == self.page, *p < self.page || self.page == Done);
            if i + 1 < PAGES.len() {
                ui.painter().line_segment([c + vec2(0.0, 15.0), c + vec2(0.0, 27.0)], Stroke::new(1.5, if past { ORANGE } else { Color32::from_rgb(0x4a, 0x46, 0x3e) }));
            }
            if past {
                ui.painter().circle_filled(c, 12.0, ORANGE);
                tick(ui, c, 11.0, Color32::WHITE);
            } else {
                ui.painter().circle(c, 12.0, if now { Color32::WHITE } else { DARK }, Stroke::new(1.5, if now { Color32::WHITE } else { Color32::from_rgb(0x5d, 0x58, 0x4e) }));
                ui.painter().text(c, Align2::CENTER_CENTER, i + 1, semi(12.5), if now { DARK } else { DIM });
            }
            let (font, color) = if now { (semi(15.0), Color32::WHITE) } else { (FontId::proportional(15.0), if past { Color32::from_rgb(0xdc, 0xd7, 0xcb) } else { DIM }) };
            ui.painter().text(c + vec2(26.0, 0.0), Align2::LEFT_CENTER, name, font, color);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for l in [&EN, &FR] {
                    let on = l.code() == self.t.code();
                    let b = Button::new(RichText::new(l.name).size(13.0).color(if on { Color32::WHITE } else { DIM })).fill(if on { Color32::from_rgb(0x45, 0x41, 0x39) } else { DARK }).stroke(Stroke::NONE).corner_radius(7);
                    if ui.scope(|ui| { ui.spacing_mut().interact_size.y = 30.0; ui.spacing_mut().button_padding = vec2(11.0, 6.0); ui.add(b) }).inner.clicked() && !on {
                        self.t = l;
                        self.save();
                    }
                }
            });
        });
    }

    // ---- the pages

    fn page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let writing = self.writing.is_some();
        let (head, text) = match self.page {
            Welcome => (t.h_welcome, t.welcome),
            Files => (t.h_files, t.files),
            Language => (t.h_language, t.language),
            Phone => (t.h_phone, ""),
            Prepare => (t.h_prepare, t.prepare),
            Install if writing => (t.h_installing, t.installing),
            Install => (t.h_install, t.ready),
            Done => (t.h_done, t.done),
        };
        ui.label(RichText::new(head).font(semi(27.0)));
        if !text.is_empty() {
            ui.label(soft(text));
        }
        ui.add_space(8.0);
        match self.page {
            Welcome => self.welcome(ui),
            Files => self.files(ui),
            Language => self.languages(ui),
            Phone => self.phone(ui),
            Prepare => self.preparation(ui),
            Install => self.installation(ui),
            Done => self.done(ui),
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let t = self.t;
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 13.0;
            for (a, b) in [(t.w1, t.w1_more), (t.w2, t.w2_more), (t.w3, t.w3_more), (t.w4, t.w4_more)] {
                point(ui, ORANGE, a, b);
            }
        });
        ui.add_space(4.0);
        if kit::there() || self.check.is_some() {
            let (r, a) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            a.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.agree, t.agree));
            let b = Rect::from_center_size(Pos2::new(r.left() + 12.0, r.center().y), Vec2::splat(20.0));
            ui.painter().rect(b, 5, if self.agree { ORANGE } else { Color32::WHITE }, Stroke::new(1.5, if self.agree || a.has_focus() { ORANGE } else { EDGE }), StrokeKind::Inside);
            if self.agree {
                tick(ui, b.center(), 11.0, Color32::WHITE);
            }
            ui.painter().text(Pos2::new(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, t.agree, FontId::proportional(15.0), INK);
            if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.agree = !self.agree;
            }
        } else {
            trouble(ui, t.no_kit, "");
        }
    }

    fn files(&mut self, ui: &mut Ui) {
        let t = self.t;
        for ios in [true, false] {
            card(ui, |ui| {
                let (own, file) = if ios { &mut self.ios } else { &mut self.factory };
                ui.label(strong(if ios { t.ios } else { t.fac }));
                ui.spacing_mut().item_spacing.y = 4.0;
                if way(ui, !*own, if ios { t.ios_web } else { t.fac_web }, "", if ios { t.ios_size } else { t.fac_size }) {
                    *own = false;
                }
                let name = file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
                let pick = way(ui, *own, if ios { t.ios_file } else { t.fac_file }, if ios { t.ios_which } else { t.fac_which }, "");
                if pick {
                    *own = true;
                }
                let mut open = pick && name.is_none();
                if *own {
                    ui.horizontal(|ui| {
                        ui.add_space(40.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            open |= ui.add(Button::new(t.browse)).clicked();
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(name.as_deref().map_or(soft(t.not_chosen), RichText::new)).truncate()));
                        });
                    });
                }
                if open {
                    let d = rfd::AsyncFileDialog::new().set_title(if ios { t.ios_file } else { t.fac_file });
                    let f = if ios { d.add_filter("IPSW", &["ipsw"]) } else { d.add_filter("ZIP", &["zip"]) }.pick_file();
                    self.later(ui.ctx(), move |say| {
                        let f = pollster::block_on(f).map(|f| f.path().to_path_buf());
                        say(if ios { Said::Ios(f) } else { Said::Factory(f) });
                    });
                }
            });
        }
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new(t.browse)).clicked() {
                        let f = rfd::AsyncFileDialog::new().set_title(t.folder).pick_folder();
                        self.later(ui.ctx(), move |say| say(Said::Folder(pollster::block_on(f).map(|f| f.path().to_path_buf()))));
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(strong(t.folder));
                        ui.add(egui::Label::new(&self.work).truncate());
                        let (free, need) = self.space();
                        let text = fill(t.free, &[("free", free.to_string()), ("need", need.to_string())]);
                        ui.label(RichText::new(text).size(13.0).color(if free < need { RED } else { SOFT }));
                    });
                });
            });
        });
    }
    /// (free, needed) in the work folder, in GB
    fn space(&mut self) -> (u64, u64) {
        if self.check.is_some() {
            return (212, engine::ROOM >> 30);
        }
        if self.room.as_ref().is_none_or(|r| r.0 != self.work || r.3.elapsed().as_secs() > 5) {
            let w = Path::new(&self.work);
            self.room = Some((self.work.clone(), engine::free(w).unwrap_or(0), engine::ROOM.saturating_sub(engine::size(w)), Instant::now()));
        }
        let r = self.room.as_ref().unwrap();
        (r.1 >> 30, r.2 >> 30)
    }

    fn languages(&mut self, ui: &mut Ui) {
        let t = self.t;
        let fr = t.code() == "fr";
        let plain = |s: &str| -> String { // (without its accents: "Etats" finds "États")
            use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
            s.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
        };
        card(ui, |ui| {
            let mut l: Vec<_> = languages::IOS.iter().map(|&(code, e, f, own)| {
                let name = if fr { f } else { e };
                (code, name, if own == name { "" } else { own }, if fr { e } else { f })
            }).collect();
            l.sort_by_key(|l| plain(l.1));
            if let Some(c) = list(ui, t, t.os_language, &l, self.language, &mut self.search, &plain) {
                self.language = c;
            }
            ui.add_space(8.0);
            let mut l: Vec<_> = languages::regions().map(|(code, e, f)| (code, if fr { f } else { e }, "", if fr { e } else { f })).collect();
            l.sort_by_key(|l| plain(l.1));
            if let Some(c) = list(ui, t, t.region, &l, &self.region, &mut self.search, &plain) {
                self.region = c.into();
            }
            ui.add_space(6.0);
            ui.label(soft(fill(t.zone, &[("zone", self.zone.clone())])).size(13.0));
        });
    }

    fn phone(&mut self, ui: &mut Ui) {
        let t = self.t;
        card(ui, |ui| {
            for (i, s) in [t.phone1, t.phone2, t.phone3].iter().enumerate() {
                ui.horizontal(|ui| {
                    let c = mark(ui, 26.0);
                    ui.painter().circle_filled(c, 12.0, TINT);
                    ui.painter().text(c, Align2::CENTER_CENTER, i + 1, semi(13.0), ORANGE);
                    ui.label(*s);
                });
            }
        });
        let state = self.state().cloned();
        card(ui, |ui| match (&self.phone, state) {
            (_, Some(s)) => {
                ui.horizontal(|ui| {
                    let c = mark(ui, 26.0);
                    ui.painter().circle_filled(c, 11.0, GREEN);
                    tick(ui, c, 10.0, Color32::WHITE);
                    ui.label(strong(t.found));
                    ui.label(soft(fill(t.found_more, &[("size", (s.blocks.saturating_sub(engine::SYSTEM_BLOCKS) * 4096 / 1_000_000_000).to_string())])));
                });
                if !s.unlocked {
                    ui.separator();
                    ui.label(strong(t.locked));
                    if self.unlocking {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(strong(t.unlock_wait).color(ORANGE));
                        });
                    } else {
                        ui.label(soft(t.unlock_how));
                        if let Some(e) = &self.why {
                            ui.label(RichText::new(t.stop(e)).color(RED));
                        }
                        if ui.horizontal(|ui| ui.add(button(t.unlock))).inner.clicked() {
                            self.ask = Some(Ask::Unlock);
                        }
                    }
                }
            }
            (Err(e), _) => {
                ui.label(strong(t.stop(e)).color(RED));
                self.help(ui);
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(20.0).color(ORANGE));
                    ui.label(strong(t.waiting));
                });
                self.help(ui);
            }
        });
    }
    fn help(&self, ui: &mut Ui) {
        if cfg!(windows) {
            ui.label(soft(self.t.windows_driver));
            ui.hyperlink_to(self.t.driver_link, DRIVER);
        } else if cfg!(target_os = "linux") {
            ui.label(soft(self.t.linux_rules));
        }
    }

    fn preparation(&mut self, ui: &mut Ui) {
        let t = self.t;
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for (name, (part, done, since)) in STEPS.iter().zip(&self.steps) {
                ui.horizontal(|ui| {
                    ui.set_height(27.0);
                    let c = mark(ui, 22.0);
                    let now = since.is_some();
                    if *done {
                        ui.painter().circle_filled(c, 9.0, GREEN);
                        tick(ui, c, 8.5, Color32::WHITE);
                    } else if now && self.making {
                        egui::Spinner::new().color(ORANGE).paint_at(ui, Rect::from_center_size(c, Vec2::splat(18.0)));
                    } else {
                        ui.painter().circle_stroke(c, 8.0, Stroke::new(1.5, if now { RED } else { LINE }));
                    }
                    ui.label(if now { strong(t.step(name)) } else if *done { RichText::new(t.step(name)) } else { soft(t.step(name)) });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let (Some(p), Some(s), true) = (part, since, self.making) && *p > 0.0 {
                            ui.label(strong(format!("{:.0} %", p * 100.0)));
                            let left = s.elapsed().as_secs_f64() * (1.0 - p) / p;
                            if s.elapsed().as_secs() > 15 && *p > 0.02 && left > 60.0 {
                                ui.label(soft(fill(t.left, &[("min", format!("{:.0}", (left / 60.0).ceil()))])).size(13.0));
                            }
                        }
                    });
                });
            }
        });
        if self.making {
            let now = self.steps.iter().find(|s| s.2.is_some()).and_then(|s| s.0);
            ui.push_id("steps", |ui| bar(ui, now.filter(|p| *p > 0.0)));
        }
        self.failure(ui);
    }
    fn failure(&self, ui: &mut Ui) {
        if let Some(e) = &self.why {
            if e.cancelled() { trouble(ui, self.t.stopped, self.t.stopped_more) } else { trouble(ui, self.t.failed, &self.t.stop(e)) }
        }
    }

    fn installation(&mut self, ui: &mut Ui) {
        if let Some((a, b)) = self.writing {
            let part = (b > 0).then(|| a as f64 / b as f64);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong(self.t.s_install));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(strong(part.map_or(String::new(), |p| format!("{:.0} %", p * 100.0)))));
                });
                bar(ui, part.filter(|p| *p < 1.0));
            });
        }
        self.failure(ui);
    }

    fn done(&mut self, ui: &mut Ui) {
        let t = self.t;
        let folder = data().join("phone").to_string_lossy().into_owned();
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 13.0;
            ui.style_mut().interaction.selectable_labels = true;
            point(ui, GREEN, t.d1, t.d1_more);
            point(ui, GREEN, t.d2, &fill(t.d2_more, &[("folder", folder)]));
            point(ui, GREEN, t.d3, t.d3_more);
        });
        match self.temporary {
            Some(n) if n > 0 => if ui.add(button(&fill(t.tidy, &[("size", format!("{:.0}", n as f64 / 1e9))]))).clicked() {
                if Path::new(&self.work).join("done.json").exists() { // (only ever a folder the engine worked in)
                    engine::clean(Path::new(&self.work));
                }
                self.temporary = Some(0);
            },
            Some(_) => drop(ui.label(soft(t.tidied))),
            None => {}
        }
    }

    // ---- moving on

    fn buttons(&mut self, ui: &mut Ui) {
        let t = self.t;
        let (mut ok, mut text) = (true, t.next);
        match self.page {
            Welcome => ok = self.agree && (kit::there() || self.check.is_some()),
            Files => {
                let (free, need) = self.space();
                ok = free >= need && [&self.ios, &self.factory].iter().all(|f| !f.0 || f.1.is_some());
            }
            Phone => ok = self.state().is_some_and(|s| s.unlocked),
            Prepare => (ok, text) = (self.why.is_some(), if self.why.is_some() { t.retry } else { t.next }),
            Install => (ok, text) = (self.writing.is_none(), if self.why.is_some() { t.retry } else { t.install }),
            Done => text = t.quit,
            Language => {}
        }
        let c = ui.ctx().clone();
        ui.horizontal(|ui| {
            if self.making {
                if ui.add(button(t.stop)).clicked() {
                    self.ask = Some(Ask::Stop);
                }
            } else if self.page > Welcome && self.page < Done && self.writing.is_none() && ui.add_enabled(!self.unlocking, button(t.back)).clicked() {
                let before = if self.page == Install { Phone } else { PAGES[self.page as usize - 1] };
                self.go(&c, before);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| if ui.add_enabled(ok, main_button(text)).clicked() {
                match self.page {
                    Prepare => self.prepare(&c),
                    Install => self.ask = Some(Ask::Erase),
                    Done => c.send_viewport_cmd(egui::ViewportCommand::Close),
                    p => self.go(&c, PAGES[p as usize + 1]),
                }
            });
        });
    }

    fn question(&mut self, c: &egui::Context) {
        let Some(ask) = self.ask else { return };
        let t = self.t;
        let (title, more, yes) = match ask {
            Ask::Unlock => (t.unlock_sure, t.unlock_sure_more, t.unlock),
            Ask::Stop | Ask::Leave => (t.stop_sure, t.stop_sure_more, t.stop),
            Ask::Erase => (t.sure, t.sure_more, t.install),
            Ask::Wait => (t.h_installing, t.no_flash_stop, "OK"),
        };
        let mut said = None;
        let m = egui::Modal::new(Id::unique("question")).frame(Frame::popup(&c.global_style()).inner_margin(26).corner_radius(14)).show(c, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(title).font(semi(19.0)));
            ui.label(soft(more));
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(vec2(400.0, 40.0), Layout::right_to_left(Align::Center), |ui| {
                if ui.add(main_button(yes)).clicked() {
                    said = Some(true);
                }
                if ask != Ask::Wait && ui.add(button(t.no)).clicked() {
                    said = Some(false);
                }
            });
        });
        if m.should_close() {
            said = said.or(Some(false));
        }
        let Some(said) = said else { return };
        self.ask = None;
        if !said {
            return;
        }
        match ask {
            Ask::Unlock if !self.busy => {
                (self.busy, self.unlocking, self.why) = (true, true, None);
                self.later(c, |say| say(Said::Unlocked(fastboot::find().and_then(|p| p.ok_or_else(|| Stop::new("e_gone"))?.unlock()))));
            }
            Ask::Unlock => self.ask = Some(ask), // (the phone is being asked something else: in a moment)
            Ask::Stop => CANCEL.store(true, Ordering::Relaxed),
            Ask::Leave => std::process::exit(0), // (what is done is on the disk)
            Ask::Erase => self.install(c),
            Ask::Wait => {}
        }
    }
}

/// A list that opens under its button, with a field to search in it (by code, name, own name, name in the window's other language). Gives what is chosen in it.
fn list<'a>(ui: &mut Ui, t: &Texts, title: &str, all: &[(&'a str, &str, &str, &str)], now: &str, search: &mut String, plain: &dyn Fn(&str) -> String) -> Option<&'a str> {
    let mut out = None;
    let shown = all.iter().find(|l| l.0 == now).map_or(now, |l| l.1);
    let label = ui.label(strong(title));
    let width = ui.available_width();
    let r = egui::ComboBox::from_id_salt(title).width(width).selected_text(shown).height(330.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        let field = ui.add(egui::TextEdit::singleline(search).hint_text(t.search).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
        if !ui.memory(|m| m.focused().is_some_and(|f| f == field.id)) && search.is_empty() {
            field.request_focus();
        }
        let find = plain(search);
        let found: Vec<_> = all.iter().filter(|l| find.is_empty() || [l.0, l.1, l.2, l.3].iter().any(|s| plain(s).contains(&find))).collect();
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        egui::ScrollArea::vertical().max_height(270.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, l) in found.iter().enumerate() {
                let mut b = Button::selectable(l.0 == now, l.1).min_size(vec2(ui.available_width(), 32.0));
                if !l.2.is_empty() {
                    b = b.right_text(RichText::new(l.2).color(SOFT));
                }
                let a = ui.add(b);
                if l.0 == now && find.is_empty() && ui.ctx().data(|d| d.get_temp::<bool>(Id::unique((title, "seen"))).is_none()) {
                    a.scroll_to_me(Some(Align::Center));
                }
                if a.clicked() || enter && i == 0 {
                    out = Some(l.0);
                    ui.close();
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(Id::unique((title, "seen")), true));
    });
    if r.inner.is_none() {
        ui.ctx().data_mut(|d| d.remove::<bool>(Id::unique((title, "seen"))));
    }
    if r.response.clicked() || out.is_some() {
        search.clear();
    }
    r.response.labelled_by(label.id);
    out
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let c = ui.ctx().clone();
        if self.check.is_some() {
            self.picture(&c);
        } else {
            self.hear(&c);
        }
        if c.input(|i| i.viewport().close_requested()) && (self.making || self.writing.is_some()) {
            c.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask = Some(if self.making { Ask::Leave } else { Ask::Wait });
        }
        egui::Panel::left("side").exact_size(236.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(DARK).inner_margin(Margin { left: 26, right: 18, top: 30, bottom: 22 })).show(ui, |ui| self.side(ui));
        egui::Panel::bottom("buttons").resizable(false).show_separator_line(false).frame(Frame::new().fill(PAPER).inner_margin(Margin { left: 38, right: 38, top: 12, bottom: 22 })).show(ui, |ui| self.buttons(ui));
        egui::CentralPanel::default().frame(Frame::new().fill(PAPER).inner_margin(Margin { left: 38, right: 30, top: 30, bottom: 0 })).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(self.page as u32).auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { right: 8, bottom: 8, ..Margin::ZERO }).show(ui, |ui| self.page(ui));
            });
        });
        self.question(&c);
    }
}

// ---- tests of the window: a picture of a page, as this computer draws it

impl Window {
    fn picture(&mut self, c: &egui::Context) {
        let (path, frames) = self.check.as_mut().unwrap();
        *frames += 1;
        if *frames == 12 {
            let path = path.clone();
            c.request_screenshot(move |s| std::process::exit(std::fs::write(&path, png(&s)).is_err() as i32));
        }
        c.request_repaint();
    }
}
fn png(s: &egui::ColorImage) -> Vec<u8> {
    let bytes: Vec<u8> = s.pixels().chunks(s.resolution()[0]).flat_map(|r| std::iter::once(0).chain(r.iter().flat_map(|p| [p.r(), p.g(), p.b()]))).collect();
    let head = [&(s.resolution()[0] as u32).to_be_bytes()[..], &(s.resolution()[1] as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", head), (b"IDAT", crate::codec::deflate(&bytes)), (b"IEND", vec![])] {
        let body = [&kind[..], &data].concat();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&body);
        out.extend(crc32fast::hash(&body).to_be_bytes());
    }
    out
}

/// check: (page, or 7: a question, 8: a failure, 9: the phone being written; language; the picture's file)
pub fn run(check: Option<(usize, &str, PathBuf)>) -> R<()> {
    let check = check.map(|(p, l, f)| (p, Texts::of(l), f));
    let open = |renderer| {
        let check = check.clone();
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
        let viewport = egui::ViewportBuilder::default().with_title("iOS 26 – Pixel 8").with_inner_size([960.0, 680.0]).with_min_inner_size([820.0, 560.0]).with_icon(icon).with_app_id("pixel8-ios-flasher");
        let options = eframe::NativeOptions { viewport, renderer, run_and_return: true, centered: true, ..Default::default() };
        eframe::run_native("pixel8-ios-flasher", options, Box::new(move |c| Ok(Box::new(Window::new(&c.egui_ctx, check)))))
    };
    #[cfg(any(windows, target_os = "macos"))]
    if open(eframe::Renderer::Wgpu).is_ok() {
        return Ok(());
    }
    open(eframe::Renderer::Glow).map_err(other)
}
