use super::*;
use crate::downloads::queue::enqueue_plan_files;

#[test]
fn o_formato_da_fila_em_disco_nao_muda() {
    let texto =
        r#"[{"name":"ep.mkv","remote":"Animes/ep.mkv","dest":"/d/ep.mkv","done":3,"total":9}]"#;
    let itens: Vec<QueueItem> = serde_json::from_str(texto).unwrap();
    assert_eq!(serde_json::to_string(&itens).unwrap(), texto);
}

#[test]
fn folder_plan_and_loaded_queue_avoid_destination_collisions() {
    let dir = std::env::temp_dir().join(format!("anigui-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let base = dir.join("OVA");
    std::fs::create_dir_all(&base).unwrap();

    let mut jobs = Vec::new();
    enqueue_plan_files(
        &mut jobs,
        &dir,
        Layout::Flat,
        "Animes/OVA",
        vec![("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100)],
    );
    enqueue_plan_files(
        &mut jobs,
        &dir,
        Layout::Flat,
        "Animes/OVA",
        vec![
            ("Animes/OVA/01.mkv".into(), "01.mkv".into(), 100),
            ("Desenhos/OVA/01.mkv".into(), "01.mkv".into(), 100),
        ],
    );
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].dest, base.join("01.mkv"));
    assert_eq!(jobs[1].dest, base.join("01 (1).mkv"));

    let loaded = dedup_loaded_queue(
        &dir,
        Layout::Anime,
        vec![
            QueueItem {
                name: "01.mkv".into(),
                remote: "A/OVA/01.mkv".into(),
                dest: "/outro/01.mkv".into(),
                done: 0,
                total: 10,
            },
            QueueItem {
                name: "01.mkv".into(),
                remote: "B/OVA/01.mkv".into(),
                dest: "/outro/01.mkv".into(),
                done: 0,
                total: 10,
            },
        ],
    );
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].dest, base.join("01.mkv"));
    assert_eq!(loaded[1].dest, base.join("01 (1).mkv"));

    let _ = std::fs::remove_dir_all(&dir);
}
