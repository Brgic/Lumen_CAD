//! Fenster, Projekt, Dateien und Tastatur.

use crate::canvas::{Cursor, Drag, Shape, Tool, Under};
use crate::icons;
use crate::theme::*;
use eframe::egui::{self, Align, Align2, Color32, Context, CornerRadius, Frame, Key, Layout, Margin, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use eframe::egui_wgpu::RenderState;
use lumen_arch_gpu::{Painter, Picture, compile};
use lumen_cad_core::arch::cadfile::write_safe;
use lumen_cad_core::arch::geom::{P2, p2};
use lumen_cad_core::arch::scene::{Camera, Prim, Scene};
use lumen_cad_core::arch::snap::Index;
use lumen_cad_core::draw::{self, Drawing};
use lumen_cad_core::import::{self, Imported, PdfInfo, Raster};
use lumen_cad_core::model::*;
use lumen_cad_core::spread::{MAX, Spread};
use lumen_cad_core::store::{self, Blobs};
use lumen_cad_core::{demo, dxf, index, material, pdf, symbols};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const LOGO: &[u8] = include_bytes!("../../../assets/logo.png");

pub enum Msg {
    Under { key: String, r: Result<Box<(Scene, Index, lumen_arch_gpu::PlanGpu, Vec<String>)>, String> },
    Imported(Result<Box<Imported>, String>),
    Pdf(Result<Box<PdfAsk>, String>),
    Password { name: String, data: Arc<Vec<u8>>, wrong: bool },
    Written(Result<PathBuf, String>),
}

pub struct PdfAsk {
    pub name: String,
    pub data: Arc<Vec<u8>>,
    pub info: PdfInfo,
    pub password: String,
    pub preview: Option<Raster>,
    pub texture: Option<egui::TextureHandle>,
    pub scale: String,
}

/// Was nach der Frage nach ungespeicherter Arbeit geschieht.
#[derive(Clone)]
pub enum Next {
    New,
    Open(Option<PathBuf>),
    Demo,
    Home,
    Quit,
}

pub enum Dialog {
    Pdf(Box<PdfAsk>),
    Password { name: String, data: Arc<Vec<u8>>, wrong: bool, text: String, fresh: bool },
    Calibrate { at: P2, raw: f64, text: String, bad: bool, fresh: bool },
    Project(Meta),
    Sheet(Box<Sheet>),
    DeleteSheet,
    Unsaved(Next),
    Keys,
    About,
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Props,
    Material,
    Layers,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub recent: Vec<PathBuf>,
    pub favorites: Vec<String>,
    pub dark: bool,
    pub planner: String,
    pub drawn: String,
    /// Norm für neue Projekte.
    pub norm: Norm,
    /// Zuletzt gewählte Schriftgrössen, für neue Projekte.
    pub texts: Texts,
}

fn data_dir() -> PathBuf {
    // LUMEN_CAD_DATEN: anderer Ordner, z. B. auf einem USB-Stick
    if let Some(d) = std::env::var_os("LUMEN_CAD_DATEN") {
        return d.into();
    }
    if let Some(d) = std::env::var_os("APPDATA") {
        return PathBuf::from(d).join("Lumen CAD");
    }
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".config/lumen-cad")
}

pub struct App {
    pub painter: Arc<Painter>,
    pub render: RenderState,
    pub ctx: Context,
    logo: egui::TextureHandle,
    dir: PathBuf,
    pub config: Config,
    /// Startseite statt Zeichnung.
    pub home: bool,

    pub project: Project,
    pub blobs: Blobs,
    pub at: usize,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    undo: Vec<Project>,
    redo: Vec<Project>,
    last: (String, Instant),
    /// Zählt Änderungen, damit die Sicherung nur Neues schreibt.
    rev: u64,
    saved: (u64, Instant),
    rescue: bool,

    pub cam: Camera,
    pub area: Rect,
    pub fitted: bool,
    pub wheel: f64,
    pub pointer: Option<P2>,
    pub cursor: Option<Cursor>,
    pub drag: Option<Drag>,
    pub sel: BTreeSet<u64>,
    pub clip: Vec<Item>,

    pub tool: Tool,
    pub pts: Vec<P2>,
    pub links: Vec<Option<u64>>,
    pub typed: String,
    pub proto: Symbol,
    /// Bezeichnungen beim Setzen und Kopieren weiterzählen.
    pub counting: bool,
    /// Zuletzt geschriebene Bezeichnung je Symbol.
    names: std::collections::HashMap<String, String>,
    /// Apparateliste statt Material zeigen.
    pub index: bool,
    pub proto_trade: Trade,
    pub seat_rot: f64,
    pub mirror: bool,
    pub wire: Wire,
    pub wire_trade: Trade,
    /// Wandstärke, Türe und Fenster in mm.
    pub thick: f64,
    pub door: f64,
    pub window: f64,

    pub spread: Spread,
    pub shape: Shape,
    /// Verteilte Symbole gleich mit Leitungen verbinden.
    pub chain: bool,

    pub snap: bool,
    pub ortho: bool,
    pub dark: bool,
    pub client: bool,
    pub side: Option<Side>,
    pub focus_text: bool,
    pub search: String,
    pub group: String,
    pub reserve: f64,
    pub filter: String,

    pub drawing: Option<Drawing>,
    pub frame: Vec<Prim>,
    pub under: Option<Under>,
    under_key: String,

    pub dialog: Option<Dialog>,
    toast: Option<(String, Instant)>,
    busy: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    title: String,
    quit: bool,
}

pub fn texture(ctx: &Context, name: &str, w: u32, h: u32, rgba: &[u8]) -> egui::TextureHandle {
    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba);
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)))
}

pub fn logo() -> Option<(u32, u32, Vec<u8>)> {
    let mut r = png::Decoder::new(std::io::Cursor::new(LOGO)).read_info().ok()?;
    let mut rgba = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut rgba).ok()?;
    Some((i.width, i.height, rgba))
}

fn today() -> String {
    // Tage seit 1970 → Datum (Verfahren von Howard Hinnant)
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:02}.{:02}.{}", doy - (153 * mp + 2) / 5 + 1, m, yoe + era * 400 + (m <= 2) as i64)
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Dateiname ohne Zeichen, die Windows nicht mag.
fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '-' } else { c }).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "Plan".into() } else { t }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, files: Vec<PathBuf>) -> App {
        setup(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| {
            o.input_options.max_click_dist = 6.0;
            o.input_options.max_click_duration = 3.0;
        });
        let render = cc.wgpu_render_state.clone().expect("Grafikschnittstelle");
        let painter = Arc::new(Painter::new(&render.adapter, &render.device, &render.queue));
        let (tx, rx) = channel();
        let (w, h, rgba) = logo().expect("Logo");
        let dir = data_dir();
        let config: Config = std::fs::read(dir.join("einstellungen.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        let rescue = dir.join("sicherung.lumencad").exists();
        let mut a = App {
            painter,
            render,
            ctx: cc.egui_ctx.clone(),
            logo: texture(&cc.egui_ctx, "logo", w, h, &rgba),
            dir,
            home: true,
            project: Project::default(),
            blobs: Blobs::new(),
            at: 0,
            path: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last: (String::new(), Instant::now()),
            rev: 0,
            saved: (0, Instant::now()),
            rescue,
            cam: Camera::default(),
            area: Rect::ZERO,
            fitted: false,
            wheel: 0.0,
            pointer: None,
            cursor: None,
            drag: None,
            sel: BTreeSet::new(),
            clip: Vec::new(),
            tool: Tool::Select,
            pts: Vec::new(),
            links: Vec::new(),
            typed: String::new(),
            proto: Symbol::new("t13", p2(0.0, 0.0), "13", ""),
            counting: true,
            names: Default::default(),
            index: false,
            proto_trade: Trade::Light,
            seat_rot: 0.0,
            mirror: false,
            wire: Wire { pts: Vec::new(), run: Run::Ceiling, cable: "TT 3x1.5".into(), cores: 3, circuit: String::new(), bulge: 0.0, show: false, text: None, from: None, to: None },
            wire_trade: Trade::Light,
            thick: 150.0,
            door: 900.0,
            window: 1200.0,
            spread: Spread::default(),
            shape: Shape::Room,
            chain: false,
            snap: true,
            ortho: false,
            dark: config.dark,
            client: false,
            side: Some(Side::Props),
            focus_text: false,
            search: String::new(),
            group: String::new(),
            reserve: 10.0,
            filter: String::new(),
            drawing: None,
            frame: Vec::new(),
            under: None,
            under_key: String::new(),
            dialog: None,
            toast: None,
            busy: None,
            tx,
            rx,
            title: String::new(),
            quit: false,
            config,
        };
        for f in files {
            a.open(&f);
        }
        a
    }

    pub fn sheet(&self) -> &Sheet {
        &self.project.sheets[self.at]
    }

    pub fn toast(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }

    // ------------------------------------------------------------ Ändern und zurücknehmen

    fn remember(&mut self) {
        self.undo.push(self.project.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.rev += 1;
        self.at = self.at.min(self.project.sheets.len() - 1);
        self.drawing = None;
    }

    /// Ändert das Projekt mit Rücknahme. Gleiche `tag` kurz nacheinander (Tippen, Regler) gelten als ein Schritt.
    pub fn edit<R>(&mut self, tag: &str, f: impl FnOnce(&mut Project, usize) -> R) -> R {
        if tag.is_empty() || self.last.0 != tag || self.last.1.elapsed() > Duration::from_secs(2) {
            self.remember();
        }
        self.last = (tag.to_string(), Instant::now());
        let r = f(&mut self.project, self.at);
        self.after();
        r
    }

    /// Schritt einer laufenden Mausbewegung; nur der erste wird für die Rücknahme gemerkt.
    pub fn edit_step(&mut self, first: bool, f: impl FnOnce(&mut Project, usize)) {
        if first {
            self.remember();
        }
        self.last.0.clear();
        f(&mut self.project, self.at);
        self.after();
    }

    fn after(&mut self) {
        self.touch();
        let at = self.at;
        self.project.sheets[at].relink();
    }

    fn back(&mut self, redo: bool) {
        if !self.pts.is_empty() && !redo {
            self.pts.pop();
            self.links.pop();
            return;
        }
        let from = if redo { self.redo.pop() } else { self.undo.pop() };
        let Some(p) = from else { return };
        let norm = self.project.norm;
        let old = std::mem::replace(&mut self.project, p);
        if redo { self.undo.push(old) } else { self.redo.push(old) }
        self.last.0.clear();
        self.touch();
        self.prune();
        if self.project.norm != norm {
            self.adapt();
        }
    }

    fn prune(&mut self) {
        let s = &self.project.sheets[self.at];
        self.sel.retain(|id| s.items.iter().any(|i| i.id == *id));
    }

    pub fn delete(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        let sel = std::mem::take(&mut self.sel);
        self.edit("", |p, n| p.sheets[n].items.retain(|i| !sel.contains(&i.id)));
    }

    fn copy(&mut self) {
        let l: Vec<Item> = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).cloned().collect();
        if !l.is_empty() {
            // Damit das System ein Einfügen meldet, braucht es Text in der Zwischenablage
            self.ctx.copy_text(format!("Lumen CAD: {} Objekte", l.len()));
            self.clip = l;
        }
    }

    /// Fügt Kopien ein: unter dem Zeiger oder leicht versetzt.
    pub fn paste(&mut self, items: Vec<Item>, at: Option<P2>) {
        if items.is_empty() {
            return;
        }
        let k = self.sheet().scale;
        let first = items.iter().find_map(|i| i.points().first().copied()).unwrap_or_default();
        let mut d = at.map_or(p2(8.0 * k, -8.0 * k), |a| a - first);
        if self.sheet().kind == SheetKind::Schema {
            d = p2((d.x / 5.0).round() * 5.0, (d.y / 5.0).round() * 5.0);
        }
        let counting = self.counting;
        let ids = self.edit("", |p, n| {
            let kind = p.sheets[n].kind;
            let mut used = index::used(p, kind, &Default::default());
            let new: std::collections::HashMap<u64, u64> = items.iter().map(|i| (i.id, p.id())).collect();
            for mut i in items {
                i.id = new[&i.id];
                i.points_mut().into_iter().for_each(|q| *q = *q + d);
                if let Data::Wire(w) = &mut i.data {
                    // Verbindungen nur zwischen mitkopierten Symbolen behalten
                    w.from = w.from.and_then(|f| new.get(&f).copied());
                    w.to = w.to.and_then(|f| new.get(&f).copied());
                }
                if let (true, Data::Symbol(y)) = (counting, &mut i.data) {
                    let t = index::free(y.tag(kind), &used);
                    used.insert(t.clone());
                    *y.tag_mut(kind) = t;
                }
                p.sheets[n].items.push(i);
            }
            new.into_values().collect()
        });
        self.use_tool(Tool::Select);
        self.sel = ids;
    }

    fn rotate(&mut self) {
        if self.tool != Tool::Select {
            self.proto.rot = norm(self.proto.rot + 90.0);
            return;
        }
        let sel = self.sel.clone();
        let pts: Vec<P2> = self.sheet().items.iter().filter(|i| sel.contains(&i.id)).flat_map(Item::points).collect();
        if pts.is_empty() {
            return;
        }
        let mut c = if sel.len() == 1 { pts[0] } else { lumen_cad_core::arch::geom::Box2::of(&pts).center() };
        if self.sheet().kind == SheetKind::Schema {
            c = p2((c.x / 5.0).round() * 5.0, (c.y / 5.0).round() * 5.0);
        }
        self.edit("", |p, n| p.sheets[n].items.iter_mut().filter(|i| sel.contains(&i.id)).for_each(|i| i.rotate(c, 90.0)));
    }

    fn flip(&mut self) {
        match self.tool {
            Tool::Symbol | Tool::Array => self.proto.mirror = !self.proto.mirror,
            Tool::Select if !self.sel.is_empty() => {
                let sel = self.sel.clone();
                self.edit("", |p, n| {
                    for i in p.sheets[n].items.iter_mut().filter(|i| sel.contains(&i.id)) {
                        match &mut i.data {
                            Data::Symbol(s) => s.mirror = !s.mirror,
                            Data::Opening { mirror, .. } => *mirror = !*mirror,
                            Data::Wire(w) => w.bulge = -w.bulge,
                            _ => {}
                        }
                    }
                });
            }
            _ => self.mirror = !self.mirror,
        }
    }

    pub fn use_tool(&mut self, t: Tool) {
        self.tool = t;
        self.pts.clear();
        self.links.clear();
        self.typed.clear();
        self.drag = None;
        if t != Tool::Select {
            self.sel.clear();
        }
    }

    pub fn trade_color(&self, t: Trade) -> Color32 {
        let c = self.project.color(t, true);
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    }

    /// Vorgaben der Werkzeuge an die Norm des Projekts anpassen.
    pub fn adapt(&mut self) {
        let hr = self.project.norm == Norm::Croatian;
        let key = if hr { "h.suko" } else { "t13" };
        if let Some(d) = symbols::get(key) {
            self.proto = Symbol { height: d.height, ..Symbol::new(key, p2(0.0, 0.0), d.label, "") };
            self.proto_trade = d.trade;
        }
        (self.wire.cable, self.wire.cores) = (if hr { "PGP 3x1.5" } else { "TT 3x1.5" }.into(), 3);
        self.group.clear();
        self.use_tool(Tool::Select);
    }

    /// Land umstellen: Symbole, Farben und Sprache des Ausdrucks.
    pub fn use_norm(&mut self, n: Norm) {
        if self.project.norm == n {
            return;
        }
        let count = self.edit("", |p, _| p.set_norm(n));
        self.sel.clear();
        self.adapt();
        self.config.norm = n;
        self.keep_config();
        let land = if n == Norm::Croatian { "Kroatien" } else { "Schweiz" };
        self.toast(if count > 0 { format!("{land}: {count} Symbole getauscht. Strg+Z macht es rückgängig.") } else { format!("Symbole und Farben für {land}") });
    }

    /// Bezeichnungen für die nächsten `n` Symbole.
    pub fn next_names(&self, n: usize) -> Vec<String> {
        let kind = self.sheet().kind;
        let start = self.proto.tag(kind);
        if start.is_empty() || !self.counting {
            return vec![start.into(); n];
        }
        let mut used = index::used(&self.project, kind, &Default::default());
        (0..n)
            .map(|_| {
                let t = index::free(start, &used);
                used.insert(t.clone());
                t
            })
            .collect()
    }

    pub fn pick(&mut self, key: &str) {
        let Some(d) = symbols::get(key) else { return };
        let kind = self.sheet().kind;
        self.names.insert(self.proto.key.clone(), self.proto.tag(kind).into());
        let name = self.names.get(key).cloned().unwrap_or_default();
        self.proto = Symbol { height: d.height, name_at: self.proto.name_at, ..Symbol::new(key, p2(0.0, 0.0), d.label_in(self.project.norm), "") };
        *self.proto.tag_mut(kind) = name;
        self.proto_trade = d.trade;
        // Beim Verteilen nur das Symbol wechseln
        let keep = self.tool == Tool::Array && !d.schema;
        self.use_tool(if keep { Tool::Array } else { Tool::Symbol });
        self.side = Some(Side::Props);
    }

    pub fn go(&mut self, n: usize) {
        self.at = n.min(self.project.sheets.len() - 1);
        self.sel.clear();
        self.fitted = false;
        self.drawing = None;
        self.group.clear();
        self.use_tool(Tool::Select);
    }

    // ------------------------------------------------------------ Bild vorbereiten

    pub fn refresh(&mut self) {
        if self.drawing.is_none() {
            self.drawing = Some(draw::draw_sheet(&self.project, self.at, self.look()));
            self.frame = draw::draw_frame(&self.project, self.at, self.look());
        }
        let u = self.sheet().underlay.clone().filter(|u| u.visible);
        let key = u.as_ref().map_or(String::new(), |u| format!("{} {} {} {} {:?} {}", u.file, u.picture, u.layout, u.gray, u.hidden, self.dark));
        if key == self.under_key {
            return;
        }
        self.under_key.clone_from(&key);
        let Some(u) = u else {
            self.drop_under();
            return;
        };
        let (blobs, painter, dark) = (self.blobs.clone(), self.painter.clone(), self.dark);
        self.busy = Some("Lese Grundriss …".into());
        let k = key.clone();
        self.work(
            move || {
                let mut l = import::load(&u, &blobs)?;
                if dark && u.gray {
                    for p in &mut l.scene.prims {
                        p.color = match p.color {
                            0xFEEDEFF0 => 0xFE1B2326,
                            0xFECBD0D2 => 0xFE39454A,
                            import::GRAY => 0xFE6E7B80,
                            c => c,
                        };
                    }
                }
                let index = Index::new(&l.scene);
                let pic = l.picture.map(|r| Picture { w: r.w, h: r.h, rgba: r.rgba });
                let gpu = painter.upload(&l.scene, compile(&l.scene), pic.as_ref());
                painter.set_layers(&gpu, &l.scene);
                Ok(Box::new((l.scene, index, gpu, l.layouts)))
            },
            move |r| Msg::Under { key: k, r },
        );
    }

    fn drop_under(&mut self) {
        if let Some((_, id)) = self.under.take().and_then(|u| u.target) {
            self.render.renderer.write().free_texture(&id);
        }
    }

    /// Eigener Faden mit grossem Stapel; ein Absturz darin wird zur Fehlermeldung.
    fn work<T: 'static>(&self, job: impl FnOnce() -> Result<T, String> + Send + 'static, wrap: impl FnOnce(Result<T, String>) -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let run = move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            let r = r.unwrap_or_else(|_| Err("Die Datei ist beschädigt oder enthält etwas, das noch nicht unterstützt wird.".into()));
            let _ = tx.send(wrap(r));
            ctx.request_repaint();
        };
        let _ = std::thread::Builder::new().stack_size(64 << 20).spawn(run);
    }

    fn receive(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.busy = None;
            match m {
                Msg::Under { key, r } => {
                    if key != self.under_key {
                        continue;
                    }
                    self.drop_under();
                    match r {
                        Ok(b) => {
                            let (scene, index, gpu, layouts) = *b;
                            self.under = Some(Under { scene, index, layouts, gpu, target: None, drawn: None });
                        }
                        Err(e) => self.dialog = Some(Dialog::Error(e)),
                    }
                }
                Msg::Imported(Ok(i)) => {
                    let guessed = i.guessed;
                    if self.home {
                        self.fresh();
                    }
                    if self.sheet().kind == SheetKind::Schema {
                        self.edit("", |p, n| p.sheets.insert(n + 1, Sheet::new("Grundriss", SheetKind::Plan)));
                        self.go(self.at + 1);
                    }
                    let blobs = self.edit("", |p, n| import::place(&mut p.sheets[n], *i));
                    self.blobs.extend(blobs);
                    self.fitted = false;
                    self.side = Some(Side::Layers);
                    if guessed {
                        self.toast("Der Massstab ist geschätzt. Bitte rechts „An bekannter Strecke messen“ wählen.");
                    } else {
                        self.toast("Grundriss hinterlegt. Links ein Symbol wählen und auf die Wand klicken.");
                    }
                }
                Msg::Pdf(Ok(mut a)) => {
                    if let Some(p) = a.preview.take() {
                        a.texture = Some(texture(&self.ctx, "pdf", p.w, p.h, &p.rgba));
                    }
                    self.dialog = Some(Dialog::Pdf(a));
                }
                Msg::Password { name, data, wrong } => self.dialog = Some(Dialog::Password { name, data, wrong, text: String::new(), fresh: true }),
                Msg::Written(Ok(p)) => self.toast(format!("Gespeichert: {}", file_name(&p))),
                Msg::Imported(Err(e)) | Msg::Pdf(Err(e)) | Msg::Written(Err(e)) => self.dialog = Some(Dialog::Error(e)),
            }
        }
    }

    // ------------------------------------------------------------ Dateien

    fn start(&mut self, p: Project, blobs: Blobs, path: Option<PathBuf>) {
        self.project = p;
        self.blobs = blobs;
        self.path = path;
        self.undo.clear();
        self.redo.clear();
        self.home = false;
        self.names.clear();
        self.adapt();
        self.go(0);
        self.dirty = false;
        self.rev += 1;
        self.saved.0 = self.rev;
    }

    fn fresh(&mut self) {
        let mut p = Project::default();
        p.set_norm(self.config.norm);
        p.texts = self.config.texts;
        p.meta.date = today();
        p.meta.planner.clone_from(&self.config.planner);
        p.meta.drawn.clone_from(&self.config.drawn);
        self.start(p, Blobs::new(), None);
    }

    /// Fragt bei ungespeicherter Arbeit nach, sonst gleich weiter.
    pub fn ask(&mut self, n: Next) {
        if self.dirty { self.dialog = Some(Dialog::Unsaved(n)) } else { self.follow(n) }
    }

    pub fn follow(&mut self, n: Next) {
        self.dirty = false;
        match n {
            Next::New => self.fresh(),
            Next::Demo => {
                let (p, b) = demo::project_for(self.config.norm);
                self.start(p, b, None);
            }
            Next::Home => {
                self.home = true;
                self.drop_rescue();
            }
            Next::Open(Some(p)) => self.open_project(&p),
            Next::Open(None) => {
                let f = rfd::FileDialog::new()
                    .set_title("Öffnen")
                    .add_filter("Projekte und Pläne", &["lumencad", "dwg", "dxf", "pdf", "png", "jpg", "jpeg"])
                    .add_filter("Alle Dateien", &["*"])
                    .pick_file();
                if let Some(f) = f {
                    self.open(&f);
                }
            }
            Next::Quit => {
                self.quit = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn drop_rescue(&mut self) {
        self.rescue = false;
        let _ = std::fs::remove_file(self.dir.join("sicherung.lumencad"));
    }

    pub fn open(&mut self, f: &Path) {
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("lumencad")) {
            return self.ask(Next::Open(Some(f.into())));
        }
        self.import(f);
    }

    fn open_project(&mut self, f: &Path) {
        let r = std::fs::read(f).map_err(|e| format!("„{}“ lässt sich nicht lesen: {e}", f.display())).and_then(|d| store::load(&d));
        match r {
            Ok((p, b)) => {
                self.start(p, b, Some(f.into()));
                self.recent(f);
            }
            Err(e) => {
                self.config.recent.retain(|r| r != f);
                self.dialog = Some(Dialog::Error(e));
            }
        }
    }

    fn recent(&mut self, f: &Path) {
        let f = std::path::absolute(f).unwrap_or_else(|_| f.into());
        self.config.recent.retain(|r| *r != f);
        self.config.recent.insert(0, f);
        self.config.recent.truncate(12);
        self.keep_config();
    }

    pub fn keep_config(&mut self) {
        self.config.dark = self.dark;
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(d) = serde_json::to_vec_pretty(&self.config) {
            let _ = write_safe(&self.dir.join("einstellungen.json"), &d);
        }
    }

    pub fn pick_import(&mut self) {
        let f = rfd::FileDialog::new()
            .set_title("Grundriss hinterlegen")
            .add_filter("Pläne und Bilder", &["dwg", "dxf", "pdf", "png", "jpg", "jpeg"])
            .add_filter("Alle Dateien", &["*"])
            .pick_file();
        if let Some(f) = f {
            self.import(&f);
        }
    }

    fn import(&mut self, f: &Path) {
        let (name, f) = (file_name(f), f.to_path_buf());
        self.busy = Some(format!("Lese {name} …"));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.work(
            move || {
                let data = std::fs::read(&f).map_err(|e| format!("„{}“ lässt sich nicht lesen: {e}", f.display()))?;
                if import::is_pdf(&data) {
                    let _ = tx.send(inspect(name, Arc::new(data), 1, String::new()));
                    ctx.request_repaint();
                    return Ok(None);
                }
                import::file(&name, data).map(Some)
            },
            |r| match r {
                Ok(Some(i)) => Msg::Imported(Ok(Box::new(i))),
                // Das PDF hat seine Nachricht schon geschickt
                Ok(None) => Msg::Under { key: "-".into(), r: Err(String::new()) },
                Err(e) => Msg::Imported(Err(e)),
            },
        );
    }

    pub fn inspect_pdf(&mut self, name: String, data: Arc<Vec<u8>>, page: usize, password: String) {
        self.busy = Some(format!("Lese Seite {page} …"));
        self.work(move || Ok(inspect(name, data, page, password)), |r| r.unwrap_or_else(|e| Msg::Pdf(Err(e))));
    }

    pub fn convert_pdf(&mut self, a: PdfAsk, scale: f64) {
        self.busy = Some("Wandle PDF um …".into());
        self.work(move || import::pdf_page(&a.name, &a.data, &a.info, scale, &a.password), |r| Msg::Imported(r.map(Box::new)));
    }

    fn target(&self, title: &str, kind: &str, ext: &str, name: &str) -> Option<PathBuf> {
        let name = format!("{}.{ext}", clean(name));
        // Für die automatische Prüfung ohne Dateifenster
        if let Some(d) = std::env::var_os("LUMEN_CAD_SPEICHERN") {
            return Some(PathBuf::from(d).join(name));
        }
        let mut d = rfd::FileDialog::new().set_title(title).add_filter(kind, &[ext]).set_file_name(&name);
        if let Some(p) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(p);
        }
        let mut p = d.save_file()?;
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
            let mut s = p.into_os_string();
            s.push(format!(".{ext}"));
            p = s.into();
        }
        Some(p)
    }

    /// Speichert das Projekt; false, wenn abgebrochen oder fehlgeschlagen.
    pub fn save(&mut self, other: bool) -> bool {
        let to = match &self.path {
            Some(p) if !other => p.clone(),
            _ => match self.target("Projekt speichern", "Lumen-CAD-Projekt", "lumencad", &self.project.meta.title) {
                Some(p) => p,
                None => return false,
            },
        };
        let r = store::save(&self.project, &self.blobs).and_then(|d| write_safe(&to, &d).map_err(|e| format!("„{}“ lässt sich nicht schreiben: {e}", to.display())));
        if let Err(e) = r {
            self.dialog = Some(Dialog::Error(e));
            return false;
        }
        self.toast(format!("Gespeichert: {}", file_name(&to)));
        self.recent(&to);
        self.path = Some(to);
        self.dirty = false;
        self.saved.0 = self.rev;
        self.drop_rescue();
        true
    }

    pub fn export_pdf(&mut self, all: bool) {
        let name = if all { self.project.meta.title.clone() } else { format!("{} – {}", self.project.meta.title, self.sheet().name) };
        let Some(to) = self.target("Als PDF speichern", "PDF", "pdf", &name) else { return };
        let (p, b, client, at) = (self.project.clone(), self.blobs.clone(), self.client, self.at);
        self.busy = Some("Schreibe PDF …".into());
        self.work(
            move || {
                let l: Vec<usize> = if all { (0..p.sheets.len()).collect() } else { vec![at] };
                put(&to, &pdf::export(&p, &b, &l, client)?)
            },
            Msg::Written,
        );
    }

    pub fn export_dxf(&mut self) {
        let name = format!("{} – {}", self.project.meta.title, self.sheet().name);
        let Some(to) = self.target("Als DXF speichern", "DXF-Zeichnung", "dxf", &name) else { return };
        let (p, b, at) = (self.project.clone(), self.blobs.clone(), self.at);
        self.busy = Some("Schreibe DXF …".into());
        self.work(move || put(&to, &dxf::export(&p, &b, at)?), Msg::Written);
    }

    pub fn export_index(&mut self, all: bool) {
        let name = format!("{} – Apparate", self.project.meta.title);
        let Some(to) = self.target("Apparateliste speichern", "Tabelle (CSV)", "csv", &name) else { return };
        let rows = index::list(&self.project, (!all).then_some(self.at));
        let norm = self.project.norm;
        self.work(move || put(&to, index::csv(&rows, norm).as_bytes()), Msg::Written);
    }

    pub fn export_csv(&mut self, all: bool) {
        let name = format!("{} – Material", self.project.meta.title);
        let Some(to) = self.target("Materialliste speichern", "Tabelle (CSV)", "csv", &name) else { return };
        let rows = material::list(&self.project, (!all).then_some(self.at), self.reserve);
        let norm = self.project.norm;
        self.work(move || put(&to, material::csv(&rows, norm).as_bytes()), Msg::Written);
    }

    /// Schreibt laufend eine Sicherung, falls Programm oder Computer abstürzen.
    fn autosave(&mut self) {
        if !self.dirty || self.saved.0 == self.rev {
            return;
        }
        let since = self.saved.1.elapsed();
        if since < Duration::from_secs(20) {
            self.ctx.request_repaint_after(Duration::from_secs(20) - since);
            return;
        }
        self.saved = (self.rev, Instant::now());
        let (p, b, dir) = (self.project.clone(), self.blobs.clone(), self.dir.clone());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(d) = store::save(&p, &b) {
                let _ = write_safe(&dir.join("sicherung.lumencad"), &d);
            }
        });
    }

    fn restore(&mut self) {
        let f = self.dir.join("sicherung.lumencad");
        match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|d| store::load(&d)) {
            Ok((p, b)) => {
                self.start(p, b, None);
                self.dirty = true;
                self.rescue = false;
                self.toast("Wiederhergestellt. Bitte gleich speichern.");
            }
            Err(e) => self.dialog = Some(Dialog::Error(e)),
        }
    }

    // ------------------------------------------------------------ Tastatur

    fn keys(&mut self) {
        let ctx = self.ctx.clone();
        if self.dialog.is_some() || ctx.text_edit_focused() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        let mods = ctx.input(|i| i.modifiers);
        if !self.home {
            // Im Plan gehören die Tasten den Werkzeugen, nicht einem zufällig markierten Knopf
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
        for e in events {
            match e {
                egui::Event::Copy if !self.home => self.copy(),
                egui::Event::Cut if !self.home => {
                    self.copy();
                    self.delete();
                }
                egui::Event::Paste(_) if !self.home => self.paste(self.clip.clone(), self.pointer),
                // Länge tippen, während gezeichnet wird
                egui::Event::Text(t) if !self.pts.is_empty() && !mods.ctrl => {
                    let ok = |c: char| c.is_ascii_digit() || ".,".contains(c) || (self.tool == Tool::Room && "xX* ".contains(c));
                    if t.chars().all(ok) && matches!(self.tool, Tool::Wall | Tool::Room | Tool::Line | Tool::Wire) {
                        self.typed.push_str(&t);
                    }
                }
                egui::Event::Key { key, pressed: true, repeat: false, modifiers: m, .. } if !m.alt => self.key(key, m.ctrl, m.shift),
                _ => {}
            }
        }
    }

    fn key(&mut self, k: Key, ctrl: bool, shift: bool) {
        match (k, ctrl) {
            (Key::O, true) => return self.ask(Next::Open(None)),
            (Key::N, true) => return self.ask(Next::New),
            (Key::F1, _) => return self.dialog = Some(Dialog::Keys),
            _ => {}
        }
        if self.home {
            return;
        }
        // Zahlen und „x“ gehören beim Zeichnen zur Längeneingabe
        if !self.pts.is_empty() && !ctrl {
            match k {
                Key::Backspace if !self.typed.is_empty() => {
                    self.typed.pop();
                    return;
                }
                Key::Enter => return self.enter(),
                Key::X if self.tool == Tool::Room => return,
                _ => {}
            }
        }
        match (k, ctrl) {
            (Key::S, true) => {
                self.save(shift);
            }
            (Key::P, true) => self.export_pdf(false),
            (Key::Z, true) => self.back(shift),
            (Key::Y, true) => self.back(true),
            (Key::A, true) => {
                self.use_tool(Tool::Select);
                let ids = self.sheet().items.iter().map(|i| i.id).collect();
                self.sel = ids;
            }
            (Key::D, true) => {
                let l = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).cloned().collect();
                self.paste(l, None);
            }
            (Key::PageDown, true) if self.at + 1 < self.project.sheets.len() => self.go(self.at + 1),
            (Key::PageUp, true) if self.at > 0 => self.go(self.at - 1),
            (_, true) => {}
            (Key::Escape, _) => {
                if !self.pts.is_empty() {
                    self.pts.clear();
                    self.links.clear();
                    self.typed.clear();
                } else if self.tool != Tool::Select {
                    self.use_tool(Tool::Select);
                } else {
                    self.sel.clear();
                }
            }
            (Key::Delete | Key::Backspace, _) => {
                if self.pts.is_empty() {
                    self.delete();
                } else {
                    self.back(false);
                }
            }
            (Key::R, _) => self.rotate(),
            (Key::S, _) => self.flip(),
            (Key::V, _) => self.use_tool(Tool::Select),
            (Key::L, _) => self.use_tool(Tool::Wire),
            (Key::W, _) => self.use_tool(Tool::Wall),
            (Key::E, _) if self.sheet().kind == SheetKind::Plan => self.start_array(),
            (Key::Q, _) => self.use_tool(Tool::Room),
            (Key::T, _) => self.use_tool(Tool::Text),
            (Key::M, _) => self.use_tool(Tool::Dim),
            (Key::F3, _) => self.snap = !self.snap,
            (Key::F8, _) => self.ortho = !self.ortho,
            (Key::Home, _) => self.fitted = false,
            (Key::ArrowLeft, _) if self.tool == Tool::Array => self.spread.cols = self.spread.cols.saturating_sub(1).max(1),
            (Key::ArrowRight, _) if self.tool == Tool::Array => self.spread.cols = (self.spread.cols + 1).min(MAX),
            (Key::ArrowDown, _) if self.tool == Tool::Array => self.spread.rows = self.spread.rows.saturating_sub(1).max(1),
            (Key::ArrowUp, _) if self.tool == Tool::Array => self.spread.rows = (self.spread.rows + 1).min(MAX),
            (Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown, _) if !self.sel.is_empty() => {
                let schema = self.sheet().kind == SheetKind::Schema;
                let step = if schema { 2.5 } else if shift { 100.0 } else { 10.0 };
                let d = match k {
                    Key::ArrowLeft => p2(-step, 0.0),
                    Key::ArrowRight => p2(step, 0.0),
                    Key::ArrowUp => p2(0.0, step),
                    _ => p2(0.0, -step),
                };
                let sel = self.sel.clone();
                self.edit("pfeil", |p, n| {
                    for i in p.sheets[n].items.iter_mut().filter(|i| sel.contains(&i.id)) {
                        i.points_mut().into_iter().for_each(|q| *q = *q + d);
                    }
                });
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ Leisten

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let l = ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(30.0)).sense(Sense::click())).on_hover_text("Startseite");
            if l.clicked() && !self.home {
                self.ask(Next::Home);
            }
            ui.add_space(6.0);
            if self.home {
                ui.label(RichText::new("Lumen CAD").font(wide(16.0)).color(TEXT));
                return;
            }
            let mark = if self.dirty { " •" } else { "" };
            let t = ui
                .add(egui::Button::new(RichText::new(format!("{}{mark}", self.project.meta.title)).font(medium(14.5)).color(TEXT)).fill(CARD).min_size(vec2(150.0, 34.0)))
                .on_hover_text("Projektdaten für den Plankopf");
            if t.clicked() {
                self.dialog = Some(Dialog::Project(self.project.meta.clone()));
            }
            ui.add_space(4.0);
            if icon_button(ui, icons::NEW, "Neues Projekt (Strg+N)", false).clicked() {
                self.ask(Next::New);
            }
            if icon_button(ui, icons::OPEN, "Öffnen (Strg+O)", false).clicked() {
                self.ask(Next::Open(None));
            }
            if icon_button(ui, icons::SAVE, "Speichern (Strg+S)", false).clicked() {
                self.save(false);
            }
            ui.add_space(8.0);
            if icon_button(ui, icons::UNDO, "Rückgängig (Strg+Z)", false).clicked() {
                self.back(false);
            }
            if icon_button(ui, icons::REDO, "Wiederholen (Strg+Y)", false).clicked() {
                self.back(true);
            }
            ui.add_space(8.0);
            if chip(ui, icons::SHEET, "Grundriss").on_hover_text("DWG, DXF, PDF oder Bild hinterlegen").clicked() {
                self.pick_import();
            }
            let ex = chip(ui, icons::EXPORT, "Ausgeben");
            egui::Popup::menu(&ex).show(|ui| {
                ui.set_min_width(240.0);
                let n = self.project.sheets.len();
                if ui.button("PDF dieses Blatts\u{2003}Strg+P").clicked() {
                    self.export_pdf(false);
                }
                if n > 1 && ui.button(format!("PDF aller {n} Blätter")).clicked() {
                    self.export_pdf(true);
                }
                if ui.button("DXF dieses Blatts").clicked() {
                    self.export_dxf();
                }
                if ui.button("Materialliste als Tabelle (CSV)").clicked() {
                    self.export_csv(true);
                }
                if ui.button("Apparateliste als Tabelle (CSV)").clicked() {
                    self.export_index(true);
                }
                ui.separator();
                if ui.button("Projekt speichern unter …").clicked() {
                    self.save(true);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = icon_button(ui, icons::MORE, "Mehr", false);
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(200.0);
                    if ui.button("Bedienung\u{2003}F1").clicked() {
                        self.dialog = Some(Dialog::Keys);
                    }
                    if ui.button("Über Lumen CAD").clicked() {
                        self.dialog = Some(Dialog::About);
                    }
                });
                for (s, i, t) in [(Side::Layers, icons::LAYERS, "Ebenen und Grundriss"), (Side::Material, icons::LIST, "Material und Apparate"), (Side::Props, icons::GEAR, "Eigenschaften")] {
                    let on = self.side == Some(s);
                    if icon_button(ui, i, t, on).clicked() {
                        self.side = if on { None } else { Some(s) };
                    }
                }
                ui.add_space(8.0);
                if icon_button(ui, icons::MOON, "Dunkle Zeichenfläche", self.dark).clicked() {
                    self.dark = !self.dark;
                    self.drawing = None;
                    self.keep_config();
                }
                if icon_button(ui, icons::PERSON, "Bauherrenansicht: ohne Leitungen, mit Namen", self.client).clicked() {
                    self.client = !self.client;
                    self.drawing = None;
                }
            });
        });
    }

    fn bottom_bar(&mut self, ui: &mut Ui) {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.set_min_height(34.0);
            let names: Vec<String> = self.project.sheets.iter().map(|s| s.name.clone()).collect();
            for (n, name) in names.iter().enumerate() {
                let on = n == self.at;
                let (bg, c) = if on { (ACTIVE, ON_ACTIVE) } else { (CARD, DIM) };
                let r = ui.add(egui::Button::new(RichText::new(name).font(medium(13.0)).color(c)).fill(bg).min_size(vec2(0.0, 28.0)));
                if r.double_clicked() || (r.clicked() && on) {
                    self.dialog = Some(Dialog::Sheet(Box::new(self.project.sheets[n].clone())));
                } else if r.clicked() {
                    self.go(n);
                }
                if on {
                    r.on_hover_text("Nochmals klicken: Blatt einrichten");
                }
            }
            let add = icon_button(ui, icons::PLUS, "Blatt hinzufügen", false);
            egui::Popup::menu(&add).show(|ui| {
                ui.set_min_width(180.0);
                for (t, k, n) in [("Plan", SheetKind::Plan, "Geschoss"), ("Schema", SheetKind::Schema, "Schema")] {
                    if ui.button(t).clicked() {
                        let count = self.project.sheets.iter().filter(|s| s.kind == k).count() + 1;
                        self.edit("", |p, n0| p.sheets.insert(n0 + 1, Sheet::new(format!("{n} {count}"), k)));
                        self.go(self.at + 1);
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let land = if self.project.norm == Norm::Croatian { "Kroatien" } else { "Schweiz" };
                let b = ui.add(egui::Button::new(RichText::new(land).font(medium(13.0)).color(DIM)).fill(CARD)).on_hover_text("Land für Symbole, Farben und Plankopf");
                egui::Popup::menu(&b).show(|ui| {
                    ui.set_min_width(260.0);
                    if ui.button("Schweiz").clicked() {
                        self.use_norm(Norm::Swiss);
                    }
                    if ui.button("Kroatien: Symbole, Legende und Plankopf").clicked() {
                        self.use_norm(Norm::Croatian);
                    }
                });
                let s = self.sheet();
                let plan = s.kind == SheetKind::Plan;
                let size = if plan { format!("{} · 1:{:.0}", s.paper.name(), s.scale) } else { s.paper.name().to_string() };
                if ui.add(egui::Button::new(RichText::new(size).font(medium(13.0)).color(DIM)).fill(CARD)).on_hover_text("Blatt einrichten").clicked() {
                    self.dialog = Some(Dialog::Sheet(Box::new(self.sheet().clone())));
                }
                if let Some(p) = self.pointer {
                    let o = self.sheet().origin;
                    let t = if plan { format!("{:.2}  {:.2} m", (p.x - o.x) / 1000.0, (p.y - o.y) / 1000.0) } else { format!("{:.0}  {:.0} mm", p.x - o.x, p.y - o.y) };
                    ui.add_sized([110.0, 20.0], egui::Label::new(RichText::new(t).size(12.5).color(FAINT)));
                }
                ui.add_space(6.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(self.tool.hint()).size(12.5).color(FAINT)).truncate());
                });
            });
        });
    }

    fn start_page(&mut self, ui: &mut Ui) {
        let w = 620f32.min(ui.available_width() - 40.0);
        let r = Rect::from_center_size(ui.max_rect().center(), vec2(w, (ui.available_height() - 40.0).min(640.0)));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(64.0)));
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Lumen CAD").font(wide(28.0)).color(TEXT));
                    ui.label(RichText::new("Elektroinstallationspläne und Schemas").size(15.0).color(FAINT));
                });
            });
            ui.add_space(20.0);
            if self.rescue && row(ui, icons::UNDO, "Nicht gespeicherte Arbeit wiederherstellen", "Sicherung vom letzten Mal", true).clicked() {
                self.restore();
            }
            if row(ui, icons::NEW, "Neues Projekt", "Leerer Plan A3 im Massstab 1:50", false).clicked() {
                self.ask(Next::New);
            }
            if row(ui, icons::OPEN, "Öffnen", "Projekt oder Architektenplan: DWG, DXF, PDF, Bild", false).clicked() {
                self.ask(Next::Open(None));
            }
            if row(ui, icons::EYE, "Beispiel ansehen", "Kleine Wohnung mit Plan und Schema", false).clicked() {
                self.ask(Next::Demo);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Neue Projekte für").color(FAINT));
                if crate::dialogs::choice(ui, &mut self.config.norm, &[(Norm::Swiss, "Schweiz"), (Norm::Croatian, "Kroatien")]) {
                    self.keep_config();
                }
            });
            if !self.config.recent.is_empty() {
                ui.add_space(14.0);
                ui.label(RichText::new("Zuletzt").font(medium(15.0)).color(TEXT));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for f in self.config.recent.clone() {
                        let folder = f.parent().map(|p| p.display().to_string()).unwrap_or_default();
                        if row(ui, icons::SHEET, file_name(&f).trim_end_matches(".lumencad"), &folder, false).clicked() {
                            self.ask(Next::Open(Some(f)));
                        }
                    }
                });
            }
        });
    }

    fn notices(&mut self, ctx: &Context) {
        let (files, hover) = ctx.input(|i| (i.raw.dropped_files.clone(), !i.raw.hovered_files.is_empty()));
        for f in files {
            self.open(f.path());
        }
        let g = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("vorn")));
        let screen = ctx.content_rect();
        if hover {
            let r = screen.shrink(18.0);
            g.rect(r, 24.0, BG.gamma_multiply(0.88), Stroke::new(3.0, ACCENT), egui::StrokeKind::Inside);
            g.text(r.center(), Align2::CENTER_CENTER, "Loslassen zum Öffnen", wide(28.0), TEXT);
        }
        let text = match (&self.busy, &self.toast) {
            (Some(b), _) => b.clone(),
            (_, Some((t, at))) if at.elapsed() < Duration::from_secs(5) => {
                ctx.request_repaint_after(Duration::from_millis(500));
                t.clone()
            }
            _ => return,
        };
        let t = g.layout_no_wrap(text, medium(14.5), TEXT);
        let r = Rect::from_center_size(pos2(screen.center().x, screen.max.y - 74.0), t.size() + vec2(40.0, 22.0));
        g.rect(r, 22.0, CARD_TOP, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        g.galley(r.min + vec2(20.0, 11.0), t, TEXT);
    }
}

fn put(to: &Path, d: &[u8]) -> Result<PathBuf, String> {
    write_safe(to, d).map_err(|e| format!("„{}“ lässt sich nicht schreiben: {e}\n\nIst die Datei noch in einem anderen Programm offen?", to.display()))?;
    Ok(to.into())
}

fn inspect(name: String, data: Arc<Vec<u8>>, page: usize, password: String) -> Msg {
    use lumen_cad_core::arch::pdf::PdfError;
    match import::pdf_info(&data, page, &password) {
        Ok(info) => {
            let preview = std::panic::catch_unwind(|| import::pdf_preview(&data, info.page, &password)).ok().flatten();
            let scale = info.scales.first().copied().unwrap_or(if info.scan() { 100 } else { 50 }).to_string();
            Msg::Pdf(Ok(Box::new(PdfAsk { name, data, info, password, preview, texture: None, scale })))
        }
        Err(PdfError::Password) => Msg::Password { name, data, wrong: !password.is_empty() },
        Err(e) => Msg::Pdf(Err(e.to_string())),
    }
}

pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> Response {
    let r = ui.allocate_response(Vec2::splat(34.0), Sense::click());
    let bg = if on { ACTIVE } else if r.hovered() { CARD_TOP } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(r.rect, 11.0, bg);
    icons::draw(ui.painter(), r.rect.shrink(7.5), icon, if on { ON_ACTIVE } else { DIM });
    r.on_hover_text(tip)
}

fn chip(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let t = ui.painter().layout_no_wrap(text.to_string(), medium(13.5), TEXT);
    let r = ui.allocate_response(vec2(t.size().x + 46.0, 34.0), Sense::click());
    ui.painter().rect_filled(r.rect, 12.0, if r.hovered() { CARD_TOP } else { CARD });
    icons::draw(ui.painter(), Rect::from_center_size(pos2(r.rect.min.x + 20.0, r.rect.center().y), Vec2::splat(18.0)), icon, ACCENT);
    ui.painter().galley(pos2(r.rect.min.x + 35.0, r.rect.center().y - t.size().y / 2.0), t, TEXT);
    r
}

fn row(ui: &mut Ui, icon: &str, title: &str, sub: &str, main: bool) -> Response {
    let r = ui.allocate_response(vec2(ui.available_width(), 58.0), Sense::click());
    let g = ui.painter();
    let bg = if main { ACTIVE } else if r.hovered() { CARD_HI } else { CARD };
    g.rect_filled(r.rect, 18.0, bg);
    icons::draw(g, Rect::from_center_size(pos2(r.rect.left() + 34.0, r.rect.center().y), Vec2::splat(24.0)), icon, ACCENT);
    for (t, f, c, y) in [(title, medium(15.0), TEXT, -10.0), (sub, regular(12.5), FAINT, 10.0)] {
        let mut job = egui::text::LayoutJob::simple_singleline(t.to_string(), f, c);
        job.wrap = egui::text::TextWrapping::truncate_at_width(r.rect.width() - 90.0);
        let gal = g.layout_job(job);
        g.galley(pos2(r.rect.left() + 66.0, r.rect.center().y + y - gal.size().y / 2.0), gal, c);
    }
    r
}

pub fn tool_button(ui: &mut Ui, icon: &str, name: &str, on: bool) -> Response {
    let r = ui.allocate_response(vec2(60.0, 46.0), Sense::click());
    let bg = if on { ACTIVE } else if r.hovered() { CARD_HI } else { Color32::TRANSPARENT };
    let c = if on { ON_ACTIVE } else { DIM };
    ui.painter().rect_filled(r.rect, CornerRadius::same(13), bg);
    icons::draw(ui.painter(), Rect::from_center_size(r.rect.center() - vec2(0.0, 8.0), Vec2::splat(19.0)), icon, c);
    ui.painter().text(r.rect.center() + vec2(0.0, 13.0), Align2::CENTER_CENTER, name, regular(11.5), c);
    r
}

/// Runder Knopf mit Text in der Mitte.
pub fn pill(ui: &mut Ui, text: &str, size: Vec2, main: bool) -> Response {
    let r = ui.add_sized(size, egui::Button::new("").fill(Color32::TRANSPARENT).frame(false));
    let (bg, c) = if main { (ACCENT, ON_ACCENT) } else { (CARD_HI, TEXT) };
    let bg = if r.hovered() { bg.lerp_to_gamma(Color32::WHITE, if main { 0.18 } else { 0.06 }) } else { bg };
    ui.painter().rect_filled(r.rect, 20.0, bg);
    ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, text, medium(14.5), c);
    r
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive();
        self.keys();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            if self.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved(Next::Quit));
            } else {
                self.quit = true;
            }
        }
        let title = if self.home { "Lumen CAD".to_string() } else { format!("{} – Lumen CAD", self.project.meta.title) };
        if self.title != title {
            self.title.clone_from(&title);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
        let bar = |m: Margin| Frame::new().fill(BG).inner_margin(m);
        egui::Panel::top("oben").frame(bar(Margin::symmetric(10, 6))).show_separator_line(false).show(ui, |ui| self.top_bar(ui));
        if self.home {
            egui::CentralPanel::no_frame().frame(Frame::new().fill(BG)).show(ui, |ui| self.start_page(ui));
        } else {
            egui::Panel::bottom("unten").frame(bar(Margin::symmetric(10, 5))).show_separator_line(false).show(ui, |ui| self.bottom_bar(ui));
            egui::Panel::left("werkzeuge").frame(Frame::new().fill(BG).inner_margin(6)).exact_size(72.0).resizable(false).show_separator_line(false).show(ui, |ui| self.tools(ui));
            egui::Panel::left("symbole")
                .frame(Frame::new().fill(CARD).inner_margin(10))
                .default_size(252.0)
                .size_range(200.0..=420.0)
                .show_separator_line(false)
                .show(ui, |ui| self.palette(ui));
            if let Some(s) = self.side {
                egui::Panel::right("seite")
                    .frame(Frame::new().fill(CARD).inner_margin(14))
                    .default_size(300.0)
                    .size_range(250.0..=520.0)
                    .show_separator_line(false)
                    .show(ui, |ui| self.side_panel(ui, s));
            }
            egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
        }
        self.dialogs(&ctx);
        self.notices(&ctx);
        self.autosave();
    }

    fn on_exit(&mut self) {
        self.keep_config();
        self.drop_rescue();
    }
}
