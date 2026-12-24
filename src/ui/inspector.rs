//! Columna derecha: conectar, el resumen del auto o todo lo de un computador.

use rust_glass::prelude::*;

use super::look::{self, BODY, HAIRLINE, ICE, INK, Press, SMALL, SOFT};
use super::{Activity, Exploration, JeepApp, Link, Page, Status, faults};
use crate::clear;
use crate::explore;
use crate::knowledge::Named;
use crate::live::CHANNELS;
use crate::pids::{Group, number};
use crate::learn;
use crate::link::WIFI;
use crate::settings::{SETTINGS, TIRE_TOLERANCE, Tire};
use crate::software::{Program, Verdict};
use crate::vehicle::{EngineSnapshot, Family, HALF_ON, ModuleReport, Outcome, PCM, TCM, half_on, model_year};
use crate::worker::{Choice, Command, Target};

const PAD: f32 = 22.0;

pub fn show(app: &mut JeepApp, ctx: &mut Context, area: Rect) {
    region(ctx, "detalle", area, |ui| {
        look::panel(ui, area);
        ui.painter().fill(rect(area.min.x, area.min.y, 1.0, area.height()), 0.0, HAIRLINE);
        let inside = Rect { min: area.min + vec2(PAD, look::headroom(app.top)), max: area.max - vec2(PAD, 0.0) };
        ui.in_rect(("vista", app.is_connected(), app.selected), inside, |ui| {
            ui.spacing = 6.0;
            match app.selected {
                Some(i) => module(app, ui, i),
                None if !app.is_connected() => connect_form(app, ui),
                None => overview(app, ui),
            }
        });
    });
}

fn scroll<R: Default>(ui: &mut Ui, id: &'static str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::new().id(id).fade(0.0, 22.0).insets(0.0, 24.0).show(ui, |ui| {
        ui.spacing = 6.0;
        f(ui)
    })
}

fn connect_form(app: &mut JeepApp, ui: &mut Ui) {
    look::title(ui, "Conecta el auto");
    ui.space(6.0);
    let steps = [
        "Enchufa el adaptador OBD al conector del auto, casi siempre bajo el volante, y conéctalo a este computador.",
        "Pon la llave en ON. El motor puede estar apagado.",
        "Elige el adaptador y conecta.",
    ];
    numbered(ui, &steps);
    ui.space(10.0);
    let connecting = matches!(app.link, Link::Connecting);
    let width = ui.available_width();
    let label = if connecting { "Conectando…" } else { "Conectar" };
    let mut target = None;
    if let Some(address) = &mut app.wifi {
        ui.add(TextEdit::new(address).width(width));
        look::small(ui, "Conecta antes este computador a la red Wi-Fi del adaptador. Esa dirección es la que traen casi todos.");
        let ready = !connecting && address.contains(':');
        if Press::new(label).primary().width(width).enabled(ready).show(ui) {
            target = Some(address.trim().to_owned());
        }
    } else {
        if !app.ports.iter().any(|p| p.is_usb) {
            look::status_line(ui, Icon::Info, look::WARNING, "No veo ningún adaptador USB", BODY);
            look::note(ui, "Cuando lo enchufes aparece aquí solo.");
        }
        if !app.ports.is_empty() {
            let labels: Vec<&str> = app.ports.iter().map(|p| p.label.as_str()).collect();
            ComboBox::new(&mut app.port, &labels).width(width).show(ui);
            if Press::new(label).primary().width(width).enabled(!connecting).show(ui) {
                target = app.ports.get(app.port).map(|p| p.name.clone());
            }
        }
    }
    if let Some(target) = target {
        app.connect(Target::Port(target));
    }
    ui.space(2.0);
    let other = if app.wifi.is_some() { "Es USB o Bluetooth" } else { "Mi adaptador es Wi-Fi" };
    if Press::new(other).small().enabled(!connecting).show(ui) {
        app.wifi = if app.wifi.is_some() { None } else { Some(WIFI.to_owned()) };
        ui.ctx.request_relayout();
    }
    look::section(ui, "¿Sin el auto a mano?");
    look::note(ui, "El simulador muestra la app con un auto inventado: un Wrangler con la caja fallando, un Mazda CX-5 o un Hyundai Accent.");
    ui.space(4.0);
    let third = (width - 16.0) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing = 8.0;
        for (label, target) in [("Wrangler", Target::Simulator), ("CX-5", Target::SimulatedCx5), ("Accent", Target::SimulatedAccent)] {
            if Press::new(label).small().width(third).enabled(!connecting).show(ui) {
                app.connect(target);
            }
        }
    });
    look::section(ui, "Qué puede cambiar en el auto");
    look::note(ui, "Solo si tú lo pides: borrar códigos y, en el Wrangler JK, cambiar opciones de la central como los focos LED. No mueve piezas ni carga programas.");
}

/// Pasos que van en orden.
pub fn numbered(ui: &mut Ui, steps: &[&str]) {
    let width = ui.available_width();
    for (i, step) in steps.iter().enumerate() {
        let layout = ui.layout_text(step, &TextStyle::new(BODY).wrap(width - 26.0));
        let number = ui.layout_text(&(i + 1).to_string(), &TextStyle::new(BODY).weight(Weight::Semibold));
        let r = ui.allocate(vec2(width, layout.size.y + 2.0));
        let mut p = ui.painter();
        p.text(r.min + vec2(2.0, 0.0), &number, ICE);
        p.text(r.min + vec2(26.0, 0.0), &layout, INK);
    }
}

/// Qué auto es, si no quedó claro por el chasis. De eso depende lo que se puede leer.
fn which_car(app: &mut JeepApp, ui: &mut Ui) {
    if app.version().is_some() || !app.vin_asked {
        return;
    }
    let (text, known) = match app.family {
        Family::Library(car) if car.model().is_some() => (app.family.name(), true),
        Family::Library(_) => (format!("{}, sin saber qué modelo", app.family.name()), false),
        Family::Wrangler => (app.family.name(), true),
        Family::Other => ("Sin reconocer".to_owned(), false),
    };
    look::row(ui, "Auto", &text);
    if !known {
        look::note(ui, "Elige el modelo para pedirle también sus datos propios. Sin elegirlo se leen los códigos y los sensores que todos los autos tienen.");
    }
    let label = if known { "Cambiar el auto" } else { "Elegir el auto" };
    let press = Press::new(label).small().enabled(app.is_idle());
    if if known { press } else { press.primary() }.show(ui) {
        app.ask_car();
    }
    ui.space(4.0);
}

fn overview(app: &mut JeepApp, ui: &mut Ui) {
    let reading = matches!(app.activity, Activity::Reading { .. });
    let read_modules = app.reports.iter().flatten().count();
    let reports = || app.reports.iter().flatten().chain(&app.others);
    let faulty = reports().filter(|r| !r.codes.is_empty()).count();
    let total = app.total_faults();
    let title = match (reading, read_modules, total) {
        (true, ..) => "Leyendo el auto…".to_owned(),
        (_, 0, _) => "Listo para leer".to_owned(),
        (_, _, 0) => "Sin códigos leídos".to_owned(),
        (_, _, 1) => "1 código".to_owned(),
        (_, _, n) => format!("{n} códigos"),
    };
    look::title(ui, &title);
    if !reading {
        which_car(app, ui);
    }
    if read_modules == 0 && !reading {
        look::note(ui, "«Leer todo» recorre los computadores del auto, cada sensor que el motor informe y sus revisiones internas. Toma cerca de un minuto y no cambia nada.");
        return;
    }
    if faulty > 0 {
        let computers = if faulty == 1 { "1 computador".to_owned() } else { format!("{faulty} computadores") };
        let text = if reading { format!("Van {total} en {computers}.") } else { format!("En {computers}. Toca uno para ver todo lo suyo.") };
        look::note(ui, &text);
    }
    // En los demás autos, el que no contesta es lo normal: la lista junta los de toda la marca.
    let wrangler = app.is_wrangler();
    let unread = app.reports.iter().flatten().filter(|r| r.outcome == Outcome::AnswersButNoCodes || wrangler && r.outcome == Outcome::Silent).count();
    if !reading && half_on(app.reports.iter().flatten()) {
        look::status_line(ui, Icon::Info, look::WARNING, HALF_ON, BODY);
    }
    if unread > 0 && !reading {
        let text = match unread {
            1 => "1 computador no se pudo leer. De ese no se sabe si tiene fallas.".to_owned(),
            n => format!("{n} computadores no se pudieron leer. De esos no se sabe si tienen fallas."),
        };
        look::status_line(ui, Icon::Info, look::WARNING, &text, BODY);
    }
    ui.space(6.0);

    scroll(ui, "resumen", |ui| {
        let mut chosen = None;
        // Primero los computadores con algo fallando en este momento.
        let mut order: Vec<usize> = (0..app.modules().len()).collect();
        order.sort_by_key(|&i| app.reports[i].iter().flat_map(|r| &r.codes).map(|c| c.state().1).min());
        for i in order {
            let Some(report) = app.reports[i].as_ref().filter(|r| !r.codes.is_empty()) else { continue };
            if faults::summary(ui, &app.modules()[i], &report.codes, app.family) {
                chosen = Some(i);
            }
        }
        if let Some(i) = chosen {
            app.select(Some(i));
            app.tab = TAB_CODES;
        }

        for report in app.others.iter().filter(|r| !r.codes.is_empty()) {
            look::section(ui, report.module.name);
            faults::cards(ui, report.module, &report.codes, app.family);
        }
        if !reading {
            other_computers(app, ui);
        }

        let gearbox = app.reports.iter().flatten().find(|r| wrangler && r.module == TCM && r.outcome != Outcome::Silent);
        if gearbox.is_some() || app.engine.is_some() {
            look::section(ui, "Estado general");
        }
        if let Some(report) = gearbox {
            let year = app.vin.as_deref().and_then(model_year);
            let (text, color) = match Program::of(report).verdict(year) {
                Verdict::Outdated(_) => ("hay uno más nuevo", look::WARNING),
                Verdict::UpToDate(_) => ("parece al día", INK),
                Verdict::Unknown(_) => ("sin confirmar", INK),
            };
            look::row_colored(ui, "Programa de la caja", text, color);
        }
        let Some(engine) = &app.engine else { return };
        if let Some(on) = engine.warning_light {
            let (text, color) = if on { ("encendido", look::WARNING) } else { ("apagado", INK) };
            look::row_colored(ui, "Testigo del motor", text, color);
        }
        for value in engine.values.iter().filter(|v| v.group == Group::History) {
            look::row(ui, value.name, &value.text());
        }
        let pending = engine.self_checks.iter().filter(|c| !c.complete).count();
        if !engine.self_checks.is_empty() {
            let text = match pending {
                0 => "completas".to_owned(),
                1 => "1 pendiente".to_owned(),
                n => format!("{n} pendientes"),
            };
            look::row(ui, "Revisiones internas del motor", &text);
        }
        let failed = engine.test_results.iter().filter(|t| !t.passed()).count();
        if !engine.test_results.is_empty() {
            let (text, color) = match failed {
                0 => ("todas dentro del límite".to_owned(), INK),
                n => (format!("{n} fuera del límite"), look::CRITICAL),
            };
            look::row_colored(ui, "Mediciones internas", &text, color);
        }
    });
}

/// Los computadores que tenga el auto fuera de la lista de la app.
fn other_computers(app: &mut JeepApp, ui: &mut Ui) {
    look::section(ui, "Otros computadores");
    for report in &app.others {
        let id = report.identification.iter().find_map(|i| i.text.as_deref()).unwrap_or("sin identificar");
        look::row(ui, &format!("{}: {}", report.module.name, report.summary()), id);
    }
    if app.others.is_empty() {
        let text = format!("La app conoce {} de este auto. Puede preguntar en las demás direcciones por si tiene más, o si alguno está en otra parte. Toma un par de minutos, con el auto detenido.", app.modules().len());
        look::note(ui, &text);
    }
    ui.space(2.0);
    if Press::new("Buscar otros").icon(Icon::Search).small().enabled(app.is_idle()).show(ui) {
        app.discover();
    }
}

pub const TAB_CODES: usize = 0;
const TAB_DATA: usize = 1;

fn module(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let module = &app.modules()[i];
    let can_read = app.is_connected() && app.is_idle();
    let top = ui.next_pos();
    let width = ui.available_width();
    if Press::new("Resumen").icon(Icon::ChevronLeft).small().show(ui) {
        app.select(None);
    }
    let place = rect(top.x + width - 118.0, top.y, 118.0, 28.0);
    let again = app.reports[i].is_some();
    let label = if again { "Volver a leer" } else { "Leer este" };
    if ui.in_rect("releer", place, |ui| Press::new(label).small().width(118.0).enabled(can_read).show(ui)) {
        app.send(Command::ReadModule(module));
    }
    ui.space(8.0);
    let title = if module.name.contains(module.short) { module.name.to_owned() } else { format!("{} ({})", module.name, module.short) };
    look::title(ui, &title);
    look::note(ui, module.what);
    ui.space(6.0);
    look::tabs(ui, "secciones", &mut app.tab, &["Códigos", "Datos", "Ficha"]);
    ui.space(6.0);
    match app.tab {
        TAB_CODES => scroll(ui, "codigos", |ui| codes(app, ui, i)),
        TAB_DATA => scroll(ui, "datos", |ui| data(app, ui, i)),
        _ => {
            if scroll(ui, "ficha", |ui| identity(app, ui, i)) {
                app.backup_tcm();
            }
        }
    }
}

fn codes(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let Some(report) = &app.reports[i] else {
        look::note(ui, "Este computador todavía no se ha leído.");
        return;
    };
    let status = app.status(i);
    let icon = match status {
        Status::Clean => Icon::Check,
        Status::Faults(_) => Icon::Warning,
        _ => Icon::Info,
    };
    let summary = if report.codes.is_empty() { report.summary() } else { faults::tally(&report.codes) };
    let color = faults::worst(&report.codes).unwrap_or(status.color());
    look::status_line(ui, icon, color, &summary, BODY);
    faults::cards(ui, report.module, &report.codes, app.family);
    if report.never_failed > 0 {
        ui.space(8.0);
        let text = match report.never_failed {
            1 => "Vigila 1 código más, que nunca ha fallado.".to_owned(),
            n => format!("Vigila {n} códigos más, que nunca han fallado."),
        };
        look::note(ui, &text);
    }

    // El check engine puede quedar encendido aunque ya no haya códigos.
    let light_on = app.modules()[i] == *PCM && app.engine.as_ref().is_some_and(|e| e.warning_light == Some(true));
    let something = report.outcome == Outcome::Read && (!report.codes.is_empty() || light_on);
    if something && clear::is_allowed(&app.modules()[i]) {
        ui.space(12.0);
        let label = if light_on { "Borrar y apagar check engine" } else { "Borrar códigos" };
        let ready = app.is_connected() && app.is_idle();
        if Press::new(label).width(ui.available_width()).enabled(ready).show(ui) {
            app.ask_to_clear(i);
        }
    }
}

fn data(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let module = &app.modules()[i];
    let short = module.short;
    let wrangler = app.is_wrangler();
    if short == PCM.short {
        match &app.engine {
            Some(engine) => engine_data(ui, engine),
            None => look::note(ui, "Aquí aparecen los sensores del motor después de leerlo."),
        }
    } else if wrangler && short == TCM.short {
        gearbox(app, ui);
        wheels(app, ui);
    }
    if wrangler && (learn::is_allowed(module) || SETTINGS.iter().any(|s| s.about == short)) {
        options(app, ui, i);
    }
    library_data(app, ui, i);
    explorer(app, ui, i);
}

/// Lo que entregó según la biblioteca pública. Viene de otros autos iguales, no de este.
fn library_data(app: &JeepApp, ui: &mut Ui, i: usize) {
    let Some(report) = app.reports[i].as_ref().filter(|r| !r.readings.is_empty()) else { return };
    look::section(ui, "Datos propios de este modelo");
    look::status_line(ui, Icon::Info, look::WARNING, "Sin confirmar en este auto: qué es cada dato lo dice OBDb, una biblioteca pública.", SMALL);
    for (name, value) in &report.readings {
        look::row(ui, name, value);
    }
    look::small(ui, "«Volver a leer» pide todos los que conoce la biblioteca; «Leer todo», solo los principales.");
}

fn engine_data(ui: &mut Ui, engine: &EngineSnapshot) {
    if let Some(frame) = &engine.freeze_frame {
        look::text(ui, &format!("Cuando falló {}", frame.code), BODY, Weight::Semibold, INK);
        look::small(ui, "Foto que el motor guarda en el instante en que registra la falla.");
        for value in &frame.values {
            look::row(ui, value.name, &value.text());
        }
    }
    let failed = engine.test_results.iter().filter(|t| !t.passed()).count();
    if !engine.test_results.is_empty() {
        look::section(ui, "Mediciones internas");
        look::small(ui, "El motor se mide solo y compara con el límite del fabricante.");
        for t in &engine.test_results {
            let text = if t.passed() { "dentro del límite" } else { "fuera del límite" };
            look::row_colored(ui, &t.name(), text, if t.passed() { look::GOOD } else { look::CRITICAL });
        }
        if failed > 0 {
            look::small(ui, "Los números de cada una están en el informe.");
        }
    }
    if !engine.self_checks.is_empty() {
        look::section(ui, "Revisiones internas");
        look::small(ui, "Pendiente quiere decir que aún no la hace desde el último borrado.");
        for check in &engine.self_checks {
            let (text, color) = if check.complete { ("completa", look::GOOD) } else { ("pendiente", look::WARNING) };
            look::row_colored(ui, check.name, text, color);
        }
    }
    for group in Group::ALL {
        let mut values = engine.values.iter().filter(|v| v.group == group).peekable();
        if values.peek().is_some() {
            look::section(ui, group.name());
        }
        for value in values {
            look::row(ui, value.name, &value.text());
        }
    }
    if !engine.untranslated.is_empty() {
        look::section(ui, "Sin traducir");
        for (id, bytes) in &engine.untranslated {
            look::row(ui, &format!("Sensor {id:02X}"), bytes);
        }
    }
}

/// Lo que se puede cambiar de un computador: lo que trae la app y lo aprendido en este auto.
fn options(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let short = app.modules()[i].short;
    let ready = app.is_connected() && app.is_idle();
    let mut chosen = None;
    look::text(ui, "Opciones", BODY, Weight::Semibold, INK);
    let own: Vec<_> = SETTINGS.iter().filter(|s| s.about == short).collect();
    if !own.is_empty() {
        if short != "TIPM" {
            look::note(ui, "En el JK esto lo guarda la central (TIPM), y ahí lo cambia la app.");
        }
        if let Some((config, _)) = &app.config {
            for setting in own {
                let Some(on) = setting.is_on(config) else { continue };
                look::row(ui, setting.name, setting.state(on));
                let label = format!("Cambiar a «{}»", setting.state(!on));
                if Press::new(&label).small().enabled(ready).show(ui) {
                    chosen = Some((Choice::Known(setting), !on));
                }
                ui.space(6.0);
            }
            if SETTINGS.iter().all(|s| s.is_on(config).is_none()) {
                look::status_line(ui, Icon::Info, look::WARNING, "La central no entregó la configuración conocida. No se puede cambiar.", BODY);
            }
        }
        let label = if app.config.is_some() { "Leer otra vez" } else { "Leer opciones" };
        if Press::new(label).icon(Icon::Search).small().enabled(ready).show(ui) {
            app.configure(None);
        }
    }
    let mut unlearn = None;
    let learned: Vec<_> = app.known.learned_of(short).cloned().collect();
    for option in learned {
        ui.space(8.0);
        look::text(ui, &option.name, BODY, Weight::Medium, INK);
        ui.horizontal(|ui| {
            for (label, on) in [("Cambiar", true), ("Como estaba", false)] {
                if Press::new(label).small().enabled(ready).show(ui) {
                    chosen = Some((Choice::Learned(option.clone()), on));
                }
            }
            if Press::new("Olvidar").small().enabled(ready).show(ui) {
                unlearn = Some(option.clone());
            }
        });
    }
    if let Some(option) = unlearn {
        app.send(Command::Unlearn(option));
    }
    if let Some((choice, on)) = chosen {
        app.ask_setting(choice, on);
    }
    if learn::is_allowed(&app.modules()[i]) {
        teach(app, ui, i, ready);
    }
    if short == "TIPM" {
        central(app, ui);
    }
}

/// Enseñarle a la app una opción que no trae: foto, cambiar una cosa, comparar.
fn teach(app: &mut JeepApp, ui: &mut Ui, i: usize, ready: bool) {
    look::section(ui, "Enseñarle una opción nueva");
    numbered(ui, &[
        "Toma la foto. Solo lee.",
        "Cambia una sola cosa: en el menú del tablero, o con AppCar (primero desconecta aquí).",
        "Vuelve y aprieta «Comparar». La app muestra qué dato cambió y lo podrás cambiar desde aquí.",
    ]);
    let has_photo = app.known.photos.contains_key(app.modules()[i].short);
    let mut asked = None;
    ui.space(2.0);
    ui.horizontal(|ui| {
        if Press::new(if has_photo { "Tomar otra foto" } else { "Tomar la foto" }).small().enabled(ready).show(ui) {
            asked = Some(false);
        }
        if Press::new("Comparar").small().enabled(ready && has_photo).show(ui) {
            asked = Some(true);
        }
    });
    if let Some(compare) = asked {
        app.learn(i, compare);
    }
    let Some((module, mut found, other)) = app.compared.take() else { return };
    let mut saved = None;
    if module == i {
        if found.is_empty() && other.is_empty() {
            look::note(ui, "No cambió nada en este computador. Puede que esa opción la guarde otro.");
        }
        let width = ui.available_width();
        for (k, option) in found.iter_mut().enumerate() {
            ui.space(6.0);
            look::row(ui, &format!("Bloque {:02X}, dato {}", option.block, option.byte + 1), &format!("{:02X} → {:02X}", option.before, option.after));
            ui.add(TextEdit::new(&mut option.name).hint("Qué cambiaste, por ejemplo Unidades en millas").width(width));
            if Press::new("Guardar esta opción").small().enabled(ready && !option.name.trim().is_empty()).show(ui) {
                saved = Some(k);
            }
        }
        for change in &other {
            look::small(ui, change);
        }
    }
    if let Some(k) = saved {
        app.send(Command::Learn(found.remove(k)));
        ui.ctx.request_relayout();
    }
    app.compared = Some((module, found, other));
}

/// Con qué ruedas y diferencial cree el auto que anda, y si calza con las que tiene. Si no
/// calzan, la caja puede marcar marchas equivocadas sin que haya nada roto.
fn wheels(app: &mut JeepApp, ui: &mut Ui) {
    look::section(ui, "Ruedas y diferencial");
    let Some(d) = app.drivetrain() else {
        look::note(ui, "Lo que el auto cree tener puesto. Se lee de la central.");
        let ready = app.is_connected() && app.is_idle();
        if Press::new("Leerlo").icon(Icon::Search).small().enabled(ready).show(ui) {
            app.configure(None);
        }
        return;
    };
    let thousandths = |v: u16| format!("{:.2}", f64::from(v) / 1000.0).replace('.', ",");
    look::row(ui, "Altura de la rueda", &format!("{} cm ({} pulgadas)", number((d.height() * 10.0).round() / 10.0), number((d.height() / 2.54 * 10.0).round() / 10.0)));
    look::row(ui, "Contorno de la rueda", &format!("{} mm", d.tire));
    look::row(ui, "Diferencial", &thousandths(d.axle));
    look::row(ui, "Tracción baja", &thousandths(d.low_range));
    ui.space(4.0);
    look::small(ui, "¿Qué medida dice el costado de tus ruedas?");
    let width = ui.available_width();
    ui.add(TextEdit::new(&mut app.tire_typed).hint("Por ejemplo 255/75R17 o 33x12.50R15").width(width));
    if let Some(tire) = Tire::parse(&app.tire_typed) {
        let off = d.difference(tire);
        let size = format!("La tuya mide {} cm", number((tire.height * 10.0).round() / 10.0));
        if off.abs() <= TIRE_TOLERANCE {
            look::status_line(ui, Icon::Check, look::GOOD, &format!("{size}: calza con lo configurado."), BODY);
        } else {
            let which = if off > 0.0 { "más grande" } else { "más chica" };
            let text = format!("{size}, {} % {which} que lo configurado. El velocímetro marca mal, y la caja puede acusar marchas equivocadas sin estar rota.", number(off.abs().round()));
            look::status_line(ui, Icon::Warning, look::WARNING, &text, BODY);
        }
    } else if !app.tire_typed.trim().is_empty() {
        look::small(ui, "Escríbela completa, como sale en la rueda.");
    }
    look::small(ui, "El diferencial real sale en una plaquita del eje trasero, o contando vueltas. Aquí solo se muestra: la caja guarda otra copia y la app no lo cambia.");
}

/// Lo demás que se entiende de la configuración de la central.
fn central(app: &mut JeepApp, ui: &mut Ui) {
    wheels(app, ui);
    let Some((_, changes)) = &app.config else { return };
    if !changes.is_empty() {
        look::section(ui, "Cambiado desde la primera lectura");
        for change in changes {
            look::small(ui, change);
        }
    }
}

/// Datos de la caja durante una grabación, con su advertencia siempre a la vista.
fn gearbox(app: &mut JeepApp, ui: &mut Ui) {
    look::text(ui, "Caja en vivo", BODY, Weight::Semibold, INK);
    if app.samples.is_empty() {
        look::note(ui, "Marcha, temperatura del aceite y solenoides se ven mientras se graba.");
        let ready = app.is_connected() && app.is_idle();
        if Press::new("Grabar en vivo").icon(Icon::Flash).small().enabled(ready).show(ui) {
            app.page = Page::Live;
            app.start_live();
            ui.ctx.request_relayout();
        }
        return;
    }
    gearbox_values(app, ui);
}

pub fn gearbox_values(app: &JeepApp, ui: &mut Ui) {
    let Some(sample) = app.samples.back() else { return };
    let values: Vec<_> =
        CHANNELS.iter().enumerate().filter(|(_, c)| !c.confirmed).filter_map(|(i, c)| Some((c, sample.get(i)?))).collect();
    if values.is_empty() {
        look::note(ui, "La caja no entrega estos datos de la forma en que se los pide la app.");
        return;
    }
    look::status_line(
        ui,
        Icon::Info,
        look::WARNING,
        "Sin confirmar en este auto: el orden de estos datos viene de la caja Mercedes original.",
        SMALL,
    );
    for (channel, value) in values {
        let (text, color) = match (channel.column, value > 0.0) {
            ("tcm_emergencia", true) => ("activado".to_owned(), look::CRITICAL),
            ("tcm_emergencia", false) => ("no".to_owned(), INK),
            _ => (format!("{} {}", number(value), channel.unit).trim_end().to_owned(), INK),
        };
        look::row_colored(ui, channel.label, &text, color);
    }
}

/// Los datos en bruto a los que la persona ya les puso nombre.
fn named_data(app: &JeepApp, ui: &mut Ui, i: usize) {
    let mut names = app.known.names_of(app.modules()[i].short).peekable();
    if names.peek().is_none() {
        return;
    }
    look::section(ui, "Con nombre tuyo");
    for named in names {
        let value = app.named_value(i, named).map_or("–".into(), |v| format!("{} {}", number(v), named.unit));
        look::row(ui, &named.name, value.trim_end());
    }
    look::small(ui, "También se guardan al grabar en vivo.");
}

fn explorer(app: &mut JeepApp, ui: &mut Ui, i: usize) {
    let module = &app.modules()[i];
    named_data(app, ui, i);
    look::section(ui, "Explorar datos en bruto");
    if !explore::is_allowed(module) {
        look::note(ui, "Los airbags no se exploran, por prudencia. La app solo lee sus códigos.");
        return;
    }
    let known = app.known.questions.get(module.short).map_or(0, Vec::len);
    if app.exploring == Some(i) {
        match app.activity {
            Activity::Exploring { done, total, found } if done > 0 => {
                look::note(ui, &format!("Pregunta {done} de {total}. Datos encontrados: {found}."));
            }
            Activity::Watching => {
                look::status_line(ui, Icon::Eye, ICE, "Mirando qué cambia. Mueve algo en el auto.", BODY);
            }
            _ => look::note(ui, "Empezando…"),
        }
    } else {
        if known > 0 {
            let text = if known == 1 { "1 dato".to_owned() } else { format!("{known} datos") };
            look::note(ui, &format!("La app ya sabe que este computador entrega {text}. No hace falta buscarlos de nuevo."));
        } else {
            look::note(ui, "El fabricante no publica qué significa cada dato de este computador. La app busca cuáles entrega y muestra cuál cambia cuando mueves la palanca, pisas el freno o abres una puerta.");
            look::note(ui, "Son más de 500 preguntas de lectura, con el auto detenido. Se hace una sola vez: la app recuerda el resultado.");
        }
        let ready = app.is_connected() && app.is_idle();
        ui.space(2.0);
        if known > 0 && Press::new("Ver sus datos").icon(Icon::Eye).small().enabled(ready).show(ui) {
            app.explore(i, false);
        }
        let label = if known > 0 { "Buscar otra vez" } else { "Buscar datos" };
        if Press::new(label).icon(Icon::Search).small().enabled(ready).show(ui) {
            app.explore(i, true);
        }
    }
    let can_name = app.is_connected() && matches!(app.activity, Activity::Idle | Activity::Watching);
    if can_name && app.naming.as_ref().is_some_and(|n| n.module == i) {
        naming_form(app, ui);
    }
    let Some(exploration) = &app.explorations[i] else { return };
    let named = |question: &[u8], k: usize| {
        let covers = |n: &Named| n.question == question && (n.offset..n.offset + n.length).contains(&k);
        app.known.names_of(module.short).any(covers)
    };
    if let Some((finding, offset)) = findings(ui, exploration, &named, can_name) {
        let question = exploration.findings[finding].question.clone();
        app.name_byte(i, question, offset);
        ui.ctx.request_relayout();
    }
}

/// Convierte un byte en un dato con nombre, unidad y escala.
fn naming_form(app: &mut JeepApp, ui: &mut Ui) {
    let Some(mut naming) = app.naming.take() else { return };
    let mut open = true;
    look::section(ui, &format!("Dato {}, byte {}", crate::request::hex(&naming.question), naming.offset + 1));
    let width = ui.available_width();
    ui.add(TextEdit::new(&mut naming.name).hint("Nombre, por ejemplo Freno").width(width));
    look::tabs(ui, "largo", &mut naming.length, &["1 byte", "2", "3", "4 bytes"]);
    let half = (width - 10.0) / 2.0;
    let line = ui.allocate(vec2(width, 54.0));
    let field = |ui: &mut Ui, id: &'static str, left: f32, label: &str, text: &mut String| {
        ui.in_rect(id, rect(line.min.x + left, line.min.y, half, 54.0), |ui| {
            ui.spacing = 3.0;
            look::small(ui, label);
            ui.add(TextEdit::new(text).width(half));
        });
    };
    field(ui, "multiplicar", 0.0, "Multiplicar por", &mut naming.factor);
    field(ui, "sumar", half + 10.0, "Sumar", &mut naming.add);
    ui.add(TextEdit::new(&mut naming.unit).hint("Unidad (opcional)").width(width));

    let named = naming.named();
    match &named {
        Some(named) => {
            let value = app.named_value(naming.module, named);
            let text = value.map_or("ese byte no existe en la respuesta".into(), |v| format!("{} {}", number(v), named.unit));
            look::row(ui, "Así se verá ahora", text.trim_end());
        }
        None => look::status_line(ui, Icon::Warning, look::WARNING, "Multiplicar y sumar tienen que ser números.", BODY),
    }
    let ready = named.as_ref().is_some_and(|n| !n.name.is_empty());
    let exists = named.as_ref().is_some_and(|n| app.known.names.iter().any(|k| k.same_place(n)));
    let buttons = ui.allocate(vec2(width, 28.0));
    let third = |i: f32| rect(buttons.min.x + i * (width + 8.0) / 3.0, buttons.min.y, (width - 16.0) / 3.0, 28.0);
    let button = |ui: &mut Ui, i: f32, press: Press| {
        let place = third(i);
        ui.in_rect(("boton", i as i32), place, |ui| press.small().width(place.width()).show(ui))
    };
    if button(ui, 0.0, Press::new("Guardar").primary().enabled(ready))
        && let Some(named) = named.clone()
    {
        app.send(Command::Name(named));
        open = false;
    }
    if button(ui, 1.0, Press::new("Cancelar")) {
        open = false;
    }
    if exists
        && button(ui, 2.0, Press::new("Quitar nombre"))
        && let Some(named) = named
    {
        app.send(Command::Forget(named));
        open = false;
    }
    ui.space(8.0);
    if open {
        app.naming = Some(naming);
    } else {
        ui.ctx.request_relayout();
    }
}

/// Los datos en bruto. Contesta qué byte se apretó: `(dato, posición)`.
fn findings(
    ui: &mut Ui,
    exploration: &Exploration,
    is_named: &dyn Fn(&[u8], usize) -> bool,
    can_name: bool,
) -> Option<(usize, usize)> {
    let mut pressed = None;
    ui.space(6.0);
    if exploration.findings.is_empty() {
        look::note(ui, "No entregó ningún dato con las preguntas de lectura que hace la app.");
        return None;
    }
    const LABEL: f32 = 74.0;
    const FADE: f64 = 1.6;
    let style = TextStyle::new(12.5).mono();
    let cell = ui.layout_text("00", &style).size.x + 7.0;
    let width = ui.available_width();
    let per_line = (((width - LABEL) / cell) as usize).max(1);
    // Primero los que se han movido: son los que importan.
    let mut order: Vec<usize> = (0..exploration.findings.len()).collect();
    order.sort_by_key(|i| exploration.changes[*i] == 0);
    let gap = std::mem::replace(&mut ui.spacing, 0.0);
    for i in order {
        let finding = &exploration.findings[i];
        let lines = finding.data.len().div_ceil(per_line).max(1);
        let r = ui.allocate(vec2(width, lines as f32 * 18.0 + 9.0));
        let moved = exploration.changes[i] > 0;
        let label = ui.layout_text(&finding.label(), &style);
        ui.painter().text(r.min + vec2(0.0, 4.0), &label, if moved { INK } else { SOFT });
        for (k, byte) in finding.data.iter().enumerate() {
            let at = r.min + vec2(LABEL + (k % per_line) as f32 * cell, 4.0 + (k / per_line) as f32 * 18.0);
            let age = exploration.changed_at[i].get(k).map_or(f64::MAX, |t| ui.ctx.time - t);
            let fresh = (1.0 - age / FADE).clamp(0.0, 1.0) as f32;
            if fresh > 0.0 {
                ui.ctx.request_repaint();
            }
            let ever = age < 1e9;
            let layout = ui.layout_text(&format!("{byte:02X}"), &style);
            let color = if ever { look::WARNING } else if moved { INK } else { SOFT };
            let mark = rect(at.x - 3.0, at.y - 1.0, layout.size.x + 6.0, 17.0);
            let id = ui.make_id(("byte", i, k));
            let hovered = can_name && {
                let response = ui.interact(id, mark, Sense::Click);
                if response.clicked {
                    pressed = Some((i, k));
                }
                response.hovered
            };
            if hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            }
            let mut p = ui.painter();
            if hovered {
                p.fill(mark, 4.0, look::SELECTED);
            }
            if is_named(&finding.question, k) {
                p.fill(rect(at.x, at.y + 15.0, layout.size.x, 1.5), 0.0, ICE);
            }
            p.fill(mark, 4.0, look::WARNING.alpha(0.28 * fresh));
            p.text(at, &layout, color);
        }
        ui.painter().fill(rect(r.min.x, r.max.y - 1.0, width, 1.0), 0.0, HAIRLINE.fade(0.6));
    }
    ui.spacing = gap;
    look::small(ui, "En ámbar, los bytes que han cambiado. Toca uno para ponerle nombre; los que ya tienen van subrayados.");
    pressed
}

/// Qué programa trae la caja, si hay uno más nuevo, cómo se carga, y cómo guardar una copia.
/// Devuelve `true` si se pidió guardar la copia.
fn gearbox_program(ui: &mut Ui, report: &ModuleReport, year: Option<u16>, can_backup: bool) -> bool {
    let program = Program::of(report);
    let verdict = program.verdict(year);
    let (icon, color) = match verdict {
        Verdict::Outdated(_) => (Icon::Warning, look::WARNING),
        Verdict::UpToDate(_) => (Icon::Check, look::GOOD),
        Verdict::Unknown(_) => (Icon::Info, ICE),
    };
    look::status_line(ui, icon, color, verdict.title(), look::HEAD);
    ui.space(2.0);
    look::note(ui, &verdict.text(year));
    ui.space(6.0);
    for (label, value) in program.rows() {
        look::row(ui, label, &value);
    }
    if matches!(verdict, Verdict::Outdated(_) | Verdict::Unknown(Some(_))) {
        look::section(ui, "Cómo se actualiza");
        numbered(ui, &[
            "Antes, revisa el nivel y el estado del aceite de la caja.",
            "Un taller con wiTECH, el equipo de Chrysler, compara el número y carga el nuevo. Con un cargador puesto en la batería.",
            "Borra los códigos y mira si vuelven.",
        ]);
        look::small(ui, "Esta app lee el programa, pero no lo carga.");
    }
    look::section(ui, "Copia de seguridad");
    look::note(ui, "Guarda una copia del programa que trae la caja ahora. Si algún día se carga otro, con esta copia se puede volver atrás. Solo lee: no cambia nada.");
    ui.space(6.0);
    let backup = Press::new("Guardar una copia del programa").icon(Icon::Download).enabled(can_backup).show(ui);
    if !can_backup {
        look::small(ui, "Conecta el auto y espera a que no esté haciendo otra cosa.");
    }
    backup
}

fn identity(app: &JeepApp, ui: &mut Ui, i: usize) -> bool {
    let module = &app.modules()[i];
    let mut backup = false;
    if let Some(report) = &app.reports[i] {
        if app.is_wrangler() && module == TCM && report.outcome != Outcome::Silent {
            let can_backup = app.is_connected() && app.is_idle();
            backup = gearbox_program(ui, report, app.vin.as_deref().and_then(model_year), can_backup);
            look::section(ui, "Todo lo que entregó");
        }
        if report.identification.is_empty() {
            look::note(ui, "Este computador no entregó sus números de parte.");
        }
        for id in &report.identification {
            look::small(ui, id.label);
            ui.styled_text(&id.short(), TextStyle::new(BODY).weight(Weight::Medium).mono(), INK);
            ui.space(4.0);
        }
    } else {
        look::note(ui, "Los números de parte y de programa aparecen después de leerlo.");
    }
    look::section(ui, "Comunicación");
    look::row(ui, "Sigla", module.short);
    let (address, basis) = match &app.reports[i] {
        Some(report) => (report.address, report.basis()),
        None => (module.address, module.basis),
    };
    look::row(ui, "Se le pregunta en", &format!("{:03X}", address.tx));
    look::row(ui, "Contesta en", &format!("{:03X}", address.rx));
    if let Some(extended) = address.ext {
        look::row(ui, "Byte de dirección", &format!("{extended:02X}"));
    }
    look::small(ui, &format!("Dirección: {basis}"));
    if let Some(report) = &app.reports[i]
        && !report.details.is_empty()
    {
        look::section(ui, "Cómo contestó");
        for detail in &report.details {
            look::small(ui, detail);
        }
    }
    backup
}
