//! Imágenes de cada pantalla, sin abrir ventana y con el auto simulado.
//! `cargo run --example capturas -- CARPETA`

use std::fs::File;
use std::path::PathBuf;
use std::time::Duration;

use jeep_diag::checks::Check;
use jeep_diag::settings::SETTINGS;
use jeep_diag::ui::{JeepApp, Page};
use jeep_diag::vehicle::MODULES;
use jeep_diag::worker::{Choice, Target};
use rust_glass::headless::Headless;
use rust_glass::input::{Event, Key};
use rust_glass::{App, vec2};

const NORMAL: (u32, u32) = (1340, 868);
/// El tamaño más chico que permite la ventana.
const SMALL: (u32, u32) = (1120, 700);
const SCALE: f32 = 1.5;

struct Rig {
    host: Headless,
    app: JeepApp,
    folder: PathBuf,
    size: (u32, u32),
}

fn scaled(length: u32) -> u32 {
    (length as f32 * SCALE) as u32
}

impl Rig {
    /// Deja pasar el tiempo real, porque el auto simulado corre en otro hilo.
    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 30.0) as usize {
            self.host.step(&mut self.app, 1.0 / 30.0, &[]);
            std::thread::sleep(Duration::from_millis(33));
        }
    }

    fn wait_until(&mut self, done: impl Fn(&JeepApp) -> bool) {
        for _ in 0..900 {
            if done(&self.app) {
                return;
            }
            self.wait(0.04);
        }
        panic!("el simulador no terminó a tiempo");
    }

    fn save(&mut self, name: &str) {
        self.host.settle(&mut self.app, 1.5);
        self.save_now(name);
    }

    fn save_now(&self, name: &str) {
        let file = File::create(self.folder.join(format!("{name}.png"))).expect("crear imagen");
        let mut encoder =
            png::Encoder::new(file, scaled(self.size.0), scaled(self.size.1));
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("escribir imagen");
        writer.write_image_data(&self.host.pixels()).expect("escribir imagen");
    }
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().ok_or("indica la carpeta")?);
    let part = arguments.next().unwrap_or_else(|| "fijas".into());
    let (width, height) = if part == "chica" { SMALL } else { NORMAL };
    let records = folder.join(format!("registros_{part}"));
    std::fs::create_dir_all(&records).map_err(|e| e.to_string())?;
    // Lo aprendido en la vuelta anterior cambiaría las imágenes.
    let _ = std::fs::remove_dir_all(records.join("autos"));
    let host = Headless::new(scaled(width), scaled(height), SCALE)?;
    let mut rig = Rig { host, app: JeepApp::new(records), folder, size: (width, height) };
    rig.app.setup(&mut rig.host.ctx);
    // La franja de los botones en Mac; la ventana chica se mira como en Windows y Linux.
    if part != "chica" {
        rig.app.leave_top(32.0);
    }
    match part.as_str() {
        "vivo" => live_screens(&mut rig),
        "chica" => small_screens(&mut rig),
        "borrar" => clearing_screens(&mut rig),
        "programa" => program_screens(&mut rig),
        "auto" => car_screens(&mut rig),
        "luces" => light_screens(&mut rig),
        "cx5" => cx5_screens(&mut rig),
        "accent" => accent_screens(&mut rig),
        "version" => update_screens(&mut rig),
        _ => still_screens(&mut rig),
    }
    Ok(())
}

fn part(short: &str) -> Option<usize> {
    MODULES.iter().position(|m| m.short == short)
}

fn still_screens(rig: &mut Rig) {
    rig.save("1_inicio");
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.app.read_all();
    rig.wait(0.7);
    rig.save_now("2_leyendo");
    rig.wait(0.5);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    rig.save("3_resumen");
    // El mouse sobre una pieza sin códigos: se ilumina con su etiqueta al lado.
    for (name, at) in [("3_mouse_abs", vec2(612.0, 431.0)), ("3_mouse_tablero", vec2(652.0, 349.0))] {
        for _ in 0..20 {
            rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(at)]);
        }
        rig.save_now(name);
    }
    rig.app.discover();
    rig.wait(1.0);
    rig.wait_until(JeepApp::is_idle);
    rig.save("3_otros");
    // Sin el mouse encima de nada.
    rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(vec2(500.0, 60.0))]);
    for (short, tab) in [("TCM", 0), ("TIPM", 0), ("PCM", 1), ("ABS", 2), ("SAS", 1)] {
        rig.app.select(part(short));
        rig.app.show_tab(tab);
        rig.save(&format!("4_{short}"));
    }
    rig.app.select(None);
    rig.app.show_page(Page::Technical);
    rig.save("5_tecnico");
    rig.app.show_page(Page::Checks);
    rig.save("6_pruebas");
}

/// Ventana mínima y versión de cuatro puertas.
fn small_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    rig.save("12_chica_2_puertas");
    // El nombre más largo que puede salir.
    rig.app.identify(Some("1C4BJWE50CL000000".into()));
    rig.save("12_chica");
    rig.app.select(part("TIPM"));
    rig.save("13_chica_TIPM");
    rig.app.start_check(Check::Battery);
    rig.app.show_page(Page::Checks);
    rig.wait(1.5);
    rig.save_now("14_chica_prueba");
}

/// El auto simulado falla a los 13 segundos de empezar a grabarlo.
fn live_screens(rig: &mut Rig) {
    rig.app.show_page(Page::Live);
    rig.save("7_vivo_vacio");
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.app.show_page(Page::Car);
    let lever = part("ESM");
    rig.app.select(lever);
    rig.app.show_tab(1);
    rig.app.explore(lever.unwrap_or(0), true);
    rig.wait(5.0);
    rig.save_now("8_explorar");
    rig.app.name_byte(lever.unwrap_or(0), vec![0x21, 0x01], 1);
    rig.wait(0.5);
    rig.save_now("8_nombrar");
    rig.app.stop();
    rig.wait_until(JeepApp::is_idle);
    rig.app.show_page(Page::Checks);
    rig.app.start_check(Check::Slip);
    rig.wait(14.6);
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Space)]);
    rig.wait(4.0);
    rig.save_now("9_prueba_en_curso");
    rig.app.show_page(Page::Live);
    let on_flare = Event::PointerMoved(vec2(700.0, 200.0));
    rig.host.step(&mut rig.app, 0.03, &[on_flare]);
    rig.wait(0.2);
    rig.save_now("10_en_vivo");
    rig.app.stop();
    rig.wait_until(JeepApp::is_idle);
    rig.app.show_page(Page::Checks);
    rig.wait(3.5);
    rig.save("11_veredicto");
}

/// Borrar códigos: el botón, la pregunta, mientras trabaja y cómo queda.
fn clearing_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    if let Some(gearbox) = part("TCM") {
        rig.app.select(Some(gearbox));
        rig.app.show_tab(0);
        rig.app.ask_to_clear(gearbox);
        rig.save("15_TCM_pregunta");
        // Escape cierra la pregunta y nada más.
        rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Escape)]);
        rig.save("15_TCM_escape");
    }
    for short in ["PCM", "TIPM"] {
        let Some(module) = part(short) else { continue };
        rig.app.select(Some(module));
        rig.app.show_tab(0);
        rig.save(&format!("15_{short}_boton"));
        rig.app.ask_to_clear(module);
        rig.save(&format!("15_{short}_pregunta"));
        // Aprieta «Borrar códigos», buscándolo de abajo hacia arriba.
        for y in (380..560).rev().step_by(12) {
            let at = vec2(765.0, y as f32);
            for event in [Event::PointerMoved(at), Event::PointerDown, Event::PointerUp] {
                rig.host.step(&mut rig.app, 0.03, &[event]);
            }
            rig.wait(0.1);
            if !rig.app.is_idle() {
                break;
            }
        }
        rig.save_now(&format!("15_{short}_borrando"));
        rig.wait_until(JeepApp::is_idle);
        rig.wait(0.6);
        rig.save_now(&format!("15_{short}_listo"));
        rig.wait(1.0);
    }
}

/// El aviso de una versión nueva, firmada aquí mismo con una llave de mentira.
fn update_screens(rig: &mut Rig) {
    use ed25519_dalek::{Signer, SigningKey};
    use jeep_diag::{request::hex, update::Release};
    let list = "jeep-diag 1\nversion 9.0.0\nnota La app se actualiza sola desde GitHub\nnota Otra mejora con una explicación algo más larga\n";
    let key = SigningKey::from_bytes(&[7; 32]);
    let signature = hex(&key.sign(list.as_bytes()).to_bytes());
    let release = Release::open(list.as_bytes(), &signature, &hex(key.verifying_key().as_bytes())).expect("listado de prueba");
    rig.app.offer(release.clone(), false);
    rig.save("19_version");
    rig.app.offer(release, true);
    rig.save("19_version_pregunta");
}

/// Las opciones del auto: leer, preguntar y cómo queda.
fn light_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.wait(0.6);
    rig.app.configure(None);
    rig.wait(0.3);
    rig.wait_until(JeepApp::is_idle);
    rig.save("18_plano");
    rig.app.select(part("TIPM"));
    rig.app.show_tab(1);
    rig.save("18_luces_leidas");
    rig.app.ask_setting(Choice::Known(&SETTINGS[3]), false);
    rig.save("18_luces_pregunta");
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Escape)]);
    rig.app.configure(Some((Choice::Known(&SETTINGS[0]), true)));
    rig.wait(0.3);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(0.6);
    rig.save_now("18_luces_listo");
    rig.app.select(part("CCN"));
    rig.app.show_tab(1);
    rig.save("18_tablero");
    rig.app.select(part("TCM"));
    rig.app.type_tire("225/75R16");
    rig.save("18_ruedas");
}

/// Los datos del auto: recién conectado, buscando el odómetro y cuando lo encuentra.
fn car_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.wait(0.6);
    rig.save("17_conectado");
    // Aprieta «Buscarlo».
    let at = vec2(700.0, 108.0);
    for event in [Event::PointerMoved(at), Event::PointerDown, Event::PointerUp] {
        rig.host.step(&mut rig.app, 0.03, &[event]);
    }
    rig.save("17_pregunta");
    // Sin tocar el campo: el cursor tiene que estar ahí.
    rig.host.step(&mut rig.app, 0.03, &[Event::Text("148.213".into())]);
    rig.save("17_escrito");
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Enter)]);
    rig.wait(0.4);
    rig.save_now("17_buscando");
    rig.wait_until(JeepApp::is_idle);
    rig.wait(0.6);
    rig.save_now("17_encontrado");
    rig.wait(4.0);
    rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(vec2(420.0, 108.0))]);
    rig.save("17_chasis");
}

/// El programa de la caja: en el resumen y en su ficha.
fn program_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(JeepApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    rig.save("16_resumen");
    let Some(gearbox) = part("TCM") else { return };
    rig.app.select(Some(gearbox));
    rig.app.show_tab(2);
    rig.save("16_TCM_ficha");
    rig.app.show_tab(0);
    rig.save("16_TCM_codigos");
}

fn accent_screens(rig: &mut Rig) {
    rig.app.connect(Target::SimulatedAccent);
    rig.wait_until(JeepApp::is_connected);
    rig.wait(1.0);
    rig.app.read_all();
    rig.wait(0.7);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    rig.save("22_accent_resumen");
    for short in ["CLU", "TCM", "ESC"] {
        let place = rig.app.modules().iter().position(|m| m.short == short);
        rig.app.select(place);
        rig.save(&format!("22_accent_{short}"));
    }
}

/// Un auto que no es el Wrangler: la misma app con otra lista y otro dibujo.
fn cx5_screens(rig: &mut Rig) {
    rig.app.connect(Target::SimulatedCx5);
    rig.wait_until(JeepApp::is_connected);
    rig.wait(1.0);
    rig.save("20_cx5_conectado");
    rig.app.ask_car();
    rig.app.type_car("toyota");
    rig.save("20_elegir_auto");
    rig.app.choose_car("Toyota", "");
    rig.wait(1.0);
    rig.save("20_otra_marca");
    rig.app.choose_car("Mazda", "CX 5");
    rig.wait(1.0);
    rig.app.read_all();
    rig.wait(0.7);
    rig.wait_until(JeepApp::is_idle);
    rig.wait(4.0);
    rig.save("21_cx5_resumen");
    for short in ["IC", "PCM", "TCM", "DSC"] {
        let place = rig.app.modules().iter().position(|m| m.short == short);
        rig.app.select(place);
        rig.app.show_tab(if short == "DSC" { 0 } else { 1 });
        rig.save(&format!("21_cx5_{short}"));
    }
}
