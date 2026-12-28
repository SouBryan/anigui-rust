//! Camada de capítulo: lista e extrai as páginas de um arquivo de mangá (`cbz`/`zip`, `cbr`/`rar`)
//! ou de uma imagem solta.
//!
//! Aqui só saem bytes: decodificar é decisão de quem desenha (hoje na thread do leitor, amanhã numa
//! fila de decode). Separá-los é o que permite testar a leitura sem GPU.

use crate::library::files::{ext_of, natural_cmp};
use std::path::Path;

/// Como abrir um arquivo de capítulo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Zip,
    Rar,
    /// Arquivo de imagem solto: um capítulo de uma página.
    Image,
    Unsupported,
}

const IMAGE_EXTS: [&str; 9] = [
    "jpg", "jpeg", "png", "webp", "avif", "gif", "bmp", "tif", "tiff",
];

/// Nome de entrada que é página: imagem e não a pasta de metadados do macOS.
fn is_page_name(name: &str) -> bool {
    !name.starts_with("__MACOSX") && IMAGE_EXTS.contains(&ext_of(name).as_str())
}

/// Nome de entrada que é outro capítulo (contêiner de capítulos, não de páginas).
fn is_inner_chapter(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "cbz" | "zip" | "cbr" | "rar")
}

/// Formato do arquivo pelo nome.
pub(crate) fn kind_of(name: &str) -> Kind {
    let ext = ext_of(name);
    if matches!(ext.as_str(), "cbz" | "zip") {
        Kind::Zip
    } else if matches!(ext.as_str(), "cbr" | "rar") {
        Kind::Rar
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Kind::Image
    } else {
        Kind::Unsupported
    }
}

/// Se o arquivo abre no leitor (o resto do não-mídia não tem como abrir).
pub(crate) fn is_chapter(name: &str) -> bool {
    kind_of(name) != Kind::Unsupported
}

/// Tipo pelo cabeçalho do arquivo, que é o que não mente: o acervo tem `.cbr` que é zip. `None`
/// quando os primeiros bytes não são nem zip nem rar.
pub(crate) fn kind_of_head(head: &[u8]) -> Option<Kind> {
    if head.starts_with(b"PK\x03\x04")
        || head.starts_with(b"PK\x05\x06")
        || head.starts_with(b"PK\x07\x08")
    {
        Some(Kind::Zip)
    } else if head.starts_with(b"Rar!\x1a\x07") {
        Some(Kind::Rar)
    } else {
        None
    }
}

/// Como abrir o arquivo de verdade: o cabeçalho manda, e a extensão só decide quando ele não diz
/// nada (ou quando o nome nem é zip/rar). Sem isso um `.cbr` que é zip morria em "rar inválido".
fn kind_at(path: &Path) -> Kind {
    let by_name = kind_of(&file_name(path));
    if !matches!(by_name, Kind::Zip | Kind::Rar) {
        return by_name;
    }
    let mut head = [0u8; 8];
    let read =
        std::fs::File::open(path).and_then(|mut file| std::io::Read::read(&mut file, &mut head));
    match read {
        Ok(n) => kind_of_head(&head[..n]).unwrap_or(by_name),
        Err(_) => by_name,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// Páginas do capítulo, em ordem natural (`2` antes de `10`).
pub(crate) fn pages(path: &Path) -> Result<Vec<String>, String> {
    let name = file_name(path);
    let mut pages = match kind_at(path) {
        Kind::Zip => zip_pages(path)?,
        Kind::Rar => rar_pages(path)?,
        Kind::Image => vec![name],
        Kind::Unsupported => {
            return Err(crate::library::files::chapter_note(&name)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("formato não suportado: {name}")));
        }
    };
    pages.sort_by(|a, b| natural_cmp(a, b));
    if pages.is_empty() {
        return Err("capítulo sem imagens dentro".to_owned());
    }
    Ok(pages)
}

/// O que há dentro do arquivo: as páginas do capítulo ou os capítulos que ele guarda.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Contents {
    Pages(Vec<String>),
    Chapters(Vec<String>),
}

/// Abre decidindo entre capítulo e contêiner. O acervo tem contêineres: `Caps. 101-200.zip` guarda
/// 100 `.zip`, um por capítulo — sem isso o leitor diria "sem imagens dentro" e nada abriria.
pub(crate) fn contents(path: &Path) -> Result<Contents, String> {
    let error = match pages(path) {
        Ok(pages) => return Ok(Contents::Pages(pages)),
        Err(error) => error,
    };
    let chapters = inner_chapters(path).unwrap_or_default();
    if chapters.is_empty() {
        Err(error)
    } else {
        Ok(Contents::Chapters(chapters))
    }
}

/// Como [`contents`], mas lendo de qualquer fonte `Read + Seek` (rede, memória). Só Zip: RAR lido
/// por `Range` exigiria o fluxo inteiro para RAR sólido, então continua preso ao arquivo baixado.
pub(crate) fn contents_from<R: std::io::Read + std::io::Seek>(
    source: &mut R,
) -> Result<Contents, String> {
    let mut pages = zip_entries(source, is_page_name)?;
    if !pages.is_empty() {
        pages.sort_by(|a, b| natural_cmp(a, b));
        return Ok(Contents::Pages(pages));
    }
    let mut chapters = zip_entries(source, is_inner_chapter)?;
    chapters.sort_by(|a, b| natural_cmp(a, b));
    if chapters.is_empty() {
        return Err("capítulo sem imagens dentro".to_owned());
    }
    Ok(Contents::Chapters(chapters))
}

/// Copia a entrada `name` de uma fonte qualquer para `dest`.
pub(crate) fn extract_from<R: std::io::Read + std::io::Seek>(
    source: &mut R,
    name: &str,
    dest: &Path,
) -> Result<(), String> {
    let bytes = zip_bytes(source, name).map_err(|e| e.replace("página", "capítulo"))?;
    crate::platform::atomic::write(dest, bytes).map_err(|e| format!("capítulo {name}: {e}"))
}

/// Capítulos guardados dentro do arquivo, em ordem natural. Vazio quando não é contêiner.
fn inner_chapters(path: &Path) -> Result<Vec<String>, String> {
    let mut names = match kind_at(path) {
        Kind::Zip => {
            let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            zip_entries(&mut file, is_inner_chapter)?
        }
        Kind::Rar => rar_entries(path, is_inner_chapter)?,
        Kind::Image | Kind::Unsupported => Vec::new(),
    };
    names.sort_by(|a, b| natural_cmp(a, b));
    Ok(names)
}

/// Bytes de uma página de um zip lido de uma fonte `Read + Seek`: hoje é o arquivo remoto, lido por
/// `Range`. RAR não entra aqui: sem índice no fim, ele precisaria do fluxo inteiro.
pub(crate) fn page_from<R: std::io::Read + std::io::Seek>(
    source: &mut R,
    name: &str,
) -> Result<Vec<u8>, String> {
    zip_bytes(source, name)
}

/// Copia um capítulo guardado no contêiner para `dest`, que passa a ser lido como qualquer outro.
pub(crate) fn extract(path: &Path, name: &str, dest: &Path) -> Result<(), String> {
    match kind_at(path) {
        Kind::Zip => {
            let mut zip =
                zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("zip inválido: {e}"))?;
            let mut entry = zip
                .by_name(name)
                .map_err(|e| format!("capítulo {name}: {e}"))?;
            let mut bytes = Vec::new();
            std::io::copy(&mut entry, &mut bytes).map_err(|e| format!("capítulo {name}: {e}"))?;
            crate::platform::atomic::write(dest, bytes).map_err(|e| format!("capítulo {name}: {e}"))
        }
        Kind::Rar => {
            let mut archive = rar_open(path)?;
            let index = archive
                .entries()
                .iter()
                .position(|entry| entry.name == name)
                .ok_or_else(|| format!("capítulo {name} não está no arquivo"))?;
            let bytes = archive
                .extract_to_vec(index)
                .map_err(|e| format!("capítulo {name}: {e}"))?;
            crate::platform::atomic::write(dest, bytes).map_err(|e| format!("capítulo {name}: {e}"))
        }
        Kind::Image | Kind::Unsupported => Err(format!("{} não guarda capítulos", file_name(path))),
    }
}

/// Bytes de uma página listada por [`pages`].
pub(crate) fn page(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    match kind_at(path) {
        Kind::Zip => zip_page(path, name),
        Kind::Rar => rar_page(path, name),
        Kind::Image => std::fs::read(path).map_err(|e| format!("página {name}: {e}")),
        Kind::Unsupported => Err("formato não suportado".to_owned()),
    }
}

/// Bytes → image pronta para subir como textura.
pub(crate) fn decode(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    // Aqui o único formato com caixa `ftyp` é o AVIF. O `image` só reconhece sozinho a marca `avif`,
    // e há AVIF marcado como `mif1`.
    let image = if bytes.get(4..8) == Some(b"ftyp".as_slice()) {
        check_avif_size(bytes, MAX_AVIF_PIXELS)?;
        image::load_from_memory_with_format(bytes, image::ImageFormat::Avif)
    } else {
        image::load_from_memory(bytes)
    };
    image
        .map(|image| image.to_rgba8())
        .map_err(|e| e.to_string())
}

/// Os 512 MiB que o `image` já usa como teto de alocação, em pixels RGBA.
const MAX_AVIF_PIXELS: u64 = 512 * 1024 * 1024 / 4;

/// Recusa o AVIF gigante antes de decodificar: o `image` decodifica o quadro inteiro antes de olhar
/// os próprios limites. O tamanho vem do cabeçalho do AV1, e não do contêiner, que pode mentir.
fn check_avif_size(bytes: &[u8], max_pixels: u64) -> Result<(), String> {
    // Arquivo que não se deixa ler aqui falha no decodificador, com a mensagem dele.
    let Ok(avif) = mp4parse::read_avif(&mut &bytes[..], mp4parse::ParseStrictness::Normal) else {
        return Ok(());
    };
    for data in [avif.primary_item_coded_data(), avif.alpha_item_coded_data()]
        .into_iter()
        .flatten()
    {
        let mut header = std::mem::MaybeUninit::<dav1d_sys::Dav1dSequenceHeader>::uninit();
        // SAFETY: a dav1d lê só os `data.len()` bytes e preenche o cabeçalho quando devolve 0.
        let header = unsafe {
            if dav1d_sys::dav1d_parse_sequence_header(
                header.as_mut_ptr(),
                data.as_ptr(),
                data.len(),
            ) != 0
            {
                continue;
            }
            header.assume_init()
        };
        let (width, height) = (header.max_width as u64, header.max_height as u64);
        if width * height > max_pixels {
            return Err(format!("página grande demais: {width}×{height}"));
        }
    }
    Ok(())
}

fn zip_open<R: std::io::Read + std::io::Seek>(source: R) -> Result<zip::ZipArchive<R>, String> {
    zip::ZipArchive::new(source).map_err(|e| format!("zip inválido: {e}"))
}

fn zip_entries<R: std::io::Read + std::io::Seek>(
    source: &mut R,
    keep: fn(&str) -> bool,
) -> Result<Vec<String>, String> {
    let zip = zip_open(source)?;
    // `file_names` vem do diretório central já lido; `by_index(i).name()` leria o header local de
    // cada entrada, o que num zip remoto varreria o arquivo inteiro só para listar.
    let mut names = Vec::new();
    for name in zip.file_names() {
        // Nome que não decodifica não é página nem capítulo: segue adiante.
        let Ok(name) = name else { continue };
        if keep(&name) {
            names.push(name.into_owned());
        }
    }
    Ok(names)
}

fn zip_pages(path: &Path) -> Result<Vec<String>, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip_entries(&mut file, is_page_name)
}

fn zip_bytes<R: std::io::Read + std::io::Seek>(
    source: &mut R,
    name: &str,
) -> Result<Vec<u8>, String> {
    let mut zip = zip_open(source)?;
    let mut entry = zip
        .by_name(name)
        .map_err(|e| format!("página {name}: {e}"))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn zip_page(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    zip_bytes(&mut file, name)
}

fn rar_open(path: &Path) -> Result<rar_reader::Archive<std::io::BufReader<std::fs::File>>, String> {
    rar_reader::Archive::open_path(path, rar_reader::Limits::default())
        .map_err(|e| format!("rar inválido: {e}"))
}

fn rar_pages(path: &Path) -> Result<Vec<String>, String> {
    rar_entries(path, is_page_name)
}

fn rar_entries(path: &Path, keep: fn(&str) -> bool) -> Result<Vec<String>, String> {
    let archive = rar_open(path)?;
    // RAR 4 sólido: o crate (como o libarchive) só decodifica o primeiro arquivo do fluxo, então
    // qualquer página depois da primeira ficaria inacessível — melhor recusar do que abrir pela
    // metade. RAR 5 sólido é lido fora de ordem normalmente (tem teste com fixture sólida).
    if archive.format() == rar_reader::Format::Rar4 && archive.is_solid() {
        return Err("RAR 4 sólido: o leitor não abre este arquivo".to_owned());
    }
    Ok(archive
        .entries()
        .iter()
        .filter(|entry| matches!(entry.kind, rar_reader::EntryKind::File) && keep(&entry.name))
        .map(|entry| entry.name.clone())
        .collect())
}

fn rar_page(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut archive = rar_open(path)?;
    let index = archive
        .entries()
        .iter()
        .position(|entry| entry.name == name)
        .ok_or_else(|| format!("página {name} não está no arquivo"))?;
    archive
        .extract_to_vec(index)
        .map_err(|e| format!("página {name}: {e}"))
}

#[cfg(test)]
mod tests;
