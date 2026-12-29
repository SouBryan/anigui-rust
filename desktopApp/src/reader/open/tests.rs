use super::*;
use crate::test_support::serve_ranges;
use serde_json::Value;

#[test]
fn remote_cbz_single_chapter_reads_the_page_range_by_range() {
    use std::io::Write as _;
    // Capítulo único (um `.cbz` com as páginas dentro), grande o bastante para os blocos de
    // 256 KB não cobrirem o arquivo: 60 páginas de ruído em PNG, que o deflate não encolhe.
    let page_png = |page: u32| {
        let mut img = image::RgbaImage::new(100, 100);
        let mut seed = page.wrapping_mul(2_654_435_761).wrapping_add(1);
        for pixel in img.pixels_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *pixel = image::Rgba([
                (seed >> 24) as u8,
                (seed >> 16) as u8,
                (seed >> 8) as u8,
                255,
            ]);
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    };
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for page in 1..=60 {
        zip.start_file(format!("{page}.png"), opts).unwrap();
        zip.write_all(&page_png(page)).unwrap();
    }
    let body = zip.finish().unwrap().into_inner();
    let total = body.len();
    assert!(
        total > 1_000_000,
        "arquivo pequeno demais para o teste valer: {total}"
    );

    let (base, served) = serve_ranges(body, 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();

    // Abertura: a lista de páginas e a página salva, sem baixar o capítulo.
    let tail = std::sync::Arc::new(RemoteTail::new());
    let (pages, index, len) =
        match open_remote_contents(&client, "Mangás/x/Cap 01.cbz", 4, None, &tail).unwrap() {
            RemoteContents::Pages {
                pages, index, len, ..
            } => (pages, index, len),
            RemoteContents::Chapters(_) => panic!("capítulo único tem páginas, não capítulos"),
        };
    assert_eq!(pages.len(), 60);
    assert_eq!(pages[0], "1.png");
    assert_eq!(index, 4, "começa na página que ficou salva");
    assert_eq!(len as usize, total);

    // A virada usa a mesma fonte: a página vem do zip remoto, não de um arquivo em disco.
    let source = ReaderSource::Remote {
        client,
        session: Value::Null,
        remote: "Mangás/x/Cap 01.cbz".to_owned(),
        len,
        tail,
    };
    // O bloco do fim veio na abertura e ficou guardado: a página seguinte custa um pedido só.
    let antes = served.lock().unwrap().len();
    let bytes = read_page(
        &source,
        std::path::Path::new("nao-existe.cbz"),
        "6.png",
        None,
    )
    .unwrap();
    assert_eq!(
        bytes,
        page_png(6),
        "a página que veio por Range é a do zip, byte a byte"
    );
    assert_eq!(
        served.lock().unwrap().len(),
        antes + 1,
        "a página seguinte não relê o diretório central"
    );

    // O ponto do exercício: abrir e virar uma página custa uma fração do arquivo.
    let ranges = served.lock().unwrap().clone();
    let baixado: usize = ranges.iter().map(|(a, b)| (b - a + 1) as usize).sum();
    assert!(
        baixado < total / 2,
        "baixou {baixado} de {total} bytes em {} pedidos",
        ranges.len()
    );
}

#[test]
fn a_remote_page_with_the_reader_closed_does_not_download() {
    use std::io::Write as _;
    // Uma página só, para o teste ser sobre o cancelamento e não sobre o tamanho.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([7, 7, 7, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("1.png", opts).unwrap();
    zip.write_all(&png.into_inner()).unwrap();
    let body = zip.finish().unwrap().into_inner();

    let remote = "Mangás/x/Cap 01.cbz";
    let (base, served) = serve_ranges(body, 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    // O `probe` da abertura já foi feito quando o capítulo abriu; aqui ele só dá o tamanho.
    let len = client.probe(remote).unwrap().total;
    let pedidos = served.lock().unwrap().len();
    let source = ReaderSource::Remote {
        client,
        session: Value::Null,
        remote: remote.to_owned(),
        len,
        tail: std::sync::Arc::new(RemoteTail::new()),
    };
    // O leitor fechou: a thread da página que estava na fila não pede mais nada.
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let erro = read_page(
        &source,
        std::path::Path::new("x.cbz"),
        "1.png",
        Some(&cancel),
    )
    .unwrap_err();
    assert!(erro.contains("cancelada"), "veio: {erro}");
    assert_eq!(
        served.lock().unwrap().len(),
        pedidos,
        "cancelado não deveria pedir bloco nenhum"
    );
}

#[test]
fn um_cbr_que_e_zip_vai_por_range_sem_baixar_o_arquivo() {
    use std::io::Write as _;
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([9, 9, 9, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("1.png", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&png.into_inner()).unwrap();
    let body = zip.finish().unwrap().into_inner();

    let (base, served) = serve_ranges(body, 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    // `.cbr` que é zip: quem responde é o cabeçalho, e o preço é um pedido de 8 bytes.
    assert!(remote_is_zip(&client, "Mangás/x/Cap 01.cbr", "Cap 01.cbr"));
    assert_eq!(served.lock().unwrap().len(), 1, "só o cabeçalho");

    // `.cbz` já sabe pelo nome e não pergunta nada.
    assert!(remote_is_zip(&client, "Mangás/x/Cap 02.cbz", "Cap 02.cbz"));
    assert_eq!(served.lock().unwrap().len(), 1, "nenhum pedido a mais");

    // RAR de verdade: um pedido de cabeçalho e o caminho volta a ser o download.
    let (base2, served2) = serve_ranges(b"Rar!\x1a\x07\x01\x00nao importa".to_vec(), 0);
    let client2 = cloud::Client::new(&base2, "a=1").unwrap();
    assert!(!remote_is_zip(
        &client2,
        "Mangás/x/Cap 03.cbr",
        "Cap 03.cbr"
    ));
    assert_eq!(served2.lock().unwrap().len(), 1, "um pedido e desiste");
}

#[test]
fn fechar_o_leitor_para_o_download_do_conteiner_rar() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = std::env::temp_dir().join(format!("anigui-rar-cancelado-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (base, _) = serve_ranges(vec![7; 4_000_000], 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    let baixado = dir.join("Caps.rar");
    let cancel = AtomicBool::new(false);
    let mut desceu = 0;

    // O leitor fecha assim que o primeiro bloco chega.
    let result = extract_remote(
        &client,
        "Mangás/x/Caps.rar",
        &baixado,
        "Cap 1.cbz",
        &dir.join("Cap 1.cbz"),
        &mut |done, _| {
            desceu = done;
            cancel.store(true, Ordering::Relaxed);
        },
        &cancel,
    );

    assert!(result.is_err());
    assert!(desceu < 1_000_000, "continuou baixando: {desceu} bytes");
    assert!(!baixado.exists());
    let _ = std::fs::remove_dir_all(dir);
}
