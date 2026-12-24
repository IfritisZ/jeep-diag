#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use openobd::ui::OpenObdApp;
use openobd::worker::Target;
use openobd::{console, lang, recorder};
use rust_glass::{Options, run};

const HELP: &str = "\
openOBD: car diagnostics with an OBD adapter

  openobd                         open the window
  openobd --simulator [CAR]       open the window with a simulated car
  openobd --console               read everything without a window

      --simulator [CAR]           use a simulated car: wrangler (default), cx5 or accent
      --port NAME                 adapter port, or its address if it is Wi-Fi (192.168.0.10:35000)
      --seconds N                 also record N seconds of live data (console only)
      --language en|es            language of the texts (default: the one chosen in the window)
      --help                      show this text";

fn main() -> std::process::ExitCode {
    match start() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), String> {
    let mut use_console = false;
    let mut simulator = None;
    let mut port = None;
    let mut seconds = 0;
    let mut language = None;
    let mut arguments = std::env::args().skip(1).peekable();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--console" => use_console = true,
            "--simulator" => {
                let id = arguments.next_if(|next| !next.starts_with('-')).unwrap_or_else(|| "wrangler".into());
                let car = Target::SIMULATED.into_iter().find(|car| car.id == id);
                simulator = Some(car.ok_or_else(|| format!("there is no simulated car called \"{id}\"\n\n{HELP}"))?.target);
            }
            "--port" => port = Some(arguments.next().ok_or("the port name is missing")?),
            "--seconds" => {
                let text = arguments.next().ok_or("the number of seconds is missing")?;
                seconds = text.parse().map_err(|_| format!("\"{text}\" is not a number of seconds"))?;
            }
            "--language" => {
                let code = arguments.next().ok_or("the language is missing: en or es")?;
                language = Some(lang::Language::ALL.into_iter().find(|l| l.code() == code).ok_or("the language is en or es")?);
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            // macOS adds this one when the app is opened with a double click in some versions.
            other if other.starts_with("-psn_") => {}
            other => return Err(format!("unknown option \"{other}\"\n\n{HELP}")),
        }
    }

    let root = recorder::default_root();
    lang::set(language.unwrap_or_else(|| lang::load(&root)));
    let target = simulator.or(port.map(Target::Port));
    if use_console {
        let target = target
            .or_else(|| {
                openobd::link::list_ports().into_iter().find(|p| p.is_usb).map(|p| Target::Port(p.name))
            })
            .ok_or("no USB adapter found; plug it in or use --simulator")?;
        return console::run(target, seconds, root);
    }

    let options = Options {
        title: "openOBD".into(),
        size: (1340.0, 868.0),
        min_size: (1120.0, 700.0),
        low_power: true,
        // On Windows 11 the title bar takes the app's colour.
        title_bar_colors: Some([openobd::ui::TITLE_BAR; 2]),
        ..Default::default()
    };
    let mut app = OpenObdApp::new(root);
    app.connect_on_start(target);
    app.check_for_updates();
    run(options, app)
}
