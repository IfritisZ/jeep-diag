//! Explorer: asks a module, one by one, which data it has, and then reads them again to show which ones
//! change.
//!
//! The manufacturer does not publish what each value means. This finds them without a dictionary: if moving
//! the shifter changes a single byte, that byte is the shifter.

use crate::elm::{Adapter, RequestError};
use crate::pids;
use crate::request::hex;
use crate::vehicle::{Module, PCM, read};

/// A value the module returns, with its raw bytes.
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

/// The airbags are left out as a precaution, even though these questions only read.
pub fn is_allowed(module: &Module) -> bool {
    !module.is_airbag()
}

/// The questions, grouped by service.
pub fn questions() -> [Vec<Vec<u8>>; 3] {
    [
        (0x01..=0xFFu8).map(|id| vec![0x21, id]).collect(),
        (0x80..=0x9Fu8).map(|id| vec![0x1A, id]).collect(),
        (0x00..=0xFFu8).map(|id| vec![0x22, 0xF1, id]).collect(),
    ]
}

/// Asks one question. `None` if the module does not have that value.
pub fn ask(adapter: &mut Adapter, module: &Module, question: &[u8]) -> Result<Answer, RequestError> {
    match adapter.request(module.address, &read(question)) {
        Ok(response) => Ok(Answer::Data(response[question.len()..].to_vec())),
        Err(e) if e.is_fatal() || matches!(e, RequestError::Bus(_)) => Err(e),
        // "I do not know this service", or it requires a session: asking the rest wastes time.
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

/// Exploring means hundreds of questions: it is done while stopped. If the engine does not report the speed,
/// it is not assumed to be stopped.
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
