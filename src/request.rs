//! Lo que se le puede mandar al auto: peticiones de lectura y tres órdenes fijas para borrar
//! códigos. Aparte, con su propia lista cerrada, están la copia del programa de la caja
//! ([`crate::backup`]) y las opciones del auto ([`crate::settings`]), lo único que configura.

use std::fmt;

/// Servicios de diagnóstico que solo leen. Una [`ReadRequest`] no puede llevar otra cosa: ni cambiar de sesión (10), ni reiniciar (11), ni escribir (2E, 3B, 3D),
/// ni activar rutinas (30, 31), ni programar (34, 36).
pub const READ_SERVICES: &[(u8, &str)] = &[
    (0x01, "OBD: datos actuales"),
    (0x02, "OBD: foto del momento de la falla"),
    (0x03, "OBD: códigos guardados"),
    (0x06, "OBD: resultados de las revisiones internas"),
    (0x07, "OBD: códigos pendientes"),
    (0x09, "OBD: identificación"),
    (0x0A, "OBD: códigos permanentes"),
    (0x18, "KWP2000: códigos"),
    (0x19, "UDS: códigos"),
    (0x1A, "KWP2000: identificación"),
    (0x21, "KWP2000: datos"),
    (0x22, "UDS: datos"),
];

/// Algo que se le puede mandar a un computador del auto.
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

/// Borrar los códigos de un computador. Son mensajes completos y fijos: no hay forma de
/// armar otro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearOrder {
    /// La de la norma, para el motor. Es la que apaga el check engine.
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

/// Una petición de lectura ya revisada. El campo es privado a propósito: la única
/// forma de crear una es [`ReadRequest::new`], que rechaza todo lo que no sea leer.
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
            Self::NotARead(s) => write!(f, "bloqueado: el servicio {s:02X} no es de lectura"),
            Self::BadLength(n) => write!(f, "bloqueado: largo de petición inválido ({n})"),
        }
    }
}

impl std::error::Error for Blocked {}

impl ReadRequest {
    pub fn new(bytes: &[u8]) -> Result<Self, Blocked> {
        // Siete bytes es lo que cabe en un solo mensaje CAN; ninguna lectura necesita más.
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

    /// ¿Esta respuesta contesta a esta petición? Evita atribuir a una pregunta
    /// una respuesta atrasada de otra.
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
            assert_eq!(built.is_ok(), allowed.contains(&service), "servicio {service:02X}");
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
