//! Mensagens das threads para a tela e o que cada uma muda.

use crate::app::{App, Phase};
use crate::cloud::types::{DirectoryListing, SearchResponse};
use crate::platform::sync::lock;
use crate::reader::state::ContainerSource;
use crate::session::client::Failure;
use eframe::egui::{self};
use serde_json::Value;
use std::sync::mpsc::TryRecvError;

/// O que uma thread de carga manda para o app.
pub(crate) enum Msg {
    Loaded(Loaded),
    LoggedOut,
    Failed(Failure),
    /// Token salvo recusado: o vault não serve mais, tem que logar de novo.
    SessionExpired(String),
    Searched(Result<SearchResponse, String>),
}

/// O que um login bem-sucedido traz de volta: a sessão, a listagem da raiz, o caminho em que ela
/// começa, o avatar e o nome do Discord.
pub(crate) struct Loaded {
    pub(crate) session: Value,
    pub(crate) listing: DirectoryListing,
    pub(crate) path: String,
    pub(crate) avatar: Option<Vec<u8>>,
    pub(crate) discord_name: Option<String>,
}

impl App {
    /// Roda `f` em segundo plano; a resposta chega em [`App::apply`].
    pub(crate) fn spawn(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    /// Aplica uma mensagem de segundo plano ao estado.
    pub(crate) fn apply(&mut self, ctx: &egui::Context, msg: Msg) {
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
            Msg::Searched(result) => self.apply_searched(result),
        }
        ctx.request_repaint();
    }

    /// Recolhe, a cada quadro, o que chegou das threads.
    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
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
            let mut guard = lock(player);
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

    /// O que o clique pediu antes do login: player, pasta, leitor ou capítulo de contêiner. Devolve
    /// true quando entrou numa pasta, que é o único caso que encerra o tratamento do login.
    pub(crate) fn resume_pending(&mut self, ctx: &egui::Context) -> bool {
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
}
