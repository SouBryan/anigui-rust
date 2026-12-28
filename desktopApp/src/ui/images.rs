//! Imagens decodificadas para textura e o desenho das capas.

use crate::ui::theme::WHITE;
use eframe::egui;
use eframe::egui::{Rect, pos2};

/// Envia uma imagem decodificada para a placa.
pub(crate) fn texture_from(
    ctx: &egui::Context,
    name: &str,
    image: &image::RgbaImage,
) -> egui::TextureHandle {
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

/// Decodifica uma capa, reduzida ao tamanho de cartão.
pub(crate) fn decode_cover(
    ctx: &egui::Context,
    bytes: &[u8],
    key: i64,
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.thumbnail(300, 420).to_rgba8();
    let (w, h) = (img.width().max(1), img.height().max(1));
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture(format!("cover-{key}"), color, egui::TextureOptions::LINEAR))
}

pub(crate) fn decode_tex(
    ctx: &egui::Context,
    bytes: &[u8],
    name: &str,
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(360, 540)
        .to_rgba8();
    let (w, h) = (img.width().max(1), img.height().max(1));
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture(name.to_owned(), color, egui::TextureOptions::LINEAR))
}

/// Decodifica o avatar.
pub(crate) fn decode_avatar(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut pixels = img.into_raw();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let dx = x as f32 - 31.5;
            let dy = y as f32 - 31.5;
            if dx * dx + dy * dy > 31.5 * 31.5 {
                pixels[((y * 64 + x) * 4 + 3) as usize] = 0;
            }
        }
    }
    let color = egui::ColorImage::from_rgba_unmultiplied([64, 64], &pixels);
    Some(ctx.load_texture("avatar", color, egui::TextureOptions::LINEAR))
}

/// Desenha preenchendo o retângulo sem esticar: corta o excesso da imagem (cover).
pub(crate) fn draw_cover(p: &egui::Painter, tex: &egui::TextureHandle, rect: Rect) {
    let size = tex.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let target = rect.width() / rect.height();
    let source = size.x / size.y;
    let uv = if source > target {
        let w = target / source;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = source / target;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    };
    p.image(tex.id(), rect, uv, WHITE());
}
