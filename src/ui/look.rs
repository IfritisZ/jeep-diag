//! Aspecto común: colores, tamaños de letra y los pocos controles propios.
//!
//! Una sola familia de azules, del papel de plano a los paneles. El celeste marca
//! lo que se puede apretar o está elegido; rojo, ámbar y verde solo dicen estados,
//! y siempre con palabras al lado.

use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use crate::checks::Level;

pub const BACKDROP_TOP: Color = Color::hex(0x0E2540);
pub const BACKDROP_BOTTOM: Color = Color::hex(0x071425);
pub const SURFACE: Color = Color::hex(0x0A192A);
pub const RAISED: Color = Color::hex(0x11263B);
pub const SELECTED: Color = Color::hex(0x1B3A58);
pub const HAIRLINE: Color = Color::hex(0x9CD0FF).alpha(0.11);

pub const INK: Color = Color::hex(0xEAF3FC);
pub const SOFT: Color = Color::hex(0xA6BACD);
pub const FAINT: Color = Color::hex(0x7F96AC);

pub const ICE: Color = Color::hex(0x9CD0FF);
pub const ON_ICE: Color = Color::hex(0x062038);
pub const CURVE: Color = Color::hex(0x5BA9F5);
pub const CRITICAL: Color = Color::hex(0xFF7768);
pub const WARNING: Color = Color::hex(0xFFC45C);
pub const GOOD: Color = Color::hex(0x5FD39A);

/// Cuatro tamaños bastan para toda la app.
pub const SMALL: f32 = 12.0;
pub const BODY: f32 = 13.5;
pub const HEAD: f32 = 16.0;
pub const TITLE: f32 = 22.0;

pub const RADIUS: f32 = 10.0;

pub fn level_color(level: Level) -> Color {
    match level {
        Level::Good => GOOD,
        Level::Watch => WARNING,
        Level::Bad => CRITICAL,
    }
}

pub fn level_icon(level: Level) -> Icon {
    if level == Level::Good { Icon::Check } else { Icon::Warning }
}

/// Texto con salto de línea al ancho disponible.
pub fn text(ui: &mut Ui, content: &str, size: f32, weight: Weight, color: Color) {
    let width = ui.available_width();
    ui.styled_text(content, TextStyle::new(size).weight(weight).wrap(width), color);
}

pub fn title(ui: &mut Ui, content: &str) {
    text(ui, content, TITLE, Weight::Semibold, INK);
}

pub fn heading(ui: &mut Ui, content: &str) {
    text(ui, content, HEAD, Weight::Semibold, INK);
}

pub fn note(ui: &mut Ui, content: &str) {
    text(ui, content, BODY, Weight::Regular, SOFT);
}

pub fn small(ui: &mut Ui, content: &str) {
    text(ui, content, SMALL, Weight::Regular, SOFT);
}

/// Título de un grupo, con más aire arriba que abajo.
pub fn section(ui: &mut Ui, content: &str) {
    ui.space(14.0);
    text(ui, content, BODY, Weight::Semibold, INK);
}

/// Nombre a la izquierda y valor a la derecha.
pub fn row(ui: &mut Ui, label: &str, value: &str) {
    row_colored(ui, label, value, INK);
}

pub fn row_colored(ui: &mut Ui, label: &str, value: &str, color: Color) {
    let gap = std::mem::replace(&mut ui.spacing, 0.0);
    let width = ui.available_width();
    let value = ui.layout_text(value, &TextStyle::new(BODY).weight(Weight::Medium).wrap(width * 0.62));
    let label = ui.layout_text(label, &TextStyle::new(BODY).wrap((width - value.size.x - 14.0).max(60.0)));
    let r = ui.allocate(vec2(width, value.size.y.max(label.size.y) + 9.0));
    ui.spacing = gap;
    let mut p = ui.painter();
    p.text(r.min + vec2(0.0, 4.0), &label, SOFT);
    p.text(vec2(r.max.x - value.size.x, r.min.y + 4.0), &value, color);
    p.fill(rect(r.min.x, r.max.y - 1.0, width, 1.0), 0.0, HAIRLINE.fade(0.6));
}

/// Una línea con ícono de estado delante.
pub fn status_line(ui: &mut Ui, icon: Icon, color: Color, content: &str, size: f32) {
    let width = ui.available_width();
    let weight = if size > BODY { Weight::Semibold } else { Weight::Regular };
    let layout = ui.layout_text(content, &TextStyle::new(size).weight(weight).wrap(width - size - 12.0));
    let r = ui.allocate(vec2(width, layout.size.y.max(size + 2.0)));
    let first_line = r.min.y + size * 0.62;
    let mut p = ui.painter();
    p.icon(vec2(r.min.x + size * 0.55, first_line), size * 1.1, icon, color);
    p.text(vec2(r.min.x + size + 10.0, r.min.y), &layout, INK);
}

/// Dónde parte el contenido de una columna, bajo los botones de la ventana si los hay.
pub fn headroom(top: f32) -> f32 {
    if top > 0.0 { top + 8.0 } else { 18.0 }
}

pub fn panel(ui: &mut Ui, area: Rect) {
    ui.painter().fill(area, 0.0, SURFACE);
}

pub fn well(ui: &mut Ui, area: Rect) {
    let mut p = ui.painter();
    p.fill(area, RADIUS, SURFACE);
    p.stroke(area, RADIUS, 1.0, HAIRLINE);
}

/// Vidrio que difumina lo de atrás, sin brillos en el borde.
pub fn sober(glass: Material, tint: f32) -> Material {
    Material {
        inner_glow: 0.0,
        light_spill: 0.0,
        rim: glass.rim * 0.4,
        rim_base: glass.rim_base * 0.5,
        ..glass.tinted(RAISED.alpha(tint))
    }
}

/// Un grupo dentro de una página. No se usan unos dentro de otros.
pub fn card<R>(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    framed(ui, id, 18.0, well, f)
}

/// Un grupo dentro de un panel, un poco más claro que él.
pub fn raised<R>(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    framed(ui, id, 14.0, |ui, area| ui.painter().fill(area, RADIUS, RAISED), f)
}

fn framed<R>(ui: &mut Ui, id: &str, pad: f32, paint: fn(&mut Ui, Rect), f: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.make_id(id);
    let origin = ui.next_pos();
    let width = ui.available_width();
    // El alto se conoce recién al terminar de armarlo: se usa el del cuadro anterior.
    let known: f32 = ui.ctx.get(id);
    if known > 0.0 {
        paint(ui, rect(origin.x, origin.y, width, known));
    }
    let inside = rect(origin.x + pad, origin.y + pad, width - 2.0 * pad, 4000.0);
    let (result, size) = ui.in_rect_sized(id, inside, f);
    let height = size.y + 2.0 * pad;
    if (height - known).abs() > 0.5 {
        ui.ctx.set(id, height);
        ui.ctx.request_relayout();
    }
    ui.allocate(vec2(width, height));
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Normal,
    Danger,
}

/// Un botón. `show` contesta si se apretó.
pub struct Press<'a> {
    label: &'a str,
    icon: Option<Icon>,
    kind: Kind,
    width: Option<f32>,
    enabled: bool,
    small: bool,
}

impl<'a> Press<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label, icon: None, kind: Kind::Normal, width: None, enabled: true, small: false }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn show(self, ui: &mut Ui) -> bool {
        const QUICK: Tuning = Tuning::new(0.16, 1.0);
        let (height, size, pad) = if self.small { (28.0, 12.5, 11.0) } else { (36.0, BODY, 16.0) };
        let label = ui.layout_text(self.label, &TextStyle::new(size).weight(Weight::Semibold));
        let lead = if self.icon.is_some() { size + 9.0 } else { 0.0 };
        let content = label.size.x + lead;
        let r = ui.allocate(vec2(self.width.unwrap_or(content + 2.0 * pad), height));
        let id = ui.next_id();
        let before = ui.enabled;
        ui.enabled &= self.enabled;
        let response = ui.interact(id, r, Sense::Click);
        if let Some(node) = ui.access(id, Role::Button, r) {
            node.label(self.label);
        }
        if ui.enabled {
            ui.ctx.focusable(id);
            if response.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
        }
        let hover = ui.ctx.animate_bool(id.with("encima"), response.hovered, QUICK);
        let press = ui.ctx.animate_bool(id.with("apretado"), response.held && response.hovered, QUICK);
        let scale = 1.0 - 0.03 * press;
        let face = Rect::from_center_size(r.center(), r.size() * scale);
        let (fill, ink) = match self.kind {
            Kind::Primary => (ICE.lerp(Color::WHITE, 0.35 * hover), ON_ICE),
            Kind::Normal => (SELECTED.lerp(Color::hex(0x28506F), 0.7 * hover), INK),
            Kind::Danger => (CRITICAL.lerp(Color::WHITE, 0.22 * hover), Color::hex(0x35090A)),
        };
        let mut p = ui.painter();
        p.fill(face, height * 0.28 * scale, fill);
        let left = r.center().x - content * scale / 2.0;
        if let Some(icon) = self.icon {
            p.icon(vec2(left + size * 0.55 * scale, r.center().y), size * 1.15 * scale, icon, ink);
        }
        let middle = left + (lead + label.size.x / 2.0) * scale;
        p.text_centered(Rect::from_center_size(vec2(middle, r.center().y), label.size), &label, ink, scale);
        ui.focus_ring(id, face, height * 0.28);
        ui.enabled = before;
        response.clicked && self.enabled
    }
}

/// Pestañas: una franja con el elegido marcado, que se desliza al cambiar.
pub fn tabs(ui: &mut Ui, id: &str, chosen: &mut usize, labels: &[&str]) {
    const HEIGHT: f32 = 32.0;
    let id = ui.make_id(id);
    let track = ui.allocate(vec2(ui.available_width(), HEIGHT));
    let width = track.width() / labels.len() as f32;
    ui.painter().fill(track, 9.0, RAISED);
    ui.painter().stroke(track, 9.0, 1.0, HAIRLINE.fade(0.8));
    let at = ui.ctx.animate(id, *chosen as f32, Tuning::new(0.22, 0.95));
    let thumb = rect(track.min.x + at * width, track.min.y, width, HEIGHT).shrink(3.0);
    ui.painter().fill(thumb, 6.5, SELECTED);
    for (i, label) in labels.iter().enumerate() {
        let r = rect(track.min.x + i as f32 * width, track.min.y, width, HEIGHT);
        let tab = id.with(i);
        let response = ui.interact(tab, r, Sense::Press);
        if let Some(node) = ui.access(tab, Role::Tab, r) {
            node.label(*label).selected(*chosen == i);
        }
        ui.ctx.focusable(tab);
        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if response.clicked && *chosen != i {
            *chosen = i;
            ui.ctx.request_relayout();
        }
        let active = *chosen == i;
        let weight = if active { Weight::Semibold } else { Weight::Medium };
        let layout = ui.layout_text(label, &TextStyle::new(13.0).weight(weight));
        let ink = if active || response.hovered { INK } else { SOFT };
        ui.painter().text_centered(r, &layout, ink, 1.0);
        ui.focus_ring(tab, r.shrink(3.0), 6.5);
    }
}

/// Barra de avance.
pub fn progress(ui: &mut Ui, fraction: f32) {
    let id = ui.next_id();
    let r = ui.allocate(vec2(ui.available_width(), 6.0));
    let shown = ui.ctx.animate(id, fraction.clamp(0.0, 1.0), Tuning::new(0.3, 1.0));
    let mut p = ui.painter();
    p.fill(r, Corner::Capsule, SELECTED);
    let width = (r.width() * shown).max(6.0);
    p.fill(rect(r.min.x, r.min.y, width, 6.0), Corner::Capsule, ICE);
}

/// Una fila que se puede apretar. Devuelve su lugar, si está el mouse encima y si se apretó.
pub fn press_row(ui: &mut Ui, height: f32, active: bool, label: &str) -> (Rect, bool, bool) {
    let r = ui.allocate_response(vec2(ui.available_width(), height), Sense::Press);
    if let Some(node) = ui.access(r.id, Role::Button, r.rect) {
        node.label(label).selected(active);
    }
    ui.ctx.focusable(r.id);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if active || r.hovered {
        ui.painter().fill(r.rect, 8.0, if active { SELECTED } else { RAISED });
    }
    ui.focus_ring(r.id, r.rect, 8.0);
    (r.rect, r.hovered, r.clicked)
}
