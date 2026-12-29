use super::*;

#[test]
fn so_volume_de_verdade_conta_para_o_selo_de_incompleto() {
    // Pasta `5-toubun no Hanayome (2017)` real: dois contêineres com os capítulos 1–123.
    assert!(!is_volume("Caps. 1-100.zip"));
    assert!(!is_volume("Caps 101-123.zip"));
    // `cover.jpg` nunca foi volume, e as imagens soltas continuam de fora.
    assert!(!is_volume("cover.jpg"));
    // Volume mesmo: os três formatos que o leitor abre como capítulo único.
    assert!(is_volume("Sabaku no Harem Vol 01.rar"));
    assert!(
        is_volume("Abara v01 (2009).CBZ"),
        "extensão em maiúsculas conta"
    );
    assert!(is_volume("Cardcaptor Sakura Vol 01.cbr"));
}

#[test]
fn next_chapter_follows_natural_order_and_skips_what_does_not_open() {
    let names = [
        "Vol 10.cbz",
        "Vol 2.cbz",
        "cover.jpg",
        "Vol 1.cbz",
        "leia.txt",
    ];
    let list = || names.iter().copied();
    assert_eq!(
        next_chapter(list(), "Vol 1.cbz"),
        Some("Vol 2.cbz".to_owned())
    );
    assert_eq!(
        next_chapter(list(), "Vol 2.cbz"),
        Some("Vol 10.cbz".to_owned()),
        "ordem natural"
    );
    assert_eq!(
        next_chapter(list(), "Vol 10.cbz"),
        None,
        "o último não tem próximo"
    );
    assert_eq!(
        next_chapter(list(), "leia.txt"),
        None,
        "o que não abre no leitor não conta"
    );
    // `cover.jpg` é capítulo de uma página, então serve de ponto de partida.
    assert_eq!(
        next_chapter(list(), "cover.jpg"),
        Some("Vol 1.cbz".to_owned())
    );
    assert_eq!(next_chapter(list(), "nao-existe.cbz"), None);

    // Contêiner esgotado continua no arquivo seguinte da pasta (caso do Blue Lock no acervo).
    let pasta = ["Caps. 1-100.zip", "Caps. 101-200.zip", "Caps. 201-300.zip"];
    assert_eq!(
        next_chapter(pasta.iter().copied(), "Caps. 1-100.zip"),
        Some("Caps. 101-200.zip".to_owned())
    );
}

#[test]
fn only_a_title_folder_lets_the_reader_go_on_to_the_next_version() {
    assert!(is_title_folder("Abara (2005)"));
    assert!(is_title_folder("Saiki Kusuo no psi-nan (2012)"));
    assert!(!is_title_folder("Versão Chrono"), "versão não é título");
    assert!(!is_title_folder("Letra A"));
    assert!(!is_title_folder("Titulo (sem ano)"));
    assert!(!is_title_folder("Titulo (05)"));
}

#[test]
fn the_next_version_of_the_title_starts_at_its_first_chapter() {
    let pastas: std::collections::HashMap<&str, (Vec<String>, Vec<String>)> = [
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)",
            (
                vec!["Versão Panini".to_owned(), "Versão Chrono".to_owned()],
                Vec::new(),
            ),
        ),
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Chrono",
            (
                Vec::new(),
                vec![
                    "[Chrono] Abara - Volume 02.rar".to_owned(),
                    "[Chrono] Abara - Volume 01.rar".to_owned(),
                ],
            ),
        ),
        (
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini",
            (
                Vec::new(),
                vec![
                    "capa.jpg".to_owned(),
                    "Abara v02 (2009).cbz".to_owned(),
                    "Abara v01 (2009).cbz".to_owned(),
                ],
            ),
        ),
    ]
    .into_iter()
    .collect();
    let list = |path: &str| -> Result<(Vec<String>, Vec<String>), String> {
        pastas
            .get(path)
            .cloned()
            .ok_or_else(|| format!("sem pasta {path}"))
    };
    let pasta = "Mangás/Séries Mangás/Letra A/Abara (2005)";

    // Chrono esgotada continua na Panini, no volume 1 dela (e `capa.jpg` não é capítulo).
    assert_eq!(
        sibling_chapter(pasta, "Versão Chrono", &list).unwrap(),
        Some((
            "Mangás/Séries Mangás/Letra A/Abara (2005)/Versão Panini/Abara v01 (2009).cbz"
                .to_owned(),
            "Abara v01 (2009).cbz".to_owned()
        ))
    );
    // Última versão: acaba ali, sem inventar capítulo.
    assert_eq!(
        sibling_chapter(pasta, "Versão Panini", &list).unwrap(),
        None
    );
    // Pasta que não está na listagem (sumiu do acervo) não vira salto para o começo da lista.
    assert_eq!(
        sibling_chapter(pasta, "Versão Fantasma", &list).unwrap(),
        None
    );
}

#[test]
fn capitulo_decimal_nao_e_pulado() {
    let pasta = ["Cap 10.5.cbz", "Cap 11.cbz", "Cap 10.cbz"];
    let depois_de = |atual| next_chapter(pasta.into_iter(), atual);
    assert_eq!(depois_de("Cap 10.cbz").as_deref(), Some("Cap 10.5.cbz"));
    assert_eq!(depois_de("Cap 10.5.cbz").as_deref(), Some("Cap 11.cbz"));
}
