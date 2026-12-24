//! Choosing the car, when the VIN does not give the model.

use rust_glass::prelude::*;

use super::OpenObdApp;
use super::look::{self, BODY, FAINT, INK, Press, SOFT};
use crate::library;

const WIDTH: f32 = 460.0;
/// More does not help: typing another letter does.
const MOST: usize = 60;

/// Letters and digits, without accents or spaces: "CX-5", "cx5" and "CX 5" are the same.
fn plain(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Make and model of the cars that match what was typed. "Another model" goes at the end of each make.
fn matches(typed: &str) -> Vec<(&'static str, &'static str)> {
    let words: Vec<String> = typed.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    let together = plain(typed);
    let mut found = Vec::new();
    for brand in library::brands() {
        for model in library::models(brand).into_iter().chain([""]) {
            let name = plain(&format!("{brand}{model}"));
            if name.contains(&together) || words.iter().all(|w| name.contains(w)) {
                found.push((brand, model));
            }
        }
    }
    // The closest match to what was typed goes first.
    found.sort_by_key(|(brand, model)| {
        let name = plain(&format!("{brand}{model}"));
        let exact = !model.is_empty() && (name == together || plain(model) == together);
        (!exact, model.is_empty())
    });
    found
}

pub fn show(app: &mut OpenObdApp, ctx: &mut Context) {
    let mut open = app.car_open;
    let mut chosen = None;
    modal(ctx, Id::new("choose car"), &mut open, WIDTH, |ui| {
        ui.spacing = 6.0;
        look::heading(ui, t!("Which car is it?", "¿Qué auto es?"));
        look::note(ui, t!("The control units looked for and the data requested depend on this. Everything that is asked is a read.", "De esto dependen los computadores que se buscan y los datos que se piden. Todo lo que se pregunta es de lectura."));
        ui.space(4.0);
        let width = ui.available_width();
        let field = ui.add(TextEdit::new(&mut app.car_typed).hint(t!("Make and model, for example Mazda CX-5", "Marca y modelo, por ejemplo Mazda CX-5")).width(width));
        if std::mem::take(&mut app.car_focus) {
            ui.ctx.set_focus(Some(field.id));
        }
        ui.space(4.0);
        let found = matches(&app.car_typed);
        let place = ui.allocate(vec2(width, 300.0));
        ui.in_rect("list", place, |ui| {
            ScrollArea::new().id("autos").fade(0.0, 18.0).show(ui, |ui| {
                ui.spacing = 0.0;
                for &(brand, model) in found.iter().take(MOST) {
                    if car_row(ui, brand, model) {
                        chosen = Some((brand, model));
                    }
                }
                if found.is_empty() {
                    look::note(ui, t!("Not in the library. Type just the make, or go on without choosing: the engine and gearbox are read anyway.", "No está en la biblioteca. Escribe solo la marca, o sigue sin elegir: el motor y la caja se leen igual."));
                } else if found.len() > MOST {
                    look::small(ui, t!("Type the make or model to see the rest.", "Escribe la marca o el modelo para ver los demás."));
                }
            });
        });
        ui.space(6.0);
        if Press::new(t!("Cancel", "Cancelar")).width(width).show(ui) {
            app.car_open = false;
        }
    });
    // Escape closes it from inside.
    app.car_open &= open;
    if let Some((brand, model)) = chosen {
        app.choose_car(brand, model);
    }
}

fn car_row(ui: &mut Ui, brand: &str, model: &str) -> bool {
    let model = if model.is_empty() { t!("another model", "otro modelo").to_owned() } else { library::display(model) };
    let (r, hovered, clicked) = look::press_row(ui, 30.0, false, &format!("{brand} {model}"));
    let brand = ui.layout_text(brand, &TextStyle::new(BODY));
    let model = ui.layout_text(&model, &TextStyle::new(BODY).weight(Weight::Medium));
    let y = r.center().y;
    let mut p = ui.painter();
    p.text(vec2(r.min.x + 10.0, y - brand.size.y / 2.0), &brand, if hovered { SOFT } else { FAINT });
    p.text(vec2(r.min.x + 130.0, y - model.size.y / 2.0), &model, INK);
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_found_however_it_is_written() {
        for typed in ["cx-5", "CX5", "mazda cx 5", "Mazda CX-5"] {
            assert_eq!(matches(typed).first(), Some(&("Mazda", "CX 5")), "{typed}");
        }
        assert_eq!(matches("wrangler jk").first(), Some(&("Jeep", "Wrangler JK")));
        // With just the make, all of its models are there, plus "another model".
        assert!(matches("mazda").contains(&("Mazda", "")));
        assert!(matches("no existe").is_empty());
    }
}
