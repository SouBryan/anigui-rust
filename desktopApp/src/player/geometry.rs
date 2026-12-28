//! Medidas do cartão do vídeo, da barra e do painel de volume.

use eframe::egui::{Rect, pos2, vec2};

/// Posição vertical das legendas, em % da altura do vídeo (100 = base), para deixá-las 8 px
/// acima da barra de 116 px do player.
///
/// Medido na tela: o mpv já deixa 5% de folga na base e cada ponto de `sub-pos` vale 1% da
/// altura, então `base_da_legenda = 5% + (100 - pos)%`. Igualar isso a (116 + 8) px da barra
/// dá `pos = 105 - 12400 / altura_do_vídeo`. Em 618,8 px isso dá 85 (a legenda sobe 124 px); em
/// 1080 px dá 93,5 (sobe os mesmos 124 px, e não a altura toda como a porcentagem crua sugere).
pub(crate) fn sub_pos_for(video_h: f32) -> f64 {
    (105.0 - 12400.0 / video_h.max(1.0) as f64).clamp(50.0, 100.0)
}

/// Barra do player: 116 px de altura, 20 px de margem lateral, linha de transporte de 44 px em
/// cima e tempo + linha do tempo embaixo (medidas do player de referência a 1889x816).
#[derive(Clone, Copy)]
pub(crate) struct PlayerBar {
    pub(crate) bar: Rect,
    pub(crate) row: Rect,
    pub(crate) time_l: Rect,
    pub(crate) time_r: Rect,
    pub(crate) track: Rect,
}

/// Onde cada parte da barra do player fica.
pub(crate) fn player_bar_geom(video: Rect) -> PlayerBar {
    const H: f32 = 116.0;
    const PAD: f32 = 20.0;
    const ROW: f32 = 44.0;
    const TIME_W: f32 = 100.0;
    const GAP: f32 = 10.0;
    let bar = Rect::from_min_max(pos2(video.left(), video.bottom() - H), video.max);
    let row = Rect::from_min_size(
        pos2(bar.left() + PAD, bar.top() + PAD),
        vec2((bar.width() - PAD * 2.0).max(1.0), ROW),
    );
    let labels = row.bottom() + (ROW - 21.0) / 2.0;
    let time_l = Rect::from_min_size(pos2(bar.left() + PAD, labels), vec2(TIME_W, 21.0));
    let time_r = Rect::from_min_size(pos2(bar.right() - PAD - TIME_W, labels), vec2(TIME_W, 21.0));
    let track = Rect::from_min_size(
        pos2(time_l.right() + GAP, row.bottom() + 16.5 - 2.0),
        vec2((time_r.left() - GAP - (time_l.right() + GAP)).max(8.0), 4.0),
    );
    PlayerBar {
        bar,
        row,
        time_l,
        time_r,
        track,
    }
}

/// Retângulo do controle vertical de volume, aberto acima do ícone (44x100, como a referência).
pub(crate) fn volume_panel_rect(anchor: Rect) -> Rect {
    Rect::from_min_size(
        pos2(
            anchor.center().x - CTRL_BOX / 2.0,
            anchor.top() - (VOL_PANEL_H + 8.0),
        ),
        vec2(CTRL_BOX, VOL_PANEL_H),
    )
}

/// Retângulo da engrenagem na barra: é a âncora do menu de trilhas.
pub(crate) fn player_gear_rect(bars: PlayerBar) -> Rect {
    Rect::from_min_size(
        pos2(bars.row.right() - CTRL_BOX * 2.0, bars.row.top()),
        vec2(CTRL_BOX, CTRL_BOX),
    )
}

/// Formato usado enquanto o mpv não informa o do arquivo.
const ASPECT_16_9: f64 = 16.0 / 9.0;

/// Margem entre a janela e o card do player fora da tela cheia.
const PLAYER_CARD_MARGIN: f32 = 80.0;

/// Teto do card: em monitor grande o vídeo não estica além das medidas de referência.
const PLAYER_CARD_MAX_W: f32 = 1100.0;

const PLAYER_CARD_MAX_H: f32 = 760.0;

/// Lado dos botoes da fileira do player, que e tambem o passo entre eles.
pub(crate) const CTRL_BOX: f32 = 44.0;

/// Altura do controle de volume vertical; ele fica 8 px acima do icone.
const VOL_PANEL_H: f32 = 100.0;

/// Área disponível para o card: em tela cheia é a tela inteira; fora dela, um retângulo centrado
/// com margem e teto.
pub(crate) fn player_area(full: Rect, fullscreen: bool) -> Rect {
    if fullscreen {
        full
    } else {
        Rect::from_center_size(
            full.center(),
            vec2(
                (full.width() - PLAYER_CARD_MARGIN).min(PLAYER_CARD_MAX_W),
                (full.height() - PLAYER_CARD_MARGIN).min(PLAYER_CARD_MAX_H),
            ),
        )
    }
}

/// O maior retângulo com o formato do vídeo que cabe na área, centrado. O card é esse retângulo:
/// a imagem o preenche inteiro e a barra de controles cobre a base dela.
pub(crate) fn fit_aspect(area: Rect, aspect: f64) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.05 {
        aspect as f32
    } else {
        ASPECT_16_9 as f32
    };
    let (w, h) = if area.width() / area.height() > aspect {
        (area.height() * aspect, area.height())
    } else {
        (area.width(), area.width() / aspect)
    };
    Rect::from_center_size(area.center(), vec2(w.max(1.0), h.max(1.0)))
}

#[cfg(test)]
mod tests;
