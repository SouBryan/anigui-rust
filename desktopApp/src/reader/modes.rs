//! Modos de leitura, sentido da virada de página e passos do zoom.

use crate::settings;

/// Modo de leitura: `Ltr` (ocidental), `Rtl` (mangá japonês) ou `Webtoon` (coluna contínua).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReaderMode {
    Ltr,
    Rtl,
    Webtoon,
}

impl ReaderMode {
    /// Modo de leitura que está nas preferências.
    pub(crate) fn of(prefs: &settings::Settings) -> Self {
        match prefs.reader_mode.as_str() {
            "rtl" => Self::Rtl,
            "webtoon" => Self::Webtoon,
            _ => Self::Ltr,
        }
    }

    /// Nome do modo como fica gravado nas preferências.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::Webtoon => "webtoon",
        }
    }

    /// Nome curto do modo, no botão do leitor.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Ltr => "LTR",
            Self::Rtl => "RTL",
            Self::Webtoon => "WEB",
        }
    }

    /// Ciclo do botão do cabeçalho: LTR → RTL → contínuo → LTR.
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Ltr => Self::Rtl,
            Self::Rtl => Self::Webtoon,
            Self::Webtoon => Self::Ltr,
        }
    }

    pub(crate) fn is_webtoon(self) -> bool {
        self == Self::Webtoon
    }
}

/// Para onde uma tecla ou um clique leva, já resolvido pelo modo de leitura.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReaderNav {
    Prev,
    Next,
    First,
    Last,
}

const ZOOM_MIN: f32 = 0.5;

const ZOOM_MAX: f32 = 4.0;

pub(crate) const ZOOM_STEP: f32 = 0.15;

/// Zoom arredondado ao ponto percentual: evita 1.1500001 no rótulo e no clamp.
fn round_zoom(zoom: f32) -> f32 {
    (zoom * 100.0)
        .round()
        .clamp(ZOOM_MIN * 100.0, ZOOM_MAX * 100.0)
        / 100.0
}

pub(crate) fn reader_zoom_step(zoom: f32, delta: f32) -> f32 {
    round_zoom(zoom + delta)
}

pub(crate) fn reader_zoom_mul(zoom: f32, factor: f32) -> f32 {
    round_zoom(zoom * factor)
}

/// Clique nas metades: em RTL a esquerda avança (o miolo do mangá fica à direita). No contínuo o
/// clique não vira nada — a rolagem manda —, mas o mapeamento continua o do LTR.
pub(crate) fn reader_half_nav(mode: ReaderMode, left_half: bool) -> ReaderNav {
    match (mode, left_half) {
        (ReaderMode::Ltr, true) | (ReaderMode::Rtl, false) | (ReaderMode::Webtoon, true) => {
            ReaderNav::Prev
        }
        _ => ReaderNav::Next,
    }
}

#[cfg(test)]
mod tests;
