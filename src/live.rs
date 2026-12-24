//! Datos en vivo: qué se pide en cada vuelta y cómo se guarda.

use crate::elm::{Adapter, RequestError};
use crate::knowledge::Named;
use crate::pids;
use crate::request::hex;
use crate::vehicle::{self, Family, Module, PCM, TCM, read};

pub struct Channel {
    pub column: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// Falso si el significado viene de otra versión de esta caja (Mercedes) y
    /// todavía no se ha comparado con este auto.
    pub confirmed: bool,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    Engine(u8),
    Computed,
    /// Bloque de la caja y función que saca el valor de sus bytes.
    Gearbox(u8, fn(&[u8]) -> Option<f64>),
}

fn at(data: &[u8], offset: usize) -> Option<f64> {
    data.get(offset).map(|b| f64::from(*b))
}

/// Dos bytes; todo en FF significa "sin dato".
fn wide(data: &[u8], offset: usize) -> Option<f64> {
    let pair = data.get(offset..offset + 2)?;
    (pair != [0xFF, 0xFF]).then(|| f64::from(u16::from_be_bytes([pair[0], pair[1]])))
}

const fn engine(id: u8, column: &'static str, label: &'static str, unit: &'static str) -> Channel {
    Channel { column, label, unit, confirmed: true, source: Source::Engine(id) }
}

const fn gearbox(
    block: u8,
    column: &'static str,
    label: &'static str,
    unit: &'static str,
    extract: fn(&[u8]) -> Option<f64>,
) -> Channel {
    Channel { column, label, unit, confirmed: false, source: Source::Gearbox(block, extract) }
}

pub const RPM: usize = 0;
pub const SPEED: usize = 1;
pub const RATIO: usize = 2;
pub const PEDAL: usize = 3;
pub const COOLANT: usize = 5;
pub const VOLTAGE: usize = 8;
pub const GEAR: usize = 11;
pub const LIMP: usize = 13;

/// El orden de los bytes de la caja sale de la documentación pública de la NAG1
/// original de Mercedes (proyecto Ultimate-NAG52).
pub const CHANNELS: &[Channel] = &[
    engine(0x0C, "rpm", "Revoluciones", "RPM"),
    engine(0x0D, "velocidad", "Velocidad", "km/h"),
    Channel {
        column: "rpm_por_kmh",
        label: "RPM por cada km/h",
        unit: "",
        confirmed: true,
        source: Source::Computed,
    },
    engine(0x49, "pedal", "Pedal", "%"),
    engine(0x04, "carga", "Carga del motor", "%"),
    engine(0x05, "refrigerante", "Refrigerante", "°C"),
    engine(0x0B, "admision", "Presión de admisión", "kPa"),
    engine(0x23, "riel", "Presión del riel", "bar"),
    engine(0x42, "voltaje", "Voltaje", "V"),
    engine(0x5C, "aceite_motor", "Aceite del motor", "°C"),
    engine(0x62, "torque", "Torque entregado", "%"),
    gearbox(0x30, "tcm_marcha", "Marcha", "", |d| at(d, 10).map(|g| f64::from(g as u8 & 0x0F))),
    gearbox(0x30, "tcm_marcha_pedida", "Marcha pedida", "", |d| at(d, 10).map(|g| f64::from(g as u8 >> 4))),
    gearbox(0x30, "tcm_emergencia", "Modo de emergencia", "", |d| at(d, 21).map(|f| f64::from(f as u8 >> 1 & 1))),
    gearbox(0x30, "tcm_aceite_bruto", "Temp. aceite (sin convertir)", "", |d| at(d, 11)),
    gearbox(0x30, "tcm_deslizamiento_convertidor", "Patinaje del convertidor", "RPM", |d| wide(d, 0)),
    gearbox(0x30, "tcm_salida", "Giro de salida", "RPM", |d| wide(d, 16)),
    gearbox(0x31, "tcm_n2", "Sensor N2", "RPM", |d| wide(d, 0)),
    gearbox(0x31, "tcm_n3", "Sensor N3", "RPM", |d| wide(d, 2)),
    gearbox(0x31, "tcm_entrada", "Giro de entrada", "RPM", |d| wide(d, 4)),
    gearbox(0x31, "tcm_rueda_di", "Rueda del. izq.", "", |d| wide(d, 8)),
    gearbox(0x31, "tcm_rueda_dd", "Rueda del. der.", "", |d| wide(d, 10)),
    gearbox(0x31, "tcm_rueda_ti", "Rueda tras. izq.", "", |d| wide(d, 12)),
    gearbox(0x31, "tcm_rueda_td", "Rueda tras. der.", "", |d| wide(d, 14)),
    gearbox(0x33, "tcm_presion_cambio", "Presión de cambio", "", |d| wide(d, 2)),
    gearbox(0x33, "tcm_presion_trabajo", "Presión de trabajo", "", |d| wide(d, 4)),
];

pub const BLOCKS: [u8; 3] = [0x30, 0x31, 0x33];

/// Bajo esta velocidad la división RPM / km/h no dice nada útil.
const MIN_SPEED_FOR_RATIO: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub seconds: f64,
    pub values: Vec<Option<f64>>,
    /// Los bytes de la caja sin interpretar, para poder descifrarlos después.
    pub raw_blocks: [Option<String>; 3],
    /// Los datos a los que la persona les puso nombre, en el orden de [`Poller::names`].
    pub named: Vec<Option<f64>>,
    pub marked: bool,
}

impl Sample {
    pub fn get(&self, channel: usize) -> Option<f64> {
        self.values.get(channel).copied().flatten()
    }
}

/// Lo que este auto resultó ser capaz de entregar.
pub struct Poller {
    speed_with_rpm: bool,
    /// Dato que la prueba en curso necesita en cada vuelta.
    focus: Option<usize>,
    slow: Vec<usize>,
    next_slow: usize,
    blocks: Vec<usize>,
    names: Vec<Named>,
    /// Preguntas que hay detrás de esos nombres; se hace una por vuelta.
    questions: Vec<(&'static Module, Vec<u8>)>,
    next_question: usize,
}

impl Poller {
    /// Prueba una vez cada dato y se queda con los que contestan.
    pub fn probe(adapter: &mut Adapter, focus: Option<usize>, names: &[Named]) -> Result<Self, RequestError> {
        let both = pids::optional(adapter.request(PCM.address, &read(&[0x01, 0x0C, 0x0D])))?;
        let speed_with_rpm = both.as_deref().and_then(rpm_and_speed).is_some();
        let supported = pids::supported(adapter, 0x01)?;
        let slow: Vec<usize> = (RATIO + 1..CHANNELS.len())
            .filter(|&i| matches!(CHANNELS[i].source, Source::Engine(id) if supported.contains(&id)))
            .collect();
        let mut blocks = Vec::new();
        // Son de la caja NAG1: en otra, esas preguntas no quieren decir nada.
        let nag1 = adapter.family == Some(Family::Wrangler);
        for (index, block) in BLOCKS.into_iter().enumerate().filter(|_| nag1) {
            if pids::optional(adapter.request(TCM.address, &read(&[0x21, block])))?.is_some() {
                blocks.push(index);
            }
        }
        let focus = focus.filter(|f| slow.contains(f));
        let slow = slow.into_iter().filter(|c| Some(*c) != focus).collect();

        let mut questions: Vec<(&'static Module, Vec<u8>)> = Vec::new();
        let mut kept = Vec::new();
        for named in names {
            let Some(module) = vehicle::find(&named.module) else { continue };
            let place = (module, named.question.clone());
            if !questions.contains(&place) {
                // El que no contesta frenaría toda la grabación.
                if pids::optional(adapter.request(module.address, &read(&named.question)))?.is_none() {
                    continue;
                }
                questions.push(place);
            }
            kept.push(named.clone());
        }
        Ok(Self { speed_with_rpm, focus, slow, next_slow: 0, blocks, names: kept, questions, next_question: 0 })
    }

    pub fn reads_gearbox(&self) -> bool {
        !self.blocks.is_empty()
    }

    pub fn names(&self) -> &[Named] {
        &self.names
    }

    /// Una vuelta: RPM y velocidad siempre juntas, un dato lento, y la caja.
    pub fn poll(&mut self, adapter: &mut Adapter, seconds: f64) -> Result<Sample, RequestError> {
        let mut values = vec![None; CHANNELS.len()];
        if self.speed_with_rpm {
            let response = pids::optional(adapter.request(PCM.address, &read(&[0x01, 0x0C, 0x0D])))?;
            if let Some((rpm, speed)) = response.as_deref().and_then(rpm_and_speed) {
                values[RPM] = Some(rpm);
                values[SPEED] = Some(speed);
            }
        } else {
            for channel in [RPM, SPEED] {
                values[channel] = engine_value(adapter, channel)?;
            }
        }
        values[RATIO] = match (values[RPM], values[SPEED]) {
            (Some(rpm), Some(speed)) if speed >= MIN_SPEED_FOR_RATIO => Some(rpm / speed),
            _ => None,
        };
        if let Some(channel) = self.focus {
            values[channel] = engine_value(adapter, channel)?;
        }
        if !self.slow.is_empty() {
            let channel = self.slow[self.next_slow % self.slow.len()];
            self.next_slow += 1;
            values[channel] = engine_value(adapter, channel)?;
        }
        let mut raw_blocks = [None, None, None];
        for &index in &self.blocks {
            let block = BLOCKS[index];
            let Some(response) = pids::optional(adapter.request(TCM.address, &read(&[0x21, block])))? else {
                continue;
            };
            let data = &response[2..];
            for (value, channel) in values.iter_mut().zip(CHANNELS) {
                if let Source::Gearbox(b, extract) = channel.source
                    && b == block
                {
                    *value = extract(data);
                }
            }
            raw_blocks[index] = Some(hex(data));
        }
        let mut named = vec![None; self.names.len()];
        if !self.questions.is_empty() {
            let (module, question) = &self.questions[self.next_question % self.questions.len()];
            self.next_question += 1;
            if let Some(response) = pids::optional(adapter.request(module.address, &read(question)))? {
                let here = self.names.iter().map(|n| n.module == module.short && n.question == *question);
                for ((value, n), _) in named.iter_mut().zip(&self.names).zip(here).filter(|(_, here)| *here) {
                    *value = n.value(&response[question.len()..]);
                }
            }
        }
        Ok(Sample { seconds, values, raw_blocks, named, marked: false })
    }
}

fn engine_value(adapter: &mut Adapter, channel: usize) -> Result<Option<f64>, RequestError> {
    let Source::Engine(id) = CHANNELS[channel].source else { return Ok(None) };
    let Some(pid) = pids::find(id) else { return Ok(None) };
    Ok(pids::optional(pids::measure(adapter, pid))?.map(|m| m.value))
}

/// "41 0C hh ll 0D vv": los dos datos del mismo instante en un solo mensaje.
fn rpm_and_speed(response: &[u8]) -> Option<(f64, f64)> {
    match response {
        [0x41, 0x0C, high, low, 0x0D, speed, ..] => {
            Some((f64::from(u16::from_be_bytes([*high, *low])) / 4.0, f64::from(*speed)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_channels_point_to_the_right_column() {
        let column = |i: usize| CHANNELS[i].column;
        assert_eq!(
            [column(RPM), column(SPEED), column(RATIO), column(GEAR), column(LIMP)],
            ["rpm", "velocidad", "rpm_por_kmh", "tcm_marcha", "tcm_emergencia"]
        );
        assert_eq!([column(PEDAL), column(COOLANT), column(VOLTAGE)], ["pedal", "refrigerante", "voltaje"]);
    }

    #[test]
    fn every_engine_channel_has_a_translation() {
        for channel in CHANNELS {
            if let Source::Engine(id) = channel.source {
                assert!(pids::find(id).is_some(), "{}", channel.column);
            }
        }
    }

    #[test]
    fn short_or_empty_gearbox_blocks_give_no_value() {
        assert_eq!(wide(&[0x01], 0), None);
        assert_eq!(wide(&[0xFF, 0xFF], 0), None);
        assert_eq!(wide(&[0x01, 0x02], 0), Some(258.0));
    }
}
