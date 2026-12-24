//! Recorridos completos contra el auto simulado.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use jeep_diag::checks::{self, Check};
use jeep_diag::clear;
use jeep_diag::software::{Program, Verdict};
use jeep_diag::elm::{Adapter, RequestError};
use jeep_diag::explore::{self, Answer};
use jeep_diag::knowledge::Named;
use jeep_diag::odometer;
use jeep_diag::live::{GEAR, LIMP, Poller, RATIO, RPM, SPEED};
use jeep_diag::request::is_read_service;
use jeep_diag::settings::{self, SETTINGS};
use jeep_diag::sim::{GearboxSpeaks, ODOMETER, Simulator, VIN};
use jeep_diag::vehicle::{self, Family, MODULES, Outcome, PCM, TCM};
use jeep_diag::worker::{self, Choice, Command, Event, Target};

type Requests = Arc<Mutex<Vec<Vec<u8>>>>;

fn connect(simulator: Simulator) -> (Adapter, Requests) {
    let requests = simulator.request_log();
    let (mut adapter, info) = Adapter::start(Box::new(simulator), Box::new(|_, _| {})).unwrap();
    assert!(info.name.contains("SIMULADOR"));
    assert_eq!(info.voltage.as_deref(), Some("14.1V"));
    // Lo primero que hace la app, aunque con la llave en OFF no conteste nadie.
    let _ = vehicle::read_vin(&mut adapter);
    (adapter, requests)
}

/// Con la llave en ON y el motor apagado.
fn connect_parked(gearbox: GearboxSpeaks) -> (Adapter, Requests) {
    let mut simulator = Simulator::real_time();
    simulator.gearbox = gearbox;
    let requests = simulator.request_log();
    let (mut adapter, _) = Adapter::start(Box::new(simulator), Box::new(|_, _| {})).unwrap();
    // Lo primero que hace la app, aunque con la llave en OFF no conteste nadie.
    let _ = vehicle::read_vin(&mut adapter);
    (adapter, requests)
}

fn codes(report: &vehicle::ModuleReport) -> Vec<String> {
    report.codes.iter().map(|c| c.display_code()).collect()
}

#[test]
fn a_full_session_only_reads() {
    let (mut adapter, requests) = connect(Simulator::frozen_at(20.0));
    vehicle::read_vin(&mut adapter).unwrap();
    for module in &MODULES {
        vehicle::scan(&mut adapter, module).unwrap();
    }
    vehicle::engine_snapshot(&mut adapter).unwrap();
    for question in explore::questions().iter().flatten() {
        explore::ask(&mut adapter, TCM, question).unwrap();
    }
    let mut poller = Poller::probe(&mut adapter, Check::Pedal.focus(), &[]).unwrap();
    for i in 0..20 {
        poller.poll(&mut adapter, f64::from(i)).unwrap();
    }
    let requests = requests.lock().unwrap();
    assert!(requests.len() > 100);
    for request in requests.iter() {
        assert!(is_read_service(request[0]), "se envió {request:02X?}");
    }
}

#[test]
fn gearbox_codes_are_found_whatever_it_speaks() {
    for (speaks, expected) in [
        (GearboxSpeaks::Kwp, ["P0730", "P0732", "P0734"]),
        (GearboxSpeaks::Uds, ["P0730-00", "P0732-00", "P0734-00"]),
        (GearboxSpeaks::ObdOnly, ["P0730", "P0732", "P0734"]),
    ] {
        let mut simulator = Simulator::frozen_at(0.0);
        simulator.gearbox = speaks;
        let (mut adapter, _) = connect(simulator);
        let report = vehicle::scan(&mut adapter, TCM).unwrap();
        assert_eq!((report.outcome, codes(&report)), (Outcome::Read, expected.map(String::from).to_vec()));
    }
}

#[test]
fn each_module_reports_its_own_situation() {
    let (mut adapter, _) = connect(Simulator::frozen_at(0.0));
    let mut scan = |short| {
        let module = MODULES.iter().find(|m| m.short == short).unwrap();
        vehicle::scan(&mut adapter, module).unwrap()
    };
    let engine = scan("PCM");
    assert_eq!((codes(&engine), engine.never_failed), (vec!["P0850-00".to_owned()], 1));
    assert_eq!(scan("ABS").outcome, Outcome::Read);
    let lamp = scan("TIPM");
    assert_eq!((lamp.outcome, lamp.codes.len(), lamp.codes[0].code.as_str()), (Outcome::Read, 1, "B162C"));
    // Solo se lee con la 18 00: la 18 02 la rechaza, como el TIPM real.
    let trail = lamp.details.join("\n");
    assert!(trail.contains("1 códigos"), "{trail}");
    assert_eq!(scan("ORC").outcome, Outcome::AnswersButNoCodes);
    assert_eq!(scan("RADIO").outcome, Outcome::Silent);
}

#[test]
fn a_lost_piece_never_becomes_a_clean_result() {
    let mut simulator = Simulator::frozen_at(0.0);
    simulator.lose_piece = Some(0);
    let (mut adapter, _) = connect(simulator);
    let report = vehicle::scan(&mut adapter, TCM).unwrap();
    assert_eq!(report.outcome, Outcome::AnswersButNoCodes);
    assert!(report.codes.is_empty());
    assert!(!report.summary().contains("Sin códigos"));
    assert_eq!(vehicle::read_vin(&mut adapter).unwrap(), None);
}

#[test]
fn ignition_off_is_an_error_not_a_healthy_car() {
    let mut simulator = Simulator::frozen_at(0.0);
    simulator.ignition_off = true;
    let (mut adapter, _) = connect(simulator);
    assert!(matches!(vehicle::scan(&mut adapter, PCM), Err(RequestError::Bus(_))));
    assert!(matches!(vehicle::read_vin(&mut adapter), Err(RequestError::Bus(_))));
}

#[test]
fn vin_and_engine_sensors() {
    let (mut adapter, _) = connect(Simulator::frozen_at(0.0));
    assert_eq!(vehicle::read_vin(&mut adapter).unwrap().as_deref(), Some(VIN));
    let engine = vehicle::engine_snapshot(&mut adapter).unwrap();
    let find = |name: &str| engine.values.iter().find(|v| v.name == name).map(|v| v.text());
    assert_eq!(engine.warning_light, Some(true));
    assert_eq!(find("Refrigerante").as_deref(), Some("88 °C"));
    assert_eq!(find("Voltaje del computador").as_deref(), Some("14,1 V"));
    assert_eq!(find("Recorrido desde el último borrado").as_deref(), Some("212 km"));
    assert_eq!(engine.untranslated, [(0x1C, "06".to_owned())]);
    assert_eq!(find("Escape, sensor 1").as_deref(), Some("270 °C"));
    assert_eq!(find("Escape, sensor 3"), None);
    let pending: Vec<_> = engine.self_checks.iter().filter(|c| !c.complete).map(|c| c.name).collect();
    assert_eq!(pending, ["Filtro de partículas"]);
    let failed: Vec<_> = engine.test_results.iter().filter(|t| !t.passed()).map(|t| t.name()).collect();
    assert_eq!((engine.test_results.len(), failed), (2, vec!["Presión del turbo".to_owned()]));
    assert_eq!(engine.freeze_frame.unwrap().code, "P0850");
}

#[test]
fn the_fault_is_visible_in_live_data() {
    let sample_at = |seconds| {
        let (mut adapter, _) = connect(Simulator::frozen_at(seconds));
        Poller::probe(&mut adapter, None, &[]).unwrap().poll(&mut adapter, seconds).unwrap()
    };
    let (before, flare, limp, stopped) = (sample_at(13.0), sample_at(13.9), sample_at(20.0), sample_at(55.0));
    assert!(flare.get(RPM).unwrap() > before.get(RPM).unwrap() + 900.0);
    assert!((flare.get(SPEED).unwrap() - before.get(SPEED).unwrap()).abs() < 6.0);
    assert!(flare.get(RATIO).unwrap() > before.get(RATIO).unwrap() * 1.3);
    assert_eq!((before.get(GEAR), before.get(LIMP)), (Some(3.0), Some(0.0)));
    assert_eq!((limp.get(GEAR), limp.get(LIMP)), (Some(2.0), Some(1.0)));
    assert_eq!(stopped.get(RATIO), None);
}

#[test]
fn the_slip_check_finds_the_simulated_fault() {
    let samples: Vec<_> = (80..400)
        .map(|i| {
            let seconds = f64::from(i) / 20.0;
            let (mut adapter, _) = connect(Simulator::frozen_at(seconds));
            Poller::probe(&mut adapter, None, &[]).unwrap().poll(&mut adapter, seconds).unwrap()
        })
        .collect();
    let flares = checks::flares(&samples);
    assert_eq!(flares.len(), 1, "{flares:?}");
    assert!((13.2..14.6).contains(&flares[0].seconds), "{flares:?}");
    let verdict = Check::Slip.evaluate(&samples).verdict.unwrap();
    assert!(verdict.findings.iter().any(|f| f.contains("modo de emergencia")));
}

#[test]
fn each_wrangler_is_asked_where_its_computers_are() {
    // (chasis inventado, dónde están los del simulador, dónde se debe leer el ABS)
    for (vin, jl_addresses, abs) in [
        ("1J4BA5H10BL000000", false, 0x784), // JK 2011
        ("1C4BJWDG0JL000000", false, 0x784), // JK 2018
        ("1J4BA5H10BL000000", true, 0x747),  // JK que los tuviera en la otra dirección
        ("1C4HJXDG0JW000000", true, 0x747),  // JL 2018
    ] {
        let mut simulator = Simulator::frozen_at(0.0);
        (simulator.vin, simulator.jl_addresses) = (vin, jl_addresses);
        let asked = simulator.asked.clone();
        let (mut adapter, _) = connect(simulator);
        assert_eq!(vehicle::read_vin(&mut adapter).unwrap().as_deref(), Some(vin));
        for _ in 0..2 {
            let report = vehicle::scan(&mut adapter, vehicle::find("ABS").unwrap()).unwrap();
            assert_eq!((report.outcome, report.address.tx), (Outcome::Read, abs), "{vin}");
        }
        let shifter = vehicle::find("ESM").unwrap();
        vehicle::scan(&mut adapter, shifter).unwrap();
        // Lo demás que se le pregunte va solo a donde quedó ubicado.
        assert!(matches!(explore::ask(&mut adapter, shifter, &[0x21, 0x01]), Ok(explore::Answer::Data(_))));
        for module in &MODULES {
            vehicle::scan(&mut adapter, module).unwrap();
        }
        let asked = asked.lock().unwrap();
        let is_jl = vehicle::generation(vin) == Some(vehicle::Generation::Jl);
        assert_eq!(asked.iter().any(|tx| (0x600..0x700).contains(tx) && *tx != 0x620), !is_jl, "{vin}");
    }
}

#[test]
fn the_catalogue_of_possible_codes_is_never_asked_for() {
    let (mut adapter, requests) = connect(Simulator::frozen_at(0.0));
    for module in vehicle::MODULES.iter().chain(vehicle::others(&adapter)) {
        requests.lock().unwrap().clear();
        vehicle::scan(&mut adapter, module).unwrap();
        let asked: Vec<u8> = requests.lock().unwrap().iter().filter(|r| r[0] == 0x18).map(|r| r[1]).collect();
        // 18 01 y 18 03 entregan todos los códigos que existen, no los que fallaron.
        assert!(!asked.is_empty() && asked.iter().all(|kind| [0x00, 0x02].contains(kind)), "{}", module.short);
        let first = if ["TCM", "ESM"].contains(&module.short) { 0x02 } else { 0x00 };
        assert_eq!(asked[0], first, "{}", module.short);
    }
}

#[test]
fn an_unlisted_computer_is_found_and_read() {
    let (mut adapter, requests) = connect(Simulator::frozen_at(0.0));
    let mut found = Vec::new();
    for module in vehicle::others(&adapter) {
        if vehicle::is_present(&mut adapter, module).unwrap() {
            found.push(module);
        }
    }
    assert_eq!(found.iter().map(|m| m.name).collect::<Vec<_>>(), ["Computador 76A"]);
    let report = vehicle::scan(&mut adapter, found[0]).unwrap();
    assert_eq!(report.outcome, Outcome::Read);
    assert_eq!(report.identification[0].short(), "SIMULADOR EXTRA");
    assert!(requests.lock().unwrap().iter().all(|r| is_read_service(r[0])));
}

#[test]
fn a_named_byte_is_recorded_while_driving() {
    let lever = Named {
        module: "ESM".into(),
        question: vec![0x21, 0x01],
        offset: 1,
        length: 1,
        factor: 1.0,
        add: 0.0,
        unit: String::new(),
        name: "Palanca".into(),
    };
    let missing = Named { question: vec![0x21, 0x50], name: "No existe".into(), ..lever.clone() };
    let (mut adapter, _) = connect(Simulator::frozen_at(4.0));
    let mut poller = Poller::probe(&mut adapter, None, &[missing, lever]).unwrap();
    assert_eq!(poller.names().iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Palanca"]);
    assert_eq!(poller.poll(&mut adapter, 4.0).unwrap().named, [Some(1.0)]);
}

/// El recorrido completo por el hilo: buscar, ponerle nombre, y que lo recuerde al reconectar.
#[test]
fn what_is_learned_survives_a_new_connection() {
    let root = std::env::temp_dir().join(format!("jeep-diag-sesion-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let wait = |wanted: &dyn Fn(&Event) -> bool| loop {
        let event = events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");
        if let Event::Error(why) = &event {
            panic!("{why}");
        }
        if wanted(&event) {
            return event;
        }
    };
    let shifter = vehicle::find("ESM").unwrap();
    let connect = || {
        commands.send(Command::Connect(Target::Simulator)).unwrap();
        wait(&|e| matches!(e, Event::Connected { .. }));
        // Sin pedir ninguna lectura, ya dice qué auto es.
        wait(&|e| matches!(e, Event::Vin(Some(vin)) if vin == VIN));
    };
    connect();
    commands.send(Command::Explore { module: shifter, search: true }).unwrap();
    let Event::Explored { findings, .. } = wait(&|e| matches!(e, Event::Explored { .. })) else { unreachable!() };
    assert_eq!(findings.len(), 2);
    let named = Named {
        module: "ESM".into(),
        question: findings[0].question.clone(),
        offset: 1,
        length: 1,
        factor: 1.0,
        add: 0.0,
        unit: String::new(),
        name: "Palanca".into(),
    };
    commands.send(Command::Name(named)).unwrap();
    wait(&|e| matches!(e, Event::Learned(k) if k.names.len() == 1));
    commands.send(Command::Stop).unwrap();
    wait(&|e| matches!(e, Event::ExploreFinished));

    commands.send(Command::Disconnect).unwrap();
    connect();
    commands.send(Command::Explore { module: shifter, search: false }).unwrap();
    wait(&|e| matches!(e, Event::Learned(k) if k.names[0].name == "Palanca"));
    // Directo a los datos, sin las 543 preguntas de la primera vez.
    let next = wait(&|e| matches!(e, Event::Exploring { .. } | Event::Explored { .. }));
    assert!(matches!(next, Event::Explored { findings, .. } if findings.len() == 2));
    commands.send(Command::Stop).unwrap();
    wait(&|e| matches!(e, Event::ExploreFinished));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_explorer_sees_the_lever_move() {
    let shifter = MODULES.iter().find(|m| m.short == "ESM").unwrap();
    let position_at = |seconds| {
        let (mut adapter, _) = connect(Simulator::frozen_at(seconds));
        explore::ask(&mut adapter, shifter, &[0x21, 0x01]).unwrap()
    };
    assert_eq!(position_at(0.0), Answer::Data(vec![0x10, 0, 0x5A]));
    assert_eq!(position_at(4.0), Answer::Data(vec![0x10, 1, 0x5A]));
    let (mut adapter, _) = connect(Simulator::frozen_at(0.0));
    assert_eq!(explore::ask(&mut adapter, shifter, &[0x21, 0x50]).unwrap(), Answer::Nothing);
    assert_eq!(explore::ask(&mut adapter, shifter, &[0x22, 0xF1, 0x00]).unwrap(), Answer::NoService);
    assert!(explore::is_stopped(&mut adapter).unwrap());
    let (mut driving, _) = connect(Simulator::frozen_at(20.0));
    assert!(!explore::is_stopped(&mut driving).unwrap());
}

/// Lo que se le mandó al auto y no era leer.
fn orders(requests: &Requests) -> Vec<Vec<u8>> {
    requests.lock().unwrap().iter().filter(|r| !is_read_service(r[0])).cloned().collect()
}

#[test]
fn clearing_the_engine_turns_the_light_off_and_leaves_the_gearbox_alone() {
    let (mut adapter, requests) = connect_parked(GearboxSpeaks::Kwp);
    let before = vehicle::scan(&mut adapter, PCM).unwrap();
    assert_eq!(vehicle::engine_snapshot(&mut adapter).unwrap().warning_light, Some(true));
    let cleared = clear::clear(&mut adapter, &before).unwrap().unwrap();
    assert!(cleared.is_clean(), "{}", cleared.text());
    let engine = vehicle::engine_snapshot(&mut adapter).unwrap();
    assert_eq!((engine.warning_light, engine.freeze_frame), (Some(false), None));
    assert!(engine.self_checks.iter().all(|c| !c.complete));
    assert_eq!(vehicle::scan(&mut adapter, TCM).unwrap().codes.len(), 3);
    assert_eq!(orders(&requests), [[0x04]]);
}

#[test]
fn the_gearbox_is_cleared_in_its_own_language() {
    for (speaks, order) in [
        (GearboxSpeaks::Kwp, vec![0x14, 0xFF, 0x00]),
        (GearboxSpeaks::Uds, vec![0x14, 0xFF, 0xFF, 0xFF]),
        (GearboxSpeaks::ObdOnly, vec![0x04]),
    ] {
        let (mut adapter, requests) = connect_parked(speaks);
        let before = vehicle::scan(&mut adapter, TCM).unwrap();
        let cleared = clear::clear(&mut adapter, &before).unwrap().unwrap();
        assert_eq!(cleared.text(), "Se borraron 3 códigos.");
        assert_eq!(orders(&requests), [order]);
        assert_eq!(vehicle::scan(&mut adapter, PCM).unwrap().codes.len(), 1);
    }
}

#[test]
fn nothing_is_cleared_with_the_engine_running() {
    for seconds in [0.0, 20.0] {
        let (mut adapter, requests) = connect(Simulator::frozen_at(seconds));
        for module in [PCM, TCM] {
            let before = vehicle::scan(&mut adapter, module).unwrap();
            assert!(clear::clear(&mut adapter, &before).unwrap().is_none());
        }
        assert!(orders(&requests).is_empty());
    }
}

#[test]
fn a_fault_that_is_still_there_is_not_reported_as_cleared() {
    let (mut adapter, _) = connect_parked(GearboxSpeaks::Kwp);
    let before = vehicle::scan(&mut adapter, vehicle::find("TIPM").unwrap()).unwrap();
    let cleared = clear::clear(&mut adapter, &before).unwrap().unwrap();
    assert!(!cleared.is_clean());
    assert!(cleared.text().contains("sigue B162C"), "{}", cleared.text());
}

/// Por el hilo: primero queda guardado lo que había, y sin ese archivo no se borra.
#[test]
fn codes_are_saved_before_clearing_or_not_cleared_at_all() {
    let root = std::env::temp_dir().join(format!("jeep-diag-borrar-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let next = || events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");
    let clear = |module| {
        commands.send(Command::Clear(module)).unwrap();
        let (mut sent, mut errors) = (Vec::new(), Vec::new());
        loop {
            match next() {
                Event::Traffic { sent: true, text } if text == "04" || text.starts_with("14") => sent.push(text),
                Event::Error(why) => errors.push(why),
                Event::ClearFinished { result } => return (result, sent, errors),
                _ => {}
            }
        }
    };
    commands.send(Command::Connect(Target::Simulator)).unwrap();
    let folder = loop {
        if let Event::Connected { folder, .. } = next() {
            break folder;
        }
    };

    let (result, sent, errors) = clear(PCM);
    let (clean, text) = result.unwrap();
    assert!(clean && text.ends_with("El check engine quedó apagado."), "{text}");
    assert_eq!((sent, errors), (vec!["04".to_owned()], vec![]));
    let saved = std::fs::read_to_string(folder.join("antes_de_borrar_PCM_1.txt")).unwrap();
    assert!(saved.contains("P0850") && saved.contains("Foto del momento") && saved.contains(&text), "{saved}");

    let (result, sent, errors) = clear(vehicle::find("ORC").unwrap());
    assert_eq!((result, sent.len(), errors.len()), (None, 0, 1));

    // Sin carpeta donde guardar, no se borra.
    std::fs::remove_dir_all(&root).unwrap();
    let (result, sent, errors) = clear(TCM);
    assert_eq!((result, sent.len()), (None, 0));
    assert!(errors[0].starts_with("No borré nada."), "{errors:?}");
}

/// Por el hilo: el respaldo desbloquea la caja, copia su programa a un archivo, y queda
/// la nota que lo explica. Nada de lo enviado escribe.
#[test]
fn the_gearbox_program_can_be_copied_to_a_file() {
    let root = std::env::temp_dir().join(format!("jeep-diag-copia-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let next = || events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");

    commands.send(Command::Connect(Target::Simulator)).unwrap();
    let folder = loop {
        if let Event::Connected { folder, .. } = next() {
            break folder;
        }
    };

    commands.send(Command::BackupTcm).unwrap();
    let mut services = std::collections::BTreeSet::new();
    let saved = loop {
        match next() {
            // Solo las peticiones al auto, no los comandos del adaptador (ATSH, etc.).
            Event::Traffic { sent: true, text } if !text.starts_with(|c: char| c.is_alphabetic()) => {
                services.insert(text[..2].to_owned());
            }
            Event::BackupFinished { saved } => break saved,
            Event::Error(why) => panic!("no debió fallar: {why}"),
            _ => {}
        }
    };

    let (path, bytes) = saved.expect("debió guardar la copia");
    assert_eq!(bytes, jeep_diag::sim::SIM_FLASH_LEN as usize);
    assert_eq!(path, folder.join("copia_TCM_1.bin"));
    let copied = std::fs::read(&path).unwrap();
    assert_eq!(copied.len(), bytes);
    assert!(copied.starts_with(b"EGS53-SIM-DUMP"));
    let note = std::fs::read_to_string(folder.join("copia_TCM_1.txt")).unwrap();
    assert!(note.contains("SIMULADOR") && note.contains("volver al"), "{note}");

    // Se usaron abrir sesión (10), desbloquear (27) y leer memoria (23). Y nada que escriba.
    assert!(["10", "23", "27"].iter().all(|s| services.contains(*s)), "{services:?}");
    let writes = ["2E", "14", "34", "36", "31", "3B", "3D", "04"];
    assert!(services.iter().all(|s| !writes.contains(&s.as_str())), "escribió algo: {services:?}");

    commands.send(Command::Disconnect).unwrap();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn the_gearbox_program_is_read_and_compared_with_the_bulletins() {
    let read = |speaks| {
        let (mut adapter, requests) = connect_parked(speaks);
        let program = Program::of(&vehicle::scan(&mut adapter, TCM).unwrap());
        assert!(orders(&requests).is_empty());
        program
    };
    let year = vehicle::model_year(jeep_diag::sim::VIN);
    let factory = read(GearboxSpeaks::Kwp);
    let shown: Vec<_> = factory.rows().into_iter().map(|(_, value)| value).collect();
    assert_eq!(shown, ["SIMULADO07", "SIMULADOR1", "12.07.00", "13-02-2012", "15-03-2012"]);
    assert!(matches!(factory.verdict(year), Verdict::Outdated(b) if b.number == "21-033-14"));

    let updated = read(GearboxSpeaks::Uds);
    assert_eq!(updated.number.as_deref(), Some("SIMULADO07"));
    assert!(matches!(updated.verdict(year), Verdict::UpToDate(_)));

    let quiet = read(GearboxSpeaks::ObdOnly);
    assert_eq!(quiet.number.as_deref(), Some("SIMULADO-CAL-07"));
    assert!(matches!(quiet.verdict(year), Verdict::Unknown(Some(_))));
}

/// Se escribe lo que marca el tablero, la app lo ubica, y al reconectar lo lee sola.
#[test]
fn the_odometer_is_located_once_and_then_read_alone() {
    let root = std::env::temp_dir().join(format!("jeep-diag-odometro-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let wait = |wanted: &dyn Fn(&Event) -> bool| loop {
        let event = events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");
        if let Event::Error(why) = &event {
            panic!("{why}");
        }
        if wanted(&event) {
            return event;
        }
    };
    let connect = |expected: Option<f64>| {
        commands.send(Command::Connect(Target::Simulator)).unwrap();
        let Event::Odometer(seen) = wait(&|e| matches!(e, Event::Odometer(_))) else { unreachable!() };
        assert_eq!(seen.map(f64::round), expected);
    };
    connect(None);
    commands.send(Command::FindOdometer { km: ODOMETER }).unwrap();
    let Event::Odometer(Some(km)) = wait(&|e| matches!(e, Event::Odometer(_))) else { panic!("no lo leyó") };
    assert_eq!(odometer::text(km), "148.213 km");
    let end = wait(&|e| matches!(e, Event::OdometerSearched { .. }));
    assert!(matches!(end, Event::OdometerSearched { found: Some(module) } if module.short == "CCN"));

    commands.send(Command::Disconnect).unwrap();
    connect(Some(f64::from(ODOMETER)));
    commands.send(Command::ReadAll).unwrap();
    let Event::ReadFinished { report: Some(path) } = wait(&|e| matches!(e, Event::ReadFinished { .. })) else {
        panic!("sin informe")
    };
    let report = std::fs::read_to_string(path).unwrap();
    for line in ["Modelo: Wrangler Sport", "Año: 2012", "Motor: 2.8 diésel", "Odómetro: 148.213 km", "Security Gateway: no tiene"] {
        assert!(report.contains(line), "falta «{line}» en:\n{report}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// Un número equivocado no deja nada guardado, y buscarlo no manda más que lecturas.
#[test]
fn a_wrong_number_is_not_found() {
    let (mut adapter, requests) = connect(Simulator::frozen_at(0.0));
    let dash = odometer::places(Family::Wrangler)[0];
    let mut findings = Vec::new();
    for question in explore::questions().iter().flatten() {
        if let Answer::Data(data) = explore::ask(&mut adapter, dash, question).unwrap() {
            findings.push(explore::Finding { question: question.clone(), data });
        }
    }
    assert_eq!(findings.len(), 3);
    assert!(odometer::locate(ODOMETER, dash, &findings).is_some());
    assert!(odometer::locate(ODOMETER + 50, dash, &findings).is_none());
    assert!(requests.lock().unwrap().iter().all(|r| is_read_service(r[0])));
}

/// Leer, activar y volver atrás. Solo cambia un bit, y lo de antes queda en el disco.
#[test]
fn the_led_option_changes_one_bit_and_can_be_undone() {
    let root = std::env::temp_dir().join(format!("jeep-diag-luces-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let next = || events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");
    commands.send(Command::Connect(Target::Simulator)).unwrap();

    let run = |change| {
        commands.send(Command::Configure { change }).unwrap();
        let (mut state, mut sent) = (None, Vec::new());
        loop {
            match next() {
                Event::Traffic { sent: true, text } => sent.push(text),
                Event::Config { config, changes } => state = Some(([0, 1].map(|i: usize| SETTINGS[i].is_on(&config).unwrap()), changes)),
                Event::ConfigFinished { result } => return (state.unwrap(), result, sent),
                Event::Error(why) => panic!("no debió fallar: {why}"),
                _ => {}
            }
        }
    };
    let writes = |sent: &[String]| sent.iter().filter(|t| t.starts_with("STPX")).cloned().collect::<Vec<_>>();

    let (state, result, sent) = run(None);
    assert_eq!((state, result), (([false, false], vec![]), None));
    assert!(!sent.iter().any(|t| t.starts_with("STPX") || t.starts_with("10")), "leer no abre sesión ni escribe");

    let (state, result, sent) = run(Some((Choice::Known(&SETTINGS[0]), true)));
    assert_eq!(state, ([true, false], vec!["Bloque 03, dato 1: 10 → 12".to_owned()]));
    assert!(result.unwrap().0);
    assert_eq!(writes(&sent), ["STPXD:3B0312BE0202020200000300000000 00".replace(' ', "")]);
    assert!(sent.contains(&"1081".to_owned()), "debe cerrar la sesión");

    let (_, result, sent) = run(Some((Choice::Known(&SETTINGS[0]), true)));
    assert!(result.unwrap().1.contains("Ya estaba") && writes(&sent).is_empty());

    // Las altas se suman a las bajas, y se sacan sin tocarlas.
    let (state, _, sent) = run(Some((Choice::Known(&SETTINGS[1]), true)));
    assert_eq!(state.0, [true, true]);
    assert_eq!(writes(&sent), ["STPXD:3B0316BE020202020000030000000000"]);
    let (state, ..) = run(Some((Choice::Known(&SETTINGS[1]), false)));
    assert_eq!(state.0, [true, false]);

    let (state, result, sent) = run(Some((Choice::Known(&SETTINGS[0]), false)));
    assert_eq!(state, ([false, false], vec![]));
    assert!(result.unwrap().0);
    assert_eq!(writes(&sent), ["STPXD:3B0310BE020202020000030000000000"]);

    let known = std::fs::read_dir(root.join("autos")).unwrap().next().unwrap().unwrap().path();
    assert!(std::fs::read_to_string(known).unwrap().contains("config;03;10BE020202020000030000000000"));
    commands.send(Command::Disconnect).unwrap();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_refused_led_change_leaves_everything_as_it_was() {
    use jeep_diag::settings::{Change, change};
    let saved = |adapter: &mut Adapter| settings::read_config(adapter).unwrap();
    let mut simulator = Simulator::frozen_at(0.0);
    simulator.lights_locked = true;
    let (mut adapter, _) = connect(simulator);
    for setting in &SETTINGS {
        let first = saved(&mut adapter);
        let result = change(&mut adapter, setting.edit(!setting.is_on(&first).unwrap()), true).unwrap();
        assert!(matches!(&result, Change::Unchanged(why) if why.contains("clave")), "{result:?}");
        assert_eq!(saved(&mut adapter), first);
    }

    // Sin respaldo no se escribe.
    let (mut adapter, requests) = connect(Simulator::frozen_at(0.0));
    let result = change(&mut adapter, SETTINGS[1].edit(true), false).unwrap();
    assert!(matches!(result, Change::Unchanged(_)));
    assert!(requests.lock().unwrap().iter().all(|r| is_read_service(r[0])));
}

#[test]
fn every_setting_goes_and_comes_back() {
    use jeep_diag::settings::{Change, change};
    let (mut adapter, _) = connect(Simulator::frozen_at(0.0));
    let first = settings::read_config(&mut adapter).unwrap();
    for setting in &SETTINGS {
        let on = setting.is_on(&first).unwrap();
        assert_eq!(change(&mut adapter, setting.edit(!on), true).unwrap(), Change::Done);
        let now = settings::read_config(&mut adapter).unwrap();
        assert_eq!((setting.is_on(&now), settings::differences(&first, &now).len()), (Some(!on), 1));
        assert_eq!(change(&mut adapter, setting.edit(on), true).unwrap(), Change::Done);
        assert_eq!(settings::read_config(&mut adapter).unwrap(), first);
    }
}

/// Dos que no entregan códigos por motivos distintos, y ninguno es una falla de lectura.
#[test]
fn the_steering_sensor_and_the_missing_tire_module_are_told_apart() {
    let (mut adapter, _) = connect(Simulator::frozen_at(0.0));
    let mut scan = |short| vehicle::scan(&mut adapter, vehicle::find(short).unwrap()).unwrap();
    let steering = scan("SAS");
    assert_eq!((steering.outcome, steering.identification.len()), (Outcome::CodesInAbs, 1));
    assert_eq!(scan("TPM").outcome, Outcome::NotFitted);
    // Si el auto dice que sí lo trae, no contestar vuelve a ser un problema.
    let mut simulator = Simulator::frozen_at(0.0);
    simulator.equipment[0] |= 1;
    let (mut adapter, _) = connect(simulator);
    assert_eq!(vehicle::scan(&mut adapter, vehicle::find("TPM").unwrap()).unwrap().outcome, Outcome::Silent);
}

/// Foto, cambiar las unidades en el menú del tablero, comparar, y desde ahí cambiarlas aquí.
#[test]
fn an_option_is_learned_from_the_dashboard_and_then_changed() {
    use jeep_diag::learn;
    use jeep_diag::settings::{Change, change};
    let simulator = Simulator::frozen_at(0.0);
    let units = Arc::clone(&simulator.units);
    let (mut adapter, requests) = connect(simulator);
    let cluster = vehicle::find("CCN").unwrap();
    let mut photo = || {
        let found = explore::questions()[0]
            .iter()
            .filter_map(|q| match explore::ask(&mut adapter, cluster, q).unwrap() {
                Answer::Data(data) => Some(explore::Finding { question: q.clone(), data }),
                _ => None,
            })
            .collect();
        learn::steady(&mut adapter, cluster, found, |_| true).unwrap().unwrap()
    };
    let before = photo();
    *units.lock().unwrap() = 1;
    let (mut found, other) = learn::compare(cluster, 148_213.0, &before, &photo());
    assert!(other.is_empty() && found.len() == 1, "{found:?} {other:?}");
    assert!(requests.lock().unwrap().iter().all(|r| is_read_service(r[0])), "aprender solo lee");

    let mut miles = found.remove(0);
    miles.name = "Unidades en millas".into();
    // Sobrevive en el archivo del auto, y lo inválido no entra.
    let mut known = jeep_diag::knowledge::Knowledge::default();
    known.learn(miles.clone());
    let text = known.text() + "opcion;WCM;10;7;1;00;01;llave\n";
    let known = jeep_diag::knowledge::Knowledge::parse(&text);
    assert_eq!(known.learned, [miles.clone()]);

    assert_eq!(change(&mut adapter, miles.edit(false).unwrap(), true).unwrap(), Change::Done);
    assert_eq!(*units.lock().unwrap(), 0);
    assert_eq!(change(&mut adapter, miles.edit(true).unwrap(), true).unwrap(), Change::Done);
    assert_eq!(*units.lock().unwrap(), 1);
    // Un tercer valor: la app no sabe qué es y no lo toca.
    *units.lock().unwrap() = 5;
    assert!(matches!(change(&mut adapter, miles.edit(false).unwrap(), true).unwrap(), Change::Unchanged(_)));
    assert_eq!(*units.lock().unwrap(), 5);
}

/// Sin saber dónde está el odómetro no se aprende nada; con él, la foto queda para después.
#[test]
fn learning_waits_for_the_odometer() {
    let root = std::env::temp_dir().join(format!("jeep-diag-foto-{}", std::process::id()));
    let (sender, events) = mpsc::channel();
    let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
    let next = || events.recv_timeout(Duration::from_secs(30)).expect("el hilo dejó de contestar");
    let cluster = vehicle::find("CCN").unwrap();
    commands.send(Command::Connect(Target::Simulator)).unwrap();
    let photo = || {
        commands.send(Command::Photo(cluster)).unwrap();
        let mut errors = Vec::new();
        loop {
            match next() {
                Event::Error(why) => errors.push(why),
                Event::PhotoTaken { count, .. } => return (count, errors),
                _ => {}
            }
        }
    };
    let (count, errors) = photo();
    assert!(count.is_none() && errors[0].contains("odómetro"), "{errors:?}");
    commands.send(Command::FindOdometer { km: ODOMETER }).unwrap();
    while !matches!(next(), Event::OdometerSearched { found: Some(_) }) {}
    assert_eq!(photo(), (Some(1), vec![]));

    // La foto sobrevive a desconectarse, que es lo que hay que hacer para usar otro programa.
    commands.send(Command::Disconnect).unwrap();
    commands.send(Command::Connect(Target::Simulator)).unwrap();
    commands.send(Command::Compare(cluster)).unwrap();
    let (found, other) = loop {
        match next() {
            Event::Compared { found, other, .. } => break (found, other),
            Event::Error(why) => panic!("{why}"),
            _ => {}
        }
    };
    assert!(found.is_empty() && other.is_empty());
    commands.send(Command::Disconnect).unwrap();
    std::fs::remove_dir_all(&root).ok();
}
