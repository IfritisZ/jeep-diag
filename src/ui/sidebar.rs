//! Left column: pages, the control units and the connection status.

use crate::lang::Text;
use rust_glass::prelude::*;

use super::look::{self, FAINT, HAIRLINE, ICE, INK, Press, SMALL, SOFT};
use super::{OpenObdApp, Link, Page, Status, Update};
use crate::vehicle::{Family, half_on, model_year};
use crate::worker::Command;

const GROUPS: [(Text, &[&str]); 3] = [
    (Text::new("Engine and gearbox", "Motor y caja"), &["PCM", "TCM", "ESM"]),
    (Text::new("Brakes, steering and wheels", "Frenos, dirección y ruedas"), &["ABS", "SAS", "TPM"]),
    (Text::new("Electrical and cabin", "Electricidad y cabina"), &["TIPM", "CCN", "WCM", "HVAC", "RADIO", "ORC"]),
];

const PAGES: [(Page, Icon, Text); 4] = [
    (Page::Car, Icon::Grid, Text::new("Summary", "Resumen")),
    (Page::Live, Icon::Flash, Text::new("Live", "En vivo")),
    (Page::Checks, Icon::Check, Text::new("Tests", "Pruebas")),
    (Page::Technical, Icon::Keyboard, Text::new("Technical", "Técnico")),
];

pub fn show(app: &mut OpenObdApp, ctx: &mut Context, area: Rect) {
    const FOOTER: f32 = 68.0;
    const PAD: f32 = 12.0;
    // Only offered without the car connected: installing closes the app.
    let offered = matches!(app.link, Link::Off) && matches!(app.update, Update::Ready(_)) || matches!(app.update, Update::Installing);
    let notice = if offered { 44.0 } else { 0.0 };
    region(ctx, "navigation", area, |ui| {
        look::panel(ui, area);
        ui.painter().fill(rect(area.max.x - 1.0, area.min.y, 1.0, area.height()), 0.0, HAIRLINE);
        let inside = Rect { min: area.min + vec2(PAD, look::headroom(app.top)), max: area.max - vec2(PAD, FOOTER + notice) };
        ui.in_rect("top", inside, |ui| {
            let name = app.family.name();
            ui.padded(vec2(8.0, 0.0), |ui| {
                ui.spacing = 3.0;
                let unknown = app.family == Family::Other;
                look::heading(ui, if unknown { "openOBD" } else { &name });
                look::small(ui, &subtitle(app));
            });
            ui.space(8.0);
            ui.spacing = 2.0;
            for (page, icon, name) in PAGES {
                page_row(app, ui, page, icon, &name);
            }
            ui.space(6.0);
            ScrollArea::new().id("modules").fade(0.0, 14.0).show(ui, |ui| {
                ui.spacing = 0.0;
                if app.is_wrangler() {
                    for (name, modules) in GROUPS {
                        group_name(ui, &name);
                        for short in modules {
                            if let Some(i) = app.modules().iter().position(|m| m.short == *short) {
                                module_row(app, ui, i);
                            }
                        }
                    }
                } else {
                    all_modules(app, ui);
                }
            });
        });
        let footer = rect(area.min.x + PAD, area.max.y - FOOTER, area.width() - 2.0 * PAD, FOOTER);
        if offered {
            let place = rect(footer.min.x, footer.min.y - notice, footer.width(), 32.0);
            ui.in_rect("version", place, |ui| {
                let (label, ready) = match &app.update {
                    Update::Ready(release) => (tf!("Update to {}", "Actualizar a la {}", release.version), true),
                    _ => (t!("Downloading the new version…", "Descargando la versión nueva…").to_owned(), false),
                };
                if Press::new(&label).icon(Icon::Download).small().enabled(ready).width(place.width()).show(ui) {
                    app.update_open = true;
                }
            });
        }
        ui.in_rect("footer", footer, |ui| connection(app, ui));
    });
}

fn group_name(ui: &mut Ui, name: &str) {
    ui.space(12.0);
    ui.padded(vec2(8.0, 3.0), |ui| look::text(ui, name, SMALL, Weight::Medium, FAINT));
}

/// The library combines the control units of all the make's models: the ones that do not answer are not
/// shown, because that car normally does not have them.
fn all_modules(app: &mut OpenObdApp, ui: &mut Ui) {
    group_name(ui, t!("Control units", "Computadores"));
    let mut absent = 0;
    // The engine first.
    let mut order: Vec<usize> = (0..app.modules().len()).collect();
    order.sort_by_key(|&i| app.modules()[i].short != "PCM");
    for i in order {
        if app.status(i) == Status::Silent && app.selected != Some(i) {
            absent += 1;
        } else {
            module_row(app, ui, i);
        }
    }
    if absent > 0 {
        ui.space(6.0);
        let text = if absent == 1 { t!("1 more did not answer.", "1 más no contestó.").to_owned() } else { tf!("{absent} more did not answer.", "{absent} más no contestaron.") };
        ui.padded(vec2(8.0, 0.0), |ui| look::small(ui, &if half_on(app.reports.iter().flatten()) { tf!("{text} The ignition is not fully on.", "{text} Falta contacto.") } else { tf!("{text} This car may not have them.", "{text} Puede que este auto no los traiga.") }));
    }
}

fn subtitle(app: &OpenObdApp) -> String {
    if app.is_simulated() {
        return t!("Simulator, made-up data", "Simulador, datos inventados").into();
    }
    match (app.version(), app.vin.as_deref().and_then(model_year)) {
        (Some(version), Some(year)) => format!("{} {year}", version.name),
        (None, Some(year)) => tf!("Model year {year}", "Año modelo {year}"),
        _ if app.family == Family::Other => t!("Car diagnostics", "Diagnóstico de autos").into(),
        _ => t!("Full diagnostics", "Diagnóstico completo").into(),
    }
}

fn page_row(app: &mut OpenObdApp, ui: &mut Ui, page: Page, icon: Icon, name: &str) {
    let active = app.page == page && (page != Page::Car || app.selected.is_none());
    let (r, hovered, clicked) = look::press_row(ui, 34.0, active, name);
    let layout = ui.layout_text(name, &TextStyle::new(look::BODY).weight(Weight::Medium));
    let middle = r.center().y;
    let lit = active || hovered;
    let mut p = ui.painter();
    p.icon(vec2(r.min.x + 18.0, middle), 16.0, icon, if active { ICE } else { SOFT });
    p.text(vec2(r.min.x + 35.0, middle - layout.size.y / 2.0), &layout, if lit { INK } else { SOFT });
    if clicked {
        app.page = page;
        if page == Page::Car {
            app.select(None);
        }
        ui.ctx.request_relayout();
    }
}

fn module_row(app: &mut OpenObdApp, ui: &mut Ui, i: usize) {
    let status = app.status(i);
    let active = app.selected == Some(i) && app.page == Page::Car;
    let module = &app.modules()[i];
    let label = format!("{}, {}, {}", module.short, module.name, status.text());
    let (r, hovered, clicked) = look::press_row(ui, 29.0, active, &label);
    let state = match status {
        Status::NotRead => String::new(),
        Status::Clean => t!("no codes", "sin códigos").into(),
        Status::Faults(n) => n.to_string(),
        Status::Silent => t!("no answer", "no contestó").into(),
        Status::NoAccess => t!("no access", "sin acceso").into(),
        Status::Elsewhere => t!("connected", "conectado").into(),
        Status::NotFitted => t!("not fitted", "no lo trae").into(),
    };
    let faulty = matches!(status, Status::Faults(_));
    let weight = if faulty { Weight::Bold } else { Weight::Regular };
    let state = ui.layout_text(&state, &TextStyle::new(SMALL).weight(weight));
    // The short name is the same one used by manuals and other diagnostic programs.
    let short = ui.layout_text(module.short, &TextStyle::new(11.0).mono());
    let name = ui.layout_text(&module.name, &TextStyle::new(13.0));
    let middle = r.center().y;
    let dot = Rect::from_center_size(vec2(r.min.x + 13.0, middle), vec2(7.0, 7.0));
    let ink = if active || hovered || faulty { INK } else { INK.lerp(SOFT, 0.5) };
    let mut p = ui.painter();
    if status == Status::NotRead {
        p.stroke(dot, Corner::Capsule, 1.2, FAINT.alpha(0.8));
    } else {
        p.fill(dot, Corner::Capsule, status.color());
    }
    p.text(vec2(r.min.x + 26.0, middle - short.size.y / 2.0), &short, if active || hovered { SOFT } else { FAINT });
    // The library's short names can be longer.
    let indent = (r.min.x + 68.0).max(r.min.x + 34.0 + short.size.x);
    p.text(vec2(indent, middle - name.size.y / 2.0), &name, ink);
    let at = vec2(r.max.x - 9.0 - state.size.x, middle - state.size.y / 2.0);
    p.text(at, &state, if faulty { look::CRITICAL } else { FAINT });
    if clicked {
        app.select(if active { None } else { Some(i) });
        app.page = Page::Car;
        ui.ctx.request_relayout();
    }
}

fn connection(app: &mut OpenObdApp, ui: &mut Ui) {
    let r = ui.max_rect;
    let (color, title, detail) = match &app.link {
        Link::Off => (FAINT, t!("Not connected", "Sin conexión"), tf!("Version {}", "Versión {}", env!("CARGO_PKG_VERSION"))),
        Link::Connecting => (look::WARNING, t!("Connecting…", "Conectando…"), String::new()),
        Link::On { adapter, simulated, .. } => {
            let title = if *simulated { t!("Simulator", "Simulador") } else { t!("Connected", "Conectado") };
            let volts = crate::lang::decimal(adapter.voltage.as_deref().unwrap_or_default());
            (look::GOOD, title, volts.replace('V', " V"))
        }
    };
    let connected = app.is_connected();
    let title = ui.layout_text(title, &TextStyle::new(13.0).weight(Weight::Medium));
    let detail = ui.layout_text(&detail, &TextStyle::new(SMALL));
    let middle = r.center().y;
    let top = if !matches!(app.link, Link::Connecting) { middle - 17.0 } else { middle - title.size.y / 2.0 };
    let mut p = ui.painter();
    p.fill(rect(r.min.x, r.min.y, r.width(), 1.0), 0.0, HAIRLINE);
    p.fill(Rect::from_center_size(vec2(r.min.x + 13.0, top + title.size.y / 2.0), vec2(7.0, 7.0)), Corner::Capsule, color);
    p.text(vec2(r.min.x + 26.0, top), &title, INK);
    p.text(vec2(r.min.x + 26.0, top + 18.0), &detail, SOFT);
    if connected && app.is_idle() {
        let place = rect(r.max.x - 104.0, middle - 14.0, 100.0, 28.0);
        let pressed = ui.in_rect("leave", place, |ui| Press::new(t!("Disconnect", "Desconectar")).small().width(100.0).show(ui));
        if pressed {
            app.send(Command::Disconnect);
        }
    }
}
