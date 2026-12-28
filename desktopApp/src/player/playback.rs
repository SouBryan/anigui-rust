//! Abrir episódios, andar na fila e escolher entre o player embutido e o externo.

use crate::app::App;
use crate::cloud::remote_url;
use crate::library::files::{chapter_note, is_audio, is_media};
use crate::platform::clock;
use crate::player::{external, mpv, proxy};
use crate::playlist;
use crate::presence::resolve;
use crate::reader::archive;
use crate::session::auth;
use eframe::egui::{self};
use std::sync::{Arc, Mutex};

/// Tempo de espera antes de abrir o player, para um duplo clique (baixar) não tocar o episódio.
pub(crate) const PLAY_CLICK_DELAY: f64 = 0.32;

/// O que está tocando no player externo.
pub(crate) struct ExternalSession {
    pub(crate) child: std::process::Child,
    pub(crate) title: String,
    pub(crate) remote: Option<String>,
    pub(crate) started_at: i64,
}

impl App {
    /// Abre um episódio da pasta atual e deixa os vizinhos na fila, para o fim do ep puxar o próximo.
    pub(crate) fn open_player(&mut self, ctx: &egui::Context, remote: String, title: String) {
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
        if archive::is_chapter(&title) {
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
        match proxy::start_proxy(&remote, &cookie) {
            Ok((url, handle)) => {
                self.open_player_url(ctx, url, title, None);
                self.player.proxy = Some(handle);
            }
            Err(e) => self.player.error = Some(e),
        }
    }

    /// Abre o player quando a janela de duplo clique já passou (clique simples em episódio).
    pub(crate) fn flush_play_click(&mut self, ctx: &egui::Context) {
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

    /// Toca uma playlist a partir de um item.
    pub(crate) fn play_playlist(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        start: usize,
        shuffle: bool,
    ) {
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

    /// Abre o item atual da fila.
    pub(crate) fn play_queue_current(&mut self, ctx: &egui::Context) {
        let Some(item) = self.queue.get(self.queue_pos).cloned() else {
            return;
        };
        self.queue_eof_handled = false;
        self.open_remote(ctx, item.path, item.name);
    }

    /// Anda `delta` itens na fila.
    pub(crate) fn queue_step(&mut self, ctx: &egui::Context, delta: isize) {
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
    pub(crate) fn poll_queue_end(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn external_play(
        &mut self,
        local: Option<&str>,
        remote: Option<&str>,
        title: &str,
    ) -> bool {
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
            let remote_pair = remote.zip(cookie.as_deref());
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
                    started_at: clock::now(),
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

    /// Abre o player embutido num endereço.
    pub(crate) fn open_player_url(
        &mut self,
        ctx: &egui::Context,
        url: String,
        title: String,
        cookie: Option<String>,
    ) {
        self.player.proxy = None;
        self.player.audio = is_audio(&title);
        let volume = self.saved_player_volume();
        match mpv::Player::new(ctx.clone(), url, cookie) {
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

    /// Volume salvo do tipo atual: vídeo e áudio têm valores próprios, ambos começam em 70%.
    fn saved_player_volume(&self) -> u32 {
        if self.player.audio {
            self.settings.current.volume_audio
        } else {
            self.settings.current.volume_video
        }
    }

    /// Id no MyAnimeList da série que está no player, pela mesma resolução que o presence usa.
    pub(crate) fn player_mal_id(&self) -> Option<i64> {
        resolve::resolve_media(
            self.player.remote.as_deref(),
            &self.player.title,
            self.catalog.anime.entries.as_deref(),
        )
        .mal_id
    }
}

#[cfg(test)]
mod tests;
