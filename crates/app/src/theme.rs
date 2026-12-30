//! Farben und Schrift im Lumen-Look: dunkel, Akzent #4CC3E0.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, vec2};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0xC3, 0xE0);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x00, 0x2B, 0x35);
pub const ACTIVE: Color32 = Color32::from_rgb(0x06, 0x4E, 0x5C);
pub const ON_ACTIVE: Color32 = Color32::from_rgb(0xC0, 0xF0, 0xFF);
pub const BG: Color32 = Color32::from_rgb(0x08, 0x13, 0x15);
pub const CARD: Color32 = Color32::from_rgb(0x17, 0x1F, 0x21);
pub const CARD_HI: Color32 = Color32::from_rgb(0x23, 0x2B, 0x2E);
pub const CARD_TOP: Color32 = Color32::from_rgb(0x30, 0x38, 0x3B);
pub const TEXT: Color32 = Color32::from_rgb(0xE0, 0xEA, 0xED);
pub const DIM: Color32 = Color32::from_rgb(0xB2, 0xC4, 0xCA);
pub const FAINT: Color32 = Color32::from_rgb(0x8B, 0x9C, 0xA2);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xB8, 0x70);
/// Akzent und Hinweisfarbe auf weissem Plan.
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0x00, 0x71, 0x8A);
pub const WARN_LIGHT: Color32 = Color32::from_rgb(0xB3, 0x5A, 0x00);

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn wide(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("wide".into()))
}

pub fn setup(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, family: FontFamily, weight: f32, width: f32| {
        let mut d = FontData::from_static(lumen_arch_gpu::font::FONT);
        d.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight), (b"wdth", width)]);
        f.font_data.insert(name.into(), Arc::new(d));
        f.families.insert(family, vec![name.into()]);
    };
    add("regular", FontFamily::Proportional, 400.0, 100.0);
    add("mono", FontFamily::Monospace, 400.0, 100.0);
    add("medium", FontFamily::Name("medium".into()), 560.0, 100.0);
    add("wide", FontFamily::Name("wide".into()), 700.0, 115.0);
    // Zeichen, die Roboto Flex nicht hat (z. B. in Dateinamen), kommen von Windows
    if let Some(dir) = std::env::var_os("WINDIR") {
        for n in ["segoeui.ttf", "seguisym.ttf", "msyh.ttc", "malgun.ttf"] {
            if let Ok(d) = std::fs::read(std::path::Path::new(&dir).join("Fonts").join(n)) {
                f.font_data.insert(n.into(), Arc::new(FontData::from_owned(d)));
                f.families.values_mut().for_each(|l| l.push(n.into()));
            }
        }
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle as T;
        s.text_styles = [
            (T::Small, regular(12.0)),
            (T::Body, regular(14.5)),
            (T::Button, medium(14.5)),
            (T::Heading, wide(20.0)),
            (T::Monospace, regular(14.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 7.0);
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, CARD_TOP);
        v.window_corner_radius = CornerRadius::same(20);
        v.menu_corner_radius = CornerRadius::same(14);
        v.extreme_bg_color = CARD_HI;
        v.faint_bg_color = CARD_HI;
        v.selection.bg_fill = ACTIVE;
        v.selection.stroke = Stroke::new(1.0, ON_ACTIVE);
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = WARN;
        v.override_text_color = None;
        for (w, bg, fg) in [
            (&mut v.widgets.noninteractive, CARD, DIM),
            (&mut v.widgets.inactive, CARD_HI, TEXT),
            (&mut v.widgets.hovered, CARD_TOP, TEXT),
            (&mut v.widgets.active, ACTIVE, ON_ACTIVE),
            (&mut v.widgets.open, CARD_TOP, TEXT),
        ] {
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.5, fg);
            w.corner_radius = CornerRadius::same(12);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD_TOP);
    });
}
