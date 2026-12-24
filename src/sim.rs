//! Un auto de mentira detrás de un adaptador de mentira, para probar sin auto.
//!
//! Sirve para revisar que el programa funciona, no que las direcciones o los
//! significados sean los de un auto real: el simulador usa las mismas suposiciones.

use std::collections::{BTreeSet, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::link::Link;
use crate::pids::PIDS;

/// Inventado: un Sport 2012 diésel de dos puertas, con el número de serie en cero.
pub const VIN: &str = "1C4BJWA50CL000000";
/// Lo que marca su tablero.
pub const ODOMETER: u32 = 148_213;

/// Un CX-5 inventado, también con el número de serie en cero.
pub const CX5_VIN: &str = "JM3KF0000N0000000";
pub const ACCENT_VIN: &str = "KMHC00000M0000000";
pub const ACCENT_ODOMETER: u32 = 48_250;
pub const CX5_ODOMETER: u32 = 48_213;

/// Todo lo que le llegó al auto de mentira, para comprobar qué se le mandó.
pub type RequestLog = Arc<Mutex<Vec<Vec<u8>>>>;

/// El programa de mentira de la caja, para probar el respaldo entero sin auto.
pub const SIM_FLASH_LEN: u32 = 0x800;
/// La semilla fija con que la caja de mentira pide la llave de desbloqueo.
const SIM_SEED: u32 = 0x1A2B_3C4D;

/// El byte que la caja de mentira guarda en una dirección: una firma y después un patrón.
fn sim_flash(addr: u32) -> u8 {
    const SIGNATURE: &[u8] = b"EGS53-SIM-DUMP\n\0";
    match SIGNATURE.get(addr as usize) {
        Some(&byte) => byte,
        None => addr.wrapping_mul(7).wrapping_add(0x11) as u8,
    }
}

/// Idioma en que contesta la caja simulada; el del auto real no se sabe aún.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearboxSpeaks {
    Kwp,
    Uds,
    ObdOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wrangler,
    Cx5,
    Accent,
    /// Uno que solo atiende direcciones de 29 bits, como los Honda, a 500 o a 250 kbit/s.
    Wide { slow: bool },
}

pub struct Simulator {
    pub kind: Kind,
    /// Con el botón de partida apretado una sola vez: el motor y varios más siguen apagados.
    pub half_on: bool,
    /// Un ELM327 de los baratos, que no conoce las órdenes nuevas.
    pub basic_adapter: bool,
    /// La red elegida, como la nombra el adaptador, y los tres bits altos de las direcciones largas.
    protocol: String,
    priority: u32,
    pub gearbox: GearboxSpeaks,
    pub vin: &'static str,
    /// Los frenos y la palanca están donde los tiene el Wrangler JL.
    pub jl_addresses: bool,
    /// A qué direcciones se les ha preguntado.
    pub asked: Arc<Mutex<BTreeSet<u32>>>,
    /// Pierde este trozo de cada respuesta larga, como un cable con mal contacto.
    pub lose_piece: Option<usize>,
    /// Como si la llave estuviera en OFF.
    pub ignition_off: bool,
    latency: Duration,
    clock: Box<dyn Fn() -> f64 + Send>,
    trip: Trip,
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    echo: bool,
    target: u32,
    /// A quiénes les borraron los códigos y no han vuelto a fallar.
    cleared: BTreeSet<u32>,
    /// Si la caja ya aceptó la llave de desbloqueo, para dejar leer su memoria.
    unlocked: bool,
    /// La configuración de las luces de la central, y si tiene abierta la sesión para cambiarla.
    pub lights: [u8; 14],
    pub equipment: [u8; 14],
    pub lights_locked: bool,
    /// Las unidades del tablero, que también se cambian desde su propio menú.
    pub units: Arc<Mutex<u8>>,
    configuring: bool,
    incoming: Vec<u8>,
    outgoing: VecDeque<u8>,
}

/// Cuándo va andando el auto simulado.
#[derive(Clone, Copy)]
enum Trip {
    /// Según el reloj, para las pruebas del programa.
    ByClock,
    Parked,
    /// Salió cuando empezaron a grabarlo: desde qué segundo, y cuándo lo miraron por última vez.
    Driving { since: f64, seen: f64 },
}

impl Simulator {
    /// Estacionado, con la llave en ON y el motor apagado. Sale a dar una vuelta cuando lo
    /// graban, para que cada grabación muestre la falla y lo demás se pueda probar detenido.
    pub fn real_time() -> Self {
        let start = Instant::now();
        let simulator = Self::new(Duration::from_millis(6), move || start.elapsed().as_secs_f64());
        Self { trip: Trip::Parked, ..simulator }
    }

    /// Un Hyundai Accent estacionado, con la llave en ON.
    pub fn accent() -> Self {
        Self { kind: Kind::Accent, vin: ACCENT_VIN, gearbox: GearboxSpeaks::Uds, ..Self::real_time() }
    }

    /// Un Mazda CX-5 estacionado, con la llave en ON.
    pub fn cx5() -> Self {
        Self { kind: Kind::Cx5, vin: CX5_VIN, gearbox: GearboxSpeaks::Uds, ..Self::real_time() }
    }

    /// Sin esperas y con el recorrido detenido en un segundo dado.
    pub fn frozen_at(seconds: f64) -> Self {
        Self::new(Duration::ZERO, move || seconds)
    }

    fn new(latency: Duration, clock: impl Fn() -> f64 + Send + 'static) -> Self {
        Self {
            kind: Kind::Wrangler,
            basic_adapter: false,
            protocol: "ATSP6".into(),
            priority: 0x18,
            gearbox: GearboxSpeaks::Kwp,
            vin: VIN,
            jl_addresses: false,
            half_on: false,
            asked: Arc::default(),
            lose_piece: None,
            ignition_off: false,
            latency,
            clock: Box::new(clock),
            trip: Trip::ByClock,
            requests: Arc::default(),
            echo: true,
            target: 0x7DF,
            cleared: BTreeSet::new(),
            unlocked: false,
            // La de un JK 2012 real.
            lights: [0x10, 0xBE, 2, 2, 2, 2, 0, 0, 3, 0, 0, 0, 0, 0],
            equipment: [0x3E, 0x02, 0x05, 0, 2, 2, 3, 1, 3, 0x90, 0x80, 0x1E, 0x92, 0],
            lights_locked: false,
            units: Arc::default(),
            configuring: false,
            incoming: Vec::new(),
            outgoing: VecDeque::new(),
        }
    }

    /// Todo lo que le llegó al auto, para comprobar que solo se leyó.
    pub fn request_log(&self) -> RequestLog {
        Arc::clone(&self.requests)
    }

    /// Los tres servicios del respaldo de la TCM: abrir sesión, desbloquear y leer memoria.
    /// `None` si no es uno de ellos, para que lo atienda la caja normal.
    fn tcm_backup(&mut self, request: &[u8]) -> Option<Vec<u8>> {
        match request {
            [0x10, session] => Some(vec![0x50, *session]),
            [0x27, 0x05] => Some([&[0x67, 0x05][..], &SIM_SEED.to_be_bytes()].concat()),
            [0x27, 0x06, key @ ..] if key.len() == 4 => {
                let key = u32::from_be_bytes(key.try_into().unwrap());
                if key == crate::backup::egs53_key(SIM_SEED) {
                    self.unlocked = true;
                    Some(vec![0x67, 0x06])
                } else {
                    Some(vec![0x7F, 0x27, 0x35])
                }
            }
            [0x23, a2, a1, a0, len] => {
                if !self.unlocked {
                    return Some(vec![0x7F, 0x23, 0x33]);
                }
                let addr = u32::from_be_bytes([0, *a2, *a1, *a0]);
                if addr >= SIM_FLASH_LEN {
                    return Some(vec![0x7F, 0x23, 0x31]);
                }
                let end = (addr + u32::from(*len)).min(SIM_FLASH_LEN);
                Some([&[0x63][..], &(addr..end).map(sim_flash).collect::<Vec<_>>()].concat())
            }
            _ => None,
        }
    }

    fn run_line(&mut self, line: &str) {
        if self.echo {
            self.print(line);
        }
        let answer = if line.is_empty() {
            String::new()
        } else if self.basic_adapter && ["ST", "ATCEA", "ATAT"].iter().any(|new| line.starts_with(new)) {
            "?".into()
        } else if line.starts_with("STP5") {
            self.protocol = line.into();
            "OK".into()
        } else if let Some(command) = line.strip_prefix("AT") {
            self.adapter_command(command)
        } else if line.starts_with("STCFCPA") {
            "OK".into()
        } else if let Some(long) = line.strip_prefix("STPXD:") {
            self.vehicle_request(long)
        } else if line == "STI" {
            "SIMULADOR v1".into()
        } else {
            std::thread::sleep(self.latency);
            self.vehicle_request(line)
        };
        self.print(&answer);
        self.outgoing.extend(b"\r>");
    }

    fn print(&mut self, text: &str) {
        self.outgoing.extend(text.bytes());
        self.outgoing.push_back(b'\r');
    }

    fn adapter_command(&mut self, command: &str) -> String {
        if let Some(id) = command.strip_prefix("SH") {
            let long = if id.len() > 3 { self.priority << 24 } else { 0 };
            self.target = u32::from_str_radix(id, 16).unwrap_or(0) | long;
        }
        if let Some(priority) = command.strip_prefix("CP") {
            self.priority = u32::from_str_radix(priority, 16).unwrap_or(0);
        }
        if command.starts_with("SP") {
            self.protocol = format!("AT{command}");
        }
        match command {
            "Z" => {
                self.echo = true;
                return "ELM327 v2.3".into();
            }
            "I" => return "ELM327 v2.3".into(),
            "RV" if matches!(self.trip, Trip::Parked) => return "12.6V".into(),
            "RV" => return "14.1V".into(),
            "E0" => self.echo = false,
            _ => {}
        }
        "OK".into()
    }

    fn vehicle_request(&mut self, line: &str) -> String {
        let bytes: Option<Vec<u8>> = (0..line.len())
            .step_by(2)
            .map(|i| line.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .collect();
        let Some(request) = bytes else { return "?".into() };
        self.requests.lock().expect("registro del simulador").push(request.clone());
        if self.ignition_off {
            return "CAN ERROR".into();
        }
        let right_speed = match self.kind {
            Kind::Wide { slow } => slow == ["ATSP8", "ATSP9"].contains(&self.protocol.as_str()),
            _ => self.protocol == "ATSP6" || self.protocol == "ATSP7",
        };
        if !right_speed {
            return if self.protocol.starts_with("STP") { "NO DATA".into() } else { "CAN ERROR".into() };
        }
        let answer = match self.kind {
            Kind::Wrangler => self.answer(&request).map(|(id, m)| (u32::from(id), m)),
            Kind::Cx5 if self.half_on && ![0x7E1, 0x726, 0x760].contains(&self.target) => None,
            Kind::Cx5 => self.answer_cx5(&request),
            Kind::Accent => self.answer_accent(&request),
            Kind::Wide { .. } => self.answer_wide(&request),
        };
        let Some((id, messages)) = answer else {
            std::thread::sleep(self.latency * 6);
            return "NO DATA".into();
        };
        let lines: Vec<String> = messages.iter().flat_map(|m| self.frames(id, m)).collect();
        lines.join("\r")
    }

    fn frames(&self, id: u32, message: &[u8]) -> Vec<String> {
        let line = |mut data: Vec<u8>| {
            data.resize(8, 0x00);
            format!("{id:03X}{}", crate::request::hex(&data))
        };
        if message.len() <= 7 {
            return vec![line([&[message.len() as u8], message].concat())];
        }
        let length = message.len() as u16;
        let mut frames = vec![line([&[0x10 | (length >> 8) as u8, length as u8], &message[..6]].concat())];
        for (i, piece) in message[6..].chunks(7).enumerate() {
            if self.lose_piece != Some(i) {
                frames.push(line([&[0x20 | ((i + 1) & 0xF) as u8], piece].concat()));
            }
        }
        frames
    }

    fn drive(&mut self, request: &[u8]) -> Drive {
        const FORGET: f64 = 3.0;
        let now = (self.clock)();
        let being_recorded = request == [0x01, 0x0C, 0x0D];
        self.trip = match self.trip {
            Trip::ByClock => return Drive::at(now),
            Trip::Driving { since, seen } if now - seen < FORGET => {
                Trip::Driving { since, seen: if being_recorded { now } else { seen } }
            }
            _ if being_recorded => Trip::Driving { since: now, seen: now },
            _ => Trip::Parked,
        };
        if let Trip::Driving { since, .. } = self.trip { Drive::at(now - since) } else { Drive::PARKED }
    }

    /// Honda y otros: el motor es el 10 y quien pregunta el F1.
    fn answer_wide(&mut self, request: &[u8]) -> Option<(u32, Vec<Vec<u8>>)> {
        if self.target != 0x18DA_10F1 {
            return None;
        }
        let drive = self.drive(request);
        let answer = match request {
            [0x09, 0x02] => [&[0x49, 0x02, 0x01][..], self.vin.as_bytes()].concat(),
            _ => engine(request, &drive, false).unwrap_or_else(|| vec![0x7F, request[0], 0x11]),
        };
        Some((0x18DA_F110, vec![answer]))
    }

    /// Las direcciones y los datos, según la biblioteca pública: lo mismo que supone la app.
    fn answer_cx5(&mut self, request: &[u8]) -> Option<(u32, Vec<Vec<u8>>)> {
        let drive = self.drive(request);
        let target = self.target;
        self.asked.lock().expect("registro del simulador").insert(target);
        let parked = drive.rpm == 0.0;
        let cleared = self.cleared.contains(&target);
        let data = |bytes: &[u8]| Some([&[0x62, request[1], request[2]][..], bytes].concat());
        let answer = match (target, request) {
            (0x7E0, [0x04]) | (0x7E1, [0x14, 0xFF, 0xFF, 0xFF]) if parked => {
                self.cleared.insert(target);
                Some(vec![request[0] + 0x40])
            }
            (0x7E0, [0x09, 0x02]) => Some([&[0x49, 0x02, 0x01][..], self.vin.as_bytes()].concat()),
            (0x7E0, [0x22, 0x13, 0x10]) => data(&[0x33, 0x90]),
            (0x7E0, [0x22, 0x05, 0x19]) => data(&[0x05, 0xDC]),
            (0x7E0, [0x02 | 0x06, ..]) => None,
            (0x7E0, [0x07]) => Some(vec![0x47, 0]),
            (0x7E0, [0x19, 0x02, _]) if !cleared => Some(vec![0x59, 0x02, 0xFF, 0x04, 0x56, 0x00, 0x08]),
            (0x7E0, _) => engine(request, &drive, cleared),
            (0x7E1, [0x22, 0x1E, 0x1C]) => data(&(84u16 * 16).to_be_bytes()),
            (0x7E1, [0x22, 0x1E, 0x12]) => data(&[if parked { 0 } else { drive.gear }]),
            (0x720, [0x22, 0xDD, 0x01]) => data(&CX5_ODOMETER.to_be_bytes()[1..]),
            (0x720, [0x22, 0x61, 0xB1]) => data(&[38]),
            (0x720, [0x22, 0x2A, wheel @ 0x05..=0x08]) => data(&[172 + wheel % 4]),
            (0x720, [0x22, 0x2A, wheel @ 0x0A..=0x0D]) => data(&[72 + wheel % 3]),
            (0x726, [0x22, 0x40, 0x28]) => data(&[209]),
            (0x726, [0x22, 0x40, 0x29]) => data(&[62]),
            (0x726, [0x22, 0x40, 0x2A]) => data(&12_610u16.to_be_bytes()),
            // Se quedó sin saber de la cámara, alguna vez.
            (0x760, [0x19, 0x02, _]) => Some(vec![0x59, 0x02, 0xFF, 0xC2, 0x35, 0x00, 0x08]),
            (0x7E1 | 0x720 | 0x726 | 0x730 | 0x737, [0x19, 0x02, _]) => Some(vec![0x59, 0x02, 0xFF]),
            (0x7E1 | 0x720 | 0x726 | 0x730 | 0x737 | 0x760, [0x22, 0xF1, 0x88]) => data(b"SIMULADO-CX5"),
            (0x7E1 | 0x720 | 0x726 | 0x730 | 0x737 | 0x760, _) => None,
            _ => return None,
        };
        let refusal = if request[0] == 0x22 { 0x31 } else { 0x11 };
        Some((target + 8, vec![answer.unwrap_or_else(|| vec![0x7F, request[0], refusal])]))
    }

    /// Unos contestan UDS y otros solo el idioma antiguo, como pasa en estos Hyundai.
    fn answer_accent(&mut self, request: &[u8]) -> Option<(u32, Vec<Vec<u8>>)> {
        let drive = self.drive(request);
        let target = self.target;
        self.asked.lock().expect("registro del simulador").insert(target);
        let parked = drive.rpm == 0.0;
        let cleared = self.cleared.contains(&target);
        let answer = match (target, request) {
            (0x7E0, [0x04]) | (0x7E1, [0x14, 0xFF, 0xFF, 0xFF]) if parked => {
                self.cleared.insert(target);
                Some(vec![request[0] + 0x40])
            }
            (0x7E0, [0x09, 0x02]) => Some([&[0x49, 0x02, 0x01][..], self.vin.as_bytes()].concat()),
            (0x7E0, [0x02 | 0x06, ..]) => None,
            (0x7E0, [0x07]) => Some(vec![0x47, 0]),
            // Falla de encendido en el cilindro 2, alguna vez.
            (0x7E0, [0x19, 0x02, _]) if !cleared => Some(vec![0x59, 0x02, 0xFF, 0x03, 0x02, 0x00, 0x08]),
            (0x7E0, _) => engine(request, &drive, cleared),
            // Sin preguntas de datos, la caja solo da sus temperaturas y marchas.
            (0x7E1, [0x21, 0xA0]) => {
                let mut data = vec![0; 26];
                data[13] = 84 + 40;
                data[21] = if parked { 0 } else { drive.gear };
                Some([&[0x61, 0xA0][..], &data].concat())
            }
            (0x7C6, [0x22, 0xB0, 0x02]) => {
                let km = ACCENT_ODOMETER.to_be_bytes();
                Some([&[0x62, 0xB0, 0x02, 0, 0, 0, 0, 45, 126, km[1], km[2], km[3], 0, 0, 0][..]].concat())
            }
            (0x7C6 | 0x7B3 | 0x7D2 | 0x7E1, [0x19, 0x02, _]) => Some(vec![0x59, 0x02, 0xFF]),
            // El ABS solo entiende KWP2000: perdió la señal de una rueda, alguna vez.
            (0x7D1, [0x18, 0x00, 0xFF, 0x00]) => Some(vec![0x58, 1, 0x52, 0x00, 0x20]),
            (0x7D1, [0x19, ..]) => return None,
            (0x7E1 | 0x7C6 | 0x7B3 | 0x7D1 | 0x7D2 | 0x7D4, _) => None,
            _ => return None,
        };
        let refusal = if request[0] == 0x22 { 0x31 } else { 0x11 };
        Some((target + 8, vec![answer.unwrap_or_else(|| vec![0x7F, request[0], refusal])]))
    }

    fn answer(&mut self, request: &[u8]) -> Option<(u16, Vec<Vec<u8>>)> {
        let drive = self.drive(request);
        if drive.limp {
            // La caja volvió a fallar: sus códigos y el del motor aparecen de nuevo.
            self.cleared.clear();
        }
        let refuse = |code| vec![0x7F, request[0], code];
        let one = |id, message| Some((id, vec![message]));
        let clears = match (self.target, self.gearbox) {
            (0x7E0, _) | (0x7E1, GearboxSpeaks::ObdOnly) => request == [0x04],
            (0x7E1, GearboxSpeaks::Uds) => request == [0x14, 0xFF, 0xFF, 0xFF],
            (0x7E1 | 0x620, _) => request == [0x14, 0xFF, 0x00],
            _ => false,
        };
        if clears {
            let from = if self.target == 0x620 { 0x504 } else { self.target as u16 + 8 };
            if drive.rpm > 0.0 {
                return Some((from, vec![refuse(0x22)]));
            }
            self.cleared.insert(self.target);
            let echo = request.get(1..).unwrap_or_default();
            return Some((from, vec![[&[request[0] + 0x40], echo].concat()]));
        }
        let cleared = self.cleared.contains(&self.target);
        self.asked.lock().expect("registro del simulador").insert(self.target);
        if request == [0x09, 0x02] && self.target == 0x7E0 {
            return one(0x7E8, [&[0x49, 0x02, 0x01][..], self.vin.as_bytes()].concat());
        }
        match self.target {
            0x7E0 => one(0x7E8, engine(request, &drive, cleared).unwrap_or_else(|| refuse(0x11))),
            0x7E1 => {
                let body = match self.tcm_backup(request) {
                    Some(body) => body,
                    None => gearbox(self.gearbox, request, &drive, cleared).unwrap_or_else(|| refuse(0x11)),
                };
                one(0x7E9, body)
            }
            0x747 if self.jl_addresses => one(0x4C7, if request[0] == 0x18 { vec![0x58, 0x00] } else { refuse(0x11) }),
            0x749 if self.jl_addresses => one(0x4C9, shifter(request, (self.clock)())),
            0x784 if !self.jl_addresses => one(0x785, if request[0] == 0x18 { vec![0x58, 0x00] } else { refuse(0x11) }),
            0x788 if !self.jl_addresses => one(0x789, shifter(request, (self.clock)())),
            0x6A0 => one(
                0x514,
                match request {
                    [0x19, 0x02, _] => vec![0x59, 0x02, 0xFF],
                    // En décimas de kilómetro, entre otros datos.
                    [0x22, 0xF1, 0xB0] => {
                        [&[0x62, 0xF1, 0xB0, 0x03][..], &(ODOMETER * 10 + 4).to_be_bytes()[1..], &[0x5A]].concat()
                    }
                    [0x22, 0xF1, 0x87] => [&[0x62, 0xF1, 0x87][..], b"SIMULADOR2"].concat(),
                    [0x22, ..] => refuse(0x31),
                    // El segundo dato es la unidad: 0 kilómetros, 1 millas.
                    [0x21, 0x10] => {
                        vec![0x61, 0x10, 0x55, *self.units.lock().expect("unidades"), 0x66, 0x77, 0x88, 0x99, 0xAA]
                    }
                    [0x21, ..] => refuse(0x12),
                    [0x10, session] => {
                        self.configuring = *session == 0x92;
                        vec![0x50, *session]
                    }
                    [0x3B, 0x10, data @ ..] if self.configuring && data.len() == 7 => {
                        *self.units.lock().expect("unidades") = data[1];
                        vec![0x7B, 0x10]
                    }
                    _ => refuse(0x11),
                },
            ),
            // Uno que no está en la lista de la app.
            0x76A => one(
                0x4EA,
                match request {
                    [0x1A, 0x87] => [&[0x5A, 0x87][..], b"SIMULADOR EXTRA"].concat(),
                    [0x18, ..] => vec![0x58, 0x00],
                    _ => refuse(0x11),
                },
            ),
            // Se identifica, pero no contesta nada sobre códigos, como el real.
            0x622 if request == [0x1A, 0x87] => one(0x484, [&[0x5A, 0x87][..], b"SIMULADOR3"].concat()),
            // Contesta, pero no deja leer sus códigos.
            0x6E0 => one(0x51C, refuse(0x33)),
            // Tiene quemada la luz baja izquierda (B162C): aunque se borre, vuelve al tiro.
            // Rechaza la 18 02 igual que el TIPM real del JK 2012. Que conteste a la 18 00
            // es lo que manda la norma: al real todavía no se le ha preguntado. Pide tiempo antes de darlos.
            0x620 => {
                let frames = match request {
                    [0x10, session] => {
                        self.configuring = *session == 0x92;
                        vec![vec![0x50, *session]]
                    }
                    [0x21, 0x03] => vec![[&[0x61, 0x03][..], &self.lights].concat()],
                    // Sin sensores de presión, como un JK 2012 real.
                    [0x21, 0x0B] => vec![[&[0x61, 0x0B][..], &self.equipment].concat()],
                    [0x21, 0x0C] => {
                        vec![vec![0x61, 0x0C, 0x0C, 0x8A, 3, 0xE8, 0x0A, 0xA0, 9, 0xDD, 0xFF, 0xFF, 0, 0, 0x11, 0x1B, 0, 0, 0, 0, 0]]
                    }
                    [0x3B, ..] if !self.configuring => vec![refuse(0x80)],
                    [0x3B, ..] if self.lights_locked => vec![refuse(0x33)],
                    [0x3B, 0x03, data @ ..] if data.len() == 14 => {
                        self.lights.copy_from_slice(data);
                        vec![refuse(0x78), vec![0x7B, 0x03]]
                    }
                    [0x3B, 0x0B, data @ ..] if data.len() == 14 => {
                        self.equipment.copy_from_slice(data);
                        vec![vec![0x7B, 0x0B]]
                    }
                    [0x18, 0x02, ..] => vec![refuse(0x12)],
                    [0x18, ..] => vec![refuse(0x78), vec![0x58, 1, 0x96, 0x2C, 0x60]],
                    _ => vec![refuse(0x11)],
                };
                Some((0x504, frames))
            }
            _ => None,
        }
    }
}

impl Link for Simulator {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        for &byte in bytes {
            if byte == b'\r' {
                let line = String::from_utf8_lossy(&std::mem::take(&mut self.incoming)).into_owned();
                self.run_line(&line);
            } else {
                self.incoming.push(byte);
            }
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.outgoing.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let count = buffer.len().min(self.outgoing.len());
        for (slot, byte) in buffer.iter_mut().zip(self.outgoing.drain(..count)) {
            *slot = byte;
        }
        Ok(count)
    }
}

/// Un recorrido de un minuto que se repite: acelera, al pasar de 3ra a 4ta las RPM
/// se disparan, la caja queda en 2da, y termina detenido.
struct Drive {
    rpm: f64,
    kmh: f64,
    gear: u8,
    target: u8,
    limp: bool,
    pedal: f64,
}

impl Drive {
    const PARKED: Self = Self { rpm: 0.0, kmh: 0.0, gear: 1, target: 1, limp: false, pedal: 0.0 };
}

const RATIOS: [f64; 5] = [3.59, 2.19, 1.41, 1.00, 0.83];
const RPM_PER_KMH: f64 = 27.0;

impl Drive {
    fn at(seconds: f64) -> Self {
        const FAULT: f64 = 13.2;
        const LIMP: f64 = 14.6;
        let t = seconds.rem_euclid(60.0);
        let ramp = |from: f64, to: f64| ((t - from) / (to - from)).clamp(0.0, 1.0);
        let kmh = match t {
            t if t < LIMP => 88.0 * (1.0 - (1.0 - ramp(4.0, 26.0)).powi(2)),
            t if t < 30.0 => 65.0 - 20.0 * ramp(LIMP, 30.0),
            _ => 45.0 * (1.0 - ramp(30.0, 42.0)),
        };
        let limp = (LIMP..50.0).contains(&t);
        let gear = match kmh {
            _ if limp => 2,
            k if k < 15.0 => 1,
            k if k < 32.0 => 2,
            _ => 3,
        };
        let flare = if (FAULT..LIMP).contains(&t) {
            1100.0 * (std::f64::consts::PI * ramp(FAULT, LIMP)).sin()
        } else {
            0.0
        };
        let moving = kmh * RPM_PER_KMH * RATIOS[usize::from(gear - 1)];
        let idle = if t > 4.0 && t < 8.0 { 1500.0 } else { 790.0 };
        Self {
            rpm: moving.max(idle) + flare + 6.0 * (seconds * 7.0).sin(),
            kmh,
            gear,
            target: if (FAULT..LIMP).contains(&t) { 4 } else { gear },
            limp,
            pedal: if t > 4.0 && t < 30.0 { 34.0 } else { 0.0 },
        }
    }
}

fn engine(request: &[u8], drive: &Drive, cleared: bool) -> Option<Vec<u8>> {
    let status = |code: [u8; 2], sub, state| [&code[..], &[sub, state]].concat();
    if cleared {
        // Recién borrado: sin códigos ni foto, y con las revisiones y contadores en cero.
        match request {
            [0x01, 0x01] => return Some(vec![0x41, 0x01, 0x00, 0x6E, 0b1100_1001, 0b1100_1001]),
            [0x01, id @ (0x21 | 0x31 | 0x4D | 0x4E)] => return Some(vec![0x41, *id, 0, 0]),
            [0x01, 0x30] => return Some(vec![0x41, 0x30, 0]),
            [0x02, 0x02, frame] => return Some(vec![0x42, 0x02, *frame, 0, 0]),
            [0x07] => return Some(vec![0x47, 0x00]),
            [0x19, 0x02, _] => return Some(vec![0x59, 0x02, 0xFF]),
            [0x06, ..] => return None,
            _ => {}
        }
    }
    Some(match request {
        [0x01, 0x0C, 0x0D] => {
            [&[0x41, 0x0C][..], &engine_pid(0x0C, drive)?, &[0x0D], &engine_pid(0x0D, drive)?].concat()
        }
        [0x01, base] if base % 0x20 == 0 => {
            let known = PIDS.iter().map(|p| p.id).filter(|id| engine_pid(*id, drive).is_some());
            [&[0x41, *base][..], &support_list(*base, 0x60, known.chain([0x01, 0x1C]))].concat()
        }
        [0x01, id] => [&[0x41, *id][..], &engine_pid(*id, drive)?].concat(),
        [0x02, 0x02, frame] => vec![0x42, 0x02, *frame, 0x08, 0x50],
        [0x02, id, frame] => [&[0x42, *id, *frame][..], &engine_pid(*id, &Drive::at(14.0))?].concat(),
        [0x03] => vec![0x43, 0x00],
        [0x06, base] if base % 0x20 == 0 => {
            [&[0x46, *base][..], &support_list(*base, 0x80, [0x31, 0x85].into_iter())].concat()
        }
        [0x06, 0x31] => vec![0x46, 0x31, 0x01, 0x10, 0x00, 0x46, 0x00, 0x00, 0x00, 0x64],
        [0x06, 0x85] => vec![0x46, 0x85, 0x01, 0x10, 0x00, 0x9B, 0x00, 0x00, 0x00, 0x78],
        [0x07] => vec![0x47, 0x01, 0x08, 0x50],
        // Un código pendiente, y uno que el motor aún no ha evaluado.
        [0x19, 0x02, _] => [
            vec![0x59, 0x02, 0xFF],
            status([0x08, 0x50], 0x00, 0x04),
            status([0x07, 0x05], 0x00, 0x50),
        ]
        .concat(),
        [0x09, 0x04] => [&[0x49, 0x04, 0x01][..], b"SIMULADO-CAL-01\0"].concat(),
        [0x09, 0x06] => vec![0x49, 0x06, 0x01, 0xDE, 0xAD, 0xBE, 0xEF],
        [0x22, 0xF1, 0x87] => [&[0x62, 0xF1, 0x87][..], b"SIMULADOR1"].concat(),
        _ => return None,
    })
}

fn support_list(base: u8, last: u8, known: impl Iterator<Item = u8>) -> [u8; 4] {
    let mine = known.filter(|id| id.wrapping_sub(1) / 0x20 == base / 0x20);
    let bits = mine.fold(0u32, |bits, id| bits | 1 << (32 - u32::from(id - base)));
    (bits | u32::from(base < last)).to_be_bytes()
}

fn engine_pid(id: u8, drive: &Drive) -> Option<Vec<u8>> {
    let two = |v: f64| (v.round() as u16).to_be_bytes().to_vec();
    Some(match id {
        0x01 => vec![0x81, 0x0E, 0b1100_1001, 0b0100_0000],
        0x1C => vec![0x06],
        0x2C => vec![(drive.pedal * 1.2) as u8 + 20],
        0x2D => vec![126],
        0x04 => vec![(40.0 + drive.pedal * 3.0) as u8],
        0x05 => vec![88 + 40],
        0x0B => vec![(100.0 + drive.pedal * 2.0) as u8],
        0x0C => two(drive.rpm * 4.0),
        0x0D => vec![drive.kmh.round() as u8],
        0x0F => vec![31 + 40],
        0x10 => two(drive.rpm * 2.1),
        0x1F => two(612.0),
        0x21 => two(48.0),
        0x23 => two(3200.0 + drive.rpm * 2.0),
        0x2F => vec![158],
        0x30 => vec![6],
        0x31 => two(212.0),
        0x33 => vec![95],
        0x42 => two(if drive.rpm > 0.0 { 14_080.0 } else { 12_600.0 }),
        0x46 => vec![24 + 40],
        0x49 => vec![(drive.pedal * 2.55) as u8],
        0x4D => two(75.0),
        0x4E => two(2_940.0),
        0x5C => vec![96 + 40],
        0x5E => two(20.0 + drive.pedal * 5.0),
        0x61 | 0x62 => vec![(125.0 + drive.pedal * 1.6) as u8],
        0x63 => two(410.0),
        0x11 => vec![200],
        0x70 => [vec![0x02, 0, 0], two((100.0 + drive.pedal * 2.5) * 32.0), vec![0; 5]].concat(),
        0x78 => [vec![0x03], two(3_100.0 + drive.pedal * 60.0), two(2_700.0), vec![0; 4]].concat(),
        _ => return None,
    })
}

/// Una palanca que pasa de P a D cada tres segundos: algo que se mueva en el explorador.
fn shifter(request: &[u8], seconds: f64) -> Vec<u8> {
    let position = (seconds / 3.0) as u8 % 4;
    match request {
        [0x18, ..] => vec![0x58, 0x00],
        [0x21, 0x01] => vec![0x61, 0x01, 0x10, position, 0x5A],
        [0x21, 0x02] => vec![0x61, 0x02, 0x7D, 0x00],
        [0x21, _] => vec![0x7F, 0x21, 0x31],
        _ => vec![0x7F, request[0], 0x11],
    }
}

const GEARBOX_CODES: [([u8; 2], u8); 3] = [([0x07, 0x30], 0x60), ([0x07, 0x32], 0x20), ([0x07, 0x34], 0x20)];

fn gearbox(speaks: GearboxSpeaks, request: &[u8], drive: &Drive, cleared: bool) -> Option<Vec<u8>> {
    let codes = if cleared { &[][..] } else { &GEARBOX_CODES[..] };
    let count = codes.len() as u8;
    match (speaks, request) {
        (_, [0x03]) => Some([vec![0x43, count], codes.iter().flat_map(|c| c.0).collect()].concat()),
        // Supuesto: que solo conoce la 18 02, la única que se le ha preguntado a la real.
        (GearboxSpeaks::Kwp, [0x18, 0x00, ..]) => Some(vec![0x7F, 0x18, 0x12]),
        (GearboxSpeaks::Kwp, [0x18, ..]) => {
            let codes = codes.iter().flat_map(|(c, s)| [c[0], c[1], *s]).collect();
            Some([vec![0x58, count], codes].concat())
        }
        // Sale de fábrica en marzo de 2012 y nadie la ha actualizado.
        (GearboxSpeaks::Kwp, [0x1A, what]) => {
            let data = match what {
                0x86 => [&[0; 5][..], &[0x45, 0x11, 0x07, 0x12, 0, 0, 0, 0, 0x12, 0x03, 0x15]].concat(),
                0x87 => [&[0, 0, 0, 0, 0, 0x11, 0x45, 0x12, 0x07, 0x00][..], b"SIMULADOR1"].concat(),
                0x9A => vec![1, 0, 0, 0x12, 0x03, 0x15, 0, 0, 0, 0],
                0x9C => [&[1, 0, 0, 0, 0, 0, 0x12, 0x07, 0x00][..], b"SIMULADO07"].concat(),
                _ => return None,
            };
            Some([vec![0x5A, *what], data].concat())
        }
        (GearboxSpeaks::Uds, [0x22, 0xF1, what]) => {
            let data = match what {
                0x87 => b"SIMULADOR1".to_vec(),
                0x88 => b"SIMULADO07".to_vec(),
                0x99 => vec![0x20, 0x15, 0x06, 0x02],
                _ => return None,
            };
            Some([vec![0x62, 0xF1, *what], data].concat())
        }
        (GearboxSpeaks::ObdOnly, [0x09, 0x04]) => Some([&[0x49, 0x04, 0x01][..], b"SIMULADO-CAL-07\0"].concat()),
        (GearboxSpeaks::Kwp, [0x21, block]) => {
            Some([vec![0x61, *block], gearbox_block(*block, drive)?].concat())
        }
        (GearboxSpeaks::Uds, [0x19, 0x02, _]) => {
            let codes = codes.iter().flat_map(|(c, _)| [c[0], c[1], 0x00, 0x08]).collect();
            Some([vec![0x59, 0x02, 0xFF], codes].concat())
        }
        _ => None,
    }
}

fn gearbox_block(block: u8, drive: &Drive) -> Option<Vec<u8>> {
    let turbine = drive.rpm - 40.0;
    let mut data = vec![0u8; if block == 0x30 { 24 } else { 20 }];
    let mut put = |offset: usize, value: f64| {
        data[offset..offset + 2].copy_from_slice(&(value.max(0.0) as u16).to_be_bytes());
    };
    match block {
        0x30 => {
            put(0, 40.0);
            put(16, drive.kmh * RPM_PER_KMH);
            data[10] = drive.target << 4 | drive.gear;
            data[11] = 132;
            data[21] = u8::from(drive.limp) << 1;
        }
        0x31 => {
            // En 1ra (y 5ta) el sensor N3 no gira y N2 lo hace más lento.
            let first = drive.gear == 1;
            put(0, if first { turbine / 1.64 } else { turbine });
            put(2, if first { 0.0 } else { turbine });
            put(4, turbine);
            put(6, drive.rpm);
            for wheel in 0..4 {
                put(8 + wheel * 2, drive.kmh * 7.0);
            }
        }
        0x33 => {
            put(2, if drive.target == drive.gear { 0.0 } else { 3_200.0 });
            put(4, if drive.limp { 12_000.0 } else { 5_400.0 });
        }
        _ => return None,
    }
    Some(data)
}
