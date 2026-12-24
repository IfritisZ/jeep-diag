//! Options the app learns by looking at the car before and after they are changed.
//!
//! The manufacturer does not publish which value stores each option. But if a single thing is changed (in
//! the dashboard menu or with another program) and a single value moves in the control unit, that value is
//! the option. From then on the app can go from one value to the other, and to no other: it never writes a
//! value that car has not had.
//!
//! What is not learned: airbags, key, engine, gearbox and brakes; anything that contains the odometer; and
//! the key's bits in the TIPM.

use crate::elm::{Adapter, RequestError};
use crate::explore::{self, Answer, Finding};
use crate::odometer;
use crate::settings::Edit;
use crate::vehicle::{self, Module};

/// The ones that speak KWP and store preferences, not safety.
pub fn is_allowed(module: &Module) -> bool {
    ["TIPM", "CCN", "RADIO"].contains(&module.short)
}

/// An option with the two values it was seen with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Learned {
    pub module: String,
    /// The block: it is read with `21` and written with `3B`.
    pub block: u8,
    pub length: usize,
    pub byte: usize,
    pub before: u8,
    pub after: u8,
    pub name: String,
}

impl Learned {
    /// It also checks what comes from the file, which anyone can edit.
    pub fn is_valid(&self) -> bool {
        let known = vehicle::find(&self.module).is_some_and(is_allowed);
        // In the TIPM, 0B/0: remote control and immobiliser.
        let key = self.module == "TIPM" && self.block == 0x0B && self.byte == 0 && (self.before ^ self.after) & 0x0C != 0;
        known && !key && self.block != 0 && self.byte < self.length && self.length <= 64 && self.before != self.after
    }

    pub fn edit(&self, on: bool) -> Option<Edit> {
        let module = vehicle::find(&self.module).filter(|_| self.is_valid())?;
        Some(Edit {
            module,
            block: self.block,
            length: self.length,
            byte: self.byte,
            mask: 0xFF,
            value: if on { self.after } else { self.before },
            // If it now has a third value, something changed some other way and it is left alone.
            expected: Some(if on { self.before } else { self.after }),
        })
    }

    pub fn same_place(&self, other: &Self) -> bool {
        (&self.module, self.block, self.byte) == (&other.module, other.block, other.byte)
    }
}

/// Reads these values again and keeps only those that do not move by themselves.
pub fn steady(
    adapter: &mut Adapter,
    module: &Module,
    findings: Vec<Finding>,
    mut go_on: impl FnMut(usize) -> bool,
) -> Result<Option<Vec<Finding>>, RequestError> {
    let mut kept = Vec::new();
    for (i, finding) in findings.into_iter().filter(|f| matches!(f.question[..], [0x21, _])).enumerate() {
        if !go_on(i) {
            return Ok(None);
        }
        if explore::ask(adapter, module, &finding.question)? == Answer::Data(finding.data.clone()) {
            kept.push(finding);
        }
    }
    Ok(Some(kept))
}

/// What can be learned from a snapshot and what is there now, and what changed but is not usable.
pub fn compare(module: &Module, km: f64, photo: &[Finding], now: &[Finding]) -> (Vec<Learned>, Vec<String>) {
    let (mut found, mut other) = (Vec::new(), Vec::new());
    for new in now {
        let Some(old) = photo.iter().find(|f| f.question == new.question).filter(|f| f.data != new.data) else { continue };
        let places: Vec<usize> = (0..new.data.len().min(old.data.len())).filter(|i| old.data[*i] != new.data[*i]).collect();
        let odometer = [old, new].iter().any(|f| odometer::locate(km as u32, module, std::slice::from_ref(*f)).is_some());
        let candidate = match places[..] {
            [byte] if old.data.len() == new.data.len() && !odometer => Some(Learned {
                module: module.short.to_owned(),
                block: new.question[1],
                length: new.data.len(),
                byte,
                before: old.data[byte],
                after: new.data[byte],
                name: String::new(),
            }),
            _ => None,
        };
        match candidate.filter(Learned::is_valid) {
            Some(learned) => found.push(learned),
            None => other.push(format!("{}: {}", new.label(), match (odometer, places.len()) {
                (true, _) => t!("contains the odometer, not touched", "tiene el odómetro, no se toca").to_owned(),
                (_, 1) => t!("belongs to the key, not touched", "es de la llave, no se toca").to_owned(),
                (_, n) => tf!("{n} values changed at once", "cambiaron {n} datos a la vez"),
            })),
        }
    }
    (found, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(block: u8, data: &[u8]) -> Finding {
        Finding { question: vec![0x21, block], data: data.to_vec() }
    }

    #[test]
    fn one_changed_byte_is_an_option_and_the_rest_is_not() {
        let cluster = vehicle::find("CCN").unwrap();
        // 148,213 km in block 5.
        let photo = [finding(1, &[1, 2, 3]), finding(2, &[7, 7]), finding(5, &[0x02, 0x42, 0xF5, 9]), finding(6, &[4])];
        let now = [finding(1, &[1, 9, 3]), finding(2, &[8, 8]), finding(5, &[0x02, 0x42, 0xF5, 8]), finding(6, &[4])];
        let (found, other) = compare(cluster, 148_213.0, &photo, &now);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].block, found[0].byte, found[0].before, found[0].after), (1, 1, 2, 9));
        assert_eq!(other.len(), 2);
        assert!(other[1].contains("odómetro"), "{other:?}");
    }

    #[test]
    fn keys_and_safety_are_never_learned() {
        let option = |module: &str, block, before, after| Learned {
            module: module.into(), block, length: 14, byte: 0, before, after, name: "x".into(),
        };
        assert!(option("CCN", 3, 1, 2).is_valid());
        assert!(option("TIPM", 0x0B, 0x3E, 0x3F).is_valid());
        assert!(!option("TIPM", 0x0B, 0x3E, 0x3A).is_valid(), "remote control");
        assert!(!option("TIPM", 0x0B, 0x3E, 0x36).is_valid(), "inmovilizador");
        for module in ["ORC", "WCM", "ABS", "TCM", "PCM", "ESM", "nada"] {
            assert!(option(module, 3, 1, 2).edit(true).is_none(), "{module}");
        }
    }
}
