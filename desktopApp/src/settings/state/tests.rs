use super::*;

#[test]
fn cancelar_o_modal_volta_para_o_que_estava_salvo() {
    let mut st = SettingsState::new(Settings::default());
    st.backup = Some(Settings {
        threads: 8,
        ..Settings::default()
    });
    st.current.threads = 3;
    st.error = Some("destino inválido".to_owned());
    st.modal = Some(Modal::Settings);
    st.cancel(&egui::Context::default());
    assert_eq!(st.current.threads, 8, "cancelar devolve o que estava salvo");
    assert!(st.backup.is_none());
    assert!(st.error.is_none(), "o aviso de erro some junto com o modal");
    assert!(st.modal.is_none());
}

#[test]
fn cancelar_sem_copia_deixa_o_que_esta_na_tela() {
    let mut st = SettingsState::new(Settings::default());
    st.current.threads = 3;
    st.modal = Some(Modal::About);
    st.cancel(&egui::Context::default());
    assert!(st.modal.is_none());
    assert!(st.error.is_none());
    assert_eq!(st.current.threads, 3, "sem cópia não há para onde voltar");
}

#[test]
fn cancelar_desfaz_a_troca_de_tema() {
    let ctx = egui::Context::default();
    let mut st = SettingsState::new(Settings {
        theme: "dark".to_owned(),
        ..Settings::default()
    });
    st.backup = Some(st.current.clone());
    st.current.theme = "light".to_owned();
    st.cancel(&ctx);
    assert_eq!(
        st.current.theme, "dark",
        "o tema aplicado na hora volta no cancelar"
    );
}

#[test]
fn cancelar_desiste_do_tema_que_ainda_ia_ser_aplicado() {
    let ctx = egui::Context::default();
    let mut st = SettingsState::new(Settings {
        theme: "dark".to_owned(),
        ..Settings::default()
    });
    st.backup = Some(st.current.clone());
    st.select_theme(&ctx, "light", Pos2::ZERO);
    st.cancel(&ctx);
    assert_eq!(st.current.theme, "dark");
    assert!(
        !st.transition.discard(),
        "a troca pendente seria aplicada depois do cancelar"
    );
}
