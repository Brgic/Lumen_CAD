//! Symbolbibliothek. Die Formen folgen der in der Schweiz üblichen Darstellung (EN 60617) und sind
//! hier selbst gezeichnet: Millimeter auf Papier, y nach oben, Einfügepunkt im Ursprung.
//!
//! Kurzsprache, Befehle durch `;` getrennt:
//! `c x y r` Kreis · `C` gefüllt · `a x y r von bis` Bogen (Grad) · `H` gefülltes Kreissegment
//! `l x y …` Linienzug · `p` geschlossen · `P` gefüllt · `r x0 y0 x1 y1` Rechteck · `R` gefüllt
//! `t x y h Text` Text mittig

use crate::croatia;
use crate::model::{Norm, Trade};
use lumen_arch_core::geom::{Box2, P2, p2};
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Debug)]
pub enum Shape {
    Line { pts: Vec<P2>, closed: bool, fill: bool },
    Arc { c: P2, r: f64, a0: f64, a1: f64, fill: bool },
    Text { at: P2, h: f64, text: String },
}

#[derive(Clone, Debug)]
pub struct Def {
    pub key: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub trade: Trade,
    /// Vorgabe für die Beschriftung.
    pub label: &'static str,
    /// Übliche Montagehöhe in Metern.
    pub height: Option<f64>,
    /// Setzt sich mit dem Rücken an die Wand.
    pub wall: bool,
    pub schema: bool,
    /// Nur in Kroatien.
    pub hr: bool,
    /// Abstand, in dem Leitungen vor dem Symbol enden.
    pub r: f64,
    pub shapes: Vec<Shape>,
    pub bbox: Box2,
}

fn parse(path: &str) -> Vec<Shape> {
    let mut out = Vec::new();
    for cmd in path.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        let (op, rest) = cmd.split_at(1);
        if op == "t" {
            let mut it = rest.trim().splitn(4, ' ');
            let mut n = || it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let (x, y, h) = (n(), n(), n());
            out.push(Shape::Text { at: p2(x, y), h, text: it.next().unwrap_or("").into() });
            continue;
        }
        let n: Vec<f64> = rest.split_whitespace().map(|v| v.parse().unwrap_or_else(|_| panic!("Zahl in „{cmd}“"))).collect();
        let pts = || n.chunks(2).map(|c| p2(c[0], c[1])).collect::<Vec<_>>();
        out.push(match op {
            "c" | "C" => Shape::Arc { c: p2(n[0], n[1]), r: n[2], a0: 0.0, a1: 360.0, fill: op == "C" },
            "a" | "H" => Shape::Arc { c: p2(n[0], n[1]), r: n[2], a0: n[3], a1: n[4], fill: op == "H" },
            "l" => Shape::Line { pts: pts(), closed: false, fill: false },
            "p" | "P" => Shape::Line { pts: pts(), closed: true, fill: op == "P" },
            "r" | "R" => Shape::Line {
                pts: vec![p2(n[0], n[1]), p2(n[2], n[1]), p2(n[2], n[3]), p2(n[0], n[3])],
                closed: true,
                fill: op == "R",
            },
            _ => panic!("Unbekannter Befehl „{cmd}“"),
        });
    }
    out
}

fn bounds(shapes: &[Shape]) -> Box2 {
    let mut b = Box2::EMPTY;
    for s in shapes {
        match s {
            Shape::Line { pts, .. } => pts.iter().for_each(|p| b.add(*p)),
            Shape::Arc { c, r, a0, a1, .. } => {
                let n = 24;
                for i in 0..=n {
                    let (s, k) = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians().sin_cos();
                    b.add(p2(c.x + r * k, c.y + r * s));
                }
            }
            Shape::Text { at, h, text } => {
                let w = text.chars().count() as f64 * h * 0.4;
                b.add(p2(at.x - w, at.y - h / 2.0));
                b.add(p2(at.x + w, at.y + h / 2.0));
            }
        }
    }
    b
}

#[derive(Default)]
pub(crate) struct Lib {
    pub(crate) hr: bool,
    v: Vec<Def>,
    group: &'static str,
    trade: Option<Trade>,
    schema: bool,
}

impl Lib {
    pub(crate) fn group(&mut self, name: &'static str, trade: Trade) {
        self.group = name;
        self.trade = Some(trade);
    }
    pub(crate) fn add(&mut self, key: &'static str, name: &'static str, label: &'static str, h: f64, wall: bool, path: impl AsRef<str>) -> &mut Def {
        let shapes = parse(path.as_ref());
        let bbox = bounds(&shapes);
        let r = match shapes.first() {
            Some(Shape::Arc { r, .. }) if !self.schema => *r,
            Some(Shape::Line { pts, closed: true, .. }) if !self.schema => pts.iter().map(|p| p.x.abs().min(p.y.abs())).fold(f64::MAX, f64::min),
            _ => 0.0,
        };
        self.v.push(Def {
            key,
            name,
            group: self.group,
            trade: self.trade.unwrap_or(Trade::Power),
            label,
            height: (h >= 0.0).then_some(h),
            wall,
            schema: self.schema,
            hr: self.hr,
            r,
            shapes,
            bbox,
        });
        self.v.last_mut().unwrap()
    }
}

const O: &str = "c 0 0 1.25;";
/// Schalterarm nach rechts oben mit Haken.
const ARM: &str = "l .88 .88 2.3 2.3 3 1.6;";
const ARM_L: &str = "l -.88 .88 -2.3 2.3 -3 1.6;";
const LAMP: &str = "l -.88 -.88 .88 .88; l -.88 .88 .88 -.88;";
/// Steckdose: Dose mit Strich, Schutzkontakt und Schale.
const SOCKET: &str = "c 0 0 1.25; l 0 -1.25 0 2; l -1.1 2 1.1 2; a 0 3.2 1.2 180 360;";
const CUP: &str = "l 0 1.25 0 2; l -1.1 2 1.1 2; a 0 3.2 1.2 180 360;";
const CROSS: &str = "l -1.6 -1.6 1.6 1.6; l -1.6 1.6 1.6 -1.6;";

fn plan(l: &mut Lib) {
    use Trade::*;
    l.group("Schalter und Taster", Light);
    l.add("sch0", "Schalter Sch. 0", "", 1.1, true, [O, ARM].concat());
    l.add("sch0l", "Schalter Sch. 0 mit Lampe", "", 1.1, true, [O, LAMP, ARM].concat());
    l.add("sch0-2", "Schalter Sch. 0, 2-polig", "", 1.1, true, [O, "l .88 .88 2.6 2.6 3.3 1.9; l 2 2 2.7 1.3"].concat());
    l.add("sch0-3", "Schalter Sch. 0, 3-polig", "", 1.1, true, [O, "l .88 .88 3 3 3.7 2.3; l 2.4 2.4 3.1 1.7; l 1.8 1.8 2.5 1.1"].concat());
    l.add("sch1", "Schalter Sch. 1", "", 1.1, true, [O, ARM, ARM_L].concat());
    l.add("sch3", "Schalter Sch. 3", "", 1.1, true, [O, ARM, "l -.88 -.88 -2.3 -2.3 -3 -1.6"].concat()).bbox.y0 = -1.25;
    l.add("sch3l", "Schalter Sch. 3 mit Lampe", "", 1.1, true, [O, LAMP, ARM, "l -.88 -.88 -2.3 -2.3 -3 -1.6"].concat()).bbox.y0 = -1.25;
    l.add("sch6", "Schalter Sch. 6", "", 1.1, true, [O, ARM, ARM_L, "l -.88 -.88 -2.3 -2.3 -3 -1.6; l .88 -.88 2.3 -2.3 3 -1.6"].concat()).bbox.y0 = -1.25;
    l.add("zug", "Zugschalter", "", 2.2, true, [O, ARM, "l 1.9 1.9 1.9 -.4; P 1.6 .2 2.2 .2 1.9 -.6"].concat());
    l.add("dimmer", "Dimmer", "", 1.1, true, [O, "l .88 .88 2.1 2.1; p -.6 2.1 3.2 2.1 3.2 3.1"].concat());
    l.add("schluessel", "Schlüsselschalter", "", 1.1, true, [O, "l .88 .88 2 2; c 2.5 2.5 .7; l 3 2 3.6 1.4"].concat());
    l.add("taster", "Drucktaster", "", 1.1, true, [O, "l 0 1.25 0 2.5; l -.8 2.5 .8 2.5"].concat());
    l.add("tasterl", "Drucktaster mit Lampe", "", 1.1, true, [O, LAMP, "l 0 1.25 0 2.5; l -.8 2.5 .8 2.5"].concat());
    l.add("storen", "Storentaster Auf/Ab", "", 1.1, true, [O, "l 0 1.25 0 2.4; P -.9 2.9 .9 2.9 0 3.9; P -.9 2.4 .9 2.4 0 1.5"].concat());
    l.add("knx", "Bustaster KNX", "KNX", 1.1, true, "r -1.4 -1.25 1.4 1.25; l 0 1.25 0 2.4; l -.9 2.4 .9 2.4; c 0 0 .6");
    l.add("bwm", "Bewegungsmelder", "", 2.2, true, "p -1.3 0 1.3 0 0 2.4; l 0 2.9 0 4.3; l .9 2.6 1.8 3.7; l -.9 2.6 -1.8 3.7").r = 0.0;
    l.add("praesenz", "Präsenzmelder Decke", "PM", -1.0, false, "c 0 0 1.6; p -.8 -.5 .8 -.5 0 .9");
    l.add("daemmer", "Dämmerungsschalter", "", 2.5, true, "r -1.5 -1.25 1.5 1.25; a 0 -.5 .7 0 180; l -1 -.5 1 -.5; l -2 3 -1 1.8; l -1.2 3.2 -.2 2");
    l.add("zeit", "Schaltuhr", "", 1.5, true, "r -1.5 -1.5 1.5 1.5; c 0 0 1.1; l 0 .8 0 0 .6 0");

    l.group("Steckdosen", Light);
    l.add("st", "Steckdose allgemein", "", 0.3, true, SOCKET);
    l.add("t13", "Steckdose Typ 13", "13", 0.3, true, SOCKET);
    l.add("t13s", "Steckdose Typ 13, geschaltet", "13", 0.3, true, [SOCKET, "l 1.2 2 2.4 3.2 3 2.6"].concat());
    l.add("t13nup", "Steckdose Typ 13, nass", "13 NUP", 1.1, true, [SOCKET, "l -1.7 -1.25 1.7 -1.25"].concat());
    l.add("t13fi", "Steckdose Typ 13 mit FI", "13 FI", 1.1, true, SOCKET);
    l.add("t13usb", "Steckdose Typ 13 mit USB", "13 USB", 0.3, true, SOCKET);
    l.add("t13fuss", "Steckdose über Fussleiste", "13", 0.15, true, [SOCKET, "H 0 0 1.25 90 270"].concat());
    l.add("t13decke", "Steckdose in Decke", "13", -1.0, false, ["C 0 0 1.25;", CUP].concat());
    l.add("t13boden", "Bodensteckdose", "13", 0.0, false, "r -1.9 -1.9 1.9 1.9; c 0 -.4 1; l 0 -1.4 0 .7; l -.7 .7 .7 .7; a 0 1.4 .7 180 360");
    for (k, n, t) in [
        ("t23", "Steckdose Typ 23, 16 A", "23"),
        ("t15", "Steckdose Typ 15, 3×400 V 10 A", "15"),
        ("t25", "Steckdose Typ 25, 3×400 V 16 A", "25"),
        ("cee16", "Steckdose CEE 16 A", "CEE16"),
        ("cee32", "Steckdose CEE 32 A", "CEE32"),
        ("cee63", "Steckdose CEE 63 A", "CEE63"),
    ] {
        l.add(k, n, t, if t.starts_with('C') { 1.2 } else { 0.3 }, true, SOCKET).trade = Power;
    }

    l.group("Kombinationen", Light);
    l.add("k0", "Kombination Sch. 0 / Steckdose, 1-teilig", "13", 1.1, true, [O, CUP, "l .88 .88 2.1 2.1 2.7 1.5"].concat());
    l.add("k3", "Kombination Sch. 3 / Steckdose, 1-teilig", "13", 1.1, true, [O, CUP, "l .88 .88 2.1 2.1 2.7 1.5; l -.88 -.88 -2.1 -2.1 -2.7 -1.5"].concat()).bbox.y0 = -1.25;
    l.add("k0-2", "Kombination Sch. 0 / Steckdose, 2-teilig", "13", 1.1, true, "c 0 0 1.25; c 0 2.5 1.25; l 0 1.25 0 4.5; l -1.1 4.5 1.1 4.5; a 0 5.7 1.2 180 360; l .88 .88 2.1 2.1 2.7 1.5");
    l.add("k3-2", "Kombination Sch. 3 / Steckdose, 2-teilig", "13", 1.1, true, "c 0 0 1.25; c 0 2.5 1.25; l 0 1.25 0 4.5; l -1.1 4.5 1.1 4.5; a 0 5.7 1.2 180 360; l .88 .88 2.1 2.1 2.7 1.5; l -.88 -.88 -2.1 -2.1 -2.7 -1.5").bbox.y0 = -1.25;
    l.add("k00", "Kombination 2× Sch. 0", "", 1.1, true, "c 0 0 1.25; c 0 2.5 1.25; l .88 .88 2.1 2.1 2.7 1.5; l .88 3.38 2.1 4.6 2.7 4");
    l.add("k33", "Kombination 2× Sch. 3", "", 1.1, true, "c 0 0 1.25; c 0 2.5 1.25; l .88 .88 2.1 2.1 2.7 1.5; l .88 3.38 2.1 4.6 2.7 4; l -.88 -.88 -2.1 -2.1 -2.7 -1.5; l -.88 1.62 -2.1 .4 -2.7 1").bbox.y0 = -1.25;

    l.group("Leuchten", Light);
    l.add("lampe", "Deckenlampe", "", -1.0, false, CROSS);
    l.add("wandlampe", "Wandlampe", "", 2.0, true, [CROSS, "l -2.1 -1.6 2.1 -1.6"].concat());
    l.add("spot", "Einbauspot", "", -1.0, false, "c 0 0 1; l -.71 -.71 .71 .71; l -.71 .71 .71 -.71");
    l.add("pendel", "Pendelleuchte", "", -1.0, false, [CROSS, "c 0 0 2.26"].concat()).r = 2.26;
    l.add("fl1", "FL- / LED-Leuchte 1-flammig", "", -1.0, false, "l -8 0 8 0; l -8 -1 -8 1; l 8 -1 8 1");
    l.add("fl2", "FL- / LED-Leuchte 2-flammig", "", -1.0, false, "l -8 .6 8 .6; l -8 -.6 8 -.6; l -8 -1.4 -8 1.4; l 8 -1.4 8 1.4");
    l.add("panel", "LED-Panel", "", -1.0, false, "r -3 -3 3 3; l -3 -3 3 3; l -3 3 3 -3").r = 3.0;
    l.add("ledband", "LED-Band", "LED", 2.2, true, "r -8 0 8 1; l -6 0 -5 1; l -3 0 -2 1; l 0 0 1 1; l 3 0 4 1; l 6 0 7 1").r = 0.0;
    l.add("spiegel", "Spiegelschrank mit Leuchte", "", 1.8, true, "r -4 0 4 1.6; l -1.1 -.3 1.1 1.9; l -1.1 1.9 1.1 -.3").r = 0.0;
    l.add("schiene", "Stromschiene mit Strahlern", "", -1.0, false, "l -8 0 8 0; c -5 -1 1; c 0 -1 1; c 5 -1 1");
    l.add("strahler", "Scheinwerfer", "", 2.5, true, "c 0 0 1.25; a 0 0 2 20 160; l -.88 -.88 .88 .88; l -.88 .88 .88 -.88; l -1.2 3.2 -1.6 4.4; l 0 3.2 0 4.6; l 1.2 3.2 1.6 4.4");
    l.add("steh", "Stehleuchte", "", 0.0, false, "c 0 0 1.6; l -1.13 -1.13 1.13 1.13; l -1.13 1.13 1.13 -1.13; c 0 0 .5");
    l.add("aussen", "Aussenleuchte", "", 2.0, true, "r -1.6 -1.6 1.6 1.6; l -1.6 -1.6 1.6 1.6; l -1.6 1.6 1.6 -1.6");
    l.add("duebel", "Lampendübel", "", -1.0, false, "c 0 0 .7");
    l.add("not", "Not- / Fluchtwegleuchte", "", 2.2, false, "P -2 -1.1 0 0 -2 1.1; P 2 -1.1 0 0 2 1.1").trade = Emergency;
    l.add("notakku", "Not- / Fluchtwegleuchte mit Akku", "", 2.2, false, "r -2 -2 2 2; C 0 0 1.2; l -2 -2 2 2; l -2 2 2 -2").trade = Emergency;

    l.group("Apparate", Power);
    const BOX: &str = "r -2.4 -2.4 2.4 2.4;";
    for (k, n, t, h) in [
        ("herd", "Kochherd / Kochfeld", "KH", 0.3),
        ("backofen", "Backofen", "BO", 0.3),
        ("steamer", "Steamer", "ST", 1.1),
        ("gs", "Geschirrspüler", "GS", 0.3),
        ("ks", "Kühlschrank", "KS", 0.3),
        ("dab", "Dunstabzug", "DA", 2.0),
        ("wm", "Waschmaschine", "WM", 1.1),
        ("tu", "Tumbler", "TU", 1.1),
        ("boiler", "Wassererwärmer", "WE", 1.5),
        ("htr", "Handtuchradiator", "HR", 0.6),
        ("klima", "Klimagerät", "KL", 2.2),
        ("wallbox", "Ladestation Elektroauto", "LS", 1.2),
        ("tor", "Garagentorantrieb", "GT", 2.4),
        ("wr", "PV-Wechselrichter", "WR", 1.5),
        ("akku", "Batteriespeicher", "BS", 0.5),
        ("app", "Apparat allgemein", "", 0.3),
    ] {
        l.add(k, n, "", h, true, format!("{BOX} t 0 0 1.8 {t}"));
    }
    l.add("storenmotor", "Storenmotor", "", 2.3, true, "c 0 0 1.8; t 0 .1 1.7 M; l -1.2 2.2 0 3.2 1.2 2.2");
    l.add("motor", "Motor", "", 0.5, false, "c 0 0 2.2; t 0 0 2 M");
    l.add("lueft", "Ventilator", "", 2.2, false, "c 0 0 1.9; l -1.2 1.47 0 -1.9 1.2 1.47");
    l.add("anschluss", "Anschluss fest", "", 0.3, true, "C 0 0 .7; l 0 .7 0 2.6; l -.7 1.9 0 2.6 .7 1.9");

    l.group("Heizung", Heating);
    for (k, n, t, h) in [
        ("wp", "Wärmepumpe", "WP", 0.5),
        ("wpa", "Wärmepumpe Ausseneinheit", "WPA", 0.5),
        ("kessel", "Öl- / Gaskessel", "HK", 0.5),
        ("hreg", "Heizungsregler", "HR", 1.5),
        ("fbh", "Verteiler Bodenheizung", "HV", 0.5),
        ("heizstab", "Elektroheizeinsatz", "EH", 0.8),
    ] {
        let b = if t.len() > 2 { "r -3 -2.4 3 2.4;" } else { BOX };
        l.add(k, n, "", h, true, format!("{b} t 0 0 1.8 {t}"));
    }
    l.add("pumpe", "Umwälzpumpe", "", 1.0, false, "c 0 0 1.9; P -1.2 -1.2 1.2 -1.2 0 1.6");
    l.add("mischer", "Mischventil mit Antrieb", "", 1.0, false, "p -2 -1.1 0 0 -2 1.1; p 2 -1.1 0 0 2 1.1; p -1.1 -2 0 0 1.1 -2; l 0 0 0 1.4; c 0 2.4 1; t 0 2.4 1.1 M").r = 0.0;
    l.add("stell", "Stellantrieb", "", 0.5, false, "r -1.4 -1.4 1.4 1.4; t 0 0 1.5 S");
    for (k, n, t, h) in [("faussen", "Aussenfühler", "TA", 2.5), ("fvor", "Vorlauffühler", "TV", 1.0), ("fboiler", "Speicherfühler", "TS", 1.0), ("fraum", "Raumfühler", "TR", 1.4)] {
        l.add(k, n, "", h, k != "fvor", format!("c 0 0 1.8; t 0 0 1.5 {t}"));
    }
    l.add("thermostat", "Raumthermostat", "", 1.4, true, "r -1.8 -1.8 1.8 1.8; t 0 0 1.9 T");
    l.add("hnot", "Heizungs-Hauptschalter", "", 1.5, true, [O, ARM, "r -1.7 -1.7 1.7 1.7"].concat());

    l.group("Verteilung und Dosen", Power);
    l.add("uv", "Verteiltafel", "UV", 1.5, true, "r -5 0 5 3; R -5 0 -3 3; R 3 0 5 3").r = 0.0;
    l.add("hak", "Hausanschlusskasten", "HAK", 1.5, true, "r -3 0 3 4; P -3 0 3 0 3 4").r = 0.0;
    l.add("zaehler", "Zähler", "", 1.5, true, "r -2 -2 2 2; l -2 .6 2 .6; t 0 -.7 1.4 kWh");
    l.add("ssv", "Überspannungsableiter", "SPD", 1.5, true, "r -1.4 -2 1.4 2; P -.8 .2 .8 .2 0 -1; l 0 .2 0 2");
    for (k, n, p) in [
        ("dwup", "Wanddose UP", "c 0 0 1.25"),
        ("dwap", "Wanddose AP", "r -1.25 -1.25 1.25 1.25"),
        ("ddup", "Deckendose UP", "c 0 0 1.25; l -1.25 0 1.25 0"),
        ("ddap", "Deckendose AP", "r -1.25 -1.25 1.25 1.25; l -1.25 0 1.25 0"),
        ("dtab", "Dose an Leitungstablar", "r -1.25 -1.25 1.25 1.25; l -1.25 0 1.25 0; l 0 -1.25 0 1.25"),
        ("dabz", "Abzweigdose mit Klemmen", "C 0 0 .9"),
        ("dboden", "Bodendose", "r -1.9 -1.9 1.9 1.9; c 0 0 1.25"),
        ("einlass", "Einlasskasten", "r -2 0 2 1.6"),
        ("schoner", "Schalungsschoner", "R -1.4 -.7 1.4 .7"),
        ("muffe", "Kabelmuffe", "p -1.8 0 0 -.9 1.8 0 0 .9"),
    ] {
        l.add(k, n, "", if k.starts_with("dw") || k == "einlass" { 1.1 } else { -1.0 }, k.starts_with("dw") || k == "einlass", p).trade = Light;
    }
    l.add("auf", "Leitung nach oben", "", -1.0, false, "C 0 0 .8; l 0 0 3 3; P 3.4 3.4 1.9 2.7 2.7 1.9").trade = Light;
    l.add("ab", "Leitung nach unten", "", -1.0, false, "C 0 0 .8; l 0 0 -3 -3; P -.6 -.6 -2.1 -1.3 -1.3 -2.1").trade = Light;
    l.add("durch", "Leitung durchgehend", "", -1.0, false, "C 0 0 .8; l -3 -3 3 3; P 3.4 3.4 1.9 2.7 2.7 1.9; P -.6 -.6 -2.1 -1.3 -1.3 -2.1").trade = Light;
    l.add("erde", "Erdung", "", 0.3, false, "l 0 0 0 -1.6; l -1.8 -1.6 1.8 -1.6; l -1.1 -2.3 1.1 -2.3; l -.5 -3 .5 -3").trade = Earth;
    l.add("pa", "Potenzialausgleich", "PA", 0.5, true, "r -3 0 3 1.4; c -2 .7 .35; c -.7 .7 .35; c .7 .7 .35; c 2 .7 .35").trade = Earth;
    l.add("fe", "Fundamenterder-Anschluss", "FE", 0.3, false, "c 0 0 1.6; l 0 1 0 0; l -1 0 1 0; l -.6 -.5 .6 -.5; l -.25 -.95 .25 -.95").trade = Earth;

    l.group("Telematik und TV", Telecom);
    const RJ: &str = "l 0 0 0 1.4; l -1.8 1.4 1.8 1.4; l -1.8 1.4 -1.8 2.4; l 0 1.4 0 2.4; l 1.8 1.4 1.8 2.4;";
    l.add("rj45", "Anschlussdose RJ45", "RJ45", 0.3, true, RJ);
    l.add("rj45-2", "Anschlussdose 2× RJ45", "2×RJ45", 0.3, true, [RJ, "R -1.8 0 1.8 .7"].concat());
    l.add("tel", "Telefon", "", 1.1, true, "r -1.6 -1.6 1.6 1.6; c 0 -.1 1");
    l.add("oto", "Glasfaserdose OTO", "OTO", 0.3, true, "r -1.8 0 1.8 1.8; c -.6 .9 .5; c .6 .9 .5");
    l.add("tv", "TV-Steckdose", "TV", 0.3, true, "l 0 0 0 1.4; l -1.8 1.4 1.8 1.4; l -1.8 1.4 -1.8 2.4; l -.6 1.4 -.6 2.4; l .6 1.4 .6 2.4; l 1.8 1.4 1.8 2.4").trade = Tv;
    l.add("wlan", "WLAN-Zugangspunkt", "", -1.0, false, "C 0 0 .5; a 0 0 1.3 40 140; a 0 0 2.1 40 140; a 0 0 2.9 40 140; r -1.6 -1.1 1.6 -.5").r = 0.0;
    l.add("zv", "Zwischenverteiler", "ZV", 1.5, true, "r -4 0 4 3; l -4 0 4 3").r = 0.0;
    l.add("hv", "Hauptverteiler / Rack", "RACK", 1.5, true, "r -4 0 4 3; l -4 0 4 3; l -4 3 4 0").r = 0.0;
    l.add("lsp", "Lautsprecher", "", 2.2, true, "r -1 0 1 1.2; p -1 1.2 1 1.2 2 3 -2 3").r = 0.0;
    l.add("kamera", "Kamera", "", 2.5, true, "r -1.2 0 1.2 2; P -1.2 2 1.2 2 1.8 3.2 -1.8 3.2").r = 0.0;

    l.group("Sonnerie und Sicherheit", Bell);
    l.add("sontaster", "Sonnerietaster", "", 1.1, true, "c 0 0 1.25; C 0 0 .6");
    l.add("gong", "Gong / Wecker", "", 2.2, true, "p -1.7 0 1.7 0 1.6 .6 1.2 1.2 .6 1.6 0 1.7 -.6 1.6 -1.2 1.2 -1.6 .6; l -1.7 0 1.7 0; l 0 0 0 -1").r = 0.0;
    l.add("sprechi", "Gegensprechstelle innen", "", 1.4, true, "r -1.6 -1.6 1.6 1.6; t 0 0 1.8 G");
    l.add("sprecha", "Türsprechstelle aussen", "", 1.4, true, "r -1.6 -1.6 1.6 1.6; C 0 0 .5; c 0 0 1");
    l.add("tueroeffner", "Türöffner", "", 1.0, true, "p -1.8 0 1.8 0 1.8 1.6 -.6 1.6; l -1 .4 -.3 1 .3 .5 .9 1.1").r = 0.0;
    l.add("horn", "Horn / Hupe", "", 2.2, true, "r -1.2 -1 .4 1; p .4 -.6 2.8 -1.4 2.8 1.4 .4 .6").r = 1.0;
    l.add("rauch", "Rauchmelder", "", -1.0, false, "r -1.8 -1.8 1.8 1.8; l 0 -.2 0 1.2; C 0 -.9 .3; l -.9 -1.4 .9 -1.4").trade = Fire;
    l.add("handfeuer", "Handfeuermelder", "", 1.4, true, "r -2 -1.3 2 1.3; c -.8 0 .6; c .8 0 .6").trade = Fire;
    l.add("bma", "Brandmeldezentrale", "BMZ", 1.5, true, "r -4 0 4 3; l -3 .8 -3 2.4").trade = Fire;
    l.add("pir", "Einbruchmelder", "", 2.2, true, "r -1.8 -1.8 1.8 1.8; a 0 -.9 1.4 40 140; a 0 .9 1.4 220 320; C 0 0 .4").trade = Alarm;
    l.add("magnet", "Magnetkontakt", "MK", 2.0, true, "r -1.6 0 1.6 1; R -1.6 0 0 1").trade = Alarm;
    l.add("emz", "Einbruchmeldezentrale", "EMZ", 1.5, true, "r -4 0 4 3; a 0 .6 1.4 40 140; a 0 2.4 1.4 220 320; C 0 1.5 .4").trade = Alarm;
    l.add("badge", "Zutrittsleser", "", 1.1, true, "r -1.4 -1.4 1.4 1.4; r -.8 -.5 .8 .5; l -.8 .1 .8 .1").trade = Alarm;
}

/// Kontakt eines Pols bei x: Anschluss oben 10, unten −10, Messer nach links offen.
fn pole(x: f64, mark: &str) -> String {
    let mut s = format!("l {x} 10 {x} 4; l {x} -10 {x} -4 {} 3.4;", x - 2.4);
    for m in mark.chars() {
        s += &match m {
            // Leitungsschutz: Kreuz am festen Kontakt
            'x' => format!("l {} 3.2 {} 4.8; l {} 4.8 {} 3.2;", x - 0.8, x + 0.8, x - 0.8, x + 0.8),
            // Trennschalter: Querstrich
            '-' => format!("l {} 4 {} 4;", x - 1.0, x + 1.0),
            // Schützkontakt: Halbkreis
            'u' => format!("a {x} 4.8 .8 90 270;"),
            // thermisch und magnetisch
            't' => format!("l {x} -4 {x} -5.2 {} -5.2 {} -7 {x} -7;", x + 1.0, x + 1.0),
            _ => String::new(),
        };
    }
    s
}

/// Schrägstriche für die Polzahl auf der Zuleitung.
fn slashes(n: usize) -> String {
    (0..n).map(|i| format!("l -1 {} 1 {};", 6.4 + i as f64 * 0.9, 7.4 + i as f64 * 0.9)).collect()
}

fn schema(l: &mut Lib) {
    use Trade::*;
    l.schema = true;
    let (x, dash) = ("xt", "-");
    let ring = "p -1.6 -7.3 1.6 -7.3 1.9 -7.6 1.6 -7.9 -1.6 -7.9 -1.9 -7.6;";
    // Fehlerstromauslöser: Ring um die Leiter, Wirkverbindung zum Messer
    let rcd = "l -1.9 -7.6 -4 -7.6; r -5.6 -8.4 -4 -6.8; t -4.8 -7.6 1 I; l -4.8 -6.8 -4.8 0; l -4.8 0 -1.3 0;";
    l.group("Schützen und Schalten", Power);
    l.add("s.ls1", "Leitungsschutzschalter 1P", "C13", -1.0, false, pole(0.0, x) + &slashes(1));
    l.add("s.ls1n", "Leitungsschutzschalter 1P+N", "C13", -1.0, false, pole(0.0, x) + &slashes(2));
    l.add("s.ls3", "Leitungsschutzschalter 3P", "C16", -1.0, false, pole(0.0, x) + &slashes(3));
    l.add("s.ls3n", "Leitungsschutzschalter 3P+N", "C16", -1.0, false, pole(0.0, x) + &slashes(4));
    l.add("s.fi2", "Fehlerstromschutzschalter 2P", "25A 30mA", -1.0, false, format!("{}{}{ring}{rcd}", pole(0.0, dash), slashes(2)));
    l.add("s.fi4", "Fehlerstromschutzschalter 4P", "40A 30mA", -1.0, false, format!("{}{}{ring}{rcd}", pole(0.0, dash), slashes(4)));
    l.add("s.fils", "FI/LS 1P+N", "C13 30mA", -1.0, false, format!("{}{}{ring}{rcd}", pole(0.0, "x"), slashes(2)));
    l.add("s.fils3", "FI/LS 3P+N", "C16 30mA", -1.0, false, format!("{}{}{ring}{rcd}", pole(0.0, "x"), slashes(4)));
    l.add("s.haupt", "Hauptschalter / Lasttrenner 3P", "63A", -1.0, false, pole(0.0, dash) + &slashes(3) + "c 0 4.7 .6");
    l.add("s.leist", "Leistungsschalter 3P", "100A", -1.0, false, pole(0.0, x) + &slashes(3) + "r -5.4 -1 -3.4 1; l -3.4 0 -1.3 0");
    l.add("s.nh", "Sicherung (NH / DIAZED)", "63A", -1.0, false, format!("r -1.2 -3 1.2 3; l 0 10 0 -10; {}", slashes(3)));
    l.add("s.nht", "Sicherungslasttrenner", "63A", -1.0, false, format!("l 0 10 0 4; l -1 4 1 4; l 0 -10 0 -4 -2.4 3.4; p -.5 -2.8 -2.5 2.7 -1.2 3.2 .7 -2.4; {}", slashes(3)));
    l.add("s.schuetz", "Schütz", "K1", -1.0, false, pole(0.0, "u") + "r -7.4 -1.4 -4.4 1.4; l -4.4 0 -1.3 0");
    l.add("s.schrelais", "Schrittschalter", "S1", -1.0, false, pole(0.0, "") + "r -7.4 -1.4 -4.4 1.4; l -4.4 0 -1.3 0; l -6.8 -.6 -6.2 -.6 -6.2 .6 -5.6 .6 -5.6 -.6 -5 -.6");
    l.add("s.uhr", "Schaltuhr", "", -1.0, false, pole(0.0, "") + "c -6 0 1.6; l -6 1.1 -6 0 -5.2 0; l -4.4 0 -1.3 0");
    l.add("s.trepp", "Treppenlichtautomat", "3 min", -1.0, false, pole(0.0, "") + "r -7.4 -1.4 -4.4 1.4; a -5.9 -.5 .9 0 180; l -4.4 0 -1.3 0");
    l.add("s.motorschutz", "Motorschutzschalter", "2.5-4A", -1.0, false, pole(0.0, x) + &slashes(3) + "r -6.4 -1 -4 1; l -4 0 -1.3 0; l -5.8 0 -5.4 0 -5.4 .5 -4.8 .5 -4.8 0 -4.4 0");
    l.add("s.schalter", "Schalter", "", -1.0, false, pole(0.0, ""));
    l.add("s.netzfrei", "Netzfreischalter", "", -1.0, false, pole(0.0, "") + "r -7.8 -1.4 -4.4 1.4; t -6.1 0 1.4 NF; l -4.4 0 -1.3 0");

    l.group("Einspeisen und Messen", Power);
    l.add("s.pfad", "Pfadnummer (automatisch)", "", -1.0, false, "c 0 0 3").trade = Note;
    l.add("s.hak", "Hausanschlusskasten", "HAK", -1.0, false, "r -4 -5 4 5; P -4 -5 4 -5 4 5; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.zaehler", "Energiezähler", "", -1.0, false, "r -4 -5 4 5; l -4 2 4 2; t 0 -1.6 2.6 kWh; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.wandler", "Stromwandler", "100/5A", -1.0, false, "l 0 10 0 -10; c 0 0 1.8; l 1.8 0 5 0; l 3 -.8 3.8 .8; l 3.8 -.8 4.6 .8");
    l.add("s.rse", "Rundsteuerempfänger", "RSE", -1.0, false, "r -4 -5 4 5; l -2.6 0 -1.6 1.6 -.6 0 .4 -1.6 1.4 0 2.4 1.6; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.trafo", "Transformator", "230/12V", -1.0, false, "c 0 2 3; c 0 -2 3; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.netzteil", "Netzteil AC/DC", "24V", -1.0, false, "r -4 -5 4 5; l -4 -5 4 5; t -1.7 2.4 2 ~; t 1.7 -2.4 2 =; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.wr", "Wechselrichter PV", "", -1.0, false, "r -4 -5 4 5; l -4 -5 4 5; t -1.7 2.4 2 ~; t 1.7 -2.4 2 =; l 0 5 0 10; l 0 -5 0 -10");
    l.add("s.pv", "PV-Module", "", -1.0, false, "r -5 -6 5 1; l 0 -6 0 1; l -5 -2.5 5 -2.5; l 0 1 0 10");
    l.add("s.akku", "Batteriespeicher", "", -1.0, false, "l 0 10 0 1; l -3 1 3 1; l -1.5 -.3 1.5 -.3; l -3 -1.6 3 -1.6; l -1.5 -2.9 1.5 -2.9");
    l.add("s.spd", "Überspannungsableiter", "Typ 2", -1.0, false, "r -1.8 -4 1.8 4; l 0 10 0 .6; P -1 .6 1 .6 0 -1.6; l 0 -4 0 -7; l -2 -7 2 -7; l -1.2 -7.8 1.2 -7.8; l -.5 -8.6 .5 -8.6");
    l.add("s.erde", "Erde", "", -1.0, false, "l 0 10 0 0; l -2.4 0 2.4 0; l -1.5 -1 1.5 -1; l -.6 -2 .6 -2").trade = Earth;
    l.add("s.pa", "Potenzialausgleich", "HPA", -1.0, false, "r -8 -1.5 8 1.5; c -6 0 .7; c -3 0 .7; c 0 0 .7; c 3 0 .7; c 6 0 .7; l 0 1.5 0 10").trade = Earth;
    l.add("s.klemme", "Klemme", "", -1.0, false, "l 0 10 0 .9; c 0 0 .9; l 0 -.9 0 -10; l -1.2 -1.2 1.2 1.2");
    l.add("s.punkt", "Verbindungspunkt", "", -1.0, false, "C 0 0 .6");

    l.group("Verbraucher", Power);
    l.add("s.leuchte", "Leuchte", "", -1.0, false, "c 0 0 3; l -2.12 -2.12 2.12 2.12; l -2.12 2.12 2.12 -2.12; l 0 3 0 10");
    l.add("s.steckdose", "Steckdose", "T13", -1.0, false, "l 0 10 0 1; l -2.4 1 2.4 1; a 0 -1.6 2.6 0 180");
    l.add("s.motor", "Motor 3~", "", -1.0, false, "c 0 0 4; t 0 .8 2.6 M; t 0 -2 1.6 3~; l 0 4 0 10");
    l.add("s.motor1", "Motor 1~ Auf/Ab", "", -1.0, false, "c 0 0 4; t 0 .8 2.6 M; t 0 -2 1.6 1~; l 0 4 0 10");
    l.add("s.pumpe", "Pumpe", "", -1.0, false, "c 0 0 3.4; P -2 2 2 2 0 -3; l 0 3.4 0 10");
    l.add("s.heiz", "Heizwiderstand", "", -1.0, false, "r -5 -1.6 5 1.6; l -3 -1.6 -3 1.6; l -1 -1.6 -1 1.6; l 1 -1.6 1 1.6; l 3 -1.6 3 1.6; l 0 1.6 0 10");
    l.add("s.app", "Apparat", "", -1.0, false, "r -8 -4 8 4; l 0 4 0 10");
    l.add("s.wp", "Wärmepumpe", "", -1.0, false, "r -6 -4 6 4; t 0 0 3 WP; l 0 4 0 10").trade = Heating;
    l.add("s.wallbox", "Ladestation", "", -1.0, false, "r -6 -4 6 4; t 0 0 3 EV; l 0 4 0 10");
    l.add("s.abgang", "Abgang", "", -1.0, false, "l 0 10 0 0; P -1.2 0 1.2 0 0 -3");
    l.add("s.uv", "Unterverteilung", "UV", -1.0, false, "r -7 -3 7 3; R -7 -3 -4.5 3; R 4.5 -3 7 3; l 0 3 0 10");

    l.group("Allpolig", Power);
    let three = |m: &str| [-5.0, 0.0, 5.0].iter().map(|x| pole(*x, m)).collect::<String>() + "l -6.3 0 3.7 0;";
    l.add("a.ls3", "Leitungsschutzschalter 3P", "C16", -1.0, false, three("xt"));
    l.add("a.schuetz3", "Schütz 3P Hauptkontakte", "K1", -1.0, false, three("u"));
    l.add("a.schalter3", "Lasttrennschalter 3P", "Q1", -1.0, false, three("-"));
    l.add("a.sich3", "Sicherung 3P", "F1", -1.0, false, "l -5 10 -5 -10; l 0 10 0 -10; l 5 10 5 -10; r -6.2 -3 -3.8 3; r -1.2 -3 1.2 3; r 3.8 -3 6.2 3");
    l.add("a.therm3", "Motorschutzrelais", "F2", -1.0, false, "r -7 -4 7 4; l -5 10 -5 2 -4 2 -4 -2 -5 -2 -5 -10; l 0 10 0 2 1 2 1 -2 0 -2 0 -10; l 5 10 5 2 6 2 6 -2 5 -2 5 -10");
    l.add("a.motor", "Motor 3~", "M1", -1.0, false, "c 0 -2 6; t 0 -1 3.4 M; t 0 -5 2.2 3~; l 0 4 0 10; l -5 10 -5 1.3; l 5 10 5 1.3");
    l.add("a.sich1", "Sicherung 1P", "F3", -1.0, false, "l 0 10 0 -10; r -1.2 -3 1.2 3");
    l.add("a.no", "Schliesser", "K1", -1.0, false, pole(0.0, ""));
    l.add("a.nc", "Öffner", "K1", -1.0, false, "l 0 10 0 4 2 4; l 0 -10 0 -4 1.8 5");
    l.add("a.wechsel", "Wechsler", "K1", -1.0, false, "l 0 -10 0 -4 -2.6 4.6; l -2 4 -5 4 -5 10; l 0 4 0 10; l 0 4 2 4");
    l.add("a.tno", "Taster Schliesser", "S1", -1.0, false, pole(0.0, "") + "l -5.4 0 -1.3 0; l -4.8 1.2 -5.4 1.2 -5.4 -1.2 -4.8 -1.2");
    l.add("a.tnc", "Taster Öffner", "S0", -1.0, false, "l 0 10 0 4 2 4; l 0 -10 0 -4 1.8 5; l -4 0 .8 0; l -3.4 1.2 -4 1.2 -4 -1.2 -3.4 -1.2");
    l.add("a.sch", "Schalter Sch. 0", "S1", -1.0, false, pole(0.0, "") + "l -5.4 0 -1.3 0; l -5.4 -1.2 -5.4 1.2 -4.6 1.2");
    l.add("a.therm", "Thermostat Kontakt", "B1", -1.0, false, pole(0.0, "") + "l -4 0 -1.3 0; r -7.4 -1.7 -4 1.7; t -5.7 0 2 T");
    l.add("a.spule", "Schützspule", "K1", -1.0, false, "r -4 -2.4 4 2.4; l 0 10 0 2.4; l 0 -10 0 -2.4");
    l.add("a.spulez", "Zeitrelais anzugverzögert", "K1T", -1.0, false, "r -4 -2.4 4 2.4; r -6 -2.4 -4 2.4; l -6 -2.4 -4 2.4; l -6 2.4 -4 -2.4; l 0 10 0 2.4; l 0 -10 0 -2.4");
    l.add("a.lampe", "Meldeleuchte", "P1", -1.0, false, "c 0 0 3; l -2.12 -2.12 2.12 2.12; l -2.12 2.12 2.12 -2.12; l 0 3 0 10; l 0 -3 0 -10");
    l.add("a.ventil", "Magnetventil / Antrieb", "Y1", -1.0, false, "r -4 -2.4 4 2.4; l -1.5 -2.4 -1.5 2.4; l 0 10 0 2.4; l 0 -10 0 -2.4");

    l.group("Netzwerk", Telecom);
    for (k, n, t) in [
        ("n.router", "Router", "Router"),
        ("n.switch", "Switch", "Switch"),
        ("n.patch", "Patchpanel", "Patch"),
        ("n.fw", "Firewall", "FW"),
        ("n.nas", "Server / NAS", "Server"),
        ("n.ap", "WLAN-Zugangspunkt", "WLAN"),
        ("n.pc", "Arbeitsplatz", "PC"),
        ("n.ha", "Smart-Home-Zentrale", "Home"),
        ("n.oto", "Glasfaserdose OTO", "OTO"),
        ("n.cam", "Kamera", "Kamera"),
    ] {
        l.add(k, n, "", -1.0, false, format!("r -10 -5 10 5; t 0 0 3 {t}"));
    }
}

static LIB: LazyLock<Vec<Def>> = LazyLock::new(|| {
    let mut l = Lib::default();
    croatia::plan(&mut l);
    plan(&mut l);
    schema(&mut l);
    l.v
});
static KEYS: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| LIB.iter().enumerate().map(|(i, d)| (d.key, i)).collect());

pub fn all() -> &'static [Def] {
    &LIB
}

pub fn get(key: &str) -> Option<&'static Def> {
    KEYS.get(key).map(|i| &LIB[*i])
}

impl Def {
    /// Name im Ausdruck und in der Auswahl.
    pub fn title(&self, n: Norm) -> &'static str {
        if n == Norm::Croatian { croatia::name(self.key).unwrap_or(self.name) } else { self.name }
    }
    /// Vorgabe der Beschriftung, ohne Schweizer Kürzel in Kroatien.
    pub fn label_in(&self, n: Norm) -> &'static str {
        match self.label {
            l if n == Norm::Swiss => l,
            "13" => "",
            "T13" => "šuko",
            "C13" => "B16",
            "C13 30mA" => "B16 30mA",
            "Typ 2" => "Tip 2",
            "HAK" => "GKO",
            "BMZ" => "VDC",
            "EMZ" => "PPC",
            "HPA" => "GIP",
            l => l,
        }
    }
    pub fn group_in(&self, n: Norm) -> &'static str {
        n.word(self.group)
    }
    /// Gehört zur Auswahl dieser Norm.
    pub fn used(&self, n: Norm) -> bool {
        if n == Norm::Croatian { croatia::name(self.key).is_some() } else { !self.hr }
    }
}

/// Symbole einer Norm für Plan oder Schema.
pub fn library(n: Norm, schema: bool) -> impl Iterator<Item = &'static Def> {
    LIB.iter().filter(move |d| d.schema == schema && d.used(n))
}

/// Gruppen in der Reihenfolge der Bibliothek.
pub fn groups(n: Norm, schema: bool) -> Vec<&'static str> {
    let mut v: Vec<&str> = Vec::new();
    for d in library(n, schema) {
        let g = d.group_in(n);
        if !v.contains(&g) {
            v.push(g);
        }
    }
    v
}

/// Suche nach Wörtern in Name (deutsch und kroatisch), Gruppe und Beschriftung.
pub fn matches(d: &Def, words: &str) -> bool {
    let hr = croatia::name(d.key).unwrap_or("");
    let hay = format!("{} {hr} {} {} {}", d.name, d.group, d.label, d.key).to_lowercase();
    let plain = |t: &str| t.chars().map(|c| match c { 'č' | 'ć' => 'c', 'š' => 's', 'ž' => 'z', 'đ' => 'd', c => c }).collect::<String>();
    // auch ohne Häkchen auf einer deutschen Tastatur
    let hay = format!("{hay} {}", plain(&hay));
    words.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}
