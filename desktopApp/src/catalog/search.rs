//! Busca no acervo, com o catálogo local de reserva.

use crate::app::App;
use crate::cloud::types::SearchResponse;
use crate::library::history::Spot;
use crate::session::client::session_client;
use eframe::egui;
use std::sync::mpsc::TryRecvError;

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
        // Sem isto a espera da digitação repetiria a busca que o Enter já fez.
        self.catalog.last_query = self.catalog.query.clone();
        self.catalog.search_loading = true;
        self.catalog.hits.clear();
        let Some(session) = self.session.value.clone() else {
            self.catalog.hits = self.catalog.search_hits_now();
            self.catalog.search = None;
            self.catalog.search_loading = false;
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.catalog.search_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match session_client(session) {
                Ok((_, client)) => client.search(&q).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// Recolhe a resposta da busca em andamento.
    pub(crate) fn poll_search(&mut self) {
        let Some(rx) = &self.catalog.search_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("busca interrompida".to_owned()),
        };
        self.catalog.search_rx = None;
        self.apply_searched(result);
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
    }
}

#[cfg(test)]
mod tests;
