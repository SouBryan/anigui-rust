use super::*;

#[test]
fn nome_no_cabecalho_e_o_de_exibicao_nao_o_arroba() {
    // Sessão real de Discord: `full_name`/`name` trazem o @ e o `#0000` aposentado.
    let session = serde_json::json!({
        "user": {
            "email": "pessoa@exemplo.com",
            "user_metadata": {
                "full_name": "soubryan",
                "name": "soubryan#0",
                "custom_claims": { "global_name": "Bryan_" }
            }
        }
    });
    assert_eq!(display_name(&session), "Bryan_");

    // Sessão sem `global_name` (conta antiga): cai no @, já sem o discriminador.
    let velha = serde_json::json!({
        "user": { "user_metadata": { "full_name": "soubryan", "name": "soubryan#0000" } }
    });
    assert_eq!(display_name(&velha), "soubryan");

    // Sem nada de nome, nem o e-mail vazio viram um cartão em branco.
    assert_eq!(display_name(&serde_json::json!({})), "Conta");
}
