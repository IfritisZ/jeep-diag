//! Mazda specifics: where each address came from. The CX-5's data is in the library.

use crate::lang::Text;
/// Read with this app on 2026-12-24, with the engine running.
pub const CONFIRMED: Text = Text::new("confirmed on a real 2022 CX-5", "confirmada en un CX-5 2022 real");
pub const SEEN_2022: Text = Text::new("seen on several 2022 CX-5s by the opendbc project; to be confirmed on this car", "vista en varios CX-5 2022 por el proyecto opendbc; por confirmar en este auto");
pub const LISTED: Text = Text::new("public table of Mazda control units (CarCoding); to be confirmed on this car", "tabla pública de computadores Mazda (CarCoding); por confirmar en este auto");

/// Other Mazda units. They are tried when searching. Climate, the rear radars and the second body unit were
/// named after the part number they gave in a 2022 CX-5; the rest, after the public table.
pub const EXTRAS: [(u32, Text); 12] = [
    (0x733, Text::new("Climate", "Climatización")),
    (0x7B7, Text::new("Body, second control unit", "Carrocería, segundo computador")),
    (0x7C4, Text::new("Blind spot radar", "Radar de punto ciego")),
    (0x7C6, Text::new("Blind spot radar, other side", "Radar de punto ciego, el otro lado")),
    (0x723, Text::new("Gateway", "Pasarela")),
    (0x734, Text::new("Adaptive headlights", "Faros adaptativos")),
    (0x744, Text::new("Memory seat", "Asiento con memoria")),
    (0x754, Text::new("Internet connection", "Conexión a internet")),
    (0x793, Text::new("Distance radar", "Radar de distancia")),
    (0x7AC, Text::new("Amplifier", "Amplificador")),
    (0x7B3, Text::new("Steering angle sensor", "Sensor del volante")),
    (0x7C7, Text::new("Climate, other address", "Climatización, otra dirección")),
];
