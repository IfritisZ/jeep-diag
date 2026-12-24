//! Images of every screen, with no window and the simulated car.
//! `cargo run --example screenshots -- FOLDER [still|small|live|clear|software|car|lights|cx5|accent|update] [en|es]`

use std::fs::File;
use std::path::PathBuf;
use std::time::Duration;

use openobd::checks::Check;
use openobd::lang::{self, Language};
use openobd::settings::SETTINGS;
use openobd::ui::{OpenObdApp, Page};
use openobd::vehicle::MODULES;
use openobd::worker::{Choice, Target};
use rust_glass::headless::Headless;
use rust_glass::input::{Event, Key};
use rust_glass::{App, vec2};

const NORMAL: (u32, u32) = (1340, 868);
/// The smallest size the window allows.
const SMALL: (u32, u32) = (1120, 700);
const SCALE: f32 = 1.5;

struct Rig {
    host: Headless,
    app: OpenObdApp,
    folder: PathBuf,
    size: (u32, u32),
}

fn scaled(length: u32) -> u32 {
    (length as f32 * SCALE) as u32
}

impl Rig {
    /// Lets real time go by, because the simulated car runs in another thread.
    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 30.0) as usize {
            self.host.step(&mut self.app, 1.0 / 30.0, &[]);
            std::thread::sleep(Duration::from_millis(33));
        }
    }

    fn wait_until(&mut self, done: impl Fn(&OpenObdApp) -> bool) {
        for _ in 0..900 {
            if done(&self.app) {
                return;
            }
            self.wait(0.04);
        }
        panic!("the simulator did not finish in time");
    }

    fn save(&mut self, name: &str) {
        self.host.settle(&mut self.app, 1.5);
        self.save_now(name);
    }

    fn save_now(&self, name: &str) {
        let file = File::create(self.folder.join(format!("{name}.png"))).expect("create the image");
        let mut encoder =
            png::Encoder::new(file, scaled(self.size.0), scaled(self.size.1));
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write the image");
        writer.write_image_data(&self.host.pixels()).expect("write the image");
    }
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().ok_or("give the output folder")?);
    let part = arguments.next().unwrap_or_else(|| "still".into());
    lang::set(Language::from_code(&arguments.next().unwrap_or_default()));
    let (width, height) = if part == "small" { SMALL } else { NORMAL };
    let records = folder.join(format!("records_{part}"));
    std::fs::create_dir_all(&records).map_err(|e| e.to_string())?;
    // What was learned in the previous run would change the images.
    let _ = std::fs::remove_dir_all(records.join("autos"));
    let host = Headless::new(scaled(width), scaled(height), SCALE)?;
    let mut rig = Rig { host, app: OpenObdApp::new(records), folder, size: (width, height) };
    rig.app.setup(&mut rig.host.ctx);
    // The strip with the buttons on Mac; the small window is shown as on Windows and Linux.
    if part != "small" {
        rig.app.leave_top(32.0);
    }
    match part.as_str() {
        "live" => live_screens(&mut rig),
        "small" => small_screens(&mut rig),
        "clear" => clearing_screens(&mut rig),
        "software" => program_screens(&mut rig),
        "car" => car_screens(&mut rig),
        "lights" => light_screens(&mut rig),
        "cx5" => cx5_screens(&mut rig),
        "accent" => accent_screens(&mut rig),
        "update" => update_screens(&mut rig),
        _ => still_screens(&mut rig),
    }
    Ok(())
}

fn part(short: &str) -> Option<usize> {
    MODULES.iter().position(|m| m.short == short)
}

fn still_screens(rig: &mut Rig) {
    rig.save("1_start");
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.app.read_all();
    rig.wait(0.7);
    rig.save_now("2_reading");
    rig.wait(0.5);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    rig.save("3_summary");
    // The mouse over a part with no codes: it lights up with its label next to it.
    for (name, at) in [("3_mouse_abs", vec2(612.0, 431.0)), ("3_mouse_cluster", vec2(652.0, 349.0))] {
        for _ in 0..20 {
            rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(at)]);
        }
        rig.save_now(name);
    }
    rig.app.discover();
    rig.wait(1.0);
    rig.wait_until(OpenObdApp::is_idle);
    rig.save("3_others");
    // With the mouse over nothing.
    rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(vec2(500.0, 60.0))]);
    for (short, tab) in [("TCM", 0), ("TIPM", 0), ("PCM", 1), ("ABS", 2), ("SAS", 1)] {
        rig.app.select(part(short));
        rig.app.show_tab(tab);
        rig.save(&format!("4_{short}"));
    }
    rig.app.select(None);
    rig.app.show_page(Page::Technical);
    rig.save("5_technical");
    rig.app.show_page(Page::Checks);
    rig.save("6_tests");
}

/// Smallest window and four-door version.
fn small_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    rig.save("12_small_2_doors");
    // The longest name that can come up.
    rig.app.identify(Some("1C4BJWE50CL000000".into()));
    rig.save("12_small");
    rig.app.select(part("TIPM"));
    rig.save("13_small_TIPM");
    rig.app.start_check(Check::Battery);
    rig.app.show_page(Page::Checks);
    rig.wait(1.5);
    rig.save_now("14_small_test");
}

/// The simulated car fails 13 seconds after recording starts.
fn live_screens(rig: &mut Rig) {
    rig.app.show_page(Page::Live);
    rig.save("7_live_empty");
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.app.show_page(Page::Car);
    let lever = part("ESM");
    rig.app.select(lever);
    rig.app.show_tab(1);
    rig.app.explore(lever.unwrap_or(0), true);
    rig.wait(5.0);
    rig.save_now("8_explore");
    rig.app.name_byte(lever.unwrap_or(0), vec![0x21, 0x01], 1);
    rig.wait(0.5);
    rig.save_now("8_name");
    rig.app.stop();
    rig.wait_until(OpenObdApp::is_idle);
    rig.app.show_page(Page::Checks);
    rig.app.start_check(Check::Slip);
    rig.wait(14.6);
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Space)]);
    rig.wait(4.0);
    rig.save_now("9_test_running");
    rig.app.show_page(Page::Live);
    let on_flare = Event::PointerMoved(vec2(700.0, 200.0));
    rig.host.step(&mut rig.app, 0.03, &[on_flare]);
    rig.wait(0.2);
    rig.save_now("10_live");
    rig.app.stop();
    rig.wait_until(OpenObdApp::is_idle);
    rig.app.show_page(Page::Checks);
    rig.wait(3.5);
    rig.save("11_verdict");
}

/// Clearing codes: the button, the question, while it works and how it ends.
fn clearing_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    if let Some(gearbox) = part("TCM") {
        rig.app.select(Some(gearbox));
        rig.app.show_tab(0);
        rig.app.ask_to_clear(gearbox);
        rig.save("15_TCM_question");
        // Escape closes the question and nothing else.
        rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Escape)]);
        rig.save("15_TCM_escape");
    }
    for short in ["PCM", "TIPM"] {
        let Some(module) = part(short) else { continue };
        rig.app.select(Some(module));
        rig.app.show_tab(0);
        rig.save(&format!("15_{short}_button"));
        rig.app.ask_to_clear(module);
        rig.save(&format!("15_{short}_question"));
        // Presses "Borrar códigos" (clear codes), looking for it from the bottom up.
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
        rig.save_now(&format!("15_{short}_clearing"));
        rig.wait_until(OpenObdApp::is_idle);
        rig.wait(0.6);
        rig.save_now(&format!("15_{short}_done"));
        rig.wait(1.0);
    }
}

/// The notice about a new version, signed right here with a made-up key.
fn update_screens(rig: &mut Rig) {
    use ed25519_dalek::{Signer, SigningKey};
    use openobd::{request::hex, update::Release};
    let list = "openobd 1\nversion 9.0.0\nnota La app se actualiza sola desde GitHub\nnota Otra mejora con una explicación algo más larga\n";
    let key = SigningKey::from_bytes(&[7; 32]);
    let signature = hex(&key.sign(list.as_bytes()).to_bytes());
    let release = Release::open(list.as_bytes(), &signature, &hex(key.verifying_key().as_bytes())).expect("test list");
    rig.app.offer(release.clone(), false);
    rig.save("19_update");
    rig.app.offer(release, true);
    rig.save("19_update_question");
}

/// The car's options: read, ask and the result.
fn light_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.wait(0.6);
    rig.app.configure(None);
    rig.wait(0.3);
    rig.wait_until(OpenObdApp::is_idle);
    rig.save("18_drawing");
    rig.app.select(part("TIPM"));
    rig.app.show_tab(1);
    rig.save("18_lights_read");
    rig.app.ask_setting(Choice::Known(&SETTINGS[3]), false);
    rig.save("18_lights_question");
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Escape)]);
    rig.app.configure(Some((Choice::Known(&SETTINGS[0]), true)));
    rig.wait(0.3);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(0.6);
    rig.save_now("18_lights_done");
    rig.app.select(part("CCN"));
    rig.app.show_tab(1);
    rig.save("18_cluster");
    rig.app.select(part("TCM"));
    rig.app.type_tire("225/75R16");
    rig.save("18_wheels");
}

/// The car's details: just connected, looking for the odometer, and once found.
fn car_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.wait(0.6);
    rig.save("17_connected");
    // Presses "Buscarlo" (find it).
    let at = vec2(700.0, 108.0);
    for event in [Event::PointerMoved(at), Event::PointerDown, Event::PointerUp] {
        rig.host.step(&mut rig.app, 0.03, &[event]);
    }
    rig.save("17_question");
    // Without touching the field: the cursor must already be there.
    rig.host.step(&mut rig.app, 0.03, &[Event::Text("148.213".into())]);
    rig.save("17_typed");
    rig.host.step(&mut rig.app, 0.03, &[Event::Key(Key::Enter)]);
    rig.wait(0.4);
    rig.save_now("17_searching");
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(0.6);
    rig.save_now("17_found");
    rig.wait(4.0);
    rig.host.step(&mut rig.app, 0.03, &[Event::PointerMoved(vec2(420.0, 108.0))]);
    rig.save("17_vin");
}

/// The gearbox software: in the summary and in its own tab.
fn program_screens(rig: &mut Rig) {
    rig.app.connect(Target::Simulator);
    rig.wait_until(OpenObdApp::is_connected);
    rig.app.read_all();
    rig.wait(1.2);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    rig.save("16_summary");
    let Some(gearbox) = part("TCM") else { return };
    rig.app.select(Some(gearbox));
    rig.app.show_tab(2);
    rig.save("16_TCM_details");
    rig.app.show_tab(0);
    rig.save("16_TCM_codes");
}

fn accent_screens(rig: &mut Rig) {
    rig.app.connect(Target::SimulatedAccent);
    rig.wait_until(OpenObdApp::is_connected);
    rig.wait(1.0);
    rig.app.read_all();
    rig.wait(0.7);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    rig.save("22_accent_summary");
    for short in ["CLU", "TCM", "ESC"] {
        let place = rig.app.modules().iter().position(|m| m.short == short);
        rig.app.select(place);
        rig.save(&format!("22_accent_{short}"));
    }
}

/// A car that is not the Wrangler: the same app with another list and another drawing.
fn cx5_screens(rig: &mut Rig) {
    rig.app.connect(Target::SimulatedCx5);
    rig.wait_until(OpenObdApp::is_connected);
    rig.wait(1.0);
    rig.save("20_cx5_connected");
    rig.app.ask_car();
    rig.app.type_car("toyota");
    rig.save("20_choose_car");
    rig.app.choose_car("Toyota", "");
    rig.wait(1.0);
    rig.save("20_other_make");
    rig.app.choose_car("Mazda", "CX 5");
    rig.wait(1.0);
    rig.app.read_all();
    rig.wait(0.7);
    rig.wait_until(OpenObdApp::is_idle);
    rig.wait(4.0);
    rig.save("21_cx5_summary");
    for short in ["IC", "PCM", "TCM", "DSC"] {
        let place = rig.app.modules().iter().position(|m| m.short == short);
        rig.app.select(place);
        rig.app.show_tab(if short == "DSC" { 0 } else { 1 });
        rig.save(&format!("21_cx5_{short}"));
    }
}
