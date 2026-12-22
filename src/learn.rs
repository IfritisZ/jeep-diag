//! Opciones que la app aprende mirando el auto antes y después de cambiarlas.
//!
//! El fabricante no publica qué dato guarda cada opción. Pero si se cambia una sola cosa (en
//! el menú del tablero o con otro programa) y en el computador se mueve un solo dato, ese dato
//! es la opción. Desde ahí la app puede ir de un valor al otro, y a ninguno más: nunca escribe
//! un valor que ese auto no haya tenido.
//!
//! Lo que no se aprende: airbags, llave, motor, caja y frenos; nada que tenga el odómetro; y
//! los bits de la llave en la central.

use crate::elm::{Adapter, RequestError};
use crate::explore::{self, Answer, Finding};
use crate::odometer;
use crate::settings::Edit;
use crate::vehicle::{self, Module};

/// Los que hablan KWP y guardan gustos, no seguridad.
pub fn is_allowed(module: &Module) -> bool {
    ["TIPM", "CCN", "RADIO"].contains(&module.short)
}

/// Una opción con los dos valores que se le vieron.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Learned {
    pub module: String,
    /// El bloque: se lee con `21` y se escribe con `3B`.
    pub block: u8,
    pub length: usize,
    pub byte: usize,
    pub before: u8,
    pub after: u8,
    pub name: String,
}

impl Learned {
    /// Revisa también lo que venga del archivo, que cualquiera puede editar.
    pub fn is_valid(&self) -> bool {
        let known = vehicle::find(&self.module).is_some_and(is_allowed);
        // En la central, 0B/0: control remoto e inmovilizador.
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
            // Si ahora tiene un tercer valor, algo cambió por otro lado y no se toca.
            expected: Some(if on { self.before } else { self.after }),
        })
    }

    pub fn same_place(&self, other: &Self) -> bool {
        (&self.module, self.block, self.byte) == (&other.module, other.block, other.byte)
    }
}

/// Relee estos datos y deja solo los que no se mueven solos.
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

/// Qué se puede aprender de una foto y lo que hay ahora, y qué cambió pero no sirve.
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
                (true, _) => "tiene el odómetro, no se toca".to_owned(),
                (_, 1) => "es de la llave, no se toca".to_owned(),
                (_, n) => format!("cambiaron {n} datos a la vez"),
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
        // 148.213 km en el bloque 5.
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
        assert!(!option("TIPM", 0x0B, 0x3E, 0x3A).is_valid(), "control remoto");
        assert!(!option("TIPM", 0x0B, 0x3E, 0x36).is_valid(), "inmovilizador");
        for module in ["ORC", "WCM", "ABS", "TCM", "PCM", "ESM", "nada"] {
            assert!(option(module, 3, 1, 2).edit(true).is_none(), "{module}");
        }
    }
}
