//! La opción de focos LED de la caja de fusibles (TIPM).
//!
//! Es lo único que esta app **configura** en el auto. La central no recibe "activa LED":
//! guarda las luces en un bloque de 14 datos y hay que escribirlo entero. Por eso se lee el
//! bloque de este auto, se cambia un solo bit, se escribe y se vuelve a leer. Nunca se
//! escribe un bloque que no haya salido, segundos antes, del mismo auto.
//!
//! De dónde sale cada cosa:
//! - Abrir sesión `10 92`, leer `21 03`, escribir `3B 03`, cerrar `10 81`: publicado para la
//!   TIPM de las van Chrysler, que usa la misma dirección (chryslerminivan.net, "What you
//!   never thought possible"). Un JK 2012 real contestó `21 03` con el mismo largo.
//! - Qué bit es: la lista de opciones publicada ahí llena justo los 14 datos, y en otro bloque
//!   ya resuelto el orden de la lista es el de los bits, de menor a mayor. La segunda opción es
//!   "HID Enable" y la tercera "Bi Xenon". En un JK 2012 real, con la segunda dejaron de fallar
//!   solo las luces bajas, igual que en las van. La tercera se guardó bien,
//!   pero las altas siguieron marcando falla.

use std::time::Duration;

use crate::elm::{Adapter, RequestError};
use crate::request::Request;
use crate::vehicle::{self, Module, read};

const SESSION: u8 = 0x92;
const NORMAL: u8 = 0x81;
const LIGHTS: u8 = 0x03;
const LENGTH: usize = 14;

/// Cuál de las luces delanteras se configura como LED.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beam {
    Low,
    High,
}

impl Beam {
    pub const ALL: [Self; 2] = [Self::Low, Self::High];

    fn bit(self) -> u8 {
        match self {
            Self::Low => 0x02,  // "HID Enable"
            Self::High => 0x04, // "Bi Xenon Headlamps Enable"
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "luces bajas",
            Self::High => "luces altas",
        }
    }
}

/// Los bloques de configuración de la central que se guardan como respaldo.
const BLOCKS: [u8; 12] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x0A, 0x0B, 0x0C, 0x0D, 0x17, 0x18, 0x50];

pub type Config = std::collections::BTreeMap<u8, Vec<u8>>;

pub fn tipm() -> &'static Module {
    vehicle::find("TIPM").expect("la central está en la lista")
}

/// El bloque de las luces, tal como lo entregó este auto. Solo se crea leyéndolo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lights([u8; LENGTH]);

impl Lights {
    /// `None` si no tiene la forma conocida: en ese caso no se toca.
    pub fn from_config(config: &Config) -> Option<Self> {
        Self::parse(config.get(&LIGHTS)?)
    }

    fn parse(data: &[u8]) -> Option<Self> {
        data.try_into().ok().map(Self)
    }

    pub fn led(&self, beam: Beam) -> bool {
        self.0[0] & beam.bit() != 0
    }

    fn with_led(mut self, beam: Beam, on: bool) -> Self {
        self.0[0] = if on { self.0[0] | beam.bit() } else { self.0[0] & !beam.bit() };
        self
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Lista cerrada de lo que se le manda a la central para esto, además de leer.
enum Order {
    Open,
    Close,
    Write(Vec<u8>),
}

impl Order {
    fn write(lights: Lights) -> Self {
        Self::Write([&[0x3B, LIGHTS][..], lights.bytes()].concat())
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

/// Toda la configuración que la central entregue. Solo lee.
pub fn read_config(adapter: &mut Adapter) -> Result<Config, RequestError> {
    let mut config = Config::new();
    for block in BLOCKS {
        match adapter.request(tipm().address, &read(&[0x21, block])) {
            Ok(response) => {
                config.insert(block, response[2..].to_vec());
            }
            Err(e @ (RequestError::Adapter(_) | RequestError::Bus(_))) => return Err(e),
            Err(_) => {}
        }
    }
    Ok(config)
}

/// En qué se diferencian dos lecturas, dato por dato.
pub fn differences(before: &Config, now: &Config) -> Vec<String> {
    let mut found = Vec::new();
    for (block, new) in now {
        let Some(old) = before.get(block) else { continue };
        for i in 0..old.len().max(new.len()) {
            if old.get(i) != new.get(i) {
                let text = |b: Option<&u8>| b.map_or("nada".into(), |b| format!("{b:02X}"));
                found.push(format!("Bloque {block:02X}, dato {}: {} → {}", i + 1, text(old.get(i)), text(new.get(i))));
            }
        }
    }
    found
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// Escrito y comprobado.
    Done(Lights),
    /// Ya estaba así: no se escribió nada.
    Already(Lights),
    /// No se cambió, y se comprobó que quedó como estaba.
    Unchanged(String),
    /// No se pudo comprobar cómo quedó, o quedó distinto de antes.
    Uncertain { before: Lights, why: String },
}

/// Cambia solo el bit de los focos y comprueba. `keep` guarda el bloque de antes; si
/// falla, no se escribe.
pub fn set_led(
    adapter: &mut Adapter,
    beam: Beam,
    on: bool,
    keep: impl FnOnce(&Lights) -> Result<(), String>,
) -> Result<Change, RequestError> {
    let before = match read_lights(adapter) {
        Ok(Some(lights)) => lights,
        Ok(None) => return Ok(Change::Unchanged("La configuración de esta central no tiene la forma conocida.".into())),
        Err(e @ (RequestError::Adapter(_) | RequestError::Bus(_))) => return Err(e),
        Err(e) => return Ok(Change::Unchanged(format!("No pude leer la configuración: {e}."))),
    };
    if before.led(beam) == on {
        return Ok(Change::Already(before));
    }
    if let Err(why) = keep(&before) {
        return Ok(Change::Unchanged(format!("No pude guardar el respaldo: {why}.")));
    }
    let wanted = before.with_led(beam, on);
    if let Err(e) = adapter.converse(tipm().address, &Order::Open) {
        // Pudo abrirse aunque la respuesta se perdiera.
        let _ = adapter.converse(tipm().address, &Order::Close);
        return Ok(Change::Unchanged(format!("La central no abrió la sesión para configurarla: {e}.")));
    }
    let sent = adapter.write_long(tipm().address, &Order::write(wanted));
    // Lo que vale es lo que quedó, no lo que dijo.
    let mut now = settled(adapter);
    let mut restored = false;
    if now.is_some_and(|l| l != wanted && l != before) {
        let _ = adapter.write_long(tipm().address, &Order::write(before));
        now = settled(adapter);
        restored = true;
    }
    let _ = adapter.converse(tipm().address, &Order::Close);
    let reason = sent.err().map_or("La central no guardó el cambio".into(), |e| format!("La central no hizo el cambio: {e}"));
    Ok(match now {
        Some(lights) if lights == wanted => Change::Done(lights),
        Some(lights) if lights == before && restored => {
            Change::Unchanged("Quedó distinto de lo pedido, así que volví a poner lo que tenía.".into())
        }
        Some(lights) if lights == before => Change::Unchanged(format!("{reason}.")),
        Some(_) => Change::Uncertain { before, why: "La configuración quedó distinta y no pude devolverla.".into() },
        None => Change::Uncertain { before, why: "Mandé el cambio, pero no pude leer cómo quedó.".into() },
    })
}

fn read_lights(adapter: &mut Adapter) -> Result<Option<Lights>, RequestError> {
    let response = adapter.request(tipm().address, &read(&[0x21, LIGHTS]))?;
    Ok(Lights::parse(&response[2..]))
}

/// Le da tiempo a la central para guardar, e insiste si está ocupada.
fn settled(adapter: &mut Adapter) -> Option<Lights> {
    (0..4).find_map(|_| {
        std::thread::sleep(Duration::from_millis(300));
        read_lights(adapter).ok().flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_bit_changes() {
        // El bloque que entregó un JK 2012 real.
        let real = [0x10, 0xBE, 2, 2, 2, 2, 0, 0, 3, 0, 0, 0, 0, 0];
        let before = Lights::parse(&real).unwrap();
        assert!(Beam::ALL.iter().all(|b| !before.led(*b)));
        let after = before.with_led(Beam::Low, true);
        assert_eq!(after.bytes()[0], 0x12);
        assert_eq!(after.bytes()[1..], real[1..]);
        assert_eq!(after.with_led(Beam::Low, false), before);
        // Las altas se suman sin tocar las bajas.
        assert_eq!(after.with_led(Beam::High, true).bytes()[0], 0x16);
        assert_eq!(Order::write(after).bytes()[..3], [0x3B, 0x03, 0x12]);
        assert_eq!(Lights::parse(&real[..13]), None);
    }

    #[test]
    fn two_readings_are_compared_byte_by_byte() {
        let before = Config::from([(3, vec![0x10, 0xBE]), (5, vec![1])]);
        let now = Config::from([(3, vec![0x12, 0xBE]), (5, vec![1])]);
        assert_eq!(differences(&before, &now), ["Bloque 03, dato 1: 10 → 12"]);
        assert!(differences(&before, &before).is_empty());
    }
}
