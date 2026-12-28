//! Player embutido via libmpv (render API OpenGL) e um PaintCallback do egui.
//! O render context só pode ser criado com GL corrente; por isso é inicializado
//! no primeiro frame do callback.

pub(crate) mod ffi;
pub(crate) mod gl;

use crate::player::mpv::ffi::{
    Api, END_FILE_EOF, END_FILE_ERROR, EVENT_END_FILE, EVENT_LOG_MESSAGE, EndFile, FORMAT_DOUBLE,
    Handle, LOG_LEVEL_ERROR, LogMessage, OpenglFbo, OpenglInit, PARAM_API_TYPE,
    PARAM_BLOCK_FOR_TARGET, PARAM_FLIP_Y, PARAM_OPENGL_FBO, PARAM_OPENGL_INIT, RenderCtx,
    RenderParam, api,
};
use crate::player::mpv::gl::{Quad, Target, make_quad, make_target, proc_address};
use crate::player::tracks::{Chapter, Track};
use eframe::egui;
use eframe::glow;
use eframe::glow::HasContext;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

struct RepaintSignal {
    ctx: egui::Context,
    dirty: AtomicBool,
}

/// Um mpv embutido, com a textura onde ele desenha.
pub(crate) struct Player {
    api: &'static Api,
    handle: Handle,
    render_ctx: RenderCtx,
    url: String,
    started: bool,
    repaint: Box<RepaintSignal>,
    target: Option<Target>,
    quad: Option<Quad>,
    pub(crate) error: Option<String>,
    /// Última mensagem de erro do mpv ainda não mostrada ao usuário (o motivo de um 00:00).
    pending_mpv_error: Option<String>,
    /// O mpv já terminou o arquivo atual (evento `end-file` com motivo EOF).
    ended: bool,
    /// Primeira linha de erro desde o último início, que é a causa de um `end-file` com falha.
    first_error: Option<String>,
    /// Código do `end-file` que falhou, virando aviso no fim do dreno de eventos.
    failed_code: Option<c_int>,
}

unsafe impl Send for Player {}

impl Player {
    /// Cria o mpv para `url`. O arquivo só abre no primeiro [`Player::render`].
    pub(crate) fn new(
        ctx: egui::Context,
        url: String,
        cookie: Option<String>,
    ) -> Result<Self, String> {
        let api = api()?;
        if url.contains('\0') {
            return Err("endereço do vídeo inválido".to_owned());
        }
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create falhou".to_owned());
        }
        let mut options: Vec<(&str, String)> = vec![
            ("vo", "libmpv".to_owned()),
            ("hwdec", "auto-safe".to_owned()),
            ("hwdec-extra-frames", "2".to_owned()),
            ("cache", "yes".to_owned()),
            ("demuxer-max-bytes", "64MiB".to_owned()),
            ("demuxer-max-back-bytes", "16MiB".to_owned()),
            ("cache-secs", "60".to_owned()),
            ("demuxer-readahead-secs", "60".to_owned()),
            ("keep-open", "no".to_owned()),
            ("audio-display", "no".to_owned()),
            // A URL da nuvem é `/api/download?path=arquivo.mkv`: sem extensão no caminho o mpv
            // manda para o yt-dlp, que não tem nada a ver com isso e só atrapalha.
            ("ytdl", "no".to_owned()),
        ];
        if let Some(cookie) = cookie.as_deref() {
            options.push(("http-header-fields", format!("Cookie: {cookie}")));
        }
        for (key, value) in &options {
            let (Ok(k), Ok(v)) = (CString::new(*key), CString::new(value.as_str())) else {
                continue;
            };
            unsafe { (api.set_option)(handle, k.as_ptr(), v.as_ptr()) };
        }
        if unsafe { (api.init)(handle) } != 0 {
            return Err("mpv_initialize falhou".to_owned());
        }
        // Avisos/erros do mpv (ex.: "Failed to open ...: SSL certificate problem") viram toast no
        // app em vez de um player parado em 00:00 sem explicação.
        unsafe { (api.request_log_messages)(handle, c"error".as_ptr()) };
        Ok(Self {
            api,
            handle,
            render_ctx: std::ptr::null_mut(),
            url,
            started: false,
            repaint: Box::new(RepaintSignal {
                ctx,
                dirty: AtomicBool::new(true),
            }),
            target: None,
            quad: None,
            error: None,
            pending_mpv_error: None,
            ended: false,
            first_error: None,
            failed_code: None,
        })
    }

    /// Drena os eventos do mpv e guarda o último erro. Chamar a cada frame.
    pub(crate) fn poll_logs(&mut self) {
        loop {
            let ev = unsafe { (self.api.wait_event)(self.handle, 0.0) };
            if ev.is_null() {
                break;
            }
            let (id, data) = unsafe { ((*ev).event_id, (*ev).data) };
            if id == 0 {
                break;
            }
            if id == EVENT_LOG_MESSAGE && !data.is_null() {
                let msg = unsafe { &*(data as *const LogMessage) };
                if msg.text.is_null() {
                    continue;
                }
                let text = unsafe { std::ffi::CStr::from_ptr(msg.text) }
                    .to_string_lossy()
                    .into_owned();
                // Em debug o console do run-debug.cmd mostra o erro inteiro (o toast corta).
                let prefix = if msg._prefix.is_null() {
                    String::new()
                } else {
                    unsafe { std::ffi::CStr::from_ptr(msg._prefix) }
                        .to_string_lossy()
                        .into_owned()
                };
                eprintln!("mpv[{prefix}] {text}");
                // Guarda a primeira linha do erro (ex.: o motivo do TLS) sem virar aviso ainda:
                // aviso de demuxer em arquivo que toca normal não é falha de nada.
                if msg.log_level <= LOG_LEVEL_ERROR && self.first_error.is_none() {
                    self.first_error = Some(text);
                }
            } else if id == EVENT_END_FILE && !data.is_null() {
                // Sem `keep-open` o mpv descarrega o arquivo no fim: `eof-reached` some junto, então
                // o fim do episódio (e o avanço da fila) tem que sair deste evento.
                let end = unsafe { &*(data as *const EndFile) };
                if end.reason == END_FILE_EOF {
                    self.ended = true;
                } else if end.reason == END_FILE_ERROR {
                    self.failed_code = Some(end.error);
                }
            }
        }
        // O `end-file` de falha chega antes das linhas de log; o aviso sai só quando ambos passaram.
        if let Some(code) = self.failed_code.take() {
            let text = self
                .first_error
                .take()
                .unwrap_or_else(|| format!("o player parou com erro {code}"));
            let text = match text.strip_prefix("error: ") {
                Some(rest) => rest.to_owned(),
                None => text,
            };
            eprintln!("aviso: {text}");
            self.pending_mpv_error = Some(text);
        }
    }

    /// Devolve o erro do mpv uma vez só, para a UI mostrar como aviso.
    pub(crate) fn take_mpv_error(&mut self) -> Option<String> {
        self.pending_mpv_error.take()
    }

    /// Desenha o quadro atual na área do player. Chamar com o OpenGL da janela corrente.
    pub(crate) fn render(&mut self, gl: &glow::Context, info: egui::PaintCallbackInfo) {
        if self.render_ctx.is_null() && !self.start_render(gl) {
            return;
        }
        if !self.started {
            self.started = true;
            self.command(&["loadfile", &self.url, "replace"]);
            self.mark_dirty();
        }

        let px = info.viewport_in_pixels();
        let size = (px.width_px.max(1), px.height_px.max(1));
        let Some(target_recreated) = self.prepare_surface(gl, size) else {
            return;
        };
        let (Some(target), Some(quad)) = (&self.target, &self.quad) else {
            return;
        };
        if take_frame_dirty(&self.repaint.dirty, target_recreated) {
            unsafe { self.draw_frame(gl, target) };
        }
        unsafe { blit(gl, &info, target, quad) };
    }

    /// Liga o render do mpv ao OpenGL da janela, uma vez só. `false` = falhou, com o motivo em `error`.
    fn start_render(&mut self, gl: &glow::Context) -> bool {
        let mut init = OpenglInit {
            get_proc_address: Some(proc_address),
            get_proc_address_ctx: gl as *const glow::Context as *mut c_void,
        };
        let mut params = [
            RenderParam {
                kind: PARAM_API_TYPE,
                data: c"opengl".as_ptr() as *mut c_void,
            },
            RenderParam {
                kind: PARAM_OPENGL_INIT,
                data: (&mut init as *mut OpenglInit) as *mut c_void,
            },
            RenderParam {
                kind: 0,
                data: std::ptr::null_mut(),
            },
        ];
        let mut rc: RenderCtx = std::ptr::null_mut();
        let code = unsafe { (self.api.render_create)(&mut rc, self.handle, params.as_mut_ptr()) };
        if code != 0 || rc.is_null() {
            self.error = Some(format!("render_context_create falhou ({code})"));
            return false;
        }
        self.render_ctx = rc;
        unsafe {
            (self.api.render_set_update)(
                rc,
                Some(update_repaint),
                (&*self.repaint as *const RepaintSignal) as *mut c_void,
            );
        }
        true
    }

    /// Garante a textura do vídeo no tamanho `(w, h)` e o quad que a desenha. Devolve se a textura é
    /// nova, ou `None` quando a placa recusou, com o motivo em `error`.
    fn prepare_surface(&mut self, gl: &glow::Context, (w, h): (i32, i32)) -> Option<bool> {
        let mut target_recreated = false;
        if self.target.as_ref().map(|t| (t.w, t.h)) != Some((w, h)) {
            if let Some(old) = self.target.take() {
                unsafe {
                    gl.delete_framebuffer(old.fbo);
                    gl.delete_texture(old.tex);
                }
            }
            match unsafe { make_target(gl, w, h) } {
                Some(t) => {
                    self.target = Some(t);
                    target_recreated = true;
                }
                None => {
                    self.error = Some("falha ao criar FBO do player".to_owned());
                    return None;
                }
            }
        }

        if self.quad.is_none() {
            match unsafe { make_quad(gl) } {
                Some(q) => self.quad = Some(q),
                None => {
                    self.error = Some("falha ao criar shader do player".to_owned());
                    return None;
                }
            }
        }
        Some(target_recreated)
    }

    /// Pede ao mpv o quadro atual dentro da textura.
    ///
    /// # Safety
    /// `gl` tem que ser o contexto corrente e `render_ctx` já ter sido criado nele.
    unsafe fn draw_frame(&self, gl: &glow::Context, target: &Target) {
        let (w, h) = (target.w, target.h);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.fbo));
            gl.viewport(0, 0, w, h);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.color_mask(true, true, true, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);

            let mut fbo = OpenglFbo {
                fbo: target.fbo.0.get() as c_int,
                w,
                h,
                internal_format: glow::RGBA8 as c_int,
            };
            let flip: c_int = 0;
            let block: c_int = 0;
            let mut params = [
                RenderParam {
                    kind: PARAM_OPENGL_FBO,
                    data: (&mut fbo as *mut OpenglFbo) as *mut c_void,
                },
                RenderParam {
                    kind: PARAM_FLIP_Y,
                    data: (&flip as *const c_int) as *mut c_void,
                },
                RenderParam {
                    kind: PARAM_BLOCK_FOR_TARGET,
                    data: (&block as *const c_int) as *mut c_void,
                },
                RenderParam {
                    kind: 0,
                    data: std::ptr::null_mut(),
                },
            ];
            (self.api.render)(self.render_ctx, params.as_mut_ptr());
        }
    }

    fn mark_dirty(&self) {
        self.repaint.dirty.store(true, Ordering::Release);
    }

    fn command(&self, args: &[&str]) {
        // Nenhum comando nosso tem NUL no meio: o endereço é conferido no `new`.
        let Ok(owned) = args
            .iter()
            .map(|a| CString::new(*a))
            .collect::<Result<Vec<CString>, _>>()
        else {
            return;
        };
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.handle, ptrs.as_mut_ptr()) };
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let key = CString::new(name).ok()?;
        let mut value = 0f64;
        let code = unsafe {
            (self.api.get_property)(
                self.handle,
                key.as_ptr(),
                FORMAT_DOUBLE,
                (&mut value as *mut f64) as *mut c_void,
            )
        };
        (code == 0).then_some(value)
    }

    fn get_flag(&self, name: &str) -> Option<bool> {
        let key = CString::new(name).ok()?;
        let mut value: c_int = 0;
        let code = unsafe {
            (self.api.get_property)(
                self.handle,
                key.as_ptr(),
                3,
                (&mut value as *mut c_int) as *mut c_void,
            )
        };
        (code == 0).then_some(value != 0)
    }

    pub(crate) fn time_pos(&self) -> f64 {
        self.get_double("time-pos").unwrap_or(0.0)
    }

    pub(crate) fn duration(&self) -> f64 {
        self.get_double("duration").unwrap_or(0.0)
    }

    /// Segundos já em cache à frente da posição atual (o trecho claro da barra de progresso).
    pub(crate) fn cache_ahead(&self) -> f64 {
        self.get_double("demuxer-cache-time")
            .unwrap_or(0.0)
            .max(0.0)
    }

    /// Formato do vídeo em exibição: o mpv já aplica SAR e rotação em `dwidth`/`dheight`.
    /// `None` até o arquivo carregar, que é quando a interface usa 16:9.
    pub(crate) fn video_aspect(&self) -> Option<f64> {
        let w = self.get_double("dwidth")?;
        let h = self.get_double("dheight")?;
        (w > 1.0 && h > 1.0 && w / h < 8.0).then_some(w / h)
    }

    pub(crate) fn volume(&self) -> f64 {
        self.get_double("volume").unwrap_or(100.0)
    }

    pub(crate) fn set_volume(&self, value: f64) {
        let value = value.clamp(0.0, 150.0);
        self.command(&["set", "volume", &format!("{value:.0}")]);
    }

    pub(crate) fn muted(&self) -> bool {
        self.get_flag("mute").unwrap_or(false)
    }

    pub(crate) fn toggle_mute(&self) {
        self.command(&["set", "mute", if self.muted() { "no" } else { "yes" }]);
    }

    pub(crate) fn paused(&self) -> bool {
        self.get_flag("pause").unwrap_or(false)
    }

    /// Verdadeiro quando o mpv chegou ao fim do arquivo atual.
    pub(crate) fn eof(&self) -> bool {
        // `ended` sobrevive ao descarregamento do arquivo; a propriedade é só reforço.
        self.ended || self.get_flag("eof-reached").unwrap_or(false)
    }

    pub(crate) fn set_pause(&self, paused: bool) {
        self.command(&["set", "pause", if paused { "yes" } else { "no" }]);
        self.mark_dirty();
    }

    pub(crate) fn toggle_pause(&self) {
        self.set_pause(!self.paused());
    }

    /// Pula `seconds` (positivo ou negativo) chegando no ponto **exato**: sem a flag `exact` o
    /// mpv para no keyframe mais próximo e o salto varia com o GOP do arquivo (dava 8–12 s).
    pub(crate) fn skip(&self, seconds: f64) {
        self.command(&["seek", &format!("{seconds:.0}"), "relative+exact"]);
        self.mark_dirty();
    }

    pub(crate) fn set_speed(&self, speed: f64) {
        self.command(&["set", "speed", &format!("{speed}")]);
    }

    pub(crate) fn speed(&self) -> f64 {
        self.get_double("speed").unwrap_or(1.0)
    }

    /// Vai para um ponto do vídeo, em segundos, sem precisão de quadro (ver [`Player::seek_exact`]).
    pub(crate) fn seek(&self, seconds: f64) {
        let v = format!("{seconds:.3}");
        self.command(&["seek", &v, "absolute"]);
        self.mark_dirty();
    }

    /// Busca precisa (decodifica até o ponto); usada ao soltar a linha do tempo.
    pub(crate) fn seek_exact(&self, seconds: f64) {
        let v = format!("{seconds:.3}");
        self.command(&["seek", &v, "absolute+exact"]);
        self.mark_dirty();
    }

    /// Posição vertical das legendas em % da altura do vídeo (100 = base, o padrão do mpv).
    /// Serve para subir a legenda enquanto a barra do player cobre a base do vídeo.
    pub(crate) fn set_sub_pos(&self, percent: f64) {
        self.command(&["set", "sub-pos", &format!("{percent:.1}")]);
        self.mark_dirty();
    }

    /// Capítulos do arquivo (título e início). Vazio quando o container não traz capítulos —
    /// abertura e encerramento vêm daqui.
    pub(crate) fn chapters(&self) -> Vec<Chapter> {
        let Some(raw) = self.get_json("chapter-list") else {
            return Vec::new();
        };
        let Some(list) = raw.as_array() else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|c| {
                Some(Chapter {
                    title: c["title"].as_str().unwrap_or("").to_owned(),
                    start: c["time"].as_f64()?,
                })
            })
            .collect()
    }

    /// Faixas de áudio e legenda disponíveis, na ordem que o mpv reporta.
    pub(crate) fn tracks(&self) -> Vec<Track> {
        let Some(raw) = self.get_json("track-list") else {
            return Vec::new();
        };
        let Some(list) = raw.as_array() else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|t| {
                let kind = t["type"].as_str()?;
                if kind != "audio" && kind != "sub" {
                    return None;
                }
                Some(Track {
                    id: t["id"].as_i64()?,
                    kind: kind.to_owned(),
                    lang: t["lang"].as_str().unwrap_or("").to_owned(),
                    title: t["title"].as_str().unwrap_or("").to_owned(),
                    selected: t["selected"].as_bool().unwrap_or(false),
                })
            })
            .collect()
    }

    /// Escolhe a faixa de áudio ou de legenda.
    pub(crate) fn set_track(&self, kind: &str, id: i64) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        let value = id.to_string();
        self.command(&["set", prop, &value]);
        self.mark_dirty();
    }

    /// Desliga o áudio ou a legenda.
    pub(crate) fn disable_track(&self, kind: &str) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        self.command(&["set", prop, "no"]);
        self.mark_dirty();
    }

    fn get_json(&self, name: &str) -> Option<serde_json::Value> {
        let key = CString::new(name).ok()?;
        let ptr = unsafe { (self.api.get_property_string)(self.handle, key.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.api.free)(ptr as *mut c_void) };
        serde_json::from_str(&text).ok()
    }

    /// Descarrega o arquivo.
    pub(crate) fn stop(&self) {
        self.command(&["stop"]);
        self.mark_dirty();
    }
}

/// Desenha a textura do vídeo na área do player.
///
/// # Safety
/// `gl` tem que ser o contexto corrente, o mesmo que criou `target` e `quad`.
unsafe fn blit(gl: &glow::Context, info: &egui::PaintCallbackInfo, target: &Target, quad: &Quad) {
    let px = info.viewport_in_pixels();
    unsafe {
        let clip = info.clip_rect_in_pixels();
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(px.left_px, px.from_bottom_px, px.width_px, px.height_px);
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(
            clip.left_px,
            clip.from_bottom_px,
            clip.width_px,
            clip.height_px,
        );
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::STENCIL_TEST);
        gl.disable(glow::CULL_FACE);
        gl.color_mask(true, true, true, true);
        gl.disable(glow::BLEND);

        gl.use_program(Some(quad.program));
        gl.bind_vertex_array(Some(quad.vao));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(target.tex));
        if let Some(loc) = quad.tex_uniform {
            gl.uniform_1_i32(Some(&loc), 0);
        }
        gl.draw_arrays(glow::TRIANGLE_FAN, 0, 4);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.enable(glow::BLEND);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Sem isto cada troca de episódio deixava um mpv vivo (threads + render context).
        unsafe {
            if !self.render_ctx.is_null() {
                (self.api.render_free)(self.render_ctx);
                self.render_ctx = std::ptr::null_mut();
            }
            if !self.handle.is_null() {
                (self.api.terminate_destroy)(self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

fn take_frame_dirty(dirty: &AtomicBool, target_recreated: bool) -> bool {
    dirty.swap(false, Ordering::AcqRel) || target_recreated
}

extern "C" fn update_repaint(ctx: *mut c_void) {
    if !ctx.is_null() {
        let sig = unsafe { &*(ctx as *const RepaintSignal) };
        sig.dirty.store(true, Ordering::Release);
        sig.ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests;
