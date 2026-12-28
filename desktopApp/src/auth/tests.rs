
use super::*;

#[test]
fn login_espera_o_retorno_do_navegador_que_demora_a_chegar() {
    use std::io::{Read, Write};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let browser = std::thread::spawn(move || {
        let mut client = std::net::TcpStream::connect(addr).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        client
            .write_all(b"GET /auth/callback?code=abc HTTP/1.1\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();
        resp
    });

    assert!(matches!(wait_for_code(&listener).as_deref(), Ok("abc")));
    assert!(browser.join().unwrap().contains("200 OK"));
}

#[test]
fn pkce_known_vector() {
    assert_eq!(
        challenge_for("test"),
        "n4bQgYhMfWWaL-qgxVrQFaO_TxsrC4Is0V1sFbDwCgg"
    );
    let (v, c) = pkce_pair();
    assert_eq!(v.len(), 64);
    assert_eq!(c, challenge_for(&v));
}

#[test]
fn authorize_url_encodes_redirect() {
    let url = authorize_url("abc");
    assert!(url.contains("provider=discord"));
    assert!(url.contains("code_challenge_method=s256"));
    assert!(url.contains("redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fauth%2Fcallback"));
}

#[test]
fn cookie_roundtrip_and_chunking() {
    let session = json!({
        "access_token": "a".repeat(5000),
        "refresh_token": "r1",
        "token_type": "bearer",
        "expires_at": 1_900_000_000i64,
        "user": {"id": "u", "email": null}
    });
    let cookie = cookie_from_session(&session).unwrap();
    assert!(cookie.starts_with("sb-auth-auth-token.0="));
    assert!(cookie.contains("; sb-auth-auth-token.1="));
    let back = session_from_cookie(&cookie).unwrap();
    assert_eq!(back["access_token"], session["access_token"]);
    assert_eq!(back["user"]["id"], "u");
}

#[test]
fn expiry_and_merge() {
    let old = json!({
        "access_token": "a1",
        "refresh_token": "r1",
        "expires_at": 100i64,
        "user": {"id": "u"}
    });
    assert!(needs_refresh(&old, 0));
    assert!(!needs_refresh(&old, -50));
    let new = json!({"access_token": "a2", "refresh_token": "r2", "expires_in": 3600});
    let merged = merge_refresh(&old, new);
    let merged = normalize(merged).unwrap();
    assert_eq!(merged["access_token"], "a2");
    assert_eq!(merged["refresh_token"], "r2");
    assert_eq!(merged["user"]["id"], "u");
    assert!(merged["expires_at"].as_i64().unwrap() > now());
    assert!(!needs_refresh(&merged, now()));
}

#[test]
fn recusa_de_token_nao_pede_retry() {
    // Só token recusado tira o usuário do app; erro de rede/tempo aceita "tentar de novo".
    assert!(Error::Denied("Invalid Refresh Token".to_owned()).is_auth());
    assert!(!Error::Net("timed out".to_owned()).is_auth());
    assert!(!Error::Shape("sem access_token".to_owned()).is_auth());
}

#[test]
fn rejects_session_without_tokens() {
    assert!(normalize(json!({"user": {}})).is_err());
    assert!(normalize(json!({"access_token": "a", "refresh_token": "r"})).is_ok());
}
#[test]
fn renovar_sem_sessao_nao_abre_renovacao() {
    let ctx = egui::Context::default();
    let mut st = SessionState::default();
    st.refresh(&ctx);
    assert!(st.rx.is_none(), "sem sessão não há o que renovar");
    assert_eq!(st.retry_at, 0.0, "e não começa a espera de 30 s");
}

#[test]
fn renovar_respeita_a_espera_entre_tentativas() {
    let ctx = egui::Context::default();
    let mut st = SessionState {
        value: Some(json!({"access_token": "a"})),
        ..Default::default()
    };
    st.retry_at = ctx.input(|i| i.time) + 30.0;
    st.refresh(&ctx);
    assert!(st.rx.is_none(), "a espera vale mesmo com sessão na mão");
}

#[test]
fn renovar_nao_abre_uma_segunda_enquanto_a_primeira_roda() {
    let ctx = egui::Context::default();
    let (_tx, rx) = std::sync::mpsc::channel();
    let mut st = SessionState {
        value: Some(json!({"access_token": "a"})),
        rx: Some(rx),
        ..Default::default()
    };
    st.refresh(&ctx);
    assert!(st.rx.is_some());
    assert_eq!(
        st.retry_at, 0.0,
        "não reinicia a espera por cima de uma renovação em curso"
    );
}
