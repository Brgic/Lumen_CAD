//! Strompfade fürs Schema mit einem Klick: Schutzorgan, Leitung, Verbraucher, Text und Nummer.
//! Absicherung und Querschnitt sind übliche Ausgangswerte und müssen für jede Anlage geprüft werden.

use crate::model::*;
use lumen_arch_core::geom::p2;

pub struct Template {
    pub name: &'static str,
    /// Schutzorgan und Beschriftung.
    pub guard: (&'static str, &'static str),
    /// Zweites Gerät, z. B. ein Schütz.
    pub second: Option<(&'static str, &'static str)>,
    pub cable: &'static str,
    pub cores: u32,
    pub load: (&'static str, &'static str),
    pub trade: Trade,
}

const fn t(name: &'static str, guard: (&'static str, &'static str), cable: &'static str, cores: u32, load: (&'static str, &'static str)) -> Template {
    Template { name, guard, second: None, cable, cores, load, trade: Trade::Power }
}

pub const TEMPLATES: [Template; 16] = [
    Template { trade: Trade::Light, ..t("Licht", ("s.fils", "C13 30mA"), "TT 3x1.5", 3, ("s.leuchte", "")) },
    t("Steckdosen", ("s.fils", "C13 30mA"), "TT 3x1.5", 3, ("s.steckdose", "T13")),
    t("Steckdosen T23", ("s.fils", "C16 30mA"), "TT 3x2.5", 3, ("s.steckdose", "T23")),
    t("Geschirrspüler", ("s.fils", "C13 30mA"), "TT 3x1.5", 3, ("s.app", "GS")),
    t("Kochfeld", ("s.fils3", "C16 30mA"), "TT 5x2.5", 5, ("s.app", "Kochfeld")),
    t("Backofen", ("s.fils3", "C16 30mA"), "TT 5x2.5", 5, ("s.app", "Backofen")),
    t("Waschen", ("s.fils3", "C16 30mA"), "TT 5x2.5", 5, ("s.steckdose", "T25")),
    Template { second: Some(("s.schuetz", "K1")), ..t("Wassererwärmer", ("s.ls3", "C13"), "TT 4x1.5", 4, ("s.heiz", "")) },
    Template { trade: Trade::Heating, second: Some(("s.schuetz", "K2")), ..t("Wärmepumpe", ("s.ls3n", "C16"), "TT 5x2.5", 5, ("s.wp", "")) },
    Template { trade: Trade::Heating, ..t("Heizungsregler", ("s.ls1n", "C10"), "TT 3x1.5", 3, ("s.app", "Regler")) },
    Template { trade: Trade::Heating, ..t("Umwälzpumpe", ("s.ls1n", "C10"), "TT 3x1.5", 3, ("s.pumpe", "")) },
    t("Storen", ("s.ls1n", "C10"), "TT 5x1.5", 5, ("s.motor1", "")),
    t("Ladestation", ("s.fils3", "C16 30mA"), "TT 5x4", 5, ("s.wallbox", "")),
    t("PV-Anlage", ("s.ls3n", "C20"), "TT 5x4", 5, ("s.wr", "")),
    t("Unterverteilung", ("s.nh", "40A"), "TT 5x10", 5, ("s.uv", "UV")),
    t("Reserve", ("s.ls1n", "C13"), "", 0, ("", "")),
];

/// Ausgangswerte für Kroatien: Charakteristik B, Steckdosen mit 2.5 mm² und 16 A.
pub const TEMPLATES_HR: [Template; 16] = [
    Template { trade: Trade::Light, ..t("Rasvjeta", ("s.fils", "B10 30mA"), "PGP 3x1.5", 3, ("s.leuchte", "")) },
    t("Utičnice", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.steckdose", "šuko")),
    t("Kuhinja, utičnice", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.steckdose", "šuko")),
    t("Perilica posuđa", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.app", "Per. posuđa")),
    t("Štednjak", ("s.fils3", "B16 30mA"), "PGP 5x2.5", 5, ("s.app", "Štednjak")),
    t("Pećnica", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.app", "Pećnica")),
    t("Perilica rublja", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.app", "Per. rublja")),
    t("Bojler", ("s.fils", "B16 30mA"), "PGP 3x2.5", 3, ("s.heiz", "")),
    Template { trade: Trade::Heating, ..t("Dizalica topline", ("s.fils3", "C16 30mA"), "PGP 5x2.5", 5, ("s.app", "DT")) },
    Template { trade: Trade::Heating, ..t("Regulacija grijanja", ("s.ls1n", "B10"), "PGP 3x1.5", 3, ("s.app", "Regulator")) },
    t("Klima uređaj", ("s.fils", "C16 30mA"), "PGP 3x2.5", 3, ("s.app", "Klima")),
    t("Rolete", ("s.ls1n", "B10"), "PGP 4x1.5", 4, ("s.motor1", "")),
    t("Punionica EV", ("s.fils3", "C16 30mA"), "PGP 5x4", 5, ("s.wallbox", "")),
    t("FN elektrana", ("s.ls3n", "C20"), "PGP 5x4", 5, ("s.wr", "")),
    t("Podrazdjelnik", ("s.nh", "35A"), "PP00-Y 5x10", 5, ("s.uv", "R1")),
    t("Rezerva", ("s.ls1n", "B16"), "", 0, ("", "")),
];

pub fn templates(n: Norm) -> &'static [Template] {
    if n == Norm::Croatian { &TEMPLATES_HR } else { &TEMPLATES }
}

/// Höhe der Sammelschiene über dem Blattrand und Abstand der Pfade.
const BUS: f64 = 215.0;
const STEP: f64 = 25.0;
const FIRST: f64 = 55.0;

fn sym(key: &str, x: f64, y: f64, label: &str, mark: &str) -> Data {
    Data::Symbol(Symbol::new(key, p2(x, y), label, mark))
}

fn line(x0: f64, y0: f64, x1: f64, y1: f64, cable: &str, cores: u32) -> Data {
    Data::Wire(Wire {
        pts: vec![p2(x0, y0), p2(x1, y1)],
        run: Run::Plain,
        cable: cable.into(),
        cores,
        circuit: String::new(),
        bulge: 0.0,
        show: !cable.is_empty(),
        text: None,
        from: None,
        to: None,
    })
}

fn bus(s: &Sheet) -> f64 {
    s.origin.y + BUS.min(s.paper_size().1 - 40.0)
}

/// Sammelschiene suchen oder anlegen und bis `x` verlängern.
fn rail(p: &mut Project, n: usize, x: f64) {
    let y = bus(&p.sheets[n]);
    let from = p.sheets[n].origin.x + 25.0;
    for i in &mut p.sheets[n].items {
        if let Data::Wire(w) = &mut i.data
            && w.pts.len() == 2
            && w.pts.iter().all(|q| (q.y - y).abs() < 0.01)
        {
            w.pts[1].x = w.pts[1].x.max(x);
            return;
        }
    }
    p.add(n, Trade::Power, line(from, y, x, y, "", 0));
    let text = Data::Text { at: p2(from, y + 2.0), rot: 0.0, height: 2.2, align: Align::Left, text: "3×400/230 V, 50 Hz\u{2003}L1 L2 L3 N PE".into() };
    p.add(n, Trade::Note, text);
}

/// Einspeisung mit Hausanschluss, Zähler, Hauptschalter und Überspannungsschutz.
pub fn add_feed(p: &mut Project, n: usize) {
    let (o, y) = (p.sheets[n].origin, bus(&p.sheets[n]));
    let top = o.y + p.sheets[n].paper_size().1 - 12.0;
    let x = o.x + 105.0;
    let hr = p.norm == Norm::Croatian;
    // von unten nach oben, solange der Platz reicht
    let all = [("s.haupt", if hr { "40A" } else { "63A" }, "Q1"), ("s.zaehler", "", "P1"), ("s.hak", if hr { "GKO" } else { "HAK 63A" }, "")];
    let mut at = y + 10.0;
    for (k, l, m) in all {
        if at + 10.0 > top {
            break;
        }
        p.add(n, Trade::Power, sym(k, x, at, l, m));
        at += 20.0;
    }
    rail(p, n, x + 10.0);
    p.add(n, Trade::Power, sym("s.spd", o.x + 30.0, y - 10.0, if hr { "Tip 2" } else { "Typ 2" }, "F0"));
    p.add(n, Trade::Power, sym("s.punkt", o.x + 30.0, y, "", ""));
    p.add(n, Trade::Power, sym("s.punkt", x, y, "", ""));
}

/// Fügt rechts den nächsten Strompfad an; ist das Blatt voll, entsteht ein neues. Liefert das Blatt.
pub fn add_path(p: &mut Project, n: usize, t: &Template) -> usize {
    let mut n = n;
    let y = bus(&p.sheets[n]);
    let right = p.sheets[n].origin.x + p.sheets[n].paper_size().0 - 20.0;
    let last = p.sheets[n]
        .items
        .iter()
        .filter_map(Item::symbol)
        .filter(|s| s.key == "s.pfad" && (s.at.y - (y - 95.0)).abs() < 10.0)
        .map(|s| s.at.x)
        .fold(f64::MIN, f64::max);
    let mut x = if last == f64::MIN { p.sheets[n].origin.x + FIRST } else { last + STEP };
    if x > right {
        // Vielleicht gibt es das Folgeblatt schon
        if let Some(next) = p.sheets.get(n + 1)
            && next.kind == SheetKind::Schema
        {
            return add_path(p, n + 1, t);
        }
        let count = p.sheets.iter().filter(|s| s.kind == SheetKind::Schema).count();
        let new = Sheet { items: Vec::new(), underlay: None, name: format!("Schema {}", count + 1), ..p.sheets[n].clone() };
        n += 1;
        p.sheets.insert(n, new);
        x = p.sheets[n].origin.x + FIRST;
    }
    rail(p, n, x + 10.0);
    let number = 1 + p.sheets.iter().flat_map(|s| &s.items).filter_map(Item::symbol).filter(|s| s.key == "s.pfad").count();
    p.add(n, t.trade, sym("s.punkt", x, y, "", ""));
    p.add(n, t.trade, sym(t.guard.0, x, y - 10.0, t.guard.1, &format!("F{number}")));
    let mut from = y - 20.0;
    if let Some((k, l)) = t.second {
        p.add(n, t.trade, sym(k, x, from - 10.0, "", l));
        from -= 20.0;
    }
    if !t.load.0.is_empty() {
        p.add(n, t.trade, line(x, from, x, y - 60.0, t.cable, t.cores));
        p.add(n, t.trade, sym(t.load.0, x, y - 70.0, t.load.1, ""));
    }
    let text = Data::Text { at: p2(x, y - 86.0), rot: 0.0, height: 2.0, align: Align::Center, text: t.name.into() };
    p.add(n, Trade::Note, text);
    p.add(n, Trade::Note, sym("s.pfad", x, y - 95.0, "", ""));
    n
}
