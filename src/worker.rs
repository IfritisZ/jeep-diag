//! The thread that talks to the car. The screen sends it commands and receives events, so it never freezes
//! waiting for an answer.

use crate::lang::Text;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Instant;

use chrono::Local;

use crate::backup;
use crate::car::Car;
use crate::checks::Check;
use crate::clear;
use crate::elm::{Adapter, AdapterInfo, Bus, Direction, RequestError};
use crate::explore::{self, Answer, Finding};
use crate::knowledge::{Knowledge, Named, Store};
use crate::learn::{self, Learned};
use crate::link::{Link, SerialLink, WifiLink};
use crate::live::{Poller, Sample};
use crate::odometer;
use crate::request::hex;
use crate::recorder::{FullReport, Session};
use crate::settings::{self, Change, Config, SETTINGS, Setting};
use crate::sim::Simulator;
use crate::vehicle::{self, EngineSnapshot, Family, Module, ModuleReport, Outcome, model_year};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A port on this computer, or a network address if it contains ":".
    Port(String),
    Simulator,
    /// A made-up Mazda CX-5.
    SimulatedCx5,
    /// A made-up Hyundai Accent.
    SimulatedAccent,
}

/// A car the simulator can play. Adding one here is enough for the window and the command line.
pub struct SimulatedCar {
    /// What it is called after `--simulator`.
    pub id: &'static str,
    pub label: Text,
    pub target: Target,
}

impl Target {
    pub const SIMULATED: [SimulatedCar; 3] = [
        SimulatedCar { id: "wrangler", label: Text::new("Jeep Wrangler, with a failing gearbox", "Jeep Wrangler, con la caja fallando"), target: Self::Simulator },
        SimulatedCar { id: "cx5", label: Text::same("Mazda CX-5"), target: Self::SimulatedCx5 },
        SimulatedCar { id: "accent", label: Text::same("Hyundai Accent"), target: Self::SimulatedAccent },
    ];

    pub fn is_simulated(&self) -> bool {
        !matches!(self, Self::Port(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Connect(Target),
    Disconnect,
    /// Which car it is, when the VIN does not say: make and model.
    Choose(String, String),
    ReadAll,
    /// Reads a single module again.
    ReadModule(&'static Module),
    /// Clears a module's codes, after saving a report.
    Clear(&'static Module),
    /// Saves a copy of the gearbox software (TCM). Only reads, does not write.
    BackupTcm,
    /// Reads the car's options and, if asked, turns one on or off.
    Configure { change: Option<(Choice, bool)> },
    /// Saves how a control unit is before something is changed in it.
    Photo(&'static Module),
    /// Looks for what changed since the snapshot.
    Compare(&'static Module),
    Learn(Learned),
    Unlearn(Learned),
    /// Records; for a guided test, it reads what that test needs more often.
    StartLive(Option<Check>),
    /// Shows which of a module's data change. If it is not yet known which ones it returns, or if asked
    /// again, it searches for them first.
    Explore { module: &'static Module, search: bool },
    /// Looks for control units that are not in the app's list.
    Discover,
    /// Finds which value holds the number the dashboard shows.
    FindOdometer { km: u32 },
    Name(Named),
    Forget(Named),
    /// Stops the recording or exploration in progress.
    Stop,
    Mark,
}

/// An option that can be changed: one the app ships with, or learned from this car.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Known(&'static Setting),
    Learned(Learned),
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Known(setting) => &setting.name,
            Self::Learned(learned) => &learned.name,
        }
    }

    pub fn state(&self, on: bool) -> &'static str {
        match self {
            Self::Known(setting) => setting.state(on).get(),
            Self::Learned(_) if on => t!("changed", "cambiada"),
            Self::Learned(_) => t!("as it was", "como estaba"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Connected { adapter: AdapterInfo, simulated: bool, folder: PathBuf },
    Disconnected,
    ReadStarted,
    Reading { module: &'static Module, step: usize, total: usize },
    Vin(Option<String>),
    /// Which car is going to be read. Its control units depend on it.
    Family(Family),
    Odometer(Option<f64>),
    Engine(EngineSnapshot),
    Module(ModuleReport),
    ReadFinished { report: Option<PathBuf> },
    ClearStarted { module: &'static Module },
    /// How it ended up, and whether it is clean. Nothing, if it did not get to clear.
    ClearFinished { result: Option<(bool, String)> },
    BackupStarted,
    /// How many bytes of the gearbox software have been copied.
    BackupProgress { bytes: usize },
    /// Where the copy was saved and its size. Nothing, if it was not possible.
    BackupFinished { saved: Option<(PathBuf, usize)> },
    ConfigStarted,
    /// The TIPM configuration and what changed since the first reading.
    Config { config: Config, changes: Vec<String> },
    /// How many values are in the snapshot. Nothing, if it did not finish.
    PhotoTaken { module: &'static Module, count: Option<usize> },
    /// What can be learned, and what changed but is not usable.
    Compared { module: &'static Module, found: Vec<Learned>, other: Vec<String> },
    /// How the change ended, and whether it worked. Nothing, if it was only read.
    ConfigFinished { result: Option<(bool, String)> },
    /// What is known about this car changed.
    Learned(Knowledge),
    Discovering { done: usize, total: usize, found: usize },
    DiscoverFinished { found: Option<usize> },
    ExploreStarted { module: &'static Module },
    Exploring { done: usize, total: usize, found: usize },
    /// The search finished; from here on the changes arrive.
    Explored { findings: Vec<Finding>, file: Option<PathBuf> },
    Changed { index: usize, data: Vec<u8> },
    ExploreFinished,
    /// It finished looking for the odometer, and in which control unit it found it.
    OdometerSearched { found: Option<&'static Module> },
    LiveStarted { file: PathBuf, gearbox: bool, names: Vec<Named> },
    Sample(Sample),
    LiveStopped { rows: usize },
    Traffic { sent: bool, text: String },
    Error(String),
}

/// 115200 is what the vLinker FS and OBDLinks use; 38400 and 9600, many ELM327s; the others, in case it was
/// changed. Over Bluetooth it makes no difference.
const BAUD_RATES: [u32; 5] = [115_200, 38_400, 9_600, 500_000, 1_000_000];

const NO_CAR: Text = Text::new("The adapter works, but the car does not answer. Turn the key to ON (or start the engine), check that the cable is fully in and read again.", "El adaptador funciona, pero el auto no contesta. Pon la llave en ON (o enciende el motor), \
                      revisa que el cable esté bien metido y vuelve a leer.");

type Notify = Arc<dyn Fn(Event) + Send + Sync>;

pub fn spawn(root: PathBuf, notify: impl Fn(Event) + Send + Sync + 'static) -> Sender<Command> {
    let (sender, commands) = mpsc::channel();
    let notify: Notify = Arc::new(notify);
    std::thread::spawn(move || {
        let mut worker = Worker { root, notify, commands, connection: None };
        while let Ok(command) = worker.commands.recv() {
            worker.handle(command);
        }
    });
    sender
}

struct Connection {
    adapter: Adapter,
    info: AdapterInfo,
    session: Session,
    store: Store,
}

/// What was requested in the middle of a long job.
#[derive(Default)]
struct Asked {
    stop: bool,
    mark: bool,
}

struct Worker {
    root: PathBuf,
    notify: Notify,
    commands: Receiver<Command>,
    connection: Option<Connection>,
}

impl Worker {
    fn tell(&self, event: Event) {
        (self.notify)(event);
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Connect(target) => match self.connect(&target) {
                Ok(connection) => {
                    self.tell(Event::Connected {
                        adapter: connection.info.clone(),
                        simulated: target.is_simulated(),
                        folder: connection.session.folder.clone(),
                    });
                    self.connection = Some(connection);
                    self.with_connection(|w, c| w.recall_from_car(&mut c.adapter, &mut c.store));
                }
                Err(why) => {
                    self.tell(Event::Error(why));
                    self.tell(Event::Disconnected);
                }
            },
            Command::Disconnect => {
                self.connection = None;
                self.tell(Event::Disconnected);
            }
            Command::Choose(brand, model) => self.with_connection(|w, c| w.choose(c, brand, model)),
            Command::ReadAll => self.with_connection(Self::read_all),
            Command::ReadModule(module) => self.with_connection(|w, c| w.read_module(c, module)),
            Command::Clear(module) => self.with_connection(|w, c| {
                w.tell(Event::ClearStarted { module });
                let result = w.clear(c, module);
                w.tell(Event::ClearFinished { result: result.as_ref().ok().cloned().flatten() });
                result.map(drop)
            }),
            Command::BackupTcm => self.with_connection(|w, c| {
                w.tell(Event::BackupStarted);
                let result = w.backup_tcm(c);
                w.tell(Event::BackupFinished { saved: result.as_ref().ok().cloned().flatten() });
                result.map(drop)
            }),
            Command::Configure { change } => self.with_connection(|w, c| {
                w.tell(Event::ConfigStarted);
                let result = w.configure(c, change);
                w.tell(Event::ConfigFinished { result: result.as_ref().ok().cloned().flatten() });
                result.map(drop)
            }),
            Command::StartLive(check) => self.with_connection(|w, c| w.live(c, check)),
            Command::Explore { module, search } => self.with_connection(|w, c| {
                let result = w.explore(c, module, search);
                w.tell(Event::ExploreFinished);
                result
            }),
            Command::FindOdometer { km } => self.with_connection(|w, c| {
                let result = w.find_odometer(c, km);
                w.tell(Event::ExploreFinished);
                if let Ok(Some(found)) = result {
                    w.tell(Event::OdometerSearched { found });
                }
                result.map(drop)
            }),
            Command::Discover => self.with_connection(|w, c| {
                let result = w.discover(c);
                w.tell(Event::DiscoverFinished { found: result.as_ref().ok().copied().flatten() });
                result.map(drop)
            }),
            Command::Photo(module) => self.with_connection(|w, c| {
                let count = w.photo(c, module);
                w.tell(Event::ExploreFinished);
                w.tell(Event::PhotoTaken { module, count: count.as_ref().ok().copied().flatten() });
                count.map(drop)
            }),
            Command::Compare(module) => self.with_connection(|w, c| {
                let result = w.compare(c, module);
                w.tell(Event::ExploreFinished);
                if let Ok(Some((found, other))) = &result {
                    w.tell(Event::Compared { module, found: found.clone(), other: other.clone() });
                }
                result.map(drop)
            }),
            Command::Name(_) | Command::Forget(_) | Command::Learn(_) | Command::Unlearn(_) => self.with_connection(|w, c| {
                w.learn(&mut c.store, command);
                Ok(())
            }),
            Command::Stop | Command::Mark => {}
        }
    }

    fn connect(&self, target: &Target) -> Result<Connection, String> {
        let simulated = target.is_simulated();
        let wifi = matches!(target, Target::Port(name) if name.contains(':'));
        let session = Session::create(&self.root, simulated, Local::now())
            .map_err(|e| tf!("Could not create the records folder in {}: {e}", "No pude crear la carpeta de registros en {}: {e}", self.root.display()))?;
        let mut last_error = String::new();
        let speeds: &[u32] = if simulated || wifi { &BAUD_RATES[..1] } else { &BAUD_RATES };
        for &baud in speeds {
            let link: Box<dyn Link> = match target {
                Target::Simulator => Box::new(Simulator::real_time()),
                Target::SimulatedCx5 => Box::new(Simulator::cx5()),
                Target::SimulatedAccent => Box::new(Simulator::accent()),
                Target::Port(name) if wifi => Box::new(WifiLink::open(name)?),
                Target::Port(name) => Box::new(SerialLink::open(name, baud)?),
            };
            let mut file = session.traffic_file().map_err(|e| e.to_string())?;
            let notify = Arc::clone(&self.notify);
            let log = Box::new(move |direction, text: &str| {
                let sent = direction == Direction::Sent;
                let arrow = if sent { '→' } else { '←' };
                // If the disk fails, it is still worth reading the car.
                let _ = writeln!(file, "{} {arrow} {text}", Local::now().format("%H:%M:%S%.3f"));
                notify(Event::Traffic { sent, text: text.to_owned() });
            });
            match Adapter::start(link, log) {
                Ok((mut adapter, info)) => {
                    // Its VIN gives the make but not the model: on a real car, the person chooses it.
                    if *target == Target::SimulatedAccent {
                        adapter.assumed = Family::chosen("Hyundai", "Accent");
                    }
                    return Ok(Connection { adapter, info, session, store: Store::default() });
                }
                Err(why) => last_error = why,
            }
        }
        Err(tf!("The port opened, but no compatible adapter answers ({last_error}).", "El puerto abrió, pero no contesta un adaptador compatible ({last_error})."))
    }

    fn with_connection(&mut self, job: impl FnOnce(&Self, &mut Connection) -> Result<(), RequestError>) {
        let Some(mut connection) = self.connection.take() else {
            self.tell(Event::Error(t!("Connect the adapter first.", "Primero conecta el adaptador.").into()));
            return;
        };
        match job(self, &mut connection) {
            Ok(()) => self.connection = Some(connection),
            Err(RequestError::Bus(why)) => {
                self.tell(Event::Error(format!("{NO_CAR} ({why})")));
                self.connection = Some(connection);
            }
            Err(why) => {
                self.tell(Event::Error(tf!("The connection was lost: {why}.", "Se perdió la conexión: {why}.")));
                self.tell(Event::Disconnected);
            }
        }
    }

    fn read_all(&self, connection: &mut Connection) -> Result<(), RequestError> {
        self.tell(Event::ReadStarted);
        let result = self.read_everything(connection);
        if result.is_err() {
            self.tell(Event::ReadFinished { report: None });
        }
        result
    }

    fn read_everything(&self, connection: &mut Connection) -> Result<(), RequestError> {
        let Connection { adapter, info, session, store } = connection;
        info.voltage = adapter.voltage();
        let (vin, family) = self.identify(adapter, store)?;
        let year = vin.as_deref().and_then(model_year);
        let odometer = odometer::read_from(adapter, &store.known, year)?;
        self.tell(Event::Odometer(odometer));
        let others: Vec<_> = store.known.others.iter().filter_map(|a| vehicle::other(*a, family)).collect();
        // The ones recorded twice, once per network, are read once.
        let main: Vec<u32> = others.iter().filter(|m| m.address.bus == Bus::Main).map(|m| m.address.tx).collect();
        let others: Vec<_> = others.into_iter().filter(|m| !vehicle::is_repeated(m, main.iter().copied())).collect();
        let total = family.modules().len() + others.len();
        let mut modules = Vec::with_capacity(total);
        for (step, module) in family.modules().iter().chain(others).enumerate() {
            self.tell(Event::Reading { module, step, total });
            let mut report = vehicle::scan(adapter, module)?;
            if report.outcome != Outcome::Silent {
                report.readings = vehicle::readings(adapter, module, year, false, || !self.interrupted(store))?;
            }
            self.tell(Event::Module(report.clone()));
            modules.push(report);
        }
        // The first time, saves how it comes configured: wheels and axle ratio go in the drawing.
        let is_jk = family == Family::Wrangler && adapter.generation != Some(vehicle::Generation::Jl);
        if is_jk && store.vin.is_some() && store.known.config.is_empty() {
            store.known.config = settings::read_config(adapter)?;
            if !store.known.config.is_empty() {
                self.keep(store);
            }
        }
        let engine = vehicle::engine_snapshot(adapter)?;
        self.tell(Event::Engine(engine.clone()));

        if modules.iter().all(|m| m.outcome == Outcome::Silent) {
            self.tell(Event::Error(NO_CAR.get().into()));
        }
        let report = FullReport {
            when: Local::now(),
            car: Car { family, vin: vin.as_deref(), adapter: info, odometer, known: &store.known },
            engine: &engine,
            modules: &modules,
        };
        let report = match session.write_report(&report) {
            Ok(path) => Some(path),
            Err(e) => {
                self.tell(Event::Error(tf!("I read the car, but could not save the report: {e}", "Leí el auto, pero no pude guardar el informe: {e}")));
                None
            }
        };
        self.tell(Event::ReadFinished { report });
        Ok(())
    }

    fn read_module(&self, connection: &mut Connection, module: &'static Module) -> Result<(), RequestError> {
        self.tell(Event::Reading { module, step: 0, total: 1 });
        let Connection { adapter, store, .. } = connection;
        let result = self.read_one(adapter, store, module);
        self.tell(Event::ReadFinished { report: None });
        result
    }

    fn read_one(&self, adapter: &mut Adapter, store: &mut Store, module: &'static Module) -> Result<(), RequestError> {
        let mut report = vehicle::scan(adapter, module)?;
        self.tell(Event::Module(report.clone()));
        if report.outcome != Outcome::Silent {
            let year = store.vin.as_deref().and_then(model_year);
            report.readings = vehicle::readings(adapter, module, year, true, || !self.interrupted(store))?;
            self.tell(Event::Module(report));
        }
        if module == vehicle::PCM {
            self.tell(Event::Engine(vehicle::engine_snapshot(adapter)?));
        }
        Ok(())
    }

    fn interrupted(&self, store: &mut Store) -> bool {
        self.attend(store).stop
    }

    /// Finds out which car it is: from the VIN, or from what the person chose before.
    fn identify(&self, adapter: &mut Adapter, store: &mut Store) -> Result<(Option<String>, Family), RequestError> {
        let vin = vehicle::read_vin(adapter)?;
        if vin.is_some() && vin != store.vin && store.vin.is_some() {
            // The adapter was plugged into another car.
            adapter.assumed = None;
        }
        self.tell(Event::Vin(vin.clone()));
        self.recall(store, vin.clone());
        if let Some((brand, model)) = &store.known.car {
            adapter.assumed = Family::chosen(brand, model);
        }
        vehicle::settle_family(adapter, store.vin.as_deref());
        let family = adapter.family.unwrap_or(Family::Other);
        self.tell(Event::Family(family));
        Ok((vin, family))
    }

    fn choose(&self, connection: &mut Connection, brand: String, model: String) -> Result<(), RequestError> {
        let Connection { adapter, store, .. } = connection;
        let Some(family) = Family::chosen(&brand, &model) else { return Ok(()) };
        adapter.assumed = Some(family);
        store.known.car = Some((brand, model));
        // Without a VIN it only counts for this connection, and it is worth looking for it where that make
        // stores it.
        self.identify(adapter, store)?;
        self.keep(store);
        let year = store.vin.as_deref().and_then(model_year);
        self.tell(Event::Odometer(odometer::read_from(adapter, &store.known, year)?));
        Ok(())
    }

    /// What the app can only do on the Wrangler JK is not attempted on another car.
    fn must_be_wrangler(&self, adapter: &Adapter) -> bool {
        let is = adapter.family == Some(Family::Wrangler);
        if !is {
            self.tell(Event::Error(t!("This is only for the Jeep Wrangler JK. I did nothing on this car.", "Esto es solo para el Jeep Wrangler JK. En este auto no hice nada.").into()));
        }
        is
    }

    /// Saves what is there, clears, and reads again. If something does not add up before clearing, it does
    /// not clear.
    fn clear(
        &self,
        connection: &mut Connection,
        module: &'static Module,
    ) -> Result<Option<(bool, String)>, RequestError> {
        let Connection { adapter, info, session, store } = connection;
        let give_up = |why: String| {
            self.tell(Event::Error(tf!("I cleared nothing. {why}", "No borré nada. {why}")));
            Ok(None)
        };
        const NOT_OFF: Text = Text::new("To clear, the car has to be stopped, with the key ON and the engine off, and the engine does not confirm it.", "Para borrar, el auto tiene que estar detenido, con la llave en ON y el motor apagado, \
                               y el motor no lo confirma.");
        if !clear::is_allowed(module) {
            return give_up(t!("This control unit's codes are not touched from this app.", "Los códigos de ese computador no se tocan desde esta app.").into());
        }
        if !clear::engine_is_off(adapter)? {
            return give_up(NOT_OFF.get().into());
        }
        self.recall_from_car(adapter, store)?;
        let before = vehicle::scan(adapter, module)?;
        if before.outcome != Outcome::Read {
            self.tell(Event::Module(before));
            return give_up(t!("Could not read its codes, and nothing is cleared that could not be saved first.", "No pude leer sus códigos, y no se borra algo que no se pudo guardar antes.").into());
        }
        let is_engine = module == vehicle::PCM;
        let family = adapter.family.unwrap_or(Family::Other);
        let odometer = odometer::read_from(adapter, &store.known, store.vin.as_deref().and_then(model_year))?;
        let engine = if is_engine { vehicle::engine_snapshot(adapter)? } else { EngineSnapshot::default() };
        let report = FullReport {
            when: Local::now(),
            car: Car { family, vin: store.vin.as_deref(), adapter: info, odometer, known: &store.known },
            engine: &engine,
            modules: std::slice::from_ref(&before),
        };
        let mut backup = match session.backup(module, &report) {
            Ok(file) => file,
            Err(e) => return give_up(tf!("Could not save the report beforehand: {e}", "No pude guardar el informe de antes: {e}")),
        };
        let Some(cleared) = clear::clear(adapter, &before)? else { return give_up(NOT_OFF.get().into()) };
        self.tell(Event::Module(cleared.after.clone()));
        let mut text = cleared.text();
        if is_engine {
            let engine = vehicle::engine_snapshot(adapter)?;
            match engine.warning_light {
                Some(false) => text.push_str(t!(" The check engine light is now off.", " El check engine quedó apagado.")),
                Some(true) => text.push_str(t!(" The check engine light is still on.", " El check engine sigue encendido.")),
                None => {}
            }
            self.tell(Event::Engine(engine));
        }
        // The earlier report is already safe; this only adds the result.
        let _ = writeln!(backup, "{}", tf!("\n== Clear command sent at {} ==\n{text}", "\n== Se mandó borrar a las {} ==\n{text}", Local::now().format("%H:%M:%S")));
        Ok(Some((cleared.is_clean(), text)))
    }

    /// Unlocks the gearbox and copies its software to a file. Only reads.
    fn backup_tcm(&self, connection: &mut Connection) -> Result<Option<(PathBuf, usize)>, RequestError> {
        let Connection { adapter, session, store, .. } = connection;
        self.recall_from_car(adapter, store)?;
        if !self.must_be_wrangler(adapter) {
            return Ok(None);
        }
        // It is thousands of reads: only with the car stopped and the key ON.
        if !self.must_be_stopped(adapter)? {
            return Ok(None);
        }
        let mut shown = 0u32;
        let tick = |done: u32| -> bool {
            if done == 0 || done - shown >= 8192 {
                self.tell(Event::BackupProgress { bytes: done as usize });
                shown = done;
            }
            !self.attend(store).stop
        };
        let dump = match backup::run(adapter, vehicle::TCM.address, tick) {
            Ok(dump) => dump,
            Err(backup::BackupError::Stopped) => return Ok(None),
            Err(backup::BackupError::Link(e)) => return Err(e),
            Err(other) => {
                self.tell(Event::Error(other.message()));
                return Ok(None);
            }
        };
        match session.tcm_dump(dump.start, &dump.bytes) {
            Ok(path) => Ok(Some((path, dump.bytes.len()))),
            Err(e) => {
                self.tell(Event::Error(tf!("I copied the software, but could not save it: {e}", "Copié el programa, pero no pude guardarlo: {e}")));
                Ok(None)
            }
        }
    }

    /// Reads and backs up the TIPM configuration; if asked, changes one option and reads again. Without a
    /// backup on disk nothing is written.
    fn configure(
        &self,
        connection: &mut Connection,
        change: Option<(Choice, bool)>,
    ) -> Result<Option<(bool, String)>, RequestError> {
        let Connection { adapter, session, store, .. } = connection;
        let give_up = |why: String| {
            self.tell(Event::Error(why));
            Ok(None)
        };
        self.recall_from_car(adapter, store)?;
        if !self.must_be_wrangler(adapter) {
            return Ok(None);
        }
        if store.vin.is_none() {
            return give_up(t!("Could not read the VIN, and without it I do not know which car the backup would be from.", "No pude leer el número de chasis, y sin él no sé de qué auto sería el respaldo.").into());
        }
        if adapter.generation == Some(vehicle::Generation::Jl) {
            return give_up(t!("This is for the Wrangler JK. This car stores its options differently.", "Esto es para el Wrangler JK. Este auto guarda sus opciones de otra forma.").into());
        }
        if !clear::engine_is_off(adapter)? {
            return give_up(t!("For this the car has to be stopped, with the key ON and the engine off, and the engine does not confirm it.", "Para esto el auto tiene que estar detenido, con la llave en ON y el motor apagado, \
                            y el motor no lo confirma.").into());
        }
        let saved = self.save_config(adapter, session, store)?;
        let Some((choice, on)) = change else {
            return match saved {
                Ok(()) => Ok(None),
                Err(why) => give_up(why),
            };
        };
        if let Err(why) = saved {
            return give_up(tf!("I changed nothing. {why}", "No cambié nada. {why}"));
        }
        let (edit, saved) = match &choice {
            Choice::Known(setting) => (Some(setting.edit(on)), setting.is_saved(&store.known.config)),
            // Its backup is the snapshot, and the app only sets one of the two values it already had.
            Choice::Learned(learned) => {
                let photo = store.known.photos.get(&learned.module).into_iter().flatten();
                (learned.edit(on), photo.clone().any(|f| f.question == [0x21, learned.block]))
            }
        };
        let Some(edit) = edit else { return give_up(t!("That option cannot be changed.", "Esa opción no se puede cambiar.").into()) };
        let change = settings::change(adapter, edit, saved)?;
        // Shows how it ended up, and records it.
        if let Err(why) = self.save_config(adapter, session, store)? {
            self.tell(Event::Error(why));
        }
        let (name, state) = (choice.name(), choice.state(on));
        Ok(Some(match change {
            Change::Done => (true, tf!("{name}: {state}. Changed and verified.", "{name}: {state}. Cambiado y comprobado.")),
            Change::Already => (true, tf!("{name}: {state}. It was already like that, I changed nothing.", "{name}: {state}. Ya estaba así, no cambié nada.")),
            Change::Unchanged(why) => (false, tf!("It was not changed. {why} The configuration is the same as before.", "No quedó cambiado. {why} La configuración es la misma de antes.")),
            Change::Uncertain { before, why } => (
                false,
                tf!("{why} Check that everything works and read the configuration again. Before, it was {}.", "{why} Revisa que todo funcione y vuelve a leer la configuración. Antes era {}.", hex(&before)),
            ),
        }))
    }

    /// Options are learned with the car stopped and knowing where the odometer is, so it is never mistaken
    /// for one. `None` if it cannot go on.
    fn ready_to_learn(
        &self,
        adapter: &mut Adapter,
        store: &mut Store,
        module: &'static Module,
    ) -> Result<Option<f64>, RequestError> {
        if !learn::is_allowed(module) || !self.must_be_stopped(adapter)? {
            return Ok(None);
        }
        self.recall_from_car(adapter, store)?;
        if !self.must_be_wrangler(adapter) {
            return Ok(None);
        }
        if store.vin.is_none() {
            self.tell(Event::Error(t!("Could not read the VIN, and without it I do not know which car the snapshot is from.", "No pude leer el número de chasis, y sin él no sé de qué auto es la foto.").into()));
            return Ok(None);
        }
        let odometer = odometer::read_from(adapter, &store.known, None)?.filter(|km| *km >= f64::from(odometer::LEAST));
        if odometer.is_none() {
            self.tell(Event::Error(t!("First locate the odometer: in Summary, \"Find it\". That way the app never mistakes it for an option.", "Primero ubica el odómetro: en Resumen, «Buscarlo». Así la app nunca lo confunde con una opción.").into()));
        }
        Ok(odometer)
    }

    /// A control unit's values that do not move by themselves. `None` if it was stopped.
    fn steady(
        &self,
        adapter: &mut Adapter,
        store: &mut Store,
        module: &'static Module,
    ) -> Result<Option<Vec<Finding>>, RequestError> {
        self.tell(Event::ExploreStarted { module });
        let Some(findings) = self.gather(adapter, store, module, false)? else { return Ok(None) };
        let total = findings.len();
        learn::steady(adapter, module, findings, |done| {
            self.tell(Event::Exploring { done, total, found: total });
            !self.attend(store).stop
        })
    }

    fn photo(&self, connection: &mut Connection, module: &'static Module) -> Result<Option<usize>, RequestError> {
        let Connection { adapter, store, .. } = connection;
        if self.ready_to_learn(adapter, store, module)?.is_none() {
            return Ok(None);
        }
        let Some(findings) = self.steady(adapter, store, module)? else { return Ok(None) };
        let count = findings.len();
        if count == 0 {
            self.tell(Event::Error(t!("This control unit returned no data that can be compared.", "Este computador no entregó datos que se puedan comparar.").into()));
            return Ok(None);
        }
        store.known.photos.insert(module.short.to_owned(), findings);
        self.keep(store);
        Ok(Some(count))
    }

    #[allow(clippy::type_complexity)]
    fn compare(
        &self,
        connection: &mut Connection,
        module: &'static Module,
    ) -> Result<Option<(Vec<Learned>, Vec<String>)>, RequestError> {
        let Connection { adapter, store, .. } = connection;
        let Some(km) = self.ready_to_learn(adapter, store, module)? else { return Ok(None) };
        let Some(photo) = store.known.photos.get(module.short).cloned() else { return Ok(None) };
        let Some(now) = self.steady(adapter, store, module)? else { return Ok(None) };
        Ok(Some(learn::compare(module, km, &photo, &now)))
    }

    /// Reads the configuration, saves it and compares it with the first one. The inner error is from the
    /// disk or from a TIPM that does not answer as expected.
    fn save_config(
        &self,
        adapter: &mut Adapter,
        session: &mut Session,
        store: &mut Store,
    ) -> Result<Result<(), String>, RequestError> {
        let config = settings::read_config(adapter)?;
        for (block, data) in &config {
            store.known.config.entry(*block).or_insert_with(|| data.clone());
        }
        let changes = settings::differences(&store.known.config, &config);
        self.tell(Event::Config { config: config.clone(), changes: changes.clone() });
        self.tell(Event::Learned(store.known.clone()));
        if SETTINGS.iter().all(|s| s.is_on(&config).is_none()) {
            return Ok(Err(t!("The TIPM did not return the configuration as the app knows it.", "La central no entregó la configuración como la app la conoce.").into()));
        }
        let written = store.save().and_then(|()| session.config_file(&config, &changes));
        Ok(written.map_err(|e| tf!("Could not save the backup of the configuration: {e}", "No pude guardar el respaldo de la configuración: {e}")))
    }

    /// Brings in what was already known about this car.
    fn recall(&self, store: &mut Store, vin: Option<String>) {
        if vin.is_none() || vin == store.vin {
            return;
        }
        match Store::open(&self.root, vin) {
            Ok(mut opened) => {
                // What was learned before knowing the VIN is from this same car.
                if store.vin.is_none() {
                    opened.known.absorb(std::mem::take(&mut store.known));
                }
                *store = opened;
                self.tell(Event::Learned(store.known.clone()));
            }
            // Without a file nothing is saved, so the one that could not be read is not overwritten either.
            Err(e) => self.tell(Event::Error(tf!("Could not read what was already known about this car: {e}", "No pude leer lo que ya se sabía de este auto: {e}"))),
        }
    }

    /// Finds out which car it is, if not known yet.
    fn recall_from_car(&self, adapter: &mut Adapter, store: &mut Store) -> Result<(), RequestError> {
        if store.vin.is_none() {
            let (vin, _) = self.identify(adapter, store)?;
            let year = vin.as_deref().and_then(model_year);
            self.tell(Event::Odometer(odometer::read_from(adapter, &store.known, year)?));
        }
        Ok(())
    }

    fn learn(&self, store: &mut Store, command: Command) {
        match command {
            Command::Name(named) => store.known.name(named),
            Command::Forget(named) => store.known.forget(&named),
            Command::Learn(learned) if learned.is_valid() => store.known.learn(learned),
            Command::Unlearn(learned) => store.known.unlearn(&learned),
            _ => return,
        }
        self.keep(store);
    }

    fn keep(&self, store: &Store) {
        self.tell(Event::Learned(store.known.clone()));
        if let Err(e) = store.save() {
            self.tell(Event::Error(tf!("Could not save what was learned about this car: {e}", "No pude guardar lo aprendido de este auto: {e}")));
        }
    }

    /// Handles the commands that arrive in the middle of a long job.
    fn attend(&self, store: &mut Store) -> Asked {
        let mut asked = Asked::default();
        loop {
            match self.commands.try_recv() {
                Ok(Command::Stop | Command::Disconnect) => asked.stop = true,
                Ok(Command::Mark) => asked.mark = true,
                Ok(command) => self.learn(store, command),
                Err(TryRecvError::Empty) => return asked,
                // The window was closed.
                Err(TryRecvError::Disconnected) => return Asked { stop: true, ..asked },
            }
        }
    }

    /// These searches are hundreds of questions: only with the car stopped.
    fn must_be_stopped(&self, adapter: &mut Adapter) -> Result<bool, RequestError> {
        let stopped = explore::is_stopped(adapter)?;
        if !stopped {
            self.tell(Event::Error(
                t!("This can only be done with the car stopped and the key ON, and the engine does not confirm zero speed.", "Esto solo se puede hacer con el auto detenido y la llave en ON, y el motor no confirma velocidad cero.")
                    .into(),
            ));
        }
        Ok(stopped)
    }

    /// Asks at every address the app does not know. Returns how many it found, or nothing if it did not
    /// finish.
    fn discover(&self, connection: &mut Connection) -> Result<Option<usize>, RequestError> {
        let Connection { adapter, store, .. } = connection;
        self.recall_from_car(adapter, store)?;
        let places = vehicle::others(adapter);
        let mut found = 0;
        let mut seen = Vec::new();
        for (done, module) in places.iter().copied().enumerate() {
            if self.attend(store).stop || (done % 32 == 0 && !self.must_be_stopped(adapter)?) {
                return Ok(None);
            }
            self.tell(Event::Discovering { done, total: places.len(), found });
            if vehicle::is_repeated(module, seen.iter().copied()) || !vehicle::may_ask(adapter, module) || !vehicle::is_present(adapter, module)? {
                continue;
            }
            found += 1;
            seen.push(module.address.tx);
            let report = vehicle::scan(adapter, module)?;
            self.tell(Event::Module(report));
            store.known.add_other(module.key());
            self.keep(store);
        }
        Ok(Some(found))
    }

    /// Goes through the control units until it finds the dashboard's number. `None` if it did not finish.
    fn find_odometer(
        &self,
        connection: &mut Connection,
        km: u32,
    ) -> Result<Option<Option<&'static Module>>, RequestError> {
        let Connection { adapter, store, .. } = connection;
        self.recall_from_car(adapter, store)?;
        for module in odometer::places(adapter.family.unwrap_or(Family::Other)) {
            if self.attend(store).stop || !self.must_be_stopped(adapter)? {
                return Ok(None);
            }
            self.tell(Event::ExploreStarted { module });
            if !vehicle::is_present(adapter, module)? {
                continue;
            }
            let Some(findings) = self.gather(adapter, store, module, false)? else { return Ok(None) };
            if let Some(named) = odometer::locate(km, module, &findings) {
                store.known.name(named);
                self.keep(store);
                self.tell(Event::Odometer(odometer::read_from(adapter, &store.known, None)?));
                return Ok(Some(Some(module)));
            }
        }
        Ok(Some(None))
    }

    /// A control unit's data. If it is already known which ones it returns, it goes straight to them, unless
    /// a new search is requested. `None` if it had to stop.
    fn gather(
        &self,
        adapter: &mut Adapter,
        store: &mut Store,
        module: &Module,
        search: bool,
    ) -> Result<Option<Vec<Finding>>, RequestError> {
        let known = store.known.questions.get(module.short).cloned().filter(|_| !search);
        let mut findings = Vec::new();
        for question in known.iter().flatten() {
            if self.attend(store).stop {
                return Ok(None);
            }
            if let Answer::Data(data) = explore::ask(adapter, module, question)? {
                findings.push(Finding { question: question.clone(), data });
            }
        }
        if known.is_none() {
            let Some(found) = self.search(adapter, store, module)? else { return Ok(None) };
            findings = found;
            // If it did not answer this time, what was already known is not deleted.
            if !findings.is_empty() {
                let questions = findings.iter().map(|f| f.question.clone()).collect();
                store.known.questions.insert(module.short.to_owned(), questions);
                self.keep(store);
            }
        }
        Ok(Some(findings))
    }

    /// `None` if it had to stop before finishing.
    fn search(
        &self,
        adapter: &mut Adapter,
        store: &mut Store,
        module: &Module,
    ) -> Result<Option<Vec<Finding>>, RequestError> {
        let services = explore::questions();
        let total = services.iter().map(Vec::len).sum();
        let mut findings: Vec<Finding> = Vec::new();
        let mut before = 0;
        for service in &services {
            let mut silences = 0;
            for (i, question) in service.iter().enumerate() {
                if self.attend(store).stop || (i % 64 == 63 && !self.must_be_stopped(adapter)?) {
                    return Ok(None);
                }
                match explore::ask(adapter, module, question)? {
                    Answer::Data(data) => findings.push(Finding { question: question.clone(), data }),
                    Answer::NoService => break,
                    Answer::Silence => silences += 1,
                    Answer::Nothing => silences = 0,
                }
                if silences >= 4 {
                    break;
                }
                if i % 8 == 0 {
                    self.tell(Event::Exploring { done: before + i, total, found: findings.len() });
                }
            }
            before += service.len();
        }
        Ok(Some(findings))
    }

    fn explore(&self, connection: &mut Connection, module: &'static Module, search: bool) -> Result<(), RequestError> {
        let Connection { adapter, session, store, .. } = connection;
        if !explore::is_allowed(module) {
            self.tell(Event::Error(t!("The airbags are not explored: the app only reads their codes.", "Los airbags no se exploran: la app solo lee sus códigos.").into()));
            return Ok(());
        }
        if !self.must_be_stopped(adapter)? {
            return Ok(());
        }
        self.tell(Event::ExploreStarted { module });
        self.recall_from_car(adapter, store)?;
        let Some(mut findings) = self.gather(adapter, store, module, search)? else { return Ok(()) };
        let mut log = session.exploration_file(module, &findings);
        let file = log.as_ref().ok().map(|(path, _)| path.clone());
        self.tell(Event::Explored { findings: findings.clone(), file });
        if findings.is_empty() {
            return Ok(());
        }
        loop {
            for (index, finding) in findings.iter_mut().enumerate() {
                if self.attend(store).stop {
                    return Ok(());
                }
                let Answer::Data(data) = explore::ask(adapter, module, &finding.question)? else { continue };
                if data != finding.data {
                    if let Ok((_, file)) = &mut log {
                        let now = Local::now().format("%H:%M:%S%.3f");
                        let _ = writeln!(file, "{now}  {}  {}", finding.label(), hex(&data));
                    }
                    finding.data.clone_from(&data);
                    self.tell(Event::Changed { index, data });
                }
            }
        }
    }

    fn live(&self, connection: &mut Connection, check: Option<Check>) -> Result<(), RequestError> {
        let Connection { adapter, session, store, .. } = connection;
        self.recall_from_car(adapter, store)?;
        let mut poller = Poller::probe(adapter, check.and_then(Check::focus), &store.known.names)?;
        let mut recording = match session.new_recording(poller.names()) {
            Ok(recording) => recording,
            Err(e) => {
                self.tell(Event::Error(tf!("Could not create the recording: {e}", "No pude crear la grabación: {e}")));
                return Ok(());
            }
        };
        self.tell(Event::LiveStarted {
            file: recording.path.clone(),
            gearbox: poller.reads_gearbox(),
            names: poller.names().to_vec(),
        });
        let start = Instant::now();
        // While cranking, the engine stops answering for a couple of seconds: that is normal.
        const PATIENCE: f64 = 8.0;
        let mut last_answer = 0.0;
        let mut failed = None;
        loop {
            let asked = self.attend(store);
            if asked.stop {
                break;
            }
            let mut sample = match poller.poll(adapter, start.elapsed().as_secs_f64()) {
                Ok(sample) => sample,
                Err(why) => {
                    failed = Some(why);
                    break;
                }
            };
            sample.marked = asked.mark;
            if sample.values.iter().any(Option::is_some) {
                last_answer = sample.seconds;
            }
            let silent_for = sample.seconds - last_answer;
            if let Err(e) = recording.write(&sample) {
                self.tell(Event::Error(tf!("The recording stopped, could not write to the disk: {e}", "Se detuvo la grabación, no pude escribir en el disco: {e}")));
                break;
            }
            self.tell(Event::Sample(sample));
            if silent_for > PATIENCE {
                self.tell(Event::Error(tf!("The recording stopped. {NO_CAR}", "Se detuvo la grabación. {NO_CAR}")));
                break;
            }
        }
        self.tell(Event::LiveStopped { rows: recording.rows });
        failed.map_or(Ok(()), Err)
    }
}
