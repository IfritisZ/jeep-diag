//! The car's options stored in the TIPM (the fuse box and body computer).
//!
//! This is the only thing the app **configures**. In the JK almost every option of the car lives in the
//! TIPM, which passes them on to the other control units. It cannot be told "turn this on": it stores blocks
//! of data that have to be written whole. So this car's block is read, a single bit is changed, it is
//! written and read again. A block that did not come from the same car seconds earlier is never written.
//!
//! Where each thing comes from:
//! - Open session `10 92`, read `21 xx`, write `3B xx`, close `10 81`: published for the TIPM of
//!   Chrysler minivans, which uses the same address (chryslerminivan.net, "What you never
//!   thought possible"). Reading and writing block 03 worked on a real 2012 JK.
//! - Which bit is each option: the order of the published list, from lowest to highest. In block 0B
//!   it matches an example worked out there (the data `2D 32`), and in 03 a real JK confirmed it:
//!   with the second bit only the low beams stopped failing.
//! - The key, the immobiliser and anything not located with certainty are left out on purpose.

use crate::lang::Text;
use std::time::Duration;

use crate::elm::{Adapter, RequestError};
use crate::request::Request;
use crate::vehicle::{self, Module, read};

const SESSION: u8 = 0x92;
const NORMAL: u8 = 0x81;
const LIGHTS: u8 = 0x03;
const EQUIPMENT: u8 = 0x0B;
const DRIVETRAIN: u8 = 0x0C;
/// The two blocks that get written have the same length.
const LENGTH: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// Changed on a real JK, with the expected effect.
    Works,
    /// Changed on a real JK: it is saved, but did not do what was wanted.
    NoEffect,
    /// Published for other Chryslers; nobody has changed it on a JK with this app.
    Untried,
}

/// An option that can be turned on or off.
#[derive(Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: Text,
    /// What each position is called: off and on.
    pub states: [Text; 2],
    pub what: Text,
    pub proof: Proof,
    /// Which control unit it relates to, even though the TIPM stores it.
    pub about: &'static str,
    block: u8,
    byte: usize,
    bit: u8,
}

pub static SETTINGS: [Setting; 7] = [
    Setting {
        name: Text::new("Low beams", "Luces bajas"),
        states: [Text::new("halogen", "halógeno"), Text::same("LED")],
        what: Text::new("For LED bulbs: removes the flicker and the burnt-out bulb warning.", "Para focos LED: quita el parpadeo y el aviso de ampolleta quemada."),
        proof: Proof::Works,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x02,
    },
    Setting {
        name: Text::new("High beams", "Luces altas"),
        states: [Text::new("halogen", "halógeno"), Text::same("LED")],
        what: Text::new("On a 2012 Wrangler JK it saved fine, but did not remove the warning. On other Chryslers it also leaves the low beams on.", "En un Wrangler JK 2012 se guardó bien, pero no quitó el aviso. En otros Chrysler deja prendidas también las bajas."),
        proof: Proof::NoEffect,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x04,
    },
    Setting {
        name: Text::new("Fog lights with high beams", "Neblineros con las altas"),
        states: [Text::new("stay on", "siguen prendidos"), Text::new("turn off", "se apagan")],
        what: Text::new("What the front fog lights do when the high beams are turned on.", "Qué hacen los neblineros delanteros al poner las luces altas."),
        proof: Proof::Untried,
        about: "TIPM",
        block: LIGHTS,
        byte: 0,
        bit: 0x40,
    },
    Setting {
        name: Text::new("One-touch turn signal", "Intermitente de un toque"),
        states: [Text::same("no"), Text::new("yes", "sí")],
        what: Text::new("A short tap on the stalk blinks three times, for changing lanes.", "Un toque corto a la palanca hace parpadear tres veces, para cambiar de pista."),
        proof: Proof::Untried,
        about: "TIPM",
        block: LIGHTS,
        byte: 1,
        bit: 0x02,
    },
    Setting {
        name: Text::new("Tyre pressure", "Presión de ruedas"),
        states: [Text::new("not fitted", "no lo trae"), Text::new("fitted", "lo trae")],
        what: Text::new("Whether the car monitors the pressure. Turning it on without sensors in the wheels only adds faults.", "Si el auto vigila la presión. Activarlo sin sensores en las ruedas solo agrega fallas."),
        proof: Proof::Untried,
        about: "TPM",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x01,
    },
    Setting {
        name: Text::new("Compass and temperature", "Brújula y temperatura"),
        states: [Text::same("no"), Text::new("yes", "sí")],
        what: Text::new("Whether the dashboard shows the compass and the outside temperature.", "Si el tablero muestra la brújula y la temperatura exterior."),
        proof: Proof::Untried,
        about: "CCN",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x02,
    },
    Setting {
        name: Text::new("Radio buttons on the steering wheel", "Botones de radio en el volante"),
        states: [Text::new("not fitted", "no los trae"), Text::new("fitted", "los trae")],
        what: Text::new("For when they are added to or removed from the steering wheel.", "Para cuando se le ponen o se le sacan al volante."),
        proof: Proof::Untried,
        about: "RADIO",
        block: EQUIPMENT,
        byte: 0,
        bit: 0x20,
    },
];

impl Setting {
    /// `None` if the TIPM did not return that block or it does not have the known shape.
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

    /// Whether this option's block is in the backup.
    pub fn is_saved(&self, config: &Config) -> bool {
        block(config, self.block).is_some()
    }

    pub fn state(&self, on: bool) -> Text {
        self.states[usize::from(on)]
    }
}

type Block = [u8; LENGTH];

fn block(config: &Config, id: u8) -> Option<Block> {
    config.get(&id)?.as_slice().try_into().ok()
}

/// The TIPM configuration blocks saved as a backup.
const BLOCKS: [u8; 12] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x0A, 0x0B, 0x0C, 0x0D, 0x17, 0x18, 0x50];

pub type Config = std::collections::BTreeMap<u8, Vec<u8>>;

fn tipm() -> &'static Module {
    vehicle::find("TIPM").expect("the TIPM is in the list")
}

/// Which wheels and axle ratio the car thinks it has. Only shown: the gearbox keeps its own copy and how to
/// change both at once is not known.
///
/// Deduced: on two real 2012 JKs the numbers match the transfer case (2.72) and the factory wheels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drivetrain {
    /// In thousandths.
    pub axle: u16,
    pub low_range: u16,
    /// The wheel's circumference, in millimetres.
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

    /// The wheel's height, in centimetres.
    pub fn height(&self) -> f64 {
        f64::from(self.tire) / std::f64::consts::PI / 10.0
    }

    /// How much larger a wheel is than the configured one, in percent.
    pub fn difference(&self, tire: Tire) -> f64 {
        (tire.height / self.height() - 1.0) * 100.0
    }
}

/// More than this is no longer down to how it is measured: on the two JKs read, the factory size is within
/// 2%.
pub const TIRE_TOLERANCE: f64 = 3.0;

/// One of the sizes written on the side of the tyre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tire {
    /// Unloaded, in centimetres.
    pub height: f64,
}

impl Tire {
    /// Understands "255/75R17", "LT255/75 R17" and the inch ones, "33x12.50R15".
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

/// Does the car say it has pressure sensors? `None` if it does not say so clearly.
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

/// Closed list of what is sent to a control unit for this, besides reading.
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

/// One specific change: which bits of which value, and what they should be.
#[derive(Clone, Copy, Debug)]
pub struct Edit {
    pub(crate) module: &'static Module,
    pub(crate) block: u8,
    /// The length the block must have; if it is different, it is not the known one and is left alone.
    pub(crate) length: usize,
    pub(crate) byte: usize,
    pub(crate) mask: u8,
    pub(crate) value: u8,
    /// What should be there now, if only one starting value is allowed.
    pub(crate) expected: Option<u8>,
}

/// All the configuration the TIPM returns. Only reads.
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

/// How two readings differ, value by value.
pub fn differences(before: &Config, now: &Config) -> Vec<String> {
    let mut found = Vec::new();
    for (id, new) in now {
        let Some(old) = before.get(id) else { continue };
        for i in 0..old.len().max(new.len()) {
            if old.get(i) != new.get(i) {
                let text = |b: Option<&u8>| b.map_or(t!("nothing", "nada").into(), |b| format!("{b:02X}"));
                found.push(tf!("Block {id:02X}, byte {}: {} → {}", "Bloque {id:02X}, dato {}: {} → {}", i + 1, text(old.get(i)), text(new.get(i))));
            }
        }
    }
    found
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// Written and verified.
    Done,
    /// It was already like that: nothing was written.
    Already,
    /// It was not changed, and it was verified to be as it was.
    Unchanged(String),
    /// How it ended up could not be verified, or it ended up different from before.
    Uncertain { before: Vec<u8>, why: String },
}

/// Makes a change and verifies it. `saved` tells whether that block is already backed up on disk: if not, it
/// is not written.
pub fn change(adapter: &mut Adapter, edit: Edit, saved: bool) -> Result<Change, RequestError> {
    let Edit { module, block: id, length, byte, mask, value, expected } = edit;
    let before = match read_block(adapter, module, id) {
        Ok(data) if data.len() == length && byte < length => data,
        Ok(_) => return Ok(Change::Unchanged(t!("The configuration does not have the known shape.", "La configuración no tiene la forma conocida.").into())),
        Err(e) if fatal(&e) => return Err(e),
        Err(e) => return Ok(Change::Unchanged(tf!("Could not read the configuration: {e}.", "No pude leer la configuración: {e}."))),
    };
    if before[byte] & mask == value & mask {
        return Ok(Change::Already);
    }
    if expected.is_some_and(|e| before[byte] != e) {
        return Ok(Change::Unchanged(t!("It now has a value other than the two the app knows.", "Ahora tiene un valor distinto de los dos que la app conoce.").into()));
    }
    if !saved {
        return Ok(Change::Unchanged(t!("That part of the configuration has no backup.", "Falta el respaldo de esa parte de la configuración.").into()));
    }
    let mut wanted = before.clone();
    wanted[byte] = before[byte] & !mask | value & mask;
    let place = module.address;
    if let Err(e) = adapter.converse(place, &Order::Open) {
        // It may have opened even if the answer was lost.
        let _ = adapter.converse(place, &Order::Close);
        return Ok(Change::Unchanged(tf!("It did not open the session for configuring it: {e}.", "No abrió la sesión para configurarlo: {e}.")));
    }
    let sent = adapter.write_long(place, &Order::write(id, &wanted));
    // What counts is how it ended up, not what it said.
    let mut now = settled(adapter, module, id);
    let mut restored = false;
    if now.as_ref().is_some_and(|d| *d != wanted && *d != before) {
        let _ = adapter.write_long(place, &Order::write(id, &before));
        now = settled(adapter, module, id);
        restored = true;
    }
    let _ = adapter.converse(place, &Order::Close);
    let reason = sent.err().map_or(t!("It did not save the change", "No guardó el cambio").into(), |e| tf!("It did not make the change: {e}", "No hizo el cambio: {e}"));
    Ok(match now {
        Some(data) if data == wanted => Change::Done,
        Some(data) if data == before && restored => {
            Change::Unchanged(t!("It ended up different from what was requested, so I put back what it had.", "Quedó distinto de lo pedido, así que volví a poner lo que tenía.").into())
        }
        Some(data) if data == before => Change::Unchanged(format!("{reason}.")),
        Some(_) => Change::Uncertain { before, why: t!("The configuration ended up different and I could not restore it.", "La configuración quedó distinta y no pude devolverla.").into() },
        None => Change::Uncertain { before, why: t!("I sent the change, but could not read how it ended up.", "Mandé el cambio, pero no pude leer cómo quedó.").into() },
    })
}

fn read_block(adapter: &mut Adapter, module: &Module, id: u8) -> Result<Vec<u8>, RequestError> {
    Ok(adapter.request(module.address, &read(&[0x21, id]))?[2..].to_vec())
}

/// Gives it time to save, and tries again if it is busy.
fn settled(adapter: &mut Adapter, module: &Module, id: u8) -> Option<Vec<u8>> {
    (0..4).find_map(|_| {
        std::thread::sleep(Duration::from_millis(300));
        read_block(adapter, module, id).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a real 2012 JK returned, from the factory.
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
            assert!(places.insert((setting.block, setting.byte, setting.bit)), "{} repeats a place", setting.name);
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
        // The key and the remote control (bits 2 and 3 of the equipment) are not offered.
        assert!(!places.contains(&(EQUIPMENT, 0, 0x04)) && !places.contains(&(EQUIPMENT, 0, 0x08)));
    }

    #[test]
    fn the_solved_example_reads_as_published() {
        // The chryslerminivan.net example: with pressure sensors, no compass, with steering wheel buttons.
        let van = Config::from([(0x0B, vec![0x2D, 0x32, 0, 0, 2, 1, 3, 0, 0xFF, 0x32, 1, 0x5A, 0xB2, 1])]);
        assert_eq!([4, 5, 6].map(|i: usize| SETTINGS[i].is_on(&van)), [Some(true), Some(false), Some(true)]);
        assert_eq!(SETTINGS[0].is_on(&van), None, "that block is missing");
    }

    #[test]
    fn a_real_car_is_described() {
        let config = real();
        assert_eq!(SETTINGS.each_ref().map(|s| s.is_on(&config).unwrap()), [false, false, false, true, false, true, true]);
        assert_eq!(Drivetrain::from_config(&config), Some(Drivetrain { axle: 3210, low_range: 2720, tire: 2525 }));
        // The forum's minivan does not have an axle ratio there.
        let van = Config::from([(0x0C, vec![0, 0, 3, 0xE8, 3, 0xE8, 8, 0xA7, 8, 0xA7, 0, 4, 8, 0x12, 0xB4, 0xC0, 0, 2, 0])]);
        assert_eq!(Drivetrain::from_config(&van), None);
    }

    #[test]
    fn tires_are_compared_with_the_configured_one() {
        let configured = Drivetrain::from_config(&real()).unwrap();
        assert_eq!(configured.height().round(), 80.0);
        let off = |text| Tire::parse(text).map(|t| configured.difference(t).round());
        // The factory one matches; the small one and the 35-inch ones do not.
        assert_eq!(off("255/75R17"), Some(1.0));
        assert_eq!(off(" lt255/75 r17 "), off("255/75R17"));
        assert_eq!(off("225/75R16"), Some(-7.0));
        assert_eq!(off("35x12.50R17"), Some(11.0));
        assert_eq!(off("35x12,50R17LT"), Some(11.0));
        for wrong in ["", "255", "255/75", "9/75R17", "255/750R17", "hola", "33x99R15", "1.2.3/4R5"] {
            assert_eq!(Tire::parse(wrong), None, "{wrong}");
        }
        // The other JK that was read, with 16-inch wheels.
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
