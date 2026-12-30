//! Messungen und ihre lesbare Ausgabe.

use crate::geom::{self, P2, p2};
use crate::scene::{Kind, Prim, Scene};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureKind {
    Distance,
    Chain,
    Area,
    Angle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Auto,
    Mm,
    Cm,
    M,
}

/// Zahl mit fester Mindest- und Höchstzahl Nachkommastellen, Punkt und ’ als Tausendertrenner.
pub fn number(v: f64, min: usize, max: usize) -> String {
    let mut s = format!("{:.*}", max, v.abs());
    if let Some(dot) = s.find('.') {
        while s.len() > dot + 1 + min && s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    let int = s.find('.').unwrap_or(s.len());
    let mut o = String::new();
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        o.push('-');
    }
    for (i, c) in s.char_indices() {
        if i > 0 && i < int && (int - i) % 3 == 0 {
            o.push('’');
        }
        o.push(c);
    }
    o
}

/// Rechnet Zeichnungseinheiten in lesbare Masse um.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    /// Aus der Datei oder von Hand gewählt.
    pub mm_per_unit: f64,
    /// Aus dem Kalibrieren.
    pub factor: f64,
    pub unit: Unit,
}

impl Default for Ruler {
    fn default() -> Self {
        Ruler { mm_per_unit: 1.0, factor: 1.0, unit: Unit::Auto }
    }
}

impl Ruler {
    pub fn mm(&self, raw: f64) -> f64 {
        raw * self.mm_per_unit * self.factor
    }

    pub fn len(&self, raw: f64) -> String {
        let mm = self.mm(raw);
        match self.unit {
            Unit::Auto if mm.abs() >= 1000.0 => number(mm / 1000.0, 3, 3) + " m",
            Unit::M => number(mm / 1000.0, 3, 3) + " m",
            Unit::Cm => number(mm / 10.0, 1, 2) + " cm",
            _ => number(mm, 0, 1) + " mm",
        }
    }

    pub fn area(&self, raw: f64) -> String {
        let f = self.mm_per_unit * self.factor;
        let mm2 = raw * f * f;
        match self.unit {
            Unit::Auto if mm2 >= 1e4 => number(mm2 / 1e6, 2, 3) + " m²",
            Unit::M => number(mm2 / 1e6, 2, 3) + " m²",
            Unit::Cm => number(mm2 / 100.0, 1, 2) + " cm²",
            _ => number(mm2, 0, 1) + " mm²",
        }
    }

    pub fn calibrated(&self) -> bool {
        (self.factor - 1.0).abs() > 1e-9
    }
}

pub fn deg(rad: f64) -> String {
    number(rad * 180.0 / PI, 1, 2) + "°"
}

/// „2.50“, „2,5 m“, „350cm“ oder „1200“ (Standard: fallback) nach Millimeter.
pub fn parse_length(s: &str, fallback: Unit) -> Option<f64> {
    let s: String = s.trim().to_lowercase().chars().filter(|c| !matches!(c, '’' | '\'' | ' ')).collect();
    let (num, k) = if let Some(n) = s.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("cm") {
        (n, 10.0)
    } else if let Some(n) = s.strip_suffix('m') {
        (n, 1000.0)
    } else {
        (s.as_str(), match fallback {
            Unit::M => 1000.0,
            Unit::Cm => 10.0,
            _ => 1.0,
        })
    };
    let v: f64 = num.replace(',', ".").parse().ok()?;
    (v > 0.0 && v.is_finite()).then_some(v * k)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub kind: MeasureKind,
    pub pts: Vec<P2>,
    /// Papier pro Modell (Ansichtsfenster im Layout), sonst 1.
    pub scale: f64,
}

impl Measurement {
    pub fn new(kind: MeasureKind) -> Self {
        Measurement { kind, pts: Vec::new(), scale: 1.0 }
    }
    /// So viele Punkte braucht es, dann ist die Messung fertig.
    pub fn need(&self) -> usize {
        match self.kind {
            MeasureKind::Distance => 2,
            MeasureKind::Angle => 3,
            _ => usize::MAX,
        }
    }
    pub fn valid(&self) -> bool {
        self.pts.len() >= if matches!(self.kind, MeasureKind::Area | MeasureKind::Angle) { 3 } else { 2 }
    }
    pub fn length(&self) -> f64 {
        geom::length(&self.pts, false) / self.scale
    }
    pub fn perimeter(&self) -> f64 {
        geom::length(&self.pts, true) / self.scale
    }
    pub fn area_raw(&self) -> f64 {
        geom::area(&self.pts) / (self.scale * self.scale)
    }
    /// Winkel am zweiten Punkt.
    pub fn angle(&self) -> f64 {
        let (a, b) = (self.pts[0] - self.pts[1], self.pts[2] - self.pts[1]);
        a.cross(b).atan2(a.dot(b)).abs()
    }

    pub fn main(&self, r: &Ruler) -> String {
        if !self.valid() {
            return String::new();
        }
        match self.kind {
            MeasureKind::Area => r.area(self.area_raw()),
            MeasureKind::Angle => deg(self.angle()),
            _ => r.len(self.length()),
        }
    }

    pub fn detail(&self, r: &Ruler) -> String {
        if !self.valid() {
            return String::new();
        }
        let p = &self.pts;
        match self.kind {
            MeasureKind::Distance => {
                let d = p[1] - p[0];
                let w = d.y.atan2(d.x);
                format!(
                    "Δx {}   Δy {}   {}",
                    r.len(d.x.abs() / self.scale),
                    r.len(d.y.abs() / self.scale),
                    deg(if w < 0.0 { w + TAU } else { w })
                )
            }
            MeasureKind::Chain => {
                let n = p.len();
                format!("{} Abschnitte, letzter {}", n - 1, r.len(p[n - 1].dist(p[n - 2]) / self.scale))
            }
            MeasureKind::Area => format!("Umfang {}", r.len(self.perimeter())),
            MeasureKind::Angle => {
                format!("Schenkel {} und {}", r.len(p[0].dist(p[1]) / self.scale), r.len(p[2].dist(p[1]) / self.scale))
            }
        }
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            MeasureKind::Area => "Fläche",
            MeasureKind::Angle => "Winkel",
            MeasureKind::Chain => "Kette",
            MeasureKind::Distance => "Distanz",
        }
    }

    /// Dasselbe Textformat wie in der Android-App.
    pub fn save(&self) -> String {
        let mut s = format!("{:?};{}", self.kind, self.scale);
        for p in &self.pts {
            s += &format!(";{},{}", p.x, p.y);
        }
        s
    }

    pub fn load(line: &str) -> Option<Measurement> {
        let mut f = line.split(';');
        let kind = match f.next()? {
            "Distance" => MeasureKind::Distance,
            "Chain" => MeasureKind::Chain,
            "Area" => MeasureKind::Area,
            "Angle" => MeasureKind::Angle,
            _ => return None,
        };
        let num = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let mut m = Measurement { kind, pts: Vec::new(), scale: num(f.next()?)? };
        for s in f {
            let (x, y) = s.split_once(',')?;
            m.pts.push(p2(num(x)?, num(y)?));
        }
        (m.valid() && m.scale > 0.0).then_some(m)
    }
}

/// Auskunft zu einem angeklickten Objekt.
pub fn describe(s: &Scene, p: &Prim, r: &Ruler) -> Vec<(&'static str, String)> {
    let k = 1.0
        / if p.clip >= 0 {
            s.clips[p.clip as usize].scale
        } else if s.paper {
            s.scale_at(&[])
        } else {
            1.0
        };
    let mut l = vec![("Ebene", s.layers[p.layer as usize].name.clone())];
    match p.kind {
        Kind::Arc if p.round() => {
            let rad = p.pts[1].len() * k;
            l.push(("Radius", r.len(rad)));
            l.push(("Durchmesser", r.len(rad * 2.0)));
            if p.full_arc() {
                l.push(("Umfang", r.len(TAU * rad)));
                l.push(("Fläche", r.area(PI * rad * rad)));
            } else {
                l.push(("Bogenlänge", r.len(rad * p.sweep.abs())));
                l.push(("Winkel", deg(p.sweep.abs())));
            }
        }
        Kind::Arc => l.push(("Länge", r.len(geom::length(&p.flatten(720), false) * k))),
        Kind::Line => {
            l.push((if p.closed { "Umfang" } else { "Länge" }, r.len(geom::length(&p.pts, p.closed) * k)));
            if p.closed && p.pts.len() > 2 {
                l.push(("Fläche", r.area(geom::area(&p.pts) * k * k)));
            }
            if p.pts.len() > 2 {
                l.push(("Punkte", p.pts.len().to_string()));
            }
        }
        Kind::Fill => {
            // Löcher abziehen: Verschachtelungstiefe zählen
            let rings: Vec<&[P2]> = p.rings().collect();
            let mut a = 0.0;
            for (i, ring) in rings.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
                let depth = rings.iter().enumerate().filter(|(j, o)| *j != i && geom::inside(std::iter::once(**o), ring[0])).count();
                a += geom::area(ring) * if depth % 2 == 0 { 1.0 } else { -1.0 };
            }
            l.push(("Fläche", r.area(a.abs() * k * k)));
        }
        Kind::Text => {
            l.push(("Text", p.text().to_string()));
            l.push(("Höhe", r.len(p.pts[2].len() * k)));
        }
        Kind::Point => {}
    }
    l
}
