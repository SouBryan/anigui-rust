//! AniGUI Desktop (GPUI) — v0.7.0-dev.2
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

mod player;
mod theme;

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

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use anitsu::{DirectoryListing, FileInfo, SearchResponse};
use gpui::{
    App, AsyncApp, Bounds, Context, FocusHandle, ImageSource, KeyDownEvent, RenderImage,
    SharedString, WeakEntity, Window, WindowBounds, WindowOptions, div, img, prelude::*, px,
    rgb, size,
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

fn format_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn stream_url_for(remote: &str) -> Result<String, String> {
    let base = format!("{}/api/download", anitsu::default_base());
    let url = url::Url::parse_with_params(&base, &[("path", remote)]).map_err(|e| e.to_string())?;
    Ok(url.to_string())
}

struct PlayerSession {
    mpv: player::MpvPlayer,
    remote: String,
    title: String,
    is_audio: bool,
    frame: Option<Arc<RenderImage>>,
    queue: Vec<FileInfo>,
    queue_pos: usize,
    chapters: Vec<player::Chapter>,
    tracks: Vec<player::Track>,
    show_tracks: bool,
    time_pos: f64,
    duration: f64,
    paused: bool,
    volume: f64,
    muted: bool,
    tick_count: u32,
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
    history: history::History,
    presence: presence::Presence,
    search_query: String,
    search_focus: FocusHandle,
    search_results: Option<SearchResponse>,
    search_busy: bool,
    favorites: Vec<String>,
    player: Option<PlayerSession>,
    player_focus: FocusHandle,
    external_streams: Vec<external::Stream>,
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
        let mut presence = presence::Presence::start();
        if !loaded_settings.discord_presence {
            presence.update(presence::State::Disabled);
        }

        let view = Self {
            phase: Phase::Loading,
            nav: NavSection::Browse,
            view_mode: ViewMode::Grid,
            settings: loaded_settings,
            palette,
            session: None,
            current_path: String::new(),
            listing: None,
            history: history::History::new(history::Spot::Folder(String::new())),
            presence,
            search_query: String::new(),
            search_focus: cx.focus_handle(),
            search_results: None,
            search_busy: false,
            favorites,
            player: None,
            player_focus: cx.focus_handle(),
            external_streams: Vec::new(),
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
                        let msg_changed = view.poll_messages();
                        let player_changed = view.poll_player();
                        if msg_changed || player_changed {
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
                            self.sync_presence();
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
        self.player = None;
        self.external_streams.clear();
        self.session = None;
        self.listing = None;
        self.search_results = None;
        self.current_path.clear();
        self.phase = Phase::LoggedOut;
        self.status_toast = None;
        self.sync_presence();
        cx.notify();
    }

    fn navigate_to(&mut self, path: String, cx: &mut Context<Self>) {
        self.history.push(history::Spot::Folder(path.clone()));
        self.load_folder(path, cx);
    }

    fn navigate_back(&mut self, cx: &mut Context<Self>) {
        if let Some(history::Spot::Folder(path)) = self.history.back() {
            self.load_folder(path, cx);
        }
    }

    fn navigate_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(history::Spot::Folder(path)) = self.history.forward() {
            self.load_folder(path, cx);
        }
    }

    fn load_folder(&mut self, path: String, cx: &mut Context<Self>) {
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

    fn sync_presence(&mut self) {
        if !self.settings.discord_presence {
            self.presence.update(presence::State::Disabled);
            return;
        }
        if let Some(p) = &self.player {
            let info = presence::resolve_media(Some(&p.remote), &p.title, None);
            let (start, end) = if !p.paused && p.duration > 0.0 {
                let now = presence::now();
                let start = now - p.time_pos.max(0.0) as i64;
                let end = start + p.duration.max(0.0) as i64;
                (Some(start), Some(end))
            } else {
                (None, None)
            };
            self.presence.update(presence::State::Watching {
                title: info.title,
                episode: info.episode,
                cover: info.cover,
                start,
                end,
                audio: p.is_audio,
            });
            return;
        }
        if self.session.is_none() {
            self.presence.update(presence::State::Disabled);
        } else if self.search_results.is_some() {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Busca));
        } else {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Acervo));
        }
    }

    fn poll_player(&mut self) -> bool {
        let mut advance_next = false;
        let mut changed = false;
        let mut new_toast: Option<String> = None;

        if let Some(p) = &mut self.player {
            if let Some(err) = p.mpv.poll_events() {
                new_toast = Some(format!("mpv: {err}"));
            }
            p.tick_count = p.tick_count.wrapping_add(1);
            let time_pos = p.mpv.time_pos();
            let duration = p.mpv.duration();
            let paused = p.mpv.paused();
            let volume = p.mpv.volume();
            let muted = p.mpv.muted();

            if (time_pos - p.time_pos).abs() > 0.1
                || (duration - p.duration).abs() > 0.1
                || paused != p.paused
                || (volume - p.volume).abs() > 0.5
                || muted != p.muted
            {
                changed = true;
            }
            p.time_pos = time_pos;
            p.duration = duration;
            p.paused = paused;
            p.volume = volume;
            p.muted = muted;

            if p.tick_count % 20 == 1 || (p.chapters.is_empty() && duration > 0.0) {
                let ch = p.mpv.chapters();
                let tr = p.mpv.tracks();
                if ch != p.chapters || tr != p.tracks {
                    p.chapters = ch;
                    p.tracks = tr;
                    changed = true;
                }
            }
            if p.mpv.eof() && p.queue_pos + 1 < p.queue.len() {
                advance_next = true;
            }
        }
        if let Some(msg) = new_toast {
            self.status_toast = Some(msg);
            changed = true;
        }
        if self.player.is_some() {
            self.sync_presence();
        }
        if advance_next {
            self.step_episode_internal(1);
            changed = true;
        }
        changed
    }

    fn open_file_preview(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        if !media::is_media(&file.name) {
            self.status_toast = Some(format!(
                "Arquivo {} ({}) — suporte a .cbz e downloads chega na v0.7.0-dev.3",
                file.name,
                media::format_size(file.size)
            ));
            cx.notify();
            return;
        }

        let queue: Vec<FileInfo> = self
            .listing
            .as_ref()
            .map(|l| {
                l.files
                    .iter()
                    .filter(|f| !f.is_directory && media::is_media(&f.name))
                    .cloned()
                    .collect()
            })
            .unwrap_or_else(|| vec![file.clone()]);
        let queue_pos = queue
            .iter()
            .position(|f| f.name == file.name)
            .unwrap_or(0);

        self.open_from_queue(queue, queue_pos, cx);
    }

    fn open_from_queue(&mut self, queue: Vec<FileInfo>, queue_pos: usize, cx: &mut Context<Self>) {
        let Some(file) = queue.get(queue_pos).cloned() else {
            return;
        };
        let remote = media::join_path(&self.current_path, &file.name);
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let cookie = match client_for(&mut session) {
            Ok(_) => {
                self.session = Some(session.clone());
                auth::cookie_from_session(&session).ok()
            }
            Err(e) => {
                self.status_toast = Some(e);
                cx.notify();
                return;
            }
        };

        if let Some(kind) = external::Kind::parse(&self.settings.player) {
            let configured = match kind {
                external::Kind::Mpv => self.settings.mpv_path.clone(),
                external::Kind::Vlc => self.settings.vlc_path.clone(),
            };
            let pair = cookie.as_deref().map(|c| (remote.as_str(), c));
            match external::launch(kind, &file.name, None, pair, &configured) {
                Ok(launch) => {
                    if let Some(stream) = launch.stream {
                        self.external_streams.push(stream);
                    }
                    self.status_toast = Some(format!("Aberto no player externo: {}", file.name));
                }
                Err(e) => {
                    self.status_toast = Some(format!("Erro ao abrir player externo: {e}"));
                }
            }
            cx.notify();
            return;
        }

        let url = match stream_url_for(&remote) {
            Ok(u) => u,
            Err(e) => {
                self.status_toast = Some(e);
                cx.notify();
                return;
            }
        };

        let is_audio = media::is_audio(&file.name);
        let init_vol = if is_audio {
            self.settings.volume_audio as f64
        } else {
            self.settings.volume_video as f64
        };

        self.player = None;
        match player::MpvPlayer::open(&url, cookie.as_deref(), init_vol) {
            Ok(mpv) => {
                self.player = Some(PlayerSession {
                    mpv,
                    remote,
                    title: file.name,
                    is_audio,
                    frame: None,
                    queue,
                    queue_pos,
                    chapters: Vec::new(),
                    tracks: Vec::new(),
                    show_tracks: false,
                    time_pos: 0.0,
                    duration: 0.0,
                    paused: false,
                    volume: init_vol,
                    muted: false,
                    tick_count: 0,
                });
                self.status_toast = None;
                self.sync_presence();
            }
            Err(e) => {
                self.status_toast = Some(format!("Player: {e}"));
            }
        }
        cx.notify();
    }

    fn step_episode_internal(&mut self, delta: isize) {
        let Some(p) = &self.player else {
            return;
        };
        let next_idx = p.queue_pos as isize + delta;
        if next_idx < 0 || next_idx as usize >= p.queue.len() {
            return;
        }
        let queue = p.queue.clone();
        let next_pos = next_idx as usize;
        let Some(file) = queue.get(next_pos).cloned() else {
            return;
        };
        let remote = media::join_path(&self.current_path, &file.name);
        let cookie = self
            .session
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        let Ok(url) = stream_url_for(&remote) else {
            return;
        };
        let is_audio = media::is_audio(&file.name);
        let init_vol = if is_audio {
            self.settings.volume_audio as f64
        } else {
            self.settings.volume_video as f64
        };
        self.player = None;
        if let Ok(mpv) = player::MpvPlayer::open(&url, cookie.as_deref(), init_vol) {
            self.player = Some(PlayerSession {
                mpv,
                remote,
                title: file.name,
                is_audio,
                frame: None,
                queue,
                queue_pos: next_pos,
                chapters: Vec::new(),
                tracks: Vec::new(),
                show_tracks: false,
                time_pos: 0.0,
                duration: 0.0,
                paused: false,
                volume: init_vol,
                muted: false,
                tick_count: 0,
            });
            self.sync_presence();
        }
    }

    fn close_player(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.player.take() {
            p.mpv.stop();
        }
        self.sync_presence();
        cx.notify();
    }

    fn save_player_volume(&mut self, vol: f64, is_audio: bool) {
        let clamped = vol.clamp(0.0, 100.0).round() as u32;
        if is_audio {
            self.settings.volume_audio = clamped;
        } else {
            self.settings.volume_video = clamped;
        }
        let _ = settings::save(&self.settings);
    }

    fn handle_player_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(p) = &mut self.player else {
            return;
        };
        match event.keystroke.key.as_str() {
            "space" => p.mpv.toggle_pause(),
            "left" => p.mpv.skip(-10.0),
            "right" => p.mpv.skip(10.0),
            "m" => p.mpv.toggle_mute(),
            "escape" => {
                self.close_player(cx);
                return;
            }
            _ => {}
        }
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
                            .child("v0.7.0-dev.2"),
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
                            .when(self.history.can_back(), |el| {
                                el.child(
                                    div()
                                        .id("hist-back")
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
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.navigate_back(cx);
                                        }))
                                        .child("←"),
                                )
                            })
                            .when(self.history.can_forward(), |el| {
                                el.child(
                                    div()
                                        .id("hist-fwd")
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
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.navigate_forward(cx);
                                        }))
                                        .child("→"),
                                )
                            })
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
                                        .child("↑ Pasta acima"),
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
            .child({
                let player_opt = |id: &'static str, key: &'static str, label: &'static str, cx: &mut Context<Self>| {
                    let active = self.settings.player.eq_ignore_ascii_case(key);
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.player = key.to_owned();
                            let _ = settings::save(&this.settings);
                            cx.notify();
                        }))
                        .child(label)
                };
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
                            .child("Player e Integrações"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .flex_wrap()
                            .child(player_opt("pl-emb", "embedded", "Embutido (libmpv)", cx))
                            .child(player_opt("pl-mpv", "mpv", "MPV Externo", cx))
                            .child(player_opt("pl-vlc", "vlc", "VLC Externo", cx))
                            .child(
                                div()
                                    .id("discord-rpc-toggle")
                                    .px_4()
                                    .py_2()
                                    .rounded_xl()
                                    .cursor_pointer()
                                    .bg(if self.settings.discord_presence {
                                        p.primary_soft
                                    } else {
                                        p.surface_elevated
                                    })
                                    .border_1()
                                    .border_color(if self.settings.discord_presence {
                                        p.primary
                                    } else {
                                        p.border
                                    })
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if self.settings.discord_presence {
                                        p.primary
                                    } else {
                                        p.fg_muted
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings.discord_presence = !this.settings.discord_presence;
                                        let _ = settings::save(&this.settings);
                                        this.sync_presence();
                                        cx.notify();
                                    }))
                                    .child(if self.settings.discord_presence {
                                        "Discord Rich Presence: Ativo"
                                    } else {
                                        "Discord Rich Presence: Desligado"
                                    }),
                            ),
                    )
            })
    }

    fn render_player(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let Some(ps) = &self.player else {
            return div().into_any_element();
        };

        let skip_info = media::skip_chapter_at(&ps.chapters, ps.duration, ps.time_pos);
        let has_prev = ps.queue_pos > 0;
        let has_next = ps.queue_pos + 1 < ps.queue.len();

        let segments_total = 40usize;
        let mut seek_segments = Vec::with_capacity(segments_total);
        let ratio = if ps.duration > 0.0 {
            (ps.time_pos / ps.duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled_count = (ratio * segments_total as f64).round() as usize;
        let dur = ps.duration;
        for idx in 0..segments_total {
            let filled = idx < filled_count;
            let target_sec = if dur > 0.0 {
                ((idx as f64 + 0.5) / segments_total as f64) * dur
            } else {
                0.0
            };
            seek_segments.push(
                div()
                    .id(("seek-seg", idx))
                    .flex_1()
                    .h_full()
                    .cursor_pointer()
                    .bg(if filled { p.primary } else { p.surface_elevated })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(pl) = &this.player {
                            pl.mpv.seek_exact(target_sec);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        let mut audio_rows = Vec::new();
        let mut sub_rows = Vec::new();
        for (i, tr) in ps.tracks.iter().enumerate() {
            let tid = tr.id;
            let kind = tr.kind.clone();
            let selected = tr.selected;
            let row = div()
                .id(("track-row", i))
                .px_3()
                .py(px(6.0))
                .rounded_lg()
                .cursor_pointer()
                .bg(if selected { p.primary_soft } else { p.surface_elevated })
                .border_1()
                .border_color(if selected { p.primary } else { p.border })
                .text_xs()
                .text_color(if selected { p.primary } else { p.fg })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(pl) = &this.player {
                        pl.mpv.set_track(&kind, tid);
                    }
                    cx.notify();
                }))
                .child(tr.label())
                .into_any_element();
            if tr.kind == "audio" {
                audio_rows.push(row);
            } else {
                sub_rows.push(row);
            }
        }

        div()
            .id("player-root")
            .track_focus(&self.player_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_player_key(ev, cx);
            }))
            .flex_1()
            .h_full()
            .p_5()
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
                            .gap_3()
                            .child(
                                div()
                                    .id("player-back")
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_full()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .hover(|s| s.border_color(p.primary))
                                    .cursor_pointer()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.fg)
                                    .on_click(cx.listener(|this, _, _, cx| this.close_player(cx)))
                                    .child("← Voltar ao acervo"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_bright)
                                    .truncate()
                                    .child(ps.title.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(has_prev, |el| {
                                el.child(
                                    div()
                                        .id("ep-prev")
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
                                            this.step_episode_internal(-1);
                                            cx.notify();
                                        }))
                                        .child("⏮ Anterior"),
                                )
                            })
                            .when(has_next, |el| {
                                el.child(
                                    div()
                                        .id("ep-next")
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
                                            this.step_episode_internal(1);
                                            cx.notify();
                                        }))
                                        .child("Próximo ⏭"),
                                )
                            })
                            .child(
                                div()
                                    .id("tracks-toggle")
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_full()
                                    .bg(if ps.show_tracks { p.primary_soft } else { p.surface })
                                    .border_1()
                                    .border_color(if ps.show_tracks { p.primary } else { p.border })
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(if ps.show_tracks { p.primary } else { p.fg })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(pl) = &mut this.player {
                                            pl.show_tracks = !pl.show_tracks;
                                        }
                                        cx.notify();
                                    }))
                                    .child("Áudio / Legendas"),
                            ),
                    ),
            )
            .child(
                div()
                    .id("video-stage")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded_2xl()
                    .overflow_hidden()
                    .bg(rgb(0x000000))
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.player_focus.focus(window, cx);
                        if let Some(pl) = &this.player {
                            pl.mpv.toggle_pause();
                        }
                        cx.notify();
                    }))
                    .child(if let Some(frame) = ps.frame.clone() {
                        img(ImageSource::Render(frame))
                            .size_full()
                            .object_fit(gpui::ObjectFit::Contain)
                            .into_any_element()
                    } else {
                        div()
                            .text_sm()
                            .text_color(p.fg_muted)
                            .child(if ps.is_audio {
                                "Reproduzindo áudio..."
                            } else {
                                "Carregando vídeo..."
                            })
                            .into_any_element()
                    })
                    .when_some(skip_info, |el, (kind, target)| {
                        let label = match kind {
                            media::SkipKind::Opening => "Pular Abertura ⏭",
                            media::SkipKind::Ending => "Pular Encerramento ⏭",
                        };
                        el.child(
                            div()
                                .id("skip-op-ed")
                                .absolute()
                                .bottom_5()
                                .right_5()
                                .px_4()
                                .py_2()
                                .rounded_full()
                                .bg(p.primary)
                                .hover(|s| s.bg(p.primary_hover))
                                .cursor_pointer()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(p.primary_fg)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(pl) = &this.player {
                                        pl.mpv.seek_exact(target);
                                    }
                                    cx.notify();
                                }))
                                .child(label),
                        )
                    }),
            )
            .when(ps.show_tracks, |el| {
                el.child(
                    div()
                        .p_4()
                        .rounded_2xl()
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .flex()
                        .gap_6()
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(p.fg_muted)
                                        .child("ÁUDIO"),
                                )
                                .child(div().flex().gap_2().flex_wrap().children(audio_rows)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(p.fg_muted)
                                        .child("LEGENDAS"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .id("sub-off")
                                                .px_3()
                                                .py(px(6.0))
                                                .rounded_lg()
                                                .cursor_pointer()
                                                .bg(p.surface_elevated)
                                                .border_1()
                                                .border_color(p.border)
                                                .text_xs()
                                                .text_color(p.fg_muted)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Some(pl) = &this.player {
                                                        pl.mpv.disable_track("sub");
                                                    }
                                                    cx.notify();
                                                }))
                                                .child("Desligada"),
                                        )
                                        .children(sub_rows),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .p_4()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .h(px(10.0))
                            .w_full()
                            .rounded_full()
                            .overflow_hidden()
                            .flex()
                            .children(seek_segments),
                    )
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
                                    .child(
                                        div()
                                            .id("play-pause-btn")
                                            .px_4()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.primary)
                                            .hover(|s| s.bg(p.primary_hover))
                                            .cursor_pointer()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(p.primary_fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(pl) = &this.player {
                                                    pl.mpv.toggle_pause();
                                                }
                                                cx.notify();
                                            }))
                                            .child(if ps.paused { "▶ Tocar" } else { "⏸ Pausar" }),
                                    )
                                    .child(
                                        div()
                                            .id("skip-back-10")
                                            .px_3()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(pl) = &this.player {
                                                    pl.mpv.skip(-10.0);
                                                }
                                                cx.notify();
                                            }))
                                            .child("-10s"),
                                    )
                                    .child(
                                        div()
                                            .id("skip-fwd-10")
                                            .px_3()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(pl) = &this.player {
                                                    pl.mpv.skip(10.0);
                                                }
                                                cx.notify();
                                            }))
                                            .child("+10s"),
                                    )
                                    .child(
                                        div()
                                            .ml_2()
                                            .text_xs()
                                            .text_color(p.fg_muted)
                                            .child(format!(
                                                "{} / {}",
                                                format_time(ps.time_pos),
                                                format_time(ps.duration)
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("vol-mute")
                                            .px_3()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(pl) = &this.player {
                                                    pl.mpv.toggle_mute();
                                                }
                                                cx.notify();
                                            }))
                                            .child(if ps.muted { "Mudo" } else { "Som" }),
                                    )
                                    .child(
                                        div()
                                            .id("vol-down")
                                            .px_2()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let saved = if let Some(pl) = &mut this.player {
                                                    let v = (pl.volume - 10.0).clamp(0.0, 100.0);
                                                    pl.mpv.set_volume(v);
                                                    pl.volume = v;
                                                    Some((v, pl.is_audio))
                                                } else {
                                                    None
                                                };
                                                if let Some((v, is_audio)) = saved {
                                                    this.save_player_volume(v, is_audio);
                                                }
                                                cx.notify();
                                            }))
                                            .child("-"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.fg_muted)
                                            .child(format!("{:.0}%", ps.volume)),
                                    )
                                    .child(
                                        div()
                                            .id("vol-up")
                                            .px_2()
                                            .py(px(6.0))
                                            .rounded_full()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let saved = if let Some(pl) = &mut this.player {
                                                    let v = (pl.volume + 10.0).clamp(0.0, 100.0);
                                                    pl.mpv.set_volume(v);
                                                    pl.volume = v;
                                                    Some((v, pl.is_audio))
                                                } else {
                                                    None
                                                };
                                                if let Some((v, is_audio)) = saved {
                                                    this.save_player_volume(v, is_audio);
                                                }
                                                cx.notify();
                                            }))
                                            .child("+"),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(ps) = &mut self.player {
            if let Some(next_frame) = ps.mpv.render_frame(1280, 720) {
                if let Some(prev) = ps.frame.replace(next_frame) {
                    window.drop_image(prev);
                }
            }
            if !ps.paused {
                window.request_animation_frame();
            }
        }

        let p = self.palette;

        let body = if !matches!(self.phase, Phase::Ready) {
            self.render_auth_card(cx).into_any_element()
        } else if self.player.is_some() {
            self.render_player(cx).into_any_element()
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
