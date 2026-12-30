//! Bereitet eine Zeichnung für die Grafikkarte auf. Läuft im Hintergrund, auf mehrere Kerne verteilt.

use crate::font::{DETAILS, font};
use bytemuck::{Pod, Zeroable};
use lumen_arch_core::geom::{Box2, P2, area, length, p2};
use lumen_arch_core::scene::{Camera, Kind, Prim, Scene, VAlign, text_width};
use lyon_tessellation::geom::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::ops::Range;

/// Ein Rechteck um eine Strecke oder ein Dreieck. Koordinaten sind doppelt genau in zwei f32 geteilt.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Inst {
    pub a: [f32; 4],
    pub b: [f32; 4],
    /// Dreieck: dritte Ecke. Strecke: Stärke in mm, Breite in Einheiten, Strichphase, Nummer des Strichmusters.
    pub c: [f32; 4],
    pub color: u32,
    /// Ebene (16 Bit) | Art (8 Bit) << 16
    pub info: u32,
}

pub const LINE: u32 = 0;
pub const TRI: u32 = 1;
pub const CROSS_H: u32 = 2;
pub const CROSS_V: u32 = 3;
/// Strich anstelle unlesbar kleiner Schrift.
pub const BAR: u32 = 4;
/// Rand einer Fläche, die sonst zwischen den Bildpunkten verschwindet.
pub const THIN: u32 = 5;
/// Stück eines Bogens: wird ab einer gewissen Vergrösserung durch frisch gerechnete Bögen ersetzt.
pub const ARC: u32 = 6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct GlyphInst {
    pub at: [f32; 4],
    pub u: [f32; 2],
    pub v: [f32; 2],
    pub color: u32,
    pub layer: u32,
}

/// Zusammenhängender Bereich, der als Ganzes übersprungen werden kann.
#[derive(Clone, Debug)]
pub struct Batch {
    pub range: Range<u32>,
    pub clip: i16,
    pub bbox: Box2,
}

pub struct GlyphBatch {
    pub range: Range<u32>,
    pub clip: i16,
    pub bbox: Box2,
    pub glyph: u32,
    /// Grösste Versalhöhe in Zeichnungseinheiten.
    pub height: f32,
}

#[derive(Default)]
pub struct Compiled {
    pub inst: Vec<Inst>,
    pub batches: Vec<Batch>,
    pub glyphs: Vec<GlyphInst>,
    pub glyph_batches: Vec<GlyphBatch>,
    /// Netze: für jedes Zeichen und jede Feinheit ein Indexbereich.
    pub mesh_vertices: Vec<[f32; 2]>,
    pub mesh_indices: Vec<u32>,
    pub meshes: Vec<[Range<u32>; 2]>,
    /// Strichmuster, je eine Zeile: Anzahl, Gesamtlänge, Längen.
    pub dashes: Vec<Vec<f32>>,
    /// Nummern aller Bögen in der Zeichnung.
    pub arcs: Vec<u32>,
    /// Bis zu so vielen Pixeln pro Einheit reichen die vorbereiteten Bögen.
    pub arc_detail: f64,
}

pub fn split(p: P2) -> [f32; 4] {
    let (x, y) = (p.x as f32, p.y as f32);
    [x, y, (p.x - x as f64) as f32, (p.y - y as f64) as f32]
}

/// Grösste Zahl Striche in einem Muster.
pub const MAX_DASH: usize = 62;

struct Part {
    inst: Vec<Inst>,
    batches: Vec<Batch>,
    texts: Vec<u32>,
    arcs: Vec<u32>,
}

/// Längen, ab denen ein Strichmuster sichtbar wird, und seine Nummer.
struct Dash {
    id: f32,
    total: f64,
}

fn dash_table(s: &Scene) -> (Vec<Vec<f32>>, HashMap<usize, Dash>) {
    let mut rows: Vec<Vec<f32>> = Vec::new();
    let mut seen: HashMap<Vec<u32>, usize> = HashMap::new();
    let mut by_ptr = HashMap::new();
    for d in s.prims.iter().filter_map(|p| p.dash.as_ref()) {
        by_ptr.entry(d.as_ptr() as usize).or_insert_with(|| {
            let total: f64 = d.iter().map(|x| x.abs()).sum();
            let mut row = vec![d.len().min(MAX_DASH) as f32, total as f32];
            row.extend(d.iter().take(MAX_DASH).map(|x| *x as f32));
            let key: Vec<u32> = row.iter().map(|x| x.to_bits()).collect();
            let id = *seen.entry(key).or_insert_with(|| {
                rows.push(row);
                rows.len()
            });
            Dash { id: id as f32, total }
        });
    }
    (rows, by_ptr)
}

struct Maker<'a> {
    s: &'a Scene,
    dashes: &'a HashMap<usize, Dash>,
    arc_tol: f64,
    thin: f64,
    out: Part,
    fill: FillTessellator,
    buf: VertexBuffers<[f32; 2], u32>,
}

const BATCH: usize = 4096;

impl Maker<'_> {
    fn push(&mut self, p: &Prim, kind: u32, a: P2, b: P2, c: [f32; 4]) {
        self.out.inst.push(Inst { a: split(a), b: split(b), c, color: p.color, info: p.layer & 0xFFFF | kind << 16 });
    }

    fn stroke(&mut self, p: &Prim, pts: &[P2], closed: bool, kind: u32) {
        // Zu kurz für das Strichmuster: durchgezogen wie in CAD
        let dash = p.dash.as_ref().and_then(|d| self.dashes.get(&(d.as_ptr() as usize))).filter(|d| p.bbox.size() >= d.total * 0.5);
        let (id, total) = dash.map_or((0.0, 1.0), |d| (d.id, d.total));
        let mut run = 0.0;
        let n = pts.len();
        if n == 1 {
            return self.push(p, kind, pts[0], pts[0], [p.weight, p.width, 0.0, 0.0]);
        }
        for i in 0..if closed && n > 2 { n } else { n - 1 } {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            self.push(p, kind, a, b, [p.weight, p.width, run as f32, id]);
            if id > 0.0 {
                run = (run + a.dist(b)) % total;
            }
        }
    }

    fn fill(&mut self, p: &Prim) {
        let total: f64 = p.rings().map(|r| length(r, true)).sum();
        if p.pts.len() <= 64 && total > 0.0 {
            let thick = 2.0 * p.rings().map(area).sum::<f64>() / total;
            if thick < self.thin {
                for r in p.rings() {
                    for i in 0..r.len() {
                        self.push(p, THIN, r[i], r[(i + 1) % r.len()], [thick as f32, 0.0, 0.0, 0.0]);
                    }
                }
            }
        }
        if p.starts.len() <= 1 && p.pts.len() == 3 {
            return self.push(p, TRI, p.pts[0], p.pts[1], split(p.pts[2]));
        }
        if p.starts.len() <= 1 && p.pts.len() == 4 && convex(&p.pts) {
            self.push(p, TRI, p.pts[0], p.pts[1], split(p.pts[2]));
            return self.push(p, TRI, p.pts[0], p.pts[2], split(p.pts[3]));
        }
        // Auf -500..500 bringen: genau genug für f32 und unabhängig von Landeskoordinaten
        let o = p.bbox.center();
        let k = 1000.0 / p.bbox.size().max(1e-9);
        let mut path = Path::builder();
        for r in p.rings().filter(|r| r.len() > 2) {
            let q = |v: P2| point(((v.x - o.x) * k) as f32, ((v.y - o.y) * k) as f32);
            path.begin(q(r[0]));
            for v in &r[1..] {
                path.line_to(q(*v));
            }
            path.end(true);
        }
        self.buf.clear();
        let opt = FillOptions::tolerance(0.01).with_fill_rule(FillRule::EvenOdd);
        let mut to = BuffersBuilder::new(&mut self.buf, |v: FillVertex| v.position().to_array());
        if self.fill.tessellate_path(&path.build(), &opt, &mut to).is_err() {
            self.buf.clear();
        }
        let buf = std::mem::take(&mut self.buf);
        let w = |i: u32| {
            let [x, y] = buf.vertices[i as usize];
            p2(o.x + x as f64 / k, o.y + y as f64 / k)
        };
        for t in buf.indices.chunks_exact(3) {
            self.push(p, TRI, w(t[0]), w(t[1]), split(w(t[2])));
        }
        self.buf = buf;
    }

    fn prim(&mut self, i: usize) {
        let p = &self.s.prims[i];
        match p.kind {
            Kind::Line => self.stroke(p, &p.pts, p.closed, LINE),
            Kind::Arc => {
                self.out.arcs.push(i as u32);
                let r = p.pts[1].len().max(p.pts[2].len()).max(1e-12);
                let step = 2.0 * (1.0 - (self.arc_tol / r).min(0.5)).acos();
                let n = ((p.sweep.abs() / step).ceil() as usize).clamp((p.sweep.abs() / TAU * 12.0).ceil() as usize, 720).max(2);
                let pts: Vec<P2> = (0..=n).map(|k| p.arc_at(p.a0 + p.sweep * k as f64 / n as f64)).collect();
                self.stroke(p, &pts, false, ARC);
            }
            Kind::Fill => self.fill(p),
            Kind::Point => {
                self.push(p, CROSS_H, p.pts[0], p.pts[0], [p.weight, 0.0, 0.0, 0.0]);
                self.push(p, CROSS_V, p.pts[0], p.pts[0], [p.weight, 0.0, 0.0, 0.0]);
            }
            Kind::Text => {
                self.out.texts.push(i as u32);
                let (u, v) = (p.pts[1], p.pts[2]);
                let w = text_width(p.text());
                let y = match p.va {
                    VAlign::Top => -0.5,
                    VAlign::Middle => 0.0,
                    _ => 0.5,
                };
                let a = p.pts[0] + u * (-p.ha as f64 * w) + v * y;
                self.push(p, BAR, a, a + u * w, [v.len() as f32, 0.0, 0.0, 0.0]);
            }
        }
    }

    fn run(mut self, prims: Range<usize>) -> Part {
        let mut start = 0;
        let (mut clip, mut bbox) = (-1, Box2::EMPTY);
        for i in prims {
            let p = &self.s.prims[i];
            if p.clip != clip || self.out.inst.len() - start >= BATCH {
                self.flush(start, clip, bbox);
                (start, clip, bbox) = (self.out.inst.len(), p.clip, Box2::EMPTY);
            }
            bbox.add_box(&p.bbox);
            self.prim(i);
        }
        self.flush(start, clip, bbox);
        self.out
    }

    fn flush(&mut self, start: usize, clip: i16, bbox: Box2) {
        let end = self.out.inst.len();
        if end > start {
            self.out.batches.push(Batch { range: start as u32..end as u32, clip, bbox });
        }
    }
}

fn convex(p: &[P2]) -> bool {
    let n = p.len();
    let s: Vec<f64> = (0..n).map(|i| (p[(i + 1) % n] - p[i]).cross(p[(i + 2) % n] - p[(i + 1) % n])).collect();
    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}

pub fn compile(s: &Scene) -> Compiled {
    let (dashes, by_ptr) = dash_table(s);
    let size = s.extents.size().max(1e-9);
    let arc_tol = size / 60_000.0;
    let n = s.prims.len();
    let cores = std::thread::available_parallelism().map_or(4, usize::from).min(16);
    let step = n.div_ceil(cores * 4).max(5000);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut parts: Vec<(usize, Part)> = std::thread::scope(|t| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let from = next.fetch_add(step, std::sync::atomic::Ordering::Relaxed);
                if from >= n {
                    return done;
                }
                let m = Maker {
                    s,
                    dashes: &by_ptr,
                    arc_tol,
                    thin: size / 400.0,
                    out: Part { inst: Vec::with_capacity(step), batches: Vec::new(), texts: Vec::new(), arcs: Vec::new() },
                    fill: FillTessellator::new(),
                    buf: VertexBuffers::new(),
                };
                done.push((from, m.run(from..(from + step).min(n))));
            }
        };
        let jobs: Vec<_> = (0..cores.min(n.div_ceil(step))).map(|_| t.spawn(work)).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    parts.sort_by_key(|p| p.0);
    let mut c = Compiled { dashes, arc_detail: 0.35 / arc_tol, ..Compiled::default() };
    c.inst.reserve_exact(parts.iter().map(|p| p.1.inst.len()).sum());
    let mut texts = Vec::new();
    for (_, p) in parts {
        let o = c.inst.len() as u32;
        c.inst.extend_from_slice(&p.inst);
        c.batches.extend(p.batches.into_iter().map(|b| Batch { range: b.range.start + o..b.range.end + o, ..b }));
        texts.extend(p.texts);
        c.arcs.extend(p.arcs);
    }
    letters(s, &texts, &mut c);
    c
}

/// Buchstaben nach Fenster, Zeichen und Grösse ordnen, damit gleiche zusammen gezeichnet werden.
fn letters(s: &Scene, texts: &[u32], c: &mut Compiled) {
    let f = font();
    let mut ids: HashMap<char, u32> = HashMap::new();
    let mut all: Vec<(i16, u32, i32, u32, GlyphInst, Box2)> = Vec::new();
    for i in texts {
        let p = &s.prims[*i as usize];
        let (u, v) = (p.pts[1], p.pts[2]);
        let level = v.len().log2().floor() as i32;
        let mut x = -p.ha as f64 * text_width(p.text());
        let y = match p.va {
            VAlign::Middle => -0.5,
            VAlign::Top => -1.0,
            _ => 0.0,
        };
        for ch in p.text().chars() {
            let at = p.pts[0] + u * x + v * y;
            x += f.advance(ch) as f64;
            if ch.is_whitespace() {
                continue;
            }
            let id = *ids.entry(ch).or_insert_with(|| {
                c.meshes.push(DETAILS.map(|tolerance| {
                    let m = f.mesh(ch, tolerance);
                    let (o, from) = (c.mesh_vertices.len() as u32, c.mesh_indices.len() as u32);
                    c.mesh_vertices.extend(m.vertices);
                    c.mesh_indices.extend(m.indices.iter().map(|i| i + o));
                    from..c.mesh_indices.len() as u32
                }));
                c.meshes.len() as u32 - 1
            });
            let g = GlyphInst {
                at: split(at),
                u: [u.x as f32, u.y as f32],
                v: [v.x as f32, v.y as f32],
                color: p.color,
                layer: p.layer & 0xFFFF,
            };
            all.push((p.clip, id, level, *i, g, p.bbox));
        }
    }
    all.sort_by_key(|g| (g.0, g.1, g.2, g.3));
    let mut i = 0;
    while i < all.len() {
        let k = (all[i].0, all[i].1, all[i].2);
        let mut bbox = Box2::EMPTY;
        let mut height = 0f32;
        let from = i;
        while i < all.len() && (all[i].0, all[i].1, all[i].2) == k && i - from < 512 {
            bbox.add_box(&all[i].5);
            let v = all[i].4.v;
            height = height.max(v[0].hypot(v[1]));
            i += 1;
        }
        c.glyph_batches.push(GlyphBatch { range: from as u32..i as u32, clip: k.0, bbox, glyph: k.1, height });
    }
    c.glyphs = all.into_iter().map(|g| g.4).collect();
}

/// Bögen im Ausschnitt, genau auf diese Vergrösserung gerechnet.
pub fn fine_arcs(s: &Scene, c: &Compiled, v: &Camera, dash_of: &dyn Fn(&Prim) -> (f32, f64), out: &mut Vec<Inst>, batches: &mut Vec<Batch>) {
    let view = v.view().grow(20.0 / v.k);
    for i in &c.arcs {
        let p = &s.prims[*i as usize];
        if !p.bbox.hits(&view) || !s.layers[p.layer as usize].visible {
            continue;
        }
        let start = out.len() as u32;
        let (id, total) = dash_of(p);
        let r = (p.pts[1].len() + p.pts[2].len()) / 2.0;
        pieces(p, p.a0, p.a0 + p.sweep, 8, &view, 0.2 / v.k, &mut |t, a, b| {
            let run = if id > 0.0 { (r * (t - p.a0).abs()) % total } else { 0.0 };
            out.push(Inst {
                a: split(a),
                b: split(b),
                c: [p.weight, p.width, run as f32, id],
                color: p.color,
                info: p.layer & 0xFFFF | LINE << 16,
            });
        });
        let end = out.len() as u32;
        match batches.last_mut() {
            Some(b) if b.clip == p.clip => b.range.end = end,
            _ if end > start => batches.push(Batch { range: start..end, clip: p.clip, bbox: view }),
            _ => {}
        }
        if out.len() > 200_000 {
            return;
        }
    }
}

fn pieces(p: &Prim, t0: f64, t1: f64, parts: usize, view: &Box2, tol: f64, out: &mut impl FnMut(f64, P2, P2)) {
    let big = p.pts[1].len().max(p.pts[2].len());
    for i in 0..parts {
        let a = t0 + (t1 - t0) * i as f64 / parts as f64;
        let b = t0 + (t1 - t0) * (i + 1) as f64 / parts as f64;
        let half = (b - a).abs() / 2.0;
        let sag = big * (1.0 - half.min(1.5).cos());
        let (pa, pb) = (p.arc_at(a), p.arc_at(b));
        if !Box2::of(&[pa, pb]).grow(sag * 1.5).hits(view) {
            continue;
        }
        if sag <= tol || half < 1e-8 {
            out(a, pa, pb);
        } else {
            pieces(p, a, b, 2, view, tol, out);
        }
    }
}
