//! Schrift für Texte im Plan: Roboto Flex als Dreiecksnetze, scharf bei jedem Zoom.

use lumen_arch_core::scene;
use lyon_tessellation::geom::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const FONT: &[u8] = include_bytes!("RobotoFlex.ttf");

/// Zwei Feinheiten: für kleine und für grosse Schrift.
pub const DETAILS: [f32; 2] = [0.03, 0.0015];

pub struct Font {
    font: FontRef<'static>,
    /// Einheiten pro Versalhöhe; alles rechnet in Vielfachen davon.
    cap: f32,
    advances: HashMap<char, f32>,
}

/// Schrift von Windows für Zeichen, die Roboto Flex nicht hat (z. B. asiatische Schrift, Symbole).
struct Fallback {
    font: FontRef<'static>,
    cap: f32,
}

fn system_fonts() -> Vec<Fallback> {
    let Some(dir) = std::env::var_os("WINDIR") else { return Vec::new() };
    let dir = std::path::PathBuf::from(dir).join("Fonts");
    ["segoeui.ttf", "seguisym.ttf", "msyh.ttc", "YuGothM.ttc", "malgun.ttf", "arial.ttf"]
        .iter()
        .filter_map(|n| std::fs::read(dir.join(n)).ok())
        .filter_map(|d| {
            // Lebt so lange wie das Programm
            let font = FontRef::from_index(Vec::leak(d), 0).ok()?;
            let m = font.metrics(Size::unscaled(), LocationRef::default());
            Some(Fallback { cap: m.cap_height.filter(|c| *c > 0.0).unwrap_or(0.7 * m.units_per_em as f32), font })
        })
        .collect()
}

/// Netz eines Zeichens in Versalhöhen.
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

struct Pen {
    path: lyon_tessellation::path::path::Builder,
    k: f32,
    open: bool,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.path.begin(point(x * self.k, y * self.k));
        self.open = true;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(point(x * self.k, y * self.k));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.quadratic_bezier_to(point(a * self.k, b * self.k), point(x * self.k, y * self.k));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let k = self.k;
        self.path.cubic_bezier_to(point(a * k, b * k), point(c * k, d * k), point(x * k, y * k));
    }
    fn close(&mut self) {
        if self.open {
            self.path.end(true);
            self.open = false;
        }
    }
}

pub fn font() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| {
        let font = FontRef::new(FONT).expect("eingebaute Schrift");
        let upem = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32;
        let cap = 0.711 * upem;
        let g = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let advances =
            font.charmap().mappings().filter_map(|(c, id)| Some((char::from_u32(c)?, g.advance_width(id)? / cap))).collect();
        Font { font, cap, advances }
    })
}

impl Font {
    /// Vorschub in Versalhöhen; ganz unbekannte Zeichen zählen wie das Ersatzzeichen.
    pub fn advance(&self, c: char) -> f32 {
        if let Some(a) = self.advances.get(&c) {
            return *a;
        }
        self.other(c)
            .and_then(|(f, id)| Some(f.font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(id)? / f.cap))
            .unwrap_or(0.75)
    }

    fn other(&self, c: char) -> Option<(&Fallback, skrifa::GlyphId)> {
        static S: OnceLock<Vec<Fallback>> = OnceLock::new();
        S.get_or_init(system_fonts).iter().find_map(|f| Some((f, f.font.charmap().map(c)?)))
    }

    pub fn width(&self, s: &str) -> f64 {
        s.chars().map(|c| self.advance(c) as f64).sum()
    }

    pub fn mesh(&self, c: char, tolerance: f32) -> Mesh {
        let (font, cap, id) = match self.font.charmap().map(c) {
            Some(id) => (&self.font, self.cap, id),
            None => self.other(c).map_or((&self.font, self.cap, Default::default()), |(f, id)| (&f.font, f.cap, id)),
        };
        let mut pen = Pen { path: Path::builder(), k: 1.0 / cap, open: false };
        if let Some(o) = font.outline_glyphs().get(id) {
            let _ = o.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen);
        }
        pen.close();
        let mut out: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
        // Roboto Flex hat überlappende Konturen, darum „nicht null“
        let opt = FillOptions::tolerance(tolerance).with_fill_rule(FillRule::NonZero);
        let _ = FillTessellator::new().tessellate_path(
            &pen.path.build(),
            &opt,
            &mut BuffersBuilder::new(&mut out, |v: FillVertex| v.position().to_array()),
        );
        Mesh { vertices: out.vertices, indices: out.indices }
    }
}

/// Ab jetzt misst der Rechenkern Texte mit der echten Schrift.
pub fn install() {
    font();
    scene::set_text_measure(|s| font().width(s));
}
