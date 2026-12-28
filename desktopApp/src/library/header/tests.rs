use super::*;

#[test]
fn os_dois_botoes_de_visao_ficam_lado_a_lado_dentro_do_container() {
    let caixa = Rect::from_min_size(pos2(10.0, 20.0), vec2(76.0, 40.0));
    let (grade, lista) = view_toggle_buttons(caixa);
    assert_eq!(
        grade.min,
        pos2(14.0, 24.0),
        "4 px de respiro dentro do container"
    );
    assert_eq!(grade.size(), vec2(32.0, 32.0));
    assert_eq!(lista.left(), grade.right() + 4.0);
    assert!(caixa.contains_rect(grade) && caixa.contains_rect(lista));
}
