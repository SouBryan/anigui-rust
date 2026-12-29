//! Cofre da sessão: AES-256-GCM em arquivo, chave no cofre do SO (Credential Manager/Keychain/Secret Service).

use crate::platform::paths::data_dir;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rand::RngCore;
use std::path::PathBuf;
use std::sync::Mutex;

const SERVICE: &str = "AniGUI";
const USER: &str = "session-key";

/// Uma gravação por vez: o cofre é escrito pelo login, pela navegação e pelo proxy, cada um na
/// sua thread, e dois temporários iguais poderiam se misturar no arquivo final.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// Guarda a sessão cifrada.
pub(crate) fn save(json: &str) -> Result<(), String> {
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    write(json)
}

/// Guarda a sessão só se `keep` aceitar o que o cofre tem agora. Quem renovou em segundo plano não
/// sabe se a conta saiu no meio, e o cadeado impede que ela saia entre a conferência e a gravação.
pub(crate) fn save_if(
    json: &str,
    keep: impl FnOnce(Result<Option<String>, String>) -> bool,
) -> Result<(), String> {
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if keep(load()) { write(json) } else { Ok(()) }
}

fn write(json: &str) -> Result<(), String> {
    let key = key()?;
    let blob = seal(&key, json.as_bytes());
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    // Temporário com o pid: duas instâncias do app (o cadeado é só deste processo) não
    // escrevem no mesmo arquivo, e o rename de cada uma publica um conteúdo inteiro.
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, blob).map_err(|e| format!("gravar cofre: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("publicar cofre: {e}"))?;
    Ok(())
}

/// Lê a sessão guardada. Sem a chave deste computador (pasta portátil trazida de outro, ou logout
/// feito por outra instalação) não há sessão: a pessoa entra de novo.
pub(crate) fn load() -> Result<Option<String>, String> {
    let path = file();
    let blob = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("ler cofre: {e}")),
    };
    Ok(existing_key(&entry()?)?.and_then(|key| open(&key, &blob)))
}

/// Apaga a sessão guardada e a chave dela: chave estragada também sai, e o próximo login cria outra.
pub(crate) fn clear() {
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(entry) = keyring::Entry::new(SERVICE, USER) {
        let _ = entry.delete_credential();
    }
    let _ = std::fs::remove_file(file());
}

fn file() -> PathBuf {
    data_dir().join("session.bin")
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, USER).map_err(|e| format!("cofre do SO: {e}"))
}

fn existing_key(entry: &keyring::Entry) -> Result<Option<[u8; 32]>, String> {
    saved_key(entry.get_password())
}

/// A chave do cofre, criada na primeira gravação.
fn key() -> Result<[u8; 32], String> {
    let entry = entry()?;
    if let Some(key) = existing_key(&entry)? {
        return Ok(key);
    }
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    entry
        .set_password(&STANDARD.encode(key))
        .map_err(|e| format!("gravar chave no cofre: {e}"))?;
    Ok(key)
}

/// Chave que o cofre do SO devolveu. `None` só quando ela não existe: gerar outra por cima de uma falha
/// de leitura deixaria a sessão gravada ilegível.
fn saved_key(read: Result<String, keyring::Error>) -> Result<Option<[u8; 32]>, String> {
    let text = match read {
        Ok(text) => text,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(format!("ler chave no cofre: {e}")),
    };
    STANDARD
        .decode(text)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .map(Some)
        .ok_or_else(|| "chave inválida no cofre".to_owned())
}

fn seal(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256Gcm::new_from_slice(key).expect("chave de 32 bytes");
    let mut nonce = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), plain)
        .expect("AES-GCM");
    let mut out = Vec::with_capacity(12 + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

pub(crate) fn open(key: &[u8; 32], blob: &[u8]) -> Option<String> {
    if blob.len() <= 12 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let pt = cipher
        .decrypt(Nonce::from_slice(&blob[..12]), &blob[12..])
        .ok()?;
    String::from_utf8(pt).ok()
}

#[cfg(test)]
mod tests;
