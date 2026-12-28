use super::*;

#[test]
fn volume_por_setas_segue_o_spec_e_para_nas_pontas() {
    assert_eq!(VOLUME_TAP, 5.0);
    assert_eq!(VOLUME_HOLD, 10.0);
    assert_eq!(volume_after(50.0, VOLUME_TAP), 55.0);
    assert_eq!(volume_after(100.0, VOLUME_TAP), 100.0);
    assert_eq!(volume_after(3.0, -VOLUME_HOLD), 0.0);
}

#[test]
fn setas_de_volume_5_no_toque_e_10_segurando() {
    let mut k = VolumeKeys::default();
    // Toque: 5% e solta.
    assert_eq!(k.step(1.0, true, 10.0, 70.0), Some(75.0));
    assert_eq!(k.step(0.0, false, 10.1, 75.0), None);
    assert_eq!(k.pressed_at, 0.0);
    // Segurando: nada até 1 s; depois 10% a cada 0,25 s.
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(-1.0, true, 20.0, 70.0), Some(65.0));
    assert_eq!(k.step(0.0, true, 20.9, 65.0), None);
    assert_eq!(k.step(0.0, true, 21.0, 65.0), Some(55.0));
    assert_eq!(k.step(0.0, true, 21.2, 55.0), None);
    assert_eq!(k.step(0.0, true, 21.25, 55.0), Some(45.0));
    // Na ponta, o volume para em 0 e em 100.
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(-1.0, true, 30.0, 2.0), Some(0.0));
    let mut k = VolumeKeys::default();
    assert_eq!(k.step(1.0, true, 30.0, 99.0), Some(100.0));
}
