//! What gets saved: traffic, code reports and recordings.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

use crate::car::{Car, Fact};
use crate::dtc;
use crate::explore::Finding;
use crate::knowledge::Named;
use crate::live::{BLOCKS, CHANNELS, Sample};
use crate::odometer;
use crate::pids::Group;
use crate::request::hex;
use crate::settings::{Config, Drivetrain};
use crate::software::Program;
use crate::vehicle::{EngineSnapshot, Family, HALF_ON, Module, ModuleReport, Outcome, PCM, TCM, half_on, model_year};

/// `openOBD` in the user's folder. Whoever used the app when it was called Jeep Diag keeps the old folder:
/// what was learned about each car is there, and an older copy of the app may still be using it.
pub fn default_root() -> PathBuf {
    root_in(&std::env::home_dir().unwrap_or_else(|| PathBuf::from(".")))
}

fn root_in(home: &Path) -> PathBuf {
    let (new, old) = (home.join("openOBD"), home.join("JeepDiag"));
    if !new.exists() && old.is_dir() { old } else { new }
}

fn moment(when: DateTime<Local>) -> String {
    format!("{} {}", crate::lang::date(when.date_naive()), when.format("%H:%M:%S"))
}

/// One folder per connection.
pub struct Session {
    pub folder: PathBuf,
    simulated: bool,
    recordings: usize,
    reports: usize,
    explorations: usize,
    backups: usize,
    dumps: usize,
    configs: usize,
}

impl Session {
    pub fn create(root: &Path, simulated: bool, now: DateTime<Local>) -> io::Result<Self> {
        let suffix = if simulated { t!("_SIMULATOR", "_SIMULADOR") } else { "" };
        let name = format!("{}{suffix}", now.format("%Y-%m-%d_%H-%M-%S"));
        let folder = root.join(name);
        fs::create_dir_all(&folder)?;
        Ok(Self { folder, simulated, recordings: 0, reports: 0, explorations: 0, backups: 0, dumps: 0, configs: 0 })
    }

    pub fn traffic_file(&self) -> io::Result<File> {
        File::options().create(true).append(true).open(self.folder.join(t!("traffic.txt", "trafico.txt")))
    }

    pub fn new_recording(&mut self, names: &[Named]) -> io::Result<Recording> {
        self.recordings += 1;
        Recording::create(self.folder.join(tf!("data_{}.csv", "datos_{}.csv", self.recordings)), names)
    }

    /// What a module returned, and below it each change with its time.
    pub fn exploration_file(&mut self, module: &Module, found: &[Finding]) -> io::Result<(PathBuf, File)> {
        self.explorations += 1;
        let path = self.folder.join(tf!("explore_{}_{}.txt", "explorar_{}_{}.txt", module.short, self.explorations));
        let mut file = File::create(&path)?;
        if self.simulated {
            writeln!(file, "{}", tf!("*** SIMULATOR: this data is made up ***", "*** SIMULADOR: estos datos son inventados ***"))?;
        }
        writeln!(file, "{}", tf!("{} · {}\n\nData it returns:", "{} · {}\n\nDatos que entrega:", module.short, module.name))?;
        for finding in found {
            writeln!(file, "  {}  {}", finding.label(), hex(&finding.data))?;
        }
        writeln!(file, "{}", tf!("\nChanges:", "\nCambios:"))?;
        Ok((path, file))
    }

    pub fn write_report(&mut self, report: &FullReport) -> io::Result<PathBuf> {
        self.reports += 1;
        let path = self.folder.join(tf!("report_{}.txt", "informe_{}.txt", self.reports));
        fs::write(&path, report.text(self.simulated))?;
        Ok(path)
    }

    /// A copy of the gearbox software, with a note next to it that explains what it is.
    pub fn tcm_dump(&mut self, start: u32, bytes: &[u8]) -> io::Result<PathBuf> {
        self.dumps += 1;
        let path = self.folder.join(tf!("TCM_copy_{}.bin", "copia_TCM_{}.bin", self.dumps));
        fs::write(&path, bytes)?;
        let note = self.folder.join(tf!("TCM_copy_{}.txt", "copia_TCM_{}.txt", self.dumps));
        let warning = if self.simulated { t!("*** SIMULATOR: made-up data ***\n\n", "*** SIMULADOR: datos inventados ***\n\n") } else { "" };
        fs::write(
            note,
            tf!("{warning}Copy of the automatic gearbox (TCM) software.\nFrom 0x{start:06X}, {} bytes ({} KB).\n\nKeep it safe: if other software is ever loaded into the gearbox, with this copy it is possible to go back to the current one.\n", "{warning}Copia del programa de la caja automática (TCM).\n\
                 Desde 0x{start:06X}, {} bytes ({} KB).\n\n\
                 Guárdala bien: si algún día se carga otro programa en la caja, con esta copia \
                 se puede volver al que tiene ahora.\n",
                bytes.len(),
                bytes.len() / 1024
            ),
        )?;
        Ok(path)
    }

    /// The TIPM configuration, and how it changed since this car was first read.
    pub fn config_file(&mut self, config: &Config, changes: &[String]) -> io::Result<()> {
        self.configs += 1;
        let mut file = File::create(self.folder.join(tf!("TIPM_configuration_{}.txt", "configuracion_TIPM_{}.txt", self.configs)))?;
        if self.simulated {
            writeln!(file, "{}", tf!("*** SIMULATOR: this data is made up ***", "*** SIMULADOR: estos datos son inventados ***"))?;
        }
        writeln!(file, "{}", tf!("TIPM configuration, {}\n", "Configuración de la central (TIPM), {}\n", moment(Local::now())))?;
        for (block, data) in config {
            writeln!(file, "  21{block:02X}  {}", hex(data))?;
        }
        writeln!(file, "{}", tf!("\nChanges since this car was first read:", "\nCambios desde la primera lectura de este auto:"))?;
        if changes.is_empty() {
            writeln!(file, "{}", tf!("  none", "  ninguno"))?;
        }
        for change in changes {
            writeln!(file, "  {change}")?;
        }
        file.sync_all()
    }

    /// What was there before clearing. How it ended up is noted below it.
    pub fn backup(&mut self, module: &Module, report: &FullReport) -> io::Result<File> {
        self.backups += 1;
        let path = self.folder.join(tf!("before_clearing_{}_{}.txt", "antes_de_borrar_{}_{}.txt", module.short, self.backups));
        let mut file = File::create(path)?;
        file.write_all(report.text(self.simulated).as_bytes())?;
        file.sync_all()?;
        Ok(file)
    }
}

/// It is written line by line, keeping nothing in memory: if the power goes in the middle of a fault, what
/// was recorded so far survives.
pub struct Recording {
    pub path: PathBuf,
    pub rows: usize,
    file: File,
}

impl Recording {
    fn create(path: PathBuf, names: &[Named]) -> io::Result<Self> {
        let mut file = File::create(&path)?;
        let header: Vec<String> = [t!("seconds", "segundos").to_owned(), t!("mark", "marca").to_owned()]
            .into_iter()
            .chain(CHANNELS.iter().map(|c| c.column.get().to_owned()))
            .chain(BLOCKS.iter().map(|b| format!("tcm_bytes_{b:02X}")))
            .chain(names.iter().map(|n| odometer::display(&n.name).replace([',', ';', '\n', '\r'], " ")))
            .collect();
        writeln!(file, "{}", header.join(t!(",", ";")))?;
        Ok(Self { path, rows: 0, file })
    }

    /// Commas and decimal points; in Spanish, semicolons and decimal commas. That is how Excel opens each properly.
    pub fn write(&mut self, sample: &Sample) -> io::Result<()> {
        let decimal = |v: f64| crate::lang::decimal(&format!("{v:.2}"));
        let row: Vec<String> = [decimal(sample.seconds), if sample.marked { t!("FAULT", "FALLA") } else { "" }.to_owned()]
            .into_iter()
            .chain(sample.values.iter().map(|v| v.map(decimal).unwrap_or_default()))
            .chain(sample.raw_blocks.iter().map(|b| b.clone().unwrap_or_default()))
            .chain(sample.named.iter().map(|v| v.map(decimal).unwrap_or_default()))
            .collect();
        self.rows += 1;
        writeln!(self.file, "{}", row.join(t!(",", ";")))
    }
}

pub struct FullReport<'a> {
    pub when: DateTime<Local>,
    pub car: Car<'a>,
    pub engine: &'a EngineSnapshot,
    pub modules: &'a [ModuleReport],
}

impl FullReport<'_> {
    fn text(&self, simulated: bool) -> String {
        let mut out = String::new();
        let mut line = |text: &str| {
            out.push_str(text);
            out.push('\n');
        };
        if simulated {
            line(t!("*** SIMULATOR: this data is made up ***\n", "*** SIMULADOR: estos datos son inventados ***\n"));
        }
        line(&tf!("Report of {}", "Informe del {}", moment(self.when)));
        line(&tf!("Program: openOBD {}", "Programa: openOBD {}", env!("CARGO_PKG_VERSION")));
        line(t!("\n== The car ==", "\n== El auto =="));
        for fact in Fact::ALL {
            line(&format!("{}: {}", fact.label(), self.car.get(fact).as_deref().unwrap_or(t!("no data", "sin dato"))));
        }
        line(&tf!("Battery: {}", "Batería: {}", self.car.adapter.voltage.as_deref().unwrap_or(t!("no data", "sin dato"))));

        if let Some(d) = Drivetrain::from_config(&self.car.known.config) {
            line(&tf!("Configured: wheel {:.1} cm high ({} mm circumference), axle ratio {:.2}, low range {:.2}", "Configurado: rueda de {:.1} cm de alto ({} mm de contorno), diferencial {:.2}, baja {:.2}",
                d.height(),
                d.tire,
                f64::from(d.axle) / 1000.0,
                f64::from(d.low_range) / 1000.0
            ));
        }

        // For the other cars the list includes control units that model may not have.
        let wrangler = self.car.family == Family::Wrangler;
        let shown = |m: &&ModuleReport| wrangler || m.outcome != Outcome::Silent;
        for m in self.modules.iter().filter(shown) {
            line(&format!("\n== {} · {} ==", m.module.short, m.module.name));
            line(&tf!("Address {:03X}/{:03X} ({})", "Dirección {:03X}/{:03X} ({})",
                m.address.tx,
                m.address.rx,
                m.basis()
            ));
            line(&m.summary());
            for code in &m.codes {
                let text = dtc::explain_in(&code.code, self.car.family.brand());
                let status = code.raw_status.map(|s| tf!(", status {s:02X}", ", estado {s:02X}")).unwrap_or_default();
                line(&format!("  {}  {text}  [{}{status}]", code.display_code(), code.states_text()));
            }
            if m.never_failed > 0 {
                line(&tf!("  ({} more code(s) that have never failed)", "  ({} códigos más que nunca han fallado)", m.never_failed));
            }
            for id in &m.identification {
                let text = id.text.as_deref().unwrap_or(t!("(not text)", "(no es texto)"));
                line(&format!("  {}: {text}  [{}]", id.label, hex(&id.data)));
            }
            if !m.readings.is_empty() {
                line(t!("  Data per the public library, unconfirmed on this car:", "  Datos según la biblioteca pública, sin confirmar en este auto:"));
            }
            for (name, value) in &m.readings {
                line(&format!("    {name}: {value}"));
            }
            if wrangler && m.module == TCM && m.outcome != Outcome::Silent {
                let year = self.car.vin.and_then(model_year);
                let verdict = Program::of(m).verdict(year);
                line(&tf!("  Gearbox software: {}. {}", "  Programa de la caja: {}. {}", verdict.title(), verdict.text(year)));
            }
            for detail in &m.details {
                line(&format!("    · {detail}"));
            }
        }
        if half_on(self.modules) {
            line(&format!("\n{HALF_ON}"));
        }
        let silent: Vec<_> = self.modules.iter().filter(|m| !shown(m) && m.module != PCM).map(|m| m.module.short).collect();
        if !silent.is_empty() {
            line(&tf!("\nDid not answer, and this car may not have them: {}.", "\nNo contestaron, y puede que este auto no los traiga: {}.", silent.join(", ")));
        }

        if !self.engine.values.is_empty() {
            line(t!("\n== Engine sensors ==", "\n== Sensores del motor =="));
        }
        for group in Group::ALL {
            let mut values = self.engine.values.iter().filter(|v| v.group == group).peekable();
            if values.peek().is_some() {
                line(&format!("{}:", group.name()));
            }
            for value in values {
                line(&format!("  {}: {}", value.name, value.text()));
            }
        }
        for (id, bytes) in &self.engine.untranslated {
            line(&tf!("  Not converted, sensor {id:02X}: {bytes}", "  Sin traducir, sensor {id:02X}: {bytes}"));
        }
        if !self.engine.self_checks.is_empty() {
            line(t!("\n== Internal engine checks ==", "\n== Revisiones internas del motor =="));
        }
        for check in &self.engine.self_checks {
            line(&format!("  {}: {}", check.name, if check.complete { t!("complete", "completa") } else { t!("pending", "pendiente") }));
        }
        for t in &self.engine.test_results {
            let result = if t.passed() { t!("within limits", "dentro del límite") } else { t!("OUT OF LIMITS", "FUERA DEL LÍMITE") };
            let (name, test) = (t.name(), t.test);
            line(&tf!("  {name}, test {test:02X}: {result} ({}; limits {} to {})", "  {name}, prueba {test:02X}: {result} ({}; límite {} a {})", t.value, t.min, t.max));
        }
        if let Some(frame) = &self.engine.freeze_frame {
            line(&tf!("\n== Snapshot from when fault {} occurred ==", "\n== Foto del momento de la falla {} ==", frame.code));
            for value in &frame.values {
                line(&format!("  {}: {}", value.name, value.text()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_from_the_old_name_are_still_found() {
        let home = std::env::temp_dir().join(format!("openobd-home-{}", std::process::id()));
        assert_eq!(root_in(&home), home.join("openOBD"));
        fs::create_dir_all(home.join("JeepDiag")).unwrap();
        assert_eq!(root_in(&home), home.join("JeepDiag"));
        fs::create_dir_all(home.join("openOBD")).unwrap();
        assert_eq!(root_in(&home), home.join("openOBD"));
        fs::remove_dir_all(&home).unwrap();
    }
}
