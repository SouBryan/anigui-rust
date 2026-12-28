use super::*;

#[test]
fn clamps_limits_and_restores_default_dir() {
    let s = Settings {
        download_dir: "  ".into(),
        threads: 99,
        concurrency: 0,
        ..Settings::default()
    }
    .clamped();
    assert_eq!(s.threads, 4);
    assert_eq!(s.concurrency, 1);
    assert_eq!(s.download_dir, Settings::default().download_dir);
}

#[test]
fn old_settings_get_new_defaults() {
    let s: Settings =
        serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
    assert_eq!(s.theme, "dark");
    assert_eq!(s.download_layout, "flat");
    assert_eq!(s.player, "embedded");
    assert!(!s.catalog);
    assert!(s.discord_presence);
    assert_eq!(s.reader_mode, "ltr");
    assert!(!s.reader_fit_width);
    assert!(!s.star_notice_hidden);
    assert_eq!(s.acervo_notice_period, "fortnight");
    assert_eq!(s.acervo_notice_last, 0);
}

#[test]
fn download_layout_keeps_valid_values_only() {
    for (value, expected) in [
        ("anime", "anime"),
        ("acervo", "acervo"),
        ("flat", "flat"),
        ("xis", "flat"),
    ] {
        let s = Settings {
            download_layout: value.into(),
            ..Settings::default()
        }
        .clamped();
        assert_eq!(s.download_layout, expected);
    }
}

#[test]
fn reader_mode_falls_back_to_ltr() {
    let s: Settings = serde_json::from_str(
        r#"{"download_dir":"D","threads":1,"concurrency":1,"reader_mode":"vertical"}"#,
    )
    .unwrap();
    assert_eq!(s.clamped().reader_mode, "ltr");
    let s: Settings = serde_json::from_str(r#"{"download_dir":"D","threads":1,"concurrency":1,"reader_mode":"rtl","reader_fit_width":true}"#).unwrap();
    assert_eq!(s.clone().clamped().reader_mode, "rtl");
    assert!(s.clamped().reader_fit_width);
}

#[test]
fn volume_defaults_to_70_and_clamps() {
    let s: Settings =
        serde_json::from_str(r#"{"download_dir":"D","threads":2,"concurrency":3}"#).unwrap();
    assert_eq!(s.volume_video, 70);
    assert_eq!(s.volume_audio, 70);
    let s = Settings {
        volume_video: 130,
        volume_audio: 0,
        ..Settings::default()
    }
    .clamped();
    assert_eq!(s.volume_video, 100);
    assert_eq!(s.volume_audio, 0);
}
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
fn json_antigo_recebe_os_padroes_que_faltam() {
    let s: Settings =
        serde_json::from_str(r#"{"download_dir":"D:/AniGUI","threads":2,"concurrency":1}"#)
            .unwrap();
    let padrao = Settings::default();
    assert_eq!(s.theme, padrao.theme);
    assert_eq!(s.player, padrao.player);
    assert_eq!(s.volume_video, 70);
    assert_eq!(s.volume_audio, 70);
    assert_eq!(s.reader_mode, "ltr");
    assert_eq!(s.acervo_notice_period, "fortnight");
}

#[test]
fn json_sem_os_tres_campos_antigos_nao_perde_o_resto() {
    // Sem default, faltar um destes fazia o parse falhar e o app voltava ao de fábrica todo.
    let s: Settings =
        serde_json::from_str(r#"{"theme":"twice","volume_video":40,"reader_mode":"rtl"}"#).unwrap();
    assert_eq!(s.theme, "twice", "o que estava no JSON sobrevive");
    assert_eq!(s.volume_video, 40);
    assert_eq!(s.reader_mode, "rtl");
    assert_eq!(s.download_dir, Settings::default().download_dir);
    assert_eq!((s.threads, s.concurrency), (1, 2));
}

#[test]
fn o_formato_das_preferencias_em_disco_nao_muda() {
    let prefs = Settings {
        download_dir: "/d".to_owned(),
        ..Default::default()
    };
    let esperado = serde_json::json!({
        "download_dir": "/d", "download_layout": "flat", "threads": 1, "concurrency": 2,
        "theme": "dark", "player": "embedded", "mpv_path": "", "vlc_path": "", "catalog": false,
        "volume_video": 70, "volume_audio": 70, "discord_presence": true,
        "discord_presence_style": "app", "reader_mode": "ltr", "reader_fit_width": false,
        "star_notice_hidden": false, "acervo_notice_period": "fortnight", "acervo_notice_last": 0
    });
    assert_eq!(serde_json::to_value(&prefs).unwrap(), esperado);
}
