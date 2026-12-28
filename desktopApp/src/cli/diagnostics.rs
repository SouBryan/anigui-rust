//! Comandos que testam sessão, nuvem e downloads sem abrir a janela.

use crate::cloud::download::ParallelSpec;
use crate::session::client::{load_saved, refresh_shared, session_client};
use crate::session::{auth, vault};
use crate::{cloud, config};
use serde_json::Value;

pub(crate) fn refresh_cmd() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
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
        Err(e) => {
            eprintln!("FALHOU refresh: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn session_or_exit() -> (Value, cloud::Client) {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    }
}

pub(crate) fn find_cmd(q: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
    match client.search(&q) {
        Ok(s) => {
            for r in s.results {
                println!("{}\t{}\t{}", r.kind, r.name, r.path);
            }
        }
        Err(e) => {
            eprintln!("FALHOU busca: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

pub(crate) fn ls_cmd(path: String) -> eframe::Result<()> {
    let (_, client) = session_or_exit();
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
        Err(e) => {
            eprintln!("FALHOU listagem: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

pub(crate) fn dl_cmd(
    path: String,
    resume: bool,
    stop_at: Option<u64>,
    ranges: u32,
) -> eframe::Result<()> {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    let (_, client) = session_or_exit();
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
    let mut report = |done: u64, total: u64| {
        done_now.store(done, Ordering::Relaxed);
        if let Some(limit) = stop_at {
            if done >= limit {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let pct = if total == 0 { 0 } else { done * 100 / total };
        if pct >= pct_last.load(Ordering::Relaxed) + 5 {
            pct_last.store(pct, Ordering::Relaxed);
            println!("{pct}% {done}/{total}");
        }
    };
    let started = std::time::Instant::now();
    let pause = AtomicBool::new(false);
    let mut result: Result<u64, cloud::Error>;
    if ranges > 1 {
        let cb: &(dyn Fn(u64, u64) + Send + Sync) = &report;
        result = client.download_parallel(ParallelSpec {
            path: &path,
            dest: &dest,
            ranges,
            progress: cb,
            cancel: &cancel,
            pause: &pause,
        });
        if matches!(result, Err(cloud::Error::RangeIgnored)) {
            cloud::clear_parallel_parts(&dest);
            result = client.download(&path, &dest, &mut report, &cancel, &pause);
        }
    } else {
        result = client.download(&path, &dest, &mut report, &cancel, &pause);
    }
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
        Err(e) => {
            eprintln!("FALHOU download: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

/// Verificação ao vivo usando a sessão do cofre: listagem, subpasta e probe de download.
pub(crate) fn live_data() -> eframe::Result<()> {
    let Some(session) = (match load_saved() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU cofre: {e}");
            std::process::exit(1);
        }
    }) else {
        eprintln!("FALHOU: sem sessão no cofre");
        std::process::exit(1);
    };
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "ROOT_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
        }
        Err(e) => {
            eprintln!("FALHOU root: {e}");
            std::process::exit(1);
        }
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
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("AniGUI/0.1")
        .build()
        .expect("cliente");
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
        Err(e) => {
            eprintln!("FALHOU login: {e}");
            std::process::exit(1);
        }
    };
    if let Ok(text) = serde_json::to_string(&session) {
        match vault::save(&text) {
            Ok(()) => println!("VAULT_OK"),
            Err(e) => println!("VAULT_ERRO={e}"),
        }
    }
    let (_, client) = match session_client(session) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("FALHOU sessão: {e}");
            std::process::exit(1);
        }
    };
    match client.list("") {
        Ok(l) => {
            let folders = l.files.iter().filter(|f| f.is_directory).count();
            println!(
                "LIST_OK folders={folders} files={} path={:?}",
                l.files.len() - folders,
                l.path
            );
        }
        Err(e) => {
            eprintln!("FALHOU list: {e}");
            std::process::exit(1);
        }
    }
    match client.search("Naruto") {
        Ok(s) => println!("SEARCH_OK results={}", s.results.len()),
        Err(e) => eprintln!("FALHOU search: {e}"),
    }
    Ok(())
}
