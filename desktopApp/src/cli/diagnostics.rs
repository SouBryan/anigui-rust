//! Comandos que testam sessão, nuvem e downloads sem abrir a janela.

use crate::catalog::{anime_api, manga, manga_api};
use crate::cloud::download::ParallelSpec;
use crate::session::client::{load_saved, refresh_shared, session_client};
use crate::session::{auth, vault};
use crate::{cloud, config};
use serde_json::Value;

/// Mostra o erro do passo `step` e encerra com código 1.
pub(crate) fn fail(step: &str, error: impl std::fmt::Display) -> ! {
    eprintln!("FALHOU {step}: {error}");
    std::process::exit(1);
}

fn saved_or_exit() -> Value {
    match load_saved() {
        Ok(Some(session)) => session,
        Ok(None) => {
            eprintln!("FALHOU: sem sessão no cofre");
            std::process::exit(1);
        }
        Err(e) => fail("cofre", e),
    }
}

fn client_or_exit(session: Value) -> cloud::Client {
    match session_client(session) {
        Ok((_, client)) => client,
        Err(e) => fail("sessão", e),
    }
}

/// `--refresh`: renova a sessão salva.
pub(crate) fn refresh_cmd() -> eframe::Result<()> {
    let session = saved_or_exit();
    match refresh_shared(&session) {
        Ok(new) => match session_client(new) {
            Ok((_, client)) => match client.list("") {
                Ok(l) => println!(
                    "REFRESH_OK folders={} files={}",
                    l.files.iter().filter(|f| f.is_directory).count(),
                    l.files.iter().filter(|f| !f.is_directory).count()
                ),
                Err(e) => println!("REFRESH_OK_LIST_ERRO={e}"),
            },
            Err(e) => println!("REFRESH_SESSAO_ERRO={e}"),
        },
        Err(e) => fail("refresh", e),
    }
    Ok(())
}

/// `--find`: busca no acervo e lista os resultados.
pub(crate) fn find_cmd(q: String) -> eframe::Result<()> {
    let client = client_or_exit(saved_or_exit());
    match client.search(&q) {
        Ok(s) => {
            for r in s.results {
                println!("{}\t{}\t{}", r.kind, r.name, r.path);
            }
        }
        Err(e) => fail("busca", e),
    }
    Ok(())
}

/// `--ls`: lista uma pasta do acervo.
pub(crate) fn ls_cmd(path: String) -> eframe::Result<()> {
    let client = client_or_exit(saved_or_exit());
    match client.list(&path) {
        Ok(l) => {
            for f in l.files.iter() {
                println!(
                    "{}\t{}\t{}",
                    if f.is_directory { "D" } else { "F" },
                    f.size,
                    f.name
                );
            }
        }
        Err(e) => fail("listagem", e),
    }
    Ok(())
}

/// `--dl`: baixa um arquivo, com opções para testar retomada e partes.
pub(crate) fn dl_cmd(
    path: String,
    resume: bool,
    stop_at: Option<u64>,
    ranges: u32,
) -> eframe::Result<()> {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let client = client_or_exit(saved_or_exit());
    let name = path.rsplit('/').next().unwrap_or("arquivo");
    let dir = std::env::temp_dir().join("anigui-dl-test");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(name);
    if !resume {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(format!("{}.part", dest.display()));
        cloud::clear_parallel_parts(&dest);
    }
    println!("DEST={} ranges={ranges} resume={resume}", dest.display());

    let cancel = AtomicBool::new(false);
    let done_now = AtomicU64::new(0);
    let pct_last = AtomicU64::new(0);
    let report = |done: u64, total: u64| {
        done_now.store(done, Ordering::Relaxed);
        if let Some(limit) = stop_at
            && done >= limit
        {
            cancel.store(true, Ordering::Relaxed);
        }
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        if pct >= pct_last.load(Ordering::Relaxed) + 5 {
            pct_last.store(pct, Ordering::Relaxed);
            println!("{pct}% {done}/{total}");
        }
    };
    let started = std::time::Instant::now();
    let pause = AtomicBool::new(false);
    let result = client.download_ranges(ParallelSpec {
        path: &path,
        dest: &dest,
        ranges,
        progress: &report,
        cancel: &cancel,
        pause: &pause,
    });
    match result {
        Ok(bytes) => {
            let secs = started.elapsed().as_secs_f32().max(0.001);
            println!(
                "DL_OK bytes={bytes} segundos={secs:.1} MBps={:.1} arquivo={}",
                bytes as f32 / 1_048_576.0 / secs,
                dest.display()
            );
        }
        Err(cloud::Error::Cancelled) => {
            println!(
                "CANCELLED bytes={} arquivo={}",
                done_now.load(Ordering::Relaxed),
                dest.display()
            );
        }
        Err(e) => fail("download", e),
    }
    Ok(())
}

/// Verificação ao vivo usando a sessão do cofre: listagem, subpasta e probe de download.
pub(crate) fn live_data() -> eframe::Result<()> {
    let client = client_or_exit(saved_or_exit());
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "ROOT_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
        }
        Err(e) => fail("root", e),
    }
    match client.list("Animes") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "SUBDIR_OK path={:?} folders={folders} files={}",
                l.path,
                l.files.len() - folders
            );
        }
        Err(e) => eprintln!("FALHOU subdir: {e}"),
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    match client.probe("AniGUI (Downloader Oficial)/AniGUI-v3.4.1.7z") {
        Ok(p) => println!("PROBE_OK total={} partial={}", p.total, p.partial),
        Err(e) => eprintln!("FALHOU probe: {e}"),
    }
    Ok(())
}

/// Smoke de rede sem sessão: contrato publicado e exigência de autenticação.
pub(crate) fn net_check() -> eframe::Result<()> {
    let http = match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("AniGUI/0.1")
        .build()
    {
        Ok(http) => http,
        Err(e) => fail("cliente", e),
    };
    match http
        .get(format!("{}/api/openapi.json", config::nuvem_url()))
        .send()
    {
        Ok(r) => {
            let status = r.status().as_u16();
            let body: Value = r.json().unwrap_or(Value::Null);
            let paths = body["paths"].as_object().map(|p| p.len()).unwrap_or(0);
            println!("OPENAPI status={status} paths={paths}");
        }
        Err(e) => println!("OPENAPI erro={e}"),
    }
    match http
        .get(format!("{}/api/files", config::nuvem_url()))
        .send()
    {
        Ok(r) => println!("FILES_SEM_COOKIE status={}", r.status().as_u16()),
        Err(e) => println!("FILES_SEM_COOKIE erro={e}"),
    }
    Ok(())
}

/// Verificação ao vivo: login PKCE, listagem e busca. Não imprime tokens nem nomes do acervo.
pub(crate) fn live_check() -> eframe::Result<()> {
    use std::io::Write;
    let session = match auth::login_with_opener(|url| {
        println!("AUTH_URL={url}");
        let _ = std::io::stdout().flush();
        Ok(())
    }) {
        Ok(s) => s,
        Err(e) => fail("login", e),
    };
    if let Ok(text) = serde_json::to_string(&session) {
        match vault::save(&text) {
            Ok(()) => println!("VAULT_OK"),
            Err(e) => println!("VAULT_ERRO={e}"),
        }
    }
    let client = client_or_exit(session);
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "LIST_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
        }
        Err(e) => fail("list", e),
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    Ok(())
}

/// Baixa o catálogo de anime e conta as obras.
pub(crate) fn catalog_cmd() -> eframe::Result<()> {
    let mut report = |done: usize, total: usize| println!("CATALOG {done}/{total}");
    match anime_api::fetch(&mut report) {
        Ok(entries) => println!("CATALOG_OK n={}", entries.len()),
        Err(e) => fail("catálogo", e),
    }
    Ok(())
}

/// Baixa o catálogo de mangá e aponta o que está torto nos ids do MyAnimeList.
pub(crate) fn mangas_cmd() -> eframe::Result<()> {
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
        Err(e) => fail("mangás", e),
    }
    Ok(())
}
