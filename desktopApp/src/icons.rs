//! Icones Lucide desenhados como polylines (stroke 2, viewBox 24).
//! Sem fonte de icones: os paths sao os do Lucide e o parser cobre M/L/H/V/C/A/Z.

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2};

#[derive(Clone, Copy)]
pub enum Icon {
    Cloud,
    Folder,
    Search,
    Home,
    Grid,
    List,
    File,
    Heart,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    RefreshCw,
    Star,
    ChevronDown,
    ChevronRight,
    Download,
    Settings,
    Info,
    X,
    Plus,
    Pencil,
    Check,
    Pause,
    Play,
    Maximize,
    Minimize,
    Volume,
    VolumeX,
    Next,
    Back10,
    Fwd10,
}

/// Caneta do glifo: o viewBox de 24 do Lucide convertido para o retângulo do ícone. Cada método
/// recebe coordenadas do viewBox, então os ícones ficam com o traçado do Lucide e nenhuma conta de
/// escala repetida.
struct Pen<'a> {
    p: &'a Painter,
    rect: Rect,
    scale: f32,
    st: Stroke,
}

impl<'a> Pen<'a> {
    fn new(p: &'a Painter, rect: Rect, color: Color32, stroke: f32) -> Self {
        Self {
            p,
            rect,
            scale: rect.width() / 24.0,
            st: Stroke::new(stroke, color),
        }
    }

    /// Um ponto do viewBox no espaço do ícone.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(
            self.rect.left() + x * self.scale,
            self.rect.top() + y * self.scale,
        )
    }

    /// Path do Lucide (M/L/H/V/C/A/Z), já escalado.
    fn path(&self, d: &str) {
        stroke_path(self.p, d, self.scale, self.rect, self.st);
    }

    /// Segmentos retos, em pares de pontos do viewBox.
    fn line(&self, pts: &[(f32, f32)]) {
        if pts.len() < 2 {
            return;
        }
        let pts: Vec<Pos2> = pts.iter().map(|(x, y)| self.at(*x, *y)).collect();
        self.p.add(eframe::egui::Shape::line(pts, self.st));
    }

    /// Círculo vazado do viewBox.
    fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(self.at(x, y), r * self.scale, self.st);
    }

    /// Bolinha cheia: o ponto do Info e as marcas da lista.
    fn dot(&self, x: f32, y: f32) {
        dot(self.p, self.at(x, y), self.st);
    }

    /// Quadrado de canto arredondado, como as quatro células da grade.
    fn square(&self, x: f32, y: f32, w: f32) {
        self.p.rect_stroke(
            Rect::from_min_size(
                self.at(x, y),
                eframe::egui::vec2(w * self.scale, w * self.scale),
            ),
            CornerRadius::same((1.0 * self.scale).round() as u8),
            self.st,
            StrokeKind::Middle,
        );
    }
}

/// Marca do AniList: os dois paths do SVG oficial (https://anilist.co/img/icons/icon.svg, viewBox 172),
/// copiados sem alteração nenhuma. Os ícones daqui são traçados; esta é cheia e tem vazado, então é
/// rasterizada uma vez numa máscara e pintada com a cor pedida.
const ANILIST_BAND: &str = "M111.322,111.157 L111.322,41.029 C111.322,37.010 109.105,34.792 105.086,34.792 L91.365,34.792 C87.346,34.792 85.128,37.010 85.128,41.029 C85.128,41.029 85.128,56.337 85.128,74.333 C85.128,75.271 94.165,79.626 94.401,80.547 C101.286,107.449 95.897,128.980 89.370,129.985 C100.042,130.513 101.216,135.644 93.267,132.138 C94.483,117.784 99.228,117.812 112.869,131.610 C112.986,131.729 115.666,137.351 115.833,137.351 C131.170,137.351 148.050,137.351 148.050,137.351 C152.069,137.351 154.286,135.134 154.286,131.115 L154.286,117.394 C154.286,113.375 152.069,111.157 148.050,111.157 L111.322,111.157 Z";
const ANILIST_A: &str = "M54.365,34.792 L18.331,137.351 L46.327,137.351 L52.425,119.611 L82.915,119.611 L88.875,137.351 L116.732,137.351 L80.836,34.792 L54.365,34.792 ZM58.800,96.882 L67.531,68.470 L77.094,96.882 L58.800,96.882 Z";

/// Lado do viewBox do SVG oficial e resolução da máscara (dá folga para a interpolação linear).
const ANILIST_BOX: f32 = 172.0;
const ANILIST_PX: usize = 96;

/// Máscara branca da marca: cada contorno é preenchido pela regra par-ímpar, e os dois paths são
/// somados (o SVG pinta um sobre o outro, e é isso que faz o "A" aparecer sobre a faixa).
fn anilist_mask() -> &'static eframe::egui::ColorImage {
    static MASK: std::sync::OnceLock<eframe::egui::ColorImage> = std::sync::OnceLock::new();
    MASK.get_or_init(|| {
        let faixa = path(ANILIST_BAND);
        let letra = path(ANILIST_A);
        let dentro = |pontos: &[Vec<Pos2>], x: f32, y: f32| {
            let mut cruza = false;
            for sub in pontos {
                for i in 0..sub.len() {
                    let (a, b) = (sub[i], sub[(i + 1) % sub.len()]);
                    if (a.y > y) != (b.y > y) {
                        let xc = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
                        if xc > x {
                            cruza = !cruza;
                        }
                    }
                }
            }
            cruza
        };
        let mut pixels = vec![Color32::TRANSPARENT; ANILIST_PX * ANILIST_PX];
        // 2×2 amostras por pixel: a borda sai suave sem nenhuma conta de antialias além desta.
        let amostras = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        for py in 0..ANILIST_PX {
            for px in 0..ANILIST_PX {
                let mut cheias = 0u8;
                for (ox, oy) in amostras {
                    let x = (px as f32 + ox) / ANILIST_PX as f32 * ANILIST_BOX;
                    let y = (py as f32 + oy) / ANILIST_PX as f32 * ANILIST_BOX;
                    if dentro(&faixa, x, y) || dentro(&letra, x, y) {
                        cheias += 1;
                    }
                }
                if cheias > 0 {
                    pixels[py * ANILIST_PX + px] =
                        Color32::from_white_alpha((cheias as u16 * 255 / 4) as u8);
                }
            }
        }
        eframe::egui::ColorImage::new([ANILIST_PX, ANILIST_PX], pixels)
    })
}

/// Textura da marca, criada na primeira vez que alguém desenha a pílula.
fn anilist_texture(ctx: &eframe::egui::Context) -> &'static eframe::egui::TextureHandle {
    static TEX: std::sync::OnceLock<eframe::egui::TextureHandle> = std::sync::OnceLock::new();
    TEX.get_or_init(|| {
        ctx.load_texture(
            "anilist",
            anilist_mask().clone(),
            eframe::egui::TextureOptions::LINEAR,
        )
    })
}

/// Pinta a marca do AniList em `rect`, na cor pedida (a máscara é branca, então a cor entra como
/// tingimento).
pub fn draw_anilist(p: &Painter, ctx: &eframe::egui::Context, rect: Rect, color: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(anilist_texture(ctx).id(), rect, uv, color);
}

pub fn draw(p: &Painter, rect: Rect, icon: Icon, color: Color32, stroke: f32) {
    let g = Pen::new(p, rect, color, stroke);

    match icon {
        Icon::Cloud => g.path("M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"),
        Icon::Folder => g.path(
            "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
        ),
        Icon::Search => {
            g.circle(11.0, 11.0, 8.0);
            g.line(&[(21.0, 21.0), (16.66, 16.66)]);
        }
        Icon::Home => {
            g.path("M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8");
            g.path(
                "M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            );
        }
        Icon::Grid => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (14.0, 14.0), (3.0, 14.0)] {
                g.square(x, y, 7.0);
            }
        }
        Icon::List => {
            for y in [5.0, 12.0, 19.0] {
                g.dot(3.0, y);
                g.line(&[(8.0, y), (21.0, y)]);
            }
        }
        Icon::File => {
            g.path(
                "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
            );
            g.path("M14 2v5a1 1 0 0 0 1 1h5");
        }
        Icon::Heart => g.path(
            "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
        ),
        Icon::ArrowLeft => {
            g.path("M19 12H5");
            g.path("m12 19-7-7 7-7");
        }
        Icon::ArrowRight => {
            g.path("M5 12h14");
            g.path("m12 5 7 7-7 7");
        }
        Icon::ArrowUp => {
            g.path("m5 12 7-7 7 7");
            g.path("M12 19V5");
        }
        Icon::RefreshCw => {
            g.path("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8");
            g.path("M21 3v5h-5");
            g.path("M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16");
            g.path("M8 16H3v5");
        }
        Icon::Star => g.path(
            "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z",
        ),
        Icon::ChevronDown => g.path("m6 9 6 6 6-6"),
        Icon::ChevronRight => g.path("m9 18 6-6-6-6"),
        Icon::Download => {
            g.path("M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4");
            g.path("M7 10l5 5 5-5");
            g.path("M12 15V3");
        }
        Icon::Settings => {
            g.path(
                "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
            );
            g.circle(12.0, 12.0, 3.0);
        }
        Icon::Info => {
            g.circle(12.0, 12.0, 10.0);
            g.line(&[(12.0, 16.0), (12.0, 12.0)]);
            g.dot(12.0, 8.0);
        }
        Icon::X => {
            g.line(&[(18.0, 6.0), (6.0, 18.0)]);
            g.line(&[(6.0, 6.0), (18.0, 18.0)]);
        }
        Icon::Plus => {
            g.line(&[(5.0, 12.0), (19.0, 12.0)]);
            g.line(&[(12.0, 5.0), (12.0, 19.0)]);
        }
        Icon::Pencil => {
            g.path(
                "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
            );
            g.path("m15 5 4 4");
        }
        Icon::Check => g.path("M20 6 9 17l-5-5"),
        Icon::Pause => {
            g.line(&[(9.0, 5.0), (9.0, 19.0)]);
            g.line(&[(15.0, 5.0), (15.0, 19.0)]);
        }
        Icon::Play => {
            g.line(&[(6.0, 3.0), (20.0, 12.0)]);
            g.line(&[(20.0, 12.0), (6.0, 21.0)]);
            g.line(&[(6.0, 21.0), (6.0, 3.0)]);
        }
        Icon::Maximize => {
            g.path("M8 3H5a2 2 0 0 0-2 2v3");
            g.path("M21 8V5a2 2 0 0 0-2-2h-3");
            g.path("M3 16v3a2 2 0 0 0 2 2h3");
            g.path("M16 21h3a2 2 0 0 0 2-2v-3");
        }
        Icon::Minimize => {
            g.path("M8 3v3a2 2 0 0 1-2 2H3");
            g.path("M21 8h-3a2 2 0 0 1-2-2V3");
            g.path("M3 16h3a2 2 0 0 1 2 2v3");
            g.path("M16 21v-3a2 2 0 0 1 2-2h3");
        }
        Icon::Volume => {
            g.path(
                "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z",
            );
            g.path("M16 9a5 5 0 0 1 0 6");
            g.path("M19.364 18.364a9 9 0 0 0 0-12.728");
        }
        Icon::VolumeX => {
            g.path(
                "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z",
            );
            g.line(&[(22.0, 9.0), (16.0, 15.0)]);
            g.line(&[(16.0, 9.0), (22.0, 15.0)]);
        }
        Icon::Next => {
            g.path("M6 4l10 8-10 8z");
            g.line(&[(20.0, 4.0), (20.0, 20.0)]);
        }
        Icon::Back10 => {
            g.path("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8");
            g.path("M3 3v5h5");
        }
        Icon::Fwd10 => {
            g.path("M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8");
            g.path("M21 3v5h-5");
        }
    }
}

/// Bolinha cheia: o "ponto" de um path (ex.: `h.01`) e as marcas da lista.
fn dot(p: &Painter, at: Pos2, st: Stroke) {
    p.circle_filled(at, (st.width * 0.6).max(0.6), st.color);
}

fn stroke_path(p: &Painter, d: &str, scale: f32, rect: Rect, st: Stroke) {
    for sub in path(d) {
        let pts: Vec<Pos2> = sub
            .iter()
            .map(|q| pos2(rect.left() + q.x * scale, rect.top() + q.y * scale))
            .collect();
        if pts.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
            eprintln!("icon path com NaN: {d}");
            continue;
        }
        // Em ícones pequenos, amostras próximas de uma curva não são pontos isolados.
        if crate::theme::is_twice_dark() && pts.len() > 2 {
            let mut curve = pts;
            curve.dedup_by(|a, b| a.distance(*b) < 0.35);
            if curve.len() >= 2 {
                p.add(eframe::egui::Shape::line(curve, st));
            }
            continue;
        }
        let mut start = 0;
        for i in 1..pts.len() {
            // Segmento quase nulo e o "ponto" do path (ex.: h.01), nao uma curva.
            if pts[i].distance(pts[i - 1]) < 0.15 {
                if i - start > 1 {
                    p.add(eframe::egui::Shape::line(pts[start..i].to_vec(), st));
                }
                dot(p, pts[i], st);
                start = i;
            }
        }
        if pts.len() - start > 1 {
            p.add(eframe::egui::Shape::line(pts[start..].to_vec(), st));
        }
    }
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Scan<'a> {
    fn skip(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i] as char;
            if c.is_whitespace() || c == ',' {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn at_end(&mut self) -> bool {
        self.skip();
        self.i >= self.b.len()
    }
    fn peek(&mut self) -> Option<char> {
        self.skip();
        self.b.get(self.i).map(|c| *c as char)
    }
    fn cmd(&mut self) -> Option<char> {
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.i += 1;
                Some(c)
            }
            _ => None,
        }
    }
    fn number(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
            self.i += 1;
        }
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
            self.i += 1;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            self.i += 1;
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
                self.i += 1;
            }
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            self.i += 1;
            if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
                self.i += 1;
            }
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
                self.i += 1;
            }
        }
        std::str::from_utf8(&self.b[start..self.i])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0)
    }
    fn flag(&mut self) -> bool {
        self.skip();
        match self.b.get(self.i) {
            Some(b'0') => {
                self.i += 1;
                false
            }
            Some(b'1') => {
                self.i += 1;
                true
            }
            _ => self.number() != 0.0,
        }
    }
    fn has_number(&mut self) -> bool {
        matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '-' || c == '+' || c == '.')
    }
}

/// Converte um path SVG (M/L/H/V/C/A/Z) em subpaths de pontos no viewBox 24.
fn path(d: &str) -> Vec<Vec<Pos2>> {
    let mut s = Scan {
        b: d.as_bytes(),
        i: 0,
    };
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut cmd: Option<char> = None;

    loop {
        if let Some(c) = s.cmd() {
            cmd = Some(c);
            if c == 'Z' || c == 'z' {
                if cur.len() > 1 {
                    cur.push(pos2(sx, sy));
                    out.push(std::mem::take(&mut cur));
                }
                x = sx;
                y = sy;
                continue;
            }
        }
        let Some(c) = cmd else { break };
        if s.at_end() || !s.has_number() {
            break;
        }

        match c {
            'M' | 'm' => {
                if cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'm' {
                    nx += x;
                    ny += y;
                }
                x = nx;
                y = ny;
                sx = x;
                sy = y;
                cur = vec![pos2(x, y)];
                cmd = Some(if c == 'm' { 'l' } else { 'L' });
            }
            'L' | 'l' => {
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'l' {
                    nx += x;
                    ny += y;
                }
                x = nx;
                y = ny;
                cur.push(pos2(x, y));
            }
            'H' | 'h' => {
                let mut nx = s.number();
                if c == 'h' {
                    nx += x;
                }
                x = nx;
                cur.push(pos2(x, y));
            }
            'V' | 'v' => {
                let mut ny = s.number();
                if c == 'v' {
                    ny += y;
                }
                y = ny;
                cur.push(pos2(x, y));
            }
            'C' | 'c' => {
                let (mut x1, mut y1) = (s.number(), s.number());
                let (mut x2, mut y2) = (s.number(), s.number());
                let (mut nx, mut ny) = (s.number(), s.number());
                if c == 'c' {
                    x1 += x;
                    y1 += y;
                    x2 += x;
                    y2 += y;
                    nx += x;
                    ny += y;
                }
                for k in 1..=16 {
                    let u = k as f32 / 16.0;
                    let a = (1.0 - u) * (1.0 - u) * (1.0 - u);
                    let b = 3.0 * (1.0 - u) * (1.0 - u) * u;
                    let cc = 3.0 * (1.0 - u) * u * u;
                    let e = u * u * u;
                    cur.push(pos2(
                        a * x + b * x1 + cc * x2 + e * nx,
                        a * y + b * y1 + cc * y2 + e * ny,
                    ));
                }
                x = nx;
                y = ny;
            }
            'A' | 'a' => {
                let rx = s.number();
                let ry = s.number();
                let rot = s.number();
                let large = s.flag();
                let sweep = s.flag();
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'a' {
                    nx += x;
                    ny += y;
                }
                cur.extend(arc(ArcSeg {
                    from: pos2(x, y),
                    to: pos2(nx, ny),
                    rx,
                    ry,
                    phi: rot.to_radians(),
                    large,
                    sweep,
                }));
                x = nx;
                y = ny;
            }
            _ => break,
        }
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

/// Um arco de caminho SVG: o ponto de onde ele sai, o ponto aonde chega, os raios do eixo, a
/// rotação desse eixo e as duas bandeiras que escolhem qual dos quatro arcos é.
struct ArcSeg {
    from: Pos2,
    to: Pos2,
    rx: f32,
    ry: f32,
    phi: f32,
    large: bool,
    sweep: bool,
}

fn arc(seg: ArcSeg) -> Vec<Pos2> {
    let ArcSeg {
        from,
        to,
        rx,
        ry,
        phi,
        large,
        sweep,
    } = seg;
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        return vec![to];
    }
    let (sin, cos) = phi.sin_cos();
    let dx = (from.x - to.x) / 2.0;
    let dy = (from.y - to.y) / 2.0;
    let x1 = cos * dx + sin * dy;
    let y1 = -sin * dx + cos * dy;
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let coef = if den == 0.0 {
        0.0
    } else {
        (num / den).sqrt() * if large != sweep { 1.0 } else { -1.0 }
    };
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let cx = cos * cx1 - sin * cy1 + (from.x + to.x) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (from.y + to.y) / 2.0;

    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let mut a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1 - cx1) / rx;
    let uy = (y1 - cy1) / ry;
    let vx = (-x1 - cx1) / rx;
    let vy = (-y1 - cy1) / ry;
    let theta = ang(1.0, 0.0, ux, uy);
    let mut delta = ang(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }

    let mut pts = Vec::with_capacity(25);
    for k in 1..=24 {
        let t = theta + delta * k as f32 / 24.0;
        let (st, ct) = t.sin_cos();
        pts.push(pos2(
            cx + rx * ct * cos - ry * st * sin,
            cy + rx * ct * sin + ry * st * cos,
        ));
    }
    pts
}

#[cfg(test)]
mod tests {

    /// Amostra da máscara no ponto `(x, y)` do viewBox 172 do SVG oficial.
    fn amostra(x: f32, y: f32) -> eframe::egui::Color32 {
        let img = anilist_mask();
        let px = ((x / ANILIST_BOX) * ANILIST_PX as f32) as usize;
        let py = ((y / ANILIST_BOX) * ANILIST_PX as f32) as usize;
        img.pixels[py * ANILIST_PX + px]
    }

    #[test]
    fn a_marca_do_anilist_preenche_a_letra_e_deixa_o_vazado() {
        // Perna esquerda do "A" e a ponta da faixa azul: cheias.
        assert!(amostra(32.0, 130.0).a() > 200, "perna do A");
        assert!(amostra(150.0, 120.0).a() > 200, "faixa");
        // Triângulo de dentro do "A": vazado.
        assert_eq!(amostra(67.8, 87.4).a(), 0, "o vazado do A");
        // Canto de fora: nada.
        assert_eq!(amostra(4.0, 4.0).a(), 0);
    }
    use super::*;

    #[test]
    fn parses_compact_numbers_and_arcs() {
        let p = path("M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z");
        assert_eq!(p.len(), 1);
        assert!(p[0].len() > 20);
        assert!((p[0][0].x - 17.5).abs() < 0.01);
        assert!((p[0][0].y - 19.0).abs() < 0.01);
    }

    #[test]
    fn parses_heart_with_cubic_and_compact_float() {
        let p = path(
            "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
        );
        assert_eq!(p.len(), 1);
        assert!(p[0].len() > 40);
    }

    #[test]
    fn parses_packed_arc_flags() {
        let p = path("M9 9.5a3 2.5 0 016 0c0 2-2 2-3 3.5");
        assert!(
            p.iter()
                .flatten()
                .all(|q| q.x.is_finite() && q.y.is_finite())
        );
        assert!(p.iter().flatten().all(|q| q.x > -2.0 && q.x < 26.0));
    }

    #[test]
    fn folder_stays_in_viewbox() {
        let p = path(
            "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
        );
        let pts: Vec<_> = p.iter().flatten().collect();
        let minx = pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
        let maxx = pts.iter().map(|q| q.x).fold(f32::MIN, f32::max);
        let miny = pts.iter().map(|q| q.y).fold(f32::MAX, f32::min);
        let maxy = pts.iter().map(|q| q.y).fold(f32::MIN, f32::max);
        println!("folder bounds: {minx} {maxx} {miny} {maxy}");
        assert!(minx > 1.0 && maxx < 23.0 && miny > 2.0 && maxy < 21.0);
    }
    #[test]
    fn arco_degenerado_devolve_so_o_destino() {
        let fim = pos2(10.0, 0.0);
        let seg = |rx, ry| ArcSeg {
            from: pos2(0.0, 0.0),
            to: fim,
            rx,
            ry,
            phi: 0.0,
            large: false,
            sweep: true,
        };
        assert_eq!(arc(seg(0.0, 5.0)), vec![fim]);
        assert_eq!(arc(seg(5.0, 0.0)), vec![fim]);
    }

    #[test]
    fn arco_valido_sai_do_ponto_inicial_e_chega_no_final() {
        // 24 amostras: o ponto de partida não entra (quem chama já está nele) e o final entra.
        let (inicio, fim) = (pos2(0.0, 0.0), pos2(10.0, 0.0));
        let pts = arc(ArcSeg {
            from: inicio,
            to: fim,
            rx: 5.0,
            ry: 5.0,
            phi: 0.0,
            large: false,
            sweep: true,
        });
        assert_eq!(pts.len(), 24);
        assert!(pts.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
        let primeiro = pts[0];
        let ultimo = *pts.last().unwrap();
        assert!(
            (primeiro.x - inicio.x).abs() < 1.0 && (primeiro.y - inicio.y).abs() < 1.0,
            "a primeira amostra fica colada no ponto de partida: {primeiro:?}"
        );
        assert!(
            (ultimo.x - fim.x).abs() < 1e-3 && (ultimo.y - fim.y).abs() < 1e-3,
            "a última amostra é o ponto pedido: {ultimo:?}"
        );
        // Semicírculo de raio 5 entre (0,0) e (10,0): o meio do arco fica a 5 px do eixo.
        assert!(pts.iter().any(|q| q.y.abs() > 4.9));
    }
}
