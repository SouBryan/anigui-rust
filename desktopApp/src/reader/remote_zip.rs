//! Zip da nuvem lido por trechos, sem baixar o arquivo inteiro.

use crate::cloud;

/// Arquivo remoto lido por `Range`, com um bloco em cache. É o que permite abrir um `.zip` de 900 MB
/// pagando só o diretório central (listar) e o trecho do capítulo escolhido (extrair).
pub(crate) struct RemoteZip<'a> {
    client: &'a cloud::Client,
    remote: String,
    pub(crate) len: u64,
    pos: u64,
    block: std::sync::Arc<Vec<u8>>,
    block_start: u64,
    /// Fechar o leitor no meio de uma página não precisa esperar o resto dos blocos descer.
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
    /// Onde o bloco do fim fica guardado entre as páginas do capítulo.
    tail: Option<&'a RemoteTail>,
    /// A nuvem recusou o Cookie (401) na última leitura.
    unauthorized: bool,
}

impl<'a> RemoteZip<'a> {
    /// Abre o zip remoto; falha se o servidor não aceita `Range`.
    pub(crate) fn open(
        client: &'a cloud::Client,
        remote: String,
        cancel: Option<&'a std::sync::atomic::AtomicBool>,
        tail: Option<&'a RemoteTail>,
    ) -> Result<Self, String> {
        let probe = client.probe(&remote).map_err(|e| e.to_string())?;
        if !probe.partial || probe.total == 0 {
            return Err("servidor não aceita Range".to_owned());
        }
        Ok(Self::with_len(client, remote, probe.total, cancel, tail))
    }

    /// Mesmo leitor com o tamanho já sabido: cada página seguinte economiza um `probe`.
    pub(crate) fn with_len(
        client: &'a cloud::Client,
        remote: String,
        len: u64,
        cancel: Option<&'a std::sync::atomic::AtomicBool>,
        tail: Option<&'a RemoteTail>,
    ) -> Self {
        Self {
            client,
            remote,
            len,
            pos: 0,
            block: std::sync::Arc::new(Vec::new()),
            block_start: 0,
            cancel,
            tail,
            unauthorized: false,
        }
    }

    /// A leitura falhou porque a nuvem recusou o Cookie, e não por rede ou arquivo ruim.
    pub(crate) fn unauthorized(&self) -> bool {
        self.unauthorized
    }

    /// Busca o bloco que cobre `pos` (e pelo menos `want` bytes), sem passar do fim do arquivo.
    fn fill(&mut self, want: usize) -> std::io::Result<()> {
        if self
            .cancel
            .is_some_and(|cancel| cancel.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(std::io::Error::other("leitura cancelada"));
        }
        let start = self.pos - self.pos % REMOTE_BLOCK;
        // O bloco do fim é sempre o mesmo: depois da primeira leitura, vem da semente em vez da rede.
        let tail = start == tail_start(self.len);
        if tail && let Some(guardado) = self.tail.and_then(|tail| tail.get()) {
            self.block = std::sync::Arc::clone(guardado);
            self.block_start = start;
            return Ok(());
        }
        let span = REMOTE_BLOCK.max(want as u64);
        let end = (start + span - 1).min(self.len.saturating_sub(1));
        let read = self.client.range(&self.remote, start, end);
        self.unauthorized = matches!(read, Err(cloud::Error::Status { status: 401, .. }));
        let block = std::sync::Arc::new(read.map_err(|e| std::io::Error::other(e.to_string()))?);
        if tail && let Some(semente) = self.tail {
            let _ = semente.set(std::sync::Arc::clone(&block));
        }
        self.block = block;
        self.block_start = start;
        Ok(())
    }
}

impl std::io::Read for RemoteZip<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let inside =
            self.pos >= self.block_start && (self.pos - self.block_start) < self.block.len() as u64;
        if !inside {
            self.fill(buf.len())?;
        }
        let rel = (self.pos - self.block_start) as usize;
        let n = buf.len().min(self.block.len() - rel);
        buf[..n].copy_from_slice(&self.block[rel..rel + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl std::io::Seek for RemoteZip<'_> {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        use std::io::SeekFrom;
        let pos = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.len as i64 + n,
            SeekFrom::Current(n) => self.pos as i64 + n,
        };
        if pos < 0 {
            return Err(std::io::Error::other("seek negativo"));
        }
        self.pos = pos as u64;
        Ok(self.pos)
    }
}

/// Bloco do fim do arquivo, que é o mesmo em toda página: o zip relê o diretório central cada vez que
/// abre, e guardá-lo aqui economiza uma requisição por página. Preenchido pela primeira leitura.
pub(crate) type RemoteTail = std::sync::OnceLock<std::sync::Arc<Vec<u8>>>;

const REMOTE_BLOCK: u64 = 256 * 1024;

/// Início do último bloco do arquivo, onde fica o fim do diretório central.
fn tail_start(len: u64) -> u64 {
    len.saturating_sub(1) / REMOTE_BLOCK * REMOTE_BLOCK
}

#[cfg(test)]
mod tests;
