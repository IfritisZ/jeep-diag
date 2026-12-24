#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use jeep_diag::ui::JeepApp;
use jeep_diag::worker::Target;
use jeep_diag::{console, recorder};
use rust_glass::{Options, run};

const HELP: &str = "\
openOBD: diagnóstico de autos con un adaptador OBD

  jeep-diag                       abre la ventana
  jeep-diag --simulador           abre la ventana con el auto simulado
  jeep-diag --consola             lee todo sin abrir la ventana
      --simulador                 usa el auto simulado
      --simulador-cx5             usa un Mazda CX-5 simulado
      --simulador-accent          usa un Hyundai Accent simulado
      --puerto NOMBRE             puerto del adaptador, o su dirección si es Wi-Fi (192.168.0.10:35000)
      --segundos N                además graba N segundos en vivo";

fn main() -> Result<(), String> {
    let mut use_console = false;
    let mut simulator = None;
    let mut port = None;
    let mut seconds = 0;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--consola" => use_console = true,
            "--simulador" => simulator = Some(Target::Simulator),
            "--simulador-cx5" => simulator = Some(Target::SimulatedCx5),
            "--simulador-accent" => simulator = Some(Target::SimulatedAccent),
            "--puerto" => port = Some(arguments.next().ok_or("falta el nombre del puerto")?),
            "--segundos" => {
                let text = arguments.next().ok_or("faltan los segundos")?;
                seconds = text.parse().map_err(|_| format!("«{text}» no es un número de segundos"))?;
            }
            "--ayuda" | "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            // macOS agrega este al abrir la app con doble clic en algunas versiones.
            other if other.starts_with("-psn_") => {}
            other => return Err(format!("no conozco «{other}»\n\n{HELP}")),
        }
    }

    let root = recorder::default_root();
    let target = simulator.or(port.map(Target::Port));
    if use_console {
        let target = target
            .or_else(|| {
                jeep_diag::link::list_ports().into_iter().find(|p| p.is_usb).map(|p| Target::Port(p.name))
            })
            .ok_or("no veo ningún adaptador USB; enchúfalo o usa --simulador")?;
        return console::run(target, seconds, root);
    }

    let options = Options {
        title: "openOBD".into(),
        size: (1340.0, 868.0),
        min_size: (1120.0, 700.0),
        low_power: true,
        // En Windows 11 la barra de título toma el color de la app.
        title_bar_colors: Some([jeep_diag::ui::TITLE_BAR; 2]),
        ..Default::default()
    };
    let mut app = JeepApp::new(root);
    app.connect_on_start(target);
    app.check_for_updates();
    run(options, app)
}
