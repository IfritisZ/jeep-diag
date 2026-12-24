//! Asks what the dashboard shows, to find where the car stores its odometer.

use rust_glass::prelude::*;

use super::OpenObdApp;
use super::look::{self, BODY, Press};
use crate::odometer;
use crate::sim;

const WIDTH: f32 = 420.0;

pub fn show(app: &mut OpenObdApp, ctx: &mut Context) {
    let mut open = app.odometer_open;
    let mut sought = None;
    modal(ctx, Id::new("odometro"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, "¿Cuánto marca el odómetro?");
        ui.space(2.0);
        look::note(ui, "El fabricante no publica dónde guarda ese número cada auto. Escribe lo que dice el tablero y la app lo busca entre los datos del auto. Se hace una vez: después lo lee sola.");
        ui.space(8.0);
        let width = ui.available_width();
        let field = ui.add(TextEdit::new(&mut app.odometer_typed).hint("Kilómetros, por ejemplo 148.213").width(width));
        if std::mem::take(&mut app.odometer_focus) {
            ui.ctx.set_focus(Some(field.id));
        }
        let km = odometer::typed(&app.odometer_typed);
        if km.is_none() && !app.odometer_typed.trim().is_empty() {
            look::status_line(ui, Icon::Warning, look::WARNING, "Tiene que ser un número entre 1.000 y 1.500.000.", BODY);
        } else if app.is_simulated() {
            look::small(ui, &format!("El tablero del simulador marca {}.", odometer::text(f64::from(sim::ODOMETER))));
        }
        ui.space(6.0);
        look::small(ui, "Con la llave en ON y el auto detenido. Puede tardar varios minutos, y solo lee.");
        ui.space(10.0);
        let half = (width - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new("Cancelar").width(half).show(ui) {
                app.odometer_open = false;
            }
            let entered = ui.ctx.input.take_key(rust_glass::input::Key::Enter);
            if Press::new("Buscar").primary().width(half).enabled(km.is_some()).show(ui) || (entered && km.is_some()) {
                app.odometer_open = false;
                sought = km;
            }
        });
    });
    app.odometer_open &= open;
    if let Some(km) = sought {
        app.find_odometer(km);
    }
}
