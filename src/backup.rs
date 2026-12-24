//! Saving a copy of the gearbox software (TCM, Siemens/Continental EGS53).
//!
//! This **writes nothing** to the car. It opens a session, asks for the unlock key and copies the memory
//! byte by byte. It is the safety net before anyone ever loads other software: with this copy there is a way
//! back.
//!
//! Only three services go out to the gearbox, all diagnostic and none of them a write: open session (10),
//! unlock (27) and read memory (23). Erasing an area (31), downloading software (34/36) and writing a value
//! (2E) are never sent.

use crate::elm::{Address, Adapter, RequestError};
use crate::request::Request;

/// The EGS53 key, which is public (jglim/UnlockECU, VladLupashevskyi and rnd-ash). The gearbox sends a
/// 4-byte "seed" and expects `M · (X ^ seed)` back, in 32 bits.
const KEY_MULT: u32 = 0x4994_9494;
const KEY_XOR: u32 = 0x6BB6_B6B6;

/// Works out the key that unlocks an EGS53 from its seed.
pub fn egs53_key(seed: u32) -> u32 {
    KEY_MULT.wrapping_mul(KEY_XOR ^ seed)
}

/// The session the gearbox is put in before unlocking. To be confirmed on the real car.
const SESSION: u8 = 0x85;
/// The unlock level. The public source of the key says "27 05", so the seed is requested with 27 05 and
/// answered with 27 06. To be confirmed on the real car.
const LEVEL: u8 = 0x05;
/// Where reading starts, and how many bytes at a time. To be confirmed on the real car.
const START: u32 = 0x00_0000;
const BLOCK: u8 = 0x40;
/// Safety limit: no more than 512 KB are requested even if the gearbox kept answering.
const MAX: u32 = 0x08_0000;

/// The copy that was read: the starting address, and the bytes.
#[derive(Debug)]
pub struct Dump {
    pub start: u32,
    pub bytes: Vec<u8>,
}

/// Why the copy could not be made.
#[derive(Debug)]
pub enum BackupError {
    /// The conversation with the car was cut off.
    Link(RequestError),
    /// The gearbox did not open the session for this.
    NotSupported,
    /// The gearbox did not accept the key: this version may use another one.
    WrongKey,
    /// It answered the unlock in a way the app does not understand.
    BadSeed,
    /// It gave none of its memory.
    Empty,
    /// The user stopped it.
    Stopped,
}

impl BackupError {
    pub fn message(&self) -> String {
        match self {
            Self::NotSupported => t!("The gearbox did not open the session for copying its software. This Jeep may need another way; it has to be confirmed on the real car.", "La caja no abrió la sesión para copiar su programa. En este Jeep \
                                   puede necesitar otra vía; con el auto real habrá que confirmarlo.")
                .into(),
            Self::WrongKey => t!("The gearbox did not accept the unlock key. This version may use a different one: for now its software cannot be copied.", "La caja no aceptó la llave de desbloqueo. La de esta versión puede ser \
                               distinta: por ahora no se puede copiar su programa.")
                .into(),
            Self::BadSeed => t!("The gearbox answered the unlock in a way the app does not recognise.", "La caja contestó el desbloqueo de una forma que la app no reconoce.").into(),
            Self::Empty => t!("The gearbox returned no data from its memory.", "La caja no entregó datos de su memoria.").into(),
            Self::Stopped => t!("Backup stopped.", "Respaldo detenido.").into(),
            Self::Link(e) => tf!("It was interrupted: {e}.", "Se interrumpió: {e}."),
        }
    }
}

/// One message of the backup sequence. A closed list: only the three services above can be built, just as
/// clearing codes has only three fixed commands.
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

/// Opens a session, unlocks and copies the memory. `tick` receives how many bytes are done and returns
/// `false` to stop.
pub fn run(
    adapter: &mut Adapter,
    address: Address,
    mut tick: impl FnMut(u32) -> bool,
) -> Result<Dump, BackupError> {
    use RequestError::{NoAnswer, Refused};

    // 1. Put the gearbox in its programming session.
    adapter.converse(address, &Msg::new(vec![0x10, SESSION], 0x50)).map_err(|e| match e {
        Refused(..) => BackupError::NotSupported,
        other => BackupError::Link(other),
    })?;

    // 2. Ask for the seed.
    let answer = adapter.converse(address, &Msg::new(vec![0x27, LEVEL], 0x67)).map_err(BackupError::Link)?;
    let seed = answer.get(2..6).ok_or(BackupError::BadSeed)?;
    let seed = u32::from_be_bytes(seed.try_into().unwrap());

    // 3. Answer with the key.
    let key = egs53_key(seed).to_be_bytes();
    match adapter.converse(address, &Msg::new([&[0x27, LEVEL + 1][..], &key].concat(), 0x67)) {
        Ok(_) => {}
        Err(Refused(0x27, 0x35 | 0x33)) => return Err(BackupError::WrongKey),
        Err(other) => return Err(BackupError::Link(other)),
    }

    // 4. Read the memory in blocks, until the gearbox says there is no more.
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
            // Past the end of the memory the gearbox rejects the address: that is where it ends.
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
        // key = M · (X ^ seed), in 32 bits, checked separately with 64 bits.
        for seed in [0x0000_0000, 0x1A2B_3C4D, 0xFFFF_FFFF, 0x1234_5678] {
            let expected = ((KEY_MULT as u64) * ((KEY_XOR as u64) ^ u64::from(seed))) as u32;
            assert_eq!(egs53_key(seed), expected, "seed {seed:08X}");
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

        // Nothing that is sent writes: only open session (10), unlock (27) and read (23).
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
