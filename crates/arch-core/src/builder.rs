//! Löst eine CAD-Datei (Blöcke, Bemassungen, Schraffuren, Texte, Layouts) in einfache Zeichenelemente auf.

use crate::aci::ACI;
use crate::cadtext;
use crate::geom::{Box2, M3, P2, add_bulge, p2, sweep};
use crate::scene::{BG, ClipRect, FG, Kind, LayerInfo, Prim, Pts, Scene, VAlign, text_width};
use acadrust::entities::*;
use acadrust::objects::{Layout, ObjectType};
use acadrust::types::{Color, Handle, LineWeight, Transparency, Vector3};
use acadrust::CadDocument;
use smallvec::smallvec;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc as Rc;

const MAX_PRIMS: usize = 5_000_000;
const MAX_DEPTH: usize = 24;

/// Dargestellte Teile von Bemassungen, die in der Datei keinen Block haben.
pub type DimParts = HashMap<Handle, Vec<EntityType>>;
type Dash = Option<Rc<[f64]>>;

#[derive(Clone)]
struct Ctx {
    m: M3,
    /// Ebene, die Objekte auf Ebene „0“ im Block erben.
    layer0: Option<u32>,
    /// für VonBlock
    color: u32,
    weight: f32,
    dash: Dash,
    clip: i16,
    /// nur was diesen Bereich berührt (Ansichtsfenster)
    keep: Option<Box2>,
    frozen: Option<Rc<HashSet<u32>>>,
    depth: usize,
    in_dim: bool,
}

/// Stil aus Ebene und Objekt, vor der Geometrie bestimmt.
#[derive(Clone)]
struct Style {
    layer: u32,
    color: u32,
    weight: f32,
    dash: Dash,
    clip: i16,
    name: &'static str,
}

impl Style {
    fn prim(&self, kind: Kind, pts: Pts) -> Prim {
        Prim {
            kind,
            pts,
            layer: self.layer,
            color: self.color,
            weight: self.weight,
            dash: if matches!(kind, Kind::Line | Kind::Arc) { self.dash.clone() } else { None },
            clip: self.clip,
            name: self.name,
            ..Prim::default()
        }
    }
    fn named(&self, name: &'static str) -> Style {
        Style { name, ..self.clone() }
    }
    fn plain(mut self) -> Style {
        self.dash = None;
        self
    }
}

struct LayerStyle {
    color: u32,
    weight: f32,
    line_type: String,
}

struct Ray0 {
    o: P2,
    d: P2,
    both: bool,
    st: Style,
}

struct Builder<'a> {
    doc: &'a CadDocument,
    dims: &'a DimParts,
    s: Scene,
    layers: HashMap<String, u32>,
    layer_styles: Vec<LayerStyle>,
    /// Rohe Strichmuster nach Name.
    patterns: HashMap<String, Dash>,
    /// Skalierte Strichmuster, damit gleiche nur einmal im Speicher liegen.
    scaled: HashMap<(String, u64), Dash>,
    order: HashMap<Handle, HashMap<Handle, Handle>>,
    mline_styles: HashMap<Handle, &'a acadrust::objects::MLineStyle>,
    blocks: HashMap<Handle, &'a acadrust::tables::BlockRecord>,
    rays: Vec<Ray0>,
    lt_scale: f64,
}

pub fn mm_per(units: i16) -> f64 {
    match units {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        4 => 1.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1e6,
        9 => 0.0254,
        10 => 914.4,
        13 => 0.001,
        14 => 100.0,
        15 => 1e4,
        16 => 1e5,
        21 => 304.800_609_6,
        _ => 0.0,
    }
}

/// Papierlayouts mit Inhalt, in der Reihenfolge der Reiter.
pub fn layouts(doc: &CadDocument) -> Vec<&Layout> {
    let mut l: Vec<&Layout> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) => Some(&**l),
            _ => None,
        })
        .filter(|l| {
            doc.block_records.iter().find(|b| b.handle == l.block_record).is_some_and(|b| {
                !b.name.eq_ignore_ascii_case("*Model_Space")
                    && b.entity_handles
                        .iter()
                        .filter_map(|h| doc.get_entity(*h))
                        .any(|e| !matches!(e, EntityType::Viewport(v) if is_sheet(v)))
            })
        })
        .collect();
    l.sort_by(|a, b| a.tab_order.cmp(&b.tab_order).then_with(|| a.name.cmp(&b.name)));
    l
}

/// Das Ansichtsfenster, das für das Blatt selbst steht.
fn is_sheet(v: &Viewport) -> bool {
    v.id == 1
}

/// Modell (None) oder ein Layout.
pub fn build(doc: &CadDocument, dims: &DimParts, layout: Option<&Layout>) -> Scene {
    let mut b = Builder::new(doc, dims);
    let mm = mm_per(doc.header.insertion_units);
    b.s.mm_per_unit = mm;
    match layout {
        None => {
            b.s.name = "Modell".into();
            b.model(&Ctx::root());
        }
        Some(l) => {
            b.s.name = l.name.clone();
            b.s.paper = true;
            if l.plot_paper_units == 0 {
                b.s.paper_mm = 25.4;
            }
            if let Some(br) = b.blocks.get(&l.block_record).copied() {
                for e in b.ordered(br) {
                    match e {
                        EntityType::Viewport(v) => b.viewport(v),
                        e => b.entity(e, &Ctx::root()),
                    }
                }
            }
        }
    }
    b.finish_rays();
    b.s.extents = b.s.fit();
    // Viele metrische Zeichnungen tragen aus der Vorlage noch „Zoll“ oder gar keine Einheit
    if mm == 0.0 || (mm == 25.4 && doc.header.measurement == 1) {
        let size = if b.s.paper { model_size(doc, dims) } else { b.s.extents };
        b.s.guessed = true;
        b.s.mm_per_unit = Scene::guess_mm(&size);
    }
    b.s
}

fn model_size(doc: &CadDocument, dims: &DimParts) -> Box2 {
    let (a, b) = (doc.header.model_space_extents_min, doc.header.model_space_extents_max);
    if b.x > a.x && b.x - a.x < 1e12 {
        return Box2::new(a.x, a.y, b.x, b.y);
    }
    let mut s = Builder::new(doc, dims);
    s.model(&Ctx::root());
    s.s.fit()
}

impl Ctx {
    fn root() -> Ctx {
        Ctx { m: M3::ID, layer0: None, color: FG, weight: 0.0, dash: None, clip: -1, keep: None, frozen: None, depth: 0, in_dim: false }
    }
}

fn argb(c: &Color) -> u32 {
    match c {
        Color::Rgb { r, g, b } => rgb(*r, *g, *b),
        Color::Index(7) => FG,
        Color::Index(i @ 1..) => 0xFF00_0000 | ACI[*i as usize - 1],
        _ => FG,
    }
}
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn ocs(n: Vector3) -> M3 {
    M3::ocs(n.x, n.y, n.z)
}
fn at(m: &M3, p: Vector3) -> P2 {
    m.apply(p.x, p.y, p.z)
}
fn direction(m: &M3, p: Vector3) -> P2 {
    m.vec(p.x, p.y, p.z)
}
fn shift(p: Vector3) -> M3 {
    M3::shift(p.x, p.y, p.z)
}
fn nonzero(v: f64) -> f64 {
    if v == 0.0 { 1.0 } else { v }
}
/// Weltpunkt → Objektkoordinaten (Umkehrung der Drehung).
fn unrotate(p: Vector3, n: Vector3) -> Vector3 {
    let (x, y, z) = ocs(n).transposed().apply3(p.x, p.y, p.z);
    Vector3 { x, y, z }
}

/// Ein Punkt einer Polylinie: Ort, Ausbuchtung, Breite am Anfang und Ende.
type PathPoint = (P2, f64, f64, f64);

/// Einzeiliger Text, egal ob TEXT, ATTRIB oder ATTDEF.
struct OneLine<'t> {
    value: &'t str,
    ins: Vector3,
    align: Vector3,
    h: TextHorizontalAlignment,
    v: TextVerticalAlignment,
    height: f64,
    rot: f64,
    wf: f64,
    oblique: f64,
    flags: i16,
    normal: Vector3,
}

struct Paragraph<'t> {
    value: &'t str,
    ins: Vector3,
    rot: f64,
    flip: f64,
    height: f64,
    width: f64,
    spacing: f64,
    attach: i32,
    wf: f64,
}

impl<'a> Builder<'a> {
    fn new(doc: &'a CadDocument, dims: &'a DimParts) -> Self {
        let mut b = Builder {
            doc,
            dims,
            s: Scene::default(),
            layers: HashMap::new(),
            layer_styles: Vec::new(),
            patterns: HashMap::new(),
            scaled: HashMap::new(),
            order: HashMap::new(),
            mline_styles: HashMap::new(),
            blocks: doc.block_records.iter().map(|b| (b.handle, b)).collect(),
            rays: Vec::new(),
            lt_scale: if doc.header.linetype_scale > 0.0 { doc.header.linetype_scale } else { 1.0 },
        };
        for l in doc.layers.iter() {
            b.layer(&l.name);
        }
        for t in doc.line_types.iter() {
            let d: Vec<f64> = t.elements.iter().map(|e| e.length).collect();
            let used = d.len() >= 2 && d.iter().any(|x| *x < 0.0) && d.iter().map(|x| x.abs()).sum::<f64>() > 0.0;
            b.patterns.insert(t.name.to_lowercase(), used.then(|| d.into()));
        }
        for o in doc.objects.values() {
            match o {
                ObjectType::SortEntitiesTable(t) if !t.block_owner_handle.is_null() => {
                    let map: HashMap<_, _> = t.entries().map(|e| (e.entity_handle, e.sort_handle)).collect();
                    if !map.is_empty() {
                        b.order.insert(t.block_owner_handle, map);
                    }
                }
                ObjectType::MLineStyle(m) => {
                    b.mline_styles.insert(m.handle, m);
                }
                _ => {}
            }
        }
        b
    }

    // ------------------------------------------------------------------ Stil

    fn layer(&mut self, name: &str) -> u32 {
        let name = if name.is_empty() { "0" } else { name };
        if let Some(i) = self.layers.get(name) {
            return *i;
        }
        let low = name.to_lowercase();
        if let Some(i) = self.layers.get(&low).copied() {
            self.layers.insert(name.into(), i);
            return i;
        }
        let i = self.s.layers.len() as u32;
        let l = self.doc.layers.get(name);
        let st = LayerStyle {
            color: l.map_or(FG, |l| argb(&l.color)),
            weight: match l.map(|l| l.line_weight) {
                Some(LineWeight::Value(v)) if v > 0 => v as f32 / 100.0,
                _ => 0.0,
            },
            line_type: l.map(|l| l.line_type.to_lowercase()).unwrap_or_default(),
        };
        self.s.layers.push(LayerInfo {
            name: l.map_or(name, |l| &l.name).to_string(),
            color: st.color,
            visible: l.is_none_or(|l| !l.flags.off && !l.flags.frozen),
            count: 0,
        });
        self.layer_styles.push(st);
        self.layers.insert(low, i);
        self.layers.insert(name.into(), i);
        i
    }

    fn layer_of(&mut self, e: &EntityCommon, c: &Ctx) -> u32 {
        match c.layer0 {
            Some(l) if e.layer.is_empty() || e.layer == "0" => l,
            _ => self.layer(&e.layer),
        }
    }

    fn color_of(&self, col: &Color, layer: u32, c: &Ctx) -> u32 {
        match col {
            Color::ByLayer => self.layer_styles[layer as usize].color,
            Color::ByBlock => c.color,
            col => argb(col),
        }
    }

    fn weight_of(&self, w: LineWeight, layer: u32, c: &Ctx) -> f32 {
        match w {
            LineWeight::ByBlock => c.weight,
            LineWeight::ByLayer => self.layer_styles[layer as usize].weight,
            LineWeight::Value(v) if v > 0 => v as f32 / 100.0,
            _ => 0.0,
        }
    }

    fn dash_of(&mut self, e: &EntityCommon, layer: u32, c: &Ctx) -> Dash {
        let own = e.linetype.as_str();
        if own.eq_ignore_ascii_case("ByBlock") {
            return c.dash.clone();
        }
        let name = if own.is_empty() || own.eq_ignore_ascii_case("ByLayer") {
            self.layer_styles[layer as usize].line_type.clone()
        } else {
            own.to_lowercase()
        };
        let raw = self.patterns.get(&name)?.clone()?;
        let size = c.m.size();
        let k = self.lt_scale * if e.linetype_scale > 0.0 { e.linetype_scale } else { 1.0 } * if size > 0.0 { size } else { 1.0 };
        if (k - 1.0).abs() < 1e-9 {
            return Some(raw);
        }
        self.scaled.entry((name, k.to_bits())).or_insert_with(|| Some(raw.iter().map(|x| x * k).collect())).clone()
    }

    fn style(&mut self, e: &EntityCommon, c: &Ctx, name: &'static str) -> Style {
        let layer = self.layer_of(e, c);
        Style {
            layer,
            color: self.color_of(&e.color, layer, c),
            weight: self.weight_of(e.line_weight, layer, c),
            dash: self.dash_of(e, layer, c),
            clip: c.clip,
            name,
        }
    }

    fn add(&mut self, p: Prim, c: &Ctx) {
        if p.pts.is_empty() || p.pts.iter().any(|q| !q.ok()) {
            return;
        }
        if self.s.prims.len() >= MAX_PRIMS {
            return self.skip("weitere Objekte (Datei zu gross)");
        }
        self.s.add(p, c.keep.as_ref());
    }

    fn line(&mut self, st: &Style, pts: Pts, closed: bool, c: &Ctx) {
        self.add(Prim { closed, ..st.prim(Kind::Line, pts) }, c);
    }

    fn fill(&mut self, st: &Style, pts: Pts, c: &Ctx) {
        self.add(st.prim(Kind::Fill, pts), c);
    }

    fn skip(&mut self, what: &str) {
        match self.s.skipped.get_mut(what) {
            Some(n) => *n += 1,
            None => {
                self.s.skipped.insert(what.into(), 1);
            }
        }
    }

    // ------------------------------------------------------------------ Struktur

    fn ordered(&self, b: &acadrust::tables::BlockRecord) -> Vec<&'a EntityType> {
        let doc = self.doc;
        let mut l: Vec<&'a EntityType> = b.entity_handles.iter().filter_map(|h| doc.get_entity(*h)).collect();
        if let Some(map) = self.order.get(&b.handle) {
            l.sort_by_key(|e| {
                let h = e.common().handle;
                map.get(&h).copied().unwrap_or(h).value()
            });
        }
        l
    }

    fn model(&mut self, c: &Ctx) {
        if let Some(b) = self.doc.block_records.get("*Model_Space") {
            self.s.prims.reserve(b.entity_handles.len());
            self.block(b, c);
        }
    }

    fn block(&mut self, b: &acadrust::tables::BlockRecord, c: &Ctx) {
        if self.order.contains_key(&b.handle) {
            for e in self.ordered(b) {
                self.entity(e, c);
            }
        } else {
            let doc = self.doc;
            for e in b.entity_handles.iter().filter_map(|h| doc.get_entity(*h)) {
                self.entity(e, c);
            }
        }
    }

    fn entity(&mut self, e: &EntityType, c: &Ctx) {
        if e.common().invisible {
            return;
        }
        if let Some(f) = c.frozen.clone()
            && f.contains(&self.layer_of(e.common(), c))
        {
            return;
        }
        self.convert(e, c);
    }

    /// Umgebung für den Inhalt eines Blocks; None, wenn er sich endlos selbst enthält.
    fn sub(&mut self, e: &EntityCommon, c: &Ctx, m: M3) -> Option<Ctx> {
        if c.depth > MAX_DEPTH {
            self.skip("Block verschachtelt sich selbst");
            return None;
        }
        let st = self.style(e, c, "");
        Some(Ctx {
            m,
            layer0: Some(st.layer),
            color: st.color,
            weight: st.weight,
            dash: st.dash,
            clip: c.clip,
            keep: c.keep,
            frozen: c.frozen.clone(),
            depth: c.depth + 1,
            in_dim: false,
        })
    }

    fn convert(&mut self, e: &EntityType, c: &Ctx) {
        let before = self.s.prims.len();
        match e {
            EntityType::Insert(i) => self.insert(i, c),
            EntityType::Table(t) => self.table(t, c),
            EntityType::Dimension(d) => self.dimension(d, c),
            EntityType::Line(l) => {
                let st = self.style(&l.common, c, "Linie");
                self.line(&st, smallvec![at(&c.m, l.start), at(&c.m, l.end)], false, c);
            }
            EntityType::Arc(a) => {
                let st = self.style(&a.common, c, "Bogen");
                self.curve(&st, c, c.m * ocs(a.normal), a.center, a.radius, a.start_angle, sweep(a.start_angle, a.end_angle));
            }
            EntityType::Circle(k) => {
                let st = self.style(&k.common, c, "Kreis");
                self.curve(&st, c, c.m * ocs(k.normal), k.center, k.radius, 0.0, TAU);
            }
            EntityType::Ellipse(el) => {
                let (n, mj, r) = (el.normal, el.major_axis, el.minor_axis_ratio);
                let l = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
                let (nx, ny, nz) = if l == 0.0 { (0.0, 0.0, 1.0) } else { (n.x / l, n.y / l, n.z / l) };
                let minor = Vector3 { x: (ny * mj.z - nz * mj.y) * r, y: (nz * mj.x - nx * mj.z) * r, z: (nx * mj.y - ny * mj.x) * r };
                let st = self.style(&el.common, c, "Ellipse");
                let mut p = st.prim(Kind::Arc, smallvec![at(&c.m, el.center), direction(&c.m, mj), direction(&c.m, minor)]);
                p.a0 = el.start_parameter;
                p.sweep = sweep(el.start_parameter, el.end_parameter);
                self.add(p, c);
            }
            EntityType::LwPolyline(l) => {
                let v: Vec<PathPoint> =
                    l.vertices.iter().map(|x| (p2(x.location.x, x.location.y), x.bulge, x.start_width, x.end_width)).collect();
                let st = self.style(&l.common, c, if l.is_closed { "Polylinie, geschlossen" } else { "Polylinie" });
                self.path(&st, c, c.m * ocs(l.normal), l.elevation, l.is_closed, l.constant_width, &v);
            }
            EntityType::Polyline2D(p) => {
                let w = if p.start_width == p.end_width { p.start_width } else { 0.0 };
                let v: Vec<PathPoint> = p
                    .vertices
                    .iter()
                    .filter(|x| x.flags.bits() & 16 == 0) // Stützpunkte der Kurvenglättung
                    .map(|x| {
                        let start = if x.start_width > 0.0 { x.start_width } else { w };
                        let end = if x.end_width > 0.0 { x.end_width } else if x.start_width > 0.0 { 0.0 } else { w };
                        (p2(x.location.x, x.location.y), x.bulge, start, end)
                    })
                    .collect();
                let closed = p.flags.is_closed();
                let st = self.style(&p.common, c, if closed { "Polylinie, geschlossen" } else { "Polylinie" });
                self.path(&st, c, c.m * ocs(p.normal), p.elevation, closed, 0.0, &v);
            }
            EntityType::Polyline(p) => {
                let st = self.style(&p.common, c, "Polylinie");
                self.line(&st, p.vertices.iter().map(|v| at(&c.m, v.location)).collect(), p.flags.is_closed(), c);
            }
            EntityType::Polyline3D(p) => {
                let st = self.style(&p.common, c, "Polylinie");
                self.line(&st, p.vertices.iter().map(|v| at(&c.m, v.position)).collect(), p.is_closed(), c);
            }
            EntityType::PolyfaceMesh(pf) => {
                let st = self.style(&pf.common, c, "Netz").plain();
                let v: Vec<P2> = pf.vertices.iter().map(|x| at(&c.m, x.location)).collect();
                for f in &pf.faces {
                    let ix: Vec<i32> = [f.index1, f.index2, f.index3, f.index4].iter().filter(|i| **i != 0).map(|i| *i as i32).collect();
                    for (i, a) in ix.iter().enumerate() {
                        let b = ix[(i + 1) % ix.len()].unsigned_abs() as usize;
                        if *a > 0 && *a as usize <= v.len() && b > 0 && b <= v.len() {
                            self.line(&st, smallvec![v[*a as usize - 1], v[b - 1]], false, c);
                        }
                    }
                }
            }
            EntityType::PolygonMesh(pm) => {
                let st = self.style(&pm.common, c, "Netz").plain();
                let v: Vec<P2> = pm.vertices.iter().map(|x| at(&c.m, x.location)).collect();
                self.grid(&st, c, &v, pm.m_vertex_count.max(0) as usize, pm.n_vertex_count.max(0) as usize, pm.is_closed_n(), pm.is_closed_m());
            }
            EntityType::Mesh(me) if !me.faces.is_empty() => {
                let st = self.style(&me.common, c, "Netz").plain();
                let v: Vec<P2> = me.vertices.iter().map(|x| at(&c.m, *x)).collect();
                let mut seen = HashSet::new();
                for f in &me.faces {
                    for (i, a) in f.vertices.iter().enumerate() {
                        let b = f.vertices[(i + 1) % f.vertices.len()];
                        if *a < v.len() && b < v.len() && seen.insert((*a.min(&b), *a.max(&b))) {
                            self.line(&st, smallvec![v[*a], v[b]], false, c);
                        }
                    }
                }
            }
            EntityType::Spline(sp) => self.spline(sp, &sp.common, c),
            EntityType::Helix(h) => self.spline(&h.spline, &h.common, c),
            EntityType::AttributeDefinition(_) if c.depth > 0 => {} // im Block nur Platzhalter
            EntityType::AttributeDefinition(a) => {
                if let Some(m) = a.embedded_mtext.as_ref().filter(|m| !m.value.is_empty()) {
                    return self.mtext(m, &a.common, c);
                }
                let st = self.style(&a.common, c, "Text");
                let value = if a.default_value.is_empty() { &a.tag } else { &a.default_value };
                let t = OneLine {
                    value,
                    ins: a.insertion_point,
                    align: a.alignment_point,
                    h: text_h(a.horizontal_alignment),
                    v: text_v(a.vertical_alignment),
                    height: a.height,
                    rot: a.rotation,
                    wf: a.width_factor,
                    oblique: a.oblique_angle,
                    flags: a.text_generation_flags,
                    normal: a.normal,
                };
                self.one_line(&st, c, t);
            }
            EntityType::AttributeEntity(a) => self.attribute(a, c),
            EntityType::Text(t) => {
                let st = self.style(&t.common, c, "Text");
                let l = OneLine {
                    value: &t.value,
                    ins: t.insertion_point,
                    align: t.alignment_point.unwrap_or(t.insertion_point),
                    h: t.horizontal_alignment,
                    v: t.vertical_alignment,
                    height: t.height,
                    rot: t.rotation,
                    wf: t.width_factor,
                    oblique: t.oblique_angle,
                    flags: t.generation_flags,
                    normal: t.normal,
                };
                self.one_line(&st, c, l);
            }
            EntityType::MText(t) => self.mtext(t, &t.common, c),
            EntityType::Hatch(h) => self.hatch(h, c),
            EntityType::Solid(so) => {
                let m = c.m * ocs(so.normal);
                let st = self.style(&so.common, c, "Fläche");
                let pts = if so.third_corner == so.fourth_corner {
                    smallvec![at(&m, so.first_corner), at(&m, so.second_corner), at(&m, so.third_corner)]
                } else {
                    smallvec![at(&m, so.first_corner), at(&m, so.second_corner), at(&m, so.fourth_corner), at(&m, so.third_corner)]
                };
                self.fill(&st, pts, c);
            }
            EntityType::Face3D(f) => {
                let st = self.style(&f.common, c, "3D-Fläche").plain();
                let v = [f.first_corner, f.second_corner, f.third_corner, f.fourth_corner].map(|q| at(&c.m, q));
                let i = &f.invisible_edges;
                let hidden = [i.is_first_invisible(), i.is_second_invisible(), i.is_third_invisible(), i.is_fourth_invisible()];
                for k in 0..4 {
                    if !hidden[k] && v[k].dist(v[(k + 1) % 4]) > 0.0 {
                        self.line(&st, smallvec![v[k], v[(k + 1) % 4]], false, c);
                    }
                }
            }
            EntityType::Point(_) if c.in_dim => {} // Definitionspunkte der Bemassung
            EntityType::Point(p) => {
                let st = self.style(&p.common, c, "Punkt");
                self.add(st.prim(Kind::Point, smallvec![at(&c.m, p.location)]), c);
            }
            EntityType::Ray(r) => {
                let st = self.style(&r.common, c, "Strahl");
                self.rays.push(Ray0 { o: at(&c.m, r.base_point), d: direction(&c.m, r.direction), both: false, st });
            }
            EntityType::XLine(r) => {
                let st = self.style(&r.common, c, "Konstruktionslinie");
                self.rays.push(Ray0 { o: at(&c.m, r.base_point), d: direction(&c.m, r.direction), both: true, st });
            }
            EntityType::Leader(l) => self.leader(l, c),
            EntityType::MultiLeader(l) => self.multileader(l, c),
            EntityType::MLine(l) => self.mline(l, c),
            EntityType::Viewport(_) | EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_) => {}
            EntityType::Wipeout(w) => {
                let f = Frame { ins: w.insertion_point, u: w.u_vector, v: w.v_vector, sx: 1.0, sy: 1.0 };
                let pts = f.outline(&c.m, &w.clip_boundary_vertices);
                let mut st = self.style(&w.common, c, "Abdeckung");
                st.color = BG;
                self.fill(&st, pts, c);
            }
            EntityType::RasterImage(w) => {
                let f = Frame { ins: w.insertion_point, u: w.u_vector, v: w.v_vector, sx: w.size.x, sy: w.size.y };
                let pts = f.outline(&c.m, &w.clip_boundary.vertices);
                let st = self.style(&w.common, c, "Bildrahmen").plain();
                self.line(&st, pts, true, c);
                self.skip("Bild (nur Rahmen)");
            }
            EntityType::Solid3D(g) if !g.wires.is_empty() => self.wires(&g.common, &g.wires, c),
            EntityType::Region(g) if !g.wires.is_empty() => self.wires(&g.common, &g.wires, c),
            EntityType::Body(g) if !g.wires.is_empty() => self.wires(&g.common, &g.wires, c),
            EntityType::Surface(g) if !g.wires.is_empty() => self.wires(&g.common, &g.wires, c),
            other => {
                if other.common().graphic_data.is_some() {
                    self.proxy(other.common(), c);
                }
                if self.s.prims.len() == before && c.keep.is_none() {
                    self.skip(nice(other));
                }
            }
        }
    }

    fn insert(&mut self, ins: &Insert, c: &Ctx) {
        match self.doc.block_records.get(&ins.block_name) {
            Some(b) => {
                let bp = b.base_point;
                let o = c.m * ocs(ins.normal) * shift(ins.insert_point) * M3::rot_z(ins.rotation);
                let inner = M3::scale(ins.x_scale(), ins.y_scale(), ins.z_scale()) * M3::shift(-bp.x, -bp.y, -bp.z);
                let (rows, cols) = (ins.row_count.max(1), ins.column_count.max(1));
                if let Some(mut sub) = self.sub(&ins.common, c, M3::ID) {
                    let (color, dash) = (sub.color, sub.dash.clone());
                    for r in 0..rows {
                        for k in 0..cols {
                            sub.m = o * M3::shift(k as f64 * ins.column_spacing, r as f64 * ins.row_spacing, 0.0) * inner;
                            sub.color = color;
                            sub.dash = dash.clone();
                            self.block(b, &sub);
                        }
                    }
                }
                if b.flags.is_xref_unloaded || ((b.flags.is_xref || b.flags.is_xref_overlay) && b.entity_handles.is_empty()) {
                    self.skip(&format!("Externe Referenz nicht geladen: {}", b.name));
                }
            }
            None if !ins.block_name.is_empty() => self.skip(&format!("Block fehlt: {}", ins.block_name)),
            None => {}
        }
        for a in ins.attributes.iter().filter(|a| !a.flags.invisible && !a.common.invisible) {
            if let Some(sub) = self.sub(&ins.common, c, c.m) {
                self.attribute(a, &sub);
            }
        }
    }

    fn table(&mut self, t: &Table, c: &Ctx) {
        let doc = self.doc;
        let b = t.block_record_handle.and_then(|h| self.blocks.get(&h).copied()).or_else(|| doc.block_records.get(&t.block_name));
        let Some(b) = b.filter(|b| !b.entity_handles.is_empty()) else { return self.skip("Tabelle ohne Darstellung") };
        let d = t.horizontal_direction;
        let o = ocs(t.normal);
        // Richtung liegt in Weltkoordinaten
        let (x, y, _) = o.transposed().apply3(d.x, d.y, d.z);
        let rot = if x.abs() + y.abs() > 1e-12 { y.atan2(x) } else { 0.0 };
        let m = c.m * o * shift(t.insertion_point) * M3::rot_z(rot) * M3::shift(-b.base_point.x, -b.base_point.y, -b.base_point.z);
        if let Some(sub) = self.sub(&t.common, c, m) {
            self.block(b, &sub);
        }
    }

    fn dimension(&mut self, d: &Dimension, c: &Ctx) {
        let base = d.base();
        let Some(mut sub) = self.sub(&base.common, c, c.m) else { return };
        sub.in_dim = true;
        let dims = self.dims;
        if let Some(b) = self.doc.block_records.get(&base.block_name).filter(|b| !b.entity_handles.is_empty()) {
            self.block(b, &sub);
        } else if let Some(parts) = dims.get(&base.common.handle) {
            for e in parts {
                self.entity(e, &sub);
            }
        } else {
            self.skip("Bemassung ohne Darstellung");
        }
    }

    fn curve(&mut self, st: &Style, c: &Ctx, m: M3, center: Vector3, r: f64, a0: f64, sweep: f64) {
        let mut p = st.prim(Kind::Arc, smallvec![at(&m, center), m.vec(r, 0.0, 0.0), m.vec(0.0, r, 0.0)]);
        p.a0 = a0;
        p.sweep = sweep;
        self.add(p, c);
    }

    /// Punktraster als Linien in beide Richtungen.
    #[allow(clippy::too_many_arguments)]
    fn grid(&mut self, st: &Style, c: &Ctx, v: &[P2], m: usize, n: usize, close_n: bool, close_m: bool) {
        if n == 0 {
            return;
        }
        for row in v.chunks_exact(n).take(m) {
            self.line(st, row.iter().copied().collect(), close_n, c);
        }
        for j in 0..n {
            self.line(st, v.iter().skip(j).step_by(n).take(m).copied().collect(), close_m, c);
        }
    }

    // ------------------------------------------------------------------ Polylinien

    #[allow(clippy::too_many_arguments)]
    fn path(&mut self, st: &Style, c: &Ctx, m: M3, z: f64, closed: bool, cw: f64, v: &[PathPoint]) {
        let Some(first) = v.first() else { return };
        let n = v.len();
        let segs = if closed { n } else { n - 1 };
        let even = || v.iter().all(|x| (x.2 - first.2).abs() < 1e-9 && (x.3 - first.2).abs() < 1e-9);
        if cw <= 0.0 && v.iter().any(|x| x.2 > 0.0 || x.3 > 0.0) && !even() {
            // Pfeilspitzen und Ähnliches: jedes Stück als Fläche
            for i in 0..segs {
                let (a, b) = (v[i], v[(i + 1) % n]);
                let mut l = vec![a.0];
                add_bulge(&mut l, a.0, b.0, a.1);
                if a.2 <= 0.0 && a.3 <= 0.0 {
                    self.line(st, l.iter().map(|q| m.apply(q.x, q.y, z)).collect(), false, c);
                    continue;
                }
                let (mut left, mut right) = (Vec::new(), Vec::new());
                for (k, q) in l.iter().enumerate() {
                    let d = l[(k + 1).min(l.len() - 1)] - l[k.saturating_sub(1)];
                    let len = d.len();
                    if len < 1e-12 {
                        continue;
                    }
                    let w = (a.2 + (a.3 - a.2) * k as f64 / (l.len() - 1).max(1) as f64) / 2.0;
                    let no = p2(-d.y / len * w, d.x / len * w);
                    left.push(*q + no);
                    right.push(*q - no);
                }
                left.extend(right.into_iter().rev());
                if left.len() >= 3 {
                    self.fill(st, left.iter().map(|q| m.apply(q.x, q.y, z)).collect(), c);
                }
            }
            return;
        }
        let cw = if cw > 0.0 { cw } else { first.2 };
        // Kreis aus zwei Halbbögen: als echter Kreis, damit das Zentrum fangbar ist
        if closed && n == 2 && cw <= 0.0 && (v[0].1.abs() - 1.0).abs() < 1e-6 && (v[0].1 - v[1].1).abs() < 1e-6 {
            let mid = (v[0].0 + v[1].0) * 0.5;
            let r = v[0].0.dist(v[1].0) / 2.0;
            return self.curve(&st.named("Kreis"), c, m, Vector3 { x: mid.x, y: mid.y, z }, r, 0.0, TAU);
        }
        let mut pts: Vec<P2> = Vec::with_capacity(n + 1);
        pts.push(first.0);
        for i in 0..segs {
            add_bulge(&mut pts, v[i].0, v[(i + 1) % n].0, v[i].1);
        }
        if closed && pts.len() > 1 {
            pts.pop(); // letzter Punkt = erster
        }
        let mut p = st.prim(Kind::Line, pts.iter().map(|q| m.apply(q.x, q.y, z)).collect());
        p.closed = closed;
        p.width = (cw * m.size()) as f32;
        self.add(p, c);
    }

    fn spline(&mut self, sp: &Spline, common: &EntityCommon, c: &Ctx) {
        let st = self.style(common, c, "Spline");
        let cp = &sp.control_points;
        if cp.is_empty() {
            if sp.fit_points.len() > 1 {
                let l = through_points(&sp.fit_points, sp.flags.closed, sp.begin_tangent, sp.end_tangent);
                self.line(&st, l.into_iter().map(|q| at(&c.m, q)).collect(), false, c);
            }
            return;
        }
        let n = (cp.len() * 10).clamp(24, 2000);
        let l = nurbs(cp, &sp.weights, &sp.knots, sp.degree, n).filter(|l| l.len() > 1).or_else(|| {
            // unbrauchbarer Knotenvektor: gleichmässig annehmen
            let (deg, knots) = Spline::clamped_knots_with_degree(sp.degree, cp.len());
            nurbs(cp, &sp.weights, &knots, deg, n)
        });
        self.line(&st, l.as_deref().unwrap_or(cp).iter().map(|q| at(&c.m, *q)).collect(), false, c);
    }

    // ------------------------------------------------------------------ Text

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, st: &Style, c: &Ctx, t: String, at: P2, u: P2, v: P2, ha: f32, va: VAlign) {
        if t.trim().is_empty() || !(v.len() > 0.0) || !(u.len() > 0.0) {
            return;
        }
        let mut p = st.prim(Kind::Text, smallvec![at, u, v]);
        p.text = Some(t.into_boxed_str());
        p.ha = ha;
        p.va = va;
        self.add(p, c);
    }

    fn attribute(&mut self, a: &AttributeEntity, c: &Ctx) {
        if let Some(m) = a.embedded_mtext.as_ref().filter(|m| !m.value.is_empty()) {
            return self.mtext(m, &a.common, c);
        }
        let st = self.style(&a.common, c, "Text");
        let t = OneLine {
            value: &a.value,
            ins: a.insertion_point,
            align: a.alignment_point,
            h: text_h(a.horizontal_alignment),
            v: text_v(a.vertical_alignment),
            height: a.height,
            rot: a.rotation,
            wf: a.width_factor,
            oblique: a.oblique_angle,
            flags: a.text_generation_flags,
            normal: a.normal,
        };
        self.one_line(&st, c, t);
    }

    fn one_line(&mut self, st: &Style, c: &Ctx, t: OneLine) {
        use TextHorizontalAlignment as H;
        use TextVerticalAlignment as V;
        let m = c.m * ocs(t.normal);
        let s = cadtext::plain(t.value);
        let mut wf = if t.wf > 0.0 { t.wf } else { 1.0 };
        let (mut rot, mut height) = (t.rot, t.height);
        let (mut ins, mut ha, mut va) = (t.ins, 0.0, VAlign::Baseline);
        if matches!(t.h, H::Fit | H::Aligned) {
            let d = p2(t.align.x - t.ins.x, t.align.y - t.ins.y);
            let w = text_width(&s);
            if d.len() > 0.0 && w > 0.0 {
                rot = d.y.atan2(d.x);
                if matches!(t.h, H::Fit) {
                    wf = d.len() / (w * height);
                } else {
                    height = d.len() / (w * wf);
                }
            }
        } else if !matches!(t.h, H::Left) || !matches!(t.v, V::Baseline) {
            ins = t.align;
            ha = match t.h {
                H::Center | H::Middle => 0.5,
                H::Right => 1.0,
                _ => 0.0,
            };
            va = match (t.h, t.v) {
                (H::Middle, _) | (_, V::Middle) => VAlign::Middle,
                (_, V::Top) => VAlign::Top,
                (_, V::Bottom) => VAlign::Bottom,
                _ => VAlign::Baseline,
            };
        }
        let (sn, cs) = rot.sin_cos();
        let sx = if t.flags & 2 != 0 { -1.0 } else { 1.0 };
        let sy = if t.flags & 4 != 0 { -1.0 } else { 1.0 };
        let ob = t.oblique.clamp(-1.4, 1.4).tan();
        let u = m.vec(cs * height * wf * sx, sn * height * wf * sx, 0.0);
        let up = m.vec((-sn + ob * cs) * height * sy, (cs + ob * sn) * height * sy, 0.0);
        self.text(st, c, s, at(&m, ins), u, up, ha, va);
    }

    fn style_width(&self, name: &str) -> f64 {
        self.doc.text_styles.get(name).map(|s| s.width_factor).filter(|w| *w > 0.0).unwrap_or(1.0)
    }

    fn mtext(&mut self, t: &MText, styled: &EntityCommon, c: &Ctx) {
        let st = self.style(styled, c, "Text");
        let rot = match t.dwg_x_direction {
            Some(d) if d.x.abs() + d.y.abs() > 1e-12 => d.y.atan2(d.x),
            _ => t.rotation,
        };
        let p = Paragraph {
            value: &t.value,
            ins: t.insertion_point,
            rot,
            // Einfügepunkt und Richtung liegen in Weltkoordinaten; die Normale spiegelt nur den Aufwärtsvektor
            flip: if t.normal.z < 0.0 { -1.0 } else { 1.0 },
            height: t.height,
            width: t.rectangle_width,
            spacing: t.line_spacing_factor,
            attach: t.attachment_point as i32,
            wf: self.style_width(&t.style),
        };
        self.paragraph(&st, c, p);
    }

    fn paragraph(&mut self, st: &Style, c: &Ctx, t: Paragraph) {
        let rows = cadtext::rows(t.value, t.height, t.width, t.wf);
        let attach = if (1..=9).contains(&t.attach) { t.attach } else { 1 };
        let (col, line) = ((attach - 1) % 3, (attach - 1) / 3);
        let spacing = if t.spacing > 0.0 { t.spacing } else { 1.0 };
        // Grundlinien: erste Zeile hängt mit der Versalhöhe am oberen Rand
        let mut y = 0.0;
        let ys: Vec<f64> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                y -= if i == 0 { r.h } else { r.h * 5.0 / 3.0 * spacing };
                y
            })
            .collect();
        let shift = match line {
            0 => 0.0,
            1 => -y / 2.0,
            _ => -y,
        };
        let (sn, cs) = t.rot.sin_cos();
        let f = col as f64 / 2.0;
        for (r, y) in rows.iter().zip(ys) {
            let w: f64 = r.runs.iter().map(|x| text_width(&x.text) * x.h * t.wf).sum();
            let al = r.align.map_or(f, |a| a as f64 / 2.0);
            let mut px = if t.width > 0.0 { -t.width * f + (t.width - w) * al } else { -w * f };
            let py = (y + shift) * t.flip;
            for x in &r.runs {
                let at = c.m.apply(t.ins.x + cs * px - sn * py, t.ins.y + sn * px + cs * py, t.ins.z);
                let mut st = st.clone();
                if let Some(v) = x.rgb {
                    st.color = 0xFF00_0000 | v;
                } else if let Some(a @ 1..=255) = x.aci {
                    st.color = argb(&Color::Index(a as u8));
                }
                let (u, v) = (c.m.vec(cs * x.h * t.wf, sn * x.h * t.wf, 0.0), c.m.vec(-sn * x.h * t.flip, cs * x.h * t.flip, 0.0));
                self.text(&st, c, x.text.clone(), at, u, v, 0.0, VAlign::Baseline);
                px += text_width(&x.text) * x.h * t.wf;
            }
        }
    }

    // ------------------------------------------------------------------ Schraffur

    fn hatch(&mut self, h: &Hatch, c: &Ctx) {
        let m = c.m * ocs(h.normal);
        let rings: Vec<Vec<P2>> = h.paths.iter().map(ring).filter(|r| r.len() > 2).collect();
        if rings.is_empty() {
            return;
        }
        let st = self.style(&h.common, c, "Schraffur").plain();
        let z = h.elevation;
        if h.is_solid || h.gradient_color.is_enabled() || h.pattern.lines.is_empty() {
            let mut f = st.named("Fläche").prim(Kind::Fill, Pts::with_capacity(rings.iter().map(Vec::len).sum()));
            for r in &rings {
                if rings.len() > 1 {
                    f.starts.push(f.pts.len() as u32);
                }
                f.pts.extend(r.iter().map(|q| m.apply(q.x, q.y, z)));
            }
            if let Transparency::Explicit(_) = h.common.transparency {
                let t = h.common.transparency.as_percent_points().round();
                if t > 0.0 && t <= 90.0 && f.color >> 24 != 0 {
                    f.color = f.color & 0xFF_FFFF | (255 - t as u32 * 255 / 100) << 24;
                }
            }
            return self.add(f, c);
        }
        let mut budget = 60_000i32;
        for l in &h.pattern.lines {
            let dashes = &l.dash_lengths;
            let len: f64 = dashes.iter().map(|d| d.abs()).sum();
            for row in hatch_rows(&rings, l.angle, p2(l.base_point.x, l.base_point.y), p2(l.offset.x, l.offset.y)) {
                let (a, b) = (row.a, row.b);
                let sl = a.dist(b);
                if sl < 1e-12 {
                    continue;
                }
                let mut put = |me: &mut Self, p: P2, q: P2| {
                    budget -= 1;
                    if budget >= 0 {
                        me.line(&st, smallvec![m.apply(p.x, p.y, z), m.apply(q.x, q.y, z)], false, c);
                    }
                    budget >= 0
                };
                if len <= 0.0 {
                    if !put(self, a, b) {
                        break;
                    }
                    continue;
                }
                let dir = (b - a) * (1.0 / sl);
                // Strichphase zählt ab dem Basispunkt der jeweiligen Reihe
                let mut ph = row.phase.rem_euclid(len);
                let mut j = 0;
                while j < dashes.len() - 1 && ph >= dashes[j].abs() {
                    ph -= dashes[j].abs();
                    j += 1;
                }
                let mut pos = 0.0;
                let mut stuck = 0;
                while pos < sl - 1e-12 {
                    let to = (pos + (dashes[j].abs() - ph).max(0.0)).min(sl);
                    if dashes[j] >= 0.0 {
                        let end = if dashes[j] == 0.0 { pos + len * 0.02 } else { to };
                        if !put(self, a + dir * pos, a + dir * end) {
                            break;
                        }
                    }
                    // Schutz gegen Muster, deren Länge unter der Rechengenauigkeit liegt
                    stuck = if to > pos { 0 } else { stuck + 1 };
                    if stuck > dashes.len() {
                        break;
                    }
                    pos = to;
                    ph = 0.0;
                    j = (j + 1) % dashes.len();
                }
                if budget < 0 {
                    break;
                }
            }
            if budget < 0 {
                self.skip("Schraffur sehr dicht, nur teilweise gezeichnet");
                break;
            }
        }
    }

    // ------------------------------------------------------------------ Führungslinien, Multilinien, Sonstiges

    fn arrow(&mut self, st: &Style, c: &Ctx, tip: P2, from: P2, size: f64) {
        let d = from - tip;
        let l = d.len();
        if l < 1e-12 || !(size > 0.0) {
            return;
        }
        let d = d * (size / l);
        let n = p2(-d.y / 6.0, d.x / 6.0);
        self.fill(&st.named("Pfeil"), smallvec![tip, tip + d + n, tip + d - n], c);
    }

    fn leader(&mut self, l: &Leader, c: &Ctx) {
        if l.vertices.len() < 2 {
            return;
        }
        let st = self.style(&l.common, c, "Führungslinie");
        let (k, size) = match self.doc.dim_styles.get(&l.dimension_style) {
            Some(d) => (if d.dimscale > 0.0 { d.dimscale } else { 1.0 }, d.dimasz),
            None => (1.0, 2.5),
        };
        let mut p: Pts = l.vertices.iter().map(|q| at(&c.m, *q)).collect();
        let (a, b) = (p[0], p[1]);
        if let Some(h) = l.hookline_start(size * k) {
            p.insert(p.len() - 1, at(&c.m, h));
        }
        self.line(&st, p, false, c);
        if l.arrow_enabled {
            self.arrow(&st, c, a, b, (size * k * c.m.size()).min(a.dist(b)));
        }
    }

    fn multileader(&mut self, ml: &MultiLeader, c: &Ctx) {
        let d = &ml.context;
        let st = self.style(&ml.common, c, "Führungslinie");
        let mut ls = st.clone();
        ls.color = self.color_of(&ml.line_color, st.layer, c);
        let size = if d.arrowhead_size > 0.0 { d.arrowhead_size } else { ml.arrowhead_size } * c.m.size();
        if ml.path_type != MultiLeaderPathType::Invisible {
            for root in &d.leader_roots {
                for line in &root.lines {
                    let mut p: Pts = line.points.iter().map(|q| at(&c.m, *q)).collect();
                    if p.is_empty() {
                        continue;
                    }
                    let cp = at(&c.m, root.connection_point);
                    p.push(cp);
                    if ml.enable_dogleg && root.landing_distance > 0.0 {
                        p.push(cp + direction(&c.m, root.direction) * root.landing_distance);
                    }
                    let (a, b) = (p[0], p[1]);
                    self.line(&ls, p, false, c);
                    self.arrow(&ls, c, a, b, size);
                }
            }
        }
        if d.has_text_contents && !d.text_string.is_empty() {
            let mut ts = st.named("Text");
            ts.color = self.color_of(&d.text_color, st.layer, c);
            let dir = d.text_direction;
            let style = d.text_style_handle.and_then(|h| self.doc.text_styles.iter().find(|s| s.handle == h));
            let p = Paragraph {
                value: &d.text_string,
                ins: d.text_location,
                rot: if dir.x == 0.0 && dir.y == 0.0 { d.text_rotation } else { dir.y.atan2(dir.x) },
                flip: 1.0,
                height: if d.text_height > 0.0 { d.text_height } else { 2.5 },
                width: d.text_width,
                spacing: d.line_spacing_factor,
                // Im Kontext bedeutet der Wert nur links, Mitte, rechts
                attach: (d.text_attachment_point as i32 - 1).rem_euclid(3) + 1,
                wf: style.map(|s| s.width_factor).filter(|w| *w > 0.0).unwrap_or(1.0),
            };
            self.paragraph(&ts, c, p);
        }
        if d.has_block_contents
            && let Some(b) = d.block_content_handle.and_then(|h| self.blocks.get(&h).copied())
        {
            let (k, bp) = (d.block_content_scale, b.base_point);
            let m = c.m
                * ocs(d.block_content_normal)
                * shift(d.block_content_location)
                * M3::rot_z(d.block_rotation)
                * M3::scale(nonzero(k.x), nonzero(k.y), nonzero(k.z))
                * M3::shift(-bp.x, -bp.y, -bp.z);
            if let Some(sub) = self.sub(&ml.common, c, m) {
                self.block(b, &sub);
            }
        }
    }

    fn mline(&mut self, mn: &MLine, c: &Ctx) {
        let st = self.style(&mn.common, c, "Multilinie");
        let style = mn.style_handle.and_then(|h| self.mline_styles.get(&h).copied());
        let n = mn.vertices.iter().map(|v| v.segments.len()).max().unwrap_or(0);
        for i in 0..n {
            let pts: Pts = mn
                .vertices
                .iter()
                .map(|v| {
                    let o = v.segments.get(i).and_then(|s| s.parameters.first()).copied().unwrap_or(0.0);
                    c.m.apply(v.position.x + v.miter.x * o, v.position.y + v.miter.y * o, v.position.z + v.miter.z * o)
                })
                .collect();
            let mut st = st.clone();
            if let Some(el) = style.and_then(|s| s.elements.get(i))
                && mn.common.color == Color::ByLayer
            {
                st.color = self.color_of(&el.color, st.layer, c);
            }
            self.line(&st, pts, mn.is_closed(), c);
        }
    }

    fn wires(&mut self, e: &EntityCommon, wires: &[Wire], c: &Ctx) {
        let st = self.style(e, c, "3D-Körper").plain();
        for w in wires.iter().filter(|w| w.points.len() > 1) {
            let mut m = c.m;
            if w.has_transform {
                let k = nonzero(w.scale.x);
                let (x, y, z, t) = (w.x_axis, w.y_axis, w.z_axis, w.translation);
                m = m
                    * M3 {
                        a: x.x * k,
                        d: x.y * k,
                        g: x.z * k,
                        b: y.x * k,
                        e: y.y * k,
                        h: y.z * k,
                        c: z.x * k,
                        f: z.y * k,
                        i: z.z * k,
                        x: t.x,
                        y: t.y,
                        z: t.z,
                    };
            }
            self.line(&st, w.points.iter().map(|q| at(&m, *q)).collect(), false, c);
        }
    }

    /// Ersatzdarstellung, die Fachaufsätze (z. B. AutoCAD Architecture: Wände, Türen) mitspeichern.
    fn proxy(&mut self, e: &EntityCommon, c: &Ctx) {
        use CheckedProxyGraphicRecord as R;
        use ProxyGraphicCommand as G;
        let Some(g) = e.graphic_data.as_deref().and_then(|d| CheckedProxyGraphics::decode_checked(d).ok()) else { return };
        let base = self.style(e, c, "Fachobjekt");
        let mut st = base.clone();
        let mut stack = Vec::new();
        let mut m = c.m;
        let mut filled = false;
        let text = |me: &mut Self, st: &Style, m: &M3, p: Vector3, d: Vector3, h: f64, wf: f64, t: &str| {
            let (s, k) = d.y.atan2(d.x).sin_cos();
            let wf = if wf > 0.0 { wf } else { 1.0 };
            me.text(st, c, cadtext::plain(t), at(m, p), m.vec(k * h * wf, s * h * wf, 0.0), m.vec(-s * h, k * h, 0.0), 0.0, VAlign::Baseline);
        };
        for r in &g.records {
            match r {
                R::FillOff => filled = false,
                R::UnicodeText(t) => text(self, &st, &m, t.position, t.direction, t.height, t.width_factor, &t.text),
                R::Unknown { .. } => {}
                R::Command(g) => match g {
                    G::PushTransform(t) => {
                        stack.push(m);
                        m = m * M3::from_rows(t);
                    }
                    G::PushTransform2(d) => {
                        stack.push(m);
                        if let Some(t) = matrix(d) {
                            m = m * M3::from_rows(&t);
                        }
                    }
                    G::PopTransform => m = stack.pop().unwrap_or(m),
                    G::ColorIndex(i) => st.color = if (1..=255).contains(i) { argb(&Color::Index(*i as u8)) } else { base.color },
                    G::EncodedColor(v) => {
                        let v = *v;
                        st.color = match v >> 24 {
                            0xC2 => 0xFF00_0000 | v & 0xFF_FFFF,
                            0xC3 if (1..=255).contains(&(v & 0xFFFF)) => argb(&Color::Index(v as u8)),
                            0xC1 => c.color,
                            _ => base.color,
                        }
                    }
                    G::Fill(on) => filled = *on,
                    G::Circle { center, radius, normal } => {
                        self.curve(&st, c, m * ocs(*normal), unrotate(*center, *normal), *radius, 0.0, TAU)
                    }
                    G::CircularArc { center, radius, normal, start_direction, sweep_angle, .. } => {
                        // Startrichtung ins Objektsystem zurückdrehen
                        let v = unrotate(*start_direction, *normal);
                        self.curve(&st, c, m * ocs(*normal), unrotate(*center, *normal), *radius, v.y.atan2(v.x), *sweep_angle)
                    }
                    G::Circle3(p) => self.three(&st, c, p.map(|q| at(&m, q)), true),
                    G::CircularArc3 { points, .. } => self.three(&st, c, points.map(|q| at(&m, q)), false),
                    G::Polygon(p) if filled && p.len() > 2 => self.fill(&st, p.iter().map(|q| at(&m, *q)).collect(), c),
                    G::Polygon(p) => self.line(&st, p.iter().map(|q| at(&m, *q)).collect(), true, c),
                    G::Polyline(p) | G::PolylineWithNormal { vertices: p, .. } => {
                        self.line(&st, p.iter().map(|q| at(&m, *q)).collect(), false, c)
                    }
                    G::LwPolyline(l) => {
                        let v: Vec<PathPoint> = l
                            .points
                            .iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let w = l.widths.get(i).copied().unwrap_or([0.0; 2]);
                                (p2(p[0], p[1]), l.bulges.get(i).copied().unwrap_or(0.0), w[0], w[1])
                            })
                            .collect();
                        let o = l.extrusion.map_or(M3::ID, ocs);
                        self.path(&st, c, m * o, l.elevation.unwrap_or(0.0), l.is_closed(), l.const_width.unwrap_or(0.0), &v);
                    }
                    G::StyledUnicodeText(t) => text(self, &st, &m, t.position, t.direction, t.height, t.width_factor, &t.text),
                    G::LegacyText(t) => {
                        let s: String = t.text.iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
                        text(self, &st, &m, t.position, t.direction, t.height, t.width_factor, &s)
                    }
                    G::Shell { vertices, face_list, .. } => {
                        let v: Vec<P2> = vertices.iter().map(|q| at(&m, *q)).collect();
                        let mut i = 0;
                        while let Some(n) = face_list.get(i).map(|n| n.unsigned_abs() as usize) {
                            let to = (i + 1 + n).min(face_list.len());
                            let f: Pts = face_list[i + 1..to].iter().filter_map(|k| v.get(usize::try_from(*k).ok()?).copied()).collect();
                            self.line(&st, f, true, c);
                            i += 1 + n;
                        }
                    }
                    G::Mesh { rows, columns, vertices, .. } => {
                        let v: Vec<P2> = vertices.iter().map(|q| at(&m, *q)).collect();
                        self.grid(&st.clone().plain(), c, &v, *rows as usize, *columns as usize, false, false);
                    }
                    _ => {}
                },
            }
        }
    }

    /// Kreis oder Bogen durch drei Punkte.
    fn three(&mut self, st: &Style, c: &Ctx, [p, q, r]: [P2; 3], full: bool) {
        let d = 2.0 * (p.x * (q.y - r.y) + q.x * (r.y - p.y) + r.x * (p.y - q.y));
        if d.abs() < 1e-12 {
            return self.line(st, smallvec![p, q, r], false, c);
        }
        let (a, b, e) = (p.dot(p), q.dot(q), r.dot(r));
        let o = p2(
            (a * (q.y - r.y) + b * (r.y - p.y) + e * (p.y - q.y)) / d,
            (a * (r.x - q.x) + b * (p.x - r.x) + e * (q.x - p.x)) / d,
        );
        let rad = o.dist(p);
        let (t0, t1) = ((p.y - o.y).atan2(p.x - o.x), (r.y - o.y).atan2(r.x - o.x));
        let mut k = st.prim(Kind::Arc, smallvec![o, p2(rad, 0.0), p2(0.0, rad)]);
        (k.a0, k.sweep) = if full {
            (0.0, TAU)
        } else if (q - p).cross(r - q) > 0.0 {
            (t0, sweep(t0, t1))
        } else {
            (t1, sweep(t1, t0))
        };
        self.add(k, c);
    }

    // ------------------------------------------------------------------ Layout

    fn viewport(&mut self, v: &Viewport) {
        if is_sheet(v) || !(v.width > 0.0 && v.height > 0.0 && v.view_height > 0.0) || !v.is_on() {
            return;
        }
        let k = v.height / v.view_height;
        // Blickachsen der Ansicht; bei Draufsicht die Einheitsmatrix
        let inv = ocs(v.view_direction).transposed();
        let t = v.view_target;
        let m = M3::shift(v.center.x, v.center.y, 0.0)
            * M3::scale(k, k, k)
            * M3::shift(-v.view_center.x, -v.view_center.y, 0.0)
            * M3::rot_z(v.twist_angle)
            * inv
            * M3::shift(-t.x, -t.y, -t.z);
        let bbox = Box2::new(v.center.x - v.width / 2.0, v.center.y - v.height / 2.0, v.center.x + v.width / 2.0, v.center.y + v.height / 2.0);
        self.s.clips.push(ClipRect { bbox, scale: k });
        let frozen: HashSet<u32> = v
            .frozen_layers
            .iter()
            .filter_map(|h| self.doc.layers.iter().find(|l| l.handle == *h).map(|l| l.name.as_str()))
            .map(|n| self.layer(n))
            .collect();
        let c = Ctx {
            m,
            clip: (self.s.clips.len() - 1) as i16,
            keep: Some(bbox),
            frozen: (!frozen.is_empty()).then(|| Rc::new(frozen)),
            ..Ctx::root()
        };
        self.model(&c);
    }

    fn finish_rays(&mut self) {
        if self.rays.is_empty() {
            return;
        }
        let b = self.s.fit();
        let len = b.size().max(1.0) * 20.0;
        for r in std::mem::take(&mut self.rays) {
            let l = r.d.len();
            if !(l >= 1e-12) {
                continue;
            }
            // vom Plan her aufspannen, auch wenn der Basispunkt weit weg liegt
            let d = r.d * ((len + r.o.dist(b.center())) / l);
            let mut p = r.st.prim(Kind::Line, smallvec![if r.both { r.o - d } else { r.o }, r.o + d]);
            p.free = true;
            self.add(p, &Ctx::root());
        }
    }
}

fn text_h(h: HorizontalAlignment) -> TextHorizontalAlignment {
    use HorizontalAlignment as A;
    use TextHorizontalAlignment as B;
    match h {
        A::Left => B::Left,
        A::Center => B::Center,
        A::Right => B::Right,
        A::Aligned => B::Aligned,
        A::Middle => B::Middle,
        A::Fit => B::Fit,
    }
}
fn text_v(v: VerticalAlignment) -> TextVerticalAlignment {
    use TextVerticalAlignment as B;
    use VerticalAlignment as A;
    match v {
        A::Baseline => B::Baseline,
        A::Bottom => B::Bottom,
        A::Middle => B::Middle,
        A::Top => B::Top,
    }
}

fn matrix(d: &[u8]) -> Option<[f64; 16]> {
    let mut t = [0.0; 16];
    for (i, v) in t.iter_mut().enumerate() {
        *v = f64::from_le_bytes(d.get(i * 8..i * 8 + 8)?.try_into().ok()?);
    }
    t.iter().all(|v| v.is_finite()).then_some(t)
}

/// Bildrahmen: Rand in Pixelkoordinaten, y nach unten, Ursprung (-0.5, -0.5) links oben.
struct Frame {
    ins: Vector3,
    u: Vector3,
    v: Vector3,
    sx: f64,
    sy: f64,
}

impl Frame {
    fn outline(&self, m: &M3, b: &[acadrust::types::Vector2]) -> Pts {
        let px = |x: f64, y: f64| {
            let (u, v) = (x + 0.5, self.sy - (y + 0.5));
            m.apply(self.ins.x + self.u.x * u + self.v.x * v, self.ins.y + self.u.y * u + self.v.y * v, self.ins.z)
        };
        let corners = |a: (f64, f64), b: (f64, f64)| smallvec![px(a.0, a.1), px(b.0, a.1), px(b.0, b.1), px(a.0, b.1)];
        match b {
            [a, b] => corners((a.x, a.y), (b.x, b.y)),
            [_, _, _, ..] => b.iter().map(|q| px(q.x, q.y)).collect(),
            _ => corners((-0.5, -0.5), (self.sx - 0.5, self.sy - 0.5)),
        }
    }
}

struct Row {
    a: P2,
    b: P2,
    /// Abstand des Stückanfangs vom Basispunkt der Reihe.
    phase: f64,
}

fn hatch_rows(rings: &[Vec<P2>], angle: f64, bp: P2, off: P2) -> Vec<Row> {
    let (s, c) = angle.sin_cos();
    let (d, n) = (p2(c, s), p2(-s, c));
    let (step, along) = (off.dot(n), off.dot(d));
    if !(step.abs() >= 1e-12) {
        return Vec::new();
    }
    let (mut k0, mut k1) = (f64::MAX, f64::MIN);
    for p in rings.iter().flatten() {
        let q = (*p - bp).dot(n) / step;
        k0 = k0.min(q);
        k1 = k1.max(q);
    }
    if !(k1 - k0 <= 20_000.0) {
        return Vec::new();
    }
    // Kanten nach Reihen einsortieren, statt jede Reihe gegen jede Kante zu prüfen
    let (first, last) = ((k0 - 1e-9).ceil() as i64, (k1 + 1e-9).floor() as i64);
    if last < first {
        return Vec::new();
    }
    let mut hits: Vec<Vec<f64>> = vec![Vec::new(); (last - first + 1) as usize];
    for r in rings {
        for i in 0..r.len() {
            let (a, b) = (r[i] - bp, r[(i + 1) % r.len()] - bp);
            let (qa, qb) = (a.dot(n) / step, b.dot(n) / step);
            if qa == qb {
                continue;
            }
            let mut k = first.max(qa.min(qb).ceil() as i64);
            while k <= last && (k as f64) < qa.max(qb) {
                // halboffen: Ecke zählt einmal
                hits[(k - first) as usize].push(a.dot(d) + (b.dot(d) - a.dot(d)) * (k as f64 - qa) / (qb - qa));
                k += 1;
            }
        }
    }
    let mut out = Vec::new();
    for (i, mut t) in hits.into_iter().enumerate() {
        t.sort_by(f64::total_cmp);
        let k = (first + i as i64) as f64;
        let o = bp + n * (k * step);
        for q in t.chunks_exact(2) {
            out.push(Row { a: o + d * q[0], b: o + d * q[1], phase: q[0] - k * along });
        }
    }
    out
}

/// Setzt die Kanten einer Schraffurgrenze zu einem Ring zusammen.
fn ring(path: &BoundaryPath) -> Vec<P2> {
    let mut parts: Vec<Vec<P2>> = Vec::new();
    for e in &path.edges {
        let mut l = Vec::new();
        match e {
            BoundaryEdge::Polyline(pl) => {
                let v = &pl.vertices;
                if v.is_empty() {
                    continue;
                }
                l.push(p2(v[0].x, v[0].y));
                for i in 0..v.len() {
                    let (a, b) = (v[i], v[(i + 1) % v.len()]);
                    add_bulge(&mut l, p2(a.x, a.y), p2(b.x, b.y), a.z);
                }
                if l.len() > 1 {
                    l.pop();
                }
                return l;
            }
            BoundaryEdge::Line(x) => l.extend([p2(x.start.x, x.start.y), p2(x.end.x, x.end.y)]),
            BoundaryEdge::CircularArc(a) => {
                arc_edge(&mut l, p2(a.center.x, a.center.y), p2(a.radius, 0.0), 1.0, a.start_angle, a.end_angle, a.counter_clockwise)
            }
            BoundaryEdge::EllipticArc(a) => arc_edge(
                &mut l,
                p2(a.center.x, a.center.y),
                p2(a.major_axis_endpoint.x, a.major_axis_endpoint.y),
                a.minor_axis_ratio,
                a.start_angle,
                a.end_angle,
                a.counter_clockwise,
            ),
            BoundaryEdge::Spline(sp) => {
                let cp: Vec<Vector3> = sp.control_points.iter().map(|q| Vector3 { x: q.x, y: q.y, z: 0.0 }).collect();
                let w: Vec<f64> = if sp.rational { sp.control_points.iter().map(|q| q.z).collect() } else { Vec::new() };
                let pts = nurbs(&cp, &w, &sp.knots, sp.degree, (cp.len() * 8).clamp(16, 800));
                l.extend(pts.as_ref().unwrap_or(&cp).iter().map(|q| p2(q.x, q.y)));
            }
        }
        if !l.is_empty() {
            parts.push(l);
        }
    }
    // Kanten aneinanderhängen; einzelne können verkehrt herum gespeichert sein
    let mut ring: Vec<P2> = Vec::new();
    for i in 0..parts.len() {
        let (a, b) = (parts[i][0], *parts[i].last().unwrap());
        let turn = match ring.last() {
            Some(e) => e.dist(b) < e.dist(a),
            None if parts.len() > 1 => {
                let (c, d) = (parts[1][0], *parts[1].last().unwrap());
                a.dist(c).min(a.dist(d)) < b.dist(c).min(b.dist(d))
            }
            None => false,
        };
        if turn {
            parts[i].reverse();
        }
        for q in &parts[i] {
            if ring.last().is_none_or(|e| e.dist(*q) > 0.0) {
                ring.push(*q);
            }
        }
    }
    ring
}

fn arc_edge(l: &mut Vec<P2>, c: P2, major: P2, ratio: f64, a0: f64, a1: f64, ccw: bool) {
    let mut w = (a1 - a0).rem_euclid(TAU);
    if !(w > 1e-9) {
        w = TAU;
    }
    let minor = p2(-major.y, major.x) * ratio;
    let n = ((w / TAU * 120.0) as usize).max(4);
    for i in 0..=n {
        // Im Uhrzeigersinn gespeicherte Bögen führen ihre Winkel gespiegelt
        let t = a0 + w * i as f64 / n as f64;
        let (s, k) = if ccw { t } else { -t }.sin_cos();
        l.push(c + major * k + minor * s);
    }
}

/// De-Boor-Auswertung; None, wenn der Knotenvektor nicht passt.
fn nurbs(cp: &[Vector3], w: &[f64], u: &[f64], degree: i32, n: usize) -> Option<Vec<Vector3>> {
    let p = usize::try_from(degree).ok().filter(|p| (1..=25).contains(p))?;
    if cp.len() <= p || u.len() != cp.len() + p + 1 {
        return None;
    }
    let rational = w.len() == cp.len() && w.iter().all(|x| *x > 0.0);
    let (a, b) = (u[p], u[cp.len()]);
    if !(b > a) {
        return None;
    }
    let mut out = Vec::with_capacity(n + 1);
    let mut d = vec![[0.0f64; 4]; p + 1];
    let mut k = p;
    for i in 0..=n {
        let t = a + (b - a) * i as f64 / n as f64;
        while k < cp.len() - 1 && t >= u[k + 1] {
            k += 1;
        }
        for (j, d) in d.iter_mut().enumerate() {
            let q = cp[j + k - p];
            let g = if rational { w[j + k - p] } else { 1.0 };
            *d = [q.x * g, q.y * g, q.z * g, g];
        }
        for r in 1..=p {
            for j in (r..=p).rev() {
                let lo = u[j + k - p];
                let den = u[j + 1 + k - r] - lo;
                let al = if den == 0.0 { 0.0 } else { (t - lo) / den };
                for x in 0..4 {
                    d[j][x] = (1.0 - al) * d[j - 1][x] + al * d[j][x];
                }
            }
        }
        let g = d[p][3];
        if g == 0.0 {
            return None;
        }
        out.push(Vector3 { x: d[p][0] / g, y: d[p][1] / g, z: d[p][2] / g });
    }
    Some(out)
}

/// Glatte Kurve durch gegebene Punkte (kubisch, Sehnenlänge als Parameter).
fn through_points(p: &[Vector3], closed: bool, t0: Vector3, t1: Vector3) -> Vec<Vector3> {
    let mut p = p.to_vec();
    if closed && p.first() != p.last() {
        p.push(p[0]);
    }
    p.dedup();
    let n = p.len();
    if n < 2 {
        return p;
    }
    let sub = |a: Vector3, b: Vector3| Vector3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z };
    let mix = |a: Vector3, k: f64, b: Vector3, l: f64| Vector3 { x: a.x * k + b.x * l, y: a.y * k + b.y * l, z: a.z * k + b.z * l };
    let len = |a: Vector3| (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
    let h: Vec<f64> = p.windows(2).map(|w| len(sub(w[1], w[0])).max(1e-12)).collect();
    let slope: Vec<Vector3> = (0..n - 1).map(|i| mix(sub(p[i + 1], p[i]), 1.0 / h[i], t0, 0.0)).collect();
    // Steigungen aus dem dreibändigen Gleichungssystem
    let (mut diag, mut rhs, mut up) = (vec![2.0; n], vec![slope[0]; n], vec![0.0; n]);
    let mut low = vec![0.0; n];
    let end = |t: Vector3| (len(t) > 1e-9 && !closed).then(|| mix(t, 1.0 / len(t), t, 0.0));
    match end(t0) {
        Some(t) => (diag[0], rhs[0]) = (1.0, t),
        None => (up[0], rhs[0]) = (1.0, mix(slope[0], 3.0, t0, 0.0)),
    }
    match end(t1) {
        Some(t) => (diag[n - 1], rhs[n - 1]) = (1.0, t),
        None => (low[n - 1], rhs[n - 1]) = (1.0, mix(slope[n - 2], 3.0, t0, 0.0)),
    }
    for i in 1..n - 1 {
        low[i] = h[i];
        up[i] = h[i - 1];
        diag[i] = 2.0 * (h[i - 1] + h[i]);
        rhs[i] = mix(slope[i - 1], 3.0 * h[i], slope[i], 3.0 * h[i - 1]);
    }
    for i in 1..n {
        let f = low[i] / diag[i - 1];
        diag[i] -= f * up[i - 1];
        rhs[i] = mix(rhs[i], 1.0, rhs[i - 1], -f);
    }
    let mut m = rhs.clone();
    m[n - 1] = mix(rhs[n - 1], 1.0 / diag[n - 1], t0, 0.0);
    for i in (0..n - 1).rev() {
        m[i] = mix(mix(rhs[i], 1.0, m[i + 1], -up[i]), 1.0 / diag[i], t0, 0.0);
    }
    let mut out = vec![p[0]];
    for i in 0..n - 1 {
        for k in 1..=16 {
            let t = k as f64 / 16.0;
            let (a, b) = (1.0 + t * t * (2.0 * t - 3.0), t * t * (3.0 - 2.0 * t));
            let (c, d) = (t * (1.0 - t) * (1.0 - t) * h[i], t * t * (t - 1.0) * h[i]);
            out.push(mix(mix(p[i], a, p[i + 1], b), 1.0, mix(m[i], c, m[i + 1], d), 1.0));
        }
    }
    out
}

/// Lesbarer Name für Objekte, die nicht gezeichnet werden.
fn nice(e: &EntityType) -> &'static str {
    match e {
        EntityType::Solid3D(_) => "3D-Körper",
        EntityType::Region(_) => "Region",
        EntityType::Body(_) => "ACIS-Körper",
        EntityType::Surface(_) => "3D-Oberfläche",
        EntityType::Mesh(_) => "Netz ohne Flächen",
        EntityType::Underlay(_) => "PDF-Hintergrund",
        EntityType::Ole2Frame(_) => "OLE-Objekt",
        EntityType::Tolerance(_) => "Form- und Lagetoleranz",
        EntityType::Shape(_) => "Symbol aus Schriftdatei (SHAPE)",
        EntityType::Light(_) => "Licht",
        EntityType::SectionSymbol(_) => "Schnittsymbol",
        EntityType::ViewBorder(_) => "Ansichtsrahmen",
        EntityType::Extended(_) => "Fachobjekt",
        _ => "unbekanntes Objekt",
    }
}

/// Bemassungen ohne eigenen Block bekommen hier ihre Darstellung aus dem Bemassungsstil.
pub fn dimension_parts(doc: &mut CadDocument) -> DimParts {
    let missing: Vec<EntityType> = doc
        .entities()
        .filter(|e| match e {
            EntityType::Dimension(d) => {
                doc.block_records.get(&d.base().block_name).is_none_or(|b| b.entity_handles.is_empty())
            }
            _ => false,
        })
        .cloned()
        .collect();
    missing
        .into_iter()
        .map(|e| {
            let mut parts = doc.explode_entity(&e);
            // Farbe und Ebene der Teile gelten im Block
            for p in &mut parts {
                if p.common().layer == e.common().layer {
                    p.common_mut().layer = "0".into();
                }
            }
            (e.common().handle, parts)
        })
        .filter(|(_, p)| !p.is_empty())
        .collect()
}

