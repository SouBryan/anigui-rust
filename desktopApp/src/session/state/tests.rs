use super::*;
use serde_json::json;

#[test]
fn renovar_sem_sessao_nao_abre_renovacao() {
    let ctx = egui::Context::default();
    let mut st = SessionState::default();
    st.refresh(&ctx);
    assert!(st.rx.is_none(), "sem sessão não há o que renovar");
    assert_eq!(st.retry_at, 0.0, "e não começa a espera de 30 s");
}

#[test]
fn renovar_respeita_a_espera_entre_tentativas() {
    let ctx = egui::Context::default();
    let mut st = SessionState {
        value: Some(json!({"access_token": "a"})),
        ..Default::default()
    };
    st.retry_at = ctx.input(|i| i.time) + 30.0;
    st.refresh(&ctx);
    assert!(st.rx.is_none(), "a espera vale mesmo com sessão na mão");
}

#[test]
fn renovar_nao_abre_uma_segunda_enquanto_a_primeira_roda() {
    let ctx = egui::Context::default();
    let (_tx, rx) = std::sync::mpsc::channel();
    let mut st = SessionState {
        value: Some(json!({"access_token": "a"})),
        rx: Some(rx),
        ..Default::default()
    };
    st.refresh(&ctx);
    assert!(st.rx.is_some());
    assert_eq!(
        st.retry_at, 0.0,
        "não reinicia a espera por cima de uma renovação em curso"
    );
}
