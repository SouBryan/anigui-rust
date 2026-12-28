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
    for name in [
        "ANIMAX037.pdf",
        "CARDCAPTOR_SAKURA_VOL_01.mobi",
        "volume.cb7",
        "vol.epub",
    ] {
        assert_eq!(kind_of(name), Kind::Unsupported, "{name}");
        assert!(!is_chapter(name), "{name}");
        assert!(
            crate::library::files::chapter_note(name).is_some(),
            "{name} deveria ter mensagem própria"
        );
    }
    assert_eq!(kind_of("episodio.mkv"), Kind::Unsupported);
    assert_eq!(crate::library::files::chapter_note("episodio.mkv"), None);
    // Contêiner guarda capítulos; imagem solta e texto não.
    assert!(is_inner_chapter("Cap. 101.zip"));
    assert!(is_inner_chapter("volume.CBR"));
    assert!(!is_inner_chapter("1.png"));
    assert!(!is_inner_chapter("leia.txt"));
}

#[test]
fn o_cabecalho_reconhece_zip_e_rar() {
    assert_eq!(
        kind_of_head(b"PK\x03\x04resto"),
        Some(Kind::Zip),
        "zip com membro"
    );
    assert_eq!(kind_of_head(b"PK\x05\x06"), Some(Kind::Zip), "zip vazio");
    assert_eq!(kind_of_head(b"PK\x07\x08"), Some(Kind::Zip), "zip dividido");
    assert_eq!(
        kind_of_head(b"Rar!\x1a\x07\x01\x00"),
        Some(Kind::Rar),
        "RAR 5"
    );
    assert_eq!(kind_of_head(b"Rar!\x1a\x07\x00"), Some(Kind::Rar), "RAR 4");
    assert_eq!(kind_of_head(b"%PDF-1.7"), None);
    assert_eq!(kind_of_head(b""), None);
}

#[test]
fn o_cabecalho_vence_a_extensao_no_arquivo() {
    use std::io::Write as _;
    let dir = temp_dir("cbr-zip");
    // O caso do relato: `Tokyo Summer of the Dead 01.cbr` é zip por dentro.
    let cbr = dir.join("Tokyo Summer of the Dead 01.cbr");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&cbr).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("1.png", opts).unwrap();
    zip.write_all(&tiny_png()).unwrap();
    zip.finish().unwrap();
    assert_eq!(
        kind_of("Tokyo Summer of the Dead 01.cbr"),
        Kind::Rar,
        "pelo nome"
    );
    assert_eq!(kind_at(&cbr), Kind::Zip, "pelo cabeçalho");
    assert_eq!(pages(&cbr).unwrap(), vec!["1.png".to_owned()]);
    assert_eq!(
        decode(&page(&cbr, "1.png").unwrap()).unwrap().dimensions(),
        (2, 2)
    );

    // E o contrário, que o acervo também tem: `.cbz` com RAR dentro.
    let cbz = dir.join("volume.cbz");
    std::fs::write(&cbz, from_hex(RAR5_FIXTURE)).unwrap();
    assert_eq!(kind_of("volume.cbz"), Kind::Zip, "pelo nome");
    assert_eq!(kind_at(&cbz), Kind::Rar, "pelo cabeçalho");
    assert_eq!(pages(&cbz).unwrap().len(), 3);

    // Arquivo que não diz nada fica com o que o nome diz.
    let falso = dir.join("leia.rar");
    std::fs::write(&falso, b"nao e arquivo").unwrap();
    assert_eq!(kind_at(&falso), Kind::Rar);
    // Arquivo que não abre (não existe): o nome decide, como antes.
    assert_eq!(kind_at(&dir.join("nao-existe.cbz")), Kind::Zip);
    let _ = std::fs::remove_dir_all(&dir);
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
        let body: &[u8] = if name.ends_with(".png") {
            &png
        } else {
            b"nao e imagem"
        };
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();

    let pages = pages(&path).unwrap();
    assert_eq!(
        pages,
        vec!["1.png".to_owned(), "2.png".to_owned(), "10.png".to_owned()]
    );
    assert_eq!(
        decode(&page(&path, &pages[2]).unwrap())
            .unwrap()
            .dimensions(),
        (2, 2)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Um `.cbz` em memória com as páginas pedidas (todas o mesmo PNG 2×2).
fn cbz_bytes(pages: &[&str]) -> Vec<u8> {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for name in pages {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(&tiny_png()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn container_lists_and_extracts_the_chapters_it_holds() {
    use std::io::Write as _;
    let dir = temp_dir("container");
    let container = dir.join("Caps. 101-200.zip");

    // O caso real do acervo: um zip com um zip por capítulo dentro.
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&container).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, page) in [("Cap. 101.zip", "1.png"), ("Cap. 2.zip", "2.png")] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(&cbz_bytes(&[page])).unwrap();
    }
    zip.finish().unwrap();

    // Nenhuma página no topo, então o arquivo é contêiner — e a lista sai em ordem natural.
    assert_eq!(
        pages(&container).unwrap_err(),
        "capítulo sem imagens dentro"
    );
    assert_eq!(
        contents(&container).unwrap(),
        Contents::Chapters(vec!["Cap. 2.zip".to_owned(), "Cap. 101.zip".to_owned()])
    );

    // O capítulo escolhido vira arquivo e abre como qualquer outro.
    let out = dir.join("cap-101.zip");
    extract(&container, "Cap. 101.zip", &out).unwrap();
    assert_eq!(pages(&out).unwrap(), vec!["1.png".to_owned()]);
    assert_eq!(
        decode(&page(&out, "1.png").unwrap()).unwrap().dimensions(),
        (2, 2)
    );
    // Capítulo que não existe no contêiner erra com mensagem, não com pânico.
    assert!(
        extract(&container, "Cap. 404.zip", &out)
            .unwrap_err()
            .starts_with("capítulo Cap. 404.zip")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_plain_chapter_is_opened_as_pages_not_as_a_container() {
    let dir = temp_dir("plano");
    let path = dir.join("volume.cbz");
    std::fs::write(&path, cbz_bytes(&["1.png", "2.png"])).unwrap();
    assert_eq!(
        contents(&path).unwrap(),
        Contents::Pages(vec!["1.png".to_owned(), "2.png".to_owned()])
    );
    assert!(inner_chapters(&path).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rar_pages_read_a_real_rar5_archive() {
    let dir = temp_dir("rar");
    let path = dir.join("teste.rar");
    std::fs::write(&path, from_hex(RAR5_FIXTURE)).unwrap();

    let pages = pages(&path).unwrap();
    assert_eq!(
        pages,
        vec!["1.png".to_owned(), "2.png".to_owned(), "10.png".to_owned()]
    );

    let bytes = page(&path, &pages[0]).unwrap();
    let image = decode(&bytes).unwrap();
    assert_eq!(image.dimensions(), (2, 2));
    assert_eq!(
        page(&path, "nao-existe.png").unwrap_err(),
        "página nao-existe.png não está no arquivo"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn solid_rar5_is_read_out_of_order() {
    let dir = temp_dir("rar5-solid");
    let path = dir.join("solido.rar");
    std::fs::write(&path, from_hex(RAR5_SOLID_FIXTURE)).unwrap();

    let pages = pages(&path).unwrap();
    assert_eq!(
        pages,
        vec![
            "pages/1.png".to_owned(),
            "pages/2.png".to_owned(),
            "pages/10.png".to_owned()
        ]
    );
    // A ordem em que o leitor pede as páginas nunca é a do arquivo.
    for name in ["pages/10.png", "pages/1.png", "pages/2.png"] {
        assert_eq!(
            decode(&page(&path, name).unwrap()).unwrap().dimensions(),
            (2, 2),
            "{name}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// AVIF 2×2 vermelho, gerado pelo codificador AVIF do crate `image` (ravif).
const AVIF_FIXTURE: &str = "\
000000186674797061766966000000006d6966316d696166000000d26d657461000000000000002168646c7200000000
0000000070696374000000000000000000000000000000000e7069746d0000000000010000001e696c6f630000000044
000001000100000001000000f20000002d0000002369696e6600000000000100000015696e6665020000000001000061
763031000000005669707270000000386970636f00000014697370650000000000000002000000020000000c61763143
813f0000000000107069786900000000030808080000001669706d610000000000000001000103018203000000356d64
617412000a073fc0321010d06d322065822f432713fcc00020001000000000000000000626895a8cb93650fe8a36f0";

#[test]
fn pagina_avif_abre_dentro_do_cbz_e_avulsa() {
    let dir = temp_dir("avif");
    let avif = from_hex(AVIF_FIXTURE);

    let cbz = dir.join("Capitulo 0.cbz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&cbz).unwrap());
    zip.start_file("001.avif", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, &avif).unwrap();
    zip.finish().unwrap();

    let solta = dir.join("capa.AVIF");
    std::fs::write(&solta, &avif).unwrap();

    for (path, name) in [(&cbz, "001.avif"), (&solta, "capa.AVIF")] {
        assert_eq!(pages(path).unwrap(), vec![name.to_owned()]);
        let image = decode(&page(path, name).unwrap()).unwrap();
        assert_eq!(image.dimensions(), (2, 2));
        let [r, g, b, _] = image.get_pixel(0, 0).0;
        assert!(
            r > 200 && g < 60 && b < 60,
            "esperava vermelho, veio {r},{g},{b}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn avif_marcado_como_mif1_tambem_abre() {
    let mut avif = from_hex(AVIF_FIXTURE);
    avif[8..12].copy_from_slice(b"mif1");
    // Com outra marca principal, é na lista de compatíveis que o arquivo se declara AVIF.
    avif[20..24].copy_from_slice(b"avif");
    assert_eq!(decode(&avif).unwrap().dimensions(), (2, 2));
}

#[test]
fn avif_grande_demais_e_recusado_antes_de_decodificar() {
    let avif = from_hex(AVIF_FIXTURE);
    assert!(check_avif_size(&avif, 4).is_ok(), "no limite passa");
    assert_eq!(
        check_avif_size(&avif, 3).unwrap_err(),
        "página grande demais: 2×2"
    );
}

#[test]
fn unsupported_or_empty_archives_fail_with_a_message() {
    let dir = temp_dir("vazio");
    let path = dir.join("vazio.cbz");
    let zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.finish().unwrap();
    assert_eq!(pages(&path).unwrap_err(), "capítulo sem imagens dentro");
    assert!(
        page(&dir.join("nada.pdf"), "x")
            .unwrap_err()
            .contains("formato não suportado")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn pagina_e_imagem_e_nunca_a_pasta_de_metadados_do_macos() {
    assert!(is_page_name("001.jpg"));
    assert!(
        is_page_name("capa.PNG"),
        "extensão em maiúscula também é página"
    );
    assert!(
        !is_page_name("__MACOSX/001.jpg"),
        "a pasta de metadados não vira página"
    );
    assert!(
        !is_page_name("volume.cbz"),
        "contêiner de capítulos não é página"
    );
    assert!(!is_page_name("leia-me.txt"));
}
