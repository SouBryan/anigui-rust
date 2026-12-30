use super::*;
use crate::test_support::entry;

#[test]
fn normalize_ignores_punctuation_and_case() {
    assert_eq!(normalize("Re:Zero"), "rezero");
    assert_eq!(normalize("re zero"), "rezero");
    assert_eq!(normalize("Re-Zero kara Hajimeru"), "rezerokarahajimeru");
}

#[test]
fn search_prefers_exact_over_fuzzy_noise() {
    let entries = vec![
        entry(1, "Radiant", "Radiant"),
        entry(2, "Re-Kan", "Re-Kan"),
        entry(
            3,
            "Re-Zero kara Hajimeru Isekai Seikatsu",
            "Re:Zero kara Hajimeru Isekai Seikatsu",
        ),
        entry(4, "Naruto", "Naruto"),
    ];
    let hits = search(&entries, "re:zero");
    assert_eq!(hits.first().map(|e| e.id), Some(3));
    assert!(
        hits.iter().all(|e| e.id == 3),
        "Ruído do servidor não deve voltar: {hits:?}"
    );
    assert_eq!(search(&entries, "naruto").first().map(|e| e.id), Some(4));
    assert!(search(&entries, "zero").iter().any(|e| e.id == 3));
}

#[test]
fn matches_filters_server_noise() {
    assert!(matches("Re-Zero kara Hajimeru", "re:zero"));
    assert!(matches("Re:ZERO -Starting Life", "re:zero"));
    assert!(!matches("Radiant", "re:zero"));
    assert!(!matches("Ragnastrike Angels", "re zero"));
    assert!(matches("Naruto Shippuuden", "naruto shipp"));
}

#[test]
fn normalize_folds_latin_accents_and_preserves_kana() {
    assert_eq!(normalize("Pokémon"), "pokemon");
    assert_eq!(normalize("Tōkyō Ghoul"), "tokyoghoul");
    assert_eq!(normalize("Coração"), "coracao");
    assert_ne!(normalize("が"), normalize("か"));
    assert_eq!(initial_letter("Éclair"), Some('E'));
    assert_eq!(initial_letter("Ōkami-san"), Some('O'));

    let entries = vec![entry(10, "Pokémon", "Pokémon")];
    assert_eq!(search(&entries, "Pokemon").first().map(|e| e.id), Some(10));
    assert!(matches("Tōkyō Ghoul", "tokyo"));
}

#[test]
fn folder_joins_path_name() {
    let e = Entry {
        path: "Animes/Letra R".into(),
        name: "Re-Zero".into(),
        ..Entry::default()
    };
    assert_eq!(e.folder(), "Animes/Letra R/Re-Zero");
}

#[test]
fn server_noise_goes_after_the_hits_that_match() {
    let mk = |name: &str, path: &str| cloud::SearchResult {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: "anime".to_owned(),
    };
    let results = vec![
        mk("Radiant", "Animes/Letra R/Radiant"),
        mk("Re-Zero kara Hajimeru", "Animes/Letra R/Re-Zero"),
        mk("Ragnastrike Angels", "Animes/Letra R/Ragnastrike Angels"),
    ];
    let (matched, others) = split_hits(&results, "re:zero");
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].name, "Re-Zero kara Hajimeru");
    assert_eq!(others.len(), 2);
    assert_eq!(others[0].name, "Radiant", "ordem do servidor é mantida");
}

#[test]
fn a_obra_so_e_dona_do_que_esta_na_pasta_dela() {
    let naruto = Entry {
        name: "Naruto".into(),
        path: "Animes/Letra N".into(),
        ..Entry::default()
    };
    assert!(naruto.holds("Animes/Letra N/Naruto/01.mkv"));
    assert!(naruto.holds("Animes/Letra N/Naruto/[BD] Naruto/01.mkv"));
    assert!(!naruto.holds("Animes/Letra N/Naruto Shippuden/01.mkv"));
}

#[test]
fn letra_vem_da_pasta_e_nao_do_ano_no_nome() {
    let letter = |path: &str, name: &str| {
        Entry {
            path: path.into(),
            name: name.into(),
            ..Entry::default()
        }
        .letter()
    };
    let slump = "Animes/Letra D/Dr. Slump (Franquia)";
    assert_eq!(letter(slump, "[1981] Dr. Slump - Arale-chan"), Some('D'));
    let monogatari = "Animes/Letra M/Monogatari Series";
    assert_eq!(letter(monogatari, "01. Bakemonogatari"), Some('M'));
    // Em `0-9` ficam também nomes que começam com símbolo: esses seguem pela letra do nome.
    assert_eq!(
        letter("Mangás/Séries Mangás/0-9", "[Oshi no Ko] (2020)"),
        Some('O')
    );
    assert_eq!(letter("Animes/0-9", "11eyes"), Some('1'));
}

#[test]
fn toda_obra_aparece_em_um_botao_da_barra() {
    let shown = |path: &str, name: &str| {
        let entry = Entry {
            path: path.into(),
            name: name.into(),
            ..Entry::default()
        };
        assert!(entry.in_index(None), "`Todos` mostra tudo");
        let buttons: Vec<char> = ('A'..='Z')
            .chain([NO_LETTER])
            .filter(|button| entry.in_index(Some(*button)))
            .collect();
        assert_eq!(buttons.len(), 1, "{name}");
        buttons[0]
    };
    assert_eq!(shown("Animes/Letra D/Dr. Slump", "[1981] Dr. Slump"), 'D');
    assert_eq!(shown("Animes/0-9", "11eyes"), NO_LETTER);
    let hack = "Animes/0-9/Hack (Franquia)";
    assert_eq!(shown(hack, "[2003] .hack - Gift [OVA]"), NO_LETTER);
    assert_eq!(shown("Animes/0-9", "進撃の巨人"), NO_LETTER);
    assert_eq!(shown("Animes/0-9", "!!"), NO_LETTER);
}
