//! Guardar una copia del programa de la caja (TCM, Siemens/Continental EGS53).
//!
//! Esto **no escribe nada** en el auto. Abre una sesión, pide la llave de desbloqueo y
//! copia la memoria byte a byte. Es el seguro de vida antes de que algún día se cargue
//! otro programa: con esta copia se puede volver atrás.
//!
//! Lo único que sale hacia la caja son tres servicios, todos de diagnóstico y ninguno de
//! escritura: abrir sesión (10), desbloquear (27) y leer memoria (23). Nunca se envía
//! borrar una zona (31), ni descargar un programa (34/36), ni escribir un dato (2E).

use crate::elm::{Address, Adapter, RequestError};
use crate::request::Request;

/// La llave de la EGS53, publicada (jglim/UnlockECU, VladLupashevskyi y rnd-ash).
/// La caja manda una "semilla" de 4 bytes y espera de vuelta `M · (X ^ semilla)` en 32 bits.
const KEY_MULT: u32 = 0x4994_9494;
const KEY_XOR: u32 = 0x6BB6_B6B6;

/// Calcula la llave que desbloquea una EGS53 a partir de su semilla.
pub fn egs53_key(seed: u32) -> u32 {
    KEY_MULT.wrapping_mul(KEY_XOR ^ seed)
}

/// La sesión en que se deja la caja antes de desbloquear. Por confirmar en el auto real.
const SESSION: u8 = 0x85;
/// El nivel de desbloqueo. El origen público de la llave dice "27 05", así que se pide la
/// semilla con 27 05 y se contesta con 27 06. Por confirmar en el auto real.
const LEVEL: u8 = 0x05;
/// Desde dónde se empieza a leer, y de a cuántos bytes. Por confirmar en el auto real.
const START: u32 = 0x00_0000;
const BLOCK: u8 = 0x40;
/// Tope de seguridad: no se piden más de 512 KB aunque la caja siguiera contestando.
const MAX: u32 = 0x08_0000;

/// La copia leída: desde qué dirección, y los bytes.
#[derive(Debug)]
pub struct Dump {
    pub start: u32,
    pub bytes: Vec<u8>,
}

/// Por qué no se pudo copiar.
#[derive(Debug)]
pub enum BackupError {
    /// Se cortó la conversación con el auto.
    Link(RequestError),
    /// La caja no abrió la sesión para esto.
    NotSupported,
    /// La caja no aceptó la llave: en esta versión puede ser otra.
    WrongKey,
    /// Contestó el desbloqueo de una forma que la app no entiende.
    BadSeed,
    /// No entregó nada de su memoria.
    Empty,
    /// El usuario lo detuvo.
    Stopped,
}

impl BackupError {
    pub fn message(&self) -> String {
        match self {
            Self::NotSupported => "La caja no abrió la sesión para copiar su programa. En este Jeep \
                                   puede necesitar otra vía; con el auto real habrá que confirmarlo."
                .into(),
            Self::WrongKey => "La caja no aceptó la llave de desbloqueo. La de esta versión puede ser \
                               distinta: por ahora no se puede copiar su programa."
                .into(),
            Self::BadSeed => "La caja contestó el desbloqueo de una forma que la app no reconoce.".into(),
            Self::Empty => "La caja no entregó datos de su memoria.".into(),
            Self::Stopped => "Respaldo detenido.".into(),
            Self::Link(e) => format!("Se interrumpió: {e}."),
        }
    }
}

/// Un mensaje de la secuencia de respaldo. Lista cerrada: solo se arman los tres servicios
/// de arriba, igual que para borrar códigos solo existen tres órdenes fijas.
struct Msg {
    bytes: Vec<u8>,
    reply: u8,
}

impl Msg {
    fn new(bytes: Vec<u8>, reply: u8) -> Self {
        Self { bytes, reply }
    }
}

impl Request for Msg {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn is_answered_by(&self, response: &[u8]) -> bool {
        response.first() == Some(&self.reply)
    }
}

/// Abre sesión, desbloquea y copia la memoria. `tick` recibe cuántos bytes van y devuelve
/// `false` para detener.
pub fn run(
    adapter: &mut Adapter,
    address: Address,
    mut tick: impl FnMut(u32) -> bool,
) -> Result<Dump, BackupError> {
    use RequestError::{NoAnswer, Refused};

    // 1. Dejar la caja en su sesión de programación.
    adapter.converse(address, &Msg::new(vec![0x10, SESSION], 0x50)).map_err(|e| match e {
        Refused(..) => BackupError::NotSupported,
        other => BackupError::Link(other),
    })?;

    // 2. Pedir la semilla.
    let answer = adapter.converse(address, &Msg::new(vec![0x27, LEVEL], 0x67)).map_err(BackupError::Link)?;
    let seed = answer.get(2..6).ok_or(BackupError::BadSeed)?;
    let seed = u32::from_be_bytes(seed.try_into().unwrap());

    // 3. Contestar con la llave.
    let key = egs53_key(seed).to_be_bytes();
    match adapter.converse(address, &Msg::new([&[0x27, LEVEL + 1][..], &key].concat(), 0x67)) {
        Ok(_) => {}
        Err(Refused(0x27, 0x35 | 0x33)) => return Err(BackupError::WrongKey),
        Err(other) => return Err(BackupError::Link(other)),
    }

    // 4. Leer la memoria de a bloques, hasta que la caja diga que no hay más.
    let mut bytes = Vec::new();
    let mut at = START;
    while at < MAX {
        if !tick(at - START) {
            return Err(BackupError::Stopped);
        }
        let read = Msg::new(vec![0x23, (at >> 16) as u8, (at >> 8) as u8, at as u8, BLOCK], 0x63);
        match adapter.converse(address, &read) {
            Ok(response) => {
                let data = &response[1..];
                if data.is_empty() {
                    break;
                }
                bytes.extend_from_slice(data);
                at += data.len() as u32;
            }
            // Pasado el final de la memoria la caja rechaza la dirección: ahí se termina.
            Err(Refused(0x23, 0x31)) | Err(NoAnswer) if !bytes.is_empty() => break,
            Err(Refused(0x23, 0x31)) => return Err(BackupError::Empty),
            Err(other) => return Err(BackupError::Link(other)),
        }
    }
    if bytes.is_empty() {
        return Err(BackupError::Empty);
    }
    Ok(Dump { start: START, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elm::Adapter;
    use crate::sim::Simulator;

    #[test]
    fn the_egs53_key_follows_the_published_formula() {
        // key = M · (X ^ semilla), en 32 bits, comprobado aparte con 64 bits.
        for seed in [0x0000_0000, 0x1A2B_3C4D, 0xFFFF_FFFF, 0x1234_5678] {
            let expected = ((KEY_MULT as u64) * ((KEY_XOR as u64) ^ u64::from(seed))) as u32;
            assert_eq!(egs53_key(seed), expected, "semilla {seed:08X}");
        }
    }

    fn adapter_over(sim: Simulator) -> (Adapter, crate::sim::RequestLog) {
        let log = sim.request_log();
        let (adapter, _) = Adapter::start(Box::new(sim), Box::new(|_, _| {})).unwrap();
        (adapter, log)
    }

    #[test]
    fn it_copies_the_whole_simulated_flash() {
        let (mut adapter, log) = adapter_over(Simulator::frozen_at(0.0));
        let dump = run(&mut adapter, crate::vehicle::TCM.address, |_| true).unwrap();
        assert_eq!(dump.start, START);
        assert_eq!(dump.bytes.len(), crate::sim::SIM_FLASH_LEN as usize);
        assert!(dump.bytes.starts_with(b"EGS53-SIM-DUMP"));

        // Nada de lo enviado escribe: solo abrir sesión (10), desbloquear (27) y leer (23).
        let sent = log.lock().unwrap();
        assert!(sent.iter().all(|r| matches!(r[0], 0x10 | 0x27 | 0x23)), "{sent:02X?}");
        assert!(sent.iter().any(|r| r[0] == 0x23));
    }

    #[test]
    fn stopping_midway_reports_it() {
        let (mut adapter, _) = adapter_over(Simulator::frozen_at(0.0));
        let result = run(&mut adapter, crate::vehicle::TCM.address, |done| done == 0);
        assert!(matches!(result, Err(BackupError::Stopped)), "{result:?}");
    }
}
