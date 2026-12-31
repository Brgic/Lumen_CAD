//! Beispielprojekt: kleine Wohnung mit Licht, Steckdosen, Leitungen und dem Schema dazu.

use crate::import;
use crate::model::*;
use crate::paths;
use crate::store::Blobs;
use crate::symbols;
use lumen_arch_core::geom::{P2, p2};

struct Flat {
    p: Project,
    /// Lage der Hausecke unten links auf dem Blatt.
    o: P2,
}

impl Flat {
    /// Drehung: 0 = Wand unten, 90 = Wand rechts, 180 = Wand oben, 270 = Wand links.
    fn put(&mut self, key: &str, x: f64, y: f64, rot: f64) -> u64 {
        let d = symbols::get(key).unwrap_or_else(|| panic!("Symbol {key}"));
        let back = if d.wall { -d.bbox.y0 * self.p.sheets[0].scale } else { 0.0 };
        let at = self.o + p2(x, y) + turn(p2(0.0, back), rot);
        let s = Symbol { rot, height: d.height, ..Symbol::new(key, at, d.label, "") };
        self.p.add(0, d.trade, Data::Symbol(s))
    }
    fn edit(&mut self, id: u64, f: impl FnOnce(&mut Symbol)) {
        if let Some(Item { data: Data::Symbol(s), .. }) = self.p.sheets[0].item_mut(id) {
            f(s);
        }
    }
    fn wire(&mut self, a: u64, b: u64, run: Run, cable: &str, cores: u32, bulge: f64) {
        let at = |i| self.p.sheets[0].item(i).and_then(Item::symbol).map(|s| s.at).unwrap_or_default();
        let trade = self.p.sheets[0].item(b).map_or(Trade::Light, |i| i.trade);
        let w = Wire { pts: vec![at(a), at(b)], run, cable: cable.into(), cores, circuit: String::new(), bulge, show: false, text: None, from: Some(a), to: Some(b) };
        self.p.add(0, trade, Data::Wire(w));
    }
}

/// Beispiel für das gewählte Land.
pub fn project_for(n: Norm) -> (Project, Blobs) {
    let (mut p, b) = project();
    if p.set_norm(n) > 0 {
        p.meta = Meta { title: "Primjer stana".into(), address: "Ulica 1, 21300 Makarska".into(), client: "Obitelj Primjer".into(), planner: "Primjer elektro".into(), ..p.meta };
        p.sheets[0].name = "Tlocrt elektroinstalacija".into();
        for i in &mut p.sheets[0].items {
            if let Data::Wire(w) = &mut i.data {
                w.cable = w.cable.replace("TT ", "PGP ");
            }
        }
        p.sheets.truncate(1);
        p.sheets.push(Sheet::new("Jednopolna shema GR", SheetKind::Schema));
        paths::add_feed(&mut p, 1);
        for t in [0, 0, 1, 2, 4, 5, 3, 6, 7, 10, 11, 15] {
            paths::add_path(&mut p, 1, &paths::TEMPLATES_HR[t]);
        }
    }
    (p, b)
}

pub fn project() -> (Project, Blobs) {
    let mut p = Project {
        meta: Meta {
            title: "Beispielwohnung".into(),
            address: "Musterstrasse 1, 8000 Zürich".into(),
            client: "Familie Muster".into(),
            planner: "Muster Elektro AG".into(),
            drawn: "LC".into(),
            number: "E-01".into(),
            date: "30.12.2026".into(),
        },
        ..Project::default()
    };
    p.sheets[0].name = "Wohnung Elektro".into();
    let plan = import::file("Grundriss.dxf", lumen_arch_core::DEMO.to_vec()).expect("Beispielplan");
    let blobs = import::place(&mut p.sheets[0], plan);
    let o = p.sheets[0].underlay.as_ref().map(|u| u.to_world(p2(0.0, 0.0))).unwrap_or_default();
    let mut f = Flat { p, o };

    let uv = f.put("uv", 9700.0, 3300.0, 90.0);
    // Zimmer: Wechselschaltung
    let l1 = f.put("lampe", 2650.0, 3300.0, 0.0);
    let s1 = f.put("k3", 5000.0, 3800.0, 90.0);
    let s2 = f.put("sch3", 300.0, 5900.0, 270.0);
    // Küche und Wohnen
    let l2 = f.put("lampe", 7700.0, 1400.0, 0.0);
    let s3 = f.put("k0", 9700.0, 2500.0, 90.0);
    let l3 = f.put("fl1", 5900.0, 1350.0, 90.0);
    let s4 = f.put("sch0", 5120.0, 3750.0, 270.0);
    // Bad
    let l4 = f.put("lampe", 7000.0, 5300.0, 0.0);
    let s5 = f.put("sch0", 7200.0, 4000.0, 180.0);
    let sp = f.put("spiegel", 8900.0, 6700.0, 180.0);
    for (i, m) in [(l1, "a"), (s1, "a"), (s2, "a"), (l2, "b"), (s3, "b"), (l3, "c"), (s4, "c"), (l4, "d"), (s5, "d")] {
        f.edit(i, |s| s.mark = m.into());
    }
    let (three, five) = ("TT 3x1.5", "TT 5x1.5");
    f.wire(uv, l2, Run::Ceiling, three, 3, 0.0);
    f.wire(l2, s3, Run::Ceiling, three, 3, 0.2);
    f.wire(l2, l3, Run::Ceiling, three, 3, 0.0);
    f.wire(l3, s4, Run::Ceiling, three, 2, 0.15);
    f.wire(l2, l1, Run::Ceiling, three, 3, -0.15);
    f.wire(l1, s1, Run::Ceiling, five, 5, 0.15);
    f.wire(l1, s2, Run::Ceiling, five, 4, -0.15);
    f.wire(l2, l4, Run::Ceiling, three, 3, 0.1);
    f.wire(l4, s5, Run::Ceiling, three, 2, 0.2);
    f.wire(l4, sp, Run::Ceiling, three, 3, 0.1);

    // Steckdosen, im Boden erschlossen
    let d1 = f.put("t13", 1100.0, 300.0, 0.0);
    let d2 = f.put("t13", 4000.0, 300.0, 0.0);
    let d3 = f.put("t13", 300.0, 2700.0, 270.0);
    let d4 = f.put("t13", 9000.0, 300.0, 0.0);
    let d5 = f.put("t13", 9700.0, 5800.0, 90.0);
    let herd = f.put("herd", 5120.0, 700.0, 270.0);
    for (i, n, c) in [(d1, 3, "2"), (d2, 1, "2"), (d3, 3, "2"), (d4, 3, "3"), (d5, 1, "3"), (herd, 0, "4")] {
        f.edit(i, |s| {
            s.count = n;
            s.circuit = c.into();
        });
    }
    f.wire(uv, d4, Run::Floor, three, 3, -0.12);
    f.wire(uv, d5, Run::Floor, three, 3, -0.1);
    f.wire(d4, d2, Run::Floor, three, 3, 0.1);
    f.wire(d2, d1, Run::Floor, three, 3, 0.12);
    f.wire(d1, d3, Run::Floor, three, 3, -0.2);
    f.wire(uv, herd, Run::Floor, "TT 5x2.5", 5, -0.1);

    // Telematik, TV, Heizung, Sicherheit
    let nv = f.put("oto", 9700.0, 2900.0, 90.0);
    let n1 = f.put("rj45-2", 3400.0, 300.0, 0.0);
    f.put("tv", 2700.0, 300.0, 0.0);
    f.wire(nv, n1, Run::Floor, "Cat 7", 0, 0.16);
    f.put("rauch", 2650.0, 5300.0, 0.0);
    f.put("wlan", 7000.0, 3300.0, 0.0);
    f.put("thermostat", 5000.0, 4500.0, 90.0);

    // Bezeichnungen: Leuchten und Steckdosen durchnummeriert
    crate::index::number(&mut f.p, 0, &[l1, l2, l3, l4, sp].into(), "L1");
    crate::index::number(&mut f.p, 0, &[d1, d2, d3, d4, d5].into(), "S1");

    f.p.sheets.push(Sheet::new("Schema UV Wohnung", SheetKind::Schema));
    paths::add_feed(&mut f.p, 1);
    for n in [0, 1, 1, 4, 5, 3, 6, 8, 10, 11, 12, 15] {
        paths::add_path(&mut f.p, 1, &paths::TEMPLATES[n]);
    }
    (f.p, blobs)
}
