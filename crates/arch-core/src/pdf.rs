//! Wandelt die Vektoren und Texte einer PDF-Seite in eine CAD-Zeichnung um (Einheit: Millimeter in echter Grösse).

use crate::geom::{Box2, P2, bulge_arc, on_segment, p2};
use crate::scene::text_width;
use acadrust::entities::*;
use acadrust::tables::{Layer, LineType, LineTypeElement};
use acadrust::types::{Color, LineWeight, Vector3};
use acadrust::{CadDocument, DxfVersion};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, Paint,
    SoftMask, StrokeProps, TransformExt, interpret_page,
};
use hayro::hayro_syntax::object::{Array, Dict, String as PdfString};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::{Affine, BezPath, PathEl, Point as KPoint, Rect, Shape as _};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::rc::Rc;
use std::sync::Arc;

const MM: f64 = 25.4 / 72.0;

pub type Bytes = Arc<Vec<u8>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// Passwort fehlt oder ist falsch.
    Password,
    Broken,
    Cancelled,
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            PdfError::Password => "Das PDF ist mit einem Passwort geschützt.",
            PdfError::Broken => "Das PDF ist beschädigt oder enthält keine Seite.",
            PdfError::Cancelled => "Abgebrochen.",
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct PdfInfo {
    pub page: usize,
    pub pages: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    pub paths: usize,
    pub letters: usize,
    pub images: usize,
    /// Im Plan gefundene Massstäbe (Nenner), wahrscheinlichster zuerst.
    pub scales: Vec<u32>,
}

impl PdfInfo {
    /// Kaum Vektoren, aber Bilder: vermutlich ein Scan.
    pub fn scan(&self) -> bool {
        self.images > 0 && self.paths < 25
    }
    pub fn sheet(&self) -> String {
        let (a, b) = (self.width_mm.min(self.height_mm), self.width_mm.max(self.height_mm));
        for (n, s, l) in
            [("A0", 841.0, 1189.0), ("A1", 594.0, 841.0), ("A2", 420.0, 594.0), ("A3", 297.0, 420.0), ("A4", 210.0, 297.0), ("A5", 148.0, 210.0)]
        {
            if (a - s).abs() < 4.0 && (b - l).abs() < 4.0 {
                return format!("{n} {}", if self.width_mm > self.height_mm { "quer" } else { "hoch" });
            }
        }
        format!("{:.0} × {:.0} mm", self.width_mm, self.height_mm)
    }
}

fn open(data: &Bytes, password: &str) -> Result<Pdf, PdfError> {
    Pdf::new_with_password(data.clone(), password).map_err(|e| match e {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfError::Password,
        _ => PdfError::Broken,
    })
}

fn page_of<'a>(pdf: &'a Pdf, page: usize) -> Result<&'a Page<'a>, PdfError> {
    let n = pdf.pages().len();
    if n == 0 { Err(PdfError::Broken) } else { Ok(&pdf.pages()[page.clamp(1, n) - 1]) }
}

pub fn inspect(data: &Bytes, page: usize, password: &str) -> Result<PdfInfo, PdfError> {
    let pdf = open(data, password)?;
    let p = page_of(&pdf, page)?;
    let c = collect(p, false, &|| false)?;
    let (w, h) = p.render_dimensions();
    let pages = pdf.pages().len();
    Ok(PdfInfo {
        page: page.clamp(1, pages),
        pages,
        width_mm: w as f64 * MM,
        height_mm: h as f64 * MM,
        paths: c.count,
        letters: c.letters.len(),
        images: c.images,
        scales: find_scales(&lines(&c.letters)),
    })
}

/// Massstab 50 heisst 1:50.
pub fn convert(data: &Bytes, page: usize, scale: f64, password: &str, cancel: &dyn Fn() -> bool) -> Result<CadDocument, PdfError> {
    let pdf = open(data, password)?;
    let c = collect(page_of(&pdf, page)?, true, cancel)?;
    let mut o = Out::new(MM * scale);
    for (i, p) in c.paths.iter().enumerate() {
        if i & 255 == 0 && cancel() {
            return Err(PdfError::Cancelled);
        }
        o.path(p);
    }
    let text: Vec<Letter> = c.letters.into_iter().filter(|l| !l.drawn).collect();
    for l in lines(&text) {
        o.text(&l);
    }
    Ok(o.doc)
}

/// Seite als Bild (RGBA), längere Seite in Pixeln.
pub fn render(data: &Bytes, page: usize, password: &str, long_side: u32) -> Result<(u32, u32, Vec<u8>), PdfError> {
    use hayro::vello_cpu::color::palette::css::WHITE;
    let pdf = open(data, password)?;
    let p = page_of(&pdf, page)?;
    let (w, h) = p.render_dimensions();
    let k = long_side as f32 / w.max(h).max(1.0);
    let set = hayro::PixmapSettings { x_scale: k, y_scale: k, bg_color: WHITE };
    let settings = InterpreterSettings::default();
    let px = hayro::render(p, &hayro::RenderCache::new(), &settings, &hayro::RenderSettings { hinting: false, ..Default::default() }, &set);
    let (w, h) = (px.width() as u32, px.height() as u32);
    Ok((w, h, px.data().iter().flat_map(|c| [c.r, c.g, c.b, 255]).collect()))
}

/// Brauchbarer Text? Steuerzeichen, Ersatzzeichen und private Bereiche sagen nicht, was dasteht.
fn readable(t: &str) -> bool {
    !t.is_empty() && !t.chars().any(|c| (c.is_control() && !c.is_whitespace()) || matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{fff0}'..='\u{ffff}'))
}

// ------------------------------------------------------------------ Seite einsammeln

struct Raw {
    shapes: Vec<Shape>,
    fill: Option<u32>,
    stroke: Option<(u32, f64, Vec<f64>)>,
    layer: Option<Rc<str>>,
}

struct Letter {
    text: String,
    start: P2,
    end: P2,
    size: f64,
    color: u32,
    layer: Option<Rc<str>>,
    /// Steht schon als Umriss in der Zeichnung und dient nur noch der Suche nach dem Massstab.
    drawn: bool,
}

struct Collector<'c> {
    keep: bool,
    page: Box2,
    count: usize,
    images: usize,
    paths: Vec<Raw>,
    letters: Vec<Letter>,
    marks: Vec<Option<Rc<str>>>,
    clips: Vec<Box2>,
    cancel: &'c dyn Fn() -> bool,
    stopped: bool,
}

fn collect<'a>(page: &'a Page<'a>, keep: bool, cancel: &dyn Fn() -> bool) -> Result<Collected, PdfError> {
    let (w, h) = page.render_dimensions();
    let bbox = Rect::new(0.0, 0.0, w as f64, h as f64);
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(page.initial_transform(false).to_kurbo(), bbox, &cache, page.xref(), InterpreterSettings::default());
    let mut c = Collector {
        keep,
        page: Box2::new(-1.0, -1.0, w as f64 + 1.0, h as f64 + 1.0),
        count: 0,
        images: 0,
        paths: Vec::new(),
        letters: Vec::new(),
        marks: Vec::new(),
        clips: Vec::new(),
        cancel,
        stopped: false,
    };
    interpret_page(page, &mut ctx, &mut c);
    if c.stopped {
        return Err(PdfError::Cancelled);
    }
    Ok(Collected { count: c.count, images: c.images, paths: c.paths, letters: c.letters })
}

struct Collected {
    count: usize,
    images: usize,
    paths: Vec<Raw>,
    letters: Vec<Letter>,
}

fn rgb(p: &Paint) -> u32 {
    match p {
        Paint::Color(c) => {
            let [r, g, b, _] = c.to_rgba().to_rgba8();
            (r as u32) << 16 | (g as u32) << 8 | b as u32
        }
        Paint::Pattern(_) => 0x80_8080, // Muster: Grau
    }
}

/// Mittlerer Längenfaktor.
fn factor(t: &Affine) -> f64 {
    t.determinant().abs().sqrt()
}

fn v(p: KPoint) -> P2 {
    p2(p.x, p.y)
}

/// Text aus einem PDF-Objekt: UTF-16 mit Kennung, UTF-8 oder Latin-1.
fn pdf_text(b: &[u8]) -> String {
    match b {
        [0xFE, 0xFF, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFF, 0xFE, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into(),
        r => std::str::from_utf8(r).map(str::to_string).unwrap_or_else(|_| r.iter().map(|b| *b as char).collect()),
    }
}

/// Name einer „optionalen Inhaltsgruppe“; bei Sammelgruppen die erste.
fn ocg_name(d: &Dict) -> Option<Rc<str>> {
    let direct = |d: &Dict| d.get::<PdfString>("Name").map(|s| pdf_text(s.as_bytes())).filter(|s| !s.trim().is_empty());
    direct(d)
        .or_else(|| d.get::<Dict>("OCGs").and_then(|g| direct(&g)))
        .or_else(|| d.get::<Array>("OCGs").and_then(|a| a.filter_iter::<Dict>().find_map(|g| direct(&g))))
        .map(Into::into)
}

impl<'c> Collector<'c> {
    fn layer(&self) -> Option<Rc<str>> {
        self.marks.last().cloned().flatten()
    }

    fn visible(&self, b: &Box2) -> bool {
        b.hits(&self.page) && self.clips.last().is_none_or(|c| b.hits(c))
    }

    fn push_clip(&mut self, r: Rect) {
        let b = Box2::new(r.x0, r.y0, r.x1, r.y1).grow(0.5);
        self.clips.push(self.clips.last().map_or(b, |c| b.intersect(c)));
    }
}

impl<'a> Device<'a> for Collector<'_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.count += 1;
        if !self.keep || self.stopped {
            return;
        }
        if self.count & 1023 == 0 && (self.cancel)() {
            self.stopped = true;
            return;
        }
        let color = rgb(&props.paint);
        let k = factor(&props.transform);
        let pen = |s: &StrokeProps| (color, s.line_width as f64 * k, s.dash_array.iter().map(|d| *d as f64 * k).collect::<Vec<_>>());
        let (mut fill, stroke) = match mode {
            DrawMode::Fill(_) => (Some(color), None),
            DrawMode::Stroke(s) => (None, Some(pen(s))),
            DrawMode::FillAndStroke(_, s) => (Some(color), Some(pen(s))),
            DrawMode::Invisible => return,
        };
        // Weisse Flächen dienen im PDF nur zum Abdecken
        if fill.is_some_and(|c| c >> 16 > 249 && c >> 8 & 255 > 249 && c & 255 > 249) {
            fill = None;
        }
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let shapes: Vec<Shape> = outlines(&(props.transform * path.clone())).into_iter().filter(|s| self.visible(&Box2::of(&s.p))).collect();
        if !shapes.is_empty() {
            let layer = self.layer();
            self.paths.push(Raw { shapes, fill, stroke, layer });
        }
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        let color = rgb(&props.paint);
        let layer = self.layer();
        let mut found = Vec::new();
        let mut unknown = false;
        for g in run.glyphs() {
            let t = props.transform * g.transform();
            let advance = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(o) => o.advance_width(),
            };
            let text = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => String::new(),
            };
            let [a, b, c, d, e, f] = t.as_coeffs();
            let start = p2(e, f);
            let end = start + p2(a, b) * advance.unwrap_or(500.0) as f64;
            let size = p2(c, d).len() * 1000.0;
            if !(size > 0.0) || !start.ok() || !end.ok() || !self.visible(&Box2::around(start, size)) {
                continue;
            }
            let known = readable(&text);
            unknown |= !known && !matches!(&**g, Glyph::Outline(o) if o.outline().is_empty());
            found.push((g, t, known.then_some(Letter { text, start, end, size, color, layer: layer.clone(), drawn: false })));
        }
        // Sagt das PDF bei einem Zeichen nicht, welches es ist, kommt das ganze Wort als Umriss in die Zeichnung.
        // Sonst fehlten Buchstaben, ohne dass man es merkt.
        for (g, t, letter) in found {
            if unknown && self.keep {
                match &**g {
                    Glyph::Outline(o) => {
                        let shapes = outlines(&(t * o.outline()));
                        if !shapes.is_empty() {
                            let layer = layer.clone().or_else(|| Some("PDF Text".into()));
                            self.paths.push(Raw { shapes, fill: Some(color), stroke: None, layer });
                        }
                    }
                    Glyph::Type3(o) => o.interpret(self, props.transform, g.transform(), &props.paint),
                }
            }
            self.letters.extend(letter.map(|l| Letter { drawn: unknown, ..l }));
        }
    }

    fn push_clip_path(&mut self, c: &ClipPath) {
        self.push_clip(c.path.bounding_box());
    }
    fn push_clip_rect(&mut self, r: &Rect) {
        self.push_clip(*r);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.images += 1;
    }
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn pop_transparency_group(&mut self) {}

    // CAD-Programme legen ihre Ebenen als „optionale Inhalte“ im PDF ab
    fn begin_marked_content(&mut self, tag: &[u8], props: Option<&Dict<'_>>) {
        let own = if tag == b"OC" { props.and_then(ocg_name) } else { None };
        self.marks.push(own.or_else(|| self.layer()));
    }
    fn end_marked_content(&mut self) {
        self.marks.pop();
    }
}

// ------------------------------------------------------------------ Zeichnung aufbauen

struct Out {
    doc: CadDocument,
    /// Punkt → mm in echter Grösse
    k: f64,
    types: HashMap<String, String>,
}

const WEIGHTS: [i16; 24] = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];

/// Fast schwarz wird zur Farbe der Ebene, damit es auf dunklem Grund lesbar bleibt.
fn cad_color(c: u32) -> Color {
    let (r, g, b) = ((c >> 16) as u8, (c >> 8) as u8, c as u8);
    if r < 24 && g < 24 && b < 24 { Color::ByLayer } else { Color::Rgb { r, g, b } }
}

impl Out {
    fn new(k: f64) -> Out {
        let mut doc = CadDocument::with_version(DxfVersion::AC1027);
        doc.header.insertion_units = 4;
        doc.header.measurement = 1;
        Out { doc, k, types: HashMap::new() }
    }

    fn vec3(&self, p: P2) -> Vector3 {
        Vector3 { x: p.x * self.k, y: p.y * self.k, z: 0.0 }
    }

    fn common(&mut self, layer: &str, color: u32) -> EntityCommon {
        let name: String = layer.chars().map(|c| if "<>/\\\":;?*|=`,".contains(c) || c.is_control() { '_' } else { c }).collect();
        let name: String = name.trim().chars().take(200).collect();
        let name = if name.is_empty() { "PDF".to_string() } else { name };
        if !self.doc.layers.contains(&name) {
            let _ = self.doc.layers.add(Layer::with_color(name.clone(), Color::Index(7)));
        }
        EntityCommon { layer: name, color: cad_color(color), ..EntityCommon::default() }
    }

    fn add(&mut self, e: EntityType) {
        let _ = self.doc.add_entity(e);
    }

    fn path(&mut self, p: &Raw) {
        if let Some(c) = p.fill {
            self.fill(p, c);
        }
        if let Some((color, width, dash)) = &p.stroke {
            let mm = width * MM * 100.0;
            let w = WEIGHTS.into_iter().min_by(|a, b| (*a as f64 - mm).abs().total_cmp(&(*b as f64 - mm).abs())).unwrap();
            let fallback = format!("PDF Linien {:.2}", w as f64 / 100.0);
            let line_type = if dash.iter().sum::<f64>() > 0.0 { self.dash(dash) } else { "ByLayer".into() };
            for s in &p.shapes {
                let mut common = self.common(p.layer.as_deref().unwrap_or(&fallback), *color);
                common.line_weight = LineWeight::Value(w);
                common.linetype.clone_from(&line_type);
                if let Some(e) = self.entity(s, common) {
                    self.add(e);
                }
            }
        }
    }

    fn dash(&mut self, a: &[f64]) -> String {
        let mut a = a.to_vec();
        if a.len() % 2 == 1 {
            a.extend_from_within(..);
        }
        let key = a.iter().map(|x| format!("{:.2}", x * MM)).collect::<Vec<_>>().join("_");
        if let Some(n) = self.types.get(&key) {
            return n.clone();
        }
        let mut t = LineType::new(format!("PDF_{}", self.types.len() + 1));
        t.description.clone_from(&key);
        t.elements = a
            .iter()
            .enumerate()
            .map(|(i, l)| if i % 2 == 0 { LineTypeElement::dash(l * self.k) } else { LineTypeElement::space(l * self.k) })
            .collect();
        t.pattern_length = a.iter().sum::<f64>() * self.k;
        let name = t.name.clone();
        let _ = self.doc.line_types.add(t);
        self.types.insert(key, name.clone());
        name
    }

    fn fill(&mut self, p: &Raw, color: u32) {
        let mut h = Hatch::solid();
        for s in &p.shapes {
            if s.p.len() < 3 && !(s.p.len() == 2 && s.b.iter().any(|b| *b != 0.0)) {
                continue;
            }
            let vertices =
                s.p.iter().zip(&s.b).map(|(q, b)| Vector3 { x: q.x * self.k, y: q.y * self.k, z: *b }).collect();
            let mut b = BoundaryPath::external();
            b.add_edge(BoundaryEdge::Polyline(PolylineEdge { vertices, is_closed: true }));
            h.add_path(b);
        }
        if !h.paths.is_empty() {
            h.common = self.common(p.layer.as_deref().unwrap_or("PDF Flächen"), color);
            self.add(EntityType::Hatch(Box::new(h)));
        }
    }

    /// Ganzer Kreis oder einzelner Bogen → echtes Kreis-/Bogenobjekt mit fangbarem Zentrum.
    fn entity(&self, s: &Shape, common: EntityCommon) -> Option<EntityType> {
        let n = s.p.len();
        match n {
            0 => return None,
            1 => return Some(EntityType::Point(Point { common, ..Point::at(self.vec3(s.p[0])) })),
            _ => {}
        }
        let segs = if s.closed { n } else { n - 1 };
        if s.b[..segs].iter().all(|b| b.abs() > 1e-9)
            && let Some(a) = bulge_arc(s.p[0], s.p[1], s.b[0])
        {
            let tol = a.r * 0.01 + 0.02;
            let mut sum = 0.0;
            let one = (0..segs).all(|i| {
                bulge_arc(s.p[i], s.p[(i + 1) % n], s.b[i]).is_some_and(|q| {
                    sum += q.sweep;
                    q.c.dist(a.c) <= tol && (q.r - a.r).abs() <= tol && q.sweep.signum() == a.sweep.signum()
                })
            });
            if one && sum.abs() > TAU * 0.995 {
                return Some(EntityType::Circle(Circle { common, ..Circle::from_center_radius(self.vec3(a.c), a.r * self.k) }));
            }
            if one && !s.closed {
                let (mut a0, mut a1) = (a.start, a.start + sum);
                if sum < 0.0 {
                    std::mem::swap(&mut a0, &mut a1);
                }
                let arc = Arc3::from_center_radius_angles(self.vec3(a.c), a.r * self.k, a0.rem_euclid(TAU), a1.rem_euclid(TAU));
                return Some(EntityType::Arc(Arc3 { common, ..arc }));
            }
        }
        if n == 2 && s.b[0].abs() < 1e-9 {
            return Some(EntityType::Line(Line { common, ..Line::from_points(self.vec3(s.p[0]), self.vec3(s.p[1])) }));
        }
        let mut pl = LwPolyline { common, is_closed: s.closed, ..LwPolyline::default() };
        pl.vertices = (0..n)
            .map(|i| {
                let mut v = LwVertex::from_coords(s.p[i].x * self.k, s.p[i].y * self.k);
                v.bulge = if i < segs { s.b[i] } else { 0.0 };
                v
            })
            .collect();
        Some(EntityType::LwPolyline(pl))
    }

    fn text(&mut self, l: &TextLine) {
        let height = l.size * 0.716 * self.k; // Versalhöhe
        if !(height > 0.0) || l.text.trim().is_empty() {
            return;
        }
        let (w, len) = (text_width(&l.text) * height, l.start.dist(l.end) * self.k);
        let common = self.common(l.layer.as_deref().unwrap_or("PDF Text"), l.color);
        // Rückstriche und %% sind in CAD-Texten Steuerzeichen
        let value = l.text.replace("%%", "%%%%%%");
        let mut t = Text::with_value(value, self.vec3(l.start)).with_height(height).with_rotation(l.angle);
        t.common = common;
        t.width_factor = if w > 0.0 && len > 0.0 { (len / w).clamp(0.35, 2.5) } else { 1.0 };
        self.add(EntityType::Text(t));
    }
}

use acadrust::entities::Arc as Arc3;

// ------------------------------------------------------------------ Linienzüge und Bögen

/// Linienzug mit Ausbuchtungen; `b[i]` gehört zum Stück von `p[i]` zu `p[i+1]`.
#[derive(Default)]
struct Shape {
    p: Vec<P2>,
    b: Vec<f64>,
    closed: bool,
}

impl Shape {
    fn to(&mut self, p: P2, bulge: f64) {
        if self.p.last().is_some_and(|l| l.dist(p) >= 1e-6) {
            self.b.push(bulge);
            self.p.push(p);
        }
    }

    fn finish(mut self, close: bool) -> Shape {
        let n = self.p.len();
        let same = n > 2 && self.p[0].dist(self.p[n - 1]) < 1e-3;
        self.closed = close || (n > 3 && same);
        if self.closed && same {
            self.p.pop();
        }
        self.b.resize(self.p.len(), 0.0);
        self
    }

    fn cubic(&mut self, b: P2, c: P2, d: P2) {
        let a = *self.p.last().unwrap();
        if let Some(bulge) = arc_of(a, b, c, d) {
            return self.to(d, bulge);
        }
        let poly = a.dist(b) + b.dist(c) + c.dist(d);
        let n = ((poly.sqrt() * 3.0) as usize).clamp(6, 96);
        for i in 1..=n {
            self.to(bezier(a, b, c, d, i as f64 / n as f64), 0.0);
        }
    }
}

fn outlines(path: &BezPath) -> Vec<Shape> {
    let mut out = Vec::new();
    let mut cur: Option<Shape> = None;
    let mut start = p2(0.0, 0.0);
    let new = |p: P2| Shape { p: vec![p], ..Shape::default() };
    for e in path.elements() {
        match *e {
            PathEl::MoveTo(p) => {
                // Ein einzelnes „Setze auf“ ohne Linie zeichnet nichts
                out.extend(cur.take().filter(|s| s.p.len() > 1).map(|s| s.finish(false)));
                start = v(p);
                cur = Some(new(start));
            }
            PathEl::LineTo(p) => {
                let s = cur.get_or_insert_with(|| new(start));
                let q = v(p);
                s.to(q, 0.0);
            }
            PathEl::QuadTo(k, e) => {
                let s = cur.get_or_insert_with(|| new(start));
                let (a, k, e) = (*s.p.last().unwrap(), v(k), v(e));
                s.cubic(a + (k - a) * (2.0 / 3.0), e + (k - e) * (2.0 / 3.0), e);
            }
            PathEl::CurveTo(b, c, d) => cur.get_or_insert_with(|| new(start)).cubic(v(b), v(c), v(d)),
            PathEl::ClosePath => out.extend(cur.take().map(|s| s.finish(true))),
        }
    }
    out.extend(cur.filter(|s| s.p.len() > 1).map(|s| s.finish(false)));
    out
}

fn bezier(a: P2, b: P2, c: P2, d: P2, t: f64) -> P2 {
    let u = 1.0 - t;
    a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
}

/// Ausbuchtung, wenn die Kurve in Wahrheit ein Kreisbogen (oder gerade) ist.
fn arc_of(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let (ta, td, ch) = (b - a, d - c, d - a);
    let chord = ch.len();
    if ta.len() < 1e-9 || td.len() < 1e-9 || chord < 1e-6 {
        return None;
    }
    let sag = -ch.cross(bezier(a, b, c, d, 0.5) - (a + d) * 0.5) / chord; // + = gegen den Uhrzeigersinn
    if sag.abs() < chord * 1e-4 {
        let flat = b.dist(on_segment(b, a, d)) < 1e-3 && c.dist(on_segment(c, a, d)) < 1e-3;
        return flat.then_some(0.0);
    }
    let bu = 2.0 * sag / chord;
    if bu.abs() > 1.05 {
        return None;
    }
    let k = bulge_arc(a, d, bu)?;
    let tol = (k.r * 1.5e-3).max(5e-3);
    let round = [0.15, 0.3, 0.5, 0.7, 0.85].iter().all(|t| (bezier(a, b, c, d, *t).dist(k.c) - k.r).abs() <= tol);
    let tangent = ta.dot(a - k.c).abs() <= 0.03 * ta.len() * k.r && td.dot(d - k.c).abs() <= 0.03 * td.len() * k.r;
    (round && tangent).then_some(bu)
}

// ------------------------------------------------------------------ Text

#[derive(Clone, Debug, Default)]
pub struct TextLine {
    pub text: String,
    pub start: P2,
    pub end: P2,
    pub size: f64,
    pub angle: f64,
    pub color: u32,
    pub layer: Option<Rc<str>>,
}

/// Fügt einzelne Buchstaben zu Textzeilen zusammen, auch gedrehte.
fn lines(letters: &[Letter]) -> Vec<TextLine> {
    let mut res: Vec<TextLine> = Vec::new();
    let mut cur: Option<TextLine> = None;
    for l in letters {
        let blank = l.text.trim().is_empty();
        let wide = l.start.dist(l.end) > 1e-6;
        let d = l.end - l.start;
        let angle = if wide { d.y.atan2(d.x) } else { cur.as_ref().map_or(0.0, |c| c.angle) };
        if let Some(c) = &mut cur {
            let dir = p2(c.angle.cos(), c.angle.sin());
            let gap = l.start - c.end;
            let (along, off) = (gap.dot(dir), gap.cross(dir).abs());
            let turn = (angle - c.angle).sin().atan2((angle - c.angle).cos()).abs();
            let s = l.size;
            let same = (s - c.size).abs() < s * 0.15 && off < s * 0.2 && turn < 0.05 && along > -s * 0.35 && along < s * 1.1;
            if !same {
                res.extend(cur.take());
            } else if along > s * 0.18 && !blank && !c.text.is_empty() && !c.text.ends_with(' ') {
                c.text.push(' ');
            }
        }
        if cur.is_none() && blank {
            continue;
        }
        let c = cur.get_or_insert_with(|| TextLine {
            start: l.start,
            end: l.end,
            size: l.size,
            angle,
            color: l.color,
            layer: l.layer.clone(),
            text: String::new(),
        });
        if blank {
            c.text.push(' ');
            if c.end.dist(l.end) < l.size * 1.5 {
                c.end = l.end;
            }
        } else {
            c.text.push_str(&l.text);
            c.end = l.end;
        }
    }
    res.extend(cur);
    for l in &mut res {
        l.text = l.text.trim().to_string();
    }
    res.retain(|l| !l.text.is_empty());
    res
}

const USUAL: [u32; 18] = [1, 2, 5, 10, 20, 25, 50, 75, 100, 125, 150, 200, 250, 500, 1000, 2000, 2500, 5000];

/// Sucht Angaben wie „M 1:50“, „Massstab 1/100“, „MJERILO 1:1’000“.
pub fn find_scales(lines: &[TextLine]) -> Vec<u32> {
    let word = regex_lite::Regex::new(r"(?i)(?:^|[^a-zäöüß])(?:m(?:a|a?ß|a?ss)?(?:ss)?s?tab|mst\.?|mjerilo|mj\.?|scale|m\.?)\s*[=:]?\s*$").unwrap();
    let mut score: Vec<(u32, f64)> = Vec::new();
    for l in lines {
        let c: Vec<char> = l.text.chars().collect();
        for i in (0..c.len()).filter(|i| c[*i] == '1') {
            let Some(n) = ratio(&c[i + 1..]) else { continue };
            let before: String = c[..i].iter().collect();
            let named = word.is_match(&before);
            let glued = i > 0 && (c[i - 1].is_ascii_digit() || matches!(c[i - 1], '.' | ',' | ':'));
            if (glued && !(named && c[i - 1] == ':')) || !USUAL.contains(&n) {
                continue;
            }
            let v = if named { 5.0 } else { 1.0 } + l.size.min(40.0) / 40.0;
            match score.iter_mut().find(|s| s.0 == n) {
                Some(s) => s.1 += v,
                None => score.push((n, v)),
            }
        }
    }
    score.sort_by(|a, b| b.1.total_cmp(&a.1));
    score.into_iter().map(|s| s.0).collect()
}

/// Liest „:50“, „ / 1’000“ hinter der Eins.
fn ratio(c: &[char]) -> Option<u32> {
    let skip = |c: &[char]| c.iter().take_while(|c| c.is_whitespace()).count();
    let c = &c[skip(c)..];
    if !matches!(c.first()?, ':' | '/') {
        return None;
    }
    let c = &c[1..];
    let c = &c[skip(c)..];
    let digits = |c: &[char]| c.iter().take_while(|c| c.is_ascii_digit()).count();
    let mut n = digits(c);
    let mut s: String = c[..n].iter().collect();
    if (1..=3).contains(&n) && matches!(c.get(n), Some('’' | '\'' | '.' | ' ')) && digits(&c[n + 1..]) == 3 {
        s.extend(&c[n + 1..n + 4]);
        n += 4;
    }
    if matches!(c.get(n), Some('.' | ',' | ':')) && c.get(n + 1).is_some_and(char::is_ascii_digit) {
        return None;
    }
    s.parse().ok()
}
