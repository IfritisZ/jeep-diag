//! El recuadro de datos del plano: qué auto es y con qué se está leyendo.

use rust_glass::context::Cursor;
use rust_glass::prelude::*;

use super::look::{self, BODY, FAINT, ICE, INK, SOFT};
use super::{JeepApp, Link};
use crate::car::{Car, Fact};

const LINE: f32 = 43.0;
/// Cada línea, con lo que ocupa del ancho cada dato.
const LAYOUT: [&[(Fact, f32)]; 3] = [
    &[(Fact::Model, 0.46), (Fact::Year, 0.20), (Fact::Engine, 0.34)],
    &[(Fact::Vin, 0.46), (Fact::Odometer, 0.54)],
    &[(Fact::Adapter, 0.46), (Fact::Gateway, 0.27), (Fact::File, 0.27)],
];
const HEIGHT: f32 = LINE * LAYOUT.len() as f32;

fn top(app: &JeepApp) -> f32 {
    if app.top > 0.0 { app.top + 12.0 } else { 16.0 }
}

/// Hasta dónde baja, para que nada quede debajo.
pub fn bottom(app: &JeepApp) -> f32 {
    top(app) + HEIGHT
}

/// Con una pieza elegida se aparta, para dejar verla.
pub fn is_shown(app: &JeepApp) -> bool {
    app.is_connected() && app.selected.is_none()
}

pub fn show(app: &mut JeepApp, ui: &mut Ui, area: Rect) {
    let Link::On { adapter, .. } = &app.link else { return };
    if !is_shown(app) {
        return;
    }
    let car = Car { family: app.family, vin: app.vin.as_deref(), adapter, odometer: app.odometer, known: &app.known };
    let values = LAYOUT.map(|line| line.iter().map(|(fact, _)| car.get(*fact)).collect::<Vec<_>>());
    let block = rect(area.min.x + 16.0, area.min.y + top(app), area.width() - 32.0, HEIGHT);
    let ink = ICE.alpha(0.24);
    let mut p = ui.painter();
    p.fill(block, 3.0, look::BACKDROP_BOTTOM.alpha(0.62));
    p.stroke(block, 3.0, 1.0, ink);
    for (i, (line, values)) in LAYOUT.iter().zip(values).enumerate() {
        let y = block.min.y + i as f32 * LINE;
        if i > 0 {
            ui.painter().fill(rect(block.min.x, y, block.width(), 1.0), 0.0, ink);
        }
        let mut x = block.min.x;
        for ((fact, share), value) in line.iter().zip(values) {
            let place = rect(x, y, block.width() * share, LINE);
            if x > block.min.x {
                ui.painter().fill(rect(x, y, 1.0, LINE), 0.0, ink);
            }
            x += place.width();
            cell(app, ui, place, *fact, value);
        }
    }
}

fn cell(app: &mut JeepApp, ui: &mut Ui, place: Rect, fact: Fact, value: Option<String>) {
    // El chasis se copia para pedir repuestos; el odómetro hay que ubicarlo una vez.
    let action = match (fact, &value) {
        (Fact::Vin, Some(_)) => Some("Copiar"),
        (Fact::Odometer, None) if app.vin_asked => Some("Buscarlo"),
        _ => None,
    };
    let waiting = !app.vin_asked && value.is_none();
    let unknown = match fact {
        _ if waiting => "…",
        Fact::Vin => "no se pudo leer",
        Fact::Odometer => "sin ubicar",
        _ => "sin reconocer",
    };
    let known = value.is_some();
    let mut style = TextStyle::new(BODY).weight(if known { Weight::Medium } else { Weight::Regular });
    if fact == Fact::Vin && known {
        style = style.mono();
    }
    let label = ui.layout_text(fact.label(), &TextStyle::new(11.5));
    let text = ui.layout_text(value.as_deref().unwrap_or(unknown), &style);
    let before = ui.clip;
    ui.clip = before.intersect(place.shrink2(vec2(4.0, 0.0)));
    let mut p = ui.painter();
    p.text(place.min + vec2(12.0, 6.0), &label, FAINT);
    p.text(place.min + vec2(12.0, 20.0), &text, if known { INK } else { SOFT });
    ui.clip = before;

    let Some(action) = action else { return };
    let ready = fact == Fact::Vin || app.is_idle();
    let id = ui.make_id(("recuadro", action));
    let response = ui.interact(id, place, Sense::Click);
    if let Some(node) = ui.access(id, rust_glass::accessibility::Role::Button, place) {
        node.label(action);
    }
    ui.ctx.focusable(id);
    let hovered = response.hovered && ready;
    if hovered {
        ui.ctx.cursor = Cursor::Pointer;
        ui.painter().fill(place.shrink(1.0), 2.0, ICE.alpha(0.07));
    }
    // Copiar se ofrece al pasar el mouse; buscar está siempre, porque falta hacerlo.
    if ready && (hovered || fact == Fact::Odometer) {
        let action = ui.layout_text(action, &TextStyle::new(look::SMALL).weight(Weight::Semibold));
        let at = match fact {
            Fact::Vin => vec2(place.max.x - action.size.x - 12.0, place.min.y + 5.0),
            _ => vec2(place.min.x + 12.0 + text.size.x + 14.0, place.min.y + 21.0),
        };
        ui.painter().text(at, &action, if hovered { INK } else { ICE });
    }
    ui.focus_ring(id, place.shrink(1.0), 2.0);
    if response.clicked && ready {
        match value {
            Some(value) => {
                ui.ctx.copy_text(value);
                ui.ctx.toast(Some(Icon::Check), "Número de chasis copiado");
            }
            None => app.ask_odometer(),
        }
    }
}
