//! Entrada, saída e troca de sessão no `App`.

use crate::app::messages::{Loaded, Msg};
use crate::app::{App, Phase};
use crate::cloud;
use crate::library::history::{History, Spot};
use crate::platform::browser;
use crate::session::client::{
    Failure, fresher_saved, load_saved, refresh_shared, save_session, session_client,
};
use crate::session::profile::{discord_name, fetch_avatar};
use crate::session::{auth, vault};
use crate::ui::images::decode_avatar;
use eframe::egui;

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

fn load_step(err: &cloud::Error, attempt: u32) -> LoadStep {
    let denied = matches!(
        err,
        cloud::Error::Status {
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
        Err(e) => return Msg::Failed(Failure::Other(e)),
    };
    let mut last = String::new();
    for attempt in 1..=AUTH_ATTEMPTS {
        let (current, client) = match session_client(session) {
            Ok(pair) => pair,
            Err(Failure::Session(e)) => return Msg::SessionExpired(e),
            Err(e) => return Msg::Failed(e),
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
                LoadStep::Fail => return Msg::Failed(e.into()),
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

impl App {
    /// Carrega a sessão salva em segundo plano.
    pub(crate) fn load_start(&mut self, ctx: &egui::Context) {
        self.phase = Phase::Loading;
        self.spawn(ctx, load_msg);
    }

    /// Começa o login no navegador.
    pub(crate) fn login_start(&mut self, ctx: &egui::Context) {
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
            if let Err(e) = browser::open_url(&url) {
                eprintln!("login: {e}");
            }
            let session = match auth::login_wait(&listener, &verifier) {
                Ok(s) => s,
                Err(e) => return Msg::Failed(Failure::Other(e.to_string())),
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
                    Err(e) => Msg::Failed(e.into()),
                },
                Err(Failure::Session(e)) => Msg::SessionExpired(e),
                Err(e) => Msg::Failed(e),
            }
        });
    }

    /// Recolhe a renovação em andamento e leva o Cookie novo ao proxy do player.
    pub(crate) fn poll_session(&mut self, _ctx: &egui::Context) {
        let Some(rx) = self.session.rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(fresh)) => {
                if let Some(proxy) = &self.player.proxy
                    && let Ok(cookie) = auth::cookie_from_session(&fresh)
                    && let Ok(mut value) = proxy.cookie.lock()
                {
                    *value = cookie;
                }
                self.session.value = Some(fresh);
                self.session.retry_at = 0.0;
            }
            // Renovação recusada: a sessão atual fica, e a próxima recusa tenta de novo.
            Ok(Err(_)) => {}
            Err(std::sync::mpsc::TryRecvError::Empty) => self.session.rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
    }

    /// Login concluído: adota a sessão, retoma o que o clique pediu antes dele e, por último, busca o
    /// catálogo se ainda não tem nenhum.
    pub(crate) fn apply_loaded(&mut self, ctx: &egui::Context, loaded: Loaded) {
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
        if let Some(bytes) = avatar
            && let Some(tex) = decode_avatar(ctx, &bytes)
        {
            self.session.avatar = Some(tex);
        }
        // Antes de retomar o clique: quem abre o app direto no player (ou cai no login e volta
        // para ele) precisa do catálogo tanto quanto quem abre a tela, senão a série fica sem capa,
        // sem nome bonito e sem o botão do site.
        if !self.demo && self.catalog.anime.entries.is_none() {
            self.catalog.load_catalog(ctx);
        }
        self.resume_pending(ctx);
    }

    /// Token recusado. Antes de jogar a sessão fora, confere o cofre: outra thread ou instância pode
    /// já ter renovado o token que falhou aqui. O cofre fica como está mesmo quando não dá para
    /// resgatar: apagar aqui transformava um 403 passageiro (host bloqueando, conta fora do ar) em
    /// login obrigatório.
    pub(crate) fn apply_session_expired(&mut self, ctx: &egui::Context, e: String) {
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
    pub(crate) fn apply_failed(&mut self, ctx: &egui::Context, e: Failure) {
        self.session.url = None;
        self.rx = None;
        let vencida = matches!(e, Failure::Unauthorized(_));
        if vencida && self.adopt_fresher(ctx) {
            return;
        }
        if vencida {
            self.session.value = None;
            self.explorer.listing = None;
            self.phase = Phase::LoggedOut;
        } else {
            self.phase = Phase::Error(e.to_string());
        }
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

    /// Esquece a sessão e volta para a tela de login.
    pub(crate) fn logout(&mut self) {
        vault::clear();
        self.forget_session();
    }

    /// Tira da tela tudo que era da conta. O cofre fica por conta do [`App::logout`].
    fn forget_session(&mut self) {
        // O que ainda estava carregando não pode trazer a conta de volta.
        self.rx = None;
        self.session.rx = None;
        self.session.retry_at = 0.0;
        self.scan_rx = None;
        self.downloads.plan = None;
        self.downloads.stop_all();
        self.session.value = None;
        self.explorer.listing = None;
        self.session.avatar = None;
        self.explorer.path.clear();
        self.explorer.history = History::new(Spot::Folder(String::new()));
        self.explorer.selected.clear();
        self.catalog.cancel_search();
        self.catalog.hits.clear();
        self.catalog.search_page = false;
        self.catalog.query.clear();
        self.profile_menu = false;
        self.session.discord_name = None;
        self.phase = Phase::LoggedOut;
        self.settings.modal = None;
    }
}

#[cfg(test)]
mod tests;
