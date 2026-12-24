//! Conversación con el adaptador: cualquiera compatible con ELM327. Probado con un vLinker FS.

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use crate::link::Link;
use crate::vehicle::{Family, Generation};
use crate::request::{ClearOrder, ReadRequest, Request};

/// Órdenes para el adaptador mismo; no llegan al auto. Es una lista cerrada, sin
/// "texto libre", para que tampoco se pueda reconfigurar el adaptador para siempre.
#[derive(Clone, Copy, Debug)]
enum Setup {
    Reset,
    EchoOff,
    LinefeedsOff,
    SpacesOff,
    HeadersOn,
    CanFormatting,
    Network(Network),
    AdaptiveTiming,
    AnswerTimeout,
    Identify,
    IdentifyExtended,
    Voltage,
    /// Los tres bits altos de una dirección de 29 bits.
    Priority(u32),
    SendTo(u32),
    ListenTo(u32),
    /// Para los que comparten dirección: el byte que dice a cuál va. Vacío, deja de usarse.
    Extended(Option<u8>),
    FlowControlTo(u32),
    FlowControlData(Option<u8>),
    FlowControlManual,
    /// Quién le contesta a quién, para mandar un mensaje largo por partes.
    LongMessagePair(Address),
}

impl Setup {
    fn text(self) -> String {
        match self {
            Self::Reset => "ATZ".into(),
            Self::EchoOff => "ATE0".into(),
            Self::LinefeedsOff => "ATL0".into(),
            Self::SpacesOff => "ATS0".into(),
            Self::HeadersOn => "ATH1".into(),
            Self::CanFormatting => "ATCAF1".into(),
            Self::Network(network) => network.order().into(),
            Self::AdaptiveTiming => "ATAT1".into(),
            Self::AnswerTimeout => "ATST64".into(), // 100 × 4 ms = 0,4 s
            Self::Identify => "ATI".into(),
            Self::IdentifyExtended => "STI".into(),
            Self::Voltage => "ATRV".into(),
            Self::Priority(id) => format!("ATCP{:02X}", id >> 24),
            Self::SendTo(id) if id > SHORT => format!("ATSH{:06X}", id & 0xFF_FFFF),
            Self::SendTo(id) => format!("ATSH{id:03X}"),
            Self::ListenTo(id) => format!("ATCRA{}", full(id)),
            Self::Extended(Some(to)) => format!("ATCEA{to:02X}"),
            Self::Extended(None) => "ATCEA".into(),
            Self::FlowControlTo(id) => format!("ATFCSH{}", full(id)),
            Self::FlowControlData(Some(to)) => format!("ATFCSD{to:02X}300000"),
            Self::FlowControlData(None) => "ATFCSD300000".into(),
            Self::FlowControlManual => "ATFCSM1".into(),
            Self::LongMessagePair(a) => format!("STCFCPA{:03X},{:03X}", a.tx, a.rx),
        }
    }
}

/// La dirección más alta de las de 11 bits. Las que pasan de ahí son de 29.
const SHORT: u32 = 0x7FF;

fn full(id: u32) -> String {
    if id > SHORT { format!("{id:08X}") } else { format!("{id:03X}") }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// El módulo no contestó nada.
    NoAnswer,
    /// Contestó que no: `(servicio, motivo)`.
    Refused(u8, u8),
    /// Pidió tiempo ("respuesta pendiente") y no alcanzó a contestar.
    StillPending,
    /// Llegó algo, pero cortado o con errores. Nunca se muestra como dato.
    Garbled(String),
    /// El adaptador no logra hablar con el auto.
    Bus(String),
    /// Falla del adaptador o del cable.
    Adapter(String),
}

impl RequestError {
    /// Fallas en las que no tiene sentido seguir preguntando.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::Adapter(_))
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAnswer => write!(f, "sin respuesta"),
            Self::Refused(service, code) => {
                write!(f, "rechazó el pedido {service:02X}: {}", refusal_text(*code))
            }
            Self::StillPending => write!(f, "pidió más tiempo y no contestó"),
            Self::Garbled(why) => write!(f, "respuesta incompleta: {why}"),
            Self::Bus(why) => write!(f, "sin comunicación con el auto ({why})"),
            Self::Adapter(why) => write!(f, "problema con el adaptador: {why}"),
        }
    }
}

impl std::error::Error for RequestError {}

fn refusal_text(code: u8) -> String {
    let text = match code {
        0x10 => "rechazo general",
        0x11 => "no conoce este servicio",
        0x12 => "no conoce esta variante",
        0x13 => "formato incorrecto",
        0x21 => "ocupado",
        0x22 => "condiciones no adecuadas",
        0x31 => "no tiene ese dato",
        0x33 => "protegido con clave",
        0x7E..=0x80 => "exige abrir una sesión de diagnóstico, que esta versión no hace",
        _ => return format!("motivo {code:02X}"),
    };
    format!("{text} ({code:02X})")
}

/// Direcciones CAN de un módulo: a cuál se le pregunta y desde cuál contesta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    pub tx: u32,
    pub rx: u32,
    /// En BMW y algunos Toyota, varios computadores comparten dirección y este byte los distingue.
    pub ext: Option<u8>,
    pub bus: Bus,
}

impl Address {
    pub const fn new(tx: u32, rx: u32) -> Self {
        Self { tx, rx, ext: None, bus: Bus::Main }
    }

    /// Como manda la norma: contesta ocho más arriba.
    pub const fn plus8(tx: u32) -> Self {
        Self::new(tx, tx + 8)
    }

    /// La forma de la norma en los autos de 29 bits.
    pub const fn wide(unit: u8) -> Self {
        let unit = unit as u32;
        Self::new(0x18DA_00F1 | unit << 8, 0x18DA_F100 | unit)
    }
}

/// Las redes que llegan al conector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    /// La de las patas 6 y 14. Todo auto con OBD por CAN la tiene.
    Main,
    /// La de las patas 3 y 11, a 125 kbit/s, que tienen algunos. Solo la alcanzan los
    /// adaptadores con órdenes ST (vLinker FS, OBDLink MX+ y EX).
    Second,
}

/// Cómo se habla en la red: su velocidad y el largo de sus direcciones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Network {
    Fast11,
    Fast29,
    Slow11,
    Slow29,
    Second,
}

impl Network {
    fn order(self) -> &'static str {
        match self {
            Self::Fast11 => "ATSP6",
            Self::Fast29 => "ATSP7",
            Self::Slow11 => "ATSP8",
            Self::Slow29 => "ATSP9",
            Self::Second => "STP53",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterInfo {
    pub name: String,
    pub voltage: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Sent,
    Received,
}

type TrafficLog = Box<dyn FnMut(Direction, &str) + Send>;

pub struct Adapter {
    link: Box<dyn Link>,
    traffic: TrafficLog,
    target: Option<Address>,
    /// El byte de dirección que el adaptador tiene puesto ahora.
    extended: Option<u8>,
    out_of_step: bool,
    network: Network,
    /// Hay autos con la red a 250 kbit/s, la mitad de lo común.
    pub(crate) slow: bool,
    /// Falso si el adaptador, o el auto, no tiene la segunda red.
    pub(crate) second_bus: bool,
    /// Qué auto es, si ya se le preguntó.
    pub(crate) family: Option<Family>,
    /// Lo que dijo la persona. Vale solo si el chasis no lo aclara.
    pub(crate) assumed: Option<Family>,
    /// Qué Wrangler es, si ya se sabe. De eso depende dónde está cada computador.
    pub(crate) generation: Option<Generation>,
    /// Los que en este auto están en otra dirección: la de la lista, y la que vale.
    pub(crate) moved: BTreeMap<u32, Address>,
}

const COMMAND_LIMIT: Duration = Duration::from_millis(1500);
const REQUEST_LIMIT: Duration = Duration::from_secs(6);

impl Adapter {
    /// Prepara el adaptador. Falla si al otro lado no hay algo compatible con ELM327.
    pub fn start(link: Box<dyn Link>, traffic: TrafficLog) -> Result<(Self, AdapterInfo), String> {
        let mut adapter = Self {
            link,
            traffic,
            target: None,
            extended: None,
            out_of_step: true,
            network: Network::Fast11,
            slow: false,
            second_bus: true,
            family: None,
            assumed: None,
            generation: None,
            moved: BTreeMap::new(),
        };
        let banner = adapter
            .exchange(&Setup::Reset.text(), Duration::from_secs(3))
            .map_err(|e| e.to_string())?;
        for step in [Setup::EchoOff, Setup::HeadersOn, Setup::Network(Network::Fast11)] {
            adapter.setup(step).map_err(|e| e.to_string())?;
        }
        // Comodidades: los adaptadores baratos no las tienen todas, y sin ellas igual se puede leer.
        for step in [
            Setup::LinefeedsOff,
            Setup::SpacesOff,
            Setup::CanFormatting,
            Setup::AdaptiveTiming,
            Setup::AnswerTimeout,
        ] {
            adapter.prefer(step).map_err(|e| e.to_string())?;
        }
        let basic = adapter.ask(Setup::Identify).unwrap_or_else(|| banner.trim().to_owned());
        let name = match adapter.ask(Setup::IdentifyExtended) {
            Some(extended) => format!("{basic} / {extended}"),
            None => basic,
        };
        let voltage = adapter.ask(Setup::Voltage);
        Ok((adapter, AdapterInfo { name, voltage }))
    }

    /// ¿Este auto usa direcciones de 29 bits?
    pub fn is_wide(&self) -> bool {
        self.moved.values().any(|a| a.tx > SHORT)
    }

    pub fn family(&self) -> Option<Family> {
        self.family
    }

    /// Dónde está de verdad en este auto.
    pub fn resolve(&self, address: Address) -> Address {
        self.moved.get(&address.tx).copied().filter(|_| address.ext.is_none()).unwrap_or(address)
    }

    pub fn voltage(&mut self) -> Option<String> {
        self.ask(Setup::Voltage)
    }

    /// Envía una lectura a un módulo y devuelve la respuesta completa y verificada.
    pub fn request(&mut self, to: Address, request: &ReadRequest) -> Result<Vec<u8>, RequestError> {
        self.deliver(to, request)
    }

    /// Manda borrar los códigos de un módulo. Quien revisa si corresponde es [`crate::clear`].
    pub(crate) fn clear(&mut self, to: Address, order: ClearOrder) -> Result<(), RequestError> {
        self.deliver(to, &order).map(drop)
    }

    /// Para el respaldo de la TCM: abre sesión, pide la llave y lee memoria. Qué se envía lo
    /// decide [`crate::backup`], que no arma nada que escriba en el auto.
    pub(crate) fn converse(&mut self, to: Address, request: &dyn Request) -> Result<Vec<u8>, RequestError> {
        self.deliver(to, request)
    }

    /// Manda, una sola vez, un mensaje que no cabe en un trozo CAN. Necesita un adaptador con
    /// órdenes ST (vLinker, OBDLink); si no las entiende, no sale nada hacia el auto.
    /// El único que lo usa es [`crate::settings`].
    pub(crate) fn write_long(&mut self, to: Address, request: &dyn Request) -> Result<(), RequestError> {
        let to = self.resolve(to);
        self.select(to)?;
        self.setup(Setup::LongMessagePair(to))?;
        let text = self.exchange(&format!("STPXD:{}", request.hex()), REQUEST_LIMIT)?;
        interpret(&text, to, request).map(drop)
    }

    fn deliver(&mut self, to: Address, request: &dyn Request) -> Result<Vec<u8>, RequestError> {
        let to = self.resolve(to);
        if to.bus == Bus::Second && !self.second_bus {
            return Err(RequestError::NoAnswer);
        }
        self.select(to)?;
        let mut outcome = Err(RequestError::StillPending);
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(300));
            }
            let text = self.exchange(&request.hex(), REQUEST_LIMIT)?;
            outcome = interpret(&text, to, request);
            if outcome != Err(RequestError::StillPending) {
                break;
            }
        }
        // Que falle la segunda red no dice nada de la principal: ese auto no la tiene.
        if to.bus == Bus::Second && matches!(outcome, Err(RequestError::Bus(_))) {
            self.second_bus = false;
            return Err(RequestError::NoAnswer);
        }
        outcome
    }

    fn select(&mut self, to: Address) -> Result<(), RequestError> {
        if self.target == Some(to) && self.network == self.network_of(to) {
            return Ok(());
        }
        // Mientras no terminen los pasos no hay destino válido.
        self.target = None;
        self.switch(self.network_of(to))?;
        if to.tx > SHORT {
            self.setup(Setup::Priority(to.tx))?;
        }
        self.setup(Setup::SendTo(to.tx))?;
        // Sin este byte la pregunta le llegaría a otro, así que no es opcional.
        if to.ext != self.extended {
            if !self.prefer(Setup::Extended(to.ext))? {
                return Err(RequestError::NoAnswer);
            }
            self.extended = to.ext;
        }
        // Sin filtro igual se descarta lo que no es del computador. Sin control de flujo propio,
        // el adaptador usa el de la norma; si no alcanza, la respuesta queda cortada y se avisa.
        for step in [
            Setup::ListenTo(to.rx),
            Setup::FlowControlTo(to.tx),
            Setup::FlowControlData(to.ext),
            Setup::FlowControlManual,
        ] {
            self.prefer(step)?;
        }
        self.target = Some(to);
        Ok(())
    }

    fn network_of(&self, to: Address) -> Network {
        match (to.bus, to.tx > SHORT, self.slow) {
            (Bus::Second, ..) => Network::Second,
            (Bus::Main, false, false) => Network::Fast11,
            (Bus::Main, true, false) => Network::Fast29,
            (Bus::Main, false, true) => Network::Slow11,
            (Bus::Main, true, true) => Network::Slow29,
        }
    }

    /// Cambia de red. Si el adaptador no sabe hacerlo, sigue en la que estaba.
    fn switch(&mut self, network: Network) -> Result<(), RequestError> {
        if self.network == network {
            return Ok(());
        }
        if network != Network::Second {
            self.setup(Setup::Network(network))?;
        } else if !self.prefer(Setup::Network(network))? {
            self.second_bus = false;
            return Err(RequestError::NoAnswer);
        }
        self.network = network;
        Ok(())
    }

    /// Un ajuste del que se puede prescindir. Contesta si el adaptador lo aceptó.
    fn prefer(&mut self, step: Setup) -> Result<bool, RequestError> {
        Ok(self.exchange(&step.text(), COMMAND_LIMIT)?.contains("OK"))
    }

    fn setup(&mut self, step: Setup) -> Result<(), RequestError> {
        let command = step.text();
        let answer = self.exchange(&command, COMMAND_LIMIT)?;
        if answer.contains("OK") {
            Ok(())
        } else {
            Err(RequestError::Adapter(format!("no aceptó {command} (contestó «{}»)", answer.trim())))
        }
    }

    fn ask(&mut self, step: Setup) -> Option<String> {
        let answer = self.exchange(&step.text(), COMMAND_LIMIT).ok()?;
        let line = answer.lines().map(str::trim).rfind(|l| !l.is_empty())?;
        (!line.contains('?')).then(|| line.to_owned())
    }

    /// Envía una línea y espera el signo `>` con que el adaptador dice "listo".
    fn exchange(&mut self, line: &str, limit: Duration) -> Result<String, RequestError> {
        let broken = |e: std::io::Error| RequestError::Adapter(format!("se cortó la conexión ({e})"));
        if self.out_of_step {
            // Vacía lo que haya quedado de antes, para no confundirlo con esta respuesta.
            self.link.send(b"\r").map_err(broken)?;
            self.read_until_prompt(Duration::from_millis(400)).map_err(broken)?;
            self.out_of_step = false;
        }
        (self.traffic)(Direction::Sent, line);
        self.link.send(format!("{line}\r").as_bytes()).map_err(broken)?;
        let (text, complete) = self.read_until_prompt(limit).map_err(broken)?;
        (self.traffic)(Direction::Received, &text.lines().collect::<Vec<_>>().join(" | "));
        if !complete {
            self.out_of_step = true;
            return Err(RequestError::Adapter(format!("no contestó a {line}")));
        }
        Ok(text)
    }

    fn read_until_prompt(&mut self, limit: Duration) -> std::io::Result<(String, bool)> {
        let deadline = Instant::now() + limit;
        let mut text = String::new();
        let mut buffer = [0u8; 512];
        while Instant::now() < deadline {
            let count = self.link.receive(&mut buffer)?;
            for &byte in &buffer[..count] {
                match byte {
                    b'>' => return Ok((tidy(&text), true)),
                    0 => {} // el manual del ELM327 indica ignorar los ceros
                    b'\r' | b'\n' => text.push('\n'),
                    _ => text.push(char::from(byte)),
                }
            }
        }
        Ok((tidy(&text), false))
    }
}

fn tidy(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Convierte el texto del adaptador en la respuesta del módulo.
fn interpret(text: &str, from: Address, request: &dyn Request) -> Result<Vec<u8>, RequestError> {
    let upper = text.to_ascii_uppercase();
    let has = |words: &[&str]| words.iter().find(|w| upper.contains(**w)).map(|w| (*w).to_owned());

    if let Some(why) = has(&["<RX ERROR", "DATA ERROR", "BUFFER FULL", "STOPPED"]) {
        return Err(RequestError::Garbled(why));
    }
    if let Some(why) = has(&[
        "UNABLE TO CONNECT", "CAN ERROR", "BUS ERROR", "BUS BUSY", "FB ERROR", "ACT ALERT", "LV RESET",
        "LP ALERT",
    ]) {
        return Err(RequestError::Bus(why));
    }

    let messages = reassemble(&upper, from).map_err(RequestError::Garbled)?;
    let mut failure = None;
    for message in messages {
        if let [0x7F, service, code, ..] = message[..] {
            if service == request.service() {
                failure = Some(match code {
                    0x78 => RequestError::StillPending,
                    _ => RequestError::Refused(service, code),
                });
            }
        } else if request.is_answered_by(&message) {
            return Ok(message);
        }
    }
    if let Some(failure) = failure {
        return Err(failure);
    }
    if upper.contains('?') {
        return Err(RequestError::Adapter(format!("no entendió {}", request.hex())));
    }
    Err(RequestError::NoAnswer)
}

/// Une los trozos de un mensaje largo (ISO-TP). Si falta uno, es un error:
/// media lista de códigos parecería una lista completa.
fn reassemble(text: &str, from: Address) -> Result<Vec<Vec<u8>>, String> {
    struct Partial {
        data: Vec<u8>,
        total: usize,
        next: u8,
    }
    let mut messages = Vec::new();
    let mut partial: Option<Partial> = None;

    for (id, mut data) in text.lines().filter_map(parse_frame) {
        if id != from.rx {
            continue;
        }
        // Con dirección extendida, el primer byte dice para quién es, no trae datos.
        if from.ext.is_some() && !data.is_empty() {
            data.remove(0);
        }
        let Some(&first) = data.first() else { continue };
        match first >> 4 {
            0 => {
                let length = usize::from(first & 0x0F);
                let body = data.get(1..1 + length).filter(|b| !b.is_empty());
                messages.push(body.ok_or("largo imposible")?.to_vec());
            }
            1 => {
                if partial.is_some() {
                    return Err("empezó otro mensaje antes de terminar el anterior".into());
                }
                let second = *data.get(1).ok_or("primer trozo cortado")?;
                partial = Some(Partial {
                    total: usize::from(first & 0x0F) << 8 | usize::from(second),
                    data: data[2..].to_vec(),
                    next: 1,
                });
            }
            2 => {
                let mut p = partial.take().ok_or("llegó un trozo suelto")?;
                if first & 0x0F != p.next {
                    return Err(format!("falta el trozo {:X}", p.next));
                }
                p.data.extend_from_slice(&data[1..]);
                p.next = (p.next + 1) & 0x0F;
                if p.data.len() >= p.total {
                    p.data.truncate(p.total);
                    messages.push(p.data);
                } else {
                    partial = Some(p);
                }
            }
            _ => {}
        }
    }
    match partial {
        Some(p) => Err(format!("llegaron {} de {} bytes", p.data.len(), p.total)),
        None => Ok(messages),
    }
}

/// "7E9037F1812" → (0x7E9, [03, 7F, 18, 12]). Lo que no es un mensaje CAN da `None`. Con tres
/// dígitos de dirección el largo es impar; con los ocho de 29 bits, par.
fn parse_frame(line: &str) -> Option<(u32, Vec<u8>)> {
    let digits: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    let start = if digits.len() % 2 == 1 { 3 } else { 8 };
    let is_frame = (start + 2..=start + 16).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_hexdigit());
    if !is_frame {
        return None;
    }
    let id = u32::from_str_radix(&digits[..start], 16).ok()?;
    let data = (start..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16))
        .collect::<Result<_, _>>()
        .ok()?;
    Some((id, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(bytes: &[u8]) -> ReadRequest {
        ReadRequest::new(bytes).unwrap()
    }

    #[test]
    fn single_frame_ignores_padding_and_other_modules() {
        let text = "7E80441000000AAAAAA\n7E905580107302055AA";
        assert_eq!(
            interpret(text, Address::new(0, 0x7E9), &ask(&[0x18, 2, 0xFF, 0])),
            Ok(vec![0x58, 0x01, 0x07, 0x30, 0x20])
        );
    }

    #[test]
    fn long_answers_are_joined_in_order() {
        let text = "7E8101449020153314D\n7E821554C4144305230\n7E82230303030303030";
        let vin = interpret(text, Address::new(0, 0x7E8), &ask(&[0x09, 0x02])).unwrap();
        assert_eq!(&vin[3..], b"S1MULAD0R00000000");
    }

    #[test]
    fn a_missing_piece_is_an_error_not_a_short_list() {
        let skipped = "7E91011580507306007\n7E92207346007366007";
        let cut = "7E91011580507306007\n7E92132600734600736";
        for text in [skipped, cut] {
            let result = interpret(text, Address::new(0, 0x7E9), &ask(&[0x18, 2, 0xFF, 0]));
            assert!(matches!(result, Err(RequestError::Garbled(_))), "{result:?}");
        }
    }

    #[test]
    fn pending_then_answer_uses_the_answer() {
        let r = ask(&[0x18, 2, 0xFF, 0]);
        assert_eq!(interpret("504037F1878\n504025800", Address::new(0, 0x504), &r), Ok(vec![0x58, 0x00]));
        assert_eq!(interpret("504037F1878", Address::new(0, 0x504), &r), Err(RequestError::StillPending));
    }

    #[test]
    fn refusals_and_adapter_messages() {
        let r = ask(&[0x21, 0x30]);
        assert_eq!(interpret("7E9037F2111", Address::new(0, 0x7E9), &r), Err(RequestError::Refused(0x21, 0x11)));
        assert_eq!(interpret("NO DATA", Address::new(0, 0x7E9), &r), Err(RequestError::NoAnswer));
        assert!(matches!(interpret("CAN ERROR", Address::new(0, 0x7E9), &r), Err(RequestError::Bus(_))));
        assert!(matches!(interpret("7E90261 <RX ERROR", Address::new(0, 0x7E9), &r), Err(RequestError::Garbled(_))));
        assert!(matches!(interpret("?", Address::new(0, 0x7E9), &r), Err(RequestError::Adapter(_))));
        // Una respuesta atrasada a otra pregunta no sirve como respuesta a esta.
        assert_eq!(interpret("7E90361310A", Address::new(0, 0x7E9), &r), Err(RequestError::NoAnswer));
    }

    #[test]
    fn long_and_shared_addresses() {
        let r = ask(&[0x22, 0xF1, 0x90]);
        let wide = interpret("18DAF1100462F19041\n18DAF1280462F19042", Address::wide(0x10), &r);
        assert_eq!(wide, Ok(vec![0x62, 0xF1, 0x90, 0x41]));
        let shared = Address { ext: Some(0x12), ..Address::new(0x6F1, 0x612) };
        assert_eq!(interpret("612F10462F19041", shared, &r), Ok(vec![0x62, 0xF1, 0x90, 0x41]));
        assert_eq!(Setup::SendTo(0x18DA_10F1).text(), "ATSHDA10F1");
        assert_eq!(Setup::ListenTo(0x18DA_F110).text(), "ATCRA18DAF110");
        assert_eq!(Setup::Priority(0x18DA_10F1).text(), "ATCP18");
    }
}
