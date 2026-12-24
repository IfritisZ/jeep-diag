//! El Hyundai Accent sedán (2018 a 2022) en líneas: 2.600 mm entre ejes, 4,44 m de largo, 1,729 de ancho y
//! 1,46 de alto, según la ficha chilena. El frente es el del 2021. Las proporciones se midieron sobre fotos;
//! la posición de las piezas es aproximada.

use std::f32::consts::TAU;

use crate::shape::{Axis, Part, Pen, Point, Shape, Tone, on_ring, wheel};
use crate::suv::{self, ACROSS, Column, along, band, bow, cover, panel, steps};

const WHEELBASE: f32 = 2.600;
const TIRE_RADIUS: f32 = 0.311;
const RIM_RADIUS: f32 = 0.205;
const F: f32 = WHEELBASE / 2.0;
const R: f32 = -F;
/// El neumático compartido es de un auto más ancho: aquí va más adentro.
const TIRE_Y: f32 = 0.835;
const NOSE: f32 = 2.14;
const TAIL: f32 = -2.30;
const FRONT_CORNER: f32 = 2.00;
const REAR_CORNER: f32 = -2.12;
/// Base y borde de arriba del parabrisas, a los lados.
const COWL: f32 = 1.04;
const BROW: f32 = 0.32;
/// Borde de arriba y de abajo del vidrio de atrás: ahí empieza la tapa de la maleta.
const STERN: f32 = -0.95;
const DECK: f32 = -1.66;
const ARCH: f32 = 0.365;
const WINDOW: (f32, f32) = (0.90, -1.30);
/// Lo negro entre las puertas y delante del vidrio chico de atrás.
const PILLARS: [(f32, f32); 2] = [(-0.18, -0.30), (-1.03, -1.09)];

pub(crate) fn draw() -> Shape {
    let wheels =
        [[F, -TIRE_Y, TIRE_RADIUS], [F, TIRE_Y, TIRE_RADIUS], [R, -TIRE_Y, TIRE_RADIUS], [R, TIRE_Y, TIRE_RADIUS]];
    let mut pen = Pen::new(1.0);
    sides(&mut pen);
    cabin_sides(&mut pen);
    front(&mut pen);
    top(&mut pen);
    back(&mut pen);
    pen.tone(Tone::Dark).face(&[[F + 0.5, -0.50, 0.24], [F + 0.5, 0.50, 0.24], [R - 0.6, 0.50, 0.26], [R - 0.6, -0.50, 0.26]]);
    for x in [F, R] {
        pen.weight(0.35).turned([x, 0.0, TIRE_RADIUS], Axis::Y, &[(-0.60, 0.03), (0.60, 0.03)], 10);
    }
    let mut inside = Pen::new(1.0);
    suv::interior(&mut inside);
    for segment in &mut inside.segments {
        (segment.from, segment.to) = (fit(segment.from), fit(segment.to));
    }
    inside.faces.iter_mut().flat_map(|f| &mut f.points).for_each(|p| *p = fit(*p));
    pen.segments.append(&mut inside.segments);
    pen.faces.append(&mut inside.faces);
    for x in [F, R] {
        for side in [-1.0, 1.0] {
            let mut one = Pen::new(1.0);
            wheel(&mut one, [x, 0.0, TIRE_RADIUS], side, TIRE_RADIUS, RIM_RADIUS);
            let inward = side * 0.05;
            for segment in &mut one.segments {
                segment.from[1] -= inward;
                segment.to[1] -= inward;
            }
            one.faces.iter_mut().flat_map(|f| &mut f.points).for_each(|p| p[1] -= inward);
            one.drums.iter_mut().for_each(|d| d.center[1] -= inward);
            pen.segments.append(&mut one.segments);
            pen.faces.append(&mut one.faces);
            pen.drums.append(&mut one.drums);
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

/// Lo de adentro es lo mismo que en el otro auto, llevado a este tamaño.
fn fit([x, y, z]: Point) -> Point {
    [x * 0.964 + 0.10, y * 0.93, z * 0.86]
}

fn parts(wheels: &[Point; 4]) -> Vec<Part> {
    let mut parts = suv::parts(wheels);
    for part in &mut parts {
        // Estas dos se dibujan sobre las ruedas, que ya están en su lugar.
        if ["Frenos ABS", "Presión de ruedas"].contains(&part.module) {
            continue;
        }
        part.anchor = fit(part.anchor);
        for segment in &mut part.segments {
            (segment.from, segment.to) = (fit(segment.from), fit(segment.to));
        }
    }
    parts
}

fn half(x: f32) -> f32 {
    along(&[(NOSE, 0.0), (2.10, 0.34), (FRONT_CORNER, 0.58), (1.86, 0.73), (1.68, 0.805), (1.46, 0.85), (1.20, 0.8645), (-1.35, 0.8645), (-1.75, 0.84), (-1.98, 0.76), (REAR_CORNER, 0.66), (-2.24, 0.42), (TAIL, 0.0)], x)
}

fn nose_at(y: f32) -> f32 {
    along(&[(0.58, FRONT_CORNER), (0.34, 2.10), (0.0, NOSE)], y.abs())
}

fn tail_at(y: f32) -> f32 {
    along(&[(0.66, REAR_CORNER), (0.42, -2.24), (0.0, TAIL)], y.abs())
}

/// Quiebran en las mismas alturas que las filas de caras del costado, para que no se abran rendijas.
fn nose_rake(z: f32) -> f32 {
    along(&[(0.77, 0.10), (0.71, 0.055), (0.57, 0.012), (0.48, 0.0), (0.29, 0.012), (0.19, 0.06)], z)
}

/// Sobresalen el labio de la maleta y el parachoques; entre los dos se mete.
fn tail_rake(z: f32) -> f32 {
    along(&[(1.045, 0.0), (0.985, 0.012), (0.845, 0.055), (0.55, 0.0), (0.29, 0.03), (0.24, 0.06)], z)
}

fn belt(x: f32) -> f32 {
    along(&[(FRONT_CORNER, 0.77), (1.80, 0.835), (1.46, 0.90), (COWL, 0.945), (0.85, 0.955), (WINDOW.1, 1.03), (DECK, 1.045), (REAR_CORNER, 1.045)], x)
}

fn tuck(x: f32, z: f32) -> f32 {
    along(&[(0.80, 0.045), (0.62, 0.012), (0.45, 0.0), (0.20, 0.0), (0.06, 0.014), (0.0, 0.045)], belt(x) - z)
}

fn hull(x: f32, z: f32) -> Point {
    let ahead = ((x - 1.50) / (FRONT_CORNER - 1.50)).clamp(0.0, 1.0);
    let behind = ((x + 1.60) / (REAR_CORNER + 1.60)).clamp(0.0, 1.0);
    [x - ahead * nose_rake(z) + behind * tail_rake(z), half(x) - tuck(x, z), z]
}

fn over(x: f32, z: f32, out: f32) -> Point {
    let [x, y, z] = hull(x, z);
    [x, y + out, z]
}

fn sill(x: f32) -> f32 {
    let base = along(&[(FRONT_CORNER, 0.19), (F, 0.19), (R, 0.21), (REAR_CORNER, 0.24)], x);
    let arch = [F, R].into_iter().filter(|c| (x - c).abs() < ARCH).map(|c| TIRE_RADIUS + (ARCH * ARCH - (x - c).powi(2)).sqrt());
    arch.fold(base, f32::max)
}

/// Donde el costado de la cabina se junta con el parabrisas, el techo y el vidrio de atrás.
fn eave(x: f32) -> f32 {
    along(&[(COWL, 0.945), (BROW, 1.330), (0.05, 1.385), (-0.25, 1.402), (-0.60, 1.375), (STERN, 1.300), (-1.35, 1.170), (DECK, 1.045)], x)
}

fn cabin(x: f32, z: f32) -> Point {
    let [at, y, low] = hull(x, belt(x));
    [at, y - (z - low) * 0.46, z]
}

fn window_low(x: f32) -> f32 {
    belt(x) + 0.020
}

fn window_high(x: f32) -> f32 {
    let high = along(&[(WINDOW.0, 0.985), (0.40, 1.255), (0.25, 1.310), (0.0, 1.345), (-0.25, 1.352), (-0.60, 1.320), (-1.0, 1.215), (WINDOW.1, 1.050)], x);
    high.max(window_low(x))
}

fn stations() -> Vec<f32> {
    let mut all = vec![FRONT_CORNER, 1.93, 1.86, 1.80, 1.68, 1.50, 1.46, 1.20, COWL, 0.85, 0.40, 0.0, -0.45, -0.90, -1.35, -1.60, DECK, -1.75, -1.86, -1.98, -2.05, REAR_CORNER, WINDOW.1];
    for center in [F, R] {
        all.extend([center - ARCH - 0.002, center + ARCH + 0.002]);
        all.extend((0..=16).map(|i| center - ARCH * (i as f32 / 16.0 * TAU / 2.0).cos() * 0.999));
    }
    all.sort_by(|a, b| b.total_cmp(a));
    all
}

fn sides(pen: &mut Pen) {
    let xs = stations();
    let row = |height: &dyn Fn(f32) -> f32| -> Vec<Point> { xs.iter().map(|&x| hull(x, height(x).max(sill(x)))).collect() };
    let rows = [row(&sill), row(&|_| 0.29), row(&|_| 0.48), row(&|x| belt(x) - 0.20), row(&|x| belt(x) - 0.06), row(&belt)];
    pen.tone(Tone::Body);
    for pair in rows.windows(2) {
        band(pen, &pair[0], &pair[1]);
    }
    pen.weight(0.85).both_sides(&rows[0]);

    // El hueco de las ruedas y su reborde, del color del auto.
    for center in [F, R] {
        let arc = |radius: f32, place: &dyn Fn(f32, f32) -> Point| -> Vec<Point> {
            (0..=24)
                .map(|i| {
                    let (sin, cos) = ((-0.03 + i as f32 / 24.0 * 0.56) * TAU).sin_cos();
                    place(center + radius * cos, TIRE_RADIUS + radius * sin)
                })
                .collect()
        };
        let inner = arc(ARCH - 0.005, &|x, z| over(x, z, 0.004));
        pen.weight(0.9).both_sides(&inner);
        pen.weight(0.35).both_sides(&arc(ARCH + 0.045, &|x, z| over(x, z, 0.004)));
        let deep = arc(ARCH, &|x, z| [x, 0.54, z]);
        pen.tone(Tone::Dark).skin_both(&inner, &deep);
        pen.faces_both(&deep);
    }

    let line = |points: &[(f32, f32)]| -> Vec<Point> { points.iter().map(|&(x, z)| over(x, z, 0.004)).collect() };
    pen.weight(0.7).both_sides(&line(&[(0.87, belt(0.87)), (0.875, 0.80), (0.86, 0.48), (0.84, 0.29), (-0.80, 0.29)]));
    pen.both_sides(&line(&[(-0.24, belt(-0.24)), (-0.235, 0.70), (-0.22, 0.29)]));
    pen.both_sides(&line(&[(WINDOW.1, belt(WINDOW.1)), (-1.28, 0.90), (-1.17, 0.76), (-1.03, 0.60), (-0.96, 0.48)]));
    // El pliegue que une el foco con la luz de atrás, y el de abajo de las puertas.
    pen.weight(0.28).both_sides(&line(&[(1.40, 0.82), (0.85, 0.80), (-0.30, 0.835), (-1.25, 0.89), (-1.72, 0.925)]));
    pen.both_sides(&line(&[(0.80, 0.40), (0.20, 0.385), (-0.45, 0.40), (-0.85, 0.44)]));
    for (x, z) in [(0.02, 0.862), (-0.94, 0.905)] {
        let grip = [over(x, z, 0.02), over(x - 0.19, z + 0.008, 0.02), over(x - 0.19, z + 0.032, 0.02), over(x, z + 0.024, 0.02)];
        pen.weight(0.55).tone(Tone::Body).faces_both(&grip);
        pen.both_sides(&[grip[0], grip[1], grip[2], grip[3], grip[0]]);
    }
    // La tapa de la bencina, solo a la izquierda.
    let cap: Vec<Point> = (0..20).map(|i| on_ring([-1.50, 0.0, 0.86], Axis::Y, 0.075, i as f32 / 20.0)).map(|[x, _, z]| over(x, z, 0.004)).collect();
    pen.weight(0.45).closed(&cap);

    let lens = [[0.62, 0.885, 0.985], [0.62, 1.055, 1.005], [0.62, 1.045, 1.110], [0.62, 0.895, 1.100]];
    let shell = [[0.79, 0.905, 1.000], [0.76, 1.020, 1.010], [0.76, 1.015, 1.080], [0.79, 0.910, 1.080]];
    pen.weight(0.7).tone(Tone::Body);
    for i in 0..4 {
        let next = (i + 1) % 4;
        pen.faces_both(&[lens[i], lens[next], shell[next], shell[i]]);
        pen.both_sides(&[lens[i], shell[i]]);
    }
    pen.faces_both(&shell);
    pen.tone(Tone::Dark).faces_both(&lens);
    for ring in [lens, shell] {
        pen.both_sides(&[ring[0], ring[1], ring[2], ring[3], ring[0]]);
    }
    pen.faces_both(&[[0.78, 0.80, 0.965], [0.66, 0.80, 0.965], [0.66, 0.92, 1.005], [0.75, 0.92, 1.010]]);
}

fn cabin_sides(pen: &mut Pen) {
    let mut xs = vec![COWL, 0.97, WINDOW.0, 0.85, 0.65, 0.40, BROW, 0.25, 0.05, 0.0, -0.25, -0.45, -0.60, -0.80, STERN, -1.0, -1.20, WINDOW.1, -1.35, -1.50, -1.60, DECK];
    xs.extend(PILLARS.iter().flat_map(|&(a, b)| [a, b]));
    xs.sort_by(|a, b| b.total_cmp(a));
    for pair in xs.windows(2) {
        let strip = |low: &dyn Fn(f32) -> f32, high: &dyn Fn(f32) -> f32| {
            let at = |x: f32, z: f32| cabin(x, z.min(eave(x)));
            [at(pair[0], low(pair[0])), at(pair[1], low(pair[1])), at(pair[1], high(pair[1])), at(pair[0], high(pair[0]))]
        };
        pen.tone(Tone::Body);
        if pair[1] >= WINDOW.0 - 1e-4 || pair[0] <= WINDOW.1 + 1e-4 {
            panel(pen, strip(&belt, &eave));
            continue;
        }
        panel(pen, strip(&belt, &window_low));
        panel(pen, strip(&window_high, &eave));
        let dark = PILLARS.iter().any(|&(a, b)| pair[0] <= a + 1e-4 && pair[1] >= b - 1e-4);
        pen.tone(if dark { Tone::Dark } else { Tone::Glass });
        panel(pen, strip(&window_low, &window_high));
    }
    let shown = |x: f32, z: f32| {
        let [x, y, z] = cabin(x, z);
        [x, y + 0.004, z]
    };
    pen.weight(0.7).both_sides(&steps(WINDOW.0, WINDOW.1, 30).map(|x| shown(x, window_high(x))).collect::<Vec<_>>());
    pen.weight(0.9).both_sides(&steps(WINDOW.0, WINDOW.1, 8).map(|x| shown(x, window_low(x))).collect::<Vec<_>>());
    for x in PILLARS.iter().flat_map(|&(a, b)| [a, b]) {
        pen.weight(0.45).both_sides(&[shown(x, window_low(x)), shown(x, window_high(x))]);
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

/// Más columnas entre las del costado, para que lo pegado siga la curva sin hundirse en ella.
fn dense(columns: &[Column]) -> Vec<Column> {
    let mut all = Vec::new();
    for pair in columns.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let count = if a.1.is_none() && b.1.is_none() { 5 } else { 1 };
        let mix = |p: f32, q: f32, i: usize| p + (q - p) * i as f32 / count as f32;
        all.extend((0..count).map(|i| (mix(a.0, b.0, i), a.1, mix(a.2, b.2, i), mix(a.3, b.3, i))));
    }
    all.extend(columns.last());
    all
}

/// La H inclinada en su óvalo. `side` la da vuelta para que se lea bien también desde atrás.
fn emblem(pen: &mut Pen, z: f32, size: f32, side: f32, place: &dyn Fn(f32, f32) -> Point) {
    let at = |a: f32, up: f32| place(side * a * size, z + up * size);
    let oval: Vec<Point> = (0..=28)
        .map(|i| {
            let (sin, cos) = (i as f32 / 28.0 * TAU).sin_cos();
            at(1.75 * cos, sin)
        })
        .collect();
    pen.weight(0.95).path(&oval);
    pen.weight(0.9).path(&[at(-1.0, -0.66), at(-0.45, 0.72)]);
    pen.path(&[at(0.45, -0.72), at(1.0, 0.66)]);
    pen.path(&[at(-0.72, -0.10), at(0.0, 0.10), at(0.72, 0.10)]);
}

fn front(pen: &mut Pen) {
    let edge = half(FRONT_CORNER);
    let row = |z: f32| ACROSS.map(|(side, _)| [nose_at(side * edge) - nose_rake(z), side * (edge - tuck(FRONT_CORNER, z)), z]);
    let rows = [0.19, 0.29, 0.48, 0.57, 0.71, belt(FRONT_CORNER)].map(row);
    pen.tone(Tone::Body);
    for pair in rows.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&rows[0]);

    // Parrilla ancha de seis lados: lo más abierto va arriba, junto a los focos.
    const GRILLE: [(f32, f32, f32); 5] = [(0.0, 0.405, 0.722), (0.34, 0.410, 0.716), (0.42, 0.470, 0.708), (0.50, 0.555, 0.695), (0.565, 0.640, 0.668)];
    let place = on_nose(0.014);
    cover(pen, Tone::Dark, &GRILLE.map(|(y, low, high)| (0.0, Some(y), low, high)), &place);
    let rim = GRILLE.map(|(y, low, _)| on_nose(0.020)(0.0, Some(y), low));
    pen.weight(1.0).both_sides(&rim);
    // Malla de rombos: filas corridas media celda.
    let bottom = |y: f32| along(&[(0.565, 0.640), (0.50, 0.555), (0.42, 0.470), (0.34, 0.410), (0.0, 0.405)], y.abs());
    let weave = on_nose(0.018);
    pen.weight(0.24);
    for i in 0..6 {
        let z = 0.43 + i as f32 * 0.047;
        let points: Vec<(f32, f32)> = (-14..=14).map(|k| (k as f32 * 0.038, z + if (k + i) % 2 == 0 { 0.0 } else { 0.020 })).collect();
        for pair in points.windows(2) {
            if pair.iter().all(|&(y, z)| bottom(y) + 0.006 < z && z < 0.69) {
                pen.line(weave(0.0, Some(pair[0].0), pair[0].1), weave(0.0, Some(pair[1].0), pair[1].1));
            }
        }
    }
    emblem(pen, 0.640, 0.042, 1.0, &|y, z| on_nose(0.028)(0.0, Some(y), z));

    // Toma de aire de abajo, con su labio.
    const INTAKE: [(f32, f32, f32); 3] = [(0.0, 0.275, 0.345), (0.40, 0.278, 0.340), (0.55, 0.292, 0.300)];
    cover(pen, Tone::Dark, &INTAKE.map(|(y, low, high)| (0.0, Some(y), low, high)), &place);
    pen.weight(0.8).both_sides(&[(0.0, 0.245), (0.40, 0.250), (0.57, 0.262)].map(|(y, z)| on_nose(0.018)(0.0, Some(y), z)));

    // El triángulo negro del neblinero.
    const FOG: [Column; 4] = [(1.985, None, 0.330, 0.345), (1.90, None, 0.335, 0.430), (1.845, None, 0.345, 0.505), (1.825, None, 0.365, 0.440)];
    cover(pen, Tone::Dark, &dense(&FOG), &on_nose(0.012));

    // Focos: la punta nace junto a la parrilla y sube por el tapabarro.
    const LAMP: [Column; 7] = [(1.47, None, 0.868, 0.874), (1.62, None, 0.785, 0.858), (1.80, None, 0.722, 0.818), (1.90, None, 0.700, 0.785), (FRONT_CORNER, None, 0.682, 0.752), (0.0, Some(0.53), 0.680, 0.735), (0.0, Some(0.44), 0.716, 0.724)];
    cover(pen, Tone::Dark, &dense(&LAMP), &on_nose(0.014));
    let light = LAMP.map(|(x, y, low, high)| (x, y, low + (high - low) * 0.14, high - (high - low) * 0.14));
    cover(pen, Tone::Lamp, &dense(&light[1..6]), &on_nose(0.022));
}

/// Capó, parabrisas, techo, vidrio de atrás y tapa de la maleta.
fn top(pen: &mut Pen) {
    let corner = half(FRONT_CORNER);
    let lip = ACROSS.map(|(side, _)| {
        let z = belt(FRONT_CORNER);
        [nose_at(side * corner) - nose_rake(z), side * (corner - tuck(FRONT_CORNER, z)), z]
    });
    let hood = [1.86, 1.80, 1.68, 1.50, 1.46, 1.20, COWL].map(|x| {
        let bulge = along(&[(1.86, 0.10), (1.46, 0.13), (COWL, 0.18)], x);
        let rise = along(&[(1.86, 0.030), (1.46, 0.060), (COWL, 0.050)], x);
        bow(hull(x, belt(x)), bulge, belt(x) + rise)
    });
    let hood: Vec<[Point; 7]> = std::iter::once(lip).chain(hood).collect();
    let raised = |p: Point| [p[0], p[1], p[2] + 0.004];
    pen.tone(Tone::Body);
    for pair in hood.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&hood[0]);
    pen.path(&hood[7]);
    for (i, weight) in [(1, 0.7), (5, 0.7), (2, 0.28), (4, 0.28)] {
        pen.weight(weight).path(&hood.iter().map(|s| raised(s[i])).collect::<Vec<_>>());
    }

    let glass: Vec<[Point; 7]> = steps(COWL, BROW, 4)
        .map(|x| {
            let t = (COWL - x) / (COWL - BROW);
            bow(cabin(x, eave(x)), 0.18 - 0.09 * t, 0.995 + (1.402 - 0.995) * t + 0.03 * t * (1.0 - t))
        })
        .collect();
    let roof = [
        glass[4],
        bow(cabin(0.05, eave(0.05)), 0.05, 1.448),
        bow(cabin(-0.25, eave(-0.25)), 0.0, 1.460),
        bow(cabin(-0.60, eave(-0.60)), 0.0, 1.442),
        bow(cabin(STERN, eave(STERN)), -0.07, 1.385),
    ];
    // El vidrio de atrás baja tendido hasta la maleta.
    let rear = [
        roof[4],
        bow(cabin(-1.35, eave(-1.35)), -0.09, 1.245),
        bow(cabin(DECK, eave(DECK)), -0.11, 1.095),
    ];
    pen.tone(Tone::Glass);
    for pair in glass.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    for pair in rear.windows(2) {
        for i in 0..6 {
            pen.tone(if i == 0 || i == 5 { Tone::Body } else { Tone::Glass });
            pen.face(&[pair[0][i], pair[0][i + 1], pair[1][i + 1], pair[1][i]]);
        }
    }
    pen.tone(Tone::Body);
    for pair in roof.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.9).path(&glass[4]);
    pen.both_sides(&glass.iter().map(|s| s[6]).collect::<Vec<_>>());
    pen.weight(0.5);
    for y in [-0.50, 0.04] {
        pen.line([COWL + 0.17, y, 1.00], [COWL + 0.07, y + 0.44, 1.045]);
    }
    for i in [0, 6] {
        pen.weight(0.9).path(&roof.map(|s| s[i]));
        pen.weight(0.8).path(&rear.map(|s| s[i]));
    }
    pen.weight(0.8).path(&roof[4]);
    for i in [1, 5] {
        pen.weight(0.35).path(&roof.map(|s| raised(s[i])));
        pen.weight(0.7).path(&rear.map(|s| raised(s[i])));
    }

    let edge = half(REAR_CORNER);
    let z = belt(REAR_CORNER);
    let end = ACROSS.map(|(side, _)| [tail_at(side * edge) + tail_rake(z), side * (edge - tuck(REAR_CORNER, z)), z]);
    let deck = [
        rear[2],
        bow(hull(-1.75, belt(-1.75)), -0.115, 1.092),
        bow(hull(-1.86, belt(-1.86)), -0.12, 1.086),
        bow(hull(-1.98, belt(-1.98)), -0.13, 1.076),
        bow(hull(-2.05, belt(-2.05)), -0.14, 1.068),
        end,
    ];
    pen.tone(Tone::Body);
    for pair in deck.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.75).path(&deck[0]);
    pen.weight(0.9).path(&deck[5]);
    for i in [1, 5] {
        pen.weight(0.65).path(&deck.map(|s| raised(s[i])));
    }
    // La antena corta de atrás del techo.
    pen.weight(0.9).line([-0.86, 0.0, 1.405], [-1.02, 0.0, 1.545]);
}

/// Tapa de la maleta, luces y parachoques.
fn back(pen: &mut Pen) {
    let edge = half(REAR_CORNER);
    let row = |z: f32| ACROSS.map(|(side, _)| [tail_at(side * edge) + tail_rake(z), side * (edge - tuck(REAR_CORNER, z)), z]);
    let rows = [belt(REAR_CORNER), 0.985, 0.845, 0.48, 0.29, 0.24].map(row);
    pen.tone(Tone::Body);
    for pair in rows.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(0.85).path(&rows[5]);
    let out = |y: f32, z: f32| on_tail(0.012)(0.0, Some(y), z);
    pen.weight(0.65).both_sides(&[out(0.60, 1.035), out(0.585, 0.80), out(0.52, 0.665), out(0.42, 0.645), out(0.0, 0.640)]);
    pen.weight(0.5).closed(&[out(-0.24, 0.715), out(0.0, 0.715), out(0.24, 0.715), out(0.24, 0.835), out(0.0, 0.835), out(-0.24, 0.835)]);
    emblem(pen, 0.925, 0.038, -1.0, &out);

    const LAMP: [Column; 7] = [(-1.70, None, 0.940, 0.946), (-1.80, None, 0.885, 0.955), (-1.93, None, 0.815, 0.955), (-2.04, None, 0.795, 0.945), (REAR_CORNER, None, 0.790, 0.930), (0.0, Some(0.52), 0.805, 0.910), (0.0, Some(0.32), 0.860, 0.880)];
    cover(pen, Tone::Lamp, &dense(&LAMP), &on_tail(0.014));
    // Lo negro de abajo y los reflectantes.
    let bumper = [(-1.93, None, 0.255), (REAR_CORNER, None, 0.265), (0.0, Some(0.50), 0.285), (0.0, Some(0.42), 0.285), (0.0, Some(0.20), 0.285), (0.0, Some(0.0), 0.285)];
    cover(pen, Tone::Dark, &bumper.map(|(x, y, low)| (x, y, low, 0.375)), &on_tail(0.010));
    cover(pen, Tone::Lamp, &[(0.0, Some(0.60), 0.445, 0.475), (0.0, Some(0.42), 0.440, 0.470)], &on_tail(0.012));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Body;
    use crate::vehicle::ACCENT;

    #[test]
    fn it_has_the_size_of_the_car() {
        let shape = Shape::new(Body::Accent);
        let reach = |axis: usize| shape.faces.iter().flat_map(|f| &f.points).map(|p| p[axis]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (tail, nose) = reach(0);
        assert!((nose - tail - 4.44).abs() < 0.08, "largo {}", nose - tail);
        assert!((reach(2).1 - 1.46).abs() < 0.02, "alto {}", reach(2).1);
        assert!(reach(2).0 > -0.001);
        assert!(shape.faces.iter().flat_map(|f| f.points.iter().flatten()).all(|c| c.is_finite()));
    }

    #[test]
    fn its_computers_have_a_place() {
        let shape = Shape::new(Body::Accent);
        let lost: Vec<_> = ACCENT.iter().filter(|m| shape.part(m).is_none()).map(|m| m.name).collect();
        assert!(lost.is_empty(), "{lost:?}");
    }
}
