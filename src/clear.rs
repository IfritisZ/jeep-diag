//! Clearing codes: along with the options in [`crate::settings`], all this app changes in the car.
//!
//! One control unit is cleared at a time, with the car stopped and the engine off, and it is always read
//! again: what counts is how it ended up, not the control unit saying yes.

use std::time::Duration;

use crate::dtc::{Dtc, Reading};
use crate::elm::{Adapter, RequestError};
use crate::pids;
use crate::request::ClearOrder;
use crate::vehicle::{self, MODULES, Module, ModuleReport, Outcome, PCM, read};

/// The airbags are never touched, nor are the control units the app does not know well: outside the
/// Wrangler, only the engine and the gearbox, the ones the standard defines.
pub fn is_allowed(module: &Module) -> bool {
    !module.is_airbag() && MODULES.iter().any(|m| m == module)
}

/// Key ON and engine off. If the engine does not confirm it, it is not assumed.
pub fn engine_is_off(adapter: &mut Adapter) -> Result<bool, RequestError> {
    let mut ask = |id| pids::optional(adapter.request(PCM.address, &read(&[0x01, id])));
    let (rpm, speed) = (ask(0x0C)?, ask(0x0D)?);
    Ok(matches!(rpm.as_deref(), Some([_, _, 0, 0, ..])) && matches!(speed.as_deref(), Some([_, _, 0, ..])))
}

/// Each control unit is cleared in the same protocol it gave its codes in. The engine always starts with the
/// standard command, which is the one that turns off the check engine light.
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

/// Permanent codes cannot be cleared: they go away by themselves once the engine verifies the repair.
fn is_permanent(code: &Dtc) -> bool {
    code.states.iter().all(|s| s.en == "permanent")
}

pub struct Cleared {
    pub before: usize,
    pub after: ModuleReport,
    accepted: bool,
    refused: Option<RequestError>,
}

/// Clears and reads again. `None` if the engine does not confirm it is off; in that case the command is not
/// sent.
pub fn clear(adapter: &mut Adapter, before: &ModuleReport) -> Result<Option<Cleared>, RequestError> {
    let module = before.module;
    assert!(is_allowed(module), "{} cannot be cleared", module.short);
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
        // A pause so it can save it to its memory.
        std::thread::sleep(Duration::from_millis(700));
        result.after = vehicle::scan(adapter, module)?;
    }
    Ok(Some(result))
}

impl Cleared {
    /// Did it end up clean?
    pub fn is_clean(&self) -> bool {
        self.after.outcome == Outcome::Read && self.after.codes.is_empty()
    }

    pub fn text(&self) -> String {
        let left: Vec<String> = self.after.codes.iter().map(Dtc::display_code).collect();
        let one = left.len() == 1;
        let left = left.join(", ");
        if self.after.outcome != Outcome::Read {
            return t!("I sent the clear command, but then could not read its codes. Read it again to see how it ended up.", "Mandé borrar, pero después no pude leer sus códigos. Vuelve a leerlo para saber cómo quedó.").into();
        }
        if self.is_clean() {
            return match self.before {
                0 => t!("It had no stored codes.", "No tenía códigos guardados.").into(),
                1 => t!("1 code was cleared.", "Se borró 1 código.").into(),
                n => tf!("{n} codes were cleared.", "Se borraron {n} códigos."),
            };
        }
        if let (false, Some(why)) = (self.accepted, &self.refused) {
            return tf!("The control unit refused to clear: {why}. It still has {left}.", "El computador no aceptó borrar: {why}. Sigue con {left}.");
        }
        if self.after.codes.iter().all(is_permanent) {
            return tf!("{left} remains as permanent. It cannot be cleared: it goes away by itself once the engine verifies the fault is gone.", "Queda como permanente: {left}. Eso no se puede borrar: se va solo cuando el motor comprueba que la falla ya no está.");
        }
        if one {
            tf!("The control unit accepted, but {left} is still there. Most likely that fault is present right now: it has to be repaired first.", "El computador aceptó, pero sigue {left}. Lo normal es que esa falla esté presente ahora: primero hay que repararla.")
        } else {
            tf!("The control unit accepted, but {left} are still there. Most likely those faults are present right now: they have to be repaired first.", "El computador aceptó, pero siguen {left}. Lo normal es que esas fallas estén presentes ahora: primero hay que repararlas.")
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
