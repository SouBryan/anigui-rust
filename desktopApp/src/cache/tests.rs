
use super::*;

/// Uma pasta por teste: dois testes no mesmo diretório apagavam o arquivo um do outro.
fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anigui-cache-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn ida_e_volta_do_cache() {
    let path = dir("ida-e-volta").join("catalogo.json");
    let entries = vec!["a".to_owned(), "b".to_owned()];
    save(&path, 2, &entries).unwrap();
    assert_eq!(load::<String>(&path, 2, 3600), Some(entries));
    // Versão diferente da gravada: o cache é ignorado.
    assert_eq!(load::<String>(&path, 3, 3600), None);
    // Gravado há muito tempo (epoch 0), fora de qualquer validade razoável.
    std::fs::write(&path, r#"{"version":2,"fetched_at":0,"entries":["a"]}"#).unwrap();
    assert_eq!(load::<String>(&path, 2, 3600), None);
}

#[test]
fn cache_de_formato_antigo_sem_versao_e_ignorado() {
    // Como ficou no disco antes do `mal_id`: sem `version`.
    let path = dir("formato-antigo").join("manga-catalog.json");
    std::fs::write(&path, r#"{"fetched_at":0,"entries":["a"]}"#).unwrap();
    assert_eq!(
        load::<String>(&path, 2, i64::MAX),
        None,
        "sem versão o `Entry` carregaria sem os campos novos"
    );
    // JSON quebrado também não derruba nada.
    std::fs::write(&path, "{").unwrap();
    assert_eq!(load::<String>(&path, 2, i64::MAX), None);
}
