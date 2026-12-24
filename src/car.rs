//! Which car it is: what goes in the drawing's title block and at the top of the report.

use crate::elm::AdapterInfo;
use crate::knowledge::Knowledge;
use crate::odometer;
use crate::vehicle::{Family, Generation, generation, model_year, version};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    Model,
    Year,
    Engine,
    Vin,
    Odometer,
    Adapter,
    Gateway,
    File,
}

impl Fact {
    pub const ALL: [Self; 8] = [
        Self::Model,
        Self::Year,
        Self::Engine,
        Self::Vin,
        Self::Odometer,
        Self::Adapter,
        Self::Gateway,
        Self::File,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Model => t!("Model", "Modelo"),
            Self::Year => t!("Year", "Año"),
            Self::Engine => t!("Engine", "Motor"),
            Self::Vin => t!("VIN", "Chasis"),
            Self::Odometer => t!("Odometer", "Odómetro"),
            Self::Adapter => t!("Adapter", "Adaptador"),
            Self::Gateway => "Security Gateway",
            Self::File => t!("Car file", "Archivo del auto"),
        }
    }
}

pub struct Car<'a> {
    pub family: Family,
    pub vin: Option<&'a str>,
    pub adapter: &'a AdapterInfo,
    pub odometer: Option<f64>,
    pub known: &'a Knowledge,
}

impl Car<'_> {
    /// `None` if unknown.
    pub fn get(&self, fact: Fact) -> Option<String> {
        let year = self.vin.and_then(model_year);
        match fact {
            Fact::Model => match (self.vin.and_then(version), self.family) {
                (Some(version), _) => Some(version.name.to_owned()),
                (None, Family::Other) => None,
                (None, family) => Some(family.name()),
            },
            Fact::Year => year.map(|y| y.to_string()),
            Fact::Engine if self.family != Family::Wrangler => None,
            Fact::Engine => self.vin.and_then(engine).map(str::to_owned),
            Fact::Vin => self.vin.map(str::to_owned),
            Fact::Odometer => self.odometer.map(odometer::text),
            // "ELM327 v2.3 / vLinker FS": the second one is its own name.
            Fact::Adapter => self.adapter.name.rsplit(" / ").next().map(str::to_owned),
            // It is a Chrysler filter: other makes do not have it.
            Fact::Gateway if self.family != Family::Wrangler => {
                let chrysler = ["Jeep", "Dodge", "Ram", "Chrysler", "Fiat", "Alfa Romeo"];
                match self.family.brand() {
                    Some(brand) if !chrysler.contains(&brand) => Some(t!("not applicable", "no aplica").to_owned()),
                    _ => None,
                }
            }
            Fact::Gateway => match self.vin.and_then(generation) {
                Some(Generation::Jl) => Some(t!("yes", "tiene").to_owned()),
                _ => year.map(gateway).map(str::to_owned),
            },
            Fact::File => Some(match self.known.questions.values().map(Vec::len).sum() {
                0 => t!("new", "nuevo").to_owned(),
                1 => t!("1 value", "1 dato").to_owned(),
                n => tf!("{n} values", "{n} datos"),
            }),
        }
    }
}

/// The engine, from the eighth character of the VIN. Only the three the JK came with, checked year by year
/// in NHTSA's decoder; in 2008 and 2009 it disagrees for the diesel, so in those years only the one that
/// matches is accepted.
pub fn engine(vin: &str) -> Option<&'static str> {
    match (vin.chars().nth(7)?, model_year(vin)?) {
        ('1', ..=2011) => Some(t!("3.8 petrol", "3.8 bencinero")),
        ('G', 2012..) => Some(t!("3.6 petrol", "3.6 bencinero")),
        ('5', 2007 | 2010..) | ('9', 2007..=2008) => Some(t!("2.8 diesel", "2.8 diésel")),
        _ => None,
    }
}

/// The filter Chrysler put between the connector and the control units, which stops third-party tools from
/// clearing codes. It arrived in 2018 with the next Wrangler, the JL.
fn gateway(year: u16) -> &'static str {
    if year < 2018 { t!("none", "no tiene") } else { t!("should not have one", "no debería tener") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chassis_number_says_which_engine() {
        // Made-up numbers.
        assert_eq!(engine("1C4BJWA50CL000000"), Some("2.8 diésel"));
        assert_eq!(engine("1C4BJWDG0CL000000"), Some("3.6 bencinero"));
        assert_eq!(engine("1J4BA5H10AL000000"), Some("3.8 bencinero"));
        // Letters from other cars, years that disagree, and garbage.
        for other in ["1C4BJWDT0CL000000", "1C4BJWD10CL000000", "1J4GA39508L000000", "S1MULAD0R00000000", "", "ñandú"] {
            assert_eq!(engine(other), None, "{other}");
        }
    }

    #[test]
    fn what_is_unknown_stays_unknown() {
        let adapter = AdapterInfo { name: "ELM327 v2.3 / vLinker FS".into(), voltage: None };
        let known = Knowledge::default();
        let blank = Car { family: Family::Other, vin: None, adapter: &adapter, odometer: None, known: &known };
        let told: Vec<_> = Fact::ALL.into_iter().filter(|f| blank.get(*f).is_some()).collect();
        assert_eq!(told, [Fact::Adapter, Fact::File]);
        assert_eq!(blank.get(Fact::Adapter).as_deref(), Some("vLinker FS"));
        let known_car = Car { family: Family::Wrangler, vin: Some("1C4BJWA50CL000000"), odometer: Some(148_213.4), ..blank };
        assert!(Fact::ALL.into_iter().all(|f| known_car.get(f).is_some()));
        assert_eq!(known_car.get(Fact::Model).as_deref(), Some("Wrangler Sport"));
        assert_eq!(known_car.get(Fact::Gateway).as_deref(), Some("no tiene"));
    }
}
