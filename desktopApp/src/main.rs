//! Executável do AniGUI: só chama a biblioteca.

// Release é app de janela: sem console, fechar um terminal não derruba o AniGUI (exceto em testes).
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    anigui_desktop::run()
}
