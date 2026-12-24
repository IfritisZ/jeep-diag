//! Lo que la app ha aprendido de un auto en particular: qué datos entrega cada
//! computador, qué nombre les puso la persona y qué otros computadores tiene.
//!
//! Cumple el papel de las definiciones que otros programas bajan de su servidor, pero
//! sale de leer el auto mismo. Es un archivo de texto por número de chasis, para que
//! lo de un auto nunca se mezcle con lo de otro.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use crate::explore::{self, Finding};
use crate::learn::{self, Learned};
use crate::request::{ReadRequest, hex};
use crate::vehicle;

/// Un dato en bruto al que la persona le puso nombre.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub module: String,
    pub question: Vec<u8>,
    /// Desde qué byte de la respuesta, contando desde cero.
    pub offset: usize,
    /// Cuántos bytes ocupa, de uno a cuatro.
    pub length: usize,
    pub factor: f64,
    pub add: f64,
    pub unit: String,
    pub name: String,
}

impl Named {
    pub fn value(&self, data: &[u8]) -> Option<f64> {
        let bytes = data.get(self.offset..self.offset + self.length)?;
        let raw = bytes.iter().fold(0.0, |sum, b| sum * 256.0 + f64::from(*b));
        Some(raw * self.factor + self.add)
    }

    /// El mismo lugar del mismo computador.
    pub fn same_place(&self, other: &Self) -> bool {
        (&self.module, &self.question, self.offset) == (&other.module, &other.question, other.offset)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knowledge {
    /// Preguntas que cada computador sí contestó, por sigla.
    pub questions: BTreeMap<String, Vec<Vec<u8>>>,
    pub names: Vec<Named>,
    /// La marca y el modelo que eligió la persona, si el chasis no lo decía.
    pub car: Option<(String, String)>,
    /// Computadores encontrados fuera de la lista de la app, por su dirección.
    pub others: Vec<u16>,
    /// Cómo estaba configurada la central la primera vez que se leyó. No se pisa nunca.
    pub config: crate::settings::Config,
    /// La foto de cada computador antes de cambiarle algo, para aprender qué dato es.
    pub photos: BTreeMap<String, Vec<Finding>>,
    pub learned: Vec<Learned>,
    /// Líneas que esta versión no entiende. Se conservan al guardar.
    rest: Vec<String>,
}

impl Knowledge {
    pub fn parse(text: &str) -> Self {
        let mut known = Self::default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if known.take(line).is_none() {
                known.rest.push(line.to_owned());
            }
        }
        known
    }

    fn take(&mut self, line: &str) -> Option<()> {
        let fields: Vec<&str> = line.split(';').collect();
        match fields[..] {
            ["computador", address] => {
                let address = u16::from_str_radix(address, 16).ok()?;
                vehicle::other(address, vehicle::Family::Other)?;
                self.add_other(address);
            }
            ["auto", brand, model] => {
                vehicle::Family::chosen(brand, model)?;
                self.car = Some((brand.to_owned(), model.to_owned()));
            }
            ["foto", module, question, data] => {
                vehicle::find(module).filter(|m| learn::is_allowed(m))?;
                let found = Finding { question: question_from(module, question)?, data: bytes_from(data)? };
                self.photos.entry(module.to_owned()).or_default().push(found);
            }
            ["opcion", module, block, length, byte, before, after, name] => {
                let hex = |text| u8::from_str_radix(text, 16).ok();
                let learned = Learned {
                    module: module.to_owned(),
                    block: hex(block)?,
                    length: length.parse().ok()?,
                    byte: byte.parse().ok()?,
                    before: hex(before)?,
                    after: hex(after)?,
                    name: name.to_owned(),
                };
                learned.is_valid().then(|| self.learn(learned))?;
            }
            ["config", block, data] => {
                let mut bytes = bytes_from(&format!("{block}{data}"))?;
                let block = (block.len() == 2).then(|| bytes.remove(0))?;
                self.config.entry(block).or_insert(bytes);
            }
            ["dato", module, question] => {
                let question = question_from(module, question)?;
                self.questions.entry(module.to_owned()).or_default().push(question);
            }
            ["nombre", module, question, offset, length, factor, add, unit, name] => self.names.push(Named {
                module: module.to_owned(),
                question: question_from(module, question)?,
                offset: offset.parse().ok()?,
                length: length.parse().ok().filter(|l| (1..=4).contains(l))?,
                factor: finite(factor)?,
                add: finite(add)?,
                unit: unit.to_owned(),
                name: name.to_owned(),
            }),
            _ => return None,
        }
        Some(())
    }

    pub fn text(&self) -> String {
        let mut lines = vec![
            "# Lo que openOBD ha aprendido leyendo este auto. Se puede copiar a otro computador.".to_owned(),
            "# computador;direccion   dato;modulo;pregunta".to_owned(),
            "# nombre;modulo;pregunta;byte;largo;multiplicar;sumar;unidad;nombre".to_owned(),
        ];
        lines.extend(self.car.iter().map(|(brand, model)| format!("auto;{brand};{model}")));
        lines.extend(self.others.iter().map(|a| format!("computador;{a:03X}")));
        lines.extend(self.config.iter().map(|(block, data)| format!("config;{block:02X};{}", hex(data))));
        for (module, questions) in &self.questions {
            lines.extend(questions.iter().map(|q| format!("dato;{module};{}", hex(q))));
        }
        for (module, photo) in &self.photos {
            lines.extend(photo.iter().map(|f| format!("foto;{module};{};{}", hex(&f.question), hex(&f.data))));
        }
        lines.extend(self.learned.iter().map(|l| {
            format!("opcion;{};{:02X};{};{};{:02X};{:02X};{}", l.module, l.block, l.length, l.byte, l.before, l.after, plain(&l.name))
        }));
        for n in &self.names {
            let (unit, name) = (plain(&n.unit), plain(&n.name));
            let place = format!("{};{};{};{}", n.module, hex(&n.question), n.offset, n.length);
            lines.push(format!("nombre;{place};{};{};{unit};{name}", n.factor, n.add));
        }
        lines.extend(self.rest.iter().cloned());
        lines.join("\n") + "\n"
    }

    /// Suma lo de otro conocimiento del mismo auto; ante la duda, vale lo más nuevo.
    pub fn absorb(&mut self, newer: Self) {
        self.questions.extend(newer.questions);
        for (block, data) in newer.config {
            self.config.entry(block).or_insert(data);
        }
        self.car = newer.car.or(self.car.take());
        self.photos.extend(newer.photos);
        newer.learned.into_iter().for_each(|l| self.learn(l));
        newer.others.into_iter().for_each(|a| self.add_other(a));
        newer.names.into_iter().for_each(|n| self.name(n));
    }

    pub fn add_other(&mut self, address: u16) {
        if !self.others.contains(&address) {
            self.others.push(address);
            self.others.sort_unstable();
        }
    }

    /// Guarda un nombre; si ese byte ya tenía uno, lo reemplaza.
    pub fn name(&mut self, named: Named) {
        self.forget(&named);
        self.names.push(named);
    }

    /// Guarda una opción aprendida; si ya había una en ese dato, la reemplaza.
    pub fn learn(&mut self, learned: Learned) {
        self.unlearn(&learned);
        self.learned.push(learned);
    }

    pub fn unlearn(&mut self, learned: &Learned) {
        self.learned.retain(|l| !l.same_place(learned));
    }

    pub fn learned_of<'a>(&'a self, module: &'a str) -> impl Iterator<Item = &'a Learned> {
        self.learned.iter().filter(move |l| l.module == module)
    }

    pub fn forget(&mut self, named: &Named) {
        self.names.retain(|n| !n.same_place(named));
    }

    pub fn names_of<'a>(&'a self, module: &'a str) -> impl Iterator<Item = &'a Named> {
        self.names.iter().filter(move |n| n.module == module)
    }
}

/// El archivo lo puede editar cualquiera, así que se revisa igual que lo demás:
/// solo lecturas, y nada de airbags.
fn question_from(module: &str, text: &str) -> Option<Vec<u8>> {
    let bytes = bytes_from(text).filter(|b| ReadRequest::new(b).is_ok() && matches!(b.first(), Some(0x1A | 0x21 | 0x22)))?;
    vehicle::find(module).filter(|m| explore::is_allowed(m)).map(|_| bytes)
}

pub(crate) fn bytes_from(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

fn finite(text: &str) -> Option<f64> {
    text.parse().ok().filter(|v: &f64| v.is_finite())
}

fn plain(text: &str) -> String {
    text.replace([';', '\n', '\r'], " ").trim().to_owned()
}

/// Lo aprendido, y el archivo donde se guarda.
#[derive(Default)]
pub struct Store {
    pub known: Knowledge,
    pub vin: Option<String>,
    path: Option<PathBuf>,
}

impl Store {
    /// Sin número de chasis no hay archivo: guardarlo podría mezclar dos autos.
    pub fn open(root: &Path, vin: Option<String>) -> io::Result<Self> {
        let Some(vin) = vin else { return Ok(Self::default()) };
        let path = root.join("autos").join(format!("{vin}.txt"));
        let known = match std::fs::read_to_string(&path) {
            Ok(text) => Knowledge::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Knowledge::default(),
            Err(e) => return Err(e),
        };
        Ok(Self { known, vin: Some(vin), path: Some(path) })
    }

    /// Escribe al lado y después reemplaza: un corte a medias no arruina lo anterior.
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let draft = path.with_extension("nuevo");
        std::fs::write(&draft, self.known.text())?;
        std::fs::rename(&draft, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lever() -> Named {
        Named {
            module: "ESM".into(),
            question: vec![0x21, 0x01],
            offset: 1,
            length: 1,
            factor: 0.5,
            add: -40.0,
            unit: "°C".into(),
            name: "Una; con punto y coma".into(),
        }
    }

    #[test]
    fn what_is_written_is_read_back() {
        let mut known = Knowledge::default();
        known.add_other(0x7A5);
        known.add_other(0x7A5);
        known.questions.insert("ESM".into(), vec![vec![0x21, 0x01], vec![0x22, 0xF1, 0x87]]);
        known.name(lever());
        known.name(Named { name: "Aceite".into(), ..lever() });
        known.car = Some(("Toyota".into(), "RAV4".into()));
        let again = Knowledge::parse(&known.text());
        assert_eq!(again, known);
        assert_eq!((again.others.len(), again.names.len()), (1, 1));
        assert_eq!(again.names[0].value(&[0, 100]), Some(10.0));
        assert_eq!(again.names[0].value(&[0]), None);
        assert_eq!(Named { length: 2, ..lever() }.value(&[0, 1, 0]), Some(88.0));
        assert_eq!(Named { length: 3, ..lever() }.value(&[0, 1, 0, 0]), Some(32_728.0));
    }

    #[test]
    fn a_tampered_file_cannot_ask_for_anything_but_reads() {
        let text = "dato;ESM;2E0102\ndato;ORC;2101\ndato;ESM;04\ndato;XYZ;2101\ndato;ESM;21É\ncomputador;7E0\n\
                    nombre;ESM;3101;0;1;1;0;;Rutina\nnombre;ESM;2101;0;1;NaN;0;;Nada\nnombre;ESM;2101;0;9;1;0;;Largo\nfuturo;algo\ndato;ESM;2101";
        let known = Knowledge::parse(text);
        assert_eq!(known.questions, BTreeMap::from([("ESM".to_owned(), vec![vec![0x21, 0x01]])]));
        assert!(known.names.is_empty() && known.others.is_empty());
        assert!(Knowledge::parse("auto;Nada;Nada\ndato;RCM;22F187\ndato;715;22F187").questions.is_empty());
        assert!(known.text().contains("futuro;algo"), "lo que no entiende no se pierde");
    }

    #[test]
    fn each_car_has_its_own_file() {
        let root = std::env::temp_dir().join(format!("jeep-diag-prueba-{}", std::process::id()));
        let mut first = Store::open(&root, Some("AUTO1".into())).unwrap();
        first.known.add_other(0x7A5);
        first.save().unwrap();
        assert_eq!(Store::open(&root, Some("AUTO1".into())).unwrap().known.others, [0x7A5]);
        assert!(Store::open(&root, Some("AUTO2".into())).unwrap().known.others.is_empty());
        let unknown = Store::open(&root, None).unwrap();
        unknown.save().unwrap();
        assert_eq!(std::fs::read_dir(root.join("autos")).unwrap().count(), 1);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
