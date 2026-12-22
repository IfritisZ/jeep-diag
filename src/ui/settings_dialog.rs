//! La pregunta antes de cambiar una opción del auto.

use rust_glass::prelude::*;

use super::JeepApp;
use super::look::{self, BODY, INK, Press};
use crate::settings::{Proof, SETTINGS};

const WIDTH: f32 = 440.0;

pub fn show(app: &mut JeepApp, ctx: &mut Context) {
    let (index, on) = app.setting_wanted;
    let setting = &SETTINGS[index];
    let mut open = app.setting_open;
    let mut agreed = false;
    modal(ctx, Id::new("opcion"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &format!("{}: {}", setting.name, setting.state(on)));
        look::small(ui, &format!("Ahora: {}.", setting.state(!on)));
        ui.space(4.0);
        point(ui, Icon::Info, look::ICE, setting.what);
        match setting.proof {
            Proof::Works => point(ui, Icon::Check, look::GOOD, "Ya se probó en un Wrangler JK 2012 y funcionó."),
            Proof::NoEffect => {}
            Proof::Untried => point(ui, Icon::Warning, look::WARNING, "Está publicada para otros Chrysler y todavía no se ha cambiado en un Jeep con esta app. Si «Ahora» no calza con tu auto, no la cambies."),
        }
        point(ui, Icon::Check, look::GOOD, "Escribe un solo dato en la central (TIPM), comprueba cómo quedó y se puede deshacer aquí mismo.");
        point(ui, Icon::Info, look::ICE, "Después prueba luces, intermitentes y limpiaparabrisas antes de manejar.");
        ui.space(6.0);
        look::text(ui, "Llave en ON, motor y luces apagados. No desenchufes nada.", BODY, Weight::Semibold, INK);
        ui.space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new("Cancelar").width(half).show(ui) {
                app.setting_open = false;
            }
            if Press::new("Cambiar").primary().width(half).show(ui) {
                app.setting_open = false;
                agreed = true;
            }
        });
    });
    // Escape la cierra desde adentro.
    app.setting_open &= open;
    if agreed {
        app.configure(Some((setting, on)));
    }
}

fn point(ui: &mut Ui, icon: Icon, color: Color, text: &str) {
    look::status_line(ui, icon, color, text, BODY);
    ui.space(2.0);
}
