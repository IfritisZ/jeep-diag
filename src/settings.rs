//! Las opciones del auto que guarda la central (TIPM).
//!
//! Es lo único que esta app **configura**. En el JK las opciones de casi todo el auto viven en
//! la central, que se las informa a los demás computadores. No se le puede mandar "activa
//! esto": guarda bloques de datos y hay que escribirlos enteros. Por eso se lee el bloque de
//! este auto, se cambia un solo bit, se escribe y se vuelve a leer. Nunca se escribe un bloque
//! que no haya salido, segundos antes, del mismo auto.
//!
//! De dónde sale cada cosa:
//! - Abrir sesión `10 92`, leer `21 xx`, escribir `3B xx`, cerrar `10 81`: publicado para la
//!   TIPM de las van Chrysler, que usa la misma dirección (chryslerminivan.net, "What you
//!   never thought possible"). Leer y escribir el bloque 03 funcionó en un JK 2012 real.
//! - Qué bit es cada opción: el orden de la lista publicada, de menor a mayor. En el bloque 0B
//!   calza con un ejemplo resuelto ahí mismo (los datos `2D 32`), y en el 03 lo confirmó un JK
//!   real: con el segundo bit dejaron de fallar solo las luces bajas.
//! - Quedan fuera a propósito la llave, el inmovilizador y lo que no está ubicado con certeza.

use std::time::Duration;

use crate::elm::{Adapter, RequestError};
use crate::request::Request;
use crate::vehicle::{self, Module, read};

const SESSION: u8 = 0x92;
const NORMAL: u8 = 0x81;
const LIGHTS: u8 = 0x03;
const EQUIPMENT: u8 = 0x0B;
const DRIVETRAIN: u8 = 0x0C;
/// Los dos bloques que se escriben miden lo mismo.
const LENGTH: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// Cambiado en un JK real, con el efecto esperado.
    Works,
    /// Cambiado en un JK real: se guarda, pero no hizo lo que se buscaba.
    NoEffect,
    /// Publicado para otros Chrysler; nadie la ha cambiado en un JK con esta app.
    Untried,
}

/// Una opción que se puede prender o apagar.
#[derive(Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: &'static str,
    /// Cómo se llama cada posición: apagada y prendida.
    pub states: [&'static str; 2],
    pub what: &'static str,
    pub proof: Proof,
    /// Con qué computador tiene que ver, aunque la guarde la central.
    pub about: &'static str,
    block: u8,
    byte: usize,
    bit: u8,
}

pub static SETTINGS: [Setting; 7] = [
    Setting {
        name: "Luces bajas",
        states: ["halógeno", "LED"],
        what: "Para focos LED: quita el parpadeo y el aviso de ampolleta quemada.",
        proof: Proof::Works,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x02,
    },
    Setting {
        name: "Luces altas",
        states: ["halógeno", "LED"],
        what: "En un Wrangler JK 2012 se guardó bien, pero no quitó el aviso. En otros Chrysler deja prendidas también las bajas.",
        proof: Proof::NoEffect,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x04,
    },
    Setting {
        name: "Neblineros con las altas",
        states: ["siguen prendidos", "se apagan"],
        what: "Qué hacen los neblineros delanteros al poner las luces altas.",
        proof: Proof::Untried,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x40,
    },
    Setting {
        name: "Intermitente de un toque",
        states: ["no", "sí"],
        what: "Un toque corto a la palanca hace parpadear tres veces, para cambiar de pista.",
        proof: Proof::Untried,
        about: "TIPM",
        block: LIGHTS,
        byte: 1,
        bit: 0x02,
    },
    Setting {
        name: "Presión de ruedas",
        states: ["no lo trae", "lo trae"],
        what: "Si el auto vigila la presión. Activarlo sin sensores en las ruedas solo agrega fallas.",
        proof: Proof::Untried,
        about: "TPM",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x01,
    },
    Setting {
        name: "Brújula y temperatura",
        states: ["no", "sí"],
        what: "Si el tablero muestra la brújula y la temperatura exterior.",
        proof: Proof::Untried,
        about: "CCN",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x02,
    },
    Setting {
        name: "Botones de radio en el volante",
        states: ["no los trae", "los trae"],
        what: "Para cuando se le ponen o se le sacan al volante.",
        proof: Proof::Untried,
        about: "RADIO",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x20,
    },
];

impl Setting {
    /// `None` si la central no entregó ese bloque o no tiene la forma conocida.
    pub fn is_on(&self, config: &Config) -> Option<bool> {
        self.read(&block(config, self.block)?)
    }

    fn read(&self, data: &Block) -> Option<bool> {
        Some(data[self.byte] & self.bit != 0)
    }

    pub fn edit(&self, on: bool) -> Edit {
        let value = if on { self.bit } else { 0 };
        Edit { module: tipm(), block: self.block, length: LENGTH, byte: self.byte, mask: self.bit, value, expected: None }
    }

    /// Si el bloque de esta opción está en el respaldo.
    pub fn is_saved(&self, config: &Config) -> bool {
        block(config, self.block).is_some()
    }

    pub fn state(&self, on: bool) -> &'static str {
        self.states[usize::from(on)]
    }
}

type Block = [u8; LENGTH];

fn block(config: &Config, id: u8) -> Option<Block> {
    config.get(&id)?.as_slice().try_into().ok()
}

/// Los bloques de configuración de la central que se guardan como respaldo.
const BLOCKS: [u8; 12] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x0A, 0x0B, 0x0C, 0x0D, 0x17, 0x18, 0x50];

pub type Config = std::collections::BTreeMap<u8, Vec<u8>>;

fn tipm() -> &'static Module {
    vehicle::find("TIPM").expect("la central está en la lista")
}

/// Con qué ruedas y diferencial cree el auto que anda. Solo se muestra: la caja guarda su
/// propia copia y no se sabe cambiar las dos a la vez.
///
/// Deducido: en dos JK 2012 reales los números calzan con la caja de transferencia (2,72) y
/// con ruedas de fábrica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drivetrain {
    /// En milésimas.
    pub axle: u16,
    pub low_range: u16,
    /// El contorno de la rueda, en milímetros.
    pub tire: u16,
}

impl Drivetrain {
    pub fn from_config(config: &Config) -> Option<Self> {
        let data = config.get(&DRIVETRAIN).filter(|d| d.len() == 19)?;
        let word = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]);
        let found = Self { axle: word(0), low_range: word(4), tire: word(6) };
        let sensible = (2_500..6_000).contains(&found.axle)
            && (2_000..5_000).contains(&found.low_range)
            && (1_900..3_600).contains(&found.tire);
        sensible.then_some(found)
    }

    /// La altura de la rueda, en centímetros.
    pub fn height(&self) -> f64 {
        f64::from(self.tire) / std::f64::consts::PI / 10.0
    }

    /// Cuánto más grande es una rueda que la configurada, en por ciento.
    pub fn difference(&self, tire: Tire) -> f64 {
        (tire.height / self.height() - 1.0) * 100.0
    }
}

/// Más que esto ya no es la forma de medir: en los dos JK leídos, lo de fábrica queda a menos de 2 %.
pub const TIRE_TOLERANCE: f64 = 3.0;

/// Una medida de las que van escritas en el costado de la rueda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tire {
    /// Sin aplastar, en centímetros.
    pub height: f64,
}

impl Tire {
    /// Entiende «255/75R17», «LT255/75 R17» y las de pulgadas, «33x12.50R15».
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_uppercase().replace(',', ".");
        let numbers: Vec<f64> = text
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse().ok())
            .collect::<Option<_>>()?;
        let height = match numbers[..] {
            [width, profile, rim, ..] if text.contains('/') => {
                let real = (125.0..=405.0).contains(&width) && (25.0..=95.0).contains(&profile) && (13.0..=24.0).contains(&rim);
                real.then_some(rim * 2.54 + 2.0 * width * profile / 1000.0)?
            }
            [height, width, rim, ..] if text.contains('X') => {
                let real = (24.0..=44.0).contains(&height) && (7.0..=16.0).contains(&width) && (13.0..=24.0).contains(&rim);
                real.then_some(height * 2.54)?
            }
            _ => return None,
        };
        Some(Self { height })
    }
}

/// ¿El auto dice traer sensores de presión? `None` si no lo dice con claridad.
pub fn has_tire_pressure(adapter: &mut Adapter) -> Result<Option<bool>, RequestError> {
    let sensors = &SETTINGS[4];
    Ok(match read_block(adapter, tipm(), sensors.block) {
        Ok(data) => data.try_into().ok().and_then(|d| sensors.read(&d)),
        Err(e) if fatal(&e) => return Err(e),
        Err(_) => None,
    })
}

fn fatal(e: &RequestError) -> bool {
    matches!(e, RequestError::Adapter(_) | RequestError::Bus(_))
}

/// Lista cerrada de lo que se le manda a un computador para esto, además de leer.
enum Order {
    Open,
    Close,
    Write(Vec<u8>),
}

impl Order {
    fn write(id: u8, data: &[u8]) -> Self {
        Self::Write([&[0x3B, id][..], data].concat())
    }
}

impl Request for Order {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Open => &[0x10, SESSION],
            Self::Close => &[0x10, NORMAL],
            Self::Write(bytes) => bytes,
        }
    }

    fn is_answered_by(&self, response: &[u8]) -> bool {
        response.first() == Some(&(self.service() + 0x40))
    }
}

/// Un cambio concreto: qué bits de qué dato, y qué valor les toca.
#[derive(Clone, Copy, Debug)]
pub struct Edit {
    pub(crate) module: &'static Module,
    pub(crate) block: u8,
    /// El largo que debe tener el bloque; si tiene otro, no es el conocido y no se toca.
    pub(crate) length: usize,
    pub(crate) byte: usize,
    pub(crate) mask: u8,
    pub(crate) value: u8,
    /// Lo que debería haber ahora, si solo se admite un valor de partida.
    pub(crate) expected: Option<u8>,
}

/// Toda la configuración que la central entregue. Solo lee.
pub fn read_config(adapter: &mut Adapter) -> Result<Config, RequestError> {
    let mut config = Config::new();
    for id in BLOCKS {
        match adapter.request(tipm().address, &read(&[0x21, id])) {
            Ok(response) => {
                config.insert(id, response[2..].to_vec());
            }
            Err(e) if fatal(&e) => return Err(e),
            Err(_) => {}
        }
    }
    Ok(config)
}

/// En qué se diferencian dos lecturas, dato por dato.
pub fn differences(before: &Config, now: &Config) -> Vec<String> {
    let mut found = Vec::new();
    for (id, new) in now {
        let Some(old) = before.get(id) else { continue };
        for i in 0..old.len().max(new.len()) {
            if old.get(i) != new.get(i) {
                let text = |b: Option<&u8>| b.map_or("nada".into(), |b| format!("{b:02X}"));
                found.push(format!("Bloque {id:02X}, dato {}: {} → {}", i + 1, text(old.get(i)), text(new.get(i))));
            }
        }
    }
    found
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// Escrito y comprobado.
    Done,
    /// Ya estaba así: no se escribió nada.
    Already,
    /// No se cambió, y se comprobó que quedó como estaba.
    Unchanged(String),
    /// No se pudo comprobar cómo quedó, o quedó distinto de antes.
    Uncertain { before: Vec<u8>, why: String },
}

/// Hace un cambio y comprueba. `saved` dice si ese bloque ya está respaldado en el disco: si
/// no, no se escribe.
pub fn change(adapter: &mut Adapter, edit: Edit, saved: bool) -> Result<Change, RequestError> {
    let Edit { module, block: id, length, byte, mask, value, expected } = edit;
    let before = match read_block(adapter, module, id) {
        Ok(data) if data.len() == length && byte < length => data,
        Ok(_) => return Ok(Change::Unchanged("La configuración no tiene la forma conocida.".into())),
        Err(e) if fatal(&e) => return Err(e),
        Err(e) => return Ok(Change::Unchanged(format!("No pude leer la configuración: {e}."))),
    };
    if before[byte] & mask == value & mask {
        return Ok(Change::Already);
    }
    if expected.is_some_and(|e| before[byte] != e) {
        return Ok(Change::Unchanged("Ahora tiene un valor distinto de los dos que la app conoce.".into()));
    }
    if !saved {
        return Ok(Change::Unchanged("Falta el respaldo de esa parte de la configuración.".into()));
    }
    let mut wanted = before.clone();
    wanted[byte] = before[byte] & !mask | value & mask;
    let place = module.address;
    if let Err(e) = adapter.converse(place, &Order::Open) {
        // Pudo abrirse aunque la respuesta se perdiera.
        let _ = adapter.converse(place, &Order::Close);
        return Ok(Change::Unchanged(format!("No abrió la sesión para configurarlo: {e}.")));
    }
    let sent = adapter.write_long(place, &Order::write(id, &wanted));
    // Lo que vale es lo que quedó, no lo que dijo.
    let mut now = settled(adapter, module, id);
    let mut restored = false;
    if now.as_ref().is_some_and(|d| *d != wanted && *d != before) {
        let _ = adapter.write_long(place, &Order::write(id, &before));
        now = settled(adapter, module, id);
        restored = true;
    }
    let _ = adapter.converse(place, &Order::Close);
    let reason = sent.err().map_or("No guardó el cambio".into(), |e| format!("No hizo el cambio: {e}"));
    Ok(match now {
        Some(data) if data == wanted => Change::Done,
        Some(data) if data == before && restored => {
            Change::Unchanged("Quedó distinto de lo pedido, así que volví a poner lo que tenía.".into())
        }
        Some(data) if data == before => Change::Unchanged(format!("{reason}.")),
        Some(_) => Change::Uncertain { before, why: "La configuración quedó distinta y no pude devolverla.".into() },
        None => Change::Uncertain { before, why: "Mandé el cambio, pero no pude leer cómo quedó.".into() },
    })
}

fn read_block(adapter: &mut Adapter, module: &Module, id: u8) -> Result<Vec<u8>, RequestError> {
    Ok(adapter.request(module.address, &read(&[0x21, id]))?[2..].to_vec())
}

/// Le da tiempo a guardar, e insiste si está ocupado.
fn settled(adapter: &mut Adapter, module: &Module, id: u8) -> Option<Vec<u8>> {
    (0..4).find_map(|_| {
        std::thread::sleep(Duration::from_millis(300));
        read_block(adapter, module, id).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que entregó un JK 2012 real, de fábrica.
    fn real() -> Config {
        Config::from([
            (0x03, vec![0x10, 0xBE, 2, 2, 2, 2, 0, 0, 3, 0, 0, 0, 0, 0]),
            (0x0B, vec![0x3E, 0x02, 0x05, 0, 2, 2, 3, 1, 3, 0x90, 0x80, 0x1E, 0x92, 0]),
            (0x0C, vec![0x0C, 0x8A, 0x03, 0xE8, 0x0A, 0xA0, 0x09, 0xDD, 0xFF, 0xFF, 0, 0, 0x11, 0x1B, 0, 0, 0, 0, 0]),
        ])
    }

    #[test]
    fn each_setting_changes_only_its_own_bit() {
        let mut places = std::collections::BTreeSet::new();
        for setting in &SETTINGS {
            assert!(places.insert((setting.block, setting.byte, setting.bit)), "{} repite lugar", setting.name);
            assert_eq!(setting.bit.count_ones(), 1);
            let before = block(&real(), setting.block).unwrap();
            for on in [true, false] {
                let edit = setting.edit(on);
                let mut after = before;
                after[edit.byte] = before[edit.byte] & !edit.mask | edit.value & edit.mask;
                assert_eq!(setting.read(&after), Some(on));
                let changed: u32 = before.iter().zip(after).map(|(a, b)| (a ^ b).count_ones()).sum();
                assert!(changed <= 1, "{}", setting.name);
            }
        }
        // La llave y el control remoto (bits 2 y 3 del equipamiento) no se ofrecen.
        assert!(!places.contains(&(EQUIPMENT, 0, 0x04)) && !places.contains(&(EQUIPMENT, 0, 0x08)));
    }

    #[test]
    fn the_solved_example_reads_as_published() {
        // El ejemplo de chryslerminivan.net: con sensores de presión, sin brújula, con botones en el volante.
        let van = Config::from([(0x0B, vec![0x2D, 0x32, 0, 0, 2, 1, 3, 0, 0xFF, 0x32, 1, 0x5A, 0xB2, 1])]);
        assert_eq!([4, 5, 6].map(|i: usize| SETTINGS[i].is_on(&van)), [Some(true), Some(false), Some(true)]);
        assert_eq!(SETTINGS[0].is_on(&van), None, "ese bloque no está");
    }

    #[test]
    fn a_real_car_is_described() {
        let config = real();
        assert_eq!(SETTINGS.each_ref().map(|s| s.is_on(&config).unwrap()), [false, false, false, true, false, true, true]);
        assert_eq!(Drivetrain::from_config(&config), Some(Drivetrain { axle: 3210, low_range: 2720, tire: 2525 }));
        // La van del foro no trae diferencial ahí.
        let van = Config::from([(0x0C, vec![0, 0, 3, 0xE8, 3, 0xE8, 8, 0xA7, 8, 0xA7, 0, 4, 8, 0x12, 0xB4, 0xC0, 0, 2, 0])]);
        assert_eq!(Drivetrain::from_config(&van), None);
    }

    #[test]
    fn tires_are_compared_with_the_configured_one() {
        let configured = Drivetrain::from_config(&real()).unwrap();
        assert_eq!(configured.height().round(), 80.0);
        let off = |text| Tire::parse(text).map(|t| configured.difference(t).round());
        // La de fábrica calza; la chica y las de 35 pulgadas, no.
        assert_eq!(off("255/75R17"), Some(1.0));
        assert_eq!(off(" lt255/75 r17 "), off("255/75R17"));
        assert_eq!(off("225/75R16"), Some(-7.0));
        assert_eq!(off("35x12.50R17"), Some(11.0));
        assert_eq!(off("35x12,50R17LT"), Some(11.0));
        for wrong in ["", "255", "255/75", "9/75R17", "255/750R17", "hola", "33x99R15", "1.2.3/4R5"] {
            assert_eq!(Tire::parse(wrong), None, "{wrong}");
        }
        // El otro JK leído, con ruedas de 16.
        let other = Drivetrain { tire: 2357, ..configured };
        assert!(other.difference(Tire::parse("225/75R16").unwrap()).abs() < TIRE_TOLERANCE);
    }

    #[test]
    fn two_readings_are_compared_byte_by_byte() {
        let before = Config::from([(3, vec![0x10, 0xBE]), (5, vec![1])]);
        let now = Config::from([(3, vec![0x12, 0xBE]), (5, vec![1])]);
        assert_eq!(differences(&before, &now), ["Bloque 03, dato 1: 10 → 12"]);
        assert!(differences(&before, &before).is_empty());
    }
}
