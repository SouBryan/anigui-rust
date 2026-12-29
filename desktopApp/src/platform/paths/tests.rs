use super::*;

/// Pasta vazia só deste teste.
fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anigui-paths-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn portatil_so_com_o_marcador_ou_dentro_do_appimage() {
    let dir = temp("marcador");
    let exe = dir.join("anigui");
    assert_eq!(portable_home(&exe, None, None), None);
    std::fs::write(dir.join(PORTABLE_MARKER), "").unwrap();
    assert_eq!(portable_home(&exe, None, None), Some(dir.clone()));

    let image = Some(PathBuf::from("/jogos/AniGUI.AppImage"));
    let mount = Some(PathBuf::from("/tmp/.mount_x"));
    assert_eq!(
        portable_home(
            Path::new("/tmp/.mount_x/usr/bin/a"),
            image.clone(),
            mount.clone()
        ),
        Some(PathBuf::from("/jogos"))
    );
    // Versão instalada aberta por outro AppImage: as variáveis são dele.
    assert_eq!(
        portable_home(Path::new("/usr/lib/anigui/a"), image, mount),
        None
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn primeira_abertura_copia_os_dados_e_so_ela() {
    let root = temp("migra");
    let (home, system) = (root.join("portatil"), root.join("sistema"));
    std::fs::create_dir_all(system.join("covers")).unwrap();
    std::fs::create_dir_all(system.join("leitor")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(system.join("favorites.json"), "antigo").unwrap();
    std::fs::write(system.join("covers/1.jpg"), "capa").unwrap();
    std::fs::write(system.join("leitor/cap.cbz"), "cache").unwrap();

    let data = portable_data_dir(&home, &system).unwrap();
    assert_eq!(
        std::fs::read_to_string(data.join("favorites.json")).unwrap(),
        "antigo"
    );
    assert!(data.join("covers/1.jpg").is_file());
    assert!(!data.join("leitor").exists());
    assert!(system.join("favorites.json").is_file(), "o original fica");

    // Pasta já criada: nada é copiado por cima, nem o que foi apagado volta.
    std::fs::remove_file(data.join("favorites.json")).unwrap();
    portable_data_dir(&home, &system).unwrap();
    assert!(!data.join("favorites.json").exists());
    let _ = std::fs::remove_dir_all(root);
}
