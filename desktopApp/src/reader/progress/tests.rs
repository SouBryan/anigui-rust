use super::*;
use crate::reader::messages::ReaderMsg;
use crate::reader::open::open_contents;
use crate::reader::progress;

#[test]
fn progress_roundtrips_and_a_corrupt_file_means_empty() {
    let dir = std::env::temp_dir().join(format!("anigui-progresso-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("progresso-manga.json");

    let mut store = progress::Store::new();
    store.insert("Mangás/Série/Vol 01.cbz".to_owned(), 12);
    store.insert("Mangás/Série/Caps 1-100.zip/Cap. 3.zip".to_owned(), 4);
    progress::save_to(&path, &store).unwrap();
    assert_eq!(progress::load_from(&path).unwrap(), store);

    // JSON quebrado ou arquivo ausente vira vazio: perder progresso não pode derrubar o app.
    std::fs::write(&path, "{ isso não é json").unwrap();
    assert!(progress::load_from(&path).is_none());
    assert!(progress::load_from(&dir.join("nao-existe.json")).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reopening_a_chapter_starts_at_the_saved_page() {
    use std::io::Write as _;
    let dir = std::env::temp_dir().join(format!("anigui-retoma-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("volume.cbz");

    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for name in ["1.png", "2.png", "3.png"] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(&png).unwrap();
    }
    zip.finish().unwrap();

    match open_contents(1, &path, 2).unwrap() {
        ReaderMsg::Opened { pages, index, .. } => {
            assert_eq!(pages.len(), 3);
            assert_eq!(index, 2, "reabre na página em que parou");
        }
        _ => panic!("esperava páginas"),
    }
    // Índice salvo além do fim (arquivo trocado no acervo) é preso na última página.
    match open_contents(1, &path, 99).unwrap() {
        ReaderMsg::Opened { index, .. } => assert_eq!(index, 2),
        _ => panic!("esperava páginas"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
