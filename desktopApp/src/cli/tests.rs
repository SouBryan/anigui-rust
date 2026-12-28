use super::*;

fn args(texto: &str) -> Vec<String> {
    texto.split(' ').map(str::to_owned).collect()
}

#[test]
fn o_valor_vem_depois_da_chave_e_falta_sem_ela() {
    let args = args("anigui --folder Animes --demo");
    assert_eq!(arg_value(&args, "--folder").as_deref(), Some("Animes"));
    assert_eq!(arg_value(&args, "--demo"), None, "nada depois da última");
    assert_eq!(arg_value(&args, "--play"), None);
    assert!(has_flag(&args, "--demo"));
    assert!(!has_flag(&args, "--smoke"));
}

#[test]
fn sem_comando_de_diagnostico_abre_a_janela() {
    assert!(diagnostic(&args("anigui --demo --list --folder Animes")).is_none());
}
