//! El Mazda CX-5 (2017 en adelante) en líneas: 2.698 mm entre ejes, 4,55 m de largo y 1,68 m de alto.
//! Las proporciones se midieron sobre fotos de lado, de frente y de atrás. Para los demás autos
//! es solo un dibujo de referencia, sin insignia. La posición de las piezas es aproximada.

use std::f32::consts::TAU;

use crate::shape::{Axis, Part, Pen, Point, Shape, Tone, View, on_ring, wheel};

const WHEELBASE: f32 = 2.698;
const TIRE_RADIUS: f32 = 0.363;
const RIM_RADIUS: f32 = 0.235;
const TIRE_Y: f32 = 0.885;
const F: f32 = WHEELBASE / 2.0;
const R: f32 = -F;
/// Las puntas del auto, al centro.
const NOSE: f32 = 2.28;
const TAIL: f32 = -2.27;
/// Hasta dónde llega el costado; lo que sigue es el frente o la parte de atrás.
const FRONT_CORNER: f32 = 2.16;
const REAR_CORNER: f32 = -2.12;
/// Base y borde de arriba del parabrisas, a los lados.
const COWL: f32 = 0.86;
const BROW: f32 = 0.14;
/// Donde termina el techo, con su alerón.
const STERN: f32 = -1.77;
const ARCH: f32 = 0.44;
const CLADDING: f32 = 0.525;
/// Hasta dónde sube el plástico negro de abajo.
const SKIRT: f32 = 0.385;

/// De lado a lado en una superficie abombada: qué parte del ancho, y cuánto sube ahí.
pub(crate) const ACROSS: [(f32, f32); 7] = [(-1.0, 0.0), (-0.88, 0.72), (-0.45, 0.97), (0.0, 1.0), (0.45, 0.97), (0.88, 0.72), (1.0, 0.0)];

pub(crate) fn draw(badge: bool) -> Shape {
    let wheels =
        [[F, -TIRE_Y, TIRE_RADIUS], [F, TIRE_Y, TIRE_RADIUS], [R, -TIRE_Y, TIRE_RADIUS], [R, TIRE_Y, TIRE_RADIUS]];
    let mut pen = Pen::new(1.0);
    sides(&mut pen);
    cabin_sides(&mut pen);
    front(&mut pen, badge);
    top(&mut pen);
    back(&mut pen, badge);
    underside(&mut pen);
    interior(&mut pen);
    for x in [F, R] {
        for side in [-1.0, 1.0] {
            wheel(&mut pen, [x, 0.0, TIRE_RADIUS], side, TIRE_RADIUS, RIM_RADIUS);
        }
    }
    Shape {
        body: pen.segments,
        faces: pen.faces,
        drums: pen.drums,
        parts: parts(&wheels),
        wheels,
        wheelbase: WHEELBASE,
        tire: TIRE_RADIUS,
        rim: RIM_RADIUS,
    }
}

/// Entre dos puntos de una tabla `(x, valor)`, ordenada de adelante hacia atrás.
pub(crate) fn along(table: &[(f32, f32)], x: f32) -> f32 {
    let after = table.iter().position(|(at, _)| *at <= x).unwrap_or(table.len() - 1).max(1);
    let ((x0, v0), (x1, v1)) = (table[after - 1], table[after]);
    v0 + (v1 - v0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

/// Medio ancho del auto visto desde arriba: las esquinas son redondas.
fn half(x: f32) -> f32 {
    along(&[(NOSE, 0.0), (2.25, 0.30), (FRONT_CORNER, 0.55), (2.02, 0.72), (1.86, 0.835), (1.66, 0.90), (1.35, 0.92), (-1.45, 0.92), (-1.80, 0.89), (-1.98, 0.82), (REAR_CORNER, 0.70), (-2.22, 0.50), (TAIL, 0.0)], x)
}

/// Lo mismo al revés: hasta dónde llega el auto a cierta distancia del centro.
fn nose_at(y: f32) -> f32 {
    along(&[(0.55, FRONT_CORNER), (0.30, 2.25), (0.0, NOSE)], y.abs())
}

fn tail_at(y: f32) -> f32 {
    along(&[(0.70, REAR_CORNER), (0.50, -2.22), (0.0, TAIL)], y.abs())
}

/// Cuánto se recogen las puntas según la altura. Quiebra en las mismas alturas que las filas de
/// caras del costado; si no, se abren rendijas en las esquinas.
fn nose_rake(z: f32) -> f32 {
    along(&[(0.945, 0.06), (0.885, 0.03), (0.745, 0.0), (0.60, 0.0), (SKIRT, 0.015), (0.27, 0.075)], z)
}

fn tail_rake(z: f32) -> f32 {
    along(&[(1.135, 0.075), (1.075, 0.02), (0.935, 0.03), (0.60, 0.0), (SKIRT, 0.02), (0.32, 0.06)], z)
}

/// El borde de arriba del costado: el capó y después la línea de las ventanas.
fn belt(x: f32) -> f32 {
    along(&[(FRONT_CORNER, 0.945), (1.90, 0.995), (1.55, 1.055), (COWL, 1.115), (-1.30, 1.15), (REAR_CORNER, 1.135)], x)
}

/// Cuánto se mete el costado respecto de su parte más ancha.
fn tuck(x: f32, z: f32) -> f32 {
    let down = belt(x) - z;
    along(&[(0.90, 0.045), (0.72, 0.012), (0.55, 0.0), (0.20, 0.0), (0.06, 0.016), (0.0, 0.05)], down)
}

/// Un punto del costado.
fn hull(x: f32, z: f32) -> Point {
    let ahead = ((x - 1.60) / (FRONT_CORNER - 1.60)).clamp(0.0, 1.0);
    let behind = ((x + 1.55) / (REAR_CORNER + 1.55)).clamp(0.0, 1.0);
    [x - ahead * nose_rake(z) + behind * tail_rake(z), half(x) - tuck(x, z), z]
}

/// Un punto apenas por fuera del costado, para lo que va encima.
fn over(x: f32, z: f32, out: f32) -> Point {
    let [x, y, z] = hull(x, z);
    [x, y + out, z]
}

fn sill(x: f32) -> f32 {
    let base = along(&[(FRONT_CORNER, 0.27), (F, 0.27), (R, 0.28), (REAR_CORNER, 0.32)], x);
    let arch = [F, R].into_iter().filter(|c| (x - c).abs() < ARCH).map(|c| TIRE_RADIUS + (ARCH * ARCH - (x - c).powi(2)).sqrt());
    arch.fold(base, f32::max)
}

/// Donde el costado de la cabina se junta con el parabrisas, el techo y el vidrio de atrás.
fn eave(x: f32) -> f32 {
    along(&[(COWL, 1.115), (BROW, 1.535), (-0.10, 1.585), (-0.45, 1.60), (-0.90, 1.585), (-1.35, 1.535), (STERN, 1.465), (REAR_CORNER, 1.135)], x)
}

/// Costado de la cabina a la altura dada: se cierra hacia el techo.
fn cabin(x: f32, z: f32) -> Point {
    let [at, y, low] = hull(x, belt(x));
    [at, y - (z - low) * 0.46, z]
}

const WINDOW: (f32, f32) = (0.68, -1.47);
/// Donde la línea cromada deja de ir pareja y sube hasta la punta de la ventana de atrás.
const KICK: f32 = -1.23;

fn window_low(x: f32) -> f32 {
    let flat = belt(x) + 0.022;
    if x > KICK { flat } else { flat + (1.385 - flat) * (KICK - x) / (KICK - WINDOW.1) }
}

fn window_high(x: f32) -> f32 {
    let high = along(&[(WINDOW.0, 1.14), (0.13, 1.475), (-0.08, 1.525), (-0.42, 1.545), (-0.82, 1.525), (-1.10, 1.485), (-1.32, 1.43), (WINDOW.1, 1.385)], x);
    high.max(window_low(x))
}

/// Una cara de cada lado, sin los puntos repetidos: donde dos bordes se juntan queda un triángulo.
pub(crate) fn panel(pen: &mut Pen, points: [Point; 4]) {
    let near = |a: Point, b: Point| a.iter().zip(b).all(|(p, q)| (p - q).abs() < 1e-4);
    let mut clean: Vec<Point> = Vec::with_capacity(4);
    for p in points {
        if !clean.iter().any(|&q| near(p, q)) {
            clean.push(p);
        }
    }
    if clean.len() > 2 {
        pen.faces_both(&clean);
    }
}

pub(crate) fn band(pen: &mut Pen, a: &[Point], b: &[Point]) {
    for (p, q) in a.windows(2).zip(b.windows(2)) {
        panel(pen, [p[0], p[1], q[1], q[0]]);
    }
}

pub(crate) fn steps(from: f32, to: f32, count: usize) -> impl Iterator<Item = f32> {
    (0..=count).map(move |i| from + (to - from) * i as f32 / count as f32)
}

fn stations() -> Vec<f32> {
    let mut all = vec![FRONT_CORNER, 2.09, 2.02, 1.94, 1.90, 1.86, 1.66, 1.55, COWL, 0.45, 0.0, -0.45, -1.30, -1.45, -1.55, -1.80, -1.89, -1.98, -2.05, REAR_CORNER];
    for center in [F, R] {
        // Un pelo más ancho que el arco, para que baje derecho en los extremos.
        all.extend([center - ARCH - 0.002, center + ARCH + 0.002]);
        all.extend((0..=16).map(|i| center - ARCH * (i as f32 / 16.0 * TAU / 2.0).cos() * 0.999));
    }
    all.sort_by(|a, b| b.total_cmp(a));
    all
}

fn sides(pen: &mut Pen) {
    let xs = stations();
    let row = |height: &dyn Fn(f32) -> f32| -> Vec<Point> { xs.iter().map(|&x| hull(x, height(x).max(sill(x)))).collect() };
    let rows = [row(&sill), row(&|_| SKIRT), row(&|_| 0.60), row(&|x| belt(x) - 0.20), row(&|x| belt(x) - 0.06), row(&belt)];
    for (i, pair) in rows.windows(2).enumerate() {
        pen.tone(if i == 0 { Tone::Dark } else { Tone::Body });
        band(pen, &pair[0], &pair[1]);
    }
    pen.weight(0.85).both_sides(&rows[0]);

    // Plástico negro alrededor de las ruedas, y su hueco.
    for center in [F, R] {
        let arc = |radius: f32, place: &dyn Fn(f32, f32) -> Point| -> Vec<Point> {
            (0..=24)
                .map(|i| {
                    let (sin, cos) = ((-0.03 + i as f32 / 24.0 * 0.56) * TAU).sin_cos();
                    place(center + radius * cos, TIRE_RADIUS + radius * sin)
                })
                .collect()
        };
        let outside = |x: f32, z: f32| over(x, z, 0.012);
        let (outer, inner) = (arc(CLADDING, &outside), arc(ARCH - 0.005, &outside));
        pen.tone(Tone::Dark).skin_both(&inner, &outer);
        pen.weight(0.7).both_sides(&outer);
        pen.weight(0.9).both_sides(&inner);
        let deep = arc(ARCH, &|x, z| [x, 0.58, z]);
        pen.skin_both(&inner, &deep);
        pen.faces_both(&deep);
    }
    let line = |points: &[(f32, f32)]| -> Vec<Point> { points.iter().map(|&(x, z)| over(x, z, 0.004)).collect() };
    let strip = (F - CLADDING, R + CLADDING);
    pen.weight(0.75).both_sides(&line(&[(strip.0, SKIRT), (strip.1, SKIRT)]));

    // Puertas: la de atrás termina en el arco de la rueda.
    pen.weight(0.7).both_sides(&line(&[(0.78, belt(0.78)), (0.80, 1.00), (0.80, 0.70), (0.785, SKIRT)]));
    pen.both_sides(&line(&[(-0.36, belt(-0.36)), (-0.34, 0.80), (-0.29, SKIRT)]));
    pen.both_sides(&line(&[(KICK, belt(KICK)), (-1.29, 1.05), (-1.30, 0.97), (-1.285, 0.888)]));
    // El pliegue de luz que cruza las puertas y baja hacia adelante.
    pen.weight(0.28).both_sides(&line(&[(1.66, 0.955), (0.80, 0.93), (-0.30, 0.955), (-1.25, 1.01), (-1.72, 1.035)]));
    pen.both_sides(&line(&[(0.70, 0.50), (0.20, 0.475), (-0.45, 0.49), (-0.80, 0.54)]));
    for (x, z) in [(-0.09, 0.965), (-1.05, 1.0)] {
        let grip = [over(x, z, 0.02), over(x - 0.20, z + 0.008, 0.02), over(x - 0.20, z + 0.034, 0.02), over(x, z + 0.026, 0.02)];
        pen.weight(0.55).tone(Tone::Body).faces_both(&grip);
        pen.both_sides(&[grip[0], grip[1], grip[2], grip[3], grip[0]]);
    }

    // Espejos, sobre la puerta y más angostos hacia adelante.
    let lens = [[0.27, 0.945, 1.155], [0.27, 1.125, 1.175], [0.27, 1.115, 1.285], [0.27, 0.955, 1.275]];
    let cap = [[0.45, 0.965, 1.175], [0.42, 1.09, 1.185], [0.42, 1.085, 1.255], [0.45, 0.97, 1.255]];
    pen.weight(0.7).tone(Tone::Body);
    for i in 0..4 {
        let next = (i + 1) % 4;
        pen.faces_both(&[lens[i], lens[next], cap[next], cap[i]]);
        pen.both_sides(&[lens[i], cap[i]]);
    }
    pen.faces_both(&cap);
    pen.tone(Tone::Dark).faces_both(&lens);
    for ring in [lens, cap] {
        pen.both_sides(&[ring[0], ring[1], ring[2], ring[3], ring[0]]);
    }
    pen.faces_both(&[[0.42, 0.85, 1.10], [0.30, 0.85, 1.10], [0.30, 0.99, 1.17], [0.40, 0.99, 1.18]]);
}

/// Ventanas y pilares.
fn cabin_sides(pen: &mut Pen) {
    // Los pilares del medio son negros: las ventanas se ven como una sola.
    const PILLARS: [(f32, f32); 2] = [(-0.33, -0.47), (-1.02, -1.11)];
    let mut xs = vec![COWL, WINDOW.0, 0.42, 0.13, BROW, -0.10, -0.20, -0.42, -0.65, -0.82, -0.90, KICK, -1.30, -1.35, -1.41, WINDOW.1, -1.55, -1.66, STERN, -1.80, -1.89, -1.98, REAR_CORNER];
    xs.extend(PILLARS.iter().flat_map(|&(a, b)| [a, b]));
    xs.sort_by(|a, b| b.total_cmp(a));
    for pair in xs.windows(2) {
        let strip = |low: &dyn Fn(f32) -> f32, high: &dyn Fn(f32) -> f32| {
            let at = |x: f32, z: f32| cabin(x, z.min(eave(x)));
            [at(pair[0], low(pair[0])), at(pair[1], low(pair[1])), at(pair[1], high(pair[1])), at(pair[0], high(pair[0]))]
        };
        if pair[1] >= WINDOW.0 - 1e-4 || pair[0] <= WINDOW.1 + 1e-4 {
            pen.tone(Tone::Body);
            panel(pen, strip(&belt, &eave));
            continue;
        }
        pen.tone(Tone::Body);
        panel(pen, strip(&belt, &window_low));
        panel(pen, strip(&window_high, &eave));
        let pillar = PILLARS.iter().any(|&(a, b)| pair[0] <= a + 1e-4 && pair[1] >= b - 1e-4);
        pen.tone(if pillar { Tone::Dark } else { Tone::Glass });
        panel(pen, strip(&window_low, &window_high));
    }
    let shown = |x: f32, z: f32| {
        let [x, y, z] = cabin(x, z);
        [x, y + 0.004, z]
    };
    let upper: Vec<Point> = steps(WINDOW.0, WINDOW.1, 30).map(|x| shown(x, window_high(x))).collect();
    pen.weight(0.7).both_sides(&upper);
    let lower: Vec<Point> = [WINDOW.0, COWL - 0.5, 0.0, -0.6, KICK, WINDOW.1].map(|x| shown(x, window_low(x))).to_vec();
    pen.weight(0.95).both_sides(&lower);
    for x in PILLARS.iter().flat_map(|&(a, b)| [a, b]) {
        pen.weight(0.45).both_sides(&[shown(x, window_low(x)), shown(x, window_high(x))]);
    }
    // El cromado se ensancha al subir hacia la punta.
    let tip = [shown(KICK + 0.02, belt(KICK) + 0.018), shown(KICK - 0.035, belt(KICK) + 0.014), shown(WINDOW.1 - 0.028, 1.378), shown(WINDOW.1, 1.385)];
    pen.tone(Tone::Lamp).faces_both(&tip);
    pen.weight(0.5).both_sides(&[tip[0], tip[1], tip[2], tip[3]]);
}

/// Un punto del frente, apenas por fuera de la carrocería.
fn face_point(y: f32, z: f32) -> Point {
    [nose_at(y) - nose_rake(z) + 0.016, y, z]
}

/// Algo pegado a la carrocería. Cada columna es `(x, y, abajo, arriba)`: con `y` va en la punta del
/// auto y sin ella en el costado. Se parte en filas para que siga la curva sin hundirse en ella.
pub(crate) type Column = (f32, Option<f32>, f32, f32);

pub(crate) fn cover(pen: &mut Pen, tone: Tone, columns: &[Column], place: &dyn Fn(f32, Option<f32>, f32) -> Point) {
    const ROWS: usize = 8;
    let rows: Vec<Vec<Point>> = (0..=ROWS)
        .map(|i| columns.iter().map(|&(x, y, low, high)| place(x, y, low + (high - low) * i as f32 / ROWS as f32)).collect())
        .collect();
    pen.tone(tone);
    for pair in rows.windows(2) {
        band(pen, &pair[0], &pair[1]);
    }
    // Una punta que llega al centro sigue al otro lado: ahí no hay borde.
    let ends = |row: &Vec<Point>| (row.first().copied(), row.last().copied());
    pen.weight(0.7).both_sides(&rows[0]);
    pen.both_sides(&rows[ROWS]);
    let (first, last): (Vec<_>, Vec<_>) = rows.iter().map(ends).unzip();
    for side in [first, last] {
        let side: Vec<Point> = side.into_iter().flatten().collect();
        if side.iter().all(|p| p[1].abs() > 1e-3) {
            pen.both_sides(&side);
        }
    }
}

fn on_nose(out: f32) -> impl Fn(f32, Option<f32>, f32) -> Point {
    move |x, y, z| match y {
        Some(y) => [nose_at(y) - nose_rake(z) + out, y, z],
        None => over(x, z, out),
    }
}

fn on_tail(out: f32) -> impl Fn(f32, Option<f32>, f32) -> Point {
    move |x, y, z| match y {
        Some(y) => [tail_at(y) + tail_rake(z) - out, y, z],
        None => over(x, z, out),
    }
}

/// El pájaro de Mazda en su óvalo.
fn emblem(pen: &mut Pen, z: f32, size: f32, place: &dyn Fn(f32, f32) -> Point) {
    let oval: Vec<Point> = (0..=28)
        .map(|i| {
            let (sin, cos) = (i as f32 / 28.0 * TAU).sin_cos();
            place(size * 1.22 * cos, z + size * sin)
        })
        .collect();
    pen.weight(0.95).path(&oval);
    let wing = |side: f32| [(1.16, 0.34), (0.70, 0.42), (0.36, 0.14), (0.0, -0.26)].map(|(y, up)| place(side * y * size, z + up * size));
    pen.weight(0.85).path(&wing(1.0));
    pen.path(&wing(-1.0));
}

/// Parrilla en escudo con su ala cromada, focos angostos y parachoques.
fn front(pen: &mut Pen, badge: bool) {
    let row = |z: f32| -> Vec<Point> {
        let edge = half(FRONT_CORNER);
        ACROSS.iter().map(|&(side, _)| [nose_at(side * edge) - nose_rake(z), side * (edge - tuck(FRONT_CORNER, z)), z]).collect()
    };
    let rows = [0.27, SKIRT, 0.60, 0.745, 0.885, belt(FRONT_CORNER)].map(row);
    for (i, pair) in rows.windows(2).enumerate() {
        pen.tone(if i == 0 { Tone::Dark } else { Tone::Body }).skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&rows[0]);
    pen.weight(0.5).path(&rows[1]);

    // (distancia al centro, borde de abajo, borde de arriba)
    const GRILLE: [(f32, f32, f32); 6] = [(0.0, 0.535, 0.895), (0.14, 0.545, 0.895), (0.27, 0.58, 0.893), (0.37, 0.645, 0.888), (0.44, 0.73, 0.880), (0.485, 0.835, 0.870)];
    let low = GRILLE.map(|(y, z, _)| face_point(y, z));
    cover(pen, Tone::Dark, &GRILLE.map(|(y, low, high)| (0.0, Some(y), low, high)), &on_nose(0.014));
    // Malla.
    let span = |z: f32| along(&[(0.835, 0.485), (0.73, 0.44), (0.645, 0.37), (0.58, 0.27), (0.545, 0.14)], z);
    pen.weight(0.26);
    for z in [0.85, 0.805, 0.76, 0.715, 0.67, 0.625, 0.58] {
        let wide = span(z) - 0.01;
        pen.path(&steps(-wide, wide, 8).map(|y| face_point(y, z)).collect::<Vec<_>>());
    }
    // El ala: nace en el foco, baja y pasa por debajo de la parrilla.
    let below = [(0.0, 0.508), (0.145, 0.517), (0.285, 0.548), (0.40, 0.615), (0.485, 0.705), (0.545, 0.80)].map(|(y, z)| face_point(y, z));
    pen.tone(Tone::Lamp);
    band(pen, &below, &low);
    pen.weight(0.9).both_sides(&below);
    pen.both_sides(&low);
    if badge {
        emblem(pen, 0.735, 0.062, &|y, z| {
            let [x, y, z] = face_point(y, z);
            [x + 0.012, y, z]
        });
    }

    // Toma de aire de abajo.
    const INTAKE: [(f32, f32, f32); 4] = [(0.0, 0.395, 0.462), (0.28, 0.397, 0.462), (0.44, 0.410, 0.458), (0.53, 0.428, 0.440)];
    cover(pen, Tone::Dark, &INTAKE.map(|(y, low, high)| (0.0, Some(y), low, high)), &on_nose(0.014));

    // Focos: angostos, terminan en punta sobre el tapabarro. Adentro, la luz.
    const LAMP: [Column; 6] = [(1.70, None, 0.930, 0.936), (1.88, None, 0.858, 0.946), (2.02, None, 0.828, 0.936), (FRONT_CORNER, None, 0.812, 0.918), (0.0, Some(0.50), 0.816, 0.906), (0.0, Some(0.44), 0.846, 0.892)];
    cover(pen, Tone::Dark, &LAMP, &on_nose(0.012));
    let light = LAMP.map(|(x, y, low, high)| (x, y, low + (high - low) * 0.24, high - (high - low) * 0.24));
    cover(pen, Tone::Lamp, &light[1..5], &on_nose(0.024));
}

/// De lado a lado entre los costados: `bulge` es cuánto se adelanta el centro.
pub(crate) fn bow(edge: Point, bulge: f32, crown: f32) -> [Point; 7] {
    ACROSS.map(|(side, rise)| [edge[0] + bulge * rise, side * edge[1], edge[2] + (crown - edge[2]) * rise])
}

/// Capó, parabrisas y techo.
fn top(pen: &mut Pen) {
    let corner = half(FRONT_CORNER);
    let lip = ACROSS.map(|(side, _)| {
        let z = belt(FRONT_CORNER);
        [nose_at(side * corner) - nose_rake(z), side * (corner - tuck(FRONT_CORNER, z)), z]
    });
    let hood = [2.02, 1.90, 1.66, 1.55, 1.20, COWL].map(|x| {
        let bulge = along(&[(2.02, 0.10), (1.66, 0.13), (COWL, 0.19)], x);
        let rise = along(&[(2.02, 0.022), (1.66, 0.052), (COWL, 0.05)], x);
        bow(hull(x, belt(x)), bulge, belt(x) + rise)
    });
    let hood: Vec<[Point; 7]> = std::iter::once(lip).chain(hood).collect();
    pen.tone(Tone::Body);
    // El lomo del tapabarro sigue los mismos quiebres que el costado.
    for pair in hood.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&hood[0]);
    pen.path(&hood[6]);
    let raised = |p: Point| [p[0], p[1], p[2] + 0.004];
    for (i, weight) in [(1, 0.7), (5, 0.7), (2, 0.28), (4, 0.28)] {
        pen.weight(weight).path(&hood.iter().map(|s| raised(s[i])).collect::<Vec<_>>());
    }
    pen.weight(0.6).both_sides(&steps(1.90, COWL, 8).map(|x| over(x, belt(x), 0.0)).collect::<Vec<_>>());

    let glass: Vec<[Point; 7]> = steps(COWL, BROW, 4)
        .map(|x| {
            let t = (COWL - x) / (COWL - BROW);
            bow(cabin(x, eave(x)), 0.19 - 0.09 * t, 1.165 + (1.612 - 1.165) * t + 0.03 * t * (1.0 - t))
        })
        .collect();
    pen.tone(Tone::Glass);
    for pair in glass.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.9).path(&glass[4]);
    pen.both_sides(&glass.iter().map(|s| s[6]).collect::<Vec<_>>());
    pen.weight(0.5);
    for y in [-0.52, 0.04] {
        pen.line([COWL + 0.18, y, 1.17], [COWL + 0.08, y + 0.46, 1.215]);
    }

    let roof = [
        glass[4],
        bow(cabin(-0.10, eave(-0.10)), 0.06, 1.648),
        bow(cabin(-0.45, eave(-0.45)), 0.0, 1.670),
        bow(cabin(-0.90, eave(-0.90)), 0.0, 1.665),
        bow(cabin(-1.35, eave(-1.35)), 0.0, 1.625),
        bow(cabin(STERN, eave(STERN)), -0.07, 1.545),
    ];
    pen.tone(Tone::Body);
    for pair in roof.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.9);
    for i in [0, 6] {
        pen.path(&roof.map(|s| s[i]));
    }
    pen.path(&roof[5]);
    pen.weight(0.4).path(&roof[4]);
    pen.weight(0.35);
    for i in [1, 5] {
        pen.path(&roof.map(|s| raised(s[i])));
    }
    // La aleta de la antena.
    let fin = [[-1.22, 0.0, 1.635], [-1.37, 0.0, 1.688], [-1.42, 0.0, 1.618]];
    pen.tone(Tone::Body).face(&fin);
    pen.weight(0.6).path(&fin);
}

/// Vidrio, portalón, luces y parachoques de atrás.
fn back(pen: &mut Pen, badge: bool) {
    let edge = half(REAR_CORNER);
    let row = |z: f32| ACROSS.map(|(side, _)| [tail_at(side * edge) + tail_rake(z), side * (edge - tuck(REAR_CORNER, z)), z]);
    let shelf = row(belt(REAR_CORNER));
    let spoiler = bow(cabin(STERN, eave(STERN)), -0.07, 1.545);
    // El vidrio nace debajo del alerón, un poco más adelante.
    let under = spoiler.map(|[x, y, z]| [x + 0.05, y, z - 0.045]);
    pen.tone(Tone::Dark).skin(&spoiler, &under);
    let part = |t: f32| -> [Point; 7] { std::array::from_fn(|i| std::array::from_fn(|k| under[i][k] + (shelf[i][k] - under[i][k]) * t)) };
    let (sash, middle) = (part(0.90), part(0.45));
    for pair in [[under, middle], [middle, sash]] {
        for i in 0..6 {
            // Los costados del vidrio van en negro, como sus aletas.
            pen.tone(if i == 0 || i == 5 { Tone::Dark } else { Tone::Glass });
            pen.face(&[pair[0][i], pair[0][i + 1], pair[1][i + 1], pair[1][i]]);
        }
    }
    pen.tone(Tone::Body).skin(&sash, &shelf);
    pen.weight(0.6).path(&sash);
    pen.weight(0.9).both_sides(&steps(STERN, REAR_CORNER, 4).map(|x| cabin(x, eave(x))).collect::<Vec<_>>());
    pen.weight(0.5).both_sides(&[under[5], middle[5], sash[5]]);
    pen.weight(0.6).line([sash[3][0] - 0.01, 0.02, sash[3][2] + 0.03], [sash[3][0] + 0.03, 0.36, sash[3][2] + 0.045]);

    let rows = [belt(REAR_CORNER), 1.075, 0.935, 0.60, SKIRT, 0.32].map(row);
    for (i, pair) in rows.windows(2).enumerate() {
        pen.tone(if i == 4 { Tone::Dark } else { Tone::Body }).skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&rows[5]);
    pen.weight(0.6).path(&rows[0]);
    let out = |y: f32, z: f32| [tail_at(y) + tail_rake(z) - 0.012, y, z];
    // El corte del portalón, la patente y su hueco.
    pen.weight(0.65).both_sides(&[out(0.60, 0.985), out(0.585, 0.80), out(0.53, 0.68), out(0.0, 0.66)]);
    pen.weight(0.35).both_sides(&[out(0.0, 0.915), out(0.40, 0.905), out(0.47, 0.80), out(0.43, 0.735), out(0.0, 0.725)]);
    pen.weight(0.5).closed(&[out(-0.26, 0.755), out(0.26, 0.755), out(0.26, 0.87), out(-0.26, 0.87)]);
    if badge {
        emblem(pen, 1.035, 0.052, &out);
    }

    const LAMP: [Column; 6] = [(-1.68, None, 1.080, 1.084), (-1.80, None, 1.035, 1.094), (-1.98, None, 0.998, 1.100), (REAR_CORNER, None, 0.985, 1.098), (0.0, Some(0.55), 0.990, 1.090), (0.0, Some(0.36), 1.045, 1.075)];
    cover(pen, Tone::Lamp, &LAMP, &on_tail(0.012));
    // El plástico negro sube entre los dos arcos de atrás.
    let bumper = [(R - CLADDING + 0.02, None), (-1.98, None), (REAR_CORNER, None), (0.0, Some(0.50)), (0.0, Some(0.25)), (0.0, Some(0.0))];
    cover(pen, Tone::Dark, &bumper.map(|(x, y)| (x, y, SKIRT, 0.49)), &on_tail(0.010));
    // Escapes.
    for y in [-0.50, 0.50] {
        pen.weight(0.7).ring([-2.21, y, 0.365], Axis::X, 0.036, 16);
    }
}

fn underside(pen: &mut Pen) {
    pen.tone(Tone::Dark).face(&[[F + 0.6, -0.56, 0.30], [F + 0.6, 0.56, 0.30], [R - 0.6, 0.56, 0.32], [R - 0.6, -0.56, 0.32]]);
    for x in [F, R] {
        pen.weight(0.35).turned([x, 0.0, TIRE_RADIUS], Axis::Y, &[(-0.60, 0.03), (0.60, 0.03)], 10);
    }
}

pub(crate) fn interior(pen: &mut Pen) {
    let dash = F - 0.78;
    pen.weight(0.35).tone(Tone::Dark);
    pen.face(&[[dash, -0.70, 0.80], [dash, 0.70, 0.80], [dash, 0.70, 1.04], [dash, -0.70, 1.04]]);
    for x in [F - 1.50, F - 2.42] {
        for y in [-0.36, 0.36] {
            let back = |x: f32| {
                [(-0.23, 0.62), (0.23, 0.62), (0.21, 1.18), (0.14, 1.25), (-0.14, 1.25), (-0.21, 1.18)]
                    .map(|(dy, z)| [x - (z - 0.62) * 0.28, y + dy, z])
            };
            let (front, rear) = (back(x), back(x - 0.10));
            pen.weight(0.4).face(&front);
            pen.face(&rear);
            pen.skin(&front, &rear);
            pen.closed(&front);
            let head = [(-0.12, 1.27), (0.12, 1.27), (0.10, 1.40), (-0.10, 1.40)].map(|(dy, z)| [x - 0.21, y + dy, z]);
            pen.face(&head);
            pen.closed(&head);
        }
    }
}

/// Las piezas, por sigla o por nombre: los nombres son los que usa la biblioteca de autos.
pub(crate) fn parts(wheels: &[Point; 4]) -> Vec<Part> {
    const ENGINE_BAY: View = View::degrees(-40.0, 34.0, 1.8);
    const CABIN: View = View::degrees(62.0, 28.0, 1.9);
    const BELOW: View = View::degrees(-52.0, 16.0, 1.6);
    let dash = F - 0.80;
    let mut parts = Vec::new();
    let mut add = |modules: &[&'static str], anchor: Point, view, draw: &dyn Fn(&mut Pen)| {
        let mut pen = Pen::new(0.9);
        draw(&mut pen);
        parts.extend(modules.iter().map(|&module| Part { module, segments: pen.segments.clone(), anchor, view }));
    };
    let boxed = |pen: &mut Pen, [x, y, z]: Point, [a, b, c]: Point| {
        pen.cuboid([x + a / 2.0, y - b / 2.0, z - c / 2.0], [x - a / 2.0, y + b / 2.0, z + c / 2.0]);
    };

    // Motor atravesado, con la caja a su lado izquierdo.
    add(&["PCM"], [F + 0.18, -0.12, 0.88], ENGINE_BAY, &|pen| {
        pen.cuboid([F + 0.38, -0.42, 0.42], [F - 0.02, 0.14, 0.76]);
        pen.cuboid([F + 0.30, -0.40, 0.76], [F + 0.06, 0.12, 0.84]);
        for i in 0..4 {
            pen.weight(0.7).ring([F + 0.18, 0.04 - i as f32 * 0.12, 0.84], Axis::Z, 0.045, 14);
        }
        for (x, z, radius) in [(F + 0.18, 0.50, 0.08), (F + 0.30, 0.68, 0.05)] {
            pen.weight(0.8).ring([x, -0.45, z], Axis::Y, radius, 18);
        }
    });
    add(&["TCM"], [F + 0.14, 0.34, 0.66], ENGINE_BAY, &|pen| {
        for (y, radius) in [(0.16, 0.20), (0.26, 0.18), (0.40, 0.15), (0.50, 0.10)] {
            pen.ring([F + 0.14, y, 0.48], Axis::Y, radius, 24);
        }
        for turn in [0.0, 0.25, 0.5, 0.75] {
            pen.weight(0.5).path(&[(0.16, 0.20), (0.26, 0.18), (0.40, 0.15), (0.50, 0.10)].map(|(y, r)| on_ring([F + 0.14, y, 0.48], Axis::Y, r, turn)));
        }
    });
    add(&["Frenos ABS"], [F, -0.70, 0.52], View::degrees(-58.0, 12.0, 1.7), &|pen| {
        boxed(pen, [F - 0.24, -0.52, 0.76], [0.16, 0.14, 0.14]);
        for wheel in wheels {
            let hub = [wheel[0], wheel[1].signum() * 0.68, wheel[2]];
            pen.weight(0.9).ring(hub, Axis::Y, 0.155, 24);
            pen.weight(0.5).ring(hub, Axis::Y, 0.08, 16);
        }
    });
    add(&["Freno eléctrico"], [COWL + 0.12, 0.40, 0.90], ENGINE_BAY, &|pen| {
        for (x, radius) in [(COWL + 0.04, 0.11), (COWL + 0.16, 0.11), (COWL + 0.28, 0.04)] {
            pen.ring([x, 0.40, 0.84], Axis::X, radius, 18);
        }
    });
    add(&["Presión de ruedas"], [R, -TIRE_Y, 2.0 * TIRE_RADIUS], View::degrees(-20.0, 10.0, 1.5), &|pen| {
        for wheel in wheels {
            pen.ring(*wheel, Axis::Y, 0.29, 30);
            pen.ring(on_ring(*wheel, Axis::Y, 0.25, 0.125), Axis::Y, 0.02, 10);
        }
    });

    // El volante, inclinado hacia quien maneja.
    let steering = [dash - 0.26, 0.37, 0.98];
    let on_wheel = move |radius: f32, turn: f32| {
        let (sin, cos) = (turn * TAU).sin_cos();
        [steering[0] + radius * sin * 0.42, steering[1] + radius * cos, steering[2] + radius * sin * 0.90]
    };
    add(&["Dirección"], on_wheel(0.185, 0.25), CABIN, &|pen| {
        for radius in [0.185, 0.165] {
            pen.closed(&(0..28).map(|i| on_wheel(radius, i as f32 / 28.0)).collect::<Vec<_>>());
        }
        for turn in [0.0, 0.5, 0.75] {
            pen.line(on_wheel(0.06, turn), on_wheel(0.165, turn));
        }
        pen.weight(0.6).path(&[steering, [dash, 0.37, 0.86], [F - 0.16, 0.34, 0.42]]);
        pen.line([F - 0.16, -0.60, 0.38], [F - 0.16, 0.60, 0.38]);
    });
    add(&["Tablero"], [dash - 0.02, 0.37, 1.16], CABIN, &|pen| {
        for y in [0.27, 0.47] {
            pen.ring([dash - 0.02, y, 1.07], Axis::X, 0.065, 20);
            pen.line([dash - 0.02, y, 1.07], [dash - 0.02, y + 0.03, 1.11]);
        }
        pen.path(&[[0.16, 1.0], [0.17, 1.12], [0.26, 1.16], [0.48, 1.16], [0.57, 1.12], [0.58, 1.0]].map(|[y, z]| [dash - 0.02, y, z]));
    });
    add(&["Proyector de datos"], [dash + 0.14, 0.37, 1.20], CABIN, &|pen| {
        pen.closed(&[[COWL - 0.22, 0.25, 1.20], [COWL - 0.22, 0.49, 1.20], [COWL - 0.32, 0.49, 1.29], [COWL - 0.32, 0.25, 1.29]]);
    });
    add(&["Pantalla central", "Radio y pantalla"], [dash - 0.02, 0.0, 1.13], CABIN, &|pen| {
        pen.closed(&[[-0.13, 1.0], [0.13, 1.0], [0.13, 1.13], [-0.13, 1.13]].map(|[y, z]| [dash - 0.02, y, z]));
        pen.weight(0.5).closed(&[[-0.115, 1.015], [0.115, 1.015], [0.115, 1.115], [-0.115, 1.115]].map(|[y, z]| [dash - 0.02, y, z]));
    });
    add(&["Climatización"], [dash - 0.02, -0.58, 1.02], CABIN, &|pen| {
        for y in [-0.64, -0.20, 0.17, 0.66] {
            boxed(pen, [dash, y, 0.97], [0.02, 0.10, 0.045]);
        }
        pen.weight(0.6).cuboid([dash + 0.08, -0.24, 0.66], [dash + 0.24, 0.10, 0.86]);
    });
    add(&["Carrocería"], [dash + 0.06, -0.62, 0.76], CABIN, &|pen| {
        boxed(pen, [dash + 0.06, -0.62, 0.68], [0.06, 0.20, 0.16]);
        pen.weight(0.5);
        for i in 0..4 {
            pen.line([dash + 0.03, -0.70, 0.63 + i as f32 * 0.03], [dash + 0.03, -0.54, 0.63 + i as f32 * 0.03]);
        }
    });
    add(&["Llave y partida"], [dash - 0.02, 0.62, 0.90], CABIN, &|pen| {
        pen.ring([dash - 0.02, 0.62, 0.90], Axis::X, 0.024, 14);
        pen.ring([dash - 0.02, 0.62, 0.90], Axis::X, 0.014, 10);
    });
    add(&["Pasarela"], [dash + 0.05, 0.62, 0.72], CABIN, &|pen| boxed(pen, [dash + 0.05, 0.62, 0.66], [0.04, 0.13, 0.09]));
    add(&["Selector de marchas"], [F - 1.20, 0.0, 0.88], CABIN, &|pen| {
        boxed(pen, [F - 1.20, 0.0, 0.62], [0.22, 0.13, 0.07]);
        pen.line([F - 1.20, 0.0, 0.66], [F - 1.18, 0.0, 0.82]);
        pen.ring([F - 1.18, 0.0, 0.85], Axis::Y, 0.034, 14);
        pen.ring([F - 1.18, 0.0, 0.85], Axis::X, 0.034, 14);
    });
    add(&["Airbags"], [F - 1.02, 0.0, 0.62], CABIN, &|pen| {
        boxed(pen, [F - 1.02, 0.0, 0.52], [0.14, 0.12, 0.06]);
        pen.closed(&(0..16).map(|i| on_wheel(0.055, i as f32 / 16.0)).collect::<Vec<_>>());
        pen.closed(&[[-0.56, 0.93], [-0.30, 0.93], [-0.30, 1.02], [-0.56, 1.02]].map(|[y, z]| [dash, y, z]));
    });
    add(&["Radar delantero"], [NOSE + 0.03, 0.0, 0.735], View::degrees(-65.0, 12.0, 1.8), &|pen| {
        for radius in [0.03, 0.065, 0.10] {
            pen.ring([NOSE + 0.03, 0.0, 0.735], Axis::X, radius, 22);
        }
    });
    add(&["Cámara delantera", "Asistencia de manejo"], [BROW + 0.02, 0.0, 1.50], View::degrees(-60.0, 22.0, 1.8), &|pen| {
        boxed(pen, [BROW + 0.04, 0.0, 1.50], [0.09, 0.14, 0.05]);
        pen.ring([BROW + 0.09, 0.0, 1.50], Axis::X, 0.018, 12);
    });
    add(&["Freno de mano"], [F - 1.38, 0.10, 0.72], CABIN, &|pen| {
        boxed(pen, [F - 1.38, 0.10, 0.665], [0.06, 0.04, 0.015]);
        for y in [-0.70, 0.70] {
            boxed(pen, [R + 0.16, y, TIRE_RADIUS], [0.10, 0.09, 0.09]);
        }
    });
    add(&["Portalón eléctrico"], [-1.90, 0.60, 1.31], View::degrees(130.0, 20.0, 1.6), &|pen| {
        pen.both_sides(&[[STERN, 0.60, 1.46], [-2.04, 0.62, 1.16]]);
        boxed(pen, [R - 0.76, 0.0, 1.02], [0.06, 0.18, 0.08]);
    });
    add(&["Tracción 4x4"], [R + 0.22, 0.0, 0.52], BELOW, &|pen| {
        for (x, radius) in [(R + 0.32, 0.05), (R + 0.22, 0.10), (R + 0.04, 0.12), (R - 0.08, 0.06)] {
            pen.ring([x, 0.0, TIRE_RADIUS], Axis::X, radius, 18);
        }
        for y in [-0.025, 0.025] {
            pen.weight(0.5).line([R + 0.32, y, TIRE_RADIUS], [F - 0.05, y, 0.40]);
        }
    });
    add(&["Batería principal"], [0.0, 0.0, 0.44], BELOW, &|pen| {
        pen.cuboid([F - 0.72, -0.62, 0.28], [R + 0.62, 0.62, 0.42]);
        for i in 1..6 {
            let x = F - 0.72 - i as f32 * 0.226;
            pen.weight(0.5).line([x, -0.62, 0.42], [x, 0.62, 0.42]);
        }
    });
    add(&["Motor eléctrico", "Sistema híbrido"], [F - 0.10, 0.0, 0.46], ENGINE_BAY, &|pen| {
        for y in [-0.14, 0.0, 0.14] {
            pen.ring([F - 0.10, y, 0.40], Axis::Y, 0.12, 22);
        }
    });
    add(&["Cargador"], [R - 0.42, 0.905, 0.94], View::degrees(130.0, 18.0, 1.7), &|pen| {
        pen.ring([R - 0.42, 0.91, 0.94], Axis::Y, 0.065, 20);
        pen.ring([R - 0.42, 0.91, 0.94], Axis::Y, 0.03, 12);
    });
    add(&["Conexión a internet"], [R + 0.02, 0.0, 1.70], View::degrees(-40.0, 24.0, 1.3), &|pen| {
        pen.closed(&[[-1.22, 0.0, 1.635], [-1.37, 0.0, 1.688], [-1.42, 0.0, 1.618]]);
    });
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Body;
    use crate::vehicle::MAZDA;

    #[test]
    fn it_has_the_size_of_the_car() {
        let shape = draw(true);
        let reach = |axis: usize| shape.faces.iter().flat_map(|f| &f.points).map(|p| p[axis]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (tail, nose) = reach(0);
        assert!((nose - tail - 4.55).abs() < 0.08, "largo {}", nose - tail);
        assert!((reach(2).1 - 1.675).abs() < 0.02, "alto {}", reach(2).1);
        assert!(reach(2).0 > -0.001);
        assert!(shape.faces.iter().flat_map(|f| f.points.iter().flatten()).all(|c| c.is_finite()));
    }

    #[test]
    fn the_computers_of_the_cx5_have_a_place() {
        let shape = Shape::new(Body::Cx5);
        let lost: Vec<_> = MAZDA.iter().filter(|m| shape.part(m).is_none()).map(|m| m.name).collect();
        assert!(lost.is_empty(), "{lost:?}");
    }
}
