//! Discord Rich Presence: thread própria, sem travar a UI. Discord fechado = tenta de novo depois.

use discordipc::Client;
use discordipc::activity::{Activity, ActivityType, Assets, Button, Timestamps};
use discordipc::packet::Packet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Key do asset em Rich Presence > Art Assets no Developer Portal.
const LARGE_IMAGE: &str = "anigui_512x512";
/// Asset do MyAnimeList subido no mesmo Developer Portal, usado no estilo `generico`.
const MAL_IMAGE: &str = "myanimelist_3840x3840";
/// Rótulo do botão do cartão (o Discord aceita até 32 caracteres).
const MAL_BUTTON: &str = "Ver no MyAnimeList";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdleArea {
    Acervo,
    Catalogo,
    /// Catálogo de mangá, servido pela API própria.
    Mangas,
    Busca,
    Playlist,
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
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

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MediaInfo {
    pub title: String,
    pub episode: Option<String>,
    pub cover: Option<String>,
    /// Id no MyAnimeList da série resolvida (para o botão "abrir no MyAnimeList").
    pub mal_id: Option<i64>,
}

pub struct Presence {
    tx: Sender<State>,
    last: Option<State>,
    /// Estilo "genérico": o cartão sai por outra Application (a do anime ou a do mangá) e a leitura
    /// usa o tipo `Watching`. O nome que aparece no cartão é o da Application — não dá para trocá-lo
    /// por RPC —, então o estilo genérico é o que permite não exibir "AniGUI".
    generic: Arc<AtomicBool>,
}

impl Presence {
    pub fn start() -> Self {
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
    pub fn set_generic(&mut self, on: bool) {
        if self.generic.swap(on, Ordering::Relaxed) != on {
            self.last = None;
        }
    }

    /// Chamado todo frame; só envia quando muda (`start`/`end` toleram 3 s de deriva).
    pub fn update(&mut self, state: State) {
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

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Resolve título limpo do anime, número do episódio e capa da AniAPI a partir do caminho remoto.
pub fn resolve_media(
    remote_path: Option<&str>,
    fallback_title: &str,
    catalog: Option<&[crate::catalog::Entry]>,
) -> MediaInfo {
    let filename = remote_path
        .and_then(|p| p.trim_matches('/').rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_title);
    let episode = extract_episode(filename);

    let folder = remote_path
        .map(|p| p.trim_matches('/'))
        .and_then(|p| p.rsplit_once('/').map(|(dir, _)| dir))
        .unwrap_or("");
    let parent_folder = folder.rsplit_once('/').map(|(p, _)| p).unwrap_or("");

    if let Some(entries) = catalog {
        if !folder.is_empty() {
            if let Some(entry) = entries
                .iter()
                .find(|e| e.folder().eq_ignore_ascii_case(folder))
            {
                return info_from_entry(entry, episode);
            }
            if !parent_folder.is_empty() {
                let subfolder = folder.rsplit('/').next().unwrap_or("").trim();
                let series_leaf = parent_folder.rsplit('/').next().unwrap_or("").trim();
                if !subfolder.is_empty() && !series_leaf.is_empty() {
                    let combined = crate::catalog::normalize(&format!("{series_leaf} {subfolder}"));
                    if let Some(entry) = entries.iter().find(|e| {
                        crate::catalog::normalize(&e.name) == combined
                            || crate::catalog::normalize(&e.title) == combined
                    }) {
                        return info_from_entry(entry, episode);
                    }
                }
                if let Some(entry) = entries
                    .iter()
                    .find(|e| e.folder().eq_ignore_ascii_case(parent_folder))
                {
                    return info_from_entry(entry, with_subfolder(subfolder, episode));
                }
            }
        }
        // Pasta de série com subpastas demais para o par acima (`Serie/[2022] Serie/[BD] Serie/ep.mkv`):
        // o catálogo tem a pasta da série, e ela está acima do arquivo.
        if let Some(entry) = deepest_ancestor(entries, folder) {
            return info_from_entry(entry, episode);
        }
        // Fallback: busca exata pelo nome da pasta ou título limpo sem arriscar falsos positivos.
        let candidates = [
            folder.rsplit('/').next().unwrap_or(""),
            parent_folder.rsplit('/').next().unwrap_or(""),
            &clean_media_title(filename),
        ];
        for cand in candidates {
            let q = crate::catalog::normalize(cand);
            if q.len() < 3 {
                continue;
            }
            if let Some(entry) = entries.iter().find(|e| {
                crate::catalog::normalize(&e.name) == q || crate::catalog::normalize(&e.title) == q
            }) {
                return info_from_entry(entry, episode);
            }
        }
    }

    let cleaned = clean_media_title(fallback_title);
    MediaInfo {
        title: if cleaned.is_empty() {
            fallback_title.to_owned()
        } else {
            cleaned
        },
        episode,
        cover: None,
        mal_id: None,
    }
}

/// Entrada do catálogo cuja pasta está acima do arquivo: `Animes/Letra B/Serie/[2022] Serie/[BD]
/// Serie/ep.mkv` casa com `Animes/Letra B/Serie`. Exige a barra depois do nome, senão `Naruto`
/// casaria com `Naruto Shippuden`, e fica com a pasta mais funda quando o catálogo tem as duas.
fn deepest_ancestor<'a>(
    entries: &'a [crate::catalog::Entry],
    folder: &str,
) -> Option<&'a crate::catalog::Entry> {
    let bytes = folder.as_bytes();
    entries
        .iter()
        .filter(|entry| {
            let pasta = entry.folder();
            pasta.len() < bytes.len()
                && bytes[..pasta.len()].eq_ignore_ascii_case(pasta.as_bytes())
                && bytes[pasta.len()] == b'/'
        })
        .max_by_key(|entry| entry.folder().len())
}

fn with_subfolder(subfolder: &str, episode: Option<String>) -> Option<String> {
    if subfolder.is_empty() {
        return episode;
    }
    Some(match episode {
        Some(ep) => format!("{subfolder} · {ep}"),
        None => subfolder.to_owned(),
    })
}

fn info_from_entry(entry: &crate::catalog::Entry, episode: Option<String>) -> MediaInfo {
    let title = if entry.title.trim().is_empty() {
        entry.name.trim().to_owned()
    } else {
        entry.title.trim().to_owned()
    };
    let cover = (!entry.image.trim().is_empty()).then(|| entry.image.trim().to_owned());
    MediaInfo {
        title,
        episode,
        cover,
        mal_id: entry.mal_id,
    }
}

fn strip_brackets_and_ext(raw: &str) -> String {
    let no_ext = match raw.rsplit_once('.') {
        Some((stem, ext))
            if matches!(
                ext.to_ascii_lowercase().as_str(),
                "mkv"
                    | "mp4"
                    | "avi"
                    | "webm"
                    | "mov"
                    | "m4v"
                    | "mp3"
                    | "flac"
                    | "ogg"
                    | "opus"
                    | "aac"
            ) =>
        {
            stem
        }
        _ => raw,
    };
    let mut out = String::with_capacity(no_ext.len());
    let mut depth_sq = 0usize;
    let mut depth_par = 0usize;
    for ch in no_ext.chars() {
        match ch {
            '[' => depth_sq += 1,
            ']' => depth_sq = depth_sq.saturating_sub(1),
            '(' => depth_par += 1,
            ')' => depth_par = depth_par.saturating_sub(1),
            _ if depth_sq == 0 && depth_par == 0 => out.push(match ch {
                '_' => ' ',
                other => other,
            }),
            _ => {}
        }
    }
    out
}

fn is_tech_token(tok: &str) -> bool {
    let low = tok
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    matches!(
        low.as_str(),
        "1080p"
            | "720p"
            | "480p"
            | "2160p"
            | "4k"
            | "x264"
            | "x265"
            | "h264"
            | "h265"
            | "hevc"
            | "av1"
            | "10bit"
            | "8bit"
            | "bd"
            | "bdrip"
            | "web"
            | "webrip"
            | "webdl"
            | "dual"
            | "dublado"
            | "legendado"
            | "aac"
            | "flac"
    ) || (low.contains('x')
        && low
            .split('x')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())))
}

fn clean_media_title(raw: &str) -> String {
    let stripped = strip_brackets_and_ext(raw);
    let tokens: Vec<&str> = stripped
        .split_whitespace()
        .filter(|t| !is_tech_token(t))
        .collect();
    tokens
        .join(" ")
        .trim_matches(|c: char| c == '-' || c == ' ')
        .to_owned()
}

/// Extrai número de episódio (`Episódio 01`) de nomes de arquivos variados sem inventar quando ausente.
pub fn extract_episode(filename: &str) -> Option<String> {
    let stripped = strip_brackets_and_ext(filename);
    let words: Vec<&str> = stripped
        .split_whitespace()
        .filter(|t| !is_tech_token(t))
        .collect();
    if words.is_empty() {
        return None;
    }

    // 1. Padrão `S01E05` / `E05`
    for w in &words {
        let up = w.to_ascii_uppercase();
        if let Some(pos) = up.find('E') {
            let before = &up[..pos];
            let after = &up[pos + 1..];
            let valid_prefix = before.is_empty()
                || (before.starts_with('S') && before[1..].chars().all(|c| c.is_ascii_digit()));
            if valid_prefix {
                let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() && digits.len() <= 4 {
                    return Some(format_episode_num(&digits));
                }
            }
        }
    }

    // 2. Padrão `Ep 05` / `Episódio 05`
    for win in words.windows(2) {
        let low = win[0].trim_matches('.').to_ascii_lowercase();
        if matches!(low.as_str(), "ep" | "episodio" | "episódio" | "episode") {
            let digits: String = win[1].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && digits.len() <= 4 {
                return Some(format_episode_num(&digits));
            }
        }
    }

    // 3. Padrão `- 05` ou número isolado no final (ex.: `Futari wa Pretty Cure 01`)
    for (idx, w) in words.iter().enumerate().rev() {
        let trimmed = w.trim_end_matches(|c: char| matches!(c, 'v' | 'V' | '0'..='9'));
        let candidate = if w.to_ascii_lowercase().contains('v') {
            w.split(['v', 'V']).next().unwrap_or("")
        } else {
            w
        };
        if !candidate.is_empty()
            && candidate.len() <= 4
            && candidate.chars().all(|c| c.is_ascii_digit())
            && !(candidate.len() == 4 && candidate.starts_with("19") || candidate.starts_with("20"))
        {
            // Evita pegar números colados no começo tipo `86` ou `91 Days` sem separador.
            if idx > 0 || words.get(idx + 1).is_some() {
                let _ = trimmed;
                return Some(format_episode_num(candidate));
            }
        }
    }

    None
}

fn format_episode_num(digits: &str) -> String {
    let n: u32 = digits.parse().unwrap_or(0);
    if n < 10 {
        format!("Episódio 0{n}")
    } else {
        format!("Episódio {n}")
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
