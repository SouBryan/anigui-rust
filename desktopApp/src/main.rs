//! AniGUI desktop: layout legado (painéis, sidebar de árvore, favoritos, transferências e modais)
//! e a mesma linguagem visual em toda a interface.

// Release é app de janela: sem console, fechar um terminal não derruba o AniGUI (exceto em testes).
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod anitsu;
mod auth;
mod cache;
mod catalog;
mod chapter;
mod config;
mod downloads;
mod external;
mod gallery;
mod history;
mod icons;
mod manga;
mod media;
mod player;
mod presence;
mod playlist;
mod progress;
mod settings;
mod theme;
mod theme_transition;
mod vault;

use std::collections::{BTreeSet, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};

use downloads::*;
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};
use history::*;
use icons::Icon;
use media::*;
use serde_json::Value;
use theme::*;

use anitsu::{DirectoryListing, FileInfo, SearchResponse};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Grid,
    List,
}

enum Phase {
    Loading,
    LoggedOut,
    LoggingIn,
    Ready,
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Modal {
    Settings,
    About,
}

enum Msg {
    Loaded {
        session: Value,
        listing: DirectoryListing,
        path: String,
        avatar: Option<Vec<u8>>,
        discord_name: Option<String>,
    },
    LoggedOut,
    Failed(String),
    /// Token salvo recusado: o vault não serve mais, tem que logar de novo.
    SessionExpired(String),
    Searched(Result<SearchResponse, String>),
    CatalogProgress(usize, usize),
    CatalogReady(Vec<catalog::Entry>),
    CatalogFailed(String),
    MangaProgress(usize, usize),
    MangaReady(Vec<catalog::Entry>),
    MangaFailed(String),
    FolderPlan {
        root: String,
        dirs_only: bool,
        dirs: Vec<String>,
        files: Vec<(String, String, i64)>,
    },
}

/// Alvo do menu de botão direito.
#[derive(Clone)]
enum CtxTarget {
    File { remote: String, name: String, size: i64 },
    Folder { path: String, name: String },
}

/// Tempo de espera antes de abrir o player, para um duplo clique (baixar) não tocar o episódio.
const PLAY_CLICK_DELAY: f64 = 0.32;

struct ExternalSession {
    child: std::process::Child,
    title: String,
    remote: Option<String>,
    started_at: i64,
}

struct App {
    frames_left: Option<u32>,
    screenshot_sent: bool,
    demo: bool,
    view: View,
    phase: Phase,
    session: Option<Value>,
    listing: Option<DirectoryListing>,
    path: String,
    history: History,
    query: String,
    last_query: String,
    search_at: f64,
    search: Option<SearchResponse>,
    search_hits: Vec<catalog::Entry>,
    search_page: bool,
    search_loading: bool,
    catalog_mode: bool,
    catalog: Option<Vec<catalog::Entry>>,
    catalog_progress: Option<(usize, usize)>,
    catalog_error: Option<String>,
    catalog_rx: Option<Receiver<Msg>>,
    catalog_letter: Option<char>,
    mangas_mode: bool,
    mangas: Option<Vec<catalog::Entry>>,
    mangas_progress: Option<(usize, usize)>,
    mangas_error: Option<String>,
    mangas_rx: Option<Receiver<Msg>>,
    mangas_letter: Option<char>,
    /// Lista já filtrada da tela de mangá e a chave (busca, letra, tamanho do catálogo) que a gerou.
    /// Sem isso a grade refiltrava e clonava as 1.016 entradas a cada quadro.
    mangas_filter: Vec<catalog::Entry>,
    mangas_filter_for: Option<(String, Option<char>, usize)>,
    covers: CoverCache<egui::TextureHandle>,
    cover_failed: HashSet<i64>,
    cover_tx: std::sync::mpsc::Sender<(i64, Option<Vec<u8>>)>,
    cover_rx: Receiver<(i64, Option<Vec<u8>>)>,
    scroll: f32,
    content_h: f32,
    /// Larguras [nome, tamanho, modificado] arrastadas no cabeçalho da lista; `None` = padrão proporcional.
    table_cols: Option<[f32; 3]>,
    sidebar_scroll: f32,
    transfer_scroll: f32,
    selected: BTreeSet<String>,
    favorites: Vec<String>,
    favorites_open: bool,
    playlists: playlist::Store,
    active_playlist: Option<u64>,
    /// Destino dos botões de adicionar; é o último escolhido no menu.
    pl_target: Option<u64>,
    pl_picker: bool,
    pl_picker_anchor: Option<Rect>,
    pl_pending: Vec<playlist::Item>,
    pl_rename: Option<String>,
    pl_rename_fresh: bool,
    pl_cover_picker: bool,
    pl_cover_anchor: Option<Rect>,
    /// Capa local em uso: nome do arquivo em `covers/` e a textura já carregada.
    pl_custom: Option<(String, Option<egui::TextureHandle>)>,
    pl_cover_error: Option<String>,
    twice_logo: Option<egui::TextureHandle>,
    queue: Vec<playlist::Item>,
    queue_pos: usize,
    queue_eof_handled: bool,
    /// Clique simples em episódio: (quando abrir, caminho remoto, título).
    play_click: Option<(f64, String, String)>,
    /// Pasta aberta por clique simples: (quando, caminho remoto, nome) — usado no duplo clique.
    folder_click: Option<(f64, String, String)>,
    /// Menu de botão direito: posição, alvo e quando abriu.
    ctx_menu: Option<(Pos2, CtxTarget, f64)>,
    /// Pasta aguardando confirmação de download (duplo clique).
    folder_confirm: Option<(String, String)>,
    /// Contêiner aberto no acervo: um `.zip`/`.rar` que guarda capítulos, não páginas. Os capítulos
    /// aparecem como arquivos comuns e só eles vão para o leitor.
    container: Option<Container>,
    /// Página em que cada capítulo parou, por caminho remoto. Reabrir volta onde estava.
    reader_progress: progress::Store,
    /// Playlist aguardando confirmação de exclusão.
    pl_delete: Option<u64>,
    /// Pasta sendo mapeada na nuvem e quantos itens já foram vistos.
    folder_plan: Option<String>,
    plan_seen: Arc<std::sync::atomic::AtomicUsize>,
    scan_rx: Option<Receiver<Msg>>,
    modal: Option<Modal>,
    profile_menu: bool,
    profile_anchor: Option<Rect>,
    discord_name: Option<String>,
    rx: Option<Receiver<Msg>>,
    jobs: Jobs,
    queue_at: f64,
    gate: Gate,
    avatar: Option<egui::TextureHandle>,
    settings: settings::Settings,
    settings_backup: Option<settings::Settings>,
    theme_transition: theme_transition::Transition,
    settings_error: Option<String>,
    player: Option<player::SharedPlayer>,
    player_title: String,
    player_remote: Option<String>,
    external_proc: Option<ExternalSession>,
    player_error: Option<String>,
    player_hidden: bool,
    player_fullscreen: bool,
    player_controls_at: f64,
    /// Arrastando o controle vertical de volume (mantém ele aberto fora do hover do ícone).
    player_volume_drag: bool,
    /// Último instante com o mouse no volume: o controle fica aberto um instante ao sair.
    player_volume_at: f64,
    /// Última mudança de volume: o balão com a porcentagem fica na tela um instante.
    player_volume_hint_at: f64,
    /// Teclas de volume seguradas (setas): toque = 5%, segurando = 10% a cada 0,25 s.
    player_vol_keys: VolumeKeys,
    /// Arquivo atual é só áudio: guarda volume separado do de vídeo.
    player_audio: bool,
    /// Posição vertical aplicada às legendas (100 = base do vídeo, padrão do mpv).
    player_sub_pos: f64,
    /// Capítulos do arquivo atual (abertura/encerramento), lidos quando a duração aparece.
    player_chapters: Vec<player::Chapter>,
    /// (título, duração) do arquivo a que `player_chapters` pertence.
    player_chapters_for: (String, f64),
    track_menu: Option<String>,
    pending_play: Option<String>,
    pending_read: Option<String>,
    /// Pasta pedida por `--folder`, aberta assim que a sessão carregar.
    pending_folder: Option<String>,
    reader: Option<Reader>,
    reader_seq: u64,
    presence: presence::Presence,
    reader_tx: std::sync::mpsc::Sender<ReaderMsg>,
    reader_rx: std::sync::mpsc::Receiver<ReaderMsg>,
    streams: Vec<external::Stream>,
    player_proxy: Option<external::Stream>,
    /// Por que a sessão salva caiu, mostrado na tela de login.
    login_note: Option<String>,
    /// URL de autorização em andamento, para copiar se o navegador não abrir.
    login_url: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, frames_left: Option<u32>, view: View, demo: bool) -> Self {
        let settings = settings::load();
        theme::set_mode(theme::Mode::parse(&settings.theme));
        install(&cc.egui_ctx);
        let catalog_mode = settings.catalog;
        let (cover_tx, cover_rx) = std::sync::mpsc::channel();
        let (reader_tx, reader_rx) = std::sync::mpsc::channel();
        let mut app = Self {
            frames_left,
            screenshot_sent: false,
            demo,
            view,
            phase: Phase::Loading,
            session: None,
            listing: None,
            path: String::new(),
            history: History::new(Spot::Folder(String::new())),
            query: String::new(),
            last_query: String::new(),
            search_at: 0.0,
            search: None,
            search_hits: Vec::new(),
            search_page: false,
            search_loading: false,
            catalog_mode,
            catalog: if demo { None } else { catalog::load_cache(catalog::CACHE_SECS) },
            catalog_progress: None,
            catalog_error: None,
            catalog_rx: None,
            catalog_letter: None,
            mangas_mode: false,
            mangas: if demo { None } else { manga::load_cache(manga::CACHE_SECS) },
            mangas_progress: None,
            mangas_error: None,
            mangas_rx: None,
            mangas_letter: None,
            mangas_filter: Vec::new(),
            mangas_filter_for: None,
            covers: CoverCache::new(COVER_BUDGET),
            cover_failed: HashSet::new(),
            cover_tx,
            cover_rx,
            scroll: 0.0,
            content_h: 0.0,
            table_cols: None,
            sidebar_scroll: 0.0,
            transfer_scroll: 0.0,
            selected: BTreeSet::new(),
            favorites: if demo { vec!["Animes".to_owned()] } else { load_favorites() },
            favorites_open: true,
            playlists: playlist::load(),
            active_playlist: None,
            pl_target: None,
            pl_picker: false,
            pl_picker_anchor: None,
            pl_pending: Vec::new(),
            pl_rename: None,
            pl_rename_fresh: false,
            pl_cover_picker: false,
            pl_cover_anchor: None,
            pl_custom: None,
            pl_cover_error: None,
            twice_logo: None,
            queue: Vec::new(),
            queue_pos: 0,
            queue_eof_handled: false,
            play_click: None,
            folder_click: None,
            ctx_menu: None,
            folder_confirm: None,
            container: None,
            reader_progress: if demo { progress::Store::new() } else { progress::load() },
            pl_delete: None,
            folder_plan: None,
            plan_seen: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            scan_rx: None,
            modal: None,
            profile_menu: false,
            profile_anchor: None,
            discord_name: None,
            rx: None,
            jobs: Arc::new(Mutex::new(if demo {
                Vec::new()
            } else {
                load_queue(std::path::Path::new(&settings.download_dir), Layout::parse(&settings.download_layout))
            })),
            queue_at: 0.0,
            gate: Arc::new((Mutex::new(0), Condvar::new())),
            avatar: None,
            settings,
            settings_backup: None,
            theme_transition: Default::default(),
            settings_error: None,
            player: None,
            player_title: String::new(),
            player_remote: None,
            external_proc: None,
            player_error: None,
            player_hidden: true,
            player_fullscreen: false,
            player_controls_at: 0.0,
            player_volume_drag: false,
            player_volume_at: 0.0,
            player_volume_hint_at: 0.0,
            player_vol_keys: VolumeKeys::default(),
            player_audio: false,
            player_sub_pos: 100.0,
            player_chapters: Vec::new(),
            player_chapters_for: (String::new(), 0.0),
            track_menu: None,
            pending_play: None,
            pending_read: None,
            pending_folder: None,
            reader: None,
            reader_seq: 0,
            presence: presence::Presence::start(),
            reader_tx,
            reader_rx,
            streams: Vec::new(),
            player_proxy: None,
            login_note: None,
            login_url: None,
        };
        if demo {
            app.phase = Phase::Ready;
            app.listing = Some(demo_listing());
            app.session = Some(serde_json::json!({"user": {"id": "demo"}}));
            app.discord_name = Some("Bryan_".to_owned());
        } else {
            app.load_start(&cc.egui_ctx);
        }
        if !demo {
            // O catálogo alimenta a busca local exata; o cache de 4 h evita repetir.
            app.load_catalog(&cc.egui_ctx);
        }
        let args: Vec<String> = std::env::args().collect();

        if let Some(path) = arg_value(&args, "--play") {
            let title = path.rsplit(['/', '\\']).next().unwrap_or("Player").to_owned();
            if !app.external_play(Some(&path), None, &title) {
                app.open_player_url(&cc.egui_ctx, path, title, None);
            }
        }
        if let Some(path) = arg_value(&args, "--play-remote") {
            app.pending_play = Some(path);
        }
        if let Some(path) = arg_value(&args, "--cbz") {
            app.pending_read = Some(path);
        }
        if let Some(path) = arg_value(&args, "--folder") {
            app.pending_folder = Some(path);
        }
        // Captura das imagens do README: estado inicial forçado por ANIGUI_SHOT_STATE.
        match std::env::var("ANIGUI_SHOT_STATE").as_deref() {
            Ok("list") => app.view = View::List,
            Ok("catalog") => {
                app.catalog_mode = true;
                app.active_playlist = None;
                app.load_catalog(&cc.egui_ctx);
            }
            Ok("mangas") => {
                app.mangas_mode = true;
                app.catalog_mode = false;
                app.active_playlist = None;
                if let Ok(q) = std::env::var("ANIGUI_SHOT_QUERY") {
                    app.query = q;
                }
                app.load_mangas(&cc.egui_ctx);
            }
            Ok("playlist") => {
                app.catalog_mode = false;
                app.active_playlist = app.playlists.playlists.first().map(|p| p.id);
            }
            Ok("search") => {
                app.query = std::env::var("ANIGUI_SHOT_QUERY").unwrap_or_else(|_| "re:zero".to_owned());
                app.search_page = true;
                app.scroll = 0.0;
            }
            Ok("settings") => {
                app.settings_backup = Some(app.settings.clone());
                app.modal = Some(Modal::Settings);
            }
            Ok("about") => app.modal = Some(Modal::About),
            _ => {}
        }
        // O histórico começa na tela que está na frente: com o catálogo como tela inicial, o
        // primeiro "Voltar" de uma pasta tem que cair no catálogo, não no Acervo.
        app.history = History::new(match app.active_playlist {
            Some(id) => Spot::Playlist(id),
            None if app.search_page => Spot::Search(app.query.trim().to_owned()),
            None if app.catalog_mode => Spot::Catalog,
            None if app.mangas_mode => Spot::Mangas,
            None => Spot::Folder(String::new()),
        });
        app
    }

    fn spawn(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, ctx: &egui::Context, remote: String, name: String, size: i64) {
        let dir = std::path::PathBuf::from(&self.settings.download_dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.settings_error = Some(format!("destino inválido: {e}"));
            return;
        }
        let added = {
            let mut jobs = self.jobs.lock().unwrap();
            enqueue_download(&mut jobs, &dir, Layout::parse(&self.settings.download_layout), remote, name, size)
        };
        if added {
            self.pump_queue(ctx);
        }
    }

    /// Começa os jobs de cima para baixo, respeitando os downloads simultâneos.
    fn pump_queue(&mut self, ctx: &egui::Context) {
        let limit = self.settings.concurrency.max(1) as usize;
        let mut start = Vec::new();
        {
            let Ok(jobs) = self.jobs.lock() else { return };
            let mut running = jobs
                .iter()
                .filter(|j| j.started && !j.finished && !j.cancelled && j.error.is_none())
                .count();
            for job in jobs.iter() {
                if running >= limit {
                    break;
                }
                // `pause` marcado = fila salva em disco esperando o "Retomar".
                if job.started
                    || job.finished
                    || job.cancelled
                    || job.error.is_some()
                    || job.pause.load(std::sync::atomic::Ordering::Relaxed)
                {
                    continue;
                }
                start.push(job.id);
                running += 1;
            }
        }
        for id in start {
            self.start_job(ctx, id);
        }
    }

    /// Inicia (ou retoma) o download do job. A pausa em andamento só alterna o flag.
    fn start_job(&mut self, ctx: &egui::Context, id: u64) {
        let Some(session) = self.session.clone() else { return };
        let (remote, dest, cancel, pause) = {
            let jobs = self.jobs.lock().unwrap();
            let Some(job) = jobs.iter().find(|j| j.id == id) else { return };
            if job.started {
                return;
            }
            (job.remote.clone(), job.dest.clone(), job.cancel.clone(), job.pause.clone())
        };
        let settings = self.settings.clone();
        let gate = self.gate.clone();
        let jobs = self.jobs.clone();
        if let Ok(mut jobs) = jobs.lock() {
            if let Some(job) = find_job_mut(&mut jobs, id) {
                job.started = true;
                job.waiting = true;
                job.cancelled = false;
                job.error = None;
                job.reset_speed();
            }
        }
        pause.store(false, std::sync::atomic::Ordering::Relaxed);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            acquire(&gate, settings.concurrency.max(1) as usize);
            // Downloads de pasta gravam em subdiretórios que podem não existir.
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut jobs) = jobs.lock() {
                if let Some(job) = find_job_mut(&mut jobs, id) {
                    job.waiting = false;
                }
            }
            ctx.request_repaint();

            let result = (|| -> Result<(), String> {
                let (_, client) = session_client(session)?;
                let mut report = |done: u64, total: u64| {
                    if let Ok(mut jobs) = jobs.lock() {
                        apply_job_progress(&mut jobs, id, done, total);
                    }
                    ctx.request_repaint();
                };
                let mut result;
                if settings.threads > 1 {
                    let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
                    result = client.download_parallel(&remote, &dest, settings.threads, cb, &cancel, &pause);
                    if matches!(result, Err(anitsu::Error::RangeIgnored)) {
                        anitsu::clear_parallel_parts(&dest);
                        result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                    }
                } else {
                    result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                }
                match result {
                    Ok(_) => Ok(()),
                    Err(anitsu::Error::Cancelled) => Err("__cancelled__".to_owned()),
                    Err(e) => Err(e.to_string()),
                }
            })();

            release(&gate);
            if let Ok(mut jobs) = jobs.lock() {
                finish_job(&mut jobs, id, result);
            }
            ctx.request_repaint();
        });
    }

    fn load_catalog(&mut self, ctx: &egui::Context) {
        if self.catalog.is_some() || self.catalog_rx.is_some() {
            return;
        }
        if let Some(entries) = catalog::load_cache(catalog::CACHE_SECS) {
            self.catalog = Some(entries);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.catalog_rx = Some(rx);
        self.catalog_progress = Some((0, 0));
        self.catalog_error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::CatalogProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match catalog::fetch(&mut report) {
                Ok(entries) => Msg::CatalogReady(entries),
                Err(e) => Msg::CatalogFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    fn poll_catalog(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.catalog_rx.take() else { return };
        loop {
            match rx.try_recv() {
                Ok(Msg::CatalogProgress(done, total)) => self.catalog_progress = Some((done, total)),
                Ok(msg @ Msg::CatalogReady(_)) | Ok(msg @ Msg::CatalogFailed(_)) => {
                    self.apply_catalog(msg);
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    self.catalog_rx = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.catalog_progress = None;
                    self.catalog_error = Some("catálogo interrompido".to_owned());
                    return;
                }
            }
        }
    }

    fn apply_catalog(&mut self, msg: Msg) {
        match msg {
            Msg::CatalogReady(entries) => {
                self.catalog = Some(entries);
                self.catalog_progress = None;
                self.catalog_error = None;
            }
            Msg::CatalogFailed(e) => {
                self.catalog_progress = None;
                self.catalog_error = Some(e);
            }
            _ => {}
        }
    }

    /// Carrega o catálogo de mangá da API própria. O cache já foi tentado no `new`.
    fn load_mangas(&mut self, ctx: &egui::Context) {
        if self.mangas.is_some() || self.mangas_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.mangas_rx = Some(rx);
        self.mangas_progress = Some((0, 0));
        self.mangas_error = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut report = |done: usize, total: usize| {
                let _ = tx.send(Msg::MangaProgress(done, total));
                ctx.request_repaint();
            };
            let msg = match manga::fetch(&mut report) {
                Ok(entries) => Msg::MangaReady(entries),
                Err(e) => Msg::MangaFailed(e),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    fn poll_mangas(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.mangas_rx.take() else { return };
        loop {
            match rx.try_recv() {
                Ok(Msg::MangaProgress(done, total)) => self.mangas_progress = Some((done, total)),
                Ok(msg @ Msg::MangaReady(_)) | Ok(msg @ Msg::MangaFailed(_)) => {
                    self.apply_mangas(msg);
                    return;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => {
                    self.mangas_rx = Some(rx);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.mangas_progress = None;
                    self.mangas_error = Some("catálogo de mangá interrompido".to_owned());
                    return;
                }
            }
        }
    }

    fn apply_mangas(&mut self, msg: Msg) {
        match msg {
            Msg::MangaReady(entries) => {
                self.mangas = Some(entries);
                self.mangas_filter_for = None;
                self.mangas_progress = None;
                self.mangas_error = None;
            }
            Msg::MangaFailed(e) => {
                self.mangas_progress = None;
                self.mangas_error = Some(e);
            }
            _ => {}
        }
    }

    /// Cobre a busca: com catálogo em memória a filtragem é exata e local.
    fn search_hits_now(&self) -> Vec<catalog::Entry> {
        let Some(entries) = &self.catalog else { return Vec::new() };
        catalog::search(entries, &self.query).into_iter().take(400).cloned().collect()
    }

    fn open_search_page(&mut self, ctx: &egui::Context) {
        if self.query.trim().is_empty() {
            return;
        }
        self.search_page = true;
        self.active_playlist = None;
        self.catalog_mode = false;
        self.mangas_mode = false;
        self.scroll = 0.0;
        self.history.push(Spot::Search(self.query.trim().to_owned()));
        // Se o popover já buscou esta consulta, não repete a chamada.
        if self.search.is_none() && self.search_hits.is_empty() && !self.search_loading {
            self.run_search(ctx);
        }
    }

    fn ensure_cover(&mut self, entry: &catalog::Entry) {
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
            let file = vault::data_dir().join("covers").join(format!("{id}.jpg"));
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

    fn poll_covers(&mut self, ctx: &egui::Context) {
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

    /// Capa local da playlist: lê `covers/<nome>` uma vez e guarda a textura.
    fn ensure_pl_cover(&mut self, ctx: &egui::Context, name: &str) {
        if self.pl_custom.as_ref().is_some_and(|(k, _)| k == name) {
            return;
        }
        let file = vault::data_dir().join("covers").join(name);
        let tex = std::fs::read(&file).ok().and_then(|b| decode_tex(ctx, &b, &format!("pl-{name}")));
        self.pl_custom = Some((name.to_owned(), tex));
    }

    fn set_cover(&mut self, id: u64, spec: Option<String>) {
        if let Some(pl) = self.playlists.get_mut(id) {
            pl.cover = spec;
        }
        self.pl_custom = None;
        self.save_playlists();
    }

    /// Copia uma imagem escolhida no disco para `covers/playlist-<id>.png` (reencodada, tamanho de capa).
    fn pick_cover_file(&mut self, id: u64) {
        let Some(path) = pick_image() else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.pl_cover_error = Some(format!("não abriu a imagem: {e}"));
                return;
            }
        };
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(_) => {
                self.pl_cover_error = Some("formato não suportado, use PNG ou JPG".to_owned());
                return;
            }
        };
        let dir = vault::data_dir().join("covers");
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("playlist-{id}.png");
        if let Err(e) = img.thumbnail(720, 1080).save(dir.join(&name)) {
            self.pl_cover_error = Some(format!("gravar capa: {e}"));
            return;
        }
        self.pl_cover_error = None;
        self.set_cover(id, Some(format!("file:{name}")));
        self.pl_cover_picker = false;
    }

    fn toggle_catalog(&mut self, ctx: &egui::Context) {
        self.catalog_mode = !self.catalog_mode;
        self.settings.catalog = self.catalog_mode;
        self.mangas_mode = false;
        self.search_page = false;
        self.active_playlist = None;
        self.scroll = 0.0;
        let _ = settings::save(&self.settings);
        if self.catalog_mode {
            self.history.push(Spot::Catalog);
            self.load_catalog(ctx);
        } else {
            // Volta para a pasta que estava aberta; a listagem dela continua na tela.
            self.history.push(Spot::Folder(self.path.clone()));
        }
    }

    fn toggle_mangas(&mut self, ctx: &egui::Context) {
        self.mangas_mode = !self.mangas_mode;
        self.catalog_mode = false;
        self.settings.catalog = false;
        self.search_page = false;
        self.active_playlist = None;
        self.scroll = 0.0;
        let _ = settings::save(&self.settings);
        if self.mangas_mode {
            self.history.push(Spot::Mangas);
            self.load_mangas(ctx);
        } else {
            self.history.push(Spot::Folder(self.path.clone()));
        }
    }

    fn save_queue(&self) {
        let items: Vec<QueueItem> = self
            .jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| j.is_active())
                    .map(|j| QueueItem {
                        name: j.name.clone(),
                        remote: j.remote.clone(),
                        dest: j.dest.display().to_string(),
                        done: j.done,
                        total: j.total,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let file = queue_file();
        if items.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&items) {
            let _ = std::fs::write(file, text);
        }
    }

    fn load_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Loading;
        self.spawn(ctx, || match load_saved() {
            Ok(None) => Msg::LoggedOut,
            Ok(Some(session)) => match session_client(session) {
                Ok((session, client)) => match client.list("") {
                    Ok(listing) => {
                        let avatar = fetch_avatar(&session);
                        let discord_name = discord_name(&session);
                        Msg::Loaded { session, listing, path: String::new(), avatar, discord_name }
                    }
                    Err(e) => Msg::Failed(e.to_string()),
                },
                Err(Failure::Session(e)) => Msg::SessionExpired(e),
                Err(e) => Msg::Failed(e.to_string()),
            },
            Err(e) => Msg::Failed(e.to_string()),
        });
    }

    fn login_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::LoggingIn;
        self.login_note = None;
        let (listener, url, verifier) = match auth::login_begin() {
            Ok(v) => v,
            Err(e) => {
                self.phase = Phase::Error(e.to_string());
                return;
            }
        };
        // Fica na tela de espera para dar para copiar o link se o navegador não abrir.
        self.login_url = Some(url.clone());
        self.spawn(ctx, move || {
            if let Err(e) = auth::open_url(&url) {
                eprintln!("login: {e}");
            }
            let session = match auth::login_wait(&listener, &verifier) {
                Ok(s) => s,
                Err(e) => return Msg::Failed(e.to_string()),
            };
            if let Ok(text) = serde_json::to_string(&session) {
                let _ = vault::save(&text);
            }
            match session_client(session) {
                Ok((session, client)) => match client.list("") {
                    Ok(listing) => {
                        let avatar = fetch_avatar(&session);
                        let discord_name = discord_name(&session);
                        Msg::Loaded { session, listing, path: String::new(), avatar, discord_name }
                    }
                    Err(e) => Msg::Failed(e.to_string()),
                },
                Err(Failure::Session(e)) => Msg::SessionExpired(e),
                Err(e) => Msg::Failed(e.to_string()),
            }
        });
    }

    /// Abre um episódio da pasta atual e deixa os vizinhos na fila, para o fim do ep puxar o próximo.
    fn open_player(&mut self, ctx: &egui::Context, remote: String, title: String) {
        let items = self.folder_items();
        if let Some(pos) = items.iter().position(|i| i.path == remote) {
            self.queue = items;
            self.queue_pos = pos;
            self.play_queue_current(ctx);
            return;
        }
        self.queue.clear();
        self.queue_pos = 0;
        self.open_remote(ctx, remote, title);
    }

    /// Abre um episódio sem mexer na fila: usado pela própria fila.
    fn open_remote(&mut self, ctx: &egui::Context, remote: String, title: String) {
        // Mangá abre no leitor próprio; o resto do não-mídia não tem como abrir.
        if chapter::is_chapter(&title) {
            self.open_reader(ctx, remote, title);
            return;
        }
        if !is_media(&title) {
            self.player_error = Some(
                chapter_note(&title)
                    .unwrap_or("não abre: só vídeo, áudio e mangá .cbz/.cbr/.rar")
                    .to_owned(),
            );
            return;
        }
        self.player_remote = Some(remote.clone());
        if self.external_play(None, Some(&remote), &title) {
            return;
        }
        // O libmpv que a gente empacota foi compilado com OpenSSL e sem CA: qualquer https falha na
        // verificação (não é o servidor). O proxy local, que os players externos já usam, faz o TLS
        // pelo reqwest e entrega http para o mpv; de quebra o Cookie da sessão não vai para o player.
        let cookie = self
            .session
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        let Some(cookie) = cookie else {
            self.open_player_url(ctx, remote_url(&remote), title, None);
            return;
        };
        match external::start_proxy(&remote, &cookie) {
            Ok((url, stream)) => {
                self.open_player_url(ctx, url, title, None);
                self.player_proxy = Some(stream);
            }
            Err(e) => self.player_error = Some(e),
        }
    }

    /// Abre o player quando a janela de duplo clique já passou (clique simples em episódio).
    fn flush_play_click(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some((at, remote, title)) = self.play_click.clone() else { return };
        if now < at {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
            return;
        }
        self.play_click = None;
        self.open_player(ctx, remote, title);
    }

    /// A pasta já abriu no primeiro clique, então o segundo clique cai na tela de carregamento:
    /// qualquer clique logo depois de abrir a pasta conta como duplo clique nela.
    fn check_folder_double(&mut self, ctx: &egui::Context) {
        let Some((at, path, name)) = self.folder_click.clone() else { return };
        if self.folder_confirm.is_some() {
            self.folder_click = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - at > PLAY_CLICK_DELAY {
            self.folder_click = None;
            return;
        }
        // Só conta enquanto a pasta ainda está abrindo; depois disso um clique é um clique.
        if matches!(self.phase, Phase::Loading) && is_folder_double(now - at, ctx.input(|i| i.pointer.any_click())) {
            self.folder_click = None;
            self.folder_confirm = Some((path, name));
        }
    }

    /// Lê a árvore da pasta na nuvem em thread própria (uma request por subpasta).
    fn start_folder_scan(&mut self, ctx: &egui::Context, root: String, name: String, dirs_only: bool) {
        let Some(session) = self.session.clone() else { return };
        self.plan_seen.store(0, std::sync::atomic::Ordering::Relaxed);
        self.folder_plan = Some(name.clone());
        let seen = self.plan_seen.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match session_client(session) {
                Ok((_, client)) => match scan_folder(&client, &root, &seen) {
                    Ok((dirs, files)) => Msg::FolderPlan { root, dirs_only, dirs, files },
                    Err(e) => Msg::Failed(e),
                },
                Err(e) => Msg::Failed(e.to_string()),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.scan_rx else { return };
        match rx.try_recv() {
            Ok(Msg::Failed(e)) => {
                self.scan_rx = None;
                self.folder_plan = None;
                // O aviso do rodapé é o único lugar do app que mostra erro fora de modal.
                self.player_error = Some(format!("não mapeou a pasta: {e}"));
            }
            Ok(msg) => {
                self.scan_rx = None;
                self.apply(ctx, msg);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.scan_rx = None;
                self.folder_plan = None;
            }
        }
    }

    /// Cria a árvore local e enfileira os vídeos mapeados, na ordem da nuvem.
    fn queue_plan(&mut self, ctx: &egui::Context, root: &str, dirs_only: bool, dirs: Vec<String>, files: Vec<(String, String, i64)>) {
        let dir = std::path::PathBuf::from(&self.settings.download_dir);
        let layout = Layout::parse(&self.settings.download_layout);
        // "Baixar somente pastas" existe para criar a árvore, então ignora a pasta única por anime.
        let tree = if dirs_only && layout == Layout::Anime { Layout::Acervo } else { layout };
        let base = dir.join(tree.folder_dir(root));
        if let Err(e) = std::fs::create_dir_all(&base) {
            self.settings_error = Some(format!("destino inválido: {e}"));
            return;
        }
        if tree != Layout::Anime {
            for sub in &dirs {
                let _ = std::fs::create_dir_all(base.join(local_rel(sub)));
            }
        }
        if dirs_only {
            return;
        }
        {
            let mut jobs = self.jobs.lock().unwrap();
            enqueue_plan_files(&mut jobs, &dir, layout, root, files);
        }
        self.pump_queue(ctx);
    }

    /// Menu de botão direito em episódio ou pasta.
    fn ctx_menu_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some((pos, target, opened)) = self.ctx_menu.clone() else { return };
        let rows: Vec<(&str, Icon)> = match &target {
            CtxTarget::File { .. } => vec![("Baixar episódio", Icon::Download), ("Reproduzir no player", Icon::Play)],
            CtxTarget::Folder { .. } => vec![
                ("Baixar a pasta", Icon::Download),
                ("Baixar somente pastas", Icon::Folder),
                ("Abrir pasta", Icon::ChevronRight),
            ],
        };
        let now = ui.input(|i| i.time);
        let w = 236.0;
        let row_h = 38.0;
        let h = 8.0 + row_h * rows.len() as f32 + 8.0;
        let panel = Rect::from_min_size(
            pos2(
                pos.x.min(full.right() - w - 8.0).max(full.left() + 8.0),
                pos.y.min(full.bottom() - h - 8.0).max(full.top() + 8.0),
            ),
            vec2(w, h),
        );
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let clicked = ui.input(|i| i.pointer.any_click());
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        // O clique que abre o menu é o mesmo que o fecharia: só fecha depois desse frame.
        if esc || (clicked && now - opened > 0.05 && pointer.map(|q| !panel.contains(q)).unwrap_or(true)) {
            self.ctx_menu = None;
            return;
        }
        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
        let mut pick = None;
        for (i, (label, icon)) in rows.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(panel.left() + 8.0, panel.top() + 8.0 + i as f32 * row_h),
                vec2(w - 16.0, row_h - 2.0),
            );
            let resp = ui.interact(row, ui.scope_id().with(("ctx-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(14.0, 14.0)),
                *icon,
                if resp.hovered() { FOREGROUND() } else { MUTED() },
                2.0,
            );
            text(p, pos2(row.left() + 34.0, row.center().y - 8.0), label, font(13.0, 500), FOREGROUND());
            if resp.clicked() {
                pick = Some(i);
            }
        }
        let Some(i) = pick else { return };
        self.ctx_menu = None;
        match target {
            CtxTarget::File { remote, name, size } => {
                if i == 0 {
                    self.start_download(ui.ctx(), remote, name, size);
                } else {
                    self.open_player(ui.ctx(), remote, name);
                }
            }
            CtxTarget::Folder { path, name } => match i {
                0 => self.start_folder_scan(ui.ctx(), path, name, false),
                1 => self.start_folder_scan(ui.ctx(), path, name, true),
                _ => self.go(ui.ctx(), path),
            },
        }
    }

    /// Confirmações: baixar pasta por duplo clique e excluir playlist.
    fn pending_confirm(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        if let Some((path, name)) = self.folder_confirm.clone() {
            let body = format!("«{name}» e todas as subpastas dentro dela. Só os vídeos; o que já existe é pulado.");
            if let Some(ok) = confirm_card(ui, p, full, "Baixar a pasta?", &body, "Baixar") {
                self.folder_confirm = None;
                if ok {
                    self.start_folder_scan(ui.ctx(), path, name, false);
                }
            }
            return;
        }
        let Some(id) = self.pl_delete else { return };
        let Some(pl) = self.playlists.get(id) else {
            self.pl_delete = None;
            return;
        };
        let body = format!(
            "«{}» some com os {} episódios da lista. Nenhum arquivo baixado é apagado.",
            pl.name,
            pl.items.len()
        );
        if let Some(ok) = confirm_card(ui, p, full, "Excluir a playlist?", &body, "Excluir") {
            self.pl_delete = None;
            if ok {
                self.playlists.remove(id);
                if self.active_playlist == Some(id) {
                    self.active_playlist = None;
                }
                if self.pl_target == Some(id) {
                    self.pl_target = None;
                }
                self.save_playlists();
            }
        }
    }

    fn save_playlists(&mut self) {
        if let Err(e) = playlist::save(&self.playlists) {
            if cfg!(debug_assertions) {
                eprintln!("playlist: {e}");
            }
        }
    }

    fn open_playlist(&mut self, ctx: &egui::Context, id: u64) {
        let spot = Spot::Playlist(id);
        self.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Destino dos botões de adicionar: playlist escolhida, a única existente ou o menu.
    fn add_to_playlist(&mut self, items: Vec<playlist::Item>) {
        if items.is_empty() {
            return;
        }
        if self.pl_target.and_then(|id| self.playlists.get(id)).is_none() && self.playlists.playlists.len() == 1 {
            self.pl_target = Some(self.playlists.playlists[0].id);
        }
        if let Some(id) = self.pl_target {
            if self.playlists.add(id, items) > 0 {
                self.save_playlists();
            }
            return;
        }
        self.pl_pending = items;
        self.pl_picker = true;
    }

    fn play_playlist(&mut self, ctx: &egui::Context, id: u64, start: usize, shuffle: bool) {
        let Some(pl) = self.playlists.get(id).cloned() else { return };
        if pl.items.is_empty() {
            return;
        }
        let start = start.min(pl.items.len() - 1);
        if shuffle {
            let chosen = pl.items[start].clone();
            let rest: Vec<playlist::Item> = pl.items.iter().filter(|i| i.path != chosen.path).cloned().collect();
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(7);
            let mut order = playlist::shuffled(&rest, seed);
            order.insert(0, chosen);
            self.queue = order;
            self.queue_pos = 0;
        } else {
            self.queue = pl.items;
            self.queue_pos = start;
        }
        self.play_queue_current(ctx);
    }

    fn play_queue_current(&mut self, ctx: &egui::Context) {
        let Some(item) = self.queue.get(self.queue_pos).cloned() else { return };
        self.queue_eof_handled = false;
        self.open_remote(ctx, item.path, item.name);
    }

    fn queue_step(&mut self, ctx: &egui::Context, delta: isize) {
        if self.queue.is_empty() {
            return;
        }
        let next = (self.queue_pos as isize + delta).clamp(0, self.queue.len() as isize - 1) as usize;
        if next == self.queue_pos {
            return;
        }
        self.queue_pos = next;
        self.play_queue_current(ctx);
    }

    /// Avança a fila quando o mpv termina o arquivo atual.
    fn poll_queue_end(&mut self, ctx: &egui::Context) {
        // Player fechado (ou externo) não tem eof para acompanhar.
        if self.player_hidden || self.queue_eof_handled || self.queue_pos + 1 >= self.queue.len() {
            return;
        }
        let Some(player) = self.player.clone() else { return };
        let ended = player.lock().map(|p| p.eof()).unwrap_or(false);
        if ended {
            self.queue_eof_handled = true;
            self.queue_step(ctx, 1);
        }
    }

    /// Se a preferência for MPV/VLC externo, abre por lá e devolve `true`.
    fn external_play(&mut self, local: Option<&str>, remote: Option<&str>, title: &str) -> bool {
        let Some(kind) = external::Kind::parse(&self.settings.player) else { return false };
        let cookie = self.session.as_ref().and_then(|s| auth::cookie_from_session(s).ok());
        let configured = match kind {
            external::Kind::Mpv => self.settings.mpv_path.clone(),
            external::Kind::Vlc => self.settings.vlc_path.clone(),
        };
        let res = if local.is_none() && remote.is_some() && self.queue.len() > 1 {
            if let Some(cookie) = cookie.as_deref() {
                let items: Vec<(&str, &str)> = self
                    .queue
                    .iter()
                    .map(|item| (item.name.as_str(), item.path.as_str()))
                    .collect();
                external::launch_queue(kind, &items, self.queue_pos, cookie, &configured)
            } else {
                external::launch(kind, title, local, None, &configured)
            }
        } else {
            let remote_pair = remote.and_then(|r| cookie.as_deref().map(|c| (r, c)));
            external::launch(kind, title, local, remote_pair, &configured)
        };
        match res {
            Ok(launch) => {
                if let Some(stream) = launch.stream {
                    self.streams.push(stream);
                }
                self.external_proc = Some(ExternalSession {
                    child: launch.child,
                    title: title.to_owned(),
                    remote: remote.map(str::to_owned),
                    started_at: presence::now(),
                });
                self.player_hidden = true;
                self.player_error = None;
                true
            }
            Err(e) => {
                self.player_error = Some(e);
                true
            }
        }
    }

    fn open_player_url(&mut self, ctx: &egui::Context, url: String, title: String, cookie: Option<String>) {
        self.player_proxy = None;
        self.player_audio = is_audio(&title);
        let volume = self.saved_player_volume();
        match player::Player::new(ctx.clone(), url, cookie) {
            Ok(p) => {
                p.set_volume(volume as f64);
                self.player = Some(Arc::new(Mutex::new(p)));
                self.player_title = title;
                self.player_hidden = false;
                self.player_error = None;
            }
            Err(e) => self.player_error = Some(e),
        }
    }

    fn select_theme(&mut self, ctx: &egui::Context, value: &str, origin: Pos2) {
        if self.settings.theme == value {
            return;
        }
        // O tema é imediato. Os demais campos do formulário ainda são rascunhos.
        let mut saved = self.settings_backup.as_ref().unwrap_or(&self.settings).clone();
        saved.theme = value.to_owned();
        if let Err(error) = settings::save(&saved) {
            self.settings_error = Some(error);
            return;
        }
        self.settings_backup = Some(saved);
        self.settings.theme = value.to_owned();
        self.theme_transition.start(ctx, origin, theme::Mode::parse(value));
    }

    fn close_modal(&mut self) {
        if let Some(backup) = self.settings_backup.take() {
            self.settings = backup;
        }
        self.settings_error = None;
        self.modal = None;
    }

    fn save_settings(&mut self, ctx: &egui::Context) {
        let clamped = self.settings.clone().clamped();
        if let Err(e) = std::fs::create_dir_all(&clamped.download_dir) {
            self.settings_error = Some(format!("destino inválido: {e}"));
            return;
        }
        match settings::save(&clamped) {
            Ok(()) => {
                theme::set_mode(theme::Mode::parse(&clamped.theme));
                ctx.set_visuals(theme::visuals());
                self.settings = clamped;
                self.settings_backup = None;
                self.settings_error = None;
                self.modal = None;
            }
            Err(e) => self.settings_error = Some(e),
        }
    }

    fn logout(&mut self) {
        vault::clear();
        self.session = None;
        self.listing = None;
        self.avatar = None;
        self.path.clear();
        self.history = History::new(Spot::Folder(String::new()));
        self.selected.clear();
        self.search = None;
        self.search_hits.clear();
        self.search_page = false;
        self.query.clear();
        self.profile_menu = false;
        self.discord_name = None;
        self.phase = Phase::LoggedOut;
        self.modal = None;
    }

    fn go(&mut self, ctx: &egui::Context, path: String) {
        let spot = Spot::Folder(path);
        self.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Mostra a tela de uma entrada do histórico. Devolve `false` quando a tela não existe mais
    /// (playlist excluída, busca sem consulta), para o voltar/avançar pular para a seguinte.
    fn show_spot(&mut self, ctx: &egui::Context, spot: Spot) -> bool {
        match spot {
            Spot::Folder(path) => {
                self.active_playlist = None;
                self.search_page = false;
                self.catalog_mode = false;
                self.mangas_mode = false;
                // A listagem da pasta ainda está na tela: voltar da playlist/catálogo não recarrega.
                if path == self.path && self.listing.is_some() && matches!(self.phase, Phase::Ready) {
                    return true;
                }
                self.go_internal(ctx, path);
                true
            }
            Spot::Playlist(id) => {
                if self.playlists.get(id).is_none() {
                    return false;
                }
                self.active_playlist = Some(id);
                self.pl_target = Some(id);
                self.pl_picker = false;
                self.catalog_mode = false;
                self.mangas_mode = false;
                self.search_page = false;
                self.scroll = 0.0;
                true
            }
            Spot::Catalog => {
                self.catalog_mode = true;
                self.mangas_mode = false;
                self.search_page = false;
                self.active_playlist = None;
                self.scroll = 0.0;
                self.load_catalog(ctx);
                true
            }
            Spot::Mangas => {
                self.mangas_mode = true;
                self.catalog_mode = false;
                self.search_page = false;
                self.active_playlist = None;
                self.scroll = 0.0;
                self.load_mangas(ctx);
                true
            }
            Spot::Search(query) => {
                if query.is_empty() {
                    return false;
                }
                self.query = query;
                self.last_query.clear();
                self.search = None;
                self.search_hits.clear();
                self.search_page = true;
                self.active_playlist = None;
                self.catalog_mode = false;
                self.mangas_mode = false;
                self.scroll = 0.0;
                self.run_search(ctx);
                true
            }
        }
    }

    fn go_internal(&mut self, ctx: &egui::Context, path: String) {
        if self.demo {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        self.phase = Phase::Loading;
        self.scroll = 0.0;
        self.container = None;
        self.search_page = false;
        self.catalog_mode = false;
        self.mangas_mode = false;
        self.search = None;
        self.selected.clear();
        // Pasta do acervo de mangá: o catálogo de volumes faz falta aqui (selo de incompleto), então
        // carrega na primeira visita em vez de esperar a tela Mangás.
        if path.starts_with("Mangás") && self.mangas.is_none() {
            self.load_mangas(ctx);
        }
        let target = path.clone();
        self.spawn(ctx, move || match session_client(session) {
            Ok((session, client)) => match client.list(&target) {
                Ok(listing) => Msg::Loaded {
                    session,
                    listing,
                    path: target,
                    avatar: None,
                    discord_name: None,
                },
                Err(e) => Msg::Failed(e.to_string()),
            },
            Err(e) => Msg::Failed(e.to_string()),
        });
    }

    fn go_back(&mut self, ctx: &egui::Context) {
        if self.container.take().is_some() {
            self.scroll = 0.0;
            return;
        }
        while let Some(spot) = self.history.back() {
            if self.show_spot(ctx, spot) {
                return;
            }
        }
    }

    fn go_forward(&mut self, ctx: &egui::Context) {
        if self.container.take().is_some() {
            self.scroll = 0.0;
            return;
        }
        while let Some(spot) = self.history.forward() {
            if self.show_spot(ctx, spot) {
                return;
            }
        }
    }

    fn go_up(&mut self, ctx: &egui::Context) {
        // Sair do contêiner volta para a pasta dele, sem recarregar nada.
        if self.container.take().is_some() {
            self.scroll = 0.0;
            return;
        }
        if self.path.is_empty() {
            return;
        }
        let parent = match self.path.rsplit_once('/') {
            Some((p, _)) => p.to_owned(),
            None => String::new(),
        };
        self.go(ctx, parent);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let current = self.path.clone();
        self.go_internal(ctx, current);
    }

    fn toggle_favorite(&mut self, path: &str) {
        if let Some(pos) = self.favorites.iter().position(|f| f == path) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(path.to_owned());
        }
        if !self.demo {
            let _ = save_favorites(&self.favorites);
        }
    }

    fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|f| f == path)
    }

    /// Busca no Anitsu: é a única fonte que sabe o que existe de verdade no acervo. O catálogo
    /// local (nomes do Jikan) só entra quando o servidor não responde ou não acha nada.
    fn run_search(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.search_loading = true;
        self.search_hits.clear();
        let Some(session) = self.session.clone() else {
            self.search_hits = self.search_hits_now();
            self.search = None;
            self.search_loading = false;
            return;
        };
        self.spawn(ctx, move || match session_client(session) {
            Ok((_, client)) => Msg::Searched(client.search(&q).map_err(|e| e.to_string())),
            Err(e) => Msg::Searched(Err(e.to_string())),
        });
    }

    fn apply(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Loaded {
                session,
                listing,
                path,
                avatar,
                discord_name,
            } => {
                self.session = Some(session);
                self.listing = Some(listing);
                self.path = path;
                self.phase = Phase::Ready;
                self.rx = None;
                self.login_note = None;
                self.login_url = None;
                self.scroll = 0.0;
                self.selected.clear();
                if let Some(name) = discord_name {
                    self.discord_name = Some(name);
                }
                if let Some(bytes) = avatar {
                    if let Some(tex) = decode_avatar(ctx, &bytes) {
                        self.avatar = Some(tex);
                    }
                }
                if let Some(remote) = self.pending_play.take() {
                    let title = remote.rsplit('/').next().unwrap_or("Player").to_owned();
                    self.open_player(ctx, remote, title);
                }
                if let Some(path) = self.pending_folder.take() {
                    self.go(ctx, path);
                    return;
                }
                if let Some(remote) = self.pending_read.take() {
                    let title = remote.rsplit('/').next().unwrap_or("Mangá").to_owned();
                    self.open_reader(ctx, remote, title);
                }
                if !self.demo && self.catalog.is_none() {
                    self.load_catalog(ctx);
                }
            }
            Msg::LoggedOut => {
                self.session = None;
                self.listing = None;
                self.login_note = None;
                self.login_url = None;
                self.phase = Phase::LoggedOut;
                self.rx = None;
            }
            // Token recusado: jogar fora a sessão salva e cair no login, em vez de repetir o erro.
            Msg::SessionExpired(e) => {
                vault::clear();
                self.session = None;
                self.listing = None;
                self.login_note = Some(e);
                self.login_url = None;
                self.phase = Phase::LoggedOut;
                self.rx = None;
            }
            Msg::Failed(e) => {
                self.login_url = None;
                if e.contains("HTTP 401") {
                    vault::clear();
                    self.session = None;
                    self.listing = None;
                    self.phase = Phase::LoggedOut;
                } else {
                    self.phase = Phase::Error(e);
                }
                self.rx = None;
            }
            Msg::Searched(result) => {
                self.search_loading = false;
                match result {
                    // Resultado do servidor: guarda cru; a tela separa exatos e aproximados.
                    Ok(s) if !s.results.is_empty() => {
                        self.search = Some(s);
                        self.search_hits.clear();
                    }
                    // Vazio ou fora do ar: o catálogo local cobre a consulta.
                    _ => {
                        self.search_hits = self.search_hits_now();
                        self.search =
                            Some(SearchResponse { query: self.query.clone(), results: Vec::new() });
                    }
                }
                self.rx = None;
            }
            Msg::CatalogProgress(done, total) => self.catalog_progress = Some((done, total)),
            Msg::CatalogReady(entries) => {
                self.catalog = Some(entries);
                self.catalog_progress = None;
                self.catalog_error = None;
            }
            Msg::CatalogFailed(e) => {
                self.catalog_progress = None;
                self.catalog_error = Some(e);
            }
            Msg::MangaProgress(done, total) => self.mangas_progress = Some((done, total)),
            Msg::MangaReady(entries) => {
                self.mangas = Some(entries);
                self.mangas_progress = None;
                self.mangas_error = None;
            }
            Msg::MangaFailed(e) => {
                self.mangas_progress = None;
                self.mangas_error = Some(e);
            }
            Msg::FolderPlan { root, dirs_only, dirs, files } => {
                self.folder_plan = None;
                self.queue_plan(ctx, &root, dirs_only, dirs, files);
            }
        }
        ctx.request_repaint();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_reader(ctx);
        self.update_presence();
        // Erro do mpv (link quebrado, TLS, codec) vira aviso: senão o player fica em 00:00 mudo.
        if let Some(player) = self.player.as_ref() {
            let mut guard = player.lock().unwrap();
            guard.poll_logs();
            let err = guard.take_mpv_error();
            drop(guard);
            if let Some(e) = err {
                self.player_error = Some(e);
            }
        }
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(msg) => self.apply(ctx, msg),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
            }
        }
    }

    fn counts(&self) -> (usize, usize, i64) {
        match &self.listing {
            Some(l) => {
                let folders = l.files.iter().filter(|f| f.is_directory).count();
                let bytes: i64 = l.files.iter().filter(|f| !f.is_directory).map(|f| f.size.max(0)).sum();
                (folders, l.files.len() - folders, bytes)
            }
            None => (0, 0, 0),
        }
    }

    /// Volumes que a pasta aberta tem de fato, quando o catálogo de mangá diz que faltam. Fica fora das
    /// telas de catálogo, da busca e do contêiner de capítulos, onde `self.path` não é a pasta do título.
    /// Conta só [`is_volume`]: pasta guardada em contêiner fica sem selo, porque o número mentiria.
    fn manga_volume_gap(&self) -> Option<(usize, usize)> {
        if self.catalog_mode || self.mangas_mode || self.search_page || self.container.is_some() {
            return None;
        }
        let entries = self.mangas.as_deref()?;
        let listing = self.listing.as_ref()?;
        let chapters = listing.files.iter().filter(|f| !f.is_directory && is_volume(&f.name)).count();
        manga::volume_gap(entries, &self.path, chapters)
    }

    fn show_connect_modal(&self) -> bool {
        self.listing.is_none() && !matches!(self.phase, Phase::Ready)
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter().clone();
        let full = ui.max_rect();
        if theme::is_twice() {
            paint_twice_background(&painter, full);
        } else {
            painter.rect_filled(full, CornerRadius::ZERO, BACKGROUND());
        }

        // Leitor de mangá: teclado. Setas/PageUp/PageDown respeitam o modo de leitura; espaço
        // avança, Home/End vão às pontas, F alterna o encaixe, +/- o zoom e 0 volta a 100%.
        if self.reader.is_some() {
            let mode = ReaderMode::of(&self.settings);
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
                .as_ref()
                .map(|r| (r.index, r.pages.len().saturating_sub(1)))
                .unwrap_or((0, 0));
            if esc {
                self.close_reader();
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

        // Player aberto também é overlay: sem isto, clicar fora do card navega por acidente.
        let player_open = self.player.is_some() && !self.player_hidden;
        let has_overlay = self.show_connect_modal()
            || self.modal.is_some()
            || self.folder_confirm.is_some()
            || self.pl_delete.is_some()
            || player_open
            || self.reader.is_some();

        let (browser_rect, transfer_rect) = if full.width() < 960.0 {
            let transfer_h = 200.0_f32.min((full.height() - 48.0) * 0.35).max(140.0);
            let b = Rect::from_min_max(
                pos2(full.left() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0, (full.bottom() - 16.0 - transfer_h - 16.0).max(full.top() + 200.0)),
            );
            let t = Rect::from_min_max(
                pos2(full.left() + 16.0, b.bottom() + 16.0),
                pos2(full.right() - 16.0, full.bottom() - 16.0),
            );
            (b, t)
        } else {
            let transfer_w = if full.width() >= 1120.0 {
                TRANSFER_PANEL_WIDTH
            } else {
                280.0
            };
            let b = Rect::from_min_max(
                pos2(full.left() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0 - transfer_w - 16.0, full.bottom() - 16.0),
            );
            let t = Rect::from_min_max(
                pos2(b.right() + 16.0, full.top() + 16.0),
                pos2(full.right() - 16.0, full.bottom() - 16.0),
            );
            (b, t)
        };

        ui.add_enabled_ui(!has_overlay, |ui| {
            self.browser_panel(ui, &painter, browser_rect);
            self.transfer_panel(ui, &painter, transfer_rect);
        });

        if !has_overlay {
            self.notices(ui, &painter, browser_rect);
        }

        if self.show_connect_modal() {
            self.connect_modal(ui, &painter, full);
        } else if let Some(modal) = self.modal {
            self.other_modal(ui, &painter, full, modal);
        }
        self.player_overlay(ui, &painter, full);
        self.reader_overlay(ui, &painter, full);
        self.pending_confirm(ui, &painter, full);
        self.ctx_menu_ui(ui, &painter, full);

        if let Some(err) = self.player_error.clone() {
            let r = Rect::from_center_size(
                pos2(full.center().x, full.bottom() - 30.0),
                vec2((full.width() - 80.0).min(760.0), 40.0),
            );
            draw_panel(&painter, r, RADIUS_TABLE);
            text(&painter, pos2(r.left() + 14.0, r.center().y - 9.0), &truncate(&err, 96), font(12.0, 400), DESTRUCTIVE());
            if ui.interact(r, ui.scope_id().with("player-toast"), Sense::click()).clicked() {
                self.player_error = None;
            }
        }
    }

    /// Os avisos do canto do explorador, empilhados: primeiro o da estrela (uma vez só) e depois o
    /// do acervo, que volta a cada período configurado.
    fn notices(&mut self, ui: &mut egui::Ui, p: &egui::Painter, panel: Rect) {
        let mut top = notice_top(panel);
        if !self.settings.star_notice_hidden {
            self.star_notice(ui, p, notice_rect(panel, top, STAR_NOTICE_H));
            top += STAR_NOTICE_H + NOTICE_GAP;
        }
        let due = acervo_notice_due(
            self.settings.acervo_notice_last,
            &self.settings.acervo_notice_period,
            cache::now(),
        );
        if due {
            self.acervo_notice(ui, p, notice_rect(panel, top, ACERVO_NOTICE_H));
        }
    }

    /// Aviso para dar estrela no GitHub: um card no canto de cima do explorador, com um botão que
    /// abre o repositório e outro que só fecha. Qualquer um dos dois desliga o aviso para sempre.
    fn star_notice(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        draw_panel(p, card, RADIUS_CARD);
        let font_title = font(13.0, if theme::is_twice() { 700 } else { 600 });
        let font_body = font(12.0, 400);
        let inner = card.width() - 28.0;
        let title = truncate_w(p, STAR_NOTICE_TITLE, font_title.clone(), inner);
        text(p, pos2(card.left() + 14.0, card.top() + 12.0), &title, font_title, FOREGROUND());
        let body = truncate_w(p, STAR_NOTICE_BODY, font_body.clone(), inner);
        text(p, pos2(card.left() + 14.0, card.top() + 34.0), &body, font_body, MUTED());

        let (close, star) = star_notice_buttons(card);
        let closed = notice_button(
            ui,
            p,
            close,
            ui.scope_id().with("star-notice-close"),
            Icon::Heart,
            "Já dei",
            false,
            "Fechar, já dei uma estrela",
        )
        .clicked();
        let starred = notice_button(
            ui,
            p,
            star,
            ui.scope_id().with("star-notice-star"),
            Icon::Star,
            "Dar estrela",
            true,
            "Abrir o repositório no GitHub",
        )
        .clicked();
        if starred && let Err(e) = auth::open_url(STAR_NOTICE_URL) {
            self.player_error = Some(format!("abrir o GitHub: {e}"));
        }
        if closed || starred {
            self.settings.star_notice_hidden = true;
            let _ = settings::save(&self.settings);
        }
    }

    /// Aviso de inatividade do acervo: um botão abre o site no navegador e o aviso só volta depois
    /// do período configurado.
    fn acervo_notice(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        draw_panel(p, card, RADIUS_CARD);
        let font_title = font(13.0, if theme::is_twice() { 700 } else { 600 });
        let font_body = font(11.0, 400);
        let inner = card.width() - 28.0;
        let title = truncate_w(p, ACERVO_NOTICE_TITLE, font_title.clone(), inner);
        text(p, pos2(card.left() + 14.0, card.top() + 10.0), &title, font_title, FOREGROUND());
        for (i, line) in [ACERVO_NOTICE_LINE_1, ACERVO_NOTICE_LINE_2].into_iter().enumerate() {
            let line = truncate_w(p, line, font_body.clone(), inner);
            let y = card.top() + 30.0 + i as f32 * 14.0;
            text(p, pos2(card.left() + 14.0, y), &line, font_body.clone(), MUTED());
        }
        let open = notice_button(
            ui,
            p,
            acervo_notice_button(card),
            ui.scope_id().with("acervo-notice-open"),
            Icon::Cloud,
            "Abrir o acervo",
            true,
            "Abrir o acervo no navegador",
        )
        .clicked();
        if open {
            if let Err(e) = auth::open_url(config::site_url()) {
                self.player_error = Some(format!("abrir o acervo: {e}"));
            }
            self.settings.acervo_notice_last = cache::now();
            let _ = settings::save(&self.settings);
        }
    }

    fn browser_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        // Reserve a borda antes de pintar os fundos e registrar os cliques dos filhos.
        let rect = rect.shrink(if theme::is_twice() { 2.0 } else { 1.0 });
        let header_h = if rect.width() < 910.0 { 100.0 } else { 60.0 };
        let stacked = self.active_playlist.is_none()
            && rect.width() < if self.selected.is_empty() { 820.0 } else { 1080.0 };
        let footer_h = if stacked { 84.0 } else { 44.0 };
        let header_rect = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        let footer_rect = Rect::from_min_size(pos2(rect.left(), rect.bottom() - footer_h), vec2(rect.width(), footer_h));
        let body_rect = Rect::from_min_max(
            pos2(rect.left(), header_rect.bottom()),
            pos2(rect.right(), footer_rect.top()),
        );

        let search_anchor = self.browser_header(ui, p, header_rect);

        let show_sidebar = body_rect.width() >= 680.0;
        let explorer_rect = if show_sidebar {
            let sidebar_rect = Rect::from_min_size(body_rect.min, vec2(SIDEBAR_WIDTH, body_rect.height()));
            self.sidebar(ui, p, sidebar_rect);
            p.vline(
                sidebar_rect.right(),
                body_rect.top()..=body_rect.bottom(),
                Stroke::new(1.0, BORDER_HALF()),
            );
            Rect::from_min_max(pos2(sidebar_rect.right() + 1.0, body_rect.top()), body_rect.max)
        } else {
            body_rect
        };

        if theme::is_twice() {
            paint_twice_background(p, explorer_rect);
        }
        self.explorer_content(ui, p, explorer_rect);
        self.explorer_footer(ui, p, footer_rect);

        // Popover de sugestões de busca por cima do conteúdo do explorador.
        if let Some(anchor) = search_anchor {
            self.search_popover(ui, p, anchor);
        }
        self.profile_menu_ui(ui, p);
        self.playlist_picker_ui(ui, p);
    }

    /// Menu da conta (Configurações, Sobre, Sair), no estilo do legado.
    fn profile_menu_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        let Some(anchor) = self.profile_anchor else { return };
        if !self.profile_menu {
            return;
        }
        let items = [
            (Icon::Settings, "Configurações", false),
            (Icon::Info, "Sobre", false),
            (Icon::ArrowLeft, "Logout", true),
        ];
        let w = 210.0;
        let row_h = 42.0;
        let sep = 1.0;
        let h = 8.0 + row_h * 2.0 + sep + row_h + 8.0;
        let x = (anchor.right() - w).max(12.0);
        let panel = Rect::from_min_size(pos2(x, anchor.bottom() + 6.0), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        let clicked_any = ui.input(|i| i.pointer.any_click());
        if clicked_any
            && pointer
                .map(|pos| !panel.contains(pos) && !anchor.contains(pos))
                .unwrap_or(false)
        {
            self.profile_menu = false;
            return;
        }

        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);

        let mut action = None;
        for (i, (icon, label, danger)) in items.iter().enumerate() {
            let y = panel.top() + 8.0
                + match i {
                    0 => 0.0,
                    1 => row_h,
                    _ => row_h * 2.0 + sep,
                };
            let row = Rect::from_min_size(pos2(panel.left() + 6.0, y), vec2(w - 12.0, row_h));
            let resp = ui.interact(row, ui.scope_id().with(("profile-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            let color = if *danger {
                if resp.hovered() { DESTRUCTIVE() } else { PRIMARY() }
            } else if *label == "Sobre" && self.modal == Some(Modal::About) {
                PRIMARY()
            } else {
                FOREGROUND()
            };
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 20.0, row.center().y), vec2(16.0, 16.0)),
                *icon,
                color,
                2.0,
            );
            text(p, pos2(row.left() + 40.0, row.center().y - 9.0), label, font(14.0, 500), color);
            if resp.clicked() {
                action = Some(i);
            }
            if i == 1 {
                p.hline(
                    panel.left() + 12.0..=panel.right() - 12.0,
                    panel.top() + 8.0 + row_h * 2.0 + sep / 2.0,
                    Stroke::new(1.0, BORDER_HALF()),
                );
            }
        }

        match action {
            Some(0) => {
                self.settings_backup = Some(self.settings.clone());
                self.settings_error = None;
                self.modal = Some(Modal::Settings);
            }
            Some(1) => self.modal = Some(Modal::About),
            Some(2) => self.logout(),
            _ => {}
        }
        if action.is_some() {
            self.profile_menu = false;
        }
    }

    fn browser_header(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> Option<Rect> {
        p.hline(rect.left()..=rect.right(), rect.bottom(), Stroke::new(1.0, BORDER_HALF()));

        let neon = is_twice_dark();
        let stacked = rect.height() > 60.0;
        let cy = rect.top() + 30.0;
        let mut x = rect.left() + 16.0;

        // Marca AniGUI (ou twice stans + tag galeria no tema TWICE).
        if theme::is_twice() {
            if self.twice_logo.is_none() {
                if let Ok(img) = image::load_from_memory(include_bytes!("../assets/twice.png")) {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.twice_logo = Some(ui.ctx().load_texture("twice-logo", color, egui::TextureOptions::LINEAR));
                }
            }
            if let Some(tex) = &self.twice_logo {
                let logo_r = Rect::from_min_size(pos2(x, cy - 15.0), vec2(34.0, 30.0));
                p.image(tex.id(), logo_r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), WHITE());
                x += 34.0 + 8.0;
            }
            x += text(p, pos2(x, cy - 11.0), "anigui", font(20.0, if neon { 800 } else { 700 }), FOREGROUND());
            x += 8.0;
            let tag_w = text_width_p(p, "galeria", font(11.0, 700)) + 16.0;
            let tag_r = Rect::from_min_size(pos2(x, cy - 10.0), vec2(tag_w, 20.0));
            if neon {
                twice_glow(p, tag_r.shrink(1.0), CornerRadius::same(10), APRICOT, 16);
            }
            p.rect_filled(tag_r, CornerRadius::same(10), Color32::from_rgb(0xfc, 0xc8, 0x9b));
            p.rect_stroke(tag_r, CornerRadius::same(10), Stroke::new(1.5, BORDER()), StrokeKind::Inside);
            text(p, pos2(tag_r.left() + 8.0, tag_r.center().y - 6.5), "galeria", font(11.0, 700), INK);
            x += tag_w + 12.0;
        } else {
            let logo = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
            gradient_rect(p, logo, 10, PRIMARY(), PRIMARY_70());
            icons::draw(p, Rect::from_center_size(logo.center(), vec2(18.0, 18.0)), Icon::Cloud, WHITE(), 2.0);
            x += 32.0 + 10.0;
            x += text(p, pos2(x, cy - 10.0), "Ani", font(18.0, 700), FOREGROUND());
            x += text(p, pos2(x, cy - 10.0), "GUI", font(18.0, 700), PRIMARY());
            x += 14.0;
        }

        let header_y = cy;
        let cy = if stacked {
            x = rect.left() + 12.0;
            rect.bottom() - 24.0
        } else {
            p.vline(x, (cy - 12.0)..=(cy + 12.0), Stroke::new(1.0, BORDER_HALF()));
            x += 12.0;
            cy
        };

        // Controles de navegação (Voltar, Avançar, Subir, Atualizar).
        // O histórico guarda a tela inteira (pasta, playlist, catálogo, busca).
        let can_back = self.history.can_back();
        let can_fwd = self.history.can_forward();
        let can_up = !self.path.is_empty();

        let back_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, back_r, ui.scope_id().with("nav-back"), Icon::ArrowLeft, FOREGROUND(), can_back, "Voltar").clicked() {
            self.go_back(ui.ctx());
        }
        x += 36.0;

        let fwd_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, fwd_r, ui.scope_id().with("nav-fwd"), Icon::ArrowRight, FOREGROUND(), can_fwd, "Avançar").clicked() {
            self.go_forward(ui.ctx());
        }
        x += 36.0;

        let up_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, up_r, ui.scope_id().with("nav-up"), Icon::ArrowUp, FOREGROUND(), can_up, "Subir um nível").clicked() {
            self.go_up(ui.ctx());
        }
        x += 36.0;

        let ref_r = Rect::from_min_size(pos2(x, cy - 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, ref_r, ui.scope_id().with("nav-refresh"), Icon::RefreshCw, FOREGROUND(), !self.demo && self.session.is_some(), "Atualizar").clicked() {
            self.refresh(ui.ctx());
        }
        x += 44.0;

        let nav_y = cy;
        let cy = header_y;
        // Controles da direita: utilitários, view toggle e busca compacta.
        let mut rx = rect.right() - 16.0;

        let profile_name = self
            .discord_name
            .clone()
            .or_else(|| self.session.as_ref().map(display_name));
        let avatar_tex = self.avatar.as_ref().map(|t| t.id());
        if let Some(name) = profile_name {
            let short = truncate_w(p, &name, font(12.0, 500), 110.0);
            let nw = text_width_p(p, &short, font(12.0, 500)).min(110.0);
            let pill_w = 44.0 + nw;
            rx -= pill_w;
            let pill = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(pill_w, 32.0));
            let resp = ui
                .interact(pill, ui.scope_id().with("profile"), Sense::click())
                .on_hover_text("Conta: configurações, sobre e sair");
            p.rect_filled(pill, CornerRadius::same(16), SURFACE_ELEVATED());
            if resp.hovered() || self.profile_menu {
                p.rect_stroke(pill, CornerRadius::same(16), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
            }
            draw_focus_ring(p, pill, 16, resp.has_focus());
            let av = Rect::from_center_size(pos2(pill.left() + 16.0, cy), vec2(24.0, 24.0));
            if let Some(id) = avatar_tex {
                p.image(id, av, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), WHITE());
            } else {
                p.circle_filled(av.center(), 12.0, SECONDARY_HALF());
                let initial = short.chars().next().unwrap_or('?').to_uppercase().to_string();
                let iw = text_width_p(p, &initial, font(12.0, 600));
                text(p, pos2(av.center().x - iw / 2.0, av.center().y - 8.0), &initial, font(12.0, 600), FOREGROUND());
            }
            text(p, pos2(pill.left() + 32.0, cy - 8.0), &short, font(12.0, 500), FOREGROUND());
            if resp.clicked() {
                self.profile_menu = !self.profile_menu;
            }
            self.profile_anchor = Some(pill);
            rx -= 4.0;
        } else {
            self.profile_anchor = None;
            self.profile_menu = false;
        }

        rx -= 12.0;

        // Em playlist o header esconde visão e catálogo: não são ações da playlist.
        if self.active_playlist.is_none() {
            // Mangás: catálogo de mangá, servido pela API própria.
            rx -= 84.0;
            let mag_btn = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(80.0, 32.0));
            let mag_resp = ui
                .interact(mag_btn, ui.scope_id().with("btn-mangas"), Sense::click())
                .on_hover_text("Catálogo de mangá");
            if self.mangas_mode {
                p.rect_filled(mag_btn, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                p.rect_stroke(mag_btn, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY_THIRTY()), StrokeKind::Inside);
            } else if mag_resp.hovered() {
                p.rect_filled(mag_btn, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            draw_focus_ring(p, mag_btn, RADIUS_CONTROL, mag_resp.has_focus());
            let mlabel = "Mangás";
            let mw = text_width_p(p, mlabel, font(12.0, 600));
            text(
                p,
                pos2(mag_btn.center().x - mw / 2.0, cy - 8.0),
                mlabel,
                font(12.0, 600),
                if self.mangas_mode { PRIMARY() } else { FOREGROUND() },
            );
            if mag_resp.clicked() {
                self.toggle_mangas(ui.ctx());
            }
            rx -= 8.0;

            // Catálogo: troca a navegação por pastas pela visão de catálogo.
            rx -= 96.0;
            let cat_btn = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(92.0, 32.0));
            let cat_resp = ui
                .interact(cat_btn, ui.scope_id().with("btn-catalog"), Sense::click())
                .on_hover_text("Modo catálogo");
            if self.catalog_mode {
                p.rect_filled(cat_btn, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                p.rect_stroke(cat_btn, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY_THIRTY()), StrokeKind::Inside);
            } else if cat_resp.hovered() {
                p.rect_filled(cat_btn, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            draw_focus_ring(p, cat_btn, RADIUS_CONTROL, cat_resp.has_focus());
            let clabel = "Catálogo";
            let cw = text_width_p(p, clabel, font(12.0, 600));
            text(
                p,
                pos2(cat_btn.center().x - cw / 2.0, cy - 8.0),
                clabel,
                font(12.0, 600),
                if self.catalog_mode { PRIMARY() } else { FOREGROUND() },
            );
            if cat_resp.clicked() {
                self.toggle_catalog(ui.ctx());
            }
            rx -= 12.0;

            // Toggle grade / lista (32x32 dentro de container 76x40).
            rx -= 76.0;
            let toggle_box = Rect::from_min_size(pos2(rx, cy - 20.0), vec2(76.0, 40.0));
            let twice = theme::is_twice();
            let box_rad = if twice { 20 } else { RADIUS_CONTROL };
            let btn_rad = if twice { 16 } else { RADIUS_CONTROL };
            p.rect_filled(toggle_box, CornerRadius::same(box_rad), if twice { SURFACE() } else { SURFACE_ELEVATED() });
            if twice {
                p.rect_stroke(toggle_box, CornerRadius::same(box_rad), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
            }
            let grid_btn = Rect::from_min_size(toggle_box.min + vec2(4.0, 4.0), vec2(32.0, 32.0));
            let list_btn = grid_btn.translate(vec2(36.0, 0.0));
            let locked = self.catalog_mode || self.mangas_mode;
            let grid_resp = ui
                .interact(grid_btn, ui.scope_id().with("view-grid"), Sense::click())
                .on_hover_text(if locked { "Grade travada no modo catálogo" } else { "Modo Grade" });
            let list_resp = ui
                .interact(list_btn, ui.scope_id().with("view-list"), Sense::click())
                .on_hover_text(if locked { "Lista indisponível no modo catálogo" } else { "Modo Lista" });
            if !locked && grid_resp.clicked() {
                self.view = View::Grid;
            }
            if !locked && list_resp.clicked() {
                self.view = View::List;
            }
            let shown_view = if locked { View::Grid } else { self.view };
            for (btn_rect, active, icon, resp) in [
                (grid_btn, shown_view == View::Grid, Icon::Grid, &grid_resp),
                (list_btn, shown_view == View::List, Icon::List, &list_resp),
            ] {
                if active {
                    if neon {
                        twice_glow(p, btn_rect.shrink(1.0), CornerRadius::same(btn_rad), PRIMARY(), 18);
                    }
                    p.rect_filled(btn_rect, CornerRadius::same(btn_rad), PRIMARY());
                } else if resp.hovered() {
                    p.rect_filled(btn_rect, CornerRadius::same(btn_rad), SECONDARY_HALF());
                }
                draw_focus_ring(p, btn_rect, btn_rad, resp.has_focus());
                icons::draw(
                    p,
                    Rect::from_center_size(btn_rect.center(), vec2(16.0, 16.0)),
                    icon,
                    if active { WHITE() } else if twice { MUTED() } else { FOREGROUND() },
                    2.0,
                );
            }
            rx -= 12.0;
        }

        let cy = nav_y;
        if stacked {
            rx = rect.right() - 16.0;
        }
        // Busca compacta.
        let search_w = (rx - x - 140.0).clamp(150.0, 250.0);
        rx -= search_w;
        let search_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(search_w, 36.0));
        let twice_s = theme::is_twice();
        let s_rad = if twice_s { 18 } else { RADIUS_CONTROL };
        if neon {
            twice_glow(p, search_rect.shrink(4.0), CornerRadius::same(s_rad), PRIMARY(), 32);
        }
        if twice_s {
            p.rect_filled(search_rect.translate(vec2(3.0, 3.0)), CornerRadius::same(s_rad), SHADOW());
        }
        p.rect_filled(search_rect, CornerRadius::same(s_rad), if twice_s { SURFACE() } else { SECONDARY_HALF() });
        p.rect_stroke(search_rect, CornerRadius::same(s_rad), Stroke::new(if twice_s { 2.0 } else { 1.0 }, if twice_s { BORDER() } else { BORDER_HALF() }), StrokeKind::Inside);
        icons::draw(
            p,
            Rect::from_min_size(pos2(search_rect.left() + 10.0, search_rect.center().y - 8.0), vec2(16.0, 16.0)),
            Icon::Search,
            MUTED(),
            2.0,
        );
        let clear_space = if self.query.is_empty() { 8.0 } else { 32.0 };
        let edit_rect = Rect::from_min_size(
            pos2(search_rect.left() + 32.0, search_rect.top() + 7.0),
            vec2((search_rect.width() - 32.0 - clear_space).max(40.0), 22.0),
        );
        let edit_resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Buscar pastas…")
                .frame(egui::Frame::NONE)
                .font(font(14.0, 400))
                .text_color(FOREGROUND())
                .align(egui::Align2::LEFT_CENTER),
        );
        if edit_resp.has_focus() {
            p.rect_stroke(search_rect, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY()), StrokeKind::Inside);
        }
        if edit_resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.mangas_mode {
            self.open_search_page(ui.ctx());
        }
        if edit_resp.changed() {
            let now = ui.input(|i| i.time);
            self.search_at = now + 0.35;
            if self.query.trim().is_empty() {
                self.search = None;
                self.last_query.clear();
            }
        }
        if !self.query.is_empty() {
            let clear_r = Rect::from_min_size(pos2(search_rect.right() - 30.0, cy - 15.0), vec2(28.0, 30.0));
            let clr = ui.interact(clear_r, ui.scope_id().with("search-clear"), Sense::click()).on_hover_text("Limpar busca");
            icons::draw(
                p,
                Rect::from_center_size(clear_r.center(), vec2(14.0, 14.0)),
                Icon::X,
                if clr.hovered() { FOREGROUND() } else { MUTED() },
                2.0,
            );
            if clr.clicked() {
                self.query.clear();
                self.last_query.clear();
                self.search = None;
                self.search_hits.clear();
                self.search_page = false;
            }
        }

        // Caminho atual / Breadcrumb no espaço restante entre nav e busca.
        let crumb_max_x = search_rect.left() - 12.0;
        if crumb_max_x > x + 40.0 {
            let crumb_clip = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
                pos2(x, rect.top()),
                pos2(crumb_max_x, rect.bottom()),
            )));
            let cp = &crumb_clip;
            let in_playlist = self.active_playlist.is_some();
            let root_label = if in_playlist { "Playlists" } else { "Acervo" };
            let root_w = text_width_p(cp, root_label, font(14.0, 500));
            let root_hit = Rect::from_min_size(pos2(x, cy - 16.0), vec2(root_w + 12.0, 32.0));
            let root_resp = ui.interact(root_hit.intersect(cp.clip_rect()), ui.scope_id().with("crumb-root"), Sense::click());
            let root_color = if !in_playlist && self.path.is_empty() {
                FOREGROUND()
            } else if root_resp.hovered() {
                PRIMARY()
            } else {
                MUTED()
            };
            text(cp, pos2(x + 6.0, cy - 9.0), root_label, font(14.0, 500), root_color);
            draw_focus_ring(cp, root_hit, RADIUS_CONTROL, root_resp.has_focus());
            if root_resp.clicked() && (in_playlist || !self.path.is_empty()) {
                self.active_playlist = None;
                self.go(ui.ctx(), String::new());
            }
            let mut cx = root_hit.right() + 2.0;
            if in_playlist {
                let name = self
                    .active_playlist
                    .and_then(|id| self.playlists.get(id))
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                text(cp, pos2(cx, cy - 9.0), "/", font(14.0, 400), BORDER());
                cx += text_width_p(cp, "/", font(14.0, 400)) + 6.0;
                text(cp, pos2(cx, cy - 9.0), &truncate(&name, 28), font(14.0, 500), FOREGROUND());
            }
            let mut acc = String::new();
            let mut navigate = None;
            for seg in self.path.split('/').filter(|s| !s.is_empty()).filter(|_| !in_playlist) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(seg);
                if cx + 20.0 > crumb_max_x {
                    break;
                }
                let sep_w = text(cp, pos2(cx, cy - 9.0), "/", font(14.0, 400), BORDER());
                cx += sep_w + 6.0;
                let tw = text_width_p(cp, seg, font(14.0, 500));
                let hit = Rect::from_min_size(pos2(cx, cy - 16.0), vec2(tw + 8.0, 32.0));
                // O texto é recortado no crumb_max_x, mas o retângulo de clique não: sem este
                // intersect o último segmento come o clique da caixa de busca ao lado.
                let hit = hit.intersect(cp.clip_rect());
                let resp = ui.interact(hit, ui.scope_id().with(("hdr-crumb", acc.clone())), Sense::click());
                let is_last = acc == self.path;
                let col = if is_last {
                    FOREGROUND()
                } else if resp.hovered() {
                    PRIMARY()
                } else {
                    MUTED()
                };
                text(cp, pos2(cx + 4.0, cy - 9.0), seg, font(14.0, 500), col);
                draw_focus_ring(cp, hit, RADIUS_CONTROL, resp.has_focus());
                if resp.clicked() && !is_last {
                    navigate = Some(acc.clone());
                }
                cx += tw + 10.0;
            }
            if let Some(target) = navigate {
                self.go(ui.ctx(), target);
            }
        }

        Some(search_rect)
    }

    fn search_popover(&mut self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) {
        if self.query.trim().is_empty() || self.search_page {
            return;
        }
        // Servidor primeiro (o nome da pasta é o que existe); o catálogo local só no fallback.
        let rows: Vec<(String, String, String)> = if !self.search_hits.is_empty() {
            self.search_hits
                .iter()
                .take(6)
                .map(|e| (e.name.clone(), e.folder(), "catálogo".to_owned()))
                .collect()
        } else if let Some(results) = &self.search {
            let (matched, others) = split_hits(&results.results, self.query.trim());
            matched
                .iter()
                .chain(others.iter())
                .take(6)
                .map(|r| (r.name.clone(), r.path.clone(), r.kind.clone()))
                .collect()
        } else {
            Vec::new()
        };

        let pw = anchor.width().max(320.0);
        let px = (anchor.right() - pw).max(16.0);
        let py = anchor.bottom() + 6.0;

        if rows.is_empty() {
            // Sem resultado e sem busca em andamento: ainda no debounce, não abre painel.
            if !self.search_loading && self.search.is_none() {
                return;
            }
            let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 48.0));
            p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
            p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
            let msg = if self.search_loading {
                "Buscando…"
            } else {
                "Nenhum resultado. Enter abre a busca completa."
            };
            text(p, pos2(panel.left() + 14.0, panel.center().y - 9.0), msg, font(13.0, 400), MUTED());
            return;
        }

        let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 16.0 + rows.len() as f32 * 44.0));
        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
        let mut navigate = None;
        for (i, (name, path, kind)) in rows.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(panel.left() + 8.0, panel.top() + 8.0 + i as f32 * 44.0),
                vec2(panel.width() - 16.0, 40.0),
            );
            let resp = ui.interact(row, ui.scope_id().with(("sr", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            text(p, pos2(row.left() + 10.0, row.top() + 4.0), &truncate(name, 34), font(13.0, 500), FOREGROUND());
            text(p, pos2(row.left() + 10.0, row.top() + 21.0), &truncate(path, 38), font(11.0, 400), MUTED());
            let kw = text_width_p(p, kind, font(11.0, 500));
            text(p, pos2(row.right() - kw - 10.0, row.top() + 12.0), kind, font(11.0, 500), MUTED());
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        if let Some(target) = navigate {
            self.go(ui.ctx(), target);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let fav_header_h = 38.0;
        let fav_list_h = if self.favorites_open {
            if self.favorites.is_empty() {
                40.0
            } else {
                (self.favorites.len() as f32) * 34.0 + 8.0
            }
        } else {
            0.0
        };
        let fav_total_h = fav_header_h + fav_list_h;
        let pl_header_h = 38.0;
        let pl_list_h = if self.playlists.playlists.is_empty() {
            40.0
        } else {
            (self.playlists.playlists.len() as f32) * 34.0 + 8.0
        };
        let pl_total_h = pl_header_h + pl_list_h;
        // Árvore provisória: o núcleo ainda não mantém árvore recursiva em cache,
        // então montamos os nós com os segmentos do caminho atual + pastas da listagem corrente.
        let mut nodes: Vec<(usize, String, String, bool)> = Vec::new();
        nodes.push((0, "Acervo".to_owned(), String::new(), self.path.is_empty()));

        let mut acc = String::new();
        let mut depth = 1usize;
        for seg in self.path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let is_active = acc == self.path;
            nodes.push((depth, seg.to_owned(), acc.clone(), is_active));
            depth += 1;
        }

        if let Some(listing) = &self.listing {
            for f in listing.files.iter().filter(|f| f.is_directory) {
                nodes.push((depth, f.name.clone(), join_path(&self.path, &f.name), false));
            }
        }

        // Se as seções fixas deixarem pouco espaço, role toda a barra lateral.
        let visible = rect;
        let tree_h = nodes.len() as f32 * 34.0 + 44.0;
        let sections_h = pl_total_h + fav_total_h;
        let scroll_all = rect.height() - sections_h < 110.0
            || self.playlists.playlists.len() > 5
            || (self.favorites_open && self.favorites.len() > 5);
        let scroll_area = if scroll_all {
            rect
        } else {
            Rect::from_min_max(rect.min, rect.max - vec2(0.0, sections_h))
        };
        if ui.rect_contains_pointer(scroll_area) {
            self.sidebar_scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let max_scroll = (tree_h + sections_h - visible.height()).max(0.0);
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, max_scroll);
        let mut rect = visible;
        let tree_offset = if scroll_all {
            rect.max.y += max_scroll;
            rect = rect.translate(vec2(0.0, -self.sidebar_scroll));
            0.0
        } else {
            self.sidebar_scroll
        };
        let clipped = p.with_clip_rect(p.clip_rect().intersect(visible));
        let p = &clipped;
        let fav_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - fav_total_h), rect.max);
        let pl_rect = Rect::from_min_max(
            pos2(rect.left(), fav_rect.top() - pl_total_h),
            pos2(rect.right(), fav_rect.top()),
        );
        let tree_rect = Rect::from_min_max(rect.min, pos2(rect.right(), pl_rect.top()));
        let tree_clip = p.with_clip_rect(p.clip_rect().intersect(tree_rect));
        let tp = &tree_clip;
        text(tp, pos2(tree_rect.left() + 14.0, tree_rect.top() + 12.0 - tree_offset), "DIRETÓRIOS", font(11.0, 600), MUTED());

        let mut nav_target = None;
        let mut fav_toggle = None;

        for (i, (level, label, node_path, active)) in nodes.iter().enumerate() {
            let y = tree_rect.top() + 34.0 + i as f32 * 34.0 - tree_offset;
            let row = Rect::from_min_size(pos2(tree_rect.left() + 8.0, y), vec2(tree_rect.width() - 16.0, 32.0));
            if !tp.clip_rect().intersects(row) {
                continue;
            }
            let indent = (*level as f32 * 14.0).min(70.0);
            let star_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
            let item_hit = Rect::from_min_max(row.min, pos2(star_rect.left() - 2.0, row.bottom()));

            let resp = ui.interact(item_hit.intersect(tree_clip.clip_rect()), ui.scope_id().with(("tree", i)), Sense::click());
            let hovered = resp.hovered();

            if *active {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                tp.rect_stroke(row, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY_THIRTY()), StrokeKind::Inside);
            } else if hovered {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            draw_focus_ring(tp, row, RADIUS_CONTROL, resp.has_focus());

            let icon = if node_path.is_empty() { Icon::Home } else { Icon::Folder };
            let icon_color = if *active { PRIMARY() } else if hovered { FOREGROUND() } else { MUTED() };
            let text_color = FOREGROUND();

            icons::draw(
                tp,
                Rect::from_min_size(pos2(row.left() + 8.0 + indent, row.center().y - 8.0), vec2(16.0, 16.0)),
                icon,
                icon_color,
                2.0,
            );
            let max_chars = ((row.width() - indent - 64.0) / 7.2).max(8.0) as usize;
            text(
                tp,
                pos2(row.left() + 30.0 + indent, row.center().y - 8.0),
                &truncate(label, max_chars),
                font(13.0, if *active { 600 } else { 500 }),
                text_color,
            );

            if !node_path.is_empty() {
                let is_fav = self.is_favorite(node_path);
                let star_resp = ui
                    .interact(star_rect.intersect(tree_clip.clip_rect()), ui.scope_id().with(("tree-fav", i)), Sense::click())
                    .on_hover_text(if is_fav { "Remover dos favoritos" } else { "Adicionar aos favoritos" });
                if is_fav || hovered || star_resp.hovered() {
                    icons::draw(
                        tp,
                        Rect::from_center_size(star_rect.center(), vec2(14.0, 14.0)),
                        Icon::Star,
                        if is_fav { WARNING() } else if star_resp.hovered() { FOREGROUND() } else { MUTED() },
                        2.0,
                    );
                }
                if star_resp.clicked() {
                    fav_toggle = Some(node_path.clone());
                }
            }

            if resp.clicked() && !*active {
                nav_target = Some(node_path.clone());
            }
        }

        // Playlists: criar no "+", abrir no clique.
        p.hline(pl_rect.left()..=pl_rect.right(), pl_rect.top(), Stroke::new(1.0, BORDER_HALF()));
        text(p, pos2(pl_rect.left() + 14.0, pl_rect.top() + 12.0), "PLAYLISTS", font(11.0, 600), MUTED());
        let plus = Rect::from_min_size(pos2(pl_rect.right() - 36.0, pl_rect.top() + 5.0), vec2(28.0, 28.0));
        let plus_resp = ui.interact(plus.intersect(visible), ui.scope_id().with("pl-new"), Sense::click()).on_hover_text("Nova playlist");
        icons::draw(
            p,
            Rect::from_center_size(plus.center(), vec2(14.0, 14.0)),
            Icon::Plus,
            if plus_resp.hovered() { PRIMARY() } else { MUTED() },
            2.0,
        );
        if plus_resp.clicked() {
            let id = self.playlists.create("");
            let _ = playlist::save(&self.playlists);
            self.open_playlist(ui.ctx(), id);
        }

        if self.playlists.playlists.is_empty() {
            text(
                p,
                pos2(pl_rect.left() + 14.0, pl_rect.top() + 48.0),
                "Nenhuma playlist ainda",
                font(12.0, 400),
                MUTED(),
            );
        } else {
            let mut open = None;
            let mut remove = None;
            for (i, pl) in self.playlists.playlists.iter().enumerate() {
                let row = Rect::from_min_size(
                    pos2(pl_rect.left() + 8.0, pl_rect.top() + 38.0 + i as f32 * 34.0),
                    vec2(pl_rect.width() - 16.0, 32.0),
                );
                if !visible.intersects(row) {
                    continue;
                }
                let del_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
                let hit = Rect::from_min_max(row.min, pos2(del_rect.left() - 2.0, row.bottom()));
                let resp = ui.interact(hit.intersect(visible), ui.scope_id().with(("pl-item", i)), Sense::click());
                let active = self.active_playlist == Some(pl.id);
                if active {
                    p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                    p.rect_stroke(
                        row,
                        CornerRadius::same(RADIUS_CONTROL),
                        Stroke::new(1.0, PRIMARY_THIRTY()),
                        StrokeKind::Inside,
                    );
                } else if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                }
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(row.left() + 17.0, row.center().y), vec2(14.0, 14.0)),
                    Icon::List,
                    if active { PRIMARY() } else { MUTED() },
                    2.0,
                );
                text(
                    p,
                    pos2(row.left() + 36.0, row.center().y - 8.0),
                    &truncate(&pl.name, 20),
                    font(13.0, if active { 600 } else { 500 }),
                    if active { FOREGROUND() } else { MUTED() },
                );
                // Lixeira no hover da linha: excluir playlist (pede confirmação).
                let del_resp = ui
                    .interact(del_rect.intersect(visible), ui.scope_id().with(("pl-rm", i)), Sense::click())
                    .on_hover_text("Excluir playlist");
                if resp.hovered() || del_resp.hovered() {
                    icons::draw(
                        p,
                        Rect::from_center_size(del_rect.center(), vec2(12.0, 12.0)),
                        Icon::X,
                        if del_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                        2.0,
                    );
                }
                if del_resp.clicked() {
                    remove = Some(pl.id);
                } else if resp.clicked() {
                    open = Some(pl.id);
                }
            }
            if let Some(id) = remove {
                self.pl_delete = Some(id);
            }
            if let Some(id) = open {
                self.open_playlist(ui.ctx(), id);
            }
        }

        // Seção colapsável de Favoritos.
        p.hline(fav_rect.left()..=fav_rect.right(), fav_rect.top(), Stroke::new(1.0, BORDER_HALF()));
        let fav_hdr = Rect::from_min_size(fav_rect.min, vec2(fav_rect.width(), fav_header_h));
        let hdr_resp = ui.interact(fav_hdr.intersect(visible), ui.scope_id().with("fav-toggle"), Sense::click());
        if hdr_resp.hovered() {
            p.rect_filled(fav_hdr, CornerRadius::ZERO, SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.left() + 14.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            Icon::Star,
            WARNING(),
            2.0,
        );
        text(p, pos2(fav_hdr.left() + 34.0, fav_hdr.center().y - 8.0), "Favoritos", font(13.0, 600), FOREGROUND());
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.right() - 26.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            if self.favorites_open { Icon::ChevronDown } else { Icon::ChevronRight },
            MUTED(),
            2.0,
        );
        if hdr_resp.clicked() {
            self.favorites_open = !self.favorites_open;
        }

        if self.favorites_open {
            if self.favorites.is_empty() {
                text(
                    p,
                    pos2(fav_rect.left() + 14.0, fav_hdr.bottom() + 10.0),
                    "Nenhum favorito ainda",
                    font(12.0, 400),
                    MUTED(),
                );
            } else {
                for (i, fav) in self.favorites.iter().enumerate() {
                    let row = Rect::from_min_size(
                        pos2(fav_rect.left() + 8.0, fav_hdr.bottom() + 4.0 + i as f32 * 34.0),
                        vec2(fav_rect.width() - 16.0, 32.0),
                    );
                    if !visible.intersects(row) {
                        continue;
                    }
                    let rm_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
                    let hit = Rect::from_min_max(row.min, pos2(rm_rect.left() - 2.0, row.bottom()));
                    let resp = ui.interact(hit.intersect(visible), ui.scope_id().with(("fav-item", i)), Sense::click());
                    let active = fav == &self.path;
                    if active {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                    } else if resp.hovered() {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                    }
                    icons::draw(
                        p,
                        Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 7.0), vec2(14.0, 14.0)),
                        Icon::Folder,
                        if active { PRIMARY() } else { MUTED() },
                        2.0,
                    );
                    let display = fav.rsplit('/').next().unwrap_or(fav);
                    text(
                        p,
                        pos2(row.left() + 28.0, row.center().y - 8.0),
                        &truncate(display, 20),
                        font(13.0, 500),
                        if active { FOREGROUND() } else { FOREGROUND() },
                    );
                    let rm_resp = ui
                        .interact(rm_rect.intersect(visible), ui.scope_id().with(("fav-rm", i)), Sense::click())
                        .on_hover_text("Remover favorito");
                    if resp.hovered() || rm_resp.hovered() {
                        icons::draw(
                            p,
                            Rect::from_center_size(rm_rect.center(), vec2(12.0, 12.0)),
                            Icon::X,
                            if rm_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                            2.0,
                        );
                    }
                    if rm_resp.clicked() {
                        fav_toggle = Some(fav.clone());
                    } else if resp.clicked() && !active {
                        nav_target = Some(fav.clone());
                    }
                }
            }
        }

        if let Some(p_fav) = fav_toggle {
            self.toggle_favorite(&p_fav);
        }
        if let Some(target) = nav_target {
            self.go(ui.ctx(), target);
        }
    }

    /// Roda do mouse e arrasto com o botão do meio (como no navegador).
    fn handle_scroll(&mut self, ui: &egui::Ui, rect: Rect, max_scroll: f32) {
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        if !ui.rect_contains_pointer(rect) {
            return;
        }
        let (wheel, middle, delta) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.pointer.middle_down(),
                i.pointer.delta().y,
            )
        });
        if middle && delta != 0.0 {
            self.scroll = (self.scroll - delta).clamp(0.0, max_scroll);
        }
        if wheel != 0.0 {
            self.scroll = (self.scroll - wheel).clamp(0.0, max_scroll);
        }
    }

    fn explorer_scrollbar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let view = rect.height();
        if self.content_h <= view + 1.0 || view <= 4.0 {
            return;
        }
        let max_scroll = self.content_h - view;
        // A faixa de arraste cabe na margem de 16 px do explorador.
        let rect = rect.translate(vec2(14.0, 0.0));
        let track = Rect::from_min_max(
            pos2(rect.right() - 8.0, rect.top() + 2.0),
            pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        );
        let thumb_h = (view / self.content_h * track.height()).clamp(30.0_f32.min(track.height()), track.height());
        let ratio = (self.scroll / max_scroll).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(track.left(), track.top() + ratio * (track.height() - thumb_h)),
            vec2(track.width(), thumb_h),
        );
        let hit = Rect::from_min_max(pos2(rect.right() - 14.0, rect.top()), rect.max);
        let resp = ui.interact(hit, ui.scope_id().with("explorer-scrollbar"), Sense::click_and_drag());
        if (resp.dragged() || resp.clicked()) && track.height() > thumb_h {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let rel = ((pos.y - track.top() - thumb_h * 0.5) / (track.height() - thumb_h)).clamp(0.0, 1.0);
                self.scroll = rel * max_scroll;
            }
        }
        let active = resp.hovered() || resp.dragged();
        p.rect_filled(track, CornerRadius::same(3), if active { SURFACE_ELEVATED() } else { SECONDARY_HALF() });
        p.rect_filled(thumb, CornerRadius::same(3), if active { FOREGROUND() } else { MUTED() });
    }

    fn explorer_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let inner = rect.shrink(16.0);
        if inner.width() <= 40.0 || inner.height() <= 40.0 {
            return;
        }

        match &self.phase {
            Phase::Loading => {
                self.content_h = 0.0;
                centered(p, inner.center().x, inner.center().y - 10.0, "Carregando…");
                return;
            }
            Phase::Error(e) => {
                self.content_h = 0.0;
                let msg = format!("Falhou: {e}");
                centered(p, inner.center().x, inner.center().y - 30.0, &msg);
                let btn = Rect::from_center_size(pos2(inner.center().x, inner.center().y + 18.0), vec2(160.0, 36.0));
                if secondary_button(ui, p, btn, ui.scope_id().with("inline-retry"), "Tentar de novo", true, "Recarregar pasta").clicked() {
                    self.refresh(ui.ctx());
                }
                return;
            }
            _ => {}
        }

        if self.active_playlist.is_some() {
            self.playlist_view(ui, p, inner);
            self.pl_cover_picker_ui(ui, p);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.search_page {
            self.search_results(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog_mode {
            self.catalog_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.mangas_mode {
            self.mangas_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.container.is_some() {
            self.container_view(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }

        if let Some(listing) = self.listing.take() {
            if listing.files.is_empty() {
                self.content_h = 0.0;
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(inner.center().x, inner.center().y - 24.0), vec2(32.0, 32.0)),
                    Icon::Folder,
                    MUTED(),
                    2.0,
                );
                centered(p, inner.center().x, inner.center().y + 4.0, "Esta pasta está vazia");
            } else {
                match self.view {
                    View::Grid => self.grid(ui, p, inner, &listing.files),
                    View::List => self.table(ui, p, inner, &listing.files),
                }
            }
            self.listing = Some(listing);
        }
        self.explorer_scrollbar(ui, p, inner);
    }

    /// Capítulos guardados no contêiner, listados como arquivos: clicar abre no leitor de mangá.
    fn container_view(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let Some(container) = self.container.clone() else { return };
        let header_h = 58.0;
        let row_h = 44.0;
        let height = header_h + container.chapters.len() as f32 * row_h + 8.0;
        self.content_h = height;
        self.handle_scroll(ui, rect, (height - rect.height()).max(0.0));
        let outer = Rect::from_min_size(pos2(rect.left(), rect.top() - self.scroll), vec2(rect.width(), height));

        text(p, pos2(outer.left(), outer.top()), &container.title, font(15.0, 600), FOREGROUND());
        let count = container.chapters.len();
        let hint = format!("{count} capítulos dentro deste arquivo — clique para abrir");
        text(p, pos2(outer.left(), outer.top() + 22.0), &hint, font(12.0, 400), MUTED());
        p.hline(outer.left()..=outer.right(), outer.top() + header_h - 8.0, Stroke::new(1.0, BORDER_HALF()));

        let mut open: Option<String> = None;
        for (index, name) in container.chapters.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(outer.left(), outer.top() + header_h + index as f32 * row_h),
                vec2(outer.width(), row_h - 2.0),
            );
            if !rect.intersects(row) {
                continue;
            }
            let resp = ui.interact(row.intersect(rect), ui.scope_id().with(("container-row", index)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_min_size(pos2(row.left() + 6.0, row.center().y - 9.0), vec2(18.0, 18.0)),
                Icon::File,
                MUTED(),
                2.0,
            );
            text(p, pos2(row.left() + 34.0, row.center().y - 9.0), name, font(14.5, 500), FOREGROUND());
            if resp.clicked() {
                open = Some(name.clone());
            }
        }
        if let Some(name) = open {
            self.reader_open_inner(ui.ctx(), container.source.clone(), name);
        }
    }

    fn playlist_view(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let Some(id) = self.active_playlist else { return };
        let Some(pl) = self.playlists.get(id).cloned() else {
            self.active_playlist = None;
            return;
        };

        let header = 152.0;
        let head_offset = header + 20.0;
        let height = head_offset + 26.0 + pl.items.len() as f32 * 56.0 + 8.0;
        self.content_h = height;
        self.handle_scroll(ui, rect, (height - rect.height()).max(0.0));
        let outer = Rect::from_min_size(pos2(rect.left(), rect.top() - self.scroll), vec2(rect.width(), height));

        // Capa: a escolhida pelo usuário, senão a do primeiro episódio que exista no catálogo.
        let chosen = match pl.cover.as_deref() {
            Some(spec) => match spec.strip_prefix("anime:").and_then(|s| s.parse::<i64>().ok()) {
                Some(want) => self.catalog.as_ref().and_then(|c| c.iter().find(|e| e.id == want).cloned()),
                None => None,
            },
            None => self.catalog.as_ref().and_then(|c| {
                pl.items.iter().find_map(|item| c.iter().find(|e| item.path.starts_with(&e.folder())).cloned())
            }),
        };
        let local = pl.cover.as_deref().and_then(|s| s.strip_prefix("file:")).map(|s| s.to_owned());
        if let Some(e) = &chosen {
            self.ensure_cover(e);
        }
        if let Some(name) = &local {
            self.ensure_pl_cover(ui.ctx(), name);
        }
        let mosaic = Rect::from_min_size(outer.min, vec2(header, header));
        p.rect_filled(mosaic, CornerRadius::same(12), SURFACE_ELEVATED());
        let cover_tex = local
            .as_ref()
            .and_then(|n| self.pl_custom.as_ref().filter(|(k, _)| k == n).and_then(|(_, t)| t.as_ref()))
            .or_else(|| chosen.as_ref().and_then(|e| self.covers.get(e.id)))
            .cloned();
        match &cover_tex {
            Some(tex) => draw_cover(p, tex, mosaic.shrink(4.0)),
            None => icons::draw(p, Rect::from_center_size(mosaic.center(), vec2(36.0, 36.0)), Icon::List, MUTED(), 2.0),
        }

        let animes: BTreeSet<String> = pl.items.iter().filter_map(|i| anime_of(&i.path)).collect();
        let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
        let meta = format!("{} episódios • {} animes • {}", pl.items.len(), animes.len(), format_size(bytes));
        let tx = mosaic.right() + 22.0;
        text(p, pos2(tx, mosaic.top() + 4.0), "PLAYLIST", font(11.0, 700), PRIMARY());

        // Nome: clique no lápis troca por um campo de edição no lugar.
        let mut rename_to: Option<(String, bool)> = None;
        if let Some(buf) = self.pl_rename.as_mut() {
            let field = Rect::from_min_size(pos2(tx - 6.0, mosaic.top() + 20.0), vec2(360.0, 36.0));
            p.rect_filled(field, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
            p.rect_stroke(field, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY()), StrokeKind::Inside);
            let resp = ui.put(
                field.shrink2(vec2(8.0, 2.0)),
                egui::TextEdit::singleline(buf)
                    .id(ui.scope_id().with("pl-rename-field"))
                    .font(font(24.0, 700))
                    .text_color(FOREGROUND())
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if self.pl_rename_fresh {
                resp.request_focus();
                self.pl_rename_fresh = false;
            }
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || resp.lost_focus() {
                rename_to = Some((buf.trim().to_owned(), esc));
            }
        } else {
            let name_txt = truncate(&pl.name, 40);
            text(p, pos2(tx, mosaic.top() + 24.0), &name_txt, font(26.0, 700), FOREGROUND());
            let pen = Rect::from_min_size(pos2(tx + text_width_p(p, &name_txt, font(26.0, 700)) + 10.0, mosaic.top() + 30.0), vec2(22.0, 22.0));
            let pen_resp = ui.interact(pen, ui.scope_id().with("pl-rename-btn"), Sense::click()).on_hover_text("Renomear playlist");
            icons::draw(
                p,
                Rect::from_center_size(pen.center(), vec2(13.0, 13.0)),
                Icon::Pencil,
                if pen_resp.hovered() { PRIMARY() } else { MUTED() },
                2.0,
            );
            if pen_resp.clicked() {
                self.pl_rename = Some(pl.name.clone());
                self.pl_rename_fresh = true;
            }
        }
        if let Some((name, cancelled)) = rename_to {
            if !cancelled && !name.is_empty() && name != pl.name {
                if let Some(p2) = self.playlists.get_mut(id) {
                    p2.name = name;
                }
                self.save_playlists();
            }
            self.pl_rename = None;
        }

        // Capa: clicar na imagem abre o seletor.
        let cover_resp = ui.interact(mosaic, ui.scope_id().with("pl-cover"), Sense::click()).on_hover_text("Trocar capa");
        if cover_resp.hovered() {
            let pill = Rect::from_min_size(pos2(mosaic.left() + 8.0, mosaic.bottom() - 34.0), vec2(mosaic.width() - 16.0, 26.0));
            p.rect_filled(pill, CornerRadius::same(6), OVERLAY());
            icons::draw(
                p,
                Rect::from_center_size(pos2(pill.left() + 14.0, pill.center().y), vec2(12.0, 12.0)),
                Icon::Pencil,
                WHITE(),
                2.0,
            );
            text(p, pos2(pill.left() + 26.0, pill.center().y - 8.0), "Trocar capa", font(12.0, 600), WHITE());
        }
        if cover_resp.clicked() {
            self.pl_cover_picker = true;
            self.pl_cover_anchor = Some(mosaic);
            self.pl_cover_error = None;
        }

        text(p, pos2(tx, mosaic.top() + 62.0), &meta, font(13.0, 400), MUTED());

        let by = mosaic.bottom() - 42.0;
        let has_items = !pl.items.is_empty();
        if primary_button(ui, p, Rect::from_min_size(pos2(tx, by), vec2(148.0, 42.0)), ui.scope_id().with("pl-play"), "Reproduzir", has_items, "Tocar a playlist").clicked()
            && has_items
        {
            self.play_playlist(ui.ctx(), id, 0, false);
        }
        if secondary_button(ui, p, Rect::from_min_size(pos2(tx + 160.0, by), vec2(118.0, 42.0)), ui.scope_id().with("pl-shuffle"), "Aleatório", has_items, "Ordem aleatória").clicked()
            && has_items
        {
            self.play_playlist(ui.ctx(), id, 0, true);
        }
        if secondary_button(
            ui,
            p,
            Rect::from_min_size(pos2(tx + 290.0, by), vec2(188.0, 42.0)),
            ui.scope_id().with("pl-add"),
            "Adicionar episódios",
            true,
            "Voltar ao acervo e escolher o que entra",
        )
        .clicked()
        {
            self.active_playlist = None;
            self.go(ui.ctx(), String::new());
        }

        let head_y = outer.top() + head_offset;
        p.hline(outer.left()..=outer.right(), head_y, Stroke::new(1.0, BORDER_HALF()));
        text(p, pos2(outer.left() + 110.0, head_y + 8.0), "TÍTULO", font(11.0, 600), MUTED());
        text(p, pos2(outer.right() - 250.0, head_y + 8.0), "ANIME", font(11.0, 600), MUTED());
        text(p, pos2(outer.right() - 96.0, head_y + 8.0), "TAMANHO", font(11.0, 600), MUTED());

        if !has_items {
            centered(p, rect.center().x, head_y + 80.0, "Playlist vazia: adicione episódios pelo acervo");
            return;
        }

        let mut play = None;
        let mut remove = None;
        for (i, item) in pl.items.iter().enumerate() {
            let row = Rect::from_min_size(pos2(outer.left(), head_y + 26.0 + i as f32 * 56.0), vec2(outer.width(), 56.0));
            if !rect.intersects(row) {
                continue;
            }
            let resp = ui.interact(row, ui.scope_id().with(("pl-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            text(p, pos2(row.left() + 8.0, row.center().y - 8.0), &(i + 1).to_string(), font(12.0, 500), MUTED());

            // Cada linha usa a capa do próprio anime, não a do primeiro item.
            let row_entry = self
                .catalog
                .as_ref()
                .and_then(|c| c.iter().find(|e| item.path.starts_with(&e.folder())).cloned());
            if let Some(e) = &row_entry {
                self.ensure_cover(e);
            }
            let thumb = Rect::from_min_size(pos2(row.left() + 34.0, row.top() + 10.0), vec2(64.0, 36.0));
            match row_entry.as_ref().and_then(|e| self.covers.get(e.id)) {
                Some(tex) => draw_cover(p, tex, thumb),
                None => {
                    p.rect_filled(thumb, CornerRadius::same(4), SURFACE());
                }
            }

            let series = row_entry
                .as_ref()
                .map(|e| e.title.clone())
                .or_else(|| anime_of(&item.path).and_then(|p| p.rsplit('/').next().map(|s| s.to_owned())))
                .unwrap_or_default();
            let title_x = row.left() + 110.0;
            let anime_x = outer.right() - 250.0;
            let title = truncate_w(p, &item.name, font(14.0, 600), anime_x - title_x - 24.0);
            text(p, pos2(title_x, row.center().y - 9.0), &title, font(14.0, 600), FOREGROUND());
            text(
                p,
                pos2(anime_x, row.center().y - 8.0),
                &truncate_w(p, &series, font(12.0, 400), outer.right() - 104.0 - anime_x),
                font(12.0, 400),
                MUTED(),
            );
            let size = format_size(item.size);
            let size_w = text_width_p(p, &size, font(12.0, 400));
            text(p, pos2(outer.right() - 40.0 - size_w, row.center().y - 8.0), &size, font(12.0, 400), MUTED());

            let rm = Rect::from_center_size(pos2(outer.right() - 26.0, row.center().y), vec2(28.0, 28.0));
            // Id próprio: a lixeira da sidebar e o X da linha da playlist aberta convivem no
            // mesmo frame, e id repetido compartilha hover/clique (um clique vira os dois).
            let rm_resp = ui.interact(rm, ui.scope_id().with(("pl-item-rm", i)), Sense::click()).on_hover_text("Remover da playlist");
            if resp.hovered() || rm_resp.hovered() {
                icons::draw(
                    p,
                    Rect::from_center_size(rm.center(), vec2(12.0, 12.0)),
                    Icon::X,
                    if rm_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                    2.0,
                );
            }
            if rm_resp.clicked() {
                remove = Some(i);
            } else if resp.clicked() {
                play = Some(i);
            }
        }

        if let Some(i) = remove {
            self.playlists.remove_item(id, i);
            self.save_playlists();
        } else if let Some(i) = play {
            self.play_playlist(ui.ctx(), id, i, false);
        }
    }

    /// Seletor de capa: um anime da playlist (capa do catálogo) ou imagem do computador.
    fn pl_cover_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        if !self.pl_cover_picker {
            return;
        }
        let (Some(anchor), Some(id)) = (self.pl_cover_anchor, self.active_playlist) else {
            self.pl_cover_picker = false;
            return;
        };
        let Some(pl) = self.playlists.get(id).cloned() else {
            self.pl_cover_picker = false;
            return;
        };

        let mut picks: Vec<catalog::Entry> = Vec::new();
        if let Some(cat) = &self.catalog {
            for item in &pl.items {
                if let Some(e) = cat.iter().find(|e| !e.image.is_empty() && item.path.starts_with(&e.folder())) {
                    if !picks.iter().any(|q| q.id == e.id) {
                        picks.push(e.clone());
                    }
                    if picks.len() == 4 {
                        break;
                    }
                }
            }
        }
        for e in &picks {
            self.ensure_cover(e);
        }

        let custom = pl.cover.is_some();
        let w = 300.0;
        let h = 30.0 + picks.len() as f32 * 44.0 + 8.0 + 40.0 + if custom { 40.0 } else { 0.0 } + 26.0;
        let max_x = (ui.clip_rect().right() - 8.0).max(anchor.left() + w);
        let x = (anchor.right() + 12.0).min(max_x - w).max(anchor.left());
        let panel = Rect::from_min_size(pos2(x, anchor.top()), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer.map(|q| !panel.contains(q) && !anchor.contains(q)).unwrap_or(false)
        {
            self.pl_cover_picker = false;
            return;
        }

        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
        text(p, pos2(panel.left() + 12.0, panel.top() + 10.0), "Capa da playlist", font(12.0, 600), MUTED());

        let mut set: Option<Option<String>> = None;
        let mut y = panel.top() + 30.0;
        for e in &picks {
            let row = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 40.0));
            let resp = ui.interact(row, ui.scope_id().with(("pl-cover-pick", e.id)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            let thumb = Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 4.0), vec2(28.0, 32.0));
            match self.covers.get(e.id) {
                Some(tex) => draw_cover(p, tex, thumb),
                None => {
                    p.rect_filled(thumb, CornerRadius::same(4), SURFACE_ELEVATED());
                }
            }
            let spec = format!("anime:{}", e.id);
            let selected = pl.cover.as_deref() == Some(spec.as_str());
            let label = truncate_w(p, &e.title, font(12.0, 500), w - 92.0);
            text(
                p,
                pos2(thumb.right() + 8.0, row.center().y - 8.0),
                &label,
                font(12.0, 500),
                if selected { PRIMARY() } else { FOREGROUND() },
            );
            if resp.clicked() {
                set = Some(Some(spec));
            }
            y += 44.0;
        }

        y += 8.0;
        let file_btn = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 32.0));
        if secondary_button(
            ui,
            p,
            file_btn,
            ui.scope_id().with("pl-cover-file"),
            "Escolher imagem…",
            true,
            "Abrir um PNG ou JPG do computador",
        )
        .clicked()
        {
            self.pick_cover_file(id);
            return;
        }
        y += 40.0;

        if custom {
            let reset = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 32.0));
            if secondary_button(
                ui,
                p,
                reset,
                ui.scope_id().with("pl-cover-reset"),
                "Voltar à capa do anime",
                true,
                "Remove a capa escolhida",
            )
            .clicked()
            {
                set = Some(None);
            }
            y += 40.0;
        }
        if let Some(e) = &self.pl_cover_error {
            text(p, pos2(panel.left() + 12.0, y), &truncate(e, 42), font(11.0, 400), DESTRUCTIVE());
        }

        if let Some(spec) = set {
            self.set_cover(id, spec);
            self.pl_cover_picker = false;
        }
    }

    fn playlist_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        if !self.pl_picker {
            return;
        }
        let Some(anchor) = self.pl_picker_anchor else {
            self.pl_picker = false;
            return;
        };
        let row_h = 36.0;
        let shown = self.playlists.playlists.len().min(6);
        let w = 260.0;
        let h = 8.0 + shown as f32 * row_h + row_h + 8.0;
        let x = (anchor.right() - w).max(12.0);
        let panel = Rect::from_min_size(pos2(x, anchor.top() - 6.0 - h), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer.map(|pos| !panel.contains(pos) && !anchor.contains(pos)).unwrap_or(false)
        {
            self.pl_picker = false;
            self.pl_pending.clear();
            return;
        }

        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);

        let mut chosen = None;
        for (i, pl) in self.playlists.playlists.iter().take(6).enumerate() {
            let row = Rect::from_min_size(pos2(panel.left() + 6.0, panel.top() + 8.0 + i as f32 * row_h), vec2(w - 12.0, row_h));
            let resp = ui.interact(row, ui.scope_id().with(("pl-pick", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(13.0, 13.0)),
                Icon::List,
                MUTED(),
                2.0,
            );
            text(p, pos2(row.left() + 32.0, row.center().y - 8.0), &truncate(&pl.name, 28), font(13.0, 500), FOREGROUND());
            if resp.clicked() {
                chosen = Some(pl.id);
            }
        }

        let new_row = Rect::from_min_size(pos2(panel.left() + 6.0, panel.top() + 8.0 + shown as f32 * row_h), vec2(w - 12.0, row_h));
        let new_resp = ui.interact(new_row, ui.scope_id().with("pl-pick-new"), Sense::click());
        if new_resp.hovered() {
            p.rect_filled(new_row, CornerRadius::same(6), SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_center_size(pos2(new_row.left() + 16.0, new_row.center().y), vec2(13.0, 13.0)),
            Icon::Plus,
            PRIMARY(),
            2.0,
        );
        text(p, pos2(new_row.left() + 32.0, new_row.center().y - 8.0), "Nova playlist", font(13.0, 500), PRIMARY());

        if chosen.is_some() || new_resp.clicked() {
            let id = match chosen {
                Some(id) => id,
                None => self.playlists.create(""),
            };
            let items = std::mem::take(&mut self.pl_pending);
            if self.playlists.add(id, items) > 0 {
                self.save_playlists();
            }
            self.pl_target = Some(id);
            self.pl_picker = false;
        }
    }

    fn catalog_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        if let Some((done, total)) = self.catalog_progress {
            self.content_h = 0.0;
            centered(p, rect.center().x, rect.center().y - 10.0, &format!("Carregando catálogo… {done}/{total}"));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.catalog_error {
            self.content_h = 0.0;
            let msg = format!("Catálogo indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(pos2(rect.center().x, rect.center().y + 16.0), vec2(150.0, 36.0));
            if secondary_button(ui, p, btn, ui.scope_id().with("catalog-retry"), "Tentar de novo", true, "Recarregar catálogo").clicked() {
                self.catalog_error = None;
                self.load_catalog(ui.ctx());
            }
            return;
        }
        let Some(entries) = self.catalog.clone() else {
            centered(p, rect.center().x, rect.center().y - 10.0, "Catálogo indisponível");
            return;
        };

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.catalog_letter) {
            self.catalog_letter = value;
            self.scroll = 0.0;
        }

        let filtered: Vec<catalog::Entry> = entries
            .into_iter()
            .filter(|e| match self.catalog_letter {
                None => true,
                Some(letter) => catalog::initial_letter(&e.name) == Some(letter),
            })
            .collect();

        let grid = Rect::from_min_max(pos2(rect.left(), bar.bottom() + 10.0), rect.max);
        self.catalog_grid(ui, p, grid, &filtered, "eps");
    }

    /// Barra "Todos A–Z" das telas de catálogo. Devolve a letra escolhida quando houve clique.
    fn letter_bar(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        bar: Rect,
        selected: Option<char>,
    ) -> Option<Option<char>> {
        let clipped = p.with_clip_rect(p.clip_rect().intersect(bar));
        let bp = &clipped;
        let mut bx = bar.left();
        let mut pick: Option<Option<char>> = None;
        let mut buttons: Vec<(&str, Option<char>)> = vec![("Todos", None)];
        const LETTER_LABELS: [&str; 26] = [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q",
            "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
        ];
        for (i, label) in LETTER_LABELS.iter().enumerate() {
            buttons.push((label, Some((b'A' + i as u8) as char)));
        }
        for (label, value) in buttons {
            let w = if value.is_none() { 46.0 } else { 20.0 };
            let r = Rect::from_min_size(pos2(bx, bar.top() + 2.0), vec2(w, 28.0));
            if r.right() > bar.right() {
                break;
            }
            let resp = ui.interact(r, ui.scope_id().with(("letter", label)), Sense::click());
            let active = selected == value;
            if active {
                p.rect_filled(r, CornerRadius::same(6), PRIMARY());
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(6), SECONDARY_HALF());
            }
            let tw = text_width_p(bp, label, font(11.0, if active { 600 } else { 500 }));
            text(bp, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(11.0, if active { 600 } else { 500 }), if active { WHITE() } else { FOREGROUND() });
            if resp.clicked() {
                pick = Some(value);
            }
            bx += w + 3.0;
        }
        pick
    }

    /// Catálogo de mangá: mesma grade do catálogo de anime, lendo a API própria. A contagem na
    /// tarja é de volumes, não de episódios.
    fn mangas_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        if let Some((done, total)) = self.mangas_progress {
            self.content_h = 0.0;
            centered(p, rect.center().x, rect.center().y - 10.0, &format!("Carregando mangás… {done}/{total}"));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.mangas_error {
            self.content_h = 0.0;
            let msg = format!("Catálogo de mangá indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(pos2(rect.center().x, rect.center().y + 16.0), vec2(150.0, 36.0));
            if secondary_button(ui, p, btn, ui.scope_id().with("mangas-retry"), "Tentar de novo", true, "Recarregar catálogo de mangá").clicked() {
                self.mangas_error = None;
                self.load_mangas(ui.ctx());
            }
            return;
        }
        if self.mangas.is_none() {
            centered(p, rect.center().x, rect.center().y - 10.0, "Carregando mangás…");
            self.load_mangas(ui.ctx());
            return;
        }

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.mangas_letter) {
            self.mangas_letter = value;
            self.scroll = 0.0;
        }

        // Busca própria: a caixa do topo filtra este catálogo (não consulta o acervo) e a barra de
        // letras recorta por inicial. A lista é memoizada pela chave abaixo: refiltrar 1.016 entradas
        // a cada quadro é desperdício num app que repinta enquanto o mouse anda.
        let key = (self.query.trim().to_owned(), self.mangas_letter, self.mangas.as_ref().map_or(0, Vec::len));
        if self.mangas_filter_for.as_ref() != Some(&key) {
            self.mangas_filter = filter_mangas(self.mangas.as_deref().unwrap_or(&[]), &key.0, key.1);
            self.mangas_filter_for = Some(key);
        }
        // `catalog_grid` precisa de `&mut self`: a lista sai e volta, sem clonar.
        let filtered = std::mem::take(&mut self.mangas_filter);
        let grid = Rect::from_min_max(pos2(rect.left(), bar.bottom() + 10.0), rect.max);
        self.catalog_grid(ui, p, grid, &filtered, "vols");
        self.mangas_filter = filtered;
    }

    fn search_results(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let q = self.query.trim().to_owned();
        let back = Rect::from_min_size(pos2(rect.right() - 132.0, rect.top()), vec2(132.0, 30.0));
        if secondary_button(ui, p, back, ui.scope_id().with("search-back"), "Voltar às pastas", true, "Limpar busca").clicked() {
            self.search_page = false;
            return;
        }

        // Fallback do catálogo local: grade com capas, como sempre foi.
        if !self.search_hits.is_empty() {
            let hits = self.search_hits.clone();
            let label = format!("{} no catálogo local para \"{q}\"", hits.len());
            text(p, pos2(rect.left(), rect.top() + 4.0), &label, font(13.0, 500), MUTED());
            let grid = Rect::from_min_max(pos2(rect.left(), rect.top() + 42.0), rect.max);
            self.catalog_grid(ui, p, grid, &hits, "eps");
            return;
        }

        // Resultado do servidor: linha por pasta, com o tipo, exatos primeiro.
        let (rows, split): (Vec<(String, String, String, bool)>, usize) = match &self.search {
            Some(server) => {
                let (matched, others) = split_hits(&server.results, &q);
                let rows = matched
                    .iter()
                    .map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), true))
                    .chain(others.iter().map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), false)))
                    .collect();
                (rows, matched.len())
            }
            None => (Vec::new(), 0),
        };

        if rows.is_empty() {
            let msg = if self.search_loading { "Buscando…" } else { "Nenhum resultado encontrado" };
            centered(p, rect.center().x, rect.top() + 60.0, msg);
            return;
        }

        let has_others = split > 0 && split < rows.len();
        let label = if has_others {
            format!(
                "{} resultados para \"{q}\" — {split} casam e {} são aproximados",
                rows.len(),
                rows.len() - split
            )
        } else {
            format!("{} resultados para \"{q}\"", rows.len())
        };
        text(p, pos2(rect.left(), rect.top() + 4.0), &label, font(13.0, 500), MUTED());

        let list = Rect::from_min_max(pos2(rect.left(), rect.top() + 34.0), rect.max);
        let row_h = 46.0;
        let group_h = if has_others { 30.0 } else { 0.0 };
        let content_h = rows.len() as f32 * row_h + group_h + 8.0;
        self.content_h = content_h;
        self.handle_scroll(ui, list, (content_h - list.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list));
        let cp = &clipped;
        let mut y = list.top() - self.scroll;
        let mut navigate = None;
        for (i, (kind, name, path, matched)) in rows.iter().enumerate() {
            if i == split && has_others {
                y += group_h;
                text(cp, pos2(list.left() + 4.0, y - group_h + 8.0), "Outros resultados (por aproximação)", font(12.0, 600), MUTED());
            }
            let row = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), row_h - 6.0));
            y += row_h;
            if !list.intersects(row) {
                continue;
            }
            let resp = ui.interact(row.intersect(list), ui.scope_id().with(("srv-hit", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            let kw = text_width_p(cp, kind, font(10.0, 700));
            let badge = Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 9.0), vec2(kw + 12.0, 18.0));
            p.rect_filled(badge, CornerRadius::same(5), SURFACE_ELEVATED());
            text(cp, pos2(badge.left() + 6.0, badge.center().y - 7.0), kind, font(10.0, 700), if *matched { PRIMARY() } else { MUTED() });
            let text_x = badge.right() + 10.0;
            text(cp, pos2(text_x, row.top() + 4.0), name, font(14.0, 600), if *matched { FOREGROUND() } else { MUTED() });
            text(cp, pos2(text_x, row.top() + 22.0), path, font(11.0, 400), MUTED());
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        if let Some(path) = navigate {
            self.go(ui.ctx(), path);
        }
    }

    /// Abre um capítulo do acervo (`cbz`/`cbr`/`rar`): baixa uma vez para o cache e mostra a
    /// primeira página.
    fn open_reader(&mut self, ctx: &egui::Context, remote: String, title: String) {
        let Some(session) = self.session.clone() else {
            self.player_error = Some("sessão expirada: entre de novo para abrir o mangá".to_owned());
            return;
        };
        self.player = None;
        self.player_proxy = None;
        self.close_reader();
        self.reader_seq += 1;
        let id = self.reader_seq;
        // shortcut: o cache guarda o arquivo inteiro do capítulo e nunca é limpo; limpar quando começar a incomodar.
        let file = reader_cache_file(&remote, &title);
        let start = self.reader_progress.get(&remote).copied().unwrap_or(0);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.reader = Some(Reader {
            id,
            title: title.clone(),
            remote: remote.clone(),
            file: file.clone(),
            pages: Vec::new(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: self.settings.reader_fit_width,
            mode: ReaderMode::of(&self.settings),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: presence::now(),
            cancel: cancel.clone(),
        });
        prune_reader_cache(self.reader.as_ref().map(|reader| reader.file.as_path()));
        let tx = self.reader_tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                std::fs::create_dir_all(reader_cache_dir())
                    .map_err(|e| format!("pasta do leitor: {e}"))?;
                let (_, client) = session_client(session)?;
                // Zip: listar pelo diretório central remoto evita baixar o contêiner inteiro. Com o
                // arquivo já no cache, o caminho local sai mais barato que alguns blocos de rede.
                if !file.exists()
                    && matches!(chapter::kind_of(&title), chapter::Kind::Zip)
                    && let Some(chapters) = remote_container(&client, &remote)
                {
                    return Ok(ReaderMsg::Chapters { id, chapters });
                }
                if !file.exists() {
                    let pause = std::sync::atomic::AtomicBool::new(false);
                    client
                        .download(&remote, &file, &mut |_, _| {}, &cancel, &pause)
                        .map_err(|e| e.to_string())?;
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed { id, index: None, error }));
            ctx2.request_repaint();
        });
    }

    /// Abre um capítulo guardado dentro de um contêiner: extrai para o cache (uma vez) e segue como
    /// qualquer outro arquivo local.
    fn reader_open_inner(&mut self, ctx: &egui::Context, source: ContainerSource, name: String) {
        let Some(session) = self.session.clone() else {
            self.player_error = Some("sessão expirada: entre de novo para abrir o capítulo".to_owned());
            return;
        };
        let remote = match &source {
            ContainerSource::Remote(remote) => format!("{remote}/{name}"),
            ContainerSource::File(path) => format!("{}/{name}", path.display()),
        };
        let start = self.reader_progress.get(&remote).copied().unwrap_or(0);
        let file = reader_cache_file(&remote, &name);
        self.close_reader();
        self.reader_seq += 1;
        let id = self.reader_seq;
        self.reader = Some(Reader {
            id,
            title: name.clone(),
            remote,
            file: file.clone(),
            pages: Vec::new(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: self.settings.reader_fit_width,
            mode: ReaderMode::of(&self.settings),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: presence::now(),
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
        prune_reader_cache(self.reader.as_ref().map(|reader| reader.file.as_path()));
        let tx = self.reader_tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                if !file.exists() {
                    match &source {
                        ContainerSource::File(container) => chapter::extract(container, &name, &file)?,
                        ContainerSource::Remote(container) => {
                            let (_, client) = session_client(session)?;
                            let mut source = RemoteZip::open(&client, container.clone())?;
                            chapter::extract_from(&mut source, &name, &file)?;
                        }
                    }
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed { id, index: None, error }));
            ctx2.request_repaint();
        });
    }

    /// Id no MyAnimeList da série que está no player, pela mesma resolução que o presence usa.
    fn player_mal_id(&self) -> Option<i64> {
        presence::resolve_media(self.player_remote.as_deref(), &self.player_title, self.catalog.as_deref()).mal_id
    }

    fn update_presence(&mut self) {
        self.presence.set_generic(self.settings.discord_presence_style == "generico");
        if !self.settings.discord_presence {
            self.presence.update(presence::State::Disabled);
            return;
        }
        if let Some(ext) = self.external_proc.as_mut() {
            if !matches!(ext.child.try_wait(), Ok(None)) {
                self.external_proc = None;
            }
        }
        let catalog = self.catalog.as_deref();
        let state = if let Some(r) = &self.reader {
            let series = self.mangas.as_deref().and_then(|entries| manga::series_for(entries, &r.remote));
            let cover = series.map(|entry| entry.image.clone()).filter(|image| !image.is_empty());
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
        } else if let Some(player) = self.player.as_ref().filter(|_| !self.player_hidden)
            && let Ok(p) = player.lock()
            && !p.eof()
        {
            let info = presence::resolve_media(self.player_remote.as_deref(), &self.player_title, catalog);
            let (start, end) = if p.paused() {
                (None, None)
            } else {
                let pos = p.time_pos().max(0.0);
                let dur = p.duration().max(0.0);
                let now = presence::now();
                (Some(now - pos as i64), (dur > pos).then(|| now + (dur - pos) as i64))
            };
            presence::State::Watching {
                title: info.title,
                episode: info.episode,
                cover: info.cover,
                start,
                end,
                audio: self.player_audio,
                link: info.mal_id.map(|id| mal_url(false, id)),
            }
        } else if let Some(ext) = &self.external_proc {
            let info = presence::resolve_media(ext.remote.as_deref(), &ext.title, catalog);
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
            let area = if self.active_playlist.is_some() {
                presence::IdleArea::Playlist
            } else if self.search_page {
                presence::IdleArea::Busca
            } else if self.catalog_mode {
                presence::IdleArea::Catalogo
            } else if self.mangas_mode {
                presence::IdleArea::Mangas
            } else {
                presence::IdleArea::Acervo
            };
            presence::State::Idle(area)
        };
        self.presence.update(state);
    }

    /// Guarda em que página o capítulo aberto está. Só escreve quando muda de verdade: no contínuo o
    /// índice anda enquanto rola, e regravar a cada quadro seria I/O à toa.
    fn save_reader_progress(&mut self) {
        let Some(reader) = &self.reader else { return };
        if reader.pages.is_empty() {
            return;
        }
        let index = reader.index.min(reader.pages.len() - 1);
        if self.reader_progress.get(&reader.remote) == Some(&index) {
            return;
        }
        self.reader_progress.insert(reader.remote.clone(), index);
        if let Err(e) = progress::save(&self.reader_progress) {
            if cfg!(debug_assertions) {
                eprintln!("progresso: {e}");
            }
        }
    }

    /// Última página pediu a próxima: abre o capítulo seguinte da mesma pasta, ou o próximo capítulo
    /// guardado no contêiner aberto.
    fn reader_next_chapter(&mut self, ctx: &egui::Context) {
        let Some(reader) = &self.reader else { return };
        if reader.pages.is_empty() {
            return;
        }
        let name = reader.remote.rsplit('/').next().unwrap_or_default().to_owned();
        // Dentro de um contêiner o próximo é o próximo capítulo da lista dele; no fim da lista,
        // continua no arquivo seguinte da pasta (o acervo põe `Caps. 1-100.zip` e `Caps. 101-200.zip`
        // lado a lado) em vez de parar no fim do primeiro.
        let mut from = name.clone();
        if let Some(container) = self.container.clone()
            && container.chapters.iter().any(|chapter| *chapter == name)
        {
            if let Some(next) = next_chapter(container.chapters.iter().map(String::as_str), &name) {
                self.reader_open_inner(ctx, container.source.clone(), next);
                return;
            }
            from = container.title.clone();
        }
        let Some(listing) = &self.listing else { return };
        if let Some(next) = next_chapter(listing.files.iter().map(|file| file.name.as_str()), &from) {
            let remote = join_path(&self.path, &next);
            self.open_reader(ctx, remote, next);
            return;
        }
        self.reader_next_folder(ctx);
    }

    /// Fim da pasta: se ela é uma versão dentro de um título (`Abara (2005)/Versão Chrono`), segue para
    /// o primeiro capítulo da versão seguinte em vez de parar no fim do primeiro volume.
    fn reader_next_folder(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.clone() else { return };
        let Some((parent, folder)) = self.path.rsplit_once('/') else { return };
        // Fora de uma pasta de título o vizinho é outro mangá: emendar ali seria ler o título errado.
        if !is_title_folder(parent.rsplit('/').next().unwrap_or_default()) {
            return;
        }
        let Some(reader) = self.reader.as_ref().filter(|reader| !reader.pages.is_empty()) else { return };
        let id = reader.id;
        let (parent, folder) = (parent.to_owned(), folder.to_owned());
        let tx = self.reader_tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let found = (|| -> Result<Option<(String, String)>, String> {
                let (_, client) = session_client(session)?;
                let list = |path: &str| -> Result<(Vec<String>, Vec<String>), String> {
                    let listing = client.list(path).map_err(|e| e.to_string())?;
                    let mut dirs = Vec::new();
                    let mut files = Vec::new();
                    for info in listing.files {
                        if info.is_directory {
                            dirs.push(info.name);
                        } else {
                            files.push(info.name);
                        }
                    }
                    Ok((dirs, files))
                };
                sibling_chapter(&parent, &folder, &list)
            })();
            // Nada adiante (última versão do título): o leitor fica onde está, sem erro na tela.
            if let Ok(Some((remote, title))) = found {
                let _ = tx.send(ReaderMsg::NextChapter { id, remote, title });
            }
            ctx2.request_repaint();
        });
    }

    fn close_reader(&mut self) {
        self.save_reader_progress();
        if let Some(reader) = self.reader.take() {
            reader.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        prune_reader_cache(None);
    }

    fn reader_zoom_by(&mut self, delta: f32) {
        if let Some(reader) = &mut self.reader {
            reader.zoom = reader_zoom_step(reader.zoom, delta);
        }
    }

    fn reader_zoom_scale(&mut self, factor: f32) {
        if let Some(reader) = &mut self.reader {
            reader.zoom = reader_zoom_mul(reader.zoom, factor);
        }
    }

    fn reader_reset_zoom(&mut self) {
        if let Some(reader) = &mut self.reader {
            reader.zoom = 1.0;
            reader.pan = egui::Vec2::ZERO;
        }
    }

    fn reader_toggle_fit(&mut self) {
        let fit = match &mut self.reader {
            Some(reader) => {
                reader.fit_width = !reader.fit_width;
                reader.pan = egui::Vec2::ZERO;
                reader.fit_width
            }
            None => return,
        };
        self.settings.reader_fit_width = fit;
        let _ = settings::save(&self.settings);
    }

    /// Id no MyAnimeList da série que está aberta no leitor, achada pela pasta do arquivo.
    fn reader_mal_id(&self) -> Option<i64> {
        let remote = &self.reader.as_ref()?.remote;
        manga::series_for(self.mangas.as_deref().unwrap_or(&[]), remote)?.mal_id
    }

    fn reader_cycle_mode(&mut self) {
        let mode = ReaderMode::of(&self.settings).next();
        self.settings.reader_mode = mode.as_str().to_owned();
        let _ = settings::save(&self.settings);
        let Some(reader) = &mut self.reader else { return };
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
        let Some(reader) = &mut self.reader else { return };
        let step = reader.webtoon_step.max(80.0) * 0.85;
        reader.webtoon_scroll = match nav {
            ReaderNav::Prev => (reader.webtoon_scroll - step).max(0.0),
            ReaderNav::Next => reader.webtoon_scroll + step,
            ReaderNav::First => 0.0,
            ReaderNav::Last => f32::MAX,
        };
    }

    fn reader_goto(&mut self, ctx: &egui::Context, index: usize) {
        let Some(reader) = &mut self.reader else { return };
        if reader.pages.is_empty() || index >= reader.pages.len() || index == reader.index {
            return;
        }
        reader.index = index;
        reader.pan = egui::Vec2::ZERO;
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
        if let Some(reader) = &mut self.reader {
            trim_reader_cache(reader);
        }
        self.reader_prefetch(ctx);
    }

    fn poll_reader(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        while let Ok(msg) = self.reader_rx.try_recv() {
            // Contêiner não é capítulo: o leitor sai de cena e o acervo lista os capítulos de dentro.
            if let ReaderMsg::Chapters { id, chapters } = &msg
                && let Some(reader) = self.reader.as_ref().filter(|reader| reader.id == *id)
            {
                let source = if reader.file.exists() {
                    ContainerSource::File(reader.file.clone())
                } else {
                    ContainerSource::Remote(reader.remote.clone())
                };
                let container = Container { source, title: reader.title.clone(), chapters: chapters.clone() };
                self.close_reader();
                self.container = Some(container);
                self.scroll = 0.0;
                changed = true;
                continue;
            }
            // A pasta acabou e o próximo capítulo já veio resolvido da outra versão do título.
            if let ReaderMsg::NextChapter { id, remote, title } = &msg
                && self.reader.as_ref().is_some_and(|reader| reader.id == *id)
            {
                self.open_reader(ctx, remote.clone(), title.clone());
                changed = true;
                continue;
            }
            let Some(reader) = &mut self.reader else { continue };
            changed |= apply_reader_msg(reader, msg, |name, img| Some(texture_from(ctx, name, img)));
        }
        if changed {
            ctx.request_repaint();
        }
        if let Some(reader) = &mut self.reader {
            trim_reader_cache(reader);
        }
        // Preenche o que faltar (página atual e vizinhas); sem nada faltando, não faz nada.
        self.reader_prefetch(ctx);
        self.save_reader_progress();
    }

    /// Decodifica em segundo plano a página atual e as vizinhas (`atual ± PREFETCH`), para a virada
    /// não pagar decode. Medido nos volumes do acervo: abrir o arquivo custa ~7 ms e decodificar
    /// domina (10–45 ms por página), então vale decodificar adiantado.
    fn reader_prefetch(&mut self, ctx: &egui::Context) {
        let Some(reader) = &mut self.reader else { return };
        if reader.pages.is_empty() {
            return;
        }
        let current = reader.index;
        let len = reader.pages.len();
        let mut wanted: Vec<usize> = Vec::new();
        if reader.texture.is_none() && !reader.cache.contains_key(&current) {
            wanted.push(current);
        }
        for step in 1..=PREFETCH {
            for index in [current + step, current.saturating_sub(step)] {
                if index < len && index != current && !reader.cache.contains_key(&index) {
                    wanted.push(index);
                }
            }
        }
        wanted.retain(|index| !reader.pending.contains(index) && !reader.failed.contains(index));
        if wanted.is_empty() {
            return;
        }
        let id = reader.id;
        let file = reader.file.clone();
        let tx = self.reader_tx.clone();
        for index in wanted {
            reader.pending.insert(index);
            let name = reader.pages[index].clone();
            let file = file.clone();
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let msg = match chapter::page(&file, &name).and_then(|bytes| chapter::decode(&bytes)) {
                    Ok(image) => ReaderMsg::Page { id, index, image },
                    Err(error) => ReaderMsg::Failed { id, index: Some(index), error },
                };
                let _ = tx.send(msg);
                ctx.request_repaint();
            });
        }
    }

    fn reader_overlay(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(view) = self.reader.as_ref().map(ReaderView::of) else { return };
        p.rect_filled(full, CornerRadius::ZERO, Color32::from_rgb(9, 9, 12));

        let bar = Rect::from_min_size(full.min, vec2(full.width(), 46.0));
        p.rect_filled(bar, CornerRadius::ZERO, Color32::from_rgb(14, 14, 18));
        text(p, pos2(bar.left() + 18.0, bar.center().y - 9.0), &view.title, font(13.5, 600), FOREGROUND());
        text(p, pos2(bar.center().x, bar.center().y - 9.0), &view.counter, font(13.0, 500), MUTED());

        // Controles, da direita para a esquerda: fechar, zoom, encaixe e modo de leitura.
        let close = Rect::from_min_size(pos2(bar.right() - 46.0, bar.center().y - 15.0), vec2(30.0, 30.0));
        let close_clicked =
            icon_button(ui, p, close, ui.scope_id().with("reader-close"), Icon::X, FOREGROUND(), true, "Fechar (Esc)").clicked();
        let zoom_rect = Rect::from_min_size(pos2(close.left() - 60.0, bar.center().y - 12.0), vec2(52.0, 24.0));
        let zoom_clicked = reader_pill(
            ui,
            p,
            zoom_rect,
            ui.scope_id().with("reader-zoom"),
            &format!("{}%", (view.zoom * 100.0).round() as i32),
            view.zoom != 1.0,
            "+ / - ampliam, 0 volta a 100%",
        )
        .clicked();
        // No contínuo a coluna já acompanha a largura: o encaixe não tem o que alternar.
        let fit_rect = Rect::from_min_size(pos2(zoom_rect.left() - 52.0, bar.center().y - 12.0), vec2(44.0, 24.0));
        let fit_clicked = !view.mode.is_webtoon()
            && reader_pill(ui, p, fit_rect, ui.scope_id().with("reader-fit"), "FIT", view.fit_width, "Ajustar pela largura (F)")
                .clicked();
        let mode_left = if view.mode.is_webtoon() { fit_rect.left() } else { fit_rect.left() - 52.0 };
        let mode_rect = Rect::from_min_size(pos2(mode_left, bar.center().y - 12.0), vec2(44.0, 24.0));
        let mode_clicked = reader_pill(
            ui,
            p,
            mode_rect,
            ui.scope_id().with("reader-mode"),
            view.mode.label(),
            view.mode != ReaderMode::Ltr,
            "Modo de leitura: LTR ocidental, RTL mangá, WEB coluna contínua",
        )
        .clicked();
        // A série aberta pode ter par no MyAnimeList; sem id, o botão não aparece.
        let mal_id = self.reader_mal_id();
        let mal_rect = Rect::from_min_size(pos2(mode_rect.left() - 52.0, bar.center().y - 12.0), vec2(44.0, 24.0));
        let mal_clicked = mal_id.is_some()
            && reader_pill(ui, p, mal_rect, ui.scope_id().with("reader-mal"), "MAL", false, "Abrir no MyAnimeList")
                .clicked();

        let body = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        if view.mode.is_webtoon() {
            self.reader_webtoon(ui, p, body, &view);
        } else {
            self.reader_paged(ui, p, body, &view);
        }
        if mal_clicked && let Some(id) = mal_id {
            if let Err(e) = auth::open_url(&mal_url(true, id)) {
                self.player_error = Some(format!("abrir no MyAnimeList: {e}"));
            }
        }
        if mode_clicked {
            self.reader_cycle_mode();
        }
        if fit_clicked {
            self.reader_toggle_fit();
        }
        if zoom_clicked {
            self.reader_reset_zoom();
        }
        if close_clicked {
            self.close_reader();
        }
    }

    /// Uma página por vez: encaixa na janela (ou na largura), arrasta quando passa da tela e vira
    /// clicando numa metade — invertida em RTL.
    fn reader_paged(&mut self, ui: &mut egui::Ui, p: &egui::Painter, body: Rect, view: &ReaderView) {
        // Encaixe: `FIT` usa a largura toda (a altura pede arrasto); o normal cabe inteiro na janela
        // e nunca amplia além do tamanho original.
        let fit_scale = |size: egui::Vec2| {
            let fit = if view.fit_width {
                body.width() / size.x
            } else {
                (body.width() / size.x).min(body.height() / size.y).min(1.0)
            };
            size * (fit * view.zoom)
        };
        let scaled = view.texture.as_ref().map(|tex| fit_scale(tex.size_vec2()));
        if let (Some(tex), Some(scaled)) = (&view.texture, scaled) {
            p.with_clip_rect(p.clip_rect().intersect(body)).image(
                tex.id(),
                Rect::from_center_size(body.center() + view.pan, scaled),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if let Some(err) = &view.error {
            let x = body.center().x - text_width_p(p, err, font(13.0, 500)) / 2.0;
            text(p, pos2(x, body.center().y), err, font(13.0, 500), Color32::from_rgb(220, 120, 120));
        } else {
            let msg = "Abrindo mangá…";
            let x = body.center().x - text_width_p(p, msg, font(13.0, 500)) / 2.0;
            text(p, pos2(x, body.center().y), msg, font(13.0, 500), MUTED());
        }

        // Ctrl+roda (ou gesto de zoom) amplia; roda sozinha não mexe em nada.
        let wheel = ui.input(|i| i.zoom_delta());
        if (wheel - 1.0).abs() > 0.001 {
            self.reader_zoom_scale(wheel);
        }
        // Arrastar move a página ampliada; clicar numa metade vira (invertido em RTL).
        let area = ui.interact(body, ui.scope_id().with("reader-body"), Sense::click_and_drag());
        if area.dragged() {
            let moved = clamp_pan(view.pan + area.drag_delta(), scaled.unwrap_or(body.size()), body.size());
            if let Some(reader) = &mut self.reader {
                reader.pan = moved;
            }
        }
        if area.clicked() {
            let left = area.interact_pointer_pos().map(|pos| pos.x < body.center().x).unwrap_or(false);
            match reader_half_nav(view.mode, left) {
                ReaderNav::Prev => self.reader_goto(ui.ctx(), view.index.saturating_sub(1)),
                ReaderNav::Next if view.index >= view.pages.saturating_sub(1) => self.reader_next_chapter(ui.ctx()),
                ReaderNav::Next => self.reader_goto(ui.ctx(), view.index + 1),
                ReaderNav::First => self.reader_goto(ui.ctx(), 0),
                ReaderNav::Last => self.reader_goto(ui.ctx(), view.pages.saturating_sub(1)),
            }
        }
    }

    /// Coluna contínua: as páginas empilham na largura da janela e a rolagem substitui a virada.
    /// Página ainda não decodificada vira bloco vazio, para o layout não pular quando ela chega.
    fn reader_webtoon(&mut self, ui: &mut egui::Ui, p: &egui::Painter, body: Rect, view: &ReaderView) {
        if view.pages == 0 {
            let (msg, color) = match &view.error {
                Some(err) => (err.as_str(), Color32::from_rgb(220, 120, 120)),
                None => ("Abrindo mangá…", MUTED()),
            };
            let x = body.center().x - text_width_p(p, msg, font(13.0, 500)) / 2.0;
            text(p, pos2(x, body.center().y), msg, font(13.0, 500), color);
            return;
        }
        let width = body.width() * view.zoom;
        let (tops, heights) = webtoon_layout(view.pages, width, &view.ratios);
        let total = tops[view.pages - 1] + heights[view.pages - 1];
        let max_scroll = (total - body.height()).max(0.0);
        // Roda do mouse rola (é o gesto do contínuo); Ctrl+roda continua ampliando.
        let (wheel, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        if (zoom - 1.0).abs() > 0.001 {
            self.reader_zoom_scale(zoom);
        }
        let area = ui.interact(body, ui.scope_id().with("reader-body"), Sense::drag());
        let mut scroll = match view.anchor {
            Some(anchor) => tops[anchor.min(view.pages - 1)],
            None => view.scroll - wheel,
        };
        if area.dragged() {
            scroll -= area.drag_delta().y;
        }
        let scroll = scroll.clamp(0.0, max_scroll);

        let left = body.center().x - width / 2.0;
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let clipped = p.with_clip_rect(p.clip_rect().intersect(body));
        for index in 0..view.pages {
            let rect = Rect::from_min_size(pos2(left, body.top() + tops[index] - scroll), vec2(width, heights[index]));
            if !body.intersects(rect) {
                continue;
            }
            match view.cache.get(&index) {
                Some(tex) => clipped.image(tex.id(), rect, uv, Color32::WHITE),
                None => clipped.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(18, 18, 24)),
            };
        }

        // O contador segue a página que ocupa o centro da janela: é o que se está lendo.
        let index = webtoon_page_at(&tops, scroll + body.height() * 0.5);
        if let Some(reader) = &mut self.reader {
            reader.webtoon_scroll = scroll;
            reader.webtoon_step = body.height();
            reader.webtoon_anchor = None;
            reader.index = index;
        }
    }

    /// Grade de capas do catálogo. `unit` é o rótulo da contagem: `eps` no anime, `vols` no mangá.
    fn catalog_grid(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, entries: &[catalog::Entry], unit: &str) {
        if entries.is_empty() {
            self.content_h = 0.0;
            centered(p, clip.center().x, clip.center().y - 10.0, "Nenhum resultado encontrado");
            return;
        }
        let cols = (((clip.width() + 16.0) / 200.0).floor() as usize).max(1);
        let gap = 16.0;
        let card_w = (clip.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let cover_h = card_w * 1.5;
        let card_h = cover_h + 62.0;
        let rows = (entries.len() + cols - 1) / cols;
        let total_h = rows as f32 * (card_h + gap);

        self.content_h = total_h;
        self.handle_scroll(ui, clip, (self.content_h - clip.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let cp = &clipped;
        let mut navigate = None;
        for (i, entry) in entries.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let x = clip.left() + col as f32 * (card_w + gap);
            let card = Rect::from_min_size(
                pos2(x, clip.top() + row as f32 * (card_h + gap) - self.scroll),
                vec2(card_w, card_h),
            );
            if !clip.intersects(card) {
                continue;
            }
            self.ensure_cover(entry);
            // Recorte no `clip`: card rolado para fora não pode roubar o clique da barra de letras.
            let resp = ui.interact(card.intersect(clip), ui.scope_id().with(("catalog-card", entry.id, i)), Sense::click());
            let hovered = resp.hovered();
            cp.rect_filled(card, CornerRadius::same(RADIUS_CARD), if hovered { SECONDARY_HALF() } else { SURFACE() });
            cp.rect_stroke(
                card,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(1.0, if hovered { PRIMARY_THIRTY() } else { BORDER_HALF() }),
                StrokeKind::Inside,
            );
            let cover = Rect::from_min_size(card.min, vec2(card_w, cover_h));
            match self.covers.get(entry.id) {
                Some(tex) => draw_cover(cp, tex, cover),
                None => {
                    cp.rect_filled(cover, CornerRadius { nw: RADIUS_CARD, ne: RADIUS_CARD, sw: 0, se: 0 }, SURFACE_ELEVATED());
                    icons::draw(
                        cp,
                        Rect::from_center_size(cover.center(), vec2(28.0, 28.0)),
                        Icon::Folder,
                        MUTED(),
                        2.0,
                    );
                }
            }
            let inner_w = card_w - 16.0;
            let max_chars = (inner_w / 7.6).max(8.0) as usize;
            text(cp, pos2(card.left() + 8.0, card.top() + cover_h + 6.0), &truncate(&entry.title, max_chars), font(13.0, 600), FOREGROUND());
            let mut meta = Vec::new();
            if let Some(year) = entry.year {
                meta.push(year.to_string());
            }
            if let Some(eps) = entry.episodes {
                meta.push(format!("{eps} {unit}"));
            }
            let meta = meta.join(" • ");
            text(cp, pos2(card.left() + 8.0, card.top() + cover_h + 26.0), &truncate(&meta, max_chars + 4), font(11.0, 400), MUTED());
            if let Some(score) = entry.score {
                let score = format!("{score:.2}");
                let sw = text_width_p(cp, &score, font(11.0, 500));
                let sx = card.right() - 8.0 - sw;
                icons::draw(
                    cp,
                    Rect::from_min_size(pos2(sx - 13.0, card.top() + cover_h + 28.0), vec2(10.0, 10.0)),
                    Icon::Star,
                    WARNING(),
                    1.6,
                );
                text(cp, pos2(sx, card.top() + cover_h + 26.0), &score, font(11.0, 500), MUTED());
            }
            if resp.clicked() {
                navigate = Some(entry.folder());
            }
        }
        if let Some(target) = navigate {
            self.catalog_mode = false;
            self.mangas_mode = false;
            self.settings.catalog = false;
            let _ = settings::save(&self.settings);
            self.go(ui.ctx(), target);
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, files: &[FileInfo]) {
        let cols = columns_for_width(clip.width());
        let twice_grid = theme::is_twice();
        let gap = 18.0;
        let row_gap = if twice_grid { 26.0 } else { 16.0 };
        let top_pad = if twice_grid { 16.0 } else { 4.0 };
        let card_w = (clip.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let total_rows = (files.len() + cols - 1) / cols;
        let total_h = top_pad + total_rows as f32 * (82.0 + row_gap);
        self.content_h = total_h + 8.0;
        self.handle_scroll(ui, clip, (self.content_h - clip.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;
        let mut navigate = None;
        let mut download = None;
        let mut menu: Option<(Pos2, CtxTarget)> = None;
        let now = ui.input(|i| i.time);

        for (i, entry) in files.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let x = clip.left() + col as f32 * (card_w + gap);
            let mut card = Rect::from_min_size(
                pos2(x, clip.top() + top_pad + row as f32 * (82.0 + row_gap) - self.scroll),
                vec2(card_w, 82.0),
            );
            if !clip.intersects(card) {
                continue;
            }
            let is_selected = self.selected.contains(&entry.name);
            let check_hit = Rect::from_min_size(pos2(card.right() - 36.0, card.top() + 10.0), vec2(32.0, 32.0));
            let check_visual = Rect::from_center_size(check_hit.center(), vec2(20.0, 20.0));

            let hovered = ui.rect_contains_pointer(card.intersect(clip));
            if hovered {
                card = card.translate(vec2(0.0, -4.0));
            }
            let check_hit = if hovered { check_hit.translate(vec2(0.0, -4.0)) } else { check_hit };
            let check_visual = if hovered { check_visual.translate(vec2(0.0, -4.0)) } else { check_visual };

            let check_clicked = if hovered || is_selected {
                draw_checkbox(ui, p, check_hit, check_visual, ui.scope_id().with(("card-chk", i)), is_selected)
            } else {
                false
            };

            let card_hit = if hovered || is_selected {
                Rect::from_min_max(card.min, pos2(check_hit.left(), card.bottom()))
            } else {
                card
            };
            // Recorte no `clip`: card fora da área visível não pode roubar o clique do cabeçalho.
            let resp = ui.interact(card_hit.intersect(clip), ui.scope_id().with(("card", i)), Sense::click());

            if check_clicked {
                if is_selected {
                    self.selected.remove(&entry.name);
                } else {
                    self.selected.insert(entry.name.clone());
                }
            } else if resp.double_clicked() && !entry.is_directory {
                // Duplo clique em episódio: baixar (e cancela o play do primeiro clique).
                self.play_click = None;
                download = Some((join_path(&self.path, &entry.name), entry.name.clone(), entry.size));
            } else if resp.clicked() {
                let remote = join_path(&self.path, &entry.name);
                if entry.is_directory {
                    self.folder_click = Some((now, remote.clone(), entry.name.clone()));
                    navigate = Some(remote);
                } else {
                    self.play_click = Some((now + PLAY_CLICK_DELAY, remote, entry.name.clone()));
                }
            }
            if resp.secondary_clicked() {
                let pos = ui.input(|i| i.pointer.interact_pos()).unwrap_or(card.center());
                let path = join_path(&self.path, &entry.name);
                menu = Some((
                    pos,
                    if entry.is_directory {
                        CtxTarget::Folder { path, name: entry.name.clone() }
                    } else {
                        CtxTarget::File { remote: path, name: entry.name.clone(), size: entry.size }
                    },
                ));
            }

            let twice = theme::is_twice();
            if twice && hovered {
                card = card.translate(vec2(-2.0, -2.0));
            }
            if twice {
                let off = if hovered { vec2(6.0, 6.0) } else { vec2(4.0, 4.0) };
                let (card_bg, title_fg, meta_fg, tile_bg) = if entry.is_directory {
                    theme::twice_folder_palette(i)
                } else {
                    (SURFACE(), FOREGROUND(), MUTED(), SURFACE_ELEVATED())
                };
                let card_rad = if entry.is_directory {
                    CornerRadius { nw: 0, ne: 18, sw: 18, se: 18 }
                } else {
                    CornerRadius::same(18)
                };
                let neon = theme::is_twice_dark();
                let outline = if is_selected {
                    PRIMARY_THIRTY()
                } else if neon && hovered {
                    theme::NEON_HOVER
                } else if neon && entry.is_directory && i % 3 != 1 {
                    theme::APRICOT
                } else {
                    BORDER()
                };
                if neon && (hovered || is_selected || card_bg == theme::APRICOT) {
                    twice_glow(p, card, card_rad, if hovered { PRIMARY() } else { outline }, 34);
                } else {
                    p.rect_filled(card.translate(off), card_rad, SHADOW());
                }
                if entry.is_directory {
                    let tab = Rect::from_min_size(pos2(card.left(), card.top() - 10.0), vec2(card.width() * 0.42, 12.0));
                    let tab_rad = CornerRadius { nw: 8, ne: 12, sw: 0, se: 0 };
                    p.rect_filled(tab, tab_rad, card_bg);
                    // Contorno apenas em volta da aba (esquerda, topo, direita) para unir com o corpo da pasta.
                    p.rect_stroke(tab, tab_rad, Stroke::new(2.0, outline), StrokeKind::Inside);
                }
                p.rect_filled(card, card_rad, card_bg);
                p.rect_stroke(
                    card,
                    card_rad,
                    Stroke::new(if is_selected { 3.0 } else { 2.0 }, outline),
                    StrokeKind::Inside,
                );
                if entry.is_directory {
                    // Cobre a linha interna entre a aba e o topo esquerdo do card.
                    p.line_segment(
                        [pos2(card.left() + 2.0, card.top() + 1.0), pos2(card.left() + card.width() * 0.42 - 2.0, card.top() + 1.0)],
                        Stroke::new(4.0, card_bg),
                    );
                }
                draw_focus_ring(p, card, 18, resp.has_focus());

                let tile = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(48.0, 48.0));
                p.rect_filled(tile, CornerRadius::same(RADIUS_TILE), tile_bg);
                p.rect_stroke(tile, CornerRadius::same(RADIUS_TILE), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
                let icon_color = if neon && !entry.is_directory {
                    FOREGROUND()
                } else if entry.is_directory && i % 3 == 2 {
                    WHITE()
                } else {
                    Color32::from_rgb(0x2a, 0x0f, 0x22)
                };
                icons::draw(
                    p,
                    Rect::from_center_size(tile.center(), vec2(22.0, 22.0)),
                    if entry.is_directory { Icon::Folder } else { Icon::File },
                    icon_color,
                    2.0,
                );
                if hovered || is_selected {
                    paint_checkbox(p, check_visual, is_selected);
                }
                explorer_entry_name(
                    p,
                    pos2(card.left() + 81.0, card.top() + 19.0),
                    card.width() - 115.0,
                    entry,
                    font(16.0, 700),
                    title_fg,
                );
                let meta = if entry.is_directory {
                    format!("pasta • {}", format_date(&entry.modified))
                } else {
                    format!("{} • {}", format_size(entry.size), format_date(&entry.modified))
                };
                text(p, pos2(card.left() + 81.0, card.top() + 43.0), &meta, font(12.0, 600), meta_fg);
            } else {
                p.rect_filled(card.translate(vec2(0.0, 1.0)), CornerRadius::same(RADIUS_CARD), SHADOW());
                p.rect_filled(
                    card,
                    CornerRadius::same(RADIUS_CARD),
                    if hovered || is_selected { SECONDARY_HALF() } else { SURFACE() },
                );
                p.rect_stroke(
                    card,
                    CornerRadius::same(RADIUS_CARD),
                    Stroke::new(
                        1.0,
                        if is_selected {
                            PRIMARY()
                        } else if hovered {
                            PRIMARY_THIRTY()
                        } else {
                            BORDER_HALF()
                        },
                    ),
                    StrokeKind::Inside,
                );
                draw_focus_ring(p, card, RADIUS_CARD, resp.has_focus());

                let tile = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(48.0, 48.0));
                if entry.is_directory {
                    gradient_rect(p, tile, RADIUS_TILE, PRIMARY(), PRIMARY_70());
                } else {
                    p.rect_filled(tile, CornerRadius::same(RADIUS_TILE), SURFACE_ELEVATED());
                }
                icons::draw(
                    p,
                    Rect::from_center_size(tile.center(), vec2(22.0, 22.0)),
                    if entry.is_directory { Icon::Folder } else { Icon::File },
                    if entry.is_directory { WHITE() } else { MUTED() },
                    2.0,
                );

                // Redesenha o checkbox por cima do fundo do card quando visível.
                if hovered || is_selected {
                    paint_checkbox(p, check_visual, is_selected);
                }

                explorer_entry_name(
                    p,
                    pos2(card.left() + 81.0, card.top() + 19.0),
                    card.width() - 115.0,
                    entry,
                    font(16.0, 600),
                    if hovered { PRIMARY() } else { FOREGROUND() },
                );
                let meta = if entry.is_directory {
                    format!("Folder • {}", format_date(&entry.modified))
                } else {
                    format!("{} • {}", format_size(entry.size), format_date(&entry.modified))
                };
                text(p, pos2(card.left() + 81.0, card.top() + 43.0), &meta, font(12.0, 400), MUTED());
            }
        }

        if let Some(path) = navigate {
            self.go(ui.ctx(), path);
        }
        if let Some((remote, name, size)) = download {
            self.start_download(ui.ctx(), remote, name, size);
        }
        if let Some((pos, target)) = menu {
            self.ctx_menu = Some((pos, target, now));
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, files: &[FileInfo]) {
        let height = 44.5 + 49.0 * files.len() as f32;
        self.content_h = height;
        self.handle_scroll(ui, clip, (height - clip.height()).max(0.0));
        let outer = Rect::from_min_size(pos2(clip.left(), clip.top() - self.scroll), vec2(clip.width(), height));
        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;

        let radius = CornerRadius::same(RADIUS_TABLE);
        let outline = if is_twice_dark() {
            p.rect_filled(outer, radius, SURFACE());
            BORDER()
        } else {
            BORDER_HALF()
        };
        p.rect_stroke(outer, radius, Stroke::new(1.0, outline), StrokeKind::Inside);

        let inner_left = outer.left() + 1.0;
        let inner_right = outer.right() - 1.0;
        let inner_w = inner_right - inner_left;
        let check_w = 48.0;
        let action_w = 72.0;
        let [name_w, size_w, date_w] = fit_table_cols(self.table_cols, inner_w, check_w, action_w);

        let head = Rect::from_min_size(pos2(inner_left, outer.top()), vec2(inner_w, 44.5));
        let all_selected = !files.is_empty() && files.iter().all(|f| self.selected.contains(&f.name));
        let hdr_chk_hit = Rect::from_min_size(pos2(inner_left + 8.0, head.center().y - 16.0), vec2(32.0, 32.0));
        let hdr_chk_vis = Rect::from_center_size(hdr_chk_hit.center(), vec2(20.0, 20.0));
        if draw_checkbox(ui, p, hdr_chk_hit, hdr_chk_vis, ui.scope_id().with("tbl-chk-all"), all_selected) {
            if all_selected {
                self.selected.clear();
            } else {
                for f in files {
                    self.selected.insert(f.name.clone());
                }
            }
        }
        paint_checkbox(p, hdr_chk_vis, all_selected);

        let headers = [("Nome", name_w), ("Tamanho", size_w), ("Modificado", date_w), ("Ações", action_w)];
        let mut hx = inner_left + check_w;
        for (label, cw) in headers {
            text(p, pos2(hx + 8.0, head.center().y - 9.0), label, font(14.0, 500), MUTED());
            hx += cw;
        }
        p.hline(inner_left..=inner_right, head.bottom(), Stroke::new(1.0, BORDER_THIRD()));

        // Divisórias arrastáveis (estilo Explorer): 8 px sobre a borda, cursor de resize.
        // A última (Modificado|Ações) fica fixa: a largura de Ações vem da direita.
        let cols = [name_w, size_w, date_w];
        let mut bx = inner_left + check_w;
        for i in 0..2 {
            bx += cols[i];
            let hit = Rect::from_min_size(pos2(bx - 4.0, head.top()), vec2(8.0, head.height())).intersect(clip);
            let resp = ui.interact(hit, ui.scope_id().with(("col-resize", i)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let dx = resp.drag_delta().x;
            if resp.dragged() && dx != 0.0 {
                self.table_cols = Some(drag_col(cols, i, dx));
            }
        }

        let mut navigate = None;
        let mut download = None;
        let mut menu: Option<(Pos2, CtxTarget)> = None;
        let now = ui.input(|i| i.time);

        for (i, entry) in files.iter().enumerate() {
            let y = head.bottom() + i as f32 * 49.0;
            let row = Rect::from_min_size(pos2(inner_left, y), vec2(inner_w, 49.0));
            if !clip.intersects(row) {
                continue;
            }
            let is_selected = self.selected.contains(&entry.name);
            let chk_hit = Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 16.0), vec2(32.0, 32.0));
            let chk_vis = Rect::from_center_size(chk_hit.center(), vec2(20.0, 20.0));
            let act_btn = Rect::from_min_size(pos2(row.right() - action_w + 16.0, row.center().y - 16.0), vec2(32.0, 32.0));
            let row_hit = Rect::from_min_max(pos2(chk_hit.right(), row.top()), pos2(act_btn.left(), row.bottom()));

            // Recorte no `clip`: linha fora da área visível não pode roubar o clique do cabeçalho.
            let resp = ui.interact(row_hit.intersect(clip), ui.scope_id().with(("row", i)), Sense::click());
            let hovered = ui.rect_contains_pointer(row.intersect(clip));
            if hovered || is_selected {
                p.rect_filled(row, CornerRadius::same(0), SECONDARY_HALF());
            }
            if i > 0 {
                p.hline(inner_left..=inner_right, y, Stroke::new(1.0, BORDER_THIRD()));
            }
            draw_focus_ring(p, row, 0, resp.has_focus());

            if draw_checkbox(ui, p, chk_hit, chk_vis, ui.scope_id().with(("tbl-chk", i)), is_selected) {
                if is_selected {
                    self.selected.remove(&entry.name);
                } else {
                    self.selected.insert(entry.name.clone());
                }
            }
            paint_checkbox(p, chk_vis, is_selected);

            icons::draw(
                p,
                Rect::from_min_size(pos2(row.left() + check_w + 8.0, row.center().y - 10.0), vec2(20.0, 20.0)),
                if entry.is_directory { Icon::Folder } else { Icon::File },
                if entry.is_directory { PRIMARY() } else { MUTED() },
                2.0,
            );
            explorer_entry_name(
                p,
                pos2(row.left() + check_w + 38.0, row.center().y - 11.0),
                name_w - 44.0,
                entry,
                font(16.0, 500),
                FOREGROUND(),
            );
            let size = if entry.is_directory { "—".to_owned() } else { format_size(entry.size) };
            text(p, pos2(row.left() + check_w + name_w + 8.0, row.center().y - 9.0), &size, font(14.0, 400), MUTED());
            text(
                p,
                pos2(row.left() + check_w + name_w + size_w + 8.0, row.center().y - 9.0),
                &format_date(&entry.modified),
                font(14.0, 400),
                MUTED(),
            );

            let act_icon = if entry.is_directory { Icon::ChevronRight } else { Icon::Download };
            let act_tip = if entry.is_directory { "Abrir pasta" } else { "Baixar arquivo" };
            let act_resp = icon_button(ui, p, act_btn, ui.scope_id().with(("tbl-act", i)), act_icon, MUTED(), true, act_tip);

            if act_resp.clicked() {
                // Botão de ação: baixar arquivo ou abrir pasta.
                if entry.is_directory {
                    navigate = Some(join_path(&self.path, &entry.name));
                } else {
                    download = Some((join_path(&self.path, &entry.name), entry.name.clone(), entry.size));
                }
            } else if resp.double_clicked() && !entry.is_directory {
                self.play_click = None;
                download = Some((join_path(&self.path, &entry.name), entry.name.clone(), entry.size));
            } else if resp.clicked() {
                let remote = join_path(&self.path, &entry.name);
                if entry.is_directory {
                    self.folder_click = Some((now, remote.clone(), entry.name.clone()));
                    navigate = Some(remote);
                } else {
                    self.play_click = Some((now + PLAY_CLICK_DELAY, remote, entry.name.clone()));
                }
            }
            if resp.secondary_clicked() {
                let pos = ui.input(|i| i.pointer.interact_pos()).unwrap_or(row.center());
                menu = Some((
                    pos,
                    if entry.is_directory {
                        CtxTarget::Folder { path: join_path(&self.path, &entry.name), name: entry.name.clone() }
                    } else {
                        CtxTarget::File {
                            remote: join_path(&self.path, &entry.name),
                            name: entry.name.clone(),
                            size: entry.size,
                        }
                    },
                ));
            }
        }

        if let Some(path) = navigate {
            self.go(ui.ctx(), path);
        }
        if let Some((remote, name, size)) = download {
            self.start_download(ui.ctx(), remote, name, size);
        }
        if let Some((pos, target)) = menu {
            self.ctx_menu = Some((pos, target, now));
        }
    }

    fn explorer_footer(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        p.rect_filled(rect, CornerRadius { nw: 0, ne: 0, sw: RADIUS_CARD, se: RADIUS_CARD }, SECONDARY_HALF());
        p.hline(rect.left()..=rect.right(), rect.top(), Stroke::new(1.0, BORDER_HALF()));

        if let Some(id) = self.active_playlist {
            if let Some(pl) = self.playlists.get(id) {
                let cy = rect.center().y;
                let mut x = rect.left() + 14.0;
                x += draw_badge(p, pos2(x, cy - 15.0), &pl.items.len().to_string(), "episódios", Icon::Play) + 10.0;
                let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
                if bytes > 0 {
                    text(p, pos2(x, cy - 8.0), &format_size(bytes), font(12.0, 500), MUTED());
                }
                return;
            }
        }

        if let Some(container) = &self.container {
            let cy = rect.center().y;
            let count = container.chapters.len().to_string();
            draw_badge(p, pos2(rect.left() + 14.0, cy - 15.0), &count, "capítulos", Icon::File);
            return;
        }

        let (folders, files, bytes) = self.counts();
        let stacked = rect.height() > 44.0;
        let cy = rect.top() + 22.0;
        let mut x = rect.left() + 14.0;

        x += draw_badge(p, pos2(x, cy - 15.0), &folders.to_string(), "pastas", Icon::Folder) + 8.0;
        x += draw_badge(p, pos2(x, cy - 15.0), &files.to_string(), "arquivos", Icon::File) + 12.0;
        if bytes > 0 {
            let bw = text_width_p(p, &format_size(bytes), font(12.0, 500));
            text(p, pos2(x, cy - 8.0), &format_size(bytes), font(12.0, 500), MUTED());
            x += bw + 12.0;
        }

        if stacked {
            x = rect.left() + 14.0;
        }
        let cy = rect.bottom() - 22.0;

        // Selo de incompleto: o catálogo de mangá diz quantos volumes a série tem; a pasta aberta mostra
        // menos capítulos que isso.
        if let Some((have, want)) = self.manga_volume_gap() {
            x += draw_badge(p, pos2(x, cy - 15.0), &format!("{have}/{want}"), "volumes", Icon::Info) + 12.0;
        }

        // Pasta inteira para a playlist ou streaming direto em sequência.
        let folder_items = self.folder_items();
        let folder_btn = Rect::from_min_size(pos2(x, cy - 16.0), vec2(150.0, 32.0));
        if secondary_button(
            ui,
            p,
            folder_btn,
            ui.scope_id().with("pl-add-folder"),
            "Adicionar pasta",
            !folder_items.is_empty(),
            "Adicionar todos os vídeos desta pasta à playlist",
        )
        .clicked()
        {
            self.pl_picker_anchor = Some(folder_btn);
            self.add_to_playlist(folder_items.clone());
        }
        if self.selected.is_empty() && !folder_items.is_empty() {
            let stream_btn = Rect::from_min_size(pos2(folder_btn.right() + 8.0, cy - 16.0), vec2(138.0, 32.0));
            if secondary_button(
                ui,
                p,
                stream_btn,
                ui.scope_id().with("folder-stream"),
                "Streamar pasta",
                true,
                "Reproduzir todos os episódios desta pasta em sequência",
            )
            .clicked()
            {
                self.queue = folder_items;
                self.queue_pos = 0;
                self.play_queue_current(ui.ctx());
            }
        }

        // Ações de seleção à direita (download em lote ainda não existe no núcleo: botão desabilitado).
        let sel_count = self.selected.len();
        let mut rx = rect.right() - 14.0;
        let dl_w = 160.0;
        rx -= dl_w;
        let dl_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(dl_w, 36.0));
        let dl_tip = if sel_count > 0 {
            "Baixar os marcados: entram na fila de downloads"
        } else {
            "Marque itens no checkbox para baixar em lote"
        };
        if primary_button(ui, p, dl_rect, ui.scope_id().with("bulk-dl"), "Baixar selecionados", sel_count > 0, dl_tip)
            .clicked()
        {
            let items = self.selected_items();
            for item in items {
                self.start_download(ui.ctx(), item.path, item.name, item.size);
            }
        }

        if sel_count > 0 {
            let items = self.selected_items();

            rx -= 8.0;
            let add_w = 168.0;
            rx -= add_w;
            let add_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(add_w, 32.0));
            if secondary_button(
                ui,
                p,
                add_rect,
                ui.scope_id().with("pl-add-selected"),
                "Adicionar à playlist",
                true,
                "Adicionar os marcados à playlist",
            )
            .clicked()
            {
                self.pl_picker_anchor = Some(add_rect);
                self.add_to_playlist(items);
            }

            rx -= 8.0;
            let clr_w = 72.0;
            rx -= clr_w;
            let clr_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(clr_w, 32.0));
            if secondary_button(ui, p, clr_rect, ui.scope_id().with("bulk-clear"), "Limpar", true, "Limpar seleção").clicked() {
                self.selected.clear();
            }
            let sel_label = if sel_count == 1 { "1 selecionado".to_owned() } else { format!("{sel_count} selecionados") };
            let sw = text_width_p(p, &sel_label, font(12.0, 500));
            let label_right = if stacked { rect.right() - 14.0 } else { rx - 12.0 };
            text(p, pos2(label_right - sw, rect.top() + 14.0), &sel_label, font(12.0, 500), FOREGROUND());
        }
    }

    fn selected_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else { return Vec::new() };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && self.selected.contains(&f.name))
            .map(|f| playlist::Item { path: join_path(&self.path, &f.name), name: f.name.clone(), size: f.size })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    fn folder_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else { return Vec::new() };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && is_media(&f.name))
            .map(|f| playlist::Item { path: join_path(&self.path, &f.name), name: f.name.clone(), size: f.size })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    fn set_player_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.player_fullscreen = on;
        self.player_controls_at = ctx.input(|i| i.time);
        self.track_menu = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// Fecha o player: sai do fullscreen e para o mpv (`stop` descarrega o arquivo, então o
    /// vídeo não continua carregando em fundo com o card escondido).
    fn close_player(&mut self, ctx: &egui::Context, player: &player::SharedPlayer) {
        if self.player_fullscreen {
            self.set_player_fullscreen(ctx, false);
        }
        if let Ok(pl) = player.lock() {
            pl.stop();
        }
        self.player_hidden = true;
        self.track_menu = None;
    }

    /// Player embutido no desenho do player da Crunchyroll: o vídeo ocupa o card e a barra de
    /// controles fica **por cima** dele, com gradiente preto embaixo, transporte em ícones e a
    /// linha do tempo na cor do app (medidas tiradas do player de referência a 1889x816).
    fn player_overlay(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(player) = self.player.clone() else { return };
        if self.player_hidden || self.show_connect_modal() {
            return;
        }
        let now = ui.input(|i| i.time);
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) || ui.input(|i| i.pointer.any_down()) {
            self.player_controls_at = now;
        }
        if !self.player_fullscreen {
            self.player_controls_at = now;
        }
        let fullscreen = self.player_fullscreen;
        // Em tela cheia, três segundos com o mouse parado escondem controles e cursor.
        let controls_visible =
            !fullscreen || now - self.player_controls_at < 3.0 || self.track_menu.is_some();
        if fullscreen && !controls_visible {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }

        if !ui.ctx().egui_wants_keyboard_input() {
            let (space, left, right, esc, f, m) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::F),
                    i.key_pressed(egui::Key::M),
                )
            });
            if let Ok(pl) = player.lock() {
                if space {
                    pl.toggle_pause();
                }
                if left {
                    pl.skip(-10.0);
                }
                if right {
                    pl.skip(10.0);
                }
                if m {
                    pl.toggle_mute();
                }
            }
            if f {
                self.set_player_fullscreen(ui.ctx(), !fullscreen);
            }
            if esc && fullscreen {
                self.set_player_fullscreen(ui.ctx(), false);
            }
            // Volume pelas setas: toque = 5%; segurando mais de 1 s, 10% a cada 0,25 s.
            let (up_pressed, down_pressed, up_held, down_held) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_down(egui::Key::ArrowUp),
                    i.key_down(egui::Key::ArrowDown),
                )
            });
            let dir = if up_pressed { 1.0 } else if down_pressed { -1.0 } else { 0.0 };
            let held = if self.player_vol_keys.dir > 0.0 { up_held } else { down_held };
            let current = player.lock().map(|p| p.volume()).unwrap_or(70.0);
            if let Some(v) = self.player_vol_keys.step(dir, held, now, current) {
                self.apply_player_volume(&player, v, now);
            }
            if self.player_vol_keys.pressed_at > 0.0 {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            }
        }

        // O card mantém o tamanho de sempre; por dentro o vídeo é 16:9 e a barra cobre a base dele.
        let card = if fullscreen {
            full
        } else {
            Rect::from_center_size(
                full.center(),
                vec2((full.width() - 80.0).min(1100.0), (full.height() - 80.0).min(760.0)),
            )
        };
        if fullscreen {
            p.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        } else {
            p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
            p.rect_filled(card, CornerRadius::same(RADIUS_CARD), Color32::BLACK);
        }
        let (vw, vh) = if card.width() / card.height() > 16.0 / 9.0 {
            (card.height() * 16.0 / 9.0, card.height())
        } else {
            (card.width(), card.width() * 9.0 / 16.0)
        };
        let video = Rect::from_center_size(card.center(), vec2(vw.max(1.0), vh.max(1.0)));
        let bars = player_bar_geom(video);

        // Clique fora do card (fora do fullscreen) fecha o player. O fundo entra antes do vídeo
        // e dos botões, então clique neles não conta como clique no fundo.
        if !fullscreen {
            let backdrop = ui.interact(full, ui.scope_id().with("player-backdrop"), Sense::click());
            let outside = ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !card.contains(pos));
            if backdrop.clicked() && outside {
                self.close_player(ui.ctx(), &player);
                return;
            }
        }

        let video_resp = ui.interact(video, ui.scope_id().with("player-video"), Sense::click());
        let on_bar = ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| bars.bar.contains(pos));
        if !on_bar && video_resp.double_clicked() {
            self.set_player_fullscreen(ui.ctx(), !fullscreen);
        } else if !on_bar && video_resp.clicked() {
            if let Ok(pl) = player.lock() {
                pl.toggle_pause();
            }
            self.player_controls_at = now;
        }

        let cb_player = player.clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            if let Ok(mut pl) = cb_player.lock() {
                pl.render(painter.gl(), info);
            }
        });
        ui.painter().add(egui::PaintCallback { rect: video, callback: Arc::new(callback) });


        let (pos, dur, paused, err, volume, muted, cache) = match player.lock() {
            Ok(pl) => (
                pl.time_pos(),
                pl.duration(),
                pl.paused(),
                pl.error.clone(),
                pl.volume(),
                pl.muted(),
                pl.cache_ahead(),
            ),
            Err(_) => (0.0, 0.0, false, Some("player travado".to_owned()), 100.0, false, 0.0),
        };

        // Legendas: o mpv desenha na base do vídeo, que a barra cobre. Sobem enquanto a barra está
        // visível e voltam ao padrão quando ela some.
        let wanted_pos = if controls_visible { sub_pos_for(video.height()) } else { 100.0 };
        if (wanted_pos - self.player_sub_pos).abs() > 0.01 {
            self.player_sub_pos = wanted_pos;
            if let Ok(pl) = player.lock() {
                pl.set_sub_pos(wanted_pos);
            }
        }


        // Capítulos (abertura/encerramento) só existem depois que o arquivo carregou: lê uma vez
        // por (título, duração) para não consultar a propriedade a cada frame.
        if dur > 0.0
            && (self.player_chapters_for.0 != self.player_title
                || (self.player_chapters_for.1 - dur).abs() > 1.0)
        {
            if let Ok(pl) = player.lock() {
                self.player_chapters = pl.chapters();
            }
            self.player_chapters_for = (self.player_title.clone(), dur);
        }

        if controls_visible {
            let top = Rect::from_min_size(
                video.min,
                vec2(video.width(), 92.0_f32.min(video.height() * 0.45)),
            );
            vgradient(p, top, Color32::from_black_alpha(170), Color32::TRANSPARENT);
            let title = truncate(&self.player_title, 80);
            text(p, pos2(video.left() + 20.0, video.top() + 16.0), &title, font(16.0, 600), WHITE());
            // Botão do MyAnimeList ao lado do título: sem par no MAL, não aparece. A posição é presa
            // dentro do vídeo, senão um título longo em janela estreita joga a etiqueta para fora.
            let mal_id = self.player_mal_id();
            let mal_x = (32.0 + text_width_p(p, &title, font(16.0, 600))).clamp(0.0, (video.width() - 60.0).max(0.0));
            let mal_rect =
                Rect::from_min_size(pos2(video.left() + mal_x, video.top() + 12.0), vec2(44.0, 24.0));
            let mal_clicked = mal_id.is_some()
                && reader_pill(ui, p, mal_rect, ui.scope_id().with("player-mal"), "MAL", false, "Abrir no MyAnimeList")
                    .clicked();
            if mal_clicked && let Some(id) = mal_id {
                if let Err(e) = auth::open_url(&mal_url(false, id)) {
                    self.player_error = Some(format!("abrir no MyAnimeList: {e}"));
                }
            }
            if let Some(e) = &err {
                let msg = truncate(e, 90);
                let tw = text_width_p(p, &msg, font(12.0, 500));
                let pill =
                    Rect::from_center_size(pos2(video.center().x, video.top() + 56.0), vec2(tw + 24.0, 26.0));
                p.rect_filled(pill, CornerRadius::same(13), Color32::from_black_alpha(200));
                text(
                    p,
                    pos2(pill.center().x - tw / 2.0, pill.center().y - 8.0),
                    &msg,
                    font(12.0, 500),
                    DESTRUCTIVE(),
                );
            }

            vgradient(p, bars.bar, Color32::TRANSPARENT, Color32::BLACK);

            text(p, pos2(bars.time_l.left(), bars.time_l.top()), &mmss(pos), font(14.0, 700), WHITE());
            let total = mmss(dur);
            let tw = text_width_p(p, &total, font(14.0, 700));
            text(p, pos2(bars.time_r.right() - tw, bars.time_r.top()), &total, font(14.0, 700), WHITE());
            self.player_timeline(ui, p, &player, bars.track, pos, dur, pos + cache);

            let live = player.lock().is_ok();
            let box_at = |x: f32| Rect::from_min_size(pos2(x, bars.row.top()), vec2(44.0, 44.0));

            let play_r = box_at(bars.row.left());
            if player_button(
                ui,
                p,
                play_r,
                ui.scope_id().with("player-play"),
                if paused { Icon::Play } else { Icon::Pause },
                20.0,
                if paused { "Reproduzir (espaço)" } else { "Pausar (espaço)" },
                live,
            )
            .clicked()
            {
                if let Ok(pl) = player.lock() {
                    pl.toggle_pause();
                }
            }
            let next_r = box_at(bars.row.left() + 44.0);
            let has_next = self.queue_pos + 1 < self.queue.len();
            if player_button(
                ui,
                p,
                next_r,
                ui.scope_id().with("player-next"),
                Icon::Next,
                22.0,
                "Próximo episódio",
                has_next,
            )
            .clicked()
            {
                self.queue_step(ui.ctx(), 1);
            }
            let vol_r = box_at(bars.row.left() + 88.0);
            let vol_panel = volume_panel_rect(vol_r);
            // Aberto enquanto o mouse estiver no ícone **ou no próprio controle**: antes ele fechava
            // no meio do caminho, porque o ícone deixa de estar em hover quando o mouse sobe.
            let pointer_over = ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|q| vol_r.contains(q) || vol_panel.contains(q));
            let vol_resp = ui
                .interact(vol_r, ui.scope_id().with("player-volume"), Sense::click())
                .on_hover_text("Mudo (M) · volume com ↑ ↓");
            if vol_resp.clicked() {
                if let Ok(pl) = player.lock() {
                    pl.toggle_mute();
                }
            }
            let vol_color = if vol_resp.hovered() { WHITE() } else { Color32::from_white_alpha(235) };
            player_icon(p, vol_r, if muted { Icon::VolumeX } else { Icon::Volume }, vol_color, 22.0);
            let volume_open = pointer_over || self.player_volume_drag || now - self.player_volume_at < 0.4;
            if volume_open {
                self.player_volume_ui(ui, p, vol_panel, &player, volume, muted);
            }
            if now - self.player_volume_hint_at < 1.6 {
                volume_popup(p, vol_r, vol_panel, video, volume, volume_open);
            }
            for (slot, icon, label, delta) in [
                (3usize, Icon::Back10, "Voltar 10s", -10.0),
                (4, Icon::Fwd10, "Avançar 10s", 10.0),
            ] {
                let r = box_at(bars.row.left() + 44.0 * slot as f32);
                if player_button(ui, p, r, ui.scope_id().with(("player-skip", label)), icon, 22.0, label, live)
                    .clicked()
                {
                    if let Ok(pl) = player.lock() {
                        pl.skip(delta);
                    }
                }
                player_num(p, r, "10");
            }

            let fs_r = box_at(bars.row.right() - 44.0);
            if player_button(
                ui,
                p,
                fs_r,
                ui.scope_id().with("player-fs"),
                if fullscreen { Icon::Minimize } else { Icon::Maximize },
                20.0,
                if fullscreen { "Sair da tela cheia (F)" } else { "Tela cheia (F)" },
                true,
            )
            .clicked()
            {
                self.set_player_fullscreen(ui.ctx(), !fullscreen);
            }
            let gear_r = box_at(bars.row.right() - 88.0);
            if player_button(
                ui,
                p,
                gear_r,
                ui.scope_id().with("player-gear"),
                Icon::Settings,
                20.0,
                "Configurações do player",
                true,
            )
            .clicked()
            {
                self.track_menu = match self.track_menu.as_deref() {
                    Some("player") => None,
                    _ => Some("player".to_owned()),
                };
            }
            if self.track_menu.is_some() {
                p.circle_filled(gear_r.center(), 20.0, Color32::from_white_alpha(26));
            }
            let close_r = box_at(bars.row.right() - 132.0);
            if player_button(
                ui,
                p,
                close_r,
                ui.scope_id().with("player-close"),
                Icon::X,
                20.0,
                "Fechar player",
                true,
            )
            .clicked()
            {
                self.close_player(ui.ctx(), &player);
                return;
            }

            // Pular abertura/encerramento: o capítulo do arquivo diz onde começa e termina.
            if let Some((kind, target)) = skip_chapter_at(&self.player_chapters, dur, pos) {
                let label = match kind {
                    SkipKind::Opening => "Pular abertura",
                    SkipKind::Ending => "Pular encerramento",
                };
                let tw = text_width_p(p, label, font(13.0, 700));
                let pill = Rect::from_min_size(
                    pos2(
                        (bars.row.right() - tw - 26.0).max(bars.row.left()),
                        bars.bar.top() - 40.0,
                    ),
                    vec2(tw + 26.0, 28.0),
                );
                let resp = ui
                    .interact(pill, ui.scope_id().with("player-skip-chapter"), Sense::click())
                    .on_hover_text("Pular o capítulo");
                p.rect_filled(
                    pill,
                    CornerRadius::same(6),
                    if resp.hovered() {
                        SURFACE_ELEVATED()
                    } else {
                        player_panel()
                    },
                );
                p.rect_stroke(
                    pill,
                    CornerRadius::same(6),
                    Stroke::new(1.0, player_panel_border()),
                    StrokeKind::Inside,
                );
                text(
                    p,
                    pos2(pill.left() + 13.0, pill.center().y - 8.0),
                    label,
                    font(13.0, 700),
                    if resp.hovered() { player_accent() } else { WHITE() },
                );
                if resp.clicked() {
                    if let Ok(pl) = player.lock() {
                        pl.seek_exact(target);
                    }
                    self.player_controls_at = now;
                }
            }

            if let Some(kind) = self.track_menu.clone() {
                self.player_menu_ui(ui, p, &player, &kind, gear_r, video);
            }
        } else if fullscreen && ui.input(|i| i.pointer.any_click()) {
            self.player_controls_at = now;
        }

        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }

    /// Linha do tempo: trilho de 4 px (laranja = tocado, cinza claro = em cache, cinza = resto),
    /// bolinha só com o mouse em cima, e clique/arraste busca.
    fn player_timeline(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        player: &player::SharedPlayer,
        track: Rect,
        pos: f64,
        dur: f64,
        buffered: f64,
    ) {
        let hit = Rect::from_min_max(
            pos2(track.left(), track.center().y - 22.0),
            pos2(track.right(), track.center().y + 22.0),
        );
        let resp = ui.interact(hit, ui.scope_id().with("player-timeline"), Sense::click_and_drag());
        let hovered = resp.hovered() || resp.dragged();
        let total = dur.max(0.001);
        let frac = (pos / total).clamp(0.0, 1.0) as f32;
        // Arquivo local (ou remoto já todo em cache) não tem trecho "carregando" para mostrar.
        let cache = if buffered >= total - 0.5 {
            0.0
        } else {
            (buffered / total).clamp(0.0, 1.0) as f32
        };
        let h = if hovered { 6.0 } else { 4.0 };
        let radius = CornerRadius::same((h / 2.0) as u8);
        let rail = Rect::from_center_size(track.center(), vec2(track.width(), h));
        p.rect_filled(rail, radius, player_track());
        if cache > frac {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(track.left() + track.width() * frac, rail.top()),
                    pos2(track.left() + track.width() * cache, rail.bottom()),
                ),
                radius,
                player_buffer(),
            );
        }
        let played = track.left() + track.width() * frac;
        p.rect_filled(Rect::from_min_max(rail.min, pos2(played, rail.bottom())), radius, player_accent());

        let cursor = ui.input(|i| i.pointer.interact_pos()).map(|q| q.x);
        let hovered = hovered && cursor.is_some();
        if hovered {
            if let Some(x) = cursor {
                p.circle_filled(pos2(played, rail.center().y), 7.0, player_accent());
                p.circle_stroke(pos2(played, rail.center().y), 7.0, Stroke::new(2.0, Color32::BLACK));
                let time = (x - track.left()) / track.width();
                let label = mmss(time.clamp(0.0, 1.0) as f64 * total);
                let tw = text_width_p(p, &label, font(12.0, 600));
                let cx = x.clamp(track.left() + tw / 2.0 + 8.0, track.right() - tw / 2.0 - 8.0);
                let bubble =
                    Rect::from_center_size(pos2(cx, rail.top() - 16.0), vec2(tw + 16.0, 22.0));
                p.rect_filled(bubble, CornerRadius::same(11), Color32::from_black_alpha(210));
                text(
                    p,
                    pos2(bubble.center().x - tw / 2.0, bubble.center().y - 8.0),
                    &label,
                    font(12.0, 600),
                    WHITE(),
                );
            }
        }
        if resp.clicked() || resp.dragged() || resp.drag_stopped() {
            if let Some(x) = cursor {
                let time = ((x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * total;
                if let Ok(pl) = player.lock() {
                    // Arrastando: busca por keyframe, que responde na hora; ao soltar ou clicar, a
                    // posição exata.
                    if resp.dragged() {
                        pl.seek(time);
                    } else {
                        pl.seek_exact(time);
                    }
                }
            }
        }
    }

    /// Volume salvo do tipo atual: vídeo e áudio têm valores próprios, ambos começam em 70%.
    fn saved_player_volume(&self) -> u32 {
        if self.player_audio {
            self.settings.volume_audio
        } else {
            self.settings.volume_video
        }
    }

    /// Aplica o volume (slider ou teclas), guarda no tipo certo e marca o balão com a %.
    fn apply_player_volume(&mut self, player: &player::SharedPlayer, value: f64, now: f64) {
        let value = value.clamp(0.0, 100.0).round();
        if let Ok(pl) = player.lock() {
            pl.set_volume(value);
            if pl.muted() && value > 0.0 {
                pl.toggle_mute();
            }
        }
        let slot =
            if self.player_audio { &mut self.settings.volume_audio } else { &mut self.settings.volume_video };
        if *slot != value as u32 {
            *slot = value as u32;
            let _ = settings::save(&self.settings);
        }
        self.player_volume_hint_at = now;
        self.player_controls_at = now;
    }

    /// Volume no hover do ícone: controle vertical de 100 px sobre o botão, como no player de
    /// referência (o slider horizontal do app sumiu da barra).
    fn player_volume_ui(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        panel: Rect,
        player: &player::SharedPlayer,
        volume: f64,
        muted: bool,
    ) {
        p.rect_filled(panel, CornerRadius::same(8), Color32::from_black_alpha(215));
        let resp = ui.interact(panel, ui.scope_id().with("player-volume-slider"), Sense::click_and_drag());
        let now = ui.input(|i| i.time);
        if resp.hovered() || resp.dragged() {
            self.player_volume_at = now;
        }
        if resp.drag_started() {
            self.player_volume_drag = true;
        }
        if resp.drag_stopped() {
            self.player_volume_drag = false;
        }
        let track = Rect::from_center_size(panel.center(), vec2(4.0, panel.height() - 24.0));
        if resp.dragged() || resp.clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let v = ((track.bottom() - pos.y) / track.height()).clamp(0.0, 1.0) * 100.0;
                self.apply_player_volume(player, v as f64, now);
            }
        }
        p.rect_filled(track, CornerRadius::same(2), player_track());
        let frac = if muted { 0.0 } else { (volume / 100.0).clamp(0.0, 1.0) as f32 };
        let top = track.bottom() - track.height() * frac;
        if frac > 0.0 {
            p.rect_filled(
                Rect::from_min_max(pos2(track.left(), top), track.max),
                CornerRadius::same(2),
                player_accent(),
            );
        }
        p.circle_filled(pos2(track.center().x, top), 6.0, WHITE());
    }

    /// Menu da engrenagem no desenho do player de referência: cartão de 320 px colado acima da
    /// barra, linhas de 50 px, valor em cinza à direita e a lista de opções no lugar das linhas.
    fn player_menu_ui(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        player: &player::SharedPlayer,
        kind: &str,
        anchor: Rect,
        bounds: Rect,
    ) {
        const W: f32 = 320.0;
        const ROW: f32 = 50.0;

        #[derive(Clone)]
        enum Act {
            Back,
            Open(&'static str),
            Pick(f64),
            Prev,
        }
        struct Row {
            label: String,
            value: String,
            selected: bool,
            disabled: bool,
            act: Act,
        }

        let (tracks, speed) = match player.lock() {
            Ok(pl) => (pl.tracks(), pl.speed()),
            Err(_) => (Vec::new(), 1.0),
        };
        let current = |k: &str| {
            tracks
                .iter()
                .find(|t| t.kind == k && t.selected)
                .map(|t| t.label())
                .unwrap_or_else(|| "Nenhum".to_owned())
        };

        let sub_title = match kind {
            "audio" => Some("Áudio"),
            "sub" => Some("Legendas/CC"),
            "speed" => Some("Velocidade"),
            _ => None,
        };
        let mut rows: Vec<Row> = Vec::new();
        if let Some(title) = sub_title {
            rows.push(Row {
                label: title.to_owned(),
                value: String::new(),
                selected: false,
                disabled: false,
                act: Act::Back,
            });
            match kind {
                "speed" => {
                    for s in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                        rows.push(Row {
                            label: format!("{s}x"),
                            value: String::new(),
                            selected: (speed - s).abs() < 0.01,
                            disabled: false,
                            act: Act::Pick(s),
                        });
                    }
                }
                _ => {
                    if kind == "sub" {
                        rows.push(Row {
                            label: "Desativadas".to_owned(),
                            value: String::new(),
                            selected: !tracks.iter().any(|t| t.kind == "sub" && t.selected),
                            disabled: false,
                            act: Act::Pick(-1.0),
                        });
                    }
                    for t in tracks.iter().filter(|t| t.kind == kind) {
                        rows.push(Row {
                            label: t.label(),
                            value: String::new(),
                            selected: t.selected,
                            disabled: false,
                            act: Act::Pick(t.id as f64),
                        });
                    }
                    if rows.len() == 1 {
                        rows.push(Row {
                            label: "Nenhuma faixa disponível".to_owned(),
                            value: String::new(),
                            selected: false,
                            disabled: true,
                            act: Act::Pick(-2.0),
                        });
                    }
                }
            }
        } else {
            for (label, value, target) in [
                ("Áudio".to_owned(), current("audio"), "audio"),
                ("Legendas/CC".to_owned(), current("sub"), "sub"),
                ("Velocidade de reprodução".to_owned(), format!("{speed}x"), "speed"),
            ] {
                rows.push(Row { label, value, selected: false, disabled: false, act: Act::Open(target) });
            }
            // O player de referência não tem botão de episódio anterior; aqui a ação mora no menu
            // para não perder o recurso da fila.
            if self.queue_pos > 0 {
                rows.push(Row {
                    label: "Episódio anterior".to_owned(),
                    value: String::new(),
                    selected: false,
                    disabled: false,
                    act: Act::Prev,
                });
            }
        }

        let h = rows.len() as f32 * ROW;
        let x = (anchor.right() - W).clamp(bounds.left() + 8.0, (bounds.right() - W - 8.0).max(bounds.left() + 8.0));
        let y = (anchor.top() - h).clamp(bounds.top() + 8.0, (bounds.bottom() - h - 8.0).max(bounds.top() + 8.0));
        let panel = Rect::from_min_size(pos2(x, y), vec2(W, h));
        p.rect_filled(panel, CornerRadius::same(8), player_panel());
        p.rect_stroke(
            panel,
            CornerRadius::same(8),
            Stroke::new(1.0, player_panel_border()),
            StrokeKind::Inside,
        );

        let mut action: Option<Act> = None;
        for (i, row) in rows.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(panel.left(), panel.top() + i as f32 * ROW), vec2(W, ROW));
            let resp = ui.interact(rect, ui.scope_id().with(("pm", kind, i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::ZERO, Color32::from_white_alpha(14));
            }
            let cy = rect.center().y;
            let tx = if matches!(row.act, Act::Back) {
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(rect.left() + 20.0, cy), vec2(16.0, 16.0)),
                    Icon::ArrowLeft,
                    MUTED(),
                    2.0,
                );
                rect.left() + 44.0
            } else {
                rect.left() + 20.0
            };
            let label_color = if row.disabled { MUTED() } else { WHITE() };
            text(p, pos2(tx, cy - 9.0), &truncate(&row.label, 34), font(14.0, 500), label_color);
            if !row.value.is_empty() {
                let v = truncate(&row.value, 24);
                let vw = text_width_p(p, &v, font(14.0, 400));
                text(
                    p,
                    pos2(rect.right() - 20.0 - 20.0 - vw, cy - 9.0),
                    &v,
                    font(14.0, 400),
                    Color32::from_rgb(0xbb, 0xbb, 0xbb),
                );
            }
            if matches!(row.act, Act::Open(_)) {
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(rect.right() - 26.0, cy), vec2(16.0, 16.0)),
                    Icon::ChevronRight,
                    Color32::from_rgb(0xbb, 0xbb, 0xbb),
                    2.0,
                );
            }
            if row.selected {
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(rect.right() - 22.0, cy), vec2(16.0, 16.0)),
                    Icon::Check,
                    player_accent(),
                    2.0,
                );
            }
            if resp.clicked() && !row.disabled {
                action = Some(row.act.clone());
            }
        }

        match action {
            Some(Act::Back) => self.track_menu = Some("player".to_owned()),
            Some(Act::Open(target)) => self.track_menu = Some(target.to_owned()),
            Some(Act::Prev) => {
                self.track_menu = None;
                self.queue_step(ui.ctx(), -1);
            }
            Some(Act::Pick(value)) => {
                if let Ok(pl) = player.lock() {
                    if kind == "speed" {
                        pl.set_speed(value);
                    } else if value < 0.0 {
                        pl.disable_track(kind);
                    } else {
                        pl.set_track(kind, value as i64);
                    }
                }
                self.track_menu = Some("player".to_owned());
            }
            None => {}
        }

        if ui.input(|i| i.pointer.any_click())
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !panel.contains(pos) && !anchor.contains(pos))
        {
            self.track_menu = None;
        }
    }

    fn transfer_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        let header_h = 60.0;
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        p.hline(header.left()..=header.right(), header.bottom(), Stroke::new(1.0, BORDER_HALF()));

        let cy = header.center().y;
        icons::draw(
            p,
            Rect::from_min_size(pos2(header.left() + 16.0, cy - 9.0), vec2(18.0, 18.0)),
            Icon::Download,
            PRIMARY(),
            2.0,
        );
        let title_size = if header.width() < 300.0 { 16.0 } else { 18.0 };
        text(p, pos2(header.left() + 42.0, cy - 10.0), "Transferências", font(title_size, 600), FOREGROUND());

        // Fila: pausar/retomar todos os ativos e cancelar todos.
        let jobs_now = self.jobs.lock().map(|j| j.clone()).unwrap_or_default();
        let has_active = jobs_now.iter().any(|j| j.started && j.is_active());
        let any_paused = jobs_now.iter().any(|j| j.started && j.pause.load(std::sync::atomic::Ordering::Relaxed));
        let cancel_r = Rect::from_min_size(pos2(header.right() - 44.0, cy - 16.0), vec2(32.0, 32.0));
        let pause_r = Rect::from_min_size(pos2(cancel_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let clean_r = Rect::from_min_size(pos2(pause_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let has_done = jobs_now.iter().any(|j| !j.is_active());
        if icon_button(
            ui,
            p,
            clean_r,
            ui.scope_id().with("queue-clean"),
            Icon::Check,
            FOREGROUND(),
            has_done,
            "Limpar concluídos",
        )
        .clicked()
        {
            if let Ok(mut jobs) = self.jobs.lock() {
                clear_done_jobs(&mut jobs);
            }
            self.save_queue();
        }
        if icon_button(
            ui,
            p,
            pause_r,
            ui.scope_id().with("queue-pause"),
            if any_paused { Icon::Play } else { Icon::Pause },
            FOREGROUND(),
            has_active,
            if any_paused { "Retomar fila" } else { "Pausar fila" },
        )
        .clicked()
        {
            let pause = !any_paused;
            if let Ok(mut jobs) = self.jobs.lock() {
                for job in jobs.iter_mut() {
                    if job.started && !job.cancelled && job.error.is_none() {
                        job.pause.store(pause, std::sync::atomic::Ordering::Relaxed);
                        job.reset_speed();
                    }
                }
            }
        }
        if icon_button(
            ui,
            p,
            cancel_r,
            ui.scope_id().with("queue-cancel"),
            Icon::X,
            FOREGROUND(),
            !jobs_now.is_empty(),
            "Cancelar todas as transferências",
        )
        .clicked()
        {
            if let Ok(mut jobs) = self.jobs.lock() {
                for job in jobs.iter_mut() {
                    if job.started {
                        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        job.cancelled = true;
                    }
                }
            }
            self.save_queue();
        }

        let list_rect = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max).shrink(12.0);
        let jobs = self.jobs.lock().map(|j| j.clone()).unwrap_or_default();

        if jobs.is_empty() {
            icons::draw(
                p,
                Rect::from_center_size(pos2(list_rect.center().x, list_rect.center().y - 22.0), vec2(28.0, 28.0)),
                Icon::Download,
                MUTED(),
                2.0,
            );
            centered(p, list_rect.center().x, list_rect.center().y + 4.0, "Nenhuma transferência");
            let hint = match &self.folder_plan {
                Some(name) => format!(
                    "Mapeando «{name}»… {} itens",
                    self.plan_seen.load(std::sync::atomic::Ordering::Relaxed)
                ),
                None => "Um clique para reproduzir. Dois para baixar.".to_owned(),
            };
            let mut job = egui::text::LayoutJob::simple(hint, font(12.0, 400), MUTED(), list_rect.width());
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 2;
            let hint = p.layout_job(job);
            let y = (list_rect.center().y + 28.0).min(list_rect.bottom() - hint.size().y);
            p.galley(pos2(list_rect.center().x, y), hint, MUTED());
            self.transfer_scroll = 0.0;
            return;
        }

        let card_h = 68.0;
        let gap = 10.0;
        let total_h = jobs.len() as f32 * (card_h + gap) - gap;
        if ui.rect_contains_pointer(list_rect) {
            self.transfer_scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        self.transfer_scroll = self.transfer_scroll.clamp(0.0, (total_h - list_rect.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list_rect));
        let tp = &clipped;
        let mut resume: Option<u64> = None;
        let mut cancelled_now: Vec<u64> = Vec::new();
        for (i, job) in jobs.iter().enumerate() {
            let y = list_rect.top() + i as f32 * (card_h + gap) - self.transfer_scroll;
            let card = Rect::from_min_size(pos2(list_rect.left(), y), vec2(list_rect.width(), card_h));
            if !list_rect.intersects(card) {
                continue;
            }
            tp.rect_filled(card, CornerRadius::same(RADIUS_TABLE), SECONDARY_HALF());
            tp.rect_stroke(card, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);

            let pct = if job.total > 0 {
                (job.done.min(job.total) as f32 / job.total as f32 * 100.0).round() as u32
            } else {
                0
            };
            let paused = job.pause.load(std::sync::atomic::Ordering::Relaxed);
            let (status_label, status_color, bar_color) = if job.cancelled {
                ("Cancelado".to_owned(), MUTED(), MUTED())
            } else if let Some(e) = &job.error {
                (format!("Erro: {}", truncate(e, 24)), DESTRUCTIVE(), DESTRUCTIVE())
            } else if job.finished {
                ("Concluído".to_owned(), SUCCESS(), SUCCESS())
            } else if paused || !job.started {
                ("Pausado".to_owned(), WARNING(), WARNING())
            } else if job.waiting {
                ("Na fila".to_owned(), MUTED(), MUTED())
            } else {
                (format!("{pct}%"), MUTED(), PRIMARY())
            };

            let status_label = truncate_w(tp, &status_label, font(12.0, 500), card.width() - 154.0);
            let sw = text_width_p(tp, &status_label, font(12.0, 500));
            text(tp, pos2(card.right() - 84.0 - sw, card.top() + 11.0), &status_label, font(12.0, 500), status_color);

            // Nome ocupa só o que sobra à esquerda do status e dos dois botões.
            let name_w = (card.width() - 104.0 - sw).max(40.0);
            let name = truncate_w(tp, &job.name, font(13.0, 500), name_w);
            text(tp, pos2(card.left() + 12.0, card.top() + 10.0), &name, font(13.0, 500), FOREGROUND());

            let active = job.is_active();
            let play_btn = Rect::from_min_size(pos2(card.right() - 76.0, card.top() + 6.0), vec2(32.0, 32.0));
            if icon_button(
                ui,
                tp,
                play_btn,
                ui.scope_id().with(("job-pause", job.id)),
                if paused || !job.started { Icon::Play } else { Icon::Pause },
                FOREGROUND(),
                active,
                if paused || !job.started { "Retomar" } else { "Pausar" },
            )
            .clicked()
            {
                if job.started {
                    job.pause.store(!paused, std::sync::atomic::Ordering::Relaxed);
                    if let Ok(mut jobs) = self.jobs.lock() {
                        if let Some(j) = find_job_mut(&mut jobs, job.id) {
                            j.reset_speed();
                        }
                    }
                } else {
                    resume = Some(job.id);
                }
            }

            let dis_btn = Rect::from_min_size(pos2(card.right() - 40.0, card.top() + 6.0), vec2(32.0, 32.0));
            if icon_button(
                ui,
                tp,
                dis_btn,
                ui.scope_id().with(("job-cancel", job.id)),
                Icon::X,
                MUTED(),
                active,
                "Cancelar download",
            )
            .clicked()
            {
                if job.started {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                } else {
                    cancelled_now.push(job.id);
                }
            }

            let downloading = !paused && job.started && !job.waiting && !job.finished && !job.cancelled && job.error.is_none();
            let detail_line = if job.total > 0 {
                let base = format!("{} / {}", format_size(job.done as i64), format_size(job.total as i64));
                if downloading && job.speed_bps > 0.0 {
                    format!("{base} · {}", format_speed(job.speed_bps))
                } else {
                    base
                }
            } else if downloading && job.speed_bps > 0.0 {
                format!("{} · {}", format_size(job.done as i64), format_speed(job.speed_bps))
            } else {
                String::new()
            };
            if !detail_line.is_empty() {
                let detail_w = (card.width() - 24.0).max(40.0);
                let detail = truncate_w(tp, &detail_line, font(11.0, 400), detail_w);
                text(tp, pos2(card.left() + 12.0, card.top() + 31.0), &detail, font(11.0, 400), MUTED());
            }

            let bar = Rect::from_min_size(pos2(card.left() + 12.0, card.bottom() - 16.0), vec2(card.width() - 24.0, 4.0));
            tp.rect_filled(bar, CornerRadius::same(2), BORDER());
            if job.total > 0 {
                let frac = (job.done.min(job.total) as f32 / job.total as f32).clamp(0.0, 1.0);
                if frac > 0.0 {
                    tp.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0)),
                        CornerRadius::same(2),
                        bar_color,
                    );
                }
            }
        }
        if let Some(id) = resume {
            self.start_job(ui.ctx(), id);
        }
        if !cancelled_now.is_empty() {
            if let Ok(mut jobs) = self.jobs.lock() {
                for id in cancelled_now {
                    if let Some(job) = find_job_mut(&mut jobs, id) {
                        job.cancelled = true;
                    }
                }
            }
            self.save_queue();
        }
    }

    fn connect_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let card = Rect::from_center_size(full.center(), vec2(440.0_f32.min(full.width() - 32.0), 240.0));
        draw_panel(p, card, RADIUS_CARD);

        let tile = Rect::from_min_size(card.min + vec2(28.0, 28.0), vec2(44.0, 44.0));
        gradient_rect(p, tile, RADIUS_TILE, PRIMARY(), PRIMARY_70());
        icons::draw(p, Rect::from_center_size(tile.center(), vec2(22.0, 22.0)), Icon::Cloud, WHITE(), 2.0);
        let mut bx = tile.right() + 12.0;
        bx += text(p, pos2(bx, tile.top() + 6.0), "Anitsu", font(24.0, 700), WHITE());
        text(p, pos2(bx, tile.top() + 6.0), " Cloud", font(24.0, 700), PRIMARY());

        match &self.phase {
            Phase::Loading => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Conectando ao acervo", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Carregando sessão salva e listagem inicial…", font(14.0, 400), MUTED());
            }
            Phase::LoggingIn => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Aguardando autorização", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Conclua o login com Discord no navegador.", font(14.0, 400), MUTED());
                // Navegador que não abre não pode travar o login: o link fica aqui para copiar.
                if let Some(url) = self.login_url.clone() {
                    text(p, pos2(card.left() + 28.0, card.top() + 156.0), &truncate(&url, 52), font(11.0, 400), MUTED());
                    let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(160.0, 36.0));
                    if primary_button(ui, p, btn, ui.scope_id().with("copy-login"), "Copiar link", true, "Copiar o link de login").clicked() {
                        ui.ctx().copy_text(url);
                    }
                }
            }
            Phase::LoggedOut => {
                let note = self.login_note.clone();
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Entre para acessar o acervo", font(20.0, 600), FOREGROUND());
                match &note {
                    Some(n) => {
                        text(p, pos2(card.left() + 28.0, card.top() + 126.0), &truncate(n, 52), font(14.0, 400), DESTRUCTIVE());
                    }
                    None => {
                        text(p, pos2(card.left() + 28.0, card.top() + 126.0), "O login abre no navegador do sistema via Discord.", font(14.0, 400), MUTED());
                    }
                }
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(200.0, 36.0));
                if primary_button(ui, p, btn, ui.scope_id().with("login"), "Entrar com Discord", true, "Abrir login no navegador").clicked() {
                    self.login_start(ui.ctx());
                }
            }
            Phase::Error(e) => {
                let err = e.clone();
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Falha na conexão", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), &truncate(&err, 48), font(14.0, 400), DESTRUCTIVE());
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(160.0, 36.0));
                if primary_button(ui, p, btn, ui.scope_id().with("retry"), "Tentar de novo", true, "Reconectar").clicked() {
                    self.load_start(ui.ctx());
                }
            }
            Phase::Ready => {}
        }
    }

    fn other_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, modal: Modal) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let w = 520.0_f32.min(full.width() - 32.0);
        let h = match modal {
            Modal::Settings => 740.0_f32.min(full.height() - 40.0),
            Modal::About => 470.0_f32.min(full.height() - 40.0),
        };
        let card = Rect::from_center_size(full.center(), vec2(w, h));
        draw_panel(p, card, RADIUS_CARD);

        let close_btn = Rect::from_min_size(pos2(card.right() - 48.0, card.top() + 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, close_btn, ui.scope_id().with("modal-close-x"), Icon::X, MUTED(), true, "Fechar").clicked() {
            self.close_modal();
            return;
        }

        match modal {
            Modal::Settings => {
                text(p, pos2(card.left() + 24.0, card.top() + 20.0), "Configurações", font(20.0, 600), FOREGROUND());
                let cancel_btn = Rect::from_min_size(pos2(card.right() - 236.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if secondary_button(ui, p, cancel_btn, ui.scope_id().with("settings-cancel"), "Cancelar", true, "Descartar").clicked() {
                    self.close_modal();
                }
                let save_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, save_btn, ui.scope_id().with("settings-save"), "Salvar", true, "Salvar preferências").clicked() {
                    self.save_settings(ui.ctx());
                }

                // O corpo rola quando a janela é baixa demais; título e botões ficam fixos.
                const BODY_END: f32 = 660.0;
                let body = Rect::from_min_max(pos2(card.left(), card.top() + 56.0), pos2(card.right(), card.bottom() - 64.0));
                let scroll_id = ui.scope_id().with("settings-scroll");
                let max_scroll = (card.top() + BODY_END - body.bottom()).max(0.0);
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                let scroll = (ui.data(|d| d.get_temp::<f32>(scroll_id)).unwrap_or(0.0) - wheel).clamp(0.0, max_scroll);
                ui.data_mut(|d| d.insert_temp(scroll_id, scroll));
                let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
                body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
                let ui = &mut body_ui;
                let p = &p.with_clip_rect(p.clip_rect().intersect(body));
                if max_scroll > 0.0 {
                    let thumb = body.height() * body.height() / (body.height() + max_scroll);
                    let top = body.top() + (body.height() - thumb) * scroll / max_scroll;
                    p.rect_filled(Rect::from_min_size(pos2(card.right() - 10.0, top), vec2(4.0, thumb)), CornerRadius::same(2), BORDER());
                }
                let card = card.translate(vec2(0.0, -scroll));
                let mut y = card.top() + 64.0;

                text(p, pos2(card.left() + 24.0, y), "Destino dos downloads", font(13.0, 500), FOREGROUND());
                y += 22.0;
                let dest_box = Rect::from_min_size(pos2(card.left() + 24.0, y), vec2(card.width() - 48.0, 36.0));
                p.rect_filled(dest_box, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                p.rect_stroke(dest_box, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                ui.put(
                    dest_box.shrink2(vec2(10.0, 7.0)),
                    egui::TextEdit::singleline(&mut self.settings.download_dir)
                        .frame(egui::Frame::NONE)
                        .font(font(13.0, 400))
                        .text_color(FOREGROUND())
                        .align(egui::Align2::LEFT_CENTER),
                );
                y += 52.0;

                // Quantas pastas cada download cria dentro do destino.
                text(p, pos2(card.left() + 24.0, y), "Organização dos downloads", font(13.0, 500), FOREGROUND());
                let lw = (card.width() - 68.0) / 3.0;
                for (i, (label, value, tip)) in [
                    ("Pasta do anime", "anime", "Naruto/01.mkv"),
                    ("Como no acervo", "acervo", "Naruto/Temporada 1/[Grupo] Naruto/01.mkv"),
                    ("Sem pasta", "flat", "01.mkv solto no destino; pasta baixada inteira mantém as subpastas"),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (lw + 10.0), y + 22.0), vec2(lw, 34.0));
                    let active = self.settings.download_layout == value;
                    let resp = ui.interact(r, ui.scope_id().with(("download-layout", value)), Sense::click()).on_hover_text(tip);
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(12.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(12.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.download_layout = value.to_owned();
                    }
                }
                y += 66.0;

                let col_w = (card.width() - 60.0) / 2.0;
                for (i, (label, value, min)) in [
                    ("Threads por arquivo", &mut self.settings.threads, 1u32),
                    ("Downloads simultâneos", &mut self.settings.concurrency, 1u32),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = card.left() + 24.0 + i as f32 * (col_w + 12.0);
                    text(p, pos2(x, y), label, font(13.0, 500), FOREGROUND());
                    let box_r = Rect::from_min_size(pos2(x, y + 22.0), vec2(col_w, 36.0));
                    p.rect_filled(box_r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                    p.rect_stroke(box_r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    text(p, pos2(box_r.left() + 12.0, box_r.center().y - 9.0), &value.to_string(), font(14.0, 500), FOREGROUND());
                    let minus = Rect::from_min_size(pos2(box_r.right() - 64.0, box_r.top() + 4.0), vec2(28.0, 28.0));
                    let plus = Rect::from_min_size(pos2(box_r.right() - 34.0, box_r.top() + 4.0), vec2(28.0, 28.0));
                    for (rect, sym, delta) in [(minus, "-", -1i32), (plus, "+", 1)] {
                        let resp = ui.interact(rect, ui.scope_id().with(("step", i, sym)), Sense::click());
                        if resp.hovered() {
                            p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
                        }
                        let sw = text_width_p(p, sym, font(14.0, 600));
                        text(p, pos2(rect.center().x - sw / 2.0, rect.center().y - 9.0), sym, font(14.0, 600), FOREGROUND());
                        if resp.clicked() {
                            *value = (*value as i32 + delta).clamp(min as i32, 4) as u32;
                        }
                    }
                }
                y += 70.0;

                // Temas padrão e variantes da Galeria TWICE.
                text(p, pos2(card.left() + 24.0, y), "Tema", font(13.0, 500), FOREGROUND());
                let theme_w = (card.width() - 60.0) / 2.0;
                let themes = [
                    ("Escuro", "dark"),
                    ("Claro", "light"),
                    ("TWICE", "twice"),
                    ("TWICE escuro", "twice-dark"),
                ];
                let pw = (card.width() - 48.0 + 10.0) / themes.len() as f32 - 10.0;
                for (i, (label, value)) in themes.into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, 34.0));
                    let active = self.settings.theme == value;
                    let resp = ui.interact(r, ui.scope_id().with(("theme", value)), Sense::click());
                    let rad = if theme::is_twice() { 17 } else { RADIUS_CONTROL };
                    if active {
                        p.rect_filled(r, CornerRadius::same(rad), PRIMARY());
                        if theme::is_twice() {
                            p.rect_stroke(r, CornerRadius::same(rad), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
                        }
                    } else {
                        p.rect_filled(r, CornerRadius::same(rad), if theme::is_twice() { SURFACE() } else { SECONDARY_HALF() });
                        p.rect_stroke(r, CornerRadius::same(rad), Stroke::new(if theme::is_twice() { 2.0 } else { 1.0 }, if theme::is_twice() { BORDER() } else { BORDER_HALF() }), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(13.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.select_theme(ui.ctx(), value, resp.interact_pointer_pos().unwrap_or(r.center()));
                    }
                }
                y += 66.0;

                // De quanto em quanto tempo o aviso para abrir o acervo volta.
                text(p, pos2(card.left() + 24.0, y), "Aviso do acervo", font(13.0, 500), FOREGROUND());
                let nw = (card.width() - 68.0) / 3.0;
                for (i, (label, value)) in
                    [("1 semana", "week"), ("2 semanas", "fortnight"), ("1 mês", "month")].into_iter().enumerate()
                {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (nw + 10.0), y + 22.0), vec2(nw, 34.0));
                    let active = self.settings.acervo_notice_period == value;
                    let resp = ui.interact(r, ui.scope_id().with(("acervo-notice", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(12.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(12.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.acervo_notice_period = value.to_owned();
                    }
                }
                y += 66.0;

                // Discord Rich Presence (ligado por padrão).
                text(p, pos2(card.left() + 24.0, y), "Discord Rich Presence", font(13.0, 500), FOREGROUND());
                for (i, (label, value)) in [("Ligado", true), ("Desligado", false)].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (theme_w + 12.0), y + 22.0), vec2(theme_w, 34.0));
                    let active = self.settings.discord_presence == value;
                    let resp = ui.interact(r, ui.scope_id().with(("discord-rpc", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(13.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.discord_presence = value;
                    }
                }
                y += 46.0;

                // Estilo do cartão: com a marca do AniGUI ou só o que está tocando.
                for (i, (label, value)) in [("AniGUI", "app"), ("Genérico", "generico")].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (theme_w + 12.0), y + 14.0), vec2(theme_w, 34.0));
                    let active = self.settings.discord_presence_style == value;
                    let resp = ui.interact(r, ui.scope_id().with(("discord-style", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(13.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.discord_presence_style = value.to_owned();
                    }
                }
                y += 60.0;

                // Player: embutido (libmpv) ou executáveis externos.
                text(p, pos2(card.left() + 24.0, y), "Player", font(13.0, 500), FOREGROUND());
                let pw = (card.width() - 68.0) / 3.0;
                for (i, (label, value)) in [("Embutido", "embedded"), ("MPV externo", "mpv"), ("VLC", "vlc")].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, 34.0));
                    let active = self.settings.player == value;
                    let resp = ui.interact(r, ui.scope_id().with(("player", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(12.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(12.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.player = value.to_owned();
                    }
                }
                y += 66.0;

                // Caminhos dos executáveis externos (vazio = procurar no PATH).
                for (i, (label, value)) in [
                    ("Executável do MPV (vazio = PATH)", &mut self.settings.mpv_path),
                    ("Executável do VLC (vazio = padrão)", &mut self.settings.vlc_path),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = card.left() + 24.0 + i as f32 * (theme_w + 12.0);
                    text(p, pos2(x, y), label, font(11.0, 500), MUTED());
                    let r = Rect::from_min_size(pos2(x, y + 18.0), vec2(theme_w, 34.0));
                    p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                    p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    ui.put(
                        r.shrink2(vec2(8.0, 6.0)),
                        egui::TextEdit::singleline(value)
                            .frame(egui::Frame::NONE)
                            .font(font(12.0, 400))
                            .text_color(FOREGROUND())
                            .align(egui::Align2::LEFT_CENTER),
                    );
                }
                y += 62.0;

                if let Some(err) = &self.settings_error {
                    text(p, pos2(card.left() + 24.0, y), &truncate(err, 60), font(12.0, 400), DESTRUCTIVE());
                }
            }
            Modal::About => {
                let mut bx = card.left() + 24.0;
                bx += text(p, pos2(bx, card.top() + 20.0), "Ani", font(22.0, 700), FOREGROUND());
                text(p, pos2(bx, card.top() + 20.0), "GUI", font(22.0, 700), PRIMARY());
                text(p, pos2(card.left() + 24.0, card.top() + 50.0), &format!("v{}", env!("CARGO_PKG_VERSION")), font(12.0, 500), MUTED());

                let mut y = card.top() + 86.0;
                let width = card.width() - 48.0;
                text(p, pos2(card.left() + 24.0, y), "Créditos:", font(15.0, 700), FOREGROUND());
                y += 26.0;

                text(p, pos2(card.left() + 24.0, y), "AniGUI Legado:", font(13.0, 700), PRIMARY());
                y += 20.0;
                for line in [
                    "Mahakali — Primeira Ideia, Streaming e desenvolvimento das primeiras versões.",
                    "ViniciusXL & ZLKing — Sistema de busca, integração com a JikanAPI e renovação de sessão.",
                    "KingVegeta — Sistema de Login, Interface e Modo Catálogo.",
                ] {
                    y += paragraph(p, pos2(card.left() + 24.0, y), width, line, font(12.0, 400), FOREGROUND()) + 6.0;
                }
                y += 6.0;
                text(p, pos2(card.left() + 24.0, y), "AniGUI Rust:", font(13.0, 700), PRIMARY());
                y += 20.0;
                y += paragraph(
                    p,
                    pos2(card.left() + 24.0, y),
                    width,
                    "Bryan_ — Cliente nativo em Rust: login Discord, downloads paralelos com retomada, player libmpv embutido e players externos.",
                    font(12.0, 400),
                    FOREGROUND(),
                ) + 14.0;

                let prefix = "Anitsu Cloud feito com ";
                let suffix = " por Skap";
                let pw = text_width_p(p, prefix, font(12.0, 500));
                let sw = text_width_p(p, suffix, font(12.0, 500));
                let start = card.center().x - (pw + 16.0 + sw) / 2.0;
                text(p, pos2(start, y), prefix, font(12.0, 500), MUTED());
                icons::draw(
                    p,
                    Rect::from_min_size(pos2(start + pw + 2.0, y + 1.0), vec2(12.0, 12.0)),
                    Icon::Heart,
                    PRIMARY(),
                    1.6,
                );
                text(p, pos2(start + pw + 16.0, y), suffix, font(12.0, 500), MUTED());

                let ok_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, ok_btn, ui.scope_id().with("about-ok"), "Fechar", true, "Fechar").clicked() {
                    self.modal = None;
                }
            }
        }
    }
}

/// Cores do player na paleta do app (DESIGN.md): o acento é o mesmo vermelho do resto da
/// interface e o trilho usa os cinzas de borda/texto. O player fica sempre sobre o vídeo, então
/// esses tons não seguem o tema claro.
fn player_accent() -> Color32 {
    PRIMARY()
}

fn player_track() -> Color32 {
    Color32::from_rgb(0x27, 0x27, 0x2a)
}

fn player_buffer() -> Color32 {
    Color32::from_rgb(0x71, 0x71, 0x7a)
}

fn player_panel() -> Color32 {
    Color32::from_rgb(0x12, 0x12, 0x15)
}

fn player_panel_border() -> Color32 {
    Color32::from_rgb(0x27, 0x27, 0x2a)
}

/// Posição vertical das legendas, em % da altura do vídeo (100 = base), para deixá-las 8 px
/// acima da barra de 116 px do player.
///
/// Medido na tela: o mpv já deixa 5% de folga na base e cada ponto de `sub-pos` vale 1% da
/// altura, então `base_da_legenda = 5% + (100 - pos)%`. Igualar isso a (116 + 8) px da barra
/// dá `pos = 105 - 12400 / altura_do_vídeo`. Em 618,8 px isso dá 85 (a legenda sobe 124 px); em
/// 1080 px dá 93,5 (sobe os mesmos 124 px, e não a altura toda como a porcentagem crua sugere).
fn sub_pos_for(video_h: f32) -> f64 {
    (105.0 - 12400.0 / video_h.max(1.0) as f64).clamp(50.0, 100.0)
}

/// Barra do player: 116 px de altura, 20 px de margem lateral, linha de transporte de 44 px em
/// cima e tempo + linha do tempo embaixo (medidas do player de referência a 1889x816).
struct PlayerBar {
    bar: Rect,
    row: Rect,
    time_l: Rect,
    time_r: Rect,
    track: Rect,
}

fn player_bar_geom(video: Rect) -> PlayerBar {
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
    PlayerBar { bar, row, time_l, time_r, track }
}

/// Degradê vertical de duas cores (topo do vídeo e base do player).
fn vgradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let uv = egui::Pos2::ZERO;
    let v = |pos: Pos2, color: Color32| egui::epaint::Vertex { pos, uv, color };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(v(rect.left_top(), top));
    mesh.vertices.push(v(rect.right_top(), top));
    mesh.vertices.push(v(rect.right_bottom(), bottom));
    mesh.vertices.push(v(rect.left_bottom(), bottom));
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(egui::Shape::mesh(mesh));
}

fn player_icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32, size: f32) {
    icons::draw(p, Rect::from_center_size(rect.center(), vec2(size, size)), icon, color, 2.0);
}

/// Volume pelas setas: toque muda 5%; segurando, a partir de 1 s, 10% a cada 0,25 s.
const VOLUME_TAP: f64 = 5.0;
const VOLUME_HOLD: f64 = 10.0;
const VOLUME_HOLD_AFTER: f64 = 1.0;
const VOLUME_HOLD_EVERY: f64 = 0.25;

/// Volume depois de um passo, preso entre 0 e 100%.
fn volume_after(current: f64, delta: f64) -> f64 {
    (current + delta).clamp(0.0, 100.0)
}

/// Estado das setas de volume: toque aplica 5%; segurando, 10% a partir de 1 s, a cada 0,25 s.
#[derive(Clone, Copy, Default)]
struct VolumeKeys {
    pressed_at: f64,
    dir: f64,
    next_at: f64,
}

impl VolumeKeys {
    /// Novo volume a aplicar agora, ou `None` enquanto não é hora de outro passo.
    fn step(&mut self, dir: f64, held: bool, now: f64, current: f64) -> Option<f64> {
        if dir != 0.0 && self.pressed_at == 0.0 {
            self.pressed_at = now;
            self.dir = dir;
            self.next_at = now + VOLUME_HOLD_AFTER;
            return Some(volume_after(current, dir * VOLUME_TAP));
        }
        if self.pressed_at == 0.0 {
            return None;
        }
        if !held {
            self.pressed_at = 0.0;
            return None;
        }
        if now >= self.next_at {
            self.next_at = now + VOLUME_HOLD_EVERY;
            return Some(volume_after(current, self.dir * VOLUME_HOLD));
        }
        None
    }
}

/// Retângulo do controle vertical de volume, aberto acima do ícone (44x100, como a referência).
fn volume_panel_rect(anchor: Rect) -> Rect {
    Rect::from_min_size(pos2(anchor.center().x - 22.0, anchor.top() - 108.0), vec2(44.0, 100.0))
}

/// Balão com a porcentagem atual do volume, no desenho da barra (preto translúcido com borda).
/// Fica acima do controle quando ele está aberto, senão acima do próprio ícone.
fn volume_popup(
    p: &egui::Painter,
    anchor: Rect,
    panel: Rect,
    video: Rect,
    volume: f64,
    panel_open: bool,
) {
    let label = format!("{:.0}%", volume.clamp(0.0, 100.0));
    let tw = text_width_p(p, &label, font(12.0, 700));
    let size = vec2(tw + 18.0, 22.0);
    let bottom = (if panel_open { panel.top() } else { anchor.top() }) - 8.0;
    let x = (anchor.center().x - size.x / 2.0).clamp(video.left() + 4.0, video.right() - size.x - 4.0);
    let y = (bottom - size.y).max(video.top() + 4.0);
    let rect = Rect::from_min_size(pos2(x, y), size);
    p.rect_filled(rect, CornerRadius::same(6), Color32::from_black_alpha(215));
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, player_panel_border()), StrokeKind::Inside);
    text(p, pos2(rect.center().x - tw / 2.0, rect.center().y - 7.5), &label, font(12.0, 700), WHITE());
}

/// Botão do player: 44x44, ícone branco e realce redondo de 10% no hover.
/// Etiqueta clicável do cabeçalho do leitor (modo, encaixe, zoom).
fn reader_pill(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    label: &str,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    let bg = if active {
        PRIMARY_HALF()
    } else if resp.hovered() {
        Color32::from_rgb(28, 28, 36)
    } else {
        Color32::from_rgb(20, 20, 26)
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    let w = text_width_p(p, label, font(11.5, 600));
    let color = if active { FOREGROUND() } else { MUTED() };
    text(p, pos2(rect.center().x - w / 2.0, rect.center().y - 7.0), label, font(11.5, 600), color);
    resp
}

fn player_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    size: f32,
    tooltip: &str,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    if enabled && resp.hovered() {
        p.circle_filled(rect.center(), 20.0, Color32::from_white_alpha(26));
    }
    let color = if !enabled {
        Color32::from_white_alpha(70)
    } else if resp.hovered() {
        WHITE()
    } else {
        Color32::from_white_alpha(235)
    };
    icons::draw(p, Rect::from_center_size(rect.center(), vec2(size, size)), icon, color, 2.0);
    resp
}

/// Número dentro do ícone circular (o "10" de voltar/avançar).
fn player_num(p: &egui::Painter, rect: Rect, label: &str) {
    let tw = text_width_p(p, label, font(7.0, 700));
    text(p, pos2(rect.center().x - tw / 2.0, rect.center().y - 4.5), label, font(7.0, 700), WHITE());
}

fn twice_glow(p: &egui::Painter, rect: Rect, radius: CornerRadius, color: Color32, blur: u8) {
    let shadow = egui::epaint::Shadow {
        blur,
        color: color.gamma_multiply(0.6),
        ..Default::default()
    };
    p.add(shadow.as_shape(rect, radius));
}

fn paint_twice_background(p: &egui::Painter, rect: Rect) {
    let clipped = p.with_clip_rect(p.clip_rect().intersect(rect));
    clipped.rect_filled(rect, CornerRadius::ZERO, BACKGROUND());
    if theme::is_twice_dark() {
        // Os dois gradientes radiais da galeria, com transparência a 70% do raio.
        for (x, y, w, h, color, alpha) in [
            (0.5, -0.06, 0.70, 0.45, PRIMARY(), 0x33),
            (1.0, 0.40, 0.50, 0.35, theme::APRICOT, 0x0f),
        ] {
            let mut mesh = egui::Mesh::default();
            let center = rect.min + vec2(x * rect.width(), y * rect.height());
            mesh.colored_vertex(center, color.gamma_multiply(alpha as f32 / 255.0));
            for i in 0..64 {
                let angle = std::f32::consts::TAU * i as f32 / 64.0;
                let radius = vec2(w * rect.width() * angle.cos(), h * rect.height() * angle.sin());
                mesh.colored_vertex(center + radius * 0.7, Color32::TRANSPARENT);
                mesh.add_triangle(0, i + 1, (i + 1) % 64 + 1);
            }
            clipped.add(mesh);
        }
        gallery::lights(&clipped, rect);
        return;
    }
    let dot = Color32::from_rgba_unmultiplied(0xff, 0x5f, 0xa2, 56);
    let step = 22.0;
    let mut y = rect.top() + 11.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 11.0;
        while x < rect.right() {
            clipped.circle_filled(pos2(x, y), 1.2, dot);
            x += step;
        }
        y += step;
    }
}

fn draw_panel(p: &egui::Painter, rect: Rect, radius: u8) {
    if theme::is_twice() {
        let r = radius.max(16);
        p.rect_filled(rect.translate(vec2(4.0, 4.0)), CornerRadius::same(r), SHADOW());
        p.rect_filled(rect, CornerRadius::same(r), SURFACE());
        p.rect_stroke(rect, CornerRadius::same(r), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
    } else {
        p.rect_filled(rect.translate(vec2(0.0, 2.0)), CornerRadius::same(radius), SHADOW());
        p.rect_filled(rect, CornerRadius::same(radius), SURFACE());
        p.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
    }
}

fn draw_focus_ring(p: &egui::Painter, rect: Rect, radius: u8, has_focus: bool) {
    if has_focus {
        p.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(3.0, PRIMARY_HALF()), StrokeKind::Outside);
    }
}

fn icon_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    color: Color32,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect.intersect(p.clip_rect()), id, sense).on_hover_text(tooltip);
    if enabled && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
    }
    draw_focus_ring(p, rect, RADIUS_CONTROL, enabled && resp.has_focus());
    let draw_color = if !enabled {
        Color32::from_rgba_premultiplied(color.r() / 2, color.g() / 2, color.b() / 2, 128)
    } else if resp.hovered() {
        PRIMARY()
    } else {
        color
    };
    icons::draw(p, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), icon, draw_color, 2.0);
    resp
}

fn primary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    label: &str,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    let bg = if !enabled {
        PRIMARY_HALF()
    } else if resp.hovered() {
        PRIMARY_HOVER()
    } else {
        PRIMARY()
    };
    let fg = if enabled {
        WHITE()
    } else {
        Color32::from_rgba_premultiplied(128, 128, 128, 128)
    };
    let twice = theme::is_twice();
    let rad = if twice { 18 } else { RADIUS_CONTROL };
    let draw_rect = if twice && enabled && resp.hovered() { rect.translate(vec2(-1.0, -1.0)) } else { rect };
    let bg = if twice && !enabled {
        SURFACE_ELEVATED()
    } else {
        bg
    };
    let fg = if twice && !enabled {
        MUTED()
    } else {
        fg
    };
    if theme::is_twice_dark() && enabled {
        twice_glow(p, draw_rect, CornerRadius::same(rad), PRIMARY(), if resp.hovered() { 32 } else { 18 });
    } else if twice && enabled {
        let off = if resp.hovered() { vec2(5.0, 5.0) } else { vec2(3.0, 3.0) };
        p.rect_filled(draw_rect.translate(off), CornerRadius::same(rad), SHADOW());
    }
    p.rect_filled(draw_rect, CornerRadius::same(rad), bg);
    if twice {
        p.rect_stroke(draw_rect, CornerRadius::same(rad), Stroke::new(if enabled { 2.0 } else { 1.5 }, if enabled { BORDER() } else { BORDER_HALF() }), StrokeKind::Inside);
    }
    draw_focus_ring(p, draw_rect, rad, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, if twice { 700 } else { 500 }));
    text(p, pos2(draw_rect.center().x - tw / 2.0, draw_rect.center().y - 9.0), label, font(14.0, if twice { 700 } else { 500 }), fg);
    resp
}

fn secondary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    label: &str,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    let twice = theme::is_twice();
    let rad = if twice { 16 } else { RADIUS_CONTROL };
    let bg = if enabled && resp.hovered() {
        SURFACE_ELEVATED()
    } else if twice {
        SURFACE()
    } else {
        SECONDARY_HALF()
    };
    if theme::is_twice_dark() && enabled {
        twice_glow(p, rect, CornerRadius::same(rad), PRIMARY(), if resp.hovered() { 32 } else { 18 });
    } else if twice && enabled {
        p.rect_filled(rect.translate(vec2(3.0, 3.0)), CornerRadius::same(rad), SHADOW());
    }
    p.rect_filled(rect, CornerRadius::same(rad), bg);
    p.rect_stroke(rect, CornerRadius::same(rad), Stroke::new(if twice { 2.0 } else { 1.0 }, if twice { BORDER() } else { BORDER_HALF() }), StrokeKind::Inside);
    draw_focus_ring(p, rect, rad, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, if twice { 700 } else { 500 }));
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 9.0),
        label,
        font(14.0, if twice { 700 } else { 500 }),
        if enabled { FOREGROUND() } else { MUTED() },
    );
    resp
}

/// Texto e medidas do aviso de estrela: card estreito no canto de cima do explorador.
const STAR_NOTICE_URL: &str = "https://github.com/SouBryan/anigui-rust";
const STAR_NOTICE_TITLE: &str = "Deixe uma estrela no GitHub";
const STAR_NOTICE_BODY: &str = "Mostre seu apoio para o AniGUI continuar.";
const STAR_NOTICE_W: f32 = 300.0;
const STAR_NOTICE_H: f32 = 100.0;
/// Altura da primeira fileira do conteúdo (cabeçalho da tabela ou barra A–Z da grade).
const STAR_NOTICE_CONTENT_ROW: f32 = 44.0;

/// Aviso de inatividade do acervo: mesmo card, com um botão só e duas linhas de explicação.
const ACERVO_NOTICE_TITLE: &str = "Não fique inativo!";
const ACERVO_NOTICE_LINE_1: &str = "O AniGUI não conta como acesso ao acervo.";
const ACERVO_NOTICE_LINE_2: &str = "Abra no navegador com o Discord a cada 2 meses.";
const ACERVO_NOTICE_H: f32 = 112.0;
/// Espaço entre um aviso e o outro quando os dois aparecem juntos.
const NOTICE_GAP: f32 = 10.0;

/// Topo do primeiro aviso: abaixo do cabeçalho do explorador (que dobra de altura em janela
/// estreita) e da primeira fileira do conteúdo, para não tapar os títulos nem a barra A–Z.
fn notice_top(panel: Rect) -> f32 {
    let header_h = if panel.width() < 910.0 { 100.0 } else { 60.0 };
    panel.top() + header_h + STAR_NOTICE_CONTENT_ROW + 12.0
}

/// Card de aviso: largura fixa, encostado na borda direita do explorador.
fn notice_rect(panel: Rect, top: f32, height: f32) -> Rect {
    let w = STAR_NOTICE_W.min((panel.width() - 32.0).max(220.0));
    Rect::from_min_size(pos2(panel.right() - 16.0 - w, top), vec2(w, height))
}

/// Único botão do aviso do acervo, na largura do card.
fn acervo_notice_button(card: Rect) -> Rect {
    Rect::from_min_size(
        pos2(card.left() + 14.0, card.bottom() - 12.0 - 30.0),
        vec2(card.width() - 28.0, 30.0),
    )
}

/// Quanto tempo o aviso do acervo fica escondido depois do clique, em segundos.
fn acervo_notice_period_secs(period: &str) -> i64 {
    match period {
        "week" => 7 * 86_400,
        "month" => 30 * 86_400,
        _ => 14 * 86_400,
    }
}

/// O aviso do acervo já pode voltar? Compara o relógio do sistema com o último clique, então vale
/// mesmo com o PC desligado ou o AniGUI fechado no meio do período.
fn acervo_notice_due(last: i64, period: &str, now: i64) -> bool {
    now - last >= acervo_notice_period_secs(period)
}

/// Os dois botões na fileira de baixo do card: fechar à esquerda, dar estrela à direita.
fn star_notice_buttons(card: Rect) -> (Rect, Rect) {
    let h = 30.0;
    let w = (card.width() - 28.0 - 8.0) / 2.0;
    let y = card.bottom() - 12.0 - h;
    let close = Rect::from_min_size(pos2(card.left() + 14.0, y), vec2(w, h));
    let star = Rect::from_min_size(pos2(close.right() + 8.0, y), vec2(w, h));
    (close, star)
}

/// Botão do aviso: fundo, hover e foco vêm dos botões padrão, para o visual valer igual nos quatro
/// temas. O ícone e o rótulo entram por cima porque os botões do app não têm ícone.
fn notice_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    label: &str,
    primary: bool,
    tooltip: &str,
) -> egui::Response {
    let resp = if primary {
        primary_button(ui, p, rect, id, "", true, tooltip)
    } else {
        secondary_button(ui, p, rect, id, "", true, tooltip)
    };
    let twice = theme::is_twice();
    let f = font(12.0, if twice { 700 } else { 500 });
    let fg = if primary { WHITE() } else { FOREGROUND() };
    let gap = 6.0;
    let iw = 14.0;
    let x = rect.center().x - (iw + gap + text_width_p(p, label, f.clone())) / 2.0;
    icons::draw(p, Rect::from_center_size(pos2(x + iw / 2.0, rect.center().y), vec2(iw, iw)), icon, fg, 1.8);
    text(p, pos2(x + iw + gap, rect.center().y - 8.0), label, f, fg);
    resp
}

fn draw_badge(p: &egui::Painter, pos: Pos2, count: &str, label: &str, icon: Icon) -> f32 {
    let w = 12.0 + 12.0 + 6.0 + text_width_p(p, count, font(12.0, 600)) + 4.0 + text_width_p(p, label, font(12.0, 500)) + 12.0;
    let r = Rect::from_min_size(pos, vec2(w, 30.0));
    p.rect_filled(r, CornerRadius::same(15), SURFACE_ELEVATED());
    icons::draw(
        p,
        Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 6.0), vec2(12.0, 12.0)),
        icon,
        MUTED(),
        1.6,
    );
    let tx = r.left() + 12.0 + 12.0 + 6.0;
    let cw = text(p, pos2(tx, r.center().y - 8.0), count, font(12.0, 600), FOREGROUND());
    text(p, pos2(tx + cw + 4.0, r.center().y - 8.0), label, font(12.0, 500), MUTED());
    w
}

fn draw_checkbox(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    hit: Rect,
    visual: Rect,
    id: egui::Id,
    checked: bool,
) -> bool {
    let resp = ui.interact(hit.intersect(p.clip_rect()), id, Sense::click());
    draw_focus_ring(p, visual, RADIUS_CHECKBOX, resp.has_focus());
    let _ = checked;
    resp.clicked()
}

fn paint_checkbox(p: &egui::Painter, visual: Rect, checked: bool) {
    if checked {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), PRIMARY());
        icons::draw(p, Rect::from_center_size(visual.center(), vec2(14.0, 14.0)), Icon::Check, WHITE(), 2.2);
    } else {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), SURFACE());
        p.rect_stroke(visual, CornerRadius::same(RADIUS_CHECKBOX), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
    }
}

fn load_saved() -> Result<Option<Value>, String> {
    let Some(raw) = vault::load()? else { return Ok(None) };
    let session: Value = serde_json::from_str(&raw).map_err(|e| format!("sessão salva inválida: {e}"))?;
    Ok(Some(session))
}

/// Nome de exibição do Discord (`global_name`), não o @.
fn discord_name(session: &Value) -> Option<String> {
    let token = session["provider_token"].as_str()?;
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("AniGUI/0.3")
        .build()
        .ok()?;
    let body: Value = http
        .get("https://discord.com/api/users/@me")
        .bearer_auth(token)
        .send()
        .ok()?
        .json()
        .ok()?;
    body["global_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| body["username"].as_str())
        .map(|s| s.trim().to_owned())
}

/// Falha ao entrar no acervo. `Session` é token recusado: limpar o vault e pedir login de novo,
/// porque repetir com a mesma sessão salva dá sempre o mesmo erro (o usuário ficava preso no
/// "Tentar de novo"). O resto (rede, servidor fora) aceita retry.
enum Failure {
    Session(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Session(e) | Failure::Other(e) => f.write_str(e),
        }
    }
}

impl From<Failure> for String {
    fn from(f: Failure) -> String {
        f.to_string()
    }
}

fn session_client(session: Value) -> Result<(Value, anitsu::Client), Failure> {
    let session = if auth::needs_refresh(&session, auth::now()) {
        if session["refresh_token"].as_str().is_none() {
            return Err(Failure::Session("sessão salva sem refresh_token".to_owned()));
        }
        let refreshed = auth::refresh(&session).map_err(|e| {
            if e.is_auth() {
                Failure::Session(e.to_string())
            } else {
                Failure::Other(e.to_string())
            }
        })?;
        if let Ok(text) = serde_json::to_string(&refreshed) {
            let _ = vault::save(&text);
        }
        refreshed
    } else {
        session
    };
    let cookie = auth::cookie_from_session(&session).map_err(|e| Failure::Other(e.to_string()))?;
    let client = anitsu::Client::new(anitsu::default_base(), &cookie)
        .map_err(|e| Failure::Other(e.to_string()))?;
    Ok((session, client))
}

fn demo_listing() -> DirectoryListing {
    let entry = |name: &str, date: &str| FileInfo {
        name: name.to_owned(),
        is_directory: true,
        size: 0,
        modified: date.to_owned(),
        extension: None,
    };
    DirectoryListing {
        path: String::new(),
        parent: None,
        files: vec![
            entry("[#Temp]", "2026-09-15T20:35:28"),
            entry("AniGUI (Downloader Oficial)", "2026-10-13T20:09:42"),
            entry("Animes", "2026-11-16T10:00:00"),
            entry("Desenhos", "2026-05-25T10:00:00"),
            entry("Doramas", "2026-04-28T10:00:00"),
            entry("Mangás", "2026-10-12T10:00:00"),
            entry("OSTs", "2026-07-21T10:00:00"),
        ],
    }
}

fn remote_url(path: &str) -> String {
    let mut url = url::Url::parse(&format!("{}/api/download", config::nuvem_url())).expect("URL da config");
    url.query_pairs_mut().append_pair("path", path);
    url.to_string()
}

fn mmss(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Pasta do episódio: `Animes/B/Naruto/01.mkv` -> `Animes/B/Naruto`.
fn anime_of(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(dir, _)| dir.to_owned())
}

/// Separa o que casa com a consulta do que o servidor devolveu por aproximação.
/// A ordem do servidor é mantida dentro de cada grupo.
fn split_hits<'a>(
    results: &'a [anitsu::SearchResult],
    query: &str,
) -> (Vec<&'a anitsu::SearchResult>, Vec<&'a anitsu::SearchResult>) {
    let mut matched = Vec::new();
    let mut others = Vec::new();
    for r in results {
        if catalog::matches(&r.name, query) || catalog::matches(&r.path, query) {
            matched.push(r);
        } else {
            others.push(r);
        }
    }
    (matched, others)
}

// ---------------------------------------------------------------- leitor de mangá

/// Modo de leitura: `Ltr` (ocidental), `Rtl` (mangá japonês) ou `Webtoon` (coluna contínua).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReaderMode {
    Ltr,
    Rtl,
    Webtoon,
}

impl ReaderMode {
    fn of(prefs: &settings::Settings) -> Self {
        match prefs.reader_mode.as_str() {
            "rtl" => Self::Rtl,
            "webtoon" => Self::Webtoon,
            _ => Self::Ltr,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
            Self::Webtoon => "webtoon",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ltr => "LTR",
            Self::Rtl => "RTL",
            Self::Webtoon => "WEB",
        }
    }

    /// Ciclo do botão do cabeçalho: LTR → RTL → contínuo → LTR.
    fn next(self) -> Self {
        match self {
            Self::Ltr => Self::Rtl,
            Self::Rtl => Self::Webtoon,
            Self::Webtoon => Self::Ltr,
        }
    }

    fn is_webtoon(self) -> bool {
        self == Self::Webtoon
    }
}

/// Para onde uma tecla ou um clique leva, já resolvido pelo modo de leitura.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReaderNav {
    Prev,
    Next,
    First,
    Last,
}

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

/// Clique nas metades: em RTL a esquerda avança (o miolo do mangá fica à direita). No contínuo o
/// clique não vira nada — a rolagem manda —, mas o mapeamento continua o do LTR.
fn reader_half_nav(mode: ReaderMode, left_half: bool) -> ReaderNav {
    match (mode, left_half) {
        (ReaderMode::Ltr, true) | (ReaderMode::Rtl, false) | (ReaderMode::Webtoon, true) => ReaderNav::Prev,
        _ => ReaderNav::Next,
    }
}

const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 4.0;
const ZOOM_STEP: f32 = 0.15;

/// Zoom arredondado ao ponto percentual: evita 1.1500001 no rótulo e no clamp.
fn round_zoom(zoom: f32) -> f32 {
    (zoom * 100.0).round().clamp(ZOOM_MIN * 100.0, ZOOM_MAX * 100.0) / 100.0
}

fn reader_zoom_step(zoom: f32, delta: f32) -> f32 {
    round_zoom(zoom + delta)
}

fn reader_zoom_mul(zoom: f32, factor: f32) -> f32 {
    round_zoom(zoom * factor)
}

/// Altura de cada página na coluna contínua: `largura × proporção`. Página ainda não decodificada
/// usa a proporção da primeira que já chegou (ou 1,4), então o layout não pula quando ela chega.
fn webtoon_layout(pages: usize, width: f32, ratios: &std::collections::HashMap<usize, f32>) -> (Vec<f32>, Vec<f32>) {
    let fallback = ratios.get(&0).copied().or_else(|| ratios.values().next().copied()).unwrap_or(1.4);
    let mut tops = Vec::with_capacity(pages);
    let mut heights = Vec::with_capacity(pages);
    let mut y = 0.0;
    for index in 0..pages {
        let height = width * ratios.get(&index).copied().unwrap_or(fallback);
        tops.push(y);
        heights.push(height);
        y += height;
    }
    (tops, heights)
}

/// Pasta de título do acervo: termina com o ano entre parênteses (`Abara (2005)`). É o que separa
/// "outra versão do mesmo mangá" (`Versão Panini`) de "o mangá seguinte da letra" (`Bakuman (2008)`).
fn is_title_folder(name: &str) -> bool {
    let Some(year) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once('(')) else {
        return false;
    };
    year.1.len() == 4 && year.1.chars().all(|digit| digit.is_ascii_digit())
}

/// Primeiro capítulo de uma pasta listada, em ordem natural.
fn first_chapter<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    names.filter(|name| chapter::is_chapter(name)).min_by(|a, b| natural_cmp(a, b)).map(str::to_owned)
}

/// Pastas depois de `after`, em ordem natural.
fn next_folders<'a>(dirs: impl Iterator<Item = &'a str>, after: &str) -> Vec<String> {
    let mut names: Vec<&str> = dirs.collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    match names.iter().position(|name| *name == after) {
        Some(pos) => names[pos + 1..].iter().map(|name| (*name).to_owned()).collect(),
        // A pasta de origem não está na listagem (sumiu do acervo): não dá para saber o que vem depois.
        None => Vec::new(),
    }
}

/// Próximo capítulo quando a pasta atual acabou e ela é uma versão dentro do título:
/// `Abara (2005)/Versão Chrono` esgotada continua em `Abara (2005)/Versão Panini`.
///
/// `list` lista uma pasta e devolve (pastas, arquivos) — é o que permite testar sem rede. Devolve o
/// caminho remoto do capítulo e o nome dele.
fn sibling_chapter(
    parent: &str,
    folder: &str,
    list: &dyn Fn(&str) -> Result<(Vec<String>, Vec<String>), String>,
) -> Result<Option<(String, String)>, String> {
    let (dirs, _) = list(parent)?;
    for next in next_folders(dirs.iter().map(String::as_str), folder) {
        let dir = join_path(parent, &next);
        // Pasta que não lista (sumiu do acervo, 404) não impede a seguinte: seguir é melhor que parar.
        let Ok((_, files)) = list(&dir) else { continue };
        if let Some(chapter) = first_chapter(files.iter().map(String::as_str)) {
            return Ok(Some((join_path(&dir, &chapter), chapter)));
        }
    }
    Ok(None)
}

/// Arquivo que é um volume, e não um contêiner de capítulos: `.cbz`, `.cbr` ou `.rar`.
///
/// O `.zip` fica de fora de propósito: neste acervo ele é o formato do contêiner (`Caps. 1-100.zip`
/// guarda 100 capítulos), e contá-lo como um volume fazia a pasta parecer incompleta — `5-toubun no
/// Hanayome (2017)` mostrava `2/14 volumes` com os capítulos 1–123 dentro de dois `.zip`. Pasta
/// guardada assim fica sem selo: silêncio é melhor que um número errado. Contêiner `.rar` escapa.
fn is_volume(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "cbz" | "cbr" | "rar")
}

/// Lista da tela de mangá: recorte pela inicial escolhida e, se há busca, o resultado dela (que
/// `catalog::search` já ordena exato > prefixo > contém).
fn filter_mangas(entries: &[catalog::Entry], query: &str, letter: Option<char>) -> Vec<catalog::Entry> {
    let by_letter = |e: &&catalog::Entry| match letter {
        None => true,
        Some(letter) => catalog::initial_letter(&e.name) == Some(letter),
    };
    if query.is_empty() {
        entries.iter().filter(by_letter).cloned().collect()
    } else {
        catalog::search(entries, query).into_iter().filter(by_letter).cloned().collect()
    }
}

/// Link do MyAnimeList do botão do cabeçalho. `manga` separa as duas seções do site.
fn mal_url(manga: bool, id: i64) -> String {
    let kind = if manga { "manga" } else { "anime" };
    format!("https://myanimelist.net/{kind}/{id}")
}

/// Próximo capítulo depois de `current`, em ordem natural. Só nome que abre no leitor entra na conta.
fn next_chapter<'a>(names: impl Iterator<Item = &'a str>, current: &str) -> Option<String> {
    let mut chapters: Vec<&str> = names.filter(|name| chapter::is_chapter(name)).collect();
    chapters.sort_by(|a, b| natural_cmp(a, b));
    let pos = chapters.iter().position(|name| *name == current)?;
    chapters.get(pos + 1).map(|name| (*name).to_owned())
}

/// Página que ocupa o centro da janela — é ela que o contador e o Rich Presence mostram.
fn webtoon_page_at(tops: &[f32], focus: f32) -> usize {
    if tops.is_empty() {
        return 0;
    }
    let mut page = 0;
    for index in 0..tops.len() {
        if tops[index] <= focus {
            page = index;
        } else {
            break;
        }
    }
    page
}

/// Arrasto preso à imagem: nunca sobra vazio além da borda quando a página é maior que a janela.
fn clamp_pan(pan: egui::Vec2, image: egui::Vec2, body: egui::Vec2) -> egui::Vec2 {
    let limit = ((image - body) / 2.0).max(egui::Vec2::ZERO);
    egui::vec2(pan.x.clamp(-limit.x, limit.x), pan.y.clamp(-limit.y, limit.y))
}

enum ReaderMsg {
    /// `index` é a página em que o leitor começa: a que ficou salva do capítulo, ou a primeira.
    Opened { id: u64, pages: Vec<String>, index: usize, image: image::RgbaImage },
    /// O arquivo é um contêiner: guarda capítulos, não páginas (o acervo tem `Caps. 101-200.zip`
    /// com 100 `.zip` dentro).
    Chapters { id: u64, chapters: Vec<String> },
    Page { id: u64, index: usize, image: image::RgbaImage },
    /// `index` diz de qual página veio a falha: só a página atual derruba o leitor, vizinha
    /// que falhou é ignorada (a virada tenta de novo).
    Failed { id: u64, index: Option<usize>, error: String },
    /// A pasta acabou e o próximo capítulo está na versão seguinte do mesmo título: já resolvido na
    /// thread, é só abrir.
    NextChapter { id: u64, remote: String, title: String },
}

enum ReaderStatus {
    Loading,
    Ready,
    Failed(String),
}

/// Capítulos guardados em um arquivo do acervo (`Caps. 101-200.zip` com 100 `.zip` dentro). Listar
/// sai do diretório central; extrair um capítulo lê só o trecho dele.
#[derive(Clone)]
struct Container {
    source: ContainerSource,
    title: String,
    chapters: Vec<String>,
}

/// De onde vêm os capítulos: do remoto, lido por `Range` (o caso bom, sem baixar o contêiner), ou do
/// arquivo já baixado (RAR, ou servidor que não aceita `Range`).
#[derive(Clone)]
enum ContainerSource {
    Remote(String),
    File(std::path::PathBuf),
}

/// Arquivo remoto lido por `Range`, com um bloco em cache. É o que permite abrir um `.zip` de 900 MB
/// pagando só o diretório central (listar) e o trecho do capítulo escolhido (extrair).
struct RemoteZip<'a> {
    client: &'a anitsu::Client,
    remote: String,
    len: u64,
    pos: u64,
    block: Vec<u8>,
    block_start: u64,
}

const REMOTE_BLOCK: u64 = 256 * 1024;

impl<'a> RemoteZip<'a> {
    fn open(client: &'a anitsu::Client, remote: String) -> Result<Self, String> {
        let probe = client.probe(&remote).map_err(|e| e.to_string())?;
        if !probe.partial || probe.total == 0 {
            return Err("servidor não aceita Range".to_owned());
        }
        Ok(Self { client, remote, len: probe.total, pos: 0, block: Vec::new(), block_start: 0 })
    }

    /// Busca o bloco que cobre `pos` (e pelo menos `want` bytes), sem passar do fim do arquivo.
    fn fill(&mut self, want: usize) -> std::io::Result<()> {
        let start = self.pos - self.pos % REMOTE_BLOCK;
        let span = REMOTE_BLOCK.max(want as u64);
        let end = (start + span - 1).min(self.len.saturating_sub(1));
        self.block = self
            .client
            .range(&self.remote, start, end)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        self.block_start = start;
        Ok(())
    }
}

impl std::io::Read for RemoteZip<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let inside = self.pos >= self.block_start && (self.pos - self.block_start) < self.block.len() as u64;
        if !inside {
            self.fill(buf.len())?;
        }
        let rel = (self.pos - self.block_start) as usize;
        let n = buf.len().min(self.block.len() - rel);
        buf[..n].copy_from_slice(&self.block[rel..rel + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl std::io::Seek for RemoteZip<'_> {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        use std::io::SeekFrom;
        let pos = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.len as i64 + n,
            SeekFrom::Current(n) => self.pos as i64 + n,
        };
        if pos < 0 {
            return Err(std::io::Error::other("seek negativo"));
        }
        self.pos = pos as u64;
        Ok(self.pos)
    }
}

/// Capítulos do zip remoto, sem baixar o arquivo. `Ok(None)` quando não é contêiner (ou quando o
/// servidor não aceita `Range`): aí o caminho continua sendo baixar e abrir como sempre.
fn remote_container(client: &anitsu::Client, remote: &str) -> Option<Vec<String>> {
    let mut source = RemoteZip::open(client, remote.to_owned()).ok()?;
    match chapter::contents_from(&mut source) {
        Ok(chapter::Contents::Chapters(chapters)) => Some(chapters),
        _ => None,
    }
}

/// Teto do cache em `data_dir()/leitor/`. Cada capítulo extraído de um contêiner grava ~10 MB, então
/// sem teto a pasta cresce por meses.
const READER_CACHE_CEILING: u64 = 2 * 1024 * 1024 * 1024;

/// Arquivo do cache do leitor: caminho, tamanho e quando foi tocado por último.
struct CacheEntry {
    path: std::path::PathBuf,
    size: u64,
    used: std::time::SystemTime,
}

/// Quais arquivos saem para o cache caber no teto: os mais antigos primeiro. O capítulo aberto
/// (`keep`) e os `.part` de download em andamento nunca saem.
fn cache_victims(entries: &[CacheEntry], ceiling: u64, keep: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut total: u64 = entries.iter().map(|entry| entry.size).sum();
    if total <= ceiling {
        return Vec::new();
    }
    let mut candidates: Vec<&CacheEntry> = entries
        .iter()
        .filter(|entry| entry.path != keep && entry.path.extension().map_or(true, |ext| ext != "part"))
        .collect();
    candidates.sort_by_key(|entry| entry.used);
    let mut victims = Vec::new();
    for entry in candidates {
        if total <= ceiling {
            break;
        }
        total = total.saturating_sub(entry.size);
        victims.push(entry.path.clone());
    }
    victims
}

/// Quantas páginas vizinhas ficam decodificadas em memória (a atual não conta: ela é `texture`).
const PAGE_CACHE: usize = 5;

/// Até quantas páginas de distância a pré-busca vai (`atual ± PREFETCH`).
const PREFETCH: usize = 2;

/// Retrato do leitor para o desenho: só o que o overlay precisa. O desenho também altera o estado,
/// então trabalhar por empréstimo imutável do `Reader` não serviria.
struct ReaderView {
    title: String,
    texture: Option<egui::TextureHandle>,
    cache: std::collections::HashMap<usize, egui::TextureHandle>,
    ratios: std::collections::HashMap<usize, f32>,
    counter: String,
    error: Option<String>,
    mode: ReaderMode,
    zoom: f32,
    pan: egui::Vec2,
    fit_width: bool,
    index: usize,
    pages: usize,
    scroll: f32,
    anchor: Option<usize>,
}

impl ReaderView {
    fn of(reader: &Reader) -> Self {
        Self {
            title: reader.title.clone(),
            texture: reader.texture.clone(),
            cache: reader.cache.clone(),
            ratios: reader.ratios.clone(),
            counter: if reader.pages.is_empty() {
                "carregando…".to_owned()
            } else {
                format!("{} / {}", reader.index + 1, reader.pages.len())
            },
            error: match &reader.status {
                ReaderStatus::Failed(e) => Some(e.clone()),
                _ => None,
            },
            mode: reader.mode,
            zoom: reader.zoom,
            pan: reader.pan,
            fit_width: reader.fit_width,
            index: reader.index,
            pages: reader.pages.len(),
            scroll: reader.webtoon_scroll,
            anchor: reader.webtoon_anchor,
        }
    }
}

struct Reader {
    id: u64,
    title: String,
    remote: String,
    file: std::path::PathBuf,
    pages: Vec<String>,
    index: usize,
    status: ReaderStatus,
    texture: Option<egui::TextureHandle>,
    /// Páginas vizinhas já decodificadas: a virada de página não paga decode.
    cache: std::collections::HashMap<usize, egui::TextureHandle>,
    /// Páginas com decode em andamento, para não pedir a mesma duas vezes.
    pending: std::collections::HashSet<usize>,
    /// Páginas que já falharam: sem isto a pré-busca pediria a mesma página quebrada a cada quadro.
    failed: std::collections::HashSet<usize>,
    /// Ampliação sobre o encaixe (1.0 = encaixada), entre 0,5× e 4×.
    zoom: f32,
    /// Deslocamento do arrasto quando a página está maior que a janela.
    pan: egui::Vec2,
    /// Encaixe pela largura (a altura passa a exigir arrasto) em vez de caber inteira.
    fit_width: bool,
    /// Modo em uso neste capítulo: o botão do cabeçalho troca sem reabrir o arquivo.
    mode: ReaderMode,
    /// Rolagem da coluna contínua, em pixels a partir do topo da primeira página.
    webtoon_scroll: f32,
    /// Altura da janela no último quadro: as teclas andam uma tela sem conhecer o layout.
    webtoon_step: f32,
    /// Página para onde a rolagem salta no próximo quadro (troca para contínuo). O layout só existe
    /// dentro do desenho, onde a largura é conhecida.
    webtoon_anchor: Option<usize>,
    /// Proporção (altura / largura) de cada página já decodificada: a coluna precisa dela para
    /// empilhar páginas que ainda não chegaram.
    ratios: std::collections::HashMap<usize, f32>,
    /// Quando o capítulo abriu (epoch): é o "há quanto tempo" do Rich Presence.
    started: i64,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// Abre um arquivo local e devolve o que ele tem: páginas decodificadas ou lista de capítulos.
fn open_contents(id: u64, file: &std::path::Path, start: usize) -> Result<ReaderMsg, String> {
    match chapter::contents(file)? {
        chapter::Contents::Pages(pages) => {
            // `contents` só devolve páginas quando há pelo menos uma; o guarda é para o dia em que
            // alguém mexer lá e o `- 1` virar pânico na thread da UI.
            let Some(last) = pages.len().checked_sub(1) else {
                return Err("capítulo sem imagens dentro".to_owned());
            };
            let index = start.min(last);
            let image = chapter::decode(&chapter::page(file, &pages[index])?)?;
            Ok(ReaderMsg::Opened { id, pages, index, image })
        }
        chapter::Contents::Chapters(chapters) => Ok(ReaderMsg::Chapters { id, chapters }),
    }
}

fn apply_reader_msg(
    reader: &mut Reader,
    msg: ReaderMsg,
    load_tex: impl FnOnce(&str, &image::RgbaImage) -> Option<egui::TextureHandle>,
) -> bool {
    let id = match &msg {
        ReaderMsg::Opened { id, .. }
        | ReaderMsg::Chapters { id, .. }
        | ReaderMsg::Page { id, .. }
        | ReaderMsg::NextChapter { id, .. }
        | ReaderMsg::Failed { id, .. } => *id,
    };
    if id != reader.id {
        return false;
    }
    match msg {
        ReaderMsg::Opened { pages, index, image, .. } => {
            let texture = load_tex(&format!("cbz-{id}"), &image);
            reader.ratios.insert(index, image.height() as f32 / image.width() as f32);
            if reader.mode.is_webtoon() {
                reader.texture = None;
                if let Some(texture) = texture {
                    reader.cache.insert(index, texture);
                }
            } else {
                reader.texture = texture;
            }
            reader.pages = pages;
            reader.index = index;
            reader.failed.clear();
            reader.status = ReaderStatus::Ready;
            reader.cache.clear();
            reader.pending.clear();
        }
        // Tratada por `poll_reader`, que fecha o leitor e lista no acervo.
        ReaderMsg::Chapters { .. } => {}
        ReaderMsg::Page { index, image, .. } => {
            reader.pending.remove(&index);
            reader.ratios.insert(index, image.height() as f32 / image.width() as f32);
            let Some(texture) = load_tex(&format!("cbz-{id}-{index}"), &image) else {
                return false;
            };
            if reader.mode.is_webtoon() {
                // A coluna mostra várias páginas ao mesmo tempo: todas moram no cache.
                if index.abs_diff(reader.index) <= PREFETCH + 1 {
                    reader.cache.insert(index, texture);
                }
                return false;
            }
            if index == reader.index {
                reader.texture = Some(texture);
                reader.status = ReaderStatus::Ready;
                return true;
            }
            // Vizinha: guarda só o que ainda está perto o bastante para valer a memória.
            if index.abs_diff(reader.index) <= PREFETCH {
                reader.cache.insert(index, texture);
            }
            return false;
        }
        ReaderMsg::Failed { index, error, .. } => {
            if let Some(index) = index {
                reader.pending.remove(&index);
                reader.failed.insert(index);
                if index != reader.index {
                    return false;
                }
            }
            reader.status = ReaderStatus::Failed(error);
            reader.texture = None;
        }
        // Tratada por `poll_reader`, que abre o capítulo da versão seguinte.
        ReaderMsg::NextChapter { .. } => {}
    }
    true
}

/// Solta o que ficou longe: no máximo `PAGE_CACHE` texturas e nunca além de `PREFETCH` páginas, mais
/// uma no contínuo, onde a tela mostra mais de uma página.
fn trim_reader_cache(reader: &mut Reader) {
    let current = reader.index;
    let window = if reader.mode.is_webtoon() { PREFETCH + 1 } else { PREFETCH };
    let far: Vec<usize> = reader.cache.keys().copied().filter(|i| i.abs_diff(current) > window).collect();
    for index in far {
        reader.cache.remove(&index);
    }
    while reader.cache.len() > PAGE_CACHE {
        let Some(farthest) = reader.cache.keys().copied().max_by_key(|i| i.abs_diff(current)) else {
            break;
        };
        reader.cache.remove(&farthest);
    }
}

/// Mantém `data_dir()/leitor/` abaixo do teto, deixando em paz o capítulo aberto.
fn prune_reader_cache(keep: Option<&std::path::Path>) {
    let dir = reader_cache_dir();
    let Ok(read) = std::fs::read_dir(&dir) else { return };
    let mut entries = Vec::new();
    for entry in read.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        entries.push(CacheEntry {
            path: entry.path(),
            size: meta.len(),
            used: meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        });
    }
    let keep = keep.unwrap_or(std::path::Path::new(""));
    for path in cache_victims(&entries, READER_CACHE_CEILING, keep) {
        let _ = std::fs::remove_file(path);
    }
}

fn texture_from(ctx: &egui::Context, name: &str, image: &image::RgbaImage) -> egui::TextureHandle {
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Corta pelo pixel medido: em fonte proporcional a contagem de caracteres erra e esconde o fim útil.
fn truncate_w(p: &egui::Painter, s: &str, f: FontId, max_w: f32) -> String {
    if text_width_p(p, s, f.clone()) <= max_w {
        return s.to_owned();
    }
    let mut out = String::new();
    for ch in s.chars() {
        out.push(ch);
        if text_width_p(p, &out, f.clone()) + text_width_p(p, "…", f.clone()) > max_w {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

fn downloads_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    base.join("AniGUI")
}

/// Segundo clique do duplo clique numa pasta: a pasta já abriu no primeiro, então o
/// segundo cai na tela de carregamento e só o relógio diz que era duplo clique.
fn is_folder_double(elapsed: f64, any_click: bool) -> bool {
    any_click && elapsed > 0.02 && elapsed <= PLAY_CLICK_DELAY
}

/// Percorre a pasta na nuvem e devolve (subpastas, vídeos) relativo à raiz.
fn scan_folder(
    client: &anitsu::Client,
    root: &str,
    seen: &std::sync::atomic::AtomicUsize,
) -> Result<(Vec<String>, Vec<(String, String, i64)>), String> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut pending = vec![(root.to_owned(), String::new())];
    while let Some((path, rel)) = pending.pop() {
        let listing = client.list(&path).map_err(|e| e.to_string())?;
        for f in listing.files {
            let child_rel = if rel.is_empty() { f.name.clone() } else { format!("{rel}/{}", f.name) };
            let child = join_path(&path, &f.name);
            if f.is_directory {
                dirs.push(child_rel.clone());
                pending.push((child, child_rel));
            } else if is_downloadable(&f.name) {
                files.push((child, child_rel, f.size));
            }
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    // De cima para baixo, como a pasta aparece no AniGUI.
    files.sort_by(|a, b| natural_cmp(&a.1, &b.1));
    Ok((dirs, files))
}

fn centered(p: &egui::Painter, cx: f32, y: f32, msg: &str) {
    let w = text_width_p(p, msg, font(16.0, 400));
    text(p, pos2(cx - w / 2.0, y), msg, font(16.0, 400), MUTED());
}

/// Cartão de confirmação centrado: `Some(true)` confirmou, `Some(false)` cancelou.
fn confirm_card(ui: &mut egui::Ui, p: &egui::Painter, full: Rect, title: &str, body: &str, ok: &str) -> Option<bool> {
    p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
    let card = Rect::from_center_size(full.center(), vec2(480.0_f32.min(full.width() - 32.0), 208.0));
    draw_panel(p, card, RADIUS_CARD);
    text(p, pos2(card.left() + 24.0, card.top() + 22.0), title, font(18.0, 600), FOREGROUND());
    paragraph(
        p,
        pos2(card.left() + 24.0, card.top() + 54.0),
        card.width() - 48.0,
        body,
        font(13.0, 400),
        MUTED(),
    );
    let by = card.bottom() - 24.0 - 36.0;
    let cancel = Rect::from_min_size(pos2(card.right() - 24.0 - 200.0, by), vec2(96.0, 36.0));
    let accept = Rect::from_min_size(pos2(card.right() - 24.0 - 96.0, by), vec2(96.0, 36.0));
    if secondary_button(ui, p, cancel, ui.scope_id().with("conf-no"), "Cancelar", true, "Voltar").clicked() {
        return Some(false);
    }
    if primary_button(ui, p, accept, ui.scope_id().with("conf-yes"), ok, true, ok).clicked() {
        return Some(true);
    }
    None
}

fn gradient_rect(p: &egui::Painter, r: Rect, radius: u8, from: Color32, to: Color32) {
    let blend = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
    let mid = Color32::from_rgba_premultiplied(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
        255,
    );
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), from);
    mesh.colored_vertex(r.right_top(), mid);
    mesh.colored_vertex(r.right_bottom(), to);
    mesh.colored_vertex(r.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 3, 0);
    let shape = egui::Shape::mesh(mesh);
    let clip = p.clip_rect();
    p.with_clip_rect(clip.intersect(r)).add(shape);
    let _ = radius;
}

fn text(p: &egui::Painter, pos: Pos2, s: &str, f: FontId, color: Color32) -> f32 {
    let galley = p.layout_no_wrap(s.to_owned(), f, color);
    let w = galley.size().x;
    p.galley(pos, galley, color);
    w
}

fn explorer_entry_name(
    p: &egui::Painter,
    pos: Pos2,
    width: f32,
    entry: &FileInfo,
    file_font: FontId,
    color: Color32,
) {
    if entry.is_directory {
        const SIZE: f32 = 17.0;
        let format = egui::TextFormat {
            font_id: FontId::new(SIZE, egui::FontFamily::Name("bricolage-800".into())),
            color,
            extra_letter_spacing: -0.02 * SIZE,
            line_height: Some(1.2 * SIZE),
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::simple_format(entry.name.clone(), format);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
        p.galley(pos, p.layout_job(job), color);
    } else {
        let max_chars = (width / 8.5).max(10.0) as usize;
        text(p, pos, &truncate(&entry.name, max_chars), file_font, color);
    }
}

fn text_width_p(p: &egui::Painter, s: &str, f: FontId) -> f32 {
    p.layout_no_wrap(s.to_owned(), f, Color32::WHITE).size().x
}

/// Texto com quebra de linha; devolve a altura ocupada.
fn paragraph(p: &egui::Painter, pos: Pos2, width: f32, s: &str, f: FontId, color: Color32) -> f32 {
    let galley = p.layout(s.to_owned(), f, color, width);
    let h = galley.size().y;
    p.galley(pos, galley, color);
    h
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Mantém o framebuffer da janela 100% opaco desde o glClear (o padrão do eframe usa
        // alpha 180/255, o que pode vazar atrás da janela em compositores DWM/DXGI).
        BACKGROUND().to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll(ui.ctx());
        self.poll_catalog(ui.ctx());
        self.poll_mangas(ui.ctx());
        self.poll_covers(ui.ctx());
        self.poll_queue_end(ui.ctx());
        self.poll_scan(ui.ctx());
        self.flush_play_click(ui.ctx());
        self.check_folder_double(ui.ctx());
        self.pump_queue(ui.ctx());

        let now = ui.input(|i| i.time);
        if now >= self.queue_at {
            let active = self
                .jobs
                .lock()
                .map(|j| j.iter().any(|job| job.started || job.waiting || (job.pause.load(std::sync::atomic::Ordering::Relaxed) && job.error.is_none())))
                .unwrap_or(false);
            if active {
                self.save_queue();
                self.queue_at = now + 2.0;
            }
        }

        if matches!(self.phase, Phase::Ready)
            && !self.mangas_mode
            && !self.query.trim().is_empty()
            && self.query != self.last_query
            && ui.input(|i| i.time) >= self.search_at
            && self.rx.is_none()
        {
            self.last_query = self.query.clone();
            self.run_search(ui.ctx());
        }

        self.theme_transition.update(ui.ctx(), now);
        self.canvas(ui);
        if matches!(self.modal, Some(Modal::Settings)) {
            self.theme_transition.paint(ui, now);
        } else {
            self.theme_transition.finish(ui.ctx());
        }

        if let Some(left) = self.frames_left.as_mut() {
            let shot_at = std::env::var("ANIGUI_SHOT_AT")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(if self.demo { 120 } else { 240 });
            if *left == shot_at && !self.screenshot_sent {
                self.screenshot_sent = true;
                if std::env::var_os("ANIGUI_SCREENSHOT").is_some() {
                    let cb = egui::ScreenshotCallback::new(|img| {
                        if let Some(path) = std::env::var_os("ANIGUI_SCREENSHOT") {
                            let mut rgba = Vec::with_capacity(img.width() * img.height() * 4);
                            for px in &img.pixels {
                                rgba.extend_from_slice(&px.to_array());
                            }
                            let (w, h) = (img.width() as u32, img.height() as u32);
                            if let Err(e) = image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8) {
                                eprintln!("screenshot falhou: {e}");
                            }
                        }
                    });
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
                }
            }
            if *left == 0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                *left -= 1;
                ui.ctx().request_repaint();
            }
        }
    }
}

fn window_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../assets/anigui.png")).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData { rgba: img.into_raw(), width, height }))
}

fn columns_for_width(width: f32) -> usize {
    if width >= 1024.0 {
        3
    } else if width >= 640.0 {
        2
    } else {
        1
    }
}

/// Larguras mínimas de [nome, tamanho, modificado] ao arrastar a divisória.
const COL_MIN: [f32; 3] = [100.0, 64.0, 90.0];

/// Larguras efetivas da lista: o padrão proporcional de sempre, ou as arrastadas — nestas o
/// nome absorve o resize da janela para tamanho/modificado ficarem onde o usuário deixou.
/// shortcut: janela menor que a soma dos mínimos deixa estourar (o recorte corta, como hoje).
fn fit_table_cols(stored: Option<[f32; 3]>, inner_w: f32, check_w: f32, action_w: f32) -> [f32; 3] {
    let avail = (inner_w - check_w - action_w).max(0.0);
    let mut cols = stored.unwrap_or_else(|| {
        let size_w = (inner_w * 0.18).clamp(90.0, 187.0);
        let date_w = (inner_w * 0.22).clamp(110.0, 237.0);
        [(avail - size_w - date_w).max(120.0), size_w, date_w]
    });
    cols[0] = (avail - cols[1] - cols[2]).max(COL_MIN[0]);
    cols
}

/// Arrasta a divisória entre a coluna `idx` e a próxima, sem deixar nenhuma abaixo do mínimo.
fn drag_col(cols: [f32; 3], idx: usize, dx: f32) -> [f32; 3] {
    let applied = dx.clamp(-(cols[idx] - COL_MIN[idx]), cols[idx + 1] - COL_MIN[idx + 1]);
    let mut out = cols;
    out[idx] += applied;
    out[idx + 1] -= applied;
    out
}

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).cloned()
}

fn value_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str()
}

fn display_name(session: &Value) -> String {
    // `global_name` primeiro: no Discord atual é o nome de exibição. `full_name`/`name` do Supabase
    // guardam o @ (handle) e o handle com o `#0000` antigo, que o Discord aposentou em 2023.
    for path in [
        &["user", "user_metadata", "custom_claims", "global_name"][..],
        &["user", "identities", "0", "identity_data", "custom_claims", "global_name"][..],
        &["user", "user_metadata", "preferred_username"][..],
        &["user", "user_metadata", "full_name"][..],
        &["user", "user_metadata", "name"][..],
        &["user", "email"][..],
    ] {
        if let Some(v) = value_at(session, path) {
            // Sessão antiga pode trazer `nome#0000`: o discriminador não faz parte do nome.
            let v = v.split('#').next().unwrap_or(v).trim();
            if !v.is_empty() {
                return v.to_owned();
            }
        }
    }
    "Conta".to_owned()
}

fn avatar_url(session: &Value) -> Option<String> {
    for path in [
        &["user", "user_metadata", "avatar_url"][..],
        &["user", "user_metadata", "picture"][..],
        &["user", "identities", "0", "identity_data", "avatar_url"][..],
    ] {
        if let Some(v) = value_at(session, path) {
            if v.starts_with("https://") {
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn fetch_avatar(session: &Value) -> Option<Vec<u8>> {
    let url = avatar_url(session)?;
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("AniGUI/0.1")
        .build()
        .ok()?;
    let resp = http.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?.to_vec();
    (bytes.len() <= 2_000_000).then_some(bytes)
}

fn decode_cover(ctx: &egui::Context, bytes: &[u8], key: i64) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.thumbnail(300, 420).to_rgba8();
    let (w, h) = (img.width().max(1), img.height().max(1));
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture(format!("cover-{key}"), color, egui::TextureOptions::LINEAR))
}

fn decode_tex(ctx: &egui::Context, bytes: &[u8], name: &str) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(360, 540).to_rgba8();
    let (w, h) = (img.width().max(1), img.height().max(1));
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture(name.to_owned(), color, egui::TextureOptions::LINEAR))
}

/// Desenha preenchendo o retângulo sem esticar: corta o excesso da imagem (cover).
fn draw_cover(p: &egui::Painter, tex: &egui::TextureHandle, rect: Rect) {
    let size = tex.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let target = rect.width() / rect.height();
    let source = size.x / size.y;
    let uv = if source > target {
        let w = target / source;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = source / target;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    };
    p.image(tex.id(), rect, uv, WHITE());
}

/// `OPENFILENAMEW` do Win32, campo por campo (152 bytes em x64).
#[cfg(target_os = "windows")]
#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    hwnd_owner: *mut core::ffi::c_void,
    instance: *mut core::ffi::c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    def_ext: *const u16,
    custom_data: usize,
    hook: *mut core::ffi::c_void,
    template_name: *const u16,
    reserved: *mut core::ffi::c_void,
    reserved2: u32,
    flags_ex: u32,
}

/// Diálogo nativo de arquivo (comdlg32), sem dependência nova.
#[cfg(target_os = "windows")]
fn pick_image() -> Option<std::path::PathBuf> {
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    let filter: Vec<u16> = "Imagens\0*.png;*.jpg;*.jpeg\0Todos os arquivos\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "Escolher capa\0".encode_utf16().collect();
    let mut file = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        instance: std::ptr::null_mut(),
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: title.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        custom_data: 0,
        hook: std::ptr::null_mut(),
        template_name: std::ptr::null(),
        reserved: std::ptr::null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    // SAFETY: layout e ordem dos campos espelham OPENFILENAMEW; os buffers vivem até o retorno.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

#[cfg(target_os = "macos")]
fn pick_image() -> Option<std::path::PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Escolher capa" of type {"public.png","public.jpeg"})"#;
    let out = std::process::Command::new("osascript").args(["-e", script]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn pick_image() -> Option<std::path::PathBuf> {
    let zenity = std::process::Command::new("zenity")
        .args(["--file-selection", "--title=Escolher capa", "--file-filter=Imagens | *.png *.jpg *.jpeg"])
        .output();
    let out = match zenity {
        Ok(o) if o.status.success() => o,
        _ => std::process::Command::new("kdialog")
            .args(["--title", "Escolher capa", "--getopenfilename", "", "*.png *.jpg *.jpeg"])
            .output()
            .ok()?,
    };
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

fn decode_avatar(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut pixels = img.into_raw();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let dx = x as f32 - 31.5;
            let dy = y as f32 - 31.5;
            if dx * dx + dy * dy > 31.5 * 31.5 {
                pixels[((y * 64 + x) * 4 + 3) as usize] = 0;
            }
        }
    }
    let color = egui::ColorImage::from_rgba_unmultiplied([64, 64], &pixels);
    Some(ctx.load_texture("avatar", color, egui::TextureOptions::LINEAR))
}

fn refresh_cmd() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    match auth::refresh(&session) {
        Ok(new) => {
            if let Ok(text) = serde_json::to_string(&new) {
                let _ = vault::save(&text);
            }
            match session_client(new) {
                Ok((_, client)) => match client.list("") {
                    Ok(l) => println!("REFRESH_OK folders={} files={}", l.files.iter().filter(|f| f.is_directory).count(), l.files.iter().filter(|f| !f.is_directory).count()),
                    Err(e) => println!("REFRESH_OK_LIST_ERRO={e}"),
                },
                Err(e) => println!("REFRESH_SESSAO_ERRO={e}"),
            }
        }
        Err(e) => {
            eprintln!("FALHOU refresh: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn session_or_exit() -> (Value, anitsu::Client) {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    }
}

fn find_cmd(q: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
    match client.search(&q) {
        Ok(s) => {
            for r in s.results {
                println!("{}\t{}\t{}", r.kind, r.name, r.path);
            }
        }
        Err(e) => {
            eprintln!("FALHOU busca: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn ls_cmd(path: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
    match client.list(&path) {
        Ok(l) => {
            for f in l.files.iter() {
                println!(
                    "{}\t{}\t{}",
                    if f.is_directory { "D" } else { "F" },
                    f.size,
                    f.name
                );
            }
        }
        Err(e) => {
            eprintln!("FALHOU listagem: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn dl_cmd(path: String, resume: bool, stop_at: Option<u64>, ranges: u32) -> eframe::Result<()> {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let (_, client) = session_or_exit();
    let name = path.rsplit('/').next().unwrap_or("arquivo");
    let dir = std::env::temp_dir().join("anigui-dl-test");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(name);
    if !resume {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(format!("{}.part", dest.display()));
        anitsu::clear_parallel_parts(&dest);
    }
    println!("DEST={} ranges={ranges} resume={resume}", dest.display());

    let cancel = AtomicBool::new(false);
    let done_now = AtomicU64::new(0);
    let pct_last = AtomicU64::new(0);
    let mut report = |done: u64, total: u64| {
        done_now.store(done, Ordering::Relaxed);
        if let Some(limit) = stop_at {
            if done >= limit {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let pct = if total == 0 { 0 } else { done * 100 / total };
        if pct >= pct_last.load(Ordering::Relaxed) + 5 {
            pct_last.store(pct, Ordering::Relaxed);
            println!("{pct}% {done}/{total}");
        }
    };
    let started = std::time::Instant::now();
    let pause = AtomicBool::new(false);
    let mut result: Result<u64, anitsu::Error>;
    if ranges > 1 {
        let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
        result = client.download_parallel(&path, &dest, ranges, cb, &cancel, &pause);
        if matches!(result, Err(anitsu::Error::RangeIgnored)) {
            anitsu::clear_parallel_parts(&dest);
            result = client.download(&path, &dest, &mut report, &cancel, &pause);
        }
    } else {
        result = client.download(&path, &dest, &mut report, &cancel, &pause);
    }
    match result {
        Ok(bytes) => {
            let secs = started.elapsed().as_secs_f32().max(0.001);
            println!(
                "DL_OK bytes={bytes} segundos={secs:.1} MBps={:.1} arquivo={}",
                bytes as f32 / 1_048_576.0 / secs,
                dest.display()
            );
        }
        Err(anitsu::Error::Cancelled) => {
            println!("CANCELLED bytes={} arquivo={}", done_now.load(Ordering::Relaxed), dest.display());
        }
        Err(e) => {
            eprintln!("FALHOU download: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

/// Verificação ao vivo usando a sessão do cofre: listagem, subpasta e probe de download.
fn live_data() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("ROOT_OK folders={folders} files={} path={:?}", l.files.len() - folders, l.path);
        }
        Err(e) => {
            eprintln!("FALHOU root: {e}");
            std::process::exit(1);
        }
    }
    match client.list("Animes") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("SUBDIR_OK path={:?} folders={folders} files={}", l.path, l.files.len() - folders);
        }
        Err(e) => eprintln!("FALHOU subdir: {e}"),
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    match client.probe("AniGUI (Downloader Oficial)/AniGUI-v3.4.1.7z") {
        Ok(p) => println!("PROBE_OK total={} partial={}", p.total, p.partial),
        Err(e) => eprintln!("FALHOU probe: {e}"),
    }
    Ok(())
}

/// Smoke de rede sem sessão: contrato publicado e exigência de autenticação.
fn net_check() -> eframe::Result<()> {
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("AniGUI/0.1")
        .build()
        .expect("cliente");
    match http.get(format!("{}/api/openapi.json", config::nuvem_url())).send() {
        Ok(r) => {
            let status = r.status().as_u16();
            let body: Value = r.json().unwrap_or(Value::Null);
            let paths = body["paths"].as_object().map(|p| p.len()).unwrap_or(0);
            println!("OPENAPI status={status} paths={paths}");
        }
        Err(e) => println!("OPENAPI erro={e}"),
    }
    match http.get(format!("{}/api/files", config::nuvem_url())).send() {
        Ok(r) => println!("FILES_SEM_COOKIE status={}", r.status().as_u16()),
        Err(e) => println!("FILES_SEM_COOKIE erro={e}"),
    }
    Ok(())
}

/// Verificação ao vivo: login PKCE, listagem e busca. Não imprime tokens nem nomes do acervo.
fn live_check() -> eframe::Result<()> {
    use std::io::Write;
    let session = match auth::login_with_opener(|url| {
        println!("AUTH_URL={url}");
        let _ = std::io::stdout().flush();
        Ok(())
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FALHOU login: {e}");
            std::process::exit(1);
        }
    };
    if let Ok(text) = serde_json::to_string(&session) {
        match vault::save(&text) {
            Ok(()) => println!("VAULT_OK"),
            Err(e) => println!("VAULT_ERRO={e}"),
        }
    }
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!("LIST_OK folders={folders} files={} path={:?}", l.files.len() - folders, l.path);
        }
        Err(e) => {
            eprintln!("FALHOU list: {e}");
            std::process::exit(1);
        }
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--refresh") {
        return refresh_cmd();
    }
    if let Some(q) = arg_value(&args, "--find") {
        return find_cmd(q);
    }
    if let Some(p) = arg_value(&args, "--ls") {
        return ls_cmd(p);
    }
    if let Some(p) = arg_value(&args, "--dl") {
        let resume = args.iter().any(|a| a == "--resume");
        let stop_at = arg_value(&args, "--stop-at").and_then(|v| v.parse::<u64>().ok());
        let ranges = arg_value(&args, "--ranges").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
        return dl_cmd(p, resume, stop_at, ranges);
    }
    if args.iter().any(|a| a == "--live-data") {
        return live_data();
    }
    if args.iter().any(|a| a == "--net-check") {
        return net_check();
    }
    if args.iter().any(|a| a == "--catalog") {
        let mut report = |done: usize, total: usize| println!("CATALOG {done}/{total}");
        match catalog::fetch(&mut report) {
            Ok(entries) => println!("CATALOG_OK n={}", entries.len()),
            Err(e) => {
                eprintln!("FALHOU catálogo: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--mangas") {
        let mut report = |done: usize, total: usize| println!("MANGAS {done}/{total}");
        match manga::fetch(&mut report) {
            Ok(entries) => {
                println!("MANGAS_OK n={}", entries.len());
                for entry in entries.iter().take(3) {
                    println!("{}\t{}\t{}\t{:?}", entry.title, entry.year.unwrap_or(0), entry.episodes.unwrap_or(0), entry.folder());
                }
            }
            Err(e) => {
                eprintln!("FALHOU mangás: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--login-live") {
        return live_check();
    }
    let smoke = args.iter().any(|a| a == "--smoke");
    let demo = args.iter().any(|a| a == "--demo");
    let view = if args.iter().any(|a| a == "--list") { View::List } else { View::Grid };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1296.0, 886.0])
        .with_min_inner_size([720.0, 560.0])
        .with_title("AniGUI");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "AniGUI",
        options,
        Box::new(move |cc| {
            let frames = std::env::var("ANIGUI_SHOT_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(if demo { 180 } else { 420 });
            Ok(Box::new(App::new(cc, smoke.then_some(frames), view, demo)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aviso_de_estrela_cabe_no_canto_do_explorador() {
        let panel = Rect::from_min_size(pos2(16.0, 16.0), vec2(1000.0, 560.0));
        let card = notice_rect(panel, notice_top(panel), STAR_NOTICE_H);
        assert_eq!(card.top(), panel.top() + 60.0 + 44.0 + 12.0, "abaixo do cabeçalho e da fileira de títulos");
        assert_eq!(card.right(), panel.right() - 16.0);
        assert_eq!(card.width(), STAR_NOTICE_W);

        let (close, star) = star_notice_buttons(card);
        assert!(close.left() >= card.left() && star.right() <= card.right());
        assert!(star.left() >= close.right(), "os botões não se sobrepõem");
        assert!(close.bottom() <= card.bottom(), "os botões ficam dentro do card");
        assert!(close.top() > card.top() + 46.0, "abaixo do texto");

        // Janela estreita: o cabeçalho dobra para 100 e o card acompanha, sem sair do painel.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 400.0));
        assert_eq!(notice_top(narrow), 100.0 + 44.0 + 12.0);
        let card = notice_rect(narrow, notice_top(narrow), STAR_NOTICE_H);
        assert_eq!(card.right(), narrow.right() - 16.0);
        assert!(card.width() >= 220.0 && card.width() < STAR_NOTICE_W);
    }

    #[test]
    fn aviso_do_acervo_cabe_abaixo_do_da_estrela() {
        let panel = Rect::from_min_size(pos2(16.0, 16.0), vec2(1000.0, 560.0));
        let star = notice_rect(panel, notice_top(panel), STAR_NOTICE_H);
        let top = star.bottom() + NOTICE_GAP;
        let card = notice_rect(panel, top, ACERVO_NOTICE_H);
        assert_eq!(card.left(), star.left(), "mesma coluna");
        assert!(card.top() >= star.bottom(), "um embaixo do outro, sem encostar");

        let button = acervo_notice_button(card);
        assert!(button.left() >= card.left() && button.right() <= card.right());
        assert!(button.bottom() <= card.bottom());
        // Duas linhas de texto com 14 px cada caem acima do botão.
        assert!(card.top() + 30.0 + 14.0 + 14.0 <= button.top(), "texto não encosta no botão");
    }

    #[test]
    fn aviso_do_acervo_volta_depois_do_periodo() {
        let now = 1_000_000_000_i64; // data fixa: 14 dias em segundos é o que importa
        let day = 86_400;
        // Nunca dispensado: aparece na primeira abertura.
        assert!(acervo_notice_due(0, "fortnight", now));
        // Uma semana depois do clique, com o período de uma semana, volta; um segundo antes, não.
        assert!(!acervo_notice_due(now - 7 * day + 1, "week", now));
        assert!(acervo_notice_due(now - 7 * day, "week", now));
        // Duas semanas (padrão).
        assert!(!acervo_notice_due(now - 14 * day + 1, "fortnight", now));
        assert!(acervo_notice_due(now - 14 * day, "fortnight", now));
        // Um mês.
        assert!(!acervo_notice_due(now - 30 * day + 1, "month", now));
        assert!(acervo_notice_due(now - 30 * day, "month", now));
        // Valor estranho cai no padrão de duas semanas.
        assert_eq!(acervo_notice_period_secs("nada"), 14 * day);
    }

    #[test]
    fn barra_do_player_segue_as_medidas_do_player_de_referencia() {
        // Player de 1889x816: barra de 116 px, margem de 20 px, tempos de 100 px e trilho entre eles.
        let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(1889.0, 816.0)));
        assert_eq!(g.bar.top(), 700.0);
        assert_eq!(g.row.top(), 720.0);
        assert_eq!(g.row.left(), 20.0);
        assert_eq!(g.row.width(), 1849.0);
        assert_eq!(g.time_l.left(), 20.0);
        assert_eq!(g.time_l.width(), 100.0);
        assert!((g.track.left() - 130.0).abs() < 0.01);
        assert!((g.track.width() - 1629.0).abs() < 0.01);
        assert!((g.track.center().y - 780.5).abs() < 0.01);
        assert!((g.time_r.right() - 1869.0).abs() < 0.01);
        assert!((g.time_r.left() - 1769.0).abs() < 0.01);
    }

    #[test]
    fn barra_do_player_cabe_em_janela_pequena() {
        let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 236.0)));
        assert!(g.track.width() > 0.0);
        assert!(g.track.left() >= g.time_l.right());
        assert!(g.track.right() <= g.time_r.left());
        assert!(g.track.top() >= g.bar.top() && g.track.bottom() <= g.bar.bottom());
    }

    #[test]
    fn volume_por_setas_segue_o_spec_e_para_nas_pontas() {
        assert_eq!(VOLUME_TAP, 5.0);
        assert_eq!(VOLUME_HOLD, 10.0);
        assert_eq!(volume_after(50.0, VOLUME_TAP), 55.0);
        assert_eq!(volume_after(100.0, VOLUME_TAP), 100.0);
        assert_eq!(volume_after(3.0, -VOLUME_HOLD), 0.0);
    }

    #[test]
    fn painel_do_volume_fica_inteiro_acima_do_icone() {
        let icon = Rect::from_min_size(pos2(100.0, 500.0), vec2(44.0, 44.0));
        let panel = volume_panel_rect(icon);
        assert_eq!(panel.width(), 44.0);
        assert_eq!(panel.height(), 100.0);
        assert_eq!(panel.bottom(), icon.top() - 8.0);
        assert_eq!(panel.center().x, icon.center().x);
        // O mouse sobre o painel (e não sobre o ícone) mantém o controle aberto.
        assert!(panel.contains(pos2(icon.center().x, panel.center().y)));
    }

    #[test]
    fn setas_de_volume_5_no_toque_e_10_segurando() {
        let mut k = VolumeKeys::default();
        // Toque: 5% e solta.
        assert_eq!(k.step(1.0, true, 10.0, 70.0), Some(75.0));
        assert_eq!(k.step(0.0, false, 10.1, 75.0), None);
        assert_eq!(k.pressed_at, 0.0);
        // Segurando: nada até 1 s; depois 10% a cada 0,25 s.
        let mut k = VolumeKeys::default();
        assert_eq!(k.step(-1.0, true, 20.0, 70.0), Some(65.0));
        assert_eq!(k.step(0.0, true, 20.9, 65.0), None);
        assert_eq!(k.step(0.0, true, 21.0, 65.0), Some(55.0));
        assert_eq!(k.step(0.0, true, 21.2, 55.0), None);
        assert_eq!(k.step(0.0, true, 21.25, 55.0), Some(45.0));
        // Na ponta, o volume para em 0 e em 100.
        let mut k = VolumeKeys::default();
        assert_eq!(k.step(-1.0, true, 30.0, 2.0), Some(0.0));
        let mut k = VolumeKeys::default();
        assert_eq!(k.step(1.0, true, 30.0, 99.0), Some(100.0));
    }
    #[test]
    fn capitulos_de_abertura_e_encerramento_sao_reconhecidos() {
        for t in ["Opening", "OP 1", "Abertura", "Intro", "opening theme", "オープニング"] {
            assert_eq!(skip_kind(t), Some(SkipKind::Opening), "{t}");
        }
        for t in ["Ending", "ED 2", "Encerramento", "Créditos", "Outro", "ending song", "エンディング"] {
            assert_eq!(skip_kind(t), Some(SkipKind::Ending), "{t}");
        }
        for t in ["Chapter 01", "Prologo", "Preview", "Next Episode"] {
            assert_eq!(skip_kind(t), None, "{t}");
        }
    }

    #[test]
    fn botao_de_pular_so_aparece_dentro_do_capitulo() {
        let chapters = [
            player::Chapter { title: "Abertura".to_owned(), start: 60.0 },
            player::Chapter { title: "Capítulo 1".to_owned(), start: 150.0 },
            player::Chapter { title: "Encerramento".to_owned(), start: 1400.0 },
        ];
        assert_eq!(skip_chapter_at(&chapters, 1500.0, 30.0), None);
        assert_eq!(skip_chapter_at(&chapters, 1500.0, 61.0), Some((SkipKind::Opening, 150.0)));
        assert_eq!(skip_chapter_at(&chapters, 1500.0, 150.0), None);
        // O encerramento é o último capítulo: pular leva ao fim do arquivo.
        assert_eq!(skip_chapter_at(&chapters, 1500.0, 1401.0), Some((SkipKind::Ending, 1500.0)));
        assert_eq!(skip_chapter_at(&chapters, 1500.0, 1500.0), None);
    }

    #[test]
    fn posicao_das_legendas_acompanha_a_altura_do_video() {
        // 618,8 px de vídeo (o player na janela) pede ~85%; 1080 px pede ~93,5%.
        assert!((84.0..=86.0).contains(&sub_pos_for(618.8)));
        assert!((93.0..=94.5).contains(&sub_pos_for(1080.0)));
        // Vídeo muito baixo não empurra a legenda para fora do topo.
        assert_eq!(sub_pos_for(100.0), 50.0);
    }

    #[test]
    fn table_cols_drag_respects_minimums_and_keeps_total() {
        let cols = [300.0, 150.0, 180.0];
        assert_eq!(drag_col(cols, 0, 50.0), [350.0, 100.0, 180.0]);
        assert_eq!(drag_col(cols, 0, -1000.0), [COL_MIN[0], 150.0 + 300.0 - COL_MIN[0], 180.0]);
        assert_eq!(drag_col(cols, 1, 1000.0), [300.0, 150.0 + 180.0 - COL_MIN[2], COL_MIN[2]]);
        // Sem arrastar vale o proporcional de antes; arrastando, o nome absorve o resize.
        let fit = fit_table_cols(None, 1000.0, 48.0, 72.0);
        assert_eq!(fit.iter().sum::<f32>(), 880.0);
        assert_eq!(fit_table_cols(Some(cols), 900.0, 48.0, 72.0), [450.0, 150.0, 180.0]);
    }

    #[test]
    fn grid_columns_follow_measured_breakpoints() {        assert_eq!(columns_for_width(600.0), 1);
        assert_eq!(columns_for_width(639.9), 1);
        assert_eq!(columns_for_width(640.0), 2);
        assert_eq!(columns_for_width(1023.9), 2);
        assert_eq!(columns_for_width(1024.0), 3);
    }

    #[test]
    fn joins_remote_paths_without_double_slash() {
        assert_eq!(join_path("", "Animes"), "Animes");
        assert_eq!(join_path("Animes", "Naruto"), "Animes/Naruto");
    }

    #[test]
    fn formats_dates_and_sizes() {
        assert_eq!(format_date("2026-09-15T20:35:28.302036"), "Sep 15, 2026");
        assert_eq!(format_date("lixo"), "lixo");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(52_921_308), "50 MB");
        assert_eq!(format_size(1_048_576), "1.0 MB");
    }

    #[test]
    fn natural_order_puts_episode_2_before_10() {
        let mut names = vec!["Ep 10.mkv", "Ep 2.mkv", "ep 1.mkv", "Ep 2 (2).mkv"];
        names.sort_by(|a, b| natural_cmp(a, b));
        // O espaço ordena antes do ponto, então a variação "(2)" vem logo depois do episódio 2.
        assert_eq!(names, ["ep 1.mkv", "Ep 2 (2).mkv", "Ep 2.mkv", "Ep 10.mkv"]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn openfilenamew_matches_win32_layout() {
        // Layout errado aqui faz GetOpenFileNameW falhar na hora (CDERR_STRUCTSIZE).
        assert_eq!(std::mem::size_of::<OpenFileNameW>(), 152);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, custom_data), 112);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, hook), 120);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, template_name), 128);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved), 136);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, reserved2), 144);
        assert_eq!(std::mem::offset_of!(OpenFileNameW, flags_ex), 148);
    }

    #[test]
    fn download_names_cannot_escape_or_break_windows() {
        assert_eq!(safe_name("Anime * 01.mkv"), "Anime _ 01.mkv");
        assert_eq!(safe_name("../../evil.mkv"), "evil.mkv");
        assert_eq!(safe_name("C:\\Users\\x\\video.mkv"), "video.mkv");
        assert_eq!(safe_name("CON"), "_CON");
        assert_eq!(safe_name("nul.mkv"), "_nul.mkv");
        assert_eq!(safe_name("ponto. "), "ponto");
        assert_eq!(safe_name("   "), "arquivo");
        assert_eq!(safe_name(".."), "arquivo");
        assert_eq!(safe_name("a<b>c:d\"e|f?g*h.mkv"), "a_b_c_d_e_f_g_h.mkv");
        let long = safe_name(&format!("{}.mkv", "a".repeat(400)));
        assert!(long.ends_with(".mkv") && long.chars().count() <= 150, "{long}");
    }

    #[test]
    fn folder_download_paths_stay_inside_the_download_dir() {
        assert_eq!(local_rel("Anime/01.mkv"), std::path::PathBuf::from("Anime").join("01.mkv"));
        assert_eq!(local_rel("Anime eps/01 a.mkv"), std::path::PathBuf::from("Anime eps").join("01 a.mkv"));
        // `..`, caminhos absolutos e separadores alternativos não escapam da pasta.
        for evil in ["../../etc/passwd", "..\\..\\x.mkv", "C:/Windows/x.mkv", "a/../../b.mkv", "//servidor/share"] {
            let rel = local_rel(evil);
            assert!(
                rel.components().all(|c| matches!(c, std::path::Component::Normal(_))),
                "{evil} virou {rel:?}"
            );
            assert!(!rel.is_absolute(), "{evil} virou {rel:?}");
        }
        assert_eq!(local_rel("Anime/*:?.mkv"), std::path::PathBuf::from("Anime").join("___.mkv"));
    }

    #[test]
    fn downloads_follow_the_chosen_layout() {
        let path = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>();
        let file = "Animes/Letra N/Naruto/Temporada 1/[Grupo] Naruto/01.mkv";
        let season = "Animes/Letra N/Naruto/Temporada 1";
        assert_eq!(Layout::Anime.file_dir(file), path(&["Naruto"]));
        assert_eq!(Layout::Anime.folder_dir(season), path(&["Naruto"]));
        assert_eq!(Layout::Acervo.file_dir(file), path(&["Naruto", "Temporada 1", "[Grupo] Naruto"]));
        assert_eq!(Layout::Acervo.folder_dir(season), path(&["Naruto", "Temporada 1"]));
        assert_eq!(Layout::Flat.file_dir(file), path(&[]));
        assert_eq!(Layout::Flat.folder_dir(season), path(&["Temporada 1"]));
        // Fora do índice por letra vale a última pasta; na raiz não há subpasta.
        assert_eq!(Layout::Anime.file_dir("Filmes/Akira/Akira.mkv"), path(&["Akira"]));
        assert_eq!(Layout::Anime.folder_dir("Animes/Letra N"), path(&["Letra N"]));
        assert_eq!(Layout::Anime.file_dir("solto.mkv"), path(&[]));
        // Nome inválido no Windows é limpo e `..` não escapa.
        assert_eq!(Layout::Anime.folder_dir("Animes/Letra R/Re:Zero"), path(&["Re_Zero"]));
        assert_eq!(Layout::Acervo.folder_dir("Animes/Letra R/../../x"), path(&["x"]));
    }

    #[test]
    fn seasons_sharing_the_anime_folder_do_not_skip_same_name_episodes() {
        let dir = std::env::temp_dir().join(format!("anigui-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let anime = dir.join("Naruto");
        std::fs::create_dir_all(&anime).unwrap();
        // Temporada 1 já baixada, com 3 bytes.
        std::fs::write(anime.join("01.mkv"), b"abc").unwrap();

        let root = "Animes/Letra N/Naruto";
        let plan = || vec![
            (format!("{root}/T1/01.mkv"), "T1/01.mkv".to_owned(), 3),
            (format!("{root}/T2/01.mkv"), "T2/01.mkv".to_owned(), 5),
        ];
        let mut jobs = Vec::new();
        enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
        assert_eq!(jobs.len(), 1, "só o que falta");
        assert_eq!(jobs[0].remote, format!("{root}/T2/01.mkv"));
        assert_eq!(jobs[0].dest, anime.join("01 (1).mkv"));

        // Com as duas no disco, baixar de novo não repete nada.
        std::fs::write(anime.join("01 (1).mkv"), b"abcde").unwrap();
        let mut jobs = Vec::new();
        enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
        assert!(jobs.is_empty());

        // No modo do acervo cada temporada tem a própria pasta.
        enqueue_plan_files(&mut jobs, &dir, Layout::Acervo, root, plan());
        assert_eq!(jobs[0].dest, anime.join("T1").join("01.mkv"));
        assert_eq!(jobs[1].dest, anime.join("T2").join("01.mkv"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_click_right_after_opening_a_folder_asks_to_download_it() {
        assert!(is_folder_double(0.16, true));
        assert!(!is_folder_double(0.16, false));
        // O clique que abriu a pasta chega junto: não pode virar confirmação.
        assert!(!is_folder_double(0.0, true));
        assert!(!is_folder_double(0.5, true), "fora da janela do duplo clique");
    }

    #[test]
    fn only_video_extensions_enter_a_playlist_folder() {
        assert!(is_video("01.mkv"));
        assert!(is_video("02.MP4"));
        assert!(!is_video("legenda.srt"));
        assert!(!is_video("sem-extensao"));
        assert_eq!(anime_of("Animes/B/Naruto/01.mkv").as_deref(), Some("Animes/B/Naruto"));
        assert_eq!(anime_of("solto.mkv"), None);
    }

    #[test]
    fn player_only_takes_video_and_audio() {
        assert!(is_media("01 - Dive.mp3"));
        assert!(is_media("ost.flac"));
        assert!(is_media("ep.mkv"));
        // Mangá não tem leitor: não pode cair no mpv (que abria lixo de dentro do zip).
        assert!(!is_media("Vol. 11 Ch. 106.cbz"));
        assert!(!is_media("capitulo.pdf"));
        assert!(!is_media("volume.epub"));
        assert_eq!(ext_of("Ep 01.MKV"), "mkv");
        assert_eq!(ext_of("sem-extensao"), "sem-extensao");
    }

    #[test]
    fn folder_download_takes_media_and_chapters_only() {
        assert!(is_downloadable("01.mkv"));
        assert!(is_downloadable("01 - Dive.mp3"));
        assert!(is_downloadable("Vol. 11 Ch. 106.cbz"));
        // O acervo de mangá é quase todo .rar: sem isto "Baixar a pasta" baixava zero.
        assert!(is_downloadable("[Chrono] Abara - Volume 01.rar"));
        assert!(is_downloadable("Sakura CardCaptor - Volume 01.cbr"));
        assert!(!is_downloadable("legenda.srt"));
        assert!(!is_downloadable("capa.jpg"));
        assert!(!is_downloadable("ANIMAX037.pdf"));
    }

    #[test]
    fn sessao_salva_sem_refresh_token_pede_login() {
        // Sem isso o app ficava no "Tentar de novo" para sempre com um vault quebrado.
        match session_client(serde_json::json!({ "access_token": "a" })) {
            Err(Failure::Session(_)) => {}
            Err(Failure::Other(e)) => panic!("deveria pedir login, veio erro de rede: {e}"),
            Ok(_) => panic!("sessão sem refresh_token não deveria montar cliente"),
        }
    }

    #[test]
    fn server_noise_goes_after_the_hits_that_match() {
        let mk = |name: &str, path: &str| anitsu::SearchResult {
            name: name.to_owned(),
            path: path.to_owned(),
            kind: "anime".to_owned(),
        };
        let results = vec![
            mk("Radiant", "Animes/Letra R/Radiant"),
            mk("Re-Zero kara Hajimeru", "Animes/Letra R/Re-Zero"),
            mk("Ragnastrike Angels", "Animes/Letra R/Ragnastrike Angels"),
        ];
        let (matched, others) = split_hits(&results, "re:zero");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].name, "Re-Zero kara Hajimeru");
        assert_eq!(others.len(), 2);
        assert_eq!(others[0].name, "Radiant", "ordem do servidor é mantida");
    }

    #[test]
    fn historico_volta_e_avanca_entre_pastas_playlist_e_catalogo() {
        let root = Spot::Folder(String::new());
        let mut h = History::new(root.clone());
        assert!(!h.can_back(), "tela inicial não tem para onde voltar");
        assert!(!h.can_forward());

        h.push(root.clone());
        assert!(!h.can_back(), "entrar de novo na mesma tela não cria passo");

        h.push(Spot::Playlist(7));
        h.push(Spot::Catalog);
        assert!(h.can_back());
        assert_eq!(h.back(), Some(Spot::Playlist(7)));
        assert_eq!(h.back(), Some(root.clone()));
        assert_eq!(h.back(), None, "não passa do começo");

        assert!(h.can_forward());
        assert_eq!(h.forward(), Some(Spot::Playlist(7)));
        assert_eq!(h.forward(), Some(Spot::Catalog));
        assert_eq!(h.forward(), None, "não passa do fim");
    }

    #[test]
    fn historico_corta_o_futuro_ao_abrir_outra_tela() {
        let mut h = History::new(Spot::Folder("Animes".to_owned()));
        h.push(Spot::Playlist(1));
        h.push(Spot::Search("naruto".to_owned()));
        h.back();
        h.back();
        assert!(h.can_forward());

        h.push(Spot::Catalog);
        assert!(!h.can_forward(), "navegar descarta o que estava à frente");
        assert_eq!(h.back(), Some(Spot::Folder("Animes".to_owned())));
        assert_eq!(h.forward(), Some(Spot::Catalog));
    }

    #[test]
    fn simultaneous_same_name_downloads_get_distinct_dests_and_skip_active_duplicate() {
        let dir = std::env::temp_dir().join(format!("anigui-dest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut jobs = Vec::new();
        assert!(enqueue_download(&mut jobs, &dir, Layout::Anime, "A/OVA/01.mkv".into(), "01.mkv".into(), 100));
        assert!(enqueue_download(&mut jobs, &dir, Layout::Anime, "B/OVA/01.mkv".into(), "01.mkv".into(), 100));
        // Duplicata exata ativa do mesmo remote é ignorada.
        assert!(!enqueue_download(&mut jobs, &dir, Layout::Anime, "A/OVA/01.mkv".into(), "01.mkv".into(), 100));
        assert_eq!(jobs.len(), 2);
        let ova = dir.join("OVA");
        assert_eq!(jobs[0].dest, ova.join("01.mkv"));
        assert_eq!(jobs[1].dest, ova.join("01 (1).mkv"));

        // Parcial órfão no disco também reserva o destino para não misturar bytes.
        std::fs::create_dir_all(&ova).unwrap();
        std::fs::write(ova.join("01 (2).mkv.part"), b"orphan").unwrap();
        assert!(enqueue_download(&mut jobs, &dir, Layout::Anime, "C/OVA/01.mkv".into(), "01.mkv".into(), 100));
        assert_eq!(jobs[2].dest, ova.join("01 (3).mkv"));

        #[cfg(target_os = "windows")]
        {
            assert!(enqueue_download(&mut jobs, &dir, Layout::Anime, "D/OVA/01.MKV".into(), "01.MKV".into(), 100));
            assert_eq!(jobs[3].dest, ova.join("01 (4).MKV"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_plan_and_loaded_queue_avoid_destination_collisions() {
        let dir = std::env::temp_dir().join(format!("anigui-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = dir.join("OVA");
        std::fs::create_dir_all(&base).unwrap();

        let mut jobs = Vec::new();
        enqueue_plan_files(&mut jobs, &dir, Layout::Flat, "Animes/OVA", vec![("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100)]);
        enqueue_plan_files(&mut jobs, &dir, Layout::Flat, "Animes/OVA", vec![
            ("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100),
            ("Desenhos/OVA/01.mkv".into(), "01.mkv".into(), 100),
        ]);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].dest, base.join("01.mkv"));
        assert_eq!(jobs[1].dest, base.join("01 (1).mkv"));

        let loaded = dedup_loaded_queue(
            &dir,
            Layout::Anime,
            vec![
                QueueItem { name: "01.mkv".into(), remote: "A/OVA/01.mkv".into(), dest: "/outro/01.mkv".into(), done: 0, total: 10 },
                QueueItem { name: "01.mkv".into(), remote: "B/OVA/01.mkv".into(), dest: "/outro/01.mkv".into(), done: 0, total: 10 },
            ],
        );
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].dest, base.join("01.mkv"));
        assert_eq!(loaded[1].dest, base.join("01 (1).mkv"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clearing_done_jobs_preserves_progress_and_completion_by_job_id() {
        let mut jobs = vec![
            new_job("A".into(), "A.mkv".into(), "A.mkv".into(), 10),
            new_job("B".into(), "B.mkv".into(), "B.mkv".into(), 100),
            new_job("C".into(), "C.mkv".into(), "C.mkv".into(), 100),
        ];
        jobs[0].finished = true;
        jobs[1].started = true;
        jobs[1].waiting = false;
        let b_id = jobs[1].id;
        let c_id = jobs[2].id;

        clear_done_jobs(&mut jobs);
        assert_eq!(jobs.len(), 2);

        apply_job_progress(&mut jobs, b_id, 26, 100);
        assert_eq!(jobs[0].id, b_id);
        assert_eq!(jobs[0].done, 26);
        assert_eq!(jobs[1].id, c_id);
        assert_eq!(jobs[1].done, 0);

        finish_job(&mut jobs, b_id, Ok(()));
        assert!(jobs[0].finished);
        assert!(!jobs[0].started);
        assert_eq!(jobs[0].done, 100);
        assert!(!jobs[1].finished);
        assert_eq!(jobs[1].done, 0);
    }

    #[test]
    fn reader_keys_and_click_halves_follow_the_reading_mode() {
        use egui::Key;
        // LTR: seta direita avança, esquerda volta.
        assert_eq!(reader_nav_for_key(ReaderMode::Ltr, Key::ArrowRight), Some(ReaderNav::Next));
        assert_eq!(reader_nav_for_key(ReaderMode::Ltr, Key::ArrowLeft), Some(ReaderNav::Prev));
        // RTL: espelhado.
        assert_eq!(reader_nav_for_key(ReaderMode::Rtl, Key::ArrowRight), Some(ReaderNav::Prev));
        assert_eq!(reader_nav_for_key(ReaderMode::Rtl, Key::ArrowLeft), Some(ReaderNav::Next));
        for mode in [ReaderMode::Ltr, ReaderMode::Rtl] {
            // O que não é seta não muda com o modo.
            assert_eq!(reader_nav_for_key(mode, Key::Space), Some(ReaderNav::Next));
            assert_eq!(reader_nav_for_key(mode, Key::PageDown), Some(ReaderNav::Next));
            assert_eq!(reader_nav_for_key(mode, Key::PageUp), Some(ReaderNav::Prev));
            assert_eq!(reader_nav_for_key(mode, Key::Home), Some(ReaderNav::First));
            assert_eq!(reader_nav_for_key(mode, Key::End), Some(ReaderNav::Last));
            assert_eq!(reader_nav_for_key(mode, Key::F), None);
        }
        // Contínuo: leitura vertical, nada de espelhar; as quatro setas navegam.
        assert_eq!(reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowDown), Some(ReaderNav::Next));
        assert_eq!(reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowUp), Some(ReaderNav::Prev));
        assert_eq!(reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowRight), Some(ReaderNav::Next));
        assert_eq!(reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowLeft), Some(ReaderNav::Prev));
        assert_eq!(reader_nav_for_key(ReaderMode::Webtoon, Key::Space), Some(ReaderNav::Next));
        // Clique: em RTL a metade esquerda avança.
        assert_eq!(reader_half_nav(ReaderMode::Ltr, true), ReaderNav::Prev);
        assert_eq!(reader_half_nav(ReaderMode::Ltr, false), ReaderNav::Next);
        assert_eq!(reader_half_nav(ReaderMode::Rtl, true), ReaderNav::Next);
        assert_eq!(reader_half_nav(ReaderMode::Rtl, false), ReaderNav::Prev);
    }

    #[test]
    fn zoom_steps_are_rounded_and_clamped() {
        assert_eq!(reader_zoom_step(1.0, ZOOM_STEP), 1.15);
        assert_eq!(reader_zoom_step(1.15, ZOOM_STEP), 1.3);
        assert_eq!(reader_zoom_step(ZOOM_MAX, ZOOM_STEP), ZOOM_MAX);
        assert_eq!(reader_zoom_step(ZOOM_MIN, -ZOOM_STEP), ZOOM_MIN);
        assert_eq!(reader_zoom_mul(1.0, 1.1), 1.1);
        assert_eq!(reader_zoom_mul(3.9, 2.0), ZOOM_MAX);
        assert_eq!(reader_zoom_mul(1.0, 0.1), ZOOM_MIN);
    }

    #[test]
    fn drag_stays_inside_the_image() {
        let body = egui::vec2(1000.0, 800.0);
        // Imagem maior que a janela: o arrasto para na borda.
        let image = egui::vec2(1600.0, 1200.0);
        assert_eq!(clamp_pan(egui::vec2(5000.0, -5000.0), image, body), egui::vec2(300.0, -200.0));
        // Imagem menor ou igual: não desloca nada.
        assert_eq!(
            clamp_pan(egui::vec2(50.0, 50.0), egui::vec2(600.0, 400.0), body),
            egui::Vec2::ZERO
        );
    }

    #[test]
    fn reader_mode_cycles_through_three_modules_and_invalid_values_fall_back_to_ltr() {
        assert_eq!(ReaderMode::Ltr.next().as_str(), "rtl");
        assert_eq!(ReaderMode::Rtl.next().as_str(), "webtoon");
        assert_eq!(ReaderMode::Webtoon.next().as_str(), "ltr");
        assert_eq!(ReaderMode::Webtoon.label(), "WEB");
        let prefs = settings::Settings { reader_mode: "rtl".into(), ..settings::Settings::default() };
        assert_eq!(ReaderMode::of(&prefs), ReaderMode::Rtl);
        let prefs = settings::Settings { reader_mode: "webtoon".into(), ..settings::Settings::default() };
        assert_eq!(ReaderMode::of(&prefs), ReaderMode::Webtoon);
        let prefs = settings::Settings { reader_mode: "vertical".into(), ..settings::Settings::default() };
        assert_eq!(ReaderMode::of(&prefs), ReaderMode::Ltr, "valor inválido cai em LTR");
    }

    #[test]
    fn webtoon_stacks_pages_by_known_and_estimated_heights() {
        let mut ratios = std::collections::HashMap::new();
        ratios.insert(0, 2.0);
        ratios.insert(1, 1.0);
        // Largura 100: páginas de 200 e 100; a terceira ainda não chegou e herda a proporção da 0.
        let (tops, heights) = webtoon_layout(3, 100.0, &ratios);
        assert_eq!(heights, vec![200.0, 100.0, 200.0]);
        assert_eq!(tops, vec![0.0, 200.0, 300.0]);
        // Sem nenhuma página decodificada, o layout assume a proporção padrão.
        let (_, heights) = webtoon_layout(2, 100.0, &std::collections::HashMap::new());
        assert_eq!(heights, vec![140.0, 140.0]);
    }

    #[test]
    fn webtoon_current_page_follows_the_viewport_center() {
        let tops = [0.0, 200.0, 300.0, 500.0];
        assert_eq!(webtoon_page_at(&tops, -50.0), 0);
        assert_eq!(webtoon_page_at(&tops, 50.0), 0);
        assert_eq!(webtoon_page_at(&tops, 199.0), 0);
        assert_eq!(webtoon_page_at(&tops, 200.0), 1);
        assert_eq!(webtoon_page_at(&tops, 350.0), 2);
        assert_eq!(webtoon_page_at(&tops, 99_999.0), 3, "rolagem presa no fim fica na última");
        assert_eq!(webtoon_page_at(&[], 10.0), 0);
    }

    #[test]
    fn webtoon_pages_land_in_the_cache_instead_of_the_current_slot() {
        let ctx = egui::Context::default();
        let img = image::RgbaImage::from_pixel(4, 8, image::Rgba([7, 7, 7, 255]));
        let mut reader = reader_for_test(3, 6);
        reader.mode = ReaderMode::Webtoon;
        reader.index = 1;
        // Página central: no contínuo não há "página atual" única, todas moram no cache.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 3, index: 1, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(reader.texture.is_none(), "o contínuo não usa a textura única");
        assert!(reader.cache.contains_key(&1));
        // Proporção guardada para empilhar o layout: 8 de altura por 4 de largura.
        assert_eq!(reader.ratios.get(&1), Some(&2.0));
        // Duas páginas adiante ainda entram (a coluna mostra mais de uma); quatro, não.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 3, index: 3, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(reader.cache.contains_key(&3));
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 3, index: 5, image: img },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(!reader.cache.contains_key(&5));
    }

    /// Servidor mínimo que honra `Range`, para exercitar o leitor remoto sem acervo. Devolve a base
    /// e quantos bytes entregou, que é o que prova que o arquivo inteiro não desceu.
    fn serve_ranges(body: Vec<u8>, throttle: usize) -> (String, std::sync::Arc<std::sync::Mutex<Vec<(u64, u64)>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let served = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut left = throttle;
        let counter = served.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { return };
                let mut req = Vec::new();
                let mut buf = [0u8; 1024];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                }
                if left > 0 {
                    left -= 1;
                    let head = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = s.write_all(head.as_bytes());
                    continue;
                }
                let text = String::from_utf8_lossy(&req).to_lowercase();
                let range = text.lines().find_map(|l| l.strip_prefix("range:")).map(|v| v.trim().to_owned());
                let total = body.len() as u64;
                let (start, end) = match range.as_deref().and_then(|r| r.strip_prefix("bytes=")) {
                    Some(spec) => {
                        let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                        let start: u64 = a.parse().unwrap_or(0);
                        let end = if b.is_empty() { total - 1 } else { b.parse().unwrap_or(total - 1) };
                        (start.min(total - 1), end.min(total - 1))
                    }
                    None => (0, total - 1),
                };
                let slice = &body[start as usize..=end as usize];
                counter.lock().unwrap().push((start, end));
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(slice);
            }
        });
        (format!("http://{addr}"), served)
    }

    #[test]
    fn cache_pruning_removes_the_oldest_first_and_spares_what_is_in_use() {
        use std::path::{Path, PathBuf};
        use std::time::{Duration, UNIX_EPOCH};
        let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        let entries = vec![
            CacheEntry { path: PathBuf::from("/leitor/a.zip"), size: 40, used: at(1) },
            CacheEntry { path: PathBuf::from("/leitor/b.zip"), size: 40, used: at(3) },
            CacheEntry { path: PathBuf::from("/leitor/c.zip"), size: 40, used: at(2) },
        ];
        let old = Path::new("/capitulo-aberto.zip");

        // 120 no total com teto 50: saem os dois mais antigos (a e c), sobra o mais novo.
        assert_eq!(
            cache_victims(&entries, 50, old),
            vec![PathBuf::from("/leitor/a.zip"), PathBuf::from("/leitor/c.zip")]
        );
        // O capítulo aberto nunca sai, mesmo sendo o mais antigo.
        assert_eq!(
            cache_victims(&entries, 50, Path::new("/leitor/a.zip")),
            vec![PathBuf::from("/leitor/c.zip"), PathBuf::from("/leitor/b.zip")]
        );
        // Dentro do teto nada sai.
        assert!(cache_victims(&entries, 500, old).is_empty());
        // `.part` é download em andamento: fica, mesmo sendo o mais antigo e o maior.
        let downloading = vec![
            CacheEntry { path: PathBuf::from("/leitor/x.zip.part"), size: 999, used: at(0) },
            CacheEntry { path: PathBuf::from("/leitor/y.zip"), size: 40, used: at(5) },
        ];
        assert_eq!(cache_victims(&downloading, 10, old), vec![PathBuf::from("/leitor/y.zip")]);
    }

    #[test]
    fn a_page_that_failed_is_not_asked_again() {
        let mut reader = reader_for_test(9, 4);
        reader.index = 2;
        // Vizinha quebrada: não derruba o leitor e não volta para a fila.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Failed { id: 9, index: Some(1), error: "página 1: bytes inválidos".into() },
            |_, _| None,
        ));
        assert!(reader.failed.contains(&1));
        assert!(matches!(reader.status, ReaderStatus::Loading), "vizinha não muda a tela");

        // A página que está na tela é outra história: aí o leitor mostra o erro.
        assert!(apply_reader_msg(
            &mut reader,
            ReaderMsg::Failed { id: 9, index: Some(2), error: "página 2: bytes inválidos".into() },
            |_, _| None,
        ));
        assert!(matches!(reader.status, ReaderStatus::Failed(_)));
        assert!(reader.failed.contains(&2));
    }

    #[test]
    fn progress_roundtrips_and_a_corrupt_file_means_empty() {
        let dir = std::env::temp_dir().join(format!("anigui-progresso-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("progresso-manga.json");

        let mut store = progress::Store::new();
        store.insert("Mangás/Série/Vol 01.cbz".to_owned(), 12);
        store.insert("Mangás/Série/Caps 1-100.zip/Cap. 3.zip".to_owned(), 4);
        progress::save_to(&path, &store).unwrap();
        assert_eq!(progress::load_from(&path).unwrap(), store);

        // JSON quebrado ou arquivo ausente vira vazio: perder progresso não pode derrubar o app.
        std::fs::write(&path, "{ isso não é json").unwrap();
        assert!(progress::load_from(&path).is_none());
        assert!(progress::load_from(&dir.join("nao-existe.json")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nome_no_cabecalho_e_o_de_exibicao_nao_o_arroba() {
        // Sessão real de Discord: `full_name`/`name` trazem o @ e o `#0000` aposentado.
        let session = serde_json::json!({
            "user": {
                "email": "pessoa@exemplo.com",
                "user_metadata": {
                    "full_name": "soubryan",
                    "name": "soubryan#0",
                    "custom_claims": { "global_name": "Bryan_" }
                }
            }
        });
        assert_eq!(display_name(&session), "Bryan_");

        // Sessão sem `global_name` (conta antiga): cai no @, já sem o discriminador.
        let velha = serde_json::json!({
            "user": { "user_metadata": { "full_name": "soubryan", "name": "soubryan#0000" } }
        });
        assert_eq!(display_name(&velha), "soubryan");

        // Sem nada de nome, nem o e-mail vazio viram um cartão em branco.
        assert_eq!(display_name(&serde_json::json!({})), "Conta");
    }

    #[test]
    fn lista_de_manga_filtra_por_letra_e_por_busca() {
        let e = |name: &str| catalog::Entry { name: name.to_owned(), title: name.to_owned(), ..catalog::Entry::default() };
        let entries = vec![e("Berserk (1989)"), e("Blue Lock (2018)"), e("Abara (2005)")];

        // Sem letra e sem busca: tudo.
        assert_eq!(filter_mangas(&entries, "", None).len(), 3);
        // Letra recorta pela inicial do nome da pasta.
        let b: Vec<String> = filter_mangas(&entries, "", Some('B')).into_iter().map(|e| e.name).collect();
        assert_eq!(b, vec!["Berserk (1989)", "Blue Lock (2018)"]);
        // Busca do topo e letra se combinam.
        let hits: Vec<String> = filter_mangas(&entries, "blue", Some('B')).into_iter().map(|e| e.name).collect();
        assert_eq!(hits, vec!["Blue Lock (2018)"]);
        // Busca que só casa fora da letra escolhida não volta.
        assert!(filter_mangas(&entries, "abara", Some('B')).is_empty());
    }

    #[test]
    fn so_volume_de_verdade_conta_para_o_selo_de_incompleto() {
        // Pasta `5-toubun no Hanayome (2017)` real: dois contêineres com os capítulos 1–123.
        assert!(!is_volume("Caps. 1-100.zip"));
        assert!(!is_volume("Caps 101-123.zip"));
        // `cover.jpg` nunca foi volume, e as imagens soltas continuam de fora.
        assert!(!is_volume("cover.jpg"));
        // Volume mesmo: os três formatos que o leitor abre como capítulo único.
        assert!(is_volume("Sabaku no Harem Vol 01.rar"));
        assert!(is_volume("Abara v01 (2009).CBZ"), "extensão em maiúsculas conta");
        assert!(is_volume("Cardcaptor Sakura Vol 01.cbr"));
    }

    #[test]
    fn mal_url_points_at_the_right_section_of_the_site() {
        assert_eq!(mal_url(false, 1519), "https://myanimelist.net/anime/1519");
        assert_eq!(mal_url(true, 37755), "https://myanimelist.net/manga/37755");
    }

    #[test]
    fn next_chapter_follows_natural_order_and_skips_what_does_not_open() {
        let names = ["Vol 10.cbz", "Vol 2.cbz", "cover.jpg", "Vol 1.cbz", "leia.txt"];
        let list = || names.iter().copied();
        assert_eq!(next_chapter(list(), "Vol 1.cbz"), Some("Vol 2.cbz".to_owned()));
        assert_eq!(next_chapter(list(), "Vol 2.cbz"), Some("Vol 10.cbz".to_owned()), "ordem natural");
        assert_eq!(next_chapter(list(), "Vol 10.cbz"), None, "o último não tem próximo");
        assert_eq!(next_chapter(list(), "leia.txt"), None, "o que não abre no leitor não conta");
        // `cover.jpg` é capítulo de uma página, então serve de ponto de partida.
        assert_eq!(next_chapter(list(), "cover.jpg"), Some("Vol 1.cbz".to_owned()));
        assert_eq!(next_chapter(list(), "nao-existe.cbz"), None);

        // Contêiner esgotado continua no arquivo seguinte da pasta (caso do Blue Lock no acervo).
        let pasta = ["Caps. 1-100.zip", "Caps. 101-200.zip", "Caps. 201-300.zip"];
        assert_eq!(
            next_chapter(pasta.iter().copied(), "Caps. 1-100.zip"),
            Some("Caps. 101-200.zip".to_owned())
        );
    }

    #[test]
    fn only_a_title_folder_lets_the_reader_go_on_to_the_next_version() {
        assert!(is_title_folder("Abara (2005)"));
        assert!(is_title_folder("Saiki Kusuo no psi-nan (2012)"));
        assert!(!is_title_folder("Versão Chrono"), "versão não é título");
        assert!(!is_title_folder("Letra A"));
        assert!(!is_title_folder("Titulo (sem ano)"));
        assert!(!is_title_folder("Titulo (05)"));
    }

    #[test]
    fn the_next_version_of_the_title_starts_at_its_first_chapter() {
        let pastas: std::collections::HashMap<&str, (Vec<String>, Vec<String>)> = [
            (
                "Mangás/Séries Mangás/Letra A/Abara (2005)",
                (
                    vec!["Versão Panini".to_owned(), "Versão Chrono".to_owned()],
                    Vec::new(),
                ),
            ),
            (
                "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Chrono",
                (Vec::new(), vec!["[Chrono] Abara - Volume 02.rar".to_owned(), "[Chrono] Abara - Volume 01.rar".to_owned()]),
            ),
            (
                "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini",
                (
                    Vec::new(),
                    vec!["capa.jpg".to_owned(), "Abara v02 (2009).cbz".to_owned(), "Abara v01 (2009).cbz".to_owned()],
                ),
            ),
        ]
        .into_iter()
        .collect();
        let list = |path: &str| -> Result<(Vec<String>, Vec<String>), String> {
            pastas.get(path).cloned().ok_or_else(|| format!("sem pasta {path}"))
        };
        let pasta = "Mangás/Séries Mangás/Letra A/Abara (2005)";

        // Chrono esgotada continua na Panini, no volume 1 dela (e `capa.jpg` não é capítulo).
        assert_eq!(
            sibling_chapter(pasta, "Versão Chrono", &list).unwrap(),
            Some((
                "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini/Abara v01 (2009).cbz".to_owned(),
                "Abara v01 (2009).cbz".to_owned()
            ))
        );
        // Última versão: acaba ali, sem inventar capítulo.
        assert_eq!(sibling_chapter(pasta, "Versão Panini", &list).unwrap(), None);
        // Pasta que não está na listagem (sumiu do acervo) não vira salto para o começo da lista.
        assert_eq!(sibling_chapter(pasta, "Versão Fantasma", &list).unwrap(), None);
    }

    #[test]
    fn reopening_a_chapter_starts_at_the_saved_page() {
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("anigui-retoma-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("volume.cbz");

        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for name in ["1.png", "2.png", "3.png"] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(&png).unwrap();
        }
        zip.finish().unwrap();

        match open_contents(1, &path, 2).unwrap() {
            ReaderMsg::Opened { pages, index, .. } => {
                assert_eq!(pages.len(), 3);
                assert_eq!(index, 2, "reabre na página em que parou");
            }
            _ => panic!("esperava páginas"),
        }
        // Índice salvo além do fim (arquivo trocado no acervo) é preso na última página.
        match open_contents(1, &path, 99).unwrap() {
            ReaderMsg::Opened { index, .. } => assert_eq!(index, 2),
            _ => panic!("esperava páginas"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_zip_waits_out_a_429_instead_of_giving_up() {
        use std::io::Write as _;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("Cap. 1.zip", opts).unwrap();
        zip.write_all(b"zip de mentira").unwrap();
        let body = zip.finish().unwrap().into_inner();

        // A primeira resposta é `429` com `retry-after: 0`: desistir ali faria o app baixar o arquivo
        // inteiro em vez de listar o contêiner, que é justamente o que o retry evita.
        let (base, _served) = serve_ranges(body, 1);
        let client = anitsu::Client::new(&base, "a=1").unwrap();
        let mut source = RemoteZip::open(&client, "Mangás/x/Caps.zip".to_owned()).unwrap();
        assert_eq!(
            chapter::contents_from(&mut source).unwrap(),
            chapter::Contents::Chapters(vec!["Cap. 1.zip".to_owned()])
        );
    }

    #[test]
    fn remote_zip_lists_and_extracts_without_downloading_the_whole_file() {
        use std::io::Write as _;
        // Contêiner grande o bastante para os blocos de 256 KB valerem: 1.000 capítulos de ~4 KB.
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for cap in 1..=1000 {
            zip.start_file(format!("Cap. {cap}.zip"), opts).unwrap();
            let mut inner = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            inner.start_file(format!("{cap}.png"), opts).unwrap();
            // Ruído: bytes repetidos o deflate encolheria a quase nada e o teste não valeria.
            let mut noise = vec![0u8; 4096];
            let mut seed = cap as u32 * 2_654_435_761 + 1;
            for byte in noise.iter_mut() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (seed >> 16) as u8;
            }
            inner.write_all(&noise).unwrap();
            zip.write_all(&inner.finish().unwrap().into_inner()).unwrap();
        }
        let body = zip.finish().unwrap().into_inner();
        let total = body.len();
        assert!(total > 4_000_000, "contêiner pequeno demais para o teste valer: {total}");

        let (base, served) = serve_ranges(body, 0);
        let client = anitsu::Client::new(&base, "a=1").unwrap();
        let mut source = RemoteZip::open(&client, "Mangás/Serie/Caps. 1-1000.zip".to_owned()).unwrap();
        match chapter::contents_from(&mut source).unwrap() {
            chapter::Contents::Chapters(chapters) => {
                assert_eq!(chapters.len(), 1000);
                assert_eq!(chapters[0], "Cap. 1.zip");
                assert_eq!(chapters[999], "Cap. 1000.zip", "ordem natural, não alfabética");
            }
            other => panic!("esperava capítulos, veio {other:?}"),
        }

        let dir = std::env::temp_dir().join(format!("anigui-range-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("Cap. 999.zip");
        chapter::extract_from(&mut source, "Cap. 999.zip", &out).unwrap();
        assert_eq!(chapter::pages(&out).unwrap(), vec!["999.png".to_owned()]);

        // O ponto do exercício: listar e extrair custa uma fração do arquivo.
        let ranges = served.lock().unwrap().clone();
        let baixado: usize = ranges.iter().map(|(a, b)| (b - a + 1) as usize).sum();
        assert!(baixado < total / 6, "baixou {baixado} de {total} bytes em {} pedidos: {:?}", ranges.len(), &ranges[..ranges.len().min(24)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_cache_separates_same_title_from_different_folders() {
        let a = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
        let b = reader_cache_file("Mangás/Mangá B/Capítulo 01.cbz", "Capítulo 01.cbz");
        let a2 = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
        assert_ne!(a, b);
        assert_eq!(a, a2);
        assert!(a.file_name().unwrap().to_string_lossy().ends_with("Capítulo 01.cbz"));
    }

    fn reader_for_test(id: u64, pages: usize) -> Reader {
        Reader {
            id,
            title: "teste".into(),
            remote: "Mangás/teste.cbz".into(),
            file: "teste.cbz".into(),
            pages: (0..pages).map(|i| format!("{i}.png")).collect(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: false,
            mode: ReaderMode::Ltr,
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: 1_700_000_000,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    fn tex(ctx: &egui::Context, name: &str, image: &image::RgbaImage) -> Option<egui::TextureHandle> {
        Some(texture_from(ctx, name, image))
    }

    #[test]
    fn stale_reader_messages_are_ignored_across_opened_page_and_failed() {
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
        let mut reader = reader_for_test(2, 0);

        assert!(apply_reader_msg(
            &mut reader,
            ReaderMsg::Opened { id: 2, pages: vec!["b1.png".into(), "b2.png".into()], index: 0, image: img.clone() },
            |_, _| None,
        ));
        assert!(matches!(reader.status, ReaderStatus::Ready));
        assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

        // Respostas atrasadas do capítulo 1 (Opened, Page e Failed) não afetam o capítulo 2.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Opened { id: 1, pages: vec!["a1.png".into()], index: 0, image: img.clone() },
            |_, _| None,
        ));
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 1, index: 0, image: img.clone() },
            |_, _| None,
        ));
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Failed { id: 1, index: None, error: "download cancelado".into() },
            |_, _| None,
        ));
        assert!(matches!(reader.status, ReaderStatus::Ready));
        assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

        // Página do capítulo atual fora do índice corrente não troca a tela (vai para a
        // pré-busca); quando o índice chega nela, aí sim aparece.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 2, index: 1, image: img.clone() },
            |_, _| None,
        ));
        reader.index = 1;
        let ctx = egui::Context::default();
        assert!(apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 2, index: 1, image: img },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(matches!(reader.status, ReaderStatus::Ready));
        assert!(reader.texture.is_some(), "página atual precisa aparecer na tela");
    }

    #[test]
    fn prefetched_pages_are_cached_and_turn_instantly() {
        let ctx = egui::Context::default();
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([9, 9, 9, 255]));
        let mut reader = reader_for_test(1, 6);

        // Página atual: aparece.
        assert!(apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 1, index: 0, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(matches!(reader.status, ReaderStatus::Ready));
        assert!(reader.texture.is_some());

        // Vizinha: entra no cache e não mexe na tela.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 1, index: 1, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(reader.cache.contains_key(&1), "vizinha deveria ficar pronta em memória");

        // Longe demais para valer memória: descartada.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 1, index: 5, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(!reader.cache.contains_key(&5));

        // Chegou a página: sai da lista de pendentes (senão nunca seria pedida de novo).
        reader.pending.insert(2);
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Page { id: 1, index: 2, image: img.clone() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(!reader.pending.contains(&2));

        // Falha de vizinha não derruba a página atual.
        assert!(!apply_reader_msg(
            &mut reader,
            ReaderMsg::Failed { id: 1, index: Some(3), error: "sem página".into() },
            |n, i| tex(&ctx, n, i),
        ));
        assert!(matches!(reader.status, ReaderStatus::Ready));
    }

    #[test]
    fn cache_keeps_only_five_pages_near_the_current_one() {
        let ctx = egui::Context::default();
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
        let mut reader = reader_for_test(1, 20);
        reader.index = 10;
        for index in 0..20usize {
            reader.cache.insert(index, texture_from(&ctx, &format!("t{index}"), &img));
        }
        trim_reader_cache(&mut reader);
        assert!(reader.cache.len() <= PAGE_CACHE, "cache ficou com {}", reader.cache.len());
        assert!(
            reader.cache.keys().all(|i| i.abs_diff(10) <= PREFETCH),
            "sobrou página longe: {:?}",
            reader.cache.keys().collect::<Vec<_>>()
        );
    }

    #[test]
    fn favorites_roundtrip_and_corrupt_file_is_empty() {
        let dir = std::env::temp_dir().join(format!("anigui-fav-test-{}", rand::random::<u64>()));
        let file = dir.join("favorites.json");
        let list = vec!["Animes/A".to_owned(), "Animes/B".to_owned()];
        save_favorites_to(&file, &list).unwrap();
        assert_eq!(load_favorites_from(&file), list);

        std::fs::write(&file, "{json quebrado").unwrap();
        assert!(load_favorites_from(&file).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_speed_ignores_resume_offset_and_measures_real_rate() {
        let mut job = new_job("a.mkv".into(), "a.mkv".into(), std::path::PathBuf::from("a.mkv"), 500_000_000);
        let t0 = std::time::Instant::now();
        // Retomada de 200 MB já em disco não deve inflar velocidade.
        job.record_progress(200_000_000, 500_000_000, t0);
        assert_eq!(job.speed_bps, 0.0);

        // 10 MB baixados em 1 segundo real -> ~10 MB/s (80 Mbps).
        let t1 = t0 + std::time::Duration::from_secs(1);
        job.record_progress(210_000_000, 500_000_000, t1);
        assert!((job.speed_bps - 10_000_000.0).abs() < 1.0, "got {}", job.speed_bps);
        assert_eq!(format_speed(10_485_760.0), "10.0 MB/s (83.9 Mbps)");
    }

    #[test]
    fn cover_cache_evicts_lru_above_budget() {
        let mut cache = CoverCache::new(100);
        cache.insert_loaded(1, "a", 40);
        cache.insert_loaded(2, "b", 40);
        assert_eq!(cache.get(1), Some(&"a"));
        // Inserir 40 passa de 100 -> deve evictar id 2 (menos recentemente usado), mantendo 1 e 3.
        cache.insert_loaded(3, "c", 40);
        assert_eq!(cache.get(1), Some(&"a"));
        assert_eq!(cache.get(2), None);
        assert_eq!(cache.get(3), Some(&"c"));
    }
}
