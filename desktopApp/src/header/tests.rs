
use super::*;

#[test]
fn o_caminho_vira_uma_faixa_de_migalhas_com_destino_por_segmento() {
    let trail = crumb_trail("Animes/Naruto/Temporada 1");
    assert_eq!(
        trail,
        [
            Crumb {
                label: "Animes".to_owned(),
                target: "Animes".to_owned()
            },
            Crumb {
                label: "Naruto".to_owned(),
                target: "Animes/Naruto".to_owned()
            },
            Crumb {
                label: "Temporada 1".to_owned(),
                target: "Animes/Naruto/Temporada 1".to_owned()
            },
        ]
    );
}

#[test]
fn no_acervo_a_faixa_e_vazia_e_a_barra_sobrando_nao_cria_migalha() {
    assert!(crumb_trail("").is_empty());
    assert_eq!(crumb_trail("/").len(), 0);
    assert_eq!(
        crumb_trail("Animes/").len(),
        1,
        "barra no fim não abre segmento vazio"
    );
    assert_eq!(crumb_trail("Animes/").len(), crumb_trail("Animes").len());
}

#[test]
fn a_busca_fica_entre_o_piso_e_o_teto() {
    assert_eq!(
        search_width(0.0, 1000.0),
        SEARCH_MAX_W,
        "janela larga não estica a busca"
    );
    assert_eq!(
        search_width(0.0, 200.0),
        SEARCH_MIN_W,
        "janela estreita não some com ela"
    );
    assert_eq!(
        search_width(100.0, 440.0),
        200.0,
        "no meio do intervalo a busca cede o que sobra"
    );
}

#[test]
fn o_chip_do_perfil_para_de_crescer_no_teto_do_nome() {
    assert_eq!(profile_pill_width(30.0), 74.0);
    assert_eq!(profile_pill_width(200.0), 44.0 + PROFILE_NAME_W);
}

#[test]
fn os_dois_botoes_de_visao_ficam_lado_a_lado_dentro_do_container() {
    let caixa = Rect::from_min_size(pos2(10.0, 20.0), vec2(76.0, 40.0));
    let (grade, lista) = view_toggle_buttons(caixa);
    assert_eq!(
        grade.min,
        pos2(14.0, 24.0),
        "4 px de respiro dentro do container"
    );
    assert_eq!(grade.size(), vec2(32.0, 32.0));
    assert_eq!(lista.left(), grade.right() + 4.0);
    assert!(caixa.contains_rect(grade) && caixa.contains_rect(lista));
}
