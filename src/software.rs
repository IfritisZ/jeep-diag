//! Qué programa trae la caja, y si Chrysler publicó uno más nuevo.
//!
//! Los números de programa vigentes no son públicos, pero los boletines sí, y tienen
//! fecha. Por eso se comparan fechas. Cuando no alcanza para saberlo, se dice.

use chrono::{Datelike, Local, NaiveDate, Weekday};

use crate::vehicle::{Identification, ModuleReport};

/// Un boletín de Chrysler que manda reprogramar la caja W5A580 del Wrangler JK.
#[derive(Debug, PartialEq, Eq)]
pub struct Bulletin {
    first_year: u16,
    last_year: u16,
    pub number: &'static str,
    pub date: NaiveDate,
    /// La actualización anterior: un programa de antes de esta fecha no puede ser el último.
    previous: NaiveDate,
    pub fixes: &'static str,
}

const fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// Publicados por la NHTSA: static.nhtsa.gov/odi/tsbs. Revisado en diciembre de 2026.
static BULLETINS: [Bulletin; 3] = [
    // MC-10139799; el anterior es el 21-005-13.
    Bulletin {
        first_year: 2012,
        last_year: 2012,
        number: "21-033-14",
        date: date(2014, 10, 22),
        previous: date(2013, 5, 17),
        fixes: "Corrige un P0730 que se marca sin motivo. En el 2.8 diésel, también marchas que se quedan pegadas al partir y vibración al acelerar.",
    },
    // SB-10058533; el anterior es el 21-014-14.
    Bulletin {
        first_year: 2013,
        last_year: 2013,
        number: "21-035-15",
        date: date(2015, 5, 27),
        previous: date(2014, 4, 16),
        fixes: "Corrige cambios erráticos en subidas, con remolque o con la baja puesta.",
    },
    // MC-10150549; el anterior es el 21-023-14.
    Bulletin {
        first_year: 2014,
        last_year: 2015,
        number: "21-026-15",
        date: date(2015, 4, 21),
        previous: date(2014, 7, 18),
        fixes: "Corrige cambios lentos en subidas o con la baja puesta, y vibración al acelerar.",
    },
];

fn bulletin(year: u16) -> Option<&'static Bulletin> {
    BULLETINS.iter().find(|b| (b.first_year..=b.last_year).contains(&year))
}

fn bcd(byte: u8) -> Option<u32> {
    let (tens, units) = (byte >> 4, byte & 0x0F);
    (tens < 10 && units < 10).then(|| u32::from(tens * 10 + units))
}

/// Una fecha que pueda ser cierta: ni de antes del JK ni del futuro.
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

/// Lo que dice una respuesta de identificación.
#[derive(Default)]
struct Facts {
    number: Option<String>,
    version: Option<String>,
    written: Option<NaiveDate>,
    built: Option<NaiveDate>,
    loaded: Option<NaiveDate>,
}

/// Formato de Daimler (KWP, `1A`), tomado del proyecto público ecu_diagnostics, y fechas
/// de la norma UDS. Si el largo no calza, no se interpreta.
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
    date.format("%d-%m-%Y").to_string()
}

/// La respuesta en palabras, si se entiende.
pub fn explain(question: &[u8], data: &[u8]) -> Option<String> {
    let f = decode(question, data);
    let parts = [
        f.number,
        f.version.map(|v| format!("Versión {v}")),
        f.written.map(|d| format!("Programa de la semana del {}", short_date(d))),
        f.built.map(|d| format!("Fabricado el {}", short_date(d))),
        f.loaded.map(|d| format!("Cargado el {}", short_date(d))),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// El programa que trae un computador.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub number: Option<String>,
    pub part: Option<String>,
    pub version: Option<String>,
    /// La semana en que el fabricante lo terminó.
    pub written: Option<NaiveDate>,
    /// La última vez que alguien lo cargó en el computador.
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

    /// Lo que se sabe del programa, para mostrar.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let rows = [
            ("Número de programa", self.number.clone()),
            ("Número de pieza", self.part.clone()),
            ("Versión", self.version.clone()),
            ("Hecho en la semana del", self.written.map(short_date)),
            ("Cargado el", self.loaded.map(short_date)),
        ];
        rows.into_iter().filter_map(|(label, value)| Some((label, value?))).collect()
    }
}

impl Verdict {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Outdated(_) => "Hay un programa más nuevo",
            Self::UpToDate(_) => "Parece estar al día",
            Self::Unknown(_) => "No se sabe si está al día",
        }
    }

    pub fn text(&self, year: Option<u16>) -> String {
        let published = |b: &Bulletin| format!("boletín {} de Chrysler, del {}", b.number, short_date(b.date));
        match (self, year) {
            (Self::Outdated(b), _) => format!("Por la fecha, el tuyo es anterior al último: {}. {}", published(b), b.fixes),
            (Self::UpToDate(b), _) => {
                format!("Por la fecha, ya trae el último que conozco: {}. Para confirmarlo hay que comparar el número.", published(b))
            }
            (Self::Unknown(Some(b)), _) => {
                format!("La caja no entregó la fecha de su programa. El último que conozco es el {}. {}", published(b), b.fixes)
            }
            (Self::Unknown(None), None) => "No pude leer el chasis, y sin el año no sé qué boletín le toca.".into(),
            (Self::Unknown(None), Some(year)) => format!("No conozco boletines del programa de la caja para un {year}."),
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
        // Cargado hace poco, pero el programa es viejo.
        assert!(matches!(judge(Some(date(2012, 2, 13)), Some(date(2020, 1, 1))), Verdict::Outdated(_)));
        // Con la actualización de 2013 falta la de 2014.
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
        // Un largo distinto es otro formato.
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
