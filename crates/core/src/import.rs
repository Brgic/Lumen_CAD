//! Architektenplan hinterlegen: DWG, DXF, PDF oder ein Bild.

use crate::draw::work_area;
use crate::model::*;
use crate::store::Blobs;
use image::ImageDecoder;
use lumen_arch_core::cadfile::{CadFile, FileKind, detect};
use lumen_arch_core::geom::{Box2, p2};
use lumen_arch_core::pdf::{self, PdfError};
use lumen_arch_core::scene::{BG, FG, Kind, Scene};
use std::io::Cursor;
use std::sync::Arc;

pub use lumen_arch_core::pdf::PdfInfo;

/// Farbe des grau hinterlegten Grundrisses.
pub const GRAY: u32 = 0xFE9AA4A8;

#[derive(Clone)]
pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Neue Hinterlage samt den Dateien, die ins Projekt kommen.
pub struct Imported {
    pub underlay: Underlay,
    pub blobs: Blobs,
    /// Lage und Grösse des Plans in Zeichnungseinheiten.
    pub fit: Box2,
    /// Massstab ist nur geschätzt und muss an einer bekannten Strecke geprüft werden.
    pub guessed: bool,
}

/// Geöffnete Hinterlage, bereit zum Zeichnen.
pub struct Loaded {
    pub scene: Scene,
    pub picture: Option<Raster>,
    pub layouts: Vec<String>,
}

fn name(data: &[u8], ext: &str) -> String {
    // FNV-1a genügt: der Name muss nur innerhalb des Projekts eindeutig sein
    let h = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{h:016x}.{ext}")
}

fn base(title: &str) -> Underlay {
    Underlay {
        title: title.into(),
        file: String::new(),
        picture: String::new(),
        picture_box: [0.0; 4],
        layout: String::new(),
        mm_per_unit: 1.0,
        origin: p2(0.0, 0.0),
        at: p2(0.0, 0.0),
        visible: true,
        gray: true,
        hidden: Vec::new(),
    }
}

pub fn is_pdf(data: &[u8]) -> bool {
    detect(data) == FileKind::Pdf
}

/// DWG, DXF oder Bild; PDFs brauchen Seite und Massstab, siehe `pdf_page`.
pub fn file(title: &str, data: Vec<u8>) -> Result<Imported, String> {
    match detect(&data) {
        FileKind::Pdf => Err("PDF bitte über Seite und Massstab einlesen.".into()),
        FileKind::Unknown => picture(title, &data),
        k => {
            let f = CadFile::read(data.clone()).map_err(|e| format!("Die Zeichnung lässt sich nicht lesen. {e}"))?;
            let mut scene = f.scene(None);
            let mut u = base(title);
            if scene.prims.is_empty()
                && let Some(l) = f.layouts.first()
            {
                scene = f.scene(Some(l));
                u.layout.clone_from(l);
            }
            if scene.prims.is_empty() {
                return Err("In der Datei wurde nichts Zeichenbares gefunden.".into());
            }
            u.file = name(&data, if k == FileKind::Dwg { "dwg" } else { "dxf" });
            u.mm_per_unit = unit(&scene);
            let blobs = [(u.file.clone(), Arc::new(data))].into();
            Ok(Imported { underlay: u, blobs, fit: scene.fit(), guessed: scene.guessed })
        }
    }
}

/// Millimeter in Wirklichkeit pro Zeichnungseinheit; auf einem Planblatt zählt der Massstab des Ansichtsfensters.
pub fn unit(s: &Scene) -> f64 {
    let mut mm = s.mm_per_unit;
    if s.paper {
        let big = s.clips.iter().max_by(|a, b| (a.bbox.w() * a.bbox.h()).total_cmp(&(b.bbox.w() * b.bbox.h())));
        let k = big.map_or_else(|| s.scale_at(&[]), |c| c.scale);
        mm /= k.max(1e-12);
    }
    if mm > 0.0 && mm.is_finite() { mm } else { 1.0 }
}

fn png(r: &Raster) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, &r.rgba, r.w, r.h, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn picture(title: &str, data: &[u8]) -> Result<Imported, String> {
    let no = "Diese Datei ist weder DWG, DXF, PDF noch ein Bild (JPG, PNG).";
    let mut d = image::ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|_| no)?.into_decoder().map_err(|_| no)?;
    // Handyfotos liegen oft gedreht in der Datei
    let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(d).map_err(|_| "Das Bild ist beschädigt.")?;
    img.apply_orientation(turn);
    if img.width().max(img.height()) > 6000 {
        img = img.resize(6000, 6000, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    let r = Raster { w: rgba.width(), h: rgba.height(), rgba: rgba.into_raw() };
    let bytes = png(&r)?;
    let mut u = base(title);
    u.picture = name(&bytes, "png");
    u.picture_box = [0.0, 0.0, r.w as f64, r.h as f64];
    // Erste Annahme: ein Haus von 15 m, danach kalibriert der Benutzer
    u.mm_per_unit = 15_000.0 / r.w.max(r.h) as f64;
    let blobs = [(u.picture.clone(), Arc::new(bytes))].into();
    Ok(Imported { underlay: u, blobs, fit: Box2::new(0.0, 0.0, r.w as f64, r.h as f64), guessed: true })
}

pub fn pdf_info(data: &Arc<Vec<u8>>, page: usize, password: &str) -> Result<PdfInfo, PdfError> {
    pdf::inspect(data, page, password)
}

pub fn pdf_preview(data: &Arc<Vec<u8>>, page: usize, password: &str) -> Option<Raster> {
    pdf::render(data, page, password, 900).ok().map(|(w, h, rgba)| Raster { w, h, rgba })
}

/// Seite eines PDFs im Massstab 1:`scale`; Scans kommen als Bild.
pub fn pdf_page(title: &str, data: &Arc<Vec<u8>>, info: &PdfInfo, scale: f64, password: &str) -> Result<Imported, String> {
    let mut u = base(title);
    let mut blobs = Blobs::new();
    let page = Box2::new(0.0, 0.0, info.width_mm * scale, info.height_mm * scale);
    if info.scan() {
        let (w, h, rgba) = pdf::render(data, info.page, password, 5000).map_err(|e| e.to_string())?;
        let bytes = png(&Raster { w, h, rgba })?;
        u.picture = name(&bytes, "png");
        u.picture_box = [page.x0, page.y0, page.x1, page.y1];
        blobs.insert(u.picture.clone(), Arc::new(bytes));
        return Ok(Imported { underlay: u, blobs, fit: page, guessed: false });
    }
    let doc = pdf::convert(data, info.page, scale, password, &|| false).map_err(|e| e.to_string())?;
    let dxf = CadFile::from_doc(doc).export_dxf()?;
    let scene = CadFile::read(dxf.clone())?.scene(None);
    if scene.prims.is_empty() {
        return Err("Auf dieser Seite wurde nichts Zeichenbares gefunden.".into());
    }
    u.file = name(&dxf, "dxf");
    blobs.insert(u.file.clone(), Arc::new(dxf));
    Ok(Imported { underlay: u, blobs, fit: scene.fit(), guessed: false })
}

/// Legt den Plan in die Mitte der Zeichenfläche; auf einem leeren Blatt werden Papier und Massstab gewählt.
pub fn place(s: &mut Sheet, mut i: Imported) -> Blobs {
    let k = i.underlay.mm_per_unit;
    if s.items.is_empty() {
        s.choose_paper(i.fit.w() * k, i.fit.h() * k);
    }
    i.underlay.origin = i.fit.center();
    i.underlay.at = work_area(s).center();
    s.underlay = Some(i.underlay);
    i.blobs
}

pub fn load(u: &Underlay, blobs: &Blobs) -> Result<Loaded, String> {
    let mut scene = Scene::default();
    let mut layouts = Vec::new();
    if !u.file.is_empty() {
        let b = blobs.get(&u.file).ok_or("Der hinterlegte Plan fehlt in der Projektdatei.")?;
        let f = CadFile::read(b.as_ref().clone())?;
        scene = f.scene(Some(u.layout.as_str()).filter(|l| !l.is_empty()));
        layouts = f.layouts;
    }
    let mut picture = None;
    if !u.picture.is_empty() {
        let b = blobs.get(&u.picture).ok_or("Das hinterlegte Bild fehlt in der Projektdatei.")?;
        let img = image::load_from_memory(b).map_err(|_| "Das hinterlegte Bild ist beschädigt.")?.to_rgba8();
        picture = Some(Raster { w: img.width(), h: img.height(), rgba: img.into_raw() });
        let [x0, y0, x1, y1] = u.picture_box;
        scene.image_box = Some(Box2::new(x0, y0, x1, y1));
        scene.extents = scene.fit();
    }
    for l in &mut scene.layers {
        l.visible &= !u.hidden.contains(&l.name);
    }
    if u.gray {
        gray(&mut scene);
    }
    Ok(Loaded { scene, picture, layouts })
}

/// Grauer Grundriss, damit die Elektroinstallation hervortritt.
fn gray(s: &mut Scene) {
    for p in s.prims.iter_mut().filter(|p| p.color != BG) {
        let c = p.color;
        let bright = c != FG && [16, 8, 0].iter().all(|s| (c >> s & 255) > 200);
        // Flächen heller als Linien, sonst verschwinden Symbole auf gefüllten Wänden
        p.color = match p.kind {
            Kind::Fill if bright => 0xFEEDEFF0,
            Kind::Fill => 0xFECBD0D2,
            _ => GRAY,
        };
    }
}
