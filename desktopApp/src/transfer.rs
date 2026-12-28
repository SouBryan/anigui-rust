//! Painel de transferências: os cartoes da fila de downloads, com progresso, velocidade,
//! pausa, retomada e cancelamento. O estado da fila mora em `main.rs`.

use super::*;

/// Altura do cabeçalho do painel e dos cartões da fila, com o respiro entre eles.
const HEADER_H: f32 = 60.0;
const CARD_H: f32 = 68.0;
const GAP: f32 = 10.0;
/// Respiro entre a borda do painel e a lista de cartões.
const LIST_PAD: f32 = 12.0;
/// Largura do bloco dos dois botões do cartão, descontada do nome.
const CARD_BUTTONS_W: f32 = 104.0;

/// O que o painel de transferências pediu, para aplicar depois de desenhar. Os cartões que ainda
/// não começaram entram em `resume`/`cancelled`; os que já começaram, em `toggle_pause`/
/// `cancel_started`, porque quem manda neles é a thread do download.
#[derive(Default)]
struct TransferAction {
    /// Limpar os concluídos da fila.
    clean_done: bool,
    /// Pausar (true) ou retomar (false) a fila inteira.
    pause_all: Option<bool>,
    /// Cancelar todas as transferências.
    cancel_all: bool,
    /// Rolagem da lista, já travada no que cabe.
    scroll: Option<f32>,
    /// Retomar o download de um item que ainda estava esperando.
    resume: Option<u64>,
    /// Cancelar itens que ainda estavam esperando.
    cancelled: Vec<u64>,
    /// Pausar ou retomar um download que já começou: (id, estava pausado).
    toggle_pause: Option<(u64, bool)>,
    /// Cancelar um download que já começou.
    cancel_started: Option<u64>,
}

/// Porcentagem concluída, sem divisão por zero quando o servidor não mandou o tamanho.
fn job_pct(done: u64, total: u64) -> u32 {
    if total > 0 {
        (done.min(total) as f32 / total as f32 * 100.0).round() as u32
    } else {
        0
    }
}

/// Fração da barra de progresso, de 0 a 1. É a mesma do "abrindo" do leitor.
pub(crate) fn bar_frac(done: u64, total: u64) -> f32 {
    if total > 0 {
        (done.min(total) as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Rótulo do estado do cartão, com a cor do texto e a da barra.
fn job_status(job: &Job, paused: bool) -> (String, egui::Color32, egui::Color32) {
    if job.cancelled {
        ("Cancelado".to_owned(), MUTED(), MUTED())
    } else if let Some(e) = &job.error {
        (
            format!("Erro: {}", truncate(e, 24)),
            DESTRUCTIVE(),
            DESTRUCTIVE(),
        )
    } else if job.finished {
        ("Concluído".to_owned(), SUCCESS(), SUCCESS())
    } else if paused || !job.started {
        ("Pausado".to_owned(), WARNING(), WARNING())
    } else if job.waiting {
        ("Na fila".to_owned(), MUTED(), MUTED())
    } else {
        (
            format!("{}%", job_pct(job.done, job.total)),
            MUTED(),
            PRIMARY(),
        )
    }
}

/// Linha de detalhe do cartão: tamanho baixado e, enquanto baixa, a velocidade.
fn job_detail(job: &Job, downloading: bool) -> String {
    if job.total > 0 {
        let base = format!(
            "{} / {}",
            format_size(job.done as i64),
            format_size(job.total as i64)
        );
        if downloading && job.speed_bps > 0.0 {
            format!("{base} · {}", format_speed(job.speed_bps))
        } else {
            base
        }
    } else if downloading && job.speed_bps > 0.0 {
        format!(
            "{} · {}",
            format_size(job.done as i64),
            format_speed(job.speed_bps)
        )
    } else {
        String::new()
    }
}

/// Altura total da fila, que é o limite da rolagem.
fn list_total_h(n: usize) -> f32 {
    n as f32 * (CARD_H + GAP) - GAP
}

/// Quanto a lista pode rolar sem passar do fim.
fn max_scroll(total_h: f32, list_h: f32) -> f32 {
    (total_h - list_h).max(0.0)
}

/// Retângulo do cartão `i`, deslocado pela rolagem da lista.
fn card_rect(list: Rect, i: usize, scroll: f32) -> Rect {
    let y = list.top() + i as f32 * (CARD_H + GAP) - scroll;
    Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), CARD_H))
}

impl App {
    pub(crate) fn transfer_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.transfer_draw(ui, p, rect);
        self.apply_transfer(ui.ctx(), action);
    }

    /// Executa o que o painel pediu. Só aqui a fila muda.
    fn apply_transfer(&mut self, ctx: &egui::Context, action: TransferAction) {
        if action.clean_done {
            self.downloads.clean_done();
            self.downloads.save_queue();
        }
        if let Some(paused) = action.pause_all {
            self.downloads.pause_all(paused);
        }
        if action.cancel_all {
            self.downloads.cancel_all();
            self.downloads.save_queue();
        }
        if let Some(scroll) = action.scroll {
            self.downloads.scroll = scroll;
        }
        if let Some((id, paused)) = action.toggle_pause {
            self.downloads.toggle_pause(id, paused);
        }
        if let Some(id) = action.cancel_started {
            self.downloads.cancel_started(id);
        }
        if let Some(id) = action.resume {
            self.start_job(ctx, id);
        }
        if !action.cancelled.is_empty() {
            self.downloads.mark_cancelled(&action.cancelled);
            self.downloads.save_queue();
        }
    }

    /// O painel desenhado: cabeçalho, fila vazia ou os cartões. Só lê estado e devolve o que os
    /// cliques pediram.
    fn transfer_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> TransferAction {
        let mut action = TransferAction::default();
        draw_panel(p, rect, RADIUS_CARD);
        let list_rect = self.transfer_header(ui, p, rect, &mut action);
        let jobs = self.downloads.snapshot();
        if jobs.is_empty() {
            self.transfer_empty(p, list_rect, &mut action);
            return action;
        }
        self.transfer_list(ui, p, list_rect, &jobs, &mut action);
        action
    }

    /// Cabeçalho: título e os três botões que agem na fila inteira. Devolve a área da lista.
    fn transfer_header(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        action: &mut TransferAction,
    ) -> Rect {
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
        p.hline(
            header.left()..=header.right(),
            header.bottom(),
            Stroke::new(1.0, BORDER_HALF()),
        );
        let cy = header.center().y;
        icons::draw(
            p,
            Rect::from_min_size(pos2(header.left() + 16.0, cy - 9.0), vec2(18.0, 18.0)),
            Icon::Download,
            PRIMARY(),
            2.0,
        );
        let title_size = if header.width() < 300.0 { 16.0 } else { 18.0 };
        text(
            p,
            pos2(header.left() + 42.0, cy - 10.0),
            "Transferências",
            font(title_size, 600),
            FOREGROUND(),
        );

        // Fila: pausar/retomar todos os ativos e cancelar todos.
        let has_active = self.downloads.any_active();
        let any_paused = self.downloads.any_paused();
        let cancel_r =
            Rect::from_min_size(pos2(header.right() - 44.0, cy - 16.0), vec2(32.0, 32.0));
        let pause_r =
            Rect::from_min_size(pos2(cancel_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let clean_r = Rect::from_min_size(pos2(pause_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let has_done = self.downloads.has_done();
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: clean_r,
                id: ui.scope_id().with("queue-clean"),
                enabled: has_done,
                tooltip: "Limpar concluídos",
            },
            Icon::Check,
            FOREGROUND(),
        )
        .clicked()
        {
            action.clean_done = true;
        }
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: pause_r,
                id: ui.scope_id().with("queue-pause"),
                enabled: has_active,
                tooltip: if any_paused {
                    "Retomar fila"
                } else {
                    "Pausar fila"
                },
            },
            if any_paused { Icon::Play } else { Icon::Pause },
            FOREGROUND(),
        )
        .clicked()
        {
            action.pause_all = Some(!any_paused);
        }
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: cancel_r,
                id: ui.scope_id().with("queue-cancel"),
                enabled: !self.downloads.is_empty(),
                tooltip: "Cancelar todas as transferências",
            },
            Icon::X,
            FOREGROUND(),
        )
        .clicked()
        {
            action.cancel_all = true;
        }

        Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max).shrink(LIST_PAD)
    }

    /// Fila vazia: o convite e, enquanto o mapeamento roda, quantos itens já foram vistos.
    fn transfer_empty(&self, p: &egui::Painter, list_rect: Rect, action: &mut TransferAction) {
        icons::draw(
            p,
            Rect::from_center_size(
                pos2(list_rect.center().x, list_rect.center().y - 22.0),
                vec2(28.0, 28.0),
            ),
            Icon::Download,
            MUTED(),
            2.0,
        );
        centered(
            p,
            list_rect.center().x,
            list_rect.center().y + 4.0,
            "Nenhuma transferência",
        );
        let hint = match &self.downloads.plan {
            Some(name) => format!(
                "Mapeando «{name}»… {} itens",
                self.downloads
                    .plan_seen
                    .load(std::sync::atomic::Ordering::Relaxed)
            ),
            None => "Um clique para reproduzir. Dois para baixar.".to_owned(),
        };
        let mut job =
            egui::text::LayoutJob::simple(hint, font(12.0, 400), MUTED(), list_rect.width());
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 2;
        let hint = p.layout_job(job);
        let y = (list_rect.center().y + 28.0).min(list_rect.bottom() - hint.size().y);
        p.galley(pos2(list_rect.center().x, y), hint, MUTED());
        action.scroll = Some(0.0);
    }

    /// A fila: rolagem, os cartões visíveis e o que eles pediram no fim do quadro.
    fn transfer_list(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        list_rect: Rect,
        jobs: &[Job],
        action: &mut TransferAction,
    ) {
        let mut scroll = self.downloads.scroll;
        if ui.rect_contains_pointer(list_rect) {
            scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let scroll = scroll.clamp(
            0.0,
            max_scroll(list_total_h(jobs.len()), list_rect.height()),
        );
        action.scroll = Some(scroll);

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list_rect));
        let tp = &clipped;
        for (i, job) in jobs.iter().enumerate() {
            let card = card_rect(list_rect, i, scroll);
            if !list_rect.intersects(card) {
                continue;
            }
            self.transfer_card(ui, tp, card, job, action);
        }
    }

    /// Um cartão da fila: nome, estado, detalhe, os dois botões e a barra de progresso.
    fn transfer_card(
        &self,
        ui: &mut egui::Ui,
        tp: &egui::Painter,
        card: Rect,
        job: &Job,
        action: &mut TransferAction,
    ) {
        tp.rect_filled(card, CornerRadius::same(RADIUS_TABLE), SECONDARY_HALF());
        tp.rect_stroke(
            card,
            CornerRadius::same(RADIUS_TABLE),
            Stroke::new(1.0, BORDER_HALF()),
            StrokeKind::Inside,
        );

        let paused = job.pause.load(std::sync::atomic::Ordering::Relaxed);
        let (status_label, status_color, bar_color) = job_status(job, paused);
        let status_label = truncate_w(tp, &status_label, font(12.0, 500), card.width() - 154.0);
        let sw = text_width_p(tp, &status_label, font(12.0, 500));
        text(
            tp,
            pos2(card.right() - 84.0 - sw, card.top() + 11.0),
            &status_label,
            font(12.0, 500),
            status_color,
        );

        // Nome ocupa só o que sobra à esquerda do status e dos dois botões.
        let name_w = (card.width() - CARD_BUTTONS_W - sw).max(40.0);
        let name = truncate_w(tp, &job.name, font(13.0, 500), name_w);
        text(
            tp,
            pos2(card.left() + 12.0, card.top() + 10.0),
            &name,
            font(13.0, 500),
            FOREGROUND(),
        );

        let active = job.is_active();
        let play_btn = Rect::from_min_size(
            pos2(card.right() - 76.0, card.top() + 6.0),
            vec2(32.0, 32.0),
        );
        if icon_button(
            ui,
            tp,
            ButtonSpec {
                rect: play_btn,
                id: ui.scope_id().with(("job-pause", job.id)),
                enabled: active,
                tooltip: if paused || !job.started {
                    "Retomar"
                } else {
                    "Pausar"
                },
            },
            if paused || !job.started {
                Icon::Play
            } else {
                Icon::Pause
            },
            FOREGROUND(),
        )
        .clicked()
        {
            if job.started {
                action.toggle_pause = Some((job.id, paused));
            } else {
                action.resume = Some(job.id);
            }
        }

        let dis_btn = Rect::from_min_size(
            pos2(card.right() - 40.0, card.top() + 6.0),
            vec2(32.0, 32.0),
        );
        if icon_button(
            ui,
            tp,
            ButtonSpec {
                rect: dis_btn,
                id: ui.scope_id().with(("job-cancel", job.id)),
                enabled: active,
                tooltip: "Cancelar download",
            },
            Icon::X,
            MUTED(),
        )
        .clicked()
        {
            if job.started {
                action.cancel_started = Some(job.id);
            } else {
                action.cancelled.push(job.id);
            }
        }

        let downloading = !paused
            && job.started
            && !job.waiting
            && !job.finished
            && !job.cancelled
            && job.error.is_none();
        let detail_line = job_detail(job, downloading);
        if !detail_line.is_empty() {
            let detail_w = (card.width() - 24.0).max(40.0);
            let detail = truncate_w(tp, &detail_line, font(11.0, 400), detail_w);
            text(
                tp,
                pos2(card.left() + 12.0, card.top() + 31.0),
                &detail,
                font(11.0, 400),
                MUTED(),
            );
        }

        let bar = Rect::from_min_size(
            pos2(card.left() + 12.0, card.bottom() - 16.0),
            vec2(card.width() - 24.0, 4.0),
        );
        tp.rect_filled(bar, CornerRadius::same(2), BORDER());
        let frac = bar_frac(job.done, job.total);
        if frac > 0.0 {
            tp.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0)),
                CornerRadius::same(2),
                bar_color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn job(id: u64, done: u64, total: u64) -> Job {
        Job {
            id,
            name: format!("anime - {id:02}.mkv"),
            remote: "https://x/a.mkv".to_owned(),
            dest: std::path::PathBuf::from("a.mkv"),
            done,
            total,
            speed_bps: 0.0,
            speed_last_done: None,
            speed_sample_at: None,
            speed_accum_bytes: 0,
            error: None,
            waiting: false,
            cancelled: false,
            started: false,
            finished: false,
            cancel: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn a_porcentagem_nao_divide_por_zero_e_para_no_total() {
        assert_eq!(job_pct(0, 0), 0);
        assert_eq!(job_pct(50, 200), 25);
        assert_eq!(
            job_pct(300, 200),
            100,
            "done maior que total não passa de 100%"
        );
        assert_eq!(job_pct(2, 3), 67);
    }

    #[test]
    fn a_barra_vai_de_zero_a_um() {
        assert_eq!(bar_frac(734003200, 1468006400), 0.5);
        assert_eq!(bar_frac(0, 0), 0.0);
        assert_eq!(bar_frac(900, 900), 1.0);
        assert_eq!(bar_frac(1000, 900), 1.0);
    }

    #[test]
    fn o_estado_do_cartao_vem_na_ordem_que_importa() {
        let mut j = job(1, 10, 100);

        assert_eq!(job_status(&j, false).0, "Pausado", "ainda não começou");

        j.started = true;
        let (label, cor, cor_barra) = job_status(&j, false);
        assert_eq!(label, "10%");
        assert_eq!((cor, cor_barra), (MUTED(), PRIMARY()));

        assert_eq!(
            job_status(&j, true).0,
            "Pausado",
            "pausado ganha do progresso"
        );

        j.waiting = true;
        assert_eq!(job_status(&j, false).0, "Na fila", "esperando vaga");

        j.waiting = false;
        j.finished = true;
        assert_eq!(job_status(&j, false).0, "Concluído");
        assert_eq!(job_status(&j, false).1, SUCCESS());

        j.error = Some("conexão caiu no meio do arquivo".to_owned());
        let (label, cor, _) = job_status(&j, false);
        assert!(label.starts_with("Erro: "), "erro ganha de concluído");
        assert_eq!(cor, DESTRUCTIVE());

        j.cancelled = true;
        assert_eq!(
            job_status(&j, false).0,
            "Cancelado",
            "cancelado ganha de tudo"
        );
    }

    #[test]
    fn o_detalhe_mostra_tamanho_e_so_a_velocidade_quando_baixa() {
        let mut j = job(1, 734003200, 1468006400);
        j.speed_bps = 5.0 * 1024.0 * 1024.0;

        assert_eq!(
            job_detail(&j, true),
            format!("700 MB / 1.4 GB · {}", format_speed(j.speed_bps))
        );
        assert_eq!(
            job_detail(&j, false),
            "700 MB / 1.4 GB",
            "parado não mostra velocidade"
        );

        let mut sem_total = job(2, 1048576, 0);
        sem_total.speed_bps = 1024.0 * 1024.0;
        assert_eq!(
            job_detail(&sem_total, true),
            format!("1.0 MB · {}", format_speed(sem_total.speed_bps))
        );
        assert_eq!(job_detail(&sem_total, false), "");
    }

    #[test]
    fn a_fila_mede_o_que_ocupa_e_quanto_pode_rolar() {
        assert_eq!(list_total_h(4), 4.0 * (CARD_H + GAP) - GAP);
        assert_eq!(list_total_h(1), CARD_H);

        assert_eq!(
            max_scroll(500.0, 700.0),
            0.0,
            "fila menor que a lista não rola"
        );
        assert_eq!(max_scroll(700.0, 500.0), 200.0);

        let lista = Rect::from_min_size(pos2(10.0, 100.0), vec2(300.0, 400.0));
        let primeiro = card_rect(lista, 0, 0.0);
        let segundo = card_rect(lista, 1, 0.0);
        assert_eq!(primeiro.top(), 100.0);
        assert_eq!(
            segundo.top() - primeiro.top(),
            CARD_H + GAP,
            "o respiro entre cartões"
        );
        assert_eq!(
            card_rect(lista, 1, 30.0).top(),
            segundo.top() - 30.0,
            "a rolagem sobe o cartão"
        );
    }
}
