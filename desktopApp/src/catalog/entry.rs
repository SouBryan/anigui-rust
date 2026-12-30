//! Uma obra do catálogo e as regras de busca por nome.

use crate::catalog::entry;
use crate::cloud;
use serde::Deserialize;
use serde::Serialize;

/// Uma obra do catálogo, anime ou mangá.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub(crate) struct Entry {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) title: String,
    pub(crate) year: Option<i64>,
    pub(crate) score: Option<f64>,
    pub(crate) episodes: Option<i64>,
    pub(crate) image: String,
    /// Id no MyAnimeList (vem dentro do blob `jikan` do worker). Serve ao botão "abrir no
    /// MyAnimeList"; série sem par no MAL fica com `None`.
    #[serde(default)]
    pub(crate) mal_id: Option<i64>,
    /// Fonte do registro no catálogo de mangá: `anilist`, `mal` ou vazio (catálogo de anime, que não
    /// manda este campo). Com `anilist`, o `id` é o do AniList, e é para lá que vai o botão quando a
    /// série não tem par no MAL.
    #[serde(default)]
    pub(crate) source: String,
}

/// Botão `0–9` da barra do catálogo: as obras sem letra de A a Z.
pub(crate) const NO_LETTER: char = '#';

impl Entry {
    /// Caminho completo na nuvem: `path` + `/` + `name`.
    pub(crate) fn folder(&self) -> String {
        if self.path.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.path, self.name)
        }
    }

    /// Letra da obra no índice A–Z: a da pasta `Letra X`, porque o nome pode começar com o ano ou com
    /// a ordem na franquia (`[1981] Dr. Slump`). Fora dessas pastas vale a inicial do nome.
    fn letter(&self) -> Option<char> {
        let folder = self.path.split('/').find_map(|p| p.strip_prefix("Letra "));
        initial_letter(folder.unwrap_or(&self.name))
    }

    /// A obra aparece com esse botão da barra escolhido? `None` é o `Todos`.
    pub(crate) fn in_index(&self, button: Option<char>) -> bool {
        button.is_none_or(|button| {
            let letter = self.letter().filter(char::is_ascii_uppercase);
            letter.unwrap_or(NO_LETTER) == button
        })
    }

    /// O arquivo está dentro da pasta desta obra. Exige a barra depois do nome, senão `Naruto` seria
    /// dono do que está em `Naruto Shippuden`.
    pub(crate) fn holds(&self, remote: &str) -> bool {
        remote
            .strip_prefix(&self.folder())
            .is_some_and(|rest| rest.starts_with('/'))
    }
}

/// `true` se o texto contém a consulta normalizada ou todas as palavras dela.
pub(crate) fn matches(text: &str, query: &str) -> bool {
    let n = normalize(text);
    let q = normalize(query);
    if q.is_empty() {
        return true;
    }
    if n.contains(&q) {
        return true;
    }
    let words: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|w| !w.is_empty())
        .collect();
    words.len() > 1 && words.iter().all(|w| n.contains(w))
}

/// Minúsculas sem acentos latinos nem pontuação: `Re:Zero` → `rezero`, `Pokémon` → `pokemon`.
/// Dobra só caracteres latinos para não alterar kanas japoneses (ex.: `が` ≠ `か`).
pub(crate) fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars().filter(|c| c.is_alphanumeric()) {
        match c {
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            'ĳ' => out.push_str("ij"),
            _ => out.push(fold_latin(c)),
        }
    }
    out
}

/// Primeira letra/dígito para o índice A–Z do catálogo, dobrando acentos latinos (`É` → `E`).
fn initial_letter(s: &str) -> Option<char> {
    let ch = s.chars().find(|c| c.is_alphanumeric())?;
    let lower = ch.to_lowercase().next()?;
    let ascii = match lower {
        'æ' => 'a',
        'œ' => 'o',
        'ß' => 's',
        'ĳ' => 'i',
        other => fold_latin(other),
    };
    Some(ascii.to_ascii_uppercase())
}

fn fold_latin(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// Busca local: exata > prefixo > contém > todas as palavras. Nada de aproximate
/// do servidor, que devolvia `Radiant` para `re:zero`.
pub(crate) fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let qn = normalize(query);
    if qn.is_empty() {
        return Vec::new();
    }
    let words: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|w| !w.is_empty())
        .collect();
    let mut hits: Vec<(i32, &Entry)> = Vec::new();
    for entry in entries {
        let mut best = 0;
        for field in [&entry.name, &entry.title] {
            let n = normalize(field);
            if n.is_empty() {
                continue;
            }
            let score = if n == qn {
                1000
            } else if n.starts_with(&qn) {
                800 - (n.len() as i32 - qn.len() as i32).min(100)
            } else if qn.starts_with(&n) && n.len() >= 3 {
                700 - (qn.len() as i32 - n.len() as i32).min(100)
            } else if let Some(pos) = n.find(&qn) {
                600 - (pos as i32).min(100)
            } else if words.len() > 1 && words.iter().all(|w| n.contains(w)) {
                400
            } else {
                0
            };
            best = best.max(score);
        }
        if best > 0 {
            hits.push((best, entry));
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
    });
    hits.into_iter().map(|(_, e)| e).collect()
}

/// Separa o que casa com a consulta do que o servidor devolveu por aproximação.
/// A ordem do servidor é mantida dentro de cada grupo.
pub(crate) fn split_hits<'a>(
    results: &'a [cloud::SearchResult],
    query: &str,
) -> (Vec<&'a cloud::SearchResult>, Vec<&'a cloud::SearchResult>) {
    let mut matched = Vec::new();
    let mut others = Vec::new();
    for r in results {
        if entry::matches(&r.name, query) || entry::matches(&r.path, query) {
            matched.push(r);
        } else {
            others.push(r);
        }
    }
    (matched, others)
}

/// Pasta do episódio: `Animes/B/Naruto/01.mkv` -> `Animes/B/Naruto`.
pub(crate) fn anime_of(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(dir, _)| dir.to_owned())
}

#[cfg(test)]
mod tests;
