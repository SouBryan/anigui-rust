//! Troca de tela, histórico e abertura de pastas.

use crate::app::messages::{Loaded, Msg};
use crate::app::{App, Phase};
use crate::library::history::Spot;
use crate::session::client::session_client;
use crate::settings;
use eframe::egui::{self};

impl App {
    /// Abre uma pasta e a põe no histórico.
    pub(crate) fn go(&mut self, ctx: &egui::Context, path: String) {
        let spot = Spot::Folder(path);
        self.explorer.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Mostra a tela de uma entrada do histórico. Devolve `false` quando a tela não existe mais
    /// (playlist excluída, busca sem consulta), para o voltar/avançar pular para a seguinte.
    pub(crate) fn show_spot(&mut self, ctx: &egui::Context, spot: Spot) -> bool {
        match spot {
            Spot::Folder(path) => {
                self.playlists.active = None;
                self.catalog.search_page = false;
                self.catalog.catalog_mode = false;
                self.catalog.mangas_mode = false;
                // A listagem da pasta ainda está na tela: voltar da playlist/catálogo não recarrega.
                if path == self.explorer.path
                    && self.explorer.listing.is_some()
                    && matches!(self.phase, Phase::Ready)
                {
                    return true;
                }
                self.go_internal(ctx, path);
                true
            }
            Spot::Playlist(id) => {
                if self.playlists.store.get(id).is_none() {
                    return false;
                }
                self.playlists.active = Some(id);
                self.playlists.target = Some(id);
                self.playlists.picker = false;
                self.catalog.catalog_mode = false;
                self.catalog.mangas_mode = false;
                self.catalog.search_page = false;
                self.explorer.scroll = 0.0;
                true
            }
            Spot::Catalog => {
                self.catalog.catalog_mode = true;
                self.catalog.mangas_mode = false;
                self.catalog.search_page = false;
                self.playlists.active = None;
                self.explorer.scroll = 0.0;
                self.catalog.load_catalog(ctx);
                true
            }
            Spot::Mangas => {
                self.catalog.mangas_mode = true;
                self.catalog.catalog_mode = false;
                self.catalog.search_page = false;
                self.playlists.active = None;
                self.explorer.scroll = 0.0;
                self.catalog.load_mangas(ctx);
                true
            }
            Spot::Search(query) => {
                if query.is_empty() {
                    return false;
                }
                self.catalog.query = query;
                self.catalog.last_query.clear();
                self.catalog.search = None;
                self.catalog.hits.clear();
                self.catalog.search_page = true;
                self.playlists.active = None;
                self.catalog.catalog_mode = false;
                self.catalog.mangas_mode = false;
                self.explorer.scroll = 0.0;
                self.run_search(ctx);
                true
            }
        }
    }

    fn go_internal(&mut self, ctx: &egui::Context, path: String) {
        if self.demo {
            return;
        }
        let Some(session) = self.session.value.clone() else {
            return;
        };
        self.phase = Phase::Loading;
        self.explorer.scroll = 0.0;
        self.reader.container = None;
        self.catalog.search_page = false;
        self.catalog.catalog_mode = false;
        self.catalog.mangas_mode = false;
        self.catalog.cancel_search();
        self.explorer.selected.clear();
        // Pasta do acervo de mangá: o catálogo de volumes faz falta aqui (selo de incompleto), então
        // carrega na primeira visita em vez de esperar a tela Mangás.
        if path.starts_with("Mangás") && self.catalog.mangas.entries.is_none() {
            self.catalog.load_mangas(ctx);
        }
        let target = path.clone();
        self.spawn(ctx, move || match session_client(session) {
            Ok((session, client)) => match client.list(&target) {
                Ok(listing) => Msg::Loaded(Loaded {
                    session,
                    listing,
                    path: target,
                    avatar: None,
                    discord_name: None,
                }),
                Err(e) => Msg::Failed(e.into()),
            },
            Err(e) => Msg::Failed(e),
        });
    }

    /// Volta para a tela anterior do histórico.
    pub(crate) fn go_back(&mut self, ctx: &egui::Context) {
        if self.reader.container.take().is_some() {
            self.explorer.scroll = 0.0;
            return;
        }
        while let Some(spot) = self.explorer.history.back() {
            if self.show_spot(ctx, spot) {
                return;
            }
        }
    }

    /// Avança para a tela seguinte do histórico.
    pub(crate) fn go_forward(&mut self, ctx: &egui::Context) {
        if self.reader.container.take().is_some() {
            self.explorer.scroll = 0.0;
            return;
        }
        while let Some(spot) = self.explorer.history.forward() {
            if self.show_spot(ctx, spot) {
                return;
            }
        }
    }

    /// Sobe um nível na pasta aberta.
    pub(crate) fn go_up(&mut self, ctx: &egui::Context) {
        // Sair do contêiner volta para a pasta dele, sem recarregar nada.
        if self.reader.container.take().is_some() {
            self.explorer.scroll = 0.0;
            return;
        }
        if self.explorer.path.is_empty() {
            return;
        }
        let parent = match self.explorer.path.rsplit_once('/') {
            Some((p, _)) => p.to_owned(),
            None => String::new(),
        };
        self.go(ctx, parent);
    }

    /// Recarrega a pasta aberta.
    pub(crate) fn refresh(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let current = self.explorer.path.clone();
        self.go_internal(ctx, current);
    }

    /// Liga ou desliga a tela do catálogo de anime.
    pub(crate) fn toggle_catalog(&mut self, ctx: &egui::Context) {
        self.catalog.catalog_mode = !self.catalog.catalog_mode;
        self.settings.current.catalog = self.catalog.catalog_mode;
        self.catalog.mangas_mode = false;
        self.catalog.search_page = false;
        self.playlists.active = None;
        self.explorer.scroll = 0.0;
        let _ = settings::save(&self.settings.current);
        if self.catalog.catalog_mode {
            self.explorer.history.push(Spot::Catalog);
            self.catalog.load_catalog(ctx);
        } else {
            // Volta para a pasta que estava aberta; a listagem dela continua na tela.
            self.explorer
                .history
                .push(Spot::Folder(self.explorer.path.clone()));
        }
    }

    /// Liga ou desliga a tela do catálogo de mangá.
    pub(crate) fn toggle_mangas(&mut self, ctx: &egui::Context) {
        self.catalog.mangas_mode = !self.catalog.mangas_mode;
        self.catalog.catalog_mode = false;
        self.settings.current.catalog = false;
        self.catalog.search_page = false;
        self.playlists.active = None;
        self.explorer.scroll = 0.0;
        let _ = settings::save(&self.settings.current);
        if self.catalog.mangas_mode {
            self.explorer.history.push(Spot::Mangas);
            self.catalog.load_mangas(ctx);
        } else {
            self.explorer
                .history
                .push(Spot::Folder(self.explorer.path.clone()));
        }
    }
}

#[cfg(test)]
mod tests;
