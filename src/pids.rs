//! Engine sensors per the OBD standard (SAE J1979). The same in any car.

use crate::lang::{self, Text};
use crate::elm::{Adapter, RequestError};
use crate::vehicle::{PCM, read};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Engine,
    Air,
    Fuel,
    Temperature,
    Power,
    History,
}

impl Group {
    pub const ALL: [Self; 6] =
        [Self::Engine, Self::Air, Self::Fuel, Self::Temperature, Self::Power, Self::History];

    pub fn name(self) -> &'static str {
        match self {
            Self::Engine => t!("Engine running", "Marcha del motor"),
            Self::Air => t!("Air and turbo", "Aire y turbo"),
            Self::Fuel => t!("Fuel", "Combustible"),
            Self::Temperature => t!("Temperatures", "Temperaturas"),
            Self::Power => t!("Electrical and pedal", "Electricidad y pedal"),
            Self::History => t!("History", "Historial"),
        }
    }
}

/// One value within a sensor's answer. Some sensors return several.
pub struct Pid {
    pub id: u8,
    pub name: Text,
    pub unit: &'static str,
    pub group: Group,
    length: usize,
    /// Bit of the first byte that tells whether this value exists; zero if it does not apply.
    present: u8,
    convert: fn(&[u8]) -> f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub name: Text,
    pub unit: &'static str,
    pub group: Group,
    pub value: f64,
}

impl Measurement {
    pub fn text(&self) -> String {
        format!("{} {}", number(self.value), self.unit).trim_end().to_owned()
    }
}

/// With a decimal comma, and decimals only when they add something.
pub fn number(value: f64) -> String {
    let digits = if value.abs() < 100.0 && value.fract().abs() > 0.049 { 1 } else { 0 };
    lang::decimal(&format!("{value:.digits$}"))
}

fn byte(d: &[u8]) -> f64 {
    f64::from(d[0])
}
fn word(d: &[u8]) -> f64 {
    f64::from(u16::from_be_bytes([d[0], d[1]]))
}
fn percent(d: &[u8]) -> f64 {
    byte(d) * 100.0 / 255.0
}
fn celsius(d: &[u8]) -> f64 {
    byte(d) - 40.0
}
fn torque(d: &[u8]) -> f64 {
    byte(d) - 125.0
}

fn offset_percent(d: &[u8]) -> f64 {
    byte(d) * 100.0 / 128.0 - 100.0
}
fn tenths(d: &[u8]) -> f64 {
    word(d) / 10.0 - 40.0
}

const fn pid(
    id: u8,
    group: Group,
    name: Text,
    unit: &'static str,
    length: usize,
    convert: fn(&[u8]) -> f64,
) -> Pid {
    Pid { id, name, unit, group, length, present: 0, convert }
}

/// One of the several values of a compound sensor.
const fn piece(
    (id, present): (u8, u8),
    group: Group,
    name: Text,
    unit: &'static str,
    length: usize,
    convert: fn(&[u8]) -> f64,
) -> Pid {
    Pid { id, name, unit, group, length, present, convert }
}

use Group::{Air, Engine, Fuel, History, Power, Temperature};

pub const PIDS: &[Pid] = &[
    pid(0x04, Engine, Text::new("Engine load", "Carga del motor"), "%", 1, percent),
    pid(0x05, Temperature, Text::new("Coolant", "Refrigerante"), "°C", 1, celsius),
    pid(0x0A, Fuel, Text::new("Fuel pressure", "Presión de combustible"), "kPa", 1, |d| byte(d) * 3.0),
    pid(0x0B, Air, Text::new("Intake pressure", "Presión de admisión"), "kPa", 1, byte),
    pid(0x0C, Engine, Text::new("Engine speed", "Revoluciones"), "RPM", 2, |d| word(d) / 4.0),
    pid(0x0D, Engine, Text::new("Speed", "Velocidad"), "km/h", 1, byte),
    pid(0x0F, Air, Text::new("Intake air", "Aire de admisión"), "°C", 1, celsius),
    pid(0x10, Air, Text::new("Air flow", "Flujo de aire"), "g/s", 2, |d| word(d) / 100.0),
    pid(0x11, Air, Text::new("Throttle", "Mariposa"), "%", 1, percent),
    pid(0x1F, Engine, Text::new("Time since start", "Tiempo desde el arranque"), "s", 2, word),
    pid(0x21, History, Text::new("Distance with warning light on", "Recorrido con testigo encendido"), "km", 2, word),
    pid(0x23, Fuel, Text::new("Rail pressure", "Presión del riel"), "bar", 2, |d| word(d) / 10.0),
    pid(0x2C, Air, Text::new("EGR requested", "EGR pedida"), "%", 1, percent),
    pid(0x2D, Air, Text::new("EGR error", "Error de EGR"), "%", 1, offset_percent),
    pid(0x2F, Fuel, Text::new("Fuel in tank", "Combustible en el estanque"), "%", 1, percent),
    pid(0x30, History, Text::new("Warm-ups since codes were cleared", "Calentamientos desde el último borrado"), "", 1, byte),
    pid(0x31, History, Text::new("Distance since codes were cleared", "Recorrido desde el último borrado"), "km", 2, word),
    pid(0x33, Air, Text::new("Barometric pressure", "Presión atmosférica"), "kPa", 1, byte),
    pid(0x3C, Temperature, Text::new("Catalyst", "Catalizador"), "°C", 2, tenths),
    pid(0x42, Power, Text::new("Control unit voltage", "Voltaje del computador"), "V", 2, |d| word(d) / 1000.0),
    pid(0x43, Engine, Text::new("Absolute load", "Carga absoluta"), "%", 2, |d| word(d) * 100.0 / 255.0),
    pid(0x45, Air, Text::new("Relative throttle", "Mariposa relativa"), "%", 1, percent),
    pid(0x46, Temperature, Text::new("Outside", "Exterior"), "°C", 1, celsius),
    pid(0x49, Power, Text::new("Accelerator pedal", "Pedal del acelerador"), "%", 1, percent),
    pid(0x4A, Power, Text::new("Pedal, second sensor", "Pedal, segundo sensor"), "%", 1, percent),
    pid(0x4C, Air, Text::new("Requested throttle", "Mariposa pedida"), "%", 1, percent),
    pid(0x4D, History, Text::new("Time with warning light on", "Tiempo con testigo encendido"), "min", 2, word),
    pid(0x4E, History, Text::new("Time since codes were cleared", "Tiempo desde el último borrado"), "min", 2, word),
    pid(0x59, Fuel, Text::new("Absolute rail pressure", "Presión absoluta del riel"), "bar", 2, |d| word(d) / 10.0),
    pid(0x5A, Power, Text::new("Relative pedal", "Pedal relativo"), "%", 1, percent),
    pid(0x5C, Temperature, Text::new("Engine oil", "Aceite del motor"), "°C", 1, celsius),
    pid(0x5D, Fuel, Text::new("Injection timing", "Punto de inyección"), "°", 2, |d| word(d) / 128.0 - 210.0),
    pid(0x5E, Fuel, Text::new("Fuel rate", "Consumo"), "L/h", 2, |d| word(d) / 20.0),
    pid(0x61, Engine, Text::new("Requested torque", "Torque pedido"), "%", 1, torque),
    pid(0x62, Engine, Text::new("Torque delivered", "Torque entregado"), "%", 1, torque),
    pid(0x63, Engine, Text::new("Reference torque", "Torque de referencia"), "Nm", 2, word),
    piece((0x66, 0x01), Air, Text::new("Air flow, sensor A", "Flujo de aire, sensor A"), "g/s", 5, |d| word(&d[1..]) / 32.0),
    piece((0x67, 0x01), Temperature, Text::new("Coolant, sensor 1", "Refrigerante, sensor 1"), "°C", 3, |d| celsius(&d[1..])),
    piece((0x67, 0x02), Temperature, Text::new("Coolant, sensor 2", "Refrigerante, sensor 2"), "°C", 3, |d| celsius(&d[2..])),
    piece((0x70, 0x02), Air, Text::new("Boost pressure", "Presión del turbo"), "kPa", 5, |d| word(&d[3..]) / 32.0),
    piece((0x78, 0x01), Temperature, Text::new("Exhaust, sensor 1", "Escape, sensor 1"), "°C", 9, |d| tenths(&d[1..])),
    piece((0x78, 0x02), Temperature, Text::new("Exhaust, sensor 2", "Escape, sensor 2"), "°C", 9, |d| tenths(&d[3..])),
    piece((0x78, 0x04), Temperature, Text::new("Exhaust, sensor 3", "Escape, sensor 3"), "°C", 9, |d| tenths(&d[5..])),
    piece((0x78, 0x08), Temperature, Text::new("Exhaust, sensor 4", "Escape, sensor 4"), "°C", 9, |d| tenths(&d[7..])),
    pid(0xA6, History, Text::new("Odometer", "Odómetro"), "km", 4, |d| (word(d) * 65_536.0 + word(&d[2..])) / 10.0),
];

/// A sensor's first value; the only one, for most.
pub fn find(id: u8) -> Option<&'static Pid> {
    PIDS.iter().find(|p| p.id == id)
}

impl Pid {
    pub fn value(&self, data: &[u8]) -> Option<f64> {
        let exists = self.present == 0 || data.first().is_some_and(|flags| flags & self.present != 0);
        (exists && data.len() >= self.length).then(|| (self.convert)(data))
    }

    pub fn measurement(&self, data: &[u8]) -> Option<Measurement> {
        Some(Measurement { name: self.name, unit: self.unit, group: self.group, value: self.value(data)? })
    }
}

/// All the values in a sensor's answer.
pub fn translate(id: u8, data: &[u8]) -> Vec<Measurement> {
    PIDS.iter().filter(|p| p.id == id).filter_map(|p| p.measurement(data)).collect()
}

pub fn measure(adapter: &mut Adapter, pid: &Pid) -> Result<Measurement, RequestError> {
    let response = adapter.request(PCM.address, &read(&[0x01, pid.id]))?;
    pid.measurement(&response[2..]).ok_or_else(|| RequestError::Garbled(tf!("{} arrived short", "{} llegó corto", pid.name)))
}

/// A missing value does not stop the reading; a loose cable or a dead bus does.
pub fn optional<T>(result: Result<T, RequestError>) -> Result<Option<T>, RequestError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        Err(_) => Ok(None),
    }
}

/// Asks the engine what it has, in service 01 (sensors) or 06 (tests). They come in lists of 32; the last
/// place of each one tells whether the next exists.
pub fn supported(adapter: &mut Adapter, service: u8) -> Result<Vec<u8>, RequestError> {
    let mut found = Vec::new();
    for base in (0x00..=0xE0u8).step_by(0x20) {
        let response = optional(adapter.request(PCM.address, &read(&[service, base])))?;
        let Some([_, _, a, b, c, d, ..]) = response.as_deref() else { break };
        let bits = u32::from_be_bytes([*a, *b, *c, *d]);
        found.extend((1..=31u8).filter(|i| bits >> (32 - i) & 1 == 1).map(|i| base + i));
        if bits & 1 == 0 {
            break;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_conversions() {
        let value = |id, data: &[u8]| find(id).unwrap().value(data);
        assert_eq!(value(0x0C, &[0x1A, 0xF8]), Some(1726.0));
        assert_eq!(value(0x0D, &[0x58]), Some(88.0));
        assert_eq!(value(0x05, &[0x7B]), Some(83.0));
        assert_eq!(value(0x42, &[0x36, 0xB0]), Some(14.0));
        assert_eq!(value(0x0C, &[0x1A]), None);
        assert_eq!(value(0x2D, &[0x80]), Some(0.0));
    }

    #[test]
    fn a_sensor_with_several_values_reports_only_the_ones_it_has() {
        // Sensors 1 and 3 present: 300 °C and 250 °C.
        let data = [0x05, 0x0D, 0x48, 0x00, 0x00, 0x0B, 0x54, 0x00, 0x00];
        let found: Vec<_> = translate(0x78, &data).iter().map(|m| (m.name.get(), m.value)).collect();
        assert_eq!(found, [("Escape, sensor 1", 300.0), ("Escape, sensor 3", 250.0)]);
        assert!(translate(0x78, &data[..4]).is_empty());
    }

    #[test]
    fn numbers_use_a_decimal_comma() {
        assert_eq!(number(13.84), "13,8");
        assert_eq!(number(2400.4), "2400");
        assert_eq!(number(83.0), "83");
        assert_eq!(number(-5.0), "-5");
    }
}
