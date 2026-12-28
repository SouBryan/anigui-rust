//! Estado das telas de catálogo e as cargas em segundo plano.

use crate::app::App;
use crate::app::messages::Msg;
use crate::catalog::covers::{COVER_BUDGET, CoverCache};
use crate::catalog::entry::{Entry, search};
use crate::catalog::{anime_api, manga, manga_api};
use crate::cloud::types::SearchResponse;
use crate::platform::paths;
use crate::reader::order::is_volume;
use crate::ui::images::decode_cover;
use eframe::egui;
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
/// Estado do catálogo: a busca do cabeçalho, o catálogo de anime, o de mangá e o cache de capas.
/// As duas telas são o mesmo desenho em cima de catálogos diferentes, por isso o prefixo `manga_`
/// marca tudo que é do segundo.
pub struct CatalogState {
    /// Texto da busca do cabeçalho e a última consulta que chegou a rodar.
    pub query: String,
    pub last_query: String,
    /// Quando a busca pode rodar: o cabeçalho espera o usuário parar de digitar.
    pub search_at: f64,
    /// Resultado da busca feita na nuvem.
    pub search: Option<SearchResponse>,
    /// Resultado da busca local dentro do catálogo (a página de busca).
    pub hits: Vec<Entry>,
    pub search_page: bool,
    pub search_loading: bool,
    /// O painel do acervo está mostrando o catálogo, não uma pasta.
    pub catalog_mode: bool,
    pub entries: Option<Vec<Entry>>,
    pub progress: Option<(usize, usize)>,
    pub error: Option<String>,
    pub rx: Option<Receiver<Msg>>,
    /// Letra escolhida na barra de letras do catálogo.
    pub letter: Option<char>,
    pub mangas_mode: bool,
    pub manga_entries: Option<Vec<Entry>>,
    pub manga_progress: Option<(usize, usize)>,
    pub manga_error: Option<String>,
    pub manga_rx: Option<Receiver<Msg>>,
    pub manga_letter: Option<char>,
    /// Lista já filtrada da tela de mangá e a chave (busca, letra, tamanho do catálogo) que a gerou.
    /// Sem isso a grade refiltrava e clonava as 1.016 entradas a cada quadro.
    pub manga_filter: Vec<Entry>,
    pub manga_filter_for: Option<(String, Option<char>, usize)>,
    /// Capas baixadas, com orçamento de memória.
    pub covers: CoverCache<egui::TextureHandle>,
    pub cover_failed: HashSet<i64>,
    pub cover_tx: Sender<(i64, Option<Vec<u8>>)>,
    pub cover_rx: Receiver<(i64, Option<Vec<u8>>)>,
}

impl Default for CatalogState {
    fn default() -> Self {
        let (cover_tx, cover_rx) = std::sync::mpsc::channel();
        Self {
            query: String::new(),
            last_query: String::new(),
            search_at: 0.0,
            search: None,
            hits: Vec::new(),
            search_page: false,
            search_loading: false,
            catalog_mode: false,
            entries: None,
            progress: None,
            error: None,
            rx: None,
            letter: None,
            mangas_mode: false,
            manga_entries: None,
            manga_progress: None,
            manga_error: None,
            manga_rx: None,
            manga_letter: None,
            manga_filter: Vec::new(),
            manga_filter_for: None,
            covers: CoverCache::new(COVER_BUDGET),
            cover_failed: HashSet::new(),
            cover_tx,
            cover_rx,
        }
    }
}

impl CatalogState {
    /// Estado inicial: os caches em disco entram agora; `demo` pula o disco (capturas do README).
    pub(crate) fn new(demo: bool, catalog_mode: bool) -> Self {
        Self {
            catalog_mode,
            entries: if demo {
                None
            } else {
                anime_api::load_cache(anime_api::CACHE_SECS)
            },
            manga_entries: if demo {
                None
            } else {
                manga_api::load_cache(manga_api::CACHE_SECS)
            },
            ..Default::default()
        }
    }
}

impl CatalogState {
    pub(crate) fn load_catalog(&mut self, ctx: &egui::Context) {
        if self.entries.is_some() || self.rx.is_some() {
            return;
        }
        if let Some(entries) = anime_api::load_cache(anime_api::CACHE_SECS) {
            self.entries = Some(entries);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.progress = Some((0, 0));
        self.error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::CatalogProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match anime_api::fetch(&mut report) {
                Ok(entries) => Msg::CatalogReady(entries),
                Err(e) => Msg::CatalogFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(crate) fn apply_catalog(&mut self, msg: Msg) {
        match msg {
            Msg::CatalogReady(entries) => {
                self.entries = Some(entries);
                self.progress = None;
                self.error = None;
            }
            Msg::CatalogFailed(e) => {
                self.progress = None;
                self.error = Some(e);
            }
            _ => {}
        }
    }

    /// Carrega o catálogo de mangá da API própria. O cache já foi tentado no `new`.
    pub(crate) fn load_mangas(&mut self, ctx: &egui::Context) {
        if self.manga_entries.is_some() || self.manga_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.manga_rx = Some(rx);
        self.manga_progress = Some((0, 0));
        self.manga_error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::MangaProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match manga_api::fetch(&mut report) {
                Ok(entries) => Msg::MangaReady(entries),
                Err(e) => Msg::MangaFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub(crate) fn apply_mangas(&mut self, msg: Msg) {
        match msg {
            Msg::MangaReady(entries) => {
                self.manga_entries = Some(entries);
                self.manga_filter_for = None;
                self.manga_progress = None;
                self.manga_error = None;
            }
            Msg::MangaFailed(e) => {
                self.manga_progress = None;
                self.manga_error = Some(e);
            }
            _ => {}
        }
    }

    /// Cobre a busca: com catálogo em memória a filtragem é exata e local.
    pub(crate) fn search_hits_now(&self) -> Vec<Entry> {
        let Some(entries) = &self.entries else {
            return Vec::new();
        };
        search(entries, &self.query)
            .into_iter()
            .take(400)
            .cloned()
            .collect()
    }

    pub(crate) fn ensure_cover(&mut self, entry: &Entry) {
        if entry.image.is_empty()
            || self.covers.contains(entry.id)
            || self.cover_failed.contains(&entry.id)
        {
            return;
        }
        if self.covers.pending_count() >= 4 {
            return;
        }
        self.covers.insert_pending(entry.id);
        let tx = self.cover_tx.clone();
        let id = entry.id;
        let url = entry.image.clone();
        std::thread::spawn(move || {
            let file = paths::data_dir().join("covers").join(format!("{id}.jpg"));
            let bytes = std::fs::read(&file).ok().or_else(|| {
                let http = reqwest::blocking::Client::builder()
                    .timeout(std::time::Duration::from_secs(12))
                    .user_agent("AniGUI/0.3")
                    .build()
                    .ok()?;
                let bytes = http.get(&url).send().ok()?.bytes().ok()?.to_vec();
                if let Some(dir) = file.parent() {
                    let _ = std::fs::create_dir_all(dir);
                    let _ = std::fs::write(&file, &bytes);
                }
                Some(bytes)
            });
            let _ = tx.send((id, bytes));
        });
    }

    pub(crate) fn poll_covers(&mut self, ctx: &egui::Context) {
        while let Ok((id, bytes)) = self.cover_rx.try_recv() {
            match bytes.and_then(|b| decode_cover(ctx, &b, id)) {
                Some(tex) => {
                    let [w, h] = tex.size();
                    let weight = (w as u64) * (h as u64) * 4;
                    self.covers.insert_loaded(id, tex, weight);
                }
                None => {
                    self.covers.remove(id);
                    self.cover_failed.insert(id);
                }
            }
        }
        if self.covers.has_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(240));
        }
    }
}

impl App {
    pub(crate) fn poll_catalog(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.catalog.rx.take() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(Msg::CatalogProgress(done, total)) => {
                    self.catalog.progress = Some((done, total))
                }
                Ok(msg @ Msg::CatalogReady(_)) | Ok(msg @ Msg::CatalogFailed(_)) => {
                    self.catalog.apply_catalog(msg);
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    self.catalog.rx = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.catalog.progress = None;
                    self.catalog.error = Some("catálogo interrompido".to_owned());
                    return;
                }
            }
        }
    }

    pub(crate) fn poll_mangas(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.catalog.manga_rx.take() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(Msg::MangaProgress(done, total)) => {
                    self.catalog.manga_progress = Some((done, total))
                }
                Ok(msg @ Msg::MangaReady(_)) | Ok(msg @ Msg::MangaFailed(_)) => {
                    self.catalog.apply_mangas(msg);
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    self.catalog.manga_rx = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.catalog.manga_progress = None;
                    self.catalog.manga_error = Some("catálogo de mangá interrompido".to_owned());
                    return;
                }
            }
        }
    }

    /// Volumes que a pasta aberta tem de fato, quando o catálogo de mangá diz que faltam. Fica fora das
    /// telas de catálogo, da busca e do contêiner de capítulos, onde `self.explorer.path` não é a pasta do título.
    /// Conta só [`is_volume`]: pasta guardada em contêiner fica sem selo, porque o número mentiria.
    pub(crate) fn manga_volume_gap(&self) -> Option<(usize, usize)> {
        if self.catalog.catalog_mode
            || self.catalog.mangas_mode
            || self.catalog.search_page
            || self.reader.container.is_some()
        {
            return None;
        }
        let entries = self.catalog.manga_entries.as_deref()?;
        let listing = self.explorer.listing.as_ref()?;
        let chapters = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && is_volume(&f.name))
            .count();
        manga::volume_gap(entries, &self.explorer.path, chapters)
    }
}

#[cfg(test)]
mod tests;
