//! Guided tests: the app says what to do, looks at the data and gives a verdict.

use rust_glass::prelude::*;

use super::inspector::numbered;
use super::look::{self, BODY, FAINT, INK, Press, SOFT};
use super::{Activity, OpenObdApp};
use crate::checks::{Check, Verdict};
use crate::live::{CHANNELS, COOLANT, PEDAL, RATIO, RPM, SPEED, VOLTAGE};
use crate::pids::number;
use crate::worker::Command;

const LIST_WIDTH: f32 = 272.0;

pub fn show(app: &mut OpenObdApp, ctx: &mut Context, area: Rect) {
    region(ctx, "checks", area, |ui| {
        ui.spacing = 6.0;
        look::title(ui, t!("Tests", "Pruebas"));
        look::note(ui, t!("They command nothing on the car: you do something and the app watches the data.", "No le ordenan nada al auto: tú haces algo y la app mira qué pasa en los datos."));
        let top = ui.next_pos().y + 12.0;
        let list = rect(area.min.x, top, LIST_WIDTH, area.max.y - top);
        let detail = Rect { min: vec2(list.max.x + 24.0, top), max: vec2(area.max.x.min(list.max.x + 724.0), area.max.y) };
        ui.in_rect("list", list, |ui| {
            ui.spacing = 4.0;
            for (i, check) in Check::ALL.into_iter().enumerate() {
                list_row(app, ui, i, check);
            }
        });
        ui.in_rect(("check", app.check), detail, |ui| {
            ScrollArea::new().id("check").insets(0.0, 24.0).show(ui, |ui| detail_view(app, ui));
        });
    });
}

fn list_row(app: &mut OpenObdApp, ui: &mut Ui, i: usize, check: Check) {
    let verdict = app.verdicts[i].as_ref().map(|v| (v.level, v.title.clone()));
    let running = app.running == Some(check);
    let below = match (&verdict, running) {
        (_, true) => t!("Running", "En curso").to_owned(),
        (Some((_, title)), _) => title.clone(),
        _ => check.place().to_owned(),
    };
    let (r, _, clicked) = look::press_row(ui, 54.0, app.check == i, &format!("{}, {below}", check.name()));
    let name = ui.layout_text(check.name(), &TextStyle::new(BODY).weight(Weight::Medium));
    let below = ui.layout_text(&below, &TextStyle::new(look::SMALL));
    let color = match (&verdict, running) {
        (_, true) => look::ICE,
        (Some((level, _)), _) => look::level_color(*level),
        _ => SOFT,
    };
    let mut p = ui.painter();
    p.text(r.min + vec2(14.0, 9.0), &name, INK);
    p.text(r.min + vec2(14.0, 29.0), &below, color);
    if let Some((level, _)) = verdict.filter(|_| !running) {
        p.icon(vec2(r.max.x - 20.0, r.center().y), 15.0, look::level_icon(level), look::level_color(level));
    }
    if clicked && app.check != i {
        app.check = i;
        ui.ctx.request_relayout();
    }
}

fn detail_view(app: &mut OpenObdApp, ui: &mut Ui) {
    let check = Check::ALL[app.check];
    ui.spacing = 6.0;
    let running = app.running == Some(check);
    look::card(ui, "instructions", |ui| {
        ui.spacing = 6.0;
        look::heading(ui, check.name());
        look::note(ui, check.purpose());
        ui.space(6.0);
        numbered(ui, &check.steps());
        ui.space(10.0);
        if running {
            return;
        }
        let ready = app.is_connected() && app.is_idle();
        let again = app.verdicts[app.check].is_some();
        let label = if again { t!("Repeat the test", "Repetir la prueba") } else { t!("Start the test", "Empezar la prueba") };
        if Press::new(label).icon(Icon::Play).primary().enabled(ready).show(ui) {
            app.start_check(check);
        }
        if !app.is_connected() {
            look::small(ui, t!("Connect the car or open the simulator to use it.", "Conecta el auto o abre el simulador para usarla."));
        } else if app.is_simulated() && !check.runs_until_stopped() {
            look::small(ui, t!("The simulated car drives off as soon as it is recorded, so only the slip test finishes with it.", "El auto del simulador sale a andar apenas se graba, así que con él solo termina la prueba de patinaje."));
        }
    });
    ui.space(8.0);
    if running {
        look::card(ui, t!("running", "en curso"), |ui| in_progress(app, ui, check));
        ui.space(8.0);
    }
    if let Some(verdict) = &app.verdicts[app.check] {
        look::card(ui, "result", |ui| result(ui, verdict));
    }
}

fn in_progress(app: &mut OpenObdApp, ui: &mut Ui, check: Check) {
    ui.spacing = 8.0;
    let progress = app.progress.as_ref();
    let now = match (&app.activity, progress) {
        (Activity::Live, Some(p)) => p.now.clone(),
        _ => t!("Seeing which data the car returns…", "Viendo qué datos entrega el auto…").to_owned(),
    };
    look::heading(ui, &now);
    look::progress(ui, progress.map_or(0.0, |p| p.fraction));
    let shown: &[usize] = match check {
        Check::Slip => &[RPM, SPEED, RATIO],
        Check::Battery => &[RPM, VOLTAGE],
        Check::Idle => &[RPM, COOLANT],
        Check::Pedal => &[RPM, PEDAL],
    };
    ui.space(2.0);
    let samples = &app.samples;
    let origin = ui.next_pos();
    let step = (ui.available_width() / shown.len() as f32).min(180.0);
    for (k, &channel) in shown.iter().enumerate() {
        let value = samples.iter().rev().take(60).find_map(|s| s.get(channel));
        let value = value.map_or("–".to_owned(), number);
        let value = ui.layout_text(&value, &TextStyle::new(look::TITLE).weight(Weight::Medium));
        let unit = ui.layout_text(CHANNELS[channel].unit, &TextStyle::new(look::SMALL));
        let label = ui.layout_text(&CHANNELS[channel].label, &TextStyle::new(look::SMALL));
        let at = origin + vec2(k as f32 * step, 0.0);
        let mut p = ui.painter();
        p.text(at, &label, SOFT);
        p.text(at + vec2(0.0, 16.0), &value, INK);
        p.text(at + vec2(value.size.x + 5.0, 16.0 + value.size.y - unit.size.y - 3.0), &unit, FAINT);
    }
    ui.allocate(vec2(ui.available_width(), 50.0));
    let live = app.activity == Activity::Live;
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        if check == Check::Slip
            && Press::new(t!("Mark fault", "Marcar falla")).icon(Icon::Warning).danger().enabled(live).show(ui)
        {
            app.mark_fault(ui.ctx);
        }
        let label = if check.runs_until_stopped() { t!("Finish", "Terminar") } else { t!("Cancel", "Cancelar") };
        if Press::new(label).enabled(live).show(ui) {
            app.send(Command::Stop);
        }
    });
}

fn result(ui: &mut Ui, verdict: &Verdict) {
    ui.spacing = 6.0;
    look::status_line(ui, look::level_icon(verdict.level), look::level_color(verdict.level), &verdict.title, look::HEAD);
    ui.space(2.0);
    for finding in &verdict.findings {
        look::note(ui, finding);
    }
}
