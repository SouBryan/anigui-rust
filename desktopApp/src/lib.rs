//! AniGUI desktop: layout legado (painéis, sidebar de árvore, favoritos, transferências e modais)
//! e a mesma linguagem visual em toda a interface.

use crate::app::{App, window_icon};
use crate::catalog::{anime_api, manga, manga_api};
use crate::cli::arg_value;
use crate::cli::diagnostics::{
    dl_cmd, find_cmd, live_check, live_data, ls_cmd, net_check, refresh_cmd,
};
use crate::library::explorer::state::View;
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

use eframe::egui::{self};

// ---------------------------------------------------------------- leitor de mangá

/// Atende os comandos de diagnóstico da linha de comando ou abre a janela do AniGUI.
pub fn run() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--refresh") {
        return refresh_cmd();
    }
    if let Some(q) = arg_value(&args, "--find") {
        return find_cmd(q);
    }
    if let Some(p) = arg_value(&args, "--ls") {
        return ls_cmd(p);
    }
    if let Some(p) = arg_value(&args, "--dl") {
        let resume = args.iter().any(|a| a == "--resume");
        let stop_at = arg_value(&args, "--stop-at").and_then(|v| v.parse::<u64>().ok());
        let ranges = arg_value(&args, "--ranges")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1);
        return dl_cmd(p, resume, stop_at, ranges);
    }
    if args.iter().any(|a| a == "--live-data") {
        return live_data();
    }
    if args.iter().any(|a| a == "--net-check") {
        return net_check();
    }
    if args.iter().any(|a| a == "--catalog") {
        let mut report = |done: usize, total: usize| println!("CATALOG {done}/{total}");
        match anime_api::fetch(&mut report) {
            Ok(entries) => println!("CATALOG_OK n={}", entries.len()),
            Err(e) => {
                eprintln!("FALHOU catálogo: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--mangas") {
        let mut report = |done: usize, total: usize| println!("MANGAS {done}/{total}");
        match manga_api::fetch(&mut report) {
            Ok(entries) => {
                println!("MANGAS_OK n={}", entries.len());
                for entry in entries.iter().take(3) {
                    println!(
                        "{}\t{}\t{}\t{:?}",
                        entry.title,
                        entry.year.unwrap_or(0),
                        entry.episodes.unwrap_or(0),
                        entry.folder()
                    );
                }
                // O que está torto no `mal_id` do catálogo publicado, para corrigir em overrides.json.
                let (sem, repetidos) = manga::mal_id_issues(&entries);
                println!("MAL_SEM {}", sem.len());
                for name in sem {
                    println!("\t{name}");
                }
                println!("MAL_REPETIDO {}", repetidos.len());
                for (id, nomes) in repetidos {
                    println!("\t{id}\t{}", nomes.join(" | "));
                }
            }
            Err(e) => {
                eprintln!("FALHOU mangás: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--login-live") {
        return live_check();
    }
    let smoke = args.iter().any(|a| a == "--smoke");
    let demo = args.iter().any(|a| a == "--demo");
    let view = if args.iter().any(|a| a == "--list") {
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
    eframe::run_native(
        "AniGUI",
        options,
        Box::new(move |cc| {
            let frames = std::env::var("ANIGUI_SHOT_FRAMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(if demo { 180 } else { 420 });
            Ok(Box::new(App::new(cc, smoke.then_some(frames), view, demo)))
        }),
    )
}
