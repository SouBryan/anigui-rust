//! Escolhe o que o cartão mostra a cada quadro.

use crate::app::App;
use crate::catalog::links::mal_url;
use crate::catalog::manga;
use crate::library::files::is_audio;
use crate::platform::clock;
use crate::presence;
use crate::presence::resolve;

impl App {
    /// Manda ao Discord o que está na tela agora.
    pub(crate) fn update_presence(&mut self) {
        self.presence
            .set_generic(self.settings.current.discord_presence_style == "generico");
        if !self.settings.current.discord_presence {
            self.presence.update(presence::State::Disabled);
            return;
        }
        if let Some(ext) = self.external_proc.as_mut()
            && !matches!(ext.child.try_wait(), Ok(None))
        {
            self.external_proc = None;
        }
        let catalog = self.catalog.anime.entries.as_deref();
        let state = if let Some(r) = &self.reader.current {
            let series = self
                .catalog
                .mangas
                .entries
                .as_deref()
                .and_then(|entries| manga::series_for(entries, &r.remote));
            let cover = series
                .map(|entry| entry.image.clone())
                .filter(|image| !image.is_empty());
            let series = series.map(|entry| entry.title.clone());
            let link = self.reader_mal_id().map(|id| mal_url(true, id));
            presence::State::Reading {
                title: r.title.clone(),
                series,
                page: r.index,
                pages: r.pages.len(),
                start: r.started,
                cover,
                link,
            }
        } else if let Some(player) = self.player.mpv.as_ref().filter(|_| !self.player.hidden)
            && let Ok(p) = player.lock()
            && !p.eof()
        {
            let info =
                resolve::resolve_media(self.player.remote.as_deref(), &self.player.title, catalog);
            let (start, end) = if p.paused() {
                (None, None)
            } else {
                let pos = p.time_pos().max(0.0);
                let dur = p.duration().max(0.0);
                let now = clock::now();
                (
                    Some(now - pos as i64),
                    (dur > pos).then(|| now + (dur - pos) as i64),
                )
            };
            presence::State::Watching {
                title: info.title,
                episode: info.episode,
                cover: info.cover,
                start,
                end,
                audio: self.player.audio,
                link: info.mal_id.map(|id| mal_url(false, id)),
            }
        } else if let Some(ext) = &self.external_proc {
            let info = resolve::resolve_media(ext.remote.as_deref(), &ext.title, catalog);
            presence::State::Watching {
                title: info.title,
                episode: info.episode,
                cover: info.cover,
                start: Some(ext.started_at),
                end: None,
                audio: is_audio(&ext.title),
                link: info.mal_id.map(|id| mal_url(false, id)),
            }
        } else {
            let area = if self.playlists.active.is_some() {
                presence::IdleArea::Playlist
            } else if self.catalog.search_page {
                presence::IdleArea::Busca
            } else if self.catalog.catalog_mode {
                presence::IdleArea::Catalogo
            } else if self.catalog.mangas_mode {
                presence::IdleArea::Mangas
            } else {
                presence::IdleArea::Acervo
            };
            presence::State::Idle(area)
        };
        self.presence.update(state);
    }
}
