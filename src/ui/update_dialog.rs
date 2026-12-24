//! The question before installing a new version.

use rust_glass::context::HostCommand;
use rust_glass::prelude::*;

use super::look::{self, BODY, Press};
use super::{OpenObdApp, Link, Update};
use crate::update;

const WIDTH: f32 = 420.0;

/// What the thread that checks and downloads reports.
pub enum Event {
    Found(update::Release),
    Installed(Result<std::path::PathBuf, String>),
}

impl OpenObdApp {
    /// In the background. If there is no internet it does not bother: it tries again next time.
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
                    // It is offered again.
                    self.look_for_updates(ctx);
                }
                Event::Installed(Ok(path)) => {
                    self.update = Update::None;
                    // If the car was connected in the meantime, it is not cut off.
                    if matches!(self.link, Link::Off) && update::launch(&path).is_ok() {
                        ctx.host_commands.push(HostCommand::Close);
                    } else {
                        ctx.toast(Some(Icon::Check), t!("New version installed. It will be used the next time you open the app.", "Versión nueva instalada. Se usará cuando vuelvas a abrir la app."));
                    }
                }
            }
        }
    }
}

pub fn show(app: &mut OpenObdApp, ctx: &mut Context) {
    let Update::Ready(release) = app.update.clone() else { return };
    let mut open = app.update_open;
    let mut agreed = false;
    modal(ctx, Id::new("new version"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, &format!("openOBD {}", release.version));
        look::small(ui, &tf!("You have {}.", "Tienes la {}.", update::Version::current()));
        ui.space(4.0);
        for note in release.notes() {
            look::status_line(ui, Icon::Check, look::GOOD, note, BODY);
            ui.space(2.0);
        }
        look::note(ui, t!("The app closes and reopens by itself with the new version. The current one is kept next to it, as \"(previous)\".", "La app se cierra y se abre sola con la versión nueva. La de ahora queda guardada al lado, como «(anterior)»."));
        ui.space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.spacing = 10.0;
        ui.horizontal(|ui| {
            if Press::new(t!("Not now", "Ahora no")).width(half).show(ui) {
                app.update_open = false;
            }
            if Press::new(t!("Update", "Actualizar")).primary().width(half).show(ui) {
                app.update_open = false;
                agreed = true;
            }
        });
    });
    // Escape closes it from inside.
    app.update_open &= open;
    if agreed && matches!(app.link, Link::Off) {
        app.update = Update::Installing;
        app.in_background(ctx, move || Some(Event::Installed(update::install(&release))));
    }
}
