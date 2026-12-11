//! AniGUI Desktop (GPUI Kit) — v0.7.0-dev.3
//! Layout 1:1 com o AniGUI desktop (`browser_panel` + `transfer_panel`),
//! ícones SVG Lucide (`gpui-kit-assets`), `Input` nativo (`gpui-component`),
//! paleta 1:1 de DESIGN.md (Anitsu Dark/Light) e DESIGN-TWICESTANS.md (Twice Stans).

#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

#[path = "../../desktopApp/src/anitsu.rs"]
mod anitsu;
#[path = "../../desktopApp/src/auth.rs"]
mod auth;
#[path = "../../desktopApp/src/catalog.rs"]
mod catalog;
#[path = "../../desktopApp/src/config.rs"]
mod config;
#[path = "../../desktopApp/src/downloads.rs"]
mod downloads;
#[path = "../../desktopApp/src/external.rs"]
mod external;
#[path = "../../desktopApp/src/history.rs"]
mod history;
#[path = "../../desktopApp/src/media.rs"]
mod media;
#[path = "../../desktopApp/src/playlist.rs"]
mod playlist;
#[path = "../../desktopApp/src/presence.rs"]
mod presence;
#[path = "../../desktopApp/src/settings.rs"]
mod settings;
#[path = "../../desktopApp/src/vault.rs"]
mod vault;

mod icons;
mod player;
mod theme;

pub fn downloads_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir);
    base.join("AniGUI")
}

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use anitsu::{DirectoryListing, FileInfo, SearchResponse};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Root, Theme as KitTheme, ThemeMode as KitThemeMode};
use gpui_kit::{
    App, AsyncApp, Bounds, ClickEvent, Context, Entity, FocusHandle, ImageSource, KeyDownEvent,
    deferred,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, KeyUpEvent, Pixels, Point,
    RenderImage,
    SharedString, Subscription,
    WeakEntity, Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgba, size,
};
use icons::{AniAssets, AniIcon, icon};
use image::Frame;
use serde_json::Value;
use smallvec::smallvec;
use theme::{Palette, ThemeMode};

fn sync_kit_theme(mode: ThemeMode, p: Palette, window: Option<&mut Window>, cx: &mut App) {
    let kit_mode = match mode {
        ThemeMode::Dark => KitThemeMode::Dark,
        ThemeMode::Light | ThemeMode::Twice => KitThemeMode::Light,
    };
    KitTheme::change(kit_mode, window, cx);
    let th = KitTheme::global_mut(cx);
    th.background = p.bg;
    th.foreground = p.fg_bright;
    th.input = if mode == ThemeMode::Twice {
        gpui_kit::rgb(0xffffff).into()
    } else {
        p.bg
    };
    th.muted_foreground = p.fg_muted;
    th.ring = p.primary;
    if mode == ThemeMode::Twice {
        th.border = gpui_kit::transparent_black();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavSection {
    Browse,
    Catalog,
    Playlist(u64),
}

#[derive(Clone)]
enum CtxTarget {
    File {
        remote: String,
        name: String,
        size: i64,
    },
    Folder {
        path: String,
        name: String,
    },
}

#[derive(Clone)]
struct CtxMenu {
    target: CtxTarget,
    pos: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    Settings,
    About,
}

enum Phase {
    Loading,
    LoggedOut,
    LoggingIn,
    Ready,
    Error(String),
}

enum Msg {
    Loaded {
        session: Value,
        listing: DirectoryListing,
        path: String,
    },
    LoggedOut,
    SessionExpired(String),
    Failed(String),
    Searched(Result<SearchResponse, String>),
    CatalogReady(Vec<catalog::Entry>),
    CatalogProgress(usize, usize),
    LoginUrl(String),
    CatalogFailed(String),
    CoverReady {
        id: i64,
        image: Option<Arc<RenderImage>>,
        weight: u64,
    },
    ReaderReady {
        title: String,
        path: PathBuf,
        pages: Vec<String>,
        first_page: Arc<RenderImage>,
    },
    ReaderPage {
        index: usize,
        image: Arc<RenderImage>,
    },
    ReaderFailed(String),
    ProfileReady {
        avatar: Option<Arc<RenderImage>>,
        discord_name: Option<String>,
    },
    FolderPlan {
        name: String,
        dirs_only: bool,
        dirs: Vec<String>,
        files: Vec<(String, String, i64)>,
    },
}

fn client_for(session: &mut Value) -> Result<anitsu::Client, String> {
    if auth::needs_refresh(session, auth::now()) {
        let refreshed = auth::refresh(session).map_err(|e| format!("Sessão expirada: {e}"))?;
        *session = auth::merge_refresh(session, refreshed);
        let json = serde_json::to_string(session).map_err(|e| e.to_string())?;
        let _ = vault::save(&json);
    }
    let cookie = auth::cookie_from_session(session).map_err(|e| e.to_string())?;
    anitsu::Client::new(anitsu::default_base(), &cookie).map_err(|e| e.to_string())
}

fn sort_listing(listing: &mut DirectoryListing) {
    listing.files.sort_by(|a, b| {
        b.is_directory
            .cmp(&a.is_directory)
            .then_with(|| media::natural_cmp(&a.name, &b.name))
    });
}

fn session_display_name(session: &Value) -> String {
    for ptr in [
        "/user/user_metadata/full_name",
        "/user/user_metadata/name",
        "/user/user_metadata/preferred_username",
        "/user/user_metadata/custom_claims/global_name",
        "/user/email",
    ] {
        if let Some(v) = session.pointer(ptr).and_then(|v| v.as_str()) {
            if !v.trim().is_empty() {
                return v.trim().to_owned();
            }
        }
    }
    "Conta".to_owned()
}

/// Nome de exibição do Discord (`global_name`), não o `@`.
fn fetch_discord_name(session: &Value) -> Option<String> {
    let token = session["provider_token"].as_str()?;
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("AniGUI/0.3")
        .build()
        .ok()?;
    let body: Value = http
        .get("https://discord.com/api/users/@me")
        .bearer_auth(token)
        .send()
        .ok()?
        .json()
        .ok()?;
    body["global_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| body["username"].as_str())
        .map(|s| s.trim().to_owned())
}

fn format_size_1dp(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = bytes as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < units.len() {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", units[i])
}

fn format_date_pt(s: &str) -> String {
    const MONTHS: [&str; 12] = [
        "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
        "dez.",
    ];
    let date = s.get(0..10).unwrap_or(s);
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<usize>(),
            parts[2].parse::<u32>(),
        ) {
            if (1..=12).contains(&m) {
                return format!("{d} de {} de {y}", MONTHS[m - 1]);
            }
        }
    }
    s.to_owned()
}

fn format_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn stream_url_for(remote: &str) -> Result<String, String> {
    let base = format!("{}/api/download", anitsu::default_base());
    let url = url::Url::parse_with_params(&base, &[("path", remote)]).map_err(|e| e.to_string())?;
    Ok(url.to_string())
}

/// Fonte do player embutido: com sessão, a mídia remota vai pelo proxy local
/// (`external::start_proxy`) porque o libmpv empacotado não tem CA store no
/// Windows e HTTPS direto morre em erro SSL (DOCS §4.5). O `Stream` devolvido
/// precisa viver enquanto o player existir — ele vai para dentro do `MpvPlayer`.
fn player_source(
    remote: &str,
    cookie: Option<&str>,
) -> Result<(String, Option<external::Stream>), String> {
    match cookie {
        Some(c) => external::start_proxy(remote, c).map(|(url, s)| (url, Some(s))),
        None => stream_url_for(remote).map(|url| (url, None)),
    }
}

fn scan_folder(
    client: &anitsu::Client,
    root: &str,
    seen: &std::sync::atomic::AtomicUsize,
) -> Result<(Vec<String>, Vec<(String, String, i64)>), String> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut pending = vec![(root.to_owned(), String::new())];
    while let Some((path, rel)) = pending.pop() {
        let listing = client.list(&path).map_err(|e| e.to_string())?;
        for f in listing.files {
            let child_rel = if rel.is_empty() {
                f.name.clone()
            } else {
                format!("{rel}/{}", f.name)
            };
            let child = media::join_path(&path, &f.name);
            if f.is_directory {
                dirs.push(child_rel.clone());
                pending.push((child, child_rel));
            } else if media::is_downloadable(&f.name) {
                files.push((child, child_rel, f.size));
            }
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    // De cima para baixo, como a pasta aparece no AniGUI.
    files.sort_by(|a, b| media::natural_cmp(&a.1, &b.1));
    Ok((dirs, files))
}

#[derive(Clone, Copy)]
struct TableCols {
    size_w: f32,
    date_w: f32,
}

fn table_cols(content_w: f32) -> TableCols {
    let inner_w = (content_w - 2.0).max(1.0);
    TableCols {
        size_w: (inner_w * 0.18).clamp(90.0, 187.0),
        date_w: (inner_w * 0.22).clamp(110.0, 237.0),
    }
}

fn twice_dots_el(p: Palette) -> gpui_kit::AnyElement {
    if p.mode != ThemeMode::Twice {
        return div().into_any_element();
    }
    gpui_kit::canvas(
        |_bounds, _window, _cx| (),
        |bounds, _state, window, _cx| {
            let dot_color: gpui_kit::Hsla = gpui_kit::rgba(0xff5fa238).into();
            let mut y = bounds.top() + px(11.0);
            while y < bounds.bottom() {
                let mut x = bounds.left() + px(11.0);
                while x < bounds.right() {
                    let dot = gpui_kit::Bounds {
                        origin: gpui_kit::Point { x, y },
                        size: gpui_kit::Size {
                            width: px(2.4),
                            height: px(2.4),
                        },
                    };
                    window.paint_quad(gpui_kit::PaintQuad {
                        bounds: dot,
                        background: dot_color.into(),
                        border_widths: gpui_kit::Edges::default(),
                        border_color: gpui_kit::transparent_black(),
                        corner_radii: gpui_kit::Corners {
                            top_left: px(1.2),
                            top_right: px(1.2),
                            bottom_left: px(1.2),
                            bottom_right: px(1.2),
                        },
                        border_style: gpui_kit::BorderStyle::Solid,
                    });
                    x += px(22.0);
                }
                y += px(22.0);
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

fn checkbox_visual(p: Palette, checked: bool) -> gpui_kit::AnyElement {
    div()
        .w(px(20.0))
        .h(px(20.0))
        .rounded_sm()
        .when(p.mode == ThemeMode::Twice, |el| el.rounded(px(6.0)))
        .flex()
        .items_center()
        .justify_center()
        .bg(if checked { p.primary } else { p.surface })
        .border_2()
        .border_color(if checked { p.primary } else { p.border })
        .child(if checked {
            icon(AniIcon::Check, 14.0, p.primary_fg).into_any_element()
        } else {
            div().into_any_element()
        })
        .into_any_element()
}

fn count_badge(p: Palette, ic: AniIcon, count: usize, label: &str) -> gpui_kit::AnyElement {
    let twice = p.mode == ThemeMode::Twice;
    let is_pastas = label == "pastas";
    let apricot: gpui_kit::Hsla = gpui_kit::rgb(0xfcc89b).into();
    let ink2: gpui_kit::Hsla = gpui_kit::rgb(0x2a0f22).into();
    let white_h = gpui_kit::Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 };
    div()
        .h(px(30.0))
        .px_3()
        .rounded_full()
        .bg(if twice {
            if is_pastas { p.primary } else { apricot }
        } else {
            p.surface_elevated
        })
        .flex()
        .items_center()
        .gap_2()
        .child(icon(
            ic,
            12.0,
            if twice && !is_pastas {
                ink2
            } else if twice {
                white_h
            } else {
                p.fg_muted
            },
        ))
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(if twice && !is_pastas {
                    ink2
                } else if twice {
                    white_h
                } else {
                    p.fg_bright
                })
                .child(format!("{count}")),
        )
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(if twice && !is_pastas {
                    ink2
                } else if twice {
                    white_h
                } else {
                    p.fg_muted
                })
                .child(label.to_owned()),
        )
        .into_any_element()
}

fn footer_btn<V: 'static>(
    p: Palette,
    id: &'static str,
    label: &str,
    w: f32,
    h: f32,
    enabled: bool,
    primary: bool,
    cx: &mut Context<V>,
    act: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> gpui_kit::AnyElement {
    let mut btn = div()
        .id(id)
        .w(px(w))
        .h(px(h))
        .rounded_lg()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(if enabled { 1.0 } else { 0.45 })
        .bg(if primary { p.primary } else { p.surface_elevated })
        .border_1()
        .border_color(if primary { p.primary } else { p.border })
        .hover(|s| {
            if primary {
                s.bg(p.primary_hover)
            } else {
                s.bg(p.surface_hover)
            }
        })
        .text_sm()
        .font_weight(if primary {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .text_color(if primary { p.primary_fg } else { p.fg })
        .on_click(cx.listener(move |this, _, _, cx| {
            if enabled {
                act(this, cx);
            }
        }))
        .child(label.to_owned());
    if p.mode == ThemeMode::Twice {
        btn = btn
            .rounded_full()
            .border_2()
            .border_color(gpui_kit::rgb(0x2a0f22));
    }
    btn.into_any_element()
}

fn columns_for_width(width: f32) -> usize {
    if width >= 1024.0 {
        3
    } else if width >= 640.0 {
        2
    } else {
        1
    }
}

// Diálogo nativo de arquivo (comdlg32), sem dependência nova — portado do desktopApp (egui).
#[cfg(target_os = "windows")]
#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    hwnd_owner: *mut core::ffi::c_void,
    instance: *mut core::ffi::c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    def_ext: *const u16,
    custom_data: usize,
    hook: *mut core::ffi::c_void,
    template_name: *const u16,
    reserved: *mut core::ffi::c_void,
    reserved2: u32,
    flags_ex: u32,
}

#[cfg(target_os = "windows")]
fn pick_image() -> Option<std::path::PathBuf> {
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    let filter: Vec<u16> = "Imagens\0*.png;*.jpg;*.jpeg\0Todos os arquivos\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Escolher capa\0".encode_utf16().collect();
    let mut file = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        instance: std::ptr::null_mut(),
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: title.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        custom_data: 0,
        hook: std::ptr::null_mut(),
        template_name: std::ptr::null(),
        reserved: std::ptr::null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    // SAFETY: layout e ordem dos campos espelham OPENFILENAMEW; os buffers vivem até o retorno.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

#[cfg(target_os = "macos")]
fn pick_image() -> Option<std::path::PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Escolher capa" of type {"public.png","public.jpeg"})"#;
    let out = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn pick_image() -> Option<std::path::PathBuf> {
    let zenity = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Escolher capa",
            "--file-filter=Imagens | *.png *.jpg *.jpeg",
        ])
        .output();
    let out = match zenity {
        Ok(o) if o.status.success() => o,
        _ => std::process::Command::new("kdialog")
            .args([
                "--title",
                "Escolher capa",
                "--getopenfilename",
                "",
                "*.png *.jpg *.jpeg",
            ])
            .output()
            .ok()?,
    };
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

fn split_hits<'a>(
    results: &'a [anitsu::SearchResult],
    query: &str,
) -> (Vec<&'a anitsu::SearchResult>, Vec<&'a anitsu::SearchResult>) {
    let mut matched = Vec::new();
    let mut others = Vec::new();
    for r in results {
        if catalog::matches(&r.name, query) || catalog::matches(&r.path, query) {
            matched.push(r);
        } else {
            others.push(r);
        }
    }
    (matched, others)
}

fn decode_render_image(bytes: &[u8]) -> Option<(Arc<RenderImage>, u64)> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let mut rgba = dyn_img.into_rgba8();
    for px_chunk in rgba.chunks_exact_mut(4) {
        px_chunk.swap(0, 2);
    }
    let weight = rgba.as_raw().len() as u64;
    let frame = Frame::new(rgba);
    Some((Arc::new(RenderImage::new(smallvec![frame])), weight))
}

fn rgba_to_render_image(mut rgba: image::RgbaImage) -> Arc<RenderImage> {
    for px_chunk in rgba.chunks_exact_mut(4) {
        px_chunk.swap(0, 2);
    }
    let frame = Frame::new(rgba);
    Arc::new(RenderImage::new(smallvec![frame]))
}

fn fetch_avatar(session: &Value) -> Option<Arc<RenderImage>> {
    let url = [
        "/user/user_metadata/avatar_url",
        "/user/user_metadata/picture",
        "/user/identities/0/identity_data/avatar_url",
    ]
    .into_iter()
    .find_map(|ptr| session.pointer(ptr).and_then(|v| v.as_str()))
    .filter(|u| u.starts_with("https://"))?;
    let bytes = reqwest::blocking::get(url).ok()?.bytes().ok()?;
    decode_render_image(&bytes).map(|(img, _)| img)
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum PickerFrom {
    #[default]
    Folder,
    Selected,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayerMenu {
    Main,
    Audio,
    Sub,
    Speed,
}

/// Volume pelas setas: toque aplica 5%; segurando, 10% a partir de 1 s, a cada 0,25 s (como no egui).
#[derive(Clone, Copy)]
struct VolumeKeys {
    pressed_at: Option<Instant>,
    dir: f64,
    next_at: Instant,
}

impl Default for VolumeKeys {
    fn default() -> Self {
        Self {
            pressed_at: None,
            dir: 0.0,
            next_at: Instant::now(),
        }
    }
}

impl VolumeKeys {
    fn step(&mut self, dir: f64, held: bool, now: Instant, current: f64) -> Option<f64> {
        if dir != 0.0 && self.pressed_at.is_none() {
            self.pressed_at = Some(now);
            self.dir = dir;
            self.next_at = now + Duration::from_secs_f64(1.0);
            return Some((current + dir * 5.0).clamp(0.0, 100.0));
        }
        if self.pressed_at.is_none() {
            return None;
        }
        if !held {
            self.pressed_at = None;
            return None;
        }
        if now >= self.next_at {
            self.next_at = now + Duration::from_millis(250);
            return Some((current + self.dir * 10.0).clamp(0.0, 100.0));
        }
        None
    }
}

#[derive(Clone, Copy)]
struct PlayerGeom {
    win_w: f32,
    card_x: f32,
    card_y: f32,
    card_w: f32,
    card_h: f32,
    video_x: f32,
    video_y: f32,
    video_w: f32,
    video_h: f32,
    bar_top: f32,
    row_top: f32,
    row_x: f32,
    row_w: f32,
    track_x: f32,
    time_l_x: f32,
    time_r_x: f32,
    track_y: f32,
    track_w: f32,
    gear_x: f32,
}

fn player_geom_of(win_w: f32, win_h: f32, fullscreen: bool) -> PlayerGeom {
    let (card_x, card_y, card_w, card_h) = if fullscreen {
        (0.0, 0.0, win_w, win_h)
    } else {
        let cw = (win_w - 80.0).min(1100.0).max(1.0);
        let ch = (win_h - 80.0).min(760.0).max(1.0);
        ((win_w - cw) / 2.0, (win_h - ch) / 2.0, cw, ch)
    };
    let (vw, vh) = if card_w / card_h.max(1.0) > 16.0 / 9.0 {
        (card_h * 16.0 / 9.0, card_h)
    } else {
        (card_w, card_w * 9.0 / 16.0)
    };
    let video_x = card_x + (card_w - vw) / 2.0;
    let video_y = card_y + (card_h - vh) / 2.0;
    let bar_top = video_y + vh - 116.0;
    let row_top = bar_top + 20.0;
    let row_x = video_x + 20.0;
    let row_w = (vw - 40.0).max(1.0);
    let time_l_x = video_x + 20.0;
    let time_r_x = video_x + vw - 20.0 - 100.0;
    let track_x = time_l_x + 100.0 + 10.0;
    PlayerGeom {
        win_w,
        card_x,
        card_y,
        card_w,
        card_h,
        video_x,
        video_y,
        video_w: vw,
        video_h: vh,
        bar_top,
        row_top,
        row_x,
        row_w,
        track_x,
        time_l_x,
        time_r_x,
        track_y: row_top + 44.0 + 16.5 - 2.0,
        track_w: (time_r_x - 10.0 - track_x).max(8.0),
        gear_x: row_x + row_w - 88.0,
    }
}

fn menu_row_count(menu: PlayerMenu, tracks: &[player::Track], has_prev: bool) -> usize {
    match menu {
        PlayerMenu::Main => 3 + usize::from(has_prev),
        PlayerMenu::Audio => 1 + tracks.iter().filter(|t| t.kind == "audio").count().max(1),
        PlayerMenu::Sub => 2 + tracks.iter().filter(|t| t.kind == "sub").count(),
        PlayerMenu::Speed => 7,
    }
}

fn menu_rect_of(
    g: &PlayerGeom,
    menu: PlayerMenu,
    tracks: &[player::Track],
    has_prev: bool,
) -> (f32, f32, f32) {
    let h = menu_row_count(menu, tracks, has_prev) as f32 * 50.0;
    let x = (g.gear_x + 44.0 - 320.0).clamp(
        g.video_x + 8.0,
        (g.video_x + g.video_w - 320.0 - 8.0).max(g.video_x + 8.0),
    );
    let y = (g.row_top - h).clamp(
        g.video_y + 8.0,
        (g.video_y + g.video_h - h - 8.0).max(g.video_y + 8.0),
    );
    (x, y, h)
}

fn sub_pos_for(video_h: f32) -> f64 {
    (105.0 - 12400.0 / video_h.max(1.0) as f64).clamp(50.0, 100.0)
}

fn volume_from_y(y: f32, g: &PlayerGeom) -> f64 {
    let track_top = g.row_top - 108.0 + 12.0;
    ((((track_top + 76.0) - y) / 76.0).clamp(0.0, 1.0) * 100.0) as f64
}

struct PlayerSession {
    mpv: player::MpvPlayer,
    remote: String,
    title: String,
    is_audio: bool,
    frame: Option<Arc<RenderImage>>,
    queue: Vec<playlist::Item>,
    queue_pos: usize,
    chapters: Vec<player::Chapter>,
    tracks: Vec<player::Track>,
    menu: Option<PlayerMenu>,
    speed: f64,
    cache_ahead: f64,
    seeking: bool,
    seek_hover: Option<f32>,
    vol_hover: bool,
    vol_dragging: bool,
    vol_at: Instant,
    vol_hint_at: Option<Instant>,
    vol_keys: VolumeKeys,
    last_mouse: Instant,
    controls_visible: bool,
    error: Option<String>,
    fullscreen: bool,
    sub_pos_applied: f64,
    time_pos: f64,
    duration: f64,
    paused: bool,
    volume: f64,
    muted: bool,
    tick_count: u32,
}

struct ReaderSession {
    title: String,
    path: PathBuf,
    pages: Vec<String>,
    index: usize,
    image: Option<Arc<RenderImage>>,
    error: Option<String>,
}

struct AppView {
    phase: Phase,
    nav: NavSection,
    view_mode: ViewMode,
    settings: settings::Settings,
    palette: Palette,
    session: Option<Value>,
    avatar: Option<Arc<RenderImage>>,
    discord_name: Option<String>,
    profile_fetched: bool,
    current_path: String,
    listing: Option<DirectoryListing>,
    root_dirs: Vec<FileInfo>,
    history: history::History,
    presence: presence::Presence,
    search_input: Entity<InputState>,
    search_query: String,
    search_dirty_at: Option<Instant>,
    search_results: Option<SearchResponse>,
    search_page: bool,
    search_loading: bool,
    search_hits: Vec<catalog::Entry>,
    selected: Vec<String>,
    hover_card: Option<usize>,
    play_click: Option<(Instant, FileInfo)>,
    folder_click: Option<(Instant, String, String)>,
    folder_confirm: Option<(String, String)>,
    pl_delete: Option<u64>,
    pl_pending: Vec<playlist::Item>,
    pl_picker: bool,
    pl_picker_from: PickerFrom,
    pl_target: Option<u64>,
    pl_rename: Option<u64>,
    pl_rename_input: Entity<InputState>,
    pl_cover_picker: bool,
    pl_cover_error: Option<String>,
    pl_cover_picks: Vec<i64>,
    pl_custom: Option<(String, Option<Arc<RenderImage>>)>,
    hover_plcover: bool,
    hover_plrow: Option<usize>,
    ctx_hover: Option<usize>,
    folder_plan: Option<String>,
    plan_seen: Arc<std::sync::atomic::AtomicUsize>,
    sidebar_scroll: gpui_kit::ScrollHandle,
    hover_tree: Option<String>,
    hover_pl: Option<u64>,
    hover_fav: Option<String>,
    favorites_open: bool,
    draft_theme: ThemeMode,
    draft_player: String,
    draft_discord: bool,
    draft_threads: u32,
    draft_concurrency: u32,
    settings_dir_input: Entity<InputState>,
    settings_mpv_input: Entity<InputState>,
    settings_vlc_input: Entity<InputState>,
    settings_error: Option<String>,
    shot_state: Option<String>,
    shot_applied: bool,
    favorites: Vec<String>,
    playlists: playlist::Store,
    catalog: Vec<catalog::Entry>,
    catalog_busy: bool,
    catalog_letter: Option<char>,
    catalog_progress: Option<(usize, usize)>,
    catalog_error: Option<String>,
    catalog_started: bool,
    login_url: Option<String>,
    login_note: Option<String>,
    covers: downloads::CoverCache<Arc<RenderImage>>,
    cover_queue: std::collections::VecDeque<catalog::Entry>,
    catalog_scroll: gpui_kit::ScrollHandle,
    search_scroll: gpui_kit::ScrollHandle,
    browse_scroll: gpui_kit::ScrollHandle,
    transfers_scroll: gpui_kit::ScrollHandle,
    playlist_scroll: gpui_kit::ScrollHandle,
    scroll_drag: Option<(gpui_kit::ScrollHandle, Pixels)>,
    jobs: downloads::Jobs,
    gate: downloads::Gate,
    modal: Option<ModalKind>,
    show_user_menu: bool,
    ctx_menu: Option<CtxMenu>,
    player: Option<PlayerSession>,
    player_focus: FocusHandle,
    reader: Option<ReaderSession>,
    reader_focus: FocusHandle,
    external_streams: Vec<external::Stream>,
    status_toast: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let loaded_settings = settings::load();
        let mode = ThemeMode::parse(&loaded_settings.theme);
        let palette = Palette::for_mode(mode);
        sync_kit_theme(mode, palette, Some(window), cx);
        let favorites = downloads::load_favorites();
        let dl_dir = PathBuf::from(&loaded_settings.download_dir);
        let initial_jobs = downloads::load_queue(&dl_dir);
        let jobs = Arc::new(Mutex::new(initial_jobs));
        let gate = Arc::new((Mutex::new(0usize), Condvar::new()));
        let cached_catalog = catalog::load_cache(catalog::CACHE_SECS).unwrap_or_default();
        let playlists = playlist::load();

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar pastas..."));
        let settings_dir_input = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let pl_rename_input = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let settings_mpv_input = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let settings_vlc_input = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let sub = cx.subscribe_in(&search_input, window, {
            let search_input = search_input.clone();
            move |this, _, ev: &InputEvent, _window, cx| match ev {
                InputEvent::Change => {
                    let val = search_input.read(cx).value().to_string();
                    this.search_query = val.clone();
                    if val.trim().is_empty() {
                        this.search_dirty_at = None;
                        this.search_results = None;
                        this.search_hits.clear();
                        this.search_loading = false;
                        this.search_page = false;
                    } else {
                        this.search_dirty_at = Some(Instant::now() + Duration::from_millis(320));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.search_dirty_at = None;
                    this.open_search_page(cx);
                }
                _ => {}
            }
        });

        let rename_sub = cx.subscribe_in(&pl_rename_input, window, {
            let pl_rename_input = pl_rename_input.clone();
            move |this, _, ev: &InputEvent, _window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    let name = pl_rename_input.read(cx).value().trim().to_owned();
                    if let Some(id) = this.pl_rename.take() {
                        if !name.is_empty() {
                            let mut changed = false;
                            if let Some(pl) = this.playlists.get_mut(id) {
                                if pl.name != name {
                                    pl.name = name;
                                    changed = true;
                                }
                            }
                            if changed {
                                let _ = playlist::save(&this.playlists);
                            }
                        }
                        cx.notify();
                    }
                }
            }
        });

        let (tx, rx) = channel();
        let mut presence = presence::Presence::start();
        if !loaded_settings.discord_presence {
            presence.update(presence::State::Disabled);
        }

        let view = Self {
            phase: Phase::Loading,
            nav: NavSection::Browse,
            view_mode: ViewMode::Grid,
            settings: loaded_settings,
            palette,
            session: None,
            avatar: None,
            discord_name: None,
            profile_fetched: false,
            current_path: String::new(),
            listing: None,
            root_dirs: Vec::new(),
            history: history::History::new(history::Spot::Folder(String::new())),
            presence,
            search_input,
            search_query: String::new(),
            search_dirty_at: None,
            search_results: None,
            search_page: false,
            search_loading: false,
            search_hits: Vec::new(),
            selected: Vec::new(),
            hover_card: None,
            play_click: None,
            folder_click: None,
            folder_confirm: None,
            pl_delete: None,
            pl_pending: Vec::new(),
            pl_picker: false,
            pl_picker_from: PickerFrom::Folder,
            pl_target: None,
            pl_rename: None,
            pl_rename_input,
            pl_cover_picker: false,
            pl_cover_error: None,
            pl_cover_picks: Vec::new(),
            pl_custom: None,
            hover_plcover: false,
            hover_plrow: None,
            ctx_hover: None,
            folder_plan: None,
            plan_seen: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            sidebar_scroll: gpui_kit::ScrollHandle::new(),
            hover_tree: None,
            hover_pl: None,
            hover_fav: None,
            favorites_open: true,
            draft_theme: ThemeMode::Dark,
            draft_player: String::new(),
            draft_discord: true,
            draft_threads: 1,
            draft_concurrency: 2,
            settings_dir_input,
            settings_mpv_input,
            settings_vlc_input,
            settings_error: None,
            shot_state: std::env::var("ANIGUI_SHOT_STATE").ok(),
            shot_applied: false,
            favorites,
            playlists,
            catalog: cached_catalog,
            catalog_busy: false,
            catalog_letter: None,
            catalog_progress: None,
            catalog_error: None,
            catalog_started: false,
            login_url: None,
            login_note: None,
            covers: downloads::CoverCache::new(downloads::COVER_BUDGET),
            cover_queue: std::collections::VecDeque::new(),
            catalog_scroll: gpui_kit::ScrollHandle::new(),
            search_scroll: gpui_kit::ScrollHandle::new(),
            browse_scroll: gpui_kit::ScrollHandle::new(),
            transfers_scroll: gpui_kit::ScrollHandle::new(),
            playlist_scroll: gpui_kit::ScrollHandle::new(),
            scroll_drag: None,
            jobs,
            gate,
            modal: None,
            show_user_menu: false,
            ctx_menu: None,
            player: None,
            player_focus: cx.focus_handle(),
            reader: None,
            reader_focus: cx.focus_handle(),
            external_streams: Vec::new(),
            status_toast: None,
            tx,
            rx,
            _subscriptions: vec![sub, rename_sub],
        };

        view.spawn_restore();
        Self::start_poller(cx);
        // Modo smoke (só com ANIGUI_SCREENSHOT): força o estado pedido via env e
        // sai depois da espera — a captura é externa (PrintWindow/CopyFromScreen).
        if std::env::var_os("ANIGUI_SCREENSHOT").is_some() {
            let wait_ms: u64 = std::env::var("ANIGUI_SHOT_WAIT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(6000);
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait_ms))
                    .await;
                std::process::exit(0);
            })
            .detach();
        }
        view
    }

    fn start_poller(cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let alive = this
                    .update(cx, |view, cx| {
                        let msg_changed = view.poll_messages();
                        let play_changed = view.poll_play_click(cx);
                        view.maybe_start_catalog(cx);
                        let player_changed = view.poll_player();
                        let dl_changed = view.pump_downloads();
                        let mut search_changed = false;
                        if let Some(at) = view.search_dirty_at {
                            if Instant::now() >= at {
                                view.search_dirty_at = None;
                                view.run_search(cx);
                                search_changed = true;
                            }
                        }
                        if msg_changed || player_changed || dl_changed || search_changed || play_changed {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_messages(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(msg) => {
                    changed = true;
                    match msg {
                        Msg::Loaded {
                            session,
                            mut listing,
                            path,
                        } => {
                            sort_listing(&mut listing);
                            if path.is_empty() {
                                self.root_dirs = listing
                                    .files
                                    .iter()
                                    .filter(|f| f.is_directory)
                                    .cloned()
                                    .collect();
                            }
                            if !self.profile_fetched {
                                self.profile_fetched = true;
                                let sess_clone = session.clone();
                                let tx = self.tx.clone();
                                std::thread::spawn(move || {
                                    let avatar = fetch_avatar(&sess_clone);
                                    let discord_name = fetch_discord_name(&sess_clone);
                                    let _ = tx.send(Msg::ProfileReady {
                                        avatar,
                                        discord_name,
                                    });
                                });
                            }
                            self.session = Some(session);
                            self.current_path = path;
                            self.listing = Some(listing);
                            self.phase = Phase::Ready;
                            self.status_toast = None;
                            self.sync_presence();
                        }
                        Msg::ProfileReady {
                            avatar,
                            discord_name,
                        } => {
                            if avatar.is_some() {
                                self.avatar = avatar;
                            }
                            if discord_name.is_some() {
                                self.discord_name = discord_name;
                            }
                        }
                        Msg::FolderPlan { name, dirs_only, dirs, files } => {
                            self.folder_plan = None;
                            self.queue_plan(name, dirs_only, dirs, files);
                        }
                        Msg::LoggedOut => {
                            self.session = None;
                            self.listing = None;
                            self.search_results = None;
                            self.phase = Phase::LoggedOut;
                        }
                        Msg::SessionExpired(err) => {
                            vault::clear();
                            self.session = None;
                            self.listing = None;
                            self.phase = Phase::Error(err);
                        }
                        Msg::Failed(err) => {
                            self.status_toast = Some(err.clone());
                            if matches!(self.phase, Phase::LoggingIn) {
                                self.phase = Phase::LoggedOut;
                                self.login_note = Some(err);
                            } else if self.session.is_none() {
                                self.phase = Phase::Error(err);
                            } else {
                                self.phase = Phase::Ready;
                            }
                        }
                        Msg::Searched(res) => {
                            self.search_loading = false;
                            match res {
                                Ok(resp) if !resp.results.is_empty() => {
                                    self.search_results = Some(resp);
                                    self.search_hits.clear();
                                    self.sync_presence();
                                }
                                _ => {
                                    // Vazio ou fora do ar: o catálogo local cobre a consulta (como no egui).
                                    let q = self.search_query.clone();
                                    self.search_hits = catalog::search(&self.catalog, &q)
                                        .into_iter()
                                        .take(400)
                                        .cloned()
                                        .collect();
                                    let hits = self.search_hits.clone();
                                    for e in &hits {
                                        self.request_cover(e);
                                    }
                                    self.search_results =
                                        Some(SearchResponse { query: q, results: Vec::new() });
                                }
                            }
                        }
                        Msg::CatalogReady(entries) => {
                            self.catalog_busy = false;
                            self.catalog_progress = None;
                            self.catalog_error = None;
                            self.catalog = entries;
                        }
                        Msg::CatalogProgress(done, total) => {
                            self.catalog_progress = Some((done, total));
                        }
                        Msg::CatalogFailed(err) => {
                            self.catalog_busy = false;
                            self.catalog_progress = None;
                            self.catalog_error = Some(err);
                        }
                        Msg::LoginUrl(url) => {
                            self.login_url = Some(url);
                        }
                        Msg::CoverReady { id, image, weight } => {
                            if let Some(img) = image {
                                self.covers.insert_loaded(id, img, weight);
                            } else {
                                self.covers.remove(id);
                            }
                            self.pump_cover_queue();
                        }
                        Msg::ReaderReady {
                            title,
                            path,
                            pages,
                            first_page,
                        } => {
                            self.status_toast = None;
                            self.reader = Some(ReaderSession {
                                title,
                                path,
                                pages,
                                index: 0,
                                image: Some(first_page),
                                error: None,
                            });
                            self.sync_presence();
                        }
                        Msg::ReaderPage { index, image } => {
                            if let Some(r) = &mut self.reader {
                                if r.index == index {
                                    r.image = Some(image);
                                }
                            }
                        }
                        Msg::ReaderFailed(err) => {
                            if let Some(r) = &mut self.reader {
                                r.error = Some(err);
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        changed
    }

    fn pump_downloads(&mut self) -> bool {
        let Some(mut session) = self.session.clone() else {
            return false;
        };
        let max_conc = self.settings.concurrency.max(1) as usize;
        let threads = self.settings.threads.max(1);
        let mut to_start: Vec<(
            u64,
            String,
            PathBuf,
            Arc<std::sync::atomic::AtomicBool>,
            Arc<std::sync::atomic::AtomicBool>,
        )> = Vec::new();
        let mut any_running = false;

        if let Ok(mut guard) = self.jobs.lock() {
            let active_count = guard
                .iter()
                .filter(|j| j.started && !j.finished && !j.cancelled)
                .count();
            any_running = active_count > 0;
            let mut slots = max_conc.saturating_sub(active_count);
            for job in guard.iter_mut() {
                if slots == 0 {
                    break;
                }
                if !job.started
                    && !job.finished
                    && !job.cancelled
                    && !job.pause.load(Ordering::Relaxed)
                {
                    job.started = true;
                    job.waiting = true;
                    slots -= 1;
                    to_start.push((
                        job.id,
                        job.remote.clone(),
                        job.dest.clone(),
                        job.cancel.clone(),
                        job.pause.clone(),
                    ));
                }
            }
        }

        for (id, remote, dest, cancel, pause) in to_start {
            let jobs = self.jobs.clone();
            let gate = self.gate.clone();
            let mut sess = session.clone();
            std::thread::spawn(move || {
                downloads::acquire(&gate, max_conc);
                if let Ok(mut g) = jobs.lock() {
                    if let Some(j) = downloads::find_job_mut(&mut g, id) {
                        j.waiting = false;
                        j.reset_speed();
                    }
                }
                let res = match client_for(&mut sess) {
                    Ok(client) => {
                        if let Some(parent) = dest.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let mut on_prog = |done: u64, total: u64| {
                            if let Ok(mut g) = jobs.lock() {
                                downloads::apply_job_progress(&mut g, id, done, total);
                            }
                        };
                        let r = if threads > 1 {
                            client.download_parallel(
                                &remote,
                                &dest,
                                threads,
                                &mut on_prog,
                                &cancel,
                                &pause,
                            )
                        } else {
                            client.download(&remote, &dest, &mut on_prog, &cancel, &pause)
                        };
                        r.map(|_| ()).map_err(|e| e.to_string())
                    }
                    Err(e) => Err(e),
                };
                if let Ok(mut g) = jobs.lock() {
                    downloads::finish_job(&mut g, id, res);
                }
                downloads::release(&gate);
            });
            any_running = true;
        }
        let _ = &mut session;
        any_running
    }

    fn spawn_restore(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || match vault::load() {
            Ok(Some(json)) => match serde_json::from_str::<Value>(&json) {
                Ok(mut session) => match client_for(&mut session) {
                    Ok(client) => match client.list("") {
                        Ok(listing) => {
                            let _ = tx.send(Msg::Loaded {
                                session,
                                listing,
                                path: String::new(),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::SessionExpired(format!(
                                "Sessão recusada pela nuvem: {e}"
                            )));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(Msg::SessionExpired(e));
                    }
                },
                Err(e) => {
                    let _ = tx.send(Msg::SessionExpired(format!("Cofre inválido: {e}")));
                }
            },
            Ok(None) => {
                let _ = tx.send(Msg::LoggedOut);
            }
            Err(e) => {
                let _ = tx.send(Msg::Failed(format!("Falha ao ler cofre: {e}")));
            }
        });
    }

    fn start_login(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::LoggingIn;
        self.login_url = None;
        self.login_note = None;
        self.status_toast = Some("Abrindo login do Discord no navegador...".into());
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let msg = match auth::login_begin() {
                Ok((listener, url, verifier)) => {
                    let _ = tx.send(Msg::LoginUrl(url.clone()));
                    match auth::open_url(&url) {
                        Ok(()) => match auth::login_wait(&listener, &verifier) {
                            Ok(mut session) => {
                                if let Ok(json) = serde_json::to_string(&session) {
                                    let _ = vault::save(&json);
                                }
                                match client_for(&mut session) {
                                    Ok(client) => match client.list("") {
                                        Ok(listing) => Msg::Loaded {
                                            session,
                                            listing,
                                            path: String::new(),
                                        },
                                        Err(e) => {
                                            Msg::Failed(format!("Erro ao listar raiz: {e}"))
                                        }
                                    },
                                    Err(e) => Msg::Failed(e),
                                }
                            }
                            Err(e) => Msg::Failed(format!("Falha no login: {e}")),
                        },
                        Err(e) => Msg::Failed(format!("Falha no login: {e}")),
                    }
                }
                Err(e) => Msg::Failed(format!("Falha no login: {e}")),
            };
            let _ = tx.send(msg);
        });
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        vault::clear();
        self.player = None;
        self.reader = None;
        self.external_streams.clear();
        self.session = None;
        self.avatar = None;
        self.discord_name = None;
        self.profile_fetched = false;
        self.listing = None;
        self.search_results = None;
        self.current_path.clear();
        self.phase = Phase::LoggedOut;
        self.status_toast = None;
        self.sync_presence();
        cx.notify();
    }

    fn navigate_to(&mut self, path: String, cx: &mut Context<Self>) {
        self.history.push(history::Spot::Folder(path.clone()));
        self.load_folder(path, cx);
    }

    fn navigate_back(&mut self, cx: &mut Context<Self>) {
        while let Some(spot) = self.history.back() {
            if self.show_spot(spot, cx) {
                break;
            }
        }
    }

    fn navigate_forward(&mut self, cx: &mut Context<Self>) {
        while let Some(spot) = self.history.forward() {
            if self.show_spot(spot, cx) {
                break;
            }
        }
    }

    fn show_spot(&mut self, spot: history::Spot, cx: &mut Context<Self>) -> bool {
        match spot {
            history::Spot::Folder(path) => {
                if path == self.current_path
                    && self.listing.is_some()
                    && matches!(self.phase, Phase::Ready)
                {
                    self.nav = NavSection::Browse;
                    self.search_page = false;
                    cx.notify();
                    return true;
                }
                self.load_folder(path, cx);
                true
            }
            history::Spot::Playlist(id) => {
                if self.playlists.get(id).is_none() {
                    return false;
                }
                self.nav = NavSection::Playlist(id);
                self.search_page = false;
                self.sync_presence();
                cx.notify();
                true
            }
            history::Spot::Catalog => {
                self.nav = NavSection::Catalog;
                self.search_page = false;
                self.ensure_catalog(cx);
                cx.notify();
                true
            }
            history::Spot::Search(query) => {
                if query.trim().is_empty() {
                    return false;
                }
                self.search_query = query;
                self.search_page = true;
                self.nav = NavSection::Browse;
                if self.search_results.is_none()
                    && self.search_hits.is_empty()
                    && !self.search_loading
                {
                    self.run_search(cx);
                } else {
                    cx.notify();
                }
                true
            }
        }
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.pl_rename.take() else {
            return;
        };
        let name = self.pl_rename_input.read(cx).value().trim().to_owned();
        if !name.is_empty() {
            let mut changed = false;
            if let Some(pl) = self.playlists.get_mut(id) {
                if pl.name != name {
                    pl.name = name;
                    changed = true;
                }
            }
            if changed {
                let _ = playlist::save(&self.playlists);
            }
        }
    }

    fn playlist_chosen_entry(&self, pid: u64) -> Option<catalog::Entry> {
        let pl = self.playlists.get(pid)?;
        if let Some(spec) = pl.cover.as_deref() {
            if let Some(want) = spec
                .strip_prefix("anime:")
                .and_then(|s| s.parse::<i64>().ok())
            {
                return self.catalog.iter().find(|e| e.id == want).cloned();
            }
            return None;
        }
        pl.items.iter().find_map(|item| {
            self.catalog
                .iter()
                .find(|e| item.path.starts_with(&e.folder()))
                .cloned()
        })
    }

    fn ensure_pl_cover(&mut self, name: &str) {
        if self.pl_custom.as_ref().is_some_and(|(k, _)| k == name) {
            return;
        }
        let file = vault::data_dir().join("covers").join(name);
        let tex = std::fs::read(&file)
            .ok()
            .and_then(|b| decode_render_image(&b).map(|(img, _)| img));
        self.pl_custom = Some((name.to_owned(), tex));
    }

    fn set_cover(&mut self, id: u64, spec: Option<String>) {
        if let Some(pl) = self.playlists.get_mut(id) {
            pl.cover = spec;
        }
        self.pl_custom = None;
        let _ = playlist::save(&self.playlists);
    }

    fn prepare_playlist_covers(&mut self, id: u64) {
        let file_cover = self
            .playlists
            .get(id)
            .and_then(|pl| pl.cover.clone())
            .and_then(|s| s.strip_prefix("file:").map(|n| n.to_owned()));
        if let Some(name) = file_cover {
            self.ensure_pl_cover(&name);
        }
        let mut seen: Vec<i64> = Vec::new();
        if let Some(e) = self.playlist_chosen_entry(id) {
            seen.push(e.id);
            self.request_cover(&e);
        }
        if let Some(pl) = self.playlists.get(id).cloned() {
            for item in &pl.items {
                if let Some(e) = self
                    .catalog
                    .iter()
                    .find(|e| item.path.starts_with(&e.folder()) && !e.image.is_empty())
                    .cloned()
                {
                    if !seen.contains(&e.id) {
                        seen.push(e.id);
                        self.request_cover(&e);
                    }
                }
            }
        }
    }

    fn play_playlist_items(
        &mut self,
        id: u64,
        start: usize,
        shuffle: bool,
        cx: &mut Context<Self>,
    ) {
        self.commit_rename(cx);
        let Some(pl) = self.playlists.get(id).cloned() else {
            return;
        };
        if pl.items.is_empty() {
            return;
        }
        let start = start.min(pl.items.len() - 1);
        let (order, pos) = if shuffle {
            let chosen = pl.items[start].clone();
            let rest: Vec<playlist::Item> = pl
                .items
                .iter()
                .filter(|i| i.path != chosen.path)
                .cloned()
                .collect();
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(7);
            let mut order = playlist::shuffled(&rest, seed);
            order.insert(0, chosen);
            (order, 0)
        } else {
            (pl.items, start)
        };
        self.open_from_queue(order, pos, cx);
    }

    fn pick_cover_file(&mut self, id: u64) {
        let Some(path) = pick_image() else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.pl_cover_error = Some(format!("não abriu a imagem: {e}"));
                return;
            }
        };
        let img = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(_) => {
                self.pl_cover_error = Some("formato não suportado, use PNG ou JPG".to_owned());
                return;
            }
        };
        let dir = vault::data_dir().join("covers");
        let _ = std::fs::create_dir_all(&dir);
        let name = format!("playlist-{id}.png");
        if let Err(e) = img.thumbnail(720, 1080).save(dir.join(&name)) {
            self.pl_cover_error = Some(format!("gravar capa: {e}"));
            return;
        }
        self.pl_cover_error = None;
        self.set_cover(id, Some(format!("file:{name}")));
        self.ensure_pl_cover(&name);
        self.pl_cover_picker = false;
    }

    fn open_playlist(&mut self, id: u64, cx: &mut Context<Self>) {
        self.commit_rename(cx);
        self.history.push(history::Spot::Playlist(id));
        self.nav = NavSection::Playlist(id);
        self.search_page = false;
        self.prepare_playlist_covers(id);
        self.sync_presence();
        cx.notify();
    }

    fn load_folder(&mut self, path: String, cx: &mut Context<Self>) {
        self.commit_rename(cx);
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.nav = NavSection::Browse;
        self.listing = None;
        self.search_results = None;
        self.search_page = false;
        self.search_hits.clear();
        self.search_loading = false;
        self.search_dirty_at = None;
        self.selected.clear();
        self.hover_card = None;
        self.status_toast = Some(if path.is_empty() {
            "Carregando Acervo...".into()
        } else {
            format!("Carregando {}...", path)
        });
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || match client_for(&mut session) {
            Ok(client) => match client.list(&path) {
                Ok(listing) => {
                    let _ = tx.send(Msg::Loaded {
                        session,
                        listing,
                        path,
                    });
                }
                Err(e) => {
                    let _ = tx.send(Msg::Failed(format!("Erro ao abrir pasta: {e}")));
                }
            },
            Err(e) => {
                let _ = tx.send(Msg::SessionExpired(e));
            }
        });
    }

    fn maybe_start_catalog(&mut self, cx: &mut Context<Self>) {
        if self.settings.catalog
            && !self.catalog_started
            && matches!(self.phase, Phase::Ready)
        {
            self.catalog_started = true;
            self.nav = NavSection::Catalog;
            self.ensure_catalog(cx);
        }
    }

    fn ensure_catalog(&mut self, cx: &mut Context<Self>) {
        if !self.catalog.is_empty() || self.catalog_busy {
            return;
        }
        self.catalog_busy = true;
        let tx = self.tx.clone();
        let tx_progress = tx.clone();
        std::thread::spawn(move || {
            let mut on_progress = |done: usize, total: usize| {
                let _ = tx_progress.send(Msg::CatalogProgress(done, total));
            };
            match catalog::fetch(&mut on_progress) {
                Ok(entries) => {
                    let _ = tx.send(Msg::CatalogReady(entries));
                }
                Err(e) => {
                    let _ = tx.send(Msg::CatalogFailed(e));
                }
            }
        });
        cx.notify();
    }

    fn request_cover(&mut self, entry: &catalog::Entry) {
        if entry.image.is_empty() || self.covers.contains(entry.id) {
            return;
        }
        if self.cover_queue.iter().any(|e| e.id == entry.id) {
            return;
        }
        self.cover_queue.push_back(entry.clone());
        self.pump_cover_queue();
    }

    fn pump_cover_queue(&mut self) {
        while self.covers.pending_count() < 6 {
            let Some(entry) = self.cover_queue.pop_front() else {
                break;
            };
            if self.covers.contains(entry.id) || entry.image.is_empty() {
                continue;
            }
            let url = entry.image.clone();
            let id = entry.id;
            self.covers.insert_pending(id);
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let res = reqwest::blocking::get(&url)
                    .ok()
                    .and_then(|r| r.bytes().ok())
                    .and_then(|b| decode_render_image(&b));
                let (image, weight) = match res {
                    Some((img, w)) => (Some(img), w),
                    None => (None, 0),
                };
                let _ = tx.send(Msg::CoverReady { id, image, weight });
            });
        }
    }

    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_query.trim().to_owned();
        if query.is_empty() {
            self.search_results = None;
            cx.notify();
            return;
        }
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.search_loading = true;
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = match client_for(&mut session) {
                Ok(client) => client.search(&query).map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            let _ = tx.send(Msg::Searched(res));
        });
    }

    fn open_search_page(&mut self, cx: &mut Context<Self>) {
        if self.search_query.trim().is_empty() {
            return;
        }
        self.search_page = true;
        self.nav = NavSection::Browse;
        self.history
            .push(history::Spot::Search(self.search_query.trim().to_owned()));
        self.search_dirty_at = None;
        // Se o popover já buscou esta consulta, não repete a chamada.
        if self.search_results.is_none() && self.search_hits.is_empty() && !self.search_loading {
            self.run_search(cx);
        } else {
            cx.notify();
        }
    }

    fn enqueue_file(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        let remote = media::join_path(&self.current_path, &file.name);
        self.enqueue_remote(remote, file.name.clone(), file.size, cx);
    }

    fn enqueue_remote(&mut self, remote: String, name: String, size: i64, cx: &mut Context<Self>) {
        let dir = PathBuf::from(&self.settings.download_dir);
        let added = self
            .jobs
            .lock()
            .map(|mut g| downloads::enqueue_download(&mut g, &dir, remote, name.clone(), size))
            .unwrap_or(false);
        if added {
            self.save_queue();
            self.status_toast = Some(format!("Adicionado à fila: {name}"));
        } else {
            self.status_toast = Some(format!("Já está na fila: {name}"));
        }
        cx.notify();
    }

    fn save_queue(&self) {
        let items: Vec<downloads::QueueItem> = self
            .jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| j.is_active())
                    .map(|j| downloads::QueueItem {
                        name: j.name.clone(),
                        remote: j.remote.clone(),
                        dest: j.dest.display().to_string(),
                        done: j.done,
                        total: j.total,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let file = downloads::queue_file();
        if items.is_empty() {
            let _ = std::fs::remove_file(file);
            return;
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&items) {
            let _ = std::fs::write(file, text);
        }
    }

    fn selected_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        listing
            .files
            .iter()
            .filter(|f| !f.is_directory && self.selected.contains(&f.name))
            .map(|f| playlist::Item {
                path: media::join_path(&self.current_path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect()
    }

    fn folder_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        listing
            .files
            .iter()
            .filter(|f| !f.is_directory && media::is_media(&f.name))
            .map(|f| playlist::Item {
                path: media::join_path(&self.current_path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect()
    }

    fn poll_play_click(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((at, file)) = self.play_click.clone() else {
            return false;
        };
        if Instant::now() < at {
            return false;
        }
        self.play_click = None;
        self.open_file_item(&file, cx);
        true
    }

    fn start_folder_scan(
        &mut self,
        root: String,
        name: String,
        dirs_only: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        self.plan_seen.store(0, std::sync::atomic::Ordering::Relaxed);
        self.folder_plan = Some(name.clone());
        let seen = self.plan_seen.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let msg = match client_for(&mut session) {
                Ok(client) => match scan_folder(&client, &root, &seen) {
                    Ok((dirs, files)) => Msg::FolderPlan {
                        name,
                        dirs_only,
                        dirs,
                        files,
                    },
                    Err(e) => Msg::Failed(format!("não mapeou a pasta: {e}")),
                },
                Err(e) => Msg::SessionExpired(e),
            };
            let _ = tx.send(msg);
        });
        cx.notify();
    }

    fn queue_plan(
        &mut self,
        name: String,
        dirs_only: bool,
        dirs: Vec<String>,
        files: Vec<(String, String, i64)>,
    ) {
        let base = PathBuf::from(&self.settings.download_dir).join(media::safe_name(&name));
        if let Err(e) = std::fs::create_dir_all(&base) {
            self.status_toast = Some(format!("destino inválido: {e}"));
            return;
        }
        for dir in &dirs {
            let _ = std::fs::create_dir_all(base.join(media::local_rel(dir)));
        }
        if dirs_only {
            return;
        }
        {
            let mut jobs = self.jobs.lock().unwrap();
            downloads::enqueue_plan_files(&mut jobs, &base, files);
        }
        self.save_queue();
    }

    fn finish_playlist_pick(&mut self, id: u64, cx: &mut Context<Self>) {
        let items = std::mem::take(&mut self.pl_pending);
        if self.playlists.add(id, items) > 0 {
            let _ = playlist::save(&self.playlists);
        }
        self.pl_target = Some(id);
        self.pl_picker = false;
        cx.notify();
    }

    fn playlist_picker_el(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let p = self.palette;
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        for (i, pl) in self.playlists.playlists.iter().take(6).enumerate() {
            let pid = pl.id;
            rows.push(
                div()
                    .id(("pl-pick", i))
                    .h(px(36.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.finish_playlist_pick(pid, cx);
                    }))
                    .child(icon(AniIcon::List, 13.0, p.fg_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(p.fg)
                            .truncate()
                            .child(pl.name.clone()),
                    )
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .id("pl-pick-new")
                .h(px(36.0))
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(p.surface_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    let id = this.playlists.create("");
                    this.finish_playlist_pick(id, cx);
                }))
                .child(icon(AniIcon::Plus, 13.0, p.primary))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(p.primary)
                        .child("Nova playlist"),
                )
                .into_any_element(),
        );
        deferred(
            div()
                .absolute()
                .bottom_full()
                .right_0()
                .mb(px(6.0))
                .w(px(260.0))
                .p_2()
                .rounded_lg()
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_1()
                .children(rows),
        )
        .into_any_element()
    }

    fn set_theme(&mut self, mode: ThemeMode, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.palette = Palette::for_mode(mode);
        sync_kit_theme(mode, self.palette, window, cx);
        self.settings.theme = mode.as_str().to_owned();
        let _ = settings::save(&self.settings);
        cx.notify();
    }

    fn toggle_favorite(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.favorites.iter().position(|p| p == path) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(path.to_owned());
        }
        let _ = downloads::save_favorites(&self.favorites);
        cx.notify();
    }

    fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|p| p == path)
    }

    fn sync_presence(&mut self) {
        if !self.settings.discord_presence {
            self.presence.update(presence::State::Disabled);
            return;
        }
        if let Some(r) = &self.reader {
            self.presence.update(presence::State::Reading {
                title: r.title.clone(),
                page: r.index + 1,
                pages: r.pages.len().max(1),
            });
            return;
        }
        if let Some(p) = &self.player {
            let cat = (!self.catalog.is_empty()).then_some(self.catalog.as_slice());
            let info = presence::resolve_media(Some(&p.remote), &p.title, cat);
            let (start, end) = if !p.paused && p.duration > 0.0 {
                let now = presence::now();
                let start = now - p.time_pos.max(0.0) as i64;
                let end = start + p.duration.max(0.0) as i64;
                (Some(start), Some(end))
            } else {
                (None, None)
            };
            self.presence.update(presence::State::Watching {
                title: info.title,
                episode: info.episode,
                cover: info.cover,
                start,
                end,
                audio: p.is_audio,
            });
            return;
        }
        if self.session.is_none() {
            self.presence.update(presence::State::Disabled);
        } else if matches!(self.nav, NavSection::Playlist(_)) {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Playlist));
        } else if self.search_page {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Busca));
        } else if self.nav == NavSection::Catalog {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Catalogo));
        } else {
            self.presence
                .update(presence::State::Idle(presence::IdleArea::Acervo));
        }
    }

    fn poll_player(&mut self) -> bool {
        let mut advance_next = false;
        let mut changed = false;
        let mut vol_step: Option<f64> = None;

        if let Some(p) = &mut self.player {
            if let Some(err) = p.mpv.poll_events() {
                if p.error.as_deref() != Some(err.as_str()) {
                    p.error = Some(err);
                    changed = true;
                }
            }
            p.tick_count = p.tick_count.wrapping_add(1);
            let time_pos = p.mpv.time_pos();
            let duration = p.mpv.duration();
            let paused = p.mpv.paused();
            let volume = p.mpv.volume();
            let muted = p.mpv.muted();

            if (time_pos - p.time_pos).abs() > 0.1
                || (duration - p.duration).abs() > 0.1
                || paused != p.paused
                || (volume - p.volume).abs() > 0.5
                || muted != p.muted
            {
                changed = true;
            }
            p.time_pos = time_pos;
            p.duration = duration;
            p.paused = paused;
            p.volume = volume;
            p.muted = muted;

            if p.tick_count % 20 == 1 || (p.chapters.is_empty() && duration > 0.0) {
                let ch = p.mpv.chapters();
                let tr = p.mpv.tracks();
                if ch != p.chapters || tr != p.tracks {
                    p.chapters = ch;
                    p.tracks = tr;
                    changed = true;
                }
            }
            p.cache_ahead = p.mpv.cache_ahead();
            p.speed = p.mpv.speed();
            if p.vol_keys.pressed_at.is_some() {
                vol_step = p.vol_keys.step(0.0, true, Instant::now(), p.volume);
            }
            let visible = !p.fullscreen
                || p.menu.is_some()
                || p.last_mouse.elapsed() < Duration::from_secs(3);
            if visible != p.controls_visible {
                p.controls_visible = visible;
                changed = true;
            }
            if p.mpv.eof() && p.queue_pos + 1 < p.queue.len() {
                advance_next = true;
            }
        }
        if let Some(v) = vol_step {
            self.apply_player_volume(v);
            changed = true;
        }
        if self.player.is_some() {
            self.sync_presence();
        }
        if advance_next {
            self.step_episode_internal(1);
            changed = true;
        }
        changed
    }

    fn open_file_item(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        if media::ext_of(&file.name) == "cbz" {
            self.open_cbz(file, cx);
            return;
        }
        if !media::is_media(&file.name) {
            self.enqueue_file(file, cx);
            return;
        }

        let queue: Vec<playlist::Item> = self
            .listing
            .as_ref()
            .map(|l| {
                l.files
                    .iter()
                    .filter(|f| !f.is_directory && media::is_media(&f.name))
                    .map(|f| playlist::Item {
                        path: media::join_path(&self.current_path, &f.name),
                        name: f.name.clone(),
                        size: f.size,
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![playlist::Item {
                    path: media::join_path(&self.current_path, &file.name),
                    name: file.name.clone(),
                    size: file.size,
                }]
            });
        let queue_pos = queue.iter().position(|f| f.name == file.name).unwrap_or(0);
        self.open_from_queue(queue, queue_pos, cx);
    }

    fn open_cbz(&mut self, file: &FileInfo, cx: &mut Context<Self>) {
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let remote = media::join_path(&self.current_path, &file.name);
        let title = file.name.clone();
        self.status_toast = Some(format!("Abrindo mangá: {}...", title));
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let cache_path = media::reader_cache_file(&remote, &title);
            if !cache_path.exists() {
                if let Some(parent) = cache_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let pause = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let mut noop = |_: u64, _: u64| {};
                match client_for(&mut session) {
                    Ok(client) => {
                        if let Err(e) =
                            client.download(&remote, &cache_path, &mut noop, &cancel, &pause)
                        {
                            let _ = tx.send(Msg::ReaderFailed(e.to_string()));
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::ReaderFailed(e));
                        return;
                    }
                }
            }
            match media::cbz_pages(&cache_path) {
                Ok(pages) if !pages.is_empty() => match media::cbz_page(&cache_path, &pages[0]) {
                    Ok(rgba) => {
                        let _ = tx.send(Msg::ReaderReady {
                            title,
                            path: cache_path,
                            pages,
                            first_page: rgba_to_render_image(rgba),
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::ReaderFailed(e));
                    }
                },
                Ok(_) => {
                    let _ = tx.send(Msg::ReaderFailed(
                        "Nenhuma página encontrada no .cbz".into(),
                    ));
                }
                Err(e) => {
                    let _ = tx.send(Msg::ReaderFailed(e));
                }
            }
        });
    }

    fn reader_goto(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(r) = &mut self.reader else {
            return;
        };
        if index >= r.pages.len() {
            return;
        }
        r.index = index;
        r.error = None;
        let path = r.path.clone();
        let page_name = r.pages[index].clone();
        self.sync_presence();
        cx.notify();

        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Ok(rgba) = media::cbz_page(&path, &page_name) {
                let _ = tx.send(Msg::ReaderPage {
                    index,
                    image: rgba_to_render_image(rgba),
                });
            }
        });
    }

    fn close_reader(&mut self, cx: &mut Context<Self>) {
        self.reader = None;
        self.sync_presence();
        cx.notify();
    }

    fn handle_reader_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(r) = &self.reader else {
            return;
        };
        let idx = r.index;
        match event.keystroke.key.as_str() {
            "escape" => self.close_reader(cx),
            "left" => {
                if idx > 0 {
                    self.reader_goto(idx - 1, cx);
                }
            }
            "right" => self.reader_goto(idx + 1, cx),
            _ => {}
        }
    }

    fn open_from_queue(
        &mut self,
        queue: Vec<playlist::Item>,
        queue_pos: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = queue.get(queue_pos).cloned() else {
            return;
        };
        let remote = item.path.clone();
        let Some(mut session) = self.session.clone() else {
            return;
        };
        let cookie = match client_for(&mut session) {
            Ok(_) => {
                self.session = Some(session.clone());
                auth::cookie_from_session(&session).ok()
            }
            Err(e) => {
                self.status_toast = Some(e);
                cx.notify();
                return;
            }
        };

        if let Some(kind) = external::Kind::parse(&self.settings.player) {
            let configured = match kind {
                external::Kind::Mpv => self.settings.mpv_path.clone(),
                external::Kind::Vlc => self.settings.vlc_path.clone(),
            };
            let pair = cookie.as_deref().map(|c| (remote.as_str(), c));
            match external::launch(kind, &item.name, None, pair, &configured) {
                Ok(launch) => {
                    if let Some(stream) = launch.stream {
                        self.external_streams.push(stream);
                    }
                    self.status_toast = Some(format!("Aberto no player externo: {}", item.name));
                }
                Err(e) => {
                    self.status_toast = Some(format!("Erro ao abrir player externo: {e}"));
                }
            }
            cx.notify();
            return;
        }

        let (url, stream) = match player_source(&remote, cookie.as_deref()) {
            Ok(v) => v,
            Err(e) => {
                self.status_toast = Some(e);
                cx.notify();
                return;
            }
        };

        let is_audio = media::is_audio(&item.name);
        let init_vol = if is_audio {
            self.settings.volume_audio as f64
        } else {
            self.settings.volume_video as f64
        };

        self.player = None;
        match player::MpvPlayer::open(&url, init_vol, stream) {
            Ok(mpv) => {
                self.player = Some(PlayerSession {
                    mpv,
                    remote,
                    title: item.name,
                    is_audio,
                    frame: None,
                    queue,
                    queue_pos,
                    chapters: Vec::new(),
                    tracks: Vec::new(),
                    menu: None,
                    speed: 1.0,
                    cache_ahead: 0.0,
                    seeking: false,
                    seek_hover: None,
                    vol_hover: false,
                    vol_dragging: false,
                    vol_at: Instant::now(),
                    vol_hint_at: None,
                    vol_keys: VolumeKeys::default(),
                    last_mouse: Instant::now(),
                    controls_visible: true,
                    error: None,
                    fullscreen: false,
                    sub_pos_applied: 100.0,
                    time_pos: 0.0,
                    duration: 0.0,
                    paused: false,
                    volume: init_vol,
                    muted: false,
                    tick_count: 0,
                });
                self.status_toast = None;
                self.sync_presence();
            }
            Err(e) => {
                self.status_toast = Some(format!("Player: {e}"));
            }
        }
        cx.notify();
    }

    fn step_episode_internal(&mut self, delta: isize) {
        let Some(p) = &self.player else {
            return;
        };
        let next_idx = p.queue_pos as isize + delta;
        if next_idx < 0 || next_idx as usize >= p.queue.len() {
            return;
        }
        let queue = p.queue.clone();
        let next_pos = next_idx as usize;
        let Some(item) = queue.get(next_pos).cloned() else {
            return;
        };
        let remote = item.path.clone();
        let cookie = self
            .session
            .as_ref()
            .and_then(|s| auth::cookie_from_session(s).ok());
        let Ok((url, stream)) = player_source(&remote, cookie.as_deref()) else {
            return;
        };
        let is_audio = media::is_audio(&item.name);
        let init_vol = if is_audio {
            self.settings.volume_audio as f64
        } else {
            self.settings.volume_video as f64
        };
        self.player = None;
        if let Ok(mpv) = player::MpvPlayer::open(&url, init_vol, stream) {
            self.player = Some(PlayerSession {
                mpv,
                remote,
                title: item.name,
                is_audio,
                frame: None,
                queue,
                queue_pos: next_pos,
                chapters: Vec::new(),
                tracks: Vec::new(),
                menu: None,
                speed: 1.0,
                cache_ahead: 0.0,
                seeking: false,
                seek_hover: None,
                vol_hover: false,
                vol_dragging: false,
                vol_at: Instant::now(),
                vol_hint_at: None,
                vol_keys: VolumeKeys::default(),
                last_mouse: Instant::now(),
                controls_visible: true,
                error: None,
                fullscreen: false,
                sub_pos_applied: 100.0,
                time_pos: 0.0,
                duration: 0.0,
                paused: false,
                volume: init_vol,
                muted: false,
                tick_count: 0,
            });
            self.sync_presence();
        }
    }

    fn close_player(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.player.take() {
            p.mpv.stop();
        }
        self.sync_presence();
        cx.notify();
    }

    fn apply_player_volume(&mut self, value: f64) {
        let value = value.clamp(0.0, 100.0).round();
        let Some(p) = &mut self.player else {
            return;
        };
        p.mpv.set_volume(value);
        if p.mpv.muted() && value > 0.0 {
            p.mpv.toggle_mute();
        }
        let slot = if p.is_audio {
            &mut self.settings.volume_audio
        } else {
            &mut self.settings.volume_video
        };
        if *slot != value as u32 {
            *slot = value as u32;
            let _ = settings::save(&self.settings);
        }
        p.vol_hint_at = Some(Instant::now());
        p.last_mouse = Instant::now();
    }

    fn flip_player_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.player else {
            return;
        };
        p.fullscreen = !p.fullscreen;
        p.menu = None;
        p.last_mouse = Instant::now();
        window.toggle_fullscreen();
        cx.notify();
    }

    fn handle_player_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "space" => {
                if let Some(p) = &self.player {
                    p.mpv.toggle_pause();
                }
            }
            "left" => {
                if let Some(p) = &self.player {
                    p.mpv.skip(-10.0);
                }
            }
            "right" => {
                if let Some(p) = &self.player {
                    p.mpv.skip(10.0);
                }
            }
            "up" | "down" => {
                let dir = if key == "up" { 1.0 } else { -1.0 };
                let step = self
                    .player
                    .as_mut()
                    .and_then(|p| p.vol_keys.step(dir, true, Instant::now(), p.volume));
                if let Some(v) = step {
                    self.apply_player_volume(v);
                }
            }
            "m" => {
                if let Some(p) = &self.player {
                    p.mpv.toggle_mute();
                }
            }
            "f" => self.flip_player_fullscreen(window, cx),
            "escape" => {
                let action = match &self.player {
                    Some(p) if p.menu.is_some() => Some(false),
                    Some(p) if p.fullscreen => Some(true),
                    _ => None,
                };
                match action {
                    Some(true) => self.flip_player_fullscreen(window, cx),
                    Some(false) => {
                        if let Some(p) = &mut self.player {
                            p.menu = None;
                        }
                    }
                    None => {}
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn render_browser_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let is_ready = matches!(self.phase, Phase::Ready);
        let user_label: SharedString = self
            .discord_name
            .clone()
            .or_else(|| self.session.as_ref().map(session_display_name))
            .unwrap_or_default()
            .into();

        let mut crumbs: Vec<(String, String)> = vec![("Acervo".into(), String::new())];
        let mut acc = String::new();
        for seg in self.current_path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            crumbs.push((seg.to_owned(), acc.clone()));
        }
        let mut crumb_els = Vec::with_capacity(crumbs.len());
        let last_idx = crumbs.len().saturating_sub(1);
        let twice_hdr = p.mode == ThemeMode::Twice;
        for (i, (label, path)) in crumbs.into_iter().enumerate() {
            let is_last = i == last_idx;
            if i > 0 {
                crumb_els.push(
                    div()
                        .text_xs()
                        .text_color(if twice_hdr { p.primary } else { p.fg_muted })
                        .child(if twice_hdr { "›" } else { "/" })
                        .into_any_element(),
                );
            }
            if twice_hdr {
                let inner = div()
                    .bg(if is_last {
                        gpui_kit::rgb(0x2a0f22)
                    } else {
                        gpui_kit::rgba(0xfcc89bb3)
                    })
                    .px_3()
                    .py(px(5.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(if is_last {
                        gpui_kit::rgb(0xfcc89b)
                    } else {
                        gpui_kit::rgb(0x2a0f22)
                    })
                    .when(i == 0, |el| {
                        el.child(icon(AniIcon::Home, 12.0, gpui_kit::rgb(0x2a0f22).into()))
                    })
                    .child(label);
                crumb_els.push(
                    div()
                        .id(("hdr-crumb", i))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.navigate_to(path.clone(), cx);
                        }))
                        .child(inner)
                        .into_any_element(),
                );
            } else {
                let crumb_el = div()
                    .id(("hdr-crumb", i))
                    .px_2()
                    .py(px(4.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .text_xs()
                    .font_weight(if is_last {
                        gpui_kit::FontWeight::SEMIBOLD
                    } else {
                        gpui_kit::FontWeight::NORMAL
                    })
                    .text_color(if is_last { p.fg_bright } else { p.fg_muted })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate_to(path.clone(), cx);
                    }))
                    .child(label);
                crumb_els.push(crumb_el.into_any_element());
            }
        }

        let parent_path = self.listing.as_ref().and_then(|l| l.parent.clone());
        let reload_path = self.current_path.clone();

        div()
            .h(px(60.0))
            .w_full()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_w_0()
                    .child(
                        div()
                            .id("brand-home")
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap_2()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate_to(String::new(), cx);
                            }))
                            .child(
                                div()
                                    .w(px(30.0))
                                    .h(px(30.0))
                                    .rounded_lg()
                                    .bg(p.primary)
                                    .when(p.mode == ThemeMode::Twice, |el| {
                                        el.bg(gpui_kit::transparent_black())
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if p.mode == ThemeMode::Twice {
                                        img("anigui/twice.png")
                                            .w(px(30.0))
                                            .h(px(30.0))
                                            .object_fit(gpui_kit::ObjectFit::Contain)
                                            .into_any_element()
                                    } else {
                                        icon(AniIcon::Cloud, 16.0, p.primary_fg)
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(if p.mode == ThemeMode::Twice {
                                        "Bricolage Grotesque"
                                    } else {
                                        "Inter"
                                    })
                                    .flex()
                                    .items_center()
                                    .text_base()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .child(div().text_color(p.fg_bright).child("Ani"))
                                    .child(div().text_color(p.primary).child("GUI")),
                            ),
                    )
                    .when(is_ready, |el| {
                        el.child(div().w(px(1.0)).h(px(22.0)).bg(p.border))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .id("hdr-back")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.navigate_back(cx);
                                            }))
                                            .child(icon(
                                                AniIcon::ArrowLeft,
                                                14.0,
                                                if self.history.can_back() {
                                                    p.fg
                                                } else {
                                                    p.fg_muted
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("hdr-fwd")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.navigate_forward(cx);
                                            }))
                                            .child(icon(
                                                AniIcon::ArrowRight,
                                                14.0,
                                                if self.history.can_forward() {
                                                    p.fg
                                                } else {
                                                    p.fg_muted
                                                },
                                            )),
                                    )
                                    .child({
                                        let has_parent = parent_path.is_some();
                                        div()
                                            .id("hdr-up")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(par) = &parent_path {
                                                    this.navigate_to(par.clone(), cx);
                                                }
                                            }))
                                            .child(icon(
                                                AniIcon::ArrowUp,
                                                14.0,
                                                if has_parent {
                                                    p.fg
                                                } else {
                                                    p.fg_muted
                                                },
                                            ))
                                    })
                                    .child(
                                        div()
                                            .id("hdr-reload")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded_md()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.surface_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.load_folder(reload_path.clone(), cx);
                                            }))
                                            .child(icon(AniIcon::Refresh, 14.0, p.fg)),
                                    ),
                            )
                            .child(div().flex().items_center().gap_1().children(crumb_els))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(is_ready, |el| {
                        let popover = self.search_popover_el(cx);
                        el.child(
                            div()
                                .relative()
                                .when(p.mode == ThemeMode::Twice, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .top(px(4.0))
                                            .left(px(4.0))
                                            .right(px(0.0))
                                            .bottom(px(0.0))
                                            .rounded_full()
                                            .bg(gpui_kit::rgb(0x2a0f22)),
                                    )
                                })
                                .child(
                                    div()
                                        .relative()
                                        .w(px(if p.mode == ThemeMode::Twice { 260.0 } else { 220.0 }))
                                        .h(px(if p.mode == ThemeMode::Twice { 38.0 } else { 34.0 }))
                                        .px_2()
                                        .rounded_lg()
                                        .bg(p.bg)
                                        .border_1()
                                        .border_color(p.border)
                                .when(p.mode == ThemeMode::Twice, |el| {
                                    el.rounded_full()
                                        .border_2()
                                        .border_color(gpui_kit::rgb(0x2a0f22))
                                        .bg(gpui_kit::rgb(0xffffff))
                                })
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(icon(AniIcon::Search, 14.0, p.fg_muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&self.search_input).cleanable(true)),
                                )
                                .when_some(popover, |el, pop| el.child(deferred(pop))),
                            )
                        )
                        .child(
                            div()
                                .relative()
                                .when(p.mode == ThemeMode::Twice, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .top(px(3.0))
                                            .left(px(3.0))
                                            .right(px(0.0))
                                            .bottom(px(0.0))
                                            .rounded_full()
                                            .bg(gpui_kit::rgb(0x2a0f22)),
                                    )
                                })
                                .child(
                                    div()
                                        .h(px(34.0))
                                        .p(px(2.0))
                                .rounded_lg()
                                .bg(p.bg)
                                .border_1()
                                .border_color(p.border)
                                .when(p.mode == ThemeMode::Twice, |el| {
                                    el.h(px(44.0))
                                        .rounded_full()
                                        .border_2()
                                        .border_color(gpui_kit::rgb(0x2a0f22))
                                        .bg(gpui_kit::rgb(0xffffff))
                                })
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id("view-grid")
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .when(p.mode == ThemeMode::Twice, |el| {
                                            el.w(px(36.0)).h(px(36.0)).rounded_full()
                                        })
                                        .rounded_md()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .bg(if self.view_mode == ViewMode::Grid {
                                            p.primary
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.view_mode = ViewMode::Grid;
                                            cx.notify();
                                        }))
                                        .child(icon(
                                            AniIcon::Grid,
                                            14.0,
                                            if self.view_mode == ViewMode::Grid {
                                                p.primary_fg
                                            } else {
                                                p.fg_muted
                                            },
                                        )),
                                )
                                .child(
                                    div()
                                        .id("view-list")
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .when(p.mode == ThemeMode::Twice, |el| {
                                            el.w(px(36.0)).h(px(36.0)).rounded_full()
                                        })
                                        .rounded_md()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .bg(if self.view_mode == ViewMode::List {
                                            p.primary
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.view_mode = ViewMode::List;
                                            cx.notify();
                                        }))
                                        .child(icon(
                                            AniIcon::List,
                                            14.0,
                                            if self.view_mode == ViewMode::List {
                                                p.primary_fg
                                            } else {
                                                p.fg_muted
                                            },
                                        )),
                                ),
                            )
                        )
                        .child(
                            div()
                                .id("hdr-catalog")
                                .px_3()
                                .py(px(6.0))
                                .rounded_lg()
                                .cursor_pointer()
                                .bg(if self.nav == NavSection::Catalog {
                                    p.primary_soft
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .hover(|s| s.bg(p.surface_hover))
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(if self.nav == NavSection::Catalog {
                                    p.primary
                                } else {
                                    p.fg
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.nav == NavSection::Catalog {
                                        this.nav = NavSection::Browse;
                                        this.history.push(history::Spot::Folder(
                                            this.current_path.clone(),
                                        ));
                                    } else {
                                        this.nav = NavSection::Catalog;
                                        this.history.push(history::Spot::Catalog);
                                        this.catalog_started = true;
                                        this.ensure_catalog(cx);
                                    }
                                    this.settings.catalog =
                                        this.nav == NavSection::Catalog;
                                    let _ = settings::save(&this.settings);
                                    this.search_page = false;
                                    this.catalog_scroll
                                        .set_offset(Point::new(px(0.0), px(0.0)));
                                    this.sync_presence();
                                    cx.notify();
                                }))
                                .child("Catálogo"),
                        )
                        .child(
                            div()
                                .id("user-chip")
                                .h(px(34.0))
                                .pl(px(4.0))
                                .pr_3()
                                .rounded_full()
                                .bg(p.bg)
                                .border_1()
                                .border_color(if self.show_user_menu {
                                    p.primary
                                } else {
                                    p.border
                                })
                                .hover(|s| s.border_color(p.border_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_user_menu = !this.show_user_menu;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w(px(26.0))
                                        .h(px(26.0))
                                        .rounded_full()
                                        .overflow_hidden()
                                        .bg(p.primary_soft)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(if let Some(av) = self.avatar.clone() {
                                            img(ImageSource::Render(av))
                                                .size_full()
                                                .object_fit(gpui_kit::ObjectFit::Cover)
                                                .into_any_element()
                                        } else {
                                            div()
                                                .text_xs()
                                                .font_weight(gpui_kit::FontWeight::BOLD)
                                                .text_color(p.primary)
                                                .child("U")
                                                .into_any_element()
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(p.fg_bright)
                                        .child(user_label),
                                ),
                        )
                    })

            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let overlay_open = self.modal.is_some()
            || self.player.is_some()
            || self.reader.is_some()
            || self.ctx_menu.is_some()
            || self.folder_confirm.is_some()
            || self.pl_delete.is_some()
            || self.pl_picker;
        let primary10 = gpui_kit::Hsla { a: 0.1, ..p.primary };
        let primary30 = gpui_kit::Hsla { a: 0.3, ..p.primary };

        // Árvore: Acervo + segmentos do caminho atual + pastas da listagem corrente (como no egui).
        let mut nodes: Vec<(usize, String, String, bool)> = Vec::new();
        nodes.push((
            0,
            "Acervo".into(),
            String::new(),
            self.current_path.is_empty(),
        ));
        let mut acc = String::new();
        let mut depth = 1usize;
        for seg in self.current_path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let is_active = acc == self.current_path;
            nodes.push((depth, seg.to_owned(), acc.clone(), is_active));
            depth += 1;
        }
        if let Some(listing) = &self.listing {
            for f in listing.files.iter().filter(|f| f.is_directory) {
                nodes.push((
                    depth,
                    f.name.clone(),
                    media::join_path(&self.current_path, &f.name),
                    false,
                ));
            }
        }

        let mut tree_rows: Vec<gpui_kit::AnyElement> = Vec::new();
        for (i, (level, label, node_path, active)) in nodes.iter().enumerate() {
            let active = *active;
            let is_fav = !node_path.is_empty() && self.is_favorite(node_path);
            let hovered = self.hover_tree.as_deref() == Some(node_path.as_str()) && !overlay_open;
            let indent = (*level as f32 * 14.0).min(70.0);
            let nav_path = node_path.clone();
            let star_path = node_path.clone();
            let hover_path = node_path.clone();
            tree_rows.push(
                div()
                    .id(("tree", i))
                    .h(px(32.0))
                    .mx_2()
                    .px_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(if active {
                        primary10
                    } else if hovered {
                        p.surface_hover
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .border_1()
                    .border_color(if active { primary30 } else { gpui_kit::transparent_black() })
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.hover_tree = Some(hover_path.clone());
                        } else if this.hover_tree.as_deref() == Some(hover_path.as_str()) {
                            this.hover_tree = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !active {
                            this.navigate_to(nav_path.clone(), cx);
                        }
                    }))
                    .child(div().w(px(indent)).flex_shrink_0())
                    .child(icon(
                        if node_path.is_empty() {
                            AniIcon::Home
                        } else {
                            AniIcon::Folder
                        },
                        16.0,
                        if active {
                            p.primary
                        } else if hovered {
                            p.fg
                        } else {
                            p.fg_muted
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(if active {
                                gpui_kit::FontWeight::SEMIBOLD
                            } else {
                                gpui_kit::FontWeight::MEDIUM
                            })
                            .text_color(p.fg)
                            .truncate()
                            .child(label.clone()),
                    )
                    .when(!node_path.is_empty() && (is_fav || hovered), |el| {
                        el.child(
                            div()
                                .id(("tree-fav", i))
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded_md()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.surface_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle_favorite(&star_path, cx);
                                }))
                                .child(icon(
                                    AniIcon::Star,
                                    14.0,
                                    if is_fav { p.warning } else { p.fg_muted },
                                )),
                        )
                    })
                    .into_any_element(),
            );
        }

        let mut pl_rows: Vec<gpui_kit::AnyElement> = Vec::new();
        for (i, pl) in self.playlists.playlists.iter().take(5).enumerate() {
            let pid = pl.id;
            let active = self.nav == NavSection::Playlist(pid);
            let hovered = self.hover_pl == Some(pid) && !overlay_open;
            pl_rows.push(
                div()
                    .id(("side-pl", i))
                    .h(px(32.0))
                    .mx_2()
                    .px_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(if active {
                        primary10
                    } else if hovered {
                        p.surface_hover
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .border_1()
                    .border_color(if active { primary30 } else { gpui_kit::transparent_black() })
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                        if *hov {
                            this.hover_pl = Some(pid);
                        } else if this.hover_pl == Some(pid) {
                            this.hover_pl = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_playlist(pid, cx);
                    }))
                    .child(icon(
                        AniIcon::List,
                        14.0,
                        if active { p.primary } else { p.fg_muted },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(if active {
                                gpui_kit::FontWeight::SEMIBOLD
                            } else {
                                gpui_kit::FontWeight::MEDIUM
                            })
                            .text_color(if active { p.fg } else { p.fg_muted })
                            .truncate()
                            .child(pl.name.clone()),
                    )
                    .when(hovered, |el| {
                        el.child(
                            div()
                                .id(("side-pl-rm", i))
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded_md()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.surface_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.pl_delete = Some(pid);
                                    cx.notify();
                                }))
                                .child(icon(AniIcon::X, 12.0, p.fg_muted)),
                        )
                    })
                    .into_any_element(),
            );
        }

        let mut fav_rows: Vec<gpui_kit::AnyElement> = Vec::new();
        if self.favorites_open {
            for (i, fav) in self.favorites.iter().take(5).enumerate() {
                let path = fav.clone();
                let leaf: SharedString = fav
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(fav)
                    .to_owned()
                    .into();
                let active = fav == &self.current_path;
                let hovered = self.hover_fav.as_deref() == Some(path.as_str()) && !overlay_open;
                let nav_path = path.clone();
                let rm_path = path.clone();
                let hover_path = path.clone();
                fav_rows.push(
                    div()
                        .id(("side-fav", i))
                        .h(px(32.0))
                        .mx_2()
                        .px_2()
                        .rounded_lg()
                        .cursor_pointer()
                        .bg(if active {
                            primary10
                        } else if hovered {
                            p.surface_hover
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .flex()
                        .items_center()
                        .gap_2()
                        .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                            if *hov {
                                this.hover_fav = Some(hover_path.clone());
                            } else if this.hover_fav.as_deref() == Some(hover_path.as_str()) {
                                this.hover_fav = None;
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !active {
                                this.navigate_to(nav_path.clone(), cx);
                            }
                        }))
                        .child(icon(
                            AniIcon::Folder,
                            14.0,
                            if active { p.primary } else { p.fg_muted },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(p.fg)
                                .truncate()
                                .child(leaf),
                        )
                        .when(hovered, |el| {
                            el.child(
                                div()
                                    .id(("side-fav-rm", i))
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_favorite(&rm_path, cx);
                                    }))
                                    .child(icon(AniIcon::X, 12.0, p.fg_muted)),
                            )
                        })
                        .into_any_element(),
                );
            }
        }

        div()
            .w(px(240.0))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .id("side-scroll")
                    .flex_1()
                    .min_h_0()
                    .track_scroll(&self.sidebar_scroll)
                    .overflow_y_scroll()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener({
                            let handle = self.sidebar_scroll.clone();
                            move |this, ev: &MouseDownEvent, _, cx| {
                                if ev.button == MouseButton::Middle {
                                    this.scroll_drag = Some((handle.clone(), ev.position.y));
                                    cx.stop_propagation();
                                }
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                        if ev.pressed_button != Some(MouseButton::Middle) {
                            return;
                        }
                        let Some((handle, last_y)) = this.scroll_drag.clone() else {
                            return;
                        };
                        let y = ev.position.y;
                        let off = handle.offset();
                        handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                        this.scroll_drag = Some((handle, y));
                    }))
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(|this, ev: &MouseUpEvent, _, _| {
                            if ev.button == MouseButton::Middle {
                                this.scroll_drag = None;
                            }
                        }),
                    )
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px_4()
                            .pt_3()
                            .pb_2()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(p.fg_muted)
                            .child("DIRETÓRIOS"),
                    )
                    .children(tree_rows)
                    .child(div().h(px(8.0))),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border).flex_shrink_0())
            .child(
                div()
                    .px_2()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .h(px(28.0))
                            .px_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.fg_muted)
                                    .child("PLAYLISTS"),
                            )
                            .child(
                                div()
                                    .id("new-playlist-btn")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let id = this.playlists.create("");
                                        let _ = playlist::save(&this.playlists);
                                        this.open_playlist(id, cx);
                                    }))
                                    .child(icon(AniIcon::Plus, 14.0, p.fg_muted)),
                            ),
                    )
                    .child(if pl_rows.is_empty() {
                        div()
                            .px_3()
                            .py(px(4.0))
                            .text_xs()
                            .text_color(p.fg_muted)
                            .child("Nenhuma playlist ainda")
                            .into_any_element()
                    } else {
                        div().flex().flex_col().gap_1().children(pl_rows).into_any_element()
                    }),
            )
            .child(div().h(px(1.0)).w_full().bg(p.border).flex_shrink_0())
            .child(
                div()
                    .px_2()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id("side-favs-hdr")
                            .h(px(38.0))
                            .px_2()
                            .rounded_lg()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .flex()
                            .items_center()
                            .gap_2()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.favorites_open = !this.favorites_open;
                                cx.notify();
                            }))
                            .child(icon(AniIcon::Star, 14.0, p.warning))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg)
                                    .child("Favoritos"),
                            )
                            .child(
                                div().flex_1().flex().justify_end().child(icon(
                                    if self.favorites_open {
                                        AniIcon::ChevronDown
                                    } else {
                                        AniIcon::ChevronRight
                                    },
                                    14.0,
                                    p.fg_muted,
                                )),
                            ),
                    )
                    .when(self.favorites_open, |el| {
                        if fav_rows.is_empty() {
                            el.child(
                                div()
                                    .px_3()
                                    .py(px(4.0))
                                    .text_xs()
                                    .text_color(p.fg_muted)
                                    .child("Nenhum favorito ainda"),
                            )
                        } else {
                            el.children(fav_rows)
                        }
                    }),
            )
    }
    fn render_auth_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .relative()
                    .when(p.mode == ThemeMode::Twice, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(6.0))
                                .left(px(6.0))
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .rounded_2xl()
                                .bg(gpui_kit::rgb(0x2a0f22)),
                        )
                    })
                    .child(
                        div()
                            .w_full()
                            .max_w(px(440.0))
                    .p_7()
                    .rounded_2xl()
                    .bg(p.surface_elevated)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(44.0))
                                    .h(px(44.0))
                                    .rounded_lg()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(gpui_kit::linear_gradient(
                                        135.0,
                                        gpui_kit::linear_color_stop(p.primary, 0.0),
                                        gpui_kit::linear_color_stop(
                                            gpui_kit::Hsla { a: 0.7, ..p.primary },
                                            1.0,
                                        ),
                                    ))
                                    .child(icon(
                                        AniIcon::Cloud,
                                        22.0,
                                        gpui_kit::rgb(0xffffff).into(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .child(
                                        div()
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Bricolage Grotesque"
                                            } else {
                                                "Inter"
                                            })
                                            .text_2xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.fg_bright)
                                            .child("Anitsu"),
                                    )
                                    .child(
                                        div()
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Bricolage Grotesque"
                                            } else {
                                                "Inter"
                                            })
                                            .text_2xl()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.primary)
                                            .child(" Cloud"),
                                    ),
                            ),
                    )
                    .child(match &self.phase {
                        Phase::Loading => div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_bright)
                                    .child("Conectando ao acervo"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.fg_muted)
                                    .child("Carregando sessão salva e listagem inicial…"),
                            )
                            .into_any_element(),
                        Phase::LoggingIn => {
                            let mut col = div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(p.fg_bright)
                                        .child("Aguardando autorização"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(p.fg_muted)
                                        .child("Conclua o login com Discord no navegador."),
                                );
                            if let Some(url) = &self.login_url {
                                col = col
                                    .child(
                                        div()
                                            .mt_1()
                                            .text_xs()
                                            .text_color(p.fg_muted)
                                            .truncate()
                                            .child(url.clone()),
                                    )
                                    .child(footer_btn(
                                        p,
                                        "copy-login",
                                        "Copiar link",
                                        160.0,
                                        36.0,
                                        true,
                                        true,
                                        cx,
                                        {
                                            let url = url.clone();
                                            move |_this, cx| {
                                                cx.write_to_clipboard(
                                                    gpui_kit::ClipboardItem::new_string(url.clone()),
                                                );
                                            }
                                        },
                                    ));
                            }
                            col.into_any_element()
                        }
                        Phase::LoggedOut => {
                            let mut col = div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(p.fg_bright)
                                        .child("Entre para acessar o acervo"),
                                );
                            if let Some(note) = &self.login_note {
                                col = col.child(
                                    div()
                                        .text_sm()
                                        .text_color(p.destructive)
                                        .truncate()
                                        .child(note.clone()),
                                );
                            } else {
                                col = col.child(
                                    div()
                                        .text_sm()
                                        .text_color(p.fg_muted)
                                        .child(
                                            "O login abre no navegador do sistema via Discord.",
                                        ),
                                );
                            }
                            col.child(footer_btn(
                                p,
                                "discord-login-btn",
                                "Entrar com Discord",
                                200.0,
                                36.0,
                                true,
                                true,
                                cx,
                                |this, cx| this.start_login(cx),
                            ))
                            .into_any_element()
                        }
                        Phase::Error(msg) => div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_bright)
                                    .child("Falha na conexão"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.destructive)
                                    .truncate()
                                    .child(msg.clone()),
                            )
                            .child(footer_btn(
                                p,
                                "auth-retry",
                                "Tentar de novo",
                                160.0,
                                36.0,
                                true,
                                true,
                                cx,
                                |this, cx| {
                                    this.phase = Phase::Loading;
                                    this.spawn_restore();
                                    cx.notify();
                                },
                            ))
                            .into_any_element(),
                        Phase::Ready => div().into_any_element(),
                    }),
            )
            )
    }
    fn render_catalog(&mut self, content_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        if let Some((done, total)) = self.catalog_progress {
            return div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .text_color(p.fg_muted)
                .child(format!("Carregando catálogo… {done}/{total}"))
                .into_any_element();
        }
        if self.catalog.is_empty() {
            if let Some(err) = self.catalog_error.clone() {
                return div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .text_color(p.fg_muted)
                            .child(format!("Catálogo indisponível: {err}")),
                    )
                    .child(footer_btn(
                        p,
                        "catalog-retry",
                        "Tentar de novo",
                        150.0,
                        36.0,
                        true,
                        false,
                        cx,
                        |this, cx| {
                            this.catalog_error = None;
                            this.catalog_busy = false;
                            this.ensure_catalog(cx);
                        },
                    ))
                    .into_any_element();
            }
            let msg = if self.catalog_busy {
                "Carregando catálogo… 0/0"
            } else {
                "Catálogo indisponível"
            };
            return div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .text_color(p.fg_muted)
                .child(msg)
                .into_any_element();
        }

        let filtered: Vec<catalog::Entry> = self
            .catalog
            .iter()
            .filter(|e| match self.catalog_letter {
                None => true,
                Some(letter) => catalog::initial_letter(&e.name) == Some(letter),
            })
            .cloned()
            .collect();

        for e in &filtered {
            if !self.covers.contains(e.id) {
                self.request_cover(e);
            }
        }

        let mut letter_btns: Vec<gpui_kit::AnyElement> = Vec::new();
        let mut letters: Vec<(String, Option<char>)> = vec![("Todos".to_owned(), None)];
        for i in 0..26u8 {
            letters.push((((b'A' + i) as char).to_string(), Some((b'A' + i) as char)));
        }
        for (i, (label, value)) in letters.iter().enumerate() {
            let active = self.catalog_letter == *value;
            let w = if value.is_none() { 46.0 } else { 20.0 };
            let label2 = label.clone();
            let value2 = *value;
            letter_btns.push(
                div()
                    .id(("letter", i))
                    .w(px(w))
                    .h(px(28.0))
                    .flex_shrink_0()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if active {
                        p.primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| if active { s } else { s.bg(p.surface_hover) })
                    .text_xs()
                    .font_weight(if active {
                        gpui_kit::FontWeight::SEMIBOLD
                    } else {
                        gpui_kit::FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        gpui_kit::Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }
                    } else {
                        p.fg
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.catalog_letter = value2;
                        this.catalog_scroll
                            .set_offset(Point::new(px(0.0), px(0.0)));
                        cx.notify();
                    }))
                    .child(label2)
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .px_1()
                    .overflow_hidden()
                    .children(letter_btns),
            )
            .child(
                div()
                    .id("catalog-scroll")
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .track_scroll(&self.catalog_scroll)
                    .overflow_y_scroll()
                    .on_mouse_down(MouseButton::Middle, cx.listener({
                        let handle = self.catalog_scroll.clone();
                        move |this, ev: &MouseDownEvent, _, cx| {
                            if ev.button == MouseButton::Middle {
                                this.scroll_drag = Some((handle.clone(), ev.position.y));
                                cx.stop_propagation();
                            }
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                        if ev.pressed_button != Some(MouseButton::Middle) {
                            return;
                        }
                        let Some((handle, last_y)) = this.scroll_drag.clone() else {
                            return;
                        };
                        let y = ev.position.y;
                        let off = handle.offset();
                        handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                        this.scroll_drag = Some((handle, y));
                    }))
                    .on_mouse_up(MouseButton::Middle, cx.listener(|this, ev: &MouseUpEvent, _, _| {
                        if ev.button == MouseButton::Middle {
                            this.scroll_drag = None;
                        }
                    }))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(p.fg_bright)
                            .child(format!("Catálogo ({} séries)", filtered.len())),
                    )
                    .child(self.render_entry_grid(&filtered, content_w, cx)),
            )
            .into_any_element()
    }

    fn render_entry_grid(
        &self,
        entries: &[catalog::Entry],
        content_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = self.palette;
        if entries.is_empty() {
            return div()
                .py(px(40.0))
                .flex()
                .justify_center()
                .text_base()
                .text_color(p.fg_muted)
                .child("Nenhum resultado encontrado")
                .into_any_element();
        }
        let cols = (((content_w + 16.0) / 200.0).floor() as usize).max(1);
        let gap = 16.0;
        let card_w = (content_w - gap * (cols as f32 - 1.0)) / cols as f32;
        let cover_h = card_w * 1.5;
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        let mut idx = 0usize;
        for chunk in entries.chunks(cols) {
            let mut row_els: Vec<gpui_kit::AnyElement> = Vec::new();
            for entry in chunk {
                row_els.push(self.render_catalog_card(entry, card_w, cover_h, idx, cx));
                idx += 1;
            }
            rows.push(
                div()
                    .flex()
                    .gap(px(gap))
                    .children(row_els)
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(gap))
            .children(rows)
            .into_any_element()
    }

    fn render_catalog_card(
        &self,
        entry: &catalog::Entry,
        card_w: f32,
        cover_h: f32,
        index: usize,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = self.palette;
        let folder = entry.folder();
        let cover_img = self.covers.get(entry.id).cloned();
        let title = if entry.title.is_empty() {
            entry.name.clone()
        } else {
            entry.title.clone()
        };
        let mut meta_parts: Vec<String> = Vec::new();
        if let Some(year) = entry.year {
            meta_parts.push(year.to_string());
        }
        if let Some(eps) = entry.episodes {
            meta_parts.push(format!("{eps} eps"));
        }
        let meta = meta_parts.join(" • ");
        div()
            .id(("cat-card", index))
            .w(px(card_w))
            .rounded_xl()
            .overflow_hidden()
            .bg(p.surface)
            .border_1()
            .border_color(gpui_kit::Hsla { a: 0.5, ..p.border })
            .hover(|s| {
                s.bg(p.surface_hover)
                    .border_color(gpui_kit::Hsla { a: 0.3, ..p.primary })
            })
            .cursor_pointer()
            .flex()
            .flex_col()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.catalog = false;
                let _ = settings::save(&this.settings);
                this.navigate_to(folder.clone(), cx);
            }))
            .child(
                div()
                    .w_full()
                    .h(px(cover_h))
                    .bg(p.surface_elevated)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if let Some(frame) = cover_img {
                        img(ImageSource::Render(frame))
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        icon(AniIcon::Folder, 28.0, p.fg_muted).into_any_element()
                    }),
            )
            .child(
                div()
                    .px_2()
                    .pt_1()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.fg)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .text_color(p.fg_muted)
                                    .truncate()
                                    .child(meta),
                            )
                            .when_some(entry.score, |el, score| {
                                el.child(icon(AniIcon::Star, 10.0, p.warning))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.fg_muted)
                                            .child(format!("{score:.2}")),
                                    )
                            }),
                    ),
            )
            .into_any_element()
    }
    fn search_popover_el(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if self.search_query.trim().is_empty() || self.search_page {
            return None;
        }
        let p = self.palette;
        // (nome, caminho, rótulo, é pasta) — servidor primeiro, catálogo só no fallback.
        let mut rows: Vec<(String, String, String, bool)> = Vec::new();
        if !self.search_hits.is_empty() {
            rows = self
                .search_hits
                .iter()
                .take(6)
                .map(|e| (e.name.clone(), e.folder(), "catálogo".to_owned(), true))
                .collect();
        } else if let Some(results) = &self.search_results {
            let (matched, others) = split_hits(&results.results, self.search_query.trim());
            rows = matched
                .iter()
                .chain(others.iter())
                .take(6)
                .map(|r| {
                    // O servidor rotula a pasta pelo tipo (anime/manga/...), não "directory":
                    // quem decide pasta vs arquivo é a extensão do caminho.
                    let name = r.path.rsplit('/').next().unwrap_or(&r.path);
                    let is_dir = !media::is_downloadable(name);
                    (r.name.clone(), r.path.clone(), r.kind.clone(), is_dir)
                })
                .collect();
        }
        if rows.is_empty() && !self.search_loading && self.search_results.is_none() {
            return None;
        }

        let mut row_els = Vec::with_capacity(rows.len());
        for (i, (name, path, kind, is_dir)) in rows.iter().enumerate() {
            let target = path.clone();
            let is_dir = *is_dir;
            row_els.push(
                div()
                    .id(("sr", i))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .hover(|s| s.bg(p.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_2()
                    .justify_between()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_dir {
                            this.navigate_to(target.clone(), cx);
                        } else {
                            let parent = target
                                .rsplit_once('/')
                                .map(|(a, _)| a.to_owned())
                                .unwrap_or_default();
                            this.navigate_to(parent, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(p.fg)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg_muted)
                                    .truncate()
                                    .child(path.clone()),
                            ),
                    )
                    .child(div().text_xs().text_color(p.fg_muted).child(kind.clone()))
                    .into_any_element(),
            );
        }

        let panel = div()
            .absolute()
            .top(px(38.0))
            .right_0()
            .w(px(320.0))
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .p_1()
            .flex()
            .flex_col()
            .gap_1();
        Some(if row_els.is_empty() {
            let msg = if self.search_loading {
                "Buscando…"
            } else {
                "Nenhum resultado. Enter abre a busca completa."
            };
            panel
                .child(div().px_2().py_2().text_sm().text_color(p.fg_muted).child(msg))
                .into_any_element()
        } else {
            panel.children(row_els).into_any_element()
        })
    }

    fn render_browse(&self, content_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        if self.search_page && (self.search_results.is_some() || !self.search_hits.is_empty()) {
            let q = self.search_query.trim().to_owned();
            let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
            let label = if !self.search_hits.is_empty() {
                format!("{} no catálogo local para \"{}\"", self.search_hits.len(), q)
            } else if let Some(search) = &self.search_results {
                let (matched, others) = split_hits(&search.results, &q);
                let split = matched.len();
                let total = matched.len() + others.len();
                let has_others = split > 0 && split < total;
                let mut idx = 0usize;
                for (r, is_matched) in matched
                    .iter()
                    .map(|r| (r, true))
                    .chain(others.iter().map(|r| (r, false)))
                {
                    if idx == split && has_others {
                        rows.push(
                            div()
                                .px_1()
                                .pt_2()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(p.fg_muted)
                                .child("Outros resultados (por aproximação)")
                                .into_any_element(),
                        );
                    }
                    let target = r.path.clone();
                    let is_dir =
                        !media::is_downloadable(r.path.rsplit('/').next().unwrap_or(&r.path));
                    rows.push(
                        div()
                            .id(("search-res", idx))
                            .px_4()
                            .py_2()
                            .rounded_xl()
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border)
                            .hover(|s| s.border_color(p.primary))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap_3()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_dir {
                                    this.navigate_to(target.clone(), cx);
                                } else {
                                    let parent = target
                                        .rsplit_once('/')
                                        .map(|(a, _)| a.to_owned())
                                        .unwrap_or_default();
                                    this.navigate_to(parent, cx);
                                }
                            }))
                            .child(
                                div()
                                    .px_2()
                                    .py(px(2.0))
                                    .rounded_md()
                                    .bg(p.surface_elevated)
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(if is_matched { p.primary } else { p.fg_muted })
                                    .child(r.kind.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(if is_matched { p.fg } else { p.fg_muted })
                                            .truncate()
                                            .child(r.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.fg_muted)
                                            .truncate()
                                            .child(r.path.clone()),
                                    ),
                            )
                            .into_any_element(),
                    );
                    idx += 1;
                }
                if has_others {
                    format!(
                        "{} resultados para \"{}\" — {} casam e {} são aproximados",
                        total, q, split, total - split
                    )
                } else {
                    format!("{} resultados para \"{}\"", total, q)
                }
            } else {
                String::new()
            };

            if rows.is_empty() {
                return div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(p.fg_muted)
                    .child(if self.search_loading {
                        "Buscando…"
                    } else {
                        "Nenhum resultado encontrado"
                    })
                    .into_any_element();
            }

            return div()
                .id("search-scroll")
                .relative()
                .flex_1()
                .h_full()
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .track_scroll(&self.search_scroll)
                .overflow_y_scroll()
                .on_mouse_down(MouseButton::Middle, cx.listener({
                    let handle = self.search_scroll.clone();
                    move |this, ev: &MouseDownEvent, _, cx| {
                        if ev.button == MouseButton::Middle {
                            this.scroll_drag = Some((handle.clone(), ev.position.y));
                            cx.stop_propagation();
                        }
                    }
                }))
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                    if ev.pressed_button != Some(MouseButton::Middle) {
                        return;
                    }
                    let Some((handle, last_y)) = this.scroll_drag.clone() else {
                        return;
                    };
                    let y = ev.position.y;
                    let off = handle.offset();
                    handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                    this.scroll_drag = Some((handle, y));
                }))
                .on_mouse_up(MouseButton::Middle, cx.listener(|this, ev: &MouseUpEvent, _, _| {
                    if ev.button == MouseButton::Middle {
                        this.scroll_drag = None;
                    }
                }))
                .child(twice_dots_el(p))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(p.fg_muted)
                                .child(label),
                        )
                        .child(
                            div()
                                .id("back-from-search")
                                .px_3()
                                .py(px(5.0))
                                .rounded_md()
                                .bg(p.surface_elevated)
                                .border_1()
                                .border_color(p.border)
                                .cursor_pointer()
                                .text_xs()
                                .text_color(p.fg)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_page = false;
                                    cx.notify();
                                }))
                                .child("Voltar às pastas"),
                        ),
                )
                .child(if !self.search_hits.is_empty() {
                    self.render_entry_grid(&self.search_hits, content_w, cx)
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(rows)
                        .into_any_element()
                })
                .into_any_element();
        }

        let Some(listing) = &self.listing else {
            return div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(p.fg_muted)
                .child("Carregando diretório...")
                .into_any_element();
        };

        div()
            .relative()
            .flex_1()
            .h_full()
            .p_4()
            .flex()
            .flex_col()
            .child(twice_dots_el(p))
            .child(
                div()
                    .id("browser-scroll")
                    .flex_1()
                    .track_scroll(&self.browse_scroll)
                    .overflow_y_scroll()
                    .on_mouse_down(MouseButton::Middle, cx.listener({
                        let handle = self.browse_scroll.clone();
                        move |this, ev: &MouseDownEvent, _, cx| {
                            if ev.button == MouseButton::Middle {
                                this.scroll_drag = Some((handle.clone(), ev.position.y));
                                cx.stop_propagation();
                            }
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                        if ev.pressed_button != Some(MouseButton::Middle) {
                            return;
                        }
                        let Some((handle, last_y)) = this.scroll_drag.clone() else {
                            return;
                        };
                        let y = ev.position.y;
                        let off = handle.offset();
                        handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                        this.scroll_drag = Some((handle, y));
                    }))
                    .on_mouse_up(MouseButton::Middle, cx.listener(|this, ev: &MouseUpEvent, _, _| {
                        if ev.button == MouseButton::Middle {
                            this.scroll_drag = None;
                        }
                    }))
                    .child(if self.view_mode == ViewMode::Grid {
                        let twice = p.mode == ThemeMode::Twice;
                        let gap = if twice { 18.0 } else { 16.0 };
                        let row_gap = if twice { 26.0 } else { 16.0 };
                        let cols = columns_for_width(content_w);
                        let card_w =
                            ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
                        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
                        let mut idx = 0usize;
                        for chunk in listing.files.chunks(cols) {
                            let mut row_els: Vec<gpui_kit::AnyElement> = Vec::new();
                            for item in chunk {
                                row_els.push(
                                    self.render_grid_card(idx, item, card_w, cx)
                                        .into_any_element(),
                                );
                                idx += 1;
                            }
                            rows.push(
                                div()
                                    .flex()
                                    .gap(px(gap))
                                    .children(row_els)
                                    .into_any_element(),
                            );
                        }
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(row_gap))
                            .children(rows)
                            .into_any_element()
                    } else {
                        let tc = table_cols(content_w);
                        let n = listing.files.len();
                        let all_selected = n > 0
                            && listing
                                .files
                                .iter()
                                .all(|f| self.selected.contains(&f.name));
                        let border_soft = gpui_kit::Hsla { a: 0.5, ..p.border };
                        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
                        for (i, item) in listing.files.iter().enumerate() {
                            rows.push(
                                self.render_list_row(i, item, tc, i + 1 == n, cx)
                                    .into_any_element(),
                            );
                        }
                        div()
                            .relative()
                            .when(p.mode == ThemeMode::Twice, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top(px(6.0))
                                        .left(px(6.0))
                                        .right(px(0.0))
                                        .bottom(px(0.0))
                                        .rounded_2xl()
                                        .bg(gpui_kit::rgb(0x2a0f22)),
                                )
                            })
                            .child(
                                div()
                                    .border_1()
                                    .border_color(border_soft)
                                    .rounded_lg()
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .when(p.mode == ThemeMode::Twice, |el| {
                                        el.bg(p.surface)
                                            .border_2()
                                            .border_color(gpui_kit::rgb(0x2a0f22))
                                            .rounded_2xl()
                                    })
                            .child(
                                div()
                                    .h(px(44.5))
                                    .flex()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(gpui_kit::Hsla { a: 0.3, ..p.border })
                                    .when(p.mode == ThemeMode::Twice, |el| {
                                        el.bg(gpui_kit::rgb(0xfff4ec))
                                    })
                                    .child(
                                        div()
                                            .w(px(48.0))
                                            .h_full()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .id("tbl-check-all")
                                                    .w(px(32.0))
                                                    .h(px(32.0))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let all = this
                                                            .listing
                                                            .as_ref()
                                                            .map(|l| {
                                                                !l.files.is_empty()
                                                                    && l.files.iter().all(|f| {
                                                                        this.selected
                                                                            .contains(&f.name)
                                                                    })
                                                            })
                                                            .unwrap_or(false);
                                                        if all {
                                                            this.selected.clear();
                                                        } else if let Some(l) = &this.listing {
                                                            for f in &l.files {
                                                                if !this.selected.contains(&f.name) {
                                                                    this.selected
                                                                        .push(f.name.clone());
                                                                }
                                                            }
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(checkbox_visual(p, all_selected)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Bricolage Grotesque"
                                            } else {
                                                "Inter"
                                            })
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.fg_muted)
                                            .child(if p.mode == ThemeMode::Twice { "NOME" } else { "Nome" }),
                                    )
                                    .child(
                                        div()
                                            .w(px(tc.size_w))
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Bricolage Grotesque"
                                            } else {
                                                "Inter"
                                            })
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.fg_muted)
                                            .child(if p.mode == ThemeMode::Twice {
                                                "TAMANHO"
                                            } else {
                                                "Tamanho"
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w(px(tc.date_w))
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Bricolage Grotesque"
                                            } else {
                                                "Inter"
                                            })
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.fg_muted)
                                            .child(if p.mode == ThemeMode::Twice {
                                                "MODIFICADO"
                                            } else {
                                                "Modificado"
                                            }),
                                    )
                                    .when(p.mode != ThemeMode::Twice, |el| {
                                        el.child(
                                        div()
                                            .w(px(72.0))
                                            .font_family("Inter")
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.fg_muted)
                                            .child("Ações"),
                                        )
                                    })
                            )
                            .children(rows)
                            .into_any_element()
                                )
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }

    fn render_twice_file_card(
        &self,
        index: usize,
        item: &FileInfo,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = self.palette;
        let ink_hsla: gpui_kit::Hsla = gpui_kit::rgb(0x2a0f22).into();
        let is_selected = self.selected.contains(&item.name);
        let overlay_open = self.modal.is_some()
            || self.player.is_some()
            || self.reader.is_some()
            || self.ctx_menu.is_some()
            || self.folder_confirm.is_some()
            || self.pl_delete.is_some()
            || self.pl_picker;
        let hovered = self.hover_card == Some(index) && !overlay_open;
        let card_h = (card_w * 0.55).max(130.0);
        let full_path = media::join_path(&self.current_path, &item.name);
        let item_click = item.clone();
        let chk_name = item.name.clone();
        let ext = item
            .name
            .rsplit('.')
            .next()
            .filter(|e| !e.is_empty() && *e != item.name)
            .unwrap_or("file")
            .to_lowercase();
        let meta = format!(
            "{} • {}",
            format_size_1dp(item.size),
            format_date_pt(&item.modified)
        );

        let card = div()
            .id(("grid-card", index))
            .relative()
            .w(px(card_w))
            .h(px(card_h))
            .rounded_2xl()
            .bg(p.surface)
            .border_2()
            .border_color(if is_selected { p.primary } else { ink_hsla })
            .p_4()
            .cursor_pointer()
            .flex()
            .flex_col()
            .on_hover(cx.listener({
                let idx = index;
                move |this, hov: &bool, _, cx| {
                    if *hov {
                        this.hover_card = Some(idx);
                    } else if this.hover_card == Some(idx) {
                        this.hover_card = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let target = CtxTarget::File {
                        remote: full_path.clone(),
                        name: item.name.clone(),
                        size: item.size,
                    };
                    move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.ctx_menu = Some(CtxMenu {
                            target: target.clone(),
                            pos: ev.position,
                        });
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if ev.click_count() >= 2 {
                    cx.stop_propagation();
                    this.play_click = None;
                    this.enqueue_file(&item_click, cx);
                } else {
                    this.play_click = Some((
                        Instant::now() + Duration::from_millis(320),
                        item_click.clone(),
                    ));
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
                            .flex_shrink_0()
                            .when(hovered || is_selected, |el| {
                                el.child(
                                    div()
                                        .id(("grid-chk", index))
                                        .w(px(20.0))
                                        .h(px(20.0))
                                        .rounded_sm()
                                        .rounded(px(6.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .bg(if is_selected {
                                            p.primary
                                        } else {
                                            gpui_kit::Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }
                                        })
                                        .border_2()
                                        .border_color(if is_selected {
                                            p.primary
                                        } else {
                                            ink_hsla
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(pos) = this
                                                .selected
                                                .iter()
                                                .position(|n| *n == chk_name)
                                            {
                                                this.selected.remove(pos);
                                            } else {
                                                this.selected.push(chk_name.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(if is_selected {
                                            icon(AniIcon::Check, 12.0, p.primary_fg)
                                                .into_any_element()
                                        } else {
                                            div().into_any_element()
                                        }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w(px(48.0))
                            .h(px(48.0))
                            .flex_shrink_0()
                            .rounded_xl()
                            .bg(p.primary)
                            .border_2()
                            .border_color(ink_hsla)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                AniIcon::Play,
                                24.0,
                                gpui_kit::rgb(0xffffff).into(),
                            )),
                    )
                    .child(
                        div()
                            .px_2()
                            .h(px(19.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(ink_hsla)
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .font_family("Bricolage Grotesque")
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(gpui_kit::rgb(0xfcc89b))
                                    .child(ext.clone()),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id(("pl-dl", index))
                            .w(px(38.0))
                            .h(px(38.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(gpui_kit::rgb(0xffffff))
                            .border_2()
                            .border_color(ink_hsla)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener({
                                let remote = full_path.clone();
                                let nm = item.name.clone();
                                let sz = item.size;
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.enqueue_remote(remote.clone(), nm.clone(), sz, cx);
                                }
                            }))
                            .child(icon(AniIcon::Download, 16.0, ink_hsla)),
                    ),
            )
            .child(
                div()
                    .mt_3()
                    .font_family("Bricolage Grotesque")
                    .text_lg()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(ink_hsla)
                    .line_clamp(2)
                    .child(item.name.clone()),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(ink_hsla)
                    .child(meta),
            );

        let off = if hovered { 7.0 } else { 4.0 };
        div()
            .relative()
            .w(px(card_w))
            .h(px(card_h))
            .flex_shrink_0()
            .mt(if hovered { px(-2.0) } else { px(0.0) })
            .ml(if hovered { px(-2.0) } else { px(0.0) })
            .child(
                div()
                    .absolute()
                    .top(px(off))
                    .left(px(off))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .rounded_2xl()
                    .bg(ink_hsla),
            )
            .child(card)
            .into_any_element()
    }

    fn render_grid_card(
        &self,
        index: usize,
        item: &FileInfo,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let full_path = media::join_path(&self.current_path, &item.name);
        let is_selected = self.selected.contains(&item.name);
        let overlay_open = self.modal.is_some()
            || self.player.is_some()
            || self.reader.is_some()
            || self.ctx_menu.is_some()
            || self.folder_confirm.is_some()
            || self.pl_delete.is_some()
            || self.pl_picker;
        let hovered = self.hover_card == Some(index) && !overlay_open;
        let twice = p.mode == ThemeMode::Twice;
        let ink_hsla: gpui_kit::Hsla = gpui_kit::rgb(0x2a0f22).into();

        let (card_bg, title_fg, meta_fg, tile_bg, card_border) = if twice {
            if item.is_directory {
                let (bg, fg, meta, tile, border) = p.folder_card_colors(index);
                (bg, fg, meta, tile, border)
            } else {
                (p.surface, p.fg, p.fg_muted, p.surface_elevated, p.border)
            }
        } else if is_selected {
            (p.surface_hover, p.fg, p.fg_muted, p.surface_elevated, p.primary)
        } else if hovered {
            (
                p.surface_hover,
                p.primary,
                p.fg_muted,
                p.surface_elevated,
                gpui_kit::Hsla { a: 0.3, ..p.primary },
            )
        } else {
            (
                p.surface,
                p.fg,
                p.fg_muted,
                p.surface_elevated,
                gpui_kit::Hsla { a: 0.5, ..p.border },
            )
        };
        let card_border = if twice && is_selected {
            gpui_kit::Hsla { a: 0.3, ..p.primary }
        } else {
            card_border
        };

        let date_str = if twice {
            format_date_pt(&item.modified)
        } else {
            media::format_date(&item.modified)
        };
        let meta: SharedString = if item.is_directory {
            let label = if twice { "pasta" } else { "Folder" };
            if date_str.is_empty() {
                label.into()
            } else {
                format!("{label} • {date_str}").into()
            }
        } else {
            let sz = media::format_size(item.size);
            if date_str.is_empty() {
                sz.into()
            } else {
                format!("{sz} • {date_str}").into()
            }
        };

        let nav_path = full_path.clone();
        let ctx_target = if item.is_directory {
            CtxTarget::Folder {
                path: full_path,
                name: item.name.clone(),
            }
        } else {
            CtxTarget::File {
                remote: full_path,
                name: item.name.clone(),
                size: item.size,
            }
        };
        let chk_name = item.name.clone();
        let item_click = item.clone();

        if twice && !item.is_directory {
            return self.render_twice_file_card(index, item, card_w, cx);
        }

        let mut tile = div()
            .w(px(48.0))
            .h(px(48.0))
            .rounded_xl()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(if item.is_directory {
                if twice {
                    gpui_kit::Background::from(tile_bg)
                } else {
                    gpui_kit::linear_gradient(
                        135.0,
                        gpui_kit::linear_color_stop(p.primary, 0.0),
                        gpui_kit::linear_color_stop(
                            gpui_kit::Hsla { a: 0.7, ..p.primary },
                            1.0,
                        ),
                    )
                }
            } else {
                gpui_kit::Background::from(p.surface_elevated)
            })
            .child(if item.is_directory {
                icon(
                    AniIcon::Folder,
                    if twice { 24.0 } else { 22.0 },
                    if twice && index % 3 == 2 {
                        gpui_kit::rgb(0xffffff).into()
                    } else if twice {
                        ink_hsla
                    } else {
                        p.primary_fg
                    },
                )
                .into_any_element()
            } else {
                icon(
                    AniIcon::File,
                    22.0,
                    if twice { ink_hsla } else { p.fg_muted },
                )
                .into_any_element()
            });
        if twice {
            tile = tile.border_2().border_color(ink_hsla);
        }

        let texts = div()
            .flex()
            .flex_col()
            .gap_1()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(if twice { "Bricolage Grotesque" } else { "Inter" })
                    .text_base()
                    .when(twice, |el| el.text_lg())
                    .font_weight(if twice {
                        gpui_kit::FontWeight::BOLD
                    } else {
                        gpui_kit::FontWeight::SEMIBOLD
                    })
                    .text_color(title_fg)
                    .truncate()
                    .child(item.name.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .font_weight(if twice {
                        gpui_kit::FontWeight::SEMIBOLD
                    } else {
                        gpui_kit::FontWeight::NORMAL
                    })
                    .text_color(meta_fg)
                    .truncate()
                    .child(meta),
            );

        let inner = div()
            .flex_1()
            .flex()
            .items_center()
            .gap_4()
            .child(tile)
            .child(texts);

        let mut card = div()
            .id(("grid-card", index))
            .relative()
            .w(px(card_w))
            .h(px(if twice { 80.0 } else { 82.0 }))
            .px_4()
            .rounded_xl()
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            .cursor_pointer()
            .flex()
            .items_center()
            .on_hover(cx.listener({
                let idx = index;
                move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hover_card = Some(idx);
                    } else if this.hover_card == Some(idx) {
                        this.hover_card = None;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.ctx_menu = Some(CtxMenu {
                        target: ctx_target.clone(),
                        pos: ev.position,
                    });
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if item_click.is_directory {
                    cx.stop_propagation();
                    this.folder_click = Some((
                        Instant::now(),
                        nav_path.clone(),
                        item_click.name.clone(),
                    ));
                    this.navigate_to(nav_path.clone(), cx);
                } else if ev.click_count() >= 2 {
                    cx.stop_propagation();
                    this.play_click = None;
                    this.enqueue_file(&item_click, cx);
                } else {
                    this.play_click = Some((
                        Instant::now() + Duration::from_millis(320),
                        item_click.clone(),
                    ));
                    cx.notify();
                }
            }))
            .child(inner)
            .when(hovered || is_selected, |el| {
                el.child(
                    div()
                        .id(("grid-chk", index))
                        .absolute()
                        .right(px(10.0))
                        .top(px(10.0))
                        .w(px(32.0))
                        .h(px(32.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(pos) =
                                this.selected.iter().position(|n| *n == chk_name)
                            {
                                this.selected.remove(pos);
                            } else {
                                this.selected.push(chk_name.clone());
                            }
                            cx.notify();
                        }))
                        .child(checkbox_visual(p, is_selected)),
                )
            });
        if !twice {
            card = card
                .shadow_sm()
                .mt(if hovered { px(-4.0) } else { px(0.0) });
        } else {
            card = card.border_2();
        }

        if twice {
            let off = if hovered { 7.0 } else { 4.0 };
            let mut wrap = div()
                .relative()
                .w(px(card_w))
                .h(px(80.0))
                .flex_shrink_0()
                .mt(if hovered { px(-2.0) } else { px(0.0) })
                .ml(if hovered { px(-2.0) } else { px(0.0) })
                .child(
                    div()
                        .absolute()
                        .top(px(off))
                        .left(px(off))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .rounded_xl()
                        .bg(ink_hsla),
                );
            if item.is_directory {
                wrap = wrap.child(
                    div()
                        .absolute()
                        .top(px(-14.0))
                        .left(px(0.0))
                        .w(px(card_w * 0.42))
                        .h(px(16.0))
                        .rounded_lg()
                        .bg(card_bg)
                        .border_2()
                        .border_b_0()
                        .border_color(ink_hsla),
                );
            }
            let mut wrap = wrap.child(card);
            if item.is_directory {
                wrap = wrap.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .w(px(card_w * 0.42))
                        .h(px(4.0))
                        .bg(card_bg),
                );
            }
            wrap.into_any_element()
        } else {
            card.into_any_element()
        }
    }
    fn render_list_row(
        &self,
        index: usize,
        item: &FileInfo,
        cols: TableCols,
        last: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let full_path = media::join_path(&self.current_path, &item.name);
        let is_selected = self.selected.contains(&item.name);
        let nav_path = full_path.clone();
        let ctx_target = if item.is_directory {
            CtxTarget::Folder {
                path: full_path.clone(),
                name: item.name.clone(),
            }
        } else {
            CtxTarget::File {
                remote: full_path.clone(),
                name: item.name.clone(),
                size: item.size,
            }
        };
        let chk_name = item.name.clone();
        let item_click = item.clone();
        let act_name = item.name.clone();
        let act_size = item.size;
        let act_path = full_path.clone();
        let is_dir = item.is_directory;

        div()
            .id(("list-row", index))
            .h(px(if p.mode == ThemeMode::Twice { 60.0 } else { 49.0 }))
            .w_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(if is_selected {
                p.surface_hover
            } else {
                gpui_kit::transparent_black()
            })
            .hover(|s| s.bg(p.surface_hover))
            .when(!last, |el| {
                el.border_b_1()
                    .border_color(gpui_kit::Hsla { a: 0.3, ..p.border })
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.ctx_menu = Some(CtxMenu {
                        target: ctx_target.clone(),
                        pos: ev.position,
                    });
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if item_click.is_directory {
                    cx.stop_propagation();
                    this.folder_click = Some((
                        Instant::now(),
                        nav_path.clone(),
                        item_click.name.clone(),
                    ));
                    this.navigate_to(nav_path.clone(), cx);
                } else if ev.click_count() >= 2 {
                    cx.stop_propagation();
                    this.play_click = None;
                    this.enqueue_file(&item_click, cx);
                } else {
                    this.play_click = Some((
                        Instant::now() + Duration::from_millis(320),
                        item_click.clone(),
                    ));
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(48.0))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id(("tbl-chk", index))
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(pos) =
                                    this.selected.iter().position(|n| *n == chk_name)
                                {
                                    this.selected.remove(pos);
                                } else {
                                    this.selected.push(chk_name.clone());
                                }
                                cx.notify();
                            }))
                            .child(checkbox_visual(p, is_selected)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(if p.mode == ThemeMode::Twice {
                        div()
                            .w(px(38.0))
                            .h(px(38.0))
                            .flex_shrink_0()
                            .rounded_lg()
                            .bg(gpui_kit::Hsla { h: 0.0, s: 0.0, l: 1.0, a: 0.85 })
                            .border_2()
                            .border_color(gpui_kit::rgb(0x2a0f22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if is_dir { AniIcon::Folder } else { AniIcon::File },
                                24.0,
                                gpui_kit::rgb(0x2a0f22).into(),
                            ))
                            .into_any_element()
                    } else {
                        icon(
                            if is_dir {
                                AniIcon::Folder
                            } else {
                                AniIcon::File
                            },
                            20.0,
                            if is_dir { p.primary } else { p.fg_muted },
                        )
                        .into_any_element()
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(if p.mode == ThemeMode::Twice {
                                "Bricolage Grotesque"
                            } else {
                                "Inter"
                            })
                            .text_base()
                            .font_weight(if p.mode == ThemeMode::Twice {
                                gpui_kit::FontWeight::BOLD
                            } else {
                                gpui_kit::FontWeight::MEDIUM
                            })
                            .text_color(p.fg)
                            .truncate()
                            .child(item.name.clone()),
                    ),
            )
            .child(
                div()
                    .w(px(cols.size_w))
                    .text_sm()
                    .text_color(p.fg_muted)
                    .child(if is_dir {
                        "—".to_owned()
                    } else if p.mode == ThemeMode::Twice {
                        format_size_1dp(act_size)
                    } else {
                        media::format_size(act_size)
                    }),
            )
            .child(
                div()
                    .w(px(cols.date_w))
                    .text_sm()
                    .text_color(p.fg_muted)
                    .child(if p.mode == ThemeMode::Twice {
                        format_date_pt(&item.modified)
                    } else {
                        media::format_date(&item.modified)
                    }),
            )
            .when(p.mode != ThemeMode::Twice, |el| {
                el.child(
                    div()
                        .w(px(72.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .id(("tbl-act", index))
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if is_dir {
                                    this.navigate_to(act_path.clone(), cx);
                                } else {
                                    this.enqueue_remote(
                                        act_path.clone(),
                                        act_name.clone(),
                                        act_size,
                                        cx,
                                    );
                                }
                            }))
                            .child(icon(
                                if is_dir {
                                    AniIcon::ChevronRight
                                } else {
                                    AniIcon::Download
                                },
                                16.0,
                                p.fg_muted,
                            )),
                    ))
            })
    }

    fn render_transfer_panel(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let jobs = self.jobs.lock().map(|g| g.clone()).unwrap_or_default();
        let has_done = jobs.iter().any(|j| !j.is_active());
        let has_active = jobs.iter().any(|j| j.started && j.is_active());
        let any_paused = jobs
            .iter()
            .any(|j| j.started && j.pause.load(Ordering::Relaxed));

        let mut job_cards = Vec::with_capacity(jobs.len());
        for (i, job) in jobs.iter().enumerate() {
            let pct = if job.total > 0 {
                (job.done.min(job.total) as f64 / job.total as f64 * 100.0).round() as u32
            } else {
                0
            };
            let paused = job.pause.load(Ordering::Relaxed);
            let (status_label, status_color, bar_color) = if job.cancelled {
                ("Cancelado".to_owned(), p.fg_muted, p.fg_muted)
            } else if let Some(e) = &job.error {
                (
                    format!("Erro: {}", e.chars().take(24).collect::<String>()),
                    p.destructive,
                    p.destructive,
                )
            } else if job.finished {
                (
                    "Concluído".to_owned(),
                    gpui_kit::rgb(0x22c55e).into(),
                    gpui_kit::rgb(0x22c55e).into(),
                )
            } else if paused || !job.started {
                ("Pausado".to_owned(), p.warning, p.warning)
            } else if job.waiting {
                ("Na fila".to_owned(), p.fg_muted, p.fg_muted)
            } else {
                (format!("{pct}%"), p.fg_muted, p.primary)
            };
            let active = job.is_active();
            let downloading = !paused
                && job.started
                && !job.waiting
                && !job.finished
                && !job.cancelled
                && job.error.is_none();
            let detail_line = if job.total > 0 {
                let base = format!(
                    "{} / {}",
                    media::format_size(job.done as i64),
                    media::format_size(job.total as i64)
                );
                if downloading && job.speed_bps > 0.0 {
                    format!("{base} · {}", downloads::format_speed(job.speed_bps))
                } else {
                    base
                }
            } else if downloading && job.speed_bps > 0.0 {
                format!(
                    "{} · {}",
                    media::format_size(job.done as i64),
                    downloads::format_speed(job.speed_bps)
                )
            } else {
                String::new()
            };
            let frac = if job.total > 0 {
                (job.done.min(job.total) as f64 / job.total as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let job_id = job.id;
            let can_act = active;
            job_cards.push(
                div()
                    .id(("job-card", i))
                    .h(px(68.0))
                    .px_3()
                    .pt_2()
                    .pb_2()
                    .rounded_lg()
                    .bg(p.surface_hover)
                    .border_1()
                    .border_color(gpui_kit::Hsla { a: 0.5, ..p.border })
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(p.fg)
                                    .truncate()
                                    .child(job.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(status_color)
                                    .child(status_label),
                            )
                            .child(
                                div()
                                    .id(("job-pause", i))
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .opacity(if can_act { 1.0 } else { 0.35 })
                                    .hover(|s| s.bg(p.surface_elevated))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !can_act {
                                            return;
                                        }
                                        let mut resume = false;
                                        if let Ok(mut g) = this.jobs.lock() {
                                            if let Some(j) =
                                                downloads::find_job_mut(&mut g, job_id)
                                            {
                                                if j.started {
                                                    let cur =
                                                        j.pause.load(Ordering::Relaxed);
                                                    j.pause.store(!cur, Ordering::Relaxed);
                                                    j.reset_speed();
                                                } else {
                                                    resume = true;
                                                }
                                            }
                                        }
                                        if resume {
                                            if let Ok(mut g) = this.jobs.lock() {
                                                if let Some(j) =
                                                    downloads::find_job_mut(&mut g, job_id)
                                                {
                                                    j.pause.store(false, Ordering::Relaxed);
                                                }
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(icon(
                                        if paused || !job.started {
                                            AniIcon::Play
                                        } else {
                                            AniIcon::Pause
                                        },
                                        14.0,
                                        p.fg,
                                    )),
                            )
                            .child(
                                div()
                                    .id(("job-cancel", i))
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .opacity(if can_act { 1.0 } else { 0.35 })
                                    .hover(|s| s.bg(p.surface_elevated))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !can_act {
                                            return;
                                        }
                                        let mut save = false;
                                        if let Ok(mut g) = this.jobs.lock() {
                                            if let Some(j) =
                                                downloads::find_job_mut(&mut g, job_id)
                                            {
                                                if j.started {
                                                    j.cancel.store(true, Ordering::Relaxed);
                                                } else {
                                                    j.cancelled = true;
                                                    save = true;
                                                }
                                            }
                                        }
                                        if save {
                                            this.save_queue();
                                        }
                                        cx.notify();
                                    }))
                                    .child(icon(AniIcon::X, 14.0, p.fg_muted)),
                            ),
                    )
                    .when(!detail_line.is_empty(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(p.fg_muted)
                                .truncate()
                                .child(detail_line.clone()),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded_full()
                            .bg(p.border)
                            .flex()
                            .overflow_hidden()
                            .child(div().h_full().flex_grow(frac).bg(bar_color))
                            .child(div().h_full().flex_grow(1.0 - frac)),
                    )
                    .into_any_element(),
            );
        }

        div()
            .relative()
            .when(p.mode == ThemeMode::Twice, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .left(px(6.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .rounded_2xl()
                        .bg(gpui_kit::rgb(0x2a0f22)),
                )
            })
            .child(
                div()
                    .w(px(width))
                    .h_full()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
            .child(
                div()
                    .h(px(60.0))
                    .px_4()
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(AniIcon::Download, 16.0, p.primary))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.fg_bright)
                                    .child("Transferências"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id("clear-done-jobs")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(if has_done { 1.0 } else { 0.35 })
                                    .hover(|s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.jobs.lock() {
                                            downloads::clear_done_jobs(&mut g);
                                        }
                                        this.save_queue();
                                        cx.notify();
                                    }))
                                    .child(icon(AniIcon::Check, 14.0, p.fg_muted)),
                            )
                            .child(
                                div()
                                    .id("pause-all-jobs")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(if has_active { 1.0 } else { 0.35 })
                                    .hover(|s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.jobs.lock() {
                                            let pause = !g.iter().any(|j| {
                                                j.started && j.pause.load(Ordering::Relaxed)
                                            });
                                            for j in g.iter_mut() {
                                                if j.started
                                                    && !j.cancelled
                                                    && j.error.is_none()
                                                {
                                                    j.pause.store(pause, Ordering::Relaxed);
                                                    j.reset_speed();
                                                }
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(icon(
                                        if any_paused {
                                            AniIcon::Play
                                        } else {
                                            AniIcon::Pause
                                        },
                                        14.0,
                                        p.fg_muted,
                                    )),
                            )
                            .child(
                                div()
                                    .id("cancel-all-jobs")
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(if jobs.is_empty() { 0.35 } else { 1.0 })
                                    .hover(|s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(mut g) = this.jobs.lock() {
                                            for j in g.iter_mut() {
                                                if j.started {
                                                    j.cancel.store(true, Ordering::Relaxed);
                                                } else {
                                                    j.cancelled = true;
                                                }
                                            }
                                        }
                                        this.save_queue();
                                        cx.notify();
                                    }))
                                    .child(icon(AniIcon::X, 14.0, p.fg_muted)),
                            ),
                    ),
            )
            .child(if job_cards.is_empty() {
                div()
                    .flex_1()
                    .p_6()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(icon(AniIcon::Download, 24.0, p.fg_muted))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(p.fg_muted)
                            .child("Nenhuma transferência"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.fg_muted)
                            .child(match &self.folder_plan {
                                Some(name) => format!(
                                    "Mapeando «{name}»… {} itens",
                                    self.plan_seen.load(std::sync::atomic::Ordering::Relaxed)
                                ),
                                None => "Clique em um episódio para tocar, duplo clique para baixar"
                                    .to_owned(),
                            }),
                    )
                    .into_any_element()
            } else {
                div()
                    .id("transfers-scroll")
                    .flex_1()
                    .p_3()
                    .track_scroll(&self.transfers_scroll)
                    .overflow_y_scroll()
                    .on_mouse_down(MouseButton::Middle, cx.listener({
                        let handle = self.transfers_scroll.clone();
                        move |this, ev: &MouseDownEvent, _, cx| {
                            if ev.button == MouseButton::Middle {
                                this.scroll_drag = Some((handle.clone(), ev.position.y));
                                cx.stop_propagation();
                            }
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                        if ev.pressed_button != Some(MouseButton::Middle) {
                            return;
                        }
                        let Some((handle, last_y)) = this.scroll_drag.clone() else {
                            return;
                        };
                        let y = ev.position.y;
                        let off = handle.offset();
                        handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                        this.scroll_drag = Some((handle, y));
                    }))
                    .on_mouse_up(MouseButton::Middle, cx.listener(|this, ev: &MouseUpEvent, _, _| {
                        if ev.button == MouseButton::Middle {
                            this.scroll_drag = None;
                        }
                    }))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(job_cards)
                    .into_any_element()
            })
            )
    }

    fn sync_settings_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft_theme = self.palette.mode;
        self.draft_player = self.settings.player.clone();
        self.draft_discord = self.settings.discord_presence;
        self.draft_threads = self.settings.threads;
        self.draft_concurrency = self.settings.concurrency;
        self.settings_error = None;
        let dir = self.settings.download_dir.clone();
        let mpv = self.settings.mpv_path.clone();
        let vlc = self.settings.vlc_path.clone();
        self.settings_dir_input
            .update(cx, |s, cx| s.set_value(dir, window, cx));
        self.settings_mpv_input
            .update(cx, |s, cx| s.set_value(mpv, window, cx));
        self.settings_vlc_input
            .update(cx, |s, cx| s.set_value(vlc, window, cx));
    }

    fn render_modal(&self, kind: ModalKind, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.modal = None;
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .when(p.mode == ThemeMode::Twice, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(6.0))
                                .left(px(6.0))
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .rounded_2xl()
                                .bg(gpui_kit::rgb(0x2a0f22)),
                        )
                    })
                    .child(
                        div()
                            .id("modal-dialog")
                            .w(px(520.0))
                    .p_6()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap_4()
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(match kind {
                                ModalKind::Settings => div()
                                    .font_family(if p.mode == ThemeMode::Twice {
                                        "Bricolage Grotesque"
                                    } else {
                                        "Inter"
                                    })
                                    .text_lg()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.fg_bright)
                                    .child("Configurações")
                                    .into_any_element(),
                                ModalKind::About => div()
                                    .font_family(if p.mode == ThemeMode::Twice {
                                        "Bricolage Grotesque"
                                    } else {
                                        "Inter"
                                    })
                                    .flex()
                                    .items_center()
                                    .text_xl()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .child(div().text_color(p.fg_bright).child("Ani"))
                                    .child(div().text_color(p.primary).child("GUI"))
                                    .into_any_element(),
                            })
                            .child(
                                div()
                                    .id("close-modal")
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded_md()
                                    .bg(p.surface_elevated)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.modal = None;
                                        cx.notify();
                                    }))
                                    .child(icon(AniIcon::X, 14.0, p.fg)),
                            ),
                    )
                    .child(match kind {
                        ModalKind::About => div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(p.fg_muted)
                                    .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                            )
                            .child(
                                div()
                                    .mt_2()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.fg_bright)
                                    .child("Créditos:"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.primary)
                                    .child("AniGUI Legado:"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg)
                                    .child("Mahakali — Primeira Ideia, Streaming e desenvolvimento das primeiras versões."),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg)
                                    .child("ViniciusXL & ZLKing — Sistema de busca, integração com a JikanAPI e renovação de sessão."),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg)
                                    .child("KingVegeta — Sistema de Login, Interface e Modo Catálogo."),
                            )
                            .child(
                                div()
                                    .mt_2()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(p.primary)
                                    .child("AniGUI Rust:"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.fg)
                                    .child("Bryan_ — Cliente nativo em Rust: login Discord, downloads paralelos com retomada, player libmpv embutido e players externos."),
                            )
                            .child(
                                div()
                                    .mt_3()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap_1()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(p.fg_muted)
                                    .child("Anitsu Cloud feito com")
                                    .child(icon(AniIcon::Heart, 12.0, p.primary))
                                    .child("por Skap"),
                            )
                            .child(
                                div()
                                    .mt_4()
                                    .flex()
                                    .justify_end()
                                    .child(
                                        div()
                                            .id("about-close")
                                            .px_5()
                                            .py(px(8.0))
                                            .rounded_lg()
                                            .bg(p.primary)
                                            .hover(|s| s.bg(p.primary_hover))
                                            .cursor_pointer()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(p.primary_fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.modal = None;
                                                cx.notify();
                                            }))
                                            .child("Fechar"),
                                    ),
                            )
                            .into_any_element(),
                        ModalKind::Settings => div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .child("Destino dos downloads"),
                                    )
                                    .child(
                                        div()
                                            .h(px(36.0))
                                            .px_2()
                                            .rounded_lg()
                                            .bg(p.surface_elevated)
                                            .border_1()
                                            .border_color(p.border)
                                            .flex()
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(Input::new(&self.settings_dir_input)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg)
                                                    .child("Threads por arquivo"),
                                            )
                                            .child(
                                                div()
                                                    .h(px(36.0))
                                                    .px_2()
                                                    .rounded_lg()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .text_color(p.fg)
                                                            .child(format!("{}", self.draft_threads)),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .gap_1()
                                                            .child(
                                                                div()
                                                                    .id("st-th-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(28.0))
                                                                    .rounded_md()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(p.surface_hover))
                                                                    .text_sm()
                                                                    .text_color(p.fg)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.draft_threads =
                                                                            this.draft_threads.saturating_sub(1).max(1);
                                                                        cx.notify();
                                                                    }))
                                                                    .child("-"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("st-th-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(28.0))
                                                                    .rounded_md()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(p.surface_hover))
                                                                    .text_sm()
                                                                    .text_color(p.fg)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.draft_threads =
                                                                            (this.draft_threads + 1).min(4);
                                                                        cx.notify();
                                                                    }))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg)
                                                    .child("Downloads simultâneos"),
                                            )
                                            .child(
                                                div()
                                                    .h(px(36.0))
                                                    .px_2()
                                                    .rounded_lg()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .text_color(p.fg)
                                                            .child(format!(
                                                                "{}",
                                                                self.draft_concurrency
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .gap_1()
                                                            .child(
                                                                div()
                                                                    .id("st-cc-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(28.0))
                                                                    .rounded_md()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(p.surface_hover))
                                                                    .text_sm()
                                                                    .text_color(p.fg)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.draft_concurrency =
                                                                            this.draft_concurrency.saturating_sub(1).max(1);
                                                                        cx.notify();
                                                                    }))
                                                                    .child("-"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("st-cc-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(28.0))
                                                                    .rounded_md()
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .cursor_pointer()
                                                                    .hover(|s| s.bg(p.surface_hover))
                                                                    .text_sm()
                                                                    .text_color(p.fg)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.draft_concurrency =
                                                                            (this.draft_concurrency + 1).min(4);
                                                                        cx.notify();
                                                                    }))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .child("Tema"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("st-theme-dark")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(if self.draft_theme == ThemeMode::Dark {
                                                        p.primary
                                                    } else {
                                                        p.surface_elevated
                                                    })
                                                    .border_1()
                                                    .border_color(if self.draft_theme == ThemeMode::Dark {
                                                        p.primary
                                                    } else {
                                                        p.border
                                                    })
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(if self.draft_theme == ThemeMode::Dark {
                                                        p.primary_fg
                                                    } else {
                                                        p.fg
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_theme = ThemeMode::Dark;
                                                        cx.notify();
                                                    }))
                                                    .child("Escuro"),
                                            )
                                            .child(
                                                div()
                                                    .id("st-theme-light")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(if self.draft_theme == ThemeMode::Light {
                                                        p.primary
                                                    } else {
                                                        p.surface_elevated
                                                    })
                                                    .border_1()
                                                    .border_color(if self.draft_theme == ThemeMode::Light {
                                                        p.primary
                                                    } else {
                                                        p.border
                                                    })
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(if self.draft_theme == ThemeMode::Light {
                                                        p.primary_fg
                                                    } else {
                                                        p.fg
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_theme = ThemeMode::Light;
                                                        cx.notify();
                                                    }))
                                                    .child("Claro"),
                                            )
                                            .child(
                                                div()
                                                    .id("st-theme-twice")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(if self.draft_theme == ThemeMode::Twice {
                                                        p.primary
                                                    } else {
                                                        p.surface_elevated
                                                    })
                                                    .border_1()
                                                    .border_color(if self.draft_theme == ThemeMode::Twice {
                                                        p.primary
                                                    } else {
                                                        p.border
                                                    })
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(if self.draft_theme == ThemeMode::Twice {
                                                        p.primary_fg
                                                    } else {
                                                        p.fg
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_theme = ThemeMode::Twice;
                                                        cx.notify();
                                                    }))
                                                    .child("TWICE"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .child("Discord Rich Presence"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("st-disc-on")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(if self.draft_discord {
                                                        p.primary
                                                    } else {
                                                        p.surface_elevated
                                                    })
                                                    .border_1()
                                                    .border_color(if self.draft_discord {
                                                        p.primary
                                                    } else {
                                                        p.border
                                                    })
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(if self.draft_discord {
                                                        p.primary_fg
                                                    } else {
                                                        p.fg
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_discord = true;
                                                        cx.notify();
                                                    }))
                                                    .child("Ligado"),
                                            )
                                            .child(
                                                div()
                                                    .id("st-disc-off")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(if !self.draft_discord {
                                                        p.primary
                                                    } else {
                                                        p.surface_elevated
                                                    })
                                                    .border_1()
                                                    .border_color(if !self.draft_discord {
                                                        p.primary
                                                    } else {
                                                        p.border
                                                    })
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(if !self.draft_discord {
                                                        p.primary_fg
                                                    } else {
                                                        p.fg
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_discord = false;
                                                        cx.notify();
                                                    }))
                                                    .child("Desligado"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .child("Player"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .id("st-pl-emb")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(
                                                        if self.draft_player.eq_ignore_ascii_case("embedded") {
                                                            p.primary
                                                        } else {
                                                            p.surface_elevated
                                                        },
                                                    )
                                                    .border_1()
                                                    .border_color(
                                                        if self.draft_player.eq_ignore_ascii_case("embedded") {
                                                            p.primary
                                                        } else {
                                                            p.border
                                                        },
                                                    )
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(
                                                        if self.draft_player.eq_ignore_ascii_case("embedded") {
                                                            p.primary_fg
                                                        } else {
                                                            p.fg
                                                        },
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_player = "embedded".to_owned();
                                                        cx.notify();
                                                    }))
                                                    .child("Embutido"),
                                            )
                                            .child(
                                                div()
                                                    .id("st-pl-mpv")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(
                                                        if self.draft_player.eq_ignore_ascii_case("mpv") {
                                                            p.primary
                                                        } else {
                                                            p.surface_elevated
                                                        },
                                                    )
                                                    .border_1()
                                                    .border_color(
                                                        if self.draft_player.eq_ignore_ascii_case("mpv") {
                                                            p.primary
                                                        } else {
                                                            p.border
                                                        },
                                                    )
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(
                                                        if self.draft_player.eq_ignore_ascii_case("mpv") {
                                                            p.primary_fg
                                                        } else {
                                                            p.fg
                                                        },
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_player = "mpv".to_owned();
                                                        cx.notify();
                                                    }))
                                                    .child("MPV externo"),
                                            )
                                            .child(
                                                div()
                                                    .id("st-pl-vlc")
                                                    .flex_1()
                                                    .h(px(34.0))
                                                    .rounded_lg()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .bg(
                                                        if self.draft_player.eq_ignore_ascii_case("vlc") {
                                                            p.primary
                                                        } else {
                                                        p.surface_elevated
                                                        },
                                                    )
                                                    .border_1()
                                                    .border_color(
                                                        if self.draft_player.eq_ignore_ascii_case("vlc") {
                                                            p.primary
                                                        } else {
                                                            p.border
                                                        },
                                                    )
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(
                                                        if self.draft_player.eq_ignore_ascii_case("vlc") {
                                                            p.primary_fg
                                                        } else {
                                                            p.fg
                                                        },
                                                    )
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft_player = "vlc".to_owned();
                                                        cx.notify();
                                                    }))
                                                    .child("VLC"),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg_muted)
                                                    .child("Executável do MPV (vazio = PATH)"),
                                            )
                                            .child(
                                                div()
                                                    .h(px(36.0))
                                                    .px_2()
                                                    .rounded_lg()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .flex()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(Input::new(&self.settings_mpv_input)),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg_muted)
                                                    .child("Executável do VLC (vazio = padrão)"),
                                            )
                                            .child(
                                                div()
                                                    .h(px(36.0))
                                                    .px_2()
                                                    .rounded_lg()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .flex()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(Input::new(&self.settings_vlc_input)),
                                                    ),
                                            ),
                                    ),
                            )
                            .when_some(self.settings_error.clone(), |el, err| {
                                el.child(div().text_xs().text_color(p.destructive).child(err))
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("settings-cancel")
                                            .px_4()
                                            .py(px(7.0))
                                            .rounded_lg()
                                            .bg(p.surface_elevated)
                                            .border_1()
                                            .border_color(p.border)
                                            .cursor_pointer()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.modal = None;
                                                cx.notify();
                                            }))
                                            .child("Cancelar"),
                                    )
                                    .child(
                                        div()
                                            .id("settings-save")
                                            .px_4()
                                            .py(px(7.0))
                                            .rounded_lg()
                                            .bg(p.primary)
                                            .hover(|s| s.bg(p.primary_hover))
                                            .cursor_pointer()
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(p.primary_fg)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.settings.download_dir =
                                                    this.settings_dir_input.read(cx).value().to_string();
                                                this.settings.mpv_path =
                                                    this.settings_mpv_input.read(cx).value().to_string();
                                                this.settings.vlc_path =
                                                    this.settings_vlc_input.read(cx).value().to_string();
                                                this.settings.threads = this.draft_threads;
                                                this.settings.concurrency = this.draft_concurrency;
                                                this.settings.player = this.draft_player.clone();
                                                this.settings.discord_presence = this.draft_discord;
                                                match settings::save(&this.settings) {
                                                    Ok(()) => {
                                                        this.settings_error = None;
                                                        this.set_theme(this.draft_theme, None, cx);
                                                        this.sync_presence();
                                                        this.modal = None;
                                                    }
                                                    Err(e) => this.settings_error = Some(e),
                                                }
                                                cx.notify();
                                            }))
                                            .child("Salvar"),
                                    ),
                            )
                            .into_any_element(),
                    }),
            )
            )
    }

    fn render_reader_overlay(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let Some(r) = &self.reader else {
            return div().into_any_element();
        };
        let title = r.title.clone();
        let counter = if r.pages.is_empty() {
            "carregando…".to_owned()
        } else {
            format!("{} / {}", r.index + 1, r.pages.len())
        };
        let idx = r.index;

        div()
            .id("reader-overlay")
            .track_focus(&self.reader_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                this.handle_reader_key(ev, cx);
            }))
            .absolute()
            .inset_0()
            .bg(gpui_kit::rgb(0x09090c))
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .h(px(46.0))
                    .w_full()
                    .flex_shrink_0()
                    .bg(gpui_kit::rgb(0x0e0e12))
                    .flex()
                    .items_center()
                    .px(px(18.0))
                    .gap_3()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(p.fg_muted)
                                    .child(counter),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.fg)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .id("reader-close")
                            .w(px(30.0))
                            .h(px(30.0))
                            .flex_shrink_0()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.surface_hover))
                            .on_click(cx.listener(|this, _, _, cx| this.close_reader(cx)))
                            .child(icon(AniIcon::X, 16.0, p.fg)),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(frame) = &r.image {
                                img(ImageSource::Render(frame.clone()))
                                    .max_w_full()
                                    .max_h_full()
                                    .object_fit(gpui_kit::ObjectFit::Contain)
                                    .into_any_element()
                            } else if let Some(err) = &r.error {
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(gpui_kit::rgb(0xdc7878))
                                    .child(err.clone())
                                    .into_any_element()
                            } else {
                                div()
                                    .text_sm()
                                    .text_color(p.fg_muted)
                                    .child("Abrindo mangá…")
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .h_full()
                            .child(
                                div()
                                    .id("reader-prev")
                                    .flex_1()
                                    .h_full()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.reader_goto(idx.saturating_sub(1), cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("reader-next")
                                    .flex_1()
                                    .h_full()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.reader_goto(idx + 1, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_player_overlay(
        &self,
        geom: Option<PlayerGeom>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let (Some(ps), Some(g)) = (&self.player, geom) else {
            return div().into_any_element();
        };
        let white: gpui_kit::Hsla = gpui_kit::rgb(0xffffff).into();
        let white_dim: gpui_kit::Hsla = gpui_kit::rgba(0xffffffeb).into();
        let track_bg: gpui_kit::Hsla = gpui_kit::rgb(0x27272a).into();
        let buffer_bg: gpui_kit::Hsla = gpui_kit::rgb(0x71717a).into();
        let gray_bbb: gpui_kit::Hsla = gpui_kit::rgb(0xbbbbbb).into();
        let gray_mid: gpui_kit::Hsla = gpui_kit::rgb(0x71717a).into();
        let skip_info = media::skip_chapter_at(&ps.chapters, ps.duration, ps.time_pos);
        let has_next = ps.queue_pos + 1 < ps.queue.len();
        let frac = if ps.duration > 0.0 {
            (ps.time_pos / ps.duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let cache_frac = if ps.duration <= 0.0 || ps.time_pos + ps.cache_ahead >= ps.duration - 0.5 {
            0.0
        } else {
            ((ps.time_pos + ps.cache_ahead) / ps.duration).clamp(0.0, 1.0) as f32
        };
        let vol_open = ps.vol_hover
            || ps.vol_dragging
            || ps.vol_at.elapsed() < Duration::from_millis(400);
        let vol_frac = if ps.muted {
            0.0
        } else {
            (ps.volume / 100.0).clamp(0.0, 1.0) as f32
        };
        let vol_cx = g.row_x + 88.0 + 22.0;
        let vol_panel_x = vol_cx - 22.0;
        let vol_panel_y = g.row_top - 108.0;
        let vol_hint_fresh = ps
            .vol_hint_at
            .map(|t| t.elapsed() < Duration::from_millis(1600))
            .unwrap_or(false);

        // Menu da engrenagem (cartão 320px): linhas por página, como no player_menu_ui do egui.
        #[derive(Clone, Copy)]
        enum MenuAct {
            Back,
            Open(PlayerMenu),
            PickSpeed(f64),
            PickTrack(&'static str, i64),
            DisableTrack(&'static str),
            Prev,
        }
        let menu_el: Option<gpui_kit::AnyElement> = ps.menu.map(|menu| {
            let (mx, my, _mh) = menu_rect_of(&g, menu, &ps.tracks, ps.queue_pos > 0);
            let make_row = |idx: usize,
                            act: MenuAct,
                            label: String,
                            value: Option<String>,
                            chevron: bool,
                            selected: bool,
                            disabled: bool,
                            back: bool,
                            cx: &mut Context<Self>| {
                div()
                    .id(("pm", idx))
                    .h(px(50.0))
                    .w_full()
                    .px(px(20.0))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(if disabled {
                            gpui_kit::rgba(0xffffff00)
                        } else {
                            gpui_kit::rgba(0xffffff0e)
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if disabled {
                            return;
                        }
                        match act {
                            MenuAct::Back => {
                                if let Some(p2) = &mut this.player {
                                    p2.menu = Some(PlayerMenu::Main);
                                }
                            }
                            MenuAct::Open(m) => {
                                if let Some(p2) = &mut this.player {
                                    p2.menu = Some(m);
                                }
                            }
                            MenuAct::Prev => {
                                if let Some(p2) = &mut this.player {
                                    p2.menu = None;
                                }
                                this.step_episode_internal(-1);
                            }
                            MenuAct::PickSpeed(s) => {
                                if let Some(p2) = &this.player {
                                    p2.mpv.set_speed(s);
                                }
                                if let Some(p2) = &mut this.player {
                                    p2.menu = Some(PlayerMenu::Main);
                                }
                            }
                            MenuAct::DisableTrack(kind) => {
                                if let Some(p2) = &this.player {
                                    p2.mpv.disable_track(kind);
                                }
                                if let Some(p2) = &mut this.player {
                                    p2.menu = Some(PlayerMenu::Main);
                                }
                            }
                            MenuAct::PickTrack(kind, id) => {
                                if let Some(p2) = &this.player {
                                    p2.mpv.set_track(kind, id);
                                }
                                if let Some(p2) = &mut this.player {
                                    p2.menu = Some(PlayerMenu::Main);
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .when(back, |el| {
                        el.child(icon(AniIcon::ArrowLeft, 16.0, gpui_kit::rgb(0x71717a).into()))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(if disabled { gray_mid } else { white })
                            .truncate()
                            .child(label),
                    )
                    .when_some(value, |el, v| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(gray_bbb)
                                .child(v),
                        )
                    })
                    .when(chevron, |el| {
                        el.child(icon(AniIcon::ChevronRight, 16.0, gpui_kit::rgb(0xbbbbbb).into()))
                    })
                    .when(selected, |el| el.child(icon(AniIcon::Check, 16.0, p.primary)))
                    .into_any_element()
            };
            let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
            match menu {
                PlayerMenu::Main => {
                    let cur = |kind: &str| {
                        ps.tracks
                            .iter()
                            .find(|t| t.kind == kind && t.selected)
                            .map(|t| t.label())
                            .unwrap_or_else(|| "Nenhum".to_owned())
                    };
                    rows.push(make_row(
                        0,
                        MenuAct::Open(PlayerMenu::Audio),
                        "Áudio".into(),
                        Some(cur("audio")),
                        true,
                        false,
                        false,
                        false,
                        cx,
                    ));
                    rows.push(make_row(
                        1,
                        MenuAct::Open(PlayerMenu::Sub),
                        "Legendas/CC".into(),
                        Some(cur("sub")),
                        true,
                        false,
                        false,
                        false,
                        cx,
                    ));
                    rows.push(make_row(
                        2,
                        MenuAct::Open(PlayerMenu::Speed),
                        "Velocidade de reprodução".into(),
                        Some(format!("{}x", ps.speed)),
                        true,
                        false,
                        false,
                        false,
                        cx,
                    ));
                    if ps.queue_pos > 0 {
                        rows.push(make_row(
                            3,
                            MenuAct::Prev,
                            "Episódio anterior".into(),
                            None,
                            false,
                            false,
                            false,
                            false,
                            cx,
                        ));
                    }
                }
                PlayerMenu::Audio | PlayerMenu::Sub => {
                    let kind = if menu == PlayerMenu::Audio { "audio" } else { "sub" };
                    rows.push(make_row(
                        0,
                        MenuAct::Back,
                        if kind == "audio" {
                            "Áudio".into()
                        } else {
                            "Legendas/CC".into()
                        },
                        None,
                        false,
                        false,
                        false,
                        true,
                        cx,
                    ));
                    let mut idx = 1usize;
                    if kind == "sub" {
                        let sel = !ps.tracks.iter().any(|t| t.kind == "sub" && t.selected);
                        rows.push(make_row(
                            idx,
                            MenuAct::DisableTrack("sub"),
                            "Desativadas".into(),
                            None,
                            false,
                            sel,
                            false,
                            false,
                            cx,
                        ));
                        idx += 1;
                    }
                    for t in ps.tracks.iter().filter(|t| t.kind == kind) {
                        rows.push(make_row(
                            idx,
                            MenuAct::PickTrack(kind, t.id),
                            t.label(),
                            None,
                            false,
                            t.selected,
                            false,
                            false,
                            cx,
                        ));
                        idx += 1;
                    }
                    if rows.len() == 1 {
                        rows.push(make_row(
                            1,
                            MenuAct::Back,
                            "Nenhuma faixa disponível".into(),
                            None,
                            false,
                            false,
                            true,
                            false,
                            cx,
                        ));
                    }
                }
                PlayerMenu::Speed => {
                    rows.push(make_row(
                        0,
                        MenuAct::Back,
                        "Velocidade".into(),
                        None,
                        false,
                        false,
                        false,
                        true,
                        cx,
                    ));
                    for (i, s) in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0].iter().enumerate() {
                        rows.push(make_row(
                            1 + i,
                            MenuAct::PickSpeed(*s),
                            format!("{s}x"),
                            None,
                            false,
                            (ps.speed - s).abs() < 0.01,
                            false,
                            false,
                            cx,
                        ));
                    }
                }
            }
            div()
                .absolute()
                .left(px(mx))
                .top(px(my))
                .w(px(320.0))
                .rounded_lg()
                .bg(gpui_kit::rgb(0x121215))
                .border_1()
                .border_color(gpui_kit::rgb(0x27272a))
                .overflow_hidden()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element()
        });

        // Degradês do topo (título) e da barra, como o vgradient do egui.
        let top_h = 92.0f32.min(g.video_h * 0.45);
        let top_gradient = div()
            .absolute()
            .left(px(g.video_x))
            .top(px(g.video_y))
            .w(px(g.video_w))
            .h(px(top_h))
            .bg(gpui_kit::linear_gradient(
                180.0,
                gpui_kit::linear_color_stop(gpui_kit::rgba(0x000000aa), 0.0),
                gpui_kit::linear_color_stop(gpui_kit::rgba(0x00000000), 1.0),
            ));
        // Piso de alfa no degradê inferior: fundo escuro translúcido atrás da barra para o HUD
        // não sumir em frames claros do episódio (pedido do usuário; egui é transparente→preto).
        let bot_gradient = div()
            .absolute()
            .left(px(g.video_x))
            .top(px(g.bar_top))
            .w(px(g.video_w))
            .h(px(116.0))
            .bg(gpui_kit::linear_gradient(
                180.0,
                gpui_kit::linear_color_stop(gpui_kit::rgba(0x00000073), 0.0),
                gpui_kit::linear_color_stop(gpui_kit::rgba(0x000000ff), 1.0),
            ));

        div()
            .id("player-root")
            .track_focus(&self.player_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_player_key(ev, window, cx);
            }))
            .on_key_up(cx.listener(|this, ev: &KeyUpEvent, _, _| {
                if matches!(ev.keystroke.key.as_str(), "up" | "down") {
                    if let Some(p2) = &mut this.player {
                        p2.vol_keys.pressed_at = None;
                    }
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let mut seek_to: Option<f64> = None;
                let mut vol_to: Option<f64> = None;
                let mut changed = false;
                if let Some(p2) = &mut this.player {
                    p2.last_mouse = Instant::now();
                    changed = true;
                    if p2.seeking || p2.vol_dragging {
                        let g2 = player_geom_of(
                            window.viewport_size().width / px(1.0),
                            window.viewport_size().height / px(1.0),
                            p2.fullscreen,
                        );
                        if p2.seeking {
                            let ratio = (((ev.position.x / px(1.0)) - g2.track_x)
                                / g2.track_w.max(1.0))
                            .clamp(0.0, 1.0);
                            p2.seek_hover = Some(ratio);
                            seek_to = Some(ratio as f64 * p2.duration);
                        }
                        if p2.vol_dragging {
                            vol_to = Some(volume_from_y(ev.position.y / px(1.0), &g2));
                        }
                    }
                }
                if let Some(t) = seek_to {
                    if let Some(p2) = &this.player {
                        p2.mpv.seek(t);
                    }
                }
                if let Some(v) = vol_to {
                    this.apply_player_volume(v);
                }
                if changed {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    let Some(p2) = &this.player else {
                        return;
                    };
                    if p2.menu.is_some() {
                        let g2 = player_geom_of(
                            window.viewport_size().width / px(1.0),
                            window.viewport_size().height / px(1.0),
                            p2.fullscreen,
                        );
                        let (mx, my, mh) =
                            menu_rect_of(&g2, p2.menu.unwrap(), &p2.tracks, p2.queue_pos > 0);
                        let (x, y) = (ev.position.x / px(1.0), ev.position.y / px(1.0));
                        let in_card = x >= mx && x <= mx + 320.0 && y >= my && y <= my + mh;
                        let in_gear = x >= g2.gear_x
                            && x <= g2.gear_x + 44.0
                            && y >= g2.row_top
                            && y <= g2.row_top + 44.0;
                        if !in_card && !in_gear {
                            if let Some(p3) = &mut this.player {
                                p3.menu = None;
                            }
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, cx| {
                    let mut seek_end: Option<f64> = None;
                    if let Some(p2) = &mut this.player {
                        if p2.seeking {
                            let g2 = player_geom_of(
                                window.viewport_size().width / px(1.0),
                                window.viewport_size().height / px(1.0),
                                p2.fullscreen,
                            );
                            let ratio =
                                (((ev.position.x / px(1.0)) - g2.track_x) / g2.track_w.max(1.0))
                                    .clamp(0.0, 1.0);
                            seek_end = Some(ratio as f64 * p2.duration);
                            p2.seeking = false;
                        }
                        p2.vol_dragging = false;
                    }
                    if let Some(t) = seek_end {
                        if let Some(p2) = &this.player {
                            p2.mpv.seek_exact(t);
                        }
                        cx.notify();
                    }
                }),
            )
            .absolute()
            .inset_0()
            .bg(if ps.fullscreen {
                gpui_kit::rgb(0x000000)
            } else {
                gpui_kit::rgba(0x000000b3)
            })
            .child(
                div()
                    .absolute()
                    .left(px(g.card_x))
                    .top(px(g.card_y))
                    .w(px(g.card_w))
                    .h(px(g.card_h))
                    .rounded_2xl()
                    .bg(gpui_kit::rgb(0x000000)),
            )
            .child(
                div()
                    .id("video-stage")
                    .absolute()
                    .left(px(g.video_x))
                    .top(px(g.video_y))
                    .w(px(g.video_w))
                    .h(px(g.video_h))
                    .overflow_hidden()
                    .rounded_2xl()
                    .bg(gpui_kit::rgb(0x000000))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.player_focus.focus(window, cx);
                        if let Some(p2) = &this.player {
                            if p2.fullscreen {
                                p2.mpv.toggle_pause();
                            }
                        }
                        cx.notify();
                    }))
                    .child(if let Some(frame) = ps.frame.clone() {
                        img(ImageSource::Render(frame))
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Contain)
                            .into_any_element()
                    } else {
                        div()
                            .text_sm()
                            .text_color(white_dim)
                            .child(if ps.is_audio {
                                "Reproduzindo áudio..."
                            } else {
                                "Carregando vídeo..."
                            })
                            .into_any_element()
                    }),
            )
            .when(ps.controls_visible, |el| {
                el.child(top_gradient)
                    .child(
                        div()
                            .absolute()
                            .left(px(g.video_x + 20.0))
                            .top(px(g.video_y + 16.0))
                            .right(px(g.win_w - (g.video_x + g.video_w) + 20.0))
                            .text_base()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(white)
                            .truncate()
                            .child(ps.title.clone()),
                    )
                    .when_some(ps.error.clone(), |el, err| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(0.0))
                                .right(px(0.0))
                                .top(px(g.video_y + 56.0))
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .h(px(26.0))
                                        .px_3()
                                        .rounded_full()
                                        .bg(gpui_kit::rgba(0x000000c8))
                                        .flex()
                                        .items_center()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(p.destructive)
                                        .child(err),
                                ),
                        )
                    })
                    .child(bot_gradient)
                    .child(
                        div()
                            .id("pl-play")
                            .absolute()
                            .left(px(g.row_x))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &this.player {
                                    p2.mpv.toggle_pause();
                                }
                                cx.notify();
                            }))
                            .child(icon(
                                if ps.paused { AniIcon::Play } else { AniIcon::Pause },
                                20.0,
                                white_dim,
                            )),
                    )
                    .child(
                        div()
                            .id("pl-next")
                            .absolute()
                            .left(px(g.row_x + 44.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .opacity(if has_next { 1.0 } else { 0.35 })
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &this.player {
                                    if p2.queue_pos + 1 < p2.queue.len() {
                                        this.step_episode_internal(1);
                                    }
                                }
                                cx.notify();
                            }))
                            .child(icon(AniIcon::SkipForward, 22.0, white_dim)),
                    )
                    .child(
                        div()
                            .id("pl-volume-btn")
                            .absolute()
                            .left(px(g.row_x + 88.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                                if let Some(p2) = &mut this.player {
                                    p2.vol_hover = *hovered;
                                    p2.vol_at = Instant::now();
                                }
                            }))
                            .on_mouse_move(cx.listener(|this, _, _, _| {
                                if let Some(p2) = &mut this.player {
                                    p2.vol_at = Instant::now();
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &this.player {
                                    p2.mpv.toggle_mute();
                                }
                                cx.notify();
                            }))
                            .child(icon(
                                if ps.muted { AniIcon::VolumeX } else { AniIcon::Volume },
                                22.0,
                                white_dim,
                            )),
                    )
                    .child(
                        div()
                            .id("pl-back10")
                            .absolute()
                            .left(px(g.row_x + 132.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &this.player {
                                    p2.mpv.skip(-10.0);
                                }
                                cx.notify();
                            }))
                            .child(icon(AniIcon::SkipBack, 20.0, white_dim))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(white_dim)
                                    .child("10"),
                            ),
                    )
                    .child(
                        div()
                            .id("pl-fwd10")
                            .absolute()
                            .left(px(g.row_x + 176.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &this.player {
                                    p2.mpv.skip(10.0);
                                }
                                cx.notify();
                            }))
                            .child(icon(AniIcon::SkipForward, 20.0, white_dim))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(white_dim)
                                    .child("10"),
                            ),
                    )
                    .child(
                        div()
                            .id("pl-fs")
                            .absolute()
                            .left(px(g.row_x + g.row_w - 44.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.flip_player_fullscreen(window, cx);
                            }))
                            .child(icon(
                                if ps.fullscreen {
                                    AniIcon::Minimize
                                } else {
                                    AniIcon::Maximize
                                },
                                20.0,
                                white_dim,
                            )),
                    )
                    .child(
                        div()
                            .id("pl-gear")
                            .absolute()
                            .left(px(g.row_x + g.row_w - 88.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(if ps.menu.is_some() {
                                gpui_kit::rgba(0xffffff1a)
                            } else {
                                gpui_kit::rgba(0xffffff00)
                            })
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p2) = &mut this.player {
                                    p2.menu = match p2.menu {
                                        Some(PlayerMenu::Main) => None,
                                        _ => Some(PlayerMenu::Main),
                                    };
                                    p2.last_mouse = Instant::now();
                                }
                                cx.notify();
                            }))
                            .child(icon(AniIcon::Settings, 20.0, white_dim)),
                    )
                    .child(
                        div()
                            .id("pl-close")
                            .absolute()
                            .left(px(g.row_x + g.row_w - 132.0))
                            .top(px(g.row_top))
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(gpui_kit::rgba(0xffffff1a)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                if this.player.as_ref().map(|p2| p2.fullscreen).unwrap_or(false) {
                                    this.flip_player_fullscreen(window, cx);
                                }
                                this.close_player(cx);
                            }))
                            .child(icon(AniIcon::X, 20.0, white_dim)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(g.time_l_x))
                            .top(px(g.row_top + 55.5))
                            .w(px(100.0))
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(white)
                            .child(format_time(ps.time_pos)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(g.time_r_x))
                            .top(px(g.row_top + 55.5))
                            .w(px(100.0))
                            .flex()
                            .justify_end()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(white)
                            .child(format_time(ps.duration)),
                    )
                    .child(
                        div()
                            .id("pl-track")
                            .absolute()
                            .left(px(g.track_x))
                            .top(px(g.track_y - 10.0))
                            .w(px(g.track_w))
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener({
                                    let gg = g;
                                    move |this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(p2) = &mut this.player {
                                            let ratio = (((ev.position.x / px(1.0)) - gg.track_x)
                                                / gg.track_w.max(1.0))
                                            .clamp(0.0, 1.0);
                                            p2.seeking = true;
                                            p2.seek_hover = Some(ratio);
                                            p2.last_mouse = Instant::now();
                                            p2.mpv.seek(ratio as f64 * p2.duration);
                                        }
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_move(cx.listener({
                                let gg = g;
                                move |this, ev: &MouseMoveEvent, _, _| {
                                    if let Some(p2) = &mut this.player {
                                        let ratio = (((ev.position.x / px(1.0)) - gg.track_x)
                                            / gg.track_w.max(1.0))
                                        .clamp(0.0, 1.0);
                                        p2.seek_hover = Some(ratio);
                                    }
                                }
                            }))
                            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                                if !*hovered {
                                    if let Some(p2) = &mut this.player {
                                        if !p2.seeking {
                                            p2.seek_hover = None;
                                        }
                                    }
                                }
                            }))
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .h(px(if ps.seek_hover.is_some() { 6.0 } else { 4.0 }))
                                    .rounded_full()
                                    .bg(track_bg)
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(0.0))
                                            .top(px(0.0))
                                            .h_full()
                                            .w(px(frac * g.track_w))
                                            .rounded_full()
                                            .bg(p.primary),
                                    )
                                    .when(cache_frac > frac, |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .left(px(frac * g.track_w))
                                                .top(px(0.0))
                                                .h_full()
                                                .w(px((cache_frac - frac) * g.track_w))
                                                .rounded_full()
                                                .bg(buffer_bg),
                                        )
                                    })
                                    .when(ps.seek_hover.is_some(), |el| {
                                        el.child(
                                            div()
                                                .absolute()
                                                .left(px(frac * g.track_w - 7.0))
                                                .top(px(if ps.seek_hover.is_some() { -5.0 } else { -5.0 }))
                                                .w(px(14.0))
                                                .h(px(14.0))
                                                .rounded_full()
                                                .bg(p.primary)
                                                .border_2()
                                                .border_color(gpui_kit::rgb(0x000000)),
                                        )
                                    }),
                            ),
                    )
                    .when_some(ps.seek_hover, |el, ratio| {
                        let hx = g.track_x + ratio * g.track_w;
                        let cx_pos = hx.clamp(
                            g.track_x + 34.0,
                            (g.track_x + g.track_w - 34.0).max(g.track_x + 34.0),
                        );
                        el.child(
                            div()
                                .absolute()
                                .left(px(cx_pos - 26.0))
                                .top(px(g.track_y - 38.0))
                                .w(px(52.0))
                                .h(px(22.0))
                                .rounded_full()
                                .bg(gpui_kit::rgba(0x000000d2))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(white)
                                .child(format_time(ratio as f64 * ps.duration)),
                        )
                    })
                    .when(vol_open, |el| {
                        el.child(
                            div()
                                .id("pl-vol-popup")
                                .absolute()
                                .left(px(vol_panel_x))
                                .top(px(vol_panel_y))
                                .w(px(44.0))
                                .h(px(100.0))
                                .rounded_lg()
                                .bg(gpui_kit::rgba(0x000000d7))
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                                    if let Some(p2) = &mut this.player {
                                        p2.vol_hover = *hovered;
                                        p2.vol_at = Instant::now();
                                    }
                                }))
                                .on_mouse_move(cx.listener(|this, _, _, _| {
                                    if let Some(p2) = &mut this.player {
                                        p2.vol_at = Instant::now();
                                    }
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener({
                                        let gg = g;
                                        move |this, ev: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(p2) = &mut this.player {
                                                p2.vol_dragging = true;
                                            }
                                            let v = volume_from_y(ev.position.y / px(1.0), &gg);
                                            this.apply_player_volume(v);
                                        }
                                    }),
                                )
                                .child(
                                    div()
                                        .relative()
                                        .w(px(4.0))
                                        .h(px(76.0))
                                        .rounded_full()
                                        .bg(track_bg)
                                        .child(
                                            div()
                                                .absolute()
                                                .left(px(0.0))
                                                .bottom(px(0.0))
                                                .w_full()
                                                .h(px(vol_frac * 76.0))
                                                .rounded_full()
                                                .bg(p.primary),
                                        ),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(16.0))
                                        .top(px(82.0 - vol_frac * 76.0))
                                        .w(px(12.0))
                                        .h(px(12.0))
                                        .rounded_full()
                                        .bg(white),
                                ),
                        )
                    })
                    .when(vol_hint_fresh, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(vol_cx - 30.0))
                                .top(px(if vol_open {
                                    vol_panel_y - 30.0
                                } else {
                                    g.row_top - 30.0
                                }))
                                .w(px(60.0))
                                .h(px(22.0))
                                .rounded_md()
                                .bg(gpui_kit::rgba(0x000000d7))
                                .border_1()
                                .border_color(gpui_kit::rgb(0x27272a))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(white)
                                .child(format!("{:.0}%", ps.volume.clamp(0.0, 100.0))),
                        )
                    })
                    .when_some(skip_info, |el, (kind, target)| {
                        let label = match kind {
                            media::SkipKind::Opening => "Pular abertura",
                            media::SkipKind::Ending => "Pular encerramento",
                        };
                        el.child(
                            div()
                                .id("pl-skip-chapter")
                                .absolute()
                                .right(px(g.win_w - (g.video_x + g.video_w) + 20.0))
                                .top(px(g.bar_top - 40.0))
                                .h(px(28.0))
                                .px_3()
                                .rounded_md()
                                .bg(gpui_kit::rgb(0x121215))
                                .border_1()
                                .border_color(gpui_kit::rgb(0x27272a))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(gpui_kit::rgb(0x1f1f24)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(p2) = &this.player {
                                        p2.mpv.seek_exact(target);
                                    }
                                    if let Some(p2) = &mut this.player {
                                        p2.last_mouse = Instant::now();
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(white)
                                        .child(label),
                                ),
                        )
                    })
                    .when_some(menu_el, |el, menu| el.child(menu))
            })
            .into_any_element()
    }
    fn open_playlist_item(&mut self, pl_id: u64, pos: usize, cx: &mut Context<Self>) {
        let Some(pl) = self.playlists.get(pl_id) else {
            return;
        };
        if pl.items.get(pos).is_none() {
            return;
        }
        let items = pl.items.clone();
        self.open_from_queue(items, pos, cx);
    }

    fn render_playlist(&self, pid: u64, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let Some(pl) = self.playlists.get(pid) else {
            return div()
                .flex_1()
                .h_full()
                .p_4()
                .text_xs()
                .text_color(p.fg_muted)
                .child("Playlist não encontrada.")
                .into_any_element();
        };
        let pl = pl.clone();
        let chosen = self.playlist_chosen_entry(pid);
        let cover_img: Option<Arc<RenderImage>> = match pl.cover.as_deref() {
            Some(spec) => match spec.strip_prefix("file:") {
                Some(name) => self
                    .pl_custom
                    .as_ref()
                    .filter(|(k, _)| k == name)
                    .and_then(|(_, t)| t.clone()),
                None => chosen.as_ref().and_then(|e| self.covers.get(e.id).cloned()),
            },
            None => chosen.as_ref().and_then(|e| self.covers.get(e.id).cloned()),
        };
        let animes: std::collections::BTreeSet<String> = pl
            .items
            .iter()
            .filter_map(|i| i.path.rsplit_once('/').map(|(d, _)| d.to_owned()))
            .collect();
        let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
        let meta = format!(
            "{} episódios • {} animes • {}",
            pl.items.len(),
            animes.len(),
            media::format_size(bytes)
        );
        let has_items = !pl.items.is_empty();
        let editing = self.pl_rename == Some(pid);

        let cover_picker: gpui_kit::AnyElement = if self.pl_cover_picker {
            self.playlist_cover_picker_el(pid, &pl, cx)
        } else {
            div().into_any_element()
        };

        let mut rows: Vec<gpui_kit::AnyElement> = Vec::with_capacity(pl.items.len());
        for (i, item) in pl.items.iter().enumerate() {
            let row_entry = self
                .catalog
                .iter()
                .find(|e| item.path.starts_with(&e.folder()))
                .cloned();
            let series = row_entry
                .as_ref()
                .map(|e| e.title.clone())
                .or_else(|| {
                    item.path
                        .rsplit_once('/')
                        .and_then(|(d, _)| d.rsplit('/').next().map(|s| s.to_owned()))
                })
                .unwrap_or_default();
            let thumb_img = row_entry.as_ref().and_then(|e| self.covers.get(e.id).cloned());
            let hovered = self.hover_plrow == Some(i);
            rows.push(
                div()
                    .id(("pl-row", i))
                    .h(px(56.0))
                    .px_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(if hovered {
                        p.surface_hover
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .flex()
                    .items_center()
                    .gap_3()
                    .on_hover(cx.listener({
                        let idx = i;
                        move |this, hov: &bool, _, cx| {
                            if *hov {
                                this.hover_plrow = Some(idx);
                            } else if this.hover_plrow == Some(idx) {
                                this.hover_plrow = None;
                            }
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.play_playlist_items(pid, i, false, cx);
                    }))
                    .child(
                        div()
                            .w(px(26.0))
                            .flex_shrink_0()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(p.fg_muted)
                            .child(format!("{}", i + 1)),
                    )
                    .child(
                        div()
                            .w(px(64.0))
                            .h(px(36.0))
                            .flex_shrink_0()
                            .rounded_sm()
                            .overflow_hidden()
                            .bg(p.surface)
                            .when_some(thumb_img, |el, im| {
                                el.child(
                                    img(ImageSource::Render(im))
                                        .size_full()
                                        .object_fit(gpui_kit::ObjectFit::Cover),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.fg)
                            .truncate()
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .w(px(146.0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(p.fg_muted)
                            .truncate()
                            .child(series),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(p.fg_muted)
                            .child(media::format_size(item.size)),
                    )
                    .when(hovered, |el| {
                        el.child(
                            div()
                                .id(("pl-item-rm", i))
                                .w(px(28.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .rounded_md()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.surface_elevated))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.playlists.remove_item(pid, i);
                                    let _ = playlist::save(&this.playlists);
                                    cx.notify();
                                }))
                                .child(icon(AniIcon::X, 12.0, p.fg_muted)),
                        )
                    })
                    .child(div().w(px(28.0)).flex_shrink_0())
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("playlist-scroll")
                    .flex_1()
                    .min_h_0()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.pl_rename.is_some() {
                                this.commit_rename(cx);
                                cx.notify();
                            }
                        }),
                    )
                    .track_scroll(&self.playlist_scroll)
                    .overflow_y_scroll()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener({
                            let handle = self.playlist_scroll.clone();
                            move |this, ev: &MouseDownEvent, _, cx| {
                                if ev.button == MouseButton::Middle {
                                    this.scroll_drag = Some((handle.clone(), ev.position.y));
                                    cx.stop_propagation();
                                }
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
                        if ev.pressed_button != Some(MouseButton::Middle) {
                            return;
                        }
                        let Some((handle, last_y)) = this.scroll_drag.clone() else {
                            return;
                        };
                        let y = ev.position.y;
                        let off = handle.offset();
                        handle.set_offset(Point::new(off.x, off.y + (y - last_y)));
                        this.scroll_drag = Some((handle, y));
                    }))
                    .on_mouse_up(
                        MouseButton::Middle,
                        cx.listener(|this, ev: &MouseUpEvent, _, _| {
                            if ev.button == MouseButton::Middle {
                                this.scroll_drag = None;
                            }
                        }),
                    )
                    .flex()
                    .flex_col()
                    .px_6()
                    .pt_6()
                    .pb_6()
                    .child(
                        div()
                            .flex()
                            .gap(px(22.0))
                            .child(
                                div()
                                    .relative()
                                    .w(px(152.0))
                                    .h(px(152.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .id("pl-cover")
                                            .relative()
                                            .w(px(152.0))
                                            .h(px(152.0))
                                            .rounded_xl()
                                            .overflow_hidden()
                                            .bg(p.surface_elevated)
                                            .cursor_pointer()
                                            .on_hover(cx.listener(|this, hov: &bool, _, cx| {
                                                if this.hover_plcover != *hov {
                                                    this.hover_plcover = *hov;
                                                    cx.notify();
                                                }
                                            }))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                let mut picks: Vec<i64> = Vec::new();
                                                if let Some(pl2) =
                                                    this.playlists.get(pid).cloned()
                                                {
                                                    for item in &pl2.items {
                                                        if let Some(e) = this
                                                            .catalog
                                                            .iter()
                                                            .find(|e| {
                                                                !e.image.is_empty()
                                                                    && item.path.starts_with(&e.folder())
                                                            })
                                                        {
                                                            if !picks.contains(&e.id) {
                                                                picks.push(e.id);
                                                            }
                                                            if picks.len() == 4 {
                                                                break;
                                                            }
                                                        }
                                                    }
                                                }
                                                this.pl_cover_picks = picks;
                                                let ids = this.pl_cover_picks.clone();
                                                for cid in ids {
                                                    if let Some(e) = this
                                                        .catalog
                                                        .iter()
                                                        .find(|e| e.id == cid)
                                                        .cloned()
                                                    {
                                                        this.request_cover(&e);
                                                    }
                                                }
                                                this.pl_cover_error = None;
                                                this.pl_cover_picker = true;
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .absolute()
                                                    .inset_0()
                                                    .m(px(4.0))
                                                    .rounded_lg()
                                                    .overflow_hidden()
                                                    .when_some(
                                                        cover_img.clone(),
                                                        |el, im| {
                                                            el.child(
                                                                img(ImageSource::Render(im))
                                                                    .size_full()
                                                                    .object_fit(
                                                                        gpui_kit::ObjectFit::Cover,
                                                                    ),
                                                            )
                                                        },
                                                    )
                                                    .when(cover_img.is_none(), |el| {
                                                        el.child(
                                                            div()
                                                                .size_full()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .child(icon(
                                                                    AniIcon::List,
                                                                    36.0,
                                                                    p.fg_muted,
                                                                )),
                                                        )
                                                    }),
                                            )
                                            .when(self.hover_plcover, |el| {
                                                el.child(
                                                    div()
                                                        .absolute()
                                                        .left(px(8.0))
                                                        .right(px(8.0))
                                                        .bottom(px(8.0))
                                                        .h(px(26.0))
                                                        .rounded_md()
                                                        .bg(gpui_kit::rgba(0x000000b3))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .gap_1()
                                                        .child(icon(
                                                            AniIcon::Pencil,
                                                            12.0,
                                                            gpui_kit::rgb(0xffffff).into(),
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(
                                                                    gpui_kit::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(gpui_kit::rgb(0xffffff))
                                                                .child("Trocar capa"),
                                                        ),
                                                )
                                            }),
                                    )
                                    .when(self.pl_cover_picker, |el| el.child(cover_picker)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .font_family(if p.mode == ThemeMode::Twice {
                                                "Kalam"
                                            } else {
                                                "Inter"
                                            })
                                            .text_xs()
                                            .font_weight(gpui_kit::FontWeight::BOLD)
                                            .text_color(p.primary)
                                            .child("PLAYLIST"),
                                    )
                                    .child(if editing {
                                        div()
                                            .mt_1()
                                            .w(px(360.0))
                                            .max_w_full()
                                            .h(px(36.0))
                                            .rounded_lg()
                                            .bg(p.surface_elevated)
                                            .border_1()
                                            .border_color(p.primary)
                                            .flex()
                                            .items_center()
                                            .px_2()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|_, _, _, cx| {
                                                    cx.stop_propagation()
                                                }),
                                            )
                                            .on_key_down(
                                                cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                                    if ev.keystroke.key.as_str() == "escape" {
                                                        this.pl_rename = None;
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .child(Input::new(&self.pl_rename_input))
                                            .into_any_element()
                                    } else {
                                        div()
                                            .mt_1()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .font_family(if p.mode == ThemeMode::Twice {
                                                        "Bricolage Grotesque"
                                                    } else {
                                                        "Inter"
                                                    })
                                                    .text_2xl()
                                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                                    .text_color(p.fg_bright)
                                                    .truncate()
                                                    .child(pl.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .id("pl-rename-btn")
                                                    .w(px(22.0))
                                                    .h(px(22.0))
                                                    .flex_shrink_0()
                                                    .rounded_md()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(p.surface_hover))
                                                    .on_click(cx.listener({
                                                        let name_now = pl.name.clone();
                                                        move |this, _, window, cx| {
                                                            this.pl_rename_input.update(
                                                                cx,
                                                                |s, cx| {
                                                                    s.set_value(
                                                                        name_now.clone(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                    s.focus(window, cx);
                                                                },
                                                            );
                                                            this.pl_rename = Some(pid);
                                                            cx.notify();
                                                        }
                                                    }))
                                                    .child(icon(AniIcon::Pencil, 13.0, p.fg_muted)),
                                            )
                                            .into_any_element()
                                    })
                                    .child(
                                        div()
                                            .mt_2()
                                            .text_sm()
                                            .text_color(p.fg_muted)
                                            .child(meta),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(footer_btn(
                                                p,
                                                "pl-play",
                                                "Reproduzir",
                                                148.0,
                                                42.0,
                                                has_items,
                                                true,
                                                cx,
                                                move |this, cx| {
                                                    this.play_playlist_items(pid, 0, false, cx);
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .id("pl-shuffle")
                                                    .w(px(118.0))
                                                    .h(px(42.0))
                                                    .rounded_lg()
                                                    .bg(p.surface_elevated)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .gap_2()
                                                    .cursor_pointer()
                                                    .opacity(if has_items { 1.0 } else { 0.45 })
                                                    .hover(|s| s.bg(p.surface_hover))
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if has_items {
                                                            this.play_playlist_items(
                                                                pid, 0, true, cx,
                                                            );
                                                        }
                                                    }))
                                                    .child(icon(AniIcon::Shuffle, 14.0, p.fg))
                                                    .child("Aleatório"),
                                            )
                                            .child(footer_btn(
                                                p,
                                                "pl-add",
                                                "Adicionar episódios",
                                                188.0,
                                                42.0,
                                                true,
                                                false,
                                                cx,
                                                move |this, cx| {
                                                    this.pl_rename = None;
                                                    this.navigate_to(String::new(), cx);
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .mt_5()
                            .h(px(1.0))
                            .w_full()
                            .bg(gpui_kit::Hsla { a: 0.5, ..p.border }),
                    )
                    .child(
                        div()
                            .mt_2()
                            .h(px(26.0))
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_2()
                            .child(div().w(px(26.0)).flex_shrink_0())
                            .child(div().w(px(64.0)).flex_shrink_0())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_muted)
                                    .child("TÍTULO"),
                            )
                            .child(
                                div()
                                    .w(px(146.0))
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_muted)
                                    .child("ANIME"),
                            )
                            .child(
                                div()
                                    .w(px(80.0))
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.fg_muted)
                                    .child("TAMANHO"),
                            )
                            .child(div().w(px(28.0)).flex_shrink_0()),
                    )
                    .child(if rows.is_empty() {
                        div()
                            .py(px(60.0))
                            .flex()
                            .justify_center()
                            .text_base()
                            .text_color(p.fg_muted)
                            .child("Playlist vazia: adicione episódios pelo acervo")
                            .into_any_element()
                    } else {
                        div().flex().flex_col().children(rows).into_any_element()
                    }),
            )
            .into_any_element()
    }

    fn playlist_cover_picker_el(
        &self,
        pid: u64,
        pl: &playlist::Playlist,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = self.palette;
        let custom = pl.cover.is_some();
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        for (i, cid) in self.pl_cover_picks.iter().enumerate() {
            let Some(e) = self.catalog.iter().find(|e| e.id == *cid) else {
                continue;
            };
            let spec = format!("anime:{cid}");
            let selected = pl.cover.as_deref() == Some(spec.as_str());
            let thumb = self.covers.get(*cid).cloned();
            rows.push(
                div()
                    .id(("pl-cover-pick", i))
                    .h(px(40.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_click(cx.listener({
                        let spec2 = spec.clone();
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.set_cover(pid, Some(spec2.clone()));
                            this.pl_cover_picker = false;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded_sm()
                            .overflow_hidden()
                            .bg(p.surface_elevated)
                            .when_some(thumb, |el, im| {
                                el.child(
                                    img(ImageSource::Render(im))
                                        .size_full()
                                        .object_fit(gpui_kit::ObjectFit::Cover),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(if selected { p.primary } else { p.fg })
                            .truncate()
                            .child(e.title.clone()),
                    )
                    .into_any_element(),
            );
        }
        deferred(
            div()
                .absolute()
                .left(px(164.0))
                .top(px(0.0))
                .w(px(300.0))
                .p_2()
                .rounded_lg()
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .pt_1()
                        .pb_1()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(p.fg_muted)
                        .child("Capa da playlist"),
                )
                .children(rows)
                .child(footer_btn(
                    p,
                    "pl-cover-file",
                    "Escolher imagem…",
                    284.0,
                    32.0,
                    true,
                    false,
                    cx,
                    move |this, _cx| {
                        this.pick_cover_file(pid);
                    },
                ))
                .when(custom, |el| {
                    el.child(footer_btn(
                        p,
                        "pl-cover-reset",
                        "Voltar à capa do anime",
                        284.0,
                        32.0,
                        true,
                        false,
                        cx,
                        move |this, cx| {
                            this.set_cover(pid, None);
                            this.pl_cover_picker = false;
                            cx.notify();
                        },
                    ))
                })
                .when_some(self.pl_cover_error.clone(), |el, err| {
                    el.child(
                        div()
                            .px_2()
                            .py_1()
                            .text_xs()
                            .text_color(p.destructive)
                            .truncate()
                            .child(err),
                    )
                }),
        )
        .into_any_element()
    }
    fn render_confirm(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let (title, body, ok_label, folder) = if let Some((_, name)) = &self.folder_confirm {
            (
                "Baixar a pasta?",
                format!(
                    "«{name}» e todas as subpastas dentro dela. Só os vídeos; o que já existe é pulado."
                ),
                "Baixar",
                true,
            )
        } else if let Some(id) = self.pl_delete {
            match self.playlists.get(id) {
                Some(pl) => (
                    "Excluir a playlist?",
                    format!(
                        "«{}» some com os {} episódios da lista. Nenhum arquivo baixado é apagado.",
                        pl.name,
                        pl.items.len()
                    ),
                    "Excluir",
                    false,
                ),
                None => return div().into_any_element(),
            }
        } else {
            return div().into_any_element();
        };
        div()
            .id("confirm-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui_kit::rgba(0x000000b3))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.folder_confirm = None;
                this.pl_delete = None;
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .when(p.mode == ThemeMode::Twice, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(6.0))
                                .left(px(6.0))
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .rounded_2xl()
                                .bg(gpui_kit::rgb(0x2a0f22)),
                        )
                    })
                    .child(
                        div()
                            .id("confirm-card")
                    .w(px(480.0))
                    .p_6()
                    .rounded_2xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(p.fg_bright)
                            .child(title),
                    )
                    .child(div().text_sm().text_color(p.fg_muted).child(body))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                div()
                                    .id("confirm-cancel")
                                    .w(px(96.0))
                                    .h(px(36.0))
                                    .rounded_lg()
                                    .bg(p.surface_elevated)
                                    .border_1()
                                    .border_color(p.border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(p.fg)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.folder_confirm = None;
                                        this.pl_delete = None;
                                        cx.notify();
                                    }))
                                    .child("Cancelar"),
                            )
                            .child(
                                div()
                                    .id("confirm-ok")
                                    .w(px(96.0))
                                    .h(px(36.0))
                                    .rounded_lg()
                                    .bg(p.primary)
                                    .hover(|s| s.bg(p.primary_hover))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(p.primary_fg)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if folder {
                                            if let Some((path, name)) =
                                                this.folder_confirm.take()
                                            {
                                                this.start_folder_scan(path, name, false, cx);
                                            }
                                        } else if let Some(id) = this.pl_delete.take() {
                                            this.playlists.remove(id);
                                            if this.nav == NavSection::Playlist(id) {
                                                this.nav = NavSection::Browse;
                                            }
                                            let _ = playlist::save(&this.playlists);
                                        }
                                        cx.notify();
                                    }))
                                    .child(ok_label),
                            ),
                    ),
            )
            )
            .into_any_element()
    }

    fn render_ctx_menu(
        &self,
        menu: CtxMenu,
        win_w: f32,
        win_h: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;

        #[derive(Clone, Copy)]
        enum CtxAct {
            DownloadFile,
            PlayFile,
            DownloadFolder(bool),
            OpenFolder,
        }
        let rows: Vec<(&str, AniIcon, CtxAct)> = match &menu.target {
            CtxTarget::File { .. } => vec![
                ("Baixar episódio", AniIcon::Download, CtxAct::DownloadFile),
                ("Reproduzir no player", AniIcon::Play, CtxAct::PlayFile),
            ],
            CtxTarget::Folder { .. } => vec![
                (
                    "Baixar a pasta",
                    AniIcon::Download,
                    CtxAct::DownloadFolder(false),
                ),
                (
                    "Baixar somente pastas",
                    AniIcon::Folder,
                    CtxAct::DownloadFolder(true),
                ),
                ("Abrir pasta", AniIcon::ChevronRight, CtxAct::OpenFolder),
            ],
        };
        let w = 236.0;
        let h = 8.0 + 38.0 * rows.len() as f32 + 8.0;
        let x = ((menu.pos.x / px(1.0)).min(win_w - w - 8.0)).max(8.0);
        let y = ((menu.pos.y / px(1.0)).min(win_h - h - 8.0)).max(8.0);
        let target = menu.target.clone();

        let mut items: Vec<gpui_kit::AnyElement> = Vec::new();
        for (i, (label, icon_name, act)) in rows.iter().enumerate() {
            let target2 = target.clone();
            let act = *act;
            items.push(
                div()
                    .id(("ctx-row", i))
                    .h(px(38.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .on_hover(cx.listener({
                        let idx = i;
                        move |this, hov: &bool, _, cx| {
                            if *hov {
                                this.ctx_hover = Some(idx);
                            } else if this.ctx_hover == Some(idx) {
                                this.ctx_hover = None;
                            }
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ctx_menu = None;
                        match (&target2, act) {
                            (CtxTarget::File { remote, name, size }, CtxAct::DownloadFile) => {
                                this.enqueue_remote(remote.clone(), name.clone(), *size, cx);
                            }
                            (CtxTarget::File { name, .. }, CtxAct::PlayFile) => {
                                let f = FileInfo {
                                    name: name.clone(),
                                    is_directory: false,
                                    size: 0,
                                    modified: String::new(),
                                    extension: None,
                                };
                                this.open_file_item(&f, cx);
                            }
                            (
                                CtxTarget::Folder { path, name },
                                CtxAct::DownloadFolder(dirs_only),
                            ) => {
                                this.start_folder_scan(
                                    path.clone(),
                                    name.clone(),
                                    dirs_only,
                                    cx,
                                );
                            }
                            (CtxTarget::Folder { path, .. }, CtxAct::OpenFolder) => {
                                this.navigate_to(path.clone(), cx);
                            }
                            _ => {}
                        }
                    }))
                    .child(icon(
                        *icon_name,
                        14.0,
                        if self.ctx_hover == Some(i) {
                            p.fg
                        } else {
                            p.fg_muted
                        },
                    ))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(p.fg)
                            .child(label.to_string()),
                    )
                    .into_any_element(),
            );
        }

        div()
            .id("ctx-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.ctx_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.ctx_menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("ctx-card")
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(w))
                    .p_2()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.stop_propagation()),
                    )
                    .children(items),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shot_applied && matches!(self.phase, Phase::Ready) {
            self.shot_applied = true;
            match self.shot_state.as_deref() {
                Some("settings") => {
                    self.sync_settings_draft(window, cx);
                    self.modal = Some(ModalKind::Settings);
                }
                Some("about") => self.modal = Some(ModalKind::About),
                Some("catalog") => {
                    self.nav = NavSection::Catalog;
                    self.ensure_catalog(cx);
                }
                Some("playlist") => {
                    if let Some(first) = self.playlists.playlists.first() {
                        self.nav = NavSection::Playlist(first.id);
                    }
                }
                Some("search") => {
                    let q = std::env::var("ANIGUI_SHOT_QUERY").unwrap_or_else(|_| "re:zero".to_owned());
                    self.search_query = q.clone();
                    self.search_input
                        .update(cx, |s, cx| s.set_value(q, window, cx));
                    self.run_search(cx);
                }
                Some("player") => {
                    if let Some(first) = self.playlists.playlists.first() {
                        let pid = first.id;
                        self.open_playlist_item(pid, 0, cx);
                    }
                }
                Some("playerfs") => {
                    if let Some(first) = self.playlists.playlists.first() {
                        let pid = first.id;
                        self.open_playlist_item(pid, 0, cx);
                        self.flip_player_fullscreen(window, cx);
                    }
                }
                Some("table") => self.view_mode = ViewMode::List,
                Some("twice") => {
                    self.set_theme(ThemeMode::Twice, Some(&mut *window), cx);
                }
                Some("twicetable") => {
                    self.set_theme(ThemeMode::Twice, Some(&mut *window), cx);
                    self.view_mode = ViewMode::List;
                }
                Some("twicefiles") => {
                    self.set_theme(ThemeMode::Twice, Some(&mut *window), cx);
                    self.navigate_to(
                        "Animes/Letra S/Seihantai na Kimi to Boku/Season 1".into(),
                        cx,
                    );
                }
                Some("dltest") => {
                    self.enqueue_remote(
                        "Animes/Letra S/Seihantai na Kimi to Boku/Season 1/[Anitsu] Seihantai na Kimi to Boku - 02 [WEB DUAL 1080p HEVC].mkv".into(),
                        "[Anitsu] Seihantai na Kimi to Boku - 02 [WEB DUAL 1080p HEVC].mkv".into(),
                        334_000_000,
                        cx,
                    );
                    cx.notify();
                }
                _ => {}
            }
        }
        let win_w = window.viewport_size().width / px(1.0);
        let win_h = window.viewport_size().height / px(1.0);
        let player_geom = self
            .player
            .as_ref()
            .map(|ps| player_geom_of(win_w, win_h, ps.fullscreen));
        if let (Some(ps), Some(g)) = (&mut self.player, &player_geom) {
            let wanted = if ps.controls_visible {
                sub_pos_for(g.video_h)
            } else {
                100.0
            };
            if (wanted - ps.sub_pos_applied).abs() > 0.01 {
                ps.sub_pos_applied = wanted;
                ps.mpv.set_sub_pos(wanted);
            }
        }
        if let Some(ps) = &mut self.player {
            let (fw, fh) = player_geom
                .map(|g| (g.video_w as u32, g.video_h as u32))
                .unwrap_or((1280, 720));
            if let Some(next_frame) = ps.mpv.render_frame(fw, fh) {
                if let Some(prev) = ps.frame.replace(next_frame) {
                    let _ = window.drop_image(prev);
                }
            }
            if !ps.paused {
                window.request_animation_frame();
            }
        }

        let p = self.palette;
        let is_ready = matches!(self.phase, Phase::Ready);

        // Largura útil do miolo do browse (janela menos raiz, sidebar, transferências e paddings).
        let stacked = win_w < 960.0;
        let transfers_w = if win_w >= 1120.0 { 320.0 } else { 280.0 };
        let browser_inner_w =
            win_w - 32.0 - if stacked { 0.0 } else { transfers_w + 16.0 } - 2.0;
        let show_sidebar = browser_inner_w >= 680.0;
        let browse_w =
            (browser_inner_w - if show_sidebar { 240.0 } else { 0.0 } - 32.0).max(200.0);
        let browser_body = if !is_ready {
            self.render_auth_card(cx).into_any_element()
        } else {
            let main_content = match self.nav {
                NavSection::Browse => self.render_browse(browse_w, cx).into_any_element(),
                NavSection::Catalog => self.render_catalog(browse_w, cx).into_any_element(),
                NavSection::Playlist(pid) => self.render_playlist(pid, cx).into_any_element(),
            };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .when(show_sidebar, |el| el.child(self.render_sidebar(cx)))
                .child(main_content)
                .into_any_element()
        };

        let (dir_count, file_count) = self
            .listing
            .as_ref()
            .map(|l| {
                let d = l.files.iter().filter(|f| f.is_directory).count();
                (d, l.files.len() - d)
            })
            .unwrap_or((0, 0));

        let browser_panel_inner = div()
            .id("browser-panel")
            .flex_1()
            .h_full()
            .rounded_2xl()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_click(cx.listener(|this, _, _, cx| {
                // Como o check_folder_double do egui: durante o carregamento, qualquer
                // segundo clique rápido no painel confirma o download da pasta recém-aberta.
                if this.listing.is_none() {
                    if let Some((at, path, name)) = this.folder_click.clone() {
                        if at.elapsed() < Duration::from_millis(320) {
                            this.folder_click = None;
                            this.folder_confirm = Some((path, name));
                            cx.notify();
                        }
                    }
                }
            }))
            .child(self.render_browser_header(cx))
            .child(browser_body)
            .when(is_ready, |el| {
                el.child(
                    div()
                        .h(px(48.0))
                        .px_4()
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(if let NavSection::Playlist(pid) = self.nav {
                            match self.playlists.get(pid) {
                                Some(pl) => {
                                    let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(count_badge(
                                            p,
                                            AniIcon::Play,
                                            pl.items.len(),
                                            "episódios",
                                        ))
                                        .when(bytes > 0, |el| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(p.fg_muted)
                                                    .child(media::format_size(bytes)),
                                            )
                                        })
                                        .into_any_element()
                                }
                                None => div().into_any_element(),
                            }
                        } else {
                            let total_bytes: i64 = self
                                .listing
                                .as_ref()
                                .map(|l| {
                                    l.files
                                        .iter()
                                        .filter(|f| !f.is_directory)
                                        .map(|f| f.size)
                                        .sum()
                                })
                                .unwrap_or(0);
                            let has_items = !self.folder_items().is_empty();
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(count_badge(p, AniIcon::Folder, dir_count, "pastas"))
                                .child(count_badge(p, AniIcon::File, file_count, "arquivos"))
                                .when(total_bytes > 0, |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg_muted)
                                            .child(media::format_size(total_bytes)),
                                    )
                                })
                                .child(
                                    div()
                                        .relative()
                                        .child(footer_btn(
                                            p,
                                            "pl-add-folder",
                                            "Adicionar pasta",
                                            150.0,
                                            32.0,
                                            has_items,
                                            false,
                                            cx,
                                            |this, cx| {
                                                this.pl_pending = this.folder_items();
                                                this.pl_picker_from = PickerFrom::Folder;
                                                this.pl_picker = true;
                                                cx.notify();
                                            },
                                        ))
                                        .when(
                                            self.pl_picker
                                                && self.pl_picker_from == PickerFrom::Folder,
                                            |el| el.child(self.playlist_picker_el(cx)),
                                        ),
                                )
                                .when(self.selected.is_empty() && has_items, |el| {
                                    el.child(footer_btn(
                                        p,
                                        "folder-stream",
                                        "Streamar pasta",
                                        138.0,
                                        32.0,
                                        true,
                                        false,
                                        cx,
                                        |this, cx| {
                                            let items = this.folder_items();
                                            if !items.is_empty() {
                                                this.open_from_queue(items, 0, cx);
                                            }
                                        },
                                    ))
                                })
                                .into_any_element()
                        })
                        .child(if matches!(self.nav, NavSection::Playlist(_)) {
                            div().into_any_element()
                        } else {
                            let sel_count = self.selected.len();
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(sel_count > 0, |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(p.fg)
                                            .child(format!("{sel_count} selecionado(s)")),
                                    )
                                })
                                .when(sel_count > 0, |el| {
                                    el.child(footer_btn(
                                        p,
                                        "bulk-clear",
                                        "Limpar",
                                        72.0,
                                        32.0,
                                        true,
                                        false,
                                        cx,
                                        |this, cx| {
                                            this.selected.clear();
                                            cx.notify();
                                        },
                                    ))
                                })
                                .when(sel_count > 0, |el| {
                                    el.child(
                                        div()
                                            .relative()
                                            .child(footer_btn(
                                                p,
                                                "pl-add-selected",
                                                "Adicionar à playlist",
                                                168.0,
                                                32.0,
                                                true,
                                                false,
                                                cx,
                                                |this, cx| {
                                                    this.pl_pending = this.selected_items();
                                                    this.pl_picker_from = PickerFrom::Selected;
                                                    this.pl_picker = true;
                                                    cx.notify();
                                                },
                                            ))
                                            .when(
                                                self.pl_picker
                                                    && self.pl_picker_from == PickerFrom::Selected,
                                                |el| el.child(self.playlist_picker_el(cx)),
                                            ),
                                    )
                                })
                                .child(footer_btn(
                                    p,
                                    "bulk-dl",
                                    "Baixar selecionados",
                                    160.0,
                                    36.0,
                                    sel_count > 0,
                                    true,
                                    cx,
                                    |this, cx| {
                                        for item in this.selected_items() {
                                            this.enqueue_remote(
                                                item.path.clone(),
                                                item.name.clone(),
                                                item.size,
                                                cx,
                                            );
                                        }
                                    },
                                ))
                                .into_any_element()
                        })
                )
            });

        let browser_panel: gpui_kit::AnyElement = if p.mode == ThemeMode::Twice {
            div()
                .relative()
                .flex_1()
                .child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .left(px(6.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .rounded_2xl()
                        .bg(gpui_kit::rgb(0x2a0f22)),
                )
                .child(browser_panel_inner)
                .into_any_element()
        } else {
            browser_panel_inner.into_any_element()
        };

        div()
            .relative()
            .size_full()
            .font_family(if self.palette.mode == ThemeMode::Twice {
                "Karla"
            } else {
                "Inter"
            })
            .p_4()
            .flex()
            .when(stacked, |el| el.flex_col())
            .gap_4()
            .bg(p.bg)
            .text_color(p.fg)
            .child(browser_panel)
            .when(is_ready, |el| {
                el.child(
                    div()
                        .when(stacked, |el| {
                            el.w_full()
                                .h(px(((win_h - 48.0) * 0.35).clamp(140.0, 200.0)))
                        })
                        .child(self.render_transfer_panel(
                            if stacked { win_w - 32.0 } else { transfers_w },
                            cx,
                        )),
                )
            })
            .when(self.pl_picker, |el| {
                el.child(
                    div()
                        .id("pl-picker-backdrop")
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .right(px(0.0))
                        .h(px(win_h - 80.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pl_picker = false;
                            this.pl_pending.clear();
                            cx.notify();
                        })),
                )
            })
            .when(self.pl_cover_picker, |el| {
                el.child(
                    div()
                        .id("pl-cover-backdrop")
                        .absolute()
                        .inset_0()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pl_cover_picker = false;
                            cx.notify();
                        })),
                )
            })
            .when(is_ready && self.show_user_menu, |el| {
                el.child(
                    div()
                        .id("user-menu-backdrop")
                        .absolute()
                        .inset_0()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_user_menu = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("user-menu-card")
                                .absolute()
                                .top(px(72.0))
                                .right(px(if stacked { 24.0 } else { transfers_w + 22.0 }))
                                .w(px(220.0))
                                .p_2()
                                .rounded_xl()
                                .bg(p.surface_elevated)
                                .border_1()
                                .border_color(p.border)
                                .flex()
                                .flex_col()
                                .gap_1()
                                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                                .child(
                                    div()
                                        .id("menu-settings")
                                        .px_3()
                                        .py(px(7.0))
                                        .rounded_lg()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(p.fg)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.show_user_menu = false;
                                            this.sync_settings_draft(window, cx);
                                            this.modal = Some(ModalKind::Settings);
                                            cx.notify();
                                        }))
                                        .child(icon(AniIcon::Settings, 13.0, p.fg))
                                        .child("Configurações"),
                                )
                                .child(
                                    div()
                                        .id("menu-about")
                                        .px_3()
                                        .py(px(7.0))
                                        .rounded_lg()
                                        .hover(|s| s.bg(p.surface_hover))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(p.fg)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_user_menu = false;
                                            this.modal = Some(ModalKind::About);
                                            cx.notify();
                                        }))
                                        .child(icon(AniIcon::Info, 13.0, p.fg))
                                        .child("Sobre"),
                                )
                                .child(div().h(px(1.0)).bg(p.border))
                                .child(
                                    div()
                                        .id("menu-logout")
                                        .px_3()
                                        .py(px(7.0))
                                        .rounded_lg()
                                        .hover(|s| s.bg(p.primary_soft))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(p.primary)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_user_menu = false;
                                            this.logout(cx);
                                        }))
                                        .child(icon(AniIcon::ArrowLeft, 13.0, p.primary))
                                        .child("Logout"),
                                ),
                        ),
                )
            })
            .when_some(self.modal, |el, kind| {
                el.child(self.render_modal(kind, cx))
            })
            .when_some(self.ctx_menu.clone(), |el, menu| {
                el.child(self.render_ctx_menu(menu, win_w, win_h, cx))
            })
            .when(self.player.is_some(), |el| {
                el.child(self.render_player_overlay(player_geom, cx))
            })
            .when(self.reader.is_some(), |el| {
                el.child(self.render_reader_overlay(cx))
            })
            .when(self.folder_confirm.is_some() || self.pl_delete.is_some(), |el| {
                el.child(self.render_confirm(cx))
            })
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(AniAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let _ = cx.text_system().add_fonts(vec![
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Inter-400.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Inter-500.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Inter-600.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Inter-700.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/BricolageGrotesque-400.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/BricolageGrotesque-700.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/BricolageGrotesque-800.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Karla-400.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Karla-600.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Karla-700.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Kalam-Regular.ttf") as &[u8]),
                std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Kalam-Bold.ttf") as &[u8]),
            ]);
            let bounds = Bounds::centered(None, size(px(1360.0), px(820.0)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| AppView::new(window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
