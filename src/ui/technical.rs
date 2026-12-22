//! La conversación completa con el adaptador, y dónde quedaron los archivos.

use rust_glass::prelude::*;

use super::look::{self, ICE, INK, Press};
use super::{JeepApp, Link, open_path};

pub fn show(app: &mut JeepApp, ctx: &mut Context, area: Rect) {
    region(ctx, "tecnico", area, |ui| {
        ui.spacing = 6.0;
        look::title(ui, "Conversación con el adaptador");
        look::note(ui, "Todo lo que se envía y se recibe, lo más nuevo primero. Sirve para descifrar datos que la app aún no entiende.");
        ui.space(6.0);
        let folder = match &app.link {
            Link::On { folder, .. } => folder.clone(),
            _ => app.root.clone(),
        };
        let mut problem = None;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            if Press::new("Abrir carpeta de registros").icon(Icon::Folder).show(ui) {
                problem = open_path(&folder).err();
            }
            if let Some(report) = &app.last_report
                && Press::new("Abrir informe").icon(Icon::Eye).show(ui)
            {
                problem = open_path(report).err();
            }
        });
        if let Some(e) = problem {
            app.fail(format!("No pude abrirlo ({e}). Está en {}", folder.display()));
        }

        let list = Rect { min: vec2(area.min.x, ui.next_pos().y + 8.0), max: area.max };
        look::well(ui, list);
        ui.in_rect("lineas", list.shrink2(vec2(16.0, 12.0)), |ui| {
            if app.traffic.is_empty() {
                look::note(ui, "Aún no hay nada. Conecta el adaptador o abre el simulador.");
                return;
            }
            let count = app.traffic.len();
            // La lista calcula cuántas líneas caben contando también esta separación.
            ui.spacing = 0.0;
            ScrollArea::new().id("trafico").show_rows(ui, 20.0, count, |ui, range| {
                for i in range {
                    let (sent, text) = &app.traffic[count - 1 - i];
                    traffic_line(ui, *sent, text);
                }
            });
        });
    });
}

fn traffic_line(ui: &mut Ui, sent: bool, text: &str) {
    let r = ui.allocate(vec2(ui.available_width(), 20.0));
    let line = format!("{} {}", if sent { "→" } else { "←" }, text);
    let layout = ui.layout_text(&line, &TextStyle::new(12.5).mono());
    ui.painter().text(vec2(r.min.x, r.center().y - layout.size.y / 2.0), &layout, if sent { ICE } else { INK });
}
