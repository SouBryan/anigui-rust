//! Abertura da janela: tamanho, ícone e o primeiro quadro.

use crate::app::App;
use crate::cli::has_flag;
use crate::library::explorer::state::View;
use eframe::egui::{self};
use std::sync::Arc;

/// Abre a janela e roda o app até ela fechar.
pub(crate) fn open(args: &[String]) -> eframe::Result<()> {
    let smoke = has_flag(args, "--smoke");
    let demo = has_flag(args, "--demo");
    let view = if has_flag(args, "--list") {
        View::List
    } else {
        View::Grid
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1296.0, 886.0])
        .with_min_inner_size([720.0, 560.0])
        .with_title("AniGUI");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "AniGUI",
        options,
        Box::new(move |cc| {
            let frames = std::env::var("ANIGUI_SHOT_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(if demo { 180 } else { 420 });
            Ok(Box::new(App::new(cc, smoke.then_some(frames), view, demo)))
        }),
    );
    crate::platform::wipe::run_if_requested();
    result
}

fn window_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../../assets/anigui.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}
