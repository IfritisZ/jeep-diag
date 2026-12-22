//! La pregunta antes de instalar una versión nueva.

use rust_glass::context::HostCommand;
use rust_glass::prelude::*;

use super::look::{self, BODY, Press};
use super::{JeepApp, Link, Update};
use crate::update;

const WIDTH: f32 = 420.0;

/// Lo que avisa el hilo que busca y descarga.
pub enum Event {
    Found(update::Release),
    Installed(Result<std::path::PathBuf, String>),
}

impl JeepApp {
    /// En segundo plano. Si no hay internet, no molesta: se intenta la próxima vez.
    pub(super) fn look_for_updates(&self, ctx: &Context) {
        self.in_background(ctx, || update::check().ok().flatten().map(Event::Found));
    }

    fn in_background(&self, ctx: &Context, job: impl FnOnce() -> Option<Event> + Send + 'static) {
        let (waker, notify) = (ctx.waker(), self.update_notify.clone());
        std::thread::spawn(move || {
            if let Some(event) = job()
                && notify.send(event).is_ok()
                && let Some(waker) = &waker
            {
                waker.wake();
            }
        });
    }

    pub(super) fn receive_updates(&mut self, ctx: &mut Context) {
        while let Ok(event) = self.update_events.try_recv() {
            match event {
                Event::Found(release) => self.update = Update::Ready(release),
                Event::Installed(Err(why)) => {
                    self.update = Update::None;
                    self.fail(why);
                    // Se vuelve a ofrecer.
                    self.look_for_updates(ctx);
                }
                Event::Installed(Ok(path)) => {
                    self.update = Update::None;
                    // Si mientras tanto conectaron el auto, no se corta.
                    if matches!(self.link, Link::Off) && update::launch(&path).is_ok() {
                        ctx.host_commands.push(HostCommand::Close);
                    } else {
                        ctx.toast(Some(Icon::Check), "Versión nueva instalada. Se usará cuando vuelvas a abrir la app.");
                    }
                }
            }
        }
    }
}

pub fn show(app: &mut JeepApp, ctx: &mut Context) {
    let Update::Ready(release) = app.update.clone() else { return };
    let mut open = app.update_open;
    let mut agreed = false;
    modal(ctx, Id::new("version nueva"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &format!("Jeep Diag {}", release.version));
        look::small(ui, &format!("Tienes la {}.", update::Version::current()));
        ui.space(4.0);
        for note in &release.notes {
            look::status_line(ui, Icon::Check, look::GOOD, note, BODY);
            ui.space(2.0);
        }
        look::note(ui, "La app se cierra y se abre sola con la versión nueva. La de ahora queda guardada al lado, como «(anterior)».");
        ui.space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new("Ahora no").width(half).show(ui) {
                app.update_open = false;
            }
            if Press::new("Actualizar").primary().width(half).show(ui) {
                app.update_open = false;
                agreed = true;
            }
        });
    });
    // Escape la cierra desde adentro.
    app.update_open &= open;
    if agreed && matches!(app.link, Link::Off) {
        app.update = Update::Installing;
        app.in_background(ctx, move || Some(Event::Installed(update::install(&release))));
    }
}
