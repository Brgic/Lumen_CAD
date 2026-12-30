//! Zeichenfläche: Ansicht, Fang, Werkzeuge und Auswahl.

use crate::app::{App, Dialog, Side};
use crate::paint::{self, Ink, View};
use crate::theme::{self, *};
use eframe::egui::{self, Align2, Color32, CursorIcon, MouseWheelUnit, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use lumen_arch_gpu::{Look as GpuLook, PlanGpu, Target};
use lumen_cad_core::arch::geom::{Box2, P2, inside, on_segment, p2};
use lumen_cad_core::arch::scene::{Camera, Kind, Prim, Scene};
use lumen_cad_core::arch::snap::{self, Index, SnapType};
use lumen_cad_core::draw::{self, Look, metres, wall_parts, work_area};
use lumen_cad_core::model::*;
use lumen_cad_core::spread::{self, Area};
use lumen_cad_core::{index, symbols};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Symbol,
    Array,
    Wire,
    Wall,
    Room,
    Door,
    Window,
    Text,
    Dim,
    Line,
    Circle,
    Calibrate,
}

/// Worauf verteilt wird.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Room,
    Rect,
    Line,
}

/// Vorschau beim Verteilen: Symbole mit Drehung, Umriss und Angaben.
struct Array {
    spots: Vec<(P2, f64)>,
    outline: Vec<P2>,
    text: String,
}

impl Tool {
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => "Klicken wählt aus, Ziehen verschiebt. Umschalt nimmt dazu, R dreht, Entf löscht. Rechte Taste halten schiebt den Plan.",
            Tool::Symbol => "Klicken setzt das Symbol, an Wänden dreht es sich von selbst. R dreht, S spiegelt, Esc beendet.",
            Tool::Array => "Pfeiltasten ändern die Anzahl. Klicken setzt alle, R dreht, Strg+Z nimmt sie zurück.",
            Tool::Wire => "Von Symbol zu Symbol klicken. Rechtsklick oder Esc beendet.",
            Tool::Wall => "Ecken anklicken oder Länge in Metern tippen und Enter. Rechtsklick beendet, erster Punkt schliesst.",
            Tool::Room => "Zwei Ecken anklicken oder Innenmass tippen, z. B. 4.2 x 3.5, und Enter.",
            Tool::Door => "Auf eine Wand klicken. Die Mausseite bestimmt den Aufschlag, S tauscht den Anschlag.",
            Tool::Window => "Auf eine Wand klicken.",
            Tool::Text => "Stelle anklicken, dann rechts den Text schreiben.",
            Tool::Dim => "Zwei Punkte anklicken, dann die Lage der Masslinie.",
            Tool::Line => "Punkte anklicken. Rechtsklick beendet, erster Punkt schliesst.",
            Tool::Circle => "Mitte und Rand anklicken.",
            Tool::Calibrate => "Zwei Punkte mit bekanntem Abstand anklicken.",
        }
    }
    /// Werkzeuge, bei denen „Gerade“ wirkt.
    fn ortho(self) -> bool {
        matches!(self, Tool::Wire | Tool::Wall | Tool::Dim | Tool::Line | Tool::Calibrate)
    }
}

/// Zeiger nach Fang und Ausrichtung.
#[derive(Clone, Debug)]
pub struct Cursor {
    pub p: P2,
    pub link: Option<u64>,
    pub what: &'static str,
    /// Hilfslinien zu Symbolen auf gleicher Höhe.
    pub guides: Vec<(P2, P2)>,
}

pub enum Drag {
    Move { start: P2, base: Vec<Item>, moved: bool },
    Handle { id: u64, index: usize, moved: bool },
    Box { start: P2 },
}

/// Hinterlegter Plan auf der Grafikkarte.
pub struct Under {
    pub scene: Scene,
    pub index: Index,
    pub layouts: Vec<String>,
    pub gpu: PlanGpu,
    pub target: Option<(Target, egui::TextureId)>,
    pub drawn: Option<(Camera, bool)>,
}

/// Rückseite des Symbols an der Wand: Lage und Drehung.
fn against(d: &symbols::Def, size: f64, scale: f64, wall: P2, normal: P2) -> (P2, f64) {
    let back = -d.bbox.y0 * size * scale;
    let rot = norm(normal.y.atan2(normal.x).to_degrees() - 90.0);
    (wall + normal * back, (rot * 100.0).round() / 100.0)
}

impl App {
    pub fn view(&self) -> View {
        View { cam: self.cam, rect: self.area, ppp: self.ctx.pixels_per_point() }
    }

    fn schema(&self) -> bool {
        self.sheet().kind == SheetKind::Schema
    }

    pub fn look(&self) -> Look {
        Look { dark: self.dark, client: self.client, ..Look::default() }.of(&self.project)
    }

    // ------------------------------------------------------------ Fang

    /// Wandkante in der Nähe: eigene Wände und Linien des hinterlegten Plans.
    /// Bei eigenen Wänden (true) liegt das Freie immer rechts der Richtung a → b.
    fn near_wall(&self, at: P2, r: f64) -> Option<(P2, P2, P2, bool)> {
        let mut best: Option<(f64, P2, P2, P2, bool)> = None;
        let mut check = |a: P2, b: P2, own: bool| {
            let q = on_segment(at, a, b);
            let d = q.dist(at);
            if d <= r && best.as_ref().is_none_or(|x| d < x.0) && a.dist(b) > 1.0 {
                best = Some((d, q, a, b, own));
            }
        };
        for i in &self.sheet().items {
            if let Data::Wall { pts, thick, closed } = &i.data {
                for w in wall_parts(pts, *thick, *closed) {
                    check(w[0], w[1], true);
                    check(w[2], w[3], true);
                }
            }
        }
        if let (Some(u), Some(l)) = (self.sheet().underlay.as_ref().filter(|u| u.visible), &self.under) {
            let zone = Box2::around(u.to_scene(at), r / u.mm_per_unit);
            for n in l.index.query(&l.scene, zone).take(4000) {
                let p = &l.scene.prims[n];
                if !l.scene.layers[p.layer as usize].visible || !matches!(p.kind, Kind::Line | Kind::Fill) || p.dash.is_some() {
                    continue;
                }
                for ring in p.rings() {
                    let n = ring.len();
                    let to = if p.is_ring() { n } else { n.saturating_sub(1) };
                    for i in 0..to {
                        let (a, b) = (u.to_world(ring[i]), u.to_world(ring[(i + 1) % n]));
                        // Kurze Striche sind Möbel, Schraffuren oder Text
                        if a.dist(b) > 250.0 {
                            check(a, b, false);
                        }
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2, b.3, b.4))
    }

    /// Nächstes Symbol, an das eine Leitung anschliesst.
    fn near_symbol(&self, at: P2, r: f64) -> Option<(u64, P2)> {
        let s = self.sheet();
        s.items
            .iter()
            .filter_map(|i| {
                let y = i.symbol()?;
                let d = symbols::get(&y.key)?;
                let c = d.bbox.center();
                let c = y.at + turn(p2(if y.mirror { -c.x } else { c.x }, c.y) * (s.scale * y.size), y.rot);
                let own = d.bbox.size() / 2.0 * s.scale * y.size;
                let dist = at.dist(c).min(at.dist(y.at));
                (dist < own.min(4.0 * s.scale) + r).then_some((dist, i.id, y.at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| (x.1, x.2))
    }

    fn snap_to(&self, raw: P2, reach: f64, ortho: bool) -> Cursor {
        let mut c = Cursor { p: raw, link: None, what: "", guides: Vec::new() };
        let s = self.sheet();
        if self.schema() {
            let g = 2.5;
            let q = p2((raw.x / g).round() * g, (raw.y / g).round() * g);
            c.p = if self.snap { q } else { raw };
        } else {
            if self.tool == Tool::Wire
                && let Some((id, at)) = self.near_symbol(raw, reach * 0.5)
            {
                return Cursor { p: at, link: Some(id), what: "Symbol", guides: Vec::new() };
            }
            if self.snap {
                let mut best = reach;
                let mut test = |p: P2, what: &'static str, c: &mut Cursor| {
                    let d = p.dist(raw);
                    if d < best {
                        best = d;
                        c.p = p;
                        c.what = what;
                    }
                };
                for p in &self.pts {
                    test(*p, "Endpunkt", &mut c);
                }
                for i in &s.items {
                    match &i.data {
                        Data::Wall { pts, thick, closed } => {
                            pts.iter().for_each(|p| test(*p, "Wandachse", &mut c));
                            for w in wall_parts(pts, *thick, *closed) {
                                w.iter().for_each(|p| test(*p, "Ecke", &mut c));
                            }
                        }
                        Data::Line { pts, .. } => pts.iter().for_each(|p| test(*p, "Endpunkt", &mut c)),
                        Data::Dim { a, b, .. } => [a, b].into_iter().for_each(|p| test(*p, "Masspunkt", &mut c)),
                        Data::Circle { at, .. } => test(*at, "Zentrum", &mut c),
                        _ => {}
                    }
                }
                if c.what.is_empty()
                    && let (Some(u), Some(l)) = (s.underlay.as_ref().filter(|u| u.visible), &self.under)
                {
                    let h = snap::find(&l.scene, &l.index, u.to_scene(raw), reach / u.mm_per_unit, []);
                    if h.kind != SnapType::None {
                        c.p = u.to_world(h.p);
                        c.what = h.kind.label();
                    }
                }
            }
        }
        if ortho && let Some(f) = self.pts.last() {
            c.p = if (raw.x - f.x).abs() >= (raw.y - f.y).abs() { p2(c.p.x, f.y) } else { p2(f.x, c.p.y) };
        }
        c
    }

    /// Lage eines Symbols unter dem Zeiger: an der Wand, auf dem Raster oder ausgerichtet auf andere.
    fn seat(&self, d: &symbols::Def, y: &Symbol, raw: P2, reach: f64, free: bool, skip: Option<u64>) -> (P2, f64, Cursor) {
        let s = self.sheet();
        let mut c = Cursor { p: raw, link: None, what: "", guides: Vec::new() };
        if d.schema {
            let g = 5.0;
            if !free {
                c.p = p2((raw.x / g).round() * g, (raw.y / g).round() * g);
            }
            return (c.p, y.rot, c);
        }
        if free || !self.snap {
            return (raw, y.rot, c);
        }
        if d.wall
            && let Some((q, a, b, own)) = self.near_wall(raw, reach * 2.2)
        {
            let u = (b - a) * (1.0 / a.dist(b));
            let mut n = p2(-u.y, u.x);
            if own || (raw - q).dot(n) < 0.0 {
                n = n * -1.0;
            }
            let (at, rot) = against(d, y.size, s.scale, q, n);
            c.p = at;
            c.what = "Wand";
            return (at, rot, c);
        }
        // Gleiche Höhe oder Flucht wie ein anderes Symbol
        let seen = self.cam.view();
        let (mut dx, mut dy) = (reach * 0.6, reach * 0.6);
        let (mut gx, mut gy) = (None, None);
        for o in s.items.iter().filter(|i| Some(i.id) != skip).filter_map(Item::symbol).filter(|o| seen.has(o.at)) {
            let (x, z) = ((o.at.x - raw.x).abs(), (o.at.y - raw.y).abs());
            if x < dx {
                dx = x;
                gx = Some(o.at);
            }
            if z < dy {
                dy = z;
                gy = Some(o.at);
            }
        }
        if let Some(q) = gx {
            c.p.x = q.x;
        }
        if let Some(q) = gy {
            c.p.y = q.y;
        }
        c.guides = [gx, gy].into_iter().flatten().map(|q| (q, c.p)).collect();
        if !c.guides.is_empty() {
            c.what = "Flucht";
        }
        (c.p, y.rot, c)
    }

    /// Türe oder Fenster unter dem Zeiger.
    fn opening(&self, raw: P2, reach: f64) -> Data {
        let kind = if self.tool == Tool::Door { OpeningKind::Door } else { OpeningKind::Window };
        let width = if kind == OpeningKind::Door { self.door } else { self.window };
        let make = |at, a: P2, b: P2, thick| {
            let d = b - a;
            let rot = d.y.atan2(d.x).to_degrees();
            let flip = (raw - at).dot(p2(-d.y, d.x)) < 0.0;
            Data::Opening { kind, at, rot: norm(rot), width, thick, mirror: self.mirror, flip }
        };
        let mut best: Option<(f64, Data)> = None;
        for i in &self.sheet().items {
            if let Data::Wall { pts, thick, closed } = &i.data {
                let n = pts.len();
                for k in 0..if *closed { n } else { n.saturating_sub(1) } {
                    let (a, b) = (pts[k], pts[(k + 1) % n]);
                    let q = on_segment(raw, a, b);
                    let d = q.dist(raw);
                    if d < thick / 2.0 + reach && best.as_ref().is_none_or(|x| d < x.0) {
                        best = Some((d, make(q, a, b, *thick)));
                    }
                }
            }
        }
        if let Some((_, d)) = best {
            return d;
        }
        if let Some((q, a, b, _)) = self.near_wall(raw, reach) {
            let n = (q - raw) * (1.0 / q.dist(raw).max(1e-9));
            return make(q + n * (self.thick / 2.0), a, b, self.thick);
        }
        let (s, c) = self.proto.rot.to_radians().sin_cos();
        make(raw, raw, raw + p2(c, s), self.thick)
    }

    // ------------------------------------------------------------ Treffer

    /// Oberstes Objekt unter dem Punkt.
    pub fn hit(&self, at: P2, r: f64) -> Option<u64> {
        let d = self.drawing.as_ref()?;
        let zone = Box2::around(at, r);
        d.spans
            .iter()
            .rev()
            .find(|(id, span)| {
                let list = &d.prims[span.clone()];
                if list.iter().any(|p| p.bbox.hits(&zone) && touches(p, at, r)) {
                    return true;
                }
                // Symbole auch in den Zwischenräumen
                self.sheet().item(*id).and_then(Item::symbol).and_then(|y| symbols::get(&y.key).map(|d| (y, d))).is_some_and(|(y, d)| {
                    let q = turn(at - y.at, -y.rot) * (1.0 / (self.sheet().scale * y.size));
                    d.bbox.grow(0.2).has(p2(if y.mirror { -q.x } else { q.x }, q.y))
                })
            })
            .map(|(id, _)| *id)
    }

    fn boxed(&self, b: &Box2) -> Vec<u64> {
        let Some(d) = &self.drawing else { return Vec::new() };
        let full = |id: &u64| {
            let mut all = Box2::EMPTY;
            self.sheet().item(*id).into_iter().flat_map(Item::points).for_each(|p| all.add(p));
            !all.is_empty() && b.has(p2(all.x0, all.y0)) && b.has(p2(all.x1, all.y1))
        };
        d.spans.iter().map(|(id, _)| *id).filter(full).collect()
    }

    /// Umriss eines Objekts, so wie es gezeichnet ist.
    pub fn outline(&self, id: u64) -> Option<Box2> {
        let d = self.drawing.as_ref()?;
        let (_, span) = d.spans.iter().find(|s| s.0 == id)?;
        let mut b = Box2::EMPTY;
        d.prims[span.clone()].iter().for_each(|p| b.add_box(&p.bbox));
        (!b.is_empty()).then_some(b)
    }

    // ------------------------------------------------------------ Werkzeuge

    fn click(&mut self, raw: P2, reach: f64) {
        let c = self.cursor.clone().unwrap_or(Cursor { p: raw, link: None, what: "", guides: Vec::new() });
        let same = 1.5 / self.cam.k;
        match self.tool {
            Tool::Select => {}
            Tool::Symbol => {
                let mut y = self.proto.clone();
                y.at = c.p;
                y.rot = self.seat_rot;
                *y.tag_mut(self.sheet().kind) = self.next_names(1).remove(0);
                let trade = self.proto_trade;
                self.edit("", |p, n| p.add(n, trade, Data::Symbol(y)));
            }
            Tool::Door | Tool::Window => {
                let d = self.opening(raw, reach * 3.0);
                self.edit("", |p, n| p.add(n, Trade::Building, d));
            }
            Tool::Text => {
                let id = self.edit("", |p, n| p.add(n, Trade::Note, Data::Text { at: c.p, rot: 0.0, height: 2.5, align: Align::Left, text: "Text".into() }));
                self.use_tool(Tool::Select);
                self.sel = [id].into();
                self.side = Some(Side::Props);
                self.focus_text = true;
            }
            Tool::Array if self.shape == Shape::Room || self.pts.len() == 1 => self.put_array(raw),
            Tool::Circle if self.pts.len() == 1 => {
                let (at, r) = (self.pts[0], self.pts[0].dist(c.p));
                self.pts.clear();
                if r > same {
                    self.edit("", |p, n| p.add(n, Trade::Note, Data::Circle { at, r }));
                }
            }
            Tool::Room if self.pts.len() == 1 => self.room(c.p),
            Tool::Dim if self.pts.len() == 2 => {
                let (a, b) = (self.pts[0], self.pts[1]);
                self.pts.clear();
                let off = offset(a, b, raw);
                self.edit("", |p, n| p.add(n, Trade::Note, Data::Dim { a, b, off }));
            }
            Tool::Calibrate if self.pts.len() == 1 => {
                let d = self.pts[0].dist(c.p);
                let at = self.pts[0];
                self.pts.clear();
                if d > same {
                    self.dialog = Some(Dialog::Calibrate { at, raw: d, text: String::new(), bad: false, fresh: true });
                }
            }
            _ => {
                if self.pts.last().is_some_and(|l| l.dist(c.p) < same) {
                    return;
                }
                let near = 10.0 * self.ctx.pixels_per_point() as f64 / self.cam.k;
                if matches!(self.tool, Tool::Wall | Tool::Line) && self.pts.len() > 2 && self.pts[0].dist(c.p) < near {
                    return self.finish(true);
                }
                self.pts.push(c.p);
                self.links.push(c.link);
                // Eine Leitung endet am Symbol; die nächste beginnt gleich dort
                if self.tool == Tool::Wire && c.link.is_some() && self.pts.len() > 1 {
                    self.finish(false);
                    self.pts.push(c.p);
                    self.links.push(c.link);
                }
            }
        }
    }

    pub fn start_array(&mut self) {
        // Wandapparate verteilt man selten; aus der Werkzeugleiste beginnt es mit Spots
        if self.tool != Tool::Symbol && symbols::get(&self.proto.key).is_none_or(|d| d.wall || d.schema) {
            self.pick("spot");
        }
        self.group = symbols::get(&self.proto.key).map_or("", |d| d.group).into();
        self.use_tool(Tool::Array);
        self.side = Some(Side::Props);
    }

    /// Lange Kanten rund um den Punkt: eigene Wände und der hinterlegte Plan.
    fn walls_around(&self, at: P2) -> Vec<(P2, P2)> {
        const SHORT: f64 = 800.0;
        let mut out = Vec::new();
        for i in &self.sheet().items {
            if let Data::Wall { pts, thick, closed } = &i.data {
                for w in wall_parts(pts, *thick, *closed) {
                    out.extend([(w[0], w[1]), (w[2], w[3])]);
                }
            }
        }
        if let (Some(u), Some(l)) = (self.sheet().underlay.as_ref().filter(|u| u.visible), &self.under) {
            let zone = Box2::around(u.to_scene(at), 40_000.0 / u.mm_per_unit);
            for n in l.index.query(&l.scene, zone) {
                let p = &l.scene.prims[n];
                if !l.scene.layers[p.layer as usize].visible || !matches!(p.kind, Kind::Line | Kind::Fill) || p.dash.is_some() || p.bbox.size() * u.mm_per_unit < SHORT {
                    continue;
                }
                for r in p.rings() {
                    let n = r.len();
                    let to = if p.is_ring() { n } else { n.saturating_sub(1) };
                    out.extend((0..to).map(|i| (u.to_world(r[i]), u.to_world(r[(i + 1) % n]))).filter(|e| e.0.dist(e.1) >= SHORT));
                }
            }
        }
        out
    }

    /// Verteilung unter dem Zeiger nach den Angaben rechts.
    fn array(&self, raw: P2) -> Option<Array> {
        let to = self.cursor.as_ref().map_or(raw, |c| c.p);
        let turned = self.proto.rot;
        let m = |v: f64| metres(v);
        // tatsächlicher Abstand und Rand aus den Lagen
        let facts = |x: &[f64], len: f64| (x.get(1).map(|b| b - x[0]), x[0].min(len - x[x.len() - 1]));
        if self.shape == Shape::Line {
            let a = *self.pts.first()?;
            let (d, l) = (to - a, to.dist(a));
            if l < 1.0 {
                return None;
            }
            let u = d * (1.0 / l);
            let x = self.spread.line(l);
            let angle = norm(u.y.atan2(u.x).to_degrees() + turned);
            // Wandapparate stehen mit dem Rücken an der Linie
            let def = symbols::get(&self.proto.key)?;
            let back = if def.wall { -def.bbox.y0 * self.proto.size * self.sheet().scale } else { 0.0 };
            let out = turn(p2(0.0, back), angle);
            let (pitch, edge) = facts(&x, l);
            let text = format!("{} Stück{}   Rand {} m", x.len(), pitch.map_or(String::new(), |p| format!("   Abstand {} m", m(p))), m(edge));
            return Some(Array { spots: x.iter().map(|x| (a + u * *x + out, angle)).collect(), outline: vec![a, to], text });
        }
        let area = if self.shape == Shape::Room {
            spread::room(raw, &self.walls_around(raw))?
        } else {
            let a = *self.pts.first()?;
            Area { o: p2(a.x.min(to.x), a.y.min(to.y)), u: p2(1.0, 0.0), w: (a.x - to.x).abs(), h: (a.y - to.y).abs() }
        };
        if area.w < 1.0 || area.h < 1.0 {
            return None;
        }
        let (pts, cols, rows) = area.points(&self.spread);
        let (xs, ys) = self.spread.grid(area.w, area.h);
        let ((dx, ex), (dy, ey)) = (facts(&xs, area.w), facts(&ys, area.h));
        let pitch = match (dx, dy) {
            (Some(x), Some(y)) => format!("   Raster {} × {} m", m(x), m(y)),
            (Some(d), None) | (None, Some(d)) => format!("   Abstand {} m", m(d)),
            _ => String::new(),
        };
        let angle = norm(area.u.y.atan2(area.u.x).to_degrees() + turned);
        Some(Array {
            spots: pts.into_iter().map(|p| (p, angle)).collect(),
            outline: area.corners().to_vec(),
            text: format!("{cols} × {rows} = {} Stück{pitch}   Rand {} / {} m", cols * rows, m(ex), m(ey)),
        })
    }

    /// Bezeichnungen der Verteilung in Leserichtung, auch wenn die Leitung hin und her läuft.
    fn spot_names(&self, spots: &[(P2, f64)]) -> Vec<String> {
        let mut names = vec![String::new(); spots.len()];
        let pts: Vec<P2> = spots.iter().map(|s| s.0).collect();
        let deg = spots.first().map_or(0.0, |s| s.1 - self.proto.rot);
        for (i, t) in index::order(&pts, deg, 50.0).into_iter().zip(self.next_names(spots.len())) {
            names[i] = t;
        }
        names
    }

    fn put_array(&mut self, raw: P2) {
        let Some(a) = self.array(raw) else { return };
        self.pts.clear();
        self.links.clear();
        let (proto, trade, chain) = (self.proto.clone(), self.proto_trade, self.chain);
        let (wire, wire_trade) = (Wire { bulge: 0.0, ..self.wire.clone() }, self.wire_trade);
        let count = a.spots.len();
        let names = self.spot_names(&a.spots);
        self.edit("", |p, n| {
            let mut last: Option<(u64, P2)> = None;
            for ((at, rot), name) in a.spots.into_iter().zip(names) {
                let id = p.add(n, trade, Data::Symbol(Symbol { at, rot, name, ..proto.clone() }));
                if let (true, Some((from, q))) = (chain, last) {
                    p.add(n, wire_trade, Data::Wire(Wire { pts: vec![q, at], from: Some(from), to: Some(id), ..wire.clone() }));
                }
                last = Some((id, at));
            }
        });
        self.toast(format!("{count} Stück gesetzt. Strg+Z nimmt sie zurück."));
    }

    /// Ausgewählte Symbole in eine Reihe mit gleichen Abständen rücken.
    pub fn even_out(&mut self) {
        let l: Vec<(u64, P2)> = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).filter_map(|i| Some((i.id, i.symbol()?.at))).collect();
        let to = spread::even(&l.iter().map(|x| x.1).collect::<Vec<_>>());
        self.edit("", |p, n| {
            for ((id, _), q) in l.iter().zip(to) {
                if let Some(Item { data: Data::Symbol(s), .. }) = p.sheets[n].item_mut(*id) {
                    s.at = q;
                }
            }
        });
    }

    fn room(&mut self, to: P2) {
        let a = self.pts[0];
        self.pts.clear();
        let t = self.thick / 2.0;
        let (x0, x1, y0, y1) = (a.x.min(to.x) - t, a.x.max(to.x) + t, a.y.min(to.y) - t, a.y.max(to.y) + t);
        if x1 - x0 < self.thick * 2.0 || y1 - y0 < self.thick * 2.0 {
            return;
        }
        let thick = self.thick;
        self.edit("", |p, n| {
            p.add(n, Trade::Building, Data::Wall { pts: vec![p2(x0, y0), p2(x1, y0), p2(x1, y1), p2(x0, y1)], thick, closed: true })
        });
    }

    /// Beendet den laufenden Linienzug.
    pub fn finish(&mut self, close: bool) {
        let (pts, links) = (std::mem::take(&mut self.pts), std::mem::take(&mut self.links));
        self.typed.clear();
        if pts.len() < 2 {
            return;
        }
        match self.tool {
            Tool::Wire => {
                let mut w = self.wire.clone();
                (w.from, w.to) = (links[0], links[links.len() - 1]);
                if pts.len() > 2 {
                    w.bulge = 0.0;
                }
                if self.schema() {
                    (w.run, w.bulge, w.from, w.to) = (Run::Plain, 0.0, None, None);
                }
                w.pts = pts;
                let trade = self.wire_trade;
                self.edit("", |p, n| p.add(n, trade, Data::Wire(w)));
            }
            Tool::Wall => {
                let thick = self.thick;
                self.edit("", |p, n| p.add(n, Trade::Building, Data::Wall { pts, thick, closed: close }));
            }
            Tool::Line => {
                self.edit("", |p, n| p.add(n, Trade::Note, Data::Line { pts, closed: close, fill: false, dash: false }));
            }
            _ => {}
        }
    }

    /// Getippte Länge (m) in Richtung des Zeigers, beim Raum „a x b“.
    pub fn enter(&mut self) {
        let text = std::mem::take(&mut self.typed).replace(',', ".").to_lowercase().replace('*', "x");
        let k = if self.schema() { 1.0 } else { 1000.0 };
        let v: Vec<f64> = text.split('x').filter_map(|t| t.trim().parse().ok()).filter(|v: &f64| *v > 0.0 && v.is_finite()).collect();
        let Some(last) = self.pts.last().copied() else { return };
        let to = self.cursor.as_ref().map_or(last + p2(1.0, 0.0), |c| c.p);
        if self.tool == Tool::Room && v.len() == 2 {
            let sign = |d: f64| if d < 0.0 { -1.0 } else { 1.0 };
            return self.room(last + p2(v[0] * k * sign(to.x - last.x), v[1] * k * sign(to.y - last.y)));
        }
        if v.len() == 1 && to.dist(last) > 1e-9 && matches!(self.tool, Tool::Wall | Tool::Line | Tool::Wire) {
            self.pts.push(last + (to - last) * (v[0] * k / to.dist(last)));
            self.links.push(None);
        } else if text.is_empty() {
            self.finish(false);
        }
    }

    /// Alles auf dem Blatt zeigen.
    pub fn fit_box(&self) -> Box2 {
        let mut b = if self.sheet().frame { self.sheet().page() } else { Box2::EMPTY };
        if let Some(d) = &self.drawing {
            d.prims.iter().for_each(|p| b.add_box(&p.bbox));
        }
        if b.is_empty() { self.sheet().page() } else { b }
    }

    // ------------------------------------------------------------ Zeichenfläche

    pub fn canvas(&mut self, ui: &mut Ui) {
        self.refresh();
        let ppp = ui.ctx().pixels_per_point();
        let snap = |v: f32| (v * ppp).round() / ppp;
        let full = ui.available_rect_before_wrap();
        let rect = Rect::from_min_max(pos2(snap(full.min.x), snap(full.min.y)), pos2(snap(full.max.x), snap(full.max.y)));
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let size = (rect.size() * ppp).round();
        if size.x < 2.0 || size.y < 2.0 {
            return;
        }
        self.area = rect;
        (self.cam.w, self.cam.h) = (size.x as f64, size.y as f64);
        if !self.fitted {
            self.cam = Camera::fit(&self.fit_box(), self.cam.w, self.cam.h, 24.0 * ppp as f64);
            self.fitted = true;
        }
        let dp = ppp as f64;
        let reach = 12.0 * dp / self.cam.k;
        let shift = ui.input(|i| i.modifiers.shift);

        // Rechte oder mittlere Taste schiebt den Plan, auf dem Touchpad Leertaste und linke Taste.
        // Ein Rechtsklick ohne Bewegung beendet weiterhin das Werkzeug.
        let space = ui.input(|i| i.key_down(egui::Key::Space));
        let left = resp.dragged_by(PointerButton::Primary) && (space && self.drag.is_none() || self.tool != Tool::Select);
        let pan = resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) || left;
        if pan {
            let d = resp.drag_delta() * ppp;
            self.cam.x -= d.x as f64 / self.cam.k;
            self.cam.y += d.y as f64 / self.cam.k;
        }
        if resp.double_clicked_by(PointerButton::Middle) {
            self.fitted = false;
        }
        let over = resp.hover_pos();
        if let Some(p) = over {
            self.zoom(ui, p);
        }

        let raw = over.or(resp.interact_pointer_pos()).map(|p| self.view().world(p));
        self.pointer = raw;
        self.cursor = None;
        if let Some(raw) = raw {
            match self.tool {
                // Beim Schieben mit der Leertaste nichts auswählen oder verrücken
                Tool::Select if space && self.drag.is_none() => {}
                Tool::Select => self.select(ui, &resp, raw, reach, shift),
                Tool::Symbol => {
                    if let Some(d) = symbols::get(&self.proto.key) {
                        let (_, rot, c) = self.seat(d, &self.proto, raw, reach, shift, None);
                        self.seat_rot = rot;
                        self.cursor = Some(c);
                    }
                }
                Tool::Dim if self.pts.len() == 2 => {}
                Tool::Array if self.shape == Shape::Room => {}
                Tool::Array => self.cursor = Some(self.snap_to(raw, reach, self.shape == Shape::Line && self.ortho != shift)),
                _ => self.cursor = Some(self.snap_to(raw, reach, self.tool.ortho() && self.ortho != shift)),
            }
            if resp.clicked() && self.tool != Tool::Select {
                self.click(raw, reach);
            }
            if resp.double_clicked() && matches!(self.tool, Tool::Wire | Tool::Wall | Tool::Line) {
                self.finish(false);
            }
            if resp.secondary_clicked() {
                if self.pts.is_empty() {
                    self.use_tool(Tool::Select);
                } else {
                    self.finish(false);
                    self.pts.clear();
                    self.links.clear();
                }
            }
        }
        if over.is_some() {
            let c = match self.tool {
                _ if pan => CursorIcon::Grabbing,
                _ if space => CursorIcon::Grab,
                Tool::Select if matches!(self.drag, Some(Drag::Move { .. } | Drag::Handle { .. })) => CursorIcon::Move,
                Tool::Select => CursorIcon::Default,
                Tool::Symbol => CursorIcon::None,
                _ => CursorIcon::Crosshair,
            };
            ui.ctx().set_cursor_icon(c);
        }
        self.refresh();
        self.show(ui, raw, reach);
    }

    fn zoom(&mut self, ui: &Ui, p: Pos2) {
        let mut log = 0.0;
        let dt = ui.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => log += delta.y as f64 * 0.0045,
                    egui::Event::MouseWheel { delta, .. } => self.wheel += delta.y as f64 * 1.25f64.ln(),
                    egui::Event::Zoom(z) => log += (*z as f64).ln(),
                    _ => {}
                }
            }
            i.stable_dt.min(0.1) as f64
        });
        if self.wheel != 0.0 {
            // Eine Raste zoomt um ein Viertel, über wenige Bilder verteilt
            let part = if self.wheel.abs() < 0.004 { self.wheel } else { self.wheel * (1.0 - (-dt / 0.035).exp()) };
            self.wheel -= part;
            log += part;
            ui.ctx().request_repaint();
        }
        if log != 0.0 {
            let fit = Camera::fit(&self.sheet().page(), self.cam.w, self.cam.h, 0.0).k;
            let d = (p - self.area.min) * ui.ctx().pixels_per_point();
            self.cam.zoom(log.exp(), d.x as f64, d.y as f64, fit / 20.0, fit * 400.0);
        }
    }

    // ------------------------------------------------------------ Auswahl

    /// Anfasspunkte des einzigen ausgewählten Objekts.
    fn handles(&self) -> Option<(u64, Vec<P2>)> {
        let [id] = self.sel.iter().copied().collect::<Vec<_>>()[..] else { return None };
        let i = self.sheet().item(id)?;
        match &i.data {
            Data::Wire(_) | Data::Wall { .. } | Data::Line { .. } | Data::Dim { .. } => Some((id, i.points())),
            _ => None,
        }
    }

    fn select(&mut self, ui: &Ui, resp: &egui::Response, raw: P2, reach: f64, shift: bool) {
        let grab = reach * 0.6;
        if resp.drag_started_by(PointerButton::Primary) {
            // Der Zeiger hat sich seit dem Drücken schon bewegt
            let start = ui.input(|i| i.pointer.press_origin()).map_or(raw, |p| self.view().world(p));
            let handle = self.handles().and_then(|(id, l)| Some((id, l.iter().position(|p| p.dist(start) < grab)?)));
            self.drag = Some(if let Some((id, index)) = handle {
                Drag::Handle { id, index, moved: false }
            } else if let Some(id) = self.hit(start, grab) {
                if !self.sel.contains(&id) {
                    if !shift {
                        self.sel.clear();
                    }
                    self.sel.insert(id);
                }
                let base = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).cloned().collect();
                Drag::Move { start, base, moved: false }
            } else {
                Drag::Box { start }
            });
        }
        match self.drag.take() {
            Some(Drag::Move { start, base, moved }) => {
                self.shift_items(&base, start, raw, reach, !moved);
                if resp.dragged_by(PointerButton::Primary) {
                    self.drag = Some(Drag::Move { start, base, moved: true });
                }
            }
            Some(Drag::Handle { id, index, moved }) => {
                let like = if matches!(self.sheet().item(id).map(|i| &i.data), Some(Data::Wire(_))) { Tool::Wire } else { Tool::Line };
                let tool = std::mem::replace(&mut self.tool, like);
                let c = self.snap_to(raw, reach, false);
                self.tool = tool;
                self.edit_step(!moved, |p, n| {
                    if let Some(i) = p.sheets[n].item_mut(id) {
                        if let Some(q) = i.points_mut().into_iter().nth(index) {
                            *q = c.p;
                        }
                        if let Data::Wire(w) = &mut i.data {
                            if index == 0 {
                                w.from = c.link;
                            } else if index + 1 == w.pts.len() {
                                w.to = c.link;
                            }
                        }
                    }
                });
                self.cursor = Some(c);
                if resp.dragged_by(PointerButton::Primary) {
                    self.drag = Some(Drag::Handle { id, index, moved: true });
                }
            }
            Some(Drag::Box { start }) => {
                if resp.dragged_by(PointerButton::Primary) {
                    self.drag = Some(Drag::Box { start });
                } else {
                    let l = self.boxed(&Box2::of(&[start, raw]));
                    if !shift {
                        self.sel.clear();
                    }
                    self.sel.extend(l);
                }
            }
            None => {}
        }
        if resp.clicked() {
            let id = self.hit(raw, grab);
            if shift {
                if let Some(id) = id
                    && !self.sel.remove(&id)
                {
                    self.sel.insert(id);
                }
            } else {
                self.sel = id.into_iter().collect();
            }
            if !self.sel.is_empty() && self.side != Some(Side::Layers) {
                self.side = Some(Side::Props);
            }
        }
    }

    fn shift_items(&mut self, base: &[Item], start: P2, raw: P2, reach: f64, first: bool) {
        let mut d = raw - start;
        let mut rot = None;
        if let [Item { id, data: Data::Symbol(y), .. }] = base
            && let Some(def) = symbols::get(&y.key)
        {
            // Einzelnes Symbol: sucht sich Wand, Raster oder Flucht selbst
            let probe = if def.wall && !def.schema { raw } else { y.at + d };
            let (at, r, c) = self.seat(def, y, probe, reach, false, Some(*id));
            d = if c.what == "Wand" || def.schema || !def.wall { at - y.at } else { d };
            rot = (c.what == "Wand").then_some(r);
            self.cursor = Some(c);
        } else if self.schema() {
            d = p2((d.x / 2.5).round() * 2.5, (d.y / 2.5).round() * 2.5);
        }
        let base = base.to_vec();
        self.edit_step(first, |p, n| {
            for mut b in base {
                for q in b.points_mut() {
                    *q = *q + d;
                }
                if let (Some(r), Data::Symbol(y)) = (rot, &mut b.data) {
                    y.rot = r;
                }
                if let Some(i) = p.sheets[n].item_mut(b.id) {
                    *i = b;
                }
            }
        });
    }

    // ------------------------------------------------------------ Bild

    fn show(&mut self, ui: &Ui, raw: Option<P2>, reach: f64) {
        let v = self.view();
        let g = ui.painter_at(v.rect);
        let paper = if self.dark { Color32::from_rgb(11, 14, 16) } else { Color32::WHITE };
        g.rect_filled(v.rect, 0.0, paper);
        self.underlay(&g, &v);
        let scale = self.sheet().scale;
        let ink = Ink { scale, dark: self.dark, paper, tint: None, wider: 0.0 };
        if let Some(d) = &self.drawing {
            paint::prims(&g, &v, &d.prims, &ink);
        }
        // Um das Papier herum abdunkeln
        if self.sheet().frame {
            let page = self.sheet().page();
            let r = Rect::from_two_pos(v.to(p2(page.x0, page.y1)), v.to(p2(page.x1, page.y0)));
            let shade = if self.dark { Color32::from_black_alpha(90) } else { Color32::from_rgba_unmultiplied(0x30, 0x40, 0x46, 46) };
            let (o, i) = (v.rect, r.intersect(v.rect));
            if i.is_positive() {
                for q in [
                    Rect::from_min_max(o.min, pos2(o.max.x, i.min.y)),
                    Rect::from_min_max(pos2(o.min.x, i.max.y), o.max),
                    Rect::from_min_max(pos2(o.min.x, i.min.y), pos2(i.min.x, i.max.y)),
                    Rect::from_min_max(pos2(i.max.x, i.min.y), pos2(o.max.x, i.max.y)),
                ] {
                    g.rect_filled(q, 0.0, shade);
                }
            } else {
                g.rect_filled(o, 0.0, shade);
            }
            if let Some(b) = lumen_cad_core::pdf::column(&self.frame, self.sheet()) {
                g.rect_filled(Rect::from_two_pos(v.to(p2(b.x0, b.y1)), v.to(p2(b.x1, b.y0))), 0.0, paper);
            }
            paint::prims(&g, &v, &self.frame, &ink);
        }
        self.overlay(&g, &v, raw, reach);
        if self.sheet().items.is_empty() && self.sheet().underlay.is_none() && self.pts.is_empty() {
            let b = work_area(self.sheet());
            let c = v.to(b.center());
            let color = if self.dark { FAINT } else { Color32::from_rgb(0x6A, 0x77, 0x7C) };
            let (a, t) = if self.schema() {
                ("Leeres Schema", "Links einen Strompfad anklicken oder Symbole setzen")
            } else {
                ("Leerer Plan", "Architektenplan ins Fenster ziehen (DWG, DXF, PDF, Bild) oder mit „Raum“ selbst zeichnen")
            };
            g.text(c - vec2(0.0, 14.0), Align2::CENTER_CENTER, a, medium(19.0), color);
            g.text(c + vec2(0.0, 12.0), Align2::CENTER_CENTER, t, regular(14.0), color);
        }
    }

    fn underlay(&mut self, g: &egui::Painter, v: &View) {
        let Some(u) = self.project.sheets[self.at].underlay.clone().filter(|u| u.visible) else { return };
        let Some(l) = &mut self.under else { return };
        let (w, h) = (v.cam.w as u32, v.cam.h as u32);
        let q = u.to_scene(p2(v.cam.x, v.cam.y));
        let cam = Camera { x: q.x, y: q.y, k: v.cam.k * u.mm_per_unit, w: v.cam.w, h: v.cam.h };
        if l.target.as_ref().is_none_or(|t| t.0.size != (w, h)) {
            let t = self.painter.target(w, h);
            let mut r = self.render.renderer.write();
            use lumen_arch_gpu::wgpu::FilterMode::Linear;
            let id = match l.target.take() {
                Some((_, id)) => {
                    r.update_egui_texture_from_wgpu_texture(&self.render.device, &t.view, Linear, id);
                    id
                }
                None => r.register_native_texture(&self.render.device, &t.view, Linear),
            };
            l.target = Some((t, id));
            l.drawn = None;
        }
        let Some((t, id)) = &l.target else { return };
        if l.drawn != Some((cam, self.dark)) {
            self.painter.draw(&mut l.gpu, &l.scene, &cam, &GpuLook { dark: self.dark, weights: false, dp: v.ppp }, t);
            l.drawn = Some((cam, self.dark));
        }
        g.image(*id, v.rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }

    fn ghost(&self, raw: P2, reach: f64) -> Option<(Trade, Data)> {
        let c = self.cursor.as_ref();
        let to = c.map_or(raw, |c| c.p);
        Some(match self.tool {
            Tool::Symbol => (self.proto_trade, {
                let mut y = Symbol { at: to, rot: self.seat_rot, ..self.proto.clone() };
                *y.tag_mut(self.sheet().kind) = self.next_names(1).remove(0);
                Data::Symbol(y)
            }),
            Tool::Door | Tool::Window => (Trade::Building, self.opening(raw, reach * 3.0)),
            Tool::Wire if !self.pts.is_empty() => {
                let mut w = self.wire.clone();
                w.pts = self.pts.iter().copied().chain([to]).collect();
                if w.pts.len() > 2 || self.schema() {
                    w.bulge = 0.0;
                }
                if self.schema() {
                    w.run = Run::Plain;
                }
                (self.wire_trade, Data::Wire(w))
            }
            Tool::Wall if !self.pts.is_empty() => {
                (Trade::Building, Data::Wall { pts: self.pts.iter().copied().chain([to]).collect(), thick: self.thick, closed: false })
            }
            Tool::Room if !self.pts.is_empty() => {
                let (a, t) = (self.pts[0], self.thick / 2.0);
                let (x0, x1, y0, y1) = (a.x.min(to.x) - t, a.x.max(to.x) + t, a.y.min(to.y) - t, a.y.max(to.y) + t);
                (Trade::Building, Data::Wall { pts: vec![p2(x0, y0), p2(x1, y0), p2(x1, y1), p2(x0, y1)], thick: self.thick, closed: true })
            }
            Tool::Line | Tool::Calibrate if !self.pts.is_empty() => {
                (Trade::Note, Data::Line { pts: self.pts.iter().copied().chain([to]).collect(), closed: false, fill: false, dash: false })
            }
            Tool::Circle if !self.pts.is_empty() => (Trade::Note, Data::Circle { at: self.pts[0], r: self.pts[0].dist(to).max(1e-6) }),
            Tool::Dim if self.pts.len() == 1 => (Trade::Note, Data::Dim { a: self.pts[0], b: to, off: 0.0 }),
            Tool::Dim if self.pts.len() == 2 => (Trade::Note, Data::Dim { a: self.pts[0], b: self.pts[1], off: offset(self.pts[0], self.pts[1], raw) }),
            _ => return None,
        })
    }

    fn overlay(&mut self, g: &egui::Painter, v: &View, raw: Option<P2>, reach: f64) {
        let accent = if self.dark { ACCENT } else { ACCENT_LIGHT };
        let warn = if self.dark { WARN } else { WARN_LIGHT };
        let scale = self.sheet().scale;
        let paper = if self.dark { Color32::from_rgb(11, 14, 16) } else { Color32::WHITE };
        let around = |b: Box2| Rect::from_two_pos(v.to(p2(b.x0, b.y1)), v.to(p2(b.x1, b.y0))).expand(4.0);
        // Auswahl
        if let Some(d) = &self.drawing {
            let ink = Ink { scale, dark: self.dark, paper, tint: Some(accent.gamma_multiply(0.35)), wider: 5.0 };
            for (_, span) in d.spans.iter().filter(|s| self.sel.contains(&s.0)) {
                paint::prims(g, v, d.prims[span.clone()].iter().filter(|p| p.kind != Kind::Text && p.kind != Kind::Fill), &ink);
            }
        }
        for id in &self.sel {
            if let Some(b) = self.outline(*id) {
                g.rect_stroke(around(b), 4.0, Stroke::new(1.0, accent), StrokeKind::Outside);
            }
        }
        if let Some((_, l)) = self.handles().filter(|_| self.tool == Tool::Select) {
            for p in l {
                g.circle(v.to(p), 5.0, paper, Stroke::new(2.0, accent));
            }
        }
        let Some(raw) = raw else { return };
        if self.tool == Tool::Select && self.drag.is_none() {
            if let Some(id) = self.hit(raw, reach * 0.6).filter(|i| !self.sel.contains(i))
                && let Some(b) = self.outline(id)
            {
                g.rect_stroke(around(b), 4.0, Stroke::new(1.0, accent.gamma_multiply(0.6)), StrokeKind::Outside);
            }
        }
        if let Some(Drag::Box { start }) = &self.drag {
            let r = Rect::from_two_pos(v.to(*start), v.to(raw));
            g.rect(r, 0.0, accent.gamma_multiply(0.12), Stroke::new(1.0, accent), StrokeKind::Inside);
        }
        if self.tool == Tool::Array {
            match self.array(raw) {
                Some(a) => {
                    let mut l: Vec<Pos2> = a.outline.iter().map(|p| v.to(*p)).collect();
                    l.push(l[0]);
                    g.extend(egui::Shape::dashed_line(&l, Stroke::new(1.5, accent), 7.0, 5.0));
                    let mut list: Vec<Prim> = Vec::new();
                    let names = self.spot_names(&a.spots);
                    for ((at, rot), name) in a.spots.into_iter().zip(names) {
                        let data = Data::Symbol(Symbol { at, rot, name, ..self.proto.clone() });
                        draw::draw_item(&mut list, &Item { id: 0, trade: self.proto_trade, data }, scale, false, &HashMap::new(), &HashMap::new(), self.look());
                    }
                    paint::prims(g, v, &list, &Ink { scale, dark: self.dark, paper, tint: None, wider: 0.4 });
                    // Über der Fläche, damit das Schildchen keine Leuchte verdeckt
                    let b = Rect::from_points(&l);
                    let at = pos2(b.min.x.max(v.rect.min.x + 8.0), (b.min.y - 32.0).max(v.rect.min.y + 8.0));
                    pill(g, at, &a.text, accent);
                }
                None if self.shape == Shape::Room => pill(g, v.to(raw) + vec2(16.0, 26.0), "Kein Raum erkannt. Rechts „Rechteck“ wählen", warn),
                None => {}
            }
        }
        // Vorschau unter dem Zeiger
        if let Some((trade, data)) = self.ghost(raw, reach) {
            let label = self.measure(&data);
            let mut list: Vec<Prim> = Vec::new();
            let item = Item { id: 0, trade, data };
            let ends: HashMap<u64, f64> = HashMap::new();
            draw::draw_item(&mut list, &item, scale, self.schema(), &HashMap::new(), &ends, self.look());
            let tint = matches!(self.tool, Tool::Line | Tool::Calibrate | Tool::Circle).then_some(accent);
            paint::prims(g, v, &list, &Ink { scale, dark: self.dark, paper, tint, wider: 0.4 });
            if let Some(t) = label {
                let t = if self.typed.is_empty() { t } else { format!("{} m, Enter", self.typed) };
                pill(g, v.to(raw) + vec2(16.0, 26.0), &t, accent);
            }
        }
        if let Some(c) = &self.cursor {
            for (a, b) in &c.guides {
                g.extend(egui::Shape::dashed_line(&[v.to(*a), v.to(*b)], Stroke::new(1.0, warn), 5.0, 4.0));
            }
            if !c.what.is_empty() && self.tool != Tool::Symbol && self.tool != Tool::Select {
                let p = v.to(c.p);
                if c.link.is_some() {
                    g.circle_stroke(p, 11.0, Stroke::new(2.0, warn));
                } else {
                    g.rect_stroke(Rect::from_center_size(p, vec2(11.0, 11.0)), 0.0, Stroke::new(2.0, warn), StrokeKind::Middle);
                }
                g.text(p + vec2(12.0, -12.0), Align2::LEFT_BOTTOM, c.what, regular(12.0), warn);
            }
        }
    }

    /// Mass des Laufenden für das Schildchen am Zeiger.
    fn measure(&self, d: &Data) -> Option<String> {
        let unit = |l: f64| if self.schema() { format!("{l:.0} mm") } else { format!("{} m", metres(l)) };
        match d {
            Data::Wall { pts, thick, closed: true } => {
                let (a, b) = (pts[0].dist(pts[1]) - thick, pts[1].dist(pts[2]) - thick);
                Some(format!("{} × {} m   {:.1} m²", metres(a), metres(b), a * b / 1e6))
            }
            Data::Wall { pts, .. } | Data::Line { pts, .. } => pts.windows(2).last().map(|w| unit(w[0].dist(w[1]))),
            Data::Wire(w) if !self.schema() => Some(unit(lumen_cad_core::arch::geom::length(&draw::wire_path(w), false))),
            Data::Circle { r, .. } => Some(format!("r {}", unit(*r))),
            _ => None,
        }
    }
}

/// Abstand der Masslinie von den Messpunkten, mit Vorzeichen.
fn offset(a: P2, b: P2, at: P2) -> f64 {
    let d = b - a;
    d.cross(at - a) / d.len().max(1e-9)
}

fn touches(p: &Prim, at: P2, r: f64) -> bool {
    match p.kind {
        Kind::Text => p.bbox.has(at),
        Kind::Fill => inside(p.rings(), at) || p.rings().any(|q| (0..q.len()).any(|i| on_segment(at, q[i], q[(i + 1) % q.len()]).dist(at) < r)),
        _ => {
            let l = p.flatten(48);
            l.windows(2).any(|w| on_segment(at, w[0], w[1]).dist(at) < r) || (p.closed && on_segment(at, l[0], l[l.len() - 1]).dist(at) < r)
        }
    }
}

fn pill(g: &egui::Painter, at: Pos2, text: &str, color: Color32) {
    let t = g.layout_no_wrap(text.to_string(), theme::medium(13.0), Color32::WHITE);
    let r = Rect::from_min_size(at, t.size() + vec2(18.0, 8.0));
    g.rect(r, 12.0, Color32::from_rgb(0x08, 0x13, 0x15), Stroke::new(1.0, color), StrokeKind::Inside);
    g.galley(r.min + vec2(9.0, 4.0), t, Color32::WHITE);
}
