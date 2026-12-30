//! Punkte, Rechtecke, Abbildungen und ebene Geometrie.

use std::f64::consts::{PI, TAU};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "[f64; 2]", into = "[f64; 2]")]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

impl From<[f64; 2]> for P2 {
    fn from(a: [f64; 2]) -> P2 {
        P2 { x: a[0], y: a[1] }
    }
}
impl From<P2> for [f64; 2] {
    fn from(p: P2) -> [f64; 2] {
        [p.x, p.y]
    }
}

pub const fn p2(x: f64, y: f64) -> P2 {
    P2 { x, y }
}

impl P2 {
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dist(self, o: P2) -> f64 {
        (self - o).len()
    }
    pub fn dot(self, b: P2) -> f64 {
        self.x * b.x + self.y * b.y
    }
    pub fn cross(self, b: P2) -> f64 {
        self.x * b.y - self.y * b.x
    }
    pub fn ok(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}
impl Add for P2 {
    type Output = P2;
    fn add(self, o: P2) -> P2 {
        p2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P2 {
    type Output = P2;
    fn sub(self, o: P2) -> P2 {
        p2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for P2 {
    type Output = P2;
    fn mul(self, k: f64) -> P2 {
        p2(self.x * k, self.y * k)
    }
}

/// Achsenparalleles Rechteck; leer, solange kein Punkt dazukam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Default for Box2 {
    fn default() -> Self {
        Box2::EMPTY
    }
}

impl Box2 {
    pub const EMPTY: Box2 = Box2 { x0: f64::MAX, y0: f64::MAX, x1: f64::MIN, y1: f64::MIN };

    pub const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
        Box2 { x0, y0, x1, y1 }
    }
    pub fn of(pts: &[P2]) -> Box2 {
        let mut b = Box2::EMPTY;
        for p in pts {
            b.add(*p);
        }
        b
    }
    pub fn is_empty(&self) -> bool {
        self.x0 > self.x1 || self.y0 > self.y1
    }
    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    pub fn size(&self) -> f64 {
        self.w().max(self.h())
    }
    pub fn center(&self) -> P2 {
        p2((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
    pub fn add(&mut self, p: P2) {
        self.x0 = self.x0.min(p.x);
        self.x1 = self.x1.max(p.x);
        self.y0 = self.y0.min(p.y);
        self.y1 = self.y1.max(p.y);
    }
    pub fn add_box(&mut self, b: &Box2) {
        if !b.is_empty() {
            self.add(p2(b.x0, b.y0));
            self.add(p2(b.x1, b.y1));
        }
    }
    pub fn hits(&self, b: &Box2) -> bool {
        self.x0 <= b.x1 && self.x1 >= b.x0 && self.y0 <= b.y1 && self.y1 >= b.y0
    }
    pub fn has(&self, p: P2) -> bool {
        p.x >= self.x0 && p.x <= self.x1 && p.y >= self.y0 && p.y <= self.y1
    }
    pub fn grow(&self, d: f64) -> Box2 {
        Box2::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    pub fn around(p: P2, r: f64) -> Box2 {
        Box2::new(p.x - r, p.y - r, p.x + r, p.y + r)
    }
    pub fn intersect(&self, c: &Box2) -> Box2 {
        Box2::new(self.x0.max(c.x0), self.y0.max(c.y0), self.x1.min(c.x1), self.y1.min(c.y1))
    }
}

/// Räumliche affine Abbildung; gezeichnet wird immer die Draufsicht (x, y).
/// Spaltenvektoren (a,d,g) (b,e,h) (c,f,i) und Verschiebung.
#[derive(Clone, Copy, Debug)]
pub struct M3 {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
    pub g: f64,
    pub h: f64,
    pub i: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl M3 {
    pub const ID: M3 =
        M3 { a: 1.0, b: 0.0, c: 0.0, d: 0.0, e: 1.0, f: 0.0, g: 0.0, h: 0.0, i: 1.0, x: 0.0, y: 0.0, z: 0.0 };

    pub fn shift(x: f64, y: f64, z: f64) -> M3 {
        M3 { x, y, z, ..M3::ID }
    }
    pub fn scale(x: f64, y: f64, z: f64) -> M3 {
        M3 { a: x, e: y, i: z, ..M3::ID }
    }
    pub fn rot_z(r: f64) -> M3 {
        let (s, c) = r.sin_cos();
        M3 { a: c, b: -s, d: s, e: c, ..M3::ID }
    }

    /// Objektkoordinaten (OCS) nach Welt, Achsenregel von AutoCAD.
    pub fn ocs(nx: f64, ny: f64, nz: f64) -> M3 {
        let l = (nx * nx + ny * ny + nz * nz).sqrt();
        if !(l >= 1e-12) {
            return M3::ID;
        }
        let (nx, ny, nz) = (nx / l, ny / l, nz / l);
        if nz > 1.0 - 1e-12 {
            return M3::ID;
        }
        let (ax, ay, az) = if nx.abs() < 1.0 / 64.0 && ny.abs() < 1.0 / 64.0 { (nz, 0.0, -nx) } else { (-ny, nx, 0.0) };
        let al = (ax * ax + ay * ay + az * az).sqrt();
        let (ax, ay, az) = (ax / al, ay / al, az / al);
        let (bx, by, bz) = (ny * az - nz * ay, nz * ax - nx * az, nx * ay - ny * ax);
        M3 { a: ax, d: ay, g: az, b: bx, e: by, h: bz, c: nx, f: ny, i: nz, x: 0.0, y: 0.0, z: 0.0 }
    }

    /// Umkehrung einer reinen Drehung.
    pub fn transposed(&self) -> M3 {
        M3 { a: self.a, b: self.d, c: self.g, d: self.b, e: self.e, f: self.h, g: self.c, h: self.f, i: self.i, x: 0.0, y: 0.0, z: 0.0 }
    }

    /// Zeilenweise 4×4-Matrix (Spaltenvektoren, Verschiebung in der vierten Spalte).
    pub fn from_rows(m: &[f64; 16]) -> M3 {
        M3 { a: m[0], b: m[1], c: m[2], x: m[3], d: m[4], e: m[5], f: m[6], y: m[7], g: m[8], h: m[9], i: m[10], z: m[11] }
    }

    pub fn apply3(&self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        (
            self.a * x + self.b * y + self.c * z + self.x,
            self.d * x + self.e * y + self.f * z + self.y,
            self.g * x + self.h * y + self.i * z + self.z,
        )
    }
    pub fn apply(&self, x: f64, y: f64, z: f64) -> P2 {
        p2(self.a * x + self.b * y + self.c * z + self.x, self.d * x + self.e * y + self.f * z + self.y)
    }
    pub fn vec(&self, x: f64, y: f64, z: f64) -> P2 {
        p2(self.a * x + self.b * y + self.c * z, self.d * x + self.e * y + self.f * z)
    }
    /// Mittlerer Längenfaktor in der Ebene.
    pub fn size(&self) -> f64 {
        (self.a * self.e - self.b * self.d).abs().sqrt()
    }
}

impl Mul for M3 {
    type Output = M3;
    fn mul(self, r: M3) -> M3 {
        let l = self;
        M3 {
            a: l.a * r.a + l.b * r.d + l.c * r.g,
            b: l.a * r.b + l.b * r.e + l.c * r.h,
            c: l.a * r.c + l.b * r.f + l.c * r.i,
            d: l.d * r.a + l.e * r.d + l.f * r.g,
            e: l.d * r.b + l.e * r.e + l.f * r.h,
            f: l.d * r.c + l.e * r.f + l.f * r.i,
            g: l.g * r.a + l.h * r.d + l.i * r.g,
            h: l.g * r.b + l.h * r.e + l.i * r.h,
            i: l.g * r.c + l.h * r.f + l.i * r.i,
            x: l.a * r.x + l.b * r.y + l.c * r.z + l.x,
            y: l.d * r.x + l.e * r.y + l.f * r.z + l.y,
            z: l.g * r.x + l.h * r.y + l.i * r.z + l.z,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BulgeArc {
    pub c: P2,
    pub r: f64,
    pub start: f64,
    pub sweep: f64,
}

/// Mittelpunkt, Radius und Winkel eines Bogens aus Sehne und Ausbuchtung (bulge).
pub fn bulge_arc(a: P2, b: P2, bulge: f64) -> Option<BulgeArc> {
    if !(bulge.abs() >= 1e-9) || a.dist(b) < 1e-12 {
        return None;
    }
    let h = (1.0 - bulge * bulge) / (4.0 * bulge); // Abstand Mitte–Zentrum in Sehnenlängen
    let d = b - a;
    let c = p2((a.x + b.x) / 2.0 - d.y * h, (a.y + b.y) / 2.0 + d.x * h);
    Some(BulgeArc { c, r: c.dist(a), start: (a.y - c.y).atan2(a.x - c.x), sweep: 4.0 * bulge.atan() })
}

/// Hängt den Bogen a→b als Punkte an (ohne a, mit b).
pub fn add_bulge(to: &mut Vec<P2>, a: P2, b: P2, bulge: f64) {
    if let Some(k) = bulge_arc(a, b, bulge) {
        let n = ((k.sweep.abs() / (PI / 48.0)).ceil() as usize).max(4);
        for i in 1..n {
            let (s, c) = (k.start + k.sweep * i as f64 / n as f64).sin_cos();
            to.push(p2(k.c.x + k.r * c, k.c.y + k.r * s));
        }
    }
    to.push(b);
}

/// Nächster Punkt auf der Strecke.
pub fn on_segment(p: P2, a: P2, b: P2) -> P2 {
    let d = b - a;
    let l = d.dot(d);
    let t = if l < 1e-24 { 0.0 } else { ((p - a).dot(d) / l).clamp(0.0, 1.0) };
    a + d * t
}

pub fn cross_point(a: P2, b: P2, c: P2, d: P2) -> Option<P2> {
    let (r, s) = (b - a, d - c);
    let k = r.cross(s);
    if k.abs() < 1e-12 * (r.len() * s.len() + 1e-300) {
        return None;
    }
    let (t, u) = ((c - a).cross(s) / k, (c - a).cross(r) / k);
    let span = -1e-9..=1.0 + 1e-9;
    (span.contains(&t) && span.contains(&u)).then(|| a + r * t)
}

pub fn area(p: &[P2]) -> f64 {
    // relativ zum ersten Punkt, damit Landeskoordinaten keine Stellen kosten
    let mut s = 0.0;
    for i in 0..p.len() {
        s += (p[i] - p[0]).cross(p[(i + 1) % p.len()] - p[0]);
    }
    s.abs() / 2.0
}

pub fn length(p: &[P2], closed: bool) -> f64 {
    let mut s: f64 = p.windows(2).map(|w| w[0].dist(w[1])).sum();
    if closed && p.len() > 2 {
        s += p[0].dist(p[p.len() - 1]);
    }
    s
}

/// Schneidet die Strecke auf das Rechteck zu.
pub fn clip_segment(v: &Box2, a: P2, b: P2) -> Option<(P2, P2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-d.x, a.x - v.x0), (d.x, v.x1 - a.x), (-d.y, a.y - v.y0), (d.y, v.y1 - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return None;
            }
            t0 = t0.max(r);
        } else {
            if r < t0 {
                return None;
            }
            t1 = t1.min(r);
        }
    }
    Some((if t0 > 0.0 { a + d * t0 } else { a }, if t1 < 1.0 { a + d * t1 } else { b }))
}

/// Punkt in Ringen, gerade/ungerade gezählt.
pub fn inside<'a>(rings: impl Iterator<Item = &'a [P2]>, at: P2) -> bool {
    let mut inside = false;
    for r in rings {
        let mut j = r.len().wrapping_sub(1);
        for i in 0..r.len() {
            let (a, b) = (r[i], r[j]);
            if (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

/// Winkelspanne von a nach b, immer positiv und höchstens eine Umdrehung.
pub fn sweep(a: f64, b: f64) -> f64 {
    let w = (b - a) % TAU;
    if w <= 1e-9 { w + TAU } else { w }
}
