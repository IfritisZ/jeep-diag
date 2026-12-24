//! What a fault means and in which order it is worth checking things.
//!
//! The ones with a source follow the order of the 2012 Wrangler JK service manual, in other words. The
//! remaining codes only have their name.

use crate::lang::Text;
use crate::dtc::Dtc;

#[derive(Debug, PartialEq, Eq)]
pub struct Guide {
    /// One title for all its codes, if they point to the same thing. Otherwise each one's name is used.
    pub title: Option<Text>,
    pub meaning: Text,
    pub steps: &'static [Text],
    pub source: Option<Text>,
    codes: &'static [&'static str],
}

const MANUAL: Option<Text> = Some(Text::new("Order per the 2012 service manual.", "Orden según el manual de taller 2012."));

static GUIDES: [Guide; 11] = [
    Guide {
        title: Some(Text::new("The gear engaged is not the one requested", "La marcha que entra no es la pedida")),
        meaning: Text::new("The gearbox compares its input and output speeds, and they do not match the gear it requested: it slips, or another one engaged. With P0730 or P1731 it goes into neutral by itself until below 29\u{a0}km/h, and it feels as if the engine revs without pushing.", "La caja compara las vueltas de entrada y de salida, y no calzan con la marcha que pidió: patina, o entró otra. \
                  Con P0730 o P1731 se pone sola en neutro hasta bajar de 29\u{a0}km/h, y se siente como que el motor se acelera sin empujar."),
        steps: &[
            Text::new("If there are ABS codes, or codes for gearbox sensors and solenoids, start with those.", "Si hay códigos del ABS o de sensores y solenoides de la caja, parte por esos."),
            Text::new("Gearbox oil level and condition, and leaks.", "Nivel y estado del aceite de la caja, y fugas."),
            Text::new("The gearbox software. On the 2012 models, Chrysler fixed a P0730 that is set for no reason. The Details tab says if it is missing.", "El programa de la caja. En los 2012, Chrysler corrigió un P0730 que se marca sin motivo. La pestaña Ficha dice si falta."),
            Text::new("Which shift it appeared in. If it was 3rd to 4th or 4th to 3rd, clean the valve body: debris can jam exactly the valves for that shift.", "En qué cambio apareció. Si fue de 3ra a 4ta o de 4ta a 3ra, limpiar el cuerpo de válvulas: una basurita puede trabar justo las válvulas de ese cambio."),
            Text::new("Oil pan and filter: look for bits of metal or clutch material.", "Cárter y filtro: buscar restos de metal o de discos."),
            Text::new("Inside the gearbox: solenoids, seals and clutches.", "Dentro de la caja: solenoides, sellos y embragues."),
            Text::new("Last, the gearbox connectors and control unit.", "Al final, conectores y computador de la caja."),
        ],
        source: Some(Text::new("Order per the 2012 service manual and Chrysler bulletin 21-033-14.", "Orden según el manual de taller 2012 y el boletín 21-033-14 de Chrysler.")),
        codes: &["P0730", "P0731", "P0732", "P0733", "P0734", "P0735", "P1731"],
    },
    Guide {
        title: Some(Text::new("The torque converter slips", "El convertidor de torque patina")),
        meaning: Text::new("The converter joins the engine to the gearbox. It should lock up at a steady speed, and it either fails to or stays stuck.", "El convertidor une el motor con la caja. Debería trabarse al ir parejo, y no lo logra o queda pegado."),
        steps: &[
            Text::new("Gearbox oil level and condition.", "Nivel y estado del aceite de la caja."),
            Text::new("Lock-up valve and solenoid, in the valve body.", "Válvula y solenoide de la traba, en el cuerpo de válvulas."),
            Text::new("The converter itself.", "El convertidor mismo."),
            Text::new("Last, the gearbox control unit.", "Al final, el computador de la caja."),
        ],
        source: MANUAL,
        codes: &["P0740", "P0741", "P0742", "P0744"],
    },
    Guide {
        title: Some(Text::new("The gearbox does not measure its speeds properly", "La caja no mide bien sus vueltas")),
        meaning: Text::new("The N2 and N3 sensors measure speeds inside the gearbox. Without them it does not know which gear it is in.", "Los sensores N2 y N3 cuentan las vueltas dentro de la caja. Sin ellos no sabe en qué marcha va."),
        steps: &[
            Text::new("The gearbox's round connector: oil, rust or bent pins.", "Enchufe redondo de la caja: aceite, óxido o patas dobladas."),
            Text::new("Wiring between the gearbox and its control unit.", "Cables entre la caja y su computador."),
            Text::new("The N2 and N3 sensors, inside the gearbox.", "Los sensores N2 y N3, dentro de la caja."),
            Text::new("Last, the gearbox control unit.", "Al final, el computador de la caja."),
        ],
        source: MANUAL,
        codes: &["P0715", "P0716", "P0717", "P0718", "P1704", "P1705", "P2767", "P2784"],
    },
    Guide {
        title: Some(Text::new("Electrical fault in the solenoids", "Falla eléctrica en los solenoides")),
        meaning: Text::new("The solenoids move the oil that makes the shifts. One is not getting proper current: it is the wiring or the part, not wear.", "Los solenoides mueven el aceite que hace los cambios. A uno no le llega bien la corriente: es de cables o de la pieza, no de desgaste."),
        steps: &[
            Text::new("The gearbox's round connector: oil, rust or bent pins.", "Enchufe redondo de la caja: aceite, óxido o patas dobladas."),
            Text::new("Wiring between the gearbox and its control unit.", "Cables entre la caja y su computador."),
            Text::new("The solenoid named by the code.", "El solenoide que nombra el código."),
            Text::new("Last, the gearbox control unit.", "Al final, el computador de la caja."),
        ],
        source: MANUAL,
        codes: &["P0657", "P0743", "P0748", "P0752", "P0753", "P0757", "P0758", "P0762", "P0763", "P0778"],
    },
    Guide {
        title: None,
        meaning: Text::new("The engine receives a park or neutral signal that does not match what the car is doing. It can be a consequence of a gearbox fault.", "El motor recibe una señal de estacionado o neutro que no calza con lo que hace el auto. Puede ser consecuencia de una falla de la caja."),
        steps: &[
            Text::new("If the gearbox has codes, solve those first.", "Si la caja tiene códigos, resuelve esos primero."),
            Text::new("P/N signal wire between the shifter, the gearbox and the engine.", "Cable de la señal P/N entre la palanca, la caja y el motor."),
            Text::new("Last, the engine control unit.", "Al final, el computador del motor."),
        ],
        source: Some(Text::new("Order per the 2012 service manual, which describes it for the 3.6 engine.", "Orden según el manual de taller 2012, que lo describe para el motor 3.6.")),
        codes: &["P0850"],
    },
    Guide {
        title: None,
        meaning: Text::new("The fuse box sends current to this light and does not see it arrive: the bulb is burnt out or a wire is broken.", "La caja de fusibles manda corriente a esta luz y no ve que llegue: la ampolleta está quemada o hay un cable cortado."),
        steps: &[Text::new("The bulb.", "La ampolleta."), Text::new("Its connector: water, rust or loose pins.", "Su enchufe: agua, óxido o patas sueltas."), Text::new("The wire and ground of that light.", "El cable y la tierra de esa luz."), Text::new("Last, the fuse box (TIPM).", "Al final, la caja de fusibles (TIPM).")],
        source: MANUAL,
        codes: &[
            "B162C", "B1630", "B1634", "B1638", "B163C", "B1640", "B1644", "B1648", "B1664", "B166C", "B1670", "B16B1", "B16B5", "B16F9", "B16FD",
        ],
    },
    Guide {
        title: None,
        meaning: Text::new("This light's wire touches the body or another wire, or the bulb is shorted.", "El cable de esta luz toca el chasis u otro cable, o la ampolleta está en corto."),
        steps: &[Text::new("The bulb.", "La ampolleta."), Text::new("Its connector: water, rust or touching pins.", "Su enchufe: agua, óxido o patas que se tocan."), Text::new("The wire: find where it is bare or pinched.", "El cable: buscar dónde está pelado o apretado."), Text::new("Last, the fuse box (TIPM).", "Al final, la caja de fusibles (TIPM).")],
        source: MANUAL,
        codes: &["B162B", "B162F", "B1633", "B1637", "B163B", "B163F", "B1643", "B1647", "B1663", "B16F8", "B16FC"],
    },
    Guide {
        title: None,
        meaning: Text::new("This light draws more current than it should.", "Esta luz pide más corriente de la que debería."),
        steps: &[Text::new("That the bulb is the right one.", "Que la ampolleta sea la que corresponde."), Text::new("Shorted connector or wire.", "Enchufe y cable en corto."), Text::new("Something extra connected to that light.", "Algo extra conectado a esa luz.")],
        source: None,
        codes: &["B17B8", "B17B9", "B17BF", "B17C4"],
    },
    Guide {
        title: None,
        meaning: Text::new("The brakes do not measure this wheel properly. The gearbox uses the same reading to work out the gear, so it can cause faults there.", "Los frenos no miden bien esta rueda. La caja usa el mismo dato para calcular la marcha, así que puede causarle fallas."),
        steps: &[
            Text::new("Pressure, and that all four tyres are the same.", "Presión, y que los cuatro neumáticos sean iguales."),
            Text::new("Loose sensor, and its wire and connector at the wheel.", "Sensor suelto, y su cable y enchufe en la rueda."),
            Text::new("Tone ring and wheel bearing.", "Corona dentada y rodamiento de la rueda."),
            Text::new("The sensor and, last, the ABS control unit.", "El sensor, y al final el computador del ABS."),
        ],
        source: MANUAL,
        codes: &[
            "C100A", "C1011", "C1014", "C1015", "C101C", "C101F", "C1020", "C1027", "C102A", "C102B", "C1032", "C1035", "C1041", "C1042", "C1043", "C1044",
        ],
    },
    Guide {
        title: None,
        meaning: Text::new("One control unit stopped hearing another. If several complain about the same one, the fault is in that one or its wiring.", "Un computador dejó de escuchar a otro. Si varios reclaman por el mismo, la falla está en ese o en su cable."),
        steps: &[Text::new("Battery charged and terminals tight.", "Batería cargada y bornes apretados."), Text::new("Fuse and connector of the control unit that does not answer.", "Fusible y enchufe del computador que no contesta."), Text::new("Network wires between the two.", "Cables de la red entre los dos.")],
        source: None,
        codes: &[
            "U0100", "U0101", "U0103", "U0121", "U0125", "U0126", "U0127", "U0140", "U0151", "U0155", "U0164", "U0167", "U0184",
        ],
    },
    Guide {
        title: None,
        meaning: Text::new("Low voltage causes false faults in many control units. Solve this before the rest.", "Con poco voltaje aparecen fallas falsas en muchos computadores. Conviene resolver esto antes que lo demás."),
        steps: &[Text::new("Battery and terminals.", "Batería y bornes."), Text::new("Alternator: the battery test, in Tests, measures both.", "Alternador: la prueba de batería, en Pruebas, mide los dos."), Text::new("Ground wires.", "Cables a tierra.")],
        source: None,
        codes: &["P0560", "P0562", "C2102"],
    },
];

pub fn guide(code: &str) -> Option<&'static Guide> {
    GUIDES.iter().find(|g| g.codes.contains(&code))
}

/// Which gear it fails in, so the title is not repeated on every code.
pub fn detail(code: &str) -> Option<Text> {
    Some(match code {
        "P0730" => Text::new("in general", "en general"),
        "P0731" => Text::new("in 1st", "en 1ra"),
        "P0732" => Text::new("in 2nd", "en 2da"),
        "P0733" => Text::new("in 3rd", "en 3ra"),
        "P0734" => Text::new("in 4th", "en 4ta"),
        "P0735" => Text::new("in 5th", "en 5ta"),
        "P1731" => Text::new("another one engaged", "entró otra"),
        _ => return None,
    })
}

/// Codes that point to the same thing.
pub struct Group<'a> {
    pub guide: Option<&'static Guide>,
    pub codes: Vec<&'a Dtc>,
}

/// Groups the codes that point to the same thing; first what is failing now. The guides are for the Wrangler
/// JK: in any other car, each code stands alone.
pub fn groups(codes: &[Dtc], wrangler: bool) -> Vec<Group<'_>> {
    let mut all: Vec<Group> = Vec::new();
    for code in codes {
        let guide = guide(&code.code).filter(|_| wrangler);
        let same = |g: &&mut Group| guide.is_some_and(|new| new.title.is_some() && g.guide == Some(new));
        match all.iter_mut().find(same) {
            Some(group) => group.codes.push(code),
            None => all.push(Group { guide, codes: vec![code] }),
        }
    }
    all.sort_by_key(|g| g.codes.iter().map(|c| c.state().1).min());
    all
}

/// An exterior light of the car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    Head,
    Fog,
    FrontTurn,
    /// Rear brake and turn signal share the same bulb.
    Rear,
}

/// Which light fails, and whether it is the left one.
pub fn lamp(code: &str) -> Option<(Lamp, bool)> {
    Some(match code {
        "B162B" | "B162C" | "B1633" | "B1634" => (Lamp::Head, true),
        "B162F" | "B1630" | "B1637" | "B1638" => (Lamp::Head, false),
        "B16F8" | "B16F9" => (Lamp::Fog, true),
        "B16FC" | "B16FD" => (Lamp::Fog, false),
        "B163B" | "B163C" => (Lamp::FrontTurn, true),
        "B163F" | "B1640" => (Lamp::FrontTurn, false),
        "B1643" | "B1644" | "B16B1" | "B17B8" => (Lamp::Rear, true),
        "B1647" | "B1648" | "B16B5" | "B17B9" => (Lamp::Rear, false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dtc::{Reading, describe};

    #[test]
    fn every_guided_code_has_a_name_and_only_one_guide() {
        let mut seen = std::collections::BTreeSet::new();
        for code in GUIDES.iter().flat_map(|g| g.codes) {
            assert!(describe(code).is_some(), "{code} has no name");
            assert!(seen.insert(code), "{code} is in two guides");
        }
    }

    #[test]
    fn a_lamp_is_on_the_side_its_name_says() {
        for code in GUIDES.iter().flat_map(|g| g.codes) {
            let Some((_, left)) = lamp(code) else { continue };
            assert_eq!(describe(code).unwrap().contains("izquierda"), left, "{code}");
        }
    }

    #[test]
    fn codes_about_the_same_problem_go_together() {
        // P0730 stored, P0753 active, P0732 active, and two lights stored.
        let kwp = [0x58, 5, 0x07, 0x30, 0x20, 0x07, 0x53, 0x20, 0x07, 0x32, 0x60, 0x96, 0x2C, 0x20, 0x96, 0x34, 0x20];
        let list = Reading::Kwp.decode(&kwp).unwrap();
        let found: Vec<Vec<&str>> = groups(&list.codes, true).iter().map(|g| g.codes.iter().map(|c| c.code.as_str()).collect()).collect();
        assert_eq!(found, [vec!["P0730", "P0732"], vec!["P0753"], vec!["B162C"], vec!["B1634"]]);
    }
}
