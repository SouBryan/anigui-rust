use super::*;

#[test]
fn o_chip_do_perfil_para_de_crescer_no_teto_do_nome() {
    assert_eq!(profile_pill_width(30.0), 74.0);
    assert_eq!(profile_pill_width(200.0), 44.0 + PROFILE_NAME_W);
}
