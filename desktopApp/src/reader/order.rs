//! Qual capítulo ou versão vem depois do que está aberto.

use crate::library::files::{ext_of, join_path, natural_cmp};
use crate::reader::archive;

/// Pasta de título do acervo: termina com o ano entre parênteses (`Abara (2005)`). É o que separa
/// "outra versão do mesmo mangá" (`Versão Panini`) de "o mangá seguinte da letra" (`Bakuman (2008)`).
pub(crate) fn is_title_folder(name: &str) -> bool {
    let Some(year) = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
    else {
        return false;
    };
    year.1.len() == 4 && year.1.chars().all(|digit| digit.is_ascii_digit())
}

/// Primeiro capítulo de uma pasta listada, em ordem natural.
fn first_chapter<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    names
        .filter(|name| archive::is_chapter(name))
        .min_by(|a, b| natural_cmp(a, b))
        .map(str::to_owned)
}

/// Pastas depois de `after`, em ordem natural.
fn next_folders<'a>(dirs: impl Iterator<Item = &'a str>, after: &str) -> Vec<String> {
    let mut names: Vec<&str> = dirs.collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    match names.iter().position(|name| *name == after) {
        Some(pos) => names[pos + 1..]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
        // A pasta de origem não está na listagem (sumiu do acervo): não dá para saber o que vem depois.
        None => Vec::new(),
    }
}

/// Lista uma pasta: nomes das subpastas e dos arquivos.
pub(crate) type ListFolder<'a> = &'a dyn Fn(&str) -> Result<(Vec<String>, Vec<String>), String>;

/// Próximo capítulo quando a pasta atual acabou e ela é uma versão dentro do título:
/// `Abara (2005)/Versão Chrono` esgotada continua em `Abara (2005)/Versão Panini`.
///
/// `list` lista uma pasta e devolve (pastas, arquivos) — é o que permite testar sem rede. Devolve o
/// caminho remoto do capítulo e o nome dele.
pub(crate) fn sibling_chapter(
    parent: &str,
    folder: &str,
    list: ListFolder,
) -> Result<Option<(String, String)>, String> {
    let (dirs, _) = list(parent)?;
    for next in next_folders(dirs.iter().map(String::as_str), folder) {
        let dir = join_path(parent, &next);
        // Pasta que não lista (sumiu do acervo, 404) não impede a seguinte: seguir é melhor que parar.
        let Ok((_, files)) = list(&dir) else { continue };
        if let Some(chapter) = first_chapter(files.iter().map(String::as_str)) {
            return Ok(Some((join_path(&dir, &chapter), chapter)));
        }
    }
    Ok(None)
}

/// Arquivo que é um volume, e não um contêiner de capítulos: `.cbz`, `.cbr` ou `.rar`.
///
/// O `.zip` fica de fora de propósito: neste acervo ele é o formato do contêiner (`Caps. 1-100.zip`
/// guarda 100 capítulos), e contá-lo como um volume fazia a pasta parecer incompleta — `5-toubun no
/// Hanayome (2017)` mostrava `2/14 volumes` com os capítulos 1–123 dentro de dois `.zip`. Pasta
/// guardada assim fica sem selo: silêncio é melhor que um número errado. Contêiner `.rar` escapa.
pub(crate) fn is_volume(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "cbz" | "cbr" | "rar")
}

/// Próximo capítulo depois de `current`, em ordem natural. Só nome que abre no leitor entra na conta.
pub(crate) fn next_chapter<'a>(
    names: impl Iterator<Item = &'a str>,
    current: &str,
) -> Option<String> {
    let mut chapters: Vec<&str> = names.filter(|name| archive::is_chapter(name)).collect();
    chapters.sort_by(|a, b| natural_cmp(a, b));
    let pos = chapters.iter().position(|name| *name == current)?;
    chapters.get(pos + 1).map(|name| (*name).to_owned())
}

#[cfg(test)]
mod tests;
