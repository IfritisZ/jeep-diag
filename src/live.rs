//! Live data: what is asked on each pass and how it is stored.

use crate::lang::Text;
use crate::elm::{Adapter, RequestError};
use crate::knowledge::Named;
use crate::pids;
use crate::request::hex;
use crate::vehicle::{self, Family, Module, PCM, TCM, read};

pub struct Channel {
    pub column: Text,
    pub label: Text,
    pub unit: &'static str,
    /// False if the meaning comes from another version of this gearbox (Mercedes) and has not been compared
    /// with this car yet.
    pub confirmed: bool,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    Engine(u8),
    Computed,
    /// Gearbox block and the function that extracts the value from its bytes.
    Gearbox(u8, fn(&[u8]) -> Option<f64>),
}

fn at(data: &[u8], offset: usize) -> Option<f64> {
    data.get(offset).map(|b| f64::from(*b))
}

/// Two bytes; all FF means "no data".
fn wide(data: &[u8], offset: usize) -> Option<f64> {
    let pair = data.get(offset..offset + 2)?;
    (pair != [0xFF, 0xFF]).then(|| f64::from(u16::from_be_bytes([pair[0], pair[1]])))
}

const fn engine(id: u8, column: Text, label: Text, unit: &'static str) -> Channel {
    Channel { column, label, unit, confirmed: true, source: Source::Engine(id) }
}

const fn gearbox(
    block: u8,
    column: Text,
    label: Text,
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

/// The order of the gearbox bytes comes from the public documentation of the original Mercedes NAG1
/// (Ultimate-NAG52 project).
pub const CHANNELS: &[Channel] = &[
    engine(0x0C, Text::same("rpm"), Text::new("Engine speed", "Revoluciones"), "RPM"),
    engine(0x0D, Text::new("speed", "velocidad"), Text::new("Speed", "Velocidad"), "km/h"),
    Channel {
        column: Text::new("rpm_per_kmh", "rpm_por_kmh"),
        label: Text::new("RPM per km/h", "RPM por cada km/h"),
        unit: "",
        confirmed: true,
        source: Source::Computed,
    },
    engine(0x49, Text::same("pedal"), Text::same("Pedal"), "%"),
    engine(0x04, Text::new("load", "carga"), Text::new("Engine load", "Carga del motor"), "%"),
    engine(0x05, Text::new("coolant", "refrigerante"), Text::new("Coolant", "Refrigerante"), "°C"),
    engine(0x0B, Text::new("intake", "admision"), Text::new("Intake pressure", "Presión de admisión"), "kPa"),
    engine(0x23, Text::new("rail", "riel"), Text::new("Rail pressure", "Presión del riel"), "bar"),
    engine(0x42, Text::new("voltage", "voltaje"), Text::new("Voltage", "Voltaje"), "V"),
    engine(0x5C, Text::new("engine_oil", "aceite_motor"), Text::new("Engine oil", "Aceite del motor"), "°C"),
    engine(0x62, Text::same("torque"), Text::new("Torque delivered", "Torque entregado"), "%"),
    gearbox(0x30, Text::new("tcm_gear", "tcm_marcha"), Text::new("Gear", "Marcha"), "", |d| at(d, 10).map(|g| f64::from(g as u8 & 0x0F))),
    gearbox(0x30, Text::new("tcm_requested_gear", "tcm_marcha_pedida"), Text::new("Requested gear", "Marcha pedida"), "", |d| at(d, 10).map(|g| f64::from(g as u8 >> 4))),
    gearbox(0x30, Text::new("tcm_limp_mode", "tcm_emergencia"), Text::new("Limp mode", "Modo de emergencia"), "", |d| at(d, 21).map(|f| f64::from(f as u8 >> 1 & 1))),
    gearbox(0x30, Text::new("tcm_raw_oil", "tcm_aceite_bruto"), Text::new("Oil temp. (unconverted)", "Temp. aceite (sin convertir)"), "", |d| at(d, 11)),
    gearbox(0x30, Text::new("tcm_converter_slip", "tcm_deslizamiento_convertidor"), Text::new("Converter slip", "Patinaje del convertidor"), "RPM", |d| wide(d, 0)),
    gearbox(0x30, Text::new("tcm_output", "tcm_salida"), Text::new("Output speed", "Giro de salida"), "RPM", |d| wide(d, 16)),
    gearbox(0x31, Text::same("tcm_n2"), Text::same("Sensor N2"), "RPM", |d| wide(d, 0)),
    gearbox(0x31, Text::same("tcm_n3"), Text::same("Sensor N3"), "RPM", |d| wide(d, 2)),
    gearbox(0x31, Text::new("tcm_input", "tcm_entrada"), Text::new("Input speed", "Giro de entrada"), "RPM", |d| wide(d, 4)),
    gearbox(0x31, Text::new("tcm_wheel_fl", "tcm_rueda_di"), Text::new("Front left wheel", "Rueda del. izq."), "", |d| wide(d, 8)),
    gearbox(0x31, Text::new("tcm_wheel_fr", "tcm_rueda_dd"), Text::new("Front right wheel", "Rueda del. der."), "", |d| wide(d, 10)),
    gearbox(0x31, Text::new("tcm_wheel_rl", "tcm_rueda_ti"), Text::new("Rear left wheel", "Rueda tras. izq."), "", |d| wide(d, 12)),
    gearbox(0x31, Text::new("tcm_wheel_rr", "tcm_rueda_td"), Text::new("Rear right wheel", "Rueda tras. der."), "", |d| wide(d, 14)),
    gearbox(0x33, Text::new("tcm_shift_pressure", "tcm_presion_cambio"), Text::new("Shift pressure", "Presión de cambio"), "", |d| wide(d, 2)),
    gearbox(0x33, Text::new("tcm_working_pressure", "tcm_presion_trabajo"), Text::new("Working pressure", "Presión de trabajo"), "", |d| wide(d, 4)),
];

pub const BLOCKS: [u8; 3] = [0x30, 0x31, 0x33];

/// Below this speed the RPM / km/h division says nothing useful.
const MIN_SPEED_FOR_RATIO: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub seconds: f64,
    pub values: Vec<Option<f64>>,
    /// The gearbox's uninterpreted bytes, so they can be worked out later.
    pub raw_blocks: [Option<String>; 3],
    /// The values the person named, in the order of [`Poller::names`].
    pub named: Vec<Option<f64>>,
    pub marked: bool,
}

impl Sample {
    pub fn get(&self, channel: usize) -> Option<f64> {
        self.values.get(channel).copied().flatten()
    }
}

/// What this car turned out to be able to return.
pub struct Poller {
    speed_with_rpm: bool,
    /// A value the running test needs on every pass.
    focus: Option<usize>,
    slow: Vec<usize>,
    next_slow: usize,
    blocks: Vec<usize>,
    names: Vec<Named>,
    /// The questions behind those names; one is asked per pass.
    questions: Vec<(&'static Module, Vec<u8>)>,
    next_question: usize,
}

impl Poller {
    /// Tries each value once and keeps the ones that answer.
    pub fn probe(adapter: &mut Adapter, focus: Option<usize>, names: &[Named]) -> Result<Self, RequestError> {
        let both = pids::optional(adapter.request(PCM.address, &read(&[0x01, 0x0C, 0x0D])))?;
        let speed_with_rpm = both.as_deref().and_then(rpm_and_speed).is_some();
        let supported = pids::supported(adapter, 0x01)?;
        let slow: Vec<usize> = (RATIO + 1..CHANNELS.len())
            .filter(|&i| matches!(CHANNELS[i].source, Source::Engine(id) if supported.contains(&id)))
            .collect();
        let mut blocks = Vec::new();
        // They belong to the NAG1 gearbox: in another one those questions mean nothing.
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
                // One that does not answer would slow down the whole recording.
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

    /// One pass: RPM and speed always together, one slow value, and the gearbox.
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

/// "41 0C hh ll 0D vv": both values from the same instant in a single message.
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
