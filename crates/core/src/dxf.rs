//! DXF für andere CAD-Programme: Symbole als Blöcke, jedes Gewerk auf eigener Ebene, Einheit Millimeter.

use crate::draw::{Look, Pen, draw_frame, draw_sheet};
use crate::import;
use crate::model::*;
use crate::store::Blobs;
use crate::symbols;
use acadrust::entities::*;
use acadrust::tables::{BlockRecord, Layer, LineType, LineTypeElement, TableEntry};
use acadrust::types::{Color, Handle, LineWeight, Vector3};
use acadrust::{CadDocument, DxfVersion, DxfWriter};
use lumen_arch_core::geom::{P2, p2};
use lumen_arch_core::scene::{BG, FG, Kind, Prim, VAlign, text_width};
use std::collections::HashMap;
use std::f64::consts::TAU;

struct Out {
    doc: CadDocument,
    types: HashMap<String, String>,
    blocks: HashMap<&'static str, String>,
}

fn v3(p: P2) -> Vector3 {
    Vector3 { x: p.x, y: p.y, z: 0.0 }
}

fn rgb(c: u32) -> Color {
    match c {
        FG => Color::Index(7),
        BG => Color::Rgb { r: 255, g: 255, b: 255 },
        c => Color::Rgb { r: (c >> 16) as u8, g: (c >> 8) as u8, b: c as u8 },
    }
}

/// Erlaubte Linienstärken in 1/100 mm.
const WEIGHTS: [i16; 24] = [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];

/// Wohin ein Element kommt.
struct Place<'a> {
    layer: &'a str,
    color: Color,
    /// Block, in den es gehört; null = Modell.
    owner: Handle,
    map: &'a dyn Fn(P2) -> P2,
    k: f64,
}

impl Out {
    fn layer(&mut self, name: &str, color: u32) -> String {
        let name: String = name.chars().map(|c| if "<>/\\\":;?*|=`,".contains(c) || c.is_control() { '_' } else { c }).take(200).collect();
        if !self.doc.layers.contains(&name) {
            let _ = self.doc.layers.add(Layer::with_color(name.clone(), rgb(color)));
        }
        name
    }

    fn dash(&mut self, d: &[f64]) -> String {
        let key = d.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join("_");
        if let Some(n) = self.types.get(&key) {
            return n.clone();
        }
        let mut t = LineType::new(format!("LUMEN_{}", self.types.len() + 1));
        t.description.clone_from(&key);
        t.elements = d.iter().map(|x| if *x > 0.0 { LineTypeElement::dash(*x) } else { LineTypeElement::space(-x) }).collect();
        t.pattern_length = d.iter().map(|x| x.abs()).sum();
        let n = t.name.clone();
        let _ = self.doc.line_types.add(t);
        self.types.insert(key, n.clone());
        n
    }

    fn prim(&mut self, p: &Prim, to: &Place) {
        let (map, k) = (to.map, to.k);
        let linetype = match &p.dash {
            Some(d) if d.iter().any(|x| *x > 0.0) => self.dash(&d.iter().map(|x| x * k).collect::<Vec<_>>()),
            _ => "ByLayer".into(),
        };
        let mm = (p.weight * 100.0).round() as i16;
        let weight = WEIGHTS.into_iter().min_by_key(|w| (w - mm).abs()).unwrap_or(25);
        let common = EntityCommon {
            layer: to.layer.into(),
            color: to.color,
            linetype,
            line_weight: if p.weight > 0.0 { LineWeight::Value(weight) } else { LineWeight::ByLayer },
            owner_handle: to.owner,
            ..EntityCommon::default()
        };
        let e = match p.kind {
            Kind::Point => return,
            Kind::Fill => {
                let mut h = Hatch::solid();
                h.common = common;
                for r in p.rings().filter(|r| r.len() > 2) {
                    let mut b = BoundaryPath::external();
                    b.add_edge(BoundaryEdge::Polyline(PolylineEdge { vertices: r.iter().map(|q| v3(map(*q))).collect(), is_closed: true }));
                    h.add_path(b);
                }
                if h.paths.is_empty() {
                    return;
                }
                EntityType::Hatch(Box::new(h))
            }
            Kind::Text => {
                // Einfügepunkt links unten selbst berechnen, das versteht jedes Programm gleich
                let (u, v) = (p.pts[1], p.pts[2]);
                let up = match p.va {
                    VAlign::Middle => -0.5,
                    VAlign::Top => -1.0,
                    _ => 0.0,
                };
                let at = map(p.pts[0] + u * (-p.ha as f64 * text_width(p.text())) + v * up);
                let value = p.text().replace("%%", "%%%%%%");
                let mut t = Text::with_value(value, v3(at)).with_height(v.len() * k).with_rotation(u.y.atan2(u.x));
                t.width_factor = (u.len() / v.len().max(1e-12)).clamp(0.05, 20.0);
                t.common = common;
                EntityType::Text(t)
            }
            Kind::Arc if p.round() => {
                let (c, r) = (map(p.pts[0]), p.pts[1].len() * k);
                if p.full_arc() {
                    EntityType::Circle(Circle { common, ..Circle::from_center_radius(v3(c), r) })
                } else {
                    // Gespiegelte Bögen laufen andersherum, darum Winkel aus den Endpunkten
                    let (a, b) = (map(p.arc_at(p.a0)) - c, map(p.arc_at(p.a0 + p.sweep)) - c);
                    let ccw = p.pts[1].cross(p.pts[2]) * p.sweep > 0.0;
                    let (a, b) = if ccw { (a, b) } else { (b, a) };
                    let w = |q: P2| q.y.atan2(q.x).rem_euclid(TAU);
                    EntityType::Arc(Arc { common, ..Arc::from_center_radius_angles(v3(c), r, w(a), w(b)) })
                }
            }
            _ => {
                let pts: Vec<P2> = p.flatten(96).into_iter().map(map).collect();
                match pts[..] {
                    [] | [_] => return,
                    [a, b] => EntityType::Line(Line { common, ..Line::from_points(v3(a), v3(b)) }),
                    _ => {
                        let mut l = LwPolyline { common, is_closed: p.closed, ..LwPolyline::default() };
                        l.vertices = pts.iter().map(|q| LwVertex::from_coords(q.x, q.y)).collect();
                        EntityType::LwPolyline(l)
                    }
                }
            }
        };
        let _ = self.doc.add_entity(e);
    }

    /// Block des Symbols in Papiermillimetern, beim ersten Gebrauch angelegt.
    fn block(&mut self, d: &'static symbols::Def, norm: Norm) -> Option<String> {
        if let Some(n) = self.blocks.get(d.key) {
            return Some(n.clone());
        }
        let name = format!("LUMEN_{}", d.key.to_uppercase().replace('.', "_"));
        let mut r = BlockRecord::new(&name);
        r.set_handle(self.doc.allocate_handle());
        r.block_entity_handle = self.doc.allocate_handle();
        r.block_end_handle = self.doc.allocate_handle();
        r.description = d.title(norm).into();
        let owner = r.handle;
        self.doc.block_records.add(r).ok()?;
        for p in form(d) {
            // Ebene 0 und „von Block“: der Block nimmt Ebene und Farbe der Einfügung an
            self.prim(&p, &Place { layer: "0", color: Color::ByBlock, owner, map: &|q| q, k: 1.0 });
        }
        self.blocks.insert(d.key, name.clone());
        Some(name)
    }
}

/// Nur die Form eines Symbols, ohne Beschriftung.
fn form(d: &symbols::Def) -> Vec<Prim> {
    let mut out = Vec::new();
    Pen { out: &mut out, o: p2(0.0, 0.0), k: 1.0, layer: 0, color: FG, weight: 0.25 }.shapes(d, p2(0.0, 0.0), 0.0, false, 1.0);
    out
}

pub fn export(p: &Project, blobs: &Blobs, n: usize) -> Result<Vec<u8>, String> {
    let s = &p.sheets[n];
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    doc.header.insertion_units = 4;
    doc.header.measurement = 1;
    let mut o = Out { doc, types: HashMap::new(), blocks: HashMap::new() };
    let same = |q: P2| q;
    if let Some(u) = s.underlay.as_ref().filter(|u| u.visible && !u.file.is_empty()) {
        // in den Farben des Architekten, auch wenn der Plan hier grau hinterlegt ist
        let l = import::load(&crate::model::Underlay { gray: false, ..u.clone() }, blobs)?;
        for q in l.scene.prims.iter().filter(|q| l.scene.layers[q.layer as usize].visible && !q.free) {
            let info = &l.scene.layers[q.layer as usize];
            let layer = o.layer(&format!("{} {}", p.norm.word("Plan"), info.name), info.color);
            o.prim(q, &Place { layer: &layer, color: rgb(q.color), owner: Handle::NULL, map: &|q| u.to_world(q), k: u.mm_per_unit });
        }
    }
    let d = draw_sheet(p, n, Look::default());
    for (id, span) in &d.spans {
        let Some(i) = s.item(*id) else { continue };
        let layer = o.layer(&format!("E-{}", p.norm.word(i.trade.name())), p.color(i.trade, false));
        let mut from = span.start;
        if let Data::Symbol(y) = &i.data
            && let Some(def) = symbols::get(&y.key)
            && let Some(name) = o.block(def, p.norm)
        {
            let k = s.scale * y.size;
            let mut e = Insert::new(name, v3(y.at)).with_scale(if y.mirror { -k } else { k }, k, k).with_rotation(y.rot.to_radians());
            e.common.layer.clone_from(&layer);
            let _ = o.doc.add_entity(EntityType::Insert(e));
            // Die Form steckt im Block, übrig bleiben die Beschriftungen
            from += form(def).len();
        }
        for q in &d.prims[from.min(span.end)..span.end] {
            let color = if q.color == p.color(i.trade, false) { Color::ByLayer } else { rgb(q.color) };
            o.prim(q, &Place { layer: &layer, color, owner: Handle::NULL, map: &same, k: 1.0 });
        }
    }
    let frame = o.layer(&format!("E-{}", p.norm.word("Plankopf")), 0xFF202628);
    for q in draw_frame(p, n, Look::default()) {
        o.prim(&q, &Place { layer: &frame, color: rgb(q.color), owner: Handle::NULL, map: &same, k: 1.0 });
    }
    DxfWriter::new(&o.doc).with_version(DxfVersion::AC1027).write_to_vec().map_err(|e| e.to_string())
}
