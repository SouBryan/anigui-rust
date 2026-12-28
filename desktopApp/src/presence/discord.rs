//! Cartão do Discord e a conexão que o mantém.

use crate::platform::clock::now;
use discordipc::Client;
use discordipc::activity::{Activity, ActivityType, Assets, Button, Timestamps};
use discordipc::packet::Packet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Key do asset em Rich Presence > Art Assets no Developer Portal.
const LARGE_IMAGE: &str = "anigui_512x512";

/// Asset do MyAnimeList subido no mesmo Developer Portal, usado no estilo `generico`.
const MAL_IMAGE: &str = "myanimelist_3840x3840";

/// Rótulo do botão do cartão (o Discord aceita até 32 caracteres).
const MAL_BUTTON: &str = "Ver no MyAnimeList";

/// Tela aberta quando nada toca.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IdleArea {
    Acervo,
    Catalogo,
    /// Catálogo de mangá, servido pela API própria.
    Mangas,
    Busca,
    Playlist,
}

/// O que o cartão do Discord deve mostrar.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum State {
    Disabled,
    Idle(IdleArea),
    /// `start` e `end` em unix seg. (para barra de progresso); `None` se pausado ou sem duração.
    Watching {
        title: String,
        episode: Option<String>,
        cover: Option<String>,
        start: Option<i64>,
        end: Option<i64>,
        audio: bool,
        /// Link do MyAnimeList: vira o botão do cartão ("Ver no MyAnimeList").
        link: Option<String>,
    },
    Reading {
        /// Nome do arquivo aberto (`Capitulo 32.cbz`): o "capítulo" na segunda linha.
        title: String,
        /// Título da série no catálogo de mangá. `None` quando a pasta não está no catálogo, e aí o
        /// nome do arquivo é tudo o que se tem para mostrar.
        series: Option<String>,
        page: usize,
        pages: usize,
        /// Quando o capítulo foi aberto: dá ao Discord um "há quanto tempo" estável, em vez de ele
        /// reiniciar o relógio a cada página virada (a página muda o estado, e o estado muda a activity).
        start: i64,
        /// Capa da série, vinda do catálogo de mangá. `None` quando o título não está no catálogo.
        cover: Option<String>,
        /// Link do MyAnimeList do mangá: vira o botão do cartão.
        link: Option<String>,
    },
}

/// Ligação com o Discord, mantida por uma thread própria.
pub(crate) struct Presence {
    tx: Sender<State>,
    last: Option<State>,
    /// Estilo "genérico": o cartão sai por outra Application (a do anime ou a do mangá) e a leitura
    /// usa o tipo `Watching`. O nome que aparece no cartão é o da Application — não dá para trocá-lo
    /// por RPC —, então o estilo genérico é o que permite não exibir "AniGUI".
    generic: Arc<AtomicBool>,
}

impl Presence {
    /// Sobe a thread que fala com o Discord.
    pub(crate) fn start() -> Self {
        let generic = Arc::new(AtomicBool::new(false));
        // Nos testes não há Discord do outro lado: sem thread, o canal só descarta o que chega.
        if cfg!(test) {
            return Self {
                tx: mpsc::channel().0,
                last: None,
                generic,
            };
        }
        let flag = generic.clone();
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("discord-rpc".into())
            .spawn(move || run(rx, flag));
        Self {
            tx,
            last: None,
            generic,
        }
    }

    /// Troca o estilo; quando muda, o próximo `update` reenvia mesmo que o estado seja o mesmo.
    pub(crate) fn set_generic(&mut self, on: bool) {
        if self.generic.swap(on, Ordering::Relaxed) != on {
            self.last = None;
        }
    }

    /// Chamado todo frame; só envia quando muda (`start`/`end` toleram 3 s de deriva).
    pub(crate) fn update(&mut self, state: State) {
        if let Some(last) = &self.last {
            let same = match (last, &state) {
                (
                    State::Watching {
                        title: ta,
                        episode: ea,
                        cover: ca,
                        start: Some(sa),
                        end: enda,
                        audio: xa,
                        link: la,
                    },
                    State::Watching {
                        title: tb,
                        episode: eb,
                        cover: cb,
                        start: Some(sb),
                        end: endb,
                        audio: yb,
                        link: lb,
                    },
                ) => {
                    let end_ok = match (enda, endb) {
                        (Some(a), Some(b)) => (a - b).abs() <= 3,
                        (None, None) => true,
                        _ => false,
                    };
                    ta == tb
                        && ea == eb
                        && ca == cb
                        && xa == yb
                        && la == lb
                        && (sa - sb).abs() <= 3
                        && end_ok
                }
                _ => last == &state,
            };
            if same {
                return;
            }
        }
        self.last = Some(state.clone());
        let _ = self.tx.send(state);
    }
}

fn clip(s: &str) -> String {
    // Discord exige 2..=128 caracteres.
    let mut out: String = s.chars().take(120).collect();
    if out.chars().count() < 2 {
        out.push_str("  ");
    }
    out
}

/// As duas linhas do presence de leitura: em cima a série (ou o nome do arquivo, sem catálogo) e
/// embaixo o capítulo com a página. A contagem de páginas sozinha já foi a linha de baixo inteira;
/// com o catálogo na mão vale mais dizer qual capítulo está aberto.
fn reading_lines(title: &str, series: Option<&str>, page: usize, pages: usize) -> (String, String) {
    let details = clip(series.unwrap_or(title));
    let pages_text = if pages > 0 {
        format!("Página {} de {}", page + 1, pages)
    } else {
        "Abrindo...".to_owned()
    };
    let state = match series {
        Some(_) => clip(&format!("{title} · {pages_text}")),
        None => clip(&pages_text),
    };
    (details, state)
}

/// Cartão com a capa e o selo da marca no canto (`small_image`): o logo do AniGUI no estilo `app`, o
/// do MyAnimeList no `generico`. Sem capa, o logo grande é o próprio selo.
fn cover_assets(cover: Option<&str>, text: &str, generic: bool) -> Assets {
    let logo = if generic {
        (MAL_IMAGE, "MyAnimeList")
    } else {
        (LARGE_IMAGE, "AniGUI")
    };
    match cover {
        Some(url) => Assets::new()
            .large_image(url, Some(text))
            .small_image(logo.0, Some(logo.1)),
        None => Assets::new().large_image(logo.0, Some(logo.1)),
    }
}

fn activity(state: &State, idle_since: i64, generic: bool) -> Activity {
    let logo = if generic {
        (MAL_IMAGE, "MyAnimeList")
    } else {
        (LARGE_IMAGE, "AniGUI")
    };
    let default_assets = Assets::new().large_image(logo.0, Some(logo.1));
    match state {
        State::Disabled => Activity::new(),
        State::Idle(area) => {
            let details = match area {
                IdleArea::Acervo => "Navegando nos animes",
                IdleArea::Catalogo => "Navegando no catálogo",
                IdleArea::Mangas => "Navegando nos mangás",
                IdleArea::Busca => "Procurando animes",
                IdleArea::Playlist => "Navegando nas playlists",
            };
            Activity::new()
                .details(details)
                .timestamps(Timestamps::new().start(idle_since))
                .assets(default_assets)
        }
        State::Watching {
            title,
            episode,
            cover,
            start,
            end,
            audio,
            link,
        } => {
            let assets = cover_assets(cover.as_deref(), &clip(title), generic);
            let action = match (start, audio) {
                (None, _) => "Pausado",
                (_, true) => "Ouvindo",
                _ => "Assistindo",
            };
            let state_text = match episode {
                Some(ep) => format!("{ep} · {action}"),
                None => action.to_owned(),
            };
            let mut a = Activity::new()
                .kind(if *audio {
                    ActivityType::Listening
                } else {
                    ActivityType::Watching
                })
                .details(clip(title))
                .state(clip(&state_text))
                .assets(assets);
            if let Some(s) = start {
                let mut ts = Timestamps::new().start(*s);
                if let Some(e) = end {
                    ts = ts.end(*e);
                }
                a = a.timestamps(ts);
            }
            if let Some(url) = link {
                a = a.button(Button::new(MAL_BUTTON, url));
            }
            a
        }
        State::Reading {
            title,
            series,
            page,
            pages,
            start,
            cover,
            link,
        } => {
            let (details, state) = reading_lines(title, series.as_deref(), *page, *pages);
            let assets = cover_assets(cover.as_deref(), &details, generic);
            // `Watching` é o tipo que o Discord desenha como "Assistindo" (não existe "Lendo"). O nome da
            // Application aparece no cartão em qualquer tipo; quem o troca é o id escolhido em `app_id`.
            let kind = if generic {
                ActivityType::Watching
            } else {
                ActivityType::Playing
            };
            let mut a = Activity::new()
                .kind(kind)
                .details(details)
                .state(state)
                .assets(assets)
                .timestamps(Timestamps::new().start(*start));
            if let Some(url) = link {
                a = a.button(Button::new(MAL_BUTTON, url));
            }
            a
        }
    }
}

/// Application que assina o cartão. No estilo genérico o mangá tem app própria ("Mangas"): ler quadrinho
/// com o cartão creditado a "Animes" ficaria errado. Sem id de mangá na config, cai na de anime.
fn app_id(state: &State, generic: bool) -> &'static str {
    if !generic {
        return crate::config::discord_client_id();
    }
    match state {
        State::Reading { .. } | State::Idle(IdleArea::Mangas) => {
            crate::config::discord_client_id_generic_manga()
        }
        _ => crate::config::discord_client_id_generic(),
    }
}

fn run(rx: Receiver<State>, generic: Arc<AtomicBool>) {
    // Sem nenhuma ID no client.config.json: presence desligado (só esvazia a fila). Uma id só no
    // estilo genérico já basta, então as três vazias é que desligam.
    let none_configured = crate::config::discord_client_id().is_empty()
        && crate::config::discord_client_id_generic().is_empty()
        && crate::config::discord_client_id_generic_manga().is_empty();
    if none_configured {
        while rx.recv().is_ok() {}
        return;
    }
    let mut client: Option<Client<discordipc::InnerClient>> = None;
    // Application com que a conexão viva está identificada: o estilo pode trocar de id.
    let mut connected: Option<String> = None;
    let mut pending: Option<State> = Some(State::Idle(IdleArea::Acervo));
    let mut idle_since = now();
    let mut last_sent: Option<State> = None;
    let mut retry_at = Instant::now();
    loop {
        // Junta rajadas: fica só com o último estado (limite do Discord: 5 updates / 20 s).
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(s) => pending = Some(s),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(s) = rx.try_recv() {
            pending = Some(s);
        }
        let Some(state) = pending.clone() else {
            continue;
        };
        if matches!(state, State::Disabled) {
            if let Some(c) = client.take() {
                let _ = c.send_and_wait(Packet::new_activity(None, None));
                let _ = c.disconnect();
            }
            connected = None;
            pending = None;
            last_sent = Some(state);
            continue;
        }
        // O estilo escolhe a Application: `generico` usa a id própria (nome e ícone dela no cartão),
        // caindo na do AniGUI quando a config não traz uma.
        let style = generic.load(Ordering::Relaxed);
        let wanted = app_id(&state, style);
        if client.is_some() && connected.as_deref() != Some(wanted) {
            if let Some(c) = client.take() {
                let _ = c.send_and_wait(Packet::new_activity(None, None));
                let _ = c.disconnect();
            }
            connected = None;
            last_sent = None;
        }
        if client.is_none() {
            if Instant::now() < retry_at {
                continue;
            }
            let c = Client::new_simple(wanted.to_owned());
            match c.connect_and_wait().map(|p| p.filter()) {
                Ok(Ok(_)) => {
                    client = Some(c);
                    connected = Some(wanted.to_owned());
                }
                _ => {
                    retry_at = Instant::now() + Duration::from_secs(20);
                    continue;
                }
            }
        }
        let c = client.as_ref().unwrap();
        if matches!(state, State::Idle(_))
            && last_sent
                .as_ref()
                .is_some_and(|l| !matches!(l, State::Idle(_)))
        {
            idle_since = now();
        }
        let packet = Packet::new_activity(Some(&activity(&state, idle_since, style)), None);
        match c.send_and_wait(packet) {
            Ok(_) => {
                pending = None;
                last_sent = Some(state);
                std::thread::sleep(Duration::from_secs(4));
            }
            Err(_) => {
                let _ = c.disconnect();
                client = None;
                retry_at = Instant::now() + Duration::from_secs(5);
            }
        }
    }
    if let Some(c) = client {
        let _ = c.disconnect();
    }
}

#[cfg(test)]
mod tests;
