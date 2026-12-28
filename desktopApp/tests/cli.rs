//! O binário de verdade pela linha de comando, com a pasta de dados isolada.
//!
//! Só no Linux: é onde `XDG_DATA_HOME` basta para o teste nunca ver a sessão de quem o roda.
#![cfg(target_os = "linux")]

use std::process::{Command, Output};

fn anigui(nome: &str, args: &[&str]) -> Output {
    let dados = std::env::temp_dir().join(format!("anigui-cli-{nome}-{}", std::process::id()));
    let saida = Command::new(env!("CARGO_BIN_EXE_anigui-desktop"))
        .args(args)
        .env("XDG_DATA_HOME", &dados)
        .env("HOME", &dados)
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .output()
        .expect("o binário roda");
    let _ = std::fs::remove_dir_all(&dados);
    saida
}

#[test]
fn listar_sem_sessao_avisa_e_sai_com_erro() {
    let saida = anigui("ls", &["--ls", "Animes"]);
    assert_eq!(saida.status.code(), Some(1));
    let erro = String::from_utf8_lossy(&saida.stderr);
    assert!(erro.contains("FALHOU: sem sessão no cofre"), "{erro}");
}

#[test]
fn buscar_e_baixar_sem_sessao_saem_com_erro() {
    for args in [
        ["--find", "naruto"].as_slice(),
        ["--dl", "Animes/x.mkv"].as_slice(),
        ["--refresh"].as_slice(),
    ] {
        let saida = anigui(&args[0][2..], args);
        assert_eq!(saida.status.code(), Some(1), "{args:?}");
        assert!(!saida.stderr.is_empty(), "{args:?}");
    }
}
