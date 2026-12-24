//! How faults are shown: what is happening, whether it is happening now, and what to check.

use crate::lang::Text;
use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::Painter;
use rust_glass::prelude::*;

use super::inspector::numbered;
use super::look::{self, BODY, FAINT, HAIRLINE, HEAD, ICE, INK, SMALL, SOFT};
use crate::dtc::{self, Dtc, Urgency};
use crate::guide::{self, Group};
use crate::vehicle::{Family, Module};

fn color(urgency: Urgency) -> Color {
    match urgency {
        Urgency::Now => look::CRITICAL,
        Urgency::Watch => look::WARNING,
        Urgency::Past => SOFT,
    }
}

/// Filled if it is failing; a ring if it only stayed in memory.
fn mark(p: &mut Painter, center: Vec2, urgency: Urgency) {
    let dot = Rect::from_center_size(center, vec2(8.0, 8.0));
    if urgency == Urgency::Past {
        p.stroke(dot.shrink(0.5), Corner::Capsule, 1.4, FAINT);
    } else {
        p.fill(dot, Corner::Capsule, color(urgency));
    }
}

/// The guides and the manufacturer names are only valid for their own car.
type Brand = Option<&'static str>;

fn title(group: &Group, brand: Brand) -> &'static str {
    group.guide.and_then(|g| g.title).map_or_else(|| dtc::explain_in(&group.codes[0].code, brand), Text::get)
}

/// "1 activo ahora, 2 guardados" (1 active now, 2 stored).
pub fn tally(codes: &[Dtc]) -> String {
    const STATES: [(Text, Text, Text); 7] = [
        (Text::new("Active now", "Activo ahora"), Text::new("active now", "activo ahora"), Text::new("active now", "activos ahora")),
        (Text::new("Intermittent", "Intermitente"), Text::new("intermittent", "intermitente"), Text::new("intermittent", "intermitentes")),
        (Text::new("Pending", "Pendiente"), Text::new("pending", "pendiente"), Text::new("pending", "pendientes")),
        (Text::new("Stored", "Guardado"), Text::new("stored", "guardado"), Text::new("stored", "guardados")),
        (Text::new("Failed before", "Falló antes"), Text::new("failed before", "falló antes"), Text::new("failed before", "fallaron antes")),
        (Text::new("Not failing now", "Sin falla ahora"), Text::new("not failing now", "sin falla ahora"), Text::new("not failing now", "sin falla ahora")),
        (Text::new("No status", "Sin estado"), Text::new("without status", "sin estado"), Text::new("without status", "sin estado")),
    ];
    let count = |state| codes.iter().filter(|c| c.state().0 == state).count();
    let parts = STATES.iter().filter_map(|&(state, one, many)| match count(state) {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    });
    parts.collect::<Vec<_>>().join(", ")
}

/// The colour of the most urgent one.
pub fn worst(codes: &[Dtc]) -> Option<Color> {
    codes.iter().map(|c| c.state().1).min().map(color)
}

/// "Activo ahora: P0730. Guardado: P0732, P0734" (active now, stored).
fn by_state(codes: &[&Dtc]) -> String {
    let mut sorted: Vec<_> = codes.iter().map(|c| (c.state(), c.display_code())).collect();
    sorted.sort_by_key(|((_, urgency), _)| *urgency);
    let mut out: Vec<(Text, Vec<String>)> = Vec::new();
    for ((state, _), code) in sorted {
        match out.iter_mut().find(|(s, _)| *s == state) {
            Some((_, list)) => list.push(code),
            None => out.push((state, vec![code])),
        }
    }
    out.iter().map(|(state, list)| format!("{state}: {}", list.join(", "))).collect::<Vec<_>>().join(". ")
}

/// A control unit's faults, one card per problem.
pub fn cards(ui: &mut Ui, module: &Module, codes: &[Dtc], family: Family) {
    for (i, group) in guide::groups(codes, family == Family::Wrangler).iter().enumerate() {
        ui.space(4.0);
        card(ui, module, group, i == 0, family.brand());
    }
}

fn card(ui: &mut Ui, module: &Module, group: &Group, first: bool, brand: Brand) {
    let name = format!("falla {} {}", module.short, group.codes[0].display_code());
    let toggled = ui.make_id((name.as_str(), "open"));
    let open = ui.ctx.try_get(toggled).unwrap_or(first);
    look::raised(ui, &name, |ui| {
        ui.spacing = 6.0;
        look::text(ui, title(group, brand), HEAD, Weight::Semibold, INK);
        ui.space(2.0);
        for code in &group.codes {
            code_row(ui, code, group.guide.is_some());
            if group.codes.len() > 1 && guide::detail(&code.code).is_none() {
                look::small(ui, dtc::explain_in(&code.code, brand));
            }
        }
        let Some(guide) = group.guide else { return };
        if open {
            let line = ui.allocate(vec2(ui.available_width(), 9.0));
            ui.painter().fill(rect(line.min.x, line.center().y, line.width(), 1.0), 0.0, HAIRLINE);
            look::note(ui, &guide.meaning);
            ui.space(8.0);
            look::text(ui, t!("What to check, in order", "Qué revisar, en orden"), BODY, Weight::Semibold, INK);
            numbered(ui, &guide.steps.iter().map(|s| s.get()).collect::<Vec<_>>());
            if let Some(source) = guide.source {
                ui.space(2.0);
                look::text(ui, &source, SMALL, Weight::Regular, FAINT);
            }
        }
        let (label, icon) = if open { (t!("Hide", "Ocultar"), Icon::ChevronUp) } else { (t!("See what to check", "Ver qué revisar"), Icon::ChevronDown) };
        if link(ui, label, icon) {
            ui.ctx.set(toggled, !open);
            ui.ctx.request_relayout();
        }
    });
}

fn code_row(ui: &mut Ui, code: &Dtc, guided: bool) {
    let (state, urgency) = code.state();
    let r = ui.allocate(vec2(ui.available_width(), 22.0));
    let middle = r.center().y;
    let number = ui.layout_text(&code.display_code(), &TextStyle::new(13.0).weight(Weight::Medium).mono());
    let detail = guide::detail(&code.code).filter(|_| guided).map(|d| ui.layout_text(&d, &TextStyle::new(13.0)));
    let state = ui.layout_text(&state, &TextStyle::new(SMALL).weight(Weight::Medium));
    let left = r.max.x - state.size.x;
    let mut p = ui.painter();
    p.text(vec2(r.min.x, middle - number.size.y / 2.0), &number, INK);
    if let Some(detail) = detail {
        p.text(vec2(r.min.x + number.size.x + 12.0, middle - detail.size.y / 2.0), &detail, SOFT);
    }
    p.text(vec2(left, middle - state.size.y / 2.0), &state, color(urgency));
    mark(&mut p, vec2(left - 11.0, middle), urgency);
}

/// Text that can be pressed, to open or close something.
fn link(ui: &mut Ui, label: &str, icon: Icon) -> bool {
    let text = ui.layout_text(label, &TextStyle::new(13.0).weight(Weight::Medium));
    let r = ui.allocate_response(vec2(text.size.x + 20.0, 26.0), Sense::Press);
    if let Some(node) = ui.access(r.id, Role::Button, r.rect) {
        node.label(label);
    }
    ui.ctx.focusable(r.id);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let ink = if r.hovered { INK } else { ICE };
    let middle = r.rect.center().y;
    let mut p = ui.painter();
    p.text(vec2(r.rect.min.x, middle - text.size.y / 2.0), &text, ink);
    p.icon(vec2(r.rect.max.x - 6.0, middle + 1.0), 12.0, icon, ink);
    ui.focus_ring(r.id, r.rect.expand(3.0), 6.0);
    r.clicked
}

/// A control unit with faults, in the summary. Returns whether it was pressed.
pub fn summary(ui: &mut Ui, module: &Module, codes: &[Dtc], family: Family) -> bool {
    const INSET: f32 = 14.0;
    const TEXT: f32 = INSET + 19.0;
    let width = ui.available_width();
    let head = ui.layout_text(&module.name, &TextStyle::new(BODY).weight(Weight::Semibold));
    let short = ui.layout_text(module.short, &TextStyle::new(11.0).mono());
    let lines: Vec<_> = guide::groups(codes, family == Family::Wrangler)
        .iter()
        .map(|group| {
            let urgency = group.codes.iter().map(|c| c.state().1).min().unwrap_or(Urgency::Past);
            let style = TextStyle::new(13.0).wrap(width - TEXT - INSET);
            let what = ui.layout_text(title(group, family.brand()), &style);
            let below = ui.layout_text(&by_state(&group.codes), &TextStyle::new(SMALL).wrap(width - TEXT - INSET));
            (what, below, urgency)
        })
        .collect();
    let height = 42.0 + lines.iter().map(|(a, b, _)| a.size.y + b.size.y + 13.0).sum::<f32>();
    let r = ui.allocate_response(vec2(width, height), Sense::Press);
    if let Some(node) = ui.access(r.id, Role::Button, r.rect) {
        node.label(format!("{}, {}", module.name, tally(codes)));
    }
    ui.ctx.focusable(r.id);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let left = r.rect.min.x + INSET;
    let mut p = ui.painter();
    p.fill(r.rect, look::RADIUS, if r.hovered { look::SELECTED } else { look::RAISED });
    p.text(vec2(left, r.rect.min.y + 12.0), &head, INK);
    let beside = vec2(left + head.size.x + 9.0, r.rect.min.y + 12.0 + (head.size.y - short.size.y) / 2.0);
    p.text(beside, &short, FAINT);
    p.icon(vec2(r.rect.max.x - INSET - 2.0, r.rect.min.y + 20.0), 13.0, Icon::ChevronRight, FAINT);
    let mut y = r.rect.min.y + 40.0;
    for (what, below, urgency) in &lines {
        mark(&mut p, vec2(left + 4.0, y + 8.5), *urgency);
        p.text(vec2(r.rect.min.x + TEXT, y), what, INK);
        y += what.size.y + 2.0;
        p.text(vec2(r.rect.min.x + TEXT, y), below, SOFT);
        y += below.size.y + 11.0;
    }
    ui.focus_ring(r.id, r.rect, look::RADIUS);
    r.clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dtc::Reading;

    #[test]
    fn each_code_keeps_its_own_state_in_the_summary() {
        // P0730 active, P0732 and P0734 stored.
        let list = Reading::Kwp.decode(&[0x58, 3, 0x07, 0x32, 0x20, 0x07, 0x30, 0x60, 0x07, 0x34, 0x20]).unwrap();
        let codes: Vec<&Dtc> = list.codes.iter().collect();
        assert_eq!(by_state(&codes), "Activo ahora: P0730. Guardado: P0732, P0734");
        assert_eq!(tally(&list.codes), "1 activo ahora, 2 guardados");
        assert_eq!(worst(&list.codes), Some(look::CRITICAL));
    }
}
