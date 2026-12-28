//! Abre endereços no navegador padrão.

use crate::session::auth::Error;
/// Abre a URL no navegador padrão.
///
/// No Windows vai por `rundll32 url.dll,FileProtocolHandler`, que roda em outro processo e entrega
/// o URL inteiro (com `?`/`&`) ao handler padrão. As alternativas falharam medidas nesta máquina:
/// o crate `webbrowser` executa a linha de comando da associação do protocolo `http` e não abre
/// nada (mas devolve Ok, deixando o login parado em "Aguardando autorização"); `ShellExecuteW`
/// daqui devolveu 42 sem abrir; e `cmd /c start` corta o URL no `&`.
pub fn open_url(url: &str) -> Result<(), Error> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| Error::Browser(e.to_string()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        webbrowser::open(url)
            .map(|_| ())
            .map_err(|e| Error::Browser(e.to_string()))
    }
}
