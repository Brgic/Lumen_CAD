//! Das Projekt: Blätter mit Plan oder Schema und allem, was darauf gezeichnet ist.
//! Pläne rechnen in Millimetern in echter Grösse, Schemas in Millimetern auf Papier.

use lumen_arch_core::geom::{Box2, P2, p2};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

/// Zeichnungsnorm: Symbole, Farben und Sprache des Ausdrucks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Norm {
    #[default]
    Swiss,
    Croatian,
}

impl Norm {
    /// Wort im Ausdruck in der Sprache des Landes.
    pub fn word(self, t: &'static str) -> &'static str {
        if self == Norm::Croatian { crate::croatia::word(t) } else { t }
    }
}

/// Gewerk: bestimmt Farbe und Ebene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trade {
    Building,
    Light,
    Power,
    Emergency,
    Telecom,
    Tv,
    Bell,
    Fire,
    Alarm,
    Earth,
    Heating,
    Note,
}

impl Trade {
    pub const ALL: [Trade; 12] = [
        Trade::Building,
        Trade::Light,
        Trade::Power,
        Trade::Emergency,
        Trade::Telecom,
        Trade::Tv,
        Trade::Bell,
        Trade::Fire,
        Trade::Alarm,
        Trade::Earth,
        Trade::Heating,
        Trade::Note,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Trade::Building => "Grundriss",
            Trade::Light => "Licht",
            Trade::Power => "Kraft",
            Trade::Emergency => "Notlicht",
            Trade::Telecom => "Telematik",
            Trade::Tv => "TV",
            Trade::Bell => "Sonnerie",
            Trade::Fire => "Brandmeldung",
            Trade::Alarm => "Sicherheit",
            Trade::Earth => "Erdung",
            Trade::Heating => "Heizung",
            Trade::Note => "Beschriftung",
        }
    }
    /// Farbe auf weissem Papier.
    pub fn rgb(self) -> u32 {
        match self {
            Trade::Building => 0xFF3C4447,
            Trade::Light => 0xFF1446DC,
            Trade::Power => 0xFFD81E1E,
            Trade::Emergency => 0xFF00857A,
            Trade::Telecom => 0xFF1A9A32,
            Trade::Tv => 0xFFE06A00,
            Trade::Bell => 0xFF8A3B12,
            Trade::Fire => 0xFFC81EB4,
            Trade::Alarm => 0xFFB58600,
            Trade::Earth => 0xFF6B8E00,
            Trade::Heating => 0xFF7A3FD0,
            Trade::Note => 0xFF202628,
        }
    }
    /// Hellere Fassung für dunklen Grund.
    pub fn rgb_dark(self) -> u32 {
        match self {
            Trade::Building => 0xFFAEBBC0,
            Trade::Light => 0xFF6FA0FF,
            Trade::Power => 0xFFFF6B64,
            Trade::Emergency => 0xFF35D0C0,
            Trade::Telecom => 0xFF55D56C,
            Trade::Tv => 0xFFFFA04D,
            Trade::Bell => 0xFFD98E63,
            Trade::Fire => 0xFFFF7BEA,
            Trade::Alarm => 0xFFF0C23C,
            Trade::Earth => 0xFFB6DB3C,
            Trade::Heating => 0xFFB694FF,
            Trade::Note => 0xFFE0EAED,
        }
    }
    pub fn index(self) -> u32 {
        Trade::ALL.iter().position(|t| *t == self).unwrap_or(0) as u32
    }
}

/// Verlegeart einer Leitung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Run {
    Ceiling,
    Floor,
    Hollow,
    Wall,
    Grid,
    Tray,
    FloorDuct,
    SillDuct,
    Plain,
}

impl Run {
    pub const ALL: [Run; 9] =
        [Run::Ceiling, Run::Floor, Run::Hollow, Run::Wall, Run::Grid, Run::Tray, Run::FloorDuct, Run::SillDuct, Run::Plain];
    pub fn name(self) -> &'static str {
        match self {
            Run::Ceiling => "Leitung in Decke",
            Run::Floor => "Leitung in Boden",
            Run::Hollow => "Leitung in Hohldecke",
            Run::Wall => "Leitung in Wand",
            Run::Grid => "Kabel auf Trasse",
            Run::Tray => "Leitungstablar",
            Run::FloorDuct => "Bodenkanal",
            Run::SillDuct => "Brüstungskanal",
            Run::Plain => "Verbindung im Schema",
        }
    }
    /// Strich und Lücke in Millimetern auf Papier.
    pub fn dash(self) -> &'static [f64] {
        match self {
            Run::Ceiling | Run::Tray | Run::Plain => &[],
            Run::Floor => &[2.2, 1.1],
            Run::Hollow => &[5.0, 1.0, 0.5, 1.0],
            Run::Wall => &[5.0, 1.0, 1.8, 1.0],
            Run::Grid => &[5.0, 0.9, 0.5, 0.9, 0.5, 0.9],
            Run::FloorDuct => &[3.6, 1.6],
            Run::SillDuct => &[6.0, 1.4, 1.0, 1.4],
        }
    }
    pub fn weight(self) -> f32 {
        match self {
            Run::Tray | Run::FloorDuct | Run::SillDuct => 0.7,
            _ => 0.25,
        }
    }
    /// Kanäle und Tablare: Meter ja, aber keine Zugaben für die Höhe.
    pub fn duct(self) -> bool {
        matches!(self, Run::Tray | Run::FloorDuct | Run::SillDuct)
    }
    /// Verlegehöhe in Metern bei der angegebenen Raumhöhe.
    pub fn height(self, room: f64) -> f64 {
        match self {
            Run::Floor | Run::FloorDuct => 0.0,
            Run::Wall | Run::SillDuct => 0.3,
            _ => room,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpeningKind {
    Door,
    Window,
    Gap,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    pub key: String,
    pub at: P2,
    /// Drehung in Grad, gegen den Uhrzeigersinn.
    pub rot: f64,
    #[serde(default)]
    pub mirror: bool,
    #[serde(default = "one")]
    pub size: f64,
    /// Typ, z. B. „13“ oder „LS C13“.
    #[serde(default)]
    pub label: String,
    /// Anzahl, 0 oder 1 = nicht anschreiben.
    #[serde(default)]
    pub count: u32,
    /// Schaltgruppe, z. B. „a“.
    #[serde(default)]
    pub mark: String,
    /// Stromkreis, z. B. „3“.
    #[serde(default)]
    pub circuit: String,
    /// Montagehöhe in Metern ab Boden.
    #[serde(default)]
    pub height: Option<f64>,
    /// Eigene Bezeichnung des Apparats, z. B. „L1“. Auf Schemas steht sie in `mark`.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_at: TagSide,
    #[serde(default)]
    pub texts: OwnTexts,
}

/// Schriftgrössen der Beschriftungen in Prozent der üblichen Grösse, für das ganze Projekt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    /// Bezeichnung des Apparats.
    pub name: u16,
    /// Stromkreis, auch an Leitungen samt Kabel.
    pub circuit: u16,
    /// Typ, Schaltgruppe, Anzahl und Höhe.
    pub other: u16,
}

impl Default for Texts {
    fn default() -> Self {
        Texts { name: 100, circuit: 100, other: 100 }
    }
}

/// Eigene Grössen eines Symbols; None = wie im Projekt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnTexts {
    pub name: Option<u16>,
    pub circuit: Option<u16>,
    pub other: Option<u16>,
}

/// Seite, auf der die Bezeichnung steht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagSide {
    /// Weg von der Wand, sonst oben.
    #[default]
    Auto,
    Top,
    Right,
    Bottom,
    Left,
}

impl Symbol {
    /// Bezeichnung, wie sie auf dieser Art Blatt steht.
    pub fn tag(&self, kind: SheetKind) -> &str {
        if kind == SheetKind::Schema { &self.mark } else { &self.name }
    }
    pub fn tag_mut(&mut self, kind: SheetKind) -> &mut String {
        if kind == SheetKind::Schema { &mut self.mark } else { &mut self.name }
    }
    pub fn new(key: &str, at: P2, label: &str, mark: &str) -> Symbol {
        Symbol {
            key: key.into(),
            at,
            rot: 0.0,
            mirror: false,
            size: 1.0,
            label: label.into(),
            count: 0,
            mark: mark.into(),
            circuit: String::new(),
            height: None,
            name: String::new(),
            name_at: TagSide::Auto,
            texts: OwnTexts::default(),
        }
    }
}

fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub pts: Vec<P2>,
    pub run: Run,
    /// Kabel oder Rohr, z. B. „TT 3x1.5“.
    #[serde(default)]
    pub cable: String,
    /// Anzahl Leiter, 0 = nicht anschreiben.
    #[serde(default)]
    pub cores: u32,
    #[serde(default)]
    pub circuit: String,
    /// Bogen statt Gerade (Ausbuchtung), nur bei zwei Punkten.
    #[serde(default)]
    pub bulge: f64,
    /// Kabel an der Leitung anschreiben.
    #[serde(default)]
    pub show: bool,
    /// Eigene Schriftgrösse in Prozent; None = wie im Projekt.
    #[serde(default)]
    pub text: Option<u16>,
    /// Symbole an den Enden; die Leitung wandert mit.
    #[serde(default)]
    pub from: Option<u64>,
    #[serde(default)]
    pub to: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Data {
    Symbol(Symbol),
    Wire(Wire),
    Wall { pts: Vec<P2>, thick: f64, closed: bool },
    /// Türe, Fenster oder Durchgang; `at` ist die Mitte, die Wand läuft entlang der Drehung.
    Opening { kind: OpeningKind, at: P2, rot: f64, width: f64, thick: f64, mirror: bool, flip: bool },
    /// Texthöhe in Millimetern auf Papier.
    Text { at: P2, rot: f64, height: f64, align: Align, text: String },
    Dim { a: P2, b: P2, off: f64 },
    Line { pts: Vec<P2>, closed: bool, fill: bool, dash: bool },
    Circle { at: P2, r: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub trade: Trade,
    pub data: Data,
}

impl Item {
    /// Alle Punkte, die beim Verschieben mitwandern.
    pub fn points_mut(&mut self) -> Vec<&mut P2> {
        match &mut self.data {
            Data::Symbol(s) => vec![&mut s.at],
            Data::Wire(w) => w.pts.iter_mut().collect(),
            Data::Wall { pts, .. } | Data::Line { pts, .. } => pts.iter_mut().collect(),
            Data::Opening { at, .. } | Data::Text { at, .. } | Data::Circle { at, .. } => vec![at],
            Data::Dim { a, b, .. } => vec![a, b],
        }
    }
    pub fn points(&self) -> Vec<P2> {
        self.clone().points_mut().into_iter().map(|p| *p).collect()
    }
    /// Dreht um einen Punkt (Grad).
    pub fn rotate(&mut self, c: P2, deg: f64) {
        for p in self.points_mut() {
            *p = c + turn(*p - c, deg);
        }
        match &mut self.data {
            Data::Symbol(s) => s.rot = norm(s.rot + deg),
            Data::Opening { rot, .. } | Data::Text { rot, .. } => *rot = norm(*rot + deg),
            _ => {}
        }
    }
    pub fn symbol(&self) -> Option<&Symbol> {
        if let Data::Symbol(s) = &self.data { Some(s) } else { None }
    }
}

pub fn norm(deg: f64) -> f64 {
    let d = deg.rem_euclid(360.0);
    if (d - 360.0).abs() < 1e-6 || d.abs() < 1e-6 { 0.0 } else { d }
}

pub fn turn(p: P2, deg: f64) -> P2 {
    // Vielfache von 90° ohne Rundungsfehler
    match norm(deg) {
        0.0 => p,
        90.0 => p2(-p.y, p.x),
        180.0 => p2(-p.x, -p.y),
        270.0 => p2(p.y, -p.x),
        d => {
            let (s, c) = d.to_radians().sin_cos();
            p2(p.x * c - p.y * s, p.x * s + p.y * c)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetKind {
    Plan,
    Schema,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Paper {
    A4,
    A3,
    A2,
    A1,
    A0,
}

impl Paper {
    pub const ALL: [Paper; 5] = [Paper::A4, Paper::A3, Paper::A2, Paper::A1, Paper::A0];
    pub fn name(self) -> &'static str {
        ["A4", "A3", "A2", "A1", "A0"][self as usize]
    }
    /// Kurze und lange Seite in mm.
    pub fn size(self) -> (f64, f64) {
        [(210.0, 297.0), (297.0, 420.0), (420.0, 594.0), (594.0, 841.0), (841.0, 1189.0)][self as usize]
    }
}

/// Architektenplan unter der Zeichnung.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Underlay {
    pub title: String,
    /// Name der DWG- oder DXF-Datei im Projekt, leer = nur Bild.
    pub file: String,
    /// Bild im Projekt (PNG) und seine Lage in Zeichnungseinheiten.
    #[serde(default)]
    pub picture: String,
    #[serde(default)]
    pub picture_box: [f64; 4],
    /// Planblatt der DWG, leer = Modell.
    #[serde(default)]
    pub layout: String,
    pub mm_per_unit: f64,
    /// Zeichnungspunkt, der auf `at` zu liegen kommt.
    pub origin: P2,
    pub at: P2,
    pub visible: bool,
    /// Grau statt in den Farben des Architekten.
    pub gray: bool,
    #[serde(default)]
    pub hidden: Vec<String>,
}

impl Underlay {
    pub fn to_world(&self, p: P2) -> P2 {
        self.at + (p - self.origin) * self.mm_per_unit
    }
    pub fn to_scene(&self, p: P2) -> P2 {
        self.origin + (p - self.at) * (1.0 / self.mm_per_unit)
    }
    /// Vergrössert um den Weltpunkt `fix`, der dabei stehen bleibt.
    pub fn rescale(&mut self, fix: P2, k: f64) {
        self.at = fix + (self.at - fix) * k;
        self.mm_per_unit *= k;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub kind: SheetKind,
    /// Massstab 1:scale, im Schema 1.
    pub scale: f64,
    pub paper: Paper,
    pub landscape: bool,
    /// Linke untere Ecke des Papiers.
    pub origin: P2,
    pub legend: bool,
    pub frame: bool,
    /// Raumhöhe in Metern für die Kabellängen.
    pub room: f64,
    #[serde(default)]
    pub hidden: Vec<Trade>,
    #[serde(default)]
    pub underlay: Option<Underlay>,
    pub items: Vec<Item>,
}

impl Sheet {
    pub fn new(name: impl Into<String>, kind: SheetKind) -> Sheet {
        let plan = kind == SheetKind::Plan;
        Sheet {
            name: name.into(),
            kind,
            scale: if plan { 50.0 } else { 1.0 },
            paper: Paper::A3,
            landscape: true,
            origin: p2(0.0, 0.0),
            legend: plan,
            frame: true,
            room: 2.4,
            hidden: Vec::new(),
            underlay: None,
            items: Vec::new(),
        }
    }
    /// Breite und Höhe des Papiers in mm.
    pub fn paper_size(&self) -> (f64, f64) {
        let (s, l) = self.paper.size();
        if self.landscape { (l, s) } else { (s, l) }
    }
    /// Papier in Weltkoordinaten.
    pub fn page(&self) -> Box2 {
        let (w, h) = self.paper_size();
        Box2::new(self.origin.x, self.origin.y, self.origin.x + w * self.scale, self.origin.y + h * self.scale)
    }
    pub fn item(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn item_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }
    /// Leitungsenden, die an verschobenen Symbolen hängen, nachführen.
    pub fn relink(&mut self) {
        let at: std::collections::HashMap<u64, P2> = self.items.iter().filter_map(|i| Some((i.id, i.symbol()?.at))).collect();
        for i in &mut self.items {
            if let Data::Wire(w) = &mut i.data {
                for (end, link) in [(0, &mut w.from), (w.pts.len().saturating_sub(1), &mut w.to)] {
                    if let Some(id) = *link {
                        match (at.get(&id), w.pts.get_mut(end)) {
                            (Some(p), Some(q)) => *q = *p,
                            _ => *link = None,
                        }
                    }
                }
            }
        }
    }
    /// Kleinstes Papier, auf das die Grösse (mm in Wirklichkeit) mit Rand passt.
    pub fn choose_paper(&mut self, w: f64, h: f64) {
        for scale in [50.0, 100.0, 200.0, 500.0] {
            for paper in [Paper::A3, Paper::A2, Paper::A1, Paper::A0] {
                for landscape in [true, false] {
                    let (s, l) = paper.size();
                    let (pw, ph) = if landscape { (l, s) } else { (s, l) };
                    if w / scale <= pw - 110.0 && h / scale <= ph - 26.0 {
                        (self.scale, self.paper, self.landscape) = (scale, paper, landscape);
                        return;
                    }
                }
            }
        }
        (self.scale, self.paper, self.landscape) = (1000.0, Paper::A0, true);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub title: String,
    pub address: String,
    pub client: String,
    pub planner: String,
    pub drawn: String,
    pub number: String,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub meta: Meta,
    #[serde(default)]
    pub norm: Norm,
    /// Eigene Farben auf weissem Papier; ohne Eintrag gilt die übliche Farbe des Gewerks.
    #[serde(default)]
    pub colors: std::collections::BTreeMap<Trade, u32>,
    #[serde(default)]
    pub texts: Texts,
    pub sheets: Vec<Sheet>,
    pub next: u64,
}

impl Default for Project {
    fn default() -> Self {
        Project { version: VERSION, norm: Norm::Swiss, colors: Default::default(), texts: Texts::default(), meta: Meta { title: "Neues Projekt".into(), ..Meta::default() }, sheets: vec![Sheet::new("Erdgeschoss", SheetKind::Plan)], next: 1 }
    }
}

/// Schwarz wie in kroatischen Projekten üblich gedruckt.
const BLACK: u32 = 0xFF14181A;

impl Project {
    /// Neue Grössen für alle: Was sich ändert, gilt auch, wo vorher eine eigene Grösse stand.
    pub fn set_texts(&mut self, to: Texts) {
        let old = std::mem::replace(&mut self.texts, to);
        for i in self.sheets.iter_mut().flat_map(|s| &mut s.items) {
            match &mut i.data {
                Data::Symbol(y) => {
                    if old.name != to.name {
                        y.texts.name = None;
                    }
                    if old.circuit != to.circuit {
                        y.texts.circuit = None;
                    }
                    if old.other != to.other {
                        y.texts.other = None;
                    }
                }
                Data::Wire(w) if old.circuit != to.circuit => w.text = None,
                _ => {}
            }
        }
    }
    pub fn color(&self, t: Trade, dark: bool) -> u32 {
        match self.colors.get(&t) {
            None if dark => t.rgb_dark(),
            None => t.rgb(),
            Some(c) if dark => lighten(*c),
            Some(c) => *c,
        }
    }
    pub fn black(&self) -> bool {
        Trade::ALL.iter().all(|t| self.colors.get(t) == Some(&BLACK))
    }
    pub fn set_black(&mut self, on: bool) {
        self.colors = if on { Trade::ALL.map(|t| (t, BLACK)).into() } else { Default::default() };
    }
    /// Wechselt die Norm und tauscht Symbole gegen ihr Gegenstück im anderen Land. Liefert, wie viele getauscht sind.
    pub fn set_norm(&mut self, to: Norm) -> usize {
        if self.norm == to {
            return 0;
        }
        self.norm = to;
        self.set_black(to == Norm::Croatian);
        let hr = to == Norm::Croatian;
        let mut n = 0;
        let mut extra = Vec::new();
        for (at, sheet) in self.sheets.iter_mut().enumerate() {
            let scale = sheet.scale;
            for i in &mut sheet.items {
                let Data::Symbol(s) = &mut i.data else { continue };
                let split = crate::croatia::SPLIT.iter().find(|p| hr && s.key == p.0);
                let pair = crate::croatia::PAIRS.iter().find(|p| s.key == if hr { p.0 } else { p.1 });
                let Some(key) = split.map(|p| p.1).or(pair.map(|p| if hr { p.1 } else { p.0 })) else { continue };
                if let Some((_, _, second)) = split.filter(|p| !p.2.is_empty()) {
                    // Zweites Symbol daneben auf derselben Wand
                    let mut t = s.clone();
                    t.name.clear();
                    t.at = t.at + turn(p2(4.5, 0.0), t.rot) * (t.size * scale);
                    if *second == "h.suko" {
                        t.mark.clear();
                    }
                    if swap(&mut t, second, scale).is_some() {
                        extra.push((at, t));
                    }
                }
                let old = crate::symbols::get(&s.key).map(|d| d.trade);
                if let Some(trade) = swap(s, key, scale) {
                    if old == Some(i.trade) {
                        i.trade = trade;
                    }
                    n += 1;
                }
            }
        }
        for (at, s) in extra {
            let trade = crate::symbols::get(&s.key).map_or(Trade::Power, |d| d.trade);
            self.add(at, trade, Data::Symbol(s));
        }
        self.sheets.iter_mut().for_each(Sheet::relink);
        n
    }
    pub fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    pub fn add(&mut self, sheet: usize, trade: Trade, data: Data) -> u64 {
        let id = self.id();
        self.sheets[sheet].items.push(Item { id, trade, data });
        id
    }
    /// Fortlaufende Nummern der Strompfade über alle Schemablätter: Zeile für Zeile, von links nach rechts.
    pub fn path_numbers(&self) -> std::collections::HashMap<u64, usize> {
        let mut all = Vec::new();
        for (n, s) in self.sheets.iter().enumerate().filter(|(_, s)| s.kind == SheetKind::Schema) {
            for i in &s.items {
                if let Some(y) = i.symbol().filter(|y| y.key == "s.pfad") {
                    // gleiche Zeile, auch wenn ein Pfad ein paar Millimeter versetzt steht
                    all.push(((n, -(y.at.y / 20.0).round() as i64, (y.at.x * 100.0) as i64), i.id));
                }
            }
        }
        all.sort();
        all.into_iter().enumerate().map(|(n, (_, id))| (id, n + 1)).collect()
    }
}

/// Hellt dunkle Farben für den dunklen Hintergrund auf.
fn lighten(c: u32) -> u32 {
    let part = |s: u32| (c >> s & 255) as f64;
    let light = (0.3 * part(16) + 0.59 * part(8) + 0.11 * part(0)) / 255.0;
    let k = (0.75 - light).max(0.0);
    [16, 8, 0].iter().fold(0xFF00_0000, |o, s| o | ((part(*s) + (240.0 - part(*s)) * k * 1.2).min(255.0) as u32) << s)
}

/// Tauscht ein Symbol gegen ein anderes und behält eigene Angaben. Liefert dessen Gewerk.
fn swap(s: &mut Symbol, key: &str, scale: f64) -> Option<Trade> {
    let (old, new) = (crate::symbols::get(&s.key)?, crate::symbols::get(key)?);
    // Rücken an der Wand lassen, auch wenn das neue Symbol anders tief ist
    if old.wall && new.wall {
        s.at = s.at + turn(p2(0.0, old.bbox.y0 - new.bbox.y0), s.rot) * (s.size * scale);
    }
    if s.label == old.label {
        s.label = new.label.into();
    }
    if s.height == old.height {
        s.height = new.height;
    }
    s.key = key.into();
    Some(new.trade)
}
