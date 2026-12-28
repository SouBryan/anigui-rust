use super::*;
use crate::reader::archive;
use crate::test_support::serve_ranges;

#[test]
fn remote_zip_waits_out_a_429_instead_of_giving_up() {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("Cap. 1.zip", opts).unwrap();
    zip.write_all(b"zip de mentira").unwrap();
    let body = zip.finish().unwrap().into_inner();

    // A primeira resposta é `429` com `retry-after: 0`: desistir ali faria o app baixar o arquivo
    // inteiro em vez de listar o contêiner, que é justamente o que o retry evita.
    let (base, _served) = serve_ranges(body, 1);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    let mut source = RemoteZip::open(&client, "Mangás/x/Caps.zip".to_owned(), None, None).unwrap();
    assert_eq!(
        archive::contents_from(&mut source).unwrap(),
        archive::Contents::Chapters(vec!["Cap. 1.zip".to_owned()])
    );
}

#[test]
fn remote_zip_lists_and_extracts_without_downloading_the_whole_file() {
    use std::io::Write as _;
    // Contêiner grande o bastante para os blocos de 256 KB valerem: 1.000 capítulos de ~4 KB.
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for cap in 1..=1000 {
        zip.start_file(format!("Cap. {cap}.zip"), opts).unwrap();
        let mut inner = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        inner.start_file(format!("{cap}.png"), opts).unwrap();
        // Ruído: bytes repetidos o deflate encolheria a quase nada e o teste não valeria.
        let mut noise = vec![0u8; 4096];
        let mut seed = (cap as u32).wrapping_mul(2_654_435_761).wrapping_add(1);
        for byte in noise.iter_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (seed >> 16) as u8;
        }
        inner.write_all(&noise).unwrap();
        zip.write_all(&inner.finish().unwrap().into_inner())
            .unwrap();
    }
    let body = zip.finish().unwrap().into_inner();
    let total = body.len();
    assert!(
        total > 4_000_000,
        "contêiner pequeno demais para o teste valer: {total}"
    );

    let (base, served) = serve_ranges(body, 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    let mut source = RemoteZip::open(
        &client,
        "Mangás/Serie/Caps. 1-1000.zip".to_owned(),
        None,
        None,
    )
    .unwrap();
    match archive::contents_from(&mut source).unwrap() {
        archive::Contents::Chapters(chapters) => {
            assert_eq!(chapters.len(), 1000);
            assert_eq!(chapters[0], "Cap. 1.zip");
            assert_eq!(
                chapters[999], "Cap. 1000.zip",
                "ordem natural, não alfabética"
            );
        }
        other => panic!("esperava capítulos, veio {other:?}"),
    }

    let dir = std::env::temp_dir().join(format!("anigui-range-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("Cap. 999.zip");
    archive::extract_from(&mut source, "Cap. 999.zip", &out).unwrap();
    assert_eq!(archive::pages(&out).unwrap(), vec!["999.png".to_owned()]);

    // O ponto do exercício: listar e extrair custa uma fração do arquivo.
    let ranges = served.lock().unwrap().clone();
    let baixado: usize = ranges.iter().map(|(a, b)| (b - a + 1) as usize).sum();
    assert!(
        baixado < total / 6,
        "baixou {baixado} de {total} bytes em {} pedidos: {:?}",
        ranges.len(),
        &ranges[..ranges.len().min(24)]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
