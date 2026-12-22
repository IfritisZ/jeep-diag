//! La barra flotante: lo que se puede hacer ahora, y nada más.

use rust_glass::prelude::*;

use super::look::{self, INK, Press};
use super::{Activity, JeepApp, Page};
use crate::live::{RPM, SPEED};
use crate::pids::number;
use crate::vehicle::MODULES;
use crate::worker::Command;

pub fn show(app: &mut JeepApp, ctx: &mut Context, area: Rect) {
    let explored = app.exploring.map_or("", |i| MODULES[i].name);
    let exploring = if app.seeking_odometer { format!("Buscando el odómetro en {explored}") } else { format!("Explorando {explored}") };
    let watching = format!("Mirando qué cambia en {explored}");
    let (mode, width) = match app.activity {
        Activity::Idle => ("quieto", 316.0),
        Activity::Reading { .. } => ("leyendo", 380.0),
        Activity::StartingLive => ("preparando", 280.0),
        Activity::Clearing { .. } => ("borrando", 340.0),
        Activity::BackingUp { .. } => ("copiando", 360.0),
        Activity::Configuring => ("opciones", 340.0),
        Activity::Live => ("en vivo", 496.0),
        Activity::Exploring { .. } => ("explorando", 408.0),
        Activity::Discovering { .. } => ("buscando", 408.0),
        Activity::Watching => ("mirando", ctx.measure(&watching, look::BODY, Weight::Medium).x + 138.0),
    };
    let width = ctx.animate(Id::new("ancho de la barra"), width, Tuning::new(0.28, 0.95)).min(area.width() - 24.0);
    let bar = Rect::from_center_size(vec2(area.center().x, area.max.y - 44.0), vec2(width, 56.0));
    Panel::new("acciones", bar).corner(17.0).padding(10.0).show(ctx, |ui| {
        let inside = ui.available();
        ui.row_in_rect(("modo", mode), inside, |ui| {
            ui.spacing = 10.0;
            match app.activity {
                Activity::Idle => {
                    if Press::new("Leer todo").icon(Icon::Search).primary().width(143.0).show(ui) {
                        app.read_all();
                    }
                    if Press::new("Grabar en vivo").icon(Icon::Flash).width(143.0).show(ui) {
                        app.page = Page::Live;
                        app.start_live();
                        ui.ctx.request_relayout();
                    }
                }
                Activity::Reading { name, step, total } => {
                    let text = if total > 1 { format!("Leyendo {name}, {} de {total}", step + 1) } else { format!("Leyendo {name}") };
                    advance(ui, &text, (step as f32 + 0.5) / total as f32, 356.0);
                }
                Activity::StartingLive => {
                    ui.spinner();
                    line(ui, "Viendo qué datos entrega…", 220.0);
                }
                Activity::Clearing { name } => {
                    ui.spinner();
                    line(ui, &format!("Borrando y volviendo a leer {name}"), 280.0);
                }
                Activity::BackingUp { bytes } => {
                    ui.spinner();
                    line(ui, &format!("Copiando el programa de la caja… {} KB", bytes / 1024), 232.0);
                    stop(app, ui);
                }
                Activity::Configuring => {
                    ui.spinner();
                    line(ui, "Opciones del auto…", 280.0);
                }
                Activity::Live => live_controls(app, ui),
                Activity::Exploring { done, total, .. } => {
                    advance(ui, &exploring, done as f32 / total.max(1) as f32, 280.0);
                    stop(app, ui);
                }
                Activity::Discovering { done, total, found } => {
                    let text = format!("Buscando computadores. Encontrados: {found}");
                    advance(ui, &text, done as f32 / total.max(1) as f32, 280.0);
                    stop(app, ui);
                }
                Activity::Watching => {
                    let width = ui.available_width() - 102.0;
                    line(ui, &watching, width);
                    stop(app, ui);
                }
            }
        });
    });
}

fn stop(app: &mut JeepApp, ui: &mut Ui) {
    if Press::new("Detener").width(92.0).show(ui) {
        app.send(Command::Stop);
    }
}

fn advance(ui: &mut Ui, text: &str, fraction: f32, width: f32) {
    ui.vertical(width, |ui| {
        ui.spacing = 6.0;
        ui.styled_text(text, TextStyle::new(13.0).weight(Weight::Medium), INK);
        look::progress(ui, fraction);
    });
}

fn line(ui: &mut Ui, text: &str, width: f32) {
    let layout = ui.layout_text(text, &TextStyle::new(look::BODY).weight(Weight::Medium));
    let r = ui.allocate(vec2(width, 36.0));
    ui.painter().text(vec2(r.min.x + 6.0, r.center().y - layout.size.y / 2.0), &layout, INK);
}

fn live_controls(app: &mut JeepApp, ui: &mut Ui) {
    let last = app.samples.back();
    let seconds = last.map_or(0, |s| s.seconds as u64);
    let value = |channel| last.and_then(|s| s.get(channel)).map_or("–".to_owned(), number);
    let text = format!("{}:{:02}   {} RPM   {} km/h", seconds / 60, seconds % 60, value(RPM), value(SPEED));
    let clock = ui.layout_text(&text, &TextStyle::new(look::BODY).weight(Weight::Medium));
    let r = ui.allocate(vec2(212.0, 36.0));
    let mut p = ui.painter();
    p.fill(Rect::from_center_size(vec2(r.min.x + 10.0, r.center().y), vec2(9.0, 9.0)), Corner::Capsule, look::CRITICAL);
    p.text(vec2(r.min.x + 24.0, r.center().y - clock.size.y / 2.0), &clock, INK);
    if Press::new("Marcar falla").icon(Icon::Warning).danger().width(142.0).show(ui) {
        app.mark_fault(ui.ctx);
    }
    stop(app, ui);
}
