//! Kroatische Darstellung: Symbole nach dem Muster eines kroatischen Projekts, Namen und Wörter für den Ausdruck.

use crate::model::Trade;
use crate::symbols::Lib;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Utičnica: Rücken an der Wand, Schale in den Raum.
const CUP: &str = "l 0 0 0 1.1; l -1.3 1.1 1.3 1.1; a 0 2.4 1.3 180 360;";
const SURFACE: &str = "l -1.3 2.4 1.3 2.4;";
const THREE: &str = "l -.95 .25 0 1.1 .95 .25;";
/// Prekidač: kleiner Kreis mit steilem Arm und Haken.
const O: &str = "c 0 0 .6;";
const UP: &str = "l .25 .54 1.2 2.6 1.75 2.35;";
const UP_L: &str = "l -.25 .54 -1.2 2.6 -1.75 2.35;";
const DOWN: &str = "l -.25 -.54 -1.2 -2.6 -1.75 -2.35;";
const DOWN_R: &str = "l .25 -.54 1.2 -2.6 1.75 -2.35;";

pub(crate) fn plan(l: &mut Lib) {
    use Trade::*;
    let cat = |p: &[&str]| p.concat();
    l.hr = true;
    l.group("Utičnice", Power);
    l.add("h.suko", "Steckdose Schuko UP", "", 0.3, true, CUP);
    l.add("h.sukov", "Steckdose Schuko aussen", "", 1.1, true, cat(&[CUP, SURFACE]));
    l.add("h.tropol", "Steckdose 3-phasig UP", "", 0.5, true, cat(&[CUP, THREE]));
    l.add("h.tropoln", "Steckdose 3-phasig AP", "", 1.1, true, cat(&[CUP, THREE, SURFACE]));
    l.add("h.cee16", "Steckdose CEE 16 A", "CEE16", 1.1, true, cat(&[CUP, THREE, SURFACE]));
    l.add("h.cee32", "Steckdose CEE 32 A", "CEE32", 1.1, true, cat(&[CUP, THREE, SURFACE]));
    l.add("h.ut0", "Steckdose ohne Schutzkontakt", "", 0.3, true, "l 0 0 0 1.1; a 0 2.4 1.3 180 360");
    l.add("h.izvod", "Anschluss allgemein", "", 0.3, false, "c 0 0 .6; l .6 0 3.4 0; C 3.4 0 .2; l -.6 0 -.9 .35 -1.3 .35 -1.7 -.35 -2.1 -.35 -2.5 0 -3.1 0");

    l.group("Prekidači i tipkala", Light);
    l.add("h.prek", "Schalter einfach UP", "", 1.1, true, cat(&[O, UP]));
    // Zweiter Haken wie beim Storenschalter, darum mit Text
    l.add("h.prek2", "Schalter 2-polig", "2p", 1.1, true, cat(&[O, UP, "l .98 2.12 1.53 1.87"]));
    l.add("h.prek3", "Schalter 3-polig", "3p", 1.1, true, cat(&[O, UP, "l .98 2.12 1.53 1.87; l .76 1.64 1.31 1.39"]));
    l.add("h.serij", "Serieschalter", "", 1.1, true, cat(&[O, UP, UP_L]));
    l.add("h.izmj", "Wechselschalter", "", 1.1, true, cat(&[O, UP, DOWN])).bbox.y0 = -0.6;
    l.add("h.grup", "Gruppenschalter", "", 1.1, true, cat(&[O, UP, "l -.25 .54 -1.2 2.6 -.65 2.85"]));
    l.add("h.kriz", "Kreuzschalter", "", 1.1, true, cat(&[O, UP, UP_L, DOWN, DOWN_R])).bbox.y0 = -0.6;
    l.add("h.rolet", "Storenschalter", "", 1.1, true, cat(&[O, UP, "l .98 2.12 1.53 1.87"]));
    l.add("h.tipk", "Taster allgemein", "", 1.1, true, "c 0 0 1.25; c 0 0 .35");
    l.add("h.tipkst", "Taster Treppenlicht", "", 1.1, true, "r -1.6 -1.3 1.6 1.3; C 0 0 .8; l -1.6 -1.3 1.6 1.3; l -1.6 1.3 1.6 -1.3");
    l.add("h.ic", "Bewegungsmelder IR", "", 2.2, true, "r -1.3 0 1.3 2.4; t 0 1.2 1 IC; l 1.3 1.6 3.1 2.5; l 1.3 2.1 2.9 2.9");
    l.add("h.isklop", "Taster Not-Aus", "", 1.1, true, "r -1.2 -1.2 1.2 1.2; P -1.2 -1.2 0 0 -1.2 1.2; P 1.2 -1.2 0 0 1.2 1.2").trade = Emergency;
    l.add("h.tablo", "Lichttableau", "", 1.5, true, "r -1.7 0 1.7 2.2; C -.95 .55 .3; l -.95 .55 -.35 1.75 -.05 1.6; C .45 .55 .3; l .45 .55 1.05 1.75 1.35 1.6");

    l.group("Rasvjeta", Light);
    l.add("h.plafon", "Deckenleuchte IP65", "", -1.0, false, "c 0 0 1.5; l -1.06 -1.06 1.06 1.06; l -1.06 1.06 1.06 -1.06");
    l.add("h.visil", "Pendelleuchte", "", -1.0, false, "r -1.9 -1.9 1.9 1.9; l -.95 -1.9 -.95 1.9; l .95 -1.9 .95 1.9; l -1.9 -.95 1.9 -.95; l -1.9 .95 1.9 .95");
    l.add("h.blag", "Leuchte Esszimmer", "", -1.0, false, "r -2.3 -2.3 2.3 2.3; R -1.4 -1.4 -.7 1.4; R .7 -1.4 1.4 1.4; R -.7 .7 .7 1.4; R -.7 -1.4 .7 -.7");
    l.add("h.zid", "Wandlampe, Anschluss", "", 2.0, true, "l 0 0 0 2.8; l -1.3 1.5 1.3 4.1; l -1.3 4.1 1.3 1.5");
    l.add("h.hodnik", "Leuchte Korridor", "", -1.0, false, "c 0 0 1.25; C 0 0 .75; l -.88 -.88 .88 .88; l -.88 .88 .88 -.88");
    l.add("h.stub", "Leuchte Treppenhaus", "", -1.0, false, "c 0 0 1.4; c 0 0 1.25; c 0 0 1.1; c 0 0 .95; l -1.4 .3 1.4 .3; l -1.4 -.3 1.4 -.3; l .3 -.95 .3 .95; l -.3 -.95 -.3 .95");
    l.add("h.wc", "Leuchte WC", "", 2.0, false, "a -1.15 0 1.25 40 320; a 1.15 0 1.25 -140 140; l -.19 .8 .19 .8; l -.19 -.8 .19 -.8; C -1.15 0 .75; C 1.15 0 .75").r = 0.0;
    l.add("h.garaza", "Leuchte Garage IP65", "", -1.0, false, "r -7.5 -.9 7.5 .9; l -7 .3 7 .3; l -7 -.3 7 -.3; R -7.5 -.9 -7 .9; R 7 -.9 7.5 .9").r = 0.0;
    l.add("h.fluo", "Leuchte für Leuchtstoffröhre", "", -1.0, false, "l -2.4 .8 2.4 .8; l -2.4 -.8 2.4 -.8; a 2.4 0 .8 -90 90; a -2.4 0 .8 90 270; l -2.6 -.45 -1.7 .45; l -2.6 .45 -1.7 -.45");
    l.add("h.panik", "Notleuchte", "", 2.2, false, "r -1.8 -.55 1.8 .55; l -1.4 0 1.4 0").trade = Emergency;

    l.group("Razdjelnici i kutije", Power);
    l.add("h.razd", "Verteiler", "GR", 1.5, true, "r -3.5 0 3.5 1.4; P -3.5 1.4 3.5 1.4 3.5 0").r = 0.0;
    l.add("h.gko", "Gebäudeanschlusskasten GKO", "", 1.0, true, "r -2.7 0 2.7 4.4; t 0 2.2 1.3 GKO").r = 0.0;
    l.add("h.gore", "Leitung nach oben", "", -1.0, false, "c 0 0 .3; l -1.9 -2.2 1.5 1.75; P 2.1 2.45 .95 1.6 1.6 1.05").trade = Light;
    l.add("h.dolje", "Leitung nach unten", "", -1.0, false, "c 0 0 .3; l 1.9 2.2 -1.5 -1.75; P -2.1 -2.45 -.95 -1.6 -1.6 -1.05").trade = Light;
    l.add("h.vent", "Abluftventilator", "", 2.2, false, "c 0 0 1.6; l -.55 .6 0 -.6 .55 .6");

    let ticks: String = (0..7).map(|i| -3.0 + i as f64).map(|x| format!("l {x} 1.4 {x} 2.1;")).collect();
    l.add("h.glraz", "Hauptverteiler", "GRO", 1.5, true, format!("R -3.5 0 3.5 1.4; {ticks}")).r = 0.0;
    l.add("h.katraz", "Etagenverteiler", "", 1.5, true, format!("r -3.5 0 3.5 1.4; P -3.5 0 3.5 1.4 3.5 0; {ticks}")).r = 0.0;
    l.add("h.oklraz", "Verteiler gekapselt", "", 1.5, true, format!("r -3.5 0 3.5 1.4; {ticks}")).r = 0.0;
    l.add("h.kpo", "Hausanschlusskasten", "KPO", 1.0, true, "r -1.6 0 1.6 2.8; l 0 0 0 3.6").r = 0.0;
    l.add("h.osig", "Sicherung", "", 1.5, false, "r -.55 -1.4 .55 1.4; l 0 -2.2 0 2.2").r = 0.0;
    l.add("h.osig3", "Sicherung 3-phasig", "", 1.5, false, "r -.55 -1.4 .55 1.4; l 0 -2.2 0 2.2; l -1.1 .4 1.1 .4; l -1.1 0 1.1 0; l -1.1 -.4 1.1 -.4").r = 0.0;
    l.add("h.stubaut", "Treppenlichtautomat", "", 1.5, true, "r -1.4 0 1.4 2.8; t 0 1.4 1.7 t; l 0 2.8 0 3.6").trade = Light;
    l.add("h.uvod", "Kabelendverschluss", "", -1.0, false, "l 0 -2 0 2; P -.7 .35 .7 .35 .61 0 .35 -.26 0 -.35 -.35 -.26 -.61 0").r = 0.0;

    l.group("Telekomunikacije i TV", Telecom);
    l.add("h.rj45", "Netzwerkdose RJ45", "", 0.3, true, "r -1.2 0 1.2 2.4; t 0 1.2 1.3 L").r = 0.0;
    l.add("h.tel", "Telefondose UP", "", 0.3, true, "l 0 0 0 1; l -1.3 2 -1.3 1 1.3 1 1.3 2");
    l.add("h.rtv", "TV-Dose UP", "", 0.3, true, "l 0 0 0 1; l -1.3 2.3 -1.3 1 1.3 1 1.3 2.3; l -.95 2.3 -.95 1.35 .95 1.35 .95 2.3").trade = Tv;
    l.add("h.tvset", "TV-Kombination Schuko + RJ45", "", 0.3, true, "r -3.6 0 3.6 3.9; r -2.8 .75 -.4 3.15; t -1.6 1.95 1.2 L; l 1.6 .7 1.6 1.5; l .4 1.5 2.8 1.5; a 1.6 2.7 1.2 180 360").r = 0.0;
    l.add(
        "h.tvset3",
        "TV-Kombination 2× Schuko + 3× RJ45",
        "",
        0.3,
        true,
        "r -8 0 8 3.9; l -6.2 .7 -6.2 1.5; l -7.4 1.5 -5 1.5; a -6.2 2.7 1.2 180 360; l -1.6 .7 -1.6 1.5; l -2.8 1.5 -.4 1.5; a -1.6 2.7 1.2 180 360; \
         r -.1 .75 2.3 3.15; t 1.1 1.95 1.2 L; r 2.6 .75 5 3.15; t 3.8 1.95 1.2 L; r 5.3 .75 7.7 3.15; t 6.5 1.95 1.2 L",
    )
    .r = 0.0;
    l.add("h.tkr", "Telefonverteiler", "", 1.5, true, "r -2.7 0 2.7 1.7; t 0 .85 1.1 TK").r = 0.0;
    l.add("h.rtvr", "TV-Verteiler", "RTV", 1.5, true, "r -3.5 0 3.5 1.4; P -3.5 0 3.5 1.4 -3.5 1.4").r = 0.0;

    l.add("h.telap", "Telefonapparat", "", 1.1, true, "r -1.3 0 1.3 2.6; t 0 1.3 1.6 T").r = 0.0;
    l.add("h.telc", "Telefonzentrale", "", 1.5, true, "r -2.2 0 2.2 1.9; t 0 .95 1.2 TkC").r = 0.0;
    for (k, n, h, p) in [
        ("h.antkraj", "Antennendose Enddose", 0.3, "c 0 .9 .9; C 0 .9 .3; l 0 1.8 0 2.6"),
        ("h.antprol", "Antennendose Durchgang", 0.3, "c 0 0 .9; C 0 0 .3; l 0 .9 0 1.9; l 0 -.9 0 -1.9"),
        ("h.antst", "Stabantenne", -1.0, "l 0 0 0 4; l -.6 3.2 0 4 .6 3.2"),
        ("h.tvant", "TV- / UKW-Antenne", -1.0, "l 0 0 0 3; l -2 3 2 3"),
        ("h.antpoj", "Antennenverstärker", 1.5, "r -1.1 -1.6 1.1 1.6; t 0 0 1.8 V; l 0 1.6 0 2.4; l 0 -1.6 0 -2.4"),
        ("h.antsk", "Antennenweiche / Filter", 1.5, "r -1.2 -1.2 1.2 1.2; t 0 0 1.6 Y; l -2 0 -1.2 0; l 1.2 0 2 0; l 0 -1.2 0 -2"),
    ] {
        l.add(k, n, "", h, k == "h.antkraj", p).trade = Tv;
    }

    l.group("Portafon i sigurnost", Bell);
    l.add("h.parl", "Gegensprechstelle", "", 1.4, true, "r -1.1 0 1.1 4; c 0 1.1 .7; c 0 2.9 .7; l 1.1 3.1 1.8 3.1; a 1.8 2.7 .4 -90 90; l 1.8 2.3 1.1 2.3").r = 0.0;
    l.add("h.rucni", "Handfeuermelder", "", 1.4, true, "r -1.2 -1.2 1.2 1.2; c 0 0 .35").trade = Fire;
    l.add("h.autom", "Brandmelder automatisch", "", -1.0, false, "c 0 0 1.5; c 0 0 .6").trade = Fire;

    l.add("h.zujalo", "Summer", "", 2.2, true, "l -1.7 0 -.4 0 -.4 .75; l .4 .75 .4 0 1.7 0; a 0 2 1.3 180 360; l -1.3 2 1.3 2").r = 0.0;
    l.add("h.pozkup", "Rufelement Bad", "", 1.1, true, "c 0 0 1.3; c 0 0 .7; l -1.3 0 -.7 0; l .7 0 1.3 0");
    l.add("h.razrj", "Abstelltaster Ruf", "", 1.1, true, "c 0 0 1.3; C 0 0 1");
    l.add("h.trafo", "Netztransformator", "", 1.5, true, "r -1.4 0 1.4 2.8; t 0 1.4 1.3 TR").r = 0.0;

    l.group("Gromobran i uzemljenje", Earth);
    l.add("h.kip", "Potenzialausgleich, Kasten", "", 0.5, true, "r -1.4 0 1.4 2.8; P -1.1 1.55 1.1 1.55 0 .2; l -1.4 1.55 1.4 1.55; l 0 1.55 0 2.8").r = 0.0;
    let mut dashed = String::from("c 0 0 .5;");
    for i in 0..9 {
        // Strich für Strich, denn Symbole kennen keine Strichelung; in der Mitte sitzt die Messstelle
        let (a, b) = (0.45 + i as f64 * 0.55, 0.8 + i as f64 * 0.55);
        dashed += &format!("l {a} {a} {b} {b};");
    }
    l.add("h.gromm", "Blitzableitung mit Messstelle", "", 0.0, false, dashed + "l 2 2.2 2.9 2.4; l 2.3 2.75 3.2 2.95; P 6.2 6.2 4.7 5.4 5.4 4.7");
    l.add("h.grom", "Blitzableitung ohne Messstelle", "", 0.0, false, "c 0 0 .5; l .35 .35 4 4; l 2.9 3.6 3.6 2.9; P 5 5 3.5 4.2 4.2 3.5");
    l.add("h.mjer", "Messstelle Blitzschutz", "", 1.7, true, "r -1.4 -2.6 1.4 2.6; r -1.25 -2.45 1.25 2.45; c 0 1.15 .9; c 0 -1.15 .9");

    l.add("h.motka", "Fangstange", "", -1.0, false, "C 0 0 .55; l -1.5 0 1.5 0; l 0 0 0 1.5");
    l.add("h.nosac", "Leitungshalter Blitzschutz", "", -1.0, false, "C 0 0 .35");
    l.add("h.cijev", "Rohrerder", "", -1.0, false, "c 0 0 .8; c 0 0 .45");
    l.add("h.ploc", "Plattenerder", "", -1.0, false, "r -1.3 -1.3 1.3 1.3");
    l.add("h.rast", "Trennstelle", "", 1.7, false, "l -2.6 0 -1 0; l 1 0 2.6 0; c -.5 0 .5; c .5 0 .5").r = 0.0;
    l.add("h.oluk", "Fallrohr", "", -1.0, false, "c 0 0 .8");

    l.group("Uređaji", Power);
    for (k, n, h, p) in [
        ("h.sted", "Kochherd / Kochfeld", 0.5, "r -1.9 -1.9 1.9 1.9; C 0 .95 .42; C -1 -.95 .42; C 1 -.95 .42"),
        ("h.hlad", "Kühlschrank", 0.5, "r -1.9 -1.9 1.9 1.9; l -1.9 .7 1.9 .7; C 0 1.3 .4"),
        ("h.prub", "Waschmaschine", 1.1, "r -1.9 -1.9 1.9 1.9; c 0 0 1.45; C 0 0 .45"),
        ("h.bojl", "Boiler", 1.6, "c 0 0 1.9; C 0 0 .5; l 1.9 0 2.9 0; l 2.4 -.5 2.4 .5"),
        ("h.dizalo", "Aufzug", 1.1, "r -1.9 -1.9 1.9 1.9; l -1.9 -1.9 1.9 1.9; l -1.9 1.9 1.9 -1.9; l -2.4 -1.6 -2.4 1.6"),
    ] {
        l.add(k, n, "", h, true, p);
    }
    for (k, n, t, h) in [
        ("h.pecn", "Backofen", "PE", 0.5),
        ("h.napa", "Dunstabzug", "NA", 2.0),
        ("h.ppos", "Geschirrspüler", "PP", 0.5),
        ("h.sus", "Tumbler", "SU", 1.1),
        ("h.klima", "Klimagerät", "KL", 2.2),
        ("h.punj", "Ladestation Elektroauto", "EV", 1.2),
        ("h.izmjen", "PV-Wechselrichter", "FN", 1.5),
    ] {
        l.add(k, n, "", h, true, format!("r -2.4 -2.4 2.4 2.4; t 0 0 1.8 {t}"));
    }
    l.group("Grijanje", Heating);
    l.add("h.grij", "Elektroheizung", "", 0.5, true, "r -2.4 0 2.4 1.6; l -1.8 0 -1.8 1.6; l -1.2 0 -1.2 1.6; l -.6 0 -.6 1.6; l 0 0 0 1.6; l .6 0 .6 1.6; l 1.2 0 1.2 1.6; l 1.8 0 1.8 1.6").r = 0.0;
    for (k, n, t, h) in [
        ("h.dt", "Wärmepumpe", "DT", 0.5),
        ("h.kotao", "Heizkessel", "KO", 0.5),
        ("h.reg", "Heizungsregler", "RE", 1.5),
        ("h.podno", "Verteiler Bodenheizung", "RP", 0.5),
    ] {
        l.add(k, n, "", h, true, format!("r -2.4 -2.4 2.4 2.4; t 0 0 1.8 {t}"));
    }
    l.hr = false;
}

/// Schweizer Symbol ↔ kroatisches Gegenstück. Beim Zurückwechseln gilt der erste Eintrag.
pub const PAIRS: &[(&str, &str)] = &[
    ("t13", "h.suko"),
    ("st", "h.suko"),
    ("t13s", "h.suko"),
    ("t13fuss", "h.suko"),
    ("t23", "h.suko"),
    ("t13fi", "h.suko"),
    ("t13nup", "h.sukov"),
    ("t15", "h.tropol"),
    ("t25", "h.tropol"),
    ("cee16", "h.cee16"),
    ("cee32", "h.cee32"),
    ("sch0", "h.prek"),
    ("sch0l", "h.prek"),
    ("sch0-2", "h.prek2"),
    ("sch0-3", "h.prek3"),
    ("sch3l", "h.izmj"),
    ("t13usb", "h.suko"),
    ("t13decke", "h.suko"),
    ("sch1", "h.serij"),
    ("sch3", "h.izmj"),
    ("sch6", "h.kriz"),
    ("storen", "h.rolet"),
    ("taster", "h.tipk"),
    ("tasterl", "h.tipkst"),
    ("bwm", "h.ic"),
    ("wandlampe", "h.zid"),
    ("pendel", "h.visil"),
    ("aussen", "h.plafon"),
    ("not", "h.panik"),
    ("uv", "h.razd"),
    ("hak", "h.gko"),
    ("auf", "h.gore"),
    ("ab", "h.dolje"),
    ("lueft", "h.vent"),
    ("rj45", "h.rj45"),
    ("rj45-2", "h.rj45"),
    ("tel", "h.tel"),
    ("tv", "h.rtv"),
    ("zv", "h.tkr"),
    ("sprechi", "h.parl"),
    ("handfeuer", "h.rucni"),
    ("rauch", "h.autom"),
    ("pa", "h.kip"),
    ("herd", "h.sted"),
    ("backofen", "h.pecn"),
    ("dab", "h.napa"),
    ("ks", "h.hlad"),
    ("gs", "h.ppos"),
    ("wm", "h.prub"),
    ("tu", "h.sus"),
    ("boiler", "h.bojl"),
    ("klima", "h.klima"),
    ("wallbox", "h.punj"),
    ("wr", "h.izmjen"),
    ("wp", "h.dt"),
    ("kessel", "h.kotao"),
    ("hreg", "h.reg"),
    ("fbh", "h.podno"),
];

/// Schweizer Kombinationen werden zu einem Symbol und, wenn genannt, einem zweiten daneben.
pub const SPLIT: &[(&str, &str, &str)] = &[
    ("k0", "h.prek", "h.suko"),
    ("k0-2", "h.prek", "h.suko"),
    ("k3", "h.izmj", "h.suko"),
    ("k3-2", "h.izmj", "h.suko"),
    ("k00", "h.serij", ""),
    ("k33", "h.izmj", "h.izmj"),
];

/// Kroatische Namen. Schweizer Symbole ohne nationale Eigenheit stehen auch hier und bleiben so wählbar.
const NAMES: &[(&str, &str)] = &[
    ("h.suko", "šuko utičnica p/ž"),
    ("h.sukov", "šuko utičnica vanjska"),
    ("h.tropol", "tropolna utičnica p/ž"),
    ("h.tropoln", "tropolna utičnica n/ž"),
    ("h.cee16", "CEE utičnica 16 A"),
    ("h.cee32", "CEE utičnica 32 A"),
    ("h.izvod", "izvod općenito"),
    ("h.prek", "prekidač obični p/ž"),
    ("h.serij", "serijski prekidač"),
    ("h.izmj", "izmjenični prekidač"),
    ("h.kriz", "križni prekidač"),
    ("h.rolet", "podizač roleti"),
    ("h.tipk", "tipkalo općenito"),
    ("h.tipkst", "tipkalo stubišne rasvjete"),
    ("h.ic", "IC senzor"),
    ("h.isklop", "tipkalo isklopa"),
    ("h.tablo", "tablo rasvjete"),
    ("h.plafon", "plafonjera IP65"),
    ("h.visil", "visilica, rasvjetno tijelo"),
    ("h.blag", "rasvjetno tijelo blagovaonica"),
    ("h.zid", "izvod rasvjete zid"),
    ("h.hodnik", "svjetiljka u hodnicima"),
    ("h.stub", "stubišna rasvjeta"),
    ("h.wc", "rasvjeta WC"),
    ("h.garaza", "rasvjeta u garaži IP65"),
    ("h.panik", "panik rasvjeta"),
    ("h.razd", "razdjelnik"),
    ("h.gko", "GKO ormar"),
    ("h.gore", "prodor gore"),
    ("h.dolje", "prodor dolje"),
    ("h.vent", "odsisni ventilator"),
    ("h.rj45", "računalna utičnica RJ45"),
    ("h.tel", "telefonska utičnica p/ž"),
    ("h.rtv", "RTV utičnica p/ž"),
    ("h.tvset", "kombinacija TV: šuko + RJ45"),
    ("h.tvset3", "kombinacija TV: 2× šuko + 3× RJ45"),
    ("h.tkr", "telefonski razdjelnik"),
    ("h.rtvr", "R-TV razdjelnik"),
    ("h.parl", "parlafon"),
    ("h.rucni", "ručni javljač požara"),
    ("h.autom", "automatski javljač požara"),
    ("h.kip", "kutija izjednačenja potencijala"),
    ("h.gromm", "gromobranski odvod s mjernim spojem"),
    ("h.grom", "gromobranski odvod bez mjernog spoja"),
    ("h.mjer", "mjerni spoj"),
    ("h.sted", "štednjak"),
    ("h.pecn", "pećnica"),
    ("h.napa", "napa"),
    ("h.hlad", "hladnjak"),
    ("h.ppos", "perilica posuđa"),
    ("h.prub", "perilica rublja"),
    ("h.sus", "sušilica rublja"),
    ("h.bojl", "bojler"),
    ("h.klima", "klima uređaj"),
    ("h.punj", "punionica za električna vozila"),
    ("h.izmjen", "izmjenjivač FN"),
    ("h.dt", "dizalica topline"),
    ("h.kotao", "kotao"),
    ("h.reg", "regulator grijanja"),
    ("h.podno", "razdjelnik podnog grijanja"),
    // weitere Zeichen nach „Elektrotehnički simboli“, Tehnička enciklopedija (LZMK)
    ("h.ut0", "utičnica bez zaštitnog kontakta"),
    ("h.prek2", "dvopolni prekidač"),
    ("h.prek3", "tropolni prekidač"),
    ("h.grup", "grupni prekidač"),
    ("h.fluo", "fluo svjetiljka, opći simbol"),
    ("h.glraz", "glavni razdjelnik"),
    ("h.katraz", "katni razdjelnik p/ž"),
    ("h.oklraz", "oklopljeni razdjelnik"),
    ("h.kpo", "kućni priključni ormarić"),
    ("h.osig", "osigurač"),
    ("h.osig3", "osigurač trofazni"),
    ("h.stubaut", "stubišni automat"),
    ("h.uvod", "kabelska uvodnica"),
    ("h.telap", "telefonski aparat"),
    ("h.telc", "telefonska centrala"),
    ("h.antkraj", "antenska utičnica krajnja"),
    ("h.antprol", "antenska utičnica prolazna"),
    ("h.antst", "štap-antena"),
    ("h.tvant", "TV / UKV antena"),
    ("h.antpoj", "antensko pojačalo"),
    ("h.antsk", "antenska skretnica / filtar"),
    ("h.zujalo", "zujalo"),
    ("h.pozkup", "pozivni element kupaonica"),
    ("h.razrj", "razrješni element"),
    ("h.trafo", "mrežni transformator"),
    ("h.motka", "gromobranska motka"),
    ("h.nosac", "držač voda gromobrana"),
    ("h.cijev", "cijevni uzemljivač"),
    ("h.ploc", "pločasti uzemljivač"),
    ("h.rast", "rastavna spojnica"),
    ("h.oluk", "vertikalna olučna cijev"),
    ("h.dizalo", "dizalo"),
    ("h.grij", "električna grijalica"),
    // gemeinsame Symbole
    ("dimmer", "regulator svjetla"),
    ("schluessel", "prekidač s ključem"),
    ("zug", "potezni prekidač"),
    ("knx", "KNX tipkalo"),
    ("praesenz", "senzor prisutnosti, strop"),
    ("daemmer", "svjetlosni senzor"),
    ("zeit", "uklopni sat"),
    ("t13boden", "podna utičnica"),
    ("lampe", "izvod rasvjete strop"),
    ("spot", "ugradbena svjetiljka"),
    ("fl1", "fluo / LED svjetiljka 1×"),
    ("fl2", "fluo / LED svjetiljka 2×"),
    ("panel", "LED panel"),
    ("ledband", "LED traka"),
    ("spiegel", "rasvjeta ogledala"),
    ("schiene", "strujna šina s reflektorima"),
    ("strahler", "reflektor"),
    ("steh", "podna svjetiljka"),
    ("notakku", "panik rasvjeta s baterijom"),
    ("htr", "sušilo za ručnike"),
    ("tor", "pogon garažnih vrata"),
    ("akku", "baterijski spremnik"),
    ("app", "uređaj"),
    ("storenmotor", "motor rolete"),
    ("motor", "motor"),
    ("anschluss", "fiksni priključak"),
    ("pumpe", "cirkulacijska pumpa"),
    ("mischer", "miješajući ventil s pogonom"),
    ("stell", "termopogon"),
    ("faussen", "vanjski osjetnik"),
    ("fvor", "osjetnik polaza"),
    ("fboiler", "osjetnik spremnika"),
    ("fraum", "sobni osjetnik"),
    ("thermostat", "sobni termostat"),
    ("hnot", "glavni prekidač grijanja"),
    ("zaehler", "brojilo"),
    ("ssv", "odvodnik prenapona"),
    ("dwup", "zidna kutija p/ž"),
    ("dwap", "zidna kutija n/ž"),
    ("ddup", "stropna kutija p/ž"),
    ("ddap", "stropna kutija n/ž"),
    ("dabz", "razvodna kutija"),
    ("dboden", "podna kutija"),
    ("muffe", "kabelska spojnica"),
    ("durch", "prodor gore i dolje"),
    ("erde", "uzemljenje"),
    ("fe", "priključak temeljnog uzemljivača"),
    ("oto", "optička utičnica"),
    ("wlan", "WLAN pristupna točka"),
    ("hv", "komunikacijski ormar"),
    ("lsp", "zvučnik"),
    ("kamera", "kamera"),
    ("sontaster", "tipkalo zvona"),
    ("gong", "zvono"),
    ("sprecha", "vanjska jedinica portafona"),
    ("tueroeffner", "električna brava"),
    ("horn", "sirena"),
    ("bma", "vatrodojavna centrala"),
    ("pir", "protuprovalni senzor"),
    ("magnet", "magnetski kontakt"),
    ("emz", "protuprovalna centrala"),
    ("badge", "čitač kartica"),
    ("cee63", "CEE utičnica 63 A"),
    ("steamer", "parna pećnica"),
    ("wpa", "vanjska jedinica dizalice topline"),
    ("heizstab", "električni grijač"),
    ("duebel", "kuka za svjetiljku"),
    ("einlass", "ugradni ormarić"),
    ("schoner", "zaštita oplate"),
    ("dtab", "kutija na kabelskoj polici"),
    // Schema
    ("s.netzfrei", "sklopka za isključenje mreže"),
    ("s.rse", "MTU prijamnik"),
    ("s.wp", "dizalica topline"),
    ("s.ls1", "automatski osigurač 1P"),
    ("s.ls1n", "automatski osigurač 1P+N"),
    ("s.ls3", "automatski osigurač 3P"),
    ("s.ls3n", "automatski osigurač 3P+N"),
    ("s.fi2", "FID sklopka 2P"),
    ("s.fi4", "FID sklopka 4P"),
    ("s.fils", "kombinirana zaštitna sklopka 1P+N"),
    ("s.fils3", "kombinirana zaštitna sklopka 3P+N"),
    ("s.haupt", "glavna sklopka 3P"),
    ("s.leist", "prekidač snage 3P"),
    ("s.nh", "osigurač NH / D"),
    ("s.nht", "osigurač-sklopka"),
    ("s.schuetz", "sklopnik"),
    ("s.schrelais", "impulsni relej"),
    ("s.uhr", "uklopni sat"),
    ("s.trepp", "stubišni automat"),
    ("s.motorschutz", "motorna zaštitna sklopka"),
    ("s.schalter", "sklopka"),
    ("s.pfad", "broj strujnog kruga (automatski)"),
    ("s.hak", "kućni priključni ormar"),
    ("s.zaehler", "brojilo"),
    ("s.wandler", "strujni transformator"),
    ("s.trafo", "transformator"),
    ("s.netzteil", "ispravljač AC/DC"),
    ("s.wr", "izmjenjivač FN"),
    ("s.pv", "FN moduli"),
    ("s.akku", "baterijski spremnik"),
    ("s.spd", "odvodnik prenapona"),
    ("s.erde", "uzemljenje"),
    ("s.pa", "sabirnica za izjednačenje potencijala"),
    ("s.klemme", "stezaljka"),
    ("s.punkt", "spojna točka"),
    ("s.leuchte", "rasvjeta"),
    ("s.steckdose", "utičnica"),
    ("s.motor", "motor 3~"),
    ("s.motor1", "motor 1~"),
    ("s.pumpe", "pumpa"),
    ("s.heiz", "grijač"),
    ("s.app", "uređaj"),
    ("s.wallbox", "punionica za električna vozila"),
    ("s.abgang", "odlaz"),
    ("s.uv", "podrazdjelnik"),
    ("a.ls3", "automatski osigurač 3P"),
    ("a.schuetz3", "sklopnik 3P, glavni kontakti"),
    ("a.schalter3", "rastavna sklopka 3P"),
    ("a.sich3", "osigurač 3P"),
    ("a.therm3", "bimetalni relej"),
    ("a.motor", "motor 3~"),
    ("a.sich1", "osigurač 1P"),
    ("a.no", "radni kontakt (NO)"),
    ("a.nc", "mirni kontakt (NC)"),
    ("a.wechsel", "izmjenični kontakt"),
    ("a.tno", "tipkalo NO"),
    ("a.tnc", "tipkalo NC"),
    ("a.sch", "sklopka"),
    ("a.therm", "kontakt termostata"),
    ("a.spule", "svitak sklopnika"),
    ("a.spulez", "vremenski relej"),
    ("a.lampe", "signalna svjetiljka"),
    ("a.ventil", "elektromagnetski ventil"),
    ("n.router", "usmjernik"),
    ("n.switch", "preklopnik"),
    ("n.patch", "prespojni panel"),
    ("n.fw", "vatrozid"),
    ("n.nas", "poslužitelj / NAS"),
    ("n.ap", "WLAN pristupna točka"),
    ("n.pc", "radno mjesto"),
    ("n.ha", "centrala pametne kuće"),
    ("n.oto", "optička utičnica"),
    ("n.cam", "kamera"),
];

static MAP: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| NAMES.iter().copied().collect());

pub fn name(key: &str) -> Option<&'static str> {
    MAP.get(key).copied()
}

/// Deutsche Wörter im Ausdruck auf Kroatisch; Unbekanntes bleibt stehen.
pub fn word(t: &'static str) -> &'static str {
    match t {
        // Gruppen
        "Schalter und Taster" => "Prekidači i tipkala",
        "Steckdosen" => "Utičnice",
        "Leuchten" => "Rasvjeta",
        "Apparate" => "Uređaji",
        "Verteilung und Dosen" => "Razdjelnici i kutije",
        "Telematik und TV" => "Telekomunikacije i TV",
        "Sonnerie und Sicherheit" => "Portafon i sigurnost",
        "Schützen und Schalten" => "Zaštita i sklapanje",
        "Einspeisen und Messen" => "Napajanje i mjerenje",
        "Verbraucher" => "Trošila",
        "Allpolig" => "Višepolno",
        "Netzwerk" => "Mreža",
        // Gewerke
        "Grundriss" => "Tlocrt",
        "Licht" => "rasvjeta",
        "Kraft" => "jaka struja",
        "Notlicht" => "panik rasvjeta",
        "Telematik" => "telekomunikacije",
        "TV" => "RTV",
        "Sonnerie" => "portafon",
        "Brandmeldung" => "dojava požara",
        "Sicherheit" => "protuprovala",
        "Erdung" => "uzemljenje",
        "Heizung" => "Grijanje",
        "Beschriftung" => "oznake",
        // Verlegung
        "Leitung in Decke" => "vod u stropu",
        "Leitung in Boden" => "vod u podu",
        "Leitung in Hohldecke" => "vod u spuštenom stropu",
        "Leitung in Wand" => "vod u zidu",
        "Kabel auf Trasse" => "kabel na trasi",
        "Leitungstablar" => "kabelska polica",
        "Bodenkanal" => "podni kanal",
        "Brüstungskanal" => "parapetni kanal",
        // Plankopf
        "Legende" => "Legenda",
        "Adresse" => "Lokacija",
        "Inhalt" | "Planinhalt" => "Sadržaj nacrta",
        "Bauherrschaft" => "Investitor",
        "Planer" => "Projektant",
        "Gezeichnet" => "Crtao",
        "Plan-Nr." => "Broj nacrta",
        "Massstab" => "Mjerilo",
        "Blatt" => "List",
        "Format / Blatt" => "Format / list",
        // Materialliste
        "Kabel und Kanäle" => "Kabeli i kanali",
        "Leitung ohne Kabelangabe" => "Vod bez oznake kabela",
        "Stk" => "kom",
        "Blatt;Gruppe;Bezeichnung;Typ;Menge;Einheit" => "List;Grupa;Naziv;Tip;Količina;Jedinica",
        "Bezeichnung;Apparat;Typ;Schaltgruppe;Stromkreis;Höhe m;Blatt" => "Oznaka;Uređaj;Tip;Grupa sklopke;Strujni krug;Visina m;List",
        "Plan" => "Tlocrt",
        "Plankopf" => "Sastavnica",
        t => t,
    }
}
