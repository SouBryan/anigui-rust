//! Utilitários puros de mídia, ordenação natural, capítulos OP/ED e nomes seguros.

/// Junta pasta e nome no formato de caminho do acervo.
pub(crate) fn join_path(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_owned()
    } else {
        format!("{base}/{name}")
    }
}

/// Extensão em minúsculas, sem o ponto (`Ep 01.MKV` -> `mkv`).
pub(crate) fn ext_of(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

/// O nome tem extensão de vídeo?
fn is_video(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "mkv" | "mp4" | "avi" | "m4v" | "webm" | "mov" | "ts" | "wmv" | "flv"
    )
}

/// O nome tem extensão de áudio?
pub(crate) fn is_audio(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "mp3" | "flac" | "ogg" | "m4a" | "wav" | "opus" | "aac" | "wma"
    )
}

/// O que o player embutido consegue abrir hoje (vídeo e áudio; mangá não tem leitor).
pub(crate) fn is_media(name: &str) -> bool {
    is_video(name) || is_audio(name)
}

/// O que "Baixar a pasta" leva junto: mídia e capítulo de mangá (`cbz`/`zip`/`cbr`/`rar`).
/// Legendas e imagens soltas ficam de fora.
pub(crate) fn is_downloadable(name: &str) -> bool {
    is_media(name) || matches!(ext_of(name).as_str(), "cbz" | "zip" | "cbr" | "rar")
}

/// Por que um arquivo do acervo ainda não abre: só os formatos que aparecem no mangá ganham
/// mensagem própria, para o erro não ser sempre "não abre".
pub(crate) fn chapter_note(name: &str) -> Option<&'static str> {
    match ext_of(name).as_str() {
        "pdf" => Some("PDF ainda não abre no leitor"),
        "mobi" | "azw3" => Some("MOBI/AZW3 não é suportado (não é arquivo de imagens)"),
        "7z" | "cb7" => Some("7z ainda não abre no leitor"),
        "epub" => Some("EPUB ainda não abre no leitor"),
        _ => None,
    }
}

/// Ordem humana: `E2` antes de `E10`, `E10` antes de `E10.5`, e maiúsculas/minúsculas empatam.
pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut a = a.chars().peekable();
    let mut b = b.chars().peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let na = take_number(&mut a);
                let nb = take_number(&mut b);
                if na != nb {
                    return na.cmp(&nb);
                }
                // `10.5.cbz` é decimal e vem depois de `10.cbz`, onde o ponto é o da extensão.
                if a.peek() == Some(&'.') && b.peek() == Some(&'.') {
                    a.next();
                    b.next();
                    let decimal_a = a.peek().is_some_and(char::is_ascii_digit);
                    let decimal_b = b.peek().is_some_and(char::is_ascii_digit);
                    if decimal_a != decimal_b {
                        return decimal_a.cmp(&decimal_b);
                    }
                }
            }
            (Some(ca), Some(cb)) => {
                let (la, lb) = (ca.to_ascii_lowercase(), cb.to_ascii_lowercase());
                if la != lb {
                    return la.cmp(&lb);
                }
                a.next();
                b.next();
            }
        }
    }
}

fn take_number(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> u64 {
    let mut n: u64 = 0;
    while let Some(c) = it.peek().copied().filter(|c| c.is_ascii_digit()) {
        n = n.saturating_mul(10).saturating_add((c as u8 - b'0') as u64);
        it.next();
    }
    n
}

/// Caminho relativo da nuvem → caminho local, um `safe_name` por componente.
/// Componentes `..` e vazios não sobrevivem, então nada escapa da pasta de downloads.
pub(crate) fn local_rel(rel: &str) -> std::path::PathBuf {
    let mut out = std::path::PathBuf::new();
    for part in rel
        .split('/')
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
    {
        let safe = safe_name(part);
        if !safe.is_empty() {
            out.push(safe);
        }
    }
    out
}

/// Pasta da nuvem → subpasta local do anime: o que vem depois do índice `Letra X`, com temporada.
/// `Animes/Letra N/Naruto/Temporada 1` -> `Naruto/Temporada 1`. Fora do índice, só a última pasta.
/// Vazio quando `folder` é a raiz do acervo.
fn title_dir(folder: &str) -> std::path::PathBuf {
    let parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    let after_letter = parts
        .iter()
        .position(|p| p.starts_with("Letra "))
        .map_or(0, |i| i + 1);
    let start = if after_letter > 0 && after_letter < parts.len() {
        after_letter
    } else {
        parts.len().saturating_sub(1)
    };
    local_rel(&parts[start..].join("/"))
}

/// Como os downloads são organizados dentro da pasta de destino.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Layout {
    /// Uma pasta por anime, com os episódios direto nela: `Naruto/01.mkv`.
    Anime,
    /// Todas as subpastas do acervo: `Naruto/Temporada 1/[Grupo] Naruto/01.mkv`.
    Acervo,
    /// Episódio solto no destino; pasta baixada inteira mantém o próprio nome e as subpastas.
    Flat,
}

impl Layout {
    pub(crate) fn parse(value: &str) -> Self {
        match value {
            "anime" => Self::Anime,
            "acervo" => Self::Acervo,
            _ => Self::Flat,
        }
    }

    /// Subpasta de um arquivo baixado avulso.
    pub(crate) fn file_dir(self, remote: &str) -> std::path::PathBuf {
        let folder = remote.rsplit_once('/').map_or("", |(folder, _)| folder);
        match self {
            Self::Flat => std::path::PathBuf::new(),
            Self::Acervo => title_dir(folder),
            Self::Anime => title_dir(folder).iter().take(1).collect(),
        }
    }

    /// Subpasta de uma pasta baixada inteira.
    pub(crate) fn folder_dir(self, root: &str) -> std::path::PathBuf {
        match self {
            Self::Flat => local_rel(root.trim_end_matches('/').rsplit('/').next().unwrap_or("")),
            Self::Acervo => title_dir(root),
            Self::Anime => title_dir(root).iter().take(1).collect(),
        }
    }
}

/// Nome seguro para gravar: só o último componente, sem caractere inválido do Windows,
/// sem ponto/espaço no fim e sem nome reservado (CON, NUL, COM1…).
pub(crate) fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut out: String = base
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    out = out.trim_end_matches([' ', '.']).to_owned();
    if out.is_empty() || out == "." || out == ".." {
        return "arquivo".to_owned();
    }
    // MAX_PATH conta a pasta de destino e o " (n)" do unique_dest.
    if out.chars().count() > 150 {
        let path = std::path::Path::new(&out);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let ext = if ext.chars().count() > 12 {
            String::new()
        } else {
            ext
        };
        let keep = 150usize.saturating_sub(ext.chars().count());
        out = format!("{}{ext}", out.chars().take(keep).collect::<String>());
    }
    let head = out
        .split('.')
        .next()
        .unwrap_or(&out)
        .trim_end()
        .to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&head.as_str()) {
        out.insert(0, '_');
    }
    out
}

#[cfg(test)]
mod tests;
