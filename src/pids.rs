//! Sensores del motor según la norma OBD (SAE J1979). Iguales en cualquier auto.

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
            Self::Engine => "Marcha del motor",
            Self::Air => "Aire y turbo",
            Self::Fuel => "Combustible",
            Self::Temperature => "Temperaturas",
            Self::Power => "Electricidad y pedal",
            Self::History => "Historial",
        }
    }
}

/// Un valor dentro de la respuesta a un sensor. Algunos sensores entregan varios.
pub struct Pid {
    pub id: u8,
    pub name: &'static str,
    pub unit: &'static str,
    pub group: Group,
    length: usize,
    /// Bit del primer byte que avisa si este valor existe; cero si no aplica.
    present: u8,
    convert: fn(&[u8]) -> f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub name: &'static str,
    pub unit: &'static str,
    pub group: Group,
    pub value: f64,
}

impl Measurement {
    pub fn text(&self) -> String {
        format!("{} {}", number(self.value), self.unit).trim_end().to_owned()
    }
}

/// Con coma decimal, y decimales solo cuando aportan.
pub fn number(value: f64) -> String {
    let digits = if value.abs() < 100.0 && value.fract().abs() > 0.049 { 1 } else { 0 };
    format!("{value:.digits$}").replace('.', ",")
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
    name: &'static str,
    unit: &'static str,
    length: usize,
    convert: fn(&[u8]) -> f64,
) -> Pid {
    Pid { id, name, unit, group, length, present: 0, convert }
}

/// Uno de los varios valores de un sensor compuesto.
const fn piece(
    (id, present): (u8, u8),
    group: Group,
    name: &'static str,
    unit: &'static str,
    length: usize,
    convert: fn(&[u8]) -> f64,
) -> Pid {
    Pid { id, name, unit, group, length, present, convert }
}

use Group::{Air, Engine, Fuel, History, Power, Temperature};

pub const PIDS: &[Pid] = &[
    pid(0x04, Engine, "Carga del motor", "%", 1, percent),
    pid(0x05, Temperature, "Refrigerante", "°C", 1, celsius),
    pid(0x0A, Fuel, "Presión de combustible", "kPa", 1, |d| byte(d) * 3.0),
    pid(0x0B, Air, "Presión de admisión", "kPa", 1, byte),
    pid(0x0C, Engine, "Revoluciones", "RPM", 2, |d| word(d) / 4.0),
    pid(0x0D, Engine, "Velocidad", "km/h", 1, byte),
    pid(0x0F, Air, "Aire de admisión", "°C", 1, celsius),
    pid(0x10, Air, "Flujo de aire", "g/s", 2, |d| word(d) / 100.0),
    pid(0x11, Air, "Mariposa", "%", 1, percent),
    pid(0x1F, Engine, "Tiempo desde el arranque", "s", 2, word),
    pid(0x21, History, "Recorrido con testigo encendido", "km", 2, word),
    pid(0x23, Fuel, "Presión del riel", "bar", 2, |d| word(d) / 10.0),
    pid(0x2C, Air, "EGR pedida", "%", 1, percent),
    pid(0x2D, Air, "Error de EGR", "%", 1, offset_percent),
    pid(0x2F, Fuel, "Combustible en el estanque", "%", 1, percent),
    pid(0x30, History, "Calentamientos desde el último borrado", "", 1, byte),
    pid(0x31, History, "Recorrido desde el último borrado", "km", 2, word),
    pid(0x33, Air, "Presión atmosférica", "kPa", 1, byte),
    pid(0x3C, Temperature, "Catalizador", "°C", 2, tenths),
    pid(0x42, Power, "Voltaje del computador", "V", 2, |d| word(d) / 1000.0),
    pid(0x43, Engine, "Carga absoluta", "%", 2, |d| word(d) * 100.0 / 255.0),
    pid(0x45, Air, "Mariposa relativa", "%", 1, percent),
    pid(0x46, Temperature, "Exterior", "°C", 1, celsius),
    pid(0x49, Power, "Pedal del acelerador", "%", 1, percent),
    pid(0x4A, Power, "Pedal, segundo sensor", "%", 1, percent),
    pid(0x4C, Air, "Mariposa pedida", "%", 1, percent),
    pid(0x4D, History, "Tiempo con testigo encendido", "min", 2, word),
    pid(0x4E, History, "Tiempo desde el último borrado", "min", 2, word),
    pid(0x59, Fuel, "Presión absoluta del riel", "bar", 2, |d| word(d) / 10.0),
    pid(0x5A, Power, "Pedal relativo", "%", 1, percent),
    pid(0x5C, Temperature, "Aceite del motor", "°C", 1, celsius),
    pid(0x5D, Fuel, "Punto de inyección", "°", 2, |d| word(d) / 128.0 - 210.0),
    pid(0x5E, Fuel, "Consumo", "L/h", 2, |d| word(d) / 20.0),
    pid(0x61, Engine, "Torque pedido", "%", 1, torque),
    pid(0x62, Engine, "Torque entregado", "%", 1, torque),
    pid(0x63, Engine, "Torque de referencia", "Nm", 2, word),
    piece((0x66, 0x01), Air, "Flujo de aire, sensor A", "g/s", 5, |d| word(&d[1..]) / 32.0),
    piece((0x67, 0x01), Temperature, "Refrigerante, sensor 1", "°C", 3, |d| celsius(&d[1..])),
    piece((0x67, 0x02), Temperature, "Refrigerante, sensor 2", "°C", 3, |d| celsius(&d[2..])),
    piece((0x70, 0x02), Air, "Presión del turbo", "kPa", 5, |d| word(&d[3..]) / 32.0),
    piece((0x78, 0x01), Temperature, "Escape, sensor 1", "°C", 9, |d| tenths(&d[1..])),
    piece((0x78, 0x02), Temperature, "Escape, sensor 2", "°C", 9, |d| tenths(&d[3..])),
    piece((0x78, 0x04), Temperature, "Escape, sensor 3", "°C", 9, |d| tenths(&d[5..])),
    piece((0x78, 0x08), Temperature, "Escape, sensor 4", "°C", 9, |d| tenths(&d[7..])),
    pid(0xA6, History, "Odómetro", "km", 4, |d| (word(d) * 65_536.0 + word(&d[2..])) / 10.0),
];

/// El primer valor de un sensor; el único, para la mayoría.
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

/// Todos los valores que trae la respuesta a un sensor.
pub fn translate(id: u8, data: &[u8]) -> Vec<Measurement> {
    PIDS.iter().filter(|p| p.id == id).filter_map(|p| p.measurement(data)).collect()
}

pub fn measure(adapter: &mut Adapter, pid: &Pid) -> Result<Measurement, RequestError> {
    let response = adapter.request(PCM.address, &read(&[0x01, pid.id]))?;
    pid.measurement(&response[2..]).ok_or_else(|| RequestError::Garbled(format!("{} llegó corto", pid.name)))
}

/// Un dato que falte no detiene la lectura; un cable suelto o un bus caído sí.
pub fn optional<T>(result: Result<T, RequestError>) -> Result<Option<T>, RequestError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        Err(_) => Ok(None),
    }
}

/// Pregunta al motor qué tiene, en el servicio 01 (sensores) o 06 (revisiones).
/// Vienen en listas de 32; el último lugar de cada una avisa si existe la siguiente.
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
        // Sensores 1 y 3 presentes: 300 °C y 250 °C.
        let data = [0x05, 0x0D, 0x48, 0x00, 0x00, 0x0B, 0x54, 0x00, 0x00];
        let found: Vec<_> = translate(0x78, &data).iter().map(|m| (m.name, m.value)).collect();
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
