//! Zeichnet die Elemente des Rechenkerns mit egui.

use crate::theme::regular;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use lumen_cad_core::arch::geom::{Box2, P2, clip_segment, p2};
use lumen_cad_core::arch::scene::{BG, Camera, FG, Kind, Prim, VAlign, text_width};

/// Ausschnitt auf dem Bildschirm. Die Kamera rechnet in Bildpunkten, egui in logischen Punkten.
#[derive(Clone, Copy)]
pub struct View {
    pub cam: Camera,
    pub rect: Rect,
    pub ppp: f32,
}

impl View {
    pub fn to(&self, p: P2) -> Pos2 {
        let q = self.cam.screen(p);
        let k = self.ppp as f64;
        // sehr weit entfernte Punkte begrenzen, damit f32 genügt
        self.rect.min + vec2((q.x / k).clamp(-1e5, 1e5) as f32, (q.y / k).clamp(-1e5, 1e5) as f32)
    }
    pub fn world(&self, p: Pos2) -> P2 {
        let d = (p - self.rect.min) * self.ppp;
        self.cam.world(d.x as f64, d.y as f64)
    }
    /// Logische Punkte pro Welteinheit.
    pub fn k(&self) -> f64 {
        self.cam.k / self.ppp as f64
    }
}

pub struct Ink {
    /// Welt pro Papiermillimeter, für Strichstärken.
    pub scale: f64,
    pub dark: bool,
    pub paper: Color32,
    /// Alles in dieser Farbe, z. B. für die Vorschau unter dem Zeiger.
    pub tint: Option<Color32>,
    /// Zusätzliche Strichbreite, z. B. für die Auswahl.
    pub wider: f32,
}

impl Ink {
    fn color(&self, c: u32) -> Color32 {
        if c == BG {
            return self.paper;
        }
        if let Some(t) = self.tint {
            return t;
        }
        match c {
            FG if self.dark => Color32::from_rgb(0xE0, 0xEA, 0xED),
            FG => Color32::from_rgb(0x20, 0x26, 0x28),
            c => Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
        }
    }
}

pub fn prims<'a>(g: &Painter, v: &View, list: impl IntoIterator<Item = &'a Prim>, ink: &Ink) {
    let seen = v.cam.view();
    let mut out = Vec::new();
    for p in list {
        if p.bbox.hits(&seen) {
            prim(g, v, p, ink, &seen, &mut out);
        }
    }
    g.extend(out);
}

fn prim(g: &Painter, v: &View, p: &Prim, ink: &Ink, seen: &Box2, out: &mut Vec<Shape>) {
    let color = ink.color(p.color);
    let mm = if p.weight > 0.0 { p.weight } else { 0.18 } as f64;
    let width = ((mm * ink.scale * v.k()) as f32).max(1.0) + ink.wider;
    let stroke = Stroke::new(width, color);
    match p.kind {
        Kind::Point => {}
        Kind::Text => text(g, v, p, color, out),
        Kind::Fill => {
            let l: Vec<Pos2> = p.pts.iter().map(|q| v.to(*q)).collect();
            if convex(&l) {
                out.push(Shape::convex_polygon(l, color, Stroke::NONE));
            } else {
                out.push(Shape::mesh(ears(&l, color)));
            }
        }
        _ => {
            let pts: Vec<P2> = if p.kind == Kind::Arc {
                // so fein, dass die Sehne höchstens einen Viertelpunkt abweicht
                let r = (p.pts[1].len().max(p.pts[2].len()) * v.k()).clamp(1.0, 1e5);
                p.flatten(((r.sqrt() * 9.0) as usize).clamp(16, 720))
            } else {
                p.pts.to_vec()
            };
            let dash = p.dash.as_ref().filter(|d| d.len() > 1 && d.iter().map(|x| x.abs()).sum::<f64>() * v.k() > 5.0);
            if let Some(d) = dash {
                // gestrichelt nur, was im Bild ist, sonst entstehen beim Hineinzoomen Millionen Striche
                let on: Vec<f32> = d.iter().step_by(2).map(|x| ((x.abs() * v.k()) as f32).max(1.0)).collect();
                let off: Vec<f32> = d.iter().skip(1).step_by(2).map(|x| ((x.abs() * v.k()) as f32).max(1.0)).collect();
                let big = p.bbox.size() * v.k() > 6000.0;
                if big {
                    for w in pts.windows(2) {
                        if let Some((a, b)) = clip_segment(&seen.grow(20.0 / v.k()), w[0], w[1]) {
                            out.extend(Shape::dashed_line_with_offset(&[v.to(a), v.to(b)], stroke, &on, &off, 0.0));
                        }
                    }
                } else {
                    let mut l: Vec<Pos2> = pts.iter().map(|q| v.to(*q)).collect();
                    if p.closed {
                        l.push(l[0]);
                    }
                    out.extend(Shape::dashed_line_with_offset(&l, stroke, &on, &off, 0.0));
                }
                return;
            }
            let l: Vec<Pos2> = pts.iter().map(|q| v.to(*q)).collect();
            if p.closed || (p.kind == Kind::Arc && p.full_arc()) {
                out.push(Shape::closed_line(l, stroke));
            } else {
                // runde Enden, sonst klaffen dicke Linien an den Ecken von Symbolen
                if width > 2.5 {
                    for q in [l[0], l[l.len() - 1]] {
                        out.push(Shape::circle_filled(q, width / 2.0, color));
                    }
                }
                out.push(Shape::line(l, stroke));
            }
        }
    }
}

fn text(g: &Painter, v: &View, p: &Prim, color: Color32, out: &mut Vec<Shape>) {
    let (u, w) = (p.pts[1], p.pts[2]);
    let cap = (w.len() * v.k()) as f32;
    if cap < 1.6 {
        return;
    }
    // Schriftgrössen in Stufen, damit nicht jeder Zoomschritt neue Buchstaben rastert
    let size = 2f32.powf(((cap / 0.711).log2() * 8.0).round() / 8.0).min(400.0);
    let galley = g.layout_no_wrap(p.text().to_string(), regular(size), color);
    let Some(row) = galley.rows.first() else { return };
    let base = row.pos.y + row.glyphs.first().map_or(size, |q| q.pos.y);
    let up = match p.va {
        VAlign::Middle => -0.5,
        VAlign::Top => -1.0,
        _ => 0.0,
    };
    let real = text_width(p.text()) * u.len() * v.k();
    // Ausgleich zwischen gestufter und echter Breite, damit mittige Texte mittig bleiben
    let slack = (real as f32 - galley.size().x) * p.ha;
    let angle = -(u.y.atan2(u.x) as f32);
    let (ax, ay) = (Vec2::angled(angle), Vec2::angled(angle + std::f32::consts::FRAC_PI_2));
    let at = v.to(p.pts[0] + u * (-p.ha as f64 * text_width(p.text())) + w * up) + ax * slack - ay * base;
    out.push(Shape::Text(egui::epaint::TextShape::new(at, galley, color).with_angle(angle)));
}

fn cross(a: Pos2, b: Pos2, c: Pos2) -> f64 {
    (b.x - a.x) as f64 * (c.y - a.y) as f64 - (b.y - a.y) as f64 * (c.x - a.x) as f64
}

fn convex(p: &[Pos2]) -> bool {
    let n = p.len();
    let (mut pos, mut neg) = (false, false);
    for i in 0..n {
        let c = cross(p[i], p[(i + 1) % n], p[(i + 2) % n]);
        pos |= c > 1e-3;
        neg |= c < -1e-3;
    }
    !(pos && neg)
}

/// Zerlegt einspringende Vielecke durch Abschneiden von Ecken in Dreiecke.
fn ears(pts: &[Pos2], color: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let mut left = pts.to_vec();
    left.dedup();
    let turn = (0..left.len()).map(|i| cross(Pos2::ZERO, left[i], left[(i + 1) % left.len()])).sum::<f64>().signum();
    while left.len() > 2 {
        let n = left.len();
        let ear = (0..n).find(|i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[*i], left[(i + 1) % n]);
            cross(a, b, c) * turn > 0.0
                && !left.iter().any(|p| {
                    *p != a && *p != b && *p != c && cross(a, b, *p) * turn >= 0.0 && cross(b, c, *p) * turn >= 0.0 && cross(c, a, *p) * turn >= 0.0
                })
        });
        let Some(i) = ear else { break };
        let o = mesh.vertices.len() as u32;
        for p in [left[(i + n - 1) % n], left[i], left[(i + 1) % n]] {
            mesh.colored_vertex(p, color);
        }
        mesh.add_triangle(o, o + 1, o + 2);
        left.remove(i);
    }
    mesh
}

/// Symbol in ein Kästchen eingepasst.
pub fn symbol(g: &Painter, rect: Rect, d: &lumen_cad_core::symbols::Def, color: Color32) {
    let mut list = Vec::new();
    lumen_cad_core::draw::Pen { out: &mut list, o: p2(0.0, 0.0), k: 1.0, layer: 0, color: FG, weight: 0.25 }.shapes(d, p2(0.0, 0.0), 0.0, false, 1.0);
    let b = d.bbox;
    let k = (rect.width() as f64 / b.w().max(3.0)).min(rect.height() as f64 / b.h().max(3.0)).min(7.0);
    let cam = Camera { x: b.center().x, y: b.center().y, k, w: rect.width() as f64, h: rect.height() as f64 };
    let v = View { cam, rect, ppp: 1.0 };
    prims(g, &v, &list, &Ink { scale: 1.0, dark: true, paper: Color32::TRANSPARENT, tint: Some(color), wider: 0.2 });
}
