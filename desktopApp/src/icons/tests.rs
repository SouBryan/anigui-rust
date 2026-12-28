
/// Amostra da máscara no ponto `(x, y)` do viewBox 172 do SVG oficial.
fn amostra(x: f32, y: f32) -> eframe::egui::Color32 {
    let img = anilist_mask();
    let px = ((x / ANILIST_BOX) * ANILIST_PX as f32) as usize;
    let py = ((y / ANILIST_BOX) * ANILIST_PX as f32) as usize;
    img.pixels[py * ANILIST_PX + px]
}

#[test]
fn a_marca_do_anilist_preenche_a_letra_e_deixa_o_vazado() {
    // Perna esquerda do "A" e a ponta da faixa azul: cheias.
    assert!(amostra(32.0, 130.0).a() > 200, "perna do A");
    assert!(amostra(150.0, 120.0).a() > 200, "faixa");
    // Triângulo de dentro do "A": vazado.
    assert_eq!(amostra(67.8, 87.4).a(), 0, "o vazado do A");
    // Canto de fora: nada.
    assert_eq!(amostra(4.0, 4.0).a(), 0);
}
use super::*;

#[test]
fn parses_compact_numbers_and_arcs() {
    let p = path("M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z");
    assert_eq!(p.len(), 1);
    assert!(p[0].len() > 20);
    assert!((p[0][0].x - 17.5).abs() < 0.01);
    assert!((p[0][0].y - 19.0).abs() < 0.01);
}

#[test]
fn parses_heart_with_cubic_and_compact_float() {
    let p = path(
        "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
    );
    assert_eq!(p.len(), 1);
    assert!(p[0].len() > 40);
}

#[test]
fn parses_packed_arc_flags() {
    let p = path("M9 9.5a3 2.5 0 016 0c0 2-2 2-3 3.5");
    assert!(
        p.iter()
            .flatten()
            .all(|q| q.x.is_finite() && q.y.is_finite())
    );
    assert!(p.iter().flatten().all(|q| q.x > -2.0 && q.x < 26.0));
}

#[test]
fn folder_stays_in_viewbox() {
    let p = path(
        "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
    );
    let pts: Vec<_> = p.iter().flatten().collect();
    let minx = pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    let maxx = pts.iter().map(|q| q.x).fold(f32::MIN, f32::max);
    let miny = pts.iter().map(|q| q.y).fold(f32::MAX, f32::min);
    let maxy = pts.iter().map(|q| q.y).fold(f32::MIN, f32::max);
    println!("folder bounds: {minx} {maxx} {miny} {maxy}");
    assert!(minx > 1.0 && maxx < 23.0 && miny > 2.0 && maxy < 21.0);
}
#[test]
fn arco_degenerado_devolve_so_o_destino() {
    let fim = pos2(10.0, 0.0);
    let seg = |rx, ry| ArcSeg {
        from: pos2(0.0, 0.0),
        to: fim,
        rx,
        ry,
        phi: 0.0,
        large: false,
        sweep: true,
    };
    assert_eq!(arc(seg(0.0, 5.0)), vec![fim]);
    assert_eq!(arc(seg(5.0, 0.0)), vec![fim]);
}

#[test]
fn arco_valido_sai_do_ponto_inicial_e_chega_no_final() {
    // 24 amostras: o ponto de partida não entra (quem chama já está nele) e o final entra.
    let (inicio, fim) = (pos2(0.0, 0.0), pos2(10.0, 0.0));
    let pts = arc(ArcSeg {
        from: inicio,
        to: fim,
        rx: 5.0,
        ry: 5.0,
        phi: 0.0,
        large: false,
        sweep: true,
    });
    assert_eq!(pts.len(), 24);
    assert!(pts.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
    let primeiro = pts[0];
    let ultimo = *pts.last().unwrap();
    assert!(
        (primeiro.x - inicio.x).abs() < 1.0 && (primeiro.y - inicio.y).abs() < 1.0,
        "a primeira amostra fica colada no ponto de partida: {primeiro:?}"
    );
    assert!(
        (ultimo.x - fim.x).abs() < 1e-3 && (ultimo.y - fim.y).abs() < 1e-3,
        "a última amostra é o ponto pedido: {ultimo:?}"
    );
    // Semicírculo de raio 5 entre (0,0) e (10,0): o meio do arco fica a 5 px do eixo.
    assert!(pts.iter().any(|q| q.y.abs() > 4.9));
}
