//! Estado das telas de catálogo e as cargas em segundo plano.

use crate::app::App;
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

/// O que a thread de carga manda para a tela.
enum LoadMsg {
    Progress(usize, usize),
    Ready(Vec<Entry>),
    Failed(String),
}

/// Um catálogo (anime ou mangá): as obras, a carga em andamento e a letra escolhida na barra.
#[derive(Default)]
pub(crate) struct CatalogLoad {
    pub(crate) entries: Option<Vec<Entry>>,
    pub(crate) progress: Option<(usize, usize)>,
    pub(crate) error: Option<String>,
    rx: Option<Receiver<LoadMsg>>,
    /// Letra escolhida na barra de letras.
    pub(crate) letter: Option<char>,
}

/// Busca de um catálogo no servidor, avisando `(feitos, total)` pelo caminho.
type Fetch = fn(&mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String>;

impl CatalogLoad {
    fn from_cache(entries: Option<Vec<Entry>>) -> Self {
        Self {
            entries,
            ..Default::default()
        }
    }

    /// Já tem as obras ou uma carga em andamento.
    fn settled(&self) -> bool {
        self.entries.is_some() || self.rx.is_some()
    }

    fn start(&mut self, ctx: &egui::Context, fetch: Fetch) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.progress = Some((0, 0));
        self.error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(LoadMsg::Progress(done, total));
                ctx.request_repaint();
            };
            let msg = match fetch(&mut report) {
                Ok(entries) => LoadMsg::Ready(entries),
                Err(e) => LoadMsg::Failed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    /// Aplica uma mensagem. Devolve `true` quando a lista de obras é nova.
    fn apply(&mut self, msg: LoadMsg) -> bool {
        match msg {
            LoadMsg::Progress(done, total) => {
                self.progress = Some((done, total));
                false
            }
            LoadMsg::Ready(entries) => {
                self.entries = Some(entries);
                self.progress = None;
                self.error = None;
                true
            }
            LoadMsg::Failed(e) => {
                self.progress = None;
                self.error = Some(e);
                false
            }
        }
    }

    /// Lê as mensagens pendentes. `interrupted` é o erro mostrado se a thread sumir sem responder.
    /// Devolve `true` quando a lista de obras é nova.
    fn poll(&mut self, interrupted: &str) -> bool {
        let Some(rx) = self.rx.take() else {
            return false;
        };
        loop {
            match rx.try_recv() {
                Ok(msg @ LoadMsg::Progress(..)) => {
                    self.apply(msg);
                }
                Ok(msg) => return self.apply(msg),
                Err(TryRecvError::Empty) => {
                    self.rx = Some(rx);
                    return false;
                }
                Err(TryRecvError::Disconnected) => {
                    return self.apply(LoadMsg::Failed(interrupted.to_owned()));
                }
            }
        }
    }
}

/// Estado do catálogo: a busca do cabeçalho, o catálogo de anime, o de mangá e o cache de capas.
pub(crate) struct CatalogState {
    /// Texto da busca do cabeçalho e a última consulta que chegou a rodar.
    pub(crate) query: String,
    pub(crate) last_query: String,
    /// Quando a busca pode rodar: o cabeçalho espera o usuário parar de digitar.
    pub(crate) search_at: f64,
    /// Resultado da busca feita na nuvem.
    pub(crate) search: Option<SearchResponse>,
    /// Resultado da busca local dentro do catálogo (a página de busca).
    pub(crate) hits: Vec<Entry>,
    pub(crate) search_page: bool,
    pub(crate) search_loading: bool,
    /// Busca em andamento. Canal só dela: dividir o da pasta fazia uma apagar a resposta da outra.
    pub(crate) search_rx: Option<Receiver<Result<SearchResponse, String>>>,
    /// O painel do acervo está mostrando o catálogo, não uma pasta.
    pub(crate) catalog_mode: bool,
    /// Catálogo de anime.
    pub(crate) anime: CatalogLoad,
    pub(crate) mangas_mode: bool,
    /// Catálogo de mangá.
    pub(crate) mangas: CatalogLoad,
    /// Lista já filtrada da tela de mangá e a chave (busca, letra, tamanho do catálogo) que a gerou.
    /// Sem isso a grade refiltrava e clonava as 1.016 entradas a cada quadro.
    pub(crate) manga_filter: Vec<Entry>,
    pub(crate) manga_filter_for: Option<(String, Option<char>, usize)>,
    /// Capas baixadas, com orçamento de memória.
    pub(crate) covers: CoverCache<egui::TextureHandle>,
    pub(crate) cover_failed: HashSet<i64>,
    pub(crate) cover_tx: Sender<(i64, Option<Vec<u8>>)>,
    pub(crate) cover_rx: Receiver<(i64, Option<Vec<u8>>)>,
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
            search_rx: None,
            catalog_mode: false,
            anime: CatalogLoad::default(),
            mangas_mode: false,
            mangas: CatalogLoad::default(),
            manga_filter: Vec::new(),
            manga_filter_for: None,
            covers: CoverCache::new(COVER_BUDGET),
            cover_failed: HashSet::new(),
            cover_tx,
            cover_rx,
        }
    }
}

/// Bytes da capa, do disco ou da rede. Só imagem é gravada e só imagem é aceita do disco: uma página
/// de erro guardada por versão antiga é baixada de novo.
fn load_cover(url: &str, file: &std::path::Path) -> Option<Vec<u8>> {
    let is_image = |bytes: &Vec<u8>| image::guess_format(bytes).is_ok();
    if let Some(bytes) = std::fs::read(file).ok().filter(is_image) {
        return Some(bytes);
    }
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("AniGUI/0.3")
        .build()
        .ok()?;
    let resp = http.get(url).send().ok()?.error_for_status().ok()?;
    let bytes = Some(resp.bytes().ok()?.to_vec()).filter(is_image)?;
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = crate::platform::atomic::write(file, &bytes);
        crate::catalog::covers::prune_covers();
    }
    Some(bytes)
}

impl CatalogState {
    /// Estado inicial: os caches em disco entram agora; `demo` pula o disco (capturas do README).
    pub(crate) fn new(demo: bool, catalog_mode: bool) -> Self {
        Self {
            catalog_mode,
            anime: CatalogLoad::from_cache(if demo {
                None
            } else {
                anime_api::load_cache(anime_api::CACHE_SECS)
            }),
            mangas: CatalogLoad::from_cache(if demo {
                None
            } else {
                manga_api::load_cache(manga_api::CACHE_SECS)
            }),
            ..Default::default()
        }
    }
}

impl CatalogState {
    /// Carrega o catálogo de anime: do cache em disco, se ainda vale, ou do servidor.
    pub(crate) fn load_catalog(&mut self, ctx: &egui::Context) {
        if self.anime.settled() {
            return;
        }
        if let Some(entries) = anime_api::load_cache(anime_api::CACHE_SECS) {
            self.anime.entries = Some(entries);
            return;
        }
        self.anime.start(ctx, anime_api::fetch);
    }

    /// Carrega o catálogo de mangá da API própria. O cache já foi tentado no `new`.
    pub(crate) fn load_mangas(&mut self, ctx: &egui::Context) {
        if self.mangas.settled() {
            return;
        }
        self.mangas.start(ctx, manga_api::fetch);
    }

    /// Recolhe o que as cargas em segundo plano mandaram desde o último quadro.
    pub(crate) fn poll_loads(&mut self) {
        self.anime.poll("catálogo interrompido");
        if self.mangas.poll("catálogo de mangá interrompido") {
            self.manga_filter_for = None;
        }
    }

    /// Desiste da busca em andamento e esquece o resultado que estava na tela.
    pub(crate) fn cancel_search(&mut self) {
        self.search = None;
        self.search_rx = None;
        self.search_loading = false;
    }

    /// Cobre a busca: com catálogo em memória a filtragem é exata e local.
    pub(crate) fn search_hits_now(&self) -> Vec<Entry> {
        let Some(entries) = &self.anime.entries else {
            return Vec::new();
        };
        search(entries, &self.query)
            .into_iter()
            .take(400)
            .cloned()
            .collect()
    }

    /// Pede a capa da obra em segundo plano, do disco ou da rede, se ainda não veio.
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
            let bytes = load_cover(&url, &file);
            let _ = tx.send((id, bytes));
        });
    }

    /// Recolhe as capas que terminaram de carregar.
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
        let entries = self.catalog.mangas.entries.as_deref()?;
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
