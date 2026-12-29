//! Da sessão salva ao cliente da nuvem, renovando o token uma vez só.

use crate::cloud;
use crate::platform::clock;
use crate::session::{auth, vault};
use serde_json::Value;

/// Falha ao entrar no acervo. `Session` é token recusado: limpar o vault e pedir login de novo,
/// porque repetir com a mesma sessão salva dá sempre o mesmo erro (o usuário ficava preso no
/// "Tentar de novo"). `Unauthorized` é o 401 da nuvem, que o cofre talvez já tenha resolvido. O
/// resto (rede, servidor fora) aceita retry.
pub(crate) enum Failure {
    Session(String),
    Unauthorized(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Session(e) | Failure::Unauthorized(e) | Failure::Other(e) => f.write_str(e),
        }
    }
}

impl From<cloud::Error> for Failure {
    fn from(e: cloud::Error) -> Self {
        let text = e.to_string();
        match e {
            cloud::Error::Status { status: 401, .. } => Failure::Unauthorized(text),
            _ => Failure::Other(text),
        }
    }
}

impl From<Failure> for String {
    fn from(f: Failure) -> String {
        f.to_string()
    }
}

/// Sessão guardada no cofre, se houver.
pub(crate) fn load_saved() -> Result<Option<Value>, String> {
    let Some(raw) = vault::load()? else {
        return Ok(None);
    };
    let session: Value =
        serde_json::from_str(&raw).map_err(|e| format!("sessão salva inválida: {e}"))?;
    Ok(Some(session))
}

/// Grava a sessão no cofre. Falhar em silêncio aqui perde o refresh token novo para sempre: o
/// antigo já foi girado e não vale mais.
pub(crate) fn save_session(session: &Value) {
    report_save(vault::save(&session.to_string()));
}

fn report_save(gravado: Result<(), String>) {
    if let Err(e) = gravado {
        eprintln!("sessão não gravada no cofre: {e}");
    }
}

/// O cofre ainda é da conta que renovou? Vazio, a pessoa saiu; com outra conta, ela trocou. Cofre que
/// não deu para ler não prova nenhum dos dois, e desistir perderia o refresh token novo.
fn still_owner(saved: Result<Option<String>, String>, session: &Value) -> bool {
    match saved {
        Ok(None) => false,
        Ok(Some(raw)) => serde_json::from_str::<Value>(&raw)
            .map_or(true, |saved| saved["user"]["id"] == session["user"]["id"]),
        Err(_) => true,
    }
}

/// Uma renovação por vez. A API gira o refresh token a cada renovação (ver API-ANITSU.md): duas
/// threads gastando o mesmo token fazem a segunda ser recusada, e a recusa derrubava a sessão.
/// `ja_renovada` diz se o cofre já tem uma sessão melhor, checado dentro do cadeado: quem chega
/// depois não gasta o token de novo, só usa o resultado de quem renovou.
fn refresh_once<F, G>(session: &Value, ja_renovada: G, fetch: F) -> Result<Value, auth::Error>
where
    G: Fn(&Value) -> Option<Value>,
    F: FnOnce(&Value) -> Result<Value, auth::Error>,
{
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(fresher) = ja_renovada(session) {
        return Ok(fresher);
    }
    fetch(session)
}

/// Renova a sessão e grava a nova, uma renovação por vez.
pub(crate) fn refresh_shared(session: &Value) -> Result<Value, auth::Error> {
    // As capturas do README rodam com uma cópia do cofre: renovar ali giraria o token de verdade e
    // derrubaria a sessão de quem está logado.
    if std::env::var_os("ANIGUI_NO_REFRESH").is_some() {
        return Ok(session.clone());
    }
    let fresh = refresh_once(session, fresher_saved, |atual| match auth::refresh(atual) {
        Ok(fresh) => Ok(fresh),
        // A recusa pode ser o token girado por outra instância entre a checagem e a chamada.
        Err(e) => match fresher_saved(atual) {
            Some(fresher) => Ok(fresher),
            None => Err(e),
        },
    })?;
    report_save(vault::save_if(&fresh.to_string(), |saved| {
        still_owner(saved, &fresh)
    }));
    Ok(fresh)
}

/// Sessão do cofre que já vale mais que esta: outra thread ou instância renovou enquanto esta
/// esperava, e gastar o mesmo refresh token de novo só queimaria a sessão.
pub(crate) fn fresher_saved(current: &Value) -> Option<Value> {
    let saved = load_saved().ok().flatten()?;
    is_fresher(current, &saved, clock::now()).then_some(saved)
}

/// O cofre guarda uma sessão de outra geração, e ela ainda vale?
fn is_fresher(current: &Value, saved: &Value, now: i64) -> bool {
    saved["access_token"].as_str().is_some()
        && saved["access_token"] != current["access_token"]
        && !auth::needs_refresh(saved, now)
}

/// Cliente da nuvem para a sessão, renovando antes se precisar.
pub(crate) fn session_client(session: Value) -> Result<(Value, cloud::Client), Failure> {
    let session = if auth::needs_refresh(&session, clock::now()) {
        if session["refresh_token"].as_str().is_none() {
            return Err(Failure::Session(
                "sessão salva sem refresh_token".to_owned(),
            ));
        }
        refresh_shared(&session).map_err(|e| {
            if e.is_auth() {
                Failure::Session(e.to_string())
            } else {
                Failure::Other(e.to_string())
            }
        })?
    } else {
        session
    };
    let cookie = auth::cookie_from_session(&session).map_err(|e| Failure::Other(e.to_string()))?;
    let client = cloud::Client::new(cloud::default_base(), &cookie)
        .map_err(|e| Failure::Other(e.to_string()))?;
    Ok((session, client))
}

#[cfg(test)]
mod tests;
