//! Which software the gearbox has, and whether Chrysler published a newer one.
//!
//! The current software numbers are not public, but the service bulletins are, and they are dated. That is
//! why dates are compared. When that is not enough to know, it says so.

use crate::lang::Text;
use chrono::{Datelike, Local, NaiveDate, Weekday};

use crate::vehicle::{Identification, ModuleReport};

/// A Chrysler bulletin that calls for reprogramming the Wrangler JK's W5A580 gearbox.
#[derive(Debug, PartialEq, Eq)]
pub struct Bulletin {
    first_year: u16,
    last_year: u16,
    pub number: &'static str,
    pub date: NaiveDate,
    /// The previous update: software from before this date cannot be the latest.
    previous: NaiveDate,
    pub fixes: Text,
}

const fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// Published by NHTSA: static.nhtsa.gov/odi/tsbs. Checked in December 2026.
static BULLETINS: [Bulletin; 3] = [
    // MC-10139799; the previous one is 21-005-13.
    Bulletin {
        first_year: 2012,
        last_year: 2012,
        number: "21-033-14",
        date: date(2014, 10, 22),
        previous: date(2013, 5, 17),
        fixes: Text::new("Fixes a P0730 that is set for no reason. On the 2.8 diesel, also gears that stick when setting off and vibration when accelerating.", "Corrige un P0730 que se marca sin motivo. En el 2.8 diésel, también marchas que se quedan pegadas al partir y vibración al acelerar."),
    },
    // SB-10058533; the previous one is 21-014-14.
    Bulletin {
        first_year: 2013,
        last_year: 2013,
        number: "21-035-15",
        date: date(2015, 5, 27),
        previous: date(2014, 4, 16),
        fixes: Text::new("Fixes erratic shifts uphill, when towing or in low range.", "Corrige cambios erráticos en subidas, con remolque o con la baja puesta."),
    },
    // MC-10150549; the previous one is 21-023-14.
    Bulletin {
        first_year: 2014,
        last_year: 2015,
        number: "21-026-15",
        date: date(2015, 4, 21),
        previous: date(2014, 7, 18),
        fixes: Text::new("Fixes slow shifts uphill or in low range, and vibration when accelerating.", "Corrige cambios lentos en subidas o con la baja puesta, y vibración al acelerar."),
    },
];

fn bulletin(year: u16) -> Option<&'static Bulletin> {
    BULLETINS.iter().find(|b| (b.first_year..=b.last_year).contains(&year))
}

fn bcd(byte: u8) -> Option<u32> {
    let (tens, units) = (byte >> 4, byte & 0x0F);
    (tens < 10 && units < 10).then(|| u32::from(tens * 10 + units))
}

/// A date that can be true: neither before the JK nor in the future.
fn plausible(date: NaiveDate) -> Option<NaiveDate> {
    (date.year() >= 2005 && date <= Local::now().date_naive()).then_some(date)
}

fn day(year: u8, month: u8, day: u8) -> Option<NaiveDate> {
    plausible(NaiveDate::from_ymd_opt(2000 + bcd(year)? as i32, bcd(month)?, bcd(day)?)?)
}

fn week(year: u8, week: u8) -> Option<NaiveDate> {
    plausible(NaiveDate::from_isoywd_opt(2000 + bcd(year)? as i32, bcd(week)?, Weekday::Mon)?)
}

fn version(bytes: &[u8]) -> Option<String> {
    let parts: Option<Vec<_>> = bytes.iter().map(|b| bcd(*b).map(|n| format!("{n:02}"))).collect();
    parts.map(|p| p.join("."))
}

fn number(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?.trim_matches(['\0', ' ']);
    (text.len() >= 6 && text.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| text.to_owned())
}

/// What an identification answer says.
#[derive(Default)]
struct Facts {
    number: Option<String>,
    version: Option<String>,
    written: Option<NaiveDate>,
    built: Option<NaiveDate>,
    loaded: Option<NaiveDate>,
}

/// Daimler format (KWP, `1A`), taken from the public ecu_diagnostics project, and dates from the UDS
/// standard. If the length does not match, it is not interpreted.
fn decode(question: &[u8], d: &[u8]) -> Facts {
    let mut facts = Facts::default();
    match question {
        [0x1A, 0x86] if d.len() == 16 => {
            facts.written = week(d[8], d[7]);
            facts.built = day(d[13], d[14], d[15]);
        }
        [0x1A, 0x87] if d.len() == 20 => {
            facts.version = version(&d[7..10]);
            facts.number = number(&d[10..]);
        }
        [0x1A, 0x9A] if d.len() >= 10 && (d.len() - 2).is_multiple_of(8) => {
            facts.loaded = d[2..].chunks(8).filter_map(|b| day(b[1], b[2], b[3])).max();
        }
        [0x1A, 0x9C] if d.len() >= 19 && (d.len() - 2).is_multiple_of(17) => {
            facts.version = version(&d[6..9]);
            facts.number = number(&d[9..19]);
        }
        [0x22, 0xF1, which @ (0x99 | 0x8B)] => {
            let date = match d {
                [0x20, y, m, dd] | [y, m, dd] => day(*y, *m, *dd),
                _ => None,
            };
            *if *which == 0x99 { &mut facts.loaded } else { &mut facts.built } = date;
        }
        _ => {}
    }
    facts
}

pub fn short_date(date: NaiveDate) -> String {
    crate::lang::date(date)
}

/// The answer in words, if it is understood.
pub fn explain(question: &[u8], data: &[u8]) -> Option<String> {
    let f = decode(question, data);
    let parts = [
        f.number,
        f.version.map(|v| tf!("Version {v}", "Versión {v}")),
        f.written.map(|d| tf!("Software from the week of {}", "Programa de la semana del {}", short_date(d))),
        f.built.map(|d| tf!("Made on {}", "Fabricado el {}", short_date(d))),
        f.loaded.map(|d| tf!("Loaded on {}", "Cargado el {}", short_date(d))),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The software a control unit has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub number: Option<String>,
    pub part: Option<String>,
    pub version: Option<String>,
    /// The week the manufacturer finished it.
    pub written: Option<NaiveDate>,
    /// The last time someone loaded it into the control unit.
    pub loaded: Option<NaiveDate>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Outdated(&'static Bulletin),
    UpToDate(&'static Bulletin),
    Unknown(Option<&'static Bulletin>),
}

impl Program {
    pub fn of(report: &ModuleReport) -> Self {
        let answer = |question: &[u8]| report.identification.iter().find(|i| i.question == question);
        let facts = |question: &[u8]| answer(question).map(|i| decode(question, &i.data)).unwrap_or_default();
        let text = |question: &[u8]| answer(question).and_then(|i: &Identification| i.text.clone());
        let (own, block) = (facts(&[0x1A, 0x87]), facts(&[0x1A, 0x9C]));
        Self {
            number: block.number.or_else(|| text(&[0x22, 0xF1, 0x88])).or_else(|| text(&[0x09, 0x04])),
            part: own.number.or_else(|| text(&[0x22, 0xF1, 0x87])),
            version: block.version.or(own.version).or_else(|| text(&[0x22, 0xF1, 0x89])),
            written: facts(&[0x1A, 0x86]).written,
            loaded: facts(&[0x1A, 0x9A]).loaded.max(facts(&[0x22, 0xF1, 0x99]).loaded),
        }
    }

    pub fn verdict(&self, year: Option<u16>) -> Verdict {
        let Some(last) = year.and_then(bulletin) else { return Verdict::Unknown(None) };
        let too_old = self.written.is_some_and(|d| d < last.previous) || self.loaded.is_some_and(|d| d < last.date);
        if too_old {
            Verdict::Outdated(last)
        } else if self.written.or(self.loaded).is_some() {
            Verdict::UpToDate(last)
        } else {
            Verdict::Unknown(Some(last))
        }
    }

    /// What is known about the software, for display.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let rows = [
            (t!("Software number", "Número de programa"), self.number.clone()),
            (t!("Part number", "Número de pieza"), self.part.clone()),
            (t!("Version", "Versión"), self.version.clone()),
            (t!("Made in the week of", "Hecho en la semana del"), self.written.map(short_date)),
            (t!("Loaded on", "Cargado el"), self.loaded.map(short_date)),
        ];
        rows.into_iter().filter_map(|(label, value)| Some((label, value?))).collect()
    }
}

impl Verdict {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Outdated(_) => t!("There is newer software", "Hay un programa más nuevo"),
            Self::UpToDate(_) => t!("Seems up to date", "Parece estar al día"),
            Self::Unknown(_) => t!("Unknown whether it is up to date", "No se sabe si está al día"),
        }
    }

    pub fn text(&self, year: Option<u16>) -> String {
        let published = |b: &Bulletin| tf!("Chrysler bulletin {}, from {}", "boletín {} de Chrysler, del {}", b.number, short_date(b.date));
        match (self, year) {
            (Self::Outdated(b), _) => tf!("Going by the date, yours is older than the latest: {}. {}", "Por la fecha, el tuyo es anterior al último: {}. {}", published(b), b.fixes),
            (Self::UpToDate(b), _) => {
                tf!("Going by the date, it already has the latest one I know: {}. To confirm it, the number has to be compared.", "Por la fecha, ya trae el último que conozco: {}. Para confirmarlo hay que comparar el número.", published(b))
            }
            (Self::Unknown(Some(b)), _) => {
                tf!("The gearbox did not give its software date. The latest one I know is {}. {}", "La caja no entregó la fecha de su programa. El último que conozco es el {}. {}", published(b), b.fixes)
            }
            (Self::Unknown(None), None) => t!("Could not read the VIN, and without the year I do not know which bulletin applies.", "No pude leer el chasis, y sin el año no sé qué boletín le toca.").into(),
            (Self::Unknown(None), Some(year)) => tf!("I know no gearbox software bulletins for a {year}.", "No conozco boletines del programa de la caja para un {year}."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(written: Option<NaiveDate>, loaded: Option<NaiveDate>) -> Program {
        Program { written, loaded, ..Program::default() }
    }

    #[test]
    fn a_program_is_judged_by_its_dates() {
        let judge = |written, loaded| program(written, loaded).verdict(Some(2012));
        assert!(matches!(judge(None, Some(date(2012, 3, 15))), Verdict::Outdated(b) if b.number == "21-033-14"));
        assert!(matches!(judge(Some(date(2012, 2, 13)), None), Verdict::Outdated(_)));
        // Loaded recently, but the software is old.
        assert!(matches!(judge(Some(date(2012, 2, 13)), Some(date(2020, 1, 1))), Verdict::Outdated(_)));
        // With the 2013 update, the 2014 one is missing.
        assert!(matches!(judge(Some(date(2013, 3, 4)), Some(date(2013, 8, 1))), Verdict::Outdated(_)));
        assert!(matches!(judge(Some(date(2014, 8, 4)), Some(date(2015, 1, 9))), Verdict::UpToDate(_)));
    }

    #[test]
    fn without_evidence_it_does_not_guess() {
        assert!(matches!(program(None, None).verdict(Some(2012)), Verdict::Unknown(Some(_))));
        assert_eq!(program(None, Some(date(2012, 3, 15))).verdict(None), Verdict::Unknown(None));
        assert_eq!(program(None, Some(date(2010, 3, 15))).verdict(Some(2010)), Verdict::Unknown(None));
    }

    #[test]
    fn dates_that_cannot_be_true_are_ignored() {
        assert_eq!(day(0x12, 0x03, 0x15), Some(date(2012, 3, 15)));
        assert_eq!(week(0x12, 0x07), Some(date(2012, 2, 13)));
        for (y, m, d) in [(0, 0, 0), (0xFF, 0xFF, 0xFF), (0x12, 0x13, 0x01), (0x99, 0x01, 0x01), (0x1A, 0x01, 0x01)] {
            assert_eq!(day(y, m, d), None);
        }
        assert_eq!(week(0x12, 0x60), None);
        // A different length is another format.
        assert_eq!(explain(&[0x1A, 0x86], &[0x12; 15]), None);
        assert_eq!(explain(&[0x22, 0xF1, 0x99], &[0x20, 0x14, 0x11, 0x05]).as_deref(), Some("Cargado el 05-11-2014"));
    }

    #[test]
    fn bulletins_are_in_order() {
        for b in &BULLETINS {
            assert!(b.previous < b.date && b.first_year <= b.last_year);
        }
    }
}
