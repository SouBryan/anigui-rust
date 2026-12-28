//! Utilitários puros de mídia, ordenação natural, capítulos OP/ED e nomes seguros.

use crate::{player, vault};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SkipKind {
    Opening,
    Ending,
}

/// Capítulo de abertura/encerramento que cobre `pos` e o instante para onde pular (o começo do
/// próximo capítulo, ou o fim do arquivo quando é o último).
pub fn skip_chapter_at(
    chapters: &[player::Chapter],
    duration: f64,
    pos: f64,
) -> Option<(SkipKind, f64)> {
    if duration <= 0.0 {
        return None;
    }
    chapters.iter().enumerate().find_map(|(i, ch)| {
        let kind = skip_kind(&ch.title)?;
        let end = chapters
            .get(i + 1)
            .map_or(duration, |next| next.start)
            .min(duration);
        // De 15 s a 7 min: fora disso é marcação de cena, não abertura/encerramento.
        if !(15.0..=420.0).contains(&(end - ch.start)) || pos < ch.start || pos >= end {
            return None;
        }
        Some((kind, end))
    })
}

/// Título de capítulo que indica abertura ou encerramento; cada fonte escreve de um jeito, então
/// vale a palavra (`OP 1`, `Opening`, `Abertura`, `ED`, `Ending`, `Encerramento`, `Créditos`...).
pub fn skip_kind(title: &str) -> Option<SkipKind> {
    for word in title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.trim_end_matches(|c: char| c.is_ascii_digit()))
    {
        match word {
            "op" | "opening" | "intro" | "introducao" | "introdução" | "abertura"
            | "オープニング" => return Some(SkipKind::Opening),
            "ed" | "ending" | "outro" | "encerramento" | "creditos" | "créditos" | "credits"
            | "エンディング" => return Some(SkipKind::Ending),
            _ => {}
        }
    }
    None
}

pub fn join_path(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_owned()
    } else {
        format!("{base}/{name}")
    }
}

/// Cache dos capítulos abertos no leitor (não é a pasta de downloads do usuário).
pub fn reader_cache_dir() -> std::path::PathBuf {
    vault::data_dir().join("leitor")
}

/// Inclui hash do caminho remoto para capítulos homônimos de pastas diferentes não colidirem.
pub fn reader_cache_file(remote: &str, title: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;

    let digest = Sha256::digest(remote.as_bytes());
    let mut prefix = String::with_capacity(16);
    for b in &digest[..8] {
        let _ = write!(prefix, "{b:02x}");
    }
    let clean = safe_name(title);
    let suffix = if clean.chars().count() > 100 {
        let ext = std::path::Path::new(&clean)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.chars().count() <= 12)
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let keep = 100usize.saturating_sub(ext.chars().count());
        format!("{}{ext}", clean.chars().take(keep).collect::<String>())
    } else {
        clean
    };
    reader_cache_dir().join(format!("{prefix}-{suffix}"))
}

/// Extensão em minúsculas, sem o ponto (`Ep 01.MKV` -> `mkv`).
pub fn ext_of(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

pub fn is_video(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "mkv" | "mp4" | "avi" | "m4v" | "webm" | "mov" | "ts" | "wmv" | "flv"
    )
}

pub fn is_audio(name: &str) -> bool {
    matches!(
        ext_of(name).as_str(),
        "mp3" | "flac" | "ogg" | "m4a" | "wav" | "opus" | "aac" | "wma"
    )
}

/// O que o player embutido consegue abrir hoje (vídeo e áudio; mangá não tem leitor).
pub fn is_media(name: &str) -> bool {
    is_video(name) || is_audio(name)
}

/// O que "Baixar a pasta" leva junto: mídia e capítulo de mangá (`cbz`/`zip`/`cbr`/`rar`).
/// Legendas e imagens soltas ficam de fora.
pub fn is_downloadable(name: &str) -> bool {
    is_media(name) || matches!(ext_of(name).as_str(), "cbz" | "zip" | "cbr" | "rar")
}

/// Por que um arquivo do acervo ainda não abre: só os formatos que aparecem no mangá ganham
/// mensagem própria, para o erro não ser sempre "não abre".
pub fn chapter_note(name: &str) -> Option<&'static str> {
    match ext_of(name).as_str() {
        "pdf" => Some("PDF ainda não abre no leitor"),
        "mobi" | "azw3" => Some("MOBI/AZW3 não é suportado (não é arquivo de imagens)"),
        "7z" | "cb7" => Some("7z ainda não abre no leitor"),
        "epub" => Some("EPUB ainda não abre no leitor"),
        _ => None,
    }
}

/// Ordem humana: `E2` antes de `E10`, e maiúsculas/minúsculas empatam.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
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
pub fn local_rel(rel: &str) -> std::path::PathBuf {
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
pub fn title_dir(folder: &str) -> std::path::PathBuf {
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
pub enum Layout {
    /// Uma pasta por anime, com os episódios direto nela: `Naruto/01.mkv`.
    Anime,
    /// Todas as subpastas do acervo: `Naruto/Temporada 1/[Grupo] Naruto/01.mkv`.
    Acervo,
    /// Episódio solto no destino; pasta baixada inteira mantém o próprio nome e as subpastas.
    Flat,
}

impl Layout {
    pub fn parse(value: &str) -> Self {
        match value {
            "anime" => Self::Anime,
            "acervo" => Self::Acervo,
            _ => Self::Flat,
        }
    }

    /// Subpasta de um arquivo baixado avulso.
    pub fn file_dir(self, remote: &str) -> std::path::PathBuf {
        let folder = remote.rsplit_once('/').map_or("", |(folder, _)| folder);
        match self {
            Self::Flat => std::path::PathBuf::new(),
            Self::Acervo => title_dir(folder),
            Self::Anime => title_dir(folder).iter().take(1).collect(),
        }
    }

    /// Subpasta de uma pasta baixada inteira.
    pub fn folder_dir(self, root: &str) -> std::path::PathBuf {
        match self {
            Self::Flat => local_rel(root.trim_end_matches('/').rsplit('/').next().unwrap_or("")),
            Self::Acervo => title_dir(root),
            Self::Anime => title_dir(root).iter().take(1).collect(),
        }
    }
}

/// Nome seguro para gravar: só o último componente, sem caractere inválido do Windows,
/// sem ponto/espaço no fim e sem nome reservado (CON, NUL, COM1…).
pub fn safe_name(name: &str) -> String {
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

pub fn format_date(s: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let date = s.get(0..10).unwrap_or(s);
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<usize>(),
            parts[2].parse::<u32>(),
        ) {
            if (1..=12).contains(&m) {
                return format!("{} {}, {}", MONTHS[m - 1], d, y);
            }
        }
    }
    s.to_owned()
}

pub fn format_size(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = bytes as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < units.len() {
        v /= 1024.0;
        i += 1;
    }
    if v >= 10.0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numero_do_nome_ordena_ep_2_antes_de_ep_10() {
        // take_number é o que natural_cmp usa para comparar 2 com 10.
        let mut it = "123abc".chars().peekable();
        assert_eq!(take_number(&mut it), 123);
        let mut sem_digito = "abc".chars().peekable();
        assert_eq!(take_number(&mut sem_digito), 0);
        // 40 dígitos saturam em vez de estourar o u64.
        let enorme = "9".repeat(40);
        let mut it = enorme.chars().peekable();
        assert_eq!(take_number(&mut it), u64::MAX);
    }
}
