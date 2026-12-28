use super::*;

#[test]
fn renovacoes_simultaneas_gastam_um_token_so_e_todas_saem_com_o_novo() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    let agora = 1_900_000_000i64;
    let inicial = serde_json::json!({
        "access_token": "a1", "refresh_token": "r1", "expires_at": agora + 10
    });
    let renovado = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora + 3600
    });
    let cofre: Mutex<Option<Value>> = Mutex::new(None);
    let chamadas = AtomicU32::new(0);

    std::thread::scope(|escopo| {
        for _ in 0..4 {
            escopo.spawn(|| {
                let fresh = refresh_once(
                    &inicial,
                    |atual| {
                        let guardado = cofre.lock().unwrap().clone()?;
                        is_fresher(atual, &guardado, agora).then_some(guardado)
                    },
                    |_| {
                        chamadas.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        *cofre.lock().unwrap() = Some(renovado.clone());
                        Ok(renovado.clone())
                    },
                )
                .unwrap();
                assert_eq!(
                    fresh["access_token"], "a2",
                    "quem esperou sai com o token novo"
                );
            });
        }
    });

    assert_eq!(
        chamadas.load(Ordering::SeqCst),
        1,
        "um POST para o mesmo refresh token"
    );
}

#[test]
fn o_cofre_so_vale_mais_que_a_sessao_atual_se_for_de_outra_geracao_e_estiver_viva() {
    let agora = 1_900_000_000i64;
    let atual = serde_json::json!({
        "access_token": "a1", "refresh_token": "r1", "expires_at": agora + 10
    });

    assert!(
        !is_fresher(&atual, &atual.clone(), agora),
        "mesmo token não é sessão nova"
    );

    let girado = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora + 3600
    });
    assert!(
        is_fresher(&atual, &girado, agora),
        "outra geração e viva vale mais"
    );

    let vencido = serde_json::json!({
        "access_token": "a2", "refresh_token": "r2", "expires_at": agora - 1
    });
    assert!(
        !is_fresher(&atual, &vencido, agora),
        "sessão vencida não salva ninguém"
    );

    let sem_token = serde_json::json!({ "refresh_token": "r2" });
    assert!(
        !is_fresher(&atual, &sem_token, agora),
        "cofre sem access_token não serve"
    );
}

#[test]
fn renovacao_atrasada_so_grava_no_cofre_da_mesma_conta() {
    let nova = serde_json::json!({"access_token": "a2", "user": {"id": "u1"}});
    let guardada = |id: &str| {
        Ok(Some(
            serde_json::json!({"access_token": "a1", "user": {"id": id}}).to_string(),
        ))
    };

    assert!(still_owner(guardada("u1"), &nova));
    assert!(!still_owner(Ok(None), &nova), "a pessoa saiu da conta");
    assert!(!still_owner(guardada("u2"), &nova), "entrou outra conta");
    assert!(
        still_owner(Err("cofre fora do ar".to_owned()), &nova),
        "na dúvida o token novo não se perde"
    );
}
