//! AniGUI desktop: layout legado (painéis, sidebar de árvore, favoritos, transferências e modais)
//! e a mesma linguagem visual em toda a interface.

use crate::catalog::{anime_api, manga, manga_api};
use crate::cloud::{DirectoryListing, ParallelSpec, SearchResponse};
use crate::downloads::{
    DownloadsState, acquire, apply_job_progress, enqueue_download, enqueue_plan_files,
    find_job_mut, finish_job, release,
};
use crate::library::demo::demo_listing;
use crate::library::explorer::{CtxTarget, ExplorerState, View};
use crate::library::favorites::load_favorites;
use crate::library::files::{Layout, is_downloadable, join_path, local_rel, natural_cmp};
use crate::library::history::{History, Spot};
use crate::platform::{browser, json_cache};
use crate::player::external;
use crate::player::playback::{ExternalSession, PLAY_CLICK_DELAY};
use crate::reader::state::{ContainerSource, ReaderState};
use crate::session::client::{load_saved, refresh_shared, session_client};
use crate::session::{auth, vault};
use crate::settings::state::{Modal, SettingsState};
use crate::ui::gallery::paint_twice_background;
use crate::ui::kit::{
    ButtonSpec, confirm_card, draw_panel, notice_button, text, truncate, truncate_w,
};
use crate::ui::theme;
use crate::ui::theme::{
    BACKGROUND, DESTRUCTIVE, FOREGROUND, MUTED, RADIUS_CARD, RADIUS_TABLE, TRANSFER_PANEL_WIDTH,
    font, install,
};
mod catalog;
mod cloud;
mod config;
mod downloads;
mod library;
mod platform;
mod player;
mod playlist;
mod presence;
mod reader;
mod session;
mod settings;
#[cfg(test)]
mod test_support;
mod transfer;
mod ui;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::catalog::state::CatalogState;
use crate::player::state::PlayerState;
use crate::playlist::state::PlaylistsState;
use crate::session::state::SessionState;
use crate::ui::icons::Icon;
use eframe::egui::{self, CornerRadius, Pos2, Rect, Sense, pos2, vec2};
use serde_json::Value;

enum Phase {
    Loading,
    LoggedOut,
    LoggingIn,
    Ready,
    Error(String),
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
                    if matches!(result, Err(cloud::Error::RangeIgnored)) {
                        cloud::clear_parallel_parts(&dest);
                        result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                    }
                } else {
                    result = client.download(&remote, &dest, &mut report, &cancel, &pause);
                }
                match result {
                    Ok(_) => Ok(()),
                    Err(cloud::Error::Cancelled) => Err("__cancelled__".to_owned()),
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
            json_cache::now(),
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
        if starred && let Err(e) = browser::open_url(STAR_NOTICE_URL) {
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
            if let Err(e) = browser::open_url(config::site_url()) {
                self.player.error = Some(format!("abrir o acervo: {e}"));
            }
            self.settings.current.acervo_notice_last = json_cache::now();
            let _ = settings::save(&self.settings.current);
        }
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

// ---------------------------------------------------------------- leitor de mangá

/// Segundo clique do duplo clique numa pasta: a pasta já abriu no primeiro, então o
/// segundo cai na tela de carregamento e só o relógio diz que era duplo clique.
fn is_folder_double(elapsed: f64, any_click: bool) -> bool {
    any_click && elapsed > 0.02 && elapsed <= PLAY_CLICK_DELAY
}

/// Percorre a pasta na nuvem e devolve (subpastas, vídeos) relativo à raiz.
fn scan_folder(
    client: &cloud::Client,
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

fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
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

fn session_or_exit() -> (Value, cloud::Client) {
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
        cloud::clear_parallel_parts(&dest);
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
    let mut result: Result<u64, cloud::Error>;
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
        if matches!(result, Err(cloud::Error::RangeIgnored)) {
            cloud::clear_parallel_parts(&dest);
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
        Err(cloud::Error::Cancelled) => {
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
        match anime_api::fetch(&mut report) {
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
        match manga_api::fetch(&mut report) {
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
