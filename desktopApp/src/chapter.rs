//! Camada de capítulo: lista e extrai as páginas de um arquivo de mangá (`cbz`/`zip`, `cbr`/`rar`)
//! ou de uma imagem solta.
//!
//! Aqui só saem bytes: decodificar é decisão de quem desenha (hoje na thread do leitor, amanhã numa
//! fila de decode). Separá-los é o que permite testar a leitura sem GPU.

use std::path::Path;

use crate::media::{ext_of, natural_cmp};

/// Como abrir um arquivo de capítulo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Zip,
    Rar,
    /// Arquivo de imagem solto: um capítulo de uma página.
    Image,
    Unsupported,
}

const IMAGE_EXTS: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"];

/// Nome de entrada que é página: imagem e não a pasta de metadados do macOS.
fn is_page_name(name: &str) -> bool {
    !name.starts_with("__MACOSX") && IMAGE_EXTS.contains(&ext_of(name).as_str())
}

pub fn kind_of(name: &str) -> Kind {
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
pub fn is_chapter(name: &str) -> bool {
    kind_of(name) != Kind::Unsupported
}

fn file_name(path: &Path) -> String {
    path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned()
}

/// Páginas do capítulo, em ordem natural (`2` antes de `10`).
pub fn pages(path: &Path) -> Result<Vec<String>, String> {
    let name = file_name(path);
    let mut pages = match kind_of(&name) {
        Kind::Zip => zip_pages(path)?,
        Kind::Rar => rar_pages(path)?,
        Kind::Image => vec![name],
        Kind::Unsupported => {
            return Err(crate::media::chapter_note(&name)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("formato não suportado: {name}")))
        }
    };
    pages.sort_by(|a, b| natural_cmp(a, b));
    if pages.is_empty() {
        return Err("capítulo sem imagens dentro".to_owned());
    }
    Ok(pages)
}

/// Bytes de uma página listada por [`pages`].
pub fn page(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    match kind_of(&file_name(path)) {
        Kind::Zip => zip_page(path, name),
        Kind::Rar => rar_page(path, name),
        Kind::Image => std::fs::read(path).map_err(|e| format!("página {name}: {e}")),
        Kind::Unsupported => Err("formato não suportado".to_owned()),
    }
}

/// Bytes → image pronta para subir como textura.
pub fn decode(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    image::load_from_memory(bytes)
        .map(|image| image.to_rgba8())
        .map_err(|e| e.to_string())
}

fn zip_pages(path: &Path) -> Result<Vec<String>, String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("zip inválido: {e}"))?;
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if is_page_name(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

fn zip_page(path: &Path, name: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("zip inválido: {e}"))?;
    let mut entry = zip.by_name(name).map_err(|e| format!("página {name}: {e}"))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn rar_open(path: &Path) -> Result<rar_reader::Archive<std::io::BufReader<std::fs::File>>, String> {
    rar_reader::Archive::open_path(path, rar_reader::Limits::default())
        .map_err(|e| format!("rar inválido: {e}"))
}

fn rar_pages(path: &Path) -> Result<Vec<String>, String> {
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
        .filter(|entry| matches!(entry.kind, rar_reader::EntryKind::File) && is_page_name(&entry.name))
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
    archive.extract_to_vec(index).map_err(|e| format!("página {name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RAR 5 com três PNGs de 2×2 (`1.png`, `2.png`, `10.png`) e um `leia.txt`, gerado com WinRAR.
    /// RAR 4 é o formato dominante do acervo, mas o RAR 7 não escreve mais RAR 4; aquele caminho foi
    /// verificado à mão com volumes reais (ver PLANO-LEITOR-MANGA.md §9).
    const RAR5_FIXTURE: &str = "\
526172211a0701003392b5e50a0105060005010180800061f578502102030bc90004c9002085b65e7080000005312e70
6e670a03025dfea767ff90dd0189504e470d0a1a0a0000000d4948445200000002000000020802000000fdd49a730000
00104944415478da63f8cfc000440c100a001fee03fd635ebb5b0000000049454e44ae426082bb3af6132202030bc800
04c80020f592a4878000000631302e706e670a03026e25a867ff90dd0189504e470d0a1a0a0000000d49484452000000
02000000020802000000fdd49a730000000f4944415478da636060f80f46600a0017f603fdc7908bb40000000049454e
44ae426082949b70a72102030bc80004c8002035b91ec480000005322e706e670a03025dfea767ff90dd0189504e470d
0a1a0a0000000d4948445200000002000000020802000000fdd49a730000000f4944415478da6360f8cf0042100a001b
f203fdd42f04800000000049454e44ae426082165b3bd62402030b8c00048c002036589575800000086c6569612e7478
740a03026e25a867ff90dd016e616f206520696d6167656d1d77565103050400";

    /// RAR 5 **sólido** com os mesmos três PNGs (gerado com `rar a -s`, WinRAR 7.13). O crate lê
    /// sólido RAR 5 fora de ordem; quem não permite é o RAR 4 sólido, que é recusado em `pages`.
    const RAR5_SOLID_FIXTURE: &str = "\
526172211a07010009efc86f0b01050704060101808080006c64736a2a02030bd800048c002036589575801b000e7061
6765732f6c6569612e7478740a03026e25a867ff90dd01c2cd5537547423f66024ff2da8b09480bb25a8a703bc1a936f
c3524b2cabb259a4212ca80102461059048e3840a162458c1228e1020410489d46e9c0838966623327a6727c57b26623
de4f91fb8bb6bb8a32a7f697fccb407f4521082702030bb30004c9002085b65e70c01b000b70616765732f312e706e67
0a03025dfea767ff90dd0143293087caddd14382000088fc0bd1e7564b6e4f8d723a784c62e9edeb18c2aa005b9336fc
add78b1f67f87ac07d5614aa92000a8508a02802030b930004c80020f592a487c01b000c70616765732f31302e706e67
0a03026e25a867ff90dd01460c10cd0a91721304bb10db6fbcc0a638a628633d90e62702030b900004c8002035b91ec4
c01b000b70616765732f322e706e670a03025dfea767ff90dd0145120dd180dd80a9f8f1b8b57cf63e50fc132c941b02
030b00010010c000000570616765730a03026e25a867ff90dd011d77565103050400";

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anigui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tiny_png() -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    }

    fn from_hex(text: &str) -> Vec<u8> {
        text.chars()
            .filter(|c| c.is_ascii_hexdigit())
            .collect::<Vec<_>>()
            .chunks(2)
            .map(|pair| u8::from_str_radix(&pair.iter().collect::<String>(), 16).unwrap())
            .collect()
    }

    #[test]
    fn kinds_cover_the_acervo_formats() {
        assert_eq!(kind_of("Vol. 11 Ch. 106.cbz"), Kind::Zip);
        assert_eq!(kind_of("volume.ZIP"), Kind::Zip);
        assert_eq!(kind_of("[Chrono] Abara - Volume 01.rar"), Kind::Rar);
        assert_eq!(kind_of("Sakura CardCaptor - Volume 01.cbr"), Kind::Rar);
        assert_eq!(kind_of("cover.jpg"), Kind::Image);
        assert_eq!(kind_of("pagina.WEBP"), Kind::Image);
        // O que o acervo tem e o leitor ainda não abre.
        for name in ["ANIMAX037.pdf", "CARDCAPTOR_SAKURA_VOL_01.mobi", "volume.cb7", "vol.epub"] {
            assert_eq!(kind_of(name), Kind::Unsupported, "{name}");
            assert!(!is_chapter(name), "{name}");
            assert!(crate::media::chapter_note(name).is_some(), "{name} deveria ter mensagem própria");
        }
        assert_eq!(kind_of("episodio.mkv"), Kind::Unsupported);
        assert_eq!(crate::media::chapter_note("episodio.mkv"), None);
    }

    #[test]
    fn zip_pages_come_in_natural_order_and_skip_non_images() {
        use std::io::Write as _;
        let dir = temp_dir("cbz");
        let path = dir.join("teste.cbz");
        let png = tiny_png();

        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for name in ["10.png", "2.png", "1.png", "leia.txt", "__MACOSX/._1.png"] {
            zip.start_file(name, opts).unwrap();
            let body: &[u8] = if name.ends_with(".png") { &png } else { b"nao e imagem" };
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();

        let pages = pages(&path).unwrap();
        assert_eq!(pages, vec!["1.png".to_owned(), "2.png".to_owned(), "10.png".to_owned()]);
        assert_eq!(decode(&page(&path, &pages[2]).unwrap()).unwrap().dimensions(), (2, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rar_pages_read_a_real_rar5_archive() {
        let dir = temp_dir("rar");
        let path = dir.join("teste.rar");
        std::fs::write(&path, from_hex(RAR5_FIXTURE)).unwrap();

        let pages = pages(&path).unwrap();
        assert_eq!(pages, vec!["1.png".to_owned(), "2.png".to_owned(), "10.png".to_owned()]);

        let bytes = page(&path, &pages[0]).unwrap();
        let image = decode(&bytes).unwrap();
        assert_eq!(image.dimensions(), (2, 2));
        assert_eq!(page(&path, "nao-existe.png").unwrap_err(), "página nao-existe.png não está no arquivo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solid_rar5_is_read_out_of_order() {
        let dir = temp_dir("rar5-solid");
        let path = dir.join("solido.rar");
        std::fs::write(&path, from_hex(RAR5_SOLID_FIXTURE)).unwrap();

        let pages = pages(&path).unwrap();
        assert_eq!(pages, vec!["pages/1.png".to_owned(), "pages/2.png".to_owned(), "pages/10.png".to_owned()]);
        // A ordem em que o leitor pede as páginas nunca é a do arquivo.
        for name in ["pages/10.png", "pages/1.png", "pages/2.png"] {
            assert_eq!(decode(&page(&path, name).unwrap()).unwrap().dimensions(), (2, 2), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsupported_or_empty_archives_fail_with_a_message() {
        let dir = temp_dir("vazio");
        let path = dir.join("vazio.cbz");
        let zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.finish().unwrap();
        assert_eq!(pages(&path).unwrap_err(), "capítulo sem imagens dentro");
        assert!(page(&dir.join("nada.pdf"), "x").unwrap_err().contains("formato não suportado"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
