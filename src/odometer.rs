//! The odometer. The OBD standard only includes it in recent cars and the manufacturer does not publish
//! where it is stored. It is found backwards: the person says what the dashboard shows, and that number is
//! searched for in the data the control units return.

use crate::lang;
use crate::elm::{Adapter, RequestError};
use crate::explore::Finding;
use crate::knowledge::{Knowledge, Named};
use crate::pids;
use crate::vehicle::{self, Family, Module, PCM, read};

/// This is the name it is saved under among the car's data, in any language: it is part of the file.
pub const NAME: &str = "Odómetro";
/// With fewer digits it would turn up anywhere by chance.
pub const LEAST: u32 = 1_000;
pub const MOST: u32 = 1_500_000;

/// Where to look first.
const FIRST: [&str; 6] = ["CCN", "TIPM", "IC", "FBCM", "PCM", "ABS"];

/// Units it could be stored in, converted to kilometres.
const SCALES: [f64; 5] = [1.0, 0.1, 0.125, 1.609_344, 0.160_934_4];

/// The control units in the order they are worth checking.
pub fn places(family: Family) -> Vec<&'static Module> {
    let mut modules: Vec<_> = family.modules().iter().filter(|m| crate::explore::is_allowed(m)).collect();
    modules.sort_by_key(|m| FIRST.iter().position(|f| *f == m.short).unwrap_or(if m.name.es.starts_with("Tablero") { 0 } else { FIRST.len() }));
    modules
}

/// What the person typed: accepts dots, commas, spaces and "km".
pub fn typed(text: &str) -> Option<u32> {
    let whole = text.trim().trim_end_matches("km").trim_end();
    // A mark before the last three digits separates thousands. Before one or two, it is the decimals of the
    // dashboard, which do not count.
    let whole = match whole.rfind(['.', ',']) {
        Some(mark) if (1..=2).contains(&(whole.len() - mark - 1)) => &whole[..mark],
        _ => whole,
    };
    let plain = whole.chars().all(|c| c.is_ascii_digit() || ".,  ".contains(c));
    let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|km| plain && (LEAST..=MOST).contains(km))
}

/// Where that number is, if it is there. In three or four bytes: with two there would be too many
/// coincidences.
pub fn locate(km: u32, module: &Module, findings: &[Finding]) -> Option<Named> {
    let shown = f64::from(km);
    for factor in SCALES {
        for length in [3, 4] {
            for finding in findings {
                for offset in 0..(finding.data.len() + 1).saturating_sub(length) {
                    let named = Named {
                        module: module.short.to_owned(),
                        question: finding.question.clone(),
                        offset,
                        length,
                        factor,
                        add: 0.0,
                        unit: "km".to_owned(),
                        name: NAME.to_owned(),
                    };
                    // The dashboard cuts off the decimals, and may have moved on by one in the meantime.
                    if named.value(&finding.data).is_some_and(|v| v >= shown - 1.0 && v < shown + 2.0) {
                        return Some(named);
                    }
                }
            }
        }
    }
    None
}

/// Reads it from wherever it was found before, from the standard if the engine has it, or from where the
/// library says.
pub fn read_from(adapter: &mut Adapter, known: &Knowledge, year: Option<u16>) -> Result<Option<f64>, RequestError> {
    for named in known.names.iter().filter(|n| n.name.trim().eq_ignore_ascii_case(NAME)) {
        let Some(module) = vehicle::find(&named.module) else { continue };
        let response = pids::optional(adapter.request(module.address, &read(&named.question)))?;
        if let Some(value) = response.and_then(|r| named.value(r.get(named.question.len()..)?)) {
            return Ok(Some(value));
        }
    }
    if let Some(pid) = pids::find(0xA6) {
        let response = pids::optional(adapter.request(PCM.address, &read(&[0x01, pid.id])))?;
        if let Some(value) = response.and_then(|r| pid.value(r.get(2..)?)) {
            return Ok(Some(value));
        }
    }
    vehicle::library_odometer(adapter, year)
}

/// 148213.4 → "148,213 km", or "148.213 km" in Spanish.
pub fn text(km: f64) -> String {
    lang::thousands(km.max(0.0) as u32) + " km"
}

/// What to call a value the person or the app named: the odometer, in the language in use.
pub fn display(name: &str) -> &str {
    if name == NAME { t!("Odometer", "Odómetro") } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(km: u32, data: &[u8]) -> Option<(usize, usize, f64)> {
        let finding = Finding { question: vec![0x21, 0x05], data: data.to_vec() };
        locate(km, places(Family::Wrangler)[0], &[finding]).map(|n| (n.offset, n.length, n.factor))
    }

    #[test]
    fn the_number_on_the_dash_is_found_in_the_usual_units() {
        // 148,213 km: in kilometres, in tenths, and in miles (92,095).
        assert_eq!(found(148_213, &[9, 0x02, 0x42, 0xF5, 7]), Some((1, 3, 1.0)));
        assert_eq!(found(148_213, &[0x16, 0x9D, 0x96]), Some((0, 3, 0.1)));
        assert_eq!(found(148_213, &[0, 0, 0x01, 0x67, 0xBF]), Some((2, 3, 1.609_344)));
        assert_eq!(found(148_213, &[0x02, 0x42]), None);
        assert_eq!(found(148_213, &[]), None);
        assert_eq!(found(148_213, &[0x02, 0x43, 0x10]), None, "27 km off is already another number");
    }

    #[test]
    fn what_the_person_types() {
        for good in ["148213", " 148.213 ", "148.213 km", "148 213", "148.213,4", "148,213", "148,213.4 km"] {
            assert_eq!(typed(good), Some(148_213), "{good}");
        }
        for bad in ["", "999", "abc", "-148213", "14a213", "99999999999999"] {
            assert_eq!(typed(bad), None, "{bad}");
        }
    }

    #[test]
    fn thousands_are_separated() {
        assert_eq!(text(148_213.9), "148.213 km");
        assert_eq!(text(999.0), "999 km");
        assert_eq!(text(1_000_000.0), "1.000.000 km");
    }

    #[test]
    fn the_dash_goes_first_and_the_airbags_never() {
        let order: Vec<_> = places(Family::Wrangler).iter().map(|m| m.short).collect();
        assert_eq!(order[..4], ["CCN", "TIPM", "PCM", "ABS"]);
        assert!(!order.contains(&"ORC"));
        assert_eq!(order.len(), vehicle::MODULES.len() - 1);
    }
}
