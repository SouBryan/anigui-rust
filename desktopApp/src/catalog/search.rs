//! Busca no acervo, com o catálogo local de reserva.

use crate::app::App;
use crate::app::messages::Msg;
use crate::cloud::types::SearchResponse;
use crate::library::history::Spot;
use crate::session::client::session_client;
use eframe::egui;

impl App {
    /// Abre a página de resultados da busca atual.
    pub(crate) fn open_search_page(&mut self, ctx: &egui::Context) {
        if self.catalog.query.trim().is_empty() {
            return;
        }
        self.catalog.search_page = true;
        self.playlists.active = None;
        self.catalog.catalog_mode = false;
        self.catalog.mangas_mode = false;
        self.explorer.scroll = 0.0;
        self.explorer
            .history
            .push(Spot::Search(self.catalog.query.trim().to_owned()));
        // Se o popover já buscou esta consulta, não repete a chamada.
        if self.catalog.search.is_none()
            && self.catalog.hits.is_empty()
            && !self.catalog.search_loading
        {
            self.run_search(ctx);
        }
    }

    /// Busca no Anitsu: é a única fonte que sabe o que existe de verdade no acervo. O catálogo
    /// local (nomes do Jikan) só entra quando o servidor não responde ou não acha nada.
    pub(crate) fn run_search(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let q = self.catalog.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.catalog.search_loading = true;
        self.catalog.hits.clear();
        let Some(session) = self.session.value.clone() else {
            self.catalog.hits = self.catalog.search_hits_now();
            self.catalog.search = None;
            self.catalog.search_loading = false;
            return;
        };
        self.spawn(ctx, move || match session_client(session) {
            Ok((_, client)) => Msg::Searched(client.search(&q).map_err(|e| e.to_string())),
            Err(e) => Msg::Searched(Err(e.to_string())),
        });
    }

    /// Resultado da busca: o do servidor manda; vazio ou fora do ar, o catálogo local cobre.
    pub(crate) fn apply_searched(&mut self, result: Result<SearchResponse, String>) {
        self.catalog.search_loading = false;
        match result {
            // Resultado do servidor: guarda cru; a tela separa exatos e aproximados.
            Ok(s) if !s.results.is_empty() => {
                self.catalog.search = Some(s);
                self.catalog.hits.clear();
            }
            // Vazio ou fora do ar: o catálogo local cobre a consulta.
            _ => {
                self.catalog.hits = self.catalog.search_hits_now();
                self.catalog.search = Some(SearchResponse {
                    query: self.catalog.query.clone(),
                    results: Vec::new(),
                });
            }
        }
        self.rx = None;
    }
}

#[cfg(test)]
mod tests;
