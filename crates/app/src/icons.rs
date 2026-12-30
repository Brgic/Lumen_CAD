//! Die Liniensymbole der Android-App, 24 × 24, direkt gezeichnet und damit auf jedem Bildschirm scharf.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;

pub const DISTANCE: &str = "M4,17 L20,7 M2.5,14.5 L5.5,19.5 M18.5,4.5 L21.5,9.5";
pub const FIT: &str = "M4,9 V4 H9 M15,4 H20 V9 M20,15 V20 H15 M9,20 H4 V15";
pub const SNAP: &str = "M6,4 V12 A6,6 0 0 0 18,12 V4 M6,8 H10 M14,8 H18 M10,4 V12 A2,2 0 0 0 14,12 V4 M6,4 H10 M14,4 H18";
pub const ORTHO: &str = "M5,4 V19 H20 M5,13 H11 V19";
pub const LAYERS: &str = "M12,3.5 L21,8.5 L12,13.5 L3,8.5 Z M3.5,12.5 L12,17 L20.5,12.5 M3.5,16.5 L12,21 L20.5,16.5";
pub const LIST: &str = "M4,6 H5 M9,6 H20 M4,12 H5 M9,12 H20 M4,18 H5 M9,18 H20";
pub const MORE: &str = "M12,5 v.01 M12,12 v.01 M12,19 v.01";
pub const OPEN: &str = "M3,19 V5 H9 L11,7.5 H20 V10.5 M3,19 L6,10.5 H22 L19,19 Z";
pub const UNDO: &str = "M8,5 L4,9 L8,13 M4,9 H14 A5.5,5.5 0 0 1 14,20 H9";
pub const SHEET: &str = "M6,3 H14 L19,8 V21 H6 Z M14,3 V8 H19";
pub const EYE: &str = "M2.5,12 C6,6 18,6 21.5,12 C18,18 6,18 2.5,12 Z M12,9 A3,3 0 1 0 12,15 A3,3 0 1 0 12,9";

fn numbers(s: &str) -> Vec<f32> {
    s.split([',', ' ']).filter_map(|n| n.parse().ok()).collect()
}

/// Bogen nach SVG-Regel in Punkte zerlegt.
fn arc(from: Pos2, r: f32, large: bool, sweep: bool, to: Pos2, out: &mut Vec<Pos2>) {
    let mid = from + (to - from) / 2.0;
    let half = (to - from).length() / 2.0;
    let h = (r * r - half * half).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let d = (to - from) / (2.0 * half.max(1e-6));
    let c = mid + vec2(-d.y, d.x) * h;
    let (a, b) = ((from - c).angle(), (to - c).angle());
    let w = if sweep { (b - a).rem_euclid(TAU) } else { -(a - b).rem_euclid(TAU) };
    out.extend((1..=16).map(|i| c + egui_vec(a + w * i as f32 / 16.0) * (from - c).length()));
}

fn egui_vec(a: f32) -> eframe::egui::Vec2 {
    vec2(a.cos(), a.sin())
}

pub fn draw(p: &Painter, rect: Rect, path: &str, color: Color32) {
    let k = rect.width() / 24.0;
    let stroke = Stroke::new(1.8 * k, color);
    let mut lines: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let mut at = Pos2::ZERO;
    let mut rest = path;
    while let Some(c) = rest.chars().next() {
        let end = rest[1..].find(|c: char| c.is_ascii_alphabetic()).map_or(rest.len(), |i| i + 1);
        let n = numbers(&rest[1..end]);
        if c == 'M' {
            at = pos2(n[0], n[1]);
            lines.push((vec![at], false));
        }
        if let Some((l, closed)) = lines.last_mut() {
            match c {
                'L' => l.push(pos2(n[0], n[1])),
                'H' => l.push(pos2(n[0], at.y)),
                'V' => l.push(pos2(at.x, n[0])),
                'A' => arc(at, n[0], n[3] != 0.0, n[4] != 0.0, pos2(n[5], n[6]), l),
                'C' => {
                    let q = [at, pos2(n[0], n[1]), pos2(n[2], n[3]), pos2(n[4], n[5])];
                    l.extend((1..=12).map(|i| {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        let v = q[0].to_vec2() * (u * u * u) + q[1].to_vec2() * (3.0 * u * u * t) + q[2].to_vec2() * (3.0 * u * t * t) + q[3].to_vec2() * (t * t * t);
                        v.to_pos2()
                    }));
                }
                'Z' => *closed = true,
                _ => {}
            }
            at = *l.last().unwrap();
        }
        rest = rest[end..].trim_start();
    }
    for (l, closed) in lines {
        let l: Vec<Pos2> = l.into_iter().map(|q| rect.min + q.to_vec2() * k).collect();
        // Runde Enden
        for q in [l[0], l[l.len() - 1]] {
            p.circle_filled(q, stroke.width / if l.len() == 1 { 1.5 } else { 2.0 }, color);
        }
        if closed {
            p.add(Shape::closed_line(l, stroke));
        } else if l.len() > 1 {
            p.add(Shape::line(l, stroke));
        }
    }
}

pub const SELECT: &str = "M6,3 L19,11 L13,12.5 L16,19 L13.5,20 L10.5,13.5 L6,17.5 Z";
pub const WIRE: &str = "M4,18 C8,4 15,22 20,7 M9,11 L12,15";
pub const WALL: &str = "M4,6 H20 V11 H9 V20 H4 Z";
pub const ROOM: &str = "M4,5 H20 V19 H4 Z M7,8 H17 V16 H7 Z";
pub const DOOR: &str = "M3,19 H7 M7,19 V6 A13,13 0 0 1 20,19 M20,19 H21";
pub const WINDOW: &str = "M3,9 H21 V15 H3 Z M3,12 H21";
pub const TEXT_T: &str = "M5,7 V5 H19 V7 M12,5 V19 M9,19 H15";
pub const ARRAY: &str = "M4,4 H20 V20 H4 Z M8.5,8.5 v.01 M15.5,8.5 v.01 M8.5,15.5 v.01 M15.5,15.5 v.01";
pub const LINE: &str = "M5,19 L19,5";
pub const CIRCLE: &str = "M12,4 A8,8 0 1 0 12,20 A8,8 0 1 0 12,4";
pub const SAVE: &str = "M5,4 H16 L20,8 V20 H5 Z M8,4 V9 H15 V4 M8,20 V14 H17 V20";
pub const REDO: &str = "M16,5 L20,9 L16,13 M20,9 H10 A5.5,5.5 0 0 0 10,20 H15";
pub const EXPORT: &str = "M12,15 V3 M8,7 L12,3 L16,7 M5,13 V20 H19 V13";
pub const NEW: &str = "M6,3 H14 L19,8 V21 H6 Z M12.5,11 V17 M9.5,14 H15.5";
pub const PERSON: &str = "M12,4 A4,4 0 1 0 12,12 A4,4 0 1 0 12,4 M4.5,20 C5,14 19,14 19.5,20";
pub const MOON: &str = "M19,14.5 A8,8 0 1 1 10,5 A6.5,6.5 0 0 0 19,14.5";
pub const PLUS: &str = "M12,5 V19 M5,12 H19";
pub const GEAR: &str = "M4,7 H13 M17,7 H20 M15,5 V9 M4,12 H7 M11,12 H20 M9,10 V14 M4,17 H15 M19,17 H20 M17,15 V19";
pub const STAR: &str = "M12,3.5 L14.6,9 L20.5,9.7 L16.1,13.8 L17.3,19.7 L12,16.7 L6.7,19.7 L7.9,13.8 L3.5,9.7 L9.4,9 Z";
