use super::*;
use crate::player::tracks;

#[test]
fn capitulos_de_abertura_e_encerramento_sao_reconhecidos() {
    for t in [
        "Opening",
        "OP 1",
        "Abertura",
        "Intro",
        "opening theme",
        "オープニング",
    ] {
        assert_eq!(skip_kind(t), Some(SkipKind::Opening), "{t}");
    }
    for t in [
        "Ending",
        "ED 2",
        "Encerramento",
        "Créditos",
        "Outro",
        "ending song",
        "エンディング",
    ] {
        assert_eq!(skip_kind(t), Some(SkipKind::Ending), "{t}");
    }
    for t in ["Chapter 01", "Prologo", "Preview", "Next Episode"] {
        assert_eq!(skip_kind(t), None, "{t}");
    }
}

#[test]
fn botao_de_pular_so_aparece_dentro_do_capitulo() {
    let chapters = [
        tracks::Chapter {
            title: "Abertura".to_owned(),
            start: 60.0,
        },
        tracks::Chapter {
            title: "Capítulo 1".to_owned(),
            start: 150.0,
        },
        tracks::Chapter {
            title: "Encerramento".to_owned(),
            start: 1400.0,
        },
    ];
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 30.0), None);
    assert_eq!(
        skip_chapter_at(&chapters, 1500.0, 61.0),
        Some((SkipKind::Opening, 150.0))
    );
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 150.0), None);
    // O encerramento é o último capítulo: pular leva ao fim do arquivo.
    assert_eq!(
        skip_chapter_at(&chapters, 1500.0, 1401.0),
        Some((SkipKind::Ending, 1500.0))
    );
    assert_eq!(skip_chapter_at(&chapters, 1500.0, 1500.0), None);
}
