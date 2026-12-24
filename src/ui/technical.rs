//! The full conversation with the adapter, and where the files were saved.

use rust_glass::prelude::*;

use super::look::{self, ICE, INK, Press};
use super::{OpenObdApp, Link, open_path};

pub fn show(app: &mut OpenObdApp, ctx: &mut Context, area: Rect) {
    region(ctx, "technical", area, |ui| {
        ui.spacing = 6.0;
        look::title(ui, t!("Conversation with the adapter", "Conversación con el adaptador"));
        look::note(ui, t!("Everything sent and received, newest first. Useful for working out data the app does not understand yet.", "Todo lo que se envía y se recibe, lo más nuevo primero. Sirve para descifrar datos que la app aún no entiende."));
        ui.space(6.0);
        let folder = match &app.link {
            Link::On { folder, .. } => folder.clone(),
            _ => app.root.clone(),
        };
        let mut problem = None;
        ui.horizontal(|ui| {
            ui.spacing = 8.0;
            if Press::new(t!("Open records folder", "Abrir carpeta de registros")).icon(Icon::Folder).show(ui) {
                problem = open_path(&folder).err();
            }
            if let Some(report) = &app.last_report
                && Press::new(t!("Open report", "Abrir informe")).icon(Icon::Eye).show(ui)
            {
                problem = open_path(report).err();
            }
        });
        if let Some(e) = problem {
            app.fail(tf!("Could not open it ({e}). It is in {}", "No pude abrirlo ({e}). Está en {}", folder.display()));
        }

        let list = Rect { min: vec2(area.min.x, ui.next_pos().y + 8.0), max: area.max };
        look::well(ui, list);
        ui.in_rect("lines", list.shrink2(vec2(16.0, 12.0)), |ui| {
            if app.traffic.is_empty() {
                look::note(ui, t!("Nothing yet. Connect the adapter or open the simulator.", "Aún no hay nada. Conecta el adaptador o abre el simulador."));
                return;
            }
            let count = app.traffic.len();
            // The list works out how many lines fit counting this gap too.
            ui.spacing = 0.0;
            ScrollArea::new().id("traffic").show_rows(ui, 20.0, count, |ui, range| {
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
