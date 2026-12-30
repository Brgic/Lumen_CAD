//! Punktfang und Objektwahl, mit einem Verzeichnis für grosse Pläne.

use crate::geom::{self, Box2, P2, cross_point, on_segment};
use crate::scene::{BG, Kind, Prim, Scene};
use std::f64::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapType {
    None,
    End,
    Mid,
    Center,
    Quadrant,
    Cross,
    Near,
}

impl SnapType {
    pub fn label(self) -> &'static str {
        match self {
            SnapType::End => "Endpunkt",
            SnapType::Mid => "Mittelpunkt",
            SnapType::Center => "Zentrum",
            SnapType::Quadrant => "Quadrant",
            SnapType::Cross => "Schnittpunkt",
            SnapType::Near => "auf Linie",
            SnapType::None => "frei",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SnapHit {
    pub p: P2,
    pub kind: SnapType,
}

const GROUP: usize = 64;

/// Umhüllende Rechtecke in Gruppen, damit bei jeder Mausbewegung nur wenige Objekte geprüft werden.
#[derive(Clone, Debug, Default)]
pub struct Index {
    groups: Vec<Box2>,
    supers: Vec<Box2>,
    /// Zentren aller Bögen, nach x sortiert. Sie liegen oft ausserhalb der Box des Bogens.
    centers: Vec<(P2, u32)>,
}

fn union(b: &[Box2]) -> Box2 {
    b.iter().fold(Box2::EMPTY, |mut a, b| {
        a.add_box(b);
        a
    })
}

impl Index {
    pub fn new(s: &Scene) -> Index {
        let groups: Vec<Box2> = s
            .prims
            .chunks(GROUP)
            .map(|c| {
                c.iter().fold(Box2::EMPTY, |mut a, p| {
                    a.add_box(&p.bbox);
                    a
                })
            })
            .collect();
        let supers = groups.chunks(GROUP).map(union).collect();
        let mut centers: Vec<_> =
            s.prims.iter().enumerate().filter(|(_, p)| p.kind == Kind::Arc).map(|(i, p)| (p.pts[0], i as u32)).collect();
        centers.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x));
        Index { groups, supers, centers }
    }

    /// Nummern aller Elemente, deren Box die Zone berührt, in Zeichenreihenfolge.
    pub fn query<'a>(&'a self, s: &'a Scene, zone: Box2) -> impl Iterator<Item = usize> + 'a {
        self.supers
            .iter()
            .enumerate()
            .filter(move |(_, b)| b.hits(&zone))
            .flat_map(move |(i, _)| i * GROUP..((i + 1) * GROUP).min(self.groups.len()))
            .filter(move |g| self.groups[*g].hits(&zone))
            .flat_map(move |g| g * GROUP..((g + 1) * GROUP).min(s.prims.len()))
            .filter(move |i| s.prims[*i].bbox.hits(&zone))
    }

    fn near_centers(&self, at: P2, r: f64) -> &[(P2, u32)] {
        let a = self.centers.partition_point(|c| c.0.x < at.x - r);
        let b = self.centers.partition_point(|c| c.0.x <= at.x + r);
        &self.centers[a..b.max(a)]
    }
}

struct Search {
    at: P2,
    r: f64,
    zone: Box2,
    best: f64,
    hit: SnapHit,
    near: (f64, P2),
    /// Strecken in der Nähe mit der Nummer ihres Objekts.
    segs: Vec<(P2, P2, usize)>,
    current: usize,
}

impl Search {
    fn point(&mut self, p: P2, t: SnapType, handicap: f64) {
        let d = p.dist(self.at);
        if d <= self.r && d + handicap * self.r < self.best {
            self.best = d + handicap * self.r;
            self.hit = SnapHit { p, kind: t };
        }
    }
    fn curve(&mut self, a: P2, b: P2) {
        let q = on_segment(self.at, a, b);
        let d = q.dist(self.at);
        if d > self.r {
            return;
        }
        if d < self.near.0 {
            self.near = (d, q);
        }
        if self.segs.len() < 400 {
            self.segs.push((a, b, self.current));
        }
    }
}

fn reachable(s: &Scene, p: &Prim, at: P2) -> bool {
    s.layers[p.layer as usize].visible && p.color != BG && (p.clip < 0 || s.clips[p.clip as usize].bbox.has(at))
}

/// Sucht den besten Fangpunkt im Umkreis r (Zeichnungseinheiten).
pub fn find(s: &Scene, ix: &Index, at: P2, r: f64, extra: impl IntoIterator<Item = P2>) -> SnapHit {
    let zone = Box2::around(at, r);
    let none = SnapHit { p: at, kind: SnapType::None };
    let mut q = Search { at, r, zone, best: f64::MAX, hit: none, near: (r, at), segs: Vec::new(), current: 0 };
    for p in extra {
        q.point(p, SnapType::End, 0.0);
    }
    for (c, i) in ix.near_centers(at, r) {
        if reachable(s, &s.prims[*i as usize], at) {
            q.point(*c, SnapType::Center, 0.12);
        }
    }
    for i in ix.query(s, zone) {
        let p = &s.prims[i];
        if !reachable(s, p, at) {
            continue;
        }
        q.current = i;
        match p.kind {
            Kind::Point => q.point(p.pts[0], SnapType::End, 0.0),
            Kind::Arc => {
                if p.full_arc() {
                    for i in 0..4 {
                        q.point(p.arc_at(i as f64 * FRAC_PI_2), SnapType::Quadrant, 0.15);
                    }
                } else {
                    q.point(p.arc_at(p.a0), SnapType::End, 0.0);
                    q.point(p.arc_at(p.a0 + p.sweep), SnapType::End, 0.0);
                    q.point(p.arc_at(p.a0 + p.sweep / 2.0), SnapType::Mid, 0.15);
                }
                arc_pieces(p, p.a0, p.a0 + p.sweep, 8, &zone, r, &mut |a, b| q.curve(a, b));
            }
            Kind::Line | Kind::Fill => {
                let ring = p.is_ring();
                for pts in p.rings() {
                    if pts.len() == 1 {
                        q.point(pts[0], SnapType::End, 0.0);
                    }
                    let n = pts.len();
                    for i in 0..if ring { n } else { n.saturating_sub(1) } {
                        let j = (i + 1) % n;
                        let (a, b) = (pts[i], pts[j]);
                        if a.x.max(b.x) < q.zone.x0 || a.x.min(b.x) > q.zone.x1 || a.y.max(b.y) < q.zone.y0 || a.y.min(b.y) > q.zone.y1 {
                            continue;
                        }
                        // Zwischenpunkte geglätteter Bögen sind keine echten Ecken
                        let (ca, cb) = (corner(pts, i, ring), corner(pts, j, ring));
                        if ca {
                            q.point(a, SnapType::End, 0.0);
                        }
                        if cb {
                            q.point(b, SnapType::End, 0.0);
                        }
                        if ca || cb {
                            q.point((a + b) * 0.5, SnapType::Mid, 0.15);
                        }
                        q.curve(a, b);
                    }
                }
            }
            Kind::Text => {}
        }
    }
    let segs = std::mem::take(&mut q.segs);
    for (i, a) in segs.iter().enumerate() {
        for b in &segs[i + 1..] {
            // Teilstücke derselben Kurve treffen sich in jedem Zwischenpunkt, das ist kein Schnittpunkt
            if a.2 == b.2 && (s.prims[a.2].kind == Kind::Arc || a.0 == b.1 || a.1 == b.0) {
                continue;
            }
            if let Some(x) = cross_point(a.0, a.1, b.0, b.1) {
                q.point(x, SnapType::Cross, 0.02);
            }
        }
    }
    if q.hit.kind != SnapType::None {
        q.hit
    } else if q.near.0 < r {
        SnapHit { p: q.near.1, kind: SnapType::Near }
    } else {
        none
    }
}

/// Teilt einen Bogen nur dort fein, wo er die Zone berührt (Abweichung höchstens r/200).
fn arc_pieces(p: &Prim, t0: f64, t1: f64, parts: usize, zone: &Box2, r: f64, out: &mut impl FnMut(P2, P2)) {
    let big = p.pts[1].len().max(p.pts[2].len());
    for i in 0..parts {
        let (a, b) = (t0 + (t1 - t0) * i as f64 / parts as f64, t0 + (t1 - t0) * (i + 1) as f64 / parts as f64);
        let half = (b - a).abs() / 2.0;
        let sag = big * (1.0 - half.min(1.5).cos());
        let (pa, pb) = (p.arc_at(a), p.arc_at(b));
        if !Box2::of(&[pa, pb]).grow(sag * 1.5).hits(zone) {
            continue;
        }
        if sag <= r / 200.0 || half < 1e-7 {
            out(pa, pb);
        } else {
            arc_pieces(p, a, b, 2, zone, r, out);
        }
    }
}

fn corner(p: &[P2], i: usize, ring: bool) -> bool {
    let n = p.len();
    if n < 12 || (!ring && (i == 0 || i == n - 1)) {
        return true;
    }
    let (u, v) = (p[i] - p[(i + n - 1) % n], p[(i + 1) % n] - p[i]);
    let l = u.len() * v.len();
    l < 1e-300 || u.dot(v) / l < 0.985 // mehr als rund 10°
}

/// Nächstes Objekt beim Anklicken.
pub fn pick(s: &Scene, ix: &Index, at: P2, r: f64) -> Option<usize> {
    let mut best = None;
    let mut bd = r;
    for i in ix.query(s, Box2::around(at, r)) {
        let p = &s.prims[i];
        if !reachable(s, p, at) {
            continue;
        }
        let mut d = f64::MAX;
        match p.kind {
            Kind::Text => {
                if p.bbox.has(at) {
                    d = r * 0.5;
                }
            }
            Kind::Point => d = p.pts[0].dist(at),
            Kind::Arc => {
                let zone = Box2::around(at, r);
                arc_pieces(p, p.a0, p.a0 + p.sweep, 8, &zone, r, &mut |a, b| d = d.min(on_segment(at, a, b).dist(at)));
            }
            Kind::Line | Kind::Fill => {
                for pts in p.rings() {
                    let n = pts.len();
                    for i in 0..if p.is_ring() { n } else { n.saturating_sub(1) } {
                        d = d.min(on_segment(at, pts[i], pts[(i + 1) % n]).dist(at));
                    }
                }
                if p.kind == Kind::Fill && d > r * 0.6 && geom::inside(p.rings(), at) {
                    d = r * 0.8; // Fläche nur, wenn keine Linie näher liegt
                }
            }
        }
        if d < bd {
            bd = d;
            best = Some(i);
        }
    }
    best
}
