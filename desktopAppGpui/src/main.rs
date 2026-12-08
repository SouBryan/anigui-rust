//! AniGUI Desktop (GPUI) — v0.7.0-dev.1
//! Shell principal 1:1 com DESIGN.md (Anitsu Dark/Light) e DESIGN-TWICESTANS.md (Twice Stans),
//! reutilizando os módulos puros de `desktopApp/src/`.

#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

#[path = "../../desktopApp/src/anitsu.rs"]
mod anitsu;
#[path = "../../desktopApp/src/auth.rs"]
mod auth;
#[path = "../../desktopApp/src/catalog.rs"]
mod catalog;
#[path = "../../desktopApp/src/config.rs"]
mod config;
#[path = "../../desktopApp/src/downloads.rs"]
mod downloads;
#[path = "../../desktopApp/src/external.rs"]
mod external;
#[path = "../../desktopApp/src/history.rs"]
mod history;
#[path = "../../desktopApp/src/media.rs"]
mod media;
#[path = "../../desktopApp/src/playlist.rs"]
mod playlist;
#[path = "../../desktopApp/src/presence.rs"]
mod presence;
#[path = "../../desktopApp/src/settings.rs"]
mod settings;
#[path = "../../desktopApp/src/vault.rs"]
mod vault;

mod theme;

pub mod player {
    #[derive(Clone, Debug)]
    pub struct Chapter {
        pub title: String,
        pub start: f64,
    }
}

pub fn downloads_dir() -> std::path::PathBuf {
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

use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use anitsu::{DirectoryListing, FileInfo, SearchResponse};
use gpui::{
    App, AsyncApp, Bounds, Context, FocusHandle, KeyDownEvent, SharedString, WeakEntity, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use serde_json::Value;
use theme::{Palette, ThemeMode};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavSection {
    Browse,
    Favorites,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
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

enum Msg {
    Loaded {
        session: Value,
        listing: DirectoryListing,
        path: String,
    },
    LoggedOut,
    SessionExpired(String),
    Failed(String),
    Searched(Result<SearchResponse, String>),
}

fn client_for(session: &mut Value) -> Result<anitsu::Client, String> {
    if auth::needs_refresh(session, auth::now()) {
        let refreshed = auth::refresh(session).map_err(|e| format!("Sessão expirada: {e}"))?;
        *session = auth::merge_refresh(session, refreshed);
        let json = serde_json::to_string(session).map_err(|e| e.to_string())?;
        let _ = vault::save(&json);
    }
    let cookie = auth::cookie_from_session(session).map_err(|e| e.to_string())?;
    anitsu::Client::new(anitsu::default_base(), &cookie).map_err(|e| e.to_string())
}

fn sort_listing(listing: &mut DirectoryListing) {
    listing.files.sort_by(|a, b| {
        b.is_directory
            .cmp(&a.is_directory)
            .then_with(|| media::natural_cmp(&a.name, &b.name))
    });
}

fn session_display_name(session: &Value) -> String {
    session
        .pointer("/user/user_metadata/full_name")
        .or_else(|| session.pointer("/user/user_metadata/name"))
        .or_else(|| session.pointer("/user/email"))
        .and_then(|v| v.as_str())
        .unwrap_or("Conectado")
        .to_owned()
}

struct AppView {
    phase: Phase,
    nav: NavSection,
    view_mode: ViewMode,
    settings: settings::Settings,
    palette: Palette,
    session: Option<Value>,
    current_path: String,
    listing: Option<DirectoryListing>,
    search_query: String,
    search_focus: FocusHandle,
    search_results: Option<SearchResponse>,
    search_busy: bool,
    favorites: Vec<String>,
    status_toast: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl AppView {
    fn new(cx: &mut Context<Self>) -> Self {
        let loaded_settings = settings::load();
        let mode = ThemeMode::parse(&loaded_settings.theme);
        let palette = Palette::for_mode(mode);
        let favorites = downloads::load_favorites();
        let (tx, rx) = channel();

        let view = Self {
            phase: Phase::Loading,
            nav: NavSection::Browse,
            view_mode: ViewMode::Grid,
            settings: loaded_settings,
            palette,
            session: None,
            current_path: String::new(),
            listing: None,
            search_query: String::new(),
            search_focus: cx.focus_handle(),
            search_results: None,
            search_busy: false,
            favorites,
            status_toast: None,
            tx,
            rx,
        };

        view.spawn_restore();
        Self::start_poller(cx);
        view
    }

    fn start_poller(cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let alive = this
                    .update(cx, |view, cx| {
                        if view.poll_messages() {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_messages(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(msg) => {
                    changed = true;
                    match msg {
                        Msg::Loaded {
                            session,
                            mut listing,
                            path,
                        } => {
                            sort_listing(&mut listing);
                            self.session = Some(session);
                            self.current_path = path;
                            self.listing = Some(listing);
                            self.phase = Phase::Ready;
                            self.status_toast = None;
                        }
                        Msg::LoggedOut => {
                            self.session = None;
                            self.listing = None;
                            self.search_results = None;
                            self.phase = Phase::LoggedOut;
                        }
                        Msg::SessionExpired(err) => {
                            vault::clear();
                            self.session = None;
                            self.listing = None;
                            self.phase = Phase::Error(err);
                        }
                        Msg::Failed(err) => {
                            self.status_toast = Some(err.clone());
                            if self.session.is_none() {
                                self.phase = Phase::Error(err);
                            } else {
                                self.phase = Phase::Ready;
                            }
                        }
                        Msg::Searched(res) => {
                            self.search_busy = false;
                            match res {
                                Ok(resp) => {
                                    self.search_results = Some(resp);
                                }
                                Err(err) => {
                                    self.status_toast = Some(format!("Erro na busca: {err}"));
                                }
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        changed
    }

    fn spawn_restore(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || match vault::load() {
            Ok(Some(json)) => match serde_json::from_str::<Value>(&json) {
                Ok(mut session) => match client_for(&mut session) {
                    Ok(client) => match client.list("") {
                        Ok(listing) => {
                            let _ = tx.send(Msg::Loaded {
                                session,
                                listing,
                                path: String::new(),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::SessionExpired(format!(
                                "Sessão recusada pela nuvem: {e}"
                            )));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(Msg::SessionExpired(e));
                    }
                },
                Err(e) => {
                    let _ = tx.send(Msg::SessionExpired(format!("Cofre inválido: {e}")));
                }
            },
            Ok(None) => {
                let _ = tx.send(Msg::LoggedOut);
            }
            Err(e) => {
                let _ = tx.send(Msg::Failed(format!("Falha ao ler cofre: {e}")));
            }
        });
    }

    fn start_login(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::LoggingIn;
        self.status_toast = Some("Abrindo login do Discord no navegador...".into());
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || match auth::login_with_opener(auth::open_url) {
            Ok(mut session) => {
                if let Ok(json) = serde_json::to_string(&session) {
                    let _ = vault::save(&json);
                }
                match client_for(&mut session) {
                    Ok(client) => match client.list("") {
                        Ok(listing) => {
                            let _ = tx.send(Msg::Loaded {
                                session,
                                listing,
                                path: String::new(),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::Failed(format!("Erro ao listar raiz: {e}")));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(Msg::Failed(e));
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(Msg::Failed(format!("Falha no login: {e}")));
            }
        });
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        vault::clear();
        self.session = None;
        self.listing = None;
        self.search_results = None;
        self.current_path.clear();
        self.phase = Phase::LoggedOut;
        self.status_toast = None;
        cx.notify();
    }

    fn navigate_to(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.nav = NavSection::Browse;
        self.search_results = None;
        self.status_toast = Some(if path.is_empty() {
            "Carregando Início...".into()
        } else {
            format!("Carregando {}...", path)
        });
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || match client_for(&mut session) {
            Ok(client) => match client.list(&path) {
                Ok(listing) => {
                    let _ = tx.send(Msg::Loaded {
                        session,
                        listing,
                        path,
                    });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Failed(format!("Erro ao abrir pasta: {e}")));
                }
            },
            Err(e) => {
                let _ = tx.send(Msg::SessionExpired(e));
            }
        });
    }

    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_query.trim().to_owned();
        if query.is_empty() {
            self.search_results = None;
            cx.notify();
            return;
        }
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.nav = NavSection::Browse;
        self.search_busy = true;
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = match client_for(&mut session) {
                Ok(client) => client.search(&query).map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Searched(res));
        });
    }

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.palette.mode.next();
        self.set_theme(next, cx);
    }

    fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.palette = Palette::for_mode(mode);
        self.settings.theme = mode.as_str().to_owned();
        let _ = settings::save(&self.settings);
        cx.notify();
    }

    fn toggle_favorite(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.favorites.iter().position(|p| p == path) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(path.to_owned());
        }
        let _ = downloads::save_favorites(&self.favorites);
        cx.notify();
    }

    fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|p| p == path)
    }

    fn handle_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        match key {
            "backspace" => {
                self.search_query.pop();
                if self.search_query.is_empty() {
                    self.search_results = None;
                }
                cx.notify();
            }
            "enter" => {
                self.run_search(cx);
            }
            "escape" => {
                self.search_query.clear();
                self.search_results = None;
                cx.notify();
            }
            _ => {
                if let Some(ch) = &event.keystroke.key_char {
                    if !event.keystroke.modifiers.control && !event.keystroke.modifiers.platform {
                        self.search_query.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn open_file_preview(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        let remote = media::join_path(&self.current_path, &file.name);
        self.status_toast = Some(format!(
            "Selecionado: {} ({}) — player embutido chega na v0.7.0-dev.2",
            file.name,
            media::format_size(file.size)
        ));
        let _ = remote;
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let is_ready = matches!(self.phase, Phase::Ready);
        let user_label: SharedString = self
            .session
            .as_ref()
            .map(session_display_name)
            .unwrap_or_default()
            .into();

        div()
            .h(px(64.0))
            .w_full()
            .px_5()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(10.0))
                            .h(px(10.0))
                            .rounded_full()
                            .bg(p.primary),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.fg_bright)
                            .child("AniGUI"),
                    )
                    .child(
                        div()
                            .px_2()
                            .py(px(2.0))
                            .rounded_full()
                            .bg(p.primary_soft)
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.primary)
                            .child("v0.7.0-dev.1"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .max_w(px(460.0))
                    .child(if is_ready {
                        let query_empty = self.search_query.is_empty();
                        let search_text: SharedString = if query_empty {
                            "Buscar animes, pastas ou episódios... (Enter)".into()
                        } else {
                            self.search_query.clone().into()
                        };
                        div()
                            .id("search-box")
                            .track_focus(&self.search_focus)
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                this.handle_search_key(ev, cx);
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.search_focus.focus(window, cx);
                            }))
                            .h(px(38.0))
                            .px_4()
                            .rounded_full()
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border)
                            .hover(|s| s.border_color(p.border_hover))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .cursor_text()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(if query_empty { p.fg_muted } else { p.fg_bright })
                                    .truncate()
                                    .child(search_text),
                            )
                            .when(!query_empty, |el| {
                                el.child(
                                    div()
                                        .id("clear-search")
                                        .px_2()
                                        .py(px(2.0))
                                        .rounded_full()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .text_xs()
                                        .text_color(p.fg_muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.search_query.clear();
                                            this.search_results = None;
                                            cx.notify();
                                        }))
                                        .child("×"),
                                )
                            })
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("theme-toggle")
                            .px_3()
                            .py(px(6.0))
                            .rounded_full()
                            .bg(p.surface_elevated)
                            .border_1()
                            .border_color(p.border)
                            .hover(|s| s.border_color(p.border_hover))
                            .cursor_pointer()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.fg)
                            .on_click(cx.listener(|this, _, _, cx| this.cycle_theme(cx)))
                            .child(format!("Tema: {}", p.mode.label())),
                    )
                    .when(is_ready, |el| {
                        el.child(
                            div()
                                .px_3()
                                .py(px(6.0))
                                .rounded_full()
                                .bg(p.bg)
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .text_color(p.fg_muted)
                                .child(user_label),
                        )
                        .child(
                            div()
                                .id("logout-btn")
                                .px_3()
                                .py(px(6.0))
                                .rounded_full()
                                .bg(p.primary_soft)
                                .hover(|s| s.bg(p.primary).text_color(p.primary_fg))
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.primary)
                                .on_click(cx.listener(|this, _, _, cx| this.logout(cx)))
                                .child("Sair"),
                        )
                    }),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let nav_item = |id: &'static str,
                        label: &'static str,
                        section: NavSection,
                        cx: &mut Context<Self>| {
            let active = self.nav == section;
            div()
                .id(id)
                .px_3()
                .py_2()
                .rounded_xl()
                .cursor_pointer()
                .bg(if active { p.primary_soft } else { gpui::transparent_black() })
                .border_1()
                .border_color(if active { p.primary } else { gpui::transparent_black() })
                .hover(|s| {
                    if active {
                        s
                    } else {
                        s.bg(p.surface_hover)
                    }
                })
                .text_sm()
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .text_color(if active { p.primary } else { p.fg })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.nav = section;
                    cx.notify();
                }))
                .child(label)
        };

        div()
            .w(px(232.0))
            .h_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(p.surface)
            .border_r_1()
            .border_color(p.border)
            .child(nav_item("nav-browse", "Explorar Nuvem", NavSection::Browse, cx))
            .child(nav_item("nav-favs", "Favoritos", NavSection::Favorites, cx))
            .child(nav_item(
                "nav-settings",
                "Configurações",
                NavSection::Settings,
                cx,
            ))
            .child(
                div()
                    .mt_4()
                    .pt_4()
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.fg_muted)
                            .child(format!("FAVORITOS ({})", self.favorites.len())),
                    )
                    .children(self.favorites.iter().take(12).enumerate().map(|(i, fav)| {
                        let path = fav.clone();
                        let leaf: SharedString = fav
                            .rsplit('/')
                            .next()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(fav)
                            .to_owned()
                            .into();
                        div()
                            .id(("side-fav", i))
                            .px_2()
                            .py(px(5.0))
                            .rounded_lg()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .text_xs()
                            .text_color(p.fg)
                            .truncate()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.navigate_to(path.clone(), cx);
                            }))
                            .child(format!("★ {leaf}"))
                    })),
            )
    }

    fn render_auth_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let (title, subtitle, show_login, err_text) = match &self.phase {
            Phase::Loading => (
                "Restaurando sessão...",
                "Verificando credenciais salvas no cofre do sistema.",
                false,
                None,
            ),
            Phase::LoggingIn => (
                "Aguardando Discord...",
                "Conclua a autorização no navegador que acabou de abrir.",
                false,
                None,
            ),
            Phase::LoggedOut => (
                "Entrar no AniGUI",
                "Conecte sua conta do Discord autorizada para navegar na nuvem.",
                true,
                None,
            ),
            Phase::Error(msg) => (
                "Não foi possível conectar",
                "Você pode tentar entrar novamente pelo Discord.",
                true,
                Some(msg.clone()),
            ),
            Phase::Ready => ("", "", false, None),
        };

        div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .w_full()
                    .max_w(px(440.0))
                    .p_8()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.fg_bright)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.fg_muted)
                            .child(subtitle),
                    )
                    .when_some(err_text, |el, err| {
                        el.child(
                            div()
                                .p_3()
                                .rounded_xl()
                                .bg(p.surface_elevated)
                                .border_1()
                                .border_color(p.destructive)
                                .text_xs()
                                .text_color(p.destructive)
                                .child(err),
                        )
                    })
                    .when(show_login, |el| {
                        el.child(
                            div()
                                .id("discord-login-btn")
                                .mt_2()
                                .h(px(44.0))
                                .rounded_xl()
                                .bg(p.primary)
                                .hover(|s| s.bg(p.primary_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.primary_fg)
                                .on_click(cx.listener(|this, _, _, cx| this.start_login(cx)))
                                .child("Entrar com Discord"),
                        )
                    }),
            )
    }

    fn render_browse(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if let Some(search) = &self.search_results {
            return div()
                .id("search-scroll")
                .flex_1()
                .h_full()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.fg_bright)
                                .child(format!(
                                    "Resultados para \"{}\" ({})",
                                    search.query,
                                    search.results.len()
                                )),
                        )
                        .child(
                            div()
                                .id("back-from-search")
                                .px_3()
                                .py(px(6.0))
                                .rounded_full()
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .cursor_pointer()
                                .text_xs()
                                .text_color(p.fg)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_results = None;
                                    cx.notify();
                                }))
                                .child("Voltar à pasta"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(search.results.iter().enumerate().map(|(i, r)| {
                            let target = r.path.clone();
                            let is_dir = r.kind.eq_ignore_ascii_case("directory")
                                || r.kind.eq_ignore_ascii_case("dir");
                            div()
                                .id(("search-res", i))
                                .px_4()
                                .py_3()
                                .rounded_xl()
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .hover(|s| s.bg(p.surface_hover).border_color(p.border_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_dir {
                                        this.navigate_to(target.clone(), cx);
                                    } else {
                                        let parent = target
                                            .rsplit_once('/')
                                            .map(|(a, _)| a.to_owned())
                                            .unwrap_or_default();
                                        this.navigate_to(parent, cx);
                                    }
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(p.fg_bright)
                                                .child(r.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(p.fg_muted)
                                                .child(r.path.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py(px(2.0))
                                        .rounded_full()
                                        .bg(p.primary_soft)
                                        .text_xs()
                                        .text_color(p.primary)
                                        .child(if is_dir { "Pasta" } else { "Arquivo" }),
                                )
                        })),
                )
                .into_any_element();
        }

        let Some(listing) = &self.listing else {
            return div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(p.fg_muted)
                .child("Carregando diretório...")
                .into_any_element();
        };

        let mut crumbs: Vec<(String, String)> = vec![("Início".into(), String::new())];
        let mut acc = String::new();
        for seg in self
            .current_path
            .split('/')
            .filter(|s| !s.is_empty())
        {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            crumbs.push((seg.to_owned(), acc.clone()));
        }

        let parent_path = listing.parent.clone();

        div()
            .flex_1()
            .h_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .when_some(parent_path, |el, parent| {
                                el.child(
                                    div()
                                        .id("nav-up")
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_full()
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border)
                                        .hover(|s| s.border_color(p.border_hover))
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(p.fg)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.navigate_to(parent.clone(), cx);
                                        }))
                                        .child("← Voltar"),
                                )
                            })
                            .children(crumbs.into_iter().enumerate().map(|(i, (label, path))| {
                                div()
                                    .id(("crumb", i))
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_full()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .hover(|s| s.border_color(p.primary))
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(p.fg)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.navigate_to(path.clone(), cx);
                                    }))
                                    .child(label)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg_muted)
                                    .child(format!("{} itens", listing.files.len())),
                            )
                            .child(
                                div()
                                    .id("view-grid")
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(if self.view_mode == ViewMode::Grid {
                                        p.primary_soft
                                    } else {
                                        p.surface
                                    })
                                    .border_1()
                                    .border_color(if self.view_mode == ViewMode::Grid {
                                        p.primary
                                    } else {
                                        p.border
                                    })
                                    .text_xs()
                                    .text_color(if self.view_mode == ViewMode::Grid {
                                        p.primary
                                    } else {
                                        p.fg
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view_mode = ViewMode::Grid;
                                        cx.notify();
                                    }))
                                    .child("Grid"),
                            )
                            .child(
                                div()
                                    .id("view-list")
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(if self.view_mode == ViewMode::List {
                                        p.primary_soft
                                    } else {
                                        p.surface
                                    })
                                    .border_1()
                                    .border_color(if self.view_mode == ViewMode::List {
                                        p.primary
                                    } else {
                                        p.border
                                    })
                                    .text_xs()
                                    .text_color(if self.view_mode == ViewMode::List {
                                        p.primary
                                    } else {
                                        p.fg
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view_mode = ViewMode::List;
                                        cx.notify();
                                    }))
                                    .child("Lista"),
                            ),
                    ),
            )
            .child(
                div()
                    .id("browser-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(if self.view_mode == ViewMode::Grid {
                        let mut cards = Vec::with_capacity(listing.files.len());
                        for (i, item) in listing.files.iter().enumerate() {
                            cards.push(self.render_grid_card(i, item, cx).into_any_element());
                        }
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_4()
                            .children(cards)
                            .into_any_element()
                    } else {
                        let mut rows = Vec::with_capacity(listing.files.len());
                        for (i, item) in listing.files.iter().enumerate() {
                            rows.push(self.render_list_row(i, item, cx).into_any_element());
                        }
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .children(rows)
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }

    fn render_grid_card(
        &self,
        index: usize,
        item: &FileInfo,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let full_path = media::join_path(&self.current_path, &item.name);
        let is_fav = item.is_directory && self.is_favorite(&full_path);

        let (card_bg, title_fg, meta_fg, card_border) = if item.is_directory {
            p.folder_card_colors(index)
        } else {
            (p.surface, p.fg_bright, p.fg_muted, p.border)
        };

        let badge: SharedString = if item.is_directory {
            "PASTA".into()
        } else {
            let ext = media::ext_of(&item.name);
            if ext.is_empty() {
                "ARQ".into()
            } else {
                ext.to_uppercase().into()
            }
        };

        let meta: SharedString = if item.is_directory {
            "Abrir pasta".into()
        } else {
            media::format_size(item.size).into()
        };

        let item_clone = item.clone();
        let nav_path = full_path.clone();
        let fav_path = full_path;

        div()
            .id(("grid-card", index))
            .w(px(216.0))
            .p_4()
            .rounded_2xl()
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            .hover(|s| s.border_color(p.primary))
            .cursor_pointer()
            .flex()
            .flex_col()
            .justify_between()
            .gap_3()
            .on_click(cx.listener(move |this, _, _, cx| {
                if item_clone.is_directory {
                    this.navigate_to(nav_path.clone(), cx);
                } else {
                    this.open_file_preview(&item_clone, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .px_2()
                            .py(px(3.0))
                            .rounded_full()
                            .bg(p.primary_soft)
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.primary)
                            .child(badge),
                    )
                    .when(item.is_directory, |el| {
                        el.child(
                            div()
                                .id(("fav-btn", index))
                                .px_2()
                                .py(px(2.0))
                                .rounded_full()
                                .cursor_pointer()
                                .text_sm()
                                .text_color(if is_fav { p.primary } else { meta_fg })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_favorite(&fav_path, cx);
                                }))
                                .child(if is_fav { "★" } else { "☆" }),
                        )
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(title_fg)
                    .line_clamp(2)
                    .child(item.name.clone()),
            )
            .child(div().text_xs().text_color(meta_fg).child(meta))
    }

    fn render_list_row(
        &self,
        index: usize,
        item: &FileInfo,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let full_path = media::join_path(&self.current_path, &item.name);
        let item_clone = item.clone();
        let nav_path = full_path.clone();

        div()
            .id(("list-row", index))
            .px_4()
            .py(px(10.0))
            .rounded_xl()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .hover(|s| s.bg(p.surface_hover).border_color(p.border_hover))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .on_click(cx.listener(move |this, _, _, cx| {
                if item_clone.is_directory {
                    this.navigate_to(nav_path.clone(), cx);
                } else {
                    this.open_file_preview(&item_clone, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .px_2()
                            .py(px(2.0))
                            .rounded_full()
                            .bg(p.primary_soft)
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.primary)
                            .child(if item.is_directory {
                                "PASTA".to_owned()
                            } else {
                                media::ext_of(&item.name).to_uppercase()
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.fg_bright)
                            .child(item.name.clone()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(p.fg_muted)
                    .child(if item.is_directory {
                        "Pasta".to_owned()
                    } else {
                        media::format_size(item.size)
                    }),
            )
    }

    fn render_favorites(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .flex_1()
            .h_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(p.fg_bright)
                    .child("Favoritos"),
            )
            .child(if self.favorites.is_empty() {
                div()
                    .p_6()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .text_sm()
                    .text_color(p.fg_muted)
                    .child("Nenhuma pasta favoritada ainda. Clique em ☆ em qualquer pasta para salvar.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(self.favorites.iter().enumerate().map(|(i, fav)| {
                        let open_path = fav.clone();
                        let rm_path = fav.clone();
                        div()
                            .id(("fav-row", i))
                            .px_4()
                            .py_3()
                            .rounded_xl()
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border)
                            .hover(|s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.navigate_to(open_path.clone(), cx);
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(p.fg_bright)
                                    .child(fav.clone()),
                            )
                            .child(
                                div()
                                    .id(("fav-rm", i))
                                    .px_3()
                                    .py(px(4.0))
                                    .rounded_full()
                                    .bg(p.primary_soft)
                                    .text_xs()
                                    .text_color(p.primary)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_favorite(&rm_path, cx);
                                    }))
                                    .child("Remover"),
                            )
                    }))
                    .into_any_element()
            })
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let theme_btn = |id: &'static str, mode: ThemeMode, cx: &mut Context<Self>| {
            let active = p.mode == mode;
            div()
                .id(id)
                .px_4()
                .py_2()
                .rounded_xl()
                .cursor_pointer()
                .bg(if active { p.primary } else { p.surface_elevated })
                .border_1()
                .border_color(if active { p.primary } else { p.border })
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if active { p.primary_fg } else { p.fg })
                .on_click(cx.listener(move |this, _, _, cx| this.set_theme(mode, cx)))
                .child(mode.label())
        };

        div()
            .flex_1()
            .h_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(p.fg_bright)
                    .child("Configurações"),
            )
            .child(
                div()
                    .p_5()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.fg_bright)
                            .child("Tema da Interface"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(theme_btn("st-dark", ThemeMode::Dark, cx))
                            .child(theme_btn("st-light", ThemeMode::Light, cx))
                            .child(theme_btn("st-twice", ThemeMode::Twice, cx)),
                    ),
            )
            .child(
                div()
                    .p_5()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.fg_bright)
                            .child("Pasta de Downloads"),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .rounded_xl()
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border)
                            .text_xs()
                            .text_color(p.fg_muted)
                            .child(self.settings.download_dir.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.fg_muted)
                            .child(format!(
                                "Threads: {} · Concorrência: {} · Player padrão: {}",
                                self.settings.threads,
                                self.settings.concurrency,
                                self.settings.player
                            )),
                    ),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let body = if !matches!(self.phase, Phase::Ready) {
            self.render_auth_card(cx).into_any_element()
        } else {
            let main_content = match self.nav {
                NavSection::Browse => self.render_browse(cx).into_any_element(),
                NavSection::Favorites => self.render_favorites(cx).into_any_element(),
                NavSection::Settings => self.render_settings(cx).into_any_element(),
            };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.render_sidebar(cx))
                .child(main_content)
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.fg)
            .child(self.render_header(cx))
            .child(body)
            .when_some(self.status_toast.clone(), |el, msg| {
                el.child(
                    div()
                        .h(px(28.0))
                        .px_4()
                        .bg(p.surface)
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .text_xs()
                        .text_color(p.fg_muted)
                        .child(msg),
                )
            })
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(AppView::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
