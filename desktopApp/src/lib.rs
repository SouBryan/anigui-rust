//! AniGUI desktop: o acervo Anitsu em uma janela só, com downloads, player, leitor de mangá e playlists.
//!
//! Cada pasta é uma função do app e separa por arquivo a regra, o acesso a disco e rede, o estado e
//! a tela. `app` junta tudo; `cloud`, `platform` e `ui` servem a todas.

mod app;
mod catalog;
mod cli;
mod cloud;
mod config;
mod downloads;
mod library;
mod platform;
mod player;
mod playlist;
mod presence;
mod reader;
mod session;
mod settings;
#[cfg(test)]
mod test_support;
mod ui;

/// Atende os comandos de diagnóstico da linha de comando ou abre a janela do AniGUI.
pub fn run() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match cli::diagnostic(&args) {
        Some(result) => result,
        None => app::window::open(&args),
    }
}
