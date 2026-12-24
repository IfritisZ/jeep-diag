//! Borrar códigos: lo único que esta app cambia en el auto.
//!
//! Se borra un computador a la vez, con el auto detenido y el motor apagado, y siempre
//! se vuelve a leer: lo que vale es cómo quedó, no que el computador diga que sí.

use std::time::Duration;

use crate::dtc::{Dtc, Reading};
use crate::elm::{Adapter, RequestError};
use crate::pids;
use crate::request::ClearOrder;
use crate::vehicle::{self, MODULES, Module, ModuleReport, Outcome, PCM, read};

/// Los airbags no se tocan, ni tampoco los computadores que la app no conoce bien: fuera del
/// Wrangler, solo el motor y la caja, que son los que define la norma.
pub fn is_allowed(module: &Module) -> bool {
    !module.is_airbag() && MODULES.iter().any(|m| m == module)
}

/// Llave en ON y motor apagado. Si el motor no lo confirma, no se da por hecho.
pub fn engine_is_off(adapter: &mut Adapter) -> Result<bool, RequestError> {
    let mut ask = |id| pids::optional(adapter.request(PCM.address, &read(&[0x01, id])));
    let (rpm, speed) = (ask(0x0C)?, ask(0x0D)?);
    Ok(matches!(rpm.as_deref(), Some([_, _, 0, 0, ..])) && matches!(speed.as_deref(), Some([_, _, 0, ..])))
}

/// Cada computador se borra en el mismo idioma en que entregó sus códigos. El motor
/// parte siempre por la orden de la norma, que es la que apaga el check engine.
fn orders(report: &ModuleReport) -> Vec<ClearOrder> {
    let spoke = |reading| report.codes.iter().any(|c| c.readings.contains(&reading));
    let (kwp, uds) = (spoke(Reading::Kwp), spoke(Reading::Uds));
    let obd = spoke(Reading::ObdStored) || spoke(Reading::ObdPending);
    let candidates = [
        (report.module == PCM || (obd && !kwp && !uds), ClearOrder::Obd),
        (kwp, ClearOrder::Kwp),
        (uds, ClearOrder::Uds),
    ];
    candidates.into_iter().filter(|(applies, _)| *applies).map(|(_, order)| order).collect()
}

/// Los permanentes no se pueden borrar: se van solos cuando el motor comprueba el arreglo.
fn is_permanent(code: &Dtc) -> bool {
    code.states.iter().all(|s| *s == "permanente")
}

pub struct Cleared {
    pub before: usize,
    pub after: ModuleReport,
    accepted: bool,
    refused: Option<RequestError>,
}

/// Borra y vuelve a leer. `None` si el motor no confirma que está apagado; en ese caso
/// no se envía la orden.
pub fn clear(adapter: &mut Adapter, before: &ModuleReport) -> Result<Option<Cleared>, RequestError> {
    let module = before.module;
    assert!(is_allowed(module), "{} no se puede borrar", module.short);
    let mut result = Cleared { before: before.codes.len(), after: before.clone(), accepted: false, refused: None };
    for (i, order) in orders(before).into_iter().enumerate() {
        if i > 0 && result.after.codes.iter().all(is_permanent) {
            break;
        }
        if !engine_is_off(adapter)? {
            return Ok(None);
        }
        match adapter.clear(module.address, order) {
            Ok(()) => result.accepted = true,
            Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => return Err(e),
            Err(e) => result.refused = Some(e),
        }
        // Un respiro para que lo guarde en su memoria.
        std::thread::sleep(Duration::from_millis(700));
        result.after = vehicle::scan(adapter, module)?;
    }
    Ok(Some(result))
}

impl Cleared {
    /// ¿Quedó limpio?
    pub fn is_clean(&self) -> bool {
        self.after.outcome == Outcome::Read && self.after.codes.is_empty()
    }

    pub fn text(&self) -> String {
        let left: Vec<String> = self.after.codes.iter().map(Dtc::display_code).collect();
        let one = left.len() == 1;
        let left = left.join(", ");
        if self.after.outcome != Outcome::Read {
            return "Mandé borrar, pero después no pude leer sus códigos. Vuelve a leerlo para saber cómo quedó.".into();
        }
        if self.is_clean() {
            return match self.before {
                0 => "No tenía códigos guardados.".into(),
                1 => "Se borró 1 código.".into(),
                n => format!("Se borraron {n} códigos."),
            };
        }
        if let (false, Some(why)) = (self.accepted, &self.refused) {
            return format!("El computador no aceptó borrar: {why}. Sigue con {left}.");
        }
        if self.after.codes.iter().all(is_permanent) {
            return format!("Queda como permanente: {left}. Eso no se puede borrar: se va solo cuando el motor comprueba que la falla ya no está.");
        }
        if one {
            format!("El computador aceptó, pero sigue {left}. Lo normal es que esa falla esté presente ahora: primero hay que repararla.")
        } else {
            format!("El computador aceptó, pero siguen {left}. Lo normal es que esas fallas estén presentes ahora: primero hay que repararlas.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airbags_and_unknown_computers_are_never_cleared() {
        let excluded: Vec<_> = MODULES.iter().filter(|m| !is_allowed(m)).map(|m| m.short).collect();
        assert_eq!(excluded, ["ORC"]);
        assert!(!crate::library::brands().flat_map(|b| crate::library::find(b, "").unwrap().modules()).any(|m| is_allowed(m) && m != PCM && m != crate::vehicle::TCM));
    }
}
