use lumen_cad_core::arch::cadfile::CadFile;
use lumen_cad_core::arch::geom::p2;
use lumen_cad_core::draw::{self, Look, draw_sheet, room_area, wall_parts};
use lumen_cad_core::model::*;
use lumen_cad_core::*;
use std::sync::Arc;

fn plan() -> Project {
    Project::default()
}

fn put(p: &mut Project, key: &str, x: f64, y: f64) -> u64 {
    let d = symbols::get(key).unwrap();
    p.add(0, d.trade, Data::Symbol(Symbol { height: d.height, ..Symbol::new(key, p2(x, y), d.label, "") }))
}

fn wire(p: &mut Project, a: u64, b: u64, run: Run) -> Wire {
    let at = |i| p.sheets[0].item(i).unwrap().symbol().unwrap().at;
    Wire { pts: vec![at(a), at(b)], run, cable: "TT 3x1.5".into(), cores: 3, circuit: String::new(), bulge: 0.0, show: false, text: None, from: Some(a), to: Some(b) }
}

#[test]
fn symbole_sind_eindeutig_und_haben_eine_form() {
    let mut keys = std::collections::HashSet::new();
    for d in symbols::all() {
        assert!(keys.insert(d.key), "{} doppelt", d.key);
        assert!(!d.shapes.is_empty() && !d.bbox.is_empty() && d.bbox.size() < 40.0, "{}", d.key);
        assert!(d.r >= 0.0 && d.r < 5.0, "{}: {}", d.key, d.r);
    }
    assert!(keys.len() > 150);
    for t in paths::TEMPLATES.iter().chain(&paths::TEMPLATES_HR) {
        for k in [Some(t.guard.0), t.second.map(|s| s.0), Some(t.load.0)].into_iter().flatten().filter(|k| !k.is_empty()) {
            assert!(symbols::get(k).is_some(), "{k} aus {}", t.name);
        }
    }
}

#[test]
fn leitungslaenge_zaehlt_die_hoehen() {
    let mut p = plan();
    let (a, b) = (put(&mut p, "sch0", 0.0, 0.0), put(&mut p, "t13", 3000.0, 4000.0));
    let w = wire(&mut p, a, b, Run::Ceiling);
    // 5 m waagrecht, 2.4−1.1 hinunter zum Schalter, 2.4−0.3 zur Steckdose
    assert!((material::wire_length(&p.sheets[0], &w) - (5.0 + 1.3 + 2.1)).abs() < 1e-9);
    let w = Wire { run: Run::Floor, ..w };
    assert!((material::wire_length(&p.sheets[0], &w) - (5.0 + 1.1 + 0.3)).abs() < 1e-9);
    let w = Wire { run: Run::Tray, ..w };
    assert!((material::wire_length(&p.sheets[0], &w) - 5.0).abs() < 1e-9);
}

#[test]
fn leitung_folgt_dem_symbol_und_loest_sich_beim_loeschen() {
    let mut p = plan();
    let (a, b) = (put(&mut p, "lampe", 0.0, 0.0), put(&mut p, "sch0", 1000.0, 0.0));
    let w = wire(&mut p, a, b, Run::Ceiling);
    let id = p.add(0, Trade::Light, Data::Wire(w));
    if let Data::Symbol(s) = &mut p.sheets[0].item_mut(b).unwrap().data {
        s.at = p2(2000.0, 500.0);
    }
    p.sheets[0].relink();
    let Data::Wire(w) = &p.sheets[0].item(id).unwrap().data else { panic!() };
    assert_eq!(w.pts[1], p2(2000.0, 500.0));
    p.sheets[0].items.retain(|i| i.id != b);
    p.sheets[0].relink();
    let Data::Wire(w) = &p.sheets[0].item(id).unwrap().data else { panic!() };
    assert_eq!((w.from, w.to, w.pts[1]), (Some(a), None, p2(2000.0, 500.0)));
}

#[test]
fn raum_innenmass() {
    let r = [p2(0.0, 0.0), p2(4350.0, 0.0), p2(4350.0, 3650.0), p2(0.0, 3650.0)];
    assert!((room_area(&r, 150.0) - 4.2 * 3.5).abs() < 1e-9);
    assert_eq!(wall_parts(&r, 150.0, true).len(), 4);
    assert_eq!(wall_parts(&r, 150.0, false).len(), 3);
}

#[test]
fn materialliste_zaehlt_mehrfachdosen_getrennt() {
    let mut p = plan();
    for n in [1, 3, 3] {
        let id = put(&mut p, "t13", 0.0, 0.0);
        if let Data::Symbol(s) = &mut p.sheets[0].item_mut(id).unwrap().data {
            s.count = n;
        }
    }
    let l = material::list(&p, None, 10.0);
    let got: Vec<_> = l.iter().map(|r| (r.kind.as_str(), r.amount)).collect();
    assert_eq!(got, [("13", 1.0), ("13 3-fach", 2.0)]);
    let bad = [material::Row { sheet: "=1+1".into(), group: "a;b".into(), name: "x".into(), kind: String::new(), amount: 1.0, unit: "Stk" }];
    let csv = material::csv(&bad, Norm::Swiss);
    assert!(csv.contains("'=1+1;\"a;b\";x;;1;Stk"), "{csv}");
}

#[test]
fn pfade_nummerieren_sich_selbst_und_fuellen_neue_blaetter() {
    let mut p = plan();
    p.sheets[0] = Sheet::new("Schema", SheetKind::Schema);
    paths::add_feed(&mut p, 0);
    let mut at = 0;
    for _ in 0..20 {
        at = paths::add_path(&mut p, at, &paths::TEMPLATES[0]);
    }
    assert_eq!((p.sheets.len(), at), (2, 1));
    let mut n: Vec<usize> = p.path_numbers().into_values().collect();
    n.sort();
    assert_eq!(n, (1..=20).collect::<Vec<_>>());
    // Ersten Pfad löschen: die übrigen rücken nach
    let first = p.path_numbers().into_iter().find(|x| x.1 == 1).unwrap().0;
    p.sheets[0].items.retain(|i| i.id != first);
    assert_eq!(p.path_numbers().len(), 19);
    assert!(p.path_numbers().values().any(|v| *v == 1));
}

#[test]
fn projekt_speichern_und_lesen() {
    let (p, b) = demo::project();
    let d = store::save(&p, &b).unwrap();
    let (q, c) = store::load(&d).unwrap();
    assert!(p == q);
    assert_eq!(b, c);
    assert!(store::load(b"kein zip").is_err());
    let mut neu = p.clone();
    neu.version = VERSION + 1;
    assert!(store::load(&store::save(&neu, &b).unwrap()).unwrap_err().contains("neueren Version"));
}

#[test]
fn pdf_hat_papiermass_und_massstab() {
    lumen_arch_gpu::font::install();
    let (mut p, b) = demo::project();
    let d = Arc::new(pdf::export(&p, &b, &[0, 1], false).unwrap());
    let i = import::pdf_info(&d, 1, "").unwrap();
    assert_eq!((i.pages, i.sheet().as_str(), i.scales.first()), (2, "A3 quer", Some(&50)));
    // Wieder einlesen: eine Wand von 10 m muss 10 m bleiben
    p.sheets[0].items.clear();
    p.sheets[0].underlay = None;
    p.sheets[0].frame = false;
    p.add(0, Trade::Note, Data::Line { pts: vec![p2(1000.0, 1000.0), p2(11000.0, 1000.0)], closed: false, fill: false, dash: false });
    let d = Arc::new(pdf::export(&p, &b, &[0], false).unwrap());
    let i = import::pdf_info(&d, 1, "").unwrap();
    let r = import::pdf_page("x", &d, &i, 50.0, "").unwrap();
    assert!((r.fit.w() - 10_000.0).abs() < 1.0, "{}", r.fit.w());
}

#[test]
fn dxf_laesst_sich_wieder_lesen() {
    lumen_arch_gpu::font::install();
    let (p, b) = demo::project();
    for n in 0..2 {
        let f = CadFile::read(dxf::export(&p, &b, n).unwrap()).unwrap();
        assert_eq!(f.warnings, 0);
        let s = f.scene(None);
        assert_eq!(s.mm_per_unit, 1.0);
        let page = p.sheets[n].page();
        assert!((s.extents.w() - (page.w() - 16.0 * p.sheets[n].scale)).abs() < 1.0, "{:?}", s.extents);
        assert!(s.layers.iter().any(|l| l.name == "E-Kraft"));
    }
}

#[test]
fn kalibrieren_haelt_den_fixpunkt() {
    let (p, _) = demo::project();
    let mut u = p.sheets[0].underlay.clone().unwrap();
    let fix = p2(1234.0, 567.0);
    let before = u.to_scene(fix);
    u.rescale(fix, 1.7);
    let after = u.to_scene(fix);
    assert!(before.dist(after) < 1e-6);
}

#[test]
fn unbekanntes_symbol_bleibt_sichtbar() {
    let mut p = plan();
    p.add(0, Trade::Light, Data::Symbol(Symbol::new("gibt.es.nicht", p2(0.0, 0.0), "", "")));
    assert!(!draw_sheet(&p, 0, Look::default()).prims.is_empty());
    let _ = draw::draw_frame(&p, 0, Look::default());
}

#[test]
fn kroatisch_und_zurueck() {
    lumen_arch_gpu::font::install();
    for (a, b) in croatia::PAIRS {
        let (a, b) = (symbols::get(a).expect(a), symbols::get(b).expect(b));
        assert!(!a.hr && b.hr, "{} {}", a.key, b.key);
    }
    for d in symbols::library(Norm::Croatian, false).chain(symbols::library(Norm::Croatian, true)) {
        assert!(croatia::name(d.key).is_some());
    }
    assert!(symbols::all().iter().filter(|d| d.hr).all(|d| croatia::name(d.key).is_some()));
    assert!(symbols::library(Norm::Swiss, false).all(|d| !d.hr));
    // Jedes Schweizer Symbol wird getauscht, aufgeteilt oder hat einen kroatischen Namen
    for d in symbols::library(Norm::Swiss, false).chain(symbols::library(Norm::Swiss, true)) {
        let known = croatia::name(d.key).is_some() || croatia::PAIRS.iter().any(|p| p.0 == d.key) || croatia::SPLIT.iter().any(|p| p.0 == d.key);
        assert!(known, "{} ohne kroatische Entsprechung", d.key);
    }
    let (p, blobs) = demo::project();
    let mut q = p.clone();
    assert!(q.set_norm(Norm::Croatian) > 12);
    assert!(q.black() && q.set_norm(Norm::Croatian) == 0);
    let texts: Vec<String> = draw::draw_frame(&q, 0, Look::default()).iter().map(|x| x.text().to_string()).collect();
    for t in ["Legenda", "Investitor", "šuko utičnica p/ž", "izmjenični prekidač", "Mjerilo"] {
        assert!(texts.iter().any(|x| x == t), "{t} fehlt: {texts:?}");
    }
    assert!(material::list(&q, None, 0.0).iter().any(|r| r.name == "razdjelnik" && r.unit == "kom"));
    // Leitungen hängen weiter an den Symbolen
    for i in &q.sheets[0].items {
        if let Data::Wire(w) = &i.data {
            let at = |id: Option<u64>| q.sheets[0].item(id.unwrap()).unwrap().symbol().unwrap().at;
            assert_eq!((w.pts[0], w.pts[w.pts.len() - 1]), (at(w.from), at(w.to)));
        }
    }
    let f = CadFile::read(dxf::export(&q, &blobs, 0).unwrap()).unwrap();
    assert!(f.scene(None).layers.iter().any(|l| l.name == "E-rasvjeta"));
    // Alte Projektdateien ohne Norm bleiben schweizerisch
    let old: Project = serde_json::from_str(r#"{"version":1,"meta":{"title":"a","address":"","client":"","planner":"","drawn":"","number":"","date":""},"sheets":[],"next":1}"#).unwrap();
    assert_eq!(old.norm, Norm::Swiss);
    q.set_norm(Norm::Swiss);
    assert!(q.sheets[0].items.iter().filter_map(Item::symbol).all(|s| !symbols::get(&s.key).unwrap().hr));
}

#[test]
fn bezeichnungen_zaehlen_weiter() {
    let used = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<std::collections::HashSet<_>>();
    assert_eq!(index::free("L1", &used(&["L1", "L2", "L4"])), "L3");
    assert_eq!(index::free("L09", &used(&["L09"])), "L10");
    assert_eq!(index::free("1.OG-S9", &used(&["1.OG-S9"])), "1.OG-S10");
    assert_eq!(index::free("Küche", &used(&["Küche"])), "Küche");
    assert_eq!(index::free("Žč7", &used(&["Žč7"])), "Žč8");
    assert_eq!(index::free("", &used(&[])), "");

    // Zwei Reihen, durcheinander gesetzt und leicht versetzt: gezählt wird in Leserichtung
    let mut p = plan();
    let ids: Vec<u64> = [(2000.0, 0.0), (0.0, 1000.0), (0.0, 30.0), (2000.0, 1050.0)].iter().map(|(x, y)| put(&mut p, "spot", *x, *y)).collect();
    let other = put(&mut p, "spot", 9000.0, 0.0);
    if let Data::Symbol(s) = &mut p.sheets[0].item_mut(other).unwrap().data {
        s.name = "L2".into();
    }
    index::number(&mut p, 0, &ids.iter().copied().collect(), "L");
    let name = |id: u64| p.sheets[0].item(id).unwrap().symbol().unwrap().name.clone();
    assert_eq!([1, 3, 2, 0].map(|i| name(ids[i])), ["L1", "L3", "L4", "L5"]);
    assert_eq!(index::list(&p, None).iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["L1", "L2", "L3", "L4", "L5"]);
    assert!(index::csv(&index::list(&p, None), Norm::Croatian).contains("Oznaka;"));
}

#[test]
fn liste_sortiert_natuerlich_und_meldet_doppelte() {
    let mut p = plan();
    for n in ["L10", "L2", "L2", "A1"] {
        let id = put(&mut p, "spot", 0.0, 0.0);
        if let Data::Symbol(s) = &mut p.sheets[0].item_mut(id).unwrap().data {
            s.name = n.into();
        }
    }
    let l = index::list(&p, None);
    assert_eq!(l.iter().map(|e| (e.name.as_str(), e.twice)).collect::<Vec<_>>(), [("A1", false), ("L2", true), ("L2", true), ("L10", false)]);
}

#[test]
fn schriftgroessen_gelten_und_weichen_aus() {
    let mut p = plan();
    let id = put(&mut p, "t13", 0.0, 0.0);
    if let Data::Symbol(s) = &mut p.sheets[0].item_mut(id).unwrap().data {
        (s.name, s.mark, s.circuit) = ("S1".into(), "a".into(), "12".into());
    }
    let texts = |p: &Project| -> Vec<(String, f64, f64)> {
        let d = draw::draw_sheet(p, 0, draw::Look::default());
        let k = p.sheets[0].scale;
        d.prims.iter().filter_map(|q| q.text.as_ref().map(|t| (t.to_string(), q.pts[0].y / k, q.pts[1].len() / k))).filter(|t| ["S1", "a", "12"].contains(&t.0.as_str())).collect()
    };
    let height = |p: &Project, n: &str| texts(p).iter().find(|t| t.0 == n).unwrap().2;
    assert!((height(&p, "S1") - 2.0).abs() < 1e-9 && (height(&p, "12") - 1.5).abs() < 1e-9);
    p.texts = Texts { name: 150, circuit: 300, other: 200 };
    assert!((height(&p, "S1") - 3.0).abs() < 1e-9 && (height(&p, "12") - 4.5).abs() < 1e-9);
    // Schaltgruppe und Stromkreis stehen untereinander und dürfen sich nicht berühren
    let t = texts(&p);
    let (a, c) = (t.iter().find(|t| t.0 == "a").unwrap(), t.iter().find(|t| t.0 == "12").unwrap());
    assert!((a.1 - c.1).abs() >= (a.2 + c.2) / 2.0, "{a:?} {c:?}");
    // Eigene Grösse geht vor, „für alle“ hebt sie auf
    if let Data::Symbol(s) = &mut p.sheets[0].item_mut(id).unwrap().data {
        s.texts.name = Some(50);
    }
    assert!((height(&p, "S1") - 1.0).abs() < 1e-9);
    p.set_texts(Texts { name: 200, ..p.texts });
    assert!((height(&p, "S1") - 4.0).abs() < 1e-9);
}
