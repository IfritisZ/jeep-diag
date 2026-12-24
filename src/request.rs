//! What can be sent to the car: read requests and three fixed commands to clear codes. Separately, each with
//! its own closed list, are the copy of the gearbox software ([`crate::backup`]) and the car's options
//! ([`crate::settings`]), the only part that configures anything.

use crate::lang::Text;
use std::fmt;

/// Diagnostic services that only read. A [`ReadRequest`] cannot carry anything else: no session change (10),
/// no reset (11), no writes (2E, 3B, 3D), no routines (30, 31), no programming (34, 36).
pub const READ_SERVICES: &[(u8, Text)] = &[
    (0x01, Text::new("OBD: current data", "OBD: datos actuales")),
    (0x02, Text::new("OBD: fault snapshot", "OBD: foto del momento de la falla")),
    (0x03, Text::new("OBD: stored codes", "OBD: códigos guardados")),
    (0x06, Text::new("OBD: internal check results", "OBD: resultados de las revisiones internas")),
    (0x07, Text::new("OBD: pending codes", "OBD: códigos pendientes")),
    (0x09, Text::new("OBD: identification", "OBD: identificación")),
    (0x0A, Text::new("OBD: permanent codes", "OBD: códigos permanentes")),
    (0x18, Text::new("KWP2000: codes", "KWP2000: códigos")),
    (0x19, Text::new("UDS: codes", "UDS: códigos")),
    (0x1A, Text::new("KWP2000: identification", "KWP2000: identificación")),
    (0x21, Text::new("KWP2000: data", "KWP2000: datos")),
    (0x22, Text::new("UDS: data", "UDS: datos")),
];

/// Something that can be sent to one of the car's control units.
pub(crate) trait Request {
    fn bytes(&self) -> &[u8];

    fn is_answered_by(&self, response: &[u8]) -> bool;

    fn service(&self) -> u8 {
        self.bytes()[0]
    }

    fn hex(&self) -> String {
        hex(self.bytes())
    }
}

/// Clear a control unit's codes. They are complete, fixed messages: there is no way to build another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearOrder {
    /// The standard one, for the engine. It is the one that turns off the check engine light.
    Obd,
    Kwp,
    Uds,
}

impl Request for ClearOrder {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Obd => &[0x04],
            Self::Kwp => &[0x14, 0xFF, 0x00],
            Self::Uds => &[0x14, 0xFF, 0xFF, 0xFF],
        }
    }

    fn is_answered_by(&self, response: &[u8]) -> bool {
        response.first() == Some(&(self.service() + 0x40))
    }
}

/// A read request that has already been checked. The field is private on purpose: the only way to create one
/// is [`ReadRequest::new`], which rejects anything that is not a read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocked {
    NotARead(u8),
    BadLength(usize),
}

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARead(s) => write!(f, "{}", tf!("blocked: service {s:02X} is not a read", "bloqueado: el servicio {s:02X} no es de lectura")),
            Self::BadLength(n) => write!(f, "{}", tf!("blocked: invalid request length ({n})", "bloqueado: largo de petición inválido ({n})")),
        }
    }
}

impl std::error::Error for Blocked {}

impl ReadRequest {
    pub fn new(bytes: &[u8]) -> Result<Self, Blocked> {
        // Seven bytes is what fits in a single CAN message; no read needs more.
        if bytes.is_empty() || bytes.len() > 7 {
            return Err(Blocked::BadLength(bytes.len()));
        }
        if !is_read_service(bytes[0]) {
            return Err(Blocked::NotARead(bytes[0]));
        }
        Ok(Self { bytes: bytes.to_vec() })
    }
}

impl Request for ReadRequest {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Does this answer match this request? It keeps a late answer to one question from being credited to
    /// another.
    fn is_answered_by(&self, response: &[u8]) -> bool {
        let echoed = match self.service() {
            0x01 | 0x02 | 0x06 | 0x09 | 0x19 | 0x1A | 0x21 => 1,
            0x22 => 2,
            _ => 0,
        };
        response.first() == Some(&(self.service() + 0x40))
            && response.get(1..1 + echoed) == self.bytes.get(1..1 + echoed)
    }
}

pub fn is_read_service(service: u8) -> bool {
    READ_SERVICES.iter().any(|(s, _)| *s == service)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_listed_read_services_can_be_built() {
        let allowed = [0x01, 0x02, 0x03, 0x06, 0x07, 0x09, 0x0A, 0x18, 0x19, 0x1A, 0x21, 0x22];
        for service in 0..=0xFFu8 {
            let built = ReadRequest::new(&[service, 0x00]);
            assert_eq!(built.is_ok(), allowed.contains(&service), "service {service:02X}");
        }
    }

    #[test]
    fn there_are_only_three_ways_to_clear() {
        let orders = [ClearOrder::Obd, ClearOrder::Kwp, ClearOrder::Uds];
        assert_eq!(orders.map(|o| o.hex()), ["04", "14FF00", "14FFFFFF"]);
        assert!(ClearOrder::Kwp.is_answered_by(&[0x54, 0xFF, 0x00]));
        assert!(!ClearOrder::Kwp.is_answered_by(&[0x44]));
        assert!(orders.iter().all(|o| !is_read_service(o.service())));
    }

    #[test]
    fn length_is_limited_to_one_can_frame() {
        assert_eq!(ReadRequest::new(&[]), Err(Blocked::BadLength(0)));
        assert!(ReadRequest::new(&[0x22; 7]).is_ok());
        assert_eq!(ReadRequest::new(&[0x22; 8]), Err(Blocked::BadLength(8)));
    }

    #[test]
    fn answers_must_echo_the_question() {
        let r = ReadRequest::new(&[0x21, 0x31]).unwrap();
        assert!(r.is_answered_by(&[0x61, 0x31, 0x00]));
        assert!(!r.is_answered_by(&[0x61, 0x30, 0x00]));
        assert!(!r.is_answered_by(&[0x58, 0x00]));
        assert!(!r.is_answered_by(&[0x61]));
        let vin = ReadRequest::new(&[0x22, 0xF1, 0x90]).unwrap();
        assert!(vin.is_answered_by(&[0x62, 0xF1, 0x90, b'1']));
        assert!(!vin.is_answered_by(&[0x62, 0xF1, 0x87, b'1']));
    }
}
