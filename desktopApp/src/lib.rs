//! AniGUI desktop: layout legado (painéis, sidebar de árvore, favoritos, transferências e modais)
//! e a mesma linguagem visual em toda a interface.

use crate::downloads::{
    DownloadsState, acquire, apply_job_progress, enqueue_download, enqueue_plan_files,
    find_job_mut, finish_job, load_favorites, release, save_favorites,
};
use crate::history::{History, Spot};
use crate::media::{
    Layout, chapter_note, ext_of, format_size, is_audio, is_downloadable, is_media, join_path,
    local_rel, natural_cmp, reader_cache_dir, reader_cache_file,
};
use crate::reader::ReaderState;
use crate::theme::{
    BACKGROUND, BORDER_HALF, DESTRUCTIVE, FOREGROUND, MUTED, PRIMARY, PRIMARY_HALF, RADIUS_CARD,
    RADIUS_TABLE, SECONDARY_HALF, TRANSFER_PANEL_WIDTH, WHITE, font, install,
};
use crate::ui_kit::{
    ButtonSpec, centered, confirm_card, draw_badge, draw_panel, notice_button, primary_button,
    secondary_button, text, text_width_p, truncate, truncate_w,
};
mod anitsu;
mod auth;
mod cache;
mod catalog;
mod catalog_ui;
mod chapter;
mod config;
mod connect_ui;
mod downloads;
mod explorer;
mod external;
mod gallery;
mod header;
mod history;
mod icons;
mod manga;
mod media;
mod modals;
mod player;
mod player_ui;
mod playlist;
mod playlist_ui;
mod presence;
mod progress;
mod reader;
mod reader_ui;
mod settings;
mod sidebar;
mod theme;
mod theme_transition;
mod transfer;
mod ui_kit;
mod vault;

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use auth::SessionState;
use catalog::CatalogState;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, pos2, vec2};
use explorer::ExplorerState;
use icons::Icon;
use player::PlayerState;
use playlist::PlaylistsState;
use serde_json::Value;
use settings::SettingsState;

use anitsu::{DirectoryListing, FileInfo, ParallelSpec, SearchResponse};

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

/// O que um login bem-sucedido traz de volta: a sessão, a listagem da raiz, o caminho em que ela
/// começa, o avatar e o nome do Discord.
struct Loaded {
    session: Value,
    listing: DirectoryListing,
    path: String,
    avatar: Option<Vec<u8>>,
    discord_name: Option<String>,
}

enum Msg {
    Loaded(Loaded),
    LoggedOut,
    Failed(String),
    /// Token salvo recusado: o vault não serve mais, tem que logar de novo.
    SessionExpired(String),
    /// Sessão renovada em segundo plano (o proxy avisou que o servidor recusou o Cookie).
    Refreshed(Result<Value, String>),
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
    File {
        remote: String,
        name: String,
        size: i64,
    },
    Folder {
        path: String,
        name: String,
    },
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
    phase: Phase,
    /// Explorador: pasta aberta, o que ela tem, histórico, seleção e rolagem.
    explorer: ExplorerState,
    /// Sessão do provedor (JSON), o perfil e a renovação em andamento.
    session: SessionState,
    /// Catálogo de anime, catálogo de mangá, busca do cabeçalho e cache de capas.
    catalog: CatalogState,
    favorites: Vec<String>,
    favorites_open: bool,
    /// Playlists salvas, a aberta e os seletores de adicionar e de capa.
    playlists: PlaylistsState,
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
    /// Contêiner aberto no acervo: um `.zip`/`.rar` que guarda capítulos, não páginas. Os capítulos
    /// aparecem como arquivos comuns e só eles vão para o leitor.
    /// Página em que cada capítulo parou, por caminho remoto. Reabrir volta onde estava.
    /// Playlist aguardando confirmação de exclusão.
    pl_delete: Option<u64>,
    scan_rx: Option<Receiver<Msg>>,
    profile_menu: bool,
    profile_anchor: Option<Rect>,
    rx: Option<Receiver<Msg>>,
    downloads: DownloadsState,
    queue_at: f64,
    /// Preferências, o modal aberto (configurações/sobre) e a transição de tema.
    settings: SettingsState,
    /// Player embutido: handle do mpv, o que está tocando e o que a interface mostra.
    player: PlayerState,
    /// Player externo (opção de configuração): o processo aberto por fora do app.
    external_proc: Option<ExternalSession>,
    pending_play: Option<String>,
    pending_read: Option<String>,
    /// Capítulo de dentro de um contêiner remoto, aberto pelo `--cbz-chapter` (captura e teste).
    pending_container: Option<(String, String)>,
    /// Pasta pedida por `--folder`, aberta assim que a sessão carregar.
    pending_folder: Option<String>,
    /// Capítulo aberto, contêiner e progresso de leitura.
    reader: ReaderState,
    presence: presence::Presence,
    streams: Vec<external::Stream>,
}

impl App {
    /// O `App` com os estados criados e as preferências que vieram do disco, antes de qualquer
    /// coisa de janela, login ou argumento. Separado do `new` para o teste poder montar o estado
    /// sem abrir janela.
    fn base(
        frames_left: Option<u32>,
        view: View,
        demo: bool,
        settings: settings::Settings,
    ) -> Self {
        Self {
            frames_left,
            screenshot_sent: false,
            demo,
            phase: Phase::Loading,
            explorer: ExplorerState::new(view),
            session: SessionState::default(),
            catalog: CatalogState::new(demo, settings.catalog),
            favorites: if demo {
                vec!["Animes".to_owned()]
            } else {
                load_favorites()
            },
            favorites_open: true,
            playlists: PlaylistsState::new(),
            twice_logo: None,
            queue: Vec::new(),
            queue_pos: 0,
            queue_eof_handled: false,
            play_click: None,
            folder_click: None,
            ctx_menu: None,
            pl_delete: None,
            scan_rx: None,
            profile_menu: false,
            profile_anchor: None,
            rx: None,
            downloads: DownloadsState::new(
                demo,
                std::path::Path::new(&settings.download_dir),
                Layout::parse(&settings.download_layout),
            ),
            queue_at: 0.0,
            settings: SettingsState::new(settings),
            player: PlayerState::default(),
            external_proc: None,
            pending_play: None,
            pending_read: None,
            pending_container: None,
            pending_folder: None,
            reader: ReaderState::new(demo),
            presence: presence::Presence::start(),
            streams: Vec::new(),
        }
    }

    fn new(
        cc: &eframe::CreationContext<'_>,
        frames_left: Option<u32>,
        view: View,
        demo: bool,
    ) -> Self {
        let settings = settings::load();
        theme::set_mode(theme::Mode::parse(&settings.theme));
        install(&cc.egui_ctx);
        let mut app = Self::base(frames_left, view, demo, settings);
        if demo {
            app.phase = Phase::Ready;
            app.explorer.listing = Some(demo_listing());
            app.session.value = Some(serde_json::json!({"user": {"id": "demo"}}));
            app.session.discord_name = Some("Bryan_".to_owned());
        } else {
            app.load_start(&cc.egui_ctx);
        }
        if !demo {
            // O catálogo alimenta a busca local exata; o cache de 4 h evita repetir.
            app.catalog.load_catalog(&cc.egui_ctx);
        }
        let args: Vec<String> = std::env::args().collect();

        if let Some(path) = arg_value(&args, "--play") {
            let title = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("Player")
                .to_owned();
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
        if let Some(spec) = arg_value(&args, "--cbz-chapter")
            && let Some((container, name)) = spec.split_once('|')
        {
            // Mesmo caminho do clique na linha do contêiner, sem precisar de mouse.
            app.pending_container = Some((container.to_owned(), name.to_owned()));
        }
        if let Some(path) = arg_value(&args, "--folder") {
            app.pending_folder = Some(path);
        }
        // Captura das imagens do README: estado inicial forçado por ANIGUI_SHOT_STATE.
        match std::env::var("ANIGUI_SHOT_STATE").as_deref() {
            Ok("list") => app.explorer.view = View::List,
            Ok("catalog") => {
                app.catalog.catalog_mode = true;
                app.playlists.active = None;
                app.catalog.load_catalog(&cc.egui_ctx);
            }
            Ok("mangas") => {
                app.catalog.mangas_mode = true;
                app.catalog.catalog_mode = false;
                app.playlists.active = None;
                if let Ok(q) = std::env::var("ANIGUI_SHOT_QUERY") {
                    app.catalog.query = q;
                }
                app.catalog.load_mangas(&cc.egui_ctx);
            }
            Ok("playlist") => {
                app.catalog.catalog_mode = false;
                app.playlists.active = app.playlists.store.playlists.first().map(|p| p.id);
            }
            Ok("search") => {
                app.catalog.query =
                    std::env::var("ANIGUI_SHOT_QUERY").unwrap_or_else(|_| "re:zero".to_owned());
                app.catalog.search_page = true;
                app.explorer.scroll = 0.0;
            }
            Ok("settings") => {
                app.settings.backup = Some(app.settings.current.clone());
                app.settings.modal = Some(Modal::Settings);
            }
            Ok("about") => app.settings.modal = Some(Modal::About),
            _ => {}
        }
        // O histórico começa na tela que está na frente: com o catálogo como tela inicial, o
        // primeiro "Voltar" de uma pasta tem que cair no catálogo, não no Acervo.
        app.explorer.history = History::new(match app.playlists.active {
            Some(id) => Spot::Playlist(id),
            None if app.catalog.search_page => Spot::Search(app.catalog.query.trim().to_owned()),
            None if app.catalog.catalog_mode => Spot::Catalog,
            None if app.catalog.mangas_mode => Spot::Mangas,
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
        let dir = std::path::PathBuf::from(&self.settings.current.download_dir);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.settings.error = Some(format!("destino inválido: {e}"));
            return;
        }
        let added = {
            let mut jobs = self.downloads.jobs.lock().unwrap();
            enqueue_download(
                &mut jobs,
                &dir,
                Layout::parse(&self.settings.current.download_layout),
                remote,
                name,
                size,
            )
        };
        if added {
            self.pump_queue(ctx);
        }
    }

    /// Começa os jobs de cima para baixo, respeitando os downloads simultâneos.
    fn pump_queue(&mut self, ctx: &egui::Context) {
        let limit = self.settings.current.concurrency.max(1) as usize;
        let mut start = Vec::new();
        {
            let Ok(jobs) = self.downloads.jobs.lock() else {
                return;
            };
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
        let Some(session) = self.session.value.clone() else {
            return;
        };
        let (remote, dest, cancel, pause) = {
            let jobs = self.downloads.jobs.lock().unwrap();
            let Some(job) = jobs.iter().find(|j| j.id == id) else {
                return;
            };
            if job.started {
                return;
            }
            (
                job.remote.clone(),
                job.dest.clone(),
                job.cancel.clone(),
                job.pause.clone(),
            )
        };
        let settings = self.settings.current.clone();
        let gate = self.downloads.gate.clone();
        let jobs = self.downloads.jobs.clone();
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
                    result = client.download_parallel(ParallelSpec {
                        path: &remote,
                        dest: &dest,
                        ranges: settings.threads,
                        progress: cb,
                        cancel: &cancel,
                        pause: &pause,
                    });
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

    fn poll_session(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.session.rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Msg::Refreshed(Ok(fresh))) => {
                if let Some(proxy) = &self.player.proxy
                    && let Ok(cookie) = auth::cookie_from_session(&fresh)
                    && let Ok(mut value) = proxy.cookie.lock()
                {
                    *value = cookie;
                }
                self.session.value = Some(fresh);
                self.session.retry_at = 0.0;
            }
            Ok(_) => {}
            Err(std::sync::mpsc::TryRecvError::Empty) => self.session.rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn poll_catalog(&mut self, _ctx: &egui::Context) {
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

    fn poll_mangas(&mut self, _ctx: &egui::Context) {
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

    fn open_search_page(&mut self, ctx: &egui::Context) {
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

    fn set_cover(&mut self, id: u64, spec: Option<String>) {
        if let Some(pl) = self.playlists.store.get_mut(id) {
            pl.cover = spec;
        }
        self.playlists.custom = None;
        self.playlists.save();
    }

    /// Copia uma imagem escolhida no disco para `covers/playlist-<id>.png` (reencodada, tamanho de capa).
    fn pick_cover_file(&mut self, id: u64) {
        let Some(path) = pick_image() else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.playlists.cover_error = Some(format!("não abriu a imagem: {e}"));
                return;
            }
        };
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(_) => {
                self.playlists.cover_error =
                    Some("formato não suportado, use PNG ou JPG".to_owned());
                return;
            }
        };
        let dir = vault::data_dir().join("covers");
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("playlist-{id}.png");
        if let Err(e) = img.thumbnail(720, 1080).save(dir.join(&name)) {
            self.playlists.cover_error = Some(format!("gravar capa: {e}"));
            return;
        }
        self.playlists.cover_error = None;
        self.set_cover(id, Some(format!("file:{name}")));
        self.playlists.cover_picker = false;
    }

    fn toggle_catalog(&mut self, ctx: &egui::Context) {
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

    fn toggle_mangas(&mut self, ctx: &egui::Context) {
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

    fn load_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Loading;
        self.spawn(ctx, load_msg);
    }

    fn login_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::LoggingIn;
        self.session.note = None;
        let (listener, url, verifier) = match auth::login_begin() {
            Ok(v) => v,
            Err(e) => {
                self.phase = Phase::Error(e.to_string());
                return;
            }
        };
        // Fica na tela de espera para dar para copiar o link se o navegador não abrir.
        self.session.url = Some(url.clone());
        self.spawn(ctx, move || {
            if let Err(e) = auth::open_url(&url) {
                eprintln!("login: {e}");
            }
            let session = match auth::login_wait(&listener, &verifier) {
                Ok(s) => s,
                Err(e) => return Msg::Failed(e.to_string()),
            };
            save_session(&session);
            match session_client(session) {
                Ok((session, client)) => match client.list("") {
                    Ok(listing) => {
                        let avatar = fetch_avatar(&session);
                        let discord_name = discord_name(&session);
                        Msg::Loaded(Loaded {
                            session,
                            listing,
                            path: String::new(),
                            avatar,
                            discord_name,
                        })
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
        let items = self.explorer.folder_items();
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
            self.player.error = Some(
                chapter_note(&title)
                    .unwrap_or("não abre: só vídeo, áudio e mangá .cbz/.cbr/.rar")
                    .to_owned(),
            );
            return;
        }
        self.player.remote = Some(remote.clone());
        if self.external_play(None, Some(&remote), &title) {
            return;
        }
        // O libmpv que a gente empacota foi compilado com OpenSSL e sem CA: qualquer https falha na
        // verificação (não é o servidor). O proxy local, que os players externos já usam, faz o TLS
        // pelo reqwest e entrega http para o mpv; de quebra o Cookie da sessão não vai para o player.
        let cookie = self
            .session
            .value
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        let Some(cookie) = cookie else {
            self.open_player_url(ctx, remote_url(&remote), title, None);
            return;
        };
        match external::start_proxy(&remote, &cookie) {
            Ok((url, handle)) => {
                self.open_player_url(ctx, url, title, None);
                self.player.proxy = Some(handle);
            }
            Err(e) => self.player.error = Some(e),
        }
    }

    /// Abre o player quando a janela de duplo clique já passou (clique simples em episódio).
    fn flush_play_click(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some((at, remote, title)) = self.play_click.clone() else {
            return;
        };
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
        let Some((at, path, name)) = self.folder_click.clone() else {
            return;
        };
        if self.downloads.confirm.is_some() {
            self.folder_click = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - at > PLAY_CLICK_DELAY {
            self.folder_click = None;
            return;
        }
        // Só conta enquanto a pasta ainda está abrindo; depois disso um clique é um clique.
        if matches!(self.phase, Phase::Loading)
            && is_folder_double(now - at, ctx.input(|i| i.pointer.any_click()))
        {
            self.folder_click = None;
            self.downloads.confirm = Some((path, name));
        }
    }

    /// Lê a árvore da pasta na nuvem em thread própria (uma request por subpasta).
    fn start_folder_scan(
        &mut self,
        ctx: &egui::Context,
        root: String,
        name: String,
        dirs_only: bool,
    ) {
        let Some(session) = self.session.value.clone() else {
            return;
        };
        self.downloads
            .plan_seen
            .store(0, std::sync::atomic::Ordering::Relaxed);
        self.downloads.plan = Some(name.clone());
        let seen = self.downloads.plan_seen.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match session_client(session) {
                Ok((_, client)) => match scan_folder(&client, &root, &seen) {
                    Ok((dirs, files)) => Msg::FolderPlan {
                        root,
                        dirs_only,
                        dirs,
                        files,
                    },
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
                self.downloads.plan = None;
                // O aviso do rodapé é o único lugar do app que mostra erro fora de modal.
                self.player.error = Some(format!("não mapeou a pasta: {e}"));
            }
            Ok(msg) => {
                self.scan_rx = None;
                self.apply(ctx, msg);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.scan_rx = None;
                self.downloads.plan = None;
            }
        }
    }

    /// Cria a árvore local e enfileira os vídeos mapeados, na ordem da nuvem.
    fn queue_plan(
        &mut self,
        ctx: &egui::Context,
        root: &str,
        dirs_only: bool,
        dirs: Vec<String>,
        files: Vec<(String, String, i64)>,
    ) {
        let dir = std::path::PathBuf::from(&self.settings.current.download_dir);
        let layout = Layout::parse(&self.settings.current.download_layout);
        // "Baixar somente pastas" existe para criar a árvore, então ignora a pasta única por anime.
        let tree = if dirs_only && layout == Layout::Anime {
            Layout::Acervo
        } else {
            layout
        };
        let base = dir.join(tree.folder_dir(root));
        if let Err(e) = std::fs::create_dir_all(&base) {
            self.settings.error = Some(format!("destino inválido: {e}"));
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
            let mut jobs = self.downloads.jobs.lock().unwrap();
            enqueue_plan_files(&mut jobs, &dir, layout, root, files);
        }
        self.pump_queue(ctx);
    }

    /// Confirmações: baixar pasta por duplo clique e excluir playlist.
    fn pending_confirm(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        if let Some((path, name)) = self.downloads.confirm.clone() {
            let body = format!(
                "«{name}» e todas as subpastas dentro dela. Só os vídeos; o que já existe é pulado."
            );
            if let Some(ok) = confirm_card(ui, p, full, "Baixar a pasta?", &body, "Baixar") {
                self.downloads.confirm = None;
                if ok {
                    self.start_folder_scan(ui.ctx(), path, name, false);
                }
            }
            return;
        }
        let Some(id) = self.pl_delete else { return };
        let Some(pl) = self.playlists.store.get(id) else {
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
                self.playlists.store.remove(id);
                if self.playlists.active == Some(id) {
                    self.playlists.active = None;
                }
                if self.playlists.target == Some(id) {
                    self.playlists.target = None;
                }
                self.playlists.save();
            }
        }
    }

    fn open_playlist(&mut self, ctx: &egui::Context, id: u64) {
        let spot = Spot::Playlist(id);
        self.explorer.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Destino dos botões de adicionar: playlist escolhida, a única existente ou o menu.
    fn add_to_playlist(&mut self, items: Vec<playlist::Item>) {
        if items.is_empty() {
            return;
        }
        if self
            .playlists
            .target
            .and_then(|id| self.playlists.store.get(id))
            .is_none()
            && self.playlists.store.playlists.len() == 1
        {
            self.playlists.target = Some(self.playlists.store.playlists[0].id);
        }
        if let Some(id) = self.playlists.target {
            if self.playlists.store.add(id, items) > 0 {
                self.playlists.save();
            }
            return;
        }
        self.playlists.pending = items;
        self.playlists.picker = true;
    }

    fn play_playlist(&mut self, ctx: &egui::Context, id: u64, start: usize, shuffle: bool) {
        let Some(pl) = self.playlists.store.get(id).cloned() else {
            return;
        };
        if pl.items.is_empty() {
            return;
        }
        let start = start.min(pl.items.len() - 1);
        if shuffle {
            let chosen = pl.items[start].clone();
            let rest: Vec<playlist::Item> = pl
                .items
                .iter()
                .filter(|i| i.path != chosen.path)
                .cloned()
                .collect();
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
        let Some(item) = self.queue.get(self.queue_pos).cloned() else {
            return;
        };
        self.queue_eof_handled = false;
        self.open_remote(ctx, item.path, item.name);
    }

    fn queue_step(&mut self, ctx: &egui::Context, delta: isize) {
        if self.queue.is_empty() {
            return;
        }
        let next =
            (self.queue_pos as isize + delta).clamp(0, self.queue.len() as isize - 1) as usize;
        if next == self.queue_pos {
            return;
        }
        self.queue_pos = next;
        self.play_queue_current(ctx);
    }

    /// Avança a fila quando o mpv termina o arquivo atual.
    fn poll_queue_end(&mut self, ctx: &egui::Context) {
        // Player fechado (ou externo) não tem eof para acompanhar.
        if self.player.hidden || self.queue_eof_handled || self.queue_pos + 1 >= self.queue.len() {
            return;
        }
        let Some(player) = self.player.mpv.clone() else {
            return;
        };
        let ended = player.lock().map(|p| p.eof()).unwrap_or(false);
        if ended {
            self.queue_eof_handled = true;
            self.queue_step(ctx, 1);
        }
    }

    /// Se a preferência for MPV/VLC externo, abre por lá e devolve `true`.
    fn external_play(&mut self, local: Option<&str>, remote: Option<&str>, title: &str) -> bool {
        let Some(kind) = external::Kind::parse(&self.settings.current.player) else {
            return false;
        };
        let cookie = self
            .session
            .value
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        let configured = match kind {
            external::Kind::Mpv => self.settings.current.mpv_path.clone(),
            external::Kind::Vlc => self.settings.current.vlc_path.clone(),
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
                self.player.hidden = true;
                self.player.error = None;
                true
            }
            Err(e) => {
                self.player.error = Some(e);
                true
            }
        }
    }

    fn open_player_url(
        &mut self,
        ctx: &egui::Context,
        url: String,
        title: String,
        cookie: Option<String>,
    ) {
        self.player.proxy = None;
        self.player.audio = is_audio(&title);
        let volume = self.saved_player_volume();
        match player::Player::new(ctx.clone(), url, cookie) {
            Ok(p) => {
                p.set_volume(volume as f64);
                self.player.mpv = Some(Arc::new(Mutex::new(p)));
                self.player.title = title;
                self.player.hidden = false;
                self.player.error = None;
            }
            Err(e) => self.player.error = Some(e),
        }
    }

    fn logout(&mut self) {
        vault::clear();
        self.session.value = None;
        self.explorer.listing = None;
        self.session.avatar = None;
        self.explorer.path.clear();
        self.explorer.history = History::new(Spot::Folder(String::new()));
        self.explorer.selected.clear();
        self.catalog.search = None;
        self.catalog.hits.clear();
        self.catalog.search_page = false;
        self.catalog.query.clear();
        self.profile_menu = false;
        self.session.discord_name = None;
        self.phase = Phase::LoggedOut;
        self.settings.modal = None;
    }

    fn go(&mut self, ctx: &egui::Context, path: String) {
        let spot = Spot::Folder(path);
        self.explorer.history.push(spot.clone());
        self.show_spot(ctx, spot);
    }

    /// Mostra a tela de uma entrada do histórico. Devolve `false` quando a tela não existe mais
    /// (playlist excluída, busca sem consulta), para o voltar/avançar pular para a seguinte.
    fn show_spot(&mut self, ctx: &egui::Context, spot: Spot) -> bool {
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
        self.catalog.search = None;
        self.explorer.selected.clear();
        // Pasta do acervo de mangá: o catálogo de volumes faz falta aqui (selo de incompleto), então
        // carrega na primeira visita em vez de esperar a tela Mangás.
        if path.starts_with("Mangás") && self.catalog.manga_entries.is_none() {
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
                Err(e) => Msg::Failed(e.to_string()),
            },
            Err(e) => Msg::Failed(e.to_string()),
        });
    }

    fn go_back(&mut self, ctx: &egui::Context) {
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

    fn go_forward(&mut self, ctx: &egui::Context) {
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

    fn go_up(&mut self, ctx: &egui::Context) {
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

    fn refresh(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let current = self.explorer.path.clone();
        self.go_internal(ctx, current);
    }

    /// A sessão em uso foi recusada: se o cofre tem uma geração mais nova e viva, adota e recarrega
    /// em vez de pedir login. Devolve se deu para resgatar.
    fn adopt_fresher(&mut self, ctx: &egui::Context) -> bool {
        let Some(saved) = self.session.value.as_ref().and_then(fresher_saved) else {
            return false;
        };
        self.session.value = Some(saved);
        self.session.note = None;
        self.session.url = None;
        self.refresh(ctx);
        true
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

    fn apply(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Loaded(loaded) => self.apply_loaded(ctx, loaded),
            Msg::LoggedOut => {
                self.session.value = None;
                self.explorer.listing = None;
                self.session.note = None;
                self.session.url = None;
                self.phase = Phase::LoggedOut;
                self.rx = None;
            }
            Msg::SessionExpired(e) => self.apply_session_expired(ctx, e),
            Msg::Failed(e) => self.apply_failed(ctx, e),
            // Chega por `session_rx`, tratado em `poll_session`.
            Msg::Refreshed(_) => {}
            Msg::Searched(result) => self.apply_searched(result),
            Msg::CatalogProgress(done, total) => self.catalog.progress = Some((done, total)),
            Msg::CatalogReady(entries) => {
                self.catalog.entries = Some(entries);
                self.catalog.progress = None;
                self.catalog.error = None;
            }
            Msg::CatalogFailed(e) => {
                self.catalog.progress = None;
                self.catalog.error = Some(e);
            }
            Msg::MangaProgress(done, total) => self.catalog.manga_progress = Some((done, total)),
            Msg::MangaReady(entries) => {
                self.catalog.manga_entries = Some(entries);
                self.catalog.manga_progress = None;
                self.catalog.manga_error = None;
            }
            Msg::MangaFailed(e) => {
                self.catalog.manga_progress = None;
                self.catalog.manga_error = Some(e);
            }
            Msg::FolderPlan {
                root,
                dirs_only,
                dirs,
                files,
            } => {
                self.downloads.plan = None;
                self.queue_plan(ctx, &root, dirs_only, dirs, files);
            }
        }
        ctx.request_repaint();
    }

    /// Login concluído: adota a sessão, retoma o que o clique pediu antes dele e, por último, busca o
    /// catálogo se ainda não tem nenhum.
    fn apply_loaded(&mut self, ctx: &egui::Context, loaded: Loaded) {
        let Loaded {
            session,
            listing,
            path,
            avatar,
            discord_name,
        } = loaded;

        self.session.value = Some(session);
        self.explorer.listing = Some(listing);
        self.explorer.path = path;
        self.phase = Phase::Ready;
        self.rx = None;
        self.session.note = None;
        self.session.url = None;
        self.explorer.scroll = 0.0;
        self.explorer.selected.clear();
        if let Some(name) = discord_name {
            self.session.discord_name = Some(name);
        }
        if let Some(bytes) = avatar {
            if let Some(tex) = decode_avatar(ctx, &bytes) {
                self.session.avatar = Some(tex);
            }
        }
        // Antes de retomar o clique: quem abre o app direto no player (ou cai no login e volta
        // para ele) precisa do catálogo tanto quanto quem abre a tela, senão a série fica sem capa,
        // sem nome bonito e sem o botão do site.
        if !self.demo && self.catalog.entries.is_none() {
            self.catalog.load_catalog(ctx);
        }
        self.resume_pending(ctx);
    }

    /// O que o clique pediu antes do login: player, pasta, leitor ou capítulo de contêiner. Devolve
    /// true quando entrou numa pasta, que é o único caso que encerra o tratamento do login.
    fn resume_pending(&mut self, ctx: &egui::Context) -> bool {
        if let Some(remote) = self.pending_play.take() {
            let title = remote.rsplit('/').next().unwrap_or("Player").to_owned();
            self.open_player(ctx, remote, title);
        }
        if let Some(path) = self.pending_folder.take() {
            self.go(ctx, path);
            return true;
        }
        if let Some(remote) = self.pending_read.take() {
            let title = remote.rsplit('/').next().unwrap_or("Mangá").to_owned();
            self.open_reader(ctx, remote, title);
        }
        if let Some((container, name)) = self.pending_container.take() {
            let source = match container.strip_prefix("file:") {
                Some(path) => ContainerSource::File(std::path::PathBuf::from(path)),
                None => ContainerSource::Remote(container),
            };
            self.reader_open_inner(ctx, source, name);
        }
        false
    }

    /// Token recusado. Antes de jogar a sessão fora, confere o cofre: outra thread ou instância pode
    /// já ter renovado o token que falhou aqui. O cofre fica como está mesmo quando não dá para
    /// resgatar: apagar aqui transformava um 403 passageiro (host bloqueando, conta fora do ar) em
    /// login obrigatório.
    fn apply_session_expired(&mut self, ctx: &egui::Context, e: String) {
        self.rx = None;
        if !self.adopt_fresher(ctx) {
            self.session.value = None;
            self.explorer.listing = None;
            self.session.note = Some(e);
            self.session.url = None;
            self.phase = Phase::LoggedOut;
        }
    }

    /// Falha de carregamento qualquer. No 401 vale a mesma conferência do token recusado: pode ser
    /// um token que o cofre já trocou.
    fn apply_failed(&mut self, ctx: &egui::Context, e: String) {
        self.session.url = None;
        self.rx = None;
        let vencida = e.contains("HTTP 401");
        if vencida && self.adopt_fresher(ctx) {
            return;
        }
        if vencida {
            self.session.value = None;
            self.explorer.listing = None;
            self.phase = Phase::LoggedOut;
        } else {
            self.phase = Phase::Error(e);
        }
    }

    /// Resultado da busca: o do servidor manda; vazio ou fora do ar, o catálogo local cobre.
    fn apply_searched(&mut self, result: Result<SearchResponse, String>) {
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

    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_reader(ctx);
        self.poll_session(ctx);
        // O proxy avisa quando a nuvem recusa o Cookie. Renovar aqui evita o 401 no player:
        // a requisição que falhou fica esperando e é repetida com o Cookie novo.
        let denied = self
            .player
            .proxy
            .as_ref()
            .map(|p| p.denied.swap(false, std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false);
        if denied {
            self.session.refresh(ctx);
        }
        self.update_presence();
        // Erro do mpv (link quebrado, TLS, codec) vira aviso: senão o player fica em 00:00 mudo.
        if let Some(player) = self.player.mpv.as_ref() {
            let mut guard = player.lock().unwrap();
            guard.poll_logs();
            let err = guard.take_mpv_error();
            drop(guard);
            if let Some(e) = err {
                self.player.error = Some(e);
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

    /// Volumes que a pasta aberta tem de fato, quando o catálogo de mangá diz que faltam. Fica fora das
    /// telas de catálogo, da busca e do contêiner de capítulos, onde `self.explorer.path` não é a pasta do título.
    /// Conta só [`is_volume`]: pasta guardada em contêiner fica sem selo, porque o número mentiria.
    fn manga_volume_gap(&self) -> Option<(usize, usize)> {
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

    fn show_connect_modal(&self) -> bool {
        self.explorer.listing.is_none() && !matches!(self.phase, Phase::Ready)
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter().clone();
        let full = ui.max_rect();
        if theme::is_twice() {
            paint_twice_background(&painter, full);
        } else {
            painter.rect_filled(full, CornerRadius::ZERO, BACKGROUND());
        }

        self.reader_keys(ui);

        // Player aberto também é overlay: sem isto, clicar fora do card navega por acidente.
        let has_overlay = self.overlay_open();
        let (browser_rect, transfer_rect) = layout_rects(full);

        ui.add_enabled_ui(!has_overlay, |ui| {
            self.browser_panel(ui, &painter, browser_rect);
            self.transfer_panel(ui, &painter, transfer_rect);
        });

        if !has_overlay {
            self.notices(ui, &painter, browser_rect);
        }

        self.overlays(ui, &painter, full);
        self.player_toast(ui, &painter, full);
    }

    /// Leitor de mangá: teclado. Setas/PageUp/PageDown respeitam o modo de leitura; espaço avança,
    /// Home/End vão às pontas, F alterna o encaixe, +/- o zoom e 0 volta a 100%.
    fn reader_keys(&mut self, ui: &mut egui::Ui) {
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

    /// Tem alguma coisa por cima do explorador? Com overlay aberto, o que está embaixo não recebe
    /// clique nem tecla.
    fn overlay_open(&self) -> bool {
        let player_open = self.player.mpv.is_some() && !self.player.hidden;
        self.show_connect_modal()
            || self.settings.modal.is_some()
            || self.downloads.confirm.is_some()
            || self.pl_delete.is_some()
            || player_open
            || self.reader.current.is_some()
    }

    /// Overlays, na ordem em que empilham: conexão, outro modal, player, leitor, confirmação e o
    /// menu de botão direito por cima de tudo.
    fn overlays(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        if self.show_connect_modal() {
            self.connect_modal(ui, painter, full);
        } else if let Some(modal) = self.settings.modal {
            self.other_modal(ui, painter, full, modal);
        }
        self.player_overlay(ui, painter, full);
        self.reader_overlay(ui, painter, full);
        self.pending_confirm(ui, painter, full);
        self.ctx_menu_ui(ui, painter, full);
    }

    /// Recado de erro do player, no pé da janela: um clique dispensa.
    fn player_toast(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        if let Some(err) = self.player.error.clone() {
            let r = Rect::from_center_size(
                pos2(full.center().x, full.bottom() - 30.0),
                vec2((full.width() - 80.0).min(760.0), 40.0),
            );
            draw_panel(&painter, r, RADIUS_TABLE);
            text(
                &painter,
                pos2(r.left() + 14.0, r.center().y - 9.0),
                &truncate(&err, 96),
                font(12.0, 400),
                DESTRUCTIVE(),
            );
            if ui
                .interact(r, ui.scope_id().with("player-toast"), Sense::click())
                .clicked()
            {
                self.player.error = None;
            }
        }
    }

    /// Os avisos do canto do explorador, empilhados: primeiro o da estrela (uma vez só) e depois o
    /// do acervo, que volta a cada período configurado.
    fn notices(&mut self, ui: &mut egui::Ui, p: &egui::Painter, panel: Rect) {
        let mut top = notice_top(panel);
        if !self.settings.current.star_notice_hidden {
            self.star_notice(ui, p, notice_rect(panel, top, STAR_NOTICE_H));
            top += STAR_NOTICE_H + NOTICE_GAP;
        }
        let due = acervo_notice_due(
            self.settings.current.acervo_notice_last,
            &self.settings.current.acervo_notice_period,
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
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 12.0),
            &title,
            font_title,
            FOREGROUND(),
        );
        let body = truncate_w(p, STAR_NOTICE_BODY, font_body.clone(), inner);
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 34.0),
            &body,
            font_body,
            MUTED(),
        );

        let (close, star) = star_notice_buttons(card);
        let closed = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: close,
                id: ui.scope_id().with("star-notice-close"),
                enabled: true,
                tooltip: "Fechar, já dei uma estrela",
            },
            Icon::Heart,
            "Já dei",
            false,
        )
        .clicked();
        let starred = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: star,
                id: ui.scope_id().with("star-notice-star"),
                enabled: true,
                tooltip: "Abrir o repositório no GitHub",
            },
            Icon::Star,
            "Dar estrela",
            true,
        )
        .clicked();
        if starred && let Err(e) = auth::open_url(STAR_NOTICE_URL) {
            self.player.error = Some(format!("abrir o GitHub: {e}"));
        }
        if closed || starred {
            self.settings.current.star_notice_hidden = true;
            let _ = settings::save(&self.settings.current);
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
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 10.0),
            &title,
            font_title,
            FOREGROUND(),
        );
        for (i, line) in [ACERVO_NOTICE_LINE_1, ACERVO_NOTICE_LINE_2]
            .into_iter()
            .enumerate()
        {
            let line = truncate_w(p, line, font_body.clone(), inner);
            let y = card.top() + 30.0 + i as f32 * 14.0;
            text(
                p,
                pos2(card.left() + 14.0, y),
                &line,
                font_body.clone(),
                MUTED(),
            );
        }
        let open = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: acervo_notice_button(card),
                id: ui.scope_id().with("acervo-notice-open"),
                enabled: true,
                tooltip: "Abrir o acervo no navegador",
            },
            Icon::Cloud,
            "Abrir o acervo",
            true,
        )
        .clicked();
        if open {
            if let Err(e) = auth::open_url(config::site_url()) {
                self.player.error = Some(format!("abrir o acervo: {e}"));
            }
            self.settings.current.acervo_notice_last = cache::now();
            let _ = settings::save(&self.settings.current);
        }
    }

    fn explorer_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let inner = rect.shrink(16.0);
        if inner.width() <= 40.0 || inner.height() <= 40.0 {
            return;
        }

        match &self.phase {
            Phase::Loading => {
                self.explorer.content_h = 0.0;
                centered(p, inner.center().x, inner.center().y - 10.0, "Carregando…");
                return;
            }
            Phase::Error(e) => {
                self.explorer.content_h = 0.0;
                let msg = format!("Falhou: {e}");
                centered(p, inner.center().x, inner.center().y - 30.0, &msg);
                let btn = Rect::from_center_size(
                    pos2(inner.center().x, inner.center().y + 18.0),
                    vec2(160.0, 36.0),
                );
                if secondary_button(
                    ui,
                    p,
                    ButtonSpec {
                        rect: btn,
                        id: ui.scope_id().with("inline-retry"),
                        enabled: true,
                        tooltip: "Recarregar pasta",
                    },
                    "Tentar de novo",
                )
                .clicked()
                {
                    self.refresh(ui.ctx());
                }
                return;
            }
            _ => {}
        }

        if self.playlists.active.is_some() {
            self.playlist_view(ui, p, inner);
            self.pl_cover_picker_ui(ui, p);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.search_page {
            self.search_results(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.catalog_mode {
            self.catalog_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.mangas_mode {
            self.mangas_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.reader.container.is_some() {
            self.container_view(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }

        if let Some(listing) = self.explorer.listing.take() {
            if listing.files.is_empty() {
                self.explorer.content_h = 0.0;
                icons::draw(
                    p,
                    Rect::from_center_size(
                        pos2(inner.center().x, inner.center().y - 24.0),
                        vec2(32.0, 32.0),
                    ),
                    Icon::Folder,
                    MUTED(),
                    2.0,
                );
                centered(
                    p,
                    inner.center().x,
                    inner.center().y + 4.0,
                    "Esta pasta está vazia",
                );
            } else {
                let action = match self.explorer.view {
                    View::Grid => self.grid(ui, p, inner, &listing.files),
                    View::List => self.table(ui, p, inner, &listing.files),
                };
                self.apply_explorer(ui.ctx(), action);
            }
            self.explorer.listing = Some(listing);
        }
        self.explorer_scrollbar(ui, p, inner);
    }

    fn catalog_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        if let Some((done, total)) = self.catalog.progress {
            self.explorer.content_h = 0.0;
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                &format!("Carregando catálogo… {done}/{total}"),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.catalog.error {
            self.explorer.content_h = 0.0;
            let msg = format!("Catálogo indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(
                pos2(rect.center().x, rect.center().y + 16.0),
                vec2(150.0, 36.0),
            );
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: btn,
                    id: ui.scope_id().with("catalog-retry"),
                    enabled: true,
                    tooltip: "Recarregar catálogo",
                },
                "Tentar de novo",
            )
            .clicked()
            {
                self.catalog.error = None;
                self.catalog.load_catalog(ui.ctx());
            }
            return;
        }
        let Some(entries) = self.catalog.entries.clone() else {
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                "Catálogo indisponível",
            );
            return;
        };

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.catalog.letter) {
            self.catalog.letter = value;
            self.explorer.scroll = 0.0;
        }

        let filtered: Vec<catalog::Entry> = entries
            .into_iter()
            .filter(|e| match self.catalog.letter {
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
            text(
                bp,
                pos2(r.center().x - tw / 2.0, r.center().y - 8.0),
                label,
                font(11.0, if active { 600 } else { 500 }),
                if active { WHITE() } else { FOREGROUND() },
            );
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
        if let Some((done, total)) = self.catalog.manga_progress {
            self.explorer.content_h = 0.0;
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                &format!("Carregando mangás… {done}/{total}"),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.catalog.manga_error {
            self.explorer.content_h = 0.0;
            let msg = format!("Catálogo de mangá indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(
                pos2(rect.center().x, rect.center().y + 16.0),
                vec2(150.0, 36.0),
            );
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: btn,
                    id: ui.scope_id().with("mangas-retry"),
                    enabled: true,
                    tooltip: "Recarregar catálogo de mangá",
                },
                "Tentar de novo",
            )
            .clicked()
            {
                self.catalog.manga_error = None;
                self.catalog.load_mangas(ui.ctx());
            }
            return;
        }
        if self.catalog.manga_entries.is_none() {
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                "Carregando mangás…",
            );
            self.catalog.load_mangas(ui.ctx());
            return;
        }

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.catalog.manga_letter) {
            self.catalog.manga_letter = value;
            self.explorer.scroll = 0.0;
        }

        // Busca própria: a caixa do topo filtra este catálogo (não consulta o acervo) e a barra de
        // letras recorta por inicial. A lista é memoizada pela chave abaixo: refiltrar 1.016 entradas
        // a cada quadro é desperdício num app que repinta enquanto o mouse anda.
        let key = (
            self.catalog.query.trim().to_owned(),
            self.catalog.manga_letter,
            self.catalog.manga_entries.as_ref().map_or(0, Vec::len),
        );
        if self.catalog.manga_filter_for.as_ref() != Some(&key) {
            self.catalog.manga_filter = filter_mangas(
                self.catalog.manga_entries.as_deref().unwrap_or(&[]),
                &key.0,
                key.1,
            );
            self.catalog.manga_filter_for = Some(key);
        }
        // `catalog_grid` precisa de `&mut self`: a lista sai e volta, sem clonar.
        let filtered = std::mem::take(&mut self.catalog.manga_filter);
        let grid = Rect::from_min_max(pos2(rect.left(), bar.bottom() + 10.0), rect.max);
        self.catalog_grid(ui, p, grid, &filtered, "vols");
        self.catalog.manga_filter = filtered;
    }

    /// Abre um capítulo do acervo (`cbz`/`cbr`/`rar`). Zip tem as páginas lidas por `Range` e o
    /// arquivo nunca desce inteiro; rar e servidor sem `Range` baixam uma vez para o cache. Em
    /// ambos os casos a primeira página aparece na abertura.
    fn open_reader(&mut self, ctx: &egui::Context, remote: String, title: String) {
        let Some(session) = self.session.value.clone() else {
            self.player.error =
                Some("sessão expirada: entre de novo para abrir o mangá".to_owned());
            return;
        };
        // Playlist e `--cbz` abrem o capítulo sem passar pela pasta dele: sem o catálogo de mangá a
        // série fica sem nome e sem o botão do site, como o player abrindo direto.
        if remote.starts_with("Mangás") && self.catalog.manga_entries.is_none() {
            self.catalog.load_mangas(ctx);
        }
        self.player.mpv = None;
        self.player.proxy = None;
        self.reader.close();
        let id = self.reader.next_seq();
        // shortcut: o cache guarda o arquivo inteiro do capítulo e nunca é limpo; limpar quando começar a incomodar.
        let file = reader_cache_file(&remote, &title);
        let start = self.reader.start_page(&remote);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.reader.current = Some(Reader {
            id,
            title: title.clone(),
            remote: remote.clone(),
            file: file.clone(),
            source: ReaderSource::File,
            loading: None,
            pages: Vec::new(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: self.settings.current.reader_fit_width,
            mode: ReaderMode::of(&self.settings.current),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: presence::now(),
            cancel: cancel.clone(),
        });
        prune_reader_cache(&self.reader.protected_files());
        let tx = self.reader.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                std::fs::create_dir_all(reader_cache_dir())
                    .map_err(|e| format!("pasta do leitor: {e}"))?;
                let (session, client) = session_client(session)?;
                // Zip: o diretório central remoto dá a lista e o `Range` dá a página pedida, sem
                // baixar o capítulo inteiro. Com o arquivo já no cache, o caminho local sai mais
                // barato que alguns blocos de rede.
                if !file.exists() && remote_is_zip(&client, &remote, &title) {
                    let tail = std::sync::Arc::new(RemoteTail::new());
                    match open_remote_contents(&client, &remote, start, Some(&cancel), &tail) {
                        Ok(RemoteContents::Chapters(chapters)) => {
                            return Ok(ReaderMsg::Chapters { id, chapters });
                        }
                        Ok(RemoteContents::Pages {
                            pages,
                            index,
                            image,
                            len,
                        }) => {
                            return Ok(ReaderMsg::Opened {
                                id,
                                pages,
                                index,
                                image,
                                source: ReaderSource::Remote {
                                    client,
                                    session,
                                    remote,
                                    len,
                                    tail,
                                },
                            });
                        }
                        // Servidor sem `Range`, zip estranho ou rede fora: baixar e abrir como antes.
                        Err(_) => {}
                    }
                }
                if !file.exists() {
                    let pause = std::sync::atomic::AtomicBool::new(false);
                    let mut note = LoadingNote {
                        tx: &tx,
                        ctx: &ctx2,
                        id,
                        last: None,
                    };
                    client
                        .download(
                            &remote,
                            &file,
                            &mut |done, total| note.report(done, total),
                            &cancel,
                            &pause,
                        )
                        .map_err(|e| e.to_string())?;
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed {
                id,
                index: None,
                error,
            }));
            ctx2.request_repaint();
        });
    }

    /// Abre um capítulo guardado dentro de um contêiner: extrai para o cache (uma vez) e segue como
    /// qualquer outro arquivo local.
    fn reader_open_inner(&mut self, ctx: &egui::Context, source: ContainerSource, name: String) {
        let Some(session) = self.session.value.clone() else {
            self.player.error =
                Some("sessão expirada: entre de novo para abrir o capítulo".to_owned());
            return;
        };
        let remote = match &source {
            ContainerSource::Remote(remote) => format!("{remote}/{name}"),
            ContainerSource::File(path) => format!("{}/{name}", path.display()),
        };
        let start = self.reader.start_page(&remote);
        let file = reader_cache_file(&remote, &name);
        self.reader.close();
        let id = self.reader.next_seq();
        self.reader.current = Some(Reader {
            id,
            title: name.clone(),
            remote,
            file: file.clone(),
            source: ReaderSource::File,
            loading: None,
            pages: Vec::new(),
            index: 0,
            status: ReaderStatus::Loading,
            texture: None,
            cache: std::collections::HashMap::new(),
            pending: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            fit_width: self.settings.current.reader_fit_width,
            mode: ReaderMode::of(&self.settings.current),
            webtoon_scroll: 0.0,
            webtoon_step: 0.0,
            webtoon_anchor: None,
            ratios: std::collections::HashMap::new(),
            started: presence::now(),
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
        prune_reader_cache(&self.reader.protected_files());
        let tx = self.reader.tx.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let msg = (|| -> Result<ReaderMsg, String> {
                if !file.exists() {
                    // Sem a pasta do cache, extrair de um contêiner falha com "caminho não encontrado".
                    std::fs::create_dir_all(reader_cache_dir())
                        .map_err(|e| format!("pasta do leitor: {e}"))?;
                    match &source {
                        ContainerSource::File(container) => {
                            chapter::extract(container, &name, &file)?
                        }
                        ContainerSource::Remote(container) => {
                            let (_, client) = session_client(session)?;
                            // Zip se lê pelo diretório central, sem baixar o contêiner. Rar não tem
                            // índice remoto, então baixa uma vez para o cache e extrai dali, que é o
                            // mesmo caminho de quando o contêiner já estava em disco.
                            if chapter::kind_of(&container) == chapter::Kind::Zip {
                                let mut source =
                                    RemoteZip::open(&client, container.clone(), None, None)?;
                                chapter::extract_from(&mut source, &name, &file)?;
                            } else {
                                let nome = std::path::Path::new(&container)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("container")
                                    .to_owned();
                                let baixado = reader_cache_file(&container, &nome);
                                if !baixado.exists() {
                                    let parar = std::sync::atomic::AtomicBool::new(false);
                                    let pausa = std::sync::atomic::AtomicBool::new(false);
                                    let mut note = LoadingNote {
                                        tx: &tx,
                                        ctx: &ctx2,
                                        id,
                                        last: None,
                                    };
                                    client
                                        .download(
                                            &container,
                                            &baixado,
                                            &mut |done, total| note.report(done, total),
                                            &parar,
                                            &pausa,
                                        )
                                        .map_err(|e| e.to_string())?;
                                }
                                chapter::extract(&baixado, &name, &file)?;
                            }
                        }
                    }
                }
                open_contents(id, &file, start)
            })();
            let _ = tx.send(msg.unwrap_or_else(|error| ReaderMsg::Failed {
                id,
                index: None,
                error,
            }));
            ctx2.request_repaint();
        });
    }

    /// Id no MyAnimeList da série que está no player, pela mesma resolução que o presence usa.
    fn player_mal_id(&self) -> Option<i64> {
        presence::resolve_media(
            self.player.remote.as_deref(),
            &self.player.title,
            self.catalog.entries.as_deref(),
        )
        .mal_id
    }

    fn update_presence(&mut self) {
        self.presence
            .set_generic(self.settings.current.discord_presence_style == "generico");
        if !self.settings.current.discord_presence {
            self.presence.update(presence::State::Disabled);
            return;
        }
        if let Some(ext) = self.external_proc.as_mut() {
            if !matches!(ext.child.try_wait(), Ok(None)) {
                self.external_proc = None;
            }
        }
        let catalog = self.catalog.entries.as_deref();
        let state = if let Some(r) = &self.reader.current {
            let series = self
                .catalog
                .manga_entries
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
                presence::resolve_media(self.player.remote.as_deref(), &self.player.title, catalog);
            let (start, end) = if p.paused() {
                (None, None)
            } else {
                let pos = p.time_pos().max(0.0);
                let dur = p.duration().max(0.0);
                let now = presence::now();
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

    /// Guarda em que página o capítulo aberto está. Só escreve quando muda de verdade: no contínuo o
    /// índice anda enquanto rola, e regravar a cada quadro seria I/O à toa.

    /// Última página pediu a próxima: abre o capítulo seguinte da mesma pasta, ou o próximo capítulo
    /// guardado no contêiner aberto.
    fn reader_next_chapter(&mut self, ctx: &egui::Context) {
        let Some(reader) = &self.reader.current else {
            return;
        };
        if reader.pages.is_empty() {
            return;
        }
        let name = reader
            .remote
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        // Dentro de um contêiner o próximo é o próximo capítulo da lista dele; no fim da lista,
        // continua no arquivo seguinte da pasta (o acervo põe `Caps. 1-100.zip` e `Caps. 101-200.zip`
        // lado a lado) em vez de parar no fim do primeiro.
        let mut from = name.clone();
        if let Some(container) = self.reader.container.clone()
            && container.chapters.iter().any(|chapter| *chapter == name)
        {
            if let Some(next) = next_chapter(container.chapters.iter().map(String::as_str), &name) {
                self.reader_open_inner(ctx, container.source.clone(), next);
                return;
            }
            from = container.title.clone();
        }
        let Some(listing) = &self.explorer.listing else {
            return;
        };
        if let Some(next) = next_chapter(listing.files.iter().map(|file| file.name.as_str()), &from)
        {
            let remote = join_path(&self.explorer.path, &next);
            self.open_reader(ctx, remote, next);
            return;
        }
        self.reader_next_folder(ctx);
    }

    /// Fim da pasta: se ela é uma versão dentro de um título (`Abara (2005)/Versão Chrono`), segue para
    /// o primeiro capítulo da versão seguinte em vez de parar no fim do primeiro volume.
    fn reader_next_folder(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.value.clone() else {
            return;
        };
        let Some((parent, folder)) = self.explorer.path.rsplit_once('/') else {
            return;
        };
        // Fora de uma pasta de título o vizinho é outro mangá: emendar ali seria ler o título errado.
        if !is_title_folder(parent.rsplit('/').next().unwrap_or_default()) {
            return;
        }
        let Some(reader) = self
            .reader
            .current
            .as_ref()
            .filter(|reader| !reader.pages.is_empty())
        else {
            return;
        };
        let id = reader.id;
        let (parent, folder) = (parent.to_owned(), folder.to_owned());
        let tx = self.reader.tx.clone();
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

    fn reader_zoom_by(&mut self, delta: f32) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = reader_zoom_step(reader.zoom, delta);
        }
    }

    fn reader_zoom_scale(&mut self, factor: f32) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = reader_zoom_mul(reader.zoom, factor);
        }
    }

    fn reader_reset_zoom(&mut self) {
        if let Some(reader) = &mut self.reader.current {
            reader.zoom = 1.0;
            reader.pan = egui::Vec2::ZERO;
        }
    }

    fn reader_toggle_fit(&mut self) {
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
    fn reader_mal_id(&self) -> Option<i64> {
        let remote = &self.reader.current.as_ref()?.remote;
        manga::series_for(self.catalog.manga_entries.as_deref().unwrap_or(&[]), remote)?.mal_id
    }

    /// Id no AniList da série aberta, quando ela veio de lá e não tem par no MAL: é o caso em que o
    /// botão do leitor aponta para o AniList em vez do MyAnimeList.
    fn reader_anilist_id(&self) -> Option<i64> {
        let remote = &self.reader.current.as_ref()?.remote;
        manga::anilist_id(manga::series_for(
            self.catalog.manga_entries.as_deref().unwrap_or(&[]),
            remote,
        )?)
    }

    fn reader_cycle_mode(&mut self) {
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

    fn reader_goto(&mut self, ctx: &egui::Context, index: usize) {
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

    fn poll_reader(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        while let Ok(msg) = self.reader.rx.try_recv() {
            // Contêiner não é capítulo: o leitor sai de cena e o acervo lista os capítulos de dentro.
            if let ReaderMsg::Chapters { id, chapters } = &msg
                && let Some(reader) = self
                    .reader
                    .current
                    .as_ref()
                    .filter(|reader| reader.id == *id)
            {
                let source = if reader.file.exists() {
                    ContainerSource::File(reader.file.clone())
                } else {
                    ContainerSource::Remote(reader.remote.clone())
                };
                let container = Container {
                    source,
                    title: reader.title.clone(),
                    chapters: chapters.clone(),
                };
                // Antes do `close()`, que poda o cache: o contêiner precisa estar registrado.
                self.reader.container = Some(container);
                self.reader.close();
                self.explorer.scroll = 0.0;
                changed = true;
                continue;
            }
            // A pasta acabou e o próximo capítulo já veio resolvido da outra versão do título.
            if let ReaderMsg::NextChapter { id, remote, title } = &msg
                && self
                    .reader
                    .current
                    .as_ref()
                    .is_some_and(|reader| reader.id == *id)
            {
                self.open_reader(ctx, remote.clone(), title.clone());
                changed = true;
                continue;
            }
            let Some(reader) = &mut self.reader.current else {
                continue;
            };
            changed |=
                apply_reader_msg(reader, msg, |name, img| Some(texture_from(ctx, name, img)));
        }
        if changed {
            ctx.request_repaint();
        }
        if let Some(reader) = &mut self.reader.current {
            trim_reader_cache(reader);
        }
        // Preenche o que faltar (página atual e vizinhas); sem nada faltando, não faz nada.
        self.reader_prefetch(ctx);
        self.reader.save_progress();
    }

    /// Decodifica em segundo plano a página atual e as vizinhas (`atual ± PREFETCH`), para a virada
    /// não pagar decode. Medido nos volumes do acervo: abrir o arquivo custa ~7 ms e decodificar
    /// domina (10–45 ms por página), então vale decodificar adiantado.
    fn reader_prefetch(&mut self, ctx: &egui::Context) {
        let Some(reader) = &mut self.reader.current else {
            return;
        };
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
        let source = reader.source.clone();
        let cancel = reader.cancel.clone();
        let tx = self.reader.tx.clone();
        for index in wanted {
            reader.pending.insert(index);
            let name = reader.pages[index].clone();
            let file = file.clone();
            let source = source.clone();
            let cancel = cancel.clone();
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let msg = match read_page(&source, &file, &name, Some(&cancel))
                    .and_then(|bytes| chapter::decode(&bytes))
                {
                    Ok(image) => ReaderMsg::Page { id, index, image },
                    Err(error) => ReaderMsg::Failed {
                        id,
                        index: Some(index),
                        error,
                    },
                };
                let _ = tx.send(msg);
                ctx.request_repaint();
            });
        }
    }

    /// Grade de capas do catálogo. `unit` é o rótulo da contagem: `eps` no anime, `vols` no mangá.

    /// Barra de baixo do explorador: a contagem do que está aberto e as ações em lote.
    fn explorer_footer(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        p.rect_filled(
            rect,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: RADIUS_CARD,
                se: RADIUS_CARD,
            },
            SECONDARY_HALF(),
        );
        p.hline(
            rect.left()..=rect.right(),
            rect.top(),
            Stroke::new(1.0, BORDER_HALF()),
        );

        if let Some(id) = self.playlists.active {
            if let Some(pl) = self.playlists.store.get(id) {
                let cy = rect.center().y;
                let mut x = rect.left() + 14.0;
                x += draw_badge(
                    p,
                    pos2(x, cy - 15.0),
                    &pl.items.len().to_string(),
                    "episódios",
                    Icon::Play,
                ) + 10.0;
                let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
                if bytes > 0 {
                    text(
                        p,
                        pos2(x, cy - 8.0),
                        &format_size(bytes),
                        font(12.0, 500),
                        MUTED(),
                    );
                }
                return;
            }
        }

        if let Some(container) = &self.reader.container {
            let cy = rect.center().y;
            let count = container.chapters.len().to_string();
            draw_badge(
                p,
                pos2(rect.left() + 14.0, cy - 15.0),
                &count,
                "capítulos",
                Icon::File,
            );
            return;
        }

        let stacked = rect.height() > 44.0;
        let mut x = self.footer_counts(p, rect, rect.top() + 22.0);
        if stacked {
            x = rect.left() + 14.0;
        }
        let cy = rect.bottom() - 22.0;

        // Selo de incompleto: o catálogo de mangá diz quantos volumes a série tem; a pasta aberta mostra
        // menos capítulos que isso.
        if let Some((have, want)) = self.manga_volume_gap() {
            x += draw_badge(
                p,
                pos2(x, cy - 15.0),
                &format!("{have}/{want}"),
                "volumes",
                Icon::Info,
            ) + 12.0;
        }

        self.footer_folder_buttons(ui, p, x, cy);
        self.footer_selection(ui, p, rect, cy, stacked);
    }

    /// Contagem da pasta aberta: pastas, arquivos e o tamanho somado. Devolve o x livre à direita.
    fn footer_counts(&self, p: &egui::Painter, rect: Rect, cy: f32) -> f32 {
        let (folders, files, bytes) = self.explorer.counts();
        let mut x = rect.left() + 14.0;

        x += draw_badge(
            p,
            pos2(x, cy - 15.0),
            &folders.to_string(),
            "pastas",
            Icon::Folder,
        ) + 8.0;
        x += draw_badge(
            p,
            pos2(x, cy - 15.0),
            &files.to_string(),
            "arquivos",
            Icon::File,
        ) + 12.0;
        if bytes > 0 {
            let bw = text_width_p(p, &format_size(bytes), font(12.0, 500));
            text(
                p,
                pos2(x, cy - 8.0),
                &format_size(bytes),
                font(12.0, 500),
                MUTED(),
            );
            x += bw + 12.0;
        }
        x
    }

    /// Os dois botões da pasta aberta: mandar a pasta inteira para a playlist ou streamar em sequência.
    fn footer_folder_buttons(&mut self, ui: &mut egui::Ui, p: &egui::Painter, x: f32, cy: f32) {
        // Pasta inteira para a playlist ou streaming direto em sequência.
        let folder_items = self.explorer.folder_items();
        let folder_btn = Rect::from_min_size(pos2(x, cy - 16.0), vec2(150.0, 32.0));
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: folder_btn,
                id: ui.scope_id().with("pl-add-folder"),
                enabled: !folder_items.is_empty(),
                tooltip: "Adicionar todos os vídeos desta pasta à playlist",
            },
            "Adicionar pasta",
        )
        .clicked()
        {
            self.playlists.picker_anchor = Some(folder_btn);
            self.add_to_playlist(folder_items.clone());
        }
        if self.explorer.selected.is_empty() && !folder_items.is_empty() {
            let stream_btn =
                Rect::from_min_size(pos2(folder_btn.right() + 8.0, cy - 16.0), vec2(138.0, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: stream_btn,
                    id: ui.scope_id().with("folder-stream"),
                    enabled: true,
                    tooltip: "Reproduzir todos os episódios desta pasta em sequência",
                },
                "Streamar pasta",
            )
            .clicked()
            {
                self.queue = folder_items;
                self.queue_pos = 0;
                self.play_queue_current(ui.ctx());
            }
        }
    }

    /// Ações dos itens marcados, à direita: baixar em lote, adicionar à playlist e limpar a seleção.
    fn footer_selection(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        cy: f32,
        stacked: bool,
    ) {
        // Ações de seleção à direita (download em lote ainda não existe no núcleo: botão desabilitado).
        let sel_count = self.explorer.selected.len();
        let mut rx = rect.right() - 14.0;
        let dl_w = 160.0;
        rx -= dl_w;
        let dl_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(dl_w, 36.0));
        let dl_tip = if sel_count > 0 {
            "Baixar os marcados: entram na fila de downloads"
        } else {
            "Marque itens no checkbox para baixar em lote"
        };
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: dl_rect,
                id: ui.scope_id().with("bulk-dl"),
                enabled: sel_count > 0,
                tooltip: dl_tip,
            },
            "Baixar selecionados",
        )
        .clicked()
        {
            let items = self.explorer.selected_items();
            for item in items {
                self.start_download(ui.ctx(), item.path, item.name, item.size);
            }
        }

        if sel_count > 0 {
            let items = self.explorer.selected_items();

            rx -= 8.0;
            let add_w = 168.0;
            rx -= add_w;
            let add_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(add_w, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: add_rect,
                    id: ui.scope_id().with("pl-add-selected"),
                    enabled: true,
                    tooltip: "Adicionar os marcados à playlist",
                },
                "Adicionar à playlist",
            )
            .clicked()
            {
                self.playlists.picker_anchor = Some(add_rect);
                self.add_to_playlist(items);
            }

            rx -= 8.0;
            let clr_w = 72.0;
            rx -= clr_w;
            let clr_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(clr_w, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: clr_rect,
                    id: ui.scope_id().with("bulk-clear"),
                    enabled: true,
                    tooltip: "Limpar seleção",
                },
                "Limpar",
            )
            .clicked()
            {
                self.explorer.selected.clear();
            }
            let sel_label = if sel_count == 1 {
                "1 selecionado".to_owned()
            } else {
                format!("{sel_count} selecionados")
            };
            let sw = text_width_p(p, &sel_label, font(12.0, 500));
            let label_right = if stacked {
                rect.right() - 14.0
            } else {
                rx - 12.0
            };
            text(
                p,
                pos2(label_right - sw, rect.top() + 14.0),
                &sel_label,
                font(12.0, 500),
                FOREGROUND(),
            );
        }
    }

    /// Volume salvo do tipo atual: vídeo e áudio têm valores próprios, ambos começam em 70%.
    fn saved_player_volume(&self) -> u32 {
        if self.player.audio {
            self.settings.current.volume_audio
        } else {
            self.settings.current.volume_video
        }
    }
}

/// Etiqueta do cabeçalho do leitor (modo, encaixe, zoom) e a do AniList: mesmo fundo redondo, com o
/// texto ou a marca por cima.
#[derive(Clone, Copy)]
struct PillSpec<'a> {
    rect: Rect,
    id: egui::Id,
    /// Ligada (o modo em uso) pinta o fundo com o acento e o texto forte; desligada fica em cinza.
    active: bool,
    tooltip: &'a str,
}

/// Etiqueta clicável do cabeçalho do leitor, com o texto por cima do fundo.
fn reader_pill(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: PillSpec,
    label: &str,
) -> egui::Response {
    let PillSpec {
        rect,
        id,
        active,
        tooltip,
    } = spec;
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
    text(
        p,
        pos2(rect.center().x - w / 2.0, rect.center().y - 7.0),
        label,
        font(11.5, 600),
        color,
    );
    resp
}

/// Pílula com a marca do AniList no lugar do texto: mesmo fundo, mesmo tamanho e mesma cor da do
/// MAL, para as duas se lerem como o mesmo botão.
fn reader_pill_anilist(ui: &mut egui::Ui, p: &egui::Painter, spec: PillSpec) -> egui::Response {
    let PillSpec {
        rect, id, tooltip, ..
    } = spec;
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    let bg = if resp.hovered() {
        Color32::from_rgb(28, 28, 36)
    } else {
        Color32::from_rgb(20, 20, 26)
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    let marca = Rect::from_center_size(rect.center(), vec2(15.0, 15.0));
    icons::draw_anilist(p, ui.ctx(), marca, MUTED());
    resp
}

/// Botão do player: 44x44, ícone branco e realce redondo de 10% no hover.
fn player_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    icon: Icon,
    size: f32,
) -> egui::Response {
    let ButtonSpec {
        rect,
        id,
        enabled,
        tooltip,
    } = spec;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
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
    icons::draw(
        p,
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        color,
        2.0,
    );
    resp
}

/// Número dentro do ícone circular (o "10" de voltar/avançar).
fn player_num(p: &egui::Painter, rect: Rect, label: &str) {
    let tw = text_width_p(p, label, font(7.0, 700));
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 4.5),
        label,
        font(7.0, 700),
        WHITE(),
    );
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
                let radius = vec2(
                    w * rect.width() * angle.cos(),
                    h * rect.height() * angle.sin(),
                );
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

fn load_saved() -> Result<Option<Value>, String> {
    let Some(raw) = vault::load()? else {
        return Ok(None);
    };
    let session: Value =
        serde_json::from_str(&raw).map_err(|e| format!("sessão salva inválida: {e}"))?;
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

/// Quantas vezes a listagem inicial é tentada antes de desistir da sessão salva.
const AUTH_ATTEMPTS: u32 = 3;

/// O que fazer quando a listagem inicial falha.
#[derive(Debug, PartialEq)]
enum LoadStep {
    /// 401/403: renova a sessão e tenta de novo.
    Retry,
    /// 401/403 na última tentativa, ou refresh recusado: cai no login.
    Denied,
    /// Rede, servidor fora, resposta estranha: tela de erro com "Tentar de novo".
    Fail,
}

fn load_step(err: &anitsu::Error, attempt: u32) -> LoadStep {
    let denied = matches!(
        err,
        anitsu::Error::Status {
            status: 401 | 403,
            ..
        }
    );
    match (denied, attempt >= AUTH_ATTEMPTS) {
        (false, _) => LoadStep::Fail,
        (true, true) => LoadStep::Denied,
        (true, false) => LoadStep::Retry,
    }
}

/// A conta entrou no Discord mas o acervo não a aceita (novo cadastro, inativo ou removido).
fn denied_note(err: &str) -> String {
    format!(
        "o acervo não liberou esta conta ({err}). Entre com outra conta do Discord que tenha acesso."
    )
}

/// Carrega a sessão salva e lista o acervo. Em `401`/`403` renova e tenta de novo:
/// o relógio local não é confiável para dizer que o token ainda vale, e uma conta sem
/// acesso precisa sair do loop em vez de repetir o erro para sempre.
fn load_msg() -> Msg {
    let mut session = match load_saved() {
        Ok(None) => return Msg::LoggedOut,
        Ok(Some(session)) => session,
        Err(e) => return Msg::Failed(e.to_string()),
    };
    let mut last = String::new();
    for attempt in 1..=AUTH_ATTEMPTS {
        let (current, client) = match session_client(session) {
            Ok(pair) => pair,
            Err(Failure::Session(e)) => return Msg::SessionExpired(e),
            Err(e) => return Msg::Failed(e.to_string()),
        };
        match client.list("") {
            Ok(listing) => {
                let avatar = fetch_avatar(&current);
                let discord_name = discord_name(&current);
                return Msg::Loaded(Loaded {
                    session: current,
                    listing,
                    path: String::new(),
                    avatar,
                    discord_name,
                });
            }
            Err(e) => match load_step(&e, attempt) {
                LoadStep::Fail => return Msg::Failed(e.to_string()),
                LoadStep::Retry => {
                    last = e.to_string();
                    match refresh_shared(&current) {
                        Ok(fresh) => session = fresh,
                        Err(err) => return Msg::SessionExpired(denied_note(&err.to_string())),
                    }
                }
                LoadStep::Denied => return Msg::SessionExpired(denied_note(&e.to_string())),
            },
        }
    }
    Msg::SessionExpired(denied_note(&last))
}

/// Uma renovação por vez. A API gira o refresh token a cada renovação (ver API-ANITSU.md): duas
/// threads gastando o mesmo token fazem a segunda ser recusada, e a recusa derrubava a sessão.
/// `ja_renovada` diz se o cofre já tem uma sessão melhor, checado dentro do cadeado: quem chega
/// depois não gasta o token de novo, só usa o resultado de quem renovou.
fn refresh_once<F, G>(session: &Value, ja_renovada: G, fetch: F) -> Result<Value, auth::Error>
where
    G: Fn(&Value) -> Option<Value>,
    F: FnOnce(&Value) -> Result<Value, auth::Error>,
{
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(fresher) = ja_renovada(session) {
        return Ok(fresher);
    }
    fetch(session)
}

fn refresh_shared(session: &Value) -> Result<Value, auth::Error> {
    // As capturas do README rodam com uma cópia do cofre: renovar ali giraria o token de verdade e
    // derrubaria a sessão de quem está logado.
    if std::env::var_os("ANIGUI_NO_REFRESH").is_some() {
        return Ok(session.clone());
    }
    let fresh = refresh_once(session, fresher_saved, |atual| match auth::refresh(atual) {
        Ok(fresh) => Ok(fresh),
        // A recusa pode ser o token girado por outra instância entre a checagem e a chamada.
        Err(e) => match fresher_saved(atual) {
            Some(fresher) => Ok(fresher),
            None => Err(e),
        },
    })?;
    save_session(&fresh);
    Ok(fresh)
}

/// Sessão do cofre que já vale mais que esta: outra thread ou instância renovou enquanto esta
/// esperava, e gastar o mesmo refresh token de novo só queimaria a sessão.
fn fresher_saved(current: &Value) -> Option<Value> {
    let saved = load_saved().ok().flatten()?;
    is_fresher(current, &saved, auth::now()).then_some(saved)
}

/// O cofre guarda uma sessão de outra geração, e ela ainda vale?
fn is_fresher(current: &Value, saved: &Value, now: i64) -> bool {
    saved["access_token"].as_str().is_some()
        && saved["access_token"] != current["access_token"]
        && !auth::needs_refresh(saved, now)
}

/// Grava a sessão no cofre. Falhar em silêncio aqui perde o refresh token novo para sempre: o
/// antigo já foi girado e não vale mais.
fn save_session(session: &Value) {
    let gravado = serde_json::to_string(session)
        .map_err(|e| e.to_string())
        .and_then(|text| vault::save(&text));
    if let Err(e) = gravado {
        eprintln!("sessão não gravada no cofre: {e}");
    }
}

fn session_client(session: Value) -> Result<(Value, anitsu::Client), Failure> {
    let session = if auth::needs_refresh(&session, auth::now()) {
        if session["refresh_token"].as_str().is_none() {
            return Err(Failure::Session(
                "sessão salva sem refresh_token".to_owned(),
            ));
        }
        refresh_shared(&session).map_err(|e| {
            if e.is_auth() {
                Failure::Session(e.to_string())
            } else {
                Failure::Other(e.to_string())
            }
        })?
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
    let mut url =
        url::Url::parse(&format!("{}/api/download", config::nuvem_url())).expect("URL da config");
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
        (ReaderMode::Ltr, true) | (ReaderMode::Rtl, false) | (ReaderMode::Webtoon, true) => {
            ReaderNav::Prev
        }
        _ => ReaderNav::Next,
    }
}

const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 4.0;
const ZOOM_STEP: f32 = 0.15;

/// Zoom arredondado ao ponto percentual: evita 1.1500001 no rótulo e no clamp.
fn round_zoom(zoom: f32) -> f32 {
    (zoom * 100.0)
        .round()
        .clamp(ZOOM_MIN * 100.0, ZOOM_MAX * 100.0)
        / 100.0
}

fn reader_zoom_step(zoom: f32, delta: f32) -> f32 {
    round_zoom(zoom + delta)
}

fn reader_zoom_mul(zoom: f32, factor: f32) -> f32 {
    round_zoom(zoom * factor)
}

/// Pasta de título do acervo: termina com o ano entre parênteses (`Abara (2005)`). É o que separa
/// "outra versão do mesmo mangá" (`Versão Panini`) de "o mangá seguinte da letra" (`Bakuman (2008)`).
fn is_title_folder(name: &str) -> bool {
    let Some(year) = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
    else {
        return false;
    };
    year.1.len() == 4 && year.1.chars().all(|digit| digit.is_ascii_digit())
}

/// Primeiro capítulo de uma pasta listada, em ordem natural.
fn first_chapter<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    names
        .filter(|name| chapter::is_chapter(name))
        .min_by(|a, b| natural_cmp(a, b))
        .map(str::to_owned)
}

/// Pastas depois de `after`, em ordem natural.
fn next_folders<'a>(dirs: impl Iterator<Item = &'a str>, after: &str) -> Vec<String> {
    let mut names: Vec<&str> = dirs.collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    match names.iter().position(|name| *name == after) {
        Some(pos) => names[pos + 1..]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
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
fn filter_mangas(
    entries: &[catalog::Entry],
    query: &str,
    letter: Option<char>,
) -> Vec<catalog::Entry> {
    let by_letter = |e: &&catalog::Entry| match letter {
        None => true,
        Some(letter) => catalog::initial_letter(&e.name) == Some(letter),
    };
    if query.is_empty() {
        entries.iter().filter(by_letter).cloned().collect()
    } else {
        catalog::search(entries, query)
            .into_iter()
            .filter(by_letter)
            .cloned()
            .collect()
    }
}

/// Link do MyAnimeList do botão do cabeçalho. `manga` separa as duas seções do site.
fn mal_url(manga: bool, id: i64) -> String {
    let kind = if manga { "manga" } else { "anime" };
    format!("https://myanimelist.net/{kind}/{id}")
}

/// Ficha no AniList, para a série que não tem par no MyAnimeList.
fn anilist_url(manga: bool, id: i64) -> String {
    let kind = if manga { "manga" } else { "anime" };
    format!("https://anilist.co/{kind}/{id}")
}

/// Próximo capítulo depois de `current`, em ordem natural. Só nome que abre no leitor entra na conta.
fn next_chapter<'a>(names: impl Iterator<Item = &'a str>, current: &str) -> Option<String> {
    let mut chapters: Vec<&str> = names.filter(|name| chapter::is_chapter(name)).collect();
    chapters.sort_by(|a, b| natural_cmp(a, b));
    let pos = chapters.iter().position(|name| *name == current)?;
    chapters.get(pos + 1).map(|name| (*name).to_owned())
}

enum ReaderMsg {
    /// `index` é a página em que o leitor começa: a que ficou salva do capítulo, ou a primeira.
    Opened {
        id: u64,
        pages: Vec<String>,
        index: usize,
        image: image::RgbaImage,
        source: ReaderSource,
    },
    /// O arquivo é um contêiner: guarda capítulos, não páginas (o acervo tem `Caps. 101-200.zip`
    /// com 100 `.zip` dentro).
    Chapters { id: u64, chapters: Vec<String> },
    Page {
        id: u64,
        index: usize,
        image: image::RgbaImage,
    },
    /// Quanto do arquivo do capítulo (o `.rar`, ou o contêiner de onde ele sai) já desceu. O
    /// leitor desenha a barra com isto enquanto não tem página nenhuma para mostrar.
    Progress { id: u64, done: u64, total: u64 },
    /// `index` diz de qual página veio a falha: só a página atual derruba o leitor, vizinha
    /// que falhou é ignorada (a virada tenta de novo).
    Failed {
        id: u64,
        index: Option<usize>,
        error: String,
    },
    /// A pasta acabou e o próximo capítulo está na versão seguinte do mesmo título: já resolvido na
    /// thread, é só abrir.
    NextChapter {
        id: u64,
        remote: String,
        title: String,
    },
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
    block: std::sync::Arc<Vec<u8>>,
    block_start: u64,
    /// Fechar o leitor no meio de uma página não precisa esperar o resto dos blocos descer.
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
    /// Onde o bloco do fim fica guardado entre as páginas do capítulo.
    tail: Option<&'a RemoteTail>,
}

/// Bloco do fim do arquivo, que é o mesmo em toda página: o zip relê o diretório central cada vez que
/// abre, e guardá-lo aqui economiza uma requisição por página. Preenchido pela primeira leitura.
type RemoteTail = std::sync::OnceLock<std::sync::Arc<Vec<u8>>>;

const REMOTE_BLOCK: u64 = 256 * 1024;

/// Início do último bloco do arquivo, onde fica o fim do diretório central.
fn tail_start(len: u64) -> u64 {
    len.saturating_sub(1) / REMOTE_BLOCK * REMOTE_BLOCK
}

impl<'a> RemoteZip<'a> {
    fn open(
        client: &'a anitsu::Client,
        remote: String,
        cancel: Option<&'a std::sync::atomic::AtomicBool>,
        tail: Option<&'a RemoteTail>,
    ) -> Result<Self, String> {
        let probe = client.probe(&remote).map_err(|e| e.to_string())?;
        if !probe.partial || probe.total == 0 {
            return Err("servidor não aceita Range".to_owned());
        }
        Ok(Self::with_len(client, remote, probe.total, cancel, tail))
    }

    /// Mesmo leitor com o tamanho já sabido: cada página seguinte economiza um `probe`.
    fn with_len(
        client: &'a anitsu::Client,
        remote: String,
        len: u64,
        cancel: Option<&'a std::sync::atomic::AtomicBool>,
        tail: Option<&'a RemoteTail>,
    ) -> Self {
        Self {
            client,
            remote,
            len,
            pos: 0,
            block: std::sync::Arc::new(Vec::new()),
            block_start: 0,
            cancel,
            tail,
        }
    }

    /// Busca o bloco que cobre `pos` (e pelo menos `want` bytes), sem passar do fim do arquivo.
    fn fill(&mut self, want: usize) -> std::io::Result<()> {
        if self
            .cancel
            .is_some_and(|cancel| cancel.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(std::io::Error::other("leitura cancelada"));
        }
        let start = self.pos - self.pos % REMOTE_BLOCK;
        // O bloco do fim é sempre o mesmo: depois da primeira leitura, vem da semente em vez da rede.
        let tail = start == tail_start(self.len);
        if tail && let Some(guardado) = self.tail.and_then(|tail| tail.get()) {
            self.block = std::sync::Arc::clone(guardado);
            self.block_start = start;
            return Ok(());
        }
        let span = REMOTE_BLOCK.max(want as u64);
        let end = (start + span - 1).min(self.len.saturating_sub(1));
        let block = std::sync::Arc::new(
            self.client
                .range(&self.remote, start, end)
                .map_err(|e| std::io::Error::other(e.to_string()))?,
        );
        if tail && let Some(semente) = self.tail {
            let _ = semente.set(std::sync::Arc::clone(&block));
        }
        self.block = block;
        self.block_start = start;
        Ok(())
    }
}

impl std::io::Read for RemoteZip<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let inside =
            self.pos >= self.block_start && (self.pos - self.block_start) < self.block.len() as u64;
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

/// De onde saem as páginas de um capítulo: do arquivo em cache (o caso de sempre) ou do zip remoto,
/// uma página por `Range` — é o que evita baixar um `.cbz` de capítulo único inteiro para ver a
/// primeira página.
#[derive(Clone)]
enum ReaderSource {
    File,
    /// Zip remoto: cliente da sessão, caminho, tamanho, a sessão, que serve para refazer o cliente
    /// quando o token vence no meio do capítulo, e o bloco do fim já lido.
    Remote {
        client: anitsu::Client,
        session: Value,
        remote: String,
        len: u64,
        tail: std::sync::Arc<RemoteTail>,
    },
}

/// Bytes de uma página, da fonte que o capítulo usa. A página remota custa o trecho dela mais o bloco
/// que o guarda; o bloco do fim (o do diretório central) vem da semente do capítulo, não da rede.
fn read_page(
    source: &ReaderSource,
    file: &std::path::Path,
    name: &str,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>, String> {
    match source {
        ReaderSource::File => chapter::page(file, name),
        ReaderSource::Remote {
            client,
            session,
            remote,
            len,
            tail,
        } => {
            let mut zip = RemoteZip::with_len(client, remote.clone(), *len, cancel, Some(tail));
            match chapter::page_from(&mut zip, name) {
                // O token vale uma hora: aberto o capítulo, ele pode vencer antes da última página.
                // Aqui o cliente é refeito pela sessão (que se renova se precisar) e a página é
                // pedida de novo; sem isto ela ficaria quebrada até reabrir o capítulo.
                Err(e) if e.contains("HTTP 401") => {
                    let (_, novo) = session_client(session.clone()).map_err(|e| e.to_string())?;
                    chapter::page_from(
                        &mut RemoteZip::with_len(&novo, remote.clone(), *len, cancel, Some(tail)),
                        name,
                    )
                }
                outro => outro,
            }
        }
    }
}

/// O arquivo remoto é zip? O nome responde quando já é `.cbz`; quando é `.cbr`/`.rar`, o cabeçalho
/// responde com um pedido de 8 bytes — o acervo tem `.cbr` que é zip por dentro, e baixar 200 MB só
/// para descobrir isso é o que o caminho `Range` existe para evitar.
fn remote_is_zip(client: &anitsu::Client, remote: &str, name: &str) -> bool {
    match chapter::kind_of(name) {
        chapter::Kind::Zip => true,
        chapter::Kind::Rar => {
            client
                .range(remote, 0, 7)
                .ok()
                .and_then(|head| chapter::kind_of_head(&head))
                == Some(chapter::Kind::Zip)
        }
        chapter::Kind::Image | chapter::Kind::Unsupported => false,
    }
}

/// O que um zip remoto entrega sem baixar o arquivo.
enum RemoteContents {
    /// As páginas do capítulo, com a página inicial já decodificada e o tamanho do arquivo.
    Pages {
        pages: Vec<String>,
        index: usize,
        image: image::RgbaImage,
        len: u64,
    },
    /// O arquivo guarda capítulos, não páginas.
    Chapters(Vec<String>),
}

/// Abre o zip remoto pelo diretório central e lê só o que é preciso: a lista de páginas (ou de
/// capítulos) e a página pedida.
fn open_remote_contents(
    client: &anitsu::Client,
    remote: &str,
    start: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    tail: &RemoteTail,
) -> Result<RemoteContents, String> {
    let mut zip = RemoteZip::open(client, remote.to_owned(), cancel, Some(tail))?;
    let len = zip.len;
    let pages = match chapter::contents_from(&mut zip)? {
        chapter::Contents::Pages(pages) => pages,
        chapter::Contents::Chapters(chapters) => return Ok(RemoteContents::Chapters(chapters)),
    };
    let Some(last) = pages.len().checked_sub(1) else {
        return Err("capítulo sem imagens dentro".to_owned());
    };
    let index = start.min(last);
    let image = chapter::decode(&chapter::page_from(&mut zip, &pages[index])?)?;
    Ok(RemoteContents::Pages {
        pages,
        index,
        image,
        len,
    })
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

/// Quais arquivos saem para o cache caber no teto: os mais antigos primeiro. Os de `keep` (ver
/// `ReaderState::protected_files`) e os `.part` de download em andamento nunca saem.
fn cache_victims(
    entries: &[CacheEntry],
    ceiling: u64,
    keep: &[std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    let mut total: u64 = entries.iter().map(|entry| entry.size).sum();
    if total <= ceiling {
        return Vec::new();
    }
    let mut candidates: Vec<&CacheEntry> = entries
        .iter()
        .filter(|entry| {
            !keep.contains(&entry.path) && entry.path.extension().map_or(true, |ext| ext != "part")
        })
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

struct Reader {
    id: u64,
    title: String,
    remote: String,
    file: std::path::PathBuf,
    /// De onde saem as páginas que ainda não estão decodificadas.
    source: ReaderSource,
    /// Arquivo do capítulo descendo: (baixado, total). Só existe enquanto não há páginas.
    loading: Option<(u64, u64)>,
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
            Ok(ReaderMsg::Opened {
                id,
                pages,
                index,
                image,
                source: ReaderSource::File,
            })
        }
        chapter::Contents::Chapters(chapters) => Ok(ReaderMsg::Chapters { id, chapters }),
    }
}

/// O aviso de progresso que a thread de abertura manda para a tela: o canal, o contexto, o `id` da
/// abertura e a última porcentagem já avisada.
struct LoadingNote<'a> {
    tx: &'a std::sync::mpsc::Sender<ReaderMsg>,
    ctx: &'a egui::Context,
    id: u64,
    last: Option<u64>,
}

impl LoadingNote<'_> {
    /// Avisa a tela de quanto do arquivo já desceu. Só quando a porcentagem inteira muda: o canal
    /// não precisa de um recado a cada bloco de 64 KB.
    fn report(&mut self, done: u64, total: u64) {
        let pct = if total > 0 { done * 100 / total } else { 0 };
        if self.last == Some(pct) {
            return;
        }
        self.last = Some(pct);
        let _ = self.tx.send(ReaderMsg::Progress {
            id: self.id,
            done,
            total,
        });
        self.ctx.request_repaint();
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
        | ReaderMsg::Failed { id, .. }
        | ReaderMsg::Progress { id, .. } => *id,
    };
    if id != reader.id {
        return false;
    }
    match msg {
        ReaderMsg::Opened {
            pages,
            index,
            image,
            source,
            ..
        } => {
            reader.source = source;
            reader.loading = None;
            let texture = load_tex(&format!("cbz-{id}"), &image);
            reader
                .ratios
                .insert(index, image.height() as f32 / image.width() as f32);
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
            reader
                .ratios
                .insert(index, image.height() as f32 / image.width() as f32);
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
        ReaderMsg::Progress { done, total, .. } => reader.loading = Some((done, total)),
        // Tratada por `poll_reader`, que abre o capítulo da versão seguinte.
        ReaderMsg::NextChapter { .. } => {}
    }
    true
}

/// Solta o que ficou longe: no máximo `PAGE_CACHE` texturas e nunca além de `PREFETCH` páginas, mais
/// uma no contínuo, onde a tela mostra mais de uma página.
fn trim_reader_cache(reader: &mut Reader) {
    let current = reader.index;
    let window = if reader.mode.is_webtoon() {
        PREFETCH + 1
    } else {
        PREFETCH
    };
    let far: Vec<usize> = reader
        .cache
        .keys()
        .copied()
        .filter(|i| i.abs_diff(current) > window)
        .collect();
    for index in far {
        reader.cache.remove(&index);
    }
    while reader.cache.len() > PAGE_CACHE {
        let Some(farthest) = reader
            .cache
            .keys()
            .copied()
            .max_by_key(|i| i.abs_diff(current))
        else {
            break;
        };
        reader.cache.remove(&farthest);
    }
}

/// Mantém `data_dir()/leitor/` abaixo do teto, deixando em paz os arquivos de `keep`.
fn prune_reader_cache(keep: &[std::path::PathBuf]) {
    let dir = reader_cache_dir();
    let Ok(read) = std::fs::read_dir(&dir) else {
        return;
    };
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
    for path in cache_victims(&entries, READER_CACHE_CEILING, keep) {
        let _ = std::fs::remove_file(path);
    }
}

fn texture_from(ctx: &egui::Context, name: &str, image: &image::RgbaImage) -> egui::TextureHandle {
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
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
            let child_rel = if rel.is_empty() {
                f.name.clone()
            } else {
                format!("{rel}/{}", f.name)
            };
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

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Mantém o framebuffer da janela 100% opaco desde o glClear (o padrão do eframe usa
        // alpha 180/255, o que pode vazar atrás da janela em compositores DWM/DXGI).
        BACKGROUND().to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Captura: sem ponteiro. Hover e tooltip dependem de onde o mouse do sistema está, e sem isto
        // duas capturas da mesma build saem diferentes só porque o mouse mudou de lugar.
        if self.frames_left.is_some() {
            ui.ctx()
                .input_mut(|i| i.pointer = egui::PointerState::default());
        }
        self.poll(ui.ctx());
        self.poll_catalog(ui.ctx());
        self.poll_mangas(ui.ctx());
        self.catalog.poll_covers(ui.ctx());
        self.poll_queue_end(ui.ctx());
        self.poll_scan(ui.ctx());
        self.flush_play_click(ui.ctx());
        self.check_folder_double(ui.ctx());
        self.pump_queue(ui.ctx());

        let now = ui.input(|i| i.time);
        if now >= self.queue_at {
            let active = self
                .downloads
                .jobs
                .lock()
                .map(|j| {
                    j.iter().any(|job| {
                        job.started
                            || job.waiting
                            || (job.pause.load(std::sync::atomic::Ordering::Relaxed)
                                && job.error.is_none())
                    })
                })
                .unwrap_or(false);
            if active {
                self.downloads.save_queue();
                self.queue_at = now + 2.0;
            }
        }

        if matches!(self.phase, Phase::Ready)
            && !self.catalog.mangas_mode
            && !self.catalog.query.trim().is_empty()
            && self.catalog.query != self.catalog.last_query
            && ui.input(|i| i.time) >= self.catalog.search_at
            && self.rx.is_none()
        {
            self.catalog.last_query = self.catalog.query.clone();
            self.run_search(ui.ctx());
        }

        self.settings.transition.update(ui.ctx(), now);
        self.canvas(ui);
        if matches!(self.settings.modal, Some(Modal::Settings)) {
            self.settings.transition.paint(ui, now);
        } else {
            self.settings.transition.finish(ui.ctx());
        }

        if let Some(left) = self.frames_left.as_mut() {
            let shot_at = std::env::var("ANIGUI_SHOT_AT")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(if self.demo { 120 } else { 240 });
            // Posição fixa no vídeo para a captura do player: quarenta quadros antes do disparo, para
            // a imagem cair no instante pedido sem depender de quanto o mpv andou até ali.
            if let Ok(secs) =
                std::env::var("ANIGUI_SHOT_SEEK").map(|v| v.parse::<f64>().unwrap_or(0.0))
                && *left == shot_at + 40
                && let Some(jogador) = &self.player.mpv
                && let Ok(p) = jogador.lock()
            {
                p.seek_exact(secs);
                // Congela no instante: com o vídeo correndo, o quadro da captura anda junto. A
                // imagem de documentação abre mão do congelamento (`ANIGUI_SHOT_PLAY=1`) para sair
                // com o player tocando, e não com o botão de play.
                if std::env::var_os("ANIGUI_SHOT_PLAY").is_none() {
                    p.set_pause(true);
                }
            }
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
                            if let Err(e) = image::save_buffer(
                                &path,
                                &rgba,
                                w,
                                h,
                                image::ExtendedColorType::Rgba8,
                            ) {
                                eprintln!("screenshot falhou: {e}");
                            }
                        }
                    });
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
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
    let img = image::load_from_memory(include_bytes!("../assets/anigui.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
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
    let applied = dx.clamp(
        -(cols[idx] - COL_MIN[idx]),
        cols[idx + 1] - COL_MIN[idx + 1],
    );
    let mut out = cols;
    out[idx] += applied;
    out[idx + 1] -= applied;
    out
}

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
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
        &[
            "user",
            "identities",
            "0",
            "identity_data",
            "custom_claims",
            "global_name",
        ][..],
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
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(360, 540)
        .to_rgba8();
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

    let filter: Vec<u16> = "Imagens\0*.png;*.jpg;*.jpeg\0Todos os arquivos\0*.*\0\0"
        .encode_utf16()
        .collect();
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
    Some(std::path::PathBuf::from(String::from_utf16_lossy(
        &file[..len],
    )))
}

#[cfg(target_os = "macos")]
fn pick_image() -> Option<std::path::PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Escolher capa" of type {"public.png","public.jpeg"})"#;
    let out = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn pick_image() -> Option<std::path::PathBuf> {
    let zenity = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Escolher capa",
            "--file-filter=Imagens | *.png *.jpg *.jpeg",
        ])
        .output();
    let out = match zenity {
        Ok(o) if o.status.success() => o,
        _ => std::process::Command::new("kdialog")
            .args([
                "--title",
                "Escolher capa",
                "--getopenfilename",
                "",
                "*.png *.jpg *.jpeg",
            ])
            .output()
            .ok()?,
    };
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

fn decode_avatar(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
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
    match refresh_shared(&session) {
        Ok(new) => match session_client(new) {
            Ok((_, client)) => match client.list("") {
                Ok(l) => println!(
                    "REFRESH_OK folders={} files={}",
                    l.files.iter().filter(|f| f.is_directory).count(),
                    l.files.iter().filter(|f| !f.is_directory).count()
                ),
                Err(e) => println!("REFRESH_OK_LIST_ERRO={e}"),
            },
            Err(e) => println!("REFRESH_SESSAO_ERRO={e}"),
        },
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
        result = client.download_parallel(ParallelSpec {
            path: &path,
            dest: &dest,
            ranges,
            progress: cb,
            cancel: &cancel,
            pause: &pause,
        });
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
            println!(
                "CANCELLED bytes={} arquivo={}",
                done_now.load(Ordering::Relaxed),
                dest.display()
            );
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
            println!(
                "ROOT_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
        }
        Err(e) => {
            eprintln!("FALHOU root: {e}");
            std::process::exit(1);
        }
    }
    match client.list("Animes") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "SUBDIR_OK path={:?} folders={folders} files={}",
                l.path,
                l.files.len() - folders
            );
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
    match http
        .get(format!("{}/api/openapi.json", config::nuvem_url()))
        .send()
    {
        Ok(r) => {
            let status = r.status().as_u16();
            let body: Value = r.json().unwrap_or(Value::Null);
            let paths = body["paths"].as_object().map(|p| p.len()).unwrap_or(0);
            println!("OPENAPI status={status} paths={paths}");
        }
        Err(e) => println!("OPENAPI erro={e}"),
    }
    match http
        .get(format!("{}/api/files", config::nuvem_url()))
        .send()
    {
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
            println!(
                "LIST_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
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

/// Atende os comandos de diagnóstico da linha de comando ou abre a janela do AniGUI.
pub fn run() -> eframe::Result<()> {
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
        let ranges = arg_value(&args, "--ranges")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1);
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
                    println!(
                        "{}\t{}\t{}\t{:?}",
                        entry.title,
                        entry.year.unwrap_or(0),
                        entry.episodes.unwrap_or(0),
                        entry.folder()
                    );
                }
                // O que está torto no `mal_id` do catálogo publicado, para corrigir em overrides.json.
                let (sem, repetidos) = manga::mal_id_issues(&entries);
                println!("MAL_SEM {}", sem.len());
                for name in sem {
                    println!("\t{name}");
                }
                println!("MAL_REPETIDO {}", repetidos.len());
                for (id, nomes) in repetidos {
                    println!("\t{id}\t{}", nomes.join(" | "));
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
    let view = if args.iter().any(|a| a == "--list") {
        View::List
    } else {
        View::Grid
    };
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
            let frames = std::env::var("ANIGUI_SHOT_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(if demo { 180 } else { 420 });
            Ok(Box::new(App::new(cc, smoke.then_some(frames), view, demo)))
        }),
    )
}

/// Onde ficam o explorador e o painel de transferências: lado a lado em janela larga, empilhados
/// em janela estreita. Cada um com 16 px de margem.
fn layout_rects(full: Rect) -> (Rect, Rect) {
    if full.width() < 960.0 {
        let transfer_h = 200.0_f32.min((full.height() - 48.0) * 0.35).max(140.0);
        let b = Rect::from_min_max(
            pos2(full.left() + 16.0, full.top() + 16.0),
            pos2(
                full.right() - 16.0,
                (full.bottom() - 16.0 - transfer_h - 16.0).max(full.top() + 200.0),
            ),
        );
        let t = Rect::from_min_max(
            pos2(full.left() + 16.0, b.bottom() + 16.0),
            pos2(full.right() - 16.0, full.bottom() - 16.0),
        );
        return (b, t);
    }
    let transfer_w = if full.width() >= 1120.0 {
        TRANSFER_PANEL_WIDTH
    } else {
        280.0
    };
    let b = Rect::from_min_max(
        pos2(full.left() + 16.0, full.top() + 16.0),
        pos2(
            full.right() - 16.0 - transfer_w - 16.0,
            full.bottom() - 16.0,
        ),
    );
    let t = Rect::from_min_max(
        pos2(b.right() + 16.0, full.top() + 16.0),
        pos2(full.right() - 16.0, full.bottom() - 16.0),
    );
    (b, t)
}

#[cfg(test)]
mod tests;
