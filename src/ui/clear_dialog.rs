//! The question before clearing codes.

use rust_glass::prelude::*;

use super::look::{self, BODY, INK, Press};
use super::OpenObdApp;
use crate::vehicle::{PCM, TCM};
use crate::worker::Command;

const WIDTH: f32 = 420.0;

pub fn show(app: &mut OpenObdApp, ctx: &mut Context) {
    let Some(module) = app.modules().get(app.clearing) else { return };
    let mut open = app.clear_open;
    let mut agreed = false;
    modal(ctx, Id::new("clear"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &tf!("Clear the codes in {} ({})?", "¿Borrar los códigos de {} ({})?", module.name, module.short));
        ui.space(4.0);
        if module == PCM {
            point(ui, Icon::Check, look::GOOD, t!("Turns off the check engine light. If the fault is still there, the light and the code come back.", "Apaga el check engine. Si la falla sigue ahí, la luz y el código vuelven."));
            point(ui, Icon::Info, look::ICE, t!("The engine restarts its internal checks and completes them as you drive.", "El motor parte de cero sus revisiones internas y las completa andando."));
        } else {
            point(ui, Icon::Info, look::ICE, t!("If the fault is still there, the code comes back.", "Si la falla sigue ahí, el código vuelve."));
        }
        if module == TCM {
            point(ui, Icon::Warning, look::WARNING, t!("They are the clue to why the gearbox fails. Better to clear them after repairing it.", "Son la pista de por qué falla la caja. Conviene borrarlos después de repararla."));
        }
        point(ui, Icon::Check, look::GOOD, t!("A report with everything there is gets saved first.", "Antes se guarda un informe con todo lo que hay."));
        ui.space(6.0);
        look::text(ui, t!("Leave the key ON and the engine off.", "Deja la llave en ON y el motor apagado."), BODY, Weight::Semibold, INK);
        ui.space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new(t!("Cancel", "Cancelar")).width(half).show(ui) {
                app.clear_open = false;
            }
            if Press::new(t!("Clear codes", "Borrar códigos")).danger().width(half).show(ui) {
                app.clear_open = false;
                agreed = true;
            }
        });
    });
    // Escape closes it from inside.
    app.clear_open &= open;
    if agreed {
        app.send(Command::Clear(module));
    }
}

fn point(ui: &mut Ui, icon: Icon, color: Color, text: &str) {
    look::status_line(ui, icon, color, text, BODY);
    ui.space(2.0);
}
