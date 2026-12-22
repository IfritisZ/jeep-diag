//! Explorador: pregunta a un módulo, uno por uno, qué datos tiene, y después los
//! vuelve a leer para mostrar cuáles cambian.
//!
//! El fabricante no publica qué significa cada dato. Esto los encuentra sin
//! diccionario: si al mover la palanca cambia un solo byte, ese byte es la palanca.

use crate::elm::{Adapter, RequestError};
use crate::pids;
use crate::request::hex;
use crate::vehicle::{Module, PCM, read};

/// Un dato que el módulo entrega, con sus bytes tal cual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub question: Vec<u8>,
    pub data: Vec<u8>,
}

impl Finding {
    pub fn label(&self) -> String {
        hex(&self.question)
    }
}

/// Los airbags quedan fuera por prudencia, aunque estas preguntas solo leen.
pub fn is_allowed(module: &Module) -> bool {
    module.short != "ORC"
}

/// Las preguntas, agrupadas por servicio.
pub fn questions() -> [Vec<Vec<u8>>; 3] {
    [
        (0x01..=0xFFu8).map(|id| vec![0x21, id]).collect(),
        (0x80..=0x9Fu8).map(|id| vec![0x1A, id]).collect(),
        (0x00..=0xFFu8).map(|id| vec![0x22, 0xF1, id]).collect(),
    ]
}

/// Hace una pregunta. `None` si el módulo no tiene ese dato.
pub fn ask(adapter: &mut Adapter, module: &Module, question: &[u8]) -> Result<Answer, RequestError> {
    match adapter.request(module.address, &read(question)) {
        Ok(response) => Ok(Answer::Data(response[question.len()..].to_vec())),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        // "No conozco este servicio", o que exige una sesión: preguntar el resto es perder tiempo.
        Err(RequestError::Refused(_, 0x11 | 0x7E | 0x7F | 0x80)) => Ok(Answer::NoService),
        Err(RequestError::NoAnswer) => Ok(Answer::Silence),
        Err(_) => Ok(Answer::Nothing),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Data(Vec<u8>),
    Nothing,
    NoService,
    Silence,
}

/// Explorar son cientos de preguntas: se hace detenido. Si el motor no informa la
/// velocidad, no se da por hecho que lo esté.
pub fn is_stopped(adapter: &mut Adapter) -> Result<bool, RequestError> {
    let speed = pids::optional(adapter.request(PCM.address, &read(&[0x01, 0x0D])))?;
    Ok(speed.and_then(|r| r.get(2).copied()).is_some_and(|kmh| kmh == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::MODULES;

    #[test]
    fn every_question_is_a_read() {
        let all = questions();
        for question in all.iter().flatten() {
            read(question);
        }
        assert_eq!(all.iter().map(Vec::len).sum::<usize>(), 255 + 32 + 256);
    }

    #[test]
    fn airbags_are_left_alone() {
        let excluded: Vec<_> = MODULES.iter().filter(|m| !is_allowed(m)).map(|m| m.short).collect();
        assert_eq!(excluded, ["ORC"]);
    }
}
