//! Endereços das obras no MyAnimeList e no AniList.

/// Link do MyAnimeList do botão do cabeçalho. `manga` separa as duas seções do site.
pub(crate) fn mal_url(manga: bool, id: i64) -> String {
    let kind = if manga { "manga" } else { "anime" };
    format!("https://myanimelist.net/{kind}/{id}")
}

/// Ficha no AniList, para a série que não tem par no MyAnimeList.
pub(crate) fn anilist_url(manga: bool, id: i64) -> String {
    let kind = if manga { "manga" } else { "anime" };
    format!("https://anilist.co/{kind}/{id}")
}

#[cfg(test)]
mod tests;
