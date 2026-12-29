use super::*;
use crate::ui::format::format_speed;

#[test]
fn o_fim_do_job_separa_pronto_cancelado_e_erro() {
    let novo = |nome: &str| {
        let mut job = new_job(nome.to_owned(), nome.to_owned(), nome.into(), 10);
        job.started = true;
        job
    };
    let mut jobs = vec![novo("a"), novo("b"), novo("c")];
    let ids: Vec<u64> = jobs.iter().map(|j| j.id).collect();
    jobs[1]
        .pause
        .store(true, std::sync::atomic::Ordering::Relaxed);

    finish_job(&mut jobs, ids[0], Ok(()));
    finish_job(&mut jobs, ids[1], Err(cloud::Error::Cancelled.into()));
    finish_job(
        &mut jobs,
        ids[2],
        Err(JobError::Failed("HTTP 500".to_owned())),
    );

    assert!(jobs.iter().all(|j| !j.started && !j.is_active()));
    assert!(jobs[0].finished);
    assert_eq!(jobs[0].done, jobs[0].total);
    assert!(jobs[1].cancelled);
    assert!(jobs[1].error.is_none());
    assert!(!jobs[1].pause.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(jobs[2].error.as_deref(), Some("HTTP 500"));
}

#[test]
fn seasons_sharing_the_anime_folder_do_not_skip_same_name_episodes() {
    let dir = std::env::temp_dir().join(format!("anigui-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let anime = dir.join("Naruto");
    std::fs::create_dir_all(&anime).unwrap();
    // Temporada 1 já baixada, com 3 bytes.
    std::fs::write(anime.join("01.mkv"), b"abc").unwrap();

    let root = "Animes/Letra N/Naruto";
    let plan = || {
        vec![
            (format!("{root}/T1/01.mkv"), "T1/01.mkv".to_owned(), 3),
            (format!("{root}/T2/01.mkv"), "T2/01.mkv".to_owned(), 5),
        ]
    };
    let mut jobs = Vec::new();
    enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
    assert_eq!(jobs.len(), 1, "só o que falta");
    assert_eq!(jobs[0].remote, format!("{root}/T2/01.mkv"));
    assert_eq!(jobs[0].dest, anime.join("01 (1).mkv"));

    // Com as duas no disco, baixar de novo não repete nada.
    std::fs::write(anime.join("01 (1).mkv"), b"abcde").unwrap();
    let mut jobs = Vec::new();
    enqueue_plan_files(&mut jobs, &dir, Layout::Anime, root, plan());
    assert!(jobs.is_empty());

    // No modo do acervo cada temporada tem a própria pasta.
    enqueue_plan_files(&mut jobs, &dir, Layout::Acervo, root, plan());
    assert_eq!(jobs[0].dest, anime.join("T1").join("01.mkv"));
    assert_eq!(jobs[1].dest, anime.join("T2").join("01.mkv"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn simultaneous_same_name_downloads_get_distinct_dests_and_skip_active_duplicate() {
    let dir = std::env::temp_dir().join(format!("anigui-dest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut jobs = Vec::new();
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "A/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "B/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    // Duplicata exata ativa do mesmo remote é ignorada.
    assert!(!enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "A/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert_eq!(jobs.len(), 2);
    let ova = dir.join("OVA");
    assert_eq!(jobs[0].dest, ova.join("01.mkv"));
    assert_eq!(jobs[1].dest, ova.join("01 (1).mkv"));

    // Parcial órfão no disco também reserva o destino para não misturar bytes.
    std::fs::create_dir_all(&ova).unwrap();
    std::fs::write(ova.join("01 (2).mkv.part"), b"orphan").unwrap();
    assert!(enqueue_download(
        &mut jobs,
        &dir,
        Layout::Anime,
        "C/OVA/01.mkv".into(),
        "01.mkv".into(),
        100
    ));
    assert_eq!(jobs[2].dest, ova.join("01 (3).mkv"));

    #[cfg(target_os = "windows")]
    {
        assert!(enqueue_download(
            &mut jobs,
            &dir,
            Layout::Anime,
            "D/OVA/01.MKV".into(),
            "01.MKV".into(),
            100
        ));
        assert_eq!(jobs[3].dest, ova.join("01 (4).MKV"));
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clearing_done_jobs_preserves_progress_and_completion_by_job_id() {
    let mut jobs = vec![
        new_job("A".into(), "A.mkv".into(), "A.mkv".into(), 10),
        new_job("B".into(), "B.mkv".into(), "B.mkv".into(), 100),
        new_job("C".into(), "C.mkv".into(), "C.mkv".into(), 100),
    ];
    jobs[0].finished = true;
    jobs[1].started = true;
    jobs[1].waiting = false;
    let b_id = jobs[1].id;
    let c_id = jobs[2].id;

    clear_done_jobs(&mut jobs);
    assert_eq!(jobs.len(), 2);

    apply_job_progress(&mut jobs, b_id, 26, 100);
    assert_eq!(jobs[0].id, b_id);
    assert_eq!(jobs[0].done, 26);
    assert_eq!(jobs[1].id, c_id);
    assert_eq!(jobs[1].done, 0);

    finish_job(&mut jobs, b_id, Ok(()));
    assert!(jobs[0].finished);
    assert!(!jobs[0].started);
    assert_eq!(jobs[0].done, 100);
    assert!(!jobs[1].finished);
    assert_eq!(jobs[1].done, 0);
}

#[test]
fn download_speed_ignores_resume_offset_and_measures_real_rate() {
    let mut job = new_job(
        "a.mkv".into(),
        "a.mkv".into(),
        std::path::PathBuf::from("a.mkv"),
        500_000_000,
    );
    let t0 = std::time::Instant::now();
    // Retomada de 200 MB já em disco não deve inflar velocidade.
    job.record_progress(200_000_000, 500_000_000, t0);
    assert_eq!(job.speed_bps, 0.0);

    // 10 MB baixados em 1 segundo real -> ~10 MB/s (80 Mbps).
    let t1 = t0 + std::time::Duration::from_secs(1);
    job.record_progress(210_000_000, 500_000_000, t1);
    assert!(
        (job.speed_bps - 10_000_000.0).abs() < 1.0,
        "got {}",
        job.speed_bps
    );
    assert_eq!(format_speed(10_485_760.0), "10.0 MB/s (83.9 Mbps)");
}

#[test]
fn baixar_de_novo_apos_cancelar_continua_do_parcial() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = std::env::temp_dir().join(format!("anigui-test-{}-de-novo", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    let (base, pedidos) = crate::test_support::serve_ranges(data.clone(), 0);
    let client = cloud::Client::new(&base, "a=1").unwrap();
    let pause = AtomicBool::new(false);
    let mut jobs = Vec::new();
    let mut pede = |remote: &str| {
        enqueue_download(
            &mut jobs,
            &dir,
            Layout::Flat,
            remote.into(),
            "01.mkv".into(),
            0,
        );
        let job = jobs.last_mut().unwrap();
        job.cancelled = true;
        job.dest.clone()
    };

    let dest = pede("A/01.mkv");
    let cancel = AtomicBool::new(false);
    let mut para_no_meio = |done, _| cancel.store(done > 500_000, Ordering::Relaxed);
    let parou = client.download("A/01.mkv", &dest, &mut para_no_meio, &cancel, &pause);
    assert!(matches!(parou, Err(cloud::Error::Cancelled)));

    // Outro arquivo com o mesmo nome não pode continuar o parcial deste.
    assert_eq!(pede("B/01.mkv"), dir.join("01 (1).mkv"));
    assert_eq!(pede("A/01.mkv"), dest);
    let segue = AtomicBool::new(false);
    client
        .download("A/01.mkv", &dest, &mut |_, _| {}, &segue, &pause)
        .unwrap();
    assert!(pedidos.lock().unwrap().last().unwrap().0 > 500_000);
    assert!(std::fs::read(&dest).unwrap() == data);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}
