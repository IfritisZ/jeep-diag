//! El hilo que habla con el auto. La pantalla le manda órdenes y recibe avisos,
//! así nunca se congela esperando una respuesta.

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
    /// Un puerto de este computador, o una dirección de red si lleva «:».
    Port(String),
    Simulator,
    /// Un Mazda CX-5 inventado.
    SimulatedCx5,
    /// Un Hyundai Accent inventado.
    SimulatedAccent,
}

impl Target {
    pub fn is_simulated(&self) -> bool {
        !matches!(self, Self::Port(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Connect(Target),
    Disconnect,
    /// Qué auto es, cuando el chasis no lo dice: marca y modelo.
    Choose(String, String),
    ReadAll,
    /// Vuelve a leer un solo módulo.
    ReadModule(&'static Module),
    /// Borra los códigos de un módulo, después de guardar un informe.
    Clear(&'static Module),
    /// Guarda una copia del programa de la caja (TCM). Solo lee, no escribe.
    BackupTcm,
    /// Lee las opciones del auto y, si se pide, prende o apaga una.
    Configure { change: Option<(Choice, bool)> },
    /// Guarda cómo está un computador antes de cambiarle algo.
    Photo(&'static Module),
    /// Busca qué cambió desde la foto.
    Compare(&'static Module),
    Learn(Learned),
    Unlearn(Learned),
    /// Graba; si es para una prueba guiada, lee más seguido lo que ella necesita.
    StartLive(Option<Check>),
    /// Muestra qué datos de un módulo cambian. Si aún no se sabe cuáles entrega, o si
    /// se pide de nuevo, primero los busca.
    Explore { module: &'static Module, search: bool },
    /// Busca computadores que no están en la lista de la app.
    Discover,
    /// Busca en qué dato está el número que marca el tablero.
    FindOdometer { km: u32 },
    Name(Named),
    Forget(Named),
    /// Detiene la grabación o la exploración en curso.
    Stop,
    Mark,
}

/// Una opción que se puede cambiar: de las que trae la app, o aprendida en este auto.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Known(&'static Setting),
    Learned(Learned),
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Known(setting) => setting.name,
            Self::Learned(learned) => &learned.name,
        }
    }

    pub fn state(&self, on: bool) -> &'static str {
        match self {
            Self::Known(setting) => setting.state(on),
            Self::Learned(_) if on => "cambiada",
            Self::Learned(_) => "como estaba",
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
    /// Qué auto se va a leer. De eso dependen sus computadores.
    Family(Family),
    Odometer(Option<f64>),
    Engine(EngineSnapshot),
    Module(ModuleReport),
    ReadFinished { report: Option<PathBuf> },
    ClearStarted { module: &'static Module },
    /// Cómo quedó, y si quedó limpio. Nada, si no se alcanzó a borrar.
    ClearFinished { result: Option<(bool, String)> },
    BackupStarted,
    /// Cuántos bytes del programa de la caja van copiados.
    BackupProgress { bytes: usize },
    /// Dónde quedó la copia y de qué tamaño. Nada, si no se pudo.
    BackupFinished { saved: Option<(PathBuf, usize)> },
    ConfigStarted,
    /// La configuración de la central y qué cambió desde la primera lectura.
    Config { config: Config, changes: Vec<String> },
    /// Cuántos datos quedaron en la foto. Nada, si no se terminó.
    PhotoTaken { module: &'static Module, count: Option<usize> },
    /// Lo que se puede aprender, y lo que cambió pero no sirve.
    Compared { module: &'static Module, found: Vec<Learned>, other: Vec<String> },
    /// Cómo terminó el cambio, y si resultó. Nada, si solo se leyó.
    ConfigFinished { result: Option<(bool, String)> },
    /// Cambió lo que se sabe de este auto.
    Learned(Knowledge),
    Discovering { done: usize, total: usize, found: usize },
    DiscoverFinished { found: Option<usize> },
    ExploreStarted { module: &'static Module },
    Exploring { done: usize, total: usize, found: usize },
    /// Terminó la búsqueda; desde aquí llegan los cambios.
    Explored { findings: Vec<Finding>, file: Option<PathBuf> },
    Changed { index: usize, data: Vec<u8> },
    ExploreFinished,
    /// Terminó de buscar el odómetro, y en qué computador lo encontró.
    OdometerSearched { found: Option<&'static Module> },
    LiveStarted { file: PathBuf, gearbox: bool, names: Vec<Named> },
    Sample(Sample),
    LiveStopped { rows: usize },
    Traffic { sent: bool, text: String },
    Error(String),
}

/// 115200 es la del vLinker FS y los OBDLink; 38400 y 9600, las de muchos ELM327; las otras, por
/// si se cambió. Por Bluetooth da lo mismo cuál sea.
const BAUD_RATES: [u32; 5] = [115_200, 38_400, 9_600, 500_000, 1_000_000];

const NO_CAR: &str = "El adaptador funciona, pero el auto no contesta. Pon la llave en ON (o enciende el motor), \
                      revisa que el cable esté bien metido y vuelve a leer.";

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

/// Lo que se pidió en medio de un trabajo largo.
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
            .map_err(|e| format!("No pude crear la carpeta de registros en {}: {e}", self.root.display()))?;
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
                // Si el disco falla, igual conviene seguir leyendo el auto.
                let _ = writeln!(file, "{} {arrow} {text}", Local::now().format("%H:%M:%S%.3f"));
                notify(Event::Traffic { sent, text: text.to_owned() });
            });
            match Adapter::start(link, log) {
                Ok((mut adapter, info)) => {
                    // Su chasis dice la marca pero no el modelo: en un auto real, lo elige la persona.
                    if *target == Target::SimulatedAccent {
                        adapter.assumed = Family::chosen("Hyundai", "Accent");
                    }
                    return Ok(Connection { adapter, info, session, store: Store::default() });
                }
                Err(why) => last_error = why,
            }
        }
        Err(format!("El puerto abrió, pero no contesta un adaptador compatible ({last_error})."))
    }

    fn with_connection(&mut self, job: impl FnOnce(&Self, &mut Connection) -> Result<(), RequestError>) {
        let Some(mut connection) = self.connection.take() else {
            self.tell(Event::Error("Primero conecta el adaptador.".into()));
            return;
        };
        match job(self, &mut connection) {
            Ok(()) => self.connection = Some(connection),
            Err(RequestError::Bus(why)) => {
                self.tell(Event::Error(format!("{NO_CAR} ({why})")));
                self.connection = Some(connection);
            }
            Err(why) => {
                self.tell(Event::Error(format!("Se perdió la conexión: {why}.")));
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
        // Los que quedaron anotados dos veces, una por cada red, se leen una vez.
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
        // La primera vez, guarda cómo viene configurado: ruedas y diferencial van en el plano.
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
            self.tell(Event::Error(NO_CAR.into()));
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
                self.tell(Event::Error(format!("Leí el auto, pero no pude guardar el informe: {e}")));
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

    /// Averigua qué auto es: por el chasis, o por lo que eligió la persona antes.
    fn identify(&self, adapter: &mut Adapter, store: &mut Store) -> Result<(Option<String>, Family), RequestError> {
        let vin = vehicle::read_vin(adapter)?;
        if vin.is_some() && vin != store.vin && store.vin.is_some() {
            // Enchufaron el adaptador en otro auto.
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
        // Sin chasis vale solo para esta conexión, y conviene buscarlo donde esa marca lo guarda.
        self.identify(adapter, store)?;
        self.keep(store);
        let year = store.vin.as_deref().and_then(model_year);
        self.tell(Event::Odometer(odometer::read_from(adapter, &store.known, year)?));
        Ok(())
    }

    /// Lo que la app solo sabe hacer en el Wrangler JK no se intenta en otro auto.
    fn must_be_wrangler(&self, adapter: &Adapter) -> bool {
        let is = adapter.family == Some(Family::Wrangler);
        if !is {
            self.tell(Event::Error("Esto es solo para el Jeep Wrangler JK. En este auto no hice nada.".into()));
        }
        is
    }

    /// Guarda lo que hay, borra, y vuelve a leer. Si algo no calza antes de borrar, no borra.
    fn clear(
        &self,
        connection: &mut Connection,
        module: &'static Module,
    ) -> Result<Option<(bool, String)>, RequestError> {
        let Connection { adapter, info, session, store } = connection;
        let give_up = |why: String| {
            self.tell(Event::Error(format!("No borré nada. {why}")));
            Ok(None)
        };
        const NOT_OFF: &str = "Para borrar, el auto tiene que estar detenido, con la llave en ON y el motor apagado, \
                               y el motor no lo confirma.";
        if !clear::is_allowed(module) {
            return give_up("Los códigos de ese computador no se tocan desde esta app.".into());
        }
        if !clear::engine_is_off(adapter)? {
            return give_up(NOT_OFF.into());
        }
        self.recall_from_car(adapter, store)?;
        let before = vehicle::scan(adapter, module)?;
        if before.outcome != Outcome::Read {
            self.tell(Event::Module(before));
            return give_up("No pude leer sus códigos, y no se borra algo que no se pudo guardar antes.".into());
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
            Err(e) => return give_up(format!("No pude guardar el informe de antes: {e}")),
        };
        let Some(cleared) = clear::clear(adapter, &before)? else { return give_up(NOT_OFF.into()) };
        self.tell(Event::Module(cleared.after.clone()));
        let mut text = cleared.text();
        if is_engine {
            let engine = vehicle::engine_snapshot(adapter)?;
            match engine.warning_light {
                Some(false) => text.push_str(" El check engine quedó apagado."),
                Some(true) => text.push_str(" El check engine sigue encendido."),
                None => {}
            }
            self.tell(Event::Engine(engine));
        }
        // El informe de antes ya está a salvo; esto solo agrega el resultado.
        let _ = writeln!(backup, "\n== Se mandó borrar a las {} ==\n{text}", Local::now().format("%H:%M:%S"));
        Ok(Some((cleared.is_clean(), text)))
    }

    /// Desbloquea la caja y copia su programa a un archivo. Solo lee.
    fn backup_tcm(&self, connection: &mut Connection) -> Result<Option<(PathBuf, usize)>, RequestError> {
        let Connection { adapter, session, store, .. } = connection;
        self.recall_from_car(adapter, store)?;
        if !self.must_be_wrangler(adapter) {
            return Ok(None);
        }
        // Son miles de lecturas: solo con el auto detenido y la llave en ON.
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
                self.tell(Event::Error(format!("Copié el programa, pero no pude guardarlo: {e}")));
                Ok(None)
            }
        }
    }

    /// Lee y respalda la configuración de la central; si se pide, cambia una opción y vuelve
    /// a leer. Sin respaldo en el disco no se escribe.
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
            return give_up("No pude leer el número de chasis, y sin él no sé de qué auto sería el respaldo.".into());
        }
        if adapter.generation == Some(vehicle::Generation::Jl) {
            return give_up("Esto es para el Wrangler JK. Este auto guarda sus opciones de otra forma.".into());
        }
        if !clear::engine_is_off(adapter)? {
            return give_up("Para esto el auto tiene que estar detenido, con la llave en ON y el motor apagado, \
                            y el motor no lo confirma.".into());
        }
        let saved = self.save_config(adapter, session, store)?;
        let Some((choice, on)) = change else {
            return match saved {
                Ok(()) => Ok(None),
                Err(why) => give_up(why),
            };
        };
        if let Err(why) = saved {
            return give_up(format!("No cambié nada. {why}"));
        }
        let (edit, saved) = match &choice {
            Choice::Known(setting) => (Some(setting.edit(on)), setting.is_saved(&store.known.config)),
            // Su respaldo es la foto, y la app solo pone uno de los dos valores que ya tuvo.
            Choice::Learned(learned) => {
                let photo = store.known.photos.get(&learned.module).into_iter().flatten();
                (learned.edit(on), photo.clone().any(|f| f.question == [0x21, learned.block]))
            }
        };
        let Some(edit) = edit else { return give_up("Esa opción no se puede cambiar.".into()) };
        let change = settings::change(adapter, edit, saved)?;
        // Muestra cómo quedó, y lo deja anotado.
        if let Err(why) = self.save_config(adapter, session, store)? {
            self.tell(Event::Error(why));
        }
        let (name, state) = (choice.name(), choice.state(on));
        Ok(Some(match change {
            Change::Done => (true, format!("{name}: {state}. Cambiado y comprobado.")),
            Change::Already => (true, format!("{name}: {state}. Ya estaba así, no cambié nada.")),
            Change::Unchanged(why) => (false, format!("No quedó cambiado. {why} La configuración es la misma de antes.")),
            Change::Uncertain { before, why } => (
                false,
                format!("{why} Revisa que todo funcione y vuelve a leer la configuración. Antes era {}.", hex(&before)),
            ),
        }))
    }

    /// Las opciones se aprenden con el auto detenido y sabiendo dónde está el odómetro, para no
    /// confundirlo nunca con una. `None` si no se puede seguir.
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
            self.tell(Event::Error("No pude leer el número de chasis, y sin él no sé de qué auto es la foto.".into()));
            return Ok(None);
        }
        let odometer = odometer::read_from(adapter, &store.known, None)?.filter(|km| *km >= f64::from(odometer::LEAST));
        if odometer.is_none() {
            self.tell(Event::Error("Primero ubica el odómetro: en Resumen, «Buscarlo». Así la app nunca lo confunde con una opción.".into()));
        }
        Ok(odometer)
    }

    /// Los datos de un computador que no se mueven solos. `None` si se detuvo.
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
            self.tell(Event::Error("Este computador no entregó datos que se puedan comparar.".into()));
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

    /// Lee la configuración, la guarda y la compara con la primera. El error de adentro es del
    /// disco o de una central que no contesta como se espera.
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
            return Ok(Err("La central no entregó la configuración como la app la conoce.".into()));
        }
        let written = store.save().and_then(|()| session.config_file(&config, &changes));
        Ok(written.map_err(|e| format!("No pude guardar el respaldo de la configuración: {e}")))
    }

    /// Trae lo que ya se sabía de este auto.
    fn recall(&self, store: &mut Store, vin: Option<String>) {
        if vin.is_none() || vin == store.vin {
            return;
        }
        match Store::open(&self.root, vin) {
            Ok(mut opened) => {
                // Lo aprendido antes de conocer el chasis es de este mismo auto.
                if store.vin.is_none() {
                    opened.known.absorb(std::mem::take(&mut store.known));
                }
                *store = opened;
                self.tell(Event::Learned(store.known.clone()));
            }
            // Sin archivo no se guarda nada, así que tampoco se pisa el que no se pudo leer.
            Err(e) => self.tell(Event::Error(format!("No pude leer lo que ya se sabía de este auto: {e}"))),
        }
    }

    /// Averigua qué auto es, si aún no se sabe.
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
            self.tell(Event::Error(format!("No pude guardar lo aprendido de este auto: {e}")));
        }
    }

    /// Atiende las órdenes que llegan en medio de un trabajo largo.
    fn attend(&self, store: &mut Store) -> Asked {
        let mut asked = Asked::default();
        loop {
            match self.commands.try_recv() {
                Ok(Command::Stop | Command::Disconnect) => asked.stop = true,
                Ok(Command::Mark) => asked.mark = true,
                Ok(command) => self.learn(store, command),
                Err(TryRecvError::Empty) => return asked,
                // La ventana se cerró.
                Err(TryRecvError::Disconnected) => return Asked { stop: true, ..asked },
            }
        }
    }

    /// Estas búsquedas son cientos de preguntas: solo con el auto detenido.
    fn must_be_stopped(&self, adapter: &mut Adapter) -> Result<bool, RequestError> {
        let stopped = explore::is_stopped(adapter)?;
        if !stopped {
            self.tell(Event::Error(
                "Esto solo se puede hacer con el auto detenido y la llave en ON, y el motor no confirma velocidad cero."
                    .into(),
            ));
        }
        Ok(stopped)
    }

    /// Pregunta en cada dirección que la app no conoce. Contesta cuántos encontró, o nada
    /// si no terminó.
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

    /// Recorre los computadores hasta dar con el número del tablero. `None` si no terminó.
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

    /// Los datos de un computador. Si ya se sabe cuáles entrega, va directo a ellos, salvo
    /// que se pida buscar de nuevo. `None` si hubo que detenerse.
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
            // Si esta vez no contestó, no se borra lo que ya se sabía.
            if !findings.is_empty() {
                let questions = findings.iter().map(|f| f.question.clone()).collect();
                store.known.questions.insert(module.short.to_owned(), questions);
                self.keep(store);
            }
        }
        Ok(Some(findings))
    }

    /// `None` si hubo que detenerse antes de terminar.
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
            self.tell(Event::Error("Los airbags no se exploran: la app solo lee sus códigos.".into()));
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
                self.tell(Event::Error(format!("No pude crear la grabación: {e}")));
                return Ok(());
            }
        };
        self.tell(Event::LiveStarted {
            file: recording.path.clone(),
            gearbox: poller.reads_gearbox(),
            names: poller.names().to_vec(),
        });
        let start = Instant::now();
        // Al dar arranque el motor deja de contestar un par de segundos: es normal.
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
                self.tell(Event::Error(format!("Se detuvo la grabación, no pude escribir en el disco: {e}")));
                break;
            }
            self.tell(Event::Sample(sample));
            if silent_for > PATIENCE {
                self.tell(Event::Error(format!("Se detuvo la grabación. {NO_CAR}")));
                break;
            }
        }
        self.tell(Event::LiveStopped { rows: recording.rows });
        failed.map_or(Ok(()), Err)
    }
}
