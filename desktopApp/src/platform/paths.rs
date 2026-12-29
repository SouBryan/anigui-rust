//! Onde o AniGUI guarda os dados e onde os downloads caem por padrão.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Arquivo que só o `.zip` e o `.tar.gz` trazem ao lado do executável.
const PORTABLE_MARKER: &str = "portable.txt";
/// Pasta de dados das versões portáteis, ao lado do programa.
const PORTABLE_DATA: &str = "AniGUI-dados";

/// Pasta de dados do AniGUI: ao lado do programa nas versões portáteis, na do sistema nas demais.
/// Portátil em pasta sem permissão de escrita fica com a do sistema.
pub(crate) fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let system = system_data_dir();
        let home = std::env::current_exe().ok().and_then(|exe| {
            let var = |name| std::env::var_os(name).map(PathBuf::from);
            portable_home(&exe, var("APPIMAGE"), var("APPDIR"))
        });
        home.and_then(|home| portable_data_dir(&home, &system))
            .unwrap_or(system)
    })
    .clone()
}

/// A pasta está sendo usada como portátil?
pub(crate) fn is_portable() -> bool {
    data_dir() != system_data_dir()
}

/// Onde fica o programa portátil. No AppImage é a pasta do arquivo `.AppImage`; conferir que o
/// executável está dentro do `APPDIR` evita herdar as variáveis de outro AppImage que abriu o app.
fn portable_home(
    exe: &Path,
    appimage: Option<PathBuf>,
    appdir: Option<PathBuf>,
) -> Option<PathBuf> {
    if let (Some(image), Some(mount)) = (appimage, appdir)
        && !mount.as_os_str().is_empty()
        && exe.starts_with(mount)
    {
        return image.parent().map(Path::to_path_buf);
    }
    let dir = exe.parent()?;
    dir.join(PORTABLE_MARKER)
        .is_file()
        .then(|| dir.to_path_buf())
}

/// Cria a pasta portátil, copiando na primeira vez o que a versão antiga deixou na do sistema (o
/// original fica). A cópia vai para uma pasta à parte e só o renomear a publica: interrompida, ela
/// recomeça na próxima abertura.
fn portable_data_dir(home: &Path, system: &Path) -> Option<PathBuf> {
    let data = home.join(PORTABLE_DATA);
    if !data.is_dir() {
        if system.is_dir() {
            let partial = home.join(format!("{PORTABLE_DATA}.copiando"));
            let _ = std::fs::remove_dir_all(&partial);
            copy_data(system, &partial).ok()?;
            std::fs::rename(&partial, &data).ok()?;
        } else {
            std::fs::create_dir_all(&data).ok()?;
        }
    }
    let probe = data.join(".escrita");
    std::fs::write(&probe, b"").ok()?;
    let _ = std::fs::remove_file(probe);
    Some(data)
}

/// Copia a pasta de dados, menos o cache do leitor (até 2 GB, baixado de novo) e temporários.
fn copy_data(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text == "leitor" || text.contains(".tmp") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_data(&entry.path(), &to.join(&name))?;
        } else {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// Pasta de dados do sistema, a das versões instaladas.
fn system_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share"))
                .unwrap_or_else(std::env::temp_dir)
        });
    base.join("AniGUI")
}

/// Pasta padrão dos downloads.
pub(crate) fn downloads_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    base.join("AniGUI")
}

#[cfg(test)]
mod tests;
