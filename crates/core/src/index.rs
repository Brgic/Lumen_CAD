//! Bezeichnungen der Apparate: weiterzählen, durchnummerieren, auflisten.
//!
//! Den Namen schreibt der Benutzer. Endet er mit einer Zahl, zählt das Programm von dort weiter
//! und lässt aus, was im Projekt schon vergeben ist.

use crate::model::*;
use crate::symbols;
use lumen_arch_core::geom::P2;
use std::collections::HashSet;

/// „L01“ → („L“, 1, 2 Stellen). Ohne Zahl am Schluss: None.
fn split(name: &str) -> Option<(&str, u64, usize)> {
    let name = name.trim_end();
    let digits = name.bytes().rev().take_while(u8::is_ascii_digit).count();
    let (head, n) = name.split_at(name.len() - digits);
    (digits > 0 && digits < 16).then(|| n.parse().ok().map(|n| (head, n, digits)))?
}

/// Der Name selbst oder der nächste freie danach. Namen ohne Zahl bleiben, wie sie sind.
pub fn free(name: &str, used: &HashSet<String>) -> String {
    let Some((head, n, width)) = split(name) else { return name.to_string() };
    (n..).map(|n| format!("{head}{n:0width$}")).find(|t| !used.contains(t)).unwrap_or_default()
}

/// Vergebene Bezeichnungen auf allen Blättern dieser Art, ohne die Objekte in `skip`.
pub fn used(p: &Project, kind: SheetKind, skip: &HashSet<u64>) -> HashSet<String> {
    let sheets = p.sheets.iter().filter(|s| s.kind == kind);
    sheets.flat_map(|s| &s.items).filter(|i| !skip.contains(&i.id)).filter_map(Item::symbol).map(|y| y.tag(kind).trim().to_string()).filter(|t| !t.is_empty()).collect()
}

/// Leserichtung: Reihe für Reihe von oben nach unten, darin von links nach rechts.
/// `deg` ist die Drehung des Rasters, `tol` wie weit Punkte einer Reihe abweichen dürfen.
pub fn order(pts: &[P2], deg: f64, tol: f64) -> Vec<usize> {
    let mut d = norm(deg) % 90.0;
    if d > 45.0 {
        d -= 90.0;
    }
    let q: Vec<P2> = pts.iter().map(|p| turn(*p, -d)).collect();
    let mut l: Vec<usize> = (0..q.len()).collect();
    l.sort_by(|a, b| q[*b].y.total_cmp(&q[*a].y));
    let mut out = Vec::with_capacity(l.len());
    while !l.is_empty() {
        let top = q[l[0]].y;
        let n = l.iter().take_while(|i| top - q[**i].y <= tol).count();
        let mut row: Vec<usize> = l.drain(..n).collect();
        row.sort_by(|a, b| q[*a].x.total_cmp(&q[*b].x));
        out.extend(row);
    }
    out
}

/// Nummeriert Symbole eines Blatts in Leserichtung ab `start`. Ohne Zahl am Schluss beginnt es bei 1.
pub fn number(p: &mut Project, sheet: usize, ids: &HashSet<u64>, start: &str) {
    let (kind, scale) = (p.sheets[sheet].kind, p.sheets[sheet].scale);
    let mut used = used(p, kind, ids);
    let start = if split(start).is_some() { start.trim().to_string() } else { format!("{}1", start.trim_start()) };
    let mut l: Vec<&mut Symbol> = p.sheets[sheet].items.iter_mut().filter(|i| ids.contains(&i.id)).filter_map(|i| if let Data::Symbol(y) = &mut i.data { Some(y) } else { None }).collect();
    let pts: Vec<P2> = l.iter().map(|y| y.at).collect();
    for n in order(&pts, 0.0, 4.0 * scale) {
        let t = free(&start, &used);
        used.insert(t.clone());
        *l[n].tag_mut(kind) = t;
    }
}

pub struct Entry {
    pub id: u64,
    pub sheet: String,
    pub name: String,
    pub what: String,
    pub kind: String,
    pub group: String,
    pub circuit: String,
    pub height: Option<f64>,
    /// Bezeichnung ist im Projekt mehrfach vergeben.
    pub twice: bool,
}

/// Sortierschlüssel, damit L2 vor L10 steht.
pub fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for c in s.to_lowercase().chars() {
        let d = c.is_ascii_digit();
        match out.last_mut() {
            Some((n, _)) if d && digits => *n = n.saturating_mul(10).saturating_add(c as u64 - 48),
            Some((_, t)) if !d && !digits => t.push(c),
            _ if d => out.push((c as u64 - 48, String::new())),
            _ => out.push((u64::MAX, c.to_string())),
        }
        digits = d;
    }
    out
}

/// Alle bezeichneten Apparate, sortiert nach Bezeichnung.
pub fn list(p: &Project, only: Option<usize>) -> Vec<Entry> {
    let mut count = std::collections::HashMap::new();
    let named = |s: &Sheet, i: &Item| i.symbol().map(|y| y.tag(s.kind).trim().to_string()).filter(|t| !t.is_empty());
    for s in &p.sheets {
        for t in s.items.iter().filter_map(|i| named(s, i)) {
            *count.entry((s.kind == SheetKind::Plan, t)).or_insert(0) += 1;
        }
    }
    let mut out = Vec::new();
    for (_, s) in p.sheets.iter().enumerate().filter(|(n, _)| only.is_none_or(|o| o == *n)) {
        for i in &s.items {
            let (Some(name), Some(y)) = (named(s, i), i.symbol()) else { continue };
            let plan = s.kind == SheetKind::Plan;
            out.push(Entry {
                id: i.id,
                sheet: s.name.clone(),
                what: symbols::get(&y.key).map_or("?", |d| d.title(p.norm)).into(),
                kind: y.label.clone(),
                group: if plan { y.mark.clone() } else { String::new() },
                circuit: y.circuit.clone(),
                height: y.height.filter(|_| plan),
                twice: count[&(plan, name.clone())] > 1,
                name,
            });
        }
    }
    out.sort_by_cached_key(|e| natural(&e.name));
    out
}

/// Apparateliste als CSV für Excel.
pub fn csv(rows: &[Entry], norm: Norm) -> String {
    let mut o = format!("\u{feff}{}\r\n", norm.word("Bezeichnung;Apparat;Typ;Schaltgruppe;Stromkreis;Höhe m;Blatt"));
    for r in rows {
        let h = r.height.map_or(String::new(), |h| format!("{h:.2}"));
        o += &[&r.name, &r.what, &r.kind, &r.group, &r.circuit, &h, &r.sheet].map(|s| crate::material::cell(s)).join(";");
        o += "\r\n";
    }
    o
}
