//! Do caminho do arquivo ao título, episódio e capa que o cartão mostra.

/// Obra e episódio reconhecidos a partir de um arquivo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct MediaInfo {
    pub(crate) title: String,
    pub(crate) episode: Option<String>,
    pub(crate) cover: Option<String>,
    /// Id no MyAnimeList da série resolvida (para o botão "abrir no MyAnimeList").
    pub(crate) mal_id: Option<i64>,
}

/// Resolve título limpo do anime, número do episódio e capa da AniAPI a partir do caminho remoto.
pub(crate) fn resolve_media(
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
fn extract_episode(filename: &str) -> Option<String> {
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
        let candidate = if w.to_ascii_lowercase().contains('v') {
            w.split(['v', 'V']).next().unwrap_or("")
        } else {
            w
        };
        if !candidate.is_empty()
            && candidate.len() <= 4
            && candidate.chars().all(|c| c.is_ascii_digit())
            // Ano: só com quatro dígitos, senão o episódio 20 e os 200 a 209 ficariam de fora.
            && !(candidate.len() == 4
                && (candidate.starts_with("19") || candidate.starts_with("20")))
        {
            // Evita pegar números colados no começo tipo `86` ou `91 Days` sem separador.
            if idx > 0 || words.get(idx + 1).is_some() {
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

#[cfg(test)]
mod tests;
