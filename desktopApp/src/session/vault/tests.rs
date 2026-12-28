use super::*;

#[test]
fn seals_and_opens() {
    let key = [7u8; 32];
    let blob = seal(&key, br#"{"access_token":"x"}"#);
    assert_eq!(
        open(&key, &blob).as_deref(),
        Some(r#"{"access_token":"x"}"#)
    );
}

#[test]
fn wrong_key_or_truncated_fails() {
    let blob = seal(&[1u8; 32], b"segredo");
    assert!(open(&[2u8; 32], &blob).is_none());
    assert!(open(&[1u8; 32], &blob[..5]).is_none());
}

#[test]
fn nonce_is_random_per_save() {
    let key = [1u8; 32];
    assert_ne!(seal(&key, b"a"), seal(&key, b"a"));
}

#[test]
fn so_a_falta_da_chave_autoriza_criar_outra() {
    assert_eq!(saved_key(Err(keyring::Error::NoEntry)), Ok(None));
    assert_eq!(
        saved_key(Ok(STANDARD.encode([7u8; 32]))),
        Ok(Some([7u8; 32]))
    );
    assert!(
        saved_key(Err(keyring::Error::NoStorageAccess("trancado".into()))).is_err(),
        "cofre fora do ar não é cofre vazio"
    );
    assert!(
        saved_key(Ok(STANDARD.encode([7u8; 16]))).is_err(),
        "chave estragada não é trocada em silêncio"
    );
    assert!(saved_key(Ok("não é base64".to_owned())).is_err());
}
