//! Códigos de falla: traducirlos desde bytes y explicarlos.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Cómo se leyó el código. Se muestra porque el significado de "estado" depende de esto.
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

/// Los dos pedidos de códigos con falla que define la norma KWP2000 de DaimlerChrysler:
/// `18 00` en formato SAE, obligatorio en los de Chrysler, y `18 02`, el de los de Mercedes.
/// El TIPM del JK 2012 rechazó `18 02`. Ojo: `18 01` y `18 03` no sirven de repuesto, porque
/// entregan todos los códigos que el computador conoce, tengan falla o no.
pub const KWP_DTC_VARIANTS: [&[u8]; 2] = [&[0x18, 0x00, 0xFF, 0x00], &[0x18, 0x02, 0xFF, 0x00]];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    /// Está fallando en este momento.
    Now,
    /// Falla a ratos, o falló una vez y el auto aún no lo confirma.
    Watch,
    /// Quedó en la memoria.
    Past,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dtc {
    pub code: String,
    /// Subtipo de falla de los códigos de tres bytes ("-00").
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

    /// Lo más urgente de sus estados, y qué tan urgente es.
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
    /// Códigos que el módulo lista pero que nunca han fallado.
    pub never_failed: usize,
}

/// Los dos primeros bytes de un código, según la norma SAE: letra, y cuatro dígitos.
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
            // Bits 5 y 6 según KWP2000. Falta confirmar que este auto los use así,
            // y por eso no se descarta ningún código por su estado.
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
    // Un módulo sin códigos puede contestar solo "59 02", sin la máscara.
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
        // Con UDS el módulo también lista los códigos que aún no ha evaluado.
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

/// Junta el mismo código leído de varias formas. El subtipo distinto es otro código.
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
    // Los del Jeep van después, para que manden sobre los generales.
    GENERAL.lines().chain(JEEP.lines()).filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(';')).collect()
});
const GENERAL: &str = include_str!("../recursos/codigos.txt");
const JEEP: &str = include_str!("../recursos/codigos_jk.txt");

pub fn describe(code: &str) -> Option<&'static str> {
    DESCRIPTIONS.get(code).copied()
}

/// Como [`explain`], pero sabiendo la marca: el mismo código propio significa otra cosa en cada una.
pub fn explain_in(code: &str, brand: Option<&str>) -> &'static str {
    // El diccionario en español trae los propios de Chrysler, que valen para el Wrangler.
    let own = is_own(code);
    let spanish = if own && brand != Some("Jeep") { None } else { describe(code) };
    spanish.or_else(|| crate::library::code(brand, code)).unwrap_or_else(|| explain_kind(code, own))
}

/// Según la norma, el segundo carácter dice quién define el código.
fn is_own(code: &str) -> bool {
    matches!(code.as_bytes(), [_, b'1', ..] | [b'P', b'3', b'0'..=b'3', ..] | [b'B' | b'C' | b'U', b'2', ..])
}

/// La descripción, o al menos de qué sistema viene y quién lo define.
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
            assert_eq!(codes.len(), lines.len(), "hay un código repetido o una línea mal escrita");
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
