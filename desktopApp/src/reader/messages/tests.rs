use super::*;
use crate::reader::modes::ReaderMode;
use std::sync::Arc;

fn reader_for_test(id: u64, pages: usize) -> Reader {
    Reader {
        id,
        title: "teste".into(),
        remote: "Mangás/teste.cbz".into(),
        file: "teste.cbz".into(),
        source: ReaderSource::File,
        loading: None,
        pages: (0..pages).map(|i| format!("{i}.png")).collect(),
        index: 0,
        status: ReaderStatus::Loading,
        texture: None,
        cache: std::collections::HashMap::new(),
        pending: std::collections::HashSet::new(),
        failed: std::collections::HashSet::new(),
        zoom: 1.0,
        pan: egui::Vec2::ZERO,
        fit_width: false,
        mode: ReaderMode::Ltr,
        webtoon_scroll: 0.0,
        webtoon_step: 0.0,
        webtoon_anchor: None,
        ratios: std::collections::HashMap::new(),
        started: 1_700_000_000,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    }
}

fn tex(ctx: &egui::Context, name: &str, image: &image::RgbaImage) -> Option<egui::TextureHandle> {
    Some(texture_from(ctx, name, image))
}

#[test]
fn webtoon_pages_land_in_the_cache_instead_of_the_current_slot() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(4, 8, image::Rgba([7, 7, 7, 255]));
    let mut reader = reader_for_test(3, 6);
    reader.mode = ReaderMode::Webtoon;
    reader.index = 1;
    // Página central: no contínuo não há "página atual" única, todas moram no cache.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 1,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(
        reader.texture.is_none(),
        "o contínuo não usa a textura única"
    );
    assert!(reader.cache.contains_key(&1));
    // Proporção guardada para empilhar o layout: 8 de altura por 4 de largura.
    assert_eq!(reader.ratios.get(&1), Some(&2.0));
    // Duas páginas adiante ainda entram (a coluna mostra mais de uma); quatro, não.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 3,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(reader.cache.contains_key(&3));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 3,
            index: 5,
            image: img
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.cache.contains_key(&5));
}

#[test]
fn a_page_that_failed_is_not_asked_again() {
    let mut reader = reader_for_test(9, 4);
    reader.index = 2;
    // Vizinha quebrada: não derruba o leitor e não volta para a fila.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 9,
            index: Some(1),
            error: "página 1: bytes inválidos".into()
        },
        |_, _| None,
    ));
    assert!(reader.failed.contains(&1));
    assert!(
        matches!(reader.status, ReaderStatus::Loading),
        "vizinha não muda a tela"
    );

    // A página que está na tela é outra história: aí o leitor mostra o erro.
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 9,
            index: Some(2),
            error: "página 2: bytes inválidos".into()
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Failed(_)));
    assert!(reader.failed.contains(&2));
}

#[test]
fn o_progresso_do_arquivo_chega_ao_leitor_e_sai_quando_a_pagina_abre() {
    let mut reader = reader_for_test(1, 0);
    let aplicado = apply_reader_msg(
        &mut reader,
        ReaderMsg::Progress {
            id: 1,
            done: 30,
            total: 100,
        },
        |_, _| None,
    );
    assert!(aplicado);
    assert_eq!(
        reader.loading,
        Some((30, 100)),
        "a tela desenha a barra com isto"
    );

    let img = image::RgbaImage::new(2, 2);
    apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 1,
            pages: vec!["1.png".into()],
            index: 0,
            image: img,
            source: ReaderSource::File,
        },
        |_, _| None,
    );
    assert_eq!(
        reader.loading, None,
        "com a página na mão, a barra sai de cena"
    );
}

#[test]
fn o_progresso_do_arquivo_avisa_uma_vez_por_porcentagem() {
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = egui::Context::default();
    let mut note = LoadingNote {
        tx: &tx,
        ctx: &ctx,
        id: 9,
        last: None,
    };
    // Três blocos de 64 KB dentro do mesmo 1%: um recado só.
    for done in [0, 20, 60] {
        note.report(done, 10_000);
    }
    note.report(120, 10_000);

    let mut avisos = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let ReaderMsg::Progress { id, done, total } = msg {
            avisos.push((id, done, total));
        }
    }
    assert_eq!(avisos, [(9, 0, 10_000), (9, 120, 10_000)]);
}

#[test]
fn stale_reader_messages_are_ignored_across_opened_page_and_failed() {
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut reader = reader_for_test(2, 0);

    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 2,
            pages: vec!["b1.png".into(), "b2.png".into()],
            index: 0,
            image: img.clone(),
            source: ReaderSource::File
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

    // Respostas atrasadas do capítulo 1 (Opened, Page e Failed) não afetam o capítulo 2.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 1,
            pages: vec!["a1.png".into()],
            index: 0,
            image: img.clone(),
            source: ReaderSource::File
        },
        |_, _| None,
    ));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 0,
            image: img.clone()
        },
        |_, _| None,
    ));
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 1,
            index: None,
            error: "download cancelado".into()
        },
        |_, _| None,
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert_eq!(reader.pages, vec!["b1.png", "b2.png"]);

    // Página do capítulo atual fora do índice corrente não troca a tela (vai para a
    // pré-busca); quando o índice chega nela, aí sim aparece.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 2,
            index: 1,
            image: img.clone()
        },
        |_, _| None,
    ));
    reader.index = 1;
    let ctx = egui::Context::default();
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 2,
            index: 1,
            image: img
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert!(
        reader.texture.is_some(),
        "página atual precisa aparecer na tela"
    );
}

#[test]
fn prefetched_pages_are_cached_and_turn_instantly() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([9, 9, 9, 255]));
    let mut reader = reader_for_test(1, 6);

    // Página atual: aparece.
    assert!(apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 0,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
    assert!(reader.texture.is_some());

    // Vizinha: entra no cache e não mexe na tela.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 1,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(
        reader.cache.contains_key(&1),
        "vizinha deveria ficar pronta em memória"
    );

    // Longe demais para valer memória: descartada.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 5,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.cache.contains_key(&5));

    // Chegou a página: sai da lista de pendentes (senão nunca seria pedida de novo).
    reader.pending.insert(2);
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Page {
            id: 1,
            index: 2,
            image: img.clone()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(!reader.pending.contains(&2));

    // Falha de vizinha não derruba a página atual.
    assert!(!apply_reader_msg(
        &mut reader,
        ReaderMsg::Failed {
            id: 1,
            index: Some(3),
            error: "sem página".into()
        },
        |n, i| tex(&ctx, n, i),
    ));
    assert!(matches!(reader.status, ReaderStatus::Ready));
}

#[test]
fn cache_keeps_only_five_pages_near_the_current_one() {
    let ctx = egui::Context::default();
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut reader = reader_for_test(1, 20);
    reader.index = 10;
    for index in 0..20usize {
        reader
            .cache
            .insert(index, texture_from(&ctx, &format!("t{index}"), &img));
    }
    trim_reader_cache(&mut reader);
    assert!(
        reader.cache.len() <= PAGE_CACHE,
        "cache ficou com {}",
        reader.cache.len()
    );
    assert!(
        reader.cache.keys().all(|i| i.abs_diff(10) <= PREFETCH),
        "sobrou página longe: {:?}",
        reader.cache.keys().collect::<Vec<_>>()
    );
}

#[test]
fn mensagem_de_outra_abertura_nao_mexe_no_leitor() {
    let mut reader = reader_for_test(7, 3);

    let mudou = apply_reader_msg(
        &mut reader,
        ReaderMsg::Progress {
            id: 8,
            done: 5,
            total: 10,
        },
        |_, _| None,
    );

    assert!(!mudou);
    assert!(
        reader.loading.is_none(),
        "abertura antiga não escreve no leitor de agora"
    );
}

#[test]
fn no_continuo_a_primeira_pagina_fica_guardada_ao_abrir() {
    let ctx = egui::Context::default();
    let mut reader = reader_for_test(4, 0);
    reader.mode = ReaderMode::Webtoon;
    apply_reader_msg(
        &mut reader,
        ReaderMsg::Opened {
            id: 4,
            pages: vec!["1.png".into(), "2.png".into(), "3.png".into()],
            index: 1,
            image: image::RgbaImage::new(2, 2),
            source: ReaderSource::File,
        },
        |n, i| tex(&ctx, n, i),
    );
    assert!(
        reader.cache.contains_key(&1),
        "fora do cache, a pré-busca carregaria a mesma página de novo"
    );
}
