use super::*;

#[test]
fn drag_stays_inside_the_image() {
    let body = egui::vec2(1000.0, 800.0);
    // Imagem maior que a janela: o arrasto para na borda.
    let image = egui::vec2(1600.0, 1200.0);
    assert_eq!(
        clamp_pan(egui::vec2(5000.0, -5000.0), image, body),
        egui::vec2(300.0, -200.0)
    );
    // Imagem menor ou igual: não desloca nada.
    assert_eq!(
        clamp_pan(egui::vec2(50.0, 50.0), egui::vec2(600.0, 400.0), body),
        egui::Vec2::ZERO
    );
}

#[test]
fn webtoon_stacks_pages_by_known_and_estimated_heights() {
    let mut ratios = std::collections::HashMap::new();
    ratios.insert(0, 2.0);
    ratios.insert(1, 1.0);
    // Largura 100: páginas de 200 e 100; a terceira ainda não chegou e herda a proporção da 0.
    let (tops, heights) = webtoon_layout(3, 100.0, &ratios);
    assert_eq!(heights, vec![200.0, 100.0, 200.0]);
    assert_eq!(tops, vec![0.0, 200.0, 300.0]);
    // Sem nenhuma página decodificada, o layout assume a proporção padrão.
    let (_, heights) = webtoon_layout(2, 100.0, &std::collections::HashMap::new());
    assert_eq!(heights, vec![140.0, 140.0]);
}

#[test]
fn webtoon_current_page_follows_the_viewport_center() {
    let tops = [0.0, 200.0, 300.0, 500.0];
    assert_eq!(webtoon_page_at(&tops, -50.0), 0);
    assert_eq!(webtoon_page_at(&tops, 50.0), 0);
    assert_eq!(webtoon_page_at(&tops, 199.0), 0);
    assert_eq!(webtoon_page_at(&tops, 200.0), 1);
    assert_eq!(webtoon_page_at(&tops, 350.0), 2);
    assert_eq!(
        webtoon_page_at(&tops, 99_999.0),
        3,
        "rolagem presa no fim fica na última"
    );
    assert_eq!(webtoon_page_at(&[], 10.0), 0);
}

#[test]
fn a_barra_do_abrindo_fica_centrada_e_respeita_piso_e_teto() {
    let body = Rect::from_min_size(pos2(0.0, 46.0), vec2(1000.0, 800.0));
    let bar = loading_bar_rect(body);
    assert_eq!(
        bar.center(),
        body.center(),
        "centralizada na área do leitor"
    );
    assert_eq!(bar.height(), 8.0);

    let estreita = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 600.0));
    assert_eq!(
        loading_bar_rect(estreita).width(),
        180.0,
        "janela estreita encosta no piso"
    );
    let larga = Rect::from_min_size(pos2(0.0, 0.0), vec2(2000.0, 600.0));
    assert_eq!(
        loading_bar_rect(larga).width(),
        380.0,
        "janela larga encosta no teto"
    );
}
