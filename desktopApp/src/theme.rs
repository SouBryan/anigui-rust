//! Paleta da interface. Trocável em runtime: os nomes viram funções porque o tema muda com a sessão.

#![allow(non_snake_case)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, Color32, FontFamily, FontId};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Dark,
    Light,
    Twice,
    TwiceDark,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        if s.eq_ignore_ascii_case("light") {
            Mode::Light
        } else if s.eq_ignore_ascii_case("twice-dark") {
            Mode::TwiceDark
        } else if s.eq_ignore_ascii_case("twice") {
            Mode::Twice
        } else {
            Mode::Dark
        }
    }
}

static MODE: AtomicU8 = AtomicU8::new(0);

pub fn set_mode(mode: Mode) {
    MODE.store(
        match mode {
            Mode::Dark => 0,
            Mode::Light => 1,
            Mode::Twice => 2,
            Mode::TwiceDark => 3,
        },
        Ordering::Relaxed,
    );
}

pub fn mode() -> Mode {
    match MODE.load(Ordering::Relaxed) {
        1 => Mode::Light,
        2 => Mode::Twice,
        3 => Mode::TwiceDark,
        _ => Mode::Dark,
    }
}

pub fn is_twice() -> bool {
    matches!(mode(), Mode::Twice | Mode::TwiceDark)
}

/// Cor por tema: `pick(escuro, claro, twice, twice_dark)`.
fn pick(dark: Color32, light: Color32, twice: Color32, twice_dark: Color32) -> Color32 {
    match mode() {
        Mode::Dark => dark,
        Mode::Light => light,
        Mode::Twice => twice,
        Mode::TwiceDark => twice_dark,
    }
}

pub fn is_twice_dark() -> bool {
    mode() == Mode::TwiceDark
}

pub const INK: Color32 = Color32::from_rgb(0x2a, 0x0f, 0x22);
pub const APRICOT: Color32 = Color32::from_rgb(0xfc, 0xc8, 0x9b);
pub const NEON_HOVER: Color32 = Color32::from_rgb(0xff, 0x9c, 0xcb);

/// Paleta alternada dos cards de pasta da Galeria Twice Stans (`--c1`..`--c3`):
/// `(card_bg, title_fg, meta_fg, tile_bg)`.
pub fn twice_folder_palette(index: usize) -> (Color32, Color32, Color32, Color32) {
    let ink = INK;
    let pink = Color32::from_rgb(0xff, 0x5f, 0xa2);
    let apricot = APRICOT;
    if is_twice_dark() {
        let tile = Color32::from_white_alpha(217);
        return match index % 3 {
            0 => (apricot, ink, Color32::from_rgb(0x6b, 0x4a, 0x5e), tile),
            1 => (SURFACE(), FOREGROUND(), MUTED(), tile),
            _ => (
                Color32::from_rgb(0x0a, 0x03, 0x08),
                FOREGROUND(),
                MUTED(),
                pink,
            ),
        };
    }
    let white = Color32::WHITE;
    match index % 3 {
        0 => (
            apricot,
            ink,
            Color32::from_rgb(0x6b, 0x4a, 0x5e),
            Color32::from_rgba_premultiplied(255, 255, 255, 225),
        ),
        1 => (
            white,
            ink,
            Color32::from_rgb(0x6b, 0x4a, 0x5e),
            Color32::from_rgba_premultiplied(255, 255, 255, 225),
        ),
        _ => (
            ink,
            Color32::from_rgb(0xff, 0xe8, 0xf3),
            Color32::from_rgba_premultiplied(255, 232, 243, 195),
            pink,
        ),
    }
}

pub fn PRIMARY() -> Color32 {
    pick(
        Color32::from_rgb(0xc4, 0x1e, 0x3a),
        Color32::from_rgb(0xc4, 0x1e, 0x3a),
        Color32::from_rgb(0xff, 0x5f, 0xa2),
        Color32::from_rgb(0xff, 0x5f, 0xa2),
    )
}
pub fn PRIMARY_70() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(137, 21, 41, 255),
        Color32::from_rgba_premultiplied(137, 21, 41, 255),
        Color32::from_rgb(0xff, 0x2e, 0x88),
        Color32::from_rgb(0xff, 0x2e, 0x88),
    )
}
pub fn BACKGROUND() -> Color32 {
    pick(
        Color32::from_rgb(0x0a, 0x0a, 0x0c),
        Color32::from_rgb(0xf6, 0xf6, 0xf7),
        Color32::from_rgb(0xff, 0xf4, 0xec),
        Color32::from_rgb(0x12, 0x07, 0x0f),
    )
}
pub fn SURFACE() -> Color32 {
    pick(
        Color32::from_rgb(0x12, 0x12, 0x15),
        Color32::from_rgb(0xff, 0xff, 0xff),
        Color32::from_rgb(0xff, 0xff, 0xff),
        Color32::from_rgb(0x21, 0x0d, 0x1c),
    )
}
pub fn SURFACE_ELEVATED() -> Color32 {
    pick(
        Color32::from_rgb(0x1f, 0x1f, 0x24),
        Color32::from_rgb(0xec, 0xec, 0xef),
        Color32::from_rgb(0xff, 0xe9, 0xdc),
        Color32::from_rgb(0x26, 0x10, 0x1f),
    )
}
pub fn FOREGROUND() -> Color32 {
    pick(
        Color32::from_rgb(0xdb, 0xdc, 0xdd),
        Color32::from_rgb(0x18, 0x18, 0x1b),
        Color32::from_rgb(0x2a, 0x0f, 0x22),
        Color32::from_rgb(0xff, 0xe8, 0xf3),
    )
}
pub fn WHITE() -> Color32 {
    Color32::WHITE
}
pub fn MUTED() -> Color32 {
    pick(
        Color32::from_rgb(0x71, 0x71, 0x7a),
        Color32::from_rgb(0x6b, 0x6b, 0x74),
        Color32::from_rgb(0x6b, 0x4a, 0x5e),
        Color32::from_rgb(0xcd, 0xa6, 0xbd),
    )
}
pub fn BORDER() -> Color32 {
    pick(
        Color32::from_rgb(0x27, 0x27, 0x2a),
        Color32::from_rgb(0xd4, 0xd4, 0xd8),
        Color32::from_rgb(0x2a, 0x0f, 0x22),
        Color32::from_rgb(0xff, 0x5f, 0xa2),
    )
}

pub fn BORDER_HALF() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(19, 19, 21, 128),
        Color32::from_rgba_premultiplied(0, 0, 0, 26),
        Color32::from_rgba_premultiplied(42, 15, 34, 48),
        Color32::from_rgba_unmultiplied(0xff, 0xe8, 0xf3, 0x38),
    )
}
pub fn BORDER_THIRD() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(12, 12, 13, 77),
        Color32::from_rgba_premultiplied(0, 0, 0, 16),
        Color32::from_rgba_premultiplied(42, 15, 34, 38),
        Color32::from_rgba_unmultiplied(0xff, 0xe8, 0xf3, 0x24),
    )
}
pub fn SECONDARY_HALF() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(15, 15, 18, 128),
        Color32::from_rgba_premultiplied(0, 0, 0, 12),
        Color32::from_rgb(0xff, 0xe9, 0xdc),
        Color32::from_rgb(0x26, 0x10, 0x1f),
    )
}
pub fn PRIMARY_TEN() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(20, 3, 6, 26),
        Color32::from_rgba_premultiplied(196, 30, 58, 20),
        Color32::from_rgba_premultiplied(255, 95, 162, 36),
        Color32::from_rgba_unmultiplied(0xff, 0x5f, 0xa2, 0x1a),
    )
}
pub fn PRIMARY_THIRTY() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(58, 9, 17, 77),
        Color32::from_rgba_premultiplied(196, 30, 58, 64),
        Color32::from_rgb(0xff, 0x2e, 0x88),
        Color32::from_rgb(0xff, 0x2e, 0x88),
    )
}
pub fn PRIMARY_HALF() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(98, 15, 29, 128),
        Color32::from_rgba_premultiplied(98, 15, 29, 128),
        Color32::from_rgba_premultiplied(255, 95, 162, 128),
        Color32::from_rgba_unmultiplied(0xff, 0x5f, 0xa2, 0x80),
    )
}
pub fn PRIMARY_HOVER() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(176, 27, 52, 230),
        Color32::from_rgba_premultiplied(176, 27, 52, 230),
        Color32::from_rgb(0xff, 0x2e, 0x88),
        Color32::from_rgb(0xff, 0x2e, 0x88),
    )
}
pub fn DESTRUCTIVE() -> Color32 {
    pick(
        Color32::from_rgb(0xdc, 0x26, 0x26),
        Color32::from_rgb(0xc8, 0x1e, 0x1e),
        Color32::from_rgb(0xc0, 0x26, 0x4b),
        Color32::from_rgb(0xff, 0x6b, 0x8b),
    )
}
pub fn SUCCESS() -> Color32 {
    pick(
        Color32::from_rgb(0x22, 0xc5, 0x5e),
        Color32::from_rgb(0x16, 0x8a, 0x43),
        Color32::from_rgb(0x2e, 0x7d, 0x4f),
        Color32::from_rgb(0x63, 0xda, 0x94),
    )
}
pub fn WARNING() -> Color32 {
    pick(
        Color32::from_rgb(0xea, 0xb3, 0x08),
        Color32::from_rgb(0xb4, 0x86, 0x09),
        Color32::from_rgb(0xe0, 0xa1, 0x00),
        Color32::from_rgb(0xfc, 0xc8, 0x9b),
    )
}
pub fn OVERLAY() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(0, 0, 0, 180),
        Color32::from_rgba_premultiplied(0, 0, 0, 110),
        Color32::from_rgba_premultiplied(42, 15, 34, 140),
        Color32::from_rgba_unmultiplied(0x0a, 0x03, 0x08, 0xcc),
    )
}
pub fn SHADOW() -> Color32 {
    pick(
        Color32::from_rgba_premultiplied(0, 0, 0, 26),
        Color32::from_rgba_premultiplied(0, 0, 0, 14),
        Color32::from_rgb(0x2a, 0x0f, 0x22),
        Color32::from_rgba_unmultiplied(0xff, 0x2e, 0x88, 0x42),
    )
}

pub const RADIUS_CARD: u8 = 14;
pub const RADIUS_TABLE: u8 = 10;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_CHECKBOX: u8 = 4;
pub const RADIUS_TILE: u8 = 14;

pub const SIDEBAR_WIDTH: f32 = 240.0;
pub const TRANSFER_PANEL_WIDTH: f32 = 320.0;

pub fn font(size: f32, weight: u16) -> FontId {
    if is_twice_dark() {
        let name = match weight {
            800 => "bricolage-800",
            600 | 700 => "karla-700",
            500 => "karla-500",
            _ => "karla-400",
        };
        return FontId::new(size, FontFamily::Name(name.into()));
    }
    let name = match weight {
        500 => "inter-500",
        600 => "inter-600",
        700 => "inter-700",
        _ => "inter-400",
    };
    FontId::new(size, FontFamily::Name(name.into()))
}

/// Visuais do egui que acompanham os tokens (só widgets nativos: TextEdit e Slider).
pub fn visuals() -> egui::Visuals {
    let mut v = match mode() {
        Mode::Dark | Mode::TwiceDark => egui::Visuals::dark(),
        Mode::Light | Mode::Twice => egui::Visuals::light(),
    };
    v.override_text_color = Some(FOREGROUND());
    v.panel_fill = BACKGROUND();
    v.window_fill = SURFACE();
    v.extreme_bg_color = SURFACE_ELEVATED();
    v.faint_bg_color = SECONDARY_HALF();
    v.selection.bg_fill = if is_twice_dark() {
        PRIMARY_70()
    } else {
        PRIMARY()
    };
    v.selection.stroke = egui::Stroke::new(1.0, WHITE());
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_HALF());
    v.widgets.inactive.bg_fill = SURFACE_ELEVATED();
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, FOREGROUND());
    v.widgets.hovered.bg_fill = SURFACE_ELEVATED();
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, PRIMARY());
    v.widgets.active.bg_fill = SURFACE_ELEVATED();
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, PRIMARY());
    v
}

pub fn install(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "inter-400",
            include_bytes!("../assets/fonts/Inter-400.ttf").as_slice(),
        ),
        (
            "inter-500",
            include_bytes!("../assets/fonts/Inter-500.ttf").as_slice(),
        ),
        (
            "inter-600",
            include_bytes!("../assets/fonts/Inter-600.ttf").as_slice(),
        ),
        (
            "inter-700",
            include_bytes!("../assets/fonts/Inter-700.ttf").as_slice(),
        ),
    ] {
        defs.font_data.insert(
            name.to_owned(),
            Arc::new(egui::FontData::from_static(bytes)),
        );
    }

    let base = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    for (name, bytes) in [
        (
            "bricolage-800",
            include_bytes!("../assets/fonts/BricolageGrotesque-800.ttf").as_slice(),
        ),
        (
            "karla-400",
            include_bytes!("../assets/fonts/Karla-400.ttf").as_slice(),
        ),
        (
            "karla-500",
            include_bytes!("../assets/fonts/Karla-500.ttf").as_slice(),
        ),
        (
            "karla-700",
            include_bytes!("../assets/fonts/Karla-700.ttf").as_slice(),
        ),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        let mut list = vec![name.to_owned()];
        list.extend(base.clone());
        defs.families.insert(FontFamily::Name(name.into()), list);
    }

    let mut prop = vec!["inter-400".to_owned()];
    prop.extend(base.clone());
    defs.families.insert(FontFamily::Proportional, prop);

    for weight in ["500", "600", "700"] {
        let mut list = vec![format!("inter-{weight}")];
        list.extend(base.clone());
        defs.families
            .insert(FontFamily::Name(format!("inter-{weight}").into()), list);
    }

    ctx.set_fonts(defs);
    ctx.set_visuals(visuals());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_differ_but_keep_primary() {
        set_mode(Mode::Dark);
        assert_ne!(BACKGROUND(), SURFACE());
        set_mode(Mode::Light);
        assert_ne!(BACKGROUND(), SURFACE());
        assert_eq!(PRIMARY(), Color32::from_rgb(0xc4, 0x1e, 0x3a));
        set_mode(Mode::Twice);
        assert_eq!(BACKGROUND(), Color32::from_rgb(0xff, 0xf4, 0xec));
        assert_eq!(PRIMARY(), Color32::from_rgb(0xff, 0x5f, 0xa2));
        assert!(is_twice());
        set_mode(Mode::parse("twice-dark"));
        assert!(is_twice() && is_twice_dark());
        assert!(visuals().dark_mode);
        assert_eq!(BACKGROUND(), Color32::from_rgb(0x12, 0x07, 0x0f));
        assert_eq!(BORDER(), PRIMARY());
        assert_eq!(twice_folder_palette(1).0, SURFACE());
        set_mode(Mode::Dark);
    }
}
