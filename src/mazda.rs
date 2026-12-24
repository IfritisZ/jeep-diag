//! Mazda specifics: where each address came from. The CX-5's data is in the library.

/// Read with this app on 2026-12-24, with the engine running.
pub const CONFIRMED: &str = "confirmada en un CX-5 2022 real";
pub const SEEN_2022: &str = "vista en varios CX-5 2022 por el proyecto opendbc; por confirmar en este auto";
pub const LISTED: &str = "tabla pública de computadores Mazda (CarCoding); por confirmar en este auto";

/// Other Mazda units. They are tried when searching. Climate, the rear radars and the second body unit were
/// named after the part number they gave in a 2022 CX-5; the rest, after the public table.
pub const EXTRAS: [(u32, &str); 12] = [
    (0x733, "Climatización"),
    (0x7B7, "Carrocería, segundo computador"),
    (0x7C4, "Radar de punto ciego"),
    (0x7C6, "Radar de punto ciego, el otro lado"),
    (0x723, "Pasarela"),
    (0x734, "Faros adaptativos"),
    (0x744, "Asiento con memoria"),
    (0x754, "Conexión a internet"),
    (0x793, "Radar de distancia"),
    (0x7AC, "Amplificador"),
    (0x7B3, "Sensor del volante"),
    (0x7C7, "Climatización, otra dirección"),
];
