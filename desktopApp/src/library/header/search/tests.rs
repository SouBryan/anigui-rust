use super::*;
use crate::app::Phase;
use crate::test_support::{app_de_teste, janela};
use crate::ui::theme;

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
fn enter_no_campo_abre_a_pagina_de_busca() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.catalog.query = "naruto".to_owned();
    let quadro = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(janela(1200.0, 800.0)),
            events,
            ..Default::default()
        };
        let mut busca = None;
        let mut out = ctx.run_ui(input, |ui| {
            let p = ui.painter().clone();
            busca = app.browser_header(ui, &p, janela(1200.0, 60.0));
        });
        out.textures_delta.clear();
        busca
    };
    let campo = quadro(&mut app, vec![]).expect("o cabeçalho tem a busca");
    let alvo = pos2(campo.left() + 60.0, campo.center().y);
    let botao = |pressed| egui::Event::PointerButton {
        pos: alvo,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    quadro(&mut app, vec![egui::Event::PointerMoved(alvo)]);
    quadro(&mut app, vec![botao(true)]);
    quadro(&mut app, vec![botao(false)]);
    assert!(!app.catalog.search_page, "só o clique não abre a página");

    quadro(
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );

    assert!(app.catalog.search_page);
}
