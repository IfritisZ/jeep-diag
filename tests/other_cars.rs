//! Complete runs with cars that are not the Wrangler, against the simulated car.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use openobd::elm::Adapter;
use openobd::library;
use openobd::request::is_read_service;
use openobd::sim::{ACCENT_ODOMETER, CX5_ODOMETER, CX5_VIN, Kind, Simulator};
use openobd::vehicle::{self, Family, ModuleReport, Outcome, PCM, TCM};
use openobd::worker::{self, Command, Event, Target};

fn connect(simulator: Simulator) -> Adapter {
    Adapter::start(Box::new(simulator), Box::new(|_, _| {})).unwrap().0
}

fn cx5() -> Family {
    Family::chosen("Mazda", "CX 5").unwrap()
}

/// Which car the app said it was, the last time.
fn family(events: &[Event]) -> Option<Family> {
    events.iter().rev().find_map(|e| if let Event::Family(family) = e { Some(*family) } else { None })
}

struct Session {
    commands: Sender<Command>,
    events: Receiver<Event>,
    root: std::path::PathBuf,
}

impl Session {
    fn start(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("openobd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (sender, events) = mpsc::channel();
        let commands = worker::spawn(root.clone(), move |e| drop(sender.send(e)));
        Self { commands, events, root }
    }

    /// Everything that happened up to what was expected, that included.
    fn until(&self, wanted: impl Fn(&Event) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        loop {
            seen.push(self.events.recv_timeout(Duration::from_secs(30)).expect("the thread stopped answering"));
            if wanted(seen.last().unwrap()) {
                return seen;
            }
        }
    }

    fn ask(&self, command: Command, wanted: impl Fn(&Event) -> bool) -> Vec<Event> {
        self.commands.send(command).unwrap();
        self.until(wanted)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_cx5_is_recognized_and_read_with_its_own_list() {
    let session = Session::start("cx5");
    let connected = session.ask(Command::Connect(Target::SimulatedCx5), |e| matches!(e, Event::Odometer(_)));
    assert!(connected.iter().any(|e| matches!(e, Event::Vin(Some(vin)) if vin == CX5_VIN)));
    assert_eq!(family(&connected), Some(cx5()));
    assert!(matches!(connected.last(), Some(Event::Odometer(Some(km))) if *km == f64::from(CX5_ODOMETER)), "{:?}", connected.last());

    let seen = session.ask(Command::ReadAll, |e| matches!(e, Event::ReadFinished { .. }));
    let reports: Vec<&ModuleReport> = seen.iter().filter_map(|e| if let Event::Module(r) = e { Some(r) } else { None }).collect();
    assert_eq!(reports.len(), cx5().modules().len());
    let of = |short: &str| *reports.iter().find(|r| r.module.short == short).unwrap();
    assert_eq!(of("PCM").codes[0].code, "P0456");
    assert_eq!(of("DSC").codes[0].code, "U0235");
    assert_eq!(of("RCM").outcome, Outcome::Read);
    assert_eq!(of("AWD").outcome, Outcome::Silent);
    assert!(of("IC").readings.iter().any(|(_, value)| value.contains("bar")), "{:?}", of("IC").readings);
    assert!(of("TCM").readings.iter().any(|(_, value)| value.contains("84")), "{:?}", of("TCM").readings);

    // Of everything sent to the car, nothing writes; and the airbags are only asked for their codes and
    // data.
    for event in &seen {
        if let Event::Traffic { sent: true, text } = event
            && !text.starts_with("AT")
            && !text.starts_with("ST")
        {
            let service = u8::from_str_radix(&text[..2], 16).unwrap();
            assert!(is_read_service(service), "{text}");
        }
    }
    let Some(Event::ReadFinished { report: Some(path) }) = seen.last() else { panic!("no report") };
    let report = std::fs::read_to_string(path).unwrap();
    assert!(report.contains("Mazda CX-5") && report.contains("sin confirmar en este auto"), "{report}");
    assert!(report.contains("No contestaron") && !report.contains("NAG1"));
}

/// It happened with a 2022 CX-5: with the button pressed once the gearbox answers, but the engine does not.
#[test]
fn half_ignition_is_noticed() {
    let mut simulator = Simulator::cx5();
    simulator.half_on = true;
    let mut adapter = connect(simulator);
    assert_eq!(vehicle::read_vin(&mut adapter).unwrap(), None);
    let scan = |adapter: &mut Adapter| -> Vec<ModuleReport> { cx5().modules().iter().map(|m| vehicle::scan(adapter, m).unwrap()).collect() };
    let half = scan(&mut adapter);
    assert!(half.iter().any(|r| r.module == TCM && r.outcome == Outcome::Read));
    assert!(vehicle::half_on(&half));
    let mut adapter = connect(Simulator::cx5());
    vehicle::read_vin(&mut adapter).unwrap();
    assert!(!vehicle::half_on(&scan(&mut adapter)));
}

#[test]
fn what_only_the_wrangler_has_is_refused_in_another_car() {
    let session = Session::start("solo-wrangler");
    session.ask(Command::Connect(Target::SimulatedCx5), |e| matches!(e, Event::Odometer(_)));
    let writes = |events: &[Event]| {
        events.iter().any(|e| matches!(e, Event::Traffic { sent: true, text } if ["10", "27", "3B", "2E", "23"].iter().any(|s| text.starts_with(s))))
    };
    let refused = |events: &[Event]| events.iter().any(|e| matches!(e, Event::Error(why) if why.contains("Wrangler")));
    let backup = session.ask(Command::BackupTcm, |e| matches!(e, Event::BackupFinished { .. }));
    assert!(refused(&backup) && !writes(&backup));
    let change = session.ask(Command::Configure { change: None }, |e| matches!(e, Event::ConfigFinished { .. }));
    assert!(refused(&change) && !writes(&change));
    // Even if someone asks for it, the other control units are not cleared.
    let brakes = cx5().modules().iter().find(|m| m.short == "DSC").unwrap();
    let cleared = session.ask(Command::Clear(brakes), |e| matches!(e, Event::ClearFinished { .. }));
    assert!(!cleared.iter().any(|e| matches!(e, Event::Traffic { sent: true, text } if text.starts_with("14") || text == "04")));
    // The engine is.
    let cleared = session.ask(Command::Clear(PCM), |e| matches!(e, Event::ClearFinished { .. }));
    assert!(matches!(cleared.last(), Some(Event::ClearFinished { result: Some((true, _)) })), "{:?}", cleared.last());
}

#[test]
fn the_chosen_car_is_remembered() {
    let session = Session::start("elegido");
    session.ask(Command::Connect(Target::SimulatedCx5), |e| matches!(e, Event::Odometer(_)));
    let toyota = Family::chosen("Toyota", "RAV4").unwrap();
    let chosen = session.ask(Command::Choose("Toyota".into(), "RAV4".into()), |e| matches!(e, Event::Odometer(_)));
    assert_eq!(family(&chosen), Some(toyota));
    let again = session.ask(Command::Connect(Target::SimulatedCx5), |e| matches!(e, Event::Odometer(_)));
    assert_eq!(family(&again), Some(toyota));
    // The Wrangler's VIN gives it away: another one cannot be chosen.
    session.ask(Command::Connect(Target::Simulator), |e| matches!(e, Event::Odometer(_)));
    let chosen = session.ask(Command::Choose("Toyota".into(), "RAV4".into()), |e| matches!(e, Event::Odometer(_)));
    assert_eq!(family(&chosen), Some(Family::Wrangler));
}

#[test]
fn cars_with_long_addresses_or_a_slower_network_are_found() {
    for slow in [false, true] {
        let mut simulator = Simulator::frozen_at(20.0);
        simulator.kind = Kind::Wide { slow };
        simulator.vin = "2HGFC2F50KH000000";
        let mut adapter = connect(simulator);
        assert_eq!(vehicle::read_vin(&mut adapter).unwrap().as_deref(), Some("2HGFC2F50KH000000"), "lento: {slow}");
        assert_eq!(adapter.family().and_then(Family::brand), Some("Honda"));
        let report = vehicle::scan(&mut adapter, PCM).unwrap();
        assert_eq!((report.outcome, report.address.tx), (Outcome::Read, 0x18DA_10F1));
        assert_eq!(vehicle::scan(&mut adapter, TCM).unwrap().outcome, Outcome::Silent);
    }
}

#[test]
fn a_basic_adapter_is_enough_to_read() {
    for kind in [Kind::Cx5, Kind::Wrangler] {
        let mut simulator = Simulator::cx5();
        simulator.kind = kind;
        simulator.basic_adapter = true;
        let mut adapter = connect(simulator);
        assert_eq!(vehicle::read_vin(&mut adapter).unwrap().as_deref(), Some(CX5_VIN));
        for module in cx5().modules() {
            vehicle::scan(&mut adapter, module).unwrap();
        }
        assert_eq!(vehicle::scan(&mut adapter, PCM).unwrap().outcome, Outcome::Read);
    }
}

#[test]
fn every_library_question_only_reads() {
    let mut total = 0;
    for brand in library::brands() {
        for model in library::models(brand) {
            let car = library::find(brand, model).unwrap();
            for module in car.modules() {
                for question in car.questions(module.address, None) {
                    assert!(is_read_service(question.bytes[0]) && question.bytes.len() <= 7, "{brand} {model} {:02X?}", question.bytes);
                    total += 1;
                }
            }
        }
    }
    assert!(total > 10_000, "{total}");
}

/// On the real CX-5 five control units answered on both networks: each is a single one.
#[test]
fn the_same_computer_on_both_networks_counts_once() {
    let on = |key| vehicle::other(key, cx5()).unwrap();
    let (first, second) = (on(0x1733), on(0x2733));
    assert_eq!(first.name, "Climatización");
    assert!(vehicle::is_repeated(second, [first.address.tx]) && !vehicle::is_repeated(second, [0x736]));
    assert!(!vehicle::is_repeated(first, [first.address.tx]));
    // The name is Mazda's: in another make there is no guessing.
    assert_eq!(vehicle::other(0x1733, Family::chosen("Toyota", "RAV4").unwrap()).unwrap().name, "Computador 733");
}

#[test]
fn the_accent_is_read_even_where_it_speaks_the_old_language() {
    let session = Session::start("accent");
    let accent = Family::chosen("Hyundai", "Accent").unwrap();
    let connected = session.ask(Command::Connect(Target::SimulatedAccent), |e| matches!(e, Event::Odometer(_)));
    assert_eq!(family(&connected), Some(accent));
    assert!(matches!(connected.last(), Some(Event::Odometer(Some(km))) if *km == f64::from(ACCENT_ODOMETER)), "{:?}", connected.last());
    let seen = session.ask(Command::ReadAll, |e| matches!(e, Event::ReadFinished { .. }));
    let reports: Vec<&ModuleReport> = seen.iter().filter_map(|e| if let Event::Module(r) = e { Some(r) } else { None }).collect();
    let of = |short: &str| *reports.iter().find(|r| r.module.short == short).unwrap();
    assert_eq!(of("PCM").codes[0].code, "P0302");
    assert_eq!(of("ESC").codes[0].code, "C1200");
    assert_eq!(of("SRS").outcome, Outcome::Read);
    assert_eq!(of("SMK").outcome, Outcome::Silent);
    assert!(of("TCM").readings.iter().any(|(_, value)| value.contains("84")), "{:?}", of("TCM").readings);
    // The brakes and steering are not tried with unconfirmed data.
    for tx in [0x7D1, 0x7D4] {
        let address = accent.modules().iter().find(|m| m.address.tx == tx).unwrap().address;
        let Family::Library(car) = accent else { unreachable!() };
        assert!(car.questions(address, None).iter().flat_map(|q| &q.signals).all(|s| !s.name().contains("sin confirmar")));
    }
    // Another year is a different car on the outside.
    use openobd::{shape::Body, vehicle::body};
    assert_eq!(body(accent, None), Some(Body::Accent));
    assert_eq!(body(accent, Some("KMHC00000M0000000")), body(accent, None));
}
