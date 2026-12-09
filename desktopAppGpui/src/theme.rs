//! Tokens visuais 1:1 para GPUI baseados em `DESIGN.md` (Anitsu Dark/Light)
//! e `DESIGN-TWICESTANS.md` (Twice Stans Galeria).

use gpui_kit::{Hsla, rgb, rgba};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
    Twice,
}

impl ThemeMode {
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("light") {
            Self::Light
        } else if s.eq_ignore_ascii_case("twice") {
            Self::Twice
        } else {
            Self::Dark
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Twice => "twice",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Anitsu Dark",
            Self::Light => "Anitsu Light",
            Self::Twice => "Twice Stans",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Twice,
            Self::Twice => Self::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub mode: ThemeMode,
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_elevated: Hsla,
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_soft: Hsla,
    pub primary_fg: Hsla,
    pub fg: Hsla,
    pub fg_muted: Hsla,
    pub fg_bright: Hsla,
    pub border: Hsla,
    pub border_hover: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub destructive: Hsla,
    pub apricot: Hsla,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                mode,
                bg: rgb(0x0a0a0c).into(),
                surface: rgb(0x121215).into(),
                surface_hover: rgb(0x1a1a1e).into(),
                surface_elevated: rgb(0x1f1f24).into(),
                primary: rgb(0xc41e3a).into(),
                primary_hover: rgb(0xa8182f).into(),
                primary_soft: rgba(0xc41e3a26).into(),
                primary_fg: rgb(0xffffff).into(),
                fg: rgb(0xdbdcdd).into(),
                fg_muted: rgb(0x71717a).into(),
                fg_bright: rgb(0xffffff).into(),
                border: rgb(0x27272a).into(),
                border_hover: rgb(0x3f3f46).into(),
                success: rgb(0x22c55e).into(),
                warning: rgb(0xeab308).into(),
                destructive: rgb(0xdc2626).into(),
                apricot: rgb(0x27272a).into(),
            },
            ThemeMode::Light => Self {
                mode,
                bg: rgb(0xf6f6f8).into(),
                surface: rgb(0xffffff).into(),
                surface_hover: rgb(0xf1f1f4).into(),
                surface_elevated: rgb(0xe8e8ed).into(),
                primary: rgb(0xc41e3a).into(),
                primary_hover: rgb(0xa8182f).into(),
                primary_soft: rgba(0xc41e3a1a).into(),
                primary_fg: rgb(0xffffff).into(),
                fg: rgb(0x18181b).into(),
                fg_muted: rgb(0x71717a).into(),
                fg_bright: rgb(0x09090b).into(),
                border: rgb(0xe4e4e7).into(),
                border_hover: rgb(0xd4d4d8).into(),
                success: rgb(0x16a34a).into(),
                warning: rgb(0xca8a04).into(),
                destructive: rgb(0xdc2626).into(),
                apricot: rgb(0xe4e4e7).into(),
            },
            ThemeMode::Twice => Self {
                mode,
                bg: rgb(0xfff4ec).into(),
                surface: rgb(0xffffff).into(),
                surface_hover: rgb(0xffe9dc).into(),
                surface_elevated: rgb(0xffe9dc).into(),
                primary: rgb(0xff5fa2).into(),
                primary_hover: rgb(0xff2e88).into(),
                primary_soft: rgba(0xff5fa222).into(),
                primary_fg: rgb(0xffffff).into(),
                fg: rgb(0x2a0f22).into(),
                fg_muted: rgb(0x6b4a5e).into(),
                fg_bright: rgb(0x2a0f22).into(),
                border: rgba(0x2a0f2226).into(),
                border_hover: rgb(0x2a0f22).into(),
                success: rgb(0x2e7d4f).into(),
                warning: rgb(0xe0a100).into(),
                destructive: rgb(0xc0264b).into(),
                apricot: rgb(0xfcc89b).into(),
            },
        }
    }

    /// Cores alternadas dos cards de pasta no tema Twice (`--c1` damasco, `--c2` branco, `--c3` ink).
    /// Retorna `(card_bg, title_fg, meta_fg, border)`.
    pub fn folder_card_colors(&self, index: usize) -> (Hsla, Hsla, Hsla, Hsla) {
        if self.mode != ThemeMode::Twice {
            return (self.surface, self.fg_bright, self.fg_muted, self.border);
        }
        let ink: Hsla = rgb(0x2a0f22).into();
        let soft: Hsla = rgb(0x6b4a5e).into();
        match index % 3 {
            0 => (rgb(0xfcc89b).into(), ink, soft, ink),
            1 => (rgb(0xffffff).into(), ink, soft, ink),
            _ => (ink, rgb(0xffe8f3).into(), rgba(0xffe8f3c3).into(), ink),
        }
    }
}
