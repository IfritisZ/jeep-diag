//! The window: state, messages arriving from the car thread and overall layout.

mod bar;
mod car_dialog;
mod checks_page;
mod clear_dialog;
mod faults;
mod hover;
mod inspector;
mod live_page;
mod look;
#[cfg(target_os = "macos")]
mod mac_window;
mod odometer_dialog;
mod settings_dialog;
mod sidebar;
mod stage;
mod technical;
mod title_block;
mod update_dialog;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use rust_glass::input::Key;
use rust_glass::prelude::*;

use crate::checks::{self, Check, Flare, Level, Progress, Verdict};
use crate::elm::AdapterInfo;
use crate::explore::Finding;
use crate::dtc::Dtc;
use crate::guide::{self, Lamp};
use crate::knowledge::{Knowledge, Named};
use crate::lang::{self, Language};
use crate::link::{self, PortInfo};
use crate::live::{SPEED, Sample};
use crate::learn::Learned;
use crate::settings::{Config, Drivetrain, SETTINGS};
use crate::shape::{Body, CENTER, Doors, HOME, Point, Shape, View};
use crate::vehicle::{self, EngineSnapshot, Family, Module, ModuleReport, Outcome, Version};
use crate::worker::{self, Choice, Command, Event, Target};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Car,
    Live,
    Checks,
    Technical,
}

pub const TITLE_BAR: Color = look::SURFACE;
const MARGIN: f32 = 24.0;
const SIDEBAR: f32 = 284.0;
const INSPECTOR: f32 = 392.0;
const MAX_SAMPLES: usize = 100_000;
const MAX_TRAFFIC: usize = 20_000;

#[derive(Clone, Debug, Default)]
enum Link {
    #[default]
    Off,
    Connecting,
    On { adapter: AdapterInfo, simulated: bool, folder: PathBuf },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Activity {
    #[default]
    Idle,
    Reading { name: &'static str, step: usize, total: usize },
    /// Requested, but still trying which data the car returns.
    StartingLive,
    Live,
    Exploring { done: usize, total: usize, found: usize },
    /// Looks for control units outside the list.
    Discovering { done: usize, total: usize, found: usize },
    /// It already found the data and reads them again to see which ones change.
    Watching,
    Clearing { name: &'static str },
    /// Copying the gearbox software: how many bytes so far.
    BackingUp { bytes: usize },
    /// Reading or changing the car's options.
    Configuring,
}

/// A new version of the app.
#[derive(Clone, Default)]
enum Update {
    #[default]
    None,
    Ready(crate::update::Release),
    Installing,
}

/// What was found when exploring a control unit.
struct Exploration {
    findings: Vec<Finding>,
    /// When each byte last changed; never is minus infinity.
    changed_at: Vec<Vec<f64>>,
    changes: Vec<u32>,
}

impl Exploration {
    fn new(findings: Vec<Finding>) -> Self {
        let changed_at = findings.iter().map(|f| vec![f64::NEG_INFINITY; f.data.len()]).collect();
        Self { changes: vec![0; findings.len()], changed_at, findings }
    }

    fn update(&mut self, index: usize, data: Vec<u8>, now: f64) {
        let old = std::mem::replace(&mut self.findings[index].data, data);
        let new = &self.findings[index].data;
        self.changed_at[index].resize(new.len(), f64::NEG_INFINITY);
        for (i, time) in self.changed_at[index].iter_mut().enumerate() {
            if old.get(i) != new.get(i) {
                *time = now;
            }
        }
        self.changes[index] += 1;
    }
}

/// The value being named, with what has been typed so far.
struct Naming {
    module: usize,
    short: &'static str,
    question: Vec<u8>,
    offset: usize,
    /// The selected tab: the first one is one byte.
    length: usize,
    name: String,
    unit: String,
    factor: String,
    add: String,
}

impl Naming {
    fn new(module: usize, short: &'static str, question: Vec<u8>, offset: usize, existing: Option<&Named>) -> Self {
        let decimal = |v: f64| crate::lang::decimal(&v.to_string());
        Self {
            module,
            short,
            question,
            offset,
            length: existing.map_or(0, |n| n.length - 1),
            name: existing.map(|n| n.name.clone()).unwrap_or_default(),
            unit: existing.map(|n| n.unit.clone()).unwrap_or_default(),
            factor: existing.map_or("1".into(), |n| decimal(n.factor)),
            add: existing.map_or("0".into(), |n| decimal(n.add)),
        }
    }

    /// `None` if some number is badly written.
    fn named(&self) -> Option<Named> {
        let decimal = |text: &str| text.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite());
        Some(Named {
            module: self.short.to_owned(),
            question: self.question.clone(),
            offset: self.offset,
            length: self.length + 1,
            factor: decimal(&self.factor)?,
            add: decimal(&self.add)?,
            unit: self.unit.trim().to_owned(),
            name: self.name.trim().to_owned(),
        })
    }
}

/// A module's status, as shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    NotRead,
    Silent,
    NoAccess,
    /// It answers, but another unit stores its faults.
    Elsewhere,
    NotFitted,
    Clean,
    Faults(usize),
}

impl Status {
    fn text(self) -> String {
        match self {
            Self::NotRead => t!("not read", "sin leer").into(),
            Self::Silent => t!("no answer", "no contestó").into(),
            Self::NoAccess => t!("no access", "sin acceso").into(),
            Self::Elsewhere => t!("connected", "conectado").into(),
            Self::NotFitted => t!("not fitted", "no lo trae").into(),
            Self::Clean => t!("no codes", "sin códigos").into(),
            Self::Faults(1) => t!("1 code", "1 código").into(),
            Self::Faults(n) => tf!("{n} codes", "{n} códigos"),
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Faults(_) => look::CRITICAL,
            Self::Clean | Self::Elsewhere => look::GOOD,
            Self::NoAccess => look::WARNING,
            Self::NotRead | Self::Silent | Self::NotFitted => look::FAINT,
        }
    }
}

pub struct OpenObdApp {
    root: PathBuf,
    events: Receiver<Event>,
    notify: Sender<Event>,
    commands: Option<Sender<Command>>,
    connect_first: Option<Target>,

    /// Whether a new version is looked for on opening. The screenshots and tests do not go online.
    seek_updates: bool,
    update: Update,
    update_open: bool,
    update_events: Receiver<update_dialog::Event>,
    update_notify: Sender<update_dialog::Event>,

    link: Link,
    activity: Activity,
    ports: Vec<PortInfo>,
    port: usize,
    ports_checked: Option<f64>,
    error: String,
    error_open: bool,
    /// Which control unit the clear-codes question is about.
    clearing: usize,
    clear_open: bool,
    /// What is asked before changing: which option, and what it would become.
    setting_wanted: (Choice, bool),
    setting_open: bool,
    /// The car's options, and what changed since the first reading.
    config: Option<(Config, Vec<String>)>,
    /// The tyre size the person typed, to compare it.
    tire_typed: String,
    /// What changed in a control unit since its snapshot, with the name being typed for it.
    compared: Option<(usize, Vec<Learned>, Vec<String>)>,
    /// The window that asks what the dashboard shows, and what has been typed in it.
    odometer_open: bool,
    odometer_typed: String,
    /// Just opened: the cursor starts in its field.
    odometer_focus: bool,
    seeking_odometer: bool,
    /// The window for choosing the car, and what has been typed to find it.
    car_open: bool,
    car_typed: String,
    car_focus: bool,
    /// The adapter's address, if it is Wi-Fi.
    wifi: Option<String>,
    /// Which one of [`Target::SIMULATED`] is chosen in the list.
    simulated_car: usize,

    /// The space the window buttons take at the top, if they sit over the app.
    top: f32,
    page: Page,
    tab: usize,
    selected: Option<usize>,
    hover: hover::Hover,
    /// One for each control unit in this car's list.
    reports: Vec<Option<ModuleReport>>,
    /// The ones that answered outside the app's list.
    others: Vec<ModuleReport>,
    known: Knowledge,
    /// The configuration of the last car read, for the drawing while there is no connection.
    last_config: Config,
    naming: Option<Naming>,
    vin: Option<String>,
    /// The car has already been asked, whether it answered or not.
    vin_asked: bool,
    odometer: Option<f64>,
    engine: Option<EngineSnapshot>,
    last_report: Option<PathBuf>,

    samples: VecDeque<Sample>,
    gearbox_live: bool,
    live_names: Vec<Named>,
    chart_window: usize,
    traffic: VecDeque<(bool, String)>,

    explorations: Vec<Option<Exploration>>,
    exploring: Option<usize>,

    check: usize,
    running: Option<Check>,
    progress: Option<Progress>,
    verdicts: [Option<Verdict>; Check::ALL.len()],
    /// Possible slips in the recording, and up to which second they were looked for.
    flares: Vec<Flare>,
    analyzed: f64,

    /// Which car it is; the list of control units and the drawing come from it.
    family: Family,
    body: Body,
    shape: Shape,
    drawing: stage::Drawing,
    view: View,
    wheel_angle: f32,
}

impl OpenObdApp {
    /// Everything on the screen changes at once. What was already read keeps the words it was read with.
    pub fn choose_language(&mut self, language: Language) {
        lang::set(language);
        lang::save(&self.root, language);
    }

    pub fn new(root: PathBuf) -> Self {
        let (notify, events) = mpsc::channel();
        let (update_notify, update_events) = mpsc::channel();
        let (family, body) = load_car(&root);
        let count = family.modules().len();
        let last_config = last_car(&root);
        Self {
            root,
            events,
            notify,
            commands: None,
            connect_first: None,
            seek_updates: false,
            update: Update::None,
            update_open: false,
            update_events,
            update_notify,
            link: Link::Off,
            activity: Activity::Idle,
            ports: Vec::new(),
            port: 0,
            ports_checked: None,
            error: String::new(),
            error_open: false,
            clearing: 0,
            clear_open: false,
            setting_wanted: (Choice::Known(&SETTINGS[0]), true),
            setting_open: false,
            config: None,
            tire_typed: String::new(),
            compared: None,
            odometer_open: false,
            odometer_typed: String::new(),
            odometer_focus: false,
            seeking_odometer: false,
            car_open: false,
            car_typed: String::new(),
            car_focus: false,
            wifi: None,
            simulated_car: 0,
            top: 0.0,
            page: Page::Car,
            tab: 0,
            selected: None,
            hover: hover::Hover::default(),
            reports: vec![None; count],
            others: Vec::new(),
            known: Knowledge::default(),
            last_config,
            naming: None,
            vin: None,
            vin_asked: false,
            odometer: None,
            engine: None,
            last_report: None,
            samples: VecDeque::new(),
            gearbox_live: false,
            live_names: Vec::new(),
            chart_window: 0,
            traffic: VecDeque::new(),
            explorations: std::iter::repeat_with(|| None).take(count).collect(),
            exploring: None,
            check: 0,
            running: None,
            progress: None,
            verdicts: Default::default(),
            flares: Vec::new(),
            analyzed: 0.0,
            drawing: stage::Drawing::default(),
            shape: Shape::new(body),
            family,
            body,
            view: HOME,
            wheel_angle: 0.0,
        }
    }

    /// Merges the title bar with the app. Only on Mac: elsewhere the system draws it.
    #[cfg(target_os = "macos")]
    fn blend_title_bar(&mut self) {
        if mac_window::blend_title_bar() {
            self.top = mac_window::STRIP;
        }
    }

    /// Leaves the space for the window buttons at the top, even without a window.
    pub fn leave_top(&mut self, height: f32) {
        self.top = height;
    }

    /// Connects as soon as the window opens, without going through the button.
    pub fn connect_on_start(&mut self, target: Option<Target>) {
        self.connect_first = target;
    }

    /// Offers an already verified version and, if asked, opens the question.
    pub fn offer(&mut self, release: crate::update::Release, ask: bool) {
        self.update = Update::Ready(release);
        self.update_open = ask;
    }

    pub fn check_for_updates(&mut self) {
        self.seek_updates = true;
    }

    pub fn connect(&mut self, target: Target) {
        self.link = Link::Connecting;
        self.send(Command::Connect(target));
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = page;
    }

    /// Codes, data or details of the selected control unit.
    pub fn show_tab(&mut self, tab: usize) {
        self.tab = tab;
    }

    pub fn select(&mut self, module: Option<usize>) {
        self.selected = module;
        let (target, _) = self.framing();
        self.view = View { yaw: nearest_turn(self.view.yaw, target.yaw), ..target };
    }

    /// Where to look at the selection from, and towards which point. If it is the TIPM and it has a faulty
    /// light, it is seen from that light's corner.
    fn framing(&self) -> (View, Point) {
        let module = self.selected.map(|i| &self.modules()[i]);
        let Some(part) = module.and_then(|m| self.shape.part(m)) else { return (HOME, CENTER) };
        if module.is_some_and(|m| m.short == "TIPM")
            && let Some(&(_, lamp, left)) = self.failed_lamps().first()
        {
            return self.shape.lamp_framing(part.anchor, lamp, left);
        }
        let toward = |i: usize| CENTER[i] + (part.anchor[i] - CENTER[i]) * 0.8;
        (part.view, [toward(0), toward(1), toward(2)])
    }

    pub fn modules(&self) -> &'static [Module] {
        self.family.modules()
    }

    /// What the app knows about the Wrangler JK does not apply to another car.
    fn is_wrangler(&self) -> bool {
        self.family == Family::Wrangler
    }

    fn index_of(&self, module: &Module) -> Option<usize> {
        self.modules().iter().position(|m| m.short == module.short)
    }

    /// Opens the car list.
    pub fn ask_car(&mut self) {
        self.car_open = true;
        self.car_focus = true;
        self.car_typed.clear();
    }

    pub fn type_car(&mut self, text: &str) {
        self.car_typed = text.to_owned();
    }

    /// An empty model means "it is not in the list".
    pub fn choose_car(&mut self, brand: &str, model: &str) {
        self.car_open = false;
        self.send(Command::Choose(brand.to_owned(), model.to_owned()));
    }

    fn set_family(&mut self, family: Family) {
        if self.family != family {
            self.family = family;
            self.selected = None;
            self.compared = None;
            self.config = None;
            self.clear_readings();
        }
        self.reshape();
    }

    pub fn read_all(&mut self) {
        self.send(Command::ReadAll);
    }

    /// Saves a copy of the gearbox software. Only reads, changes nothing.
    pub fn backup_tcm(&mut self) {
        if self.is_idle() {
            self.activity = Activity::BackingUp { bytes: 0 };
            self.send(Command::BackupTcm);
        }
    }

    /// Without `change`, it only reads.
    pub fn configure(&mut self, change: Option<(Choice, bool)>) {
        if self.is_idle() {
            self.activity = Activity::Configuring;
            self.send(Command::Configure { change });
        }
    }

    /// Opens the question; changes nothing yet.
    pub fn ask_setting(&mut self, choice: Choice, on: bool) {
        self.setting_wanted = (choice, on);
        self.setting_open = true;
    }

    /// Configured wheels and axle ratio: what was just read, what was already known about this car or, with
    /// no connection, the last one's.
    fn drivetrain(&self) -> Option<Drivetrain> {
        if !self.is_wrangler() {
            return None;
        }
        let read = self.config.as_ref().map(|(config, _)| config);
        let last = matches!(self.link, Link::Off).then_some(&self.last_config);
        read.into_iter().chain([&self.known.config]).chain(last).find_map(Drivetrain::from_config)
    }

    pub fn type_tire(&mut self, text: &str) {
        self.tire_typed = text.to_owned();
    }

    /// A control unit's snapshot, or what changed since it. They only read.
    pub fn learn(&mut self, module: usize, compare: bool) {
        if self.is_idle() {
            let target = &self.modules()[module];
            self.exploring = Some(module);
            self.compared = None;
            self.activity = Activity::Exploring { done: 0, total: 1, found: 0 };
            self.send(if compare { Command::Compare(target) } else { Command::Photo(target) });
        }
    }

    /// Opens the question; clears nothing yet.
    pub fn ask_to_clear(&mut self, module: usize) {
        self.clearing = module;
        self.clear_open = true;
    }

    pub fn start_live(&mut self) {
        self.record(None);
    }

    pub fn start_check(&mut self, check: Check) {
        self.check = Check::ALL.iter().position(|c| *c == check).unwrap_or(0);
        self.record(Some(check));
    }

    pub fn stop(&mut self) {
        self.send(Command::Stop);
    }

    /// `search`: search again even if it is already known which data it returns.
    pub fn explore(&mut self, module: usize, search: bool) {
        self.exploring = Some(module);
        self.explorations[module] = None;
        self.naming = None;
        self.activity = Activity::Exploring { done: 0, total: 1, found: 0 };
        self.send(Command::Explore { module: &self.modules()[module], search });
    }

    pub fn discover(&mut self) {
        self.activity = Activity::Discovering { done: 0, total: 1, found: 0 };
        self.send(Command::Discover);
    }

    pub fn ask_odometer(&mut self) {
        self.odometer_open = true;
        self.odometer_focus = true;
    }

    /// Searches the control units' data for the number the dashboard shows.
    pub fn find_odometer(&mut self, km: u32) {
        self.seeking_odometer = true;
        self.activity = Activity::Exploring { done: 0, total: 1, found: 0 };
        self.send(Command::FindOdometer { km });
    }

    /// Opens the form for naming a byte.
    pub fn name_byte(&mut self, module: usize, question: Vec<u8>, offset: usize) {
        let short = self.modules()[module].short;
        let existing = self.known.names_of(short).find(|n| n.question == question && n.offset == offset);
        self.naming = Some(Naming::new(module, short, question, offset, existing));
    }

    /// The last value of a named item: from exploring, or from the recording.
    fn named_value(&self, module: usize, named: &Named) -> Option<f64> {
        let explored = self.explorations[module].as_ref();
        if let Some(finding) = explored.and_then(|e| e.findings.iter().find(|f| f.question == named.question)) {
            return named.value(&finding.data);
        }
        let i = self.live_names.iter().position(|n| n == named)?;
        self.live_name(i)
    }

    /// They are read in turns, so the last value may be a few passes back.
    fn live_name(&self, i: usize) -> Option<f64> {
        self.samples.iter().rev().take(200).find_map(|s| s.named.get(i).copied().flatten())
    }

    fn record(&mut self, check: Option<Check>) {
        self.running = check;
        self.progress = None;
        self.activity = Activity::StartingLive;
        self.send(Command::StartLive(check));
    }

    /// Looks for slips and advances the running test with what has been recorded so far.
    fn analyze(&mut self) {
        let samples = self.samples.make_contiguous();
        self.analyzed = samples.last().map_or(0.0, |s| s.seconds);
        self.flares = checks::flares(samples);
        let Some(check) = self.running else { return };
        let progress = check.evaluate(samples);
        if progress.verdict.is_some() && !check.runs_until_stopped() {
            self.running = None;
            self.send(Command::Stop);
        }
        if let Some(verdict) = &progress.verdict {
            self.verdicts[self.check_index(check)] = Some(verdict.clone());
        }
        self.progress = Some(progress);
    }

    fn check_index(&self, check: Check) -> usize {
        Check::ALL.iter().position(|c| *c == check).unwrap_or(0)
    }

    /// The recording ended: only now does the driving test give its verdict.
    fn finish_recording(&mut self) {
        if !self.samples.is_empty() {
            self.analyze();
        }
        if let Some(check) = self.running.take()
            && self.progress.as_ref().is_none_or(|p| p.verdict.is_none())
        {
            let findings = vec![t!("Not enough time or data. Repeat it following the steps.", "Faltó tiempo o faltaron datos. Repítela siguiendo los pasos.").to_owned()];
            let title = t!("Left unfinished", "Quedó a medias").to_owned();
            self.verdicts[self.check_index(check)] = Some(Verdict { level: Level::Watch, title, findings });
        }
    }

    /// The car's faulty lights, most urgent first: the code, which one it is and whether it is the left one.
    fn failed_lamps(&self) -> Vec<(&str, Lamp, bool)> {
        if !self.is_wrangler() {
            return Vec::new();
        }
        let mut codes: Vec<&Dtc> = self.reports.iter().flatten().flat_map(|r| &r.codes).collect();
        codes.sort_by_key(|c| c.state().1);
        codes.iter().filter_map(|c| guide::lamp(&c.code).map(|(lamp, left)| (c.code.as_str(), lamp, left))).collect()
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.link, Link::On { .. })
    }

    fn is_simulated(&self) -> bool {
        matches!(self.link, Link::On { simulated: true, .. })
    }

    pub fn is_idle(&self) -> bool {
        self.activity == Activity::Idle
    }

    fn send(&mut self, command: Command) {
        let delivered = self.commands.as_ref().is_some_and(|c| c.send(command).is_ok());
        if !delivered {
            self.fail(t!("The program lost contact with the part that talks to the car. Close it and open it again.", "El programa perdió contacto con su parte que habla con el auto. Ciérralo y ábrelo de nuevo.").into());
        }
    }

    fn fail(&mut self, why: String) {
        self.error = why;
        self.error_open = true;
    }

    fn status(&self, module: usize) -> Status {
        match &self.reports[module] {
            None => Status::NotRead,
            Some(r) => match r.outcome {
                Outcome::Silent => Status::Silent,
                Outcome::AnswersButNoCodes => Status::NoAccess,
                Outcome::CodesInAbs => Status::Elsewhere,
                Outcome::NotFitted => Status::NotFitted,
                Outcome::Read if r.codes.is_empty() => Status::Clean,
                Outcome::Read => Status::Faults(r.codes.len()),
            },
        }
    }

    fn total_faults(&self) -> usize {
        self.reports.iter().flatten().chain(&self.others).map(|r| r.codes.len()).sum()
    }

    fn receive(&mut self, ctx: &mut Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Connected { adapter, simulated, folder } => {
                    self.clear_readings();
                    // Kept when reading again: it is the same car until something else answers.
                    self.vin = None;
                    self.vin_asked = false;
                    self.odometer = None;
                    self.odometer_typed.clear();
                    self.known = Knowledge::default();
                    self.config = None;
                    self.compared = None;
                    self.link = Link::On { adapter, simulated, folder };
                }
                Event::Disconnected => {
                    self.link = Link::Off;
                    self.activity = Activity::Idle;
                    self.exploring = None;
                    self.seeking_odometer = false;
                    self.running = None;
                }
                Event::ReadStarted => {
                    self.clear_readings();
                    self.activity = Activity::Reading { name: t!("VIN", "Chasis"), step: 0, total: self.modules().len() };
                }
                Event::Reading { module, step, total } => {
                    self.activity = Activity::Reading { name: module.name.get(), step, total };
                }
                Event::Vin(vin) => self.identify(vin),
                Event::Family(family) => self.set_family(family),
                Event::Odometer(km) => self.odometer = km,
                Event::Engine(engine) => self.engine = Some(engine),
                Event::Module(report) => {
                    if let Some(i) = self.index_of(report.module) {
                        self.reports[i] = Some(report);
                    } else {
                        self.others.retain(|r| r.module != report.module);
                        self.others.push(report);
                    }
                }
                Event::ReadFinished { report } => {
                    self.activity = Activity::Idle;
                    if report.is_some() {
                        ctx.toast(Some(Icon::Check), t!("Reading finished. The report was saved.", "Lectura terminada. El informe quedó guardado."));
                    }
                    self.last_report = report.or(self.last_report.take());
                }
                Event::ClearStarted { module } => {
                    self.activity = Activity::Clearing { name: module.name.get() };
                }
                Event::ClearFinished { result } => {
                    self.activity = Activity::Idle;
                    match result {
                        Some((true, text)) => ctx.toast(Some(Icon::Check), text),
                        Some((false, text)) => self.fail(text),
                        None => {}
                    }
                }
                Event::BackupStarted => self.activity = Activity::BackingUp { bytes: 0 },
                Event::BackupProgress { bytes } => self.activity = Activity::BackingUp { bytes },
                Event::BackupFinished { saved } => {
                    self.activity = Activity::Idle;
                    if let Some((path, bytes)) = saved {
                        self.last_report = Some(path);
                        ctx.toast(Some(Icon::Check), tf!("Copy of the software saved: {} KB.", "Copia del programa guardada: {} KB.", bytes / 1024));
                    }
                }
                Event::ConfigStarted => self.activity = Activity::Configuring,
                Event::Config { config, changes } => self.config = Some((config, changes)),
                Event::PhotoTaken { count: Some(count), .. } => {
                    ctx.toast(Some(Icon::Check), tf!("Snapshot saved: {count} values. Now change one single thing.", "Foto guardada: {count} datos. Ahora cambia una sola cosa."));
                }
                Event::PhotoTaken { count: None, .. } => {}
                Event::Compared { module, found, other } => {
                    self.compared = self.index_of(module).map(|i| (i, found, other));
                }
                Event::ConfigFinished { result } => {
                    self.activity = Activity::Idle;
                    match result {
                        Some((true, text)) => ctx.toast(Some(Icon::Check), text),
                        Some((false, text)) => self.fail(text),
                        None => {}
                    }
                }
                Event::Learned(known) => self.known = known,
                Event::Discovering { done, total, found } => {
                    self.activity = Activity::Discovering { done, total, found };
                }
                Event::DiscoverFinished { found } => {
                    self.activity = Activity::Idle;
                    match found {
                        Some(0) => ctx.toast(Some(Icon::Check), t!("Search finished: there are no other control units.", "Búsqueda terminada: no hay otros computadores.")),
                        Some(1) => ctx.toast(Some(Icon::Check), t!("Search finished: 1 more control unit.", "Búsqueda terminada: 1 computador más.")),
                        Some(n) => ctx.toast(Some(Icon::Check), tf!("Search finished: {n} more control units.", "Búsqueda terminada: {n} computadores más.")),
                        None => {}
                    }
                }
                Event::LiveStarted { gearbox, names, .. } => {
                    self.live_names = names;
                    self.samples.clear();
                    self.flares.clear();
                    self.analyzed = 0.0;
                    self.gearbox_live = gearbox;
                    self.activity = Activity::Live;
                }
                Event::Sample(sample) => {
                    if self.samples.len() == MAX_SAMPLES {
                        self.samples.pop_front();
                    }
                    let since = sample.seconds - self.analyzed;
                    self.samples.push_back(sample);
                    // A running test responds quickly; looking for slips can wait.
                    let quick = self.running.is_some_and(|c| !c.runs_until_stopped());
                    if since >= if quick { 0.25 } else { 1.0 } {
                        self.analyze();
                    }
                }
                Event::LiveStopped { rows } => {
                    self.activity = Activity::Idle;
                    self.finish_recording();
                    ctx.toast(Some(Icon::Check), tf!("Recording saved: {rows} readings", "Grabación guardada: {rows} lecturas"));
                }
                Event::ExploreStarted { module } => {
                    self.exploring = self.index_of(module);
                }
                Event::Exploring { done, total, found } => {
                    self.activity = Activity::Exploring { done, total, found };
                }
                Event::Explored { findings, .. } => {
                    self.activity = Activity::Watching;
                    if let Some(i) = self.exploring {
                        self.explorations[i] = Some(Exploration::new(findings));
                    }
                }
                Event::Changed { index, data } => {
                    if let Some(found) = self.exploring.and_then(|i| self.explorations[i].as_mut()) {
                        found.update(index, data, ctx.time);
                    }
                }
                Event::ExploreFinished => {
                    self.activity = Activity::Idle;
                    self.exploring = None;
                    self.seeking_odometer = false;
                }
                Event::OdometerSearched { found: Some(module) } => {
                    ctx.toast(Some(Icon::Check), tf!("Odometer found. {} returns it.", "Odómetro encontrado. Lo entrega {}.", module.name));
                }
                Event::OdometerSearched { found: None } => self.fail(
                    t!("That number is not in the data the car returns. Check that it is the total and not the trip meter. If it is right, this car stores it where the app does not ask.", "Ese número no está entre los datos que entrega el auto. Revisa que sea el total y no el parcial. \
                     Si está bien, este auto lo guarda donde la app no pregunta.")
                        .into(),
                ),
                Event::Traffic { sent, text } => {
                    if self.traffic.len() == MAX_TRAFFIC {
                        self.traffic.pop_front();
                    }
                    self.traffic.push_back((sent, text));
                }
                Event::Error(why) => {
                    if self.activity == Activity::StartingLive {
                        self.activity = Activity::Idle;
                        self.running = None;
                    }
                    self.fail(why);
                }
            }
        }
    }

    /// The drawing takes the shape of the connected car. If the VIN is not recognised, it stays as it was.
    pub fn identify(&mut self, vin: Option<String>) {
        self.vin = vin;
        self.vin_asked = true;
        if self.version().is_some() {
            self.set_family(Family::Wrangler);
        }
    }

    fn reshape(&mut self) {
        let Some(body) = vehicle::body(self.family, self.vin.as_deref()) else { return };
        // The simulator is nobody's car: it is not remembered.
        if !self.is_simulated() {
            save_car(&self.root, self.family, body);
        }
        if body == self.body {
            return;
        }
        self.body = body;
        self.shape = Shape::new(body);
        if self.selected.is_some() {
            self.select(self.selected);
        }
    }

    fn version(&self) -> Option<Version> {
        self.vin.as_deref().and_then(vehicle::version)
    }

    fn clear_readings(&mut self) {
        let count = self.modules().len();
        self.reports = vec![None; count];
        self.others.clear();
        self.naming = None;
        self.engine = None;
        self.last_report = None;
        self.explorations = std::iter::repeat_with(|| None).take(count).collect();
    }

    /// While there is no connection, checks every two seconds whether the adapter was plugged in.
    fn watch_ports(&mut self, ctx: &mut Context) {
        const EVERY: f64 = 2.0;
        if !matches!(self.link, Link::Off) {
            return;
        }
        if self.ports_checked.is_none_or(|at| ctx.time - at >= EVERY) {
            self.ports_checked = Some(ctx.time);
            let chosen = self.ports.get(self.port).map(|p| p.name.clone());
            // USB ones first: a Bluetooth one could be a pair of headphones.
            self.ports = link::list_ports();
            self.ports.sort_by_key(|p| !p.is_usb);
            self.port = self.ports.iter().position(|p| Some(&p.name) == chosen.as_ref()).unwrap_or(0);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(EVERY));
    }

    fn mark_fault(&mut self, ctx: &mut Context) {
        self.send(Command::Mark);
        ctx.toast(Some(Icon::Flash), t!("Moment marked", "Momento marcado"));
    }

    fn turn_wheels(&mut self, ctx: &mut Context) {
        let kmh = self.samples.back().and_then(|s| s.get(SPEED)).unwrap_or(0.0) as f32;
        if self.activity == Activity::Live && kmh > 0.0 {
            // At real scale it would spin so fast it would look still.
            self.wheel_angle += kmh / 3.6 / self.shape.tire * ctx.dt * 0.12;
            ctx.request_repaint();
        }
    }
}

impl App for OpenObdApp {
    fn setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.accent = Color::hex(0x2A76C8);
        ctx.theme.body_size = 14.0;
        ctx.theme.control_height = 34.0;
        ctx.theme.regular = look::sober(ctx.theme.regular, 0.72);
        ctx.theme.thick = look::sober(ctx.theme.thick, 0.86);
        ctx.clear_color = look::BACKDROP_BOTTOM;
        #[cfg(target_os = "macos")]
        self.blend_title_bar();
        let (waker, notify) = (ctx.waker(), self.notify.clone());
        self.commands = Some(worker::spawn(self.root.clone(), move |event| {
            // If the window has already closed, there is nobody left to tell.
            if notify.send(event).is_ok()
                && let Some(waker) = &waker
            {
                waker.wake();
            }
        }));
        if self.seek_updates {
            self.look_for_updates(ctx);
        }
        if let Some(target) = self.connect_first.take() {
            self.connect(target);
        }
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.receive(ctx);
        self.receive_updates(ctx);
        self.watch_ports(ctx);
        self.turn_wheels(ctx);
        if self.activity == Activity::Live && ctx.input.take_key(Key::Space) {
            self.mark_fault(ctx);
        }
        let asking = self.error_open || self.clear_open || self.setting_open || self.odometer_open || self.update_open || self.car_open;
        if self.page == Page::Car && self.selected.is_some() && !asking && ctx.input.take_key(Key::Escape) {
            // What is on top closes first.
            if self.naming.take().is_none() {
                self.select(None);
            }
        }

        stage::blueprint(ctx);
        let screen = ctx.screen;
        let left = rect(screen.min.x, screen.min.y, SIDEBAR, screen.height());
        let work = Rect { min: vec2(left.max.x, screen.min.y), max: screen.max };
        let with_bar = self.is_connected() && (self.page != Page::Technical || !self.is_idle());

        // The bar goes over the car, or below the content on the other pages.
        let mut bar_area = work;
        let mut page = work.shrink(MARGIN);
        page.min.y = page.min.y.max(screen.min.y + self.top + 10.0);
        let checks = Rect { min: page.min, max: work.max - vec2(MARGIN, MARGIN) };
        if with_bar {
            page.max.y -= 72.0;
        }
        match self.page {
            Page::Car => {
                let right = Rect { min: vec2(work.max.x - INSPECTOR, work.min.y), max: work.max };
                bar_area = Rect { min: work.min, max: vec2(right.min.x, work.max.y) };
                stage::car(self, ctx, bar_area);
                inspector::show(self, ctx, right);
            }
            Page::Live => live_page::show(self, ctx, page),
            Page::Checks => checks_page::show(self, ctx, checks),
            Page::Technical => technical::show(self, ctx, page),
        }
        sidebar::show(self, ctx, left);
        // In the tests, the buttons go next to the instructions.
        if with_bar && self.page != Page::Checks {
            bar::show(self, ctx, bar_area);
        }
        clear_dialog::show(self, ctx);
        settings_dialog::show(self, ctx);
        odometer_dialog::show(self, ctx);
        car_dialog::show(self, ctx);
        update_dialog::show(self, ctx);
        alert(ctx, Id::new("error"), &mut self.error_open, t!("Attention", "Atención"), &self.error, &[t!("Got it", "Entendido")]);
    }
}

/// The same angle, but by the short way round from where the camera is.
fn nearest_turn(from: f32, to: f32) -> f32 {
    from + (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// The configuration of the most recently read car. The simulator does not count.
fn last_car(root: &Path) -> Config {
    let files = std::fs::read_dir(root.join("autos")).into_iter().flatten().flatten();
    files
        .filter(|f| f.path().extension().is_some_and(|e| e == "txt"))
        .filter(|f| f.path().file_stem().is_some_and(|s| s != crate::sim::VIN))
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
        .and_then(|f| std::fs::read_to_string(f.path()).ok())
        .map(|text| Knowledge::parse(&text).config)
        .unwrap_or_default()
}

/// The last connected car, to show it while there is no connection.
fn load_car(root: &Path) -> (Family, Body) {
    let saved = std::fs::read_to_string(root.join(lang::SETTINGS)).unwrap_or_default();
    let doors = match saved.lines().find_map(|l| l.strip_prefix("puertas=")) {
        Some("4") => Some(Doors::Four),
        Some(_) => Some(Doors::Two),
        None => None,
    };
    let chosen = saved.lines().find_map(|l| l.strip_prefix("auto=")).and_then(|car| car.split_once(';'));
    let family = match (doors, chosen) {
        (Some(_), _) => Family::Wrangler,
        (None, Some((brand, model))) => Family::chosen(brand, model).unwrap_or(Family::Other),
        (None, None) => Family::Other,
    };
    let body = vehicle::body(family, None).unwrap_or(Body::Wrangler(doors.unwrap_or(Doors::Two)));
    (family, body)
}

fn save_car(root: &Path, family: Family, body: Body) {
    let text = match (body, family) {
        (Body::Wrangler(doors), _) => format!("puertas={}", if doors == Doors::Four { 4 } else { 2 }),
        (_, Family::Library(car)) => format!("auto={};{}", car.brand(), car.model().unwrap_or_default()),
        _ => return,
    };
    lang::save_setting(root, &["puertas=", "auto="], &text);
}

/// Opens a folder or file with the system's program.
fn open_path(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn the_drawing_takes_the_shape_of_the_connected_car() {
        let root = std::env::temp_dir().join(format!("openobd-forma-{}", std::process::id()));
        let mut app = OpenObdApp::new(root.clone());
        assert_eq!((app.body, app.modules().len()), (Body::Other, 2));
        app.identify(Some("1C4BJWDG0CL000000".into()));
        assert_eq!((app.body, app.shape.wheelbase), (Body::Wrangler(Doors::Four), Doors::Four.wheelbase()));
        // The next time it opens, it starts with the last connected car.
        assert_eq!(OpenObdApp::new(root.clone()).body, Body::Wrangler(Doors::Four));
        // A VIN that could not be read or is not known changes nothing.
        app.identify(None);
        app.identify(Some("S1MULAD0R00000000".into()));
        assert_eq!(app.body, Body::Wrangler(Doors::Four));
        app.identify(Some("1C4BJWA50CL000000".into()));
        assert_eq!((app.body, app.shape.wheelbase), (Body::Wrangler(Doors::Two), Doors::Two.wheelbase()));
        // Another car has another list, and it is remembered too.
        app.vin = None;
        app.set_family(Family::chosen("Mazda", "CX 5").unwrap());
        assert_eq!((app.body, app.reports.len()), (Body::Cx5, app.modules().len()));
        assert_eq!(OpenObdApp::new(root.clone()).family, app.family);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn without_a_car_the_drawing_keeps_the_last_one_read() {
        let root = std::env::temp_dir().join(format!("openobd-ultimo-{}", std::process::id()));
        let cars = root.join("autos");
        std::fs::create_dir_all(&cars).unwrap();
        let block = |tire: &str| format!("config;0C;0C8A03E80AA0{tire}FFFF0000111B0000000000\n");
        std::fs::write(cars.join("1C4BJWA50CL000000.txt.viejo"), block("0935")).unwrap();
        std::fs::write(root.join("ajustes.txt"), "puertas=2\n").unwrap();
        assert_eq!(OpenObdApp::new(root.clone()).drivetrain(), None);
        std::fs::write(cars.join("1C4BJWDG0CL000000.txt"), block("09DD")).unwrap();
        let mut app = OpenObdApp::new(root.clone());
        assert_eq!(app.drivetrain().map(|d| d.tire), Some(2525));
        // On connecting another car, the previous one's data no longer applies.
        app.link = Link::Connecting;
        assert_eq!(app.drivetrain(), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_camera_takes_the_short_way() {
        assert!((nearest_turn(3.0, -3.0) - (2.0 * PI - 3.0)).abs() < 1e-5);
        assert!((nearest_turn(0.2, 0.5) - 0.5).abs() < 1e-5);
        assert!((nearest_turn(4.0 * PI, 0.1) - (4.0 * PI + 0.1)).abs() < 1e-4);
    }
}
