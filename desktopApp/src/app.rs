//! O `App`: junta as funções do AniGUI, recebe as mensagens das threads e desenha cada quadro.

use crate::app::messages::Msg;
use crate::catalog::state::CatalogState;
use crate::cli::arg_value;
use crate::downloads::scan::FolderPlan;
use crate::downloads::state::DownloadsState;
use crate::library::demo::demo_listing;
use crate::library::explorer::context_menu::CtxTarget;
use crate::library::explorer::state::{ExplorerState, View};
use crate::library::favorites::load_favorites;
use crate::library::files::Layout;
use crate::library::history::{History, Spot};
use crate::player::external;
use crate::player::playback::ExternalSession;
use crate::player::state::PlayerState;
use crate::playlist::state::PlaylistsState;
use crate::reader::state::ReaderState;
use crate::session::state::SessionState;
use crate::settings::state::{Modal, SettingsState};
use crate::ui::theme;
use crate::ui::theme::{BACKGROUND, install};
use crate::{playlist, presence, settings};
use eframe::egui::{self, Pos2, Rect};
use std::sync::mpsc::Receiver;
pub(crate) mod canvas;
pub(crate) mod messages;
pub(crate) mod navigation;
pub(crate) mod notices;
pub(crate) mod screenshot;
pub(crate) mod window;

pub(crate) enum Phase {
    Loading,
    LoggedOut,
    LoggingIn,
    Ready,
    Error(String),
}

pub(crate) struct App {
    frames_left: Option<u32>,
    screenshot_sent: bool,
    pub(crate) demo: bool,
    pub(crate) phase: Phase,
    /// Explorador: pasta aberta, o que ela tem, histórico, seleção e rolagem.
    pub(crate) explorer: ExplorerState,
    /// Sessão do provedor (JSON), o perfil e a renovação em andamento.
    pub(crate) session: SessionState,
    /// Catálogo de anime, catálogo de mangá, busca do cabeçalho e cache de capas.
    pub(crate) catalog: CatalogState,
    pub(crate) favorites: Vec<String>,
    pub(crate) favorites_open: bool,
    /// Playlists salvas, a aberta e os seletores de adicionar e de capa.
    pub(crate) playlists: PlaylistsState,
    pub(crate) twice_logo: Option<egui::TextureHandle>,
    pub(crate) queue: Vec<playlist::Item>,
    pub(crate) queue_pos: usize,
    pub(crate) queue_eof_handled: bool,
    /// Clique simples em episódio: (quando abrir, caminho remoto, título).
    pub(crate) play_click: Option<(f64, String, String)>,
    /// Pasta aberta por clique simples: (quando, caminho remoto, nome) — usado no duplo clique.
    pub(crate) folder_click: Option<(f64, String, String)>,
    /// Menu de botão direito: posição, alvo e quando abriu.
    pub(crate) ctx_menu: Option<(Pos2, CtxTarget, f64)>,
    /// Contêiner aberto no acervo: um `.zip`/`.rar` que guarda capítulos, não páginas. Os capítulos
    /// aparecem como arquivos comuns e só eles vão para o leitor.
    /// Página em que cada capítulo parou, por caminho remoto. Reabrir volta onde estava.
    /// Playlist aguardando confirmação de exclusão.
    pub(crate) pl_delete: Option<u64>,
    pub(crate) scan_rx: Option<Receiver<Result<FolderPlan, String>>>,
    pub(crate) profile_menu: bool,
    pub(crate) profile_anchor: Option<Rect>,
    pub(crate) rx: Option<Receiver<Msg>>,
    pub(crate) downloads: DownloadsState,
    queue_at: f64,
    /// Preferências, o modal aberto (configurações/sobre) e a transição de tema.
    pub(crate) settings: SettingsState,
    /// Player embutido: handle do mpv, o que está tocando e o que a interface mostra.
    pub(crate) player: PlayerState,
    /// Player externo (opção de configuração): o processo aberto por fora do app.
    pub(crate) external_proc: Option<ExternalSession>,
    pending_play: Option<String>,
    pending_read: Option<String>,
    /// Capítulo de dentro de um contêiner remoto, aberto pelo `--cbz-chapter` (captura e teste).
    pending_container: Option<(String, String)>,
    /// Pasta pedida por `--folder`, aberta assim que a sessão carregar.
    pending_folder: Option<String>,
    /// Capítulo aberto, contêiner e progresso de leitura.
    pub(crate) reader: ReaderState,
    pub(crate) presence: presence::Presence,
    pub(crate) streams: Vec<external::Stream>,
}

impl App {
    /// O `App` com os estados criados e as preferências que vieram do disco, antes de qualquer
    /// coisa de janela, login ou argumento. Separado do `new` para o teste poder montar o estado
    /// sem abrir janela.
    pub(crate) fn base(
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

    pub(crate) fn new(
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
        app.shot_state(&cc.egui_ctx);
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
        self.catalog.poll_loads();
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

        self.capture(ui);
    }
}
