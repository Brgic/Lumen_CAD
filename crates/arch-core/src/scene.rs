//! Die aufgelöste Zeichnung: einfache Elemente in Weltkoordinaten.

use crate::geom::{Box2, P2, p2};
use smallvec::SmallVec;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    Fill,
    Arc,
    Text,
    Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VAlign {
    Baseline,
    Bottom,
    Middle,
    Top,
}

/// Sonderfarben mit Alpha 0: „Vordergrund“ und „Hintergrund“.
pub const FG: u32 = 1;
pub const BG: u32 = 2;

pub type Pts = SmallVec<[P2; 3]>;

/// Ein gezeichnetes Element in Weltkoordinaten (Zeichnungseinheiten).
#[derive(Clone, Debug)]
pub struct Prim {
    pub kind: Kind,
    pub closed: bool,
    pub va: VAlign,
    /// Konstruktionslinie ohne Ende, zählt nicht für die Ausdehnung.
    pub free: bool,
    /// Index in `Scene::clips` oder -1.
    pub clip: i16,
    pub layer: u32,
    /// ARGB oder `FG` / `BG`.
    pub color: u32,
    /// Linienstärke in mm auf Papier, 0 = Standard.
    pub weight: f32,
    /// Echte Breite in Zeichnungseinheiten (breite Polylinien).
    pub width: f32,
    /// 0 links, 0.5 Mitte, 1 rechts.
    pub ha: f32,
    /// Bogen: P(t) = pts[0] + pts[1]·cos t + pts[2]·sin t
    pub a0: f64,
    pub sweep: f64,
    /// Text: Einfügepunkt, Richtung (Texthöhe × Breitenfaktor), Aufwärtsvektor (Texthöhe).
    pub pts: Pts,
    /// Fläche: Beginn jeder Kontur; leer = eine Kontur.
    pub starts: Vec<u32>,
    /// Strichmuster in Zeichnungseinheiten, + Strich, − Lücke, 0 Punkt.
    pub dash: Option<Arc<[f64]>>,
    pub text: Option<Box<str>>,
    /// Objektart für die Auskunft.
    pub name: &'static str,
    pub bbox: Box2,
}

impl Default for Prim {
    fn default() -> Self {
        Prim {
            kind: Kind::Line,
            closed: false,
            va: VAlign::Baseline,
            free: false,
            clip: -1,
            layer: 0,
            color: FG,
            weight: 0.0,
            width: 0.0,
            ha: 0.0,
            a0: 0.0,
            sweep: 0.0,
            pts: Pts::new(),
            starts: Vec::new(),
            dash: None,
            text: None,
            name: "",
            bbox: Box2::EMPTY,
        }
    }
}

impl Prim {
    pub fn arc_at(&self, t: f64) -> P2 {
        let (s, c) = t.sin_cos();
        self.pts[0] + self.pts[1] * c + self.pts[2] * s
    }
    pub fn full_arc(&self) -> bool {
        self.sweep.abs() >= TAU - 1e-7
    }
    /// Echter Kreisbogen (nicht elliptisch verzerrt)?
    pub fn round(&self) -> bool {
        let (u, v) = (self.pts[1].len(), self.pts[2].len());
        (u - v).abs() < 1e-6 * u && self.pts[1].dot(self.pts[2]).abs() < 1e-6 * u * u
    }
    pub fn text(&self) -> &str {
        self.text.as_deref().unwrap_or("")
    }

    pub fn flatten(&self, per_turn: usize) -> Vec<P2> {
        if self.kind != Kind::Arc {
            return self.pts.to_vec();
        }
        let n = ((self.sweep.abs() / TAU * per_turn as f64).ceil() as usize).max(4);
        (0..=n).map(|i| self.arc_at(self.a0 + self.sweep * i as f64 / n as f64)).collect()
    }

    /// Konturen einer Fläche oder der ganze Linienzug.
    pub fn rings(&self) -> impl Iterator<Item = &[P2]> {
        let n = self.starts.len().max(1);
        (0..n).map(move |i| {
            let from = self.starts.get(i).map_or(0, |s| *s as usize);
            let to = self.starts.get(i + 1).map_or(self.pts.len(), |s| *s as usize);
            &self.pts[from..to]
        })
    }

    /// Ausdehnung des Elements.
    pub fn bounds(&self) -> Box2 {
        let mut b = Box2::EMPTY;
        match self.kind {
            Kind::Arc if self.full_arc() => {
                let (o, u, v) = (self.pts[0], self.pts[1], self.pts[2]);
                let (ex, ey) = (u.x.hypot(v.x), u.y.hypot(v.y));
                b = Box2::new(o.x - ex, o.y - ey, o.x + ex, o.y + ey);
            }
            Kind::Arc => self.flatten(64).into_iter().for_each(|q| b.add(q)),
            Kind::Text => {
                let w = text_width(self.text());
                let x0 = -self.ha as f64 * w;
                let y0 = match self.va {
                    VAlign::Middle => -0.5,
                    VAlign::Top => -1.0,
                    _ => 0.0,
                };
                for i in 0..4 {
                    b.add(self.pts[0] + self.pts[1] * (x0 + (i & 1) as f64 * w) + self.pts[2] * (y0 + (i >> 1) as f64 * 1.4 - 0.2));
                }
            }
            _ => {
                b = Box2::of(&self.pts);
                if self.width > 0.0 {
                    b = b.grow(self.width as f64 / 2.0);
                }
            }
        }
        b
    }

    pub fn is_ring(&self) -> bool {
        self.kind == Kind::Fill || self.closed
    }
}

#[derive(Clone, Debug)]
pub struct LayerInfo {
    pub name: String,
    pub color: u32,
    pub visible: bool,
    pub count: usize,
}

/// Ansichtsfenster im Layout: Ausschnitt des Modells mit eigenem Massstab.
#[derive(Clone, Copy, Debug)]
pub struct ClipRect {
    pub bbox: Box2,
    /// Papiereinheiten pro Modelleinheit.
    pub scale: f64,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub paper: bool,
    pub prims: Vec<Prim>,
    pub layers: Vec<LayerInfo>,
    pub clips: Vec<ClipRect>,
    pub skipped: BTreeMap<String, usize>,
    /// Millimeter pro Zeichnungseinheit, 0 = Datei sagt nichts dazu.
    pub mm_per_unit: f64,
    /// Die Einheit wurde aus der Plangrösse geschätzt.
    pub guessed: bool,
    /// Millimeter pro Papiereinheit im Layout.
    pub paper_mm: f64,
    /// Lage eines hinterlegten Seitenbilds (gescanntes PDF).
    pub image_box: Option<Box2>,
    pub extents: Box2,
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            name: String::new(),
            paper: false,
            prims: Vec::new(),
            layers: Vec::new(),
            clips: Vec::new(),
            skipped: BTreeMap::new(),
            mm_per_unit: 0.0,
            guessed: false,
            paper_mm: 1.0,
            image_box: None,
            extents: Box2::EMPTY,
        }
    }
}

type Measure = Box<dyn Fn(&str) -> f64 + Send + Sync>;
static MEASURE: OnceLock<Measure> = OnceLock::new();

/// Setzt die echte Schriftmessung ein (einmal beim Start).
pub fn set_text_measure(f: impl Fn(&str) -> f64 + Send + Sync + 'static) {
    let _ = MEASURE.set(Box::new(f));
}

/// Breite eines Textes in Vielfachen der Versalhöhe.
pub fn text_width(s: &str) -> f64 {
    if let Some(f) = MEASURE.get() {
        return f(s);
    }
    s.chars()
        .map(|c| match c {
            'i' | 'I' | 'l' | '.' | ',' | ':' | ';' | '|' | '\'' | '!' | ' ' => 0.36,
            'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.15,
            c if c.is_uppercase() => 0.9,
            _ => 0.76,
        })
        .sum()
}

impl Scene {
    /// Rechnet die Ausdehnung aus und nimmt das Element auf, wenn sie gültig ist (und `keep` berührt).
    pub fn add(&mut self, mut p: Prim, keep: Option<&Box2>) -> bool {
        let b = p.bounds();
        if b.is_empty() || !b.w().is_finite() || !b.h().is_finite() || keep.is_some_and(|k| !b.hits(k)) {
            return false;
        }
        p.bbox = b;
        self.layers[p.layer as usize].count += 1;
        self.prims.push(p);
        true
    }

    fn shows(&self, p: &Prim) -> bool {
        !p.free && self.layers[p.layer as usize].visible
    }

    fn visible_box(&self, p: &Prim) -> Box2 {
        if p.clip < 0 { p.bbox } else { p.bbox.intersect(&self.clips[p.clip as usize].bbox) }
    }

    /// Ausdehnung der sichtbaren Ebenen. Verirrte Einzelobjekte weit weg vom Plan werden ignoriert.
    pub fn fit(&self) -> Box2 {
        let mut all = Box2::EMPTY;
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for p in self.prims.iter().filter(|p| self.shows(p)) {
            let b = self.visible_box(p);
            if b.is_empty() {
                continue;
            }
            all.add_box(&b);
            xs.push(b.center().x);
            ys.push(b.center().y);
        }
        for c in &self.clips {
            all.add_box(&c.bbox);
        }
        if let Some(img) = &self.image_box {
            all.add_box(img);
            return all;
        }
        if all.is_empty() {
            return Box2::new(0.0, 0.0, 100.0, 100.0);
        }
        if xs.len() >= 50 {
            let k = (xs.len() / 50).max(1);
            let hi = xs.len() - 1 - k;
            let at = |v: &mut Vec<f64>, i: usize| *v.select_nth_unstable_by(i, f64::total_cmp).1;
            let (cx0, cx1, cy0, cy1) = (at(&mut xs, k), at(&mut xs, hi), at(&mut ys, k), at(&mut ys, hi));
            let m = (cx1 - cx0).max(cy1 - cy0);
            if m > 0.0 && all.size() > m * 12.0 {
                let near = Box2::new(cx0 - m, cy0 - m, cx1 + m, cy1 + m);
                let mut core = Box2::EMPTY;
                for p in self.prims.iter().filter(|p| self.shows(p)) {
                    if near.has(p.bbox.center()) && p.bbox.size() < m * 4.0 {
                        core.add_box(&p.bbox);
                    }
                }
                if !core.is_empty() {
                    all = core;
                }
            }
        }
        all
    }

    /// Schätzt die Einheit an der Grösse: ein Gebäude misst als Zahl um 10 (m), 1000 (cm) oder 10 000 (mm).
    pub fn guess_mm(b: &Box2) -> f64 {
        match b.size() {
            l if l < 150.0 => 1000.0,
            l if l < 5000.0 => 10.0,
            _ => 1.0,
        }
    }

    /// Papier pro Modell an dieser Stelle: 1, ausser alle Punkte liegen im selben Ansichtsfenster.
    pub fn scale_at(&self, pts: &[P2]) -> f64 {
        self.clips
            .iter()
            .filter(|c| !pts.is_empty() && pts.iter().all(|p| c.bbox.has(*p)))
            .min_by(|a, b| (a.bbox.w() * a.bbox.h()).total_cmp(&(b.bbox.w() * b.bbox.h())))
            .map(|c| c.scale)
            .unwrap_or(if self.paper && self.mm_per_unit > 0.0 { self.mm_per_unit / self.paper_mm } else { 1.0 })
    }
}

/// Bildschirmausschnitt: Welt → Pixel, y nach unten.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    /// Weltpunkt in der Bildmitte.
    pub x: f64,
    pub y: f64,
    /// Pixel pro Einheit.
    pub k: f64,
    pub w: f64,
    pub h: f64,
}

impl Camera {
    pub fn world(&self, px: f64, py: f64) -> P2 {
        p2(self.x + (px - self.w / 2.0) / self.k, self.y + (self.h / 2.0 - py) / self.k)
    }
    pub fn screen(&self, p: P2) -> P2 {
        p2((p.x - self.x) * self.k + self.w / 2.0, self.h / 2.0 - (p.y - self.y) * self.k)
    }
    pub fn view(&self) -> Box2 {
        let (a, b) = (self.world(0.0, self.h), self.world(self.w, 0.0));
        Box2::new(a.x, a.y, b.x, b.y)
    }
    pub fn fit(b: &Box2, w: f64, h: f64, pad: f64) -> Camera {
        let k = if b.w() < 1e-9 && b.h() < 1e-9 {
            1.0
        } else {
            ((w - 2.0 * pad).max(1.0) / b.w().max(1e-9)).min((h - 2.0 * pad).max(1.0) / b.h().max(1e-9))
        };
        let c = b.center();
        Camera { x: c.x, y: c.y, k, w, h }
    }
    /// Zoomt um den Bildpunkt (fx, fy), der dabei stehen bleibt.
    pub fn zoom(&mut self, k: f64, fx: f64, fy: f64, min: f64, max: f64) {
        let a = self.world(fx, fy);
        self.k = (self.k * k).clamp(min, max);
        let b = self.world(fx, fy);
        self.x += a.x - b.x;
        self.y += a.y - b.y;
    }
}
