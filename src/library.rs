//! La biblioteca de autos: qué computadores tiene cada marca, qué datos entrega cada modelo y
//! cómo se traducen. Los archivos los arma `herramientas/biblioteca.py` desde proyectos públicos
//! (OBDb, opendbc y dtc-database); lo que dicen no se ha comprobado con esta app.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::elm::{Address, Bus};
use crate::mazda;
use crate::vehicle::{ACCENT, MAZDA, Module, PCM, TCM};

const CARS: &str = include_str!("../recursos/autos.txt");
const CODES: &str = include_str!("../recursos/codigos_marcas.txt");

struct Brand {
    name: &'static str,
    modules: Vec<Module>,
    models: Vec<(&'static str, &'static str)>,
}

struct Library {
    /// Una pregunta y sus datos, tal como vienen en el archivo.
    questions: Vec<(&'static str, Vec<&'static str>)>,
    brands: Vec<Brand>,
}

/// El Accent lleva su propia lista: la de la marca mezcla los de autos eléctricos e híbridos.
static ACCENT_MODULES: LazyLock<Vec<Module>> = LazyLock::new(|| [TCM, PCM].into_iter().chain(&ACCENT).cloned().collect());

static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
    let mut library = Library { questions: Vec::new(), brands: Vec::new() };
    for line in CARS.lines().filter(|l| !l.starts_with('#')) {
        let (kind, rest) = line.split_at(1);
        match kind {
            ">" => library.questions.push((rest, Vec::new())),
            "*" => library.brands.push(Brand { name: rest, modules: vec![TCM.clone(), PCM.clone()], models: Vec::new() }),
            "@" => {
                if let Some(brand) = library.brands.last_mut()
                    && let Some(module) = module(rest)
                {
                    brand.modules.push(module);
                }
            }
            "-" => library.brands.last_mut().into_iter().for_each(|b| b.models.push((rest, ""))),
            "=" => {
                let model = library.brands.last_mut().and_then(|b| b.models.last_mut());
                model.into_iter().for_each(|m| m.1 = rest);
            }
            // El dato de una pregunta: su primer campo puede venir vacío.
            _ => library.questions.last_mut().into_iter().for_each(|q| q.1.push(line)),
        }
    }
    for brand in &mut library.brands {
        if brand.name == "Mazda" {
            brand.modules.truncate(2);
            brand.modules.extend(MAZDA.iter().cloned());
        }
        tell_apart(&mut brand.modules);
    }
    library
});

fn fixed(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Dos computadores del mismo tipo se distinguen por su dirección.
fn tell_apart(modules: &mut [Module]) {
    let mut count = BTreeMap::new();
    modules.iter().for_each(|m| *count.entry(m.name).or_insert(0) += 1);
    for module in modules.iter_mut().filter(|m| count[m.name] > 1 && m.address != PCM.address && m.address != TCM.address) {
        module.name = fixed(format!("{} {}", module.name, module.short));
    }
}

/// «7E0,7E8,,engine». El motor y la caja de la norma ya están en la lista.
fn module(text: &'static str) -> Option<Module> {
    let mut fields = text.split(',');
    let address = address(&mut fields)?;
    let kind = fields.next().unwrap_or_default();
    // En los autos de 29 bits, el motor y la caja se encuentran al conectar.
    let known = [PCM.address, TCM.address].contains(&address) || address.tx > 0x7FF && ["engine", "transmission"].contains(&kind);
    let (name, what) = describe(kind);
    let short = fixed(short(address));
    (!known).then(|| Module {
        short,
        name: if name.is_empty() { fixed(format!("Computador {short}")) } else { name },
        what,
        address,
        speaks_obd: false,
        basis: "biblioteca pública de autos (OBDb y opendbc); por confirmar en este auto",
    })
}

/// La sigla de un computador sin nombre propio dice su dirección completa.
pub fn short(address: Address) -> String {
    let Address { tx, rx, ext, .. } = address;
    match ext {
        Some(ext) => format!("{tx:03X}.{ext:02X}"),
        None if tx > 0x7FF => format!("DA{:02X}", tx >> 8 & 0xFF),
        None if rx == tx + 8 => format!("{tx:03X}"),
        None => format!("{tx:03X}-{rx:03X}"),
    }
}

fn describe(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "engine" => ("Motor (otro)", "Otro computador del motor."),
        "transmission" => ("Caja (otro)", "Otro computador de la caja."),
        "bodyControl" => ("Carrocería", "Luces, seguros y accesorios."),
        "battery" => ("Batería principal", "La batería que mueve el auto."),
        "cluster" => ("Tablero", "Relojes, testigos y avisos."),
        "abs" => ("Frenos ABS", "Frenos y control de estabilidad."),
        "hybridControl" => ("Sistema híbrido", "Coordina el motor eléctrico y el de combustión."),
        "motor" => ("Motor eléctrico", "Controla el motor eléctrico."),
        "charger" => ("Cargador", "Carga la batería principal."),
        "tpms" => ("Presión de ruedas", "Recibe lo que mandan los sensores de las ruedas."),
        "steering" => ("Dirección", "La dirección asistida."),
        "gateway" => ("Pasarela", "Conecta las redes del auto."),
        "hvac" => ("Climatización", "Aire acondicionado y calefacción."),
        "airbag" => (AIRBAGS, "Controla los airbags. La app solo lee sus códigos."),
        "telematics" => ("Conexión a internet", "Llamada de emergencia y servicios en línea."),
        "vehicleControl" => ("Control del vehículo", "Coordina a los demás computadores."),
        "allWheelDrive" => ("Tracción 4x4", "Reparte la fuerza entre los ejes."),
        "driverAssistance" => ("Asistencia de manejo", "Ayudas para mantener la pista y la distancia."),
        "radar" => ("Radar delantero", "Mide la distancia al auto de adelante."),
        "camera" => ("Cámara delantera", "Mira las líneas del camino y los autos."),
        "shifter" => ("Selector de marchas", "Lee la palanca o los botones de la caja."),
        "booster" => ("Freno eléctrico", "Da la fuerza al pedal del freno."),
        "hud" => ("Proyector de datos", "Muestra datos en el parabrisas."),
        _ => ("", "La biblioteca conoce su dirección, pero no dice qué controla."),
    }
}

pub const AIRBAGS: &str = "Airbags";

fn address<'a>(fields: &mut impl Iterator<Item = &'a str>) -> Option<Address> {
    let mut hex = || u32::from_str_radix(fields.next()?, 16).ok();
    let (tx, rx) = (hex()?, hex()?);
    let ext = hex().map(|e| e as u8);
    Some(Address { tx, rx, ext, bus: Bus::Main })
}

/// Un auto de la biblioteca: la marca y, si se sabe, el modelo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarId {
    brand: u16,
    model: Option<u16>,
}

pub fn brands() -> impl Iterator<Item = &'static str> {
    LIBRARY.brands.iter().map(|b| b.name)
}

pub fn models(brand: &str) -> Vec<&'static str> {
    LIBRARY.brands.iter().filter(|b| b.name == brand).flat_map(|b| b.models.iter().map(|m| m.0)).collect()
}

/// La biblioteca escribe los guiones como espacios: «CX 5» es el CX-5.
pub fn display(model: &str) -> String {
    match model.split_once(' ') {
        Some((start @ ("CX" | "MX" | "C" | "CR" | "HR" | "BR" | "ZR" | "WR"), rest)) => format!("{start}-{rest}"),
        _ => model.to_owned(),
    }
}

/// Un modelo vacío es «no sé cuál».
pub fn find(brand: &str, model: &str) -> Option<CarId> {
    let index = LIBRARY.brands.iter().position(|b| b.name == brand)?;
    let models = &LIBRARY.brands[index].models;
    let model = if model.is_empty() { None } else { Some(models.iter().position(|m| m.0 == model)? as u16) };
    Some(CarId { brand: index as u16, model })
}

/// La marca sale de los tres primeros caracteres del chasis. El modelo casi nunca se puede
/// saber: cada fábrica lo anota a su manera.
pub fn from_vin(vin: &str) -> Option<CarId> {
    // JM3 en Norteamérica; JMZ, JM0, JM6 o JM7 en el resto. Después van el modelo y la generación.
    if vin.starts_with("JM") && vin.get(3..5) == Some("KF") {
        return find("Mazda", "CX-5").or_else(|| find("Mazda", "CX 5"));
    }
    let brand = MAKERS.iter().filter(|(start, _)| vin.starts_with(start)).max_by_key(|(start, _)| start.len())?.1;
    find(brand, "")
}

impl CarId {
    fn entry(self) -> &'static Brand {
        &LIBRARY.brands[usize::from(self.brand)]
    }

    pub fn brand(self) -> &'static str {
        self.entry().name
    }

    pub fn model(self) -> Option<&'static str> {
        self.model.map(|m| self.entry().models[usize::from(m)].0)
    }

    pub fn modules(self) -> &'static [Module] {
        if (self.brand(), self.model()) == ("Hyundai", Some("Accent")) { &ACCENT_MODULES } else { &self.entry().modules }
    }

    /// Lo que se le puede preguntar a un computador de este modelo.
    pub fn questions(self, address: Address, year: Option<u16>) -> Vec<Question> {
        let Some(model) = self.model else { return Vec::new() };
        let used = self.entry().models[usize::from(model)].1;
        let here = used.split(',').filter_map(|item| {
            let (index, years) = item.split_once(':').unwrap_or((item, ""));
            let (head, signals) = LIBRARY.questions.get(index.parse::<usize>().ok()?)?;
            (applies(years, year)).then_some((head, signals))
        });
        here.filter_map(|(head, signals)| Question::parse(head, signals).filter(|q| q.address == address)).collect()
    }
}

/// «2018-2020», «-2018», «2025-», «2019+2021», o «2028-2020» para todos menos esos de en medio.
/// Sin saber el año se pregunta igual: lo peor que pasa es que no conteste.
fn applies(rule: &str, year: Option<u16>) -> bool {
    let (Some(year), false) = (year, rule.is_empty()) else { return true };
    let Some((from, to)) = rule.split_once('-') else { return rule.split('+').any(|y| y.parse() == Ok(year)) };
    let (from, to) = (from.parse().unwrap_or(0), to.parse().unwrap_or(u16::MAX));
    if from > to { year >= from || year <= to } else { (from..=to).contains(&year) }
}

pub struct Question {
    pub address: Address,
    pub bytes: Vec<u8>,
    pub signals: Vec<Signal>,
}

impl Question {
    fn parse(head: &str, signals: &[&'static str]) -> Option<Self> {
        let mut fields = head.split(',');
        let address = address(&mut fields)?;
        let bytes = crate::knowledge::bytes_from(fields.next()?)?;
        Some(Self { address, bytes, signals: signals.iter().filter_map(|s| Signal::parse(s)).collect() })
    }
}

/// Un dato: en qué bits de la respuesta está y cómo se convierte.
pub struct Signal {
    /// Qué es, si es uno de los datos comunes a todos los autos.
    pub metric: &'static str,
    english: &'static str,
    start: usize,
    length: usize,
    signed: bool,
    little: bool,
    multiply: f64,
    divide: f64,
    add: f64,
    least: f64,
    most: f64,
    /// Desde aquí hacia abajo, o hacia arriba, significa «sin dato».
    empty_below: Option<f64>,
    empty_above: Option<f64>,
    unit: &'static str,
    options: &'static str,
}

impl Signal {
    fn parse(line: &'static str) -> Option<Self> {
        let f: Vec<&str> = line.split(';').collect();
        let number = |i: usize| f.get(i).and_then(|t| t.parse::<f64>().ok());
        Some(Self {
            metric: f[0],
            english: f.get(1)?,
            start: f.get(2)?.parse().ok()?,
            length: f.get(3)?.parse().ok().filter(|l| (1..=64).contains(l))?,
            signed: f.get(4)?.contains('s'),
            little: f[4].contains('l'),
            multiply: number(5).unwrap_or(1.0),
            divide: number(6).unwrap_or(1.0),
            add: number(7).unwrap_or(0.0),
            least: number(8).unwrap_or(f64::MIN),
            most: number(9).unwrap_or(f64::MAX),
            empty_below: number(10),
            empty_above: number(11),
            unit: f.get(12)?,
            options: f.get(13).copied().unwrap_or_default(),
        })
    }

    fn raw(&self, data: &[u8]) -> Option<i64> {
        let end = self.start + self.length;
        if end > data.len() * 8 {
            return None;
        }
        let mut raw = (self.start..end).fold(0u64, |sum, bit| sum << 1 | u64::from(data[bit / 8] >> (7 - bit % 8) & 1));
        if self.little && self.length.is_multiple_of(8) {
            raw = raw.swap_bytes() >> (64 - self.length);
        }
        let unused = 64 - self.length;
        Some(if self.signed { (raw << unused) as i64 >> unused } else { raw as i64 })
    }

    /// `None` si el dato no viene, o si está fuera de lo que puede marcar.
    pub fn value(&self, data: &[u8]) -> Option<f64> {
        let value = self.raw(data)? as f64 * self.multiply / self.divide + self.add;
        let empty = self.empty_below.is_some_and(|e| value <= e) || self.empty_above.is_some_and(|e| value >= e);
        (!empty && value >= self.least - 1e-6 && value <= self.most + 1e-6).then_some(value)
    }

    pub fn text(&self, data: &[u8]) -> Option<String> {
        if !self.options.is_empty() {
            let raw = self.raw(data)?.to_string();
            return self.options.split('|').filter_map(|o| o.split_once('=')).find(|(k, _)| *k == raw).map(|(_, v)| v.to_owned());
        }
        let value = self.value(data)?;
        let choose = |zero: &str, other: &str| Some(if value == 0.0 { zero } else { other }.to_owned());
        let (value, unit) = match self.unit {
            "offon" => return choose("apagado", "encendido"),
            "onoff" => return choose("encendido", "apagado"),
            "noyes" => return choose("no", "sí"),
            "yesno" => return choose("sí", "no"),
            "fahrenheit" => ((value - 32.0) / 1.8, "°C"),
            "miles" => (value * 1.609_344, "km"),
            "milesPerHour" => (value * 1.609_344, "km/h"),
            other => (value, UNITS.iter().find(|(name, _)| *name == other).map_or("", |(_, unit)| unit)),
        };
        // Un voltaje de 0,95 necesita sus dos decimales; un odómetro, ninguno.
        let digits = if value.abs() < 10.0 { 2 } else { usize::from(value.abs() < 1000.0) };
        let number = format!("{value:.digits$}");
        let number = if number.contains('.') { number.trim_end_matches('0').trim_end_matches('.') } else { &number };
        Some(format!("{} {unit}", number.replace('.', ",")).trim_end().to_owned())
    }

    /// En español si es de los comunes; si no, como viene en la biblioteca, en inglés.
    pub fn name(&self) -> &'static str {
        METRICS.iter().find(|(metric, _)| *metric == self.metric).map_or(self.english, |(_, name)| name)
    }

    /// En kilómetros, si es el odómetro.
    pub fn odometer(&self, data: &[u8]) -> Option<f64> {
        let factor = match (self.metric, self.unit) {
            ("odometer", "kilometers") => 1.0,
            ("odometer", "miles") => 1.609_344,
            ("odometer", "meters") => 0.001,
            _ => return None,
        };
        self.value(data).map(|v| v * factor)
    }
}

/// Lo que significa un código en una marca, en inglés. Primero lo que dice la marca.
pub fn code(brand: Option<&str>, code: &str) -> Option<&'static str> {
    static BY_BRAND: LazyLock<Vec<(&str, BTreeMap<&str, &str>)>> = LazyLock::new(|| {
        let mut lists = vec![("", BTreeMap::new())];
        for line in CODES.lines().filter(|l| !l.starts_with('#')) {
            if let Some(brands) = line.strip_prefix('*') {
                lists.push((brands, BTreeMap::new()));
            } else if let (Some((code, text)), Some(list)) = (line.split_once(';'), lists.last_mut()) {
                list.1.insert(code, text);
            }
        }
        lists
    });
    let own = BY_BRAND.iter().find(|(brands, _)| brand.is_some_and(|b| brands.split(',').any(|x| x == b)));
    own.into_iter().chain(BY_BRAND.first()).find_map(|(_, list)| list.get(code).copied())
}

const UNITS: [(&str, &str); 36] = [
    ("volts", "V"), ("millivolts", "mV"), ("celsius", "°C"), ("percent", "%"), ("degrees", "°"),
    ("kilometersPerHour", "km/h"), ("kilometers", "km"), ("rpm", "RPM"), ("milliseconds", "ms"),
    ("newtonMeters", "Nm"), ("kilopascal", "kPa"), ("amps", "A"), ("bars", "bar"), ("psi", "psi"),
    ("millimeters", "mm"), ("milliamps", "mA"), ("seconds", "s"), ("liters", "L"), ("kilowattHours", "kWh"),
    ("ampereHours", "Ah"), ("metersPerSecondSquared", "m/s²"), ("minutes", "min"), ("hours", "h"),
    ("kilowatts", "kW"), ("gravity", "g"), ("gramsPerSecond", "g/s"), ("watts", "W"), ("centimeters", "cm"),
    ("kilogramsPerHour", "kg/h"), ("ohms", "Ω"), ("milliohms", "mΩ"), ("meters", "m"), ("hertz", "Hz"),
    ("kiloohms", "kΩ"), ("gallons", "gal"), ("litersPerHour", "L/h"),
];

const METRICS: [(&str, &str); 48] = [
    ("frontLeftTirePressure", "Presión delantera izquierda"),
    ("frontRightTirePressure", "Presión delantera derecha"),
    ("rearLeftTirePressure", "Presión trasera izquierda"),
    ("rearRightTirePressure", "Presión trasera derecha"),
    ("frontLeftTireTemperature", "Temperatura rueda del. izq."),
    ("frontRightTireTemperature", "Temperatura rueda del. der."),
    ("rearLeftTireTemperature", "Temperatura rueda tras. izq."),
    ("rearRightTireTemperature", "Temperatura rueda tras. der."),
    ("starterBatteryStateOfCharge", "Carga de la batería de 12 V"),
    ("starterBatteryVoltage", "Voltaje de la batería de 12 V"),
    ("odometer", "Odómetro"),
    ("speed", "Velocidad"),
    ("gearSelector", "Posición de la palanca"),
    ("gear", "Marcha"),
    ("pluggedIn", "Enchufado"),
    ("isCharging", "Cargando"),
    ("stateOfCharge", "Carga de la batería principal"),
    ("stateOfHealth", "Salud de la batería principal"),
    ("tractionBatteryCurrent", "Corriente de la batería principal"),
    ("tractionBatteryVoltage", "Voltaje de la batería principal"),
    ("tractionBatteryCapacity", "Capacidad de la batería principal"),
    ("electricRange", "Autonomía eléctrica"),
    ("massAirFlow", "Flujo de aire"),
    ("fuelTankLevel", "Combustible"),
    ("fuelRange", "Autonomía"),
    ("fuelRate", "Consumo"),
    ("engineOilTemperature", "Aceite del motor"),
    ("transmissionFluidTemperature", "Aceite de la caja"),
    ("engineCoolantTemperature", "Refrigerante"),
    ("intakeAirTemperature", "Aire de admisión"),
    ("boostPressure", "Presión del turbo"),
    ("absoluteBoostPressure", "Presión de admisión, absoluta"),
    ("barometricPressure", "Presión atmosférica"),
    ("longitudinalAcceleration", "Aceleración a lo largo"),
    ("lateralAcceleration", "Aceleración de lado"),
    ("engineSpeed", "Revoluciones"),
    ("engineLoad", "Carga del motor"),
    ("absoluteEngineLoad", "Carga absoluta del motor"),
    ("throttlePosition", "Mariposa"),
    ("shortTermFuelTrim", "Ajuste de mezcla"),
    ("commandedLambda", "Mezcla pedida (lambda)"),
    ("o2Lambda", "Mezcla medida (lambda)"),
    ("distanceSinceDTCsCleared", "Distancia desde el último borrado"),
    ("storedDTCCount", "Códigos guardados"),
    ("checkEngineLightOn", "Check engine"),
    ("cruiseActive", "Control de crucero"),
    ("cruiseSetSpeed", "Velocidad del control de crucero"),
    ("driveMode", "Modo de manejo"),
];

/// Comienzo del chasis → marca. Son los códigos de fábrica de la norma ISO 3780. En los que una
/// fábrica usa para varias marcas (Chrysler) va la más común; la persona puede corregirlo.
const MAKERS: &[(&str, &str)] = &[
    ("JM", "Mazda"), ("3MZ", "Mazda"), ("3MY", "Mazda"), ("MM6", "Mazda"), ("MM7", "Mazda"), ("MM8", "Mazda"),
    ("7MM", "Mazda"), ("4F2", "Mazda"), ("4F4", "Mazda"), ("1YV", "Mazda"),
    ("JMB", "Mitsubishi"), ("JMY", "Mitsubishi"), ("JA3", "Mitsubishi"), ("JA4", "Mitsubishi"), ("4A3", "Mitsubishi"),
    ("4A4", "Mitsubishi"), ("MMA", "Mitsubishi"), ("MMB", "Mitsubishi"), ("MMC", "Mitsubishi"), ("ML3", "Mitsubishi"),
    ("JT", "Toyota"), ("1T", "Toyota"), ("2T", "Toyota"), ("3T", "Toyota"), ("4T", "Toyota"), ("5T", "Toyota"),
    ("MR0", "Toyota"), ("MR2", "Toyota"), ("8AJ", "Toyota"), ("9BR", "Toyota"), ("AHT", "Toyota"), ("SB1", "Toyota"),
    ("VNK", "Toyota"), ("NMT", "Toyota"), ("MHF", "Toyota"), ("MBJ", "Toyota"), ("7MU", "Toyota"),
    ("JTH", "Lexus"), ("JTJ", "Lexus"), ("2T2", "Lexus"), ("58A", "Lexus"), ("JDA", "Daihatsu"),
    ("JH", "Honda"), ("1HG", "Honda"), ("2HG", "Honda"), ("2HK", "Honda"), ("3HG", "Honda"), ("3CZ", "Honda"),
    ("5FN", "Honda"), ("5FP", "Honda"), ("5J6", "Honda"), ("7FA", "Honda"), ("19X", "Honda"), ("SHH", "Honda"),
    ("SHS", "Honda"), ("93H", "Honda"), ("MRH", "Honda"), ("MLH", "Honda"), ("LUC", "Honda"),
    ("JH4", "Acura"), ("19U", "Acura"), ("5J8", "Acura"), ("5FR", "Acura"),
    ("JN", "Nissan"), ("1N", "Nissan"), ("3N", "Nissan"), ("5N1", "Nissan"), ("VSK", "Nissan"), ("SJN", "Nissan"),
    ("MNT", "Nissan"), ("MDH", "Nissan"), ("94D", "Nissan"), ("8AN", "Nissan"),
    ("JNK", "Infiniti"), ("JNR", "Infiniti"), ("JNX", "Infiniti"), ("5N3", "Infiniti"), ("3PC", "Infiniti"),
    ("JF", "Subaru"), ("4S3", "Subaru"), ("4S4", "Subaru"),
    ("JS", "Suzuki"), ("TSM", "Suzuki"), ("MA3", "Suzuki"), ("MBH", "Suzuki"), ("MHY", "Suzuki"),
    ("KMH", "Hyundai"), ("KM8", "Hyundai"), ("KMF", "Hyundai"), ("MAL", "Hyundai"), ("NLH", "Hyundai"),
    ("TMA", "Hyundai"), ("9BH", "Hyundai"), ("5NP", "Hyundai"), ("5NM", "Hyundai"), ("5NT", "Hyundai"),
    ("3KM", "Hyundai"), ("LBE", "Hyundai"), ("KMT", "Genesis"), ("KMU", "Genesis"),
    ("KN", "Kia"), ("3KP", "Kia"), ("5XX", "Kia"), ("5XY", "Kia"), ("U5Y", "Kia"), ("U6Y", "Kia"), ("MZB", "Kia"),
    ("LJD", "Kia"),
    ("1G1", "Chevrolet"), ("1GC", "Chevrolet"), ("1GN", "Chevrolet"), ("1GB", "Chevrolet"), ("2G1", "Chevrolet"),
    ("2GN", "Chevrolet"), ("2GC", "Chevrolet"), ("3G1", "Chevrolet"), ("3GN", "Chevrolet"), ("3GC", "Chevrolet"),
    ("KL", "Chevrolet"), ("8AG", "Chevrolet"), ("9BG", "Chevrolet"), ("LSG", "Chevrolet"), ("LZW", "Chevrolet"),
    ("1GT", "GMC"), ("1GK", "GMC"), ("2GT", "GMC"), ("2GK", "GMC"), ("3GT", "GMC"), ("3GK", "GMC"),
    ("1G4", "Buick"), ("2G4", "Buick"), ("5GA", "Buick"), ("LRB", "Buick"), ("KL4", "Buick"),
    ("1G6", "Cadillac"), ("1GY", "Cadillac"), ("3GY", "Cadillac"), ("LRE", "Cadillac"), ("6G1", "Holden"),
    ("1F", "Ford"), ("2F", "Ford"), ("3F", "Ford"), ("WF0", "Ford"), ("9BF", "Ford"), ("8AF", "Ford"), ("MAJ", "Ford"),
    ("MNB", "Ford"), ("MNC", "Ford"), ("MPB", "Ford"), ("6FP", "Ford"), ("NM0", "Ford"), ("1ZV", "Ford"), ("LVS", "Ford"),
    ("1LN", "Lincoln"), ("2LM", "Lincoln"), ("3LN", "Lincoln"), ("5LM", "Lincoln"),
    ("WV", "Volkswagen"), ("1VW", "Volkswagen"), ("1V2", "Volkswagen"), ("3VW", "Volkswagen"), ("3VV", "Volkswagen"),
    ("9BW", "Volkswagen"), ("8AW", "Volkswagen"), ("AAV", "Volkswagen"), ("LSV", "Volkswagen"), ("LFV", "Volkswagen"),
    ("WAU", "Audi"), ("WA1", "Audi"), ("WUA", "Audi"), ("TRU", "Audi"), ("TMB", "Skoda"), ("VSS", "Seat"),
    ("WP0", "Porsche"), ("WP1", "Porsche"),
    ("WBA", "BMW"), ("WBS", "BMW"), ("WBX", "BMW"), ("WBY", "BMW"), ("4US", "BMW"), ("5U", "BMW"), ("5YM", "BMW"),
    ("3MW", "BMW"), ("3MF", "BMW"), ("98M", "BMW"), ("LBV", "BMW"), ("WMW", "MINI"),
    ("WDB", "Mercedes-Benz"), ("WDC", "Mercedes-Benz"), ("WDD", "Mercedes-Benz"), ("WDF", "Mercedes-Benz"),
    ("W1", "Mercedes-Benz"), ("4JG", "Mercedes-Benz"), ("55S", "Mercedes-Benz"), ("8AC", "Mercedes-Benz"),
    ("VSA", "Mercedes-Benz"),
    ("VF1", "Renault"), ("93Y", "Renault"), ("8A1", "Renault"), ("9FB", "Renault"), ("MEE", "Renault"), ("UU1", "Dacia"),
    ("VF3", "Peugeot"), ("VR3", "Peugeot"), ("8AD", "Peugeot"), ("936", "Peugeot"),
    ("VF7", "Citroen"), ("VR7", "Citroen"), ("8BC", "Citroen"), ("935", "Citroen"),
    ("W0L", "Opel"), ("W0V", "Opel"), ("VXK", "Opel"),
    ("ZFA", "Fiat"), ("9BD", "Fiat"), ("8AP", "Fiat"), ("ZAR", "Alfa Romeo"), ("ZAS", "Alfa Romeo"), ("ZAM", "Maserati"),
    ("1J", "Jeep"), ("1C4", "Jeep"), ("3C4", "Jeep"), ("ZAC", "Jeep"), ("988", "Jeep"),
    ("1B3", "Dodge"), ("1D", "Dodge"), ("2B3", "Dodge"), ("2C3", "Dodge"), ("2D", "Dodge"), ("3D", "Dodge"),
    ("1C6", "Ram"), ("3C6", "Ram"), ("3C7", "Ram"), ("1C3", "Chrysler"), ("2A4", "Chrysler"), ("2A8", "Chrysler"),
    ("2C4", "Chrysler"), ("YV", "Volvo"), ("LYV", "Volvo"), ("7JR", "Volvo"),
    ("SAL", "Land Rover"), ("SAJ", "Jaguar"), ("SAD", "Jaguar"), ("LSJ", "MG"), ("SDP", "MG"),
    ("LGW", "Haval"), ("LGX", "BYD"), ("LC0", "BYD"), ("LPE", "BYD"), ("LS4", "Changan"), ("LS5", "Changan"),
    ("LMG", "GAC"),
];

/// Los computadores que se encuentran al buscar y que la tabla de Mazda nombra.
pub fn extra(tx: u32) -> Option<&'static str> {
    mazda::EXTRAS.iter().find(|(extra, _)| *extra == tx).map(|(_, name)| *name)
}

/// Un computador de la biblioteca por su sigla. Como la sigla dice la dirección, da lo mismo de
/// qué marca salga.
pub fn by_short(short: &str) -> Option<&'static Module> {
    LIBRARY.brands.iter().flat_map(|b| &b.modules).find(|m| m.short == short)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::ReadRequest;

    fn cx5() -> CarId {
        // Número inventado.
        from_vin("JM3KFBDM0N0000000").unwrap()
    }

    /// Lo que diría un computador del CX-5 con esa respuesta.
    fn told(short: &str, question: &[u8], data: &[u8]) -> Vec<(&'static str, String)> {
        let address = cx5().modules().iter().find(|m| m.short == short).unwrap().address;
        let asked = cx5().questions(address, Some(2022)).into_iter().filter(|q| q.bytes == question);
        asked.flat_map(|q| q.signals).filter_map(|s| Some((s.name(), s.text(data)?))).collect()
    }

    #[test]
    fn the_chassis_number_says_the_brand() {
        assert_eq!((cx5().brand(), cx5().model()), ("Mazda", Some("CX 5")));
        for (vin, brand) in [("JTDKN3DU0A0000000", "Toyota"), ("JTHBK1GG000000000", "Lexus"), ("KMHCT4AE0C0000000", "Hyundai"),
            ("9BWAB05U000000000", "Volkswagen"), ("JMBXTGF2W00000000", "Mitsubishi"), ("JM0GL000000000000", "Mazda")]
        {
            let car = from_vin(vin).unwrap();
            assert_eq!((car.brand(), car.model()), (brand, None));
        }
        assert_eq!(from_vin("S1MULAD0R00000000"), None);
        for (_, brand) in MAKERS {
            assert!(find(brand, "").is_some(), "{brand} no está en la biblioteca");
        }
    }

    #[test]
    fn known_values_are_translated() {
        assert_eq!(told("TCM", &[0x22, 0x1E, 0x1C], &[0x05, 0x50]), [("Aceite de la caja", "85 °C".to_owned())]);
        assert_eq!(told("TCM", &[0x22, 0x1E, 0x1C], &[0xFF, 0xB0]), [("Aceite de la caja", "-5 °C".to_owned())], "bajo cero");
        assert_eq!(told("IC", &[0x22, 0x2A, 0x06], &[0xB6]), [("Presión delantera izquierda", "2,5 bar".to_owned())]);
        assert_eq!(told("IC", &[0x22, 0x2A, 0x06], &[0xFF]), [], "sin sensor no hay presión");
        assert_eq!(told("IC", &[0x22, 0xDD, 0x01], &[0x00, 0xC3, 0x50]), [("Odómetro", "50000 km".to_owned())]);
        assert_eq!(told("DSC", &[0x22, 0x2B, 0x06], &[]), []);
    }

    #[test]
    fn the_whole_library_only_reads() {
        assert!(LIBRARY.brands.len() > 40 && LIBRARY.brands.iter().map(|b| b.models.len()).sum::<usize>() > 500);
        for (head, signals) in &LIBRARY.questions {
            let question = Question::parse(head, signals).unwrap_or_else(|| panic!("{head}"));
            assert!(ReadRequest::new(&question.bytes).is_ok(), "{head}");
            assert!(matches!(question.bytes[0], 0x21 | 0x22), "{head}");
            assert_eq!(question.signals.len(), signals.len(), "{head}");
        }
    }

    #[test]
    fn a_short_name_always_means_the_same_address() {
        let mut seen: BTreeMap<&str, Address> = BTreeMap::new();
        for module in LIBRARY.brands.iter().flat_map(|b| &b.modules) {
            assert_eq!(*seen.entry(module.short).or_insert(module.address), module.address, "{}", module.short);
        }
    }

    #[test]
    fn years() {
        assert!(applies("", Some(2022)) && applies("2018-2020", None));
        assert!(applies("2018-", Some(2022)) && !applies("-2018", Some(2022)) && applies("2021+2022", Some(2022)));
        assert!(applies("2025-2020", Some(2019)) && !applies("2025-2020", Some(2022)));
    }

    #[test]
    fn codes_depend_on_the_brand() {
        assert_eq!(code(Some("Mazda"), "P1101"), Some("Mass Air Flow Sensor Circuit Out Of Self-Test Range"));
        assert_eq!(code(None, "P1101"), None);
        // Los de la norma están en español en la otra lista.
        assert_eq!(crate::dtc::explain_in("U0121", Some("Toyota")), "Sin comunicación con el módulo ABS");
    }

    #[test]
    fn numbers_inside_a_byte_and_backwards() {
        let signal = |line| Signal::parse(line).unwrap();
        assert_eq!(signal(";x;4;4;;;;;;;;;scalar;").value(&[0xA7]), Some(7.0));
        assert_eq!(signal(";x;0;16;l;;;;;;;;scalar;").value(&[0x34, 0x12]), Some(f64::from(0x1234)));
        assert_eq!(signal(";x;0;8;s;;2;;;;;;scalar;").value(&[0xFE]), Some(-1.0));
        assert_eq!(signal(";x;0;8;;;;;;;;;;1=P|2=R").text(&[2]).as_deref(), Some("R"));
    }
}
