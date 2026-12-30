//! Die Liniensymbole der Android-App, 24 × 24, direkt gezeichnet und damit auf jedem Bildschirm scharf.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;

pub const PAN: &str = "M12,3 V21 M3,12 H21 M9,6 L12,3 L15,6 M9,18 L12,21 L15,18 M6,9 L3,12 L6,15 M18,9 L21,12 L18,15";
pub const DISTANCE: &str = "M4,17 L20,7 M2.5,14.5 L5.5,19.5 M18.5,4.5 L21.5,9.5";
pub const CHAIN: &str = "M4,18 L9,8 L15,14 L20,5";
pub const AREA: &str = "M5,6 L18,4 L20,17 L7,20 Z M9,15 L15,9";
pub const ANGLE: &str = "M20,19 H4 L15,5 M12,19 A8,8 0 0 0 8.9,12.7";
pub const INFO: &str = "M12,3 A9,9 0 1 0 12,21 A9,9 0 1 0 12,3 M12,11 V16.5 M12,7.6 v.01";
pub const FIT: &str = "M4,9 V4 H9 M15,4 H20 V9 M20,15 V20 H15 M9,20 H4 V15";
pub const SNAP: &str = "M6,4 V12 A6,6 0 0 0 18,12 V4 M6,8 H10 M14,8 H18 M10,4 V12 A2,2 0 0 0 14,12 V4 M6,4 H10 M14,4 H18";
pub const ORTHO: &str = "M5,4 V19 H20 M5,13 H11 V19";
pub const LAYERS: &str = "M12,3.5 L21,8.5 L12,13.5 L3,8.5 Z M3.5,12.5 L12,17 L20.5,12.5 M3.5,16.5 L12,21 L20.5,16.5";
pub const LIST: &str = "M4,6 H5 M9,6 H20 M4,12 H5 M9,12 H20 M4,18 H5 M9,18 H20";
pub const MORE: &str = "M12,5 v.01 M12,12 v.01 M12,19 v.01";
pub const OPEN: &str = "M3,19 V5 H9 L11,7.5 H20 V10.5 M3,19 L6,10.5 H22 L19,19 Z";
pub const UNDO: &str = "M8,5 L4,9 L8,13 M4,9 H14 A5.5,5.5 0 0 1 14,20 H9";
pub const TRASH: &str = "M4,7 H20 M9,7 V4 H15 V7 M6.5,7 L7.5,20 H16.5 L17.5,7 M10.5,11 V16 M13.5,11 V16";
pub const SHEET: &str = "M6,3 H14 L19,8 V21 H6 Z M14,3 V8 H19";
pub const EYE: &str = "M2.5,12 C6,6 18,6 21.5,12 C18,18 6,18 2.5,12 Z M12,9 A3,3 0 1 0 12,15 A3,3 0 1 0 12,9";
pub const EYE_OFF: &str = "M2.5,12 C6,6 18,6 21.5,12 C18,18 6,18 2.5,12 Z M4,20 L20,4";
pub const CLOSE: &str = "M6,6 L18,18 M18,6 L6,18";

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
