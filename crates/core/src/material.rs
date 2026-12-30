//! Legende und Materialliste aus dem Gezeichneten.

use crate::draw::wire_path;
use crate::model::*;
use crate::symbols::{self, Def};
use lumen_arch_core::geom::length;
use std::collections::BTreeMap;

pub struct Legend {
    pub symbols: Vec<(&'static Def, String, Trade)>,
    pub runs: Vec<(Run, Trade)>,
}

/// Verwendete Symbole und Leitungsarten, in der Reihenfolge der Bibliothek.
pub fn legend(s: &Sheet) -> Legend {
    let lib = symbols::all();
    let mut seen = BTreeMap::new();
    let mut runs = Vec::new();
    for i in s.items.iter().filter(|i| !s.hidden.contains(&i.trade)) {
        match &i.data {
            Data::Symbol(y) => {
                if let Some(n) = lib.iter().position(|d| d.key == y.key) {
                    let label = if y.key == "app" { y.label.clone() } else { String::new() };
                    seen.insert((n, label, i.trade), ());
                }
            }
            Data::Wire(w) if !runs.contains(&(w.run, i.trade)) => runs.push((w.run, i.trade)),
            _ => {}
        }
    }
    runs.sort();
    Legend { symbols: seen.into_keys().map(|(n, l, t)| (&lib[n], l, t)).collect(), runs }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub sheet: String,
    pub group: String,
    pub name: String,
    pub kind: String,
    pub amount: f64,
    pub unit: &'static str,
}

/// Länge einer Leitung in Metern: gezeichnete Strecke und die senkrechten Stücke zu den Apparaten.
pub fn wire_length(s: &Sheet, w: &Wire) -> f64 {
    let mut m = length(&wire_path(w), false) / 1000.0;
    if w.run.duct() {
        return m;
    }
    let level = w.run.height(s.room);
    for id in [w.from, w.to].into_iter().flatten() {
        if let Some(y) = s.item(id).and_then(Item::symbol) {
            // ohne Angabe liegt der Apparat auf Höhe der Leitung, z. B. eine Deckenlampe
            let h = y.height.or_else(|| symbols::get(&y.key).and_then(|d| d.height));
            m += h.map_or(0.0, |h| (level - h).abs());
        }
    }
    m
}

/// Material aller Planblätter; `reserve` ist der Zuschlag auf Kabel in Prozent.
pub fn list(p: &Project, only: Option<usize>, reserve: f64) -> Vec<Row> {
    let mut rows = Vec::new();
    let lib = symbols::all();
    let word = |t| p.norm.word(t);
    for (n, s) in p.sheets.iter().enumerate().filter(|(n, _)| only.is_none_or(|o| o == *n)) {
        let mut sym: BTreeMap<(usize, String), f64> = BTreeMap::new();
        let mut wires: BTreeMap<(bool, String, Trade), f64> = BTreeMap::new();
        for i in &s.items {
            match &i.data {
                Data::Symbol(y) if !matches!(y.key.as_str(), "s.pfad" | "s.punkt" | "auf" | "ab" | "durch" | "h.gore" | "h.dolje") => {
                    if let Some(k) = lib.iter().position(|d| d.key == y.key) {
                        // „3“ an einer Steckdose heisst: eine Dreifachsteckdose
                        let label = if y.count > 1 && p.norm == Norm::Croatian { format!("{} ×{}", y.label, y.count).trim().to_string() } else if y.count > 1 { format!("{} {}-fach", y.label, y.count).trim().to_string() } else { y.label.clone() };
                        *sym.entry((k, label)).or_default() += 1.0;
                    }
                }
                Data::Wire(w) if s.kind == SheetKind::Plan => {
                    let name = if w.run.duct() {
                        word(w.run.name()).to_string()
                    } else if w.cable.is_empty() {
                        word("Leitung ohne Kabelangabe").to_string()
                    } else {
                        w.cable.clone()
                    };
                    *wires.entry((w.run.duct(), name, i.trade)).or_default() += wire_length(s, w);
                }
                _ => {}
            }
        }
        for ((k, kind), amount) in sym {
            let d = &lib[k];
            rows.push(Row { sheet: p.sheets[n].name.clone(), group: d.group_in(p.norm).into(), name: d.title(p.norm).into(), kind, amount, unit: word("Stk") });
        }
        for ((_, name, trade), m) in wires {
            let amount = (m * (1.0 + reserve / 100.0) * 10.0).ceil() / 10.0;
            rows.push(Row { sheet: p.sheets[n].name.clone(), group: word("Kabel und Kanäle").into(), name, kind: word(trade.name()).into(), amount, unit: "m" });
        }
    }
    rows
}

/// Zelle einer CSV-Datei. Was Excel als Formel läse, wird entschärft.
pub fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
    if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// CSV für Excel in der Schweiz: Strichpunkt, Dezimalpunkt, UTF-8 mit Kennung.
pub fn csv(rows: &[Row], norm: Norm) -> String {
    let mut o = format!("\u{feff}{}\r\n", norm.word("Blatt;Gruppe;Bezeichnung;Typ;Menge;Einheit"));
    let q = cell;
    for r in rows {
        let n = if r.unit == "m" { format!("{:.1}", r.amount) } else { format!("{:.0}", r.amount) };
        o += &format!("{};{};{};{};{n};{}\r\n", q(&r.sheet), q(&r.group), q(&r.name), q(&r.kind), r.unit);
    }
    o
}
