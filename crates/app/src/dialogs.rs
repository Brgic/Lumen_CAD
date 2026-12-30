//! Fragen und Angaben in kleinen Fenstern.

use crate::app::{App, Dialog, PdfAsk, pill};
use crate::theme::*;
use eframe::egui::{self, Color32, Context, Key, RichText, Ui, vec2};
use lumen_cad_core::arch::geom::p2;
use lumen_cad_core::draw::{metres, work_area};
use lumen_cad_core::model::*;

fn head(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).font(wide(20.0)).color(TEXT));
    if !sub.is_empty() {
        ui.add(egui::Label::new(RichText::new(sub).color(FAINT)).wrap());
    }
    ui.add_space(8.0);
}

fn buttons(ui: &mut Ui, back: &str, go: &str) -> (bool, bool) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        (pill(ui, back, vec2(w, 42.0), false).clicked(), pill(ui, go, vec2(w, 42.0), true).clicked())
    })
    .inner
}

pub fn field(ui: &mut Ui, name: &str, text: &mut String) -> egui::Response {
    ui.label(RichText::new(name).size(12.5).color(FAINT));
    let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY).margin(vec2(10.0, 7.0)));
    ui.add_space(2.0);
    r
}

/// Auswahl nebeneinander; gibt true zurück, wenn sich etwas ändert.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, all: &[(T, &str)]) -> bool {
    let old = *now;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for (v, t) in all {
            let on = *now == *v;
            let (bg, c) = if on { (ACTIVE, ON_ACTIVE) } else { (CARD_HI, DIM) };
            if ui.add(egui::Button::new(RichText::new(*t).font(medium(13.5)).color(c)).fill(bg)).clicked() {
                *now = *v;
            }
        }
    });
    old != *now
}

fn number(t: &str) -> Option<f64> {
    let t = t.trim().to_lowercase().replace(',', ".");
    let (t, k) = if let Some(t) = t.strip_suffix("mm") {
        (t, 0.001)
    } else if let Some(t) = t.strip_suffix("cm") {
        (t, 0.01)
    } else {
        (t.trim_end_matches('m'), 1.0)
    };
    t.trim().parse::<f64>().ok().map(|v| v * k).filter(|v| *v > 0.0 && v.is_finite())
}

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let width = match &d {
            Dialog::Pdf(_) => 560.0,
            Dialog::Keys => 540.0,
            Dialog::Project(_) | Dialog::Sheet(_) => 480.0,
            _ => 420.0,
        };
        let r = egui::Modal::new(egui::Id::unique("fenster"))
            .frame(egui::Frame::new().fill(CARD).corner_radius(22).inner_margin(22).stroke(egui::Stroke::new(1.0, CARD_TOP)))
            .backdrop_color(Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(width);
                self.body(ui, &mut d)
            });
        // true = fertig; Esc oder Klick daneben bricht ab
        if !r.inner && !r.should_close() && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    fn body(&mut self, ui: &mut Ui, d: &mut Dialog) -> bool {
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        match d {
            Dialog::Error(t) => {
                head(ui, "Das hat nicht geklappt", "");
                ui.add(egui::Label::new(RichText::new(t.as_str()).color(DIM)).wrap());
                ui.add_space(14.0);
                pill(ui, "Schliessen", vec2(ui.available_width(), 42.0), true).clicked() || enter
            }
            Dialog::Password { name, data, wrong, text, fresh } => {
                head(ui, "PDF ist geschützt", if *wrong { "Das Passwort stimmt nicht." } else { "Zum Lesen braucht es das Passwort." });
                let e = ui.add(egui::TextEdit::singleline(text).password(true).hint_text("Passwort").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                if std::mem::take(fresh) {
                    e.request_focus();
                }
                let (back, go) = buttons(ui, "Abbrechen", "Öffnen");
                if (go || enter) && !text.is_empty() {
                    self.inspect_pdf(name.clone(), data.clone(), 1, text.clone());
                    return true;
                }
                back
            }
            Dialog::Pdf(a) => self.pdf_body(ui, a, enter),
            Dialog::Calibrate { at, raw, text, bad, fresh } => {
                head(ui, "Wie lang ist die Strecke wirklich?", &format!("Im Moment misst sie {} m.", metres(*raw)));
                let e = ui.add(egui::TextEdit::singleline(text).hint_text("z. B. 4.70 m oder 90 cm").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                if std::mem::take(fresh) {
                    e.request_focus();
                }
                ui.label(RichText::new("Ohne Angabe gilt Meter. Am genausten wird es mit einer langen Strecke.").size(13.0).color(if *bad { WARN } else { FAINT }));
                let (back, go) = buttons(ui, "Abbrechen", "Übernehmen");
                if go || enter {
                    match number(text) {
                        Some(m) => {
                            let (fix, k) = (*at, m * 1000.0 / *raw);
                            let size = self.under.as_ref().map(|l| l.scene.fit());
                            self.edit("", |p, n| {
                                let s = &mut p.sheets[n];
                                let empty = s.items.is_empty();
                                let Some(mut u) = s.underlay.take() else { return };
                                u.rescale(fix, k);
                                if let Some(b) = size.filter(|_| empty) {
                                    // Auf einem noch leeren Blatt gleich passendes Papier wählen und mittig legen
                                    s.choose_paper(b.w() * u.mm_per_unit, b.h() * u.mm_per_unit);
                                    u.at = work_area(s).center();
                                }
                                s.underlay = Some(u);
                            });
                            self.fitted = false;
                            self.use_tool(crate::canvas::Tool::Select);
                            self.toast("Massstab übernommen");
                            return true;
                        }
                        None => *bad = true,
                    }
                }
                back
            }
            Dialog::Project(m) => {
                head(ui, "Projekt", "Diese Angaben stehen im Plankopf aller Blätter.");
                let mut n = self.project.norm;
                ui.label(RichText::new("Land für Symbole, Farben und Sprache des Plankopfs").size(12.5).color(FAINT));
                if choice(ui, &mut n, &[(Norm::Swiss, "Schweiz"), (Norm::Croatian, "Kroatien")]) {
                    self.use_norm(n);
                }
                ui.add_space(4.0);
                field(ui, "Projekt", &mut m.title);
                field(ui, "Adresse", &mut m.address);
                ui.columns(2, |c| {
                    field(&mut c[0], "Bauherrschaft", &mut m.client);
                    field(&mut c[1], "Planer / Firma", &mut m.planner);
                    field(&mut c[0], "Gezeichnet", &mut m.drawn);
                    field(&mut c[1], "Plan-Nr.", &mut m.number);
                    field(&mut c[0], "Datum", &mut m.date);
                });
                let (back, go) = buttons(ui, "Abbrechen", "Übernehmen");
                if go || enter {
                    let m = m.clone();
                    // Firma und Kürzel gelten auch fürs nächste Projekt
                    (self.config.planner, self.config.drawn) = (m.planner.clone(), m.drawn.clone());
                    self.keep_config();
                    self.edit("", |p, _| p.meta = m);
                    return true;
                }
                back
            }
            Dialog::Sheet(s) => self.sheet_body(ui, s),
            Dialog::DeleteSheet => {
                let n = self.sheet().items.len();
                head(ui, "Blatt löschen?", &format!("„{}“ mit {n} Objekten. Strg+Z holt es zurück, solange das Projekt offen ist.", self.sheet().name));
                let (back, go) = buttons(ui, "Abbrechen", "Löschen");
                if go {
                    self.edit("", |p, n| {
                        if p.sheets.len() > 1 {
                            p.sheets.remove(n);
                        }
                        // Das Blatt danach rückt nach, darum nichts weiter anfassen
                        n.min(p.sheets.len() - 1)
                    });
                    self.go(self.at);
                }
                back || go
            }
            Dialog::Unsaved(next) => {
                head(ui, "Änderungen speichern?", &format!("„{}“ hat Änderungen, die noch nicht gespeichert sind.", self.project.meta.title));
                let mut done = false;
                let w = ui.available_width();
                if pill(ui, "Speichern", vec2(w, 42.0), true).clicked() || enter {
                    if self.save(false) {
                        self.follow(next.clone());
                    }
                    done = true;
                }
                if pill(ui, "Nicht speichern", vec2(w, 42.0), false).clicked() {
                    self.follow(next.clone());
                    done = true;
                }
                done | pill(ui, "Abbrechen", vec2(w, 42.0), false).clicked()
            }
            Dialog::About => {
                head(ui, "Lumen CAD", &format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.add(egui::Label::new(RichText::new("Zeichnet Elektroinstallationspläne und Schemas mit in der Schweiz üblichen Symbolen. Offener Quelltext (MIT): github.com/Brgic/Lumen_CAD. Das Programm geht nie ins Internet.").color(DIM)).wrap());
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new("Absicherungen, Querschnitte und Kabellängen sind Ausgangswerte. Verantwortlich für die Auslegung nach NIN ist die Fachperson.").color(WARN)).wrap());
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new("Liest mit acadrust (MPL-2.0) und hayro, schreibt mit krilla, zeichnet mit egui und wgpu (Apache-2.0 oder MIT). Schrift Roboto Flex (OFL). Vollständige Liste in LIZENZEN.txt.").size(12.5).color(FAINT)).wrap());
                ui.add_space(14.0);
                pill(ui, "Schliessen", vec2(ui.available_width(), 42.0), true).clicked() || enter
            }
            Dialog::Keys => {
                head(ui, "Bedienung", "");
                egui::Grid::new("tasten").num_columns(2).spacing([22.0, 5.0]).show(ui, |ui| {
                    for (k, t) in [
                        ("Mausrad", "Zoomen; der Punkt unter dem Zeiger bleibt stehen"),
                        ("Rechte Taste halten", "Plan verschieben; geht auch mit der mittleren Taste"),
                        ("Leertaste halten", "Plan mit der linken Taste verschieben (Touchpad)"),
                        ("Rechtsklick, Esc", "Beenden, zurück zur Auswahl"),
                        ("V  E  L  Q  W  T  M", "Auswahl, Verteilen, Leitung, Raum, Wand, Text, Mass"),
                        ("R, S", "Drehen, spiegeln"),
                        ("Umschalt halten", "Frei setzen ohne Wand und Flucht; Gerade umkehren"),
                        ("Zahl und Enter", "Genaue Länge in Metern beim Zeichnen"),
                        ("Pfeile", "Auswahl um 1 cm schieben, mit Umschalt 10 cm"),
                        ("Strg+C, Strg+V, Strg+D", "Kopieren, einfügen, verdoppeln"),
                        ("Strg+Z, Strg+Y", "Rückgängig, wiederholen"),
                        ("Entf", "Löschen"),
                        ("F3, F8", "Punktfang, nur waagrecht und senkrecht"),
                        ("Pos1", "Ganzes Blatt zeigen"),
                        ("Strg+Bild auf/ab", "Blatt wechseln"),
                        ("Strg+S, Strg+P", "Speichern, als PDF ausgeben"),
                    ] {
                        ui.label(RichText::new(k).font(medium(13.5)).color(ACCENT));
                        ui.label(RichText::new(t).size(13.5).color(DIM));
                        ui.end_row();
                    }
                });
                ui.add_space(14.0);
                pill(ui, "Schliessen", vec2(ui.available_width(), 42.0), true).clicked() || enter
            }
        }
    }

    fn pdf_body(&mut self, ui: &mut Ui, a: &mut PdfAsk, enter: bool) -> bool {
        head(ui, &a.name, &format!("Seite {} von {}, {}", a.info.page, a.info.pages, a.info.sheet()));
        if let Some(t) = &a.texture {
            let s = t.resolution_vec2();
            let k = (ui.available_width() / s.x).min(300.0 / s.y);
            ui.vertical_centered(|ui| ui.add(egui::Image::new(t).fit_to_exact_size(s * k).corner_radius(8)));
        }
        if a.info.pages > 1 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Seite").color(FAINT));
                let mut n = a.info.page;
                let r = ui.add(egui::DragValue::new(&mut n).range(1..=a.info.pages));
                if (r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus())) && n != a.info.page {
                    self.inspect_pdf(a.name.clone(), a.data.clone(), n, a.password.clone());
                }
                for (t, to) in [("Zurück", a.info.page.saturating_sub(1)), ("Weiter", a.info.page + 1)] {
                    if ui.add_enabled((1..=a.info.pages).contains(&to), egui::Button::new(t)).clicked() {
                        self.inspect_pdf(a.name.clone(), a.data.clone(), to, a.password.clone());
                    }
                }
            });
        }
        ui.add_space(6.0);
        let found = a.info.scales.first();
        ui.label(RichText::new(found.map_or("Massstab des Plans".to_string(), |s| format!("Massstab, im Plan gefunden: 1:{s}"))).font(medium(14.5)).color(TEXT));
        ui.horizontal(|ui| {
            for s in ["20", "50", "100", "200"] {
                let on = a.scale == s;
                let (bg, c) = if on { (ACTIVE, ON_ACTIVE) } else { (CARD_HI, DIM) };
                if ui.add(egui::Button::new(RichText::new(format!("1:{s}")).color(c)).fill(bg)).clicked() {
                    a.scale = s.into();
                }
            }
            ui.label(RichText::new("oder 1:").color(FAINT));
            ui.add(egui::TextEdit::singleline(&mut a.scale).desired_width(60.0).margin(vec2(8.0, 6.0)));
        });
        ui.label(RichText::new("Stimmt er nicht, lässt sich der Plan danach an einer bekannten Strecke ausrichten.").size(13.0).color(FAINT));
        let (back, go) = buttons(ui, "Abbrechen", "Hinterlegen");
        if (go || enter)
            && let Some(s) = number(&a.scale)
        {
            let b = PdfAsk { name: a.name.clone(), data: a.data.clone(), info: a.info.clone(), password: a.password.clone(), preview: None, texture: None, scale: String::new() };
            self.convert_pdf(b, s);
            return true;
        }
        back
    }

    fn sheet_body(&mut self, ui: &mut Ui, s: &mut Sheet) -> bool {
        head(ui, if s.kind == SheetKind::Plan { "Plan einrichten" } else { "Schema einrichten" }, "");
        field(ui, "Name", &mut s.name);
        let label = |ui: &mut Ui, t: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(t).size(12.5).color(FAINT));
        };
        label(ui, "Papier");
        choice(ui, &mut s.paper, &Paper::ALL.map(|p| (p, p.name())));
        choice(ui, &mut s.landscape, &[(true, "Querformat"), (false, "Hochformat")]);
        if s.kind == SheetKind::Plan {
            label(ui, "Massstab");
            choice(ui, &mut s.scale, &[(20.0, "1:20"), (50.0, "1:50"), (100.0, "1:100"), (200.0, "1:200")]);
            label(ui, "Raumhöhe für die Kabellängen");
            ui.add(egui::DragValue::new(&mut s.room).speed(0.01).range(1.5..=12.0).fixed_decimals(2).suffix(" m"));
        }
        ui.add_space(4.0);
        ui.checkbox(&mut s.frame, "Rahmen und Plankopf");
        if s.kind == SheetKind::Plan {
            ui.checkbox(&mut s.legend, "Legende der verwendeten Symbole");
        }
        let mut done = false;
        if self.project.sheets.len() > 1 && ui.add(egui::Button::new(RichText::new("Blatt löschen …").color(WARN)).frame(false)).clicked() {
            self.dialog = Some(Dialog::DeleteSheet);
            done = true;
        }
        let (back, go) = buttons(ui, "Abbrechen", "Übernehmen");
        if go {
            let s = s.clone();
            self.edit("", |p, n| {
                let old = p.sheets[n].clone();
                let mut new = Sheet { items: old.items, underlay: old.underlay, hidden: old.hidden, ..s };
                if new.name.trim().is_empty() {
                    new.name = old.name;
                }
                // Das Papier wächst um die Zeichnung herum, die Zeichnung bleibt liegen
                if new.kind == SheetKind::Plan {
                    let (a, b) = (work_area(&Sheet { items: Vec::new(), underlay: None, ..p.sheets[n].clone() }).center(), work_area(&Sheet { items: Vec::new(), underlay: None, ..new.clone() }).center());
                    new.origin = new.origin + p2(a.x - b.x, a.y - b.y);
                }
                p.sheets[n] = new;
            });
            self.fitted = false;
        }
        done || back || go
    }
}
