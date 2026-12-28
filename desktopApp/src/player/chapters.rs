//! Reconhece os capítulos de abertura e encerramento que dá para pular.

use crate::player::tracks;

/// Trecho que dá para pular.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum SkipKind {
    Opening,
    Ending,
}

/// Capítulo de abertura/encerramento que cobre `pos` e o instante para onde pular (o começo do
/// próximo capítulo, ou o fim do arquivo quando é o último).
pub(crate) fn skip_chapter_at(
    chapters: &[tracks::Chapter],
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
fn skip_kind(title: &str) -> Option<SkipKind> {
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

#[cfg(test)]
mod tests;
