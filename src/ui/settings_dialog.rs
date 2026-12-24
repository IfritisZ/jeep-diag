//! The question before changing one of the car's options.

use rust_glass::prelude::*;

use super::OpenObdApp;
use super::look::{self, BODY, INK, Press};
use crate::settings::Proof;
use crate::worker::Choice;

const WIDTH: f32 = 440.0;

pub fn show(app: &mut OpenObdApp, ctx: &mut Context) {
    let (choice, on) = app.setting_wanted.clone();
    let mut open = app.setting_open;
    let mut agreed = false;
    modal(ctx, Id::new("opcion"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &format!("{}: {}", choice.name(), choice.state(on)));
        ui.space(4.0);
        match &choice {
            Choice::Known(setting) => {
                look::small(ui, &format!("Ahora: {}.", setting.state(!on)));
                point(ui, Icon::Info, look::ICE, setting.what);
                match setting.proof {
                    Proof::Works => point(ui, Icon::Check, look::GOOD, "Ya se probó en un Wrangler JK 2012 y funcionó."),
                    Proof::NoEffect => {}
                    Proof::Untried => point(ui, Icon::Warning, look::WARNING, "Está publicada para otros Chrysler y todavía no se ha cambiado en un Jeep con esta app. Si «Ahora» no calza con tu auto, no la cambies."),
                }
            }
            Choice::Learned(option) => {
                let (from, to) = if on { (option.before, option.after) } else { (option.after, option.before) };
                look::small(ui, &format!("{}, bloque {:02X}, dato {}: {from:02X} → {to:02X}.", option.module, option.block, option.byte + 1));
                point(ui, Icon::Info, look::ICE, "La aprendió la app en este auto. Solo pone un valor que ya tuvo.");
            }
        }
        point(ui, Icon::Check, look::GOOD, "Escribe un solo dato, comprueba cómo quedó y se puede deshacer aquí mismo.");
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
    // Escape closes it from inside.
    app.setting_open &= open;
    if agreed {
        app.configure(Some((choice, on)));
    }
}

fn point(ui: &mut Ui, icon: Icon, color: Color, text: &str) {
    look::status_line(ui, icon, color, text, BODY);
    ui.space(2.0);
}
