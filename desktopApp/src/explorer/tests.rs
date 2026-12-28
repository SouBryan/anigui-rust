
use super::*;

fn arquivo(nome: &str, size: i64) -> FileInfo {
    FileInfo {
        name: nome.to_owned(),
        is_directory: false,
        size,
        modified: "2026-12-16T03:00:00Z".to_owned(),
        extension: Some("mkv".to_owned()),
    }
}

fn pasta(nome: &str) -> FileInfo {
    FileInfo {
        name: nome.to_owned(),
        is_directory: true,
        size: 0,
        modified: "2026-11-04T03:00:00Z".to_owned(),
        extension: None,
    }
}

#[test]
fn a_grade_divide_a_largura_entre_as_colunas() {
    let larga = grid_metrics(1296.0);
    assert_eq!(larga.cols, 3);
    assert_eq!(larga.card_w, (1296.0 - larga.gap * 2.0) / 3.0);
    // Três colunas mais dois respiros preenchem a largura toda.
    assert_eq!(larga.card_w * 3.0 + larga.gap * 2.0, 1296.0);

    let media = grid_metrics(700.0);
    assert_eq!(media.cols, 2);

    let estreita = grid_metrics(500.0);
    assert_eq!(estreita.cols, 1);
    assert_eq!(estreita.card_w, 500.0, "uma coluna ocupa tudo, sem respiro");
}

#[test]
fn a_altura_conta_as_linhas_cheias_e_a_ultima_pela_metade() {
    let grid = grid_metrics(1296.0);
    let linha = ROW_H + grid.row_gap;

    assert_eq!(
        grid_total_h(0, grid),
        grid.top_pad,
        "sem itens, só o respiro do topo"
    );
    assert_eq!(
        grid_total_h(3, grid),
        grid.top_pad + linha,
        "três itens, uma linha"
    );
    assert_eq!(
        grid_total_h(4, grid),
        grid.top_pad + linha * 2.0,
        "o quarto abre a segunda linha"
    );
    assert_eq!(grid_total_h(9, grid), grid.top_pad + linha * 3.0);
}

#[test]
fn cada_cartao_cai_na_sua_coluna_e_linha() {
    let clip = Rect::from_min_size(pos2(10.0, 100.0), vec2(1296.0, 600.0));
    let grid = grid_metrics(clip.width());

    let primeiro = grid_card_rect(clip, 0, grid, 0.0);
    assert_eq!(primeiro.min, pos2(10.0, 100.0 + grid.top_pad));
    assert_eq!(primeiro.size(), vec2(grid.card_w, ROW_H));

    let segunda_coluna = grid_card_rect(clip, 1, grid, 0.0);
    assert_eq!(
        segunda_coluna.left() - primeiro.left(),
        grid.card_w + grid.gap
    );

    let segunda_linha = grid_card_rect(clip, grid.cols, grid, 0.0);
    assert_eq!(segunda_linha.top() - primeiro.top(), ROW_H + grid.row_gap);

    let rolado = grid_card_rect(clip, 0, grid, 40.0);
    assert_eq!(
        rolado.top(),
        primeiro.top() - 40.0,
        "a rolagem sobe o cartão"
    );
}

#[test]
fn o_cartao_sob_o_rato_sobe_e_leva_o_checkbox() {
    let card = Rect::from_min_size(pos2(100.0, 200.0), vec2(400.0, ROW_H));

    let (parado, check_hit, check_visual) = grid_hover_lift(card, false);
    assert_eq!(parado, card);
    assert_eq!(check_hit.min, pos2(card.right() - 36.0, card.top() + 10.0));
    assert_eq!(check_hit.size(), vec2(32.0, 32.0));
    assert_eq!(
        check_visual.size(),
        vec2(20.0, 20.0),
        "o desenho é menor que a área do clique"
    );
    assert_eq!(check_visual.center(), check_hit.center());

    let (hover, check_hit_hover, check_visual_hover) = grid_hover_lift(card, true);
    assert_eq!(hover.top(), card.top() - 4.0, "o cartão sobe 4 pixels");
    assert_eq!(
        check_hit_hover.top(),
        check_hit.top() - 4.0,
        "o checkbox acompanha"
    );
    assert_eq!(check_visual_hover.center().y, check_visual.center().y - 4.0);
    assert_eq!(hover.bottom(), card.bottom() - 4.0);
}

#[test]
fn a_linha_de_apoio_diz_pasta_ou_tamanho_e_a_data() {
    let data_pasta = format_date("2026-11-04T03:00:00Z");
    assert_eq!(
        card_meta(&pasta("Animes"), false),
        format!("Folder • {data_pasta}")
    );
    assert_eq!(
        card_meta(&pasta("Animes"), true),
        format!("pasta • {data_pasta}")
    );

    let data_arquivo = format_date("2026-12-16T03:00:00Z");
    let tamanho = format_size(123456789);
    assert_eq!(
        card_meta(&arquivo("a.mkv", 123456789), false),
        format!("{tamanho} • {data_arquivo}")
    );
    assert_eq!(
        card_meta(&arquivo("a.mkv", 123456789), true),
        format!("{tamanho} • {data_arquivo}"),
        "arquivo não muda o rótulo entre os temas"
    );
}

#[test]
fn a_altura_da_lista_e_a_faixa_de_titulos_mais_as_linhas() {
    assert_eq!(table_height(0), TABLE_HEAD_H);
    assert_eq!(table_height(1) - table_height(0), TABLE_ROW_H);
    assert_eq!(table_height(7), TABLE_HEAD_H + 7.0 * TABLE_ROW_H);
}

#[test]
fn as_linhas_da_lista_encostam_uma_na_outra() {
    let primeira = table_row_rect(21.0, 900.0, 60.0, 0);
    assert_eq!(primeira.min, pos2(21.0, 60.0));
    assert_eq!(primeira.size(), vec2(900.0, TABLE_ROW_H));
    assert_eq!(
        table_row_rect(21.0, 900.0, 60.0, 1).top() - primeira.top(),
        TABLE_ROW_H
    );
    assert_eq!(
        table_row_rect(21.0, 900.0, 60.0, 3).top(),
        60.0 + 3.0 * TABLE_ROW_H
    );
}

#[test]
fn a_coluna_de_tamanho_da_lista_diz_travessao_para_pasta() {
    assert_eq!(table_size_label(&pasta("Animes")), "—");
    assert_eq!(
        table_size_label(&arquivo("a.mkv", 123456789)),
        format_size(123456789)
    );
}

#[test]
fn as_colunas_fixas_saem_do_que_sobra() {
    let cols = table_cols(None, 1000.0);
    assert_eq!(cols.check_w, 48.0);
    assert_eq!(cols.action_w, 72.0);
    // As três colunas elásticas mais as duas fixas preenchem a largura interna.
    assert_eq!(
        cols.name_w + cols.size_w + cols.date_w + cols.check_w + cols.action_w,
        1000.0
    );

    // O que veio do arrasto é respeitado no tamanho e na data; o nome fica com o resto.
    let arrastadas = table_cols(Some([1.0, 120.0, 150.0]), 1000.0);
    assert_eq!((arrastadas.size_w, arrastadas.date_w), (120.0, 150.0));
    assert_eq!(arrastadas.name_w, 1000.0 - 48.0 - 72.0 - 120.0 - 150.0);
}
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
