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
    modal(ctx, Id::new("odometer"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, t!("What does the odometer show?", "¿Cuánto marca el odómetro?"));
        ui.space(2.0);
        look::note(ui, t!("The manufacturer does not publish where each car stores that number. Type what the dashboard says and the app looks for it in the car's data. It is done once: after that it reads it by itself.", "El fabricante no publica dónde guarda ese número cada auto. Escribe lo que dice el tablero y la app lo busca entre los datos del auto. Se hace una vez: después lo lee sola."));
        ui.space(8.0);
        let width = ui.available_width();
        let field = ui.add(TextEdit::new(&mut app.odometer_typed).hint(t!("Kilometres, for example 148,213", "Kilómetros, por ejemplo 148.213")).width(width));
        if std::mem::take(&mut app.odometer_focus) {
            ui.ctx.set_focus(Some(field.id));
        }
        let km = odometer::typed(&app.odometer_typed);
        if km.is_none() && !app.odometer_typed.trim().is_empty() {
            look::status_line(ui, Icon::Warning, look::WARNING, t!("It has to be a number between 1,000 and 1,500,000.", "Tiene que ser un número entre 1.000 y 1.500.000."), BODY);
        } else if app.is_simulated() {
            look::small(ui, &tf!("The simulator's dashboard shows {}.", "El tablero del simulador marca {}.", odometer::text(f64::from(sim::ODOMETER))));
        }
        ui.space(6.0);
        look::small(ui, t!("With the key ON and the car stopped. It can take several minutes, and it only reads.", "Con la llave en ON y el auto detenido. Puede tardar varios minutos, y solo lee."));
        ui.space(10.0);
        let half = (width - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new(t!("Cancel", "Cancelar")).width(half).show(ui) {
                app.odometer_open = false;
            }
            let entered = ui.ctx.input.take_key(rust_glass::input::Key::Enter);
            if Press::new(t!("Search", "Buscar")).primary().width(half).enabled(km.is_some()).show(ui) || (entered && km.is_some()) {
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
