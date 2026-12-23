//! Painel de transferências: os cartoes da fila de downloads, com progresso, velocidade,
//! pausa, retomada e cancelamento. O estado da fila mora em `main.rs`.

use super::*;

impl App {
    pub(crate) fn transfer_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        let header_h = 60.0;
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        p.hline(header.left()..=header.right(), header.bottom(), Stroke::new(1.0, BORDER_HALF()));

        let cy = header.center().y;
        icons::draw(
            p,
            Rect::from_min_size(pos2(header.left() + 16.0, cy - 9.0), vec2(18.0, 18.0)),
            Icon::Download,
            PRIMARY(),
            2.0,
        );
        let title_size = if header.width() < 300.0 { 16.0 } else { 18.0 };
        text(p, pos2(header.left() + 42.0, cy - 10.0), "Transferências", font(title_size, 600), FOREGROUND());

        // Fila: pausar/retomar todos os ativos e cancelar todos.
        let jobs_now = self.jobs.lock().map(|j| j.clone()).unwrap_or_default();
        let has_active = jobs_now.iter().any(|j| j.started && j.is_active());
        let any_paused = jobs_now.iter().any(|j| j.started && j.pause.load(std::sync::atomic::Ordering::Relaxed));
        let cancel_r = Rect::from_min_size(pos2(header.right() - 44.0, cy - 16.0), vec2(32.0, 32.0));
        let pause_r = Rect::from_min_size(pos2(cancel_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let clean_r = Rect::from_min_size(pos2(pause_r.left() - 36.0, cy - 16.0), vec2(32.0, 32.0));
        let has_done = jobs_now.iter().any(|j| !j.is_active());
        if icon_button(
            ui,
            p,
            clean_r,
            ui.scope_id().with("queue-clean"),
            Icon::Check,
            FOREGROUND(),
            has_done,
            "Limpar concluídos",
        )
        .clicked()
        {
            if let Ok(mut jobs) = self.jobs.lock() {
                clear_done_jobs(&mut jobs);
            }
            self.save_queue();
        }
        if icon_button(
            ui,
            p,
            pause_r,
            ui.scope_id().with("queue-pause"),
            if any_paused { Icon::Play } else { Icon::Pause },
            FOREGROUND(),
            has_active,
            if any_paused { "Retomar fila" } else { "Pausar fila" },
        )
        .clicked()
        {
            let pause = !any_paused;
            if let Ok(mut jobs) = self.jobs.lock() {
                for job in jobs.iter_mut() {
                    if job.started && !job.cancelled && job.error.is_none() {
                        job.pause.store(pause, std::sync::atomic::Ordering::Relaxed);
                        job.reset_speed();
                    }
                }
            }
        }
        if icon_button(
            ui,
            p,
            cancel_r,
            ui.scope_id().with("queue-cancel"),
            Icon::X,
            FOREGROUND(),
            !jobs_now.is_empty(),
            "Cancelar todas as transferências",
        )
        .clicked()
        {
            if let Ok(mut jobs) = self.jobs.lock() {
                for job in jobs.iter_mut() {
                    if job.started {
                        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        job.cancelled = true;
                    }
                }
            }
            self.save_queue();
        }

        let list_rect = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max).shrink(12.0);
        let jobs = self.jobs.lock().map(|j| j.clone()).unwrap_or_default();

        if jobs.is_empty() {
            icons::draw(
                p,
                Rect::from_center_size(pos2(list_rect.center().x, list_rect.center().y - 22.0), vec2(28.0, 28.0)),
                Icon::Download,
                MUTED(),
                2.0,
            );
            centered(p, list_rect.center().x, list_rect.center().y + 4.0, "Nenhuma transferência");
            let hint = match &self.folder_plan {
                Some(name) => format!(
                    "Mapeando «{name}»… {} itens",
                    self.plan_seen.load(std::sync::atomic::Ordering::Relaxed)
                ),
                None => "Um clique para reproduzir. Dois para baixar.".to_owned(),
            };
            let mut job = egui::text::LayoutJob::simple(hint, font(12.0, 400), MUTED(), list_rect.width());
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 2;
            let hint = p.layout_job(job);
            let y = (list_rect.center().y + 28.0).min(list_rect.bottom() - hint.size().y);
            p.galley(pos2(list_rect.center().x, y), hint, MUTED());
            self.transfer_scroll = 0.0;
            return;
        }

        let card_h = 68.0;
        let gap = 10.0;
        let total_h = jobs.len() as f32 * (card_h + gap) - gap;
        if ui.rect_contains_pointer(list_rect) {
            self.transfer_scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        self.transfer_scroll = self.transfer_scroll.clamp(0.0, (total_h - list_rect.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list_rect));
        let tp = &clipped;
        let mut resume: Option<u64> = None;
        let mut cancelled_now: Vec<u64> = Vec::new();
        for (i, job) in jobs.iter().enumerate() {
            let y = list_rect.top() + i as f32 * (card_h + gap) - self.transfer_scroll;
            let card = Rect::from_min_size(pos2(list_rect.left(), y), vec2(list_rect.width(), card_h));
            if !list_rect.intersects(card) {
                continue;
            }
            tp.rect_filled(card, CornerRadius::same(RADIUS_TABLE), SECONDARY_HALF());
            tp.rect_stroke(card, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);

            let pct = if job.total > 0 {
                (job.done.min(job.total) as f32 / job.total as f32 * 100.0).round() as u32
            } else {
                0
            };
            let paused = job.pause.load(std::sync::atomic::Ordering::Relaxed);
            let (status_label, status_color, bar_color) = if job.cancelled {
                ("Cancelado".to_owned(), MUTED(), MUTED())
            } else if let Some(e) = &job.error {
                (format!("Erro: {}", truncate(e, 24)), DESTRUCTIVE(), DESTRUCTIVE())
            } else if job.finished {
                ("Concluído".to_owned(), SUCCESS(), SUCCESS())
            } else if paused || !job.started {
                ("Pausado".to_owned(), WARNING(), WARNING())
            } else if job.waiting {
                ("Na fila".to_owned(), MUTED(), MUTED())
            } else {
                (format!("{pct}%"), MUTED(), PRIMARY())
            };

            let status_label = truncate_w(tp, &status_label, font(12.0, 500), card.width() - 154.0);
            let sw = text_width_p(tp, &status_label, font(12.0, 500));
            text(tp, pos2(card.right() - 84.0 - sw, card.top() + 11.0), &status_label, font(12.0, 500), status_color);

            // Nome ocupa só o que sobra à esquerda do status e dos dois botões.
            let name_w = (card.width() - 104.0 - sw).max(40.0);
            let name = truncate_w(tp, &job.name, font(13.0, 500), name_w);
            text(tp, pos2(card.left() + 12.0, card.top() + 10.0), &name, font(13.0, 500), FOREGROUND());

            let active = job.is_active();
            let play_btn = Rect::from_min_size(pos2(card.right() - 76.0, card.top() + 6.0), vec2(32.0, 32.0));
            if icon_button(
                ui,
                tp,
                play_btn,
                ui.scope_id().with(("job-pause", job.id)),
                if paused || !job.started { Icon::Play } else { Icon::Pause },
                FOREGROUND(),
                active,
                if paused || !job.started { "Retomar" } else { "Pausar" },
            )
            .clicked()
            {
                if job.started {
                    job.pause.store(!paused, std::sync::atomic::Ordering::Relaxed);
                    if let Ok(mut jobs) = self.jobs.lock() {
                        if let Some(j) = find_job_mut(&mut jobs, job.id) {
                            j.reset_speed();
                        }
                    }
                } else {
                    resume = Some(job.id);
                }
            }

            let dis_btn = Rect::from_min_size(pos2(card.right() - 40.0, card.top() + 6.0), vec2(32.0, 32.0));
            if icon_button(
                ui,
                tp,
                dis_btn,
                ui.scope_id().with(("job-cancel", job.id)),
                Icon::X,
                MUTED(),
                active,
                "Cancelar download",
            )
            .clicked()
            {
                if job.started {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                } else {
                    cancelled_now.push(job.id);
                }
            }

            let downloading = !paused && job.started && !job.waiting && !job.finished && !job.cancelled && job.error.is_none();
            let detail_line = if job.total > 0 {
                let base = format!("{} / {}", format_size(job.done as i64), format_size(job.total as i64));
                if downloading && job.speed_bps > 0.0 {
                    format!("{base} · {}", format_speed(job.speed_bps))
                } else {
                    base
                }
            } else if downloading && job.speed_bps > 0.0 {
                format!("{} · {}", format_size(job.done as i64), format_speed(job.speed_bps))
            } else {
                String::new()
            };
            if !detail_line.is_empty() {
                let detail_w = (card.width() - 24.0).max(40.0);
                let detail = truncate_w(tp, &detail_line, font(11.0, 400), detail_w);
                text(tp, pos2(card.left() + 12.0, card.top() + 31.0), &detail, font(11.0, 400), MUTED());
            }

            let bar = Rect::from_min_size(pos2(card.left() + 12.0, card.bottom() - 16.0), vec2(card.width() - 24.0, 4.0));
            tp.rect_filled(bar, CornerRadius::same(2), BORDER());
            if job.total > 0 {
                let frac = (job.done.min(job.total) as f32 / job.total as f32).clamp(0.0, 1.0);
                if frac > 0.0 {
                    tp.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * frac, 4.0)),
                        CornerRadius::same(2),
                        bar_color,
                    );
                }
            }
        }
        if let Some(id) = resume {
            self.start_job(ui.ctx(), id);
        }
        if !cancelled_now.is_empty() {
            if let Ok(mut jobs) = self.jobs.lock() {
                for id in cancelled_now {
                    if let Some(job) = find_job_mut(&mut jobs, id) {
                        job.cancelled = true;
                    }
                }
            }
            self.save_queue();
        }
    }
}
