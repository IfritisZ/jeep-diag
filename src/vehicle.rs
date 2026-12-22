//! Qué módulos tiene el Jeep y cómo se les piden los códigos y la identificación.

use std::sync::LazyLock;

use crate::dtc::{self, Dtc, Reading};
use crate::elm::{Adapter, Address, RequestError};
use crate::jeep::Doors;
use crate::pids::{self, Measurement};
use crate::request::{ReadRequest, hex};
use crate::settings;
use crate::software;

/// Un computador del auto.
#[derive(Debug, PartialEq, Eq)]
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

pub const MODULES: [Module; 12] = [
    Module {
        short: "TCM",
        name: "Caja automática",
        what: "Decide los cambios y vigila si la caja patina.",
        address: Address { tx: 0x7E1, rx: 0x7E9 },
        speaks_obd: true,
        basis: "norma OBD y proyecto público Ultimate-NAG52 · confirmada en el JK 2012 real",
    },
    Module {
        short: "PCM",
        name: "Motor",
        what: "Controla el motor diésel y sus sensores.",
        address: Address { tx: 0x7E0, rx: 0x7E8 },
        speaks_obd: true,
        basis: "norma OBD · confirmada en el JK 2012 real",
    },
    Module {
        short: "ABS",
        name: "Frenos ABS",
        what: "Mide la velocidad de cada rueda; la caja usa ese dato.",
        address: Address { tx: 0x784, rx: 0x785 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ESM",
        name: "Palanca de cambios",
        what: "Informa en qué posición está la palanca.",
        address: Address { tx: 0x788, rx: 0x789 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TIPM",
        name: "Fusibles y central",
        what: "Reparte la corriente y conecta las redes del auto.",
        address: Address { tx: 0x620, rx: 0x504 },
        speaks_obd: false,
        basis: "vista en un JK 2018 y en el JL · confirmada en el JK 2012 real",
    },
    Module {
        short: "CCN",
        name: "Tablero",
        what: "Relojes, testigos y avisos.",
        address: Address { tx: 0x6A0, rx: 0x514 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "SAS",
        name: "Dirección",
        what: "Mide cuánto está girado el volante. Sus fallas las guarda el ABS.",
        address: Address { tx: 0x622, rx: 0x484 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "ORC",
        name: "Airbags",
        what: "Controla los airbags. La app solo lee sus códigos.",
        address: Address { tx: 0x6E0, rx: 0x51C },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "TPM",
        name: "Presión de ruedas",
        what: "Vigila la presión de las ruedas.",
        address: Address { tx: 0x7DA, rx: 0x7DB },
        speaks_obd: false,
        basis: LISTED,
    },
    Module {
        short: "HVAC",
        name: "Climatización",
        what: "Aire acondicionado y calefacción.",
        address: Address { tx: 0x688, rx: 0x511 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "RADIO",
        name: "Radio",
        what: "Equipo de audio.",
        address: Address { tx: 0x6B0, rx: 0x516 },
        speaks_obd: false,
        basis: SEEN,
    },
    Module {
        short: "WCM",
        name: "Inmovilizador",
        what: "Reconoce la llave al dar contacto.",
        address: Address { tx: 0x600, rx: 0x500 },
        speaks_obd: false,
        basis: SEEN,
    },
];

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
    ("ABS", Address { tx: 0x747, rx: 0x4C7 }),
    ("ESM", Address { tx: 0x749, rx: 0x4C9 }),
    ("CCN", Address { tx: 0x742, rx: 0x4C2 }),
    ("SAS", Address { tx: 0x763, rx: 0x4E3 }),
    ("ORC", Address { tx: 0x744, rx: 0x4C4 }),
    ("TPM", Address { tx: 0x743, rx: 0x4C3 }),
    ("HVAC", Address { tx: 0x783, rx: 0x503 }),
    ("RADIO", Address { tx: 0x7BF, rx: 0x53F }),
    ("WCM", Address { tx: 0x740, rx: 0x4C0 }),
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
const EXTRAS: [(u16, u16, &str); 8] = [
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
const ANSWERS_ONLY: u16 = 0x7B8;

/// Direcciones donde podría haber computadores que la app no conoce: los de arriba, los de
/// la norma OBD y los de los Chrysler más nuevos, que contestan en su dirección menos 280.
/// En el tramo 6xx no se busca a ciegas, porque ahí también van mensajes normales del auto.
static OTHERS: LazyLock<Vec<Module>> = LazyLock::new(|| {
    let extras = EXTRAS.into_iter().map(|(tx, rx, name)| (Address { tx, rx }, Some(name)));
    let obd = (0x7E2..=0x7E7).map(|tx| (Address { tx, rx: tx + 8 }, None));
    let newer = (0x740..=0x7BF).map(|tx| (Address { tx, rx: tx - 0x280 }, None));
    let mut taken: Vec<u16> = MODULES.iter().map(|m| m.address.tx).chain([ANSWERS_ONLY]).chain(ON_JL.iter().map(|(_, a)| a.tx)).collect();
    let mut found = Vec::new();
    for (address, name) in extras.chain(obd).chain(newer) {
        if taken.contains(&address.tx) {
            continue;
        }
        taken.push(address.tx);
        // Se arma una sola vez y dura lo que dura el programa.
        let fixed = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        found.push(Module {
            short: fixed(format!("{:03X}", address.tx)),
            name: name.unwrap_or_else(|| fixed(format!("Computador {:03X}", address.tx))),
            what: if name.is_some() { "Contestó al buscar." } else { "Contestó al buscar. La app no sabe qué controla." },
            address,
            speaks_obd: false,
            basis: "encontrada al buscar en este auto",
        });
    }
    found
});

pub fn others() -> &'static [Module] {
    &OTHERS
}

pub fn other(tx: u16) -> Option<&'static Module> {
    OTHERS.iter().find(|m| m.address.tx == tx)
}

/// Un módulo de la lista de la app, por su sigla.
pub fn find(short: &str) -> Option<&'static Module> {
    MODULES.iter().find(|m| m.short == short)
}

/// En un JL, entre 600 y 6FF pueden ir mensajes normales: ahí no se busca.
pub fn may_ask(adapter: &Adapter, module: &Module) -> bool {
    adapter.generation != Some(Generation::Jl) || !(0x600..0x700).contains(&module.address.tx)
}

/// ¿Hay alguien en esta dirección? Le pide su identificación: aunque se niegue, contestó.
pub fn is_present(adapter: &mut Adapter, module: &Module) -> Result<bool, RequestError> {
    match adapter.request(module.address, &read(&[0x1A, 0x87])) {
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
    // KWP2000: la segunda variante va solo si el módulo contesta que no entiende el formato
    // de la primera. La caja y la palanca parten por la de Mercedes: la caja real contestó esa.
    let mut variants = dtc::KWP_DTC_VARIANTS;
    if ["TCM", "ESM"].contains(&module.short) {
        variants.reverse();
    }
    for bytes in variants {
        let nrc = read_codes(adapter, module, Reading::Kwp, bytes, &mut report, &mut answered, &mut codes_read)?;
        // 12 = no conoce esa variante, 13 = formato, 31 = fuera de rango. Con otra respuesta no se insiste.
        if !matches!(nrc, Some(0x12 | 0x13 | 0x31)) {
            break;
        }
    }
    // UDS.
    read_codes(adapter, module, Reading::Uds, Reading::Uds.request(), &mut report, &mut answered, &mut codes_read)?;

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
        report.identification = identify(adapter, module)?;
    }
    Ok(report)
}

/// Números de parte y versión de programa. Interesa por los boletines de la TCM.
fn identify(adapter: &mut Adapter, module: &Module) -> Result<Vec<Identification>, RequestError> {
    const OBD: [(&str, &'static [u8]); 3] = [
        ("Calibración (OBD 09 04)", &[0x09, 0x04]),
        ("Suma de control (OBD 09 06)", &[0x09, 0x06]),
        ("Nombre del computador (OBD 09 0A)", &[0x09, 0x0A]),
    ];
    const OWN: [(&str, &'static [u8]); 12] = [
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

/// Busca el número de chasis en los lugares habituales.
pub fn read_vin(adapter: &mut Adapter) -> Result<Option<String>, RequestError> {
    let places: [(&Module, &[u8]); 5] = [
        (PCM, &[0x09, 0x02]),
        (PCM, &[0x22, 0xF1, 0x90]),
        (PCM, &[0x1A, 0x90]),
        (TIPM, &[0x22, 0xF1, 0x90]),
        (TIPM, &[0x1A, 0x90]),
    ];
    for (module, question) in places {
        match adapter.request(module.address, &read(question)) {
            Ok(response) => {
                if let Some(vin) = find_vin(&response) {
                    adapter.generation = generation(&vin);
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

/// Año modelo según el décimo carácter, solo para los años en que existió el JK.
pub fn model_year(vin: &str) -> Option<u16> {
    let position = "789ABCDEFGHJ".find(vin.chars().nth(9)?)?;
    Some(2007 + position as u16)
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
        assert!(ON_JL.iter().all(|(short, a)| find(short).is_some_and(|m| m.address != *a) && other(a.tx).is_none()));
    }

    #[test]
    fn every_address_is_asked_once_and_never_one_the_car_uses() {
        let mut asked: Vec<u16> = MODULES.iter().chain(others()).map(|m| m.address.tx).collect();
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
        assert_eq!(other(0x7B9).unwrap().address.rx, 0x7B8);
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
        assert_eq!(model_year("XXXXXXXXXCXXXXXXX"), Some(2012));
        assert_eq!(model_year("XXXXXXXXXAXXXXXXX"), Some(2010));
        assert_eq!(model_year("XXXXXXXXXJXXXXXXX"), Some(2018));
        assert_eq!(model_year("S1MULAD0R00000000"), None);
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
                details: vec![],
            };
            assert!(report.summary().contains("No significa que esté sin fallas"));
        }
    }
}
