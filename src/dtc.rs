//! Trouble codes: turning them from bytes into text and explaining them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// How the code was read. It is shown because the meaning of "status" depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reading {
    ObdStored,
    ObdPending,
    ObdPermanent,
    Kwp,
    Uds,
}

impl Reading {
    pub fn label(self) -> &'static str {
        match self {
            Self::ObdStored => "OBD guardados",
            Self::ObdPending => "OBD pendientes",
            Self::ObdPermanent => "OBD permanentes",
            Self::Kwp => "KWP2000",
            Self::Uds => "UDS",
        }
    }

    pub fn request(self) -> &'static [u8] {
        match self {
            Self::ObdStored => &[0x03],
            Self::ObdPending => &[0x07],
            Self::ObdPermanent => &[0x0A],
            Self::Kwp => KWP_DTC_VARIANTS[0],
            Self::Uds => &[0x19, 0x02, 0xFF],
        }
    }

    pub fn decode(self, response: &[u8]) -> Result<DtcList, String> {
        match self {
            Self::ObdStored | Self::ObdPending | Self::ObdPermanent => decode_obd(self, response),
            Self::Kwp => decode_kwp(response),
            Self::Uds => decode_uds(response),
        }
    }
}

/// The two requests for failed codes that DaimlerChrysler's KWP2000 standard defines: `18 00` in SAE format,
/// mandatory in Chrysler units, and `18 02`, the one Mercedes units use. The 2012 JK's TIPM rejected `18
/// 02`. Careful: `18 01` and `18 03` are no substitute, because they return every code the unit knows,
/// failed or not.
pub const KWP_DTC_VARIANTS: [&[u8]; 2] = [&[0x18, 0x00, 0xFF, 0x00], &[0x18, 0x02, 0xFF, 0x00]];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    /// It is failing right now.
    Now,
    /// It fails now and then, or failed once and the car has not confirmed it yet.
    Watch,
    /// It stayed in memory.
    Past,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dtc {
    pub code: String,
    /// Failure subtype of three-byte codes ("-00").
    pub subtype: Option<u8>,
    pub states: BTreeSet<&'static str>,
    pub readings: BTreeSet<Reading>,
    pub raw_status: Option<u8>,
}

impl Dtc {
    pub fn display_code(&self) -> String {
        match self.subtype {
            Some(s) => format!("{}-{s:02X}", self.code),
            None => self.code.clone(),
        }
    }

    /// The most urgent of its states, and how urgent it is.
    pub fn state(&self) -> (&'static str, Urgency) {
        const ORDER: [(&str, &str, Urgency); 7] = [
            ("activo", "Activo ahora", Urgency::Now),
            ("intermitente", "Intermitente", Urgency::Watch),
            ("pendiente", "Pendiente", Urgency::Watch),
            ("guardado", "Guardado", Urgency::Past),
            ("permanente", "Guardado", Urgency::Past),
            ("falló antes", "Falló antes", Urgency::Past),
            ("sin falla ahora", "Sin falla ahora", Urgency::Past),
        ];
        let found = ORDER.iter().find(|(state, ..)| self.states.contains(state));
        found.map_or(("Sin estado", Urgency::Watch), |&(_, text, urgency)| (text, urgency))
    }

    pub fn states_text(&self) -> String {
        self.states.iter().copied().collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcList {
    pub codes: Vec<Dtc>,
    /// Codes the module lists but that have never failed.
    pub never_failed: usize,
}

/// The first two bytes of a code, per the SAE standard: a letter and four digits.
pub fn code_text(high: u8, low: u8) -> String {
    let letter = ['P', 'C', 'B', 'U'][usize::from(high >> 6)];
    format!("{letter}{:X}{:X}{low:02X}", (high >> 4) & 0x3, high & 0xF)
}

fn decode_obd(reading: Reading, response: &[u8]) -> Result<DtcList, String> {
    let (&count, pairs) = response.get(1..).and_then(<[u8]>::split_first).ok_or("respuesta vacía")?;
    if pairs.len() != usize::from(count) * 2 {
        return Err(format!("anuncia {count} códigos pero trae {} bytes", pairs.len()));
    }
    let state = match reading {
        Reading::ObdPending => "pendiente",
        Reading::ObdPermanent => "permanente",
        _ => "guardado",
    };
    let codes = pairs
        .chunks_exact(2)
        .filter(|p| *p != [0, 0])
        .map(|p| Dtc {
            code: code_text(p[0], p[1]),
            subtype: None,
            states: BTreeSet::from([state]),
            readings: BTreeSet::from([reading]),
            raw_status: None,
        })
        .collect();
    Ok(DtcList { codes, never_failed: 0 })
}

fn decode_kwp(response: &[u8]) -> Result<DtcList, String> {
    let (&count, body) = response.get(1..).and_then(<[u8]>::split_first).ok_or("respuesta vacía")?;
    if body.len() != usize::from(count) * 3 {
        return Err(format!("anuncia {count} códigos pero trae {} bytes", body.len()));
    }
    let codes = body
        .chunks_exact(3)
        .map(|c| Dtc {
            code: code_text(c[0], c[1]),
            subtype: None,
            // Bits 5 and 6 per KWP2000. It is still unconfirmed that this car uses them that way, so no code
            // is dropped because of its status.
            states: BTreeSet::from([match (c[2] >> 5) & 0x3 {
                0 => "sin falla ahora",
                1 => "guardado",
                2 => "intermitente",
                _ => "activo",
            }]),
            readings: BTreeSet::from([Reading::Kwp]),
            raw_status: Some(c[2]),
        })
        .collect();
    Ok(DtcList { codes, never_failed: 0 })
}

fn decode_uds(response: &[u8]) -> Result<DtcList, String> {
    // A module with no codes may answer just "59 02", without the mask.
    let body = response.get(3..).unwrap_or_default();
    if body.len() % 4 != 0 {
        return Err(format!("{} bytes no calzan con códigos de 4", body.len()));
    }
    let mut list = DtcList::default();
    for c in body.chunks_exact(4) {
        let status = c[3];
        let states: BTreeSet<_> = [
            (0x01, "activo"),
            (0x04, "pendiente"),
            (0x08, "guardado"),
            (0x22, "falló antes"),
        ]
        .into_iter()
        .filter(|(bit, _)| status & bit != 0)
        .map(|(_, name)| name)
        .collect();
        // With UDS the module also lists codes it has not evaluated yet.
        if states.is_empty() {
            list.never_failed += 1;
            continue;
        }
        list.codes.push(Dtc {
            code: code_text(c[0], c[1]),
            subtype: Some(c[2]),
            states,
            readings: BTreeSet::from([Reading::Uds]),
            raw_status: Some(status),
        });
    }
    Ok(list)
}

/// Merges the same code read in several ways. A different subtype is a different code.
pub fn merge(found: Vec<Dtc>) -> Vec<Dtc> {
    let mut merged: Vec<Dtc> = Vec::new();
    for dtc in found {
        let twin = merged.iter_mut().find(|m| {
            m.code == dtc.code && (m.subtype == dtc.subtype || m.subtype.is_none() || dtc.subtype.is_none())
        });
        match twin {
            Some(m) => {
                m.subtype = m.subtype.or(dtc.subtype);
                m.raw_status = m.raw_status.or(dtc.raw_status);
                m.states.extend(dtc.states);
                m.readings.extend(dtc.readings);
            }
            None => merged.push(dtc),
        }
    }
    merged.sort_by(|a, b| (&a.code, a.subtype).cmp(&(&b.code, b.subtype)));
    merged
}

static DESCRIPTIONS: LazyLock<BTreeMap<&str, &str>> = LazyLock::new(|| {
    // The Jeep's own go last, so they override the general ones.
    GENERAL.lines().chain(JEEP.lines()).filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(';')).collect()
});
const GENERAL: &str = include_str!("../assets/codes_es.txt");
const JEEP: &str = include_str!("../assets/codes_jk_es.txt");

pub fn describe(code: &str) -> Option<&'static str> {
    DESCRIPTIONS.get(code).copied()
}

/// Like [`explain`], but knowing the make: the same manufacturer code means something different in each one.
pub fn explain_in(code: &str, brand: Option<&str>) -> &'static str {
    // The Spanish dictionary includes Chrysler's own codes, which are valid for the Wrangler.
    let own = is_own(code);
    let spanish = if own && brand != Some("Jeep") { None } else { describe(code) };
    spanish.or_else(|| crate::library::code(brand, code)).unwrap_or_else(|| explain_kind(code, own))
}

/// Per the standard, the second character says who defines the code.
fn is_own(code: &str) -> bool {
    matches!(code.as_bytes(), [_, b'1', ..] | [b'P', b'3', b'0'..=b'3', ..] | [b'B' | b'C' | b'U', b'2', ..])
}

/// The description, or at least which system it comes from and who defines it.
pub fn explain(code: &str) -> &'static str {
    describe(code).unwrap_or_else(|| explain_kind(code, is_own(code)))
}

fn explain_kind(code: &str, own: bool) -> &'static str {
    match (code.as_bytes(), own) {
        ([b'P', _, b'7'..=b'9', ..], true) => "Propio del fabricante: caja",
        ([b'P', _, b'6', ..], true) => "Propio del fabricante: computador o sus salidas",
        ([b'P', ..], true) => "Propio del fabricante: motor o caja",
        ([b'C', ..], true) => "Propio del fabricante: frenos, dirección o suspensión",
        ([b'B', ..], true) => "Propio del fabricante: carrocería o cabina",
        ([b'U', ..], true) => "Propio del fabricante: comunicación entre computadores",
        ([b'P', _, b'7'..=b'9', ..], _) => "Caja. Código de la norma, sin detalle en la app",
        ([b'P', ..], _) => "Motor. Código de la norma, sin detalle en la app",
        ([b'C', ..], _) => "Frenos, dirección o suspensión. Sin detalle en la app",
        ([b'B', ..], _) => "Carrocería o cabina. Sin detalle en la app",
        _ => "Comunicación entre computadores. Sin detalle en la app",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_letters_and_digits() {
        assert_eq!(code_text(0x07, 0x30), "P0730");
        assert_eq!(code_text(0x08, 0x50), "P0850");
        assert_eq!(code_text(0x51, 0x2A), "C112A");
        assert_eq!(code_text(0x9A, 0xBC), "B1ABC");
        assert_eq!(code_text(0xC1, 0x00), "U0100");
    }

    #[test]
    fn obd_and_kwp_lists_must_match_their_own_count() {
        let ok = Reading::ObdStored.decode(&[0x43, 2, 0x07, 0x30, 0x07, 0x32]).unwrap();
        assert_eq!(ok.codes.len(), 2);
        assert!(Reading::ObdStored.decode(&[0x43, 2, 0x07, 0x30]).is_err());
        let kwp = Reading::Kwp.decode(&[0x58, 1, 0x07, 0x34, 0x60]).unwrap();
        assert_eq!((kwp.codes[0].code.as_str(), kwp.codes[0].states_text().as_str()), ("P0734", "activo"));
        assert!(Reading::Kwp.decode(&[0x58, 2, 0x07, 0x34, 0x60]).is_err());
        assert!(Reading::Kwp.decode(&[0x58]).is_err());
        assert_eq!(Reading::Kwp.decode(&[0x58, 0]).unwrap(), DtcList::default());
    }

    #[test]
    fn uds_does_not_report_codes_that_never_failed() {
        let list = Reading::Uds
            .decode(&[0x59, 2, 0xFF, 0x08, 0x50, 0x00, 0x04, 0x07, 0x05, 0x00, 0x50])
            .unwrap();
        assert_eq!(list.never_failed, 1);
        assert_eq!(list.codes.len(), 1);
        assert_eq!(list.codes[0].display_code(), "P0850-00");
        assert_eq!(list.codes[0].states_text(), "pendiente");
    }

    #[test]
    fn every_line_of_the_dictionary_is_used() {
        for file in [GENERAL, JEEP] {
            let lines: Vec<&str> = file.lines().filter(|l| !l.starts_with('#')).collect();
            let codes: BTreeSet<&str> = lines.iter().filter_map(|l| l.split_once(';')).map(|(code, _)| code).collect();
            assert_eq!(codes.len(), lines.len(), "a code is repeated or a line is malformed");
        }
        for (code, text) in DESCRIPTIONS.iter() {
            assert!(code.len() == 5 && u16::from_str_radix(&code[1..], 16).is_ok() && !text.is_empty(), "{code}");
        }
        assert_eq!(explain("P0730"), "Relación de marcha incorrecta");
        assert_eq!(explain("P0753"), "Solenoide de cambio 1-2/4-5: falla eléctrica");
        assert_eq!(explain("B162C"), "Luz baja izquierda: cortada o ampolleta quemada");
        assert_eq!(explain("P1744"), "Propio del fabricante: caja");
        assert_eq!(explain("U1120"), "Propio del fabricante: comunicación entre computadores");
        assert!(explain("P0799").starts_with("Caja"));
    }

    #[test]
    fn merging_keeps_one_row_per_code() {
        let mut all = Reading::ObdPending.decode(&[0x47, 1, 0x08, 0x50]).unwrap().codes;
        all.extend(Reading::Uds.decode(&[0x59, 2, 0xFF, 0x08, 0x50, 0x00, 0x08]).unwrap().codes);
        let merged = merge(all);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].display_code(), "P0850-00");
        assert_eq!(merged[0].states_text(), "guardado, pendiente");
        assert_eq!(merged[0].state(), ("Pendiente", Urgency::Watch));
    }
}
