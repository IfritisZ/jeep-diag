//! Dibuja el ícono de la app: `cargo run --example icono -- icono.png`

use std::fs::File;

use jeep_diag::shape::{Body, CENTER, Camera, Doors, Shape, View};
use rust_glass::headless::Headless;
use jeep_diag::raster::{Canvas, outline};
use rust_glass::{App, Color, Context, FrameInfo, Rect, rect, vec2};

const SIDE: u32 = 1024;

struct Icon;

impl App for Icon {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        // Los márgenes y la esquina son los de los íconos de macOS.
        let tile = rect(100.0, 100.0, 824.0, 824.0);
        let jeep = Shape::new(Body::Wrangler(Doors::Two));
        let view = View { yaw: -0.98, pitch: 0.16, zoom: 1.0 };
        let camera = Camera::new(view, CENTER, tile, jeep.wheelbase);
        let canvas = Canvas::render(&camera, tile, 2.0, &jeep.faces);
        let (width, height, pixels) = canvas.image();
        let shaded = ctx.add_image(width, height, pixels);
        let mut p = ctx.background();
        p.gradient(tile, 0.0, Color::hex(0x17406E), Color::hex(0x081425), vec2(0.2, 1.0));
        for i in 1..12 {
            let at = 100.0 + i as f32 * 824.0 / 12.0;
            p.line(vec2(at, 104.0), vec2(at, 920.0), 1.5, Color::white(0.05));
            p.line(vec2(104.0, at), vec2(920.0, at), 1.5, Color::white(0.05));
        }
        let gearbox = jeep.part(jeep_diag::vehicle::TCM).map(|part| part.segments.as_slice()).unwrap_or_default();
        let whole = Rect { min: vec2(0.0, 0.0), max: vec2(1.0, 1.0) };
        p.image(tile, 0.0, shaded, whole, Color::WHITE);
        let mut lines = Vec::new();
        let edges = jeep.drums.iter().flat_map(|d| outline(&camera, d)).collect::<Vec<_>>();
        for s in jeep.body.iter().chain(&edges).filter(|s| s.weight >= 0.7) {
            canvas.trace(&camera, s, &mut lines);
        }
        for t in lines.iter().filter(|t| t.visible) {
            p.line(t.from, t.to, 4.0, Color::hex(0xCDE8FF).alpha(1.0 - 0.4 * t.depth));
        }
        for s in gearbox {
            p.line(camera.project(s.from).0, camera.project(s.to).0, 5.0, Color::hex(0xFF7768));
        }
    }
}

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("indica el archivo")?;
    let mut host = Headless::new(SIDE, SIDE, 1.0)?;
    host.ctx.clear_color = Color::rgba(0.0, 0.0, 0.0, 0.0);
    host.settle(&mut Icon, 0.5);
    let mut pixels = host.pixels();
    // Fuera de la placa redondeada el ícono es transparente.
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % SIDE) as f32 + 0.5, (i as u32 / SIDE) as f32 + 0.5);
        let corner = |v: f32| ((v - 512.0).abs() - (412.0 - 185.0)).max(0.0);
        let outside = corner(x).hypot(corner(y)) - 185.0;
        pixel[3] = ((0.5 - outside).clamp(0.0, 1.0) * 255.0) as u8;
    }
    let file = File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(file, SIDE, SIDE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&pixels).map_err(|e| e.to_string())
}
