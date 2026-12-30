//! PDF im gewählten Massstab, mit echten Vektoren und Texten.

use crate::draw::{COLUMN, Look, MARGIN, draw_frame, draw_sheet};
use crate::import::{self, Loaded};
use crate::model::*;
use crate::store::Blobs;
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use lumen_arch_core::geom::{Box2, P2, p2};
use lumen_arch_core::scene::{BG, FG, Kind, Prim, VAlign, text_width};

const PT: f64 = 72.0 / 25.4;
/// Versalhöhe von Roboto Flex im Verhältnis zur Schriftgrösse.
const CAP: f64 = 0.711;

struct Out<'a, 'b> {
    s: &'a mut Surface<'b>,
    font: Font,
    /// Welt → Punkte auf der Seite, y nach unten.
    map: &'a dyn Fn(P2) -> P2,
    /// Punkte pro Welteinheit.
    k: f64,
    /// Strichstärke, wenn das Element keine nennt.
    thin: f32,
}

fn paint(c: u32) -> rgb::Color {
    match c {
        FG => rgb::Color::new(0x20, 0x26, 0x28),
        BG => rgb::Color::new(255, 255, 255),
        c => rgb::Color::new((c >> 16) as u8, (c >> 8) as u8, c as u8),
    }
}

impl Out<'_, '_> {
    fn at(&self, p: P2) -> (f32, f32) {
        let q = (self.map)(p);
        (q.x as f32, q.y as f32)
    }

    fn path<'p>(&self, rings: impl Iterator<Item = &'p [P2]>, closed: bool) -> Option<Path> {
        let mut b = PathBuilder::new();
        for r in rings {
            for (i, p) in r.iter().enumerate() {
                let (x, y) = self.at(*p);
                if i == 0 { b.move_to(x, y) } else { b.line_to(x, y) }
            }
            if closed {
                b.close();
            }
        }
        b.finish()
    }

    /// Bogen aus Bézierkurven, höchstens ein Achtel Umdrehung je Stück.
    fn arc(&self, p: &Prim) -> Option<Path> {
        let n = (p.sweep.abs() / std::f64::consts::FRAC_PI_4).ceil().max(1.0) as usize;
        let d = p.sweep / n as f64;
        let h = 4.0 / 3.0 * (d / 4.0).tan();
        let tangent = |t: f64| {
            let (s, c) = t.sin_cos();
            p.pts[2] * c - p.pts[1] * s
        };
        let mut b = PathBuilder::new();
        let (x, y) = self.at(p.arc_at(p.a0));
        b.move_to(x, y);
        for i in 0..n {
            let (t0, t1) = (p.a0 + d * i as f64, p.a0 + d * (i + 1) as f64);
            let (a, e) = (p.arc_at(t0), p.arc_at(t1));
            let (c, f, e) = (self.at(a + tangent(t0) * h), self.at(e - tangent(t1) * h), self.at(e));
            b.cubic_to(c.0, c.1, f.0, f.1, e.0, e.1);
        }
        if p.full_arc() {
            b.close();
        }
        b.finish()
    }

    fn text(&mut self, p: &Prim, fill: Fill) {
        let (o, u, v) = ((self.map)(p.pts[0]), p.pts[1], p.pts[2]);
        let cap = v.len() * self.k;
        if !(cap > 0.03) || p.text().trim().is_empty() {
            return;
        }
        let up = match p.va {
            VAlign::Middle => -0.5,
            VAlign::Top => -1.0,
            _ => 0.0,
        };
        // Achsen des Textes auf der Seite, Länge 1 = Schriftgrösse unverändert
        let l = 1.0 / v.len();
        let t = Transform::from_row((u.x * l) as f32, (-u.y * l) as f32, (-v.x * l) as f32, (v.y * l) as f32, o.x as f32, o.y as f32);
        self.s.push_transform(&t);
        self.s.set_stroke(None);
        self.s.set_fill(Some(fill));
        let at = Point::from_xy((-p.ha as f64 * text_width(p.text()) * cap) as f32, (-up * cap) as f32);
        self.s.draw_text(at, self.font.clone(), (cap / CAP) as f32, p.text(), false, TextDirection::Auto);
        self.s.pop();
    }

    fn prim(&mut self, p: &Prim) {
        let color = paint(p.color);
        let fill = Fill { paint: color.into(), opacity: NormalizedF32::ONE, rule: FillRule::EvenOdd };
        match p.kind {
            Kind::Point => {}
            Kind::Text => self.text(p, fill),
            Kind::Fill => {
                if let Some(q) = self.path(p.rings(), true) {
                    self.s.set_stroke(None);
                    self.s.set_fill(Some(fill));
                    self.s.draw_path(&q);
                }
            }
            _ => {
                let mm = if p.weight > 0.0 { p.weight } else { self.thin } as f64;
                let width = if p.width > 0.0 { p.width as f64 * self.k } else { mm * PT };
                let dash = p.dash.as_ref().filter(|d| d.len() > 1).map(|d| StrokeDash {
                    // Punkte als kurze Striche, null wäre unsichtbar
                    array: d.iter().map(|x| ((x.abs() * self.k) as f32).max(0.3)).collect(),
                    offset: 0.0,
                });
                let soft = dash.is_none() && p.width == 0.0;
                let path = if p.kind == Kind::Arc { self.arc(p) } else { self.path(p.rings(), p.closed) };
                if let Some(q) = path {
                    self.s.set_fill(None);
                    self.s.set_stroke(Some(Stroke {
                        paint: color.into(),
                        width: width as f32,
                        line_cap: if soft { LineCap::Round } else { LineCap::Butt },
                        line_join: if soft { LineJoin::Round } else { LineJoin::Miter },
                        dash,
                        ..Default::default()
                    }));
                    self.s.draw_path(&q);
                }
            }
        }
    }
}

fn rect(b: &Box2, map: &dyn Fn(P2) -> P2) -> Option<Path> {
    let (a, z) = (map(p2(b.x0, b.y1)), map(p2(b.x1, b.y0)));
    let mut p = PathBuilder::new();
    p.push_rect(Rect::from_ltrb(a.x as f32, a.y as f32, z.x as f32, z.y as f32)?);
    p.finish()
}

fn underlay(s: &mut Surface, font: &Font, u: &Underlay, l: &Loaded, map: &dyn Fn(P2) -> P2, k: f64) {
    let inner = |p: P2| map(u.to_world(p));
    let k = k * u.mm_per_unit;
    if let (Some(r), Some(b)) = (&l.picture, &l.scene.image_box) {
        let at = inner(p2(b.x0, b.y1));
        if let Some(size) = Size::from_wh((b.w() * k) as f32, (b.h() * k) as f32) {
            s.push_transform(&Transform::from_translate(at.x as f32, at.y as f32));
            s.draw_image(Image::from_rgba8(r.rgba.clone(), r.w, r.h), size);
            s.pop();
        }
    }
    let mut clip = -1;
    let mut pushed = false;
    for p in l.scene.prims.iter().filter(|p| l.scene.layers[p.layer as usize].visible && !p.free) {
        if p.clip != clip {
            if pushed {
                s.pop();
            }
            clip = p.clip;
            let r = (clip >= 0).then(|| rect(&l.scene.clips[clip as usize].bbox, &inner)).flatten();
            pushed = r.is_some();
            if let Some(r) = r {
                s.push_clip_path(&r, &FillRule::NonZero);
            }
        }
        Out { s: &mut *s, font: font.clone(), map: &inner, k, thin: 0.13 }.prim(p);
    }
    if pushed {
        s.pop();
    }
}

/// Schreibt die genannten Blätter in ein PDF.
pub fn export(p: &Project, blobs: &Blobs, sheets: &[usize], client: bool) -> Result<Vec<u8>, String> {
    let mut doc = Document::new();
    let font = Font::new(lumen_arch_gpu::font::FONT.to_vec().into(), 0).ok_or("Die eingebaute Schrift fehlt.")?;
    let look = Look { client, ..Look::default() };
    for n in sheets {
        let sh = &p.sheets[*n];
        let (w, h) = sh.paper_size();
        let k = PT / sh.scale;
        let map = |q: P2| p2((q.x - sh.origin.x) * k, h * PT - (q.y - sh.origin.y) * k);
        let size = PageSettings::from_wh((w * PT) as f32, (h * PT) as f32).ok_or("Ungültige Papiergrösse")?;
        let mut page = doc.start_page_with(size);
        let mut s = page.surface();
        // Nichts über den Rahmen hinaus zeichnen
        let edge = if sh.frame { MARGIN * sh.scale } else { 0.0 };
        let clip = rect(&sh.page().grow(-edge), &map).ok_or("Ungültige Papiergrösse")?;
        s.push_clip_path(&clip, &FillRule::NonZero);
        if let Some(u) = sh.underlay.as_ref().filter(|u| u.visible) {
            let l = import::load(u, blobs)?;
            underlay(&mut s, &font, u, &l, &map, k);
        }
        for q in &draw_sheet(p, *n, look).prims {
            Out { s: &mut s, font: font.clone(), map: &map, k, thin: 0.25 }.prim(q);
        }
        s.pop();
        let frame = draw_frame(p, *n, look);
        if let Some(r) = column(&frame, sh).and_then(|b| rect(&b, &map)) {
            // Weisser Grund hinter Plankopf und Legende, falls der Plan darunter hineinragt
            s.set_stroke(None);
            s.set_fill(Some(Fill { paint: rgb::Color::new(255, 255, 255).into(), ..Default::default() }));
            s.draw_path(&r);
        }
        for q in &frame {
            Out { s: &mut s, font: font.clone(), map: &map, k, thin: 0.25 }.prim(q);
        }
        s.finish();
        page.finish();
    }
    doc.set_metadata(Metadata::new().title(p.meta.title.clone()).creator("Lumen CAD".into()).language(if p.norm == Norm::Croatian { "hr" } else { "de-CH" }.into()));
    doc.finish().map_err(|e| format!("Das PDF liess sich nicht erstellen: {e:?}"))
}

/// Fläche von Plankopf und Legende in Weltkoordinaten.
pub fn column(frame: &[Prim], s: &Sheet) -> Option<Box2> {
    if !s.frame {
        return None;
    }
    let page = s.page();
    let m = MARGIN * s.scale;
    if s.kind == SheetKind::Schema {
        return Some(Box2::new(page.x0 + m, page.y0 + m, page.x1 - m, page.y0 + m + 16.0 * s.scale));
    }
    let x = page.x1 - m - COLUMN * s.scale;
    // Erstes Element ist der Rahmen selbst
    let top = frame.iter().skip(1).filter(|p| p.bbox.x0 >= x - 0.5 * s.scale).map(|p| p.bbox.y1).fold(f64::MIN, f64::max);
    (top > f64::MIN).then(|| Box2::new(x, page.y0 + m, page.x1 - m, top))
}
