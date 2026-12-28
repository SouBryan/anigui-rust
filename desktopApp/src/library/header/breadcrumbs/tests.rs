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
