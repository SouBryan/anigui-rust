//! Teclado, zoom, modo e troca de página do leitor.

use crate::app::App;
use crate::catalog::manga;
use crate::reader::messages::trim_reader_cache;
use crate::reader::modes::{ReaderMode, ReaderNav, ZOOM_STEP, reader_zoom_mul, reader_zoom_step};
use crate::reader::state::ReaderStatus;
use crate::settings;
use eframe::egui::{self};

/// Tecla → navegação. Setas e PageUp/PageDown espelham em RTL; espaço, Home e End não. No contínuo
/// a leitura é vertical, então não há espelhamento e as quatro setas navegam.
fn reader_nav_for_key(mode: ReaderMode, key: egui::Key) -> Option<ReaderNav> {
    let (forward, back) = match mode {
        ReaderMode::Ltr => (egui::Key::ArrowRight, egui::Key::ArrowLeft),
        ReaderMode::Rtl => (egui::Key::ArrowLeft, egui::Key::ArrowRight),
        ReaderMode::Webtoon => (egui::Key::ArrowRight, egui::Key::ArrowLeft),
    };
    if mode.is_webtoon() && key == egui::Key::ArrowDown {
        return Some(ReaderNav::Next);
    }
    if mode.is_webtoon() && key == egui::Key::ArrowUp {
        return Some(ReaderNav::Prev);
    }
    Some(match key {
        egui::Key::PageDown | egui::Key::Space => ReaderNav::Next,
        egui::Key::PageUp => ReaderNav::Prev,
        egui::Key::Home => ReaderNav::First,
        egui::Key::End => ReaderNav::Last,
        _ if key == forward => ReaderNav::Next,
        _ if key == back => ReaderNav::Prev,
        _ => return None,
    })
}

impl App {
    /// Leitor de mangá: teclado. Setas/PageUp/PageDown respeitam o modo de leitura; espaço avança,
    /// Home/End vão às pontas, F alterna o encaixe, +/- o zoom e 0 volta a 100%.
    pub(crate) fn reader_keys(&mut self, ui: &mut egui::Ui) {
        if self.reader.current.is_some() {
            let mode = ReaderMode::of(&self.settings.current);
            let (esc, zoom_in, zoom_out, reset, fit, nav) = ui.input(|i| {
                let nav = [
                    egui::Key::ArrowLeft,
                    egui::Key::ArrowRight,
                    egui::Key::ArrowUp,
                    egui::Key::ArrowDown,
                    egui::Key::PageUp,
                    egui::Key::PageDown,
                    egui::Key::Space,
                    egui::Key::Home,
                    egui::Key::End,
                ]
                .into_iter()
                .find(|key| i.key_pressed(*key))
                .and_then(|key| reader_nav_for_key(mode, key));
                (
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                    i.key_pressed(egui::Key::F),
                    nav,
                )
            });
            let (index, last) = self
                .reader
                .current
                .as_ref()
                .map(|r| (r.index, r.pages.len().saturating_sub(1)))
                .unwrap_or((0, 0));
            if esc {
                self.reader.close();
            } else {
                match nav {
                    Some(nav) if mode.is_webtoon() => self.reader_scroll_nav(nav),
                    Some(ReaderNav::Prev) => self.reader_goto(ui.ctx(), index.saturating_sub(1)),
                    Some(ReaderNav::Next) if index >= last => self.reader_next_chapter(ui.ctx()),
                    Some(ReaderNav::Next) => self.reader_goto(ui.ctx(), index + 1),
                    Some(ReaderNav::First) => self.reader_goto(ui.ctx(), 0),
                    Some(ReaderNav::Last) => self.reader_goto(ui.ctx(), last),
                    None => {}
                }
                if zoom_in {
                    self.reader_zoom_by(ZOOM_STEP);
                }
                if zoom_out {
                    self.reader_zoom_by(-ZOOM_STEP);
                }
                if reset {
                    self.reader_reset_zoom();
                }
                if fit && !mode.is_webtoon() {
                    self.reader_toggle_fit();
                }
            }
        }
    }

    fn reader_zoom_by(&mut self, delta: f32) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = reader_zoom_step(reader.zoom, delta);
        }
    }

    /// Multiplica o zoom por `factor`.
    pub(crate) fn reader_zoom_scale(&mut self, factor: f32) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = reader_zoom_mul(reader.zoom, factor);
        }
    }

    /// Volta o zoom a 100%.
    pub(crate) fn reader_reset_zoom(&mut self) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = 1.0;
            reader.pan = egui::Vec2::ZERO;
        }
    }

    /// Alterna entre página inteira e largura da janela, e salva.
    pub(crate) fn reader_toggle_fit(&mut self) {
        let fit = match &mut self.reader.current {
            Some(reader) => {
                reader.fit_width = !reader.fit_width;
                reader.pan = egui::Vec2::ZERO;
                reader.fit_width
            }
            None => return,
        };
        self.settings.current.reader_fit_width = fit;
        let _ = settings::save(&self.settings.current);
    }

    /// Id no MyAnimeList da série que está aberta no leitor, achada pela pasta do arquivo.
    pub(crate) fn reader_mal_id(&self) -> Option<i64> {
        let remote = &self.reader.current.as_ref()?.remote;
        manga::series_for(
            self.catalog.mangas.entries.as_deref().unwrap_or(&[]),
            remote,
        )?
        .mal_id
    }

    /// Id no AniList da série aberta, quando ela veio de lá e não tem par no MAL: é o caso em que o
    /// botão do leitor aponta para o AniList em vez do MyAnimeList.
    pub(crate) fn reader_anilist_id(&self) -> Option<i64> {
        let remote = &self.reader.current.as_ref()?.remote;
        manga::anilist_id(manga::series_for(
            self.catalog.mangas.entries.as_deref().unwrap_or(&[]),
            remote,
        )?)
    }

    /// Passa para o próximo modo de leitura e salva.
    pub(crate) fn reader_cycle_mode(&mut self) {
        let mode = ReaderMode::of(&self.settings.current).next();
        self.settings.current.reader_mode = mode.as_str().to_owned();
        let _ = settings::save(&self.settings.current);
        let Some(reader) = &mut self.reader.current else {
            return;
        };
        reader.mode = mode;
        reader.pan = egui::Vec2::ZERO;
        if mode.is_webtoon() {
            // No contínuo o desenho vem só do cache: a página atual precisa estar lá.
            if let Some(texture) = reader.texture.take() {
                reader.cache.insert(reader.index, texture);
            }
            reader.webtoon_anchor = Some(reader.index);
            return;
        }
        reader.texture = reader.cache.remove(&reader.index);
        if reader.texture.is_some() {
            reader.status = ReaderStatus::Ready;
        } else if !matches!(reader.status, ReaderStatus::Failed(_)) {
            reader.status = ReaderStatus::Loading;
        }
    }

    /// No contínuo não existe virada: a navegação rola uma tela. `step` é a altura da janela do
    /// último quadro; o fim real só é conhecido no desenho, então `Last` fica em `f32::MAX` e é
    /// preso lá.
    fn reader_scroll_nav(&mut self, nav: ReaderNav) {
        let Some(reader) = &mut self.reader.current else {
            return;
        };
        let step = reader.webtoon_step.max(80.0) * 0.85;
        reader.webtoon_scroll = match nav {
            ReaderNav::Prev => (reader.webtoon_scroll - step).max(0.0),
            ReaderNav::Next => reader.webtoon_scroll + step,
            ReaderNav::First => 0.0,
            ReaderNav::Last => f32::MAX,
        };
    }

    /// Vai para uma página.
    pub(crate) fn reader_goto(&mut self, ctx: &egui::Context, index: usize) {
        let Some(reader) = &mut self.reader.current else {
            return;
        };
        if reader.pages.is_empty() || index >= reader.pages.len() || index == reader.index {
            return;
        }
        reader.index = index;
        reader.pan = egui::Vec2::ZERO;
        // Página que falhou (rede caiu, token venceu) volta a ser pedida quando o leitor passa por
        // ela de novo: sem isto ela ficaria "carregando" para sempre nesta sessão.
        reader.failed.remove(&index);
        if reader.mode.is_webtoon() {
            // Sem virada: a página vem do cache e a rolagem pula para ela.
            reader.webtoon_anchor = Some(index);
            self.reader_prefetch(ctx);
            return;
        }
        // Página que a pré-busca já decodificou vira na hora, sem passar por "carregando".
        match reader.cache.remove(&index) {
            Some(texture) => {
                reader.texture = Some(texture);
                reader.status = ReaderStatus::Ready;
            }
            None => {
                reader.texture = None;
                reader.status = ReaderStatus::Loading;
            }
        }
        if let Some(reader) = &mut self.reader.current {
            trim_reader_cache(reader);
        }
        self.reader_prefetch(ctx);
    }
}

#[cfg(test)]
mod tests;
