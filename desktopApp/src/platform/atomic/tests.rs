use super::*;

#[test]
fn gravar_troca_o_conteudo_e_nao_deixa_temporario() {
    let dir = std::env::temp_dir().join(format!("anigui-atomic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("fila.json");

    write(&file, "antigo").unwrap();
    write(&file, "novo").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "novo");

    // Destino que não dá para trocar (é uma pasta): falha e limpa o temporário.
    let pasta = dir.join("pasta");
    std::fs::create_dir_all(pasta.join("dentro")).unwrap();
    assert!(write(&pasta, "x").is_err());

    let mut nomes: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    nomes.sort();
    assert_eq!(nomes, ["fila.json", "pasta"]);
    let _ = std::fs::remove_dir_all(dir);
}
