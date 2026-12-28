use super::*;
use crate::reader::cache::{CacheEntry, READER_CACHE_CEILING, cache_victims};

#[test]
fn sem_paginas_nao_ha_pagina_para_guardar() {
    assert_eq!(saved_index(0, 0), None);
    assert_eq!(
        saved_index(7, 0),
        None,
        "capítulo que ainda não abriu não salva nada"
    );
}

#[test]
fn a_pagina_guardada_nao_passa_da_ultima() {
    assert_eq!(saved_index(0, 43), Some(0));
    assert_eq!(saved_index(42, 43), Some(42));
    assert_eq!(
        saved_index(99, 43),
        Some(42),
        "índice antigo maior que o capítulo atual encosta no fim"
    );
}

#[test]
fn o_capitulo_novo_comeca_na_pagina_salva() {
    let mut estado = ReaderState::new(true);
    assert_eq!(
        estado.start_page("Animes/x/01.zip"),
        0,
        "capítulo nunca lido começa do começo"
    );

    estado.progress.insert("Animes/x/01.zip".to_owned(), 12);
    assert_eq!(estado.start_page("Animes/x/01.zip"), 12);
    assert_eq!(
        estado.start_page("Animes/x/02.zip"),
        0,
        "a página é por capítulo"
    );
}

#[test]
fn conteiner_listado_sobrevive_a_poda() {
    let mut estado = ReaderState::new(true);
    let pai = std::path::PathBuf::from("/leitor/Caps. 1-100.rar");
    estado.container = Some(Container {
        source: ContainerSource::File(pai.clone()),
        title: "Caps. 1-100.rar".to_owned(),
        chapters: vec!["001.zip".to_owned()],
    });
    // Sozinho já passa do teto e é o mais antigo: seria o primeiro a sair.
    let entries = [CacheEntry {
        path: pai,
        size: 3 * READER_CACHE_CEILING / 2,
        used: std::time::UNIX_EPOCH,
    }];
    assert!(cache_victims(&entries, READER_CACHE_CEILING, &estado.protected_files()).is_empty());

    estado.container = None;
    assert_eq!(
        cache_victims(&entries, READER_CACHE_CEILING, &estado.protected_files()).len(),
        1,
        "fora do contêiner ele volta a ser podável"
    );
}

#[test]
fn cada_abertura_recebe_um_numero_maior() {
    let mut estado = ReaderState::new(true);
    assert_eq!(estado.next_seq(), 1);
    assert_eq!(
        estado.next_seq(),
        2,
        "mensagem da abertura anterior deixa de valer"
    );
}
