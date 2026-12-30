//! Symbole gleichmässig auf eine Fläche oder Linie verteilen, vor allem Leuchten.

use lumen_arch_core::geom::{P2, p2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Anzahl gegeben, Abstand ergibt sich.
    Count,
    /// Abstand gegeben, Anzahl ergibt sich.
    Pitch,
    /// Beides gegeben, mittig gesetzt.
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub how: How,
    pub cols: u32,
    pub rows: u32,
    /// Raster in mm.
    pub dx: f64,
    pub dy: f64,
    /// Abstand zur Wand in mm; ohne Angabe etwa ein halbes Raster.
    pub edge: Option<f64>,
}

impl Default for Spread {
    fn default() -> Self {
        Spread { how: How::Count, cols: 3, rows: 2, dx: 1200.0, dy: 1200.0, edge: None }
    }
}

/// Höchstens so viele in einer Richtung, damit ein Tippfehler nichts lahmlegt.
pub const MAX: u32 = 100;

fn axis(len: f64, how: How, n: u32, d: f64, edge: Option<f64>) -> Vec<f64> {
    let n = n.clamp(1, MAX);
    let d = d.max(1.0);
    let centered = |n: u32| (0..n).map(|i| len / 2.0 + (i as f64 - (n - 1) as f64 / 2.0) * d).collect();
    match (how, edge) {
        (How::Count, None) => (0..n).map(|i| (i as f64 + 0.5) * len / n as f64).collect(),
        (How::Count, Some(_)) if n == 1 => vec![len / 2.0],
        (How::Count, Some(e)) => {
            let e = e.clamp(0.0, len / 2.0);
            (0..n).map(|i| e + (len - 2.0 * e) * i as f64 / (n - 1) as f64).collect()
        }
        (How::Pitch, None) => centered(((len / d + 1e-9).round() as u32).clamp(1, MAX)),
        (How::Pitch, Some(e)) => centered((((len - 2.0 * e).max(0.0) / d + 1e-9).floor() as u32 + 1).min(MAX)),
        (How::Both, _) => centered(n),
    }
}

impl Spread {
    /// Lagen in x und y auf einer Fläche von w × h mm.
    pub fn grid(&self, w: f64, h: f64) -> (Vec<f64>, Vec<f64>) {
        (axis(w, self.how, self.cols, self.dx, self.edge), axis(h, self.how, self.rows, self.dy, self.edge))
    }
    /// Lagen auf einer Strecke; es zählt die Anzahl nebeneinander.
    pub fn line(&self, len: f64) -> Vec<f64> {
        axis(len, self.how, self.cols, self.dx, self.edge)
    }
}

/// Rechteck, auch schräg im Plan: Ecke, Richtung der Breite, Breite und Höhe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub o: P2,
    pub u: P2,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn at(&self, x: f64, y: f64) -> P2 {
        self.o + self.u * x + p2(-self.u.y, self.u.x) * y
    }
    pub fn corners(&self) -> [P2; 4] {
        [self.at(0.0, 0.0), self.at(self.w, 0.0), self.at(self.w, self.h), self.at(0.0, self.h)]
    }
    /// Alle Punkte, Reihe für Reihe hin und zurück, damit eine Leitung kurz bleibt.
    pub fn points(&self, s: &Spread) -> (Vec<P2>, usize, usize) {
        let (xs, ys) = s.grid(self.w, self.h);
        let mut out = Vec::with_capacity(xs.len() * ys.len());
        for (r, y) in ys.iter().enumerate() {
            for c in 0..xs.len() {
                let c = if r % 2 == 0 { c } else { xs.len() - 1 - c };
                out.push(self.at(xs[c], *y));
            }
        }
        (out, xs.len(), ys.len())
    }
}

/// Entfernung vom Punkt entlang der Richtung (Länge 1) bis zur Strecke.
fn ray(o: P2, d: P2, a: P2, b: P2) -> Option<f64> {
    let e = b - a;
    let q = d.cross(e);
    if q.abs() < 1e-9 * e.len() {
        return None;
    }
    let (t, s) = ((a - o).cross(e) / q, (a - o).cross(d) / q);
    (t > 0.0 && (0.0..=1.0).contains(&s)).then_some(t)
}

/// Rechteckiger Raum um einen Punkt, begrenzt durch die Wandkanten (mm).
/// Mehrere Strahlen je Richtung sehen über Türöffnungen hinweg.
pub fn room(at: P2, edges: &[(P2, P2)]) -> Option<Area> {
    let far = |a: P2, b: P2| {
        let e = b - a;
        let t = ((at - a).dot(e) / e.dot(e)).clamp(0.0, 1.0);
        (a + e * t).dist(at)
    };
    // Richtung der nächsten längeren Wand, damit es auch bei schrägen Häusern stimmt
    let (a, b) = edges.iter().filter(|e| e.0.dist(e.1) >= 1500.0).min_by(|x, y| far(x.0, x.1).total_cmp(&far(y.0, y.1)))?;
    let mut u = (*b - *a) * (1.0 / a.dist(*b));
    while u.x < u.y.abs() - 1e-9 {
        u = p2(-u.y, u.x);
    }
    let v = p2(-u.y, u.x);
    let reach = |d: P2| {
        let side = p2(-d.y, d.x);
        let mut l: Vec<f64> = (-3..=3)
            .map(|i| {
                let o = at + side * (i as f64 * 150.0);
                edges.iter().filter_map(|e| ray(o, d, e.0, e.1)).fold(f64::INFINITY, f64::min)
            })
            .collect();
        l.sort_by(f64::total_cmp);
        Some(l[3]).filter(|t| *t < 40_000.0)
    };
    let (r, l, t, b) = (reach(u)?, reach(u * -1.0)?, reach(v)?, reach(v * -1.0)?);
    let area = Area { o: at - u * l - v * b, u, w: l + r, h: b + t };
    (area.w > 300.0 && area.h > 300.0).then_some(area)
}

/// Rückt Punkte auf gleiche Abstände zwischen den beiden äussersten.
pub fn even(pts: &[P2]) -> Vec<P2> {
    let mut far = (0.0, 0, 0);
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let d = pts[i].dist(pts[j]);
            if d > far.0 {
                far = (d, i, j);
            }
        }
    }
    let mut out = pts.to_vec();
    if pts.len() < 3 || far.0 <= 0.0 {
        return out;
    }
    let (a, b) = (pts[far.1], pts[far.2]);
    let mut order: Vec<usize> = (0..pts.len()).collect();
    order.sort_by(|i, j| (pts[*i] - a).dot(b - a).total_cmp(&(pts[*j] - a).dot(b - a)));
    for (n, i) in order.into_iter().enumerate() {
        out[i] = a + (b - a) * (n as f64 / (pts.len() - 1) as f64);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f64], b: &[f64]) {
        assert!(a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6), "{a:?} {b:?}");
    }

    #[test]
    fn anzahl_und_raster() {
        let s = Spread::default();
        let (x, y) = s.grid(6000.0, 4000.0);
        near(&x, &[1000.0, 3000.0, 5000.0]);
        near(&y, &[1000.0, 3000.0]);
        near(&Spread { edge: Some(600.0), ..s }.line(6000.0), &[600.0, 3000.0, 5400.0]);
        near(&Spread { how: How::Pitch, ..s }.line(6000.0), &[600.0, 1800.0, 3000.0, 4200.0, 5400.0]);
        // Rest wird auf beide Seiten verteilt
        near(&Spread { how: How::Pitch, edge: Some(500.0), ..s }.line(4000.0), &[800.0, 2000.0, 3200.0]);
        near(&Spread { how: How::Both, cols: 2, ..s }.line(6000.0), &[2400.0, 3600.0]);
        // Zu kleiner Raum: wenigstens eine in der Mitte
        near(&Spread { how: How::Pitch, ..s }.line(400.0), &[200.0]);
        assert_eq!(Spread { how: How::Pitch, dx: 0.0, ..s }.line(1e6).len(), MAX as usize);
    }

    #[test]
    fn raum_trotz_tuere_und_schraeg() {
        // Raum 4 × 3 m, Türöffnung 0.9 m in der unteren Wand
        let mut e = vec![
            (p2(0.0, 0.0), p2(1500.0, 0.0)),
            (p2(2400.0, 0.0), p2(4000.0, 0.0)),
            (p2(4000.0, 0.0), p2(4000.0, 3000.0)),
            (p2(4000.0, 3000.0), p2(0.0, 3000.0)),
            (p2(0.0, 3000.0), p2(0.0, 0.0)),
        ];
        let a = room(p2(1300.0, 1200.0), &e).unwrap();
        assert!((a.w - 4000.0).abs() < 1e-6 && (a.h - 3000.0).abs() < 1e-6 && a.o.len() < 1e-6, "{a:?}");
        let (s, c) = 20f64.to_radians().sin_cos();
        let turn = |p: P2| p2(p.x * c - p.y * s, p.x * s + p.y * c);
        e.iter_mut().for_each(|x| *x = (turn(x.0), turn(x.1)));
        let a = room(turn(p2(1000.0, 1200.0)), &e).unwrap();
        assert!((a.w - 4000.0).abs() < 1e-6 && (a.h - 3000.0).abs() < 1e-6, "{a:?}");
        assert_eq!(a.points(&Spread::default()).0.len(), 6);
        assert!(room(turn(p2(9000.0, 1200.0)), &e).is_none());
    }

    #[test]
    fn gleiche_abstaende() {
        let p = even(&[p2(0.0, 0.0), p2(1000.0, 0.0), p2(100.0, 50.0)]);
        assert_eq!(p[2], p2(500.0, 0.0));
        assert_eq!(p[1], p2(1000.0, 0.0));
    }
}
