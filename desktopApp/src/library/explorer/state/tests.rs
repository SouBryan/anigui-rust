use super::*;
use crate::cloud::types::FileInfo;
use crate::test_support::{arquivo, pasta};

/// Explorador com uma pasta aberta: é o que as contas e os itens de playlist olham.
fn pasta_aberta(files: Vec<FileInfo>) -> ExplorerState {
    ExplorerState {
        listing: Some(DirectoryListing {
            path: "Animes/Letra B".to_owned(),
            parent: None,
            files,
        }),
        path: "Animes/Letra B".to_owned(),
        ..ExplorerState::default()
    }
}

#[test]
fn a_contagem_separa_pastas_de_arquivos_e_nao_soma_byte_de_pasta() {
    let st = pasta_aberta(vec![
        pasta("Bocchi"),
        arquivo("a.mkv", 100),
        arquivo("b.mkv", 20),
    ]);
    assert_eq!(st.counts(), (1, 2, 120));
    assert_eq!(
        ExplorerState::default().counts(),
        (0, 0, 0),
        "sem listagem nao ha o que contar"
    );
}

#[test]
fn os_itens_da_pasta_pegam_so_midia_e_ordenam_por_numero() {
    let st = pasta_aberta(vec![
        arquivo("Ep 10.mkv", 10),
        arquivo("Ep 2.mkv", 20),
        arquivo("capa.jpg", 5),
        pasta("Extras"),
    ]);
    let items = st.folder_items();
    let nomes: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(nomes, ["Ep 2.mkv", "Ep 10.mkv"]);
    assert_eq!(items[0].path, "Animes/Letra B/Ep 2.mkv");
}

#[test]
fn a_selecao_devolve_so_arquivo_marcado_e_ignora_pasta() {
    let mut st = pasta_aberta(vec![
        arquivo("a.mkv", 1),
        arquivo("b.mkv", 2),
        pasta("Extras"),
    ]);
    st.selected.insert("b.mkv".to_owned());
    st.selected.insert("Extras".to_owned());
    let items = st.selected_items();
    let nomes: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(nomes, ["b.mkv"], "pasta marcada nao vira item de playlist");
}

#[test]
fn a_rolagem_trava_no_fim_da_lista() {
    let ctx = egui::Context::default();
    let mut st = ExplorerState {
        scroll: 500.0,
        ..ExplorerState::default()
    };
    let mut out = ctx.run_ui(Default::default(), |ui| {
        st.handle_scroll(ui, Rect::NOTHING, 120.0)
    });
    out.textures_delta.clear();
    assert_eq!(
        st.scroll, 120.0,
        "sem isso a lista fica com espaco vazio embaixo"
    );

    let mut em_cima = ExplorerState {
        scroll: -30.0,
        ..ExplorerState::default()
    };
    let mut out = ctx.run_ui(Default::default(), |ui| {
        em_cima.handle_scroll(ui, Rect::NOTHING, 120.0)
    });
    out.textures_delta.clear();
    assert_eq!(em_cima.scroll, 0.0);
}

#[test]
fn a_rolagem_de_quem_so_desenha_devolve_o_valor_e_nao_grava() {
    let ctx = egui::Context::default();
    let st = ExplorerState {
        scroll: 500.0,
        ..ExplorerState::default()
    };
    let mut out = ctx.run_ui(Default::default(), |ui| {
        assert_eq!(
            st.scrolled(ui, Rect::NOTHING, 120.0),
            120.0,
            "já vem travada no que cabe"
        );
    });
    out.textures_delta.clear();
    assert_eq!(st.scroll, 500.0, "quem só desenha não mexe no estado");
}
