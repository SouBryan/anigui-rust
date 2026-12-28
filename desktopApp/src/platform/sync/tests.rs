use super::*;

#[test]
fn o_cadeado_sobrevive_a_um_panico_de_outra_thread() {
    let valor = std::sync::Arc::new(Mutex::new(7));
    let outro = valor.clone();
    let _ = std::thread::spawn(move || {
        let _guarda = outro.lock().unwrap();
        panic!("de propósito, para envenenar o cadeado");
    })
    .join();
    assert!(valor.is_poisoned());
    assert_eq!(*lock(&valor), 7);
}
