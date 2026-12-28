use super::*;

#[test]
fn destino_repetido_ganha_sufixo_e_nao_reusa_o_livre() {
    let dir = std::path::Path::new("AniGUI-testes/downloads");
    let ocupado = vec![dir.join("Bocchi - 01.mkv")];
    // Sem nada no disco, o primeiro pedido fica com o nome limpo.
    assert_eq!(
        unique_dest_with(dir, "Naruto - 01.mkv", &[], false),
        dir.join("Naruto - 01.mkv")
    );
    // O mesmo nome já reservado na fila vira " (1)".
    assert_eq!(
        unique_dest_with(dir, "Bocchi - 01.mkv", &ocupado, false),
        dir.join("Bocchi - 01 (1).mkv")
    );
    // Nome sem extensão também ganha sufixo, sem inventar ponto.
    assert_eq!(
        unique_dest_with(dir, "sem-extensao", &[dir.join("sem-extensao")], false),
        dir.join("sem-extensao (1)")
    );
}

#[test]
fn destino_comparado_com_a_fila_respeita_a_regra_da_plataforma() {
    let alto = std::path::Path::new("AniGUI-testes/BOCCHI - 01.MKV");
    let baixo = std::path::Path::new("anigui-testes/bocchi - 01.mkv");
    #[cfg(windows)]
    assert!(
        same_dest(alto, baixo),
        "no Windows o caminho não diferencia caixa"
    );
    #[cfg(not(windows))]
    assert!(
        !same_dest(alto, baixo),
        "fora do Windows a comparação é exata"
    );
}

#[test]
fn destino_na_fila_conta_como_ocupado() {
    let dir = std::path::Path::new("AniGUI-testes/nao-existe");
    let reservado = dir.join("a.mkv");
    assert!(
        dest_taken(&reservado, std::slice::from_ref(&reservado), false),
        "a própria fila reserva o nome"
    );
    assert!(
        !dest_taken(&dir.join("b.mkv"), &[reservado], false),
        "nome livre passa"
    );
}

#[test]
fn fila_mantem_o_destino_salvo_quando_ele_esta_na_pasta() {
    let dir = std::path::Path::new("C:/AniGUI-testes/downloads");
    let dentro = QueueItem {
        name: "Bocchi - 01.mkv".to_owned(),
        remote: "Animes/Letra B/Bocchi/Bocchi - 01.mkv".to_owned(),
        dest: "C:/AniGUI-testes/downloads/Bocchi - 01.mkv".to_owned(),
        done: 0,
        total: 0,
    };
    assert_eq!(
        queue_dest(dir, Layout::Flat, &dentro),
        std::path::Path::new("C:/AniGUI-testes/downloads/Bocchi - 01.mkv")
    );

    // Destino fora da pasta (ou com nome inseguro) volta para o nome tratado.
    let fora = QueueItem {
        name: "Bocchi - 01.mkv".to_owned(),
        remote: "Animes/Letra B/Bocchi/Bocchi - 01.mkv".to_owned(),
        dest: "C:/outro/lugar.mkv".to_owned(),
        done: 0,
        total: 0,
    };
    assert_eq!(
        queue_dest(dir, Layout::Flat, &fora),
        dir.join("Bocchi - 01.mkv")
    );
}
