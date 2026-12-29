//! Downloads da nuvem que retomam de onde pararam, em sequência ou em partes paralelas.

use crate::cloud::error::{Error, status_error};
use crate::cloud::{Client, parse_content_range_start};
use crate::platform::sync::lock;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;

const MAX_PARALLEL_PARTS: usize = 8;

/// Quanto uma transferência pode ficar sem receber nada. Vale por leitura, e só no `ClientBuilder`:
/// o `timeout` do pedido é um prazo para o arquivo inteiro e mataria download longo.
const IDLE_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 120 });

/// Destinos com download em andamento, e o aviso de que um deles vagou.
static BUSY: LazyLock<(Mutex<HashSet<std::path::PathBuf>>, Condvar)> =
    LazyLock::new(Default::default);

/// Posse de um destino: enquanto existir, nenhuma outra thread mexe nos parciais dele.
struct OwnDest(std::path::PathBuf);

impl Drop for OwnDest {
    fn drop(&mut self) {
        lock(&BUSY.0).remove(&self.0);
        BUSY.1.notify_all();
    }
}

/// Espera a vez no destino. Um download cancelado só para depois da leitura em curso, e até lá o
/// seguinte não pode usar os mesmos parciais. Quem espera também pode ser cancelado.
fn own_dest(
    dest: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<OwnDest, Error> {
    let mut busy = lock(&BUSY.0);
    while !busy.insert(dest.to_owned()) {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        busy = BUSY
            .1
            .wait_timeout(busy, Duration::from_millis(200))
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    Ok(OwnDest(dest.to_owned()))
}

/// Cliente para transferências, que podem durar horas.
fn stream_client() -> Result<reqwest::blocking::Client, Error> {
    Ok(reqwest::blocking::Client::builder()
        .timeout(IDLE_TIMEOUT)
        .user_agent("AniGUI/0.1")
        .build()?)
}

#[derive(Serialize, Deserialize)]
struct PartMeta {
    path: String,
    total: u64,
    chunks: Vec<(u64, u64)>,
}

/// O pedido de download em partes paralelas: o caminho no servidor, onde gravar, em quantas partes,
/// quem acompanha o progresso e as duas bandeiras do trabalho.
#[derive(Clone, Copy)]
pub(crate) struct ParallelSpec<'a> {
    pub(crate) path: &'a str,
    pub(crate) dest: &'a std::path::Path,
    pub(crate) ranges: u32,
    pub(crate) progress: &'a (dyn Fn(u64, u64) + Send + Sync),
    pub(crate) cancel: &'a std::sync::atomic::AtomicBool,
    pub(crate) pause: &'a std::sync::atomic::AtomicBool,
}

/// O que uma parte precisa para baixar: endereço, fatia, o contador do progresso e o que a thread
/// deve gravar. Montada uma vez e compartilhada entre as threads.
struct PartsJob<'a> {
    url: &'a str,
    cookie: &'a str,
    path: &'a str,
    dest: &'a std::path::Path,
    chunks: &'a [(u64, u64)],
    total: u64,
    done: &'a std::sync::atomic::AtomicU64,
    progress: &'a (dyn Fn(u64, u64) + Send + Sync),
    cancel: &'a std::sync::atomic::AtomicBool,
    pause: &'a std::sync::atomic::AtomicBool,
}

/// Fatias do arquivo, uma por parte: no máximo `MAX_PARALLEL_PARTS`, cada uma com pelo menos 4 MB
/// e a última cortada no total.
fn chunks_for(total: u64, ranges: u32) -> Vec<(u64, u64)> {
    let n = ranges.clamp(1, MAX_PARALLEL_PARTS as u32) as u64;
    let chunk = total.div_ceil(n).max(4 * 1024 * 1024);
    let mut chunks = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk).min(total) - 1;
        chunks.push((start, end));
        start = end + 1;
    }
    chunks
}

/// Bytes já gravados nas partes de uma execução anterior, para o progresso começar certo.
fn bytes_on_disk(dest: &std::path::Path, chunks: &[(u64, u64)]) -> u64 {
    let mut have = 0u64;
    for (i, &(s, e)) in chunks.iter().enumerate() {
        let len = std::fs::metadata(part_path(dest, i))
            .map(|m| m.len())
            .unwrap_or(0);
        have += len.min(e - s + 1);
    }
    have
}

/// Baixa todas as fatias em paralelo, uma thread por parte. O primeiro erro é o que volta.
fn fetch_parts(job: &PartsJob) -> Result<(), Error> {
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (i, &(s, e)) in job.chunks.iter().enumerate() {
            handles.push(scope.spawn(move || fetch_part(job, i, s, e)));
        }
        let mut first: Option<Error> = None;
        for handle in handles {
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    first.get_or_insert(e);
                }
                Err(_) => {
                    first.get_or_insert(Error::Body("thread de download falhou".to_owned()));
                }
            }
        }
        match first {
            Some(e) => Err(e),
            None => Ok(()),
        }
    })
}

/// Uma parte: retoma do que já está no `.part`, pede o intervalo por Range, grava até fechar e
/// confere o tamanho. A thread nunca toca no destino final.
fn fetch_part(job: &PartsJob, index: usize, start: u64, end: u64) -> Result<(), Error> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;

    let part = part_path(job.dest, index);
    let len = end - start + 1;
    let have = std::fs::metadata(&part)
        .map(|m| m.len())
        .unwrap_or(0)
        .min(len);
    if have == len {
        return Ok(());
    }
    let from = start + have;
    let mut resp = stream_client()?
        .get(job.url)
        .query(&[("path", job.path)])
        .header(reqwest::header::COOKIE, job.cookie)
        .header(reqwest::header::RANGE, format!("bytes={from}-{end}"))
        .send()?;
    let status = resp.status();
    if status.as_u16() == 200 {
        return Err(Error::RangeIgnored);
    }
    if status.as_u16() != 206 {
        return Err(status_error(resp));
    }
    let cr = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_start)
        .ok_or_else(|| Error::Body("206 sem Content-Range".to_owned()))?;
    if cr != from {
        return Err(Error::Body(format!(
            "range começou em {cr}, esperado {from}"
        )));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)?;
    let mut buf = [0u8; 64 * 1024];
    let mut got = have;
    loop {
        if job.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        wait_pause(job.cancel, job.pause)?;
        let k = resp.read(&mut buf)?;
        if k == 0 {
            break;
        }
        if job.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        file.write_all(&buf[..k])?;
        got += k as u64;
        job.done.fetch_add(k as u64, Ordering::Relaxed);
        (job.progress)(job.done.load(Ordering::Relaxed), job.total);
    }
    file.flush()?;
    if got != len {
        return Err(Error::Body(format!(
            "parte {index} com {got} de {len} bytes"
        )));
    }
    Ok(())
}

/// Junta as partes num `.part.final`, confere o tamanho e troca pelo destino. Só aqui o arquivo
/// final aparece, e as partes só somem depois: se a junção falhar, a próxima tentativa as aproveita.
fn join_parts(dest: &std::path::Path, chunks: &[(u64, u64)], total: u64) -> Result<u64, Error> {
    use std::io::Write;

    let joined = suffix_path(dest, ".part.final");
    {
        let mut out = std::fs::File::create(&joined)?;
        for (i, &(s, e)) in chunks.iter().enumerate() {
            let part = part_path(dest, i);
            let len = std::fs::metadata(&part)?.len();
            if len != e - s + 1 {
                return Err(Error::Body(format!("parte {i} incompleta")));
            }
            let mut input = std::fs::File::open(&part)?;
            std::io::copy(&mut input, &mut out)?;
        }
        out.flush()?;
    }
    if std::fs::metadata(&joined)?.len() != total {
        return Err(Error::Body(
            "arquivo concatenado com tamanho errado".to_owned(),
        ));
    }
    if dest.exists() {
        std::fs::remove_file(dest)?;
    }
    std::fs::rename(&joined, dest)?;
    clear_parallel_parts(dest);
    Ok(total)
}

fn suffix_path(dest: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut os = dest.as_os_str().to_owned();
    os.push(suffix);
    std::path::PathBuf::from(os)
}

fn part_path(dest: &std::path::Path, index: usize) -> std::path::PathBuf {
    suffix_path(dest, &format!(".part.{index}"))
}

fn read_part_meta(dest: &std::path::Path) -> Option<PartMeta> {
    let raw = std::fs::read_to_string(suffix_path(dest, ".part.meta")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Anota de qual arquivo do servidor são os parciais deste destino.
fn write_part_meta(
    dest: &std::path::Path,
    path: &str,
    total: u64,
    chunks: &[(u64, u64)],
) -> Result<(), Error> {
    let meta = PartMeta {
        path: path.to_owned(),
        total,
        chunks: chunks.to_vec(),
    };
    let text = serde_json::to_string(&meta).map_err(|e| Error::Body(e.to_string()))?;
    std::fs::write(suffix_path(dest, ".part.meta"), text)?;
    Ok(())
}

/// Remove parciais incompatíveis ao retomar após mudar `threads` ou trocar de modo.
/// A parte 0 começa sempre no byte 0, então é aproveitada (e truncada se encolheu) quando
/// `path` e `total` batem; partes `1+` só ficam se o intervalo `(start, end)` for idêntico.
fn prepare_parallel_parts(
    dest: &std::path::Path,
    path: &str,
    total: u64,
    chunks: &[(u64, u64)],
) -> Result<(), Error> {
    let _ = std::fs::remove_file(suffix_path(dest, ".part"));
    let _ = std::fs::remove_file(suffix_path(dest, ".part.final"));

    let valid_meta = read_part_meta(dest).filter(|m| m.path == path && m.total == total);
    for (i, &(s, e)) in chunks.iter().enumerate() {
        let part = part_path(dest, i);
        if !part.exists() {
            continue;
        }
        let max_len = e - s + 1;
        let matches = match &valid_meta {
            Some(meta) if i == 0 => {
                if let Ok(m) = std::fs::metadata(&part) {
                    if m.len() > max_len {
                        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&part) {
                            f.set_len(max_len).is_ok()
                        } else {
                            false
                        }
                    } else {
                        true
                    }
                } else {
                    false
                }
            }
            Some(meta) => {
                meta.chunks.get(i) == Some(&(s, e))
                    && std::fs::metadata(&part)
                        .map(|m| m.len() <= max_len)
                        .unwrap_or(false)
            }
            None => false,
        };
        if !matches {
            let _ = std::fs::remove_file(&part);
        }
    }
    for i in chunks.len()..MAX_PARALLEL_PARTS {
        let _ = std::fs::remove_file(part_path(dest, i));
    }

    write_part_meta(dest, path, total, chunks)
}

/// Apaga as partes e a anotação de um download paralelo.
pub(crate) fn clear_parallel_parts(dest: &std::path::Path) {
    for i in 0..MAX_PARALLEL_PARTS {
        let _ = std::fs::remove_file(part_path(dest, i));
    }
    let _ = std::fs::remove_file(suffix_path(dest, ".part.final"));
    let _ = std::fs::remove_file(suffix_path(dest, ".part.meta"));
}

/// Sobrou download pela metade para este destino?
pub(crate) fn has_partial_files(dest: &std::path::Path) -> bool {
    if suffix_path(dest, ".part").exists()
        || suffix_path(dest, ".part.final").exists()
        || suffix_path(dest, ".part.meta").exists()
    {
        return true;
    }
    (0..MAX_PARALLEL_PARTS).any(|i| part_path(dest, i).exists())
}

/// O download pela metade deste destino é do arquivo `remote`?
pub(crate) fn partial_is_from(dest: &std::path::Path, remote: &str) -> bool {
    read_part_meta(dest).is_some_and(|m| m.path == remote)
}

/// Pausa mantendo a conexão aberta; se o servidor derrubar, a próxima tentativa
/// retoma pelo `.part`. `shortcut`: pausa longa pode custar a conexão, aceitável.
fn wait_pause(
    cancel: &std::sync::atomic::AtomicBool,
    pause: &std::sync::atomic::AtomicBool,
) -> Result<(), Error> {
    use std::sync::atomic::Ordering;
    while pause.load(Ordering::Relaxed) {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

impl Client {
    /// Baixa para `dest` com `.part` e retomada sequencial. Sem hash: só tamanho.
    pub(crate) fn download(
        &self,
        path: &str,
        dest: &std::path::Path,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &std::sync::atomic::AtomicBool,
        pause: &std::sync::atomic::AtomicBool,
    ) -> Result<u64, Error> {
        use std::io::{Read, Write};
        use std::sync::atomic::Ordering;

        let total = self.probe(path)?.total;
        let _own = own_dest(dest, cancel)?;
        let part = suffix_path(dest, ".part");
        // Parcial de outro arquivo, ou de uma versão com outro tamanho, não serve para continuar.
        if read_part_meta(dest).is_some_and(|m| m.path != path || m.total != total)
            || std::fs::metadata(&part).is_ok_and(|m| m.len() > total)
        {
            let _ = std::fs::remove_file(&part);
        }
        // Ao trocar de threads > 1 para 1, aproveita `.part.0` se for do mesmo arquivo e limpa sobras.
        if !part.exists()
            && let Some(meta) = read_part_meta(dest)
            && meta.path == path
            && meta.total == total
        {
            let p0 = part_path(dest, 0);
            if std::fs::metadata(&p0)
                .map(|m| m.len() <= total)
                .unwrap_or(false)
            {
                let _ = std::fs::rename(&p0, &part);
            }
        }
        clear_parallel_parts(dest);
        let start = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if start == total && total > 0 {
            std::fs::rename(&part, dest)?;
            progress(total, total);
            return Ok(total);
        }
        write_part_meta(dest, path, total, &[])?;

        let url = format!("{}/api/download", self.base);
        let mut req = stream_client()?
            .get(url)
            .query(&[("path", path)])
            .header(reqwest::header::COOKIE, &self.cookie);
        if start > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={start}-"));
        }
        let mut resp = req.send()?;
        if !resp.status().is_success() {
            return Err(status_error(resp));
        }

        let (mut done, mut file) = if resp.status().as_u16() == 206 {
            let from = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_start)
                .ok_or_else(|| Error::Body("206 sem Content-Range inicial".to_owned()))?;
            if from != start {
                return Err(Error::Body(format!(
                    "range começou em {from}, esperado {start}"
                )));
            }
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part)?;
            (start, f)
        } else {
            // Servidor ignorou o Range: recomeça do zero para não misturar bytes.
            (0, std::fs::File::create(&part)?)
        };

        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            wait_pause(cancel, pause)?;
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        file.flush()?;
        drop(file);
        // O tamanho em disco, e não o contado: outra janela do app pode ter gravado no mesmo parcial.
        let size = std::fs::metadata(&part)?.len();
        if size != total {
            return Err(Error::Body(format!("tamanho final {size} != {total}")));
        }
        std::fs::rename(&part, dest)?;
        clear_parallel_parts(dest);
        Ok(size)
    }

    /// Baixa em `ranges` partes. Com uma parte só, ou quando o servidor ignora `Range`, baixa em
    /// sequência.
    pub(crate) fn download_ranges(&self, job: ParallelSpec) -> Result<u64, Error> {
        if job.ranges > 1 {
            match self.download_parallel(job) {
                // O sequencial limpa as partes, já com a posse do destino.
                Err(Error::RangeIgnored) => {}
                result => return result,
            }
        }
        let mut progress = |done, total| (job.progress)(done, total);
        self.download(job.path, job.dest, &mut progress, job.cancel, job.pause)
    }

    /// Baixa em `ranges` partes paralelas, cada uma em `.part.N`, concatenando no fim.
    /// Retoma pelo tamanho de cada parte; cancelar deixa as partes para a próxima execução.
    fn download_parallel(&self, job: ParallelSpec) -> Result<u64, Error> {
        use std::sync::atomic::{AtomicU64, Ordering};

        let ParallelSpec {
            path,
            dest,
            ranges,
            progress,
            cancel,
            pause,
        } = job;

        let total = self.probe(path)?.total;
        if total == 0 {
            return Err(Error::Body("arquivo vazio".to_owned()));
        }
        let chunks = chunks_for(total, ranges);
        let _own = own_dest(dest, cancel)?;
        prepare_parallel_parts(dest, path, total, &chunks)?;

        // O progresso começa no que já estava no disco, senão a barra volta para zero ao retomar.
        let done = AtomicU64::new(bytes_on_disk(dest, &chunks));
        progress(done.load(Ordering::Relaxed), total);

        let job = PartsJob {
            url: &format!("{}/api/download", self.base),
            cookie: self.cookie.as_str(),
            path,
            dest,
            chunks: &chunks,
            total,
            done: &done,
            progress,
            cancel,
            pause,
        };
        fetch_parts(&job)?;
        join_parts(dest, &chunks, total)
    }
}

#[cfg(test)]
mod tests;
