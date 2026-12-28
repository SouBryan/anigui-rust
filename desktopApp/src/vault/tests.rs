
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
