//! Macht aus dem Projekt einfache Linien, Bögen und Texte. Bildschirm, PDF und DXF zeichnen alle daraus.

use crate::material;
use crate::model::*;
use crate::symbols::{self, Def, Shape};
use lumen_arch_core::geom::{Box2, P2, add_bulge, area, p2};
use lumen_arch_core::scene::{BG, Kind, Prim, Pts, VAlign, text_width};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Farben für dunklen Hintergrund.
    pub dark: bool,
    /// Bauherrenansicht: ohne Leitungen, mit Namen statt Kürzeln.
    pub client: bool,
    pub norm: Norm,
    /// Farben des Projekts, nach Gewerk.
    pub colors: Option<[u32; 12]>,
    /// Schriftgrössen des Projekts.
    pub texts: Texts,
}

impl Look {
    /// Ansicht mit Norm und Farben des Projekts.
    pub fn of(self, p: &Project) -> Look {
        Look { norm: p.norm, colors: Some(Trade::ALL.map(|t| p.color(t, self.dark))), texts: p.texts, ..self }
    }
}

/// Gezeichnetes Blatt; `spans` ordnet jedem Objekt seine Elemente zu.
#[derive(Default)]
pub struct Drawing {
    pub prims: Vec<Prim>,
    pub spans: Vec<(u64, Range<usize>)>,
}

/// Zeichnet in Papiermillimetern ab einem Nullpunkt.
pub struct Pen<'a> {
    pub out: &'a mut Vec<Prim>,
    pub o: P2,
    /// Welt pro Papiermillimeter.
    pub k: f64,
    pub layer: u32,
    pub color: u32,
    pub weight: f32,
}

impl Pen<'_> {
    pub fn at(&self, x: f64, y: f64) -> P2 {
        self.o + p2(x, y) * self.k
    }
    fn push(&mut self, mut p: Prim) {
        p.bbox = p.bounds();
        if !p.bbox.is_empty() {
            self.out.push(p);
        }
    }
    pub fn poly(&mut self, pts: impl IntoIterator<Item = P2>, closed: bool, fill: bool, dash: &[f64]) {
        let pts: Pts = pts.into_iter().collect();
        if pts.len() < 2 {
            return;
        }
        let dash: Option<Arc<[f64]>> = (!dash.is_empty()).then(|| dash.iter().enumerate().map(|(i, d)| if i % 2 == 0 { d * self.k } else { -d * self.k }).collect());
        self.push(Prim { kind: if fill { Kind::Fill } else { Kind::Line }, closed, pts, dash, layer: self.layer, color: self.color, weight: self.weight, ..Prim::default() });
    }
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let (a, b) = (self.at(x0, y0), self.at(x1, y1));
        self.poly([a, b], false, false, &[]);
    }
    pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, fill: bool) {
        let p = [self.at(x0, y0), self.at(x1, y0), self.at(x1, y1), self.at(x0, y1)];
        self.poly(p, true, fill, &[]);
    }
    /// Text in der Welt; `h` in Papiermillimetern.
    #[allow(clippy::too_many_arguments)]
    pub fn write(&mut self, at: P2, h: f64, deg: f64, ha: f32, va: VAlign, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let u = turn(p2(h * self.k, 0.0), deg);
        self.push(Prim {
            kind: Kind::Text,
            pts: [at, u, p2(-u.y, u.x)].into_iter().collect(),
            text: Some(text.into()),
            ha,
            va,
            layer: self.layer,
            color: self.color,
            ..Prim::default()
        });
    }
    pub fn text(&mut self, x: f64, y: f64, h: f64, ha: f32, text: &str) {
        let at = self.at(x, y);
        self.write(at, h, 0.0, ha, VAlign::Middle, text);
    }
    /// Text, der notfalls schmaler wird, damit er in die Breite `w` (mm) passt.
    pub fn text_in(&mut self, x: f64, y: f64, h: f64, w: f64, text: &str) {
        let need = text_width(text) * h;
        let at = self.at(x, y);
        let h = if need > w { h * (w / need).max(0.55) } else { h };
        let mut t = text.to_string();
        while text_width(&t) * h > w && t.chars().count() > 2 {
            t = t.chars().take(t.chars().count() - 2).collect::<String>() + "…";
        }
        self.write(at, h, 0.0, 0.0, VAlign::Middle, &t);
    }

    /// Symbolform: Drehung in Grad, Spiegelung an der senkrechten Achse, Grösse.
    pub fn shapes(&mut self, d: &Def, at: P2, rot: f64, mirror: bool, size: f64) {
        let k = self.k * size;
        let m = if mirror { -1.0 } else { 1.0 };
        let vec = |p: P2| turn(p2(p.x * m, p.y) * k, rot);
        for s in &d.shapes {
            match s {
                Shape::Line { pts, closed, fill } => self.poly(pts.iter().map(|p| at + vec(*p)), *closed, *fill, &[]),
                Shape::Arc { c, r, a0, a1, fill } => {
                    let arc = Prim {
                        kind: Kind::Arc,
                        pts: [at + vec(*c), vec(p2(*r, 0.0)), vec(p2(0.0, *r))].into_iter().collect(),
                        a0: a0.to_radians(),
                        sweep: (a1 - a0).to_radians(),
                        layer: self.layer,
                        color: self.color,
                        weight: self.weight,
                        ..Prim::default()
                    };
                    if *fill {
                        let pts = arc.flatten(48);
                        self.poly(pts, true, true, &[]);
                    } else {
                        self.push(arc);
                    }
                }
                Shape::Text { at: t, h, text } => self.write(at + vec(*t), h * size, 0.0, 0.5, VAlign::Middle, text),
            }
        }
    }
}

fn color(t: Trade, look: Look) -> u32 {
    match look.colors {
        Some(c) => c[t.index() as usize],
        None if look.dark => t.rgb_dark(),
        None => t.rgb(),
    }
}

/// Lesbare Richtung: nie auf dem Kopf.
fn upright(deg: f64) -> f64 {
    let d = norm(deg);
    if d > 90.5 && d < 270.5 { norm(d + 180.0) } else { d }
}

/// Beschriftungen eines Symbols. Sie drehen sich mit ihm, bleiben aber waagrecht, und weichen
/// einander aus, wenn sie grösser als üblich sind.
struct Tags<'a> {
    s: &'a Symbol,
    name: f64,
    circuit: f64,
    other: f64,
    used: Vec<Box2>,
}

impl<'a> Tags<'a> {
    fn new(s: &'a Symbol, t: Texts) -> Self {
        let k = |own: Option<u16>, all: u16| own.unwrap_or(all).clamp(20, 600) as f64 / 100.0;
        Tags { s, name: k(s.texts.name, t.name), circuit: k(s.texts.circuit, t.circuit), other: k(s.texts.other, t.other), used: Vec::new() }
    }

    /// Text an einer Stelle im Symbol.
    fn tag(&mut self, pen: &mut Pen, local: P2, h: f64, text: &str) {
        let s = self.s;
        let v = turn(p2(if s.mirror { -local.x } else { local.x }, local.y) * s.size, s.rot);
        let ha = if v.x > 0.6 { 0.0 } else if v.x < -0.6 { 1.0 } else { 0.5 };
        self.put(pen, v, h, ha, text);
    }

    /// Text neben dem Symbol; `v` in Papiermillimetern ab dessen Mitte.
    fn put(&mut self, pen: &mut Pen, mut v: P2, h: f64, ha: f32, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let w = text_width(text) * h;
        let place = |v: P2| Box2 { x0: v.x - w * ha as f64, y0: v.y - h / 2.0, x1: v.x + w * (1.0 - ha as f64), y1: v.y + h / 2.0 };
        if [self.name, self.circuit, self.other].iter().any(|k| *k != 1.0) {
            let up = v.y > 0.5;
            for _ in 0..6 {
                let b = place(v);
                let Some(o) = self.used.iter().find(|o| b.x0 < o.x1 && o.x0 < b.x1 && b.y0 < o.y1 - 0.01 && o.y0 < b.y1 - 0.01) else { break };
                v.y = if up { o.y1 + h / 2.0 + 0.2 } else { o.y0 - h / 2.0 - 0.2 };
            }
        }
        self.used.push(place(v));
        pen.write(self.s.at + v * pen.k, h, 0.0, ha, VAlign::Middle, text);
    }
}

fn symbol(pen: &mut Pen, id: u64, s: &Symbol, numbers: &HashMap<u64, usize>, look: Look) {
    let Some(d) = symbols::get(&s.key) else {
        // Symbol aus einer neueren Fassung: sichtbar lassen statt verschlucken
        let (a, b) = (s.at + p2(-2.0, -2.0) * pen.k, s.at + p2(2.0, 2.0) * pen.k);
        pen.poly([a, p2(b.x, a.y), b, p2(a.x, b.y)], true, false, &[1.0, 1.0]);
        pen.write(s.at, 1.6, 0.0, 0.5, VAlign::Middle, "?");
        return;
    };
    if look.client && !d.schema {
        let c = d.bbox.center();
        let c = s.at + turn(p2(if s.mirror { -c.x } else { c.x }, c.y) * (pen.k * s.size), s.rot);
        let r = (d.bbox.w().hypot(d.bbox.h()).min(9.0) / 2.0 + 0.8) * s.size;
        let ring: Vec<P2> = (0..40).map(|i| c + turn(p2(r * pen.k, 0.0), i as f64 * 9.0)).collect();
        let keep = pen.color;
        pen.color = if look.dark { 0xFF1E3238 } else { 0xFFDDF1F6 };
        // Lange Leuchten bekämen einen riesigen Kreis
        if d.bbox.size() < 9.0 {
            pen.poly(ring, true, true, &[]);
        }
        pen.color = keep;
        pen.shapes(d, s.at, s.rot, s.mirror, s.size);
        let name = d.title(look.norm).split([',', '(']).next().unwrap_or(d.name).trim();
        let name = if s.count > 1 { format!("{}× {name}", s.count) } else { name.to_string() };
        pen.write(c - p2(0.0, (r + 1.4) * pen.k), 1.6, 0.0, 0.5, VAlign::Middle, &name);
        return;
    }
    pen.shapes(d, s.at, s.rot, s.mirror, s.size);
    let b = d.bbox;
    if s.key == "s.pfad" {
        let n = numbers.get(&id).map_or("–".into(), |n| n.to_string());
        return pen.write(s.at, 2.8 * s.size, 0.0, 0.5, VAlign::Middle, &n);
    }
    let mut t = Tags::new(s, look.texts);
    if d.schema {
        let x = b.x1 + 1.2;
        t.tag(pen, p2(x, 2.0), 2.4 * t.name, &s.mark);
        if matches!(s.key.as_str(), "s.app") || d.key.starts_with("n.") {
            let y = if s.key == "s.app" { 0.0 } else { b.y0 - 0.9 - 1.1 * t.other };
            pen.write(s.at + p2(0.0, y) * (pen.k * s.size), 2.2 * t.other, 0.0, 0.5, VAlign::Middle, &s.label);
        } else {
            // Bei gedrehten oder allpoligen Symbolen steht der Text ebenso rechts
            t.tag(pen, p2(x, -1.2), 2.2 * t.other, &s.label);
        }
        if s.count > 1 {
            t.tag(pen, p2(x, -4.4), 2.2 * t.other, &format!("{}×", s.count));
        }
        return;
    }
    // Die Bezeichnung zuerst: Sie behält ihren Platz, die anderen weichen aus
    let h = 2.0 * t.name;
    if s.name_at == TagSide::Auto {
        t.tag(pen, p2(b.center().x, b.y1 + 0.5 + h / 2.0), h, &s.name);
    } else {
        // Feste Seite, unabhängig von der Drehung
        let mut r = Box2::EMPTY;
        for (x, y) in [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)] {
            r.add(turn(p2(if s.mirror { -x } else { x }, y) * s.size, s.rot));
        }
        let (c, gap) = (r.center(), 0.6);
        let (at, ha) = match s.name_at {
            TagSide::Right => (p2(r.x1 + gap, c.y), 0.0),
            TagSide::Left => (p2(r.x0 - gap, c.y), 1.0),
            TagSide::Bottom => (p2(c.x, r.y0 - gap - h / 2.0), 0.5),
            _ => (p2(c.x, r.y1 + gap + h / 2.0), 0.5),
        };
        t.put(pen, at, h, ha, &s.name);
    }
    if s.key == "app" {
        pen.write(s.at, 1.5 * s.size * t.other, 0.0, 0.5, VAlign::Middle, &s.label);
    } else {
        t.tag(pen, p2(b.x1 + 0.4, b.y1 - 0.7), 1.7 * t.other, &s.label);
    }
    t.tag(pen, p2(b.x0 - 0.4, b.y1 - 0.7), 1.9 * t.other, &s.mark);
    t.tag(pen, p2(b.x0 - 0.4, (b.y0 + 0.8).min(b.y1 - 3.0)), 1.5 * t.circuit, &s.circuit);
    if s.count > 1 {
        t.tag(pen, p2(b.x1 + 0.4, (b.y0 + 0.9).min(b.y1 - 3.0)), 1.7 * t.other, &s.count.to_string());
    }
    if let Some(h) = s.height
        && d.height.is_none_or(|n| (n - h).abs() > 0.005)
    {
        t.tag(pen, p2(0.0, b.y0 - 0.9 - 0.7 * t.other), 1.4 * t.other, &format!("h {h:.2}"));
    }
}

/// Endpunkt am Rand des Symbols statt in dessen Mitte.
fn trim(end: P2, next: P2, link: Option<u64>, ends: &HashMap<u64, f64>) -> P2 {
    let r = link.and_then(|i| ends.get(&i)).copied().unwrap_or(0.0);
    let d = next - end;
    let l = d.len();
    if r <= 0.0 || l <= r { end } else { end + d * (r / l) }
}

/// Verlauf der Leitung, so wie er gezeichnet wird (Bögen aufgelöst).
pub fn wire_path(w: &Wire) -> Vec<P2> {
    if w.pts.len() == 2 && w.bulge.abs() > 1e-6 {
        let mut v = vec![w.pts[0]];
        add_bulge(&mut v, w.pts[0], w.pts[1], w.bulge);
        return v;
    }
    w.pts.clone()
}

fn wire(pen: &mut Pen, w: &Wire, ends: &HashMap<u64, f64>, look: Look) {
    let mut p = wire_path(w);
    let n = p.len();
    if n < 2 {
        return;
    }
    if n == 2 || w.bulge == 0.0 {
        let (a, z) = (trim(p[0], p[1], w.from, ends), trim(p[n - 1], p[n - 2], w.to, ends));
        (p[0], p[n - 1]) = (a, z);
    } else {
        // Bogen: Punkte im Symbol weglassen
        for (link, from_end) in [(w.from, false), (w.to, true)] {
            if let Some(r) = link.and_then(|i| ends.get(&i)).copied() {
                if from_end {
                    p.reverse();
                }
                let c = p[0];
                while p.len() > 2 && p[1].dist(c) < r {
                    p.remove(1);
                }
                p[0] = trim(c, p[1], link, ends);
                if from_end {
                    p.reverse();
                }
            }
        }
    }
    pen.weight = w.run.weight();
    pen.poly(p.iter().copied(), false, false, w.run.dash());
    pen.weight = 0.25;
    // Beschriftung auf der Mitte des längsten Stücks
    let (a, b) = if w.bulge != 0.0 && p.len() > 3 {
        let m = p.len() / 2;
        (p[m - 1], p[m])
    } else {
        p.windows(2).map(|q| (q[0], q[1])).max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1))).unwrap()
    };
    let (mid, d) = ((a + b) * 0.5, b - a);
    if d.len() < 1e-9 {
        return;
    }
    let long = if w.bulge != 0.0 { 1e9 } else { d.len() / pen.k };
    let deg = d.y.atan2(d.x).to_degrees();
    let (u, up) = (d * (1.0 / d.len()), upright(deg));
    let h = 1.6 * w.text.unwrap_or(look.texts.circuit).clamp(20, 600) as f64 / 100.0;
    if w.cores > 0 && long > 4.0 {
        // bis fünf Leiter als Striche, sonst ein Strich mit Zahl
        let n = if w.cores <= 5 { w.cores as i32 } else { 1 };
        let t = turn(u, 60.0) * (1.3 * pen.k);
        for i in 0..n {
            let c = mid + u * ((i as f64 - (n - 1) as f64 / 2.0) * 0.9 * pen.k);
            pen.poly([c - t, c + t], false, false, &[]);
        }
        if w.cores > 5 {
            let q = mid + turn(p2(1.6, -1.0 - h / 2.0) * pen.k, up);
            pen.write(q, h, up, 0.0, VAlign::Middle, &w.cores.to_string());
        }
    }
    let mut text = if w.show { w.cable.clone() } else { String::new() };
    if !w.circuit.is_empty() {
        text = if text.is_empty() { format!("({})", w.circuit) } else { format!("{text} ({})", w.circuit) };
    }
    let q = mid + turn(p2(0.0, 1.5 + h / 2.0) * pen.k, up);
    pen.write(q, h, up, 0.5, VAlign::Middle, &text);
}

fn opening(pen: &mut Pen, kind: OpeningKind, at: P2, rot: f64, (w, t): (f64, f64), mirror: bool, flip: bool) {
    let (mx, my) = (if mirror { -1.0 } else { 1.0 }, if flip { -1.0 } else { 1.0 });
    let q = |x: f64, y: f64| at + turn(p2(x * mx, y * my), rot);
    let (x, y) = (w / 2.0, t / 2.0);
    let keep = pen.color;
    pen.color = BG;
    let e = y * 1.02 + 1.0;
    pen.poly([q(-x, -e), q(x, -e), q(x, e), q(-x, e)], true, true, &[]);
    pen.color = keep;
    pen.weight = 0.18;
    for s in [-x, x] {
        pen.poly([q(s, -y), q(s, y)], false, false, &[]);
    }
    match kind {
        OpeningKind::Gap => {}
        OpeningKind::Window => {
            for s in [-y, 0.0, y] {
                pen.poly([q(-x, s), q(x, s)], false, false, &[]);
            }
        }
        OpeningKind::Door => {
            let leaf: Vec<P2> = (0..=24)
                .map(|i| {
                    let (s, c) = (i as f64 / 24.0 * std::f64::consts::FRAC_PI_2).sin_cos();
                    q(-x + w * c, y + w * s)
                })
                .collect();
            pen.poly([q(-x, y), q(-x, y + w)], false, false, &[]);
            pen.poly(leaf, false, false, &[]);
        }
    }
}

/// Wand als gefüllte Stücke; an den Ecken so verlängert, dass sie bündig schliessen.
pub fn wall_parts(pts: &[P2], thick: f64, closed: bool) -> Vec<[P2; 4]> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let count = if closed && n > 2 { n } else { n - 1 };
    (0..count)
        .filter_map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let d = b - a;
            if d.len() < 1e-6 {
                return None;
            }
            let u = d * (thick / 2.0 / d.len());
            let v = p2(-u.y, u.x);
            let a = if i > 0 || (closed && n > 2) { a - u } else { a };
            let b = if i + 1 < count || (closed && n > 2) { b + u } else { b };
            Some([a - v, b - v, b + v, a + v])
        })
        .collect()
}

pub fn metres(mm: f64) -> String {
    format!("{:.2}", mm / 1000.0)
}

/// Fläche, wenn die Wand einen Raum umschliesst (innen gemessen), in m².
pub fn room_area(pts: &[P2], thick: f64) -> f64 {
    let around: f64 = (0..pts.len()).map(|i| pts[i].dist(pts[(i + 1) % pts.len()])).sum();
    // Innenkante eines Vielecks: Fläche − Umfang·d + 4·d² gilt genau für rechte Winkel
    let d = thick / 2.0;
    ((area(pts) - around * d + 4.0 * d * d) / 1e6).max(0.0)
}

fn dimension(pen: &mut Pen, a: P2, b: P2, off: f64, schema: bool) {
    let d = b - a;
    let l = d.len();
    if l < 1e-9 {
        return;
    }
    let u = d * (1.0 / l);
    let v = p2(-u.y, u.x);
    let (p, q) = (a + v * off, b + v * off);
    pen.weight = 0.15;
    let ext = 1.2 * pen.k * off.signum();
    if off.abs() > 1e-6 {
        pen.poly([a + v * (off * 0.12), p + v * ext], false, false, &[]);
        pen.poly([b + v * (off * 0.12), q + v * ext], false, false, &[]);
    }
    pen.poly([p, q], false, false, &[]);
    let t = turn(u, 45.0) * (1.1 * pen.k);
    pen.weight = 0.35;
    for c in [p, q] {
        pen.poly([c - t, c + t], false, false, &[]);
    }
    let up = upright(d.y.atan2(d.x).to_degrees());
    let text = if schema { format!("{l:.0}") } else { metres(l) };
    pen.write((p + q) * 0.5 + turn(p2(0.0, 1.8) * pen.k, up), 2.0, up, 0.5, VAlign::Middle, &text);
}

fn rank(i: &Item) -> u8 {
    match i.data {
        Data::Wall { .. } => 0,
        Data::Opening { .. } => 1,
        Data::Line { .. } | Data::Circle { .. } => 2,
        Data::Wire(_) => 3,
        Data::Symbol(_) => 4,
        _ => 5,
    }
}

pub fn draw_item(out: &mut Vec<Prim>, i: &Item, scale: f64, schema: bool, numbers: &HashMap<u64, usize>, ends: &HashMap<u64, f64>, look: Look) {
    let mut pen = Pen { out, o: p2(0.0, 0.0), k: scale, layer: i.trade.index(), color: color(i.trade, look), weight: 0.25 };
    match &i.data {
        Data::Symbol(s) => symbol(&mut pen, i.id, s, numbers, look),
        Data::Wire(w) => {
            if !look.client || schema {
                wire(&mut pen, w, ends, look)
            }
        }
        Data::Wall { pts, thick, closed } => {
            pen.color = if look.dark { 0xFF79868B } else { 0xFF8F999D };
            for q in wall_parts(pts, *thick, *closed) {
                pen.poly(q, true, true, &[]);
            }
        }
        Data::Opening { kind, at, rot, width, thick, mirror, flip } => opening(&mut pen, *kind, *at, *rot, (*width, *thick), *mirror, *flip),
        Data::Text { at, rot, height, align, text } => {
            let ha = match align {
                Align::Left => 0.0,
                Align::Center => 0.5,
                Align::Right => 1.0,
            };
            for (n, l) in text.lines().enumerate() {
                let q = *at + turn(p2(0.0, -(n as f64) * height * 1.6 * scale), *rot);
                pen.write(q, *height, *rot, ha, VAlign::Baseline, l);
            }
        }
        Data::Dim { a, b, off } => dimension(&mut pen, *a, *b, *off, schema),
        Data::Line { pts, closed, fill, dash } => {
            pen.poly(pts.iter().copied(), *closed, *fill, if *dash { &[2.0, 1.2] } else { &[] });
        }
        Data::Circle { at, r } => pen.push(Prim {
            kind: Kind::Arc,
            pts: [*at, p2(*r, 0.0), p2(0.0, *r)].into_iter().collect(),
            sweep: std::f64::consts::TAU,
            layer: pen.layer,
            color: pen.color,
            weight: 0.25,
            ..Prim::default()
        }),
    }
}

/// Alle Objekte eines Blatts in Zeichenreihenfolge.
pub fn draw_sheet(p: &Project, n: usize, look: Look) -> Drawing {
    let look = look.of(p);
    let s = &p.sheets[n];
    let numbers = if s.kind == SheetKind::Schema { p.path_numbers() } else { HashMap::new() };
    let ends: HashMap<u64, f64> = s
        .items
        .iter()
        .filter_map(|i| {
            let y = i.symbol()?;
            Some((i.id, symbols::get(&y.key)?.r * y.size * s.scale))
        })
        .collect();
    let mut order: Vec<&Item> = s.items.iter().filter(|i| !s.hidden.contains(&i.trade)).collect();
    order.sort_by_key(|i| rank(i));
    let mut d = Drawing::default();
    for i in order {
        let from = d.prims.len();
        draw_item(&mut d.prims, i, s.scale, s.kind == SheetKind::Schema, &numbers, &ends, look);
        d.spans.push((i.id, from..d.prims.len()));
    }
    d
}

/// Rand des Rahmens und Breite der Spalte mit Plankopf und Legende.
pub const MARGIN: f64 = 8.0;
pub const COLUMN: f64 = 84.0;

/// Papierrahmen, Plankopf und Legende.
pub fn draw_frame(p: &Project, n: usize, look: Look) -> Vec<Prim> {
    let look = look.of(p);
    let s = &p.sheets[n];
    let mut out = Vec::new();
    if !s.frame {
        return out;
    }
    let (w, h) = s.paper_size();
    let ink = if look.dark { 0xFFAEBBC0 } else { 0xFF202628 };
    let faint = if look.dark { 0xFF8B9CA2 } else { 0xFF6A777C };
    let mut pen = Pen { out: &mut out, o: s.origin, k: s.scale, layer: Trade::Note.index(), color: ink, weight: 0.5 };
    pen.rect(MARGIN, MARGIN, w - MARGIN, h - MARGIN, false);
    pen.weight = 0.18;
    let m = &p.meta;
    let page = format!("{} / {}", n + 1, p.sheets.len());
    let scale = if s.kind == SheetKind::Plan { format!("1:{:.0}", s.scale) } else { "–".into() };
    let field = |pen: &mut Pen, x: f64, y: f64, w: f64, name: &'static str, value: &str| {
        pen.color = faint;
        pen.text(x + 1.5, y - 2.0, 1.5, 0.0, look.norm.word(name));
        pen.color = ink;
        pen.text_in(x + 1.5, y - 5.6, 2.3, w - 3.0, value);
    };
    let (x1, y0) = (w - MARGIN, MARGIN);
    if s.kind == SheetKind::Schema {
        // Streifen unten über die ganze Breite
        let total = x1 - MARGIN;
        pen.line(MARGIN, y0 + 16.0, x1, y0 + 16.0);
        let cells = [
            (0.26, ("Projekt", m.title.as_str()), ("Adresse", m.address.as_str())),
            (0.22, ("Inhalt", s.name.as_str()), ("Bauherrschaft", m.client.as_str())),
            (0.22, ("Planer", m.planner.as_str()), ("Gezeichnet", m.drawn.as_str())),
            (0.16, ("Plan-Nr.", m.number.as_str()), ("Datum", m.date.as_str())),
            (0.14, ("Format", s.paper.name()), ("Blatt", page.as_str())),
        ];
        pen.line(MARGIN, y0 + 8.0, x1, y0 + 8.0);
        let mut x = MARGIN;
        for (i, (part, a, b)) in cells.into_iter().enumerate() {
            if i > 0 {
                pen.line(x, y0, x, y0 + 16.0);
            }
            field(&mut pen, x, y0 + 16.0, part * total, a.0, a.1);
            field(&mut pen, x, y0 + 8.0, part * total, b.0, b.1);
            x += part * total;
        }
    } else {
        let x = x1 - COLUMN;
        let top = y0 + 52.0;
        pen.line(x, y0, x, top);
        pen.line(x, top, x1, top);
        pen.text_in(x + 1.5, top - 5.2, 3.6, COLUMN - 3.0, &m.title);
        pen.color = faint;
        pen.text_in(x + 1.5, top - 11.2, 2.2, COLUMN - 3.0, &m.address);
        pen.color = ink;
        let half = COLUMN / 2.0;
        for (r, a, b) in [
            (0, ("Planinhalt", s.name.as_str()), ("Bauherrschaft", m.client.as_str())),
            (1, ("Planer", m.planner.as_str()), ("Plan-Nr.", m.number.as_str())),
        ] {
            let y = y0 + 38.0 - r as f64 * 9.5;
            pen.line(x, y, x1, y);
            field(&mut pen, x, y, half, a.0, a.1);
            field(&mut pen, x + half, y, half, b.0, b.1);
        }
        pen.line(x, y0 + 19.0, x1, y0 + 19.0);
        pen.line(x, y0 + 9.5, x1, y0 + 9.5);
        field(&mut pen, x, y0 + 19.0, half, "Massstab", &scale);
        field(&mut pen, x + half, y0 + 19.0, half, "Datum", &m.date);
        field(&mut pen, x, y0 + 9.5, half, "Gezeichnet", &m.drawn);
        field(&mut pen, x + half, y0 + 9.5, half, "Format / Blatt", &format!("{}   {page}", s.paper.name()));
        pen.line(x + half, y0, x + half, y0 + 38.0);
        if s.legend {
            legend(&mut pen, p, n, look, x, top, h - MARGIN, ink);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn legend(pen: &mut Pen, p: &Project, n: usize, look: Look, x: f64, y0: f64, y1: f64, ink: u32) {
    let s = &p.sheets[n];
    let l = material::legend(s);
    // Ohne Farben sehen gleiche Verlegearten verschiedener Gewerke gleich aus: eine Zeile genügt
    let mut runs = l.runs.clone();
    if p.black() {
        runs.dedup_by_key(|r| r.0);
    }
    let mut rows = l.symbols.len() + if look.client { 0 } else { runs.len() };
    if rows == 0 {
        return;
    }
    let room = y1 - y0 - 14.0;
    // Zwei Spalten, wenn es in einer zu eng wird
    let cols = if rows as f64 * 5.2 > room { 2 } else { 1 };
    let per = rows.div_ceil(cols);
    let step = (room / per as f64).clamp(3.0, 8.0);
    let w = COLUMN / cols as f64;
    let top = y0 + per as f64 * step + 9.0;
    pen.color = ink;
    pen.line(x, top, x + COLUMN, top);
    pen.line(x, y0, x, top);
    pen.text(x + 2.0, top - 4.6, 2.8, 0.0, look.norm.word("Legende"));
    let mut i = 0;
    let mut place = |rows: &mut usize| {
        let (c, r) = (i / per, i % per);
        i += 1;
        *rows -= 1;
        (x + c as f64 * w, top - 9.0 - (r as f64 + 0.5) * step)
    };
    let sign = if cols == 1 { 20.0 } else { 12.0 };
    for (d, label, trade) in &l.symbols {
        let (cx, cy) = place(&mut rows);
        let b = d.bbox;
        let size = ((sign - 3.0) / b.w()).min((step - 1.0) / b.h()).min(1.0);
        let c = b.center() * (size * pen.k);
        pen.color = color(*trade, look);
        pen.shapes(d, pen.at(cx + sign / 2.0, cy) - c, 0.0, false, size);
        pen.color = ink;
        let own = !label.is_empty() && label != d.label && d.key != "app";
        let name = d.title(look.norm);
        let text = if own || d.key == "app" && !label.is_empty() { format!("{name} ({label})") } else { name.to_string() };
        pen.text_in(cx + sign + 1.0, cy, 2.1, w - sign - 2.0, &text);
    }
    if !look.client {
        for (run, trade) in &runs {
            let (cx, cy) = place(&mut rows);
            pen.color = color(*trade, look);
            let keep = std::mem::replace(&mut pen.weight, run.weight());
            let q = [pen.at(cx + 2.0, cy), pen.at(cx + sign - 1.0, cy)];
            pen.poly(q, false, false, run.dash());
            pen.weight = keep;
            pen.color = ink;
            let mut text = look.norm.word(run.name()).to_string();
            if !p.black() {
                text += &format!(" – {}", look.norm.word(trade.name()));
            }
            pen.text_in(cx + sign + 1.0, cy, 2.1, w - sign - 2.0, &text);
        }
    }
}

/// Fläche des Blatts, in der gezeichnet wird (ohne Rahmen und Spalte).
pub fn work_area(s: &Sheet) -> Box2 {
    let (w, h) = s.paper_size();
    let plan = s.kind == SheetKind::Plan;
    let right = if plan && s.frame { MARGIN + COLUMN } else { MARGIN };
    let low = if plan { MARGIN } else { MARGIN + 16.0 };
    let q = |x: f64, y: f64| s.origin + p2(x, y) * s.scale;
    let (a, b) = (q(MARGIN, low), q(w - right, h - MARGIN));
    Box2::new(a.x, a.y, b.x, b.y)
}
