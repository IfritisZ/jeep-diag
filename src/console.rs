//! Windowless mode: reads everything, records a few seconds and prints the result.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::car;
use crate::dtc;
use crate::live::{RPM, SPEED};
use crate::odometer;
use crate::pids::number;
use crate::vehicle::{self, Family, Outcome};
use crate::worker::{self, Command, Event, Target};

pub fn run(target: Target, seconds: u64, root: PathBuf) -> Result<(), String> {
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root, move |event| {
        let _ = sender.send(event);
    });
    let send = |command| commands.send(command).map_err(|e| e.to_string());
    send(Command::Connect(target))?;

    let mut stop_at = None;
    let mut next_line = 0.0;
    let mut told = None;
    let mut vin: Option<String> = None;
    let mut family = Family::Other;
    loop {
        if stop_at.is_some_and(|at| Instant::now() >= at) {
            stop_at = None;
            send(Command::Stop)?;
        }
        let event = match events.recv_timeout(Duration::from_millis(100)) {
            Ok(event) => event,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(e) => return Err(e.to_string()),
        };
        match event {
            Event::Connected { adapter, folder, .. } => {
                println!("{}", tf!("Adapter: {} · {}", "Adaptador: {} · {}", adapter.name, adapter.voltage.unwrap_or_default()));
                println!("{}", tf!("Records: {}", "Registros: {}", folder.display()));
                send(Command::ReadAll)?;
            }
            Event::Vin(found) => vin = found,
            // Arrives on connecting and again when reading everything.
            Event::Family(found) if told.as_ref() != Some(&(vin.clone(), found)) => {
                told = Some((vin.clone(), found));
                family = found;
                let vin = vin.as_deref();
                let model = vin.and_then(vehicle::version).map_or(family.name(), |v| v.name.to_owned());
                let year = vin.and_then(vehicle::model_year).map(|y| y.to_string()).unwrap_or_default();
                println!("{}", tf!("Car: {}", "Auto: {}", format!("{model} {year}").trim_end()));
                if let Some(engine) = vin.filter(|_| family == Family::Wrangler).and_then(car::engine) {
                    println!("{}", tf!("Engine: {engine}", "Motor: {engine}"));
                }
                println!("{}", tf!("VIN: {}", "Chasis: {}", vin.unwrap_or(t!("could not be read", "no se pudo leer"))));
            }
            Event::Odometer(Some(km)) => println!("{}", tf!("Odometer: {}", "Odómetro: {}", odometer::text(km))),
            Event::Module(report) if family == Family::Wrangler || report.outcome != Outcome::Silent => {
                println!("{:<6} {:<24} {}", report.module.short, report.module.name, report.summary());
                for code in &report.codes {
                    let text = dtc::explain_in(&code.code, family.brand());
                    println!("       {:<9} {text} [{}]", code.display_code(), code.states_text());
                }
                for (name, value) in &report.readings {
                    println!("{}", tf!("       {name}: {value} (unconfirmed)", "       {name}: {value} (sin confirmar)"));
                }
            }
            Event::Engine(engine) => {
                for value in &engine.values {
                    println!("       {}: {}", value.name, value.text());
                }
            }
            Event::ReadFinished { report: Some(path) } => {
                println!("{}", tf!("Report: {}", "Informe: {}", path.display()));
                if seconds == 0 {
                    return Ok(());
                }
                send(Command::StartLive(None))?;
            }
            Event::ReadFinished { report: None } => return Err(t!("The car could not be read.", "No se pudo leer el auto.").into()),
            Event::LiveStarted { file, gearbox, .. } => {
                println!("{}", tf!("Recording to {} (gearbox data: {})", "Grabando en {} (datos de la caja: {})", file.display(), if gearbox { t!("yes", "sí") } else { "no" }));
                stop_at = Some(Instant::now() + Duration::from_secs(seconds));
            }
            Event::Sample(s) if s.seconds >= next_line => {
                next_line = s.seconds.floor() + 1.0;
                let value = |channel| s.get(channel).map_or("-".into(), number);
                println!("{:>5.0} s  {:>5} RPM  {:>4} km/h", s.seconds, value(RPM), value(SPEED));
            }
            Event::LiveStopped { rows } => {
                println!("{}", tf!("{rows} readings recorded", "{rows} lecturas grabadas"));
                return Ok(());
            }
            Event::Error(why) => eprintln!("{}", tf!("WARNING: {why}", "AVISO: {why}")),
            Event::Disconnected => return Err(t!("Disconnected.", "Desconectado.").into()),
            _ => {}
        }
    }
}
