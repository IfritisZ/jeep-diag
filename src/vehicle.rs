//! Qué auto es, qué módulos tiene y cómo se les piden los códigos y la identificación.

use std::sync::LazyLock;

use crate::dtc::{self, Dtc, Reading};
use crate::elm::{Adapter, Address, Bus, RequestError};
use crate::library::{self, CarId};
use crate::mazda;
use crate::pids::{self, Measurement};
use crate::request::{ReadRequest, hex};
use crate::settings;
use crate::shape::{Body, Doors};
use crate::software;

/// Un computador del auto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub short: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub address: Address,
    pub speaks_obd: bool,
    /// De dónde salió la dirección, y si ya contestó en un auto real.
    pub basis: &'static str,
}

const LISTED: &str = "tabla pública de computadores Chrysler; por confirmar en este Jeep";
const SEEN: &str = "tabla pública de computadores Chrysler · confirmada en un JK 2012 real";

/// Qué auto es, y de eso depende a qué computadores se les pregunta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// El que la app conoce por dentro.
    Wrangler,
    /// De la biblioteca pública: la marca y, si se sabe, el modelo.
    Library(CarId),
    /// Solo lo que manda la norma OBD.
    Other,
}

impl Family {
    /// Como se eligió en la lista. Del Wrangler JK la app sabe más que la biblioteca.
    pub fn chosen(brand: &str, model: &str) -> Option<Self> {
        if (brand, model) == ("Jeep", "Wrangler JK") {
            return Some(Self::Wrangler);
        }
        library::find(brand, model).map(Self::Library)
    }

    /// Qué auto de la biblioteca es. Del Wrangler se usan sus datos, además de lo que sabe la app.
    fn car(self, generation: Option<Generation>) -> Option<CarId> {
        match self {
            Self::Wrangler if generation == Some(Generation::Jl) => library::find("Jeep", "Wrangler"),
            Self::Wrangler => library::find("Jeep", "Wrangler JK"),
            Self::Library(car) => Some(car),
            Self::Other => None,
        }
    }

    pub fn brand(self) -> Option<&'static str> {
        match self {
            Self::Wrangler => Some("Jeep"),
            Self::Library(car) => Some(car.brand()),
            Self::Other => None,
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Wrangler => "Jeep Wrangler".into(),
            Self::Library(car) => format!("{} {}", car.brand(), library::display(car.model().unwrap_or_default())).trim_end().into(),
            Self::Other => "Auto".into(),
        }
    }

    /// Los computadores que se leen en cada auto.
    pub fn modules(self) -> &'static [Module] {
        match self {
            Self::Wrangler => &MODULES,
            Self::Library(car) => car.modules(),
            Self::Other => &MODULES[..2],
        }
    }
}

/// Qué auto es, si su chasis lo dice.
pub fn family(vin: &str) -> Option<Family> {
    if generation(vin).is_some() {
        return Some(Family::Wrangler);
    }
    library::from_vin(vin).map(Family::Library)
}

/// Los del Wrangler. Los dos primeros valen para cualquier auto. Las siglas no se repiten,
/// porque con ellas se guarda lo aprendido.
pub static MODULES: [Module; 12] = [
    Module {
        short: "TCM",
        name: "Caja automática",
        what: "Decide los cambios y vigila si la caja patina.",
        address: Address::new(0x7E1, 0x7E9),
        speaks_obd: true,
        basis: "norma OBD y proyecto público Ultimate-NAG52 · confirmada en un JK 2012 real y vista en varios CX-5 2022",
    },
    Module {
        short: "PCM",
        name: "Motor",
        what: "Controla el motor y sus sensores.",
        address: Address::new(0x7E0, 0x7E8),
        speaks_obd: true,
        basis: "norma OBD · confirmada en un JK 2012 real y vista en varios CX-5 2022",
    },
    Module {
        short: "ABS",
        name: "Frenos ABS",
        what: "Mide la velocidad de cada rueda; la caja usa ese dato.",
        address: Address::new(0x784, 0x785),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ESM",
        name: "Palanca de cambios",
        what: "Informa en qué posición está la palanca.",
        address: Address::new(0x788, 0x789),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TIPM",
        name: "Fusibles y central",
        what: "Reparte la corriente y conecta las redes del auto.",
        address: Address::new(0x620, 0x504),
        speaks_obd: false,
        basis: "vista en un JK 2018 y en el JL · confirmada en el JK 2012 real",
    },
    Module {
        short: "CCN",
        name: "Tablero",
        what: "Relojes, testigos y avisos.",
        address: Address::new(0x6A0, 0x514),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "SAS",
        name: "Dirección",
        what: "Mide cuánto está girado el volante. Sus fallas las guarda el ABS.",
        address: Address::new(0x622, 0x484),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ORC",
        name: "Airbags",
        what: "Controla los airbags. La app solo lee sus códigos.",
        address: Address::new(0x6E0, 0x51C),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TPM",
        name: "Presión de ruedas",
        what: "Vigila la presión de las ruedas.",
        address: Address::new(0x7DA, 0x7DB),
        speaks_obd: false,
        basis: LISTED,
    },
    Module {
        short: "HVAC",
        name: "Climatización",
        what: "Aire acondicionado y calefacción.",
        address: Address::new(0x688, 0x511),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "RADIO",
        name: "Radio",
        what: "Equipo de audio.",
        address: Address::new(0x6B0, 0x516),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "WCM",
        name: "Inmovilizador",
        what: "Reconoce la llave al dar contacto.",
        address: Address::new(0x600, 0x500),
        speaks_obd: false,
        basis: SEEN,
    },
];

/// Los del Mazda CX-5, además del motor y la caja. Valen para los demás Mazda recientes.
pub static MAZDA: [Module; 12] = [
    Module {
        short: "IC",
        name: "Tablero",
        what: "Relojes, testigos, avisos y odómetro.",
        address: Address::plus8(0x720),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "FBCM",
        name: "Carrocería",
        what: "Luces, seguros, limpiaparabrisas y sensor de la batería.",
        address: Address::plus8(0x726),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "DSC",
        name: "Frenos ABS",
        what: "Frenos, control de estabilidad y velocidad de cada rueda.",
        address: Address::plus8(0x760),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "EPS",
        name: "Dirección",
        what: "La dirección asistida eléctrica.",
        address: Address::plus8(0x730),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "AWD",
        name: "Tracción 4x4",
        what: "Reparte la fuerza a las ruedas traseras. No está en los 4x2.",
        address: Address::plus8(0x761),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "EPB",
        name: "Freno de mano",
        what: "El freno de estacionamiento eléctrico.",
        address: Address::plus8(0x756),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "RCM",
        name: "Airbags",
        what: "Controla los airbags. La app solo lee sus códigos.",
        address: Address::plus8(0x737),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "RADAR",
        name: "Radar delantero",
        what: "Mide la distancia al auto de adelante.",
        address: Address::plus8(0x764),
        speaks_obd: false,
        basis: mazda::SEEN_2022,
    },
    Module {
        short: "FSC",
        name: "Cámara delantera",
        what: "Mira las líneas del camino y los autos.",
        address: Address::plus8(0x706),
        speaks_obd: false,
        basis: mazda::SEEN_2022,
    },
    Module {
        short: "CMU",
        name: "Pantalla central",
        what: "Radio, navegación y ajustes del auto.",
        address: Address::plus8(0x784),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "SSU",
        name: "Llave y partida",
        what: "Reconoce la llave y da el contacto.",
        address: Address::plus8(0x731),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "PLG",
        name: "Portalón eléctrico",
        what: "Abre y cierra el portalón. Solo en algunas versiones.",
        address: Address::plus8(0x775),
        speaks_obd: false,
        basis: mazda::LISTED,
    },
];

/// Los del Hyundai Accent, además del motor y la caja.
pub static ACCENT: [Module; 8] = [
    Module {
        short: "CLU",
        name: "Tablero",
        what: "Relojes, testigos, avisos y odómetro.",
        address: Address::plus8(0x7C6),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "ESC",
        name: "Frenos ABS",
        what: "Frenos, control de estabilidad y velocidad de cada rueda.",
        address: Address::plus8(0x7D1),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "MDPS",
        name: "Dirección",
        what: "La dirección asistida eléctrica.",
        address: Address::plus8(0x7D4),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "SRS",
        name: "Airbags",
        what: "Controla los airbags. La app solo lee sus códigos.",
        address: Address::plus8(0x7D2),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "BCM",
        name: "Carrocería",
        what: "Luces, seguros y accesorios.",
        address: Address::plus8(0x7A0),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "FATC",
        name: "Climatización",
        what: "Aire acondicionado y calefacción.",
        address: Address::plus8(0x7B3),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "SMK",
        name: "Llave y partida",
        what: "Reconoce la llave. Solo en los que parten con botón.",
        address: Address::plus8(0x7A5),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "TPMS",
        name: "Presión de ruedas",
        what: "Recibe lo que mandan los sensores de las ruedas. No todos lo traen.",
        address: Address::plus8(0x7D6),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
];

const ACCENT_REAL: &str = "contestó en un Accent real según el proyecto OBDb; por confirmar en este auto";
const ACCENT_LISTED: &str = "tabla pública de computadores Hyundai (CarCoding); por confirmar en este auto";

/// Las dos generaciones del Wrangler que la app distingue. Tienen los mismos computadores,
/// pero no en las mismas direcciones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// 2007 a 2018.
    Jk,
    /// Desde 2018, y la camioneta Gladiator.
    Jl,
}

/// La generación, según los caracteres 5 y 6 del chasis. El año no basta: en 2018 se
/// vendieron las dos.
pub fn generation(vin: &str) -> Option<Generation> {
    match (vin.get(..3)?, vin.get(4..6)?) {
        ("1C4", "JX") | ("1C6", "JT") => Some(Generation::Jl),
        _ => version(vin).map(|_| Generation::Jk),
    }
}

/// Dónde están en el Wrangler JL los que cambiaron de dirección. Vistas en varios JL por
/// quienes estudian ese auto; en el JK 2012 real no contestó ninguna.
const ON_JL: [(&str, Address); 9] = [
    ("ABS", Address::new(0x747, 0x4C7)),
    ("ESM", Address::new(0x749, 0x4C9)),
    ("CCN", Address::new(0x742, 0x4C2)),
    ("SAS", Address::new(0x763, 0x4E3)),
    ("ORC", Address::new(0x744, 0x4C4)),
    ("TPM", Address::new(0x743, 0x4C3)),
    ("HVAC", Address::new(0x783, 0x503)),
    ("RADIO", Address::new(0x7BF, 0x53F)),
    ("WCM", Address::new(0x740, 0x4C0)),
];

/// Deja al adaptador apuntando a donde está este computador en este auto. En un JL se usa
/// solo su dirección, porque ahí las del JK podrían ser mensajes normales. En un JK, o si
/// no se sabe qué auto es, se prueba primero la del JK y, si nadie contesta, la del JL.
fn locate(adapter: &mut Adapter, module: &Module) -> Result<Address, RequestError> {
    let home = module.address;
    if let Some(place) = adapter.moved.get(&home.tx) {
        return Ok(*place);
    }
    let Some((_, on_jl)) = ON_JL.iter().find(|(short, _)| *short == module.short) else { return Ok(home) };
    if adapter.generation == Some(Generation::Jl) {
        adapter.moved.insert(home.tx, *on_jl);
        return Ok(*on_jl);
    }
    if is_present(adapter, module)? {
        return Ok(home);
    }
    adapter.moved.insert(home.tx, *on_jl);
    let there = is_present(adapter, module);
    if !matches!(there, Ok(true)) {
        adapter.moved.remove(&home.tx);
    }
    Ok(if there? { *on_jl } else { home })
}

pub const TCM: &Module = &MODULES[0];
pub const PCM: &Module = &MODULES[1];
const TIPM: &Module = &MODULES[4];

/// Otros computadores que Chrysler pone en autos de esta época, con su dirección conocida.
const EXTRAS: [(u32, u32, &str); 8] = [
    (0x7B9, 0x7B8, "Barra estabilizadora"),
    (0x7B4, 0x7B5, "Tracción"),
    (0x670, 0x50E, "Alarma interior"),
    (0x6E8, 0x51D, "Sensor del asiento"),
    (0x6D8, 0x51B, "Asientos calefaccionados"),
    (0x7F0, 0x53E, "Amplificador"),
    (0x7F8, 0x53F, "Manos libres"),
    (0x738, 0x527, "Radio satelital"),
];

/// Desde aquí contesta la barra estabilizadora: no es una dirección a la que preguntar.
const ANSWERS_ONLY: u32 = 0x7B8;

/// Direcciones donde podría haber computadores que la app no conoce: los de arriba, los de
/// la norma OBD y los de los Chrysler más nuevos, que contestan en su dirección menos 280.
/// En el tramo 6xx no se busca a ciegas, porque ahí también van mensajes normales del auto.
static OTHERS: LazyLock<Vec<Module>> = LazyLock::new(|| {
    let listed = MODULES.iter();
    let extras = EXTRAS.into_iter().map(|(tx, rx, name)| (Address::new(tx, rx), Some(name)));
    let obd = (0x7E2..=0x7E7).map(|tx| (Address::plus8(tx), None));
    let newer = (0x740..=0x7BF).map(|tx| (Address::new(tx, tx - 0x280), None));
    let mut taken: Vec<u32> = listed.map(|m| m.address.tx).chain([ANSWERS_ONLY]).chain(ON_JL.iter().map(|(_, a)| a.tx)).collect();
    let mut found = Vec::new();
    for (address, name) in extras.chain(obd).chain(newer) {
        if taken.contains(&address.tx) {
            continue;
        }
        taken.push(address.tx);
        found.push(found_module(address, name));
    }
    found
});

/// Las direcciones que usan casi todas las marcas: entre 700 y 7D7, y contestan ocho más arriba.
/// Después, las mismas en la segunda red, y las de la norma en los autos de 29 bits.
/// Con nombre solo en los Mazda: en otra marca, en esa dirección hay otra cosa.
static STANDARD_OTHERS: LazyLock<[Vec<Module>; 2]> = LazyLock::new(|| [false, true].map(standard_others));

fn standard_of(family: Family) -> &'static [Module] {
    &STANDARD_OTHERS[usize::from(family.brand() == Some("Mazda"))]
}

fn standard_others(mazda: bool) -> Vec<Module> {
    let places = || (0x700..0x7D8u32).filter(|tx| tx & 8 == 0 || library::extra(*tx).is_some());
    let second = places().map(|tx| Address { bus: Bus::Second, ..Address::plus8(tx) });
    let wide = (0x00..=0xFEu8).filter(|unit| *unit != 0xF1).map(Address::wide);
    let all = places().map(Address::plus8).chain(second).chain(wide);
    all.map(|address| found_module(address, library::extra(address.tx).filter(|_| mazda))).collect()
}

/// Se arma una sola vez y dura lo que dura el programa.
fn found_module(address: Address, name: Option<&'static str>) -> Module {
    let fixed = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let red = if address.bus == Bus::Second { " red 2" } else { "" };
    let short = if address.tx > 0x7FF { library::short(address) } else { format!("{:03X}{red}", address.tx) };
    let short = fixed(short);
    Module {
        short,
        name: name.unwrap_or_else(|| fixed(format!("Computador {short}"))),
        what: if name.is_some() { "Contestó al buscar." } else { "Contestó al buscar. La app no sabe qué controla." },
        address,
        speaks_obd: false,
        basis: "encontrada al buscar en este auto",
    }
}

/// Dónde buscar los que no están en la lista de este auto.
pub fn others(adapter: &Adapter) -> Vec<&'static Module> {
    let family = adapter.family.unwrap_or(Family::Other);
    if family == Family::Wrangler {
        return OTHERS.iter().collect();
    }
    let wide = adapter.is_wide();
    let obd = OTHERS.iter().filter(|m| !wide && (0x7E2..=0x7E7).contains(&m.address.tx));
    let rest = standard_of(family).iter().filter(|m| if m.address.bus == Bus::Second { !wide } else { (m.address.tx > 0x7FF) == wide });
    let taken: Vec<Address> = family.modules().iter().map(|k| adapter.resolve(k.address)).collect();
    obd.chain(rest).filter(|m| !taken.contains(&m.address)).collect()
}

impl Module {
    /// Con este número se recuerda uno encontrado. Los que no son de Chrysler llevan una marca
    /// delante, porque un Chrysler contesta en otra parte a la misma dirección.
    pub fn key(&self) -> u16 {
        let Address { tx, rx, bus, .. } = self.address;
        let short = (tx & 0x7FF) as u16;
        match bus {
            Bus::Second => 0x2000 | short,
            Bus::Main if tx > 0x7FF => 0x4000 | (tx >> 8 & 0xFF) as u16,
            Bus::Main if rx == tx + 8 && tx < 0x7E0 => 0x1000 | short,
            Bus::Main => short,
        }
    }

    pub fn is_airbag(&self) -> bool {
        ["ORC", "RCM"].contains(&self.short) || self.name.starts_with(library::AIRBAGS)
    }
}

pub fn other(key: u16, family: Family) -> Option<&'static Module> {
    OTHERS.iter().chain(standard_of(family)).find(|m| m.key() == key)
}

/// Un módulo que la app conoce, por su sigla.
pub fn find(short: &str) -> Option<&'static Module> {
    MODULES.iter().chain(&MAZDA).chain(&ACCENT).find(|m| m.short == short).or_else(|| library::by_short(short))
}

/// En un JL, entre 600 y 6FF pueden ir mensajes normales: ahí no se busca.
pub fn may_ask(adapter: &Adapter, module: &Module) -> bool {
    if module.address.bus == Bus::Second && !adapter.second_bus {
        return false;
    }
    adapter.generation != Some(Generation::Jl) || !(0x600..0x700).contains(&module.address.tx)
}

/// En algunos Mazda la segunda red contesta con los mismos computadores que ya se vieron en la primera.
pub fn is_repeated(module: &Module, first: impl IntoIterator<Item = u32>) -> bool {
    module.address.bus == Bus::Second && first.into_iter().any(|tx| tx == module.address.tx)
}

/// Contestan otros pero no el motor: el auto está a medio encender. Todos los autos tienen motor,
/// así que no vale decir «puede que no lo traiga».
pub fn half_on<'a>(reports: impl IntoIterator<Item = &'a ModuleReport>) -> bool {
    let (mut engine_silent, mut someone) = (false, false);
    for report in reports {
        if report.module == PCM {
            engine_silent = report.outcome == Outcome::Silent;
        } else {
            someone |= !matches!(report.outcome, Outcome::Silent | Outcome::NotFitted);
        }
    }
    engine_silent && someone
}

pub const HALF_ON: &str = "El motor no contestó: parece que falta dar el contacto completo, y por eso faltan computadores. \
    Si tiene botón de partida, apriétalo dos veces sin pisar el freno, o enciende el motor. Después lee de nuevo.";

/// ¿Hay alguien en esta dirección? Le pide su identificación: aunque se niegue, contestó.
pub fn is_present(adapter: &mut Adapter, module: &Module) -> Result<bool, RequestError> {
    // A los Chrysler, en el idioma más antiguo; los demás hablan UDS.
    let question: &[u8] = if adapter.family == Some(Family::Wrangler) { &[0x1A, 0x87] } else { &[0x22, 0xF1, 0x88] };
    match adapter.request(module.address, &read(question)) {
        Err(RequestError::NoAnswer) => Ok(false),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        _ => Ok(true),
    }
}

/// Resultado de leer los códigos de un módulo. Separa "no tiene códigos" de
/// "no se pudo leer": confundirlos sería el peor error de esta app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Read,
    AnswersButNoCodes,
    /// Está y contesta, pero no lleva códigos propios: los suyos los guarda el ABS.
    CodesInAbs,
    /// La configuración del auto dice que no lo trae.
    NotFitted,
    Silent,
}

/// Un número de parte o de versión, tal como lo entrega el módulo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identification {
    pub label: &'static str,
    pub question: &'static [u8],
    pub data: Vec<u8>,
    /// Lo que dicen esos bytes, si se entiende.
    pub text: Option<String>,
}

impl Identification {
    pub fn short(&self) -> String {
        self.text.clone().unwrap_or_else(|| hex(&self.data))
    }
}

#[derive(Clone, Debug)]
pub struct ModuleReport {
    pub module: &'static Module,
    /// Dónde se le preguntó en este auto.
    pub address: Address,
    pub outcome: Outcome,
    pub codes: Vec<Dtc>,
    pub never_failed: usize,
    pub identification: Vec<Identification>,
    /// Datos propios que la app sabe traducir: nombre y valor.
    pub readings: Vec<(&'static str, String)>,
    /// Cada pregunta con lo que pasó, para el informe.
    pub details: Vec<String>,
}

impl ModuleReport {
    /// De dónde salió la dirección que se usó.
    pub fn basis(&self) -> &'static str {
        if self.address == self.module.address { self.module.basis } else { "la del Wrangler JL (2018 en adelante)" }
    }

    pub fn summary(&self) -> String {
        match (self.outcome, self.codes.len()) {
            (Outcome::Silent, _) => "No contestó. No significa que esté sin fallas.".into(),
            (Outcome::AnswersButNoCodes, _) => {
                "Contestó, pero no pude leer sus códigos. No significa que esté sin fallas.".into()
            }
            (Outcome::CodesInAbs, _) => "Contesta. No guarda códigos propios: sus fallas aparecen en Frenos ABS.".into(),
            (Outcome::NotFitted, _) => "Este auto no lo trae, según su propia configuración.".into(),
            (Outcome::Read, 0) => "Sin códigos".into(),
            (Outcome::Read, 1) => "1 código".into(),
            (Outcome::Read, n) => format!("{n} códigos"),
        }
    }
}

pub(crate) fn read(bytes: &[u8]) -> ReadRequest {
    ReadRequest::new(bytes).expect("las lecturas fijas del programa están en la lista permitida")
}

/// Un intento de leer códigos: pregunta, los decodifica y deja la línea en el informe. Devuelve
/// el código de rechazo (NRC) si el módulo contestó que no, para decidir si vale otra variante.
fn read_codes(
    adapter: &mut Adapter,
    module: &Module,
    reading: Reading,
    bytes: &[u8],
    report: &mut ModuleReport,
    answered: &mut bool,
    codes_read: &mut bool,
) -> Result<Option<u8>, RequestError> {
    let label = reading.label();
    match adapter.request(module.address, &read(bytes)) {
        Ok(response) => {
            *answered = true;
            match reading.decode(&response) {
                Ok(list) => {
                    *codes_read = true;
                    let count = list.codes.len();
                    report.never_failed += list.never_failed;
                    report.codes.extend(list.codes);
                    report.details.push(format!("{label}: {count} códigos [{}]", hex(&response)));
                }
                Err(why) => report.details.push(format!("{label}: no la entendí, {why} [{}]", hex(&response))),
            }
            Ok(None)
        }
        Err(e) if e.is_fatal() => Err(e),
        Err(e @ RequestError::Bus(_)) => Err(e),
        Err(e) => {
            *answered |= e != RequestError::NoAnswer;
            let nrc = match e {
                RequestError::Refused(_, code) => Some(code),
                _ => None,
            };
            report.details.push(format!("{label}: {e}"));
            Ok(nrc)
        }
    }
}

/// Lee códigos e identificación de un módulo. Solo falla si se cortó la conexión
/// o si el auto completo no contesta.
pub fn scan(adapter: &mut Adapter, module: &'static Module) -> Result<ModuleReport, RequestError> {
    let address = locate(adapter, module)?;
    let mut report = ModuleReport {
        module,
        address,
        outcome: Outcome::Silent,
        codes: Vec::new(),
        never_failed: 0,
        identification: Vec::new(),
        readings: Vec::new(),
        details: Vec::new(),
    };
    let mut answered = false;
    let mut codes_read = false;

    // OBD: guardados, pendientes y permanentes, solo en los que hablan OBD (motor y caja).
    if module.speaks_obd {
        for reading in [Reading::ObdStored, Reading::ObdPending, Reading::ObdPermanent] {
            read_codes(adapter, module, reading, reading.request(), &mut report, &mut answered, &mut codes_read)?;
        }
    }
    let is_wrangler = adapter.family == Some(Family::Wrangler);
    let mut speaks_uds = false;
    // Casi todos hablan UDS. Si contestó, no hace falta probar el idioma antiguo.
    if !is_wrangler {
        read_codes(adapter, module, Reading::Uds, Reading::Uds.request(), &mut report, &mut answered, &mut speaks_uds)?;
        codes_read |= speaks_uds;
        // De la biblioteca vienen muchos que este auto no trae: con una pregunta basta. Pero en los
        // Hyundai y Kia varios hablan solo el idioma antiguo, y podrían callar ante el nuevo.
        let old_too = matches!(adapter.family.and_then(Family::brand), Some("Hyundai" | "Kia"));
        if !answered && !old_too {
            return Ok(report);
        }
    }
    // KWP2000: la segunda variante va solo si el módulo contesta que no entiende el formato
    // de la primera. La caja y la palanca parten por la de Mercedes: la caja real contestó esa.
    let mut variants = dtc::KWP_DTC_VARIANTS;
    if ["TCM", "ESM"].contains(&module.short) {
        variants.reverse();
    }
    for bytes in variants.into_iter().filter(|_| !speaks_uds) {
        let nrc = read_codes(adapter, module, Reading::Kwp, bytes, &mut report, &mut answered, &mut codes_read)?;
        // 12 = no conoce esa variante, 13 = formato, 31 = fuera de rango. Con otra respuesta no se insiste.
        if !matches!(nrc, Some(0x12 | 0x13 | 0x31)) {
            break;
        }
    }
    if is_wrangler {
        read_codes(adapter, module, Reading::Uds, Reading::Uds.request(), &mut report, &mut answered, &mut codes_read)?;
    }

    report.codes = dtc::merge(report.codes);
    report.outcome = match (codes_read, answered) {
        (true, _) => Outcome::Read,
        (false, true) => Outcome::AnswersButNoCodes,
        // El sensor del volante no contesta a los códigos. Según el manual 2012, los vigila el ABS.
        (false, false) if module.short == "SAS" && is_present(adapter, module)? => Outcome::CodesInAbs,
        (false, false) if module.short == "TPM" && settings::has_tire_pressure(adapter)? == Some(false) => Outcome::NotFitted,
        (false, false) => Outcome::Silent,
    };
    if answered || report.outcome == Outcome::CodesInAbs {
        report.identification = identify(adapter, module, speaks_uds)?;
    }
    Ok(report)
}

/// Números de parte y versión de programa. Interesa por los boletines de la TCM.
fn identify(adapter: &mut Adapter, module: &Module, only_uds: bool) -> Result<Vec<Identification>, RequestError> {
    const OBD: [(&str, &[u8]); 3] = [
        ("Calibración (OBD 09 04)", &[0x09, 0x04]),
        ("Suma de control (OBD 09 06)", &[0x09, 0x06]),
        ("Nombre del computador (OBD 09 0A)", &[0x09, 0x0A]),
    ];
    const OWN: [(&str, &[u8]); 12] = [
        ("Identificación (KWP 1A 86)", &[0x1A, 0x86]),
        ("Identificación (KWP 1A 87)", &[0x1A, 0x87]),
        ("Última carga de programa (KWP 1A 9A)", &[0x1A, 0x9A]),
        ("Programa cargado (KWP 1A 9C)", &[0x1A, 0x9C]),
        ("Número de parte (UDS F187)", &[0x22, 0xF1, 0x87]),
        ("Número de programa (UDS F188)", &[0x22, 0xF1, 0x88]),
        ("Versión de programa (UDS F189)", &[0x22, 0xF1, 0x89]),
        ("Fecha de fabricación (UDS F18B)", &[0x22, 0xF1, 0x8B]),
        ("Última carga de programa (UDS F199)", &[0x22, 0xF1, 0x99]),
        ("Número de la pieza (UDS F191)", &[0x22, 0xF1, 0x91]),
        ("Programa del proveedor (UDS F194)", &[0x22, 0xF1, 0x94]),
        ("Versión del proveedor (UDS F195)", &[0x22, 0xF1, 0x95]),
    ];
    let mut found = Vec::new();
    for (label, bytes) in OBD.into_iter().filter(|_| module.speaks_obd).chain(OWN) {
        if bytes[0] == 0x1A && only_uds {
            continue;
        }
        match adapter.request(module.address, &read(bytes)) {
            Ok(response) => {
                // En OBD, el primer byte es cuántos vienen.
                let header = bytes.len() + usize::from(bytes[0] == 0x09);
                let data = response.get(header..).unwrap_or_default().to_vec();
                let text = software::explain(bytes, &data).or_else(|| readable(&data));
                found.push(Identification { label, question: bytes, data, text });
            }
            Err(e) if e.is_fatal() => return Err(e),
            Err(_) => {}
        }
    }
    Ok(found)
}

/// Los bytes como texto, si de verdad parecen serlo.
fn readable(bytes: &[u8]) -> Option<String> {
    let text: String = bytes
        .iter()
        .map(|&b| if (0x20..0x7F).contains(&b) { char::from(b) } else { '\0' })
        .collect();
    let text = text.split('\0').map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
    let is_text = text.chars().filter(|c| c.is_alphanumeric()).count() >= 4;
    is_text.then_some(text)
}

/// Lo que la biblioteca sabe pedirle a este computador, con su valor. `all` incluye los datos sin
/// nombre en español, que en algunos autos son cientos.
pub fn readings(
    adapter: &mut Adapter,
    module: &Module,
    year: Option<u16>,
    all: bool,
    mut go_on: impl FnMut() -> bool,
) -> Result<Vec<(&'static str, String)>, RequestError> {
    let mut found: Vec<(&'static str, String)> = Vec::new();
    let Some(car) = adapter.family.and_then(|f| f.car(adapter.generation)) else { return Ok(found) };
    let mut silences = 0;
    for question in car.questions(adapter.resolve(module.address), year) {
        if !all && question.signals.iter().all(|s| s.metric.is_empty()) {
            continue;
        }
        if silences >= 3 || !go_on() {
            break;
        }
        match adapter.request(module.address, &read(&question.bytes)) {
            Ok(response) => {
                silences = 0;
                let data = response.get(question.bytes.len()..).unwrap_or_default();
                for signal in question.signals.iter().filter(|s| all || !s.metric.is_empty()) {
                    if let Some(text) = signal.text(data).filter(|_| found.iter().all(|(name, _)| *name != signal.name())) {
                        found.push((signal.name(), text));
                    }
                }
            }
            Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => return Err(e),
            Err(RequestError::NoAnswer) => silences += 1,
            Err(_) => silences = 0,
        }
    }
    Ok(found)
}

/// Los kilómetros, donde la biblioteca diga que este auto los guarda.
pub fn library_odometer(adapter: &mut Adapter, year: Option<u16>) -> Result<Option<f64>, RequestError> {
    let Some(Family::Library(car)) = adapter.family else { return Ok(None) };
    // El tablero manda; los demás llevan su propia cuenta.
    let mut modules: Vec<&Module> = car.modules().iter().collect();
    modules.sort_by_key(|m| !m.name.starts_with("Tablero"));
    for module in modules {
        for question in car.questions(adapter.resolve(module.address), year) {
            if question.signals.iter().all(|s| s.metric != "odometer") {
                continue;
            }
            let response = pids::optional(adapter.request(module.address, &read(&question.bytes)))?;
            let data = response.as_deref().and_then(|r| r.get(question.bytes.len()..)).unwrap_or_default();
            if let Some(km) = question.signals.iter().find_map(|s| s.odometer(data)).filter(|km| *km >= 1.0) {
                return Ok(Some(km));
            }
        }
    }
    Ok(None)
}

/// Busca el número de chasis en los lugares habituales.
pub fn read_vin(adapter: &mut Adapter) -> Result<Option<String>, RequestError> {
    find_network(adapter)?;
    let vin = ask_vin(adapter)?;
    adapter.generation = vin.as_deref().and_then(generation);
    settle_family(adapter, vin.as_deref());
    Ok(vin)
}

/// Qué auto se va a leer. Si el chasis dice que es un Wrangler, eso manda; si no, vale lo que eligió
/// la persona, después la marca del chasis, y si nada se sabe, solo la norma.
pub(crate) fn settle_family(adapter: &mut Adapter, vin: Option<&str>) {
    let told = vin.and_then(family);
    let chosen = adapter.assumed.filter(|_| told != Some(Family::Wrangler));
    adapter.family = chosen.or(told).or(Some(Family::Other));
    if adapter.family != Some(Family::Wrangler) {
        // Lo que se corrió por ser un Wrangler no vale para otro auto.
        adapter.moved.retain(|_, place| place.tx > 0x7FF);
    }
    if let (true, Some(Family::Library(car))) = (adapter.is_wide(), adapter.family) {
        // Honda pone la caja en 1E; los demás, en 18.
        let gearbox = if ["Honda", "Acura"].contains(&car.brand()) { 0x1E } else { 0x18 };
        adapter.moved.insert(TCM.address.tx, Address::wide(gearbox));
    }
}

/// Casi todos los autos hablan a 500 kbit/s con direcciones de 11 bits. Si ahí no contesta nadie,
/// prueba con direcciones de 29 (Honda, Fiat, algunos GM) y a 250 kbit/s.
fn find_network(adapter: &mut Adapter) -> Result<(), RequestError> {
    let answers = |adapter: &mut Adapter| match adapter.request(PCM.address, &read(&[0x01, 0x00])) {
        Err(e @ (RequestError::NoAnswer | RequestError::Bus(_))) => Ok(Err(e)),
        Err(e) if e.is_fatal() => Err(e),
        _ => Ok(Ok(())),
    };
    let Err(first) = answers(adapter)? else { return Ok(()) };
    let usual = (adapter.slow, adapter.moved.clone());
    // «Sin respuesta» es que alguien recibió la pregunta: la velocidad era la correcta.
    let same_speed = first == RequestError::NoAnswer;
    for (slow, wide) in [(false, true), (true, false), (true, true)] {
        if slow && same_speed {
            break;
        }
        adapter.slow = slow;
        adapter.moved.clone_from(&usual.1);
        if wide {
            adapter.moved.insert(PCM.address.tx, Address::wide(0x10));
            adapter.moved.insert(TCM.address.tx, Address::wide(0x18));
        }
        if answers(adapter)?.is_ok() {
            return Ok(());
        }
    }
    (adapter.slow, adapter.moved) = usual;
    // Nadie contestó en ninguna: lo que vale contar es lo que pasó en la de siempre.
    if matches!(first, RequestError::Bus(_)) { Err(first) } else { Ok(()) }
}

fn ask_vin(adapter: &mut Adapter) -> Result<Option<String>, RequestError> {
    let places: [(&Module, &[u8]); 5] = [
        (PCM, &[0x09, 0x02]),
        (PCM, &[0x22, 0xF1, 0x90]),
        (PCM, &[0x1A, 0x90]),
        (TIPM, &[0x22, 0xF1, 0x90]),
        (TIPM, &[0x1A, 0x90]),
    ];
    // La central es de los Chrysler: en otro auto, a esa dirección podría ir un mensaje normal.
    let jeep = [adapter.assumed, adapter.family].contains(&Some(Family::Wrangler));
    for (module, question) in places.into_iter().filter(|(m, _)| jeep || *m == PCM) {
        match adapter.request(module.address, &read(question)) {
            Ok(response) => {
                if let Some(vin) = find_vin(&response) {
                    return Ok(Some(vin));
                }
            }
            Err(e) if e.is_fatal() => return Err(e),
            Err(e @ RequestError::Bus(_)) => return Err(e),
            Err(_) => {}
        }
    }
    Ok(None)
}

fn find_vin(response: &[u8]) -> Option<String> {
    let valid = |b: &u8| (b.is_ascii_uppercase() && !b"IOQ".contains(b)) || b.is_ascii_digit();
    response
        .windows(17)
        .rfind(|w| w.iter().all(valid))
        .map(|w| w.iter().map(|&b| char::from(b)).collect())
}

/// Año modelo según el décimo carácter. Solo es obligatorio en Norteamérica: en los demás se
/// acepta si el dígito de control del noveno calza, que es la otra regla de allá. Los Mazda JM7, que
/// se venden en Chile, también lo llevan: se comprobó con un CX-5 2022.
pub fn model_year(vin: &str) -> Option<u16> {
    let place = "ABCDEFGHJKLMNPRSTVWXY123456789".find(vin.chars().nth(9)?)? as u16;
    let american = vin.starts_with(|c| ('1'..='5').contains(&c)) || ["JM3", "JM7"].iter().any(|m| vin.starts_with(m)) || has_check_digit(vin);
    // La lista se repite cada treinta años; ninguno de estos autos es de 1980.
    let year = if place < 18 { 2010 + place } else { 1980 + place };
    (american && year >= 1996).then_some(year)
}

fn has_check_digit(vin: &str) -> bool {
    const WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];
    let value = |c: char| match c {
        '0'..='9' => c.to_digit(10),
        'A'..='H' => Some(c as u32 - 'A' as u32 + 1),
        'J'..='R' => Some(c as u32 - 'J' as u32 + 1),
        'S'..='Z' => Some(c as u32 - 'S' as u32 + 2),
        _ => None,
    };
    let sum: Option<u32> = vin.chars().zip(WEIGHTS).map(|(c, w)| value(c).map(|v| v * w)).sum();
    let expected = sum.and_then(|s| if s % 11 == 10 { Some('X') } else { char::from_digit(s % 11, 10) });
    vin.len() == 17 && vin.chars().nth(8) == expected
}

/// Qué Wrangler es, según su número de chasis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub name: &'static str,
    pub doors: Doors,
}

/// Tablas de Chrysler para el JK: desde 2012 los caracteres 5 a 7 dicen todo junto
/// (guía de códigos entregada a la NHTSA); hasta 2011, el 5 dice el modelo, el 6 el
/// equipamiento y el 7 la carrocería (manual de taller y catálogo de partes).
pub fn version(vin: &str) -> Option<Version> {
    let year = model_year(vin)?;
    let (maker, model) = (vin.get(..3)?, vin.get(4..7)?.as_bytes());
    let (trim, doors) = match (year, maker, model) {
        (2012.., "1C4", [b'J', b'W', last]) => match last {
            b'A' | b'G' => ('S', Doors::Two),
            b'B' | b'H' => ('H', Doors::Two),
            b'C' | b'J' => ('R', Doors::Two),
            b'D' | b'K' => ('S', Doors::Four),
            b'E' | b'L' => ('H', Doors::Four),
            b'F' | b'M' => ('R', Doors::Four),
            _ => return None,
        },
        (..=2011, "1J4" | "1J8", [b'A' | b'B' | b'E' | b'Z', trim, body]) => {
            let doors = match body {
                b'4' | b'D' => Doors::Two,
                b'9' | b'H' => Doors::Four,
                _ => return None,
            };
            let trim = match trim {
                b'5' => 'H',
                b'6' => 'R',
                // La versión base se llamó X o Sport según el país.
                _ => '-',
            };
            (trim, doors)
        }
        _ => return None,
    };
    let name = match (trim, doors) {
        ('S', Doors::Two) => "Wrangler Sport",
        ('H', Doors::Two) => "Wrangler Sahara",
        ('R', Doors::Two) => "Wrangler Rubicon",
        (_, Doors::Two) => "Wrangler",
        ('S', Doors::Four) => "Wrangler Unlimited Sport",
        ('H', Doors::Four) => "Wrangler Unlimited Sahara",
        ('R', Doors::Four) => "Wrangler Unlimited Rubicon",
        (_, Doors::Four) => "Wrangler Unlimited",
    };
    Some(Version { name, doors })
}

/// Qué forma tiene, para dibujarlo. `None` si es un Wrangler y no se sabe cuántas puertas tiene.
pub fn body(family: Family, vin: Option<&str>) -> Option<Body> {
    match family {
        Family::Wrangler => vin.and_then(version).map(|v| Body::Wrangler(v.doors)),
        Family::Library(car) if car.model() == Some("CX 5") => Some(Body::Cx5),
        // El dibujo es el de 2018 a 2022: antes y después era otro auto.
        Family::Library(car) if (car.brand(), car.model()) == ("Hyundai", Some("Accent")) => {
            let same = vin.and_then(model_year).is_none_or(|year| (2018..=2022).contains(&year));
            Some(if same { Body::Accent } else { Body::Other })
        }
        _ => Some(Body::Other),
    }
}

/// La foto que guarda el motor al registrar una falla.
#[derive(Clone, Debug, PartialEq)]
pub struct FreezeFrame {
    pub code: String,
    pub values: Vec<Measurement>,
}

/// Lo que el motor informa de sí mismo en un momento dado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineSnapshot {
    pub warning_light: Option<bool>,
    pub values: Vec<Measurement>,
    /// Sensores que el motor dice tener y esta app no sabe traducir, con sus bytes.
    pub untranslated: Vec<(u8, String)>,
    pub freeze_frame: Option<FreezeFrame>,
    /// Revisiones que el motor se hace a sí mismo desde el último borrado.
    pub self_checks: Vec<SelfCheck>,
    pub test_results: Vec<TestResult>,
}

/// Una revisión interna del motor: si ya la completó o aún no.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelfCheck {
    pub name: &'static str,
    pub complete: bool,
}

/// El resultado de una medición interna, con los límites que puso el fabricante.
/// Los tres números usan la misma escala, así que se comparan sin traducirlos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestResult {
    pub monitor: u8,
    pub test: u8,
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

impl TestResult {
    pub fn passed(&self) -> bool {
        (self.min..=self.max).contains(&self.value)
    }

    /// Nombres de la norma SAE J1979; los demás los define el fabricante.
    pub fn name(&self) -> String {
        let name = match self.monitor {
            0x01..=0x10 => "Sensor de oxígeno",
            0x21..=0x24 => "Catalizador",
            0x31..=0x34 => "Recirculación de gases (EGR)",
            0x41..=0x50 => "Calefactor de sensor de oxígeno",
            0x81..=0x84 => "Sistema de combustible",
            0x85..=0x86 => "Presión del turbo",
            0x90..=0x91 | 0x98..=0x99 => "Catalizador de NOx",
            0xA1 => "Fallas de encendido",
            0xA2..=0xAD => return format!("Fallas de encendido, cilindro {}", self.monitor - 0xA1),
            0xB2..=0xB3 => "Filtro de partículas",
            _ => return format!("Revisión {:02X} del fabricante", self.monitor),
        };
        name.into()
    }
}

/// Bytes A a D del sensor 01: el testigo, y qué revisiones existen y cuáles faltan.
fn self_checks(status: [u8; 4]) -> Vec<SelfCheck> {
    const COMMON: [&str; 3] = ["Fallas de encendido", "Sistema de combustible", "Componentes"];
    const DIESEL: [(u8, &str); 6] = [
        (0, "Catalizador"),
        (1, "NOx"),
        (3, "Presión del turbo"),
        (5, "Sensor de gases de escape"),
        (6, "Filtro de partículas"),
        (7, "Recirculación de gases (EGR)"),
    ];
    const PETROL: [(u8, &str); 7] = [
        (0, "Catalizador"),
        (1, "Calefactor del catalizador"),
        (2, "Vapores de combustible"),
        (3, "Aire secundario"),
        (5, "Sensor de oxígeno"),
        (6, "Calefactor del sensor de oxígeno"),
        (7, "Recirculación de gases (EGR)"),
    ];
    let [_, b, exists, pending] = status;
    let own: &[(u8, &str)] = if b & 0x08 != 0 { &DIESEL } else { &PETROL };
    let common = (0..3u8)
        .filter(|i| b >> i & 1 == 1)
        .map(|i| SelfCheck { name: COMMON[usize::from(i)], complete: b >> (i + 4) & 1 == 0 });
    let own = own
        .iter()
        .filter(|(bit, _)| exists >> bit & 1 == 1)
        .map(|&(bit, name)| SelfCheck { name, complete: pending >> bit & 1 == 0 });
    common.chain(own).collect()
}

/// Servicio 06: cada resultado son nueve bytes.
fn parse_test_results(data: &[u8]) -> Vec<TestResult> {
    data.chunks_exact(9)
        .map(|r| {
            // Desde 80, la norma define escalas con signo.
            let number = |high: u8, low: u8| {
                let raw = u16::from_be_bytes([high, low]);
                if r[2] >= 0x80 { i32::from(raw as i16) } else { i32::from(raw) }
            };
            TestResult {
                monitor: r[0],
                test: r[1],
                value: number(r[3], r[4]),
                min: number(r[5], r[6]),
                max: number(r[7], r[8]),
            }
        })
        .collect()
}

fn test_results(adapter: &mut Adapter) -> Result<Vec<TestResult>, RequestError> {
    let mut found = Vec::new();
    for monitor in pids::supported(adapter, 0x06)? {
        let response = pids::optional(adapter.request(PCM.address, &read(&[0x06, monitor])))?;
        found.extend(parse_test_results(response.as_deref().and_then(|r| r.get(1..)).unwrap_or_default()));
    }
    Ok(found)
}

/// Lee todos los sensores que el motor declare tener.
pub fn engine_snapshot(adapter: &mut Adapter) -> Result<EngineSnapshot, RequestError> {
    let mut snapshot = EngineSnapshot::default();
    for id in pids::supported(adapter, 0x01)? {
        if id == 0x01 {
            let status = pids::optional(adapter.request(PCM.address, &read(&[0x01, 0x01])))?;
            if let Some([_, _, a, b, c, d, ..]) = status.as_deref() {
                snapshot.warning_light = Some(a & 0x80 != 0);
                snapshot.self_checks = self_checks([*a, *b, *c, *d]);
            }
            continue;
        }
        let Some(response) = pids::optional(adapter.request(PCM.address, &read(&[0x01, id])))? else { continue };
        let data = &response[2..];
        if pids::find(id).is_some() {
            snapshot.values.extend(pids::translate(id, data));
        } else {
            snapshot.untranslated.push((id, hex(data)));
        }
    }
    snapshot.test_results = test_results(adapter)?;
    snapshot.freeze_frame = freeze_frame(adapter)?;
    Ok(snapshot)
}

fn freeze_frame(adapter: &mut Adapter) -> Result<Option<FreezeFrame>, RequestError> {
    let trigger = pids::optional(adapter.request(PCM.address, &read(&[0x02, 0x02, 0x00])))?;
    let code = match trigger.as_deref() {
        Some([_, _, _, high, low, ..]) if (*high, *low) != (0, 0) => dtc::code_text(*high, *low),
        _ => return Ok(None),
    };
    let mut values = Vec::new();
    for id in [0x0C, 0x0D, 0x04, 0x05, 0x0B, 0x49] {
        let Some(pid) = pids::find(id) else { continue };
        if let Some(response) = pids::optional(adapter.request(PCM.address, &read(&[0x02, id, 0x00])))? {
            values.extend(pid.measurement(response.get(3..).unwrap_or_default()));
        }
    }
    Ok(Some(FreezeFrame { code, values }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chassis_number_says_which_wrangler() {
        // Números inventados.
        for (vin, expected) in [
            ("1C4BJWA50BL000000", None), // Un 2011 no empieza así.
            ("1J4BA5H10BL000000", Some(Generation::Jk)),
            ("1C4BJWA50CL000000", Some(Generation::Jk)),
            ("1C4BJWDG0JL000000", Some(Generation::Jk)),
            ("1C4HJXDG0JW000000", Some(Generation::Jl)),
            ("1C4HJXDN0NW000000", Some(Generation::Jl)),
            ("1C6HJTAG0LL000000", Some(Generation::Jl)),
            ("ñandú", None),
        ] {
            assert_eq!(generation(vin), expected, "{vin}");
        }
        assert!(ON_JL.iter().all(|(short, a)| find(short).is_some_and(|m| m.address != *a) && other(a.tx as u16, Family::Wrangler).is_none()));
    }

    #[test]
    fn every_address_is_asked_once_and_never_one_the_car_uses() {
        let mut asked: Vec<u32> = MODULES.iter().chain(OTHERS.iter()).map(|m| m.address.tx).collect();
        let total = asked.len();
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked.len(), total);
        // Lo que se escucha en la red de un JK 2010, más las respuestas y la pregunta general.
        let busy = [0x608, 0x67F, 0x6FA, 0x6FB, 0x6FD, 0x6FE, 0x6FF, 0x700, 0x702, 0x7B8, 0x7DF];
        assert!(asked.iter().all(|tx| !busy.contains(tx) && !(0x7E8..=0x7EF).contains(tx)));
        // Los pares del tramo 6xx siguen la misma cuenta que el TIPM, medido en el auto.
        for short in ["TIPM", "CCN", "ORC", "HVAC", "RADIO", "WCM"] {
            let a = find(short).unwrap().address;
            assert_eq!(a.rx, 0x500 + (a.tx - 0x600) / 8, "{short}");
        }
        assert_eq!(other(0x7B9, Family::Wrangler).unwrap().address.rx, 0x7B8);
    }

    #[test]
    fn vin_is_found_after_the_header() {
        let mut response = vec![0x49, 0x02, 0x01];
        response.extend(b"S1MULAD0R00000000");
        assert_eq!(find_vin(&response).as_deref(), Some("S1MULAD0R00000000"));
        assert_eq!(find_vin(&[0x49, 0x02, 0x01, 0, 0]), None);
    }

    #[test]
    fn model_year_uses_the_tenth_character() {
        assert_eq!(model_year("1XXXXXXXXCXXXXXXX"), Some(2012));
        assert_eq!(model_year("1XXXXXXXXAXXXXXXX"), Some(2010));
        assert_eq!(model_year("1XXXXXXXXJXXXXXXX"), Some(2018));
        assert_eq!(model_year("S1MULAD0R00000000"), None);
        // Fuera de Norteamérica solo vale si el dígito de control calza.
        assert_eq!(model_year("JMZKF0000N0000000"), None);
        assert_eq!(model_year("JM3KF0000N0000000"), Some(2022));
        assert_eq!(model_year("JM7KF0000N0000000"), Some(2022));
        assert_eq!(model_year(""), None);
    }

    #[test]
    fn the_chassis_number_says_how_many_doors() {
        let told = |vin| version(vin).map(|v| (v.name, v.doors));
        // Números inventados, con los códigos de modelo de las tablas de Chrysler.
        assert_eq!(told("1C4BJWA50CL000000"), Some(("Wrangler Sport", Doors::Two)));
        assert_eq!(told("1C4BJWJ50FL000000"), Some(("Wrangler Rubicon", Doors::Two)));
        assert_eq!(told("1C4BJWDG0CL000000"), Some(("Wrangler Unlimited Sport", Doors::Four)));
        assert_eq!(told("1C4BJWL50EL000000"), Some(("Wrangler Unlimited Sahara", Doors::Four)));
        assert_eq!(told("1J4BA5H50AL000000"), Some(("Wrangler Unlimited Sahara", Doors::Four)));
        assert_eq!(told("1J4AA2D10BL000000"), Some(("Wrangler", Doors::Two)));
        assert_eq!(told("1J4GA39108L000000"), Some(("Wrangler Unlimited", Doors::Four)));
        assert_eq!(told("1J4GA64108L000000"), Some(("Wrangler Rubicon", Doors::Two)));
        // Otros autos, el simulador y basura: no se adivina.
        for other in ["1C4RJFAG0CC000000", "1C4HJXDG0JW000000", "1C4BJWZ50CL000000", "S1MULAD0R00000000", "", "ñandú"] {
            assert_eq!(told(other), None, "{other}");
        }
    }

    #[test]
    fn diesel_self_checks_follow_the_standard() {
        // Diésel; existen combustible y componentes, y de las propias turbo y EGR. Falta la EGR.
        let checks = self_checks([0x81, 0b0000_1110, 0b1000_1000, 0b1000_0000]);
        let seen: Vec<_> = checks.iter().map(|c| (c.name, c.complete)).collect();
        assert_eq!(
            seen,
            [
                ("Sistema de combustible", true),
                ("Componentes", true),
                ("Presión del turbo", true),
                ("Recirculación de gases (EGR)", false)
            ]
        );
        assert!(self_checks([0; 4]).is_empty());
    }

    #[test]
    fn test_results_compare_against_their_own_limits() {
        let ok = [0x85, 0x01, 0x10, 0x00, 0x64, 0x00, 0x32, 0x00, 0xC8];
        // Escala con signo: -5 está bajo el mínimo de -2.
        let low = [0x31, 0x02, 0x81, 0xFF, 0xFB, 0xFF, 0xFE, 0x00, 0x0A];
        let results = parse_test_results(&[&ok[..], &low, &[0x01, 0x02]].concat());
        assert_eq!(results.iter().map(TestResult::passed).collect::<Vec<_>>(), [true, false]);
        assert_eq!((results[1].value, results[1].min), (-5, -2));
        assert_eq!(results[0].name(), "Presión del turbo");
    }

    #[test]
    fn several_names_in_one_answer_stay_apart() {
        assert_eq!(readable(b"ABC123\0\0DEF456\0").as_deref(), Some("ABC123 · DEF456"));
        assert_eq!(readable(&[0x01, 0x41, 0x02]), None);
    }

    #[test]
    fn unread_modules_never_claim_to_be_clean() {
        for outcome in [Outcome::Silent, Outcome::AnswersButNoCodes] {
            let report = ModuleReport {
                module: TCM,
                address: TCM.address,
                outcome,
                codes: vec![],
                never_failed: 0,
                identification: vec![],
                readings: vec![],
                details: vec![],
            };
            assert!(report.summary().contains("No significa que esté sin fallas"));
        }
    }

    #[test]
    fn what_was_found_is_remembered_by_a_number_of_its_own() {
        let mut keys: Vec<u16> = OTHERS.iter().chain(&STANDARD_OTHERS[1]).map(Module::key).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), total);
        // Los que ya están guardados en archivos de versiones anteriores siguen siendo los mismos.
        assert_eq!(other(0x7A5, Family::Wrangler).unwrap().address, Address::new(0x7A5, 0x525));
        assert_eq!(other(0x17A5 & !8, Family::Other).unwrap().address, Address::plus8(0x7A5 & !8));
    }

    #[test]
    fn airbags_are_known_in_every_brand() {
        for brand in library::brands() {
            for module in library::find(brand, "").unwrap().modules() {
                assert_eq!(module.is_airbag(), module.what.contains("airbags"), "{brand} {}", module.short);
            }
        }
    }
}
