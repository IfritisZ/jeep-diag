//! Columna izquierda: páginas, los doce computadores y el estado de la conexión.

use rust_glass::prelude::*;

use super::look::{self, FAINT, HAIRLINE, ICE, INK, Press, SMALL, SOFT};
use super::{JeepApp, Link, Page, Status, Update, index_of_short};
use crate::vehicle::{MODULES, model_year};
use crate::worker::Command;

const GROUPS: [(&str, &[&str]); 3] = [
    ("Motor y caja", &["PCM", "TCM", "ESM"]),
    ("Frenos, dirección y ruedas", &["ABS", "SAS", "TPM"]),
    ("Electricidad y cabina", &["TIPM", "CCN", "WCM", "HVAC", "RADIO", "ORC"]),
];

const PAGES: [(Page, Icon, &str); 4] = [
    (Page::Car, Icon::Grid, "Resumen"),
    (Page::Live, Icon::Flash, "En vivo"),
    (Page::Checks, Icon::Check, "Pruebas"),
    (Page::Technical, Icon::Keyboard, "Técnico"),
];

pub fn show(app: &mut JeepApp, ctx: &mut Context, area: Rect) {
    const FOOTER: f32 = 68.0;
    const PAD: f32 = 12.0;
    // Solo se ofrece sin el auto conectado: instalar cierra la app.
    let offered = matches!(app.link, Link::Off) && matches!(app.update, Update::Ready(_)) || matches!(app.update, Update::Installing);
    let notice = if offered { 44.0 } else { 0.0 };
    region(ctx, "navegacion", area, |ui| {
        look::panel(ui, area);
        ui.painter().fill(rect(area.max.x - 1.0, area.min.y, 1.0, area.height()), 0.0, HAIRLINE);
        let inside = Rect { min: area.min + vec2(PAD, look::headroom(app.top)), max: area.max - vec2(PAD, FOOTER + notice) };
        ui.in_rect("arriba", inside, |ui| {
            ui.padded(vec2(8.0, 0.0), |ui| {
                ui.spacing = 3.0;
                look::heading(ui, "Jeep Wrangler JK");
                look::small(ui, &subtitle(app));
            });
            ui.space(8.0);
            ui.spacing = 2.0;
            for (page, icon, name) in PAGES {
                page_row(app, ui, page, icon, name);
            }
            ui.space(6.0);
            ScrollArea::new().id("modulos").fade(0.0, 14.0).show(ui, |ui| {
                ui.spacing = 0.0;
                for (name, modules) in GROUPS {
                    ui.space(12.0);
                    ui.padded(vec2(8.0, 3.0), |ui| look::text(ui, name, SMALL, Weight::Medium, FAINT));
                    for short in modules {
                        if let Some(i) = index_of_short(short) {
                            module_row(app, ui, i);
                        }
                    }
                }
            });
        });
        let footer = rect(area.min.x + PAD, area.max.y - FOOTER, area.width() - 2.0 * PAD, FOOTER);
        if offered {
            let place = rect(footer.min.x, footer.min.y - notice, footer.width(), 32.0);
            ui.in_rect("version", place, |ui| {
                let (label, ready) = match &app.update {
                    Update::Ready(release) => (format!("Actualizar a la {}", release.version), true),
                    _ => ("Descargando la versión nueva…".to_owned(), false),
                };
                if Press::new(&label).icon(Icon::Download).small().enabled(ready).width(place.width()).show(ui) {
                    app.update_open = true;
                }
            });
        }
        ui.in_rect("pie", footer, |ui| connection(app, ui));
    });
}

fn subtitle(app: &JeepApp) -> String {
    if app.is_simulated() {
        return "Simulador, datos inventados".into();
    }
    match (app.version(), app.vin.as_deref().and_then(model_year)) {
        (Some(version), Some(year)) => format!("{} {year}", version.name),
        (None, Some(year)) => format!("Año modelo {year}"),
        _ => "Diagnóstico completo".into(),
    }
}

fn page_row(app: &mut JeepApp, ui: &mut Ui, page: Page, icon: Icon, name: &str) {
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

fn module_row(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let status = app.status(i);
    let active = app.selected == Some(i) && app.page == Page::Car;
    let module = &MODULES[i];
    let label = format!("{}, {}, {}", module.short, module.name, status.text());
    let (r, hovered, clicked) = look::press_row(ui, 29.0, active, &label);
    let state = match status {
        Status::NotRead => String::new(),
        Status::Clean => "sin códigos".into(),
        Status::Faults(n) => n.to_string(),
        Status::Silent => "no contestó".into(),
        Status::NoAccess => "sin acceso".into(),
        Status::Elsewhere => "conectado".into(),
        Status::NotFitted => "no lo trae".into(),
    };
    let faulty = matches!(status, Status::Faults(_));
    let weight = if faulty { Weight::Bold } else { Weight::Regular };
    let state = ui.layout_text(&state, &TextStyle::new(SMALL).weight(weight));
    // La sigla es la misma que usan los manuales y los demás programas de diagnóstico.
    let short = ui.layout_text(module.short, &TextStyle::new(11.0).mono());
    let name = ui.layout_text(module.name, &TextStyle::new(13.0));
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
    p.text(vec2(r.min.x + 68.0, middle - name.size.y / 2.0), &name, ink);
    let at = vec2(r.max.x - 9.0 - state.size.x, middle - state.size.y / 2.0);
    p.text(at, &state, if faulty { look::CRITICAL } else { FAINT });
    if clicked {
        app.select(if active { None } else { Some(i) });
        app.page = Page::Car;
        ui.ctx.request_relayout();
    }
}

fn connection(app: &mut JeepApp, ui: &mut Ui) {
    let r = ui.max_rect;
    let (color, title, detail) = match &app.link {
        Link::Off => (FAINT, "Sin conexión", format!("Versión {}", env!("CARGO_PKG_VERSION"))),
        Link::Connecting => (look::WARNING, "Conectando…", String::new()),
        Link::On { adapter, simulated, .. } => {
            let title = if *simulated { "Simulador" } else { "Conectado" };
            let volts = adapter.voltage.clone().unwrap_or_default().replace('.', ",");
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
        let pressed = ui.in_rect("salir", place, |ui| Press::new("Desconectar").small().width(100.0).show(ui));
        if pressed {
            app.send(Command::Disconnect);
        }
    }
}
