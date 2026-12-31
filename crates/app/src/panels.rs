//! Werkzeuge, Symbolauswahl, Eigenschaften, Material und Ebenen.

use crate::app::{App, Side, pill, tool_button};
use crate::canvas::{Shape, Tool};
use crate::dialogs::{choice, field};
use crate::icons;
use crate::paint;
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Ui, Vec2, vec2};
use lumen_cad_core::draw::{metres, room_area};
use lumen_cad_core::model::*;
use lumen_cad_core::paths;
use lumen_cad_core::spread::{How, MAX};
use lumen_cad_core::{index, material, symbols};

const CABLES: [&str; 18] = [
    "TT 3x1.5", "TT 4x1.5", "TT 5x1.5", "TT 3x2.5", "TT 5x2.5", "TT 5x4", "TT 5x6", "TT 5x10", "T 3x1.5 in M20", "T 5x1.5 in M20", "T 5x2.5 in M25", "Cat 6A", "Cat 7",
    "Glasfaser", "Koaxial", "KNX 2x2x0.8", "U72 1x4x0.8", "Leerrohr M25",
];

const CABLES_HR: [&str; 17] = [
    "PGP 3x1.5", "PGP 4x1.5", "PGP 5x1.5", "PGP 3x2.5", "PGP 5x2.5", "PGP 5x4", "PGP 5x6", "NYM-J 3x1.5", "NYM-J 3x2.5", "NYM-J 5x2.5", "PP00-Y 5x10", "PP00-Y 5x16", "UTP Cat 6", "Koaksijalni RG6",
    "Optički kabel", "CS cijev 20 mm", "CS cijev 25 mm",
];

/// „TT 5x1.5“ → 5 Leiter.
fn cores(cable: &str) -> u32 {
    cable.split_whitespace().find_map(|w| w.split_once('x').filter(|(_, b)| !b.contains('x')).and_then(|(a, _)| a.parse().ok())).unwrap_or(0)
}

fn title(ui: &mut Ui, t: &str, sub: &str) {
    ui.label(RichText::new(t).font(wide(17.0)).color(TEXT));
    if !sub.is_empty() {
        ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(FAINT)).wrap());
    }
    ui.add_space(6.0);
}

/// Inhalt in fester Breite. Ohne das meldet zu breiter Inhalt dem Seitenfeld bei jedem Bild
/// etwas mehr Platzbedarf, und es wächst von selbst.
fn fixed(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let r = ui.available_rect_before_wrap();
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r));
    inner.set_clip_rect(r.intersect(ui.clip_rect()));
    add(&mut inner);
    ui.advance_cursor_after_rect(r);
}

fn small(ui: &mut Ui, t: &str) {
    ui.add_space(3.0);
    ui.label(RichText::new(t).size(12.5).color(FAINT));
}

fn trade_box(ui: &mut Ui, t: &mut Trade) -> bool {
    let old = *t;
    small(ui, "Gewerk (Farbe und Ebene)");
    egui::ComboBox::from_id_salt("gewerk").width(ui.available_width()).selected_text(t.name()).show_ui(ui, |ui| {
        for k in Trade::ALL {
            ui.selectable_value(t, k, k.name());
        }
    });
    old != *t
}

fn metre(ui: &mut Ui, name: &str, mm: &mut f64, range: std::ops::RangeInclusive<f64>) -> bool {
    small(ui, name);
    let mut m = *mm / 1000.0;
    let r = ui.add(egui::DragValue::new(&mut m).speed(0.005).range(range).fixed_decimals(3).suffix(" m"));
    *mm = (m * 1000.0).round();
    r.changed()
}

fn stepper(ui: &mut Ui, n: &mut u32) {
    if ui.button("−").clicked() {
        *n = n.saturating_sub(1).max(1);
    }
    ui.add(egui::DragValue::new(n).range(1..=MAX).speed(0.05));
    if ui.button("+").clicked() {
        *n = (*n + 1).min(MAX);
    }
}

/// Zählen beim Setzen: Schalter und Vorschau der nächsten Bezeichnung.
struct Count<'a> {
    on: &'a mut bool,
    next: String,
}

fn count_fields(ui: &mut Ui, name: &str, c: Option<Count>) {
    let Some(c) = c.filter(|_| !name.is_empty()) else { return };
    ui.checkbox(c.on, "Beim Setzen weiterzählen");
    let t = match (*c.on, name.ends_with(|c: char| c.is_ascii_digit())) {
        (true, true) => format!("Nächste: {}", c.next),
        (true, false) => format!("Zum Zählen eine Zahl anhängen, z. B. {name}1"),
        _ => return,
    };
    ui.label(RichText::new(t).size(12.5).color(FAINT));
}

/// Schriftgrösse in Prozent mit „Für alle“: setzt den Wert des Projekts.
fn text_size(ui: &mut Ui, name: &str, own: &mut Option<u16>, all: &mut u16) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(RichText::new(name).color(DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut v = own.unwrap_or(*all);
            if percent(ui, &mut v) {
                *own = (v != *all).then_some(v);
            }
            if own.is_some() && ui.add_sized([62.0, 28.0], egui::Button::new(RichText::new("Für alle").size(12.5))).on_hover_text("Diese Grösse im ganzen Projekt verwenden").clicked() {
                *all = v;
                *own = None;
            }
        });
    });
}

fn percent(ui: &mut Ui, v: &mut u16) -> bool {
    ui.add_sized([62.0, 28.0], egui::DragValue::new(v).range(50..=400).speed(1.0).suffix(" %")).on_hover_text("Ziehen oder anklicken und eintippen").changed()
}

fn symbol_fields(ui: &mut Ui, s: &mut Symbol, trade: &mut Trade, count: Option<Count>, texts: &mut Texts) {
    let Some(d) = symbols::get(&s.key) else { return };
    if s.key == "s.pfad" {
        ui.label(RichText::new("Zählt von selbst, Blatt für Blatt von links nach rechts.").color(FAINT));
        small(ui, "Grösse");
        choice(ui, &mut s.size, &[(1.0, "100 %"), (1.25, "125 %"), (1.5, "150 %"), (2.0, "200 %")]);
        return;
    }
    if d.schema {
        field(ui, "Bezeichnung (z. B. F1)", &mut s.mark);
        count_fields(ui, &s.mark, count);
        field(ui, "Wert (z. B. C13)", &mut s.label);
    } else {
        field(ui, "Bezeichnung (z. B. L1)", &mut s.name);
        count_fields(ui, &s.name, count);
        if !s.name.is_empty() {
            small(ui, "Bezeichnung steht");
            use lumen_cad_core::model::TagSide as At;
            choice(ui, &mut s.name_at, &[(At::Auto, "Auto"), (At::Top, "Oben"), (At::Right, "Rechts"), (At::Bottom, "Unten"), (At::Left, "Links")]);
        }
        field(ui, "Typ", &mut s.label);
        small(ui, "Anzahl im Apparat");
        let mut n = s.count.max(1);
        if choice(ui, &mut n, &[(1, "1"), (2, "2"), (3, "3"), (4, "4")]) {
            s.count = n;
        }
        ui.columns(2, |c| {
            field(&mut c[0], "Schaltgruppe", &mut s.mark);
            field(&mut c[1], "Stromkreis", &mut s.circuit);
        });
        small(ui, "Montagehöhe ab Boden");
        ui.horizontal(|ui| {
            let mut on = s.height.is_some();
            if ui.checkbox(&mut on, "").changed() {
                s.height = on.then(|| d.height.unwrap_or(1.1));
            }
            if let Some(h) = &mut s.height {
                ui.add(egui::DragValue::new(h).speed(0.01).range(0.0..=20.0).fixed_decimals(2).suffix(" m"));
                if d.height.is_some_and(|n| (n - *h).abs() < 0.005) {
                    ui.label(RichText::new("üblich").size(12.5).color(FAINT));
                }
            } else {
                ui.label(RichText::new("wie die Leitung").size(12.5).color(FAINT));
            }
        });
    }
    small(ui, "Grösse");
    choice(ui, &mut s.size, &[(0.75, "75 %"), (1.0, "100 %"), (1.5, "150 %"), (2.0, "200 %")]);
    small(ui, "Schriftgrösse");
    text_size(ui, "Bezeichnung", &mut s.texts.name, &mut texts.name);
    if !d.schema {
        text_size(ui, "Stromkreis", &mut s.texts.circuit, &mut texts.circuit);
    }
    text_size(ui, if d.schema { "Wert" } else { "Typ, Schaltgruppe" }, &mut s.texts.other, &mut texts.other);
    trade_box(ui, trade);
}

fn wire_fields(ui: &mut Ui, w: &mut Wire, trade: &mut Trade, schema: bool, norm: Norm, texts: &mut Texts) {
    small(ui, "Kabel oder Rohr");
    ui.horizontal(|ui| {
        let room = ui.available_width() - 34.0 - ui.spacing().item_spacing.x;
        let r = ui.add_sized([room, 32.0], egui::TextEdit::singleline(&mut w.cable).margin(vec2(10.0, 7.0)));
        if r.changed() {
            w.cores = cores(&w.cable);
        }
        let b = ui.add_sized([34.0, 32.0], egui::Button::new("…"));
        egui::Popup::menu(&b).show(|ui| {
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for c in if norm == Norm::Croatian { &CABLES_HR[..] } else { &CABLES[..] } {
                    if ui.button(*c).clicked() {
                        w.cable = (*c).into();
                        w.cores = cores(c);
                    }
                }
            });
        });
    });
    ui.checkbox(&mut w.show, "An der Leitung anschreiben");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Leiter").color(FAINT));
        ui.add(egui::DragValue::new(&mut w.cores).range(0..=60).speed(0.1));
    });
    field(ui, "Stromkreis", &mut w.circuit);
    small(ui, "Schriftgrösse");
    text_size(ui, "Stromkreis, Kabel", &mut w.text, &mut texts.circuit);
    if !schema {
        small(ui, "Verlegung");
        egui::ComboBox::from_id_salt("verlegung").width(ui.available_width()).selected_text(w.run.name()).show_ui(ui, |ui| {
            for r in Run::ALL.into_iter().filter(|r| *r != Run::Plain) {
                ui.selectable_value(&mut w.run, r, r.name());
            }
        });
        if w.pts.len() < 3 {
            small(ui, "Form");
            let mut side = if w.bulge == 0.0 { 0 } else { w.bulge.signum() as i32 };
            if choice(ui, &mut side, &[(0, "Gerade"), (1, "Bogen links"), (-1, "Bogen rechts")]) {
                w.bulge = side as f64 * 0.2;
            }
        }
    }
    trade_box(ui, trade);
}

impl App {
    pub fn tools(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let plan = self.sheet().kind == SheetKind::Plan;
        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            for (t, i, n, tip, only) in [
                (Tool::Select, icons::SELECT, "Auswahl", "V", false),
                (Tool::Array, icons::ARRAY, "Verteilen", "E", true),
                (Tool::Wire, icons::WIRE, "Leitung", "L", false),
                (Tool::Room, icons::ROOM, "Raum", "Q", true),
                (Tool::Wall, icons::WALL, "Wand", "W", true),
                (Tool::Door, icons::DOOR, "Türe", "", true),
                (Tool::Window, icons::WINDOW, "Fenster", "", true),
                (Tool::Text, icons::TEXT_T, "Text", "T", false),
                (Tool::Dim, icons::DISTANCE, "Mass", "M", false),
                (Tool::Line, icons::LINE, "Linie", "", false),
                (Tool::Circle, icons::CIRCLE, "Kreis", "", false),
            ] {
                if only && !plan {
                    continue;
                }
                let r = tool_button(ui, i, n, self.tool == t);
                let r = if tip.is_empty() { r } else { r.on_hover_text(format!("Taste {tip}")) };
                if r.clicked() {
                    if t == Tool::Array { self.start_array() } else { self.use_tool(t) }
                    if self.side == Some(Side::Layers) || self.side == Some(Side::Material) {
                        self.side = Some(Side::Props);
                    }
                }
            }
            ui.add_space(4.0);
            ui.separator();
            if tool_button(ui, icons::SNAP, "Fang", self.snap).on_hover_text("Fängt Ecken, Wände und Symbole (F3)").clicked() {
                self.snap = !self.snap;
            }
            if tool_button(ui, icons::ORTHO, "Gerade", self.ortho).on_hover_text("Nur waagrecht oder senkrecht (F8), kurz: Umschalt halten").clicked() {
                self.ortho = !self.ortho;
            }
            if tool_button(ui, icons::FIT, "Alles", false).on_hover_text("Ganzes Blatt zeigen (Pos1)").clicked() {
                self.fitted = false;
            }
        });
    }

    pub fn palette(&mut self, ui: &mut Ui) {
        fixed(ui, |ui| self.palette_body(ui));
    }

    fn palette_body(&mut self, ui: &mut Ui) {
        let schema = self.sheet().kind == SheetKind::Schema;
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Symbol suchen").desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let norm = self.project.norm;
            let lib = symbols::library(norm, schema);
            let words = self.search.trim().to_string();
            if !words.is_empty() {
                let l: Vec<_> = lib.filter(|d| symbols::matches(d, &words)).collect();
                if l.is_empty() {
                    ui.label(RichText::new("Nichts gefunden").color(FAINT));
                }
                return self.cells(ui, &l);
            }
            if schema {
                self.templates(ui);
            }
            let fav: Vec<_> = self.config.favorites.iter().filter_map(|k| symbols::get(k)).filter(|d| d.schema == schema && d.used(norm)).collect();
            if !fav.is_empty() {
                small(ui, "Favoriten");
                self.cells(ui, &fav);
                ui.add_space(4.0);
            }
            let groups = symbols::groups(norm, schema);
            if self.group.is_empty() {
                self.group = groups[0].into();
            }
            for g in groups {
                let open = self.group == g;
                let r = ui.allocate_response(vec2(ui.available_width(), 32.0), Sense::click());
                let bg = if open { CARD_TOP } else if r.hovered() { CARD_HI } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(r.rect, 10.0, bg);
                ui.painter().text(r.rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, g, medium(14.0), if open { TEXT } else { DIM });
                if r.clicked() {
                    self.group = if open { "-".into() } else { g.into() };
                }
                if open {
                    let l: Vec<_> = symbols::library(norm, schema).filter(|d| d.group_in(norm) == g).collect();
                    self.cells(ui, &l);
                }
            }
        });
    }

    fn templates(&mut self, ui: &mut Ui) {
        small(ui, "Strompfade mit einem Klick");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let button = |ui: &mut Ui, t: &str, c: Color32| ui.add(egui::Button::new(RichText::new(t).size(13.0).color(c)).fill(CARD_HI));
            if button(ui, "Einspeisung", ACCENT).on_hover_text("Hausanschluss, Zähler, Hauptschalter, Überspannungsschutz").clicked() {
                self.edit("", paths::add_feed);
            }
            for t in paths::templates(self.project.norm) {
                let tip = format!("{} {}, {}", t.guard.1, if t.cable.is_empty() { "ohne Leitung" } else { t.cable }, "Werte bitte prüfen");
                if button(ui, t.name, TEXT).on_hover_text(tip).clicked() {
                    let n = self.edit("", |p, n| paths::add_path(p, n, t));
                    if n != self.at {
                        self.go(n);
                    }
                }
            }
        });
        ui.add_space(8.0);
    }

    fn cells(&mut self, ui: &mut Ui, l: &[&'static symbols::Def]) {
        let cols = ((ui.available_width() + 4.0) / 60.0).floor().max(3.0);
        let w = (ui.available_width() - 4.0 * (cols - 1.0)) / cols;
        for row in l.chunks(cols as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for d in row {
                    let r = ui.allocate_response(vec2(w, 54.0), Sense::click());
                    let on = matches!(self.tool, Tool::Symbol | Tool::Array) && self.proto.key == d.key;
                    let fav = self.config.favorites.iter().any(|k| k == d.key);
                    let bg = if on { ACTIVE } else if r.hovered() { CARD_TOP } else { CARD_HI };
                    ui.painter().rect_filled(r.rect, 10.0, bg);
                    let c = self.trade_color(d.trade);
                    let mut area = r.rect.shrink(9.0);
                    let label = d.label_in(self.project.norm);
                    if !label.is_empty() {
                        area.max.y -= 7.0;
                        ui.painter().text(r.rect.center_bottom() - vec2(0.0, 3.0), Align2::CENTER_BOTTOM, label, regular(10.5), c);
                    }
                    paint::symbol(ui.painter(), area, d, c);
                    if fav {
                        icons::draw(ui.painter(), Rect::from_min_size(r.rect.right_top() + vec2(-13.0, 3.0), Vec2::splat(10.0)), icons::STAR, WARN);
                    }
                    if r.clicked() {
                        self.pick(d.key);
                    }
                    if r.secondary_clicked() {
                        if fav {
                            self.config.favorites.retain(|k| k != d.key);
                        } else {
                            self.config.favorites.push(d.key.into());
                        }
                        self.keep_config();
                    }
                    let norm = self.project.norm;
                    let name = if norm == Norm::Croatian { format!("{}\n{}", d.title(norm), d.name) } else { d.name.into() };
                    r.on_hover_text(format!("{name}\nRechtsklick: {}", if fav { "aus Favoriten entfernen" } else { "zu den Favoriten" }));
                }
            });
        }
    }

    pub fn side_panel(&mut self, ui: &mut Ui, s: Side) {
        fixed(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match s {
                Side::Props => self.props(ui),
                Side::Material => self.material(ui),
                Side::Layers => self.layers(ui),
            });
        });
    }

    fn props(&mut self, ui: &mut Ui) {
        if self.sel.is_empty() {
            return self.tool_props(ui);
        }
        let first = *self.sel.iter().next().unwrap();
        // Bei mehreren gelten die Felder des ersten; geändert wird bei allen gleicher Art
        let Some(old) = self.sheet().item(first).cloned() else { return };
        let n = self.sel.len();
        let schema = self.sheet().kind == SheetKind::Schema;
        let name = match &old.data {
            Data::Symbol(s) => symbols::get(&s.key).map_or("Unbekanntes Symbol", |d| d.title(self.project.norm)),
            Data::Wire(_) => "Leitung",
            Data::Wall { .. } => "Wand",
            Data::Opening { kind: OpeningKind::Door, .. } => "Türe",
            Data::Opening { kind: OpeningKind::Window, .. } => "Fenster",
            Data::Opening { .. } => "Durchgang",
            Data::Text { .. } => "Text",
            Data::Dim { .. } => "Mass",
            Data::Line { .. } => "Linie",
            Data::Circle { .. } => "Kreis",
        };
        title(ui, name, &if n > 1 { format!("{n} ausgewählt, Änderungen gelten für alle gleicher Art") } else { String::new() });
        let mut new = old.clone();
        let mut texts = self.project.texts;
        match &mut new.data {
            Data::Symbol(s) => symbol_fields(ui, s, &mut new.trade, None, &mut texts),
            Data::Wire(w) => {
                if !schema {
                    let m = material::wire_length(self.sheet(), w);
                    ui.label(RichText::new(format!("Länge {m:.1} m mit den Höhen, ohne Zuschlag")).color(DIM));
                }
                wire_fields(ui, w, &mut new.trade, schema, self.project.norm, &mut texts);
            }
            Data::Wall { pts, thick, closed } => {
                if *closed && pts.len() == 4 {
                    let (a, b) = (pts[0].dist(pts[1]) - *thick, pts[1].dist(pts[2]) - *thick);
                    ui.label(RichText::new(format!("Innen {} × {} m, {:.1} m²", metres(a), metres(b), room_area(pts, *thick))).color(DIM));
                }
                metre(ui, "Wandstärke", thick, 0.03..=1.0);
            }
            Data::Opening { width, thick, mirror, flip, kind, .. } => {
                metre(ui, "Breite", width, 0.3..=12.0);
                metre(ui, "Wandstärke", thick, 0.03..=1.0);
                small(ui, "Art");
                choice(ui, kind, &[(OpeningKind::Door, "Türe"), (OpeningKind::Window, "Fenster"), (OpeningKind::Gap, "Durchgang")]);
                if *kind == OpeningKind::Door {
                    ui.checkbox(mirror, "Anschlag auf der anderen Seite");
                    ui.checkbox(flip, "Öffnet auf die andere Seite");
                }
            }
            Data::Text { text, height, align, rot, .. } => {
                let r = ui.add(egui::TextEdit::multiline(text).desired_rows(3).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                if std::mem::take(&mut self.focus_text) {
                    r.request_focus();
                    // Vorgabe markieren, damit das Tippen sie ersetzt
                    if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
                        s.store(ui.ctx(), r.id);
                    }
                }
                small(ui, "Schrifthöhe auf Papier");
                choice(ui, height, &[(1.8, "1.8"), (2.5, "2.5"), (3.5, "3.5"), (5.0, "5"), (7.0, "7 mm")]);
                small(ui, "Ausrichtung");
                choice(ui, align, &[(Align::Left, "Links"), (Align::Center, "Mitte"), (Align::Right, "Rechts")]);
                small(ui, "Drehung");
                ui.add(egui::DragValue::new(rot).range(0.0..=359.0).suffix("°"));
                trade_box(ui, &mut new.trade);
            }
            Data::Dim { a, b, .. } => {
                ui.label(RichText::new(if schema { format!("{:.1} mm", a.dist(*b)) } else { format!("{} m", metres(a.dist(*b))) }).color(DIM));
            }
            Data::Line { closed, fill, dash, .. } => {
                ui.checkbox(dash, "Gestrichelt");
                ui.checkbox(closed, "Geschlossen");
                if *closed {
                    ui.checkbox(fill, "Gefüllt");
                }
                trade_box(ui, &mut new.trade);
            }
            Data::Circle { r, .. } => {
                if schema {
                    small(ui, "Radius");
                    ui.add(egui::DragValue::new(r).range(0.5..=200.0).suffix(" mm"));
                } else {
                    metre(ui, "Radius", r, 0.01..=50.0);
                }
                trade_box(ui, &mut new.trade);
            }
        }
        if texts != self.project.texts {
            self.use_texts(texts);
        } else if new != old {
            let sel = self.sel.clone();
            self.edit(&format!("felder {first}"), |p, n| {
                for i in p.sheets[n].items.iter_mut().filter(|i| sel.contains(&i.id)) {
                    transfer(&old, &new, i);
                }
            });
        }
        ui.add_space(12.0);
        let symbols = self.sheet().items.iter().filter(|i| i.symbol().is_some() && self.sel.contains(&i.id)).count();
        // Kleinste Bezeichnung der Auswahl, damit ein zweiter Klick nichts verschiebt
        let kind = self.sheet().kind;
        let start = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).filter_map(Item::symbol).map(|y| y.tag(kind).to_string()).filter(|t| !t.is_empty()).min_by_key(|t| index::natural(t));
        if let (true, Some(start)) = (symbols > 1, start)
            && pill(ui, &format!("Durchnummerieren ab {start}"), vec2(ui.available_width(), 36.0), false).on_hover_text("Reihe für Reihe von oben links").clicked()
        {
            let ids = self.sel.iter().copied().collect();
            self.edit("", |p, n| index::number(p, n, &ids, &start));
        }
        if symbols > 2 && !schema && pill(ui, "In einer Reihe gleich verteilen", vec2(ui.available_width(), 36.0), false).clicked() {
            self.even_out();
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            if pill(ui, "Verdoppeln", vec2(w, 36.0), false).clicked() {
                let l = self.sheet().items.iter().filter(|i| self.sel.contains(&i.id)).cloned().collect();
                self.paste(l, None);
            }
            if pill(ui, "Löschen", vec2(w, 36.0), false).clicked() {
                self.delete();
            }
        });
    }

    /// Einzeln setzen oder verteilen.
    fn placing(&mut self, ui: &mut Ui) {
        small(ui, "Setzen");
        let mut s = (self.tool == Tool::Array).then_some(self.shape);
        if choice(ui, &mut s, &[(None, "Einzeln"), (Some(Shape::Room), "Raum"), (Some(Shape::Rect), "Rechteck"), (Some(Shape::Line), "Linie")]) {
            match s {
                Some(s) => {
                    self.shape = s;
                    self.use_tool(Tool::Array);
                }
                None => self.use_tool(Tool::Symbol),
            }
        }
    }

    fn spread_fields(&mut self, ui: &mut Ui) {
        let hint = match self.shape {
            Shape::Room => "Zeiger in den Raum halten: Er wird zwischen den Wänden erkannt. Stören Möbel, blende sie unter „Ebenen“ aus oder nimm „Rechteck“.",
            Shape::Rect => "Zwei Ecken anklicken.",
            Shape::Line => "Anfang und Ende anklicken.",
        };
        ui.add(egui::Label::new(RichText::new(hint).size(12.5).color(FAINT)).wrap());
        let line = self.shape == Shape::Line;
        let s = &mut self.spread;
        small(ui, "Vorgabe");
        choice(ui, &mut s.how, &[(How::Count, "Anzahl"), (How::Pitch, "Raster"), (How::Both, "Beides")]);
        if s.how != How::Pitch {
            small(ui, if line { "Anzahl" } else { "Anzahl nebeneinander × untereinander" });
            ui.horizontal(|ui| {
                stepper(ui, &mut s.cols);
                if !line {
                    ui.label("×");
                    stepper(ui, &mut s.rows);
                }
            });
        }
        if s.how != How::Count {
            small(ui, if line { "Abstand" } else { "Raster waagrecht × senkrecht" });
            ui.horizontal(|ui| {
                let field = |ui: &mut Ui, mm: &mut f64| {
                    let mut m = *mm / 1000.0;
                    ui.add(egui::DragValue::new(&mut m).speed(0.01).range(0.05..=20.0).fixed_decimals(3).suffix(" m"));
                    *mm = (m * 1000.0).round();
                };
                field(ui, &mut s.dx);
                if !line {
                    ui.label("×");
                    field(ui, &mut s.dy);
                }
            });
            ui.horizontal(|ui| {
                for (t, d) in [("0.60", 600.0), ("0.625", 625.0), ("1.20", 1200.0), ("1.25", 1250.0)] {
                    if ui.add(egui::Button::new(RichText::new(t).size(12.5).color(DIM)).fill(CARD_HI)).on_hover_text("Übliches Mass, z. B. einer Rasterdecke").clicked() {
                        (s.dx, s.dy) = (d, d);
                    }
                }
            });
        }
        if s.how == How::Both {
            ui.label(RichText::new("Wird mittig gesetzt").size(12.5).color(FAINT));
        } else {
            small(ui, "Abstand zur Wand");
            let mut own = s.edge.is_some();
            if choice(ui, &mut own, &[(false, "Automatisch"), (true, "Eigener")]) {
                s.edge = own.then_some(600.0);
            }
            if let Some(e) = &mut s.edge {
                metre(ui, if s.how == How::Pitch { "Mindestens" } else { "Genau" }, e, 0.0..=10.0);
            }
        }
        ui.add_space(6.0);
        ui.checkbox(&mut self.chain, "Gleich mit Leitungen verbinden");
        if self.chain {
            ui.label(RichText::new(format!("{}, {}", self.wire.cable, self.wire.run.name())).size(12.5).color(FAINT));
        }
    }

    /// Schriftgrösse für das ganze Projekt, auch für Objekte mit eigener.
    fn use_texts(&mut self, t: Texts) {
        self.config.texts = t;
        self.keep_config();
        self.edit("", |p, _| p.set_texts(t));
    }

    fn tool_props(&mut self, ui: &mut Ui) {
        let mut texts = self.project.texts;
        match self.tool {
            Tool::Symbol => {
                let name = symbols::get(&self.proto.key).map_or("", |d| d.title(self.project.norm));
                title(ui, name, "Gilt für die nächsten Symbole");
                if self.sheet().kind == SheetKind::Plan {
                    self.placing(ui);
                }
                let next = self.next_names(1).remove(0);
                symbol_fields(ui, &mut self.proto, &mut self.proto_trade, Some(Count { on: &mut self.counting, next }), &mut texts);
            }
            Tool::Array => {
                let name = symbols::get(&self.proto.key).map_or("", |d| d.title(self.project.norm));
                title(ui, "Verteilen", name);
                self.placing(ui);
                self.spread_fields(ui);
                ui.add_space(8.0);
                let next = self.next_names(1).remove(0);
                let count = Count { on: &mut self.counting, next };
                egui::CollapsingHeader::new("Symbol und Bezeichnung").default_open(true).show(ui, |ui| symbol_fields(ui, &mut self.proto, &mut self.proto_trade, Some(count), &mut texts));
            }
            Tool::Wire => {
                title(ui, "Leitung", "Gilt für die nächsten Leitungen");
                let schema = self.sheet().kind == SheetKind::Schema;
                let norm = self.project.norm;
                wire_fields(ui, &mut self.wire, &mut self.wire_trade, schema, norm, &mut texts);
            }
            Tool::Wall | Tool::Room => {
                title(ui, if self.tool == Tool::Wall { "Wand" } else { "Raum" }, "");
                metre(ui, "Wandstärke", &mut self.thick, 0.03..=1.0);
            }
            Tool::Door | Tool::Window => {
                let door = self.tool == Tool::Door;
                title(ui, if door { "Türe" } else { "Fenster" }, "");
                metre(ui, "Breite", if door { &mut self.door } else { &mut self.window }, 0.3..=12.0);
            }
            _ => {
                let plan = self.sheet().kind == SheetKind::Plan;
                title(ui, "Eigenschaften", "Etwas anklicken, um es zu bearbeiten.");
                ui.add_space(6.0);
                let steps: &[&str] = if plan {
                    &["Grundriss hinterlegen oder mit „Raum“ zeichnen", "Links Schalter, Steckdosen und Leuchten wählen und setzen", "Mit „Leitung“ von Symbol zu Symbol klicken", "Oben „Ausgeben“: PDF, DXF oder Materialliste"]
                } else {
                    &["Links „Einspeisung“ anklicken", "Strompfade der Reihe nach anklicken", "Werte antippen und rechts anpassen", "Oben „Ausgeben“: PDF oder DXF"]
                };
                for (i, s) in steps.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(format!("{}", i + 1)).font(medium(14.0)).color(ACCENT));
                        ui.add(egui::Label::new(RichText::new(*s).color(DIM)).wrap());
                    });
                }
            }
        }
        if texts != self.project.texts {
            self.use_texts(texts);
        }
    }

    /// Verzeichnis der bezeichneten Apparate; ein Klick springt hin.
    fn devices(&mut self, ui: &mut Ui) {
        title(ui, "Apparate", &format!("Bezeichnungen auf „{}“", self.sheet().name));
        let rows = index::list(&self.project, Some(self.at));
        let kind = self.sheet().kind;
        let bare: Vec<u64> = self.sheet().items.iter().filter(|i| i.symbol().is_some_and(|y| y.key != "s.pfad" && y.tag(kind).trim().is_empty())).map(|i| i.id).collect();
        if rows.iter().any(|r| r.twice) {
            ui.add(egui::Label::new(RichText::new("Orange: Bezeichnung kommt mehrfach vor").size(12.5).color(WARN)).wrap());
        }
        let mut jump = None;
        for r in &rows {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            let on = self.sel.contains(&r.id);
            if on || resp.hovered() {
                ui.painter().rect_filled(rect, 8.0, if on { ACTIVE } else { CARD_HI });
            }
            let g = ui.painter().with_clip_rect(rect.shrink2(vec2(8.0, 0.0)).intersect(ui.clip_rect()));
            let c = if r.twice { WARN } else { ACCENT };
            let name = g.text(rect.left_top() + vec2(8.0, 4.0), Align2::LEFT_TOP, &r.name, medium(13.5), c);
            let more: Vec<String> = [r.kind.clone(), if r.circuit.is_empty() { String::new() } else { format!("Stromkreis {}", r.circuit) }].into_iter().filter(|t| !t.is_empty()).collect();
            g.text(egui::pos2(name.right() + 10.0, rect.top() + 5.0), Align2::LEFT_TOP, more.join(" · "), regular(12.0), FAINT);
            g.text(rect.left_bottom() + vec2(8.0, -4.0), Align2::LEFT_BOTTOM, &r.what, regular(12.0), if on { ON_ACTIVE } else { DIM });
            if resp.clicked() {
                jump = Some(r.id);
            }
        }
        if let Some(id) = jump {
            self.use_tool(Tool::Select);
            if let Some(y) = self.sheet().item(id).and_then(Item::symbol) {
                (self.cam.x, self.cam.y) = (y.at.x, y.at.y);
            }
            self.sel = [id].into();
        }
        if rows.is_empty() {
            ui.add(egui::Label::new(RichText::new("Noch nichts bezeichnet. Beim Setzen oder bei einem ausgewählten Apparat rechts unter „Bezeichnung“ eintragen.").color(FAINT)).wrap());
        }
        ui.add_space(10.0);
        if !bare.is_empty() && pill(ui, &format!("{} ohne Bezeichnung auswählen", bare.len()), vec2(ui.available_width(), 36.0), false).clicked() {
            self.use_tool(Tool::Select);
            self.sel = bare.into_iter().collect();
        }
        if !rows.is_empty() && pill(ui, "Als Tabelle speichern", vec2(ui.available_width(), 38.0), true).clicked() {
            self.export_index(false);
        }
    }

    fn material(&mut self, ui: &mut Ui) {
        choice(ui, &mut self.index, &[(false, "Material"), (true, "Apparate")]);
        ui.add_space(6.0);
        if self.index {
            return self.devices(ui);
        }
        title(ui, "Material", &format!("Gezählt auf „{}“", self.sheet().name));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Zuschlag auf Kabel").color(FAINT));
            ui.add(egui::DragValue::new(&mut self.reserve).range(0.0..=100.0).suffix(" %"));
        });
        let rows = material::list(&self.project, Some(self.at), self.reserve);
        if rows.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("Noch nichts gezeichnet").color(FAINT));
            return;
        }
        let mut group = String::new();
        for r in &rows {
            if r.group != group {
                group.clone_from(&r.group);
                ui.add_space(6.0);
                ui.label(RichText::new(&group).font(medium(13.5)).color(ACCENT));
            }
            ui.horizontal(|ui| {
                let n = if r.unit == "m" { format!("{:.1} m", r.amount) } else { format!("{:.0}", r.amount) };
                let name = if r.kind.is_empty() { r.name.clone() } else { format!("{} · {}", r.name, r.kind) };
                ui.add(egui::Label::new(RichText::new(name).size(13.0).color(TEXT)).truncate().wrap_mode(egui::TextWrapMode::Truncate)).on_hover_text(&r.name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(n).font(medium(13.0)).color(TEXT)));
            });
        }
        ui.add_space(12.0);
        if pill(ui, "Als Tabelle speichern", vec2(ui.available_width(), 38.0), true).clicked() {
            self.export_csv(false);
        }
    }

    fn layers(&mut self, ui: &mut Ui) {
        title(ui, "Ebenen", "Ausgeblendetes fehlt auch im PDF. Klick aufs Farbfeld ändert die Farbe.");
        let mut black = self.project.black();
        if choice(ui, &mut black, &[(false, "Farbig"), (true, "Alles schwarz")]) {
            self.edit("", |p, _| p.set_black(black));
        }
        ui.add_space(6.0);
        for t in Trade::ALL {
            let n = self.sheet().items.iter().filter(|i| i.trade == t).count();
            if n == 0 {
                continue;
            }
            let mut on = !self.sheet().hidden.contains(&t);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, RichText::new(t.name())).changed() {
                    self.edit("", |p, n| {
                        let h = &mut p.sheets[n].hidden;
                        if on { h.retain(|x| *x != t) } else { h.push(t) }
                    });
                    self.sel.clear();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let c = self.project.color(t, false);
                    let mut c = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
                    if ui.color_edit_button_srgb(&mut c).changed() {
                        let c = 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                        self.edit("farbe", |p, _| p.colors.insert(t, c));
                    }
                    ui.label(RichText::new(n.to_string()).size(12.5).color(FAINT));
                });
            });
        }
        ui.add_space(10.0);
        title(ui, "Schriftgrösse", "Für das ganze Projekt. Einzelne Symbole und Leitungen lassen sich in den Eigenschaften anpassen.");
        let mut t = self.project.texts;
        let mut changed = false;
        for (name, v) in [("Bezeichnung der Apparate", &mut t.name), ("Stromkreis, Kabel", &mut t.circuit), ("Typ, Schaltgruppe, Wert", &mut t.other)] {
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
        ui.label(RichText::new(name).color(DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| changed |= percent(ui, v));
            });
        }
        if t != Texts::default() && pill(ui, "Zurück auf 100 %", vec2(ui.available_width(), 34.0), false).clicked() {
            self.use_texts(Texts::default());
        } else if changed {
            self.config.texts = t;
            self.keep_config();
            self.edit("schrift", |p, _| p.texts = t);
        }
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);
        let Some(mut u) = self.sheet().underlay.clone() else {
            title(ui, "Grundriss", "DWG, DXF, PDF oder ein Bild als Hintergrund");
            if pill(ui, "Grundriss hinterlegen", vec2(ui.available_width(), 38.0), true).clicked() {
                self.pick_import();
            }
            return;
        };
        let old = u.clone();
        title(ui, "Grundriss", &u.title);
        ui.checkbox(&mut u.visible, "Anzeigen");
        if !u.file.is_empty() {
            ui.checkbox(&mut u.gray, "Grau statt in Farbe");
        }
        if pill(ui, "An bekannter Strecke messen", vec2(ui.available_width(), 36.0), self.tool == Tool::Calibrate).clicked() {
            self.use_tool(Tool::Calibrate);
        }
        if let Some(l) = &self.under {
            if l.layouts.len() > 1 || !u.layout.is_empty() {
                small(ui, "Planblatt");
                egui::ComboBox::from_id_salt("planblatt")
                    .width(ui.available_width())
                    .selected_text(if u.layout.is_empty() { "Modell" } else { &u.layout })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut u.layout, String::new(), "Modell");
                        for n in &l.layouts {
                            ui.selectable_value(&mut u.layout, n.clone(), n);
                        }
                    });
            }
            let names: Vec<&str> = l.scene.layers.iter().filter(|l| l.count > 0).map(|l| l.name.as_str()).collect();
            if names.len() > 1 {
                small(ui, &format!("{} Ebenen im Grundriss", names.len()));
                if names.len() > 12 {
                    ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Ebene suchen").desired_width(f32::INFINITY).margin(vec2(10.0, 6.0)));
                }
                let f = self.filter.to_lowercase();
                for n in names.into_iter().filter(|n| f.is_empty() || n.to_lowercase().contains(&f)) {
                    let mut on = !u.hidden.iter().any(|h| h == n);
                    if ui.checkbox(&mut on, RichText::new(n).size(13.0)).changed() {
                        if on { u.hidden.retain(|h| h != n) } else { u.hidden.push(n.into()) }
                    }
                }
            }
        }
        ui.add_space(8.0);
        let mut keep = true;
        if ui.add(egui::Button::new(RichText::new("Grundriss entfernen").color(WARN)).frame(false)).clicked() {
            keep = false;
        }
        if !keep {
            self.edit("", |p, n| p.sheets[n].underlay = None);
            self.toast("Grundriss entfernt. Strg+Z holt ihn zurück.");
        } else if u != old {
            let layout = u.layout != old.layout;
            self.edit("grundriss", |p, n| p.sheets[n].underlay = Some(u));
            if layout {
                self.toast("Anderes Planblatt: bitte Lage und Massstab prüfen.");
            }
        }
    }
}

/// Überträgt nur, was sich zwischen `old` und `new` geändert hat.
fn transfer(old: &Item, new: &Item, to: &mut Item) {
    if to.id == new.id {
        *to = new.clone();
        return;
    }
    if std::mem::discriminant(&old.data) != std::mem::discriminant(&to.data) {
        return;
    }
    if new.trade != old.trade {
        to.trade = new.trade;
    }
    macro_rules! take {
        ($o:expr, $n:expr, $t:expr, $($f:ident),+) => {{ $( if $o.$f != $n.$f { $t.$f = $n.$f.clone(); } )+ }};
    }
    match (&old.data, &new.data, &mut to.data) {
        (Data::Symbol(o), Data::Symbol(n), Data::Symbol(t)) => take!(o, n, t, label, count, mark, circuit, height, size, name, name_at, texts),
        (Data::Wire(o), Data::Wire(n), Data::Wire(t)) => {
            take!(o, n, t, cable, cores, circuit, show, run, text);
            if o.bulge != n.bulge && t.pts.len() == 2 {
                t.bulge = n.bulge;
            }
        }
        (Data::Wall { thick: o, .. }, Data::Wall { thick: n, .. }, Data::Wall { thick, .. }) if o != n => *thick = *n,
        (Data::Opening { width: o, thick: p, .. }, Data::Opening { width: n, thick: q, .. }, Data::Opening { width, thick, .. }) => {
            if o != n {
                *width = *n;
            }
            if p != q {
                *thick = *q;
            }
        }
        (Data::Text { height: o, align: p, .. }, Data::Text { height: n, align: q, .. }, Data::Text { height, align, .. }) => {
            if o != n {
                *height = *n;
            }
            if p != q {
                *align = *q;
            }
        }
        _ => {}
    }
}
