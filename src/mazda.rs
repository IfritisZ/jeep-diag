//! Lo propio de Mazda: de dónde salió cada dirección. Los datos del CX-5 están en la biblioteca.

/// Leído con esta app el 24-12-2026, con el motor andando.
pub const CONFIRMED: &str = "confirmada en un CX-5 2022 real";
pub const SEEN_2022: &str = "vista en varios CX-5 2022 por el proyecto opendbc; por confirmar en este auto";
pub const LISTED: &str = "tabla pública de computadores Mazda (CarCoding); por confirmar en este auto";

/// Otros de Mazda. Se prueban al buscar. Climatización, los radares de atrás y el segundo de
/// carrocería se nombraron por el número de pieza que dieron en un CX-5 2022; el resto, por la tabla pública.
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
