//! Spike isolado da Fase 1: valida `gpui` oficial + `libmpv` (render API `sw` -> `RenderImage`)
//! com tokens de `DESIGN.md` e `DESIGN-TWICESTANS.md` e medição de RAM privada.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui::{
    App, Bounds, Context, ImageSource, RenderImage, SharedString,
    Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, size,
};
use smallvec::smallvec;

const MAX_VIDEO_W: u32 = 1920;
const MAX_VIDEO_H: u32 = 1080;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpikeTheme {
    AnitsuDark,
    Twice,
}

impl SpikeTheme {
    fn bg(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0x0a0a0c),
            Self::Twice => rgb(0xfff4ec),
        }
    }
    fn surface(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0x121215),
            Self::Twice => rgb(0xffffff),
        }
    }
    fn border(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0x27272a),
            Self::Twice => rgb(0x2a0f22),
        }
    }
    fn fg(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0xdbdcdd),
            Self::Twice => rgb(0x2a0f22),
        }
    }
    fn muted(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0x71717a),
            Self::Twice => rgb(0x6b4a5e),
        }
    }
    fn primary(self) -> gpui::Rgba {
        match self {
            Self::AnitsuDark => rgb(0xc41e3a),
            Self::Twice => rgb(0xff5fa2),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::AnitsuDark => "Anitsu Dark",
            Self::Twice => "TWICE",
        }
    }
}

#[repr(C)]
struct MpvRenderParam {
    kind: c_int,
    data: *mut c_void,
}

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

struct MpvHandle {
    _lib: libloading::Library,
    handle: *mut c_void,
    render_ctx: *mut c_void,
    render: unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int,
    render_free: unsafe extern "C" fn(*mut c_void),
    command: unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int,
    terminate_destroy: unsafe extern "C" fn(*mut c_void),
    dirty: Arc<std::sync::atomic::AtomicBool>,
    buf: Vec<u8>,
}

unsafe impl Send for MpvHandle {}

extern "C" fn on_mpv_update(ctx: *mut c_void) {
    let flag = unsafe { &*(ctx as *const std::sync::atomic::AtomicBool) };
    flag.store(true, std::sync::atomic::Ordering::Release);
}

impl MpvHandle {
    fn open(path_or_url: &str) -> Result<Self, String> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(windows)]
        let candidates = [
            exe_dir.join("libmpv-2.dll"),
            PathBuf::from("desktopApp/target/release/libmpv-2.dll"),
            PathBuf::from("libmpv-2.dll"),
        ];
        #[cfg(target_os = "macos")]
        let candidates = [
            exe_dir.join("libmpv.2.dylib"),
            PathBuf::from("/opt/homebrew/lib/libmpv.2.dylib"),
            PathBuf::from("/usr/local/lib/libmpv.2.dylib"),
        ];
        #[cfg(target_os = "linux")]
        let candidates = [
            exe_dir.join("libmpv.so.2"),
            PathBuf::from("libmpv.so.2"),
            PathBuf::from("libmpv.so"),
        ];

        let lib = candidates
            .iter()
            .find_map(|p| unsafe { libloading::Library::new(p).ok() })
            .ok_or_else(|| "libmpv não encontrada para o spike".to_owned())?;

        unsafe {
            let create: unsafe extern "C" fn() -> *mut c_void = *lib.get(b"mpv_create\0").map_err(|e| e.to_string())?;
            let init: unsafe extern "C" fn(*mut c_void) -> c_int = *lib.get(b"mpv_initialize\0").map_err(|e| e.to_string())?;
            let set_opt: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int =
                *lib.get(b"mpv_set_option_string\0").map_err(|e| e.to_string())?;
            let command: unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int =
                *lib.get(b"mpv_command\0").map_err(|e| e.to_string())?;
            let render_create: unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> c_int =
                *lib.get(b"mpv_render_context_create\0").map_err(|e| e.to_string())?;
            let render: unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int =
                *lib.get(b"mpv_render_context_render\0").map_err(|e| e.to_string())?;
            let render_set_update: unsafe extern "C" fn(*mut c_void, Option<extern "C" fn(*mut c_void)>, *mut c_void) =
                *lib.get(b"mpv_render_context_set_update_callback\0").map_err(|e| e.to_string())?;
            let render_free: unsafe extern "C" fn(*mut c_void) =
                *lib.get(b"mpv_render_context_free\0").map_err(|e| e.to_string())?;
            let terminate_destroy: unsafe extern "C" fn(*mut c_void) =
                *lib.get(b"mpv_terminate_destroy\0").map_err(|e| e.to_string())?;

            let handle = create();
            if handle.is_null() {
                return Err("mpv_create falhou".into());
            }
            for (k, v) in [
                ("vo", "libmpv"),
                ("hwdec", "auto-copy"),
                ("hwdec-extra-frames", "2"),
                // Limita threads de decodificação HEVC para não alocar buffers DPB em excesso em CPUs de muitos núcleos.
                ("vd-lavc-threads", "2"),
                ("cache", "yes"),
                ("demuxer-max-bytes", "20MiB"),
                ("demuxer-max-back-bytes", "4MiB"),
                ("cache-secs", "20"),
                ("demuxer-readahead-secs", "20"),
                ("keep-open", "yes"),
                ("ytdl", "no"),
            ] {
                let ck = CString::new(k).unwrap();
                let cv = CString::new(v).unwrap();
                set_opt(handle, ck.as_ptr(), cv.as_ptr());
            }
            if init(handle) != 0 {
                terminate_destroy(handle);
                return Err("mpv_initialize falhou".into());
            }

            let mut render_ctx = std::ptr::null_mut();
            let mut params = [
                MpvRenderParam { kind: MPV_RENDER_PARAM_API_TYPE, data: c"sw".as_ptr() as *mut c_void },
                MpvRenderParam { kind: MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
            ];
            if render_create(&mut render_ctx, handle, params.as_mut_ptr()) < 0 {
                terminate_destroy(handle);
                return Err("mpv_render_context_create(sw) falhou".into());
            }

            let dirty = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let dirty_ptr = Arc::as_ptr(&dirty) as *mut c_void;
            render_set_update(render_ctx, Some(on_mpv_update), dirty_ptr);

            let cmd_load = CString::new("loadfile").unwrap();
            let cmd_arg = CString::new(path_or_url).unwrap();
            let mut args = [cmd_load.as_ptr(), cmd_arg.as_ptr(), std::ptr::null()];
            command(handle, args.as_mut_ptr());

            Ok(Self {
                _lib: lib,
                handle,
                render_ctx,
                render,
                render_free,
                command,
                terminate_destroy,
                dirty,
                buf: Vec::new(),
            })
        }
    }

    fn render_if_dirty(&mut self, w: u32, h: u32) -> Option<Arc<RenderImage>> {
        if !self.dirty.swap(false, std::sync::atomic::Ordering::AcqRel) {
            return None;
        }
        let w = w.clamp(64, MAX_VIDEO_W);
        let h = h.clamp(64, MAX_VIDEO_H);
        let need = (w * h * 4) as usize;
        if self.buf.len() < need {
            self.buf.resize(need, 0);
        }
        let mut size = [w as c_int, h as c_int];
        let mut stride = (w * 4) as usize;
        // GPUI RenderImage espera BGRA8 em image::RgbaImage internamente.
        let mut fmt = CStr::from_bytes_with_nul(b"bgra\0").unwrap().as_ptr() as *mut c_void;
        let mut params = [
            MpvRenderParam { kind: MPV_RENDER_PARAM_SW_SIZE, data: size.as_mut_ptr() as *mut c_void },
            MpvRenderParam { kind: MPV_RENDER_PARAM_SW_FORMAT, data: fmt },
            MpvRenderParam { kind: MPV_RENDER_PARAM_SW_STRIDE, data: &mut stride as *mut usize as *mut c_void },
            MpvRenderParam { kind: MPV_RENDER_PARAM_SW_POINTER, data: self.buf.as_mut_ptr() as *mut c_void },
            MpvRenderParam { kind: MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
        ];
        let rc = unsafe { (self.render)(self.render_ctx, params.as_mut_ptr()) };
        let _ = &mut fmt;
        if rc < 0 {
            return None;
        }
        let img = image::RgbaImage::from_raw(w, h, self.buf[..need].to_vec())?;
        Some(Arc::new(RenderImage::new(smallvec![image::Frame::new(img)])))
    }
}

impl Drop for MpvHandle {
    fn drop(&mut self) {
        unsafe {
            let stop = CString::new("stop").unwrap();
            let mut args = [stop.as_ptr(), std::ptr::null()];
            (self.command)(self.handle, args.as_mut_ptr());
            (self.render_free)(self.render_ctx);
            (self.terminate_destroy)(self.handle);
        }
    }
}

#[cfg(windows)]
fn private_mb() -> u64 {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_ws: usize,
        ws: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(h: *mut c_void, p: *mut Counters, cb: u32) -> i32;
    }
    let mut c = std::mem::MaybeUninit::<Counters>::zeroed();
    let ptr = c.as_mut_ptr();
    unsafe {
        (*ptr).cb = std::mem::size_of::<Counters>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), ptr, (*ptr).cb) != 0 {
            ((*ptr).private_usage as u64) / (1024 * 1024)
        } else {
            0
        }
    }
}

#[cfg(not(windows))]
fn private_mb() -> u64 {
    0
}

struct SpikeView {
    theme: SpikeTheme,
    mpv: Arc<Mutex<Option<MpvHandle>>>,
    frame: Option<Arc<RenderImage>>,
    status: SharedString,
}

impl Render for SpikeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Ok(mut guard) = self.mpv.lock() {
            if let Some(mpv) = guard.as_mut() {
                if let Some(next_frame) = mpv.render_if_dirty(1280, 720) {
                    if let Some(prev) = self.frame.replace(next_frame) {
                        let _ = window.drop_image(prev);
                    }
                }
                window.request_animation_frame();
            }
        }

        let t = self.theme;
        let ram = private_mb();
        let video_el = if let Some(frame) = self.frame.clone() {
            img(ImageSource::Render(frame))
                .w_full()
                .h_full()
                .rounded(px(12.0))
                .into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(t.muted())
                .child(self.status.clone())
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(t.bg())
            .text_color(t.fg())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .rounded(px(12.0))
                    .bg(t.surface())
                    .border_1()
                    .border_color(t.border())
                    .child(format!("AniGUI GPUI Spike · Tema: {} · RAM: {} MB", t.label(), ram))
                    .child(
                        div()
                            .id("toggle-theme")
                            .px_3()
                            .py_1()
                            .rounded(px(8.0))
                            .bg(t.primary())
                            .text_color(rgb(0xffffff))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.theme = match this.theme {
                                    SpikeTheme::AnitsuDark => SpikeTheme::Twice,
                                    SpikeTheme::Twice => SpikeTheme::AnitsuDark,
                                };
                                cx.notify();
                            }))
                            .child("Trocar Tema"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .rounded(px(12.0))
                    .bg(t.surface())
                    .border_1()
                    .border_color(t.border())
                    .overflow_hidden()
                    .child(video_el),
            )
    }
}

fn main() {
    let media = std::env::args().nth(1);
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
        let mpv_res = media.as_deref().map(MpvHandle::open);
        let (mpv, status) = match mpv_res {
            Some(Ok(h)) => (Some(h), SharedString::from("Carregando vídeo...")),
            Some(Err(e)) => (None, SharedString::from(format!("Erro libmpv: {e}"))),
            None => (
                None,
                SharedString::from("Passe um arquivo/URL como argumento para testar vídeo (libmpv sw -> RenderImage)."),
            ),
        };
        let mpv = Arc::new(Mutex::new(mpv));
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| SpikeView {
                    theme: SpikeTheme::AnitsuDark,
                    mpv,
                    frame: None,
                    status,
                })
            },
        )
        .detach_and_log_err(cx);
    });
}
