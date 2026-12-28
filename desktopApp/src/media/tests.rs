
use super::*;

#[test]
fn numero_do_nome_ordena_ep_2_antes_de_ep_10() {
    // take_number é o que natural_cmp usa para comparar 2 com 10.
    let mut it = "123abc".chars().peekable();
    assert_eq!(take_number(&mut it), 123);
    let mut sem_digito = "abc".chars().peekable();
    assert_eq!(take_number(&mut sem_digito), 0);
    // 40 dígitos saturam em vez de estourar o u64.
    let enorme = "9".repeat(40);
    let mut it = enorme.chars().peekable();
    assert_eq!(take_number(&mut it), u64::MAX);
}
