//! La pregunta antes de cambiar la opción de focos LED.

use rust_glass::prelude::*;

use super::JeepApp;
use super::look::{self, BODY, INK, Press};
use crate::lights::Beam;

const WIDTH: f32 = 440.0;

pub fn show(app: &mut JeepApp, ctx: &mut Context) {
    let (beam, on) = app.led_wanted;
    let mut open = app.led_open;
    let mut agreed = false;
    modal(ctx, Id::new("focos"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &format!("{} para {}?", if on { "¿Activar LED" } else { "¿Volver a halógeno" }, beam.name()));
        ui.space(4.0);
        if beam == Beam::Low {
            point(ui, Icon::Info, look::ICE, "Escribe en la central del auto (TIPM). Ya funcionó en un Wrangler JK 2012.");
        } else {
            point(ui, Icon::Warning, look::WARNING, "Escribe en la central del auto (TIPM). En un Wrangler JK 2012 se guardó bien, pero no quitó el aviso de las altas.");
            if on {
                point(ui, Icon::Warning, look::WARNING, "En otros Chrysler, con las altas quedan prendidas también las bajas. Si los focos se calientan mucho o algo se ve raro, vuelve a halógeno.");
            }
        }
        point(ui, Icon::Check, look::GOOD, "Cambia un solo dato, comprueba cómo quedó, y con este mismo botón se puede deshacer.");
        point(ui, Icon::Check, look::GOOD, "La configuración de este auto ya quedó guardada.");
        point(ui, Icon::Info, look::ICE, "Después prueba las luces bajas, altas, intermitentes y limpiaparabrisas antes de manejar.");
        ui.space(6.0);
        look::text(ui, "Llave en ON, motor y luces apagados. No desenchufes nada.", BODY, Weight::Semibold, INK);
        ui.space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new("Cancelar").width(half).show(ui) {
                app.led_open = false;
            }
            if Press::new(if on { "Activar" } else { "Volver" }).primary().width(half).show(ui) {
                app.led_open = false;
                agreed = true;
            }
        });
    });
    // Escape la cierra desde adentro.
    app.led_open &= open;
    if agreed {
        app.configure_lights(Some((beam, on)));
    }
}

fn point(ui: &mut Ui, icon: Icon, color: Color, text: &str) {
    look::status_line(ui, icon, color, text, BODY);
    ui.space(2.0);
}
