//! Regras das séries de mangá: a qual série um arquivo pertence, volumes que faltam e filtros.

use crate::catalog;
use crate::catalog::{Entry, entry};

/// Série a que um arquivo remoto pertence. Serve ao Rich Presence: lendo
/// `Mangás/Séries Mangás/Letra A/Abara (2005)/Abara Vol 01.rar`, a série é a pasta `Abara (2005)`.
/// Escolhe a pasta mais funda que casa, para não pegar a série cujo nome é prefixo de outra.
pub(crate) fn series_for<'a>(entries: &'a [Entry], remote: &str) -> Option<&'a Entry> {
    let mut best: Option<&Entry> = None;
    for entry in entries {
        let folder = entry.folder();
        if folder.is_empty() || !remote.starts_with(&folder) {
            continue;
        }
        if best
            .map(|b| folder.len() > b.folder().len())
            .unwrap_or(true)
        {
            best = Some(entry);
        }
    }
    best
}

/// Quantos volumes a pasta aberta tem de fato, quando ela fica devendo ao catálogo:
/// `Some((tem, esperado))` só quando há capítulo na pasta e faltam volumes.
///
/// Pasta que só tem subpastas (`Versão Chrono`, `Versão Panini`) devolve `None`: ali não dá para saber
/// quantos volumes existem sem descer um nível, e marcar como incompleto seria mentira.
pub(crate) fn volume_gap(
    entries: &[Entry],
    folder: &str,
    chapters: usize,
) -> Option<(usize, usize)> {
    let entry = entries.iter().find(|e| e.folder() == folder)?;
    let want = entry.episodes.filter(|volumes| *volumes > 0)? as usize;
    (chapters > 0 && chapters < want).then_some((chapters, want))
}

/// Id no AniList para o botão do leitor: só a série que veio de lá e não tem par no MAL. O
/// `Entry::id` de mangá é negativo (ver `parse_page`), então o sinal é desfeito aqui.
pub(crate) fn anilist_id(entry: &Entry) -> Option<i64> {
    (entry.mal_id.is_none() && entry.source == "anilist").then_some(-entry.id)
}

/// O que está torto no `mal_id` do catálogo publicado: as séries sem id (o app não mostra o botão do
/// MyAnimeList) e os ids que aparecem em duas séries (uma delas está com o metadado da outra). É o
/// relatório do `--mangas`: quem mantém a API corrige em `data/overrides.json`, e não aqui.
pub(crate) fn mal_id_issues(entries: &[Entry]) -> (Vec<String>, Vec<(i64, Vec<String>)>) {
    let sem = entries
        .iter()
        .filter(|e| e.mal_id.is_none())
        .map(|e| e.name.clone())
        .collect();
    let mut por_id: Vec<(i64, Vec<String>)> = Vec::new();
    for entry in entries {
        let Some(id) = entry.mal_id else { continue };
        match por_id.iter_mut().find(|(outro, _)| *outro == id) {
            Some((_, nomes)) => nomes.push(entry.name.clone()),
            None => por_id.push((id, vec![entry.name.clone()])),
        }
    }
    por_id.retain(|(_, nomes)| nomes.len() > 1);
    por_id.sort_by_key(|(id, _)| *id);
    (sem, por_id)
}

/// Lista da tela de mangá: recorte pela inicial escolhida e, se há busca, o resultado dela (que
/// `entry::search` já ordena exato > prefixo > contém).
pub(crate) fn filter_mangas(
    entries: &[catalog::Entry],
    query: &str,
    letter: Option<char>,
) -> Vec<catalog::Entry> {
    let by_letter = |e: &&catalog::Entry| match letter {
        None => true,
        Some(letter) => entry::initial_letter(&e.name) == Some(letter),
    };
    if query.is_empty() {
        entries.iter().filter(by_letter).cloned().collect()
    } else {
        entry::search(entries, query)
            .into_iter()
            .filter(by_letter)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests;
