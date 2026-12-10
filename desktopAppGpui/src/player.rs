//! Player embutido via libmpv (render API `sw` -> `gpui::RenderImage`),
//! com limites de cache/threads para manter RAM <= 350 MB em 1080p.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use smallvec::smallvec;

const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_EVENT_LOG_MESSAGE: c_int = 2;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_END_FILE_REASON_EOF: c_int = 0;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

#[repr(C)]
struct MpvRenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct MpvLogMessage {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
    log_level: c_int,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Track {
    pub id: i64,
    pub kind: String,
    pub lang: String,
    pub title: String,
    pub selected: bool,
}

impl Track {
    pub fn label(&self) -> String {
        let mut label = if !self.title.is_empty() {
            self.title.clone()
        } else if !self.lang.is_empty() {
            self.lang.to_uppercase()
        } else if self.kind == "audio" {
            "Áudio".to_owned()
        } else {
            "Legenda".to_owned()
        };
        if !self.lang.is_empty() && label != self.lang.to_uppercase() {
            label.push_str(&format!(" ({})", self.lang.to_uppercase()));
        }
        label
    }
}

pub struct MpvPlayer {
    _lib: libloading::Library,
    _stream: Option<crate::external::Stream>,
    handle: *mut c_void,
    render_ctx: *mut c_void,
    command_fn: unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int,
    get_property_fn: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_string_fn: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char,
    free_fn: unsafe extern "C" fn(*mut c_void),
    wait_event_fn: unsafe extern "C" fn(*mut c_void, f64) -> *const MpvEvent,
    render_fn: unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int,
    render_free_fn: unsafe extern "C" fn(*mut c_void),
    terminate_destroy_fn: unsafe extern "C" fn(*mut c_void),
    dirty: Arc<AtomicBool>,
    buf: Vec<u8>,
    ended: bool,
    last_error: Option<String>,
}

unsafe impl Send for MpvPlayer {}

extern "C" fn on_mpv_update(ctx: *mut c_void) {
    let flag = unsafe { &*(ctx as *const AtomicBool) };
    flag.store(true, Ordering::Release);
}

fn find_libmpv() -> Result<libloading::Library, String> {
    // Mesma busca do desktopApp (DOCS §4.6): env, exe e até 3 pastas acima,
    // vendor do desktopApp e, por último, o loader do sistema.
    #[cfg(windows)]
    const LIB_NAMES: &[&str] = &["libmpv-2.dll"];
    #[cfg(target_os = "macos")]
    const LIB_NAMES: &[&str] = &["libmpv.2.dylib", "libmpv.dylib"];
    #[cfg(all(unix, not(target_os = "macos")))]
    const LIB_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

    let mut tried: Vec<PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("ANIGUI_LIBMPV") {
        tried.push(PathBuf::from(custom));
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    let mut dirs: Vec<PathBuf> = exe_dir.iter().cloned().collect();
    if let Some(start) = &exe_dir {
        let mut up = start.as_path();
        for _ in 0..3 {
            let Some(parent) = up.parent() else { break };
            dirs.push(parent.to_path_buf());
            up = parent;
        }
    }
    for name in LIB_NAMES {
        for dir in &dirs {
            tried.push(dir.join(name));
        }
        #[cfg(target_os = "macos")]
        if let Some(dir) = &exe_dir {
            tried.push(dir.join("../Frameworks").join(name));
        }
        tried.push(PathBuf::from("desktopApp/vendor").join(name));
        // Atalho de dev: a release do egui deixa a DLL em desktopApp/target/release.
        tried.push(PathBuf::from("desktopApp/target/release").join(name));
        #[cfg(target_os = "macos")]
        for prefix in ["/opt/homebrew/lib", "/usr/local/lib"] {
            tried.push(PathBuf::from(prefix).join(name));
        }
    }
    let mut last = String::new();
    for cand in &tried {
        if !cand.exists() {
            continue;
        }
        match unsafe { libloading::Library::new(cand) } {
            Ok(lib) => return Ok(lib),
            Err(e) => last = format!("{}: {e}", cand.display()),
        }
    }
    for name in LIB_NAMES {
        if let Ok(lib) = unsafe { libloading::Library::new(name) } {
            return Ok(lib);
        }
    }
    eprintln!("libmpv: nenhum candidato carregou; tentados: {tried:?}");
    if last.is_empty() {
        Err("libmpv não encontrado: instale o pacote mpv/libmpv ou defina ANIGUI_LIBMPV.".to_owned())
    } else {
        eprintln!("libmpv: último erro: {last}");
        Err(format!("libmpv não carregou: {last}"))
    }
}

impl MpvPlayer {
    pub fn open(
        url_or_path: &str,
        initial_volume: f64,
        stream: Option<crate::external::Stream>,
    ) -> Result<Self, String> {
        let lib = find_libmpv()?;
        unsafe {
            let create_fn: unsafe extern "C" fn() -> *mut c_void =
                *lib.get(b"mpv_create\0").map_err(|e| e.to_string())?;
            let init_fn: unsafe extern "C" fn(*mut c_void) -> c_int =
                *lib.get(b"mpv_initialize\0").map_err(|e| e.to_string())?;
            let set_opt_fn: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int =
                *lib.get(b"mpv_set_option_string\0").map_err(|e| e.to_string())?;
            let request_log_fn: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int =
                *lib.get(b"mpv_request_log_messages\0").map_err(|e| e.to_string())?;
            let command_fn: unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int =
                *lib.get(b"mpv_command\0").map_err(|e| e.to_string())?;
            let get_property_fn: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int =
                *lib.get(b"mpv_get_property\0").map_err(|e| e.to_string())?;
            let get_property_string_fn: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char =
                *lib.get(b"mpv_get_property_string\0").map_err(|e| e.to_string())?;
            let free_fn: unsafe extern "C" fn(*mut c_void) =
                *lib.get(b"mpv_free\0").map_err(|e| e.to_string())?;
            let wait_event_fn: unsafe extern "C" fn(*mut c_void, f64) -> *const MpvEvent =
                *lib.get(b"mpv_wait_event\0").map_err(|e| e.to_string())?;
            let render_create_fn: unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> c_int =
                *lib.get(b"mpv_render_context_create\0").map_err(|e| e.to_string())?;
            let render_fn: unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int =
                *lib.get(b"mpv_render_context_render\0").map_err(|e| e.to_string())?;
            let render_set_update_fn: unsafe extern "C" fn(*mut c_void, Option<extern "C" fn(*mut c_void)>, *mut c_void) =
                *lib.get(b"mpv_render_context_set_update_callback\0").map_err(|e| e.to_string())?;
            let render_free_fn: unsafe extern "C" fn(*mut c_void) =
                *lib.get(b"mpv_render_context_free\0").map_err(|e| e.to_string())?;
            let terminate_destroy_fn: unsafe extern "C" fn(*mut c_void) =
                *lib.get(b"mpv_terminate_destroy\0").map_err(|e| e.to_string())?;

            let handle = create_fn();
            if handle.is_null() {
                return Err("mpv_create falhou".into());
            }

            let vol_str = format!("{:.0}", initial_volume.clamp(0.0, 150.0));
            let opts: Vec<(&str, &str)> = vec![
                ("vo", "libmpv"),
                ("hwdec", "auto-copy"),
                ("hwdec-extra-frames", "2"),
                ("vd-lavc-threads", "2"),
                ("cache", "yes"),
                ("demuxer-max-bytes", "20MiB"),
                ("demuxer-max-back-bytes", "4MiB"),
                ("cache-secs", "20"),
                ("demuxer-readahead-secs", "20"),
                ("keep-open", "yes"),
                ("audio-display", "no"),
                ("ytdl", "no"),
                ("sid", "auto"),
                ("aid", "auto"),
                ("volume", &vol_str),
            ];
            for (k, v) in opts {
                let ck = CString::new(k).map_err(|e| e.to_string())?;
                let cv = CString::new(v).map_err(|e| e.to_string())?;
                set_opt_fn(handle, ck.as_ptr(), cv.as_ptr());
            }

            if init_fn(handle) != 0 {
                terminate_destroy_fn(handle);
                return Err("mpv_initialize falhou".into());
            }
            request_log_fn(handle, c"error".as_ptr());

            let mut render_ctx: *mut c_void = std::ptr::null_mut();
            let mut params = [
                MpvRenderParam {
                    kind: MPV_RENDER_PARAM_API_TYPE,
                    data: c"sw".as_ptr() as *mut c_void,
                },
                MpvRenderParam {
                    kind: MPV_RENDER_PARAM_INVALID,
                    data: std::ptr::null_mut(),
                },
            ];
            if render_create_fn(&mut render_ctx, handle, params.as_mut_ptr()) != 0 {
                terminate_destroy_fn(handle);
                return Err("mpv_render_context_create(sw) falhou".into());
            }

            let dirty = Arc::new(AtomicBool::new(true));
            render_set_update_fn(
                render_ctx,
                Some(on_mpv_update),
                Arc::as_ptr(&dirty) as *mut c_void,
            );

            let c_path = CString::new(url_or_path).map_err(|e| e.to_string())?;
            let mut args = [c"loadfile".as_ptr(), c_path.as_ptr(), std::ptr::null()];
            command_fn(handle, args.as_mut_ptr());

            Ok(Self {
                _lib: lib,
                _stream: stream,
                handle,
                render_ctx,
                command_fn,
                get_property_fn,
                get_property_string_fn,
                free_fn,
                wait_event_fn,
                render_fn,
                render_free_fn,
                terminate_destroy_fn,
                dirty,
                buf: Vec::new(),
                ended: false,
                last_error: None,
            })
        }
    }

    pub fn poll_events(&mut self) -> Option<String> {
        loop {
            let ev = unsafe { (self.wait_event_fn)(self.handle, 0.0) };
            if ev.is_null() {
                break;
            }
            let (id, data) = unsafe { ((*ev).event_id, (*ev).data) };
            if id == 0 {
                break;
            }
            if id == MPV_EVENT_END_FILE && !data.is_null() {
                // Só o fim natural conta como EOF; erro de carga/stop não avança a fila.
                let ef = unsafe { &*(data as *const MpvEndFile) };
                if ef.reason == MPV_END_FILE_REASON_EOF {
                    self.ended = true;
                }
            } else if id == MPV_EVENT_LOG_MESSAGE && !data.is_null() {
                let msg = unsafe { &*(data as *const MpvLogMessage) };
                if !msg.text.is_null() {
                    let text = unsafe { CStr::from_ptr(msg.text) }
                        .to_string_lossy()
                        .trim()
                        .to_owned();
                    if !text.is_empty() {
                        self.last_error = Some(text);
                    }
                }
            }
        }
        self.last_error.clone()
    }

    pub fn render_frame(&mut self, width: u32, height: u32) -> Option<Arc<RenderImage>> {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return None;
        }
        let w = width.clamp(320, 2560);
        let h = height.clamp(180, 1440);
        let stride = (w as usize) * 4;
        let needed = stride * (h as usize);
        if self.buf.len() != needed {
            self.buf.resize(needed, 0);
        }

        let mut size = [w as c_int, h as c_int];
        let mut stride_c = stride;
        let mut params = [
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_FORMAT,
                data: c"bgra".as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride_c as *mut usize) as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_POINTER,
                data: self.buf.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        let rc = unsafe { (self.render_fn)(self.render_ctx, params.as_mut_ptr()) };
        if rc != 0 {
            return None;
        }
        let img_buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_raw(w, h, self.buf.clone())?;
        let frame = Frame::new(img_buf);
        Some(Arc::new(RenderImage::new(smallvec![frame])))
    }

    pub fn command(&self, args: &[&str]) {
        let mut owned: Vec<CString> = match args.iter().map(|s| CString::new(*s)).collect() {
            Ok(v) => v,
            Err(_) => return,
        };
        let mut ptrs: Vec<*const c_char> = owned.iter_mut().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.command_fn)(self.handle, ptrs.as_mut_ptr()) };
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let key = CString::new(name).ok()?;
        let mut val = 0f64;
        let code = unsafe {
            (self.get_property_fn)(
                self.handle,
                key.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut f64) as *mut c_void,
            )
        };
        (code == 0).then_some(val)
    }

    fn get_flag(&self, name: &str) -> Option<bool> {
        let key = CString::new(name).ok()?;
        let mut val: c_int = 0;
        let code = unsafe {
            (self.get_property_fn)(
                self.handle,
                key.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut val as *mut c_int) as *mut c_void,
            )
        };
        (code == 0).then_some(val != 0)
    }

    fn get_json(&self, name: &str) -> Option<serde_json::Value> {
        let key = CString::new(name).ok()?;
        let ptr = unsafe { (self.get_property_string_fn)(self.handle, key.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
        unsafe { (self.free_fn)(ptr as *mut c_void) };
        serde_json::from_str(&text).ok()
    }

    pub fn time_pos(&self) -> f64 {
        self.get_double("time-pos").unwrap_or(0.0).max(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_double("duration").unwrap_or(0.0).max(0.0)
    }

    pub fn paused(&self) -> bool {
        self.get_flag("pause").unwrap_or(false)
    }

    pub fn set_pause(&self, paused: bool) {
        self.command(&["set", "pause", if paused { "yes" } else { "no" }]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn toggle_pause(&self) {
        self.set_pause(!self.paused());
    }

    pub fn seek_exact(&self, seconds: f64) {
        let v = format!("{:.3}", seconds.max(0.0));
        self.command(&["seek", &v, "absolute+exact"]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn skip(&self, seconds: f64) {
        self.command(&["seek", &format!("{seconds:.0}"), "relative+exact"]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn volume(&self) -> f64 {
        self.get_double("volume").unwrap_or(70.0)
    }

    pub fn set_volume(&self, value: f64) {
        let v = value.clamp(0.0, 150.0);
        self.command(&["set", "volume", &format!("{v:.0}")]);
    }

    pub fn cache_ahead(&self) -> f64 {
        self.get_double("demuxer-cache-time").unwrap_or(0.0).max(0.0)
    }

    pub fn speed(&self) -> f64 {
        self.get_double("speed").unwrap_or(1.0)
    }

    pub fn set_speed(&self, speed: f64) {
        self.command(&["set", "speed", &format!("{speed}")]);
    }

    pub fn seek(&self, seconds: f64) {
        let v = format!("{seconds:.3}");
        self.command(&["seek", &v, "absolute"]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn set_sub_pos(&self, percent: f64) {
        self.command(&["set", "sub-pos", &format!("{percent:.1}")]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn muted(&self) -> bool {
        self.get_flag("mute").unwrap_or(false)
    }

    pub fn toggle_mute(&self) {
        self.command(&["set", "mute", if self.muted() { "no" } else { "yes" }]);
    }

    pub fn chapters(&self) -> Vec<Chapter> {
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

    pub fn tracks(&self) -> Vec<Track> {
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

    pub fn set_track(&self, kind: &str, id: i64) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        self.command(&["set", prop, &id.to_string()]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn disable_track(&self, kind: &str) {
        let prop = if kind == "audio" { "aid" } else { "sid" };
        self.command(&["set", prop, "no"]);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn eof(&self) -> bool {
        self.ended || self.get_flag("eof-reached").unwrap_or(false)
    }

    pub fn stop(&self) {
        self.command(&["stop"]);
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        unsafe {
            if !self.render_ctx.is_null() {
                (self.render_free_fn)(self.render_ctx);
                self.render_ctx = std::ptr::null_mut();
            }
            if !self.handle.is_null() {
                (self.terminate_destroy_fn)(self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }
}
