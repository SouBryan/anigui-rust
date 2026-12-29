//! Players externos (MPV e VLC). Para arquivos remotos, um proxy local injeta o
//! Cookie da sessão e repassa Range, então o player nunca recebe o Cookie.

use crate::player::proxy::{start_multi_proxy, start_proxy};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Player externo escolhido.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Mpv,
    Vlc,
}

impl Kind {
    pub(crate) fn parse(s: &str) -> Option<Kind> {
        match s {
            "mpv" => Some(Kind::Mpv),
            "vlc" => Some(Kind::Vlc),
            _ => None,
        }
    }
}

/// Enquanto existir, o proxy continua aceitando conexões do player.
pub(crate) struct Stream {
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) addr: std::net::SocketAddr,
    /// Playlist temporária com os endereços deste proxy. Sai junto com ele, e não com o processo do
    /// player: o VLC pode passar o arquivo para uma janela já aberta e terminar antes de ela ler.
    pub(crate) playlist: Option<std::path::PathBuf>,
}

/// Processo do player externo + proxy local (quando o arquivo é remoto).
pub(crate) struct Launch {
    pub(crate) stream: Option<Stream>,
    pub(crate) child: std::process::Child,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Acorda o accept bloqueante para a thread sair.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(file) = &self.playlist {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn exe_path(kind: &Kind, configured: &str) -> String {
    if !configured.is_empty() {
        return configured.to_owned();
    }
    match kind {
        Kind::Mpv => "mpv".to_owned(),
        Kind::Vlc => {
            #[cfg(target_os = "windows")]
            {
                for base in ["ProgramFiles", "ProgramFiles(x86)"] {
                    if let Some(root) = std::env::var_os(base) {
                        let path = std::path::PathBuf::from(root).join("VideoLAN/VLC/vlc.exe");
                        if path.exists() {
                            return path.display().to_string();
                        }
                    }
                }
            }
            "vlc".to_owned()
        }
    }
}

/// Abre o player. `remote` é o path na nuvem; `local` é um arquivo já baixado.
/// Devolve o proxy (se houver) que precisa viver enquanto o player toca.
pub(crate) fn launch(
    kind: Kind,
    title: &str,
    local: Option<&str>,
    remote: Option<(&str, &str)>,
    configured: &str,
) -> Result<Launch, String> {
    let mut stream = None;
    let url = if let Some(file) = local {
        file.to_owned()
    } else if let Some((path, cookie)) = remote {
        let (url, handle) = start_proxy(path, cookie)?;
        stream = Some(handle.stream);
        url
    } else {
        return Err("sem mídia para abrir".to_owned());
    };

    let exe = exe_path(&kind, configured);
    let mut cmd = std::process::Command::new(&exe);
    match kind {
        Kind::Mpv => {
            cmd.arg(format!("--title={title}"));
            cmd.arg("--force-window=yes");
            cmd.arg(&url);
        }
        Kind::Vlc => {
            cmd.arg(&url);
        }
    }
    let child = cmd.spawn().map_err(|e| format!("não abriu {exe}: {e}"))?;
    Ok(Launch { stream, child })
}

/// Abre o player com uma fila inteira de episódios remotos (playlist ou pasta).
pub(crate) fn launch_queue(
    kind: Kind,
    items: &[(&str, &str)],
    start: usize,
    cookie: &str,
    configured: &str,
) -> Result<Launch, String> {
    if items.is_empty() {
        return Err("sem mídia para abrir".to_owned());
    }
    if items.len() == 1 {
        return launch(
            kind,
            items[0].0,
            None,
            Some((items[0].1, cookie)),
            configured,
        );
    }

    let start = start.min(items.len() - 1);
    let remotes: Vec<String> = items
        .iter()
        .map(|(_, remote)| (*remote).to_owned())
        .collect();
    let (urls, mut handle) = start_multi_proxy(&remotes, cookie)?;
    let titles: Vec<&str> = items.iter().map(|(title, _)| *title).collect();
    let m3u = build_m3u8(kind, &titles, &urls, start);
    let playlist_path =
        write_playlist(&m3u).map_err(|e| format!("gravar playlist temporária: {e}"))?;
    handle.stream.playlist = Some(playlist_path.clone());

    let exe = exe_path(&kind, configured);
    let mut cmd = std::process::Command::new(&exe);
    match kind {
        Kind::Mpv => {
            cmd.arg("--force-window=yes");
            cmd.arg(format!("--playlist-start={start}"));
            cmd.arg(format!("--playlist={}", playlist_path.display()));
        }
        Kind::Vlc => {
            cmd.arg(&playlist_path);
        }
    }
    let child = cmd.spawn().map_err(|e| format!("não abriu {exe}: {e}"))?;
    Ok(Launch {
        stream: Some(handle.stream),
        child,
    })
}

/// Grava a playlist em um arquivo novo que só o dono lê: os endereços dela dão acesso aos vídeos da
/// conta, e no Linux a pasta temporária é de todos. Nome sorteado e `create_new` impedem que outro
/// usuário deixe um arquivo ou link esperando no lugar.
fn write_playlist(m3u: &str) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;

    let path = std::env::temp_dir().join(format!(
        "anigui-playlist-{:016x}.m3u8",
        rand::random::<u64>()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&path)?.write_all(m3u.as_bytes())?;
    Ok(path)
}

fn build_m3u8(kind: Kind, titles: &[&str], urls: &[String], start: usize) -> String {
    let from = match kind {
        // MPV recebe `--playlist-start=<start>`, então mantém os anteriores para voltar.
        Kind::Mpv => 0,
        // VLC não tem `--playlist-start` portável na CLI, então inicia da posição escolhida.
        Kind::Vlc => start.min(titles.len().saturating_sub(1)),
    };
    let mut out = String::from("#EXTM3U\n");
    for (title, url) in titles.iter().zip(urls.iter()).skip(from) {
        let clean = title.replace(['\r', '\n'], " ");
        out.push_str(&format!("#EXTINF:-1,{clean}\n{url}\n"));
    }
    out
}

#[cfg(test)]
mod tests;
