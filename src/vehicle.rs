//! Which car it is, which modules it has and how their codes and identification are requested.

use crate::lang::Text;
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

/// One of the car's control units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub short: &'static str,
    pub name: Text,
    pub what: Text,
    pub address: Address,
    pub speaks_obd: bool,
    /// Where the address came from, and whether it has answered on a real car.
    pub basis: Text,
}

const LISTED: Text = Text::new("public table of Chrysler control units; to be confirmed on this Jeep", "tabla pública de computadores Chrysler; por confirmar en este Jeep");
const SEEN: Text = Text::new("public table of Chrysler control units · confirmed on a real 2012 JK", "tabla pública de computadores Chrysler · confirmada en un JK 2012 real");

/// Which car it is, which decides which control units are asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// The one the app knows inside out.
    Wrangler,
    /// From the public library: the make and, if known, the model.
    Library(CarId),
    /// Only what the OBD standard requires.
    Other,
}

impl Family {
    /// As chosen in the list. The app knows more about the Wrangler JK than the library does.
    pub fn chosen(brand: &str, model: &str) -> Option<Self> {
        if (brand, model) == ("Jeep", "Wrangler JK") {
            return Some(Self::Wrangler);
        }
        library::find(brand, model).map(Self::Library)
    }

    /// Which library car it is. For the Wrangler its data is used, on top of what the app knows.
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
            Self::Other => t!("Car", "Auto").into(),
        }
    }

    /// The control units read in each car.
    pub fn modules(self) -> &'static [Module] {
        match self {
            Self::Wrangler => &MODULES,
            Self::Library(car) => car.modules(),
            Self::Other => &MODULES[..2],
        }
    }
}

/// Which car it is, if its VIN says so.
pub fn family(vin: &str) -> Option<Family> {
    if generation(vin).is_some() {
        return Some(Family::Wrangler);
    }
    library::from_vin(vin).map(Family::Library)
}

/// The Wrangler's. The first two are valid for any car. Short names are not repeated, because what is
/// learned is stored under them.
pub static MODULES: [Module; 12] = [
    Module {
        short: "TCM",
        name: Text::new("Automatic gearbox", "Caja automática"),
        what: Text::new("Decides the shifts and watches for slipping.", "Decide los cambios y vigila si la caja patina."),
        address: Address::new(0x7E1, 0x7E9),
        speaks_obd: true,
        basis: Text::new("OBD standard and public Ultimate-NAG52 project · confirmed on a real 2012 JK and seen on several 2022 CX-5s", "norma OBD y proyecto público Ultimate-NAG52 · confirmada en un JK 2012 real y vista en varios CX-5 2022"),
    },
    Module {
        short: "PCM",
        name: Text::new("Engine", "Motor"),
        what: Text::new("Controls the engine and its sensors.", "Controla el motor y sus sensores."),
        address: Address::new(0x7E0, 0x7E8),
        speaks_obd: true,
        basis: Text::new("OBD standard · confirmed on a real 2012 JK and seen on several 2022 CX-5s", "norma OBD · confirmada en un JK 2012 real y vista en varios CX-5 2022"),
    },
    Module {
        short: "ABS",
        name: Text::new("ABS brakes", "Frenos ABS"),
        what: Text::new("Measures each wheel's speed; the gearbox uses that data.", "Mide la velocidad de cada rueda; la caja usa ese dato."),
        address: Address::new(0x784, 0x785),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ESM",
        name: Text::new("Shifter", "Palanca de cambios"),
        what: Text::new("Reports which position the shifter is in.", "Informa en qué posición está la palanca."),
        address: Address::new(0x788, 0x789),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TIPM",
        name: Text::new("Fuses and TIPM", "Fusibles y central"),
        what: Text::new("Distributes power and connects the car's networks.", "Reparte la corriente y conecta las redes del auto."),
        address: Address::new(0x620, 0x504),
        speaks_obd: false,
        basis: Text::new("seen on a 2018 JK and on the JL · confirmed on the real 2012 JK", "vista en un JK 2018 y en el JL · confirmada en el JK 2012 real"),
    },
    Module {
        short: "CCN",
        name: Text::new("Dashboard", "Tablero"),
        what: Text::new("Gauges, warning lights and messages.", "Relojes, testigos y avisos."),
        address: Address::new(0x6A0, 0x514),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "SAS",
        name: Text::new("Steering", "Dirección"),
        what: Text::new("Measures how far the steering wheel is turned. The ABS stores its faults.", "Mide cuánto está girado el volante. Sus fallas las guarda el ABS."),
        address: Address::new(0x622, 0x484),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ORC",
        name: Text::same("Airbags"),
        what: Text::new("Controls the airbags. The app only reads its codes.", "Controla los airbags. La app solo lee sus códigos."),
        address: Address::new(0x6E0, 0x51C),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TPM",
        name: Text::new("Tyre pressure", "Presión de ruedas"),
        what: Text::new("Monitors the tyre pressures.", "Vigila la presión de las ruedas."),
        address: Address::new(0x7DA, 0x7DB),
        speaks_obd: false,
        basis: LISTED,
    },
    Module {
        short: "HVAC",
        name: Text::new("Climate", "Climatización"),
        what: Text::new("Air conditioning and heating.", "Aire acondicionado y calefacción."),
        address: Address::new(0x688, 0x511),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "RADIO",
        name: Text::same("Radio"),
        what: Text::new("Audio system.", "Equipo de audio."),
        address: Address::new(0x6B0, 0x516),
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "WCM",
        name: Text::new("Immobiliser", "Inmovilizador"),
        what: Text::new("Recognises the key when the ignition is turned on.", "Reconoce la llave al dar contacto."),
        address: Address::new(0x600, 0x500),
        speaks_obd: false,
        basis: SEEN,
    },
];

/// The Mazda CX-5's, besides the engine and gearbox. They are valid for other recent Mazdas.
pub static MAZDA: [Module; 12] = [
    Module {
        short: "IC",
        name: Text::new("Dashboard", "Tablero"),
        what: Text::new("Gauges, warning lights, messages and odometer.", "Relojes, testigos, avisos y odómetro."),
        address: Address::plus8(0x720),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "FBCM",
        name: Text::new("Body", "Carrocería"),
        what: Text::new("Lights, locks, wipers and battery sensor.", "Luces, seguros, limpiaparabrisas y sensor de la batería."),
        address: Address::plus8(0x726),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "DSC",
        name: Text::new("ABS brakes", "Frenos ABS"),
        what: Text::new("Brakes, stability control and each wheel's speed.", "Frenos, control de estabilidad y velocidad de cada rueda."),
        address: Address::plus8(0x760),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "EPS",
        name: Text::new("Steering", "Dirección"),
        what: Text::new("Electric power steering.", "La dirección asistida eléctrica."),
        address: Address::plus8(0x730),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "AWD",
        name: Text::new("4x4 drive", "Tracción 4x4"),
        what: Text::new("Sends power to the rear wheels. Not present in 4x2 versions.", "Reparte la fuerza a las ruedas traseras. No está en los 4x2."),
        address: Address::plus8(0x761),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "EPB",
        name: Text::new("Parking brake", "Freno de mano"),
        what: Text::new("The electric parking brake.", "El freno de estacionamiento eléctrico."),
        address: Address::plus8(0x756),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "RCM",
        name: Text::same("Airbags"),
        what: Text::new("Controls the airbags. The app only reads its codes.", "Controla los airbags. La app solo lee sus códigos."),
        address: Address::plus8(0x737),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "RADAR",
        name: Text::new("Front radar", "Radar delantero"),
        what: Text::new("Measures the distance to the car ahead.", "Mide la distancia al auto de adelante."),
        address: Address::plus8(0x764),
        speaks_obd: false,
        basis: mazda::SEEN_2022,
    },
    Module {
        short: "FSC",
        name: Text::new("Front camera", "Cámara delantera"),
        what: Text::new("Watches the road lines and the cars.", "Mira las líneas del camino y los autos."),
        address: Address::plus8(0x706),
        speaks_obd: false,
        basis: mazda::SEEN_2022,
    },
    Module {
        short: "CMU",
        name: Text::new("Centre screen", "Pantalla central"),
        what: Text::new("Radio, navigation and car settings.", "Radio, navegación y ajustes del auto."),
        address: Address::plus8(0x784),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "SSU",
        name: Text::new("Key and start", "Llave y partida"),
        what: Text::new("Recognises the key and turns on the ignition.", "Reconoce la llave y da el contacto."),
        address: Address::plus8(0x731),
        speaks_obd: false,
        basis: mazda::CONFIRMED,
    },
    Module {
        short: "PLG",
        name: Text::new("Power tailgate", "Portalón eléctrico"),
        what: Text::new("Opens and closes the tailgate. Only in some versions.", "Abre y cierra el portalón. Solo en algunas versiones."),
        address: Address::plus8(0x775),
        speaks_obd: false,
        basis: mazda::LISTED,
    },
];

/// The Hyundai Accent's, besides the engine and gearbox.
pub static ACCENT: [Module; 8] = [
    Module {
        short: "CLU",
        name: Text::new("Dashboard", "Tablero"),
        what: Text::new("Gauges, warning lights, messages and odometer.", "Relojes, testigos, avisos y odómetro."),
        address: Address::plus8(0x7C6),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "ESC",
        name: Text::new("ABS brakes", "Frenos ABS"),
        what: Text::new("Brakes, stability control and each wheel's speed.", "Frenos, control de estabilidad y velocidad de cada rueda."),
        address: Address::plus8(0x7D1),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "MDPS",
        name: Text::new("Steering", "Dirección"),
        what: Text::new("Electric power steering.", "La dirección asistida eléctrica."),
        address: Address::plus8(0x7D4),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "SRS",
        name: Text::same("Airbags"),
        what: Text::new("Controls the airbags. The app only reads its codes.", "Controla los airbags. La app solo lee sus códigos."),
        address: Address::plus8(0x7D2),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "BCM",
        name: Text::new("Body", "Carrocería"),
        what: Text::new("Lights, locks and accessories.", "Luces, seguros y accesorios."),
        address: Address::plus8(0x7A0),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "FATC",
        name: Text::new("Climate", "Climatización"),
        what: Text::new("Air conditioning and heating.", "Aire acondicionado y calefacción."),
        address: Address::plus8(0x7B3),
        speaks_obd: false,
        basis: ACCENT_REAL,
    },
    Module {
        short: "SMK",
        name: Text::new("Key and start", "Llave y partida"),
        what: Text::new("Recognises the key. Only in cars with a start button.", "Reconoce la llave. Solo en los que parten con botón."),
        address: Address::plus8(0x7A5),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
    Module {
        short: "TPMS",
        name: Text::new("Tyre pressure", "Presión de ruedas"),
        what: Text::new("Receives what the wheel sensors send. Not every car has it.", "Recibe lo que mandan los sensores de las ruedas. No todos lo traen."),
        address: Address::plus8(0x7D6),
        speaks_obd: false,
        basis: ACCENT_LISTED,
    },
];

const ACCENT_REAL: Text = Text::new("answered on a real Accent per the OBDb project; to be confirmed on this car", "contestó en un Accent real según el proyecto OBDb; por confirmar en este auto");
const ACCENT_LISTED: Text = Text::new("public table of Hyundai control units (CarCoding); to be confirmed on this car", "tabla pública de computadores Hyundai (CarCoding); por confirmar en este auto");

/// The two Wrangler generations the app tells apart. They have the same control units, but not at the same
/// addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// 2007 to 2018.
    Jk,
    /// From 2018, and the Gladiator pickup.
    Jl,
}

/// The generation, from characters 5 and 6 of the VIN. The year is not enough: both were sold in 2018.
pub fn generation(vin: &str) -> Option<Generation> {
    match (vin.get(..3)?, vin.get(4..6)?) {
        ("1C4", "JX") | ("1C6", "JT") => Some(Generation::Jl),
        _ => version(vin).map(|_| Generation::Jk),
    }
}

/// Where the ones that changed address are in the Wrangler JL. Seen on several JLs by people who study that
/// car; on the real 2012 JK none answered.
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

/// Leaves the adapter pointing at where this control unit is in this car. On a JL only its own address is
/// used, because there the JK ones could be normal messages. On a JK, or if the car is unknown, the JK one
/// is tried first and, if nobody answers, the JL one.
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

/// Other control units Chrysler fits in cars of this era, with a known address.
const EXTRAS: [(u32, u32, Text); 8] = [
    (0x7B9, 0x7B8, Text::new("Stabiliser bar", "Barra estabilizadora")),
    (0x7B4, 0x7B5, Text::new("Traction", "Tracción")),
    (0x670, 0x50E, Text::new("Interior alarm", "Alarma interior")),
    (0x6E8, 0x51D, Text::new("Seat sensor", "Sensor del asiento")),
    (0x6D8, 0x51B, Text::new("Heated seats", "Asientos calefaccionados")),
    (0x7F0, 0x53E, Text::new("Amplifier", "Amplificador")),
    (0x7F8, 0x53F, Text::new("Hands-free", "Manos libres")),
    (0x738, 0x527, Text::new("Satellite radio", "Radio satelital")),
];

/// This is where the stabiliser bar answers from: it is not an address to ask.
const ANSWERS_ONLY: u32 = 0x7B8;

/// Addresses where there could be control units the app does not know: the ones above, the OBD standard ones
/// and those of newer Chryslers, which answer at their address minus 280. The 6xx range is not searched
/// blindly, because the car's normal messages travel there too.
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

/// The addresses almost every make uses: between 700 and 7D7, answering eight higher. Then the same ones on
/// the second network, and the standard ones in 29-bit cars. Only named for Mazdas: in another make,
/// something else sits at that address.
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

/// It is built only once and lasts as long as the program.
fn found_module(address: Address, name: Option<Text>) -> Module {
    let red = if address.bus == Bus::Second { " red 2" } else { "" };
    let short = if address.tx > 0x7FF { library::short(address) } else { format!("{:03X}{red}", address.tx) };
    let short = library::fixed(short);
    Module {
        short,
        name: name.unwrap_or_else(|| library::unnamed(short)),
        what: if name.is_some() { Text::new("Answered when searching.", "Contestó al buscar.") } else { Text::new("Answered when searching. The app does not know what it controls.", "Contestó al buscar. La app no sabe qué controla.") },
        address,
        speaks_obd: false,
        basis: Text::new("found by searching this car", "encontrada al buscar en este auto"),
    }
}

/// Where to look for the ones that are not in this car's list.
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
    /// This number is how a found one is remembered. Those that are not Chrysler carry a mark in front,
    /// because a Chrysler answers the same address from somewhere else.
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
        ["ORC", "RCM"].contains(&self.short) || self.name.es.starts_with(library::AIRBAGS)
    }
}

pub fn other(key: u16, family: Family) -> Option<&'static Module> {
    OTHERS.iter().chain(standard_of(family)).find(|m| m.key() == key)
}

/// A module the app knows, by its short name.
pub fn find(short: &str) -> Option<&'static Module> {
    MODULES.iter().chain(&MAZDA).chain(&ACCENT).find(|m| m.short == short).or_else(|| library::by_short(short))
}

/// On a JL, normal messages may travel between 600 and 6FF: it is not searched there.
pub fn may_ask(adapter: &Adapter, module: &Module) -> bool {
    if module.address.bus == Bus::Second && !adapter.second_bus {
        return false;
    }
    adapter.generation != Some(Generation::Jl) || !(0x600..0x700).contains(&module.address.tx)
}

/// On some Mazdas the second network answers with the same control units already seen on the first.
pub fn is_repeated(module: &Module, first: impl IntoIterator<Item = u32>) -> bool {
    module.address.bus == Bus::Second && first.into_iter().any(|tx| tx == module.address.tx)
}

/// Others answer but the engine does not: the ignition is only halfway on. Every car has an engine, so "it
/// may not have one" is not a valid thing to say.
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

pub const HALF_ON: Text = Text::new("The engine did not answer: the ignition does not seem to be fully on, and that is why control units are missing. If it has a start button, press it twice without touching the brake, or start the engine. Then read again.", "El motor no contestó: parece que falta dar el contacto completo, y por eso faltan computadores. \
    Si tiene botón de partida, apriétalo dos veces sin pisar el freno, o enciende el motor. Después lee de nuevo.");

/// Is there anybody at this address? It is asked for its identification: even if it refuses, it answered.
pub fn is_present(adapter: &mut Adapter, module: &Module) -> Result<bool, RequestError> {
    // Chryslers, in the older protocol; the rest speak UDS.
    let question: &[u8] = if adapter.family == Some(Family::Wrangler) { &[0x1A, 0x87] } else { &[0x22, 0xF1, 0x88] };
    match adapter.request(module.address, &read(question)) {
        Err(RequestError::NoAnswer) => Ok(false),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        _ => Ok(true),
    }
}

/// Result of reading a module's codes. It separates "has no codes" from "could not be read": confusing them
/// would be this app's worst mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Read,
    AnswersButNoCodes,
    /// It is there and answers, but holds no codes of its own: the ABS stores them.
    CodesInAbs,
    /// The car's configuration says it does not have it.
    NotFitted,
    Silent,
}

/// A part or version number, exactly as the module returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identification {
    pub label: Text,
    pub question: &'static [u8],
    pub data: Vec<u8>,
    /// What those bytes say, if understood.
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
    /// Where it was asked in this car.
    pub address: Address,
    pub outcome: Outcome,
    pub codes: Vec<Dtc>,
    pub never_failed: usize,
    pub identification: Vec<Identification>,
    /// Model-specific data the app can convert: name and value.
    pub readings: Vec<(Text, String)>,
    /// Each question and what happened, for the report.
    pub details: Vec<String>,
}

impl ModuleReport {
    /// Where the address that was used came from.
    pub fn basis(&self) -> Text {
        if self.address == self.module.address { self.module.basis } else { Text::new("the Wrangler JL one (2018 onwards)", "la del Wrangler JL (2018 en adelante)") }
    }

    pub fn summary(&self) -> String {
        match (self.outcome, self.codes.len()) {
            (Outcome::Silent, _) => t!("No answer. It does not mean it has no faults.", "No contestó. No significa que esté sin fallas.").into(),
            (Outcome::AnswersButNoCodes, _) => {
                t!("It answered, but its codes could not be read. It does not mean it has no faults.", "Contestó, pero no pude leer sus códigos. No significa que esté sin fallas.").into()
            }
            (Outcome::CodesInAbs, _) => t!("It answers. It stores no codes of its own: its faults appear in ABS brakes.", "Contesta. No guarda códigos propios: sus fallas aparecen en Frenos ABS.").into(),
            (Outcome::NotFitted, _) => t!("This car does not have it, according to its own configuration.", "Este auto no lo trae, según su propia configuración.").into(),
            (Outcome::Read, 0) => t!("No codes", "Sin códigos").into(),
            (Outcome::Read, 1) => t!("1 code", "1 código").into(),
            (Outcome::Read, n) => tf!("{n} codes", "{n} códigos"),
        }
    }
}

pub(crate) fn read(bytes: &[u8]) -> ReadRequest {
    ReadRequest::new(bytes).expect("the program's fixed reads are in the allowed list")
}

/// One attempt at reading codes: asks, decodes them and leaves the line in the report. Returns the rejection
/// code (NRC) if the module said no, to decide whether another variant is worth trying.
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
                    report.details.push(tf!("{label}: {count} code(s) [{}]", "{label}: {count} códigos [{}]", hex(&response)));
                }
                Err(why) => report.details.push(tf!("{label}: not understood, {why} [{}]", "{label}: no la entendí, {why} [{}]", hex(&response))),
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

/// Reads a module's codes and identification. Only fails if the connection was lost or the whole car does
/// not answer.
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

    // OBD: stored, pending and permanent, only for those that speak OBD (engine and gearbox).
    if module.speaks_obd {
        for reading in [Reading::ObdStored, Reading::ObdPending, Reading::ObdPermanent] {
            read_codes(adapter, module, reading, reading.request(), &mut report, &mut answered, &mut codes_read)?;
        }
    }
    let is_wrangler = adapter.family == Some(Family::Wrangler);
    let mut speaks_uds = false;
    // Almost all speak UDS. If it answered, there is no need to try the older protocol.
    if !is_wrangler {
        read_codes(adapter, module, Reading::Uds, Reading::Uds.request(), &mut report, &mut answered, &mut speaks_uds)?;
        codes_read |= speaks_uds;
        // The library lists many this car does not have: one question is enough. But in Hyundais and Kias
        // several speak only the older protocol, and may stay silent to the newer one.
        let old_too = matches!(adapter.family.and_then(Family::brand), Some("Hyundai" | "Kia"));
        if !answered && !old_too {
            return Ok(report);
        }
    }
    // KWP2000: the second variant is only sent if the module says it does not understand the first one's
    // format. The gearbox and the shifter start with the Mercedes one: the real gearbox answered that.
    let mut variants = dtc::KWP_DTC_VARIANTS;
    if ["TCM", "ESM"].contains(&module.short) {
        variants.reverse();
    }
    for bytes in variants.into_iter().filter(|_| !speaks_uds) {
        let nrc = read_codes(adapter, module, Reading::Kwp, bytes, &mut report, &mut answered, &mut codes_read)?;
        // 12 = does not know that variant, 13 = format, 31 = out of range. With any other answer it does not
        // insist.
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
        // The steering angle sensor does not answer about codes. Per the 2012 manual, the ABS monitors them.
        (false, false) if module.short == "SAS" && is_present(adapter, module)? => Outcome::CodesInAbs,
        (false, false) if module.short == "TPM" && settings::has_tire_pressure(adapter)? == Some(false) => Outcome::NotFitted,
        (false, false) => Outcome::Silent,
    };
    if answered || report.outcome == Outcome::CodesInAbs {
        report.identification = identify(adapter, module, speaks_uds)?;
    }
    Ok(report)
}

/// Part numbers and software version. Useful for the TCM bulletins.
fn identify(adapter: &mut Adapter, module: &Module, only_uds: bool) -> Result<Vec<Identification>, RequestError> {
    const OBD: [(Text, &[u8]); 3] = [
        (Text::new("Calibration (OBD 09 04)", "Calibración (OBD 09 04)"), &[0x09, 0x04]),
        (Text::new("Checksum (OBD 09 06)", "Suma de control (OBD 09 06)"), &[0x09, 0x06]),
        (Text::new("Control unit name (OBD 09 0A)", "Nombre del computador (OBD 09 0A)"), &[0x09, 0x0A]),
    ];
    const OWN: [(Text, &[u8]); 12] = [
        (Text::new("Identification (KWP 1A 86)", "Identificación (KWP 1A 86)"), &[0x1A, 0x86]),
        (Text::new("Identification (KWP 1A 87)", "Identificación (KWP 1A 87)"), &[0x1A, 0x87]),
        (Text::new("Last software load (KWP 1A 9A)", "Última carga de programa (KWP 1A 9A)"), &[0x1A, 0x9A]),
        (Text::new("Software loaded (KWP 1A 9C)", "Programa cargado (KWP 1A 9C)"), &[0x1A, 0x9C]),
        (Text::new("Part number (UDS F187)", "Número de parte (UDS F187)"), &[0x22, 0xF1, 0x87]),
        (Text::new("Software number (UDS F188)", "Número de programa (UDS F188)"), &[0x22, 0xF1, 0x88]),
        (Text::new("Software version (UDS F189)", "Versión de programa (UDS F189)"), &[0x22, 0xF1, 0x89]),
        (Text::new("Manufacturing date (UDS F18B)", "Fecha de fabricación (UDS F18B)"), &[0x22, 0xF1, 0x8B]),
        (Text::new("Last software load (UDS F199)", "Última carga de programa (UDS F199)"), &[0x22, 0xF1, 0x99]),
        (Text::new("Hardware number (UDS F191)", "Número de la pieza (UDS F191)"), &[0x22, 0xF1, 0x91]),
        (Text::new("Supplier software (UDS F194)", "Programa del proveedor (UDS F194)"), &[0x22, 0xF1, 0x94]),
        (Text::new("Supplier version (UDS F195)", "Versión del proveedor (UDS F195)"), &[0x22, 0xF1, 0x95]),
    ];
    let mut found = Vec::new();
    for (label, bytes) in OBD.into_iter().filter(|_| module.speaks_obd).chain(OWN) {
        if bytes[0] == 0x1A && only_uds {
            continue;
        }
        match adapter.request(module.address, &read(bytes)) {
            Ok(response) => {
                // In OBD, the first byte is how many follow.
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

/// The bytes as text, if they really look like it.
fn readable(bytes: &[u8]) -> Option<String> {
    let text: String = bytes
        .iter()
        .map(|&b| if (0x20..0x7F).contains(&b) { char::from(b) } else { '\0' })
        .collect();
    let text = text.split('\0').map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
    let is_text = text.chars().filter(|c| c.is_alphanumeric()).count() >= 4;
    is_text.then_some(text)
}

/// What the library knows how to ask this control unit, with its value. `all` includes the values without a
/// name in both languages, which in some cars are hundreds.
pub fn readings(
    adapter: &mut Adapter,
    module: &Module,
    year: Option<u16>,
    all: bool,
    mut go_on: impl FnMut() -> bool,
) -> Result<Vec<(Text, String)>, RequestError> {
    let mut found: Vec<(Text, String)> = Vec::new();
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

/// The kilometres, wherever the library says this car stores them.
pub fn library_odometer(adapter: &mut Adapter, year: Option<u16>) -> Result<Option<f64>, RequestError> {
    let Some(Family::Library(car)) = adapter.family else { return Ok(None) };
    // The dashboard wins; the others keep their own count.
    let mut modules: Vec<&Module> = car.modules().iter().collect();
    modules.sort_by_key(|m| !m.name.es.starts_with("Tablero"));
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

/// Looks for the VIN in the usual places.
pub fn read_vin(adapter: &mut Adapter) -> Result<Option<String>, RequestError> {
    find_network(adapter)?;
    let vin = ask_vin(adapter)?;
    adapter.generation = vin.as_deref().and_then(generation);
    settle_family(adapter, vin.as_deref());
    Ok(vin)
}

/// Which car is going to be read. If the VIN says it is a Wrangler, that wins; if not, what the person chose
/// counts, then the make in the VIN, and if nothing is known, only the standard.
pub(crate) fn settle_family(adapter: &mut Adapter, vin: Option<&str>) {
    let told = vin.and_then(family);
    let chosen = adapter.assumed.filter(|_| told != Some(Family::Wrangler));
    adapter.family = chosen.or(told).or(Some(Family::Other));
    if adapter.family != Some(Family::Wrangler) {
        // What was moved for being a Wrangler does not apply to another car.
        adapter.moved.retain(|_, place| place.tx > 0x7FF);
    }
    if let (true, Some(Family::Library(car))) = (adapter.is_wide(), adapter.family) {
        // Honda puts the gearbox at 1E; the rest, at 18.
        let gearbox = if ["Honda", "Acura"].contains(&car.brand()) { 0x1E } else { 0x18 };
        adapter.moved.insert(TCM.address.tx, Address::wide(gearbox));
    }
}

/// Almost every car talks at 500 kbit/s with 11-bit addresses. If nobody answers there, it tries 29-bit
/// addresses (Honda, Fiat, some GM) and 250 kbit/s.
fn find_network(adapter: &mut Adapter) -> Result<(), RequestError> {
    let answers = |adapter: &mut Adapter| match adapter.request(PCM.address, &read(&[0x01, 0x00])) {
        Err(e @ (RequestError::NoAnswer | RequestError::Bus(_))) => Ok(Err(e)),
        Err(e) if e.is_fatal() => Err(e),
        _ => Ok(Ok(())),
    };
    let Err(first) = answers(adapter)? else { return Ok(()) };
    let usual = (adapter.slow, adapter.moved.clone());
    // "No answer" means somebody received the question: the speed was right.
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
    // Nobody answered on any of them: what is worth reporting is what happened on the usual one.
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
    // The TIPM is a Chrysler thing: in another car, a normal message could travel at that address.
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

/// Model year from the tenth character. It is only mandatory in North America: elsewhere it is accepted if
/// the check digit in the ninth position matches, which is the other rule there. JM7 Mazdas, sold in Chile,
/// follow it too: verified on a 2022 CX-5.
pub fn model_year(vin: &str) -> Option<u16> {
    let place = "ABCDEFGHJKLMNPRSTVWXY123456789".find(vin.chars().nth(9)?)? as u16;
    let american = vin.starts_with(|c| ('1'..='5').contains(&c)) || ["JM3", "JM7"].iter().any(|m| vin.starts_with(m)) || has_check_digit(vin);
    // The list repeats every thirty years; none of these cars is from 1980.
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

/// Which Wrangler it is, from its VIN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub name: &'static str,
    pub doors: Doors,
}

/// Chrysler's tables for the JK: from 2012 characters 5 to 7 say it all together (VIN guide filed with
/// NHTSA); up to 2011, the 5th gives the model, the 6th the trim and the 7th the body (service manual and
/// parts catalogue).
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
                // The base version was called X or Sport depending on the country.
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

/// What shape it has, for drawing it. `None` if it is a Wrangler and the number of doors is unknown.
pub fn body(family: Family, vin: Option<&str>) -> Option<Body> {
    match family {
        Family::Wrangler => vin.and_then(version).map(|v| Body::Wrangler(v.doors)),
        Family::Library(car) if car.model() == Some("CX 5") => Some(Body::Cx5),
        // The drawing is the 2018 to 2022 one: before and after it was a different car.
        Family::Library(car) if (car.brand(), car.model()) == ("Hyundai", Some("Accent")) => {
            let same = vin.and_then(model_year).is_none_or(|year| (2018..=2022).contains(&year));
            Some(if same { Body::Accent } else { Body::Other })
        }
        _ => Some(Body::Other),
    }
}

/// The snapshot the engine stores when it records a fault.
#[derive(Clone, Debug, PartialEq)]
pub struct FreezeFrame {
    pub code: String,
    pub values: Vec<Measurement>,
}

/// What the engine reports about itself at a given moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineSnapshot {
    pub warning_light: Option<bool>,
    pub values: Vec<Measurement>,
    /// Sensors the engine says it has and this app cannot convert, with their bytes.
    pub untranslated: Vec<(u8, String)>,
    pub freeze_frame: Option<FreezeFrame>,
    /// Checks the engine has run on itself since codes were last cleared.
    pub self_checks: Vec<SelfCheck>,
    pub test_results: Vec<TestResult>,
}

/// An internal engine check: whether it has completed or not yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelfCheck {
    pub name: Text,
    pub complete: bool,
}

/// The result of an internal measurement, with the limits set by the manufacturer. All three numbers use the
/// same scale, so they are compared without converting them.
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

    /// Names from the SAE J1979 standard; the manufacturer defines the rest.
    pub fn name(&self) -> String {
        let name = match self.monitor {
            0x01..=0x10 => t!("Oxygen sensor", "Sensor de oxígeno"),
            0x21..=0x24 => t!("Catalyst", "Catalizador"),
            0x31..=0x34 => t!("Exhaust gas recirculation (EGR)", "Recirculación de gases (EGR)"),
            0x41..=0x50 => t!("Oxygen sensor heater", "Calefactor de sensor de oxígeno"),
            0x81..=0x84 => t!("Fuel system", "Sistema de combustible"),
            0x85..=0x86 => t!("Boost pressure", "Presión del turbo"),
            0x90..=0x91 | 0x98..=0x99 => t!("NOx catalyst", "Catalizador de NOx"),
            0xA1 => t!("Misfires", "Fallas de encendido"),
            0xA2..=0xAD => return tf!("Misfires, cylinder {}", "Fallas de encendido, cilindro {}", self.monitor - 0xA1),
            0xB2..=0xB3 => t!("Particulate filter", "Filtro de partículas"),
            _ => return tf!("Manufacturer check {:02X}", "Revisión {:02X} del fabricante", self.monitor),
        };
        name.into()
    }
}

/// Bytes A to D of sensor 01: the warning light, and which checks exist and which are missing.
fn self_checks(status: [u8; 4]) -> Vec<SelfCheck> {
    const COMMON: [Text; 3] = [Text::new("Misfires", "Fallas de encendido"), Text::new("Fuel system", "Sistema de combustible"), Text::new("Components", "Componentes")];
    const DIESEL: [(u8, Text); 6] = [
        (0, Text::new("Catalyst", "Catalizador")),
        (1, Text::same("NOx")),
        (3, Text::new("Boost pressure", "Presión del turbo")),
        (5, Text::new("Exhaust gas sensor", "Sensor de gases de escape")),
        (6, Text::new("Particulate filter", "Filtro de partículas")),
        (7, Text::new("Exhaust gas recirculation (EGR)", "Recirculación de gases (EGR)")),
    ];
    const PETROL: [(u8, Text); 7] = [
        (0, Text::new("Catalyst", "Catalizador")),
        (1, Text::new("Catalyst heater", "Calefactor del catalizador")),
        (2, Text::new("Fuel vapours", "Vapores de combustible")),
        (3, Text::new("Secondary air", "Aire secundario")),
        (5, Text::new("Oxygen sensor", "Sensor de oxígeno")),
        (6, Text::new("Oxygen sensor heater", "Calefactor del sensor de oxígeno")),
        (7, Text::new("Exhaust gas recirculation (EGR)", "Recirculación de gases (EGR)")),
    ];
    let [_, b, exists, pending] = status;
    let own: &[(u8, Text)] = if b & 0x08 != 0 { &DIESEL } else { &PETROL };
    let common = (0..3u8)
        .filter(|i| b >> i & 1 == 1)
        .map(|i| SelfCheck { name: COMMON[usize::from(i)], complete: b >> (i + 4) & 1 == 0 });
    let own = own
        .iter()
        .filter(|(bit, _)| exists >> bit & 1 == 1)
        .map(|&(bit, name)| SelfCheck { name, complete: pending >> bit & 1 == 0 });
    common.chain(own).collect()
}

/// Service 06: each result is nine bytes.
fn parse_test_results(data: &[u8]) -> Vec<TestResult> {
    data.chunks_exact(9)
        .map(|r| {
            // From 80 on, the standard defines signed scales.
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

/// Reads every sensor the engine declares it has.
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
        // Made-up numbers.
        for (vin, expected) in [
            ("1C4BJWA50BL000000", None), // A 2011 does not start like that.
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
        // What is heard on a 2010 JK's network, plus the answers and the general question.
        let busy = [0x608, 0x67F, 0x6FA, 0x6FB, 0x6FD, 0x6FE, 0x6FF, 0x700, 0x702, 0x7B8, 0x7DF];
        assert!(asked.iter().all(|tx| !busy.contains(tx) && !(0x7E8..=0x7EF).contains(tx)));
        // The pairs in the 6xx range follow the same arithmetic as the TIPM, measured on the car.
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
        // Outside North America it only counts if the check digit matches.
        assert_eq!(model_year("JMZKF0000N0000000"), None);
        assert_eq!(model_year("JM3KF0000N0000000"), Some(2022));
        assert_eq!(model_year("JM7KF0000N0000000"), Some(2022));
        assert_eq!(model_year(""), None);
    }

    #[test]
    fn the_chassis_number_says_how_many_doors() {
        let told = |vin| version(vin).map(|v| (v.name, v.doors));
        // Made-up numbers, with the model codes from Chrysler's tables.
        assert_eq!(told("1C4BJWA50CL000000"), Some(("Wrangler Sport", Doors::Two)));
        assert_eq!(told("1C4BJWJ50FL000000"), Some(("Wrangler Rubicon", Doors::Two)));
        assert_eq!(told("1C4BJWDG0CL000000"), Some(("Wrangler Unlimited Sport", Doors::Four)));
        assert_eq!(told("1C4BJWL50EL000000"), Some(("Wrangler Unlimited Sahara", Doors::Four)));
        assert_eq!(told("1J4BA5H50AL000000"), Some(("Wrangler Unlimited Sahara", Doors::Four)));
        assert_eq!(told("1J4AA2D10BL000000"), Some(("Wrangler", Doors::Two)));
        assert_eq!(told("1J4GA39108L000000"), Some(("Wrangler Unlimited", Doors::Four)));
        assert_eq!(told("1J4GA64108L000000"), Some(("Wrangler Rubicon", Doors::Two)));
        // Other cars, the simulator and garbage: no guessing.
        for other in ["1C4RJFAG0CC000000", "1C4HJXDG0JW000000", "1C4BJWZ50CL000000", "S1MULAD0R00000000", "", "ñandú"] {
            assert_eq!(told(other), None, "{other}");
        }
    }

    #[test]
    fn diesel_self_checks_follow_the_standard() {
        // Diesel; fuel and components exist, and turbo and EGR among the specific ones. EGR is missing.
        let checks = self_checks([0x81, 0b0000_1110, 0b1000_1000, 0b1000_0000]);
        let seen: Vec<_> = checks.iter().map(|c| (c.name.get(), c.complete)).collect();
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
        // Signed scale: -5 is below the minimum of -2.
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
        // The ones already stored in files from earlier versions are still the same.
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
