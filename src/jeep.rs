//! El Wrangler JK, con sus piezas en su lugar.

use std::f32::consts::TAU;

use crate::guide::Lamp;
use crate::shape::{Axis, Doors, Drum, Part, Pen, Point, Segment, Shape, Tone, View, crowned, frame_window, on_ring, wheel};

const TIRE_RADIUS: f32 = 0.39;
const TIRE_Y: f32 = 0.885;
const RIM_RADIUS: f32 = 0.222;

pub(crate) fn draw(doors: Doors) -> Shape {
    let wheelbase = doors.wheelbase();
    let (front, rear) = (wheelbase / 2.0, -wheelbase / 2.0);
    let wheels = [
        [front, -TIRE_Y, TIRE_RADIUS],
        [front, TIRE_Y, TIRE_RADIUS],
        [rear, -TIRE_Y, TIRE_RADIUS],
        [rear, TIRE_Y, TIRE_RADIUS],
    ];
    let pen = body(doors, front, rear);
    Shape {
        body: pen.segments,
        faces: pen.faces,
        drums: pen.drums,
        parts: parts(front, rear, &wheels),
        wheels,
        wheelbase,
        tire: TIRE_RADIUS,
        rim: RIM_RADIUS,
    }
}

/// Las luces del Wrangler, que son las que su central vigila.
impl Shape {
    /// El contorno de una luz de afuera, y su centro.
    pub fn lamp(&self, lamp: Lamp, left: bool) -> (Vec<Segment>, Point) {
        let side = if left { 1.0 } else { -1.0 };
        let (front, rear) = (self.wheelbase / 2.0, -self.wheelbase / 2.0);
        let mut pen = Pen::new(1.0);
        let round = |pen: &mut Pen, center: Point, radius: f32| {
            for part in [1.0, 0.72, 0.44, 0.18] {
                pen.ring(center, Axis::X, radius * part, 24);
            }
            center
        };
        let center = match lamp {
            Lamp::Head => round(&mut pen, [front + 0.524, side * 0.462, 0.925], 0.100),
            Lamp::Fog => round(&mut pen, [front + 0.714, side * 0.655, 0.548], 0.050),
            Lamp::FrontTurn => {
                let at = |y: f32, z: f32| [front + 0.547 - (z - 0.80) * 0.25, side * y, z];
                for z in [0.80, 0.82, 0.84, 0.86, 0.88] {
                    pen.line(at(0.80, z), at(0.90, z));
                }
                pen.closed(&[at(0.80, 0.80), at(0.90, 0.80), at(0.90, 0.88), at(0.80, 0.88)]);
                at(0.85, 0.84)
            }
            Lamp::Rear => {
                let (near, far) = (side * 0.62, side * 0.75);
                pen.cuboid([rear - 0.685, near.min(far), 0.86], [rear - 0.644, near.max(far), 1.07]);
                [rear - 0.685, side * 0.685, 0.965]
            }
        };
        (pen.segments, center)
    }

    /// Para ver juntas la central y una luz: desde dónde, y hacia qué punto.
    pub fn lamp_framing(&self, from: Point, lamp: Lamp, left: bool) -> (View, Point) {
        let (_, at) = self.lamp(lamp, left);
        let rear = lamp == Lamp::Rear;
        let yaw = match (rear, left) {
            (false, false) => -50.0,
            (false, true) => -130.0,
            (true, true) => 130.0,
            (true, false) => 50.0,
        };
        let view = View::degrees(yaw, 20.0, if rear { 1.0 } else { 1.6 });
        (view, [0, 1, 2].map(|i| (from[i] + at[i]) / 2.0))
    }
}

/// Punto del costado de la cabina, que se cierra hacia el techo.
fn cabin(x: f32, z: f32) -> Point {
    [x, 0.745 - (z - BELT) / (EAVE - BELT) * 0.105, z]
}

const BELT: f32 = 1.18;
const EAVE: f32 = 1.755;
const SILL: f32 = 0.60;

fn body(doors: Doors, f: f32, r: f32) -> Pen {
    let mut pen = Pen::new(1.0);
    let (nose, cowl, tail) = (f + 0.50, f - 0.62, r - 0.64);

    front_end(&mut pen, f, nose);
    hood(&mut pen, f, nose, cowl);
    fenders(&mut pen, f, r);
    tub(&mut pen, r, cowl, tail);
    top(&mut pen, doors, f, r, cowl, tail);
    back(&mut pen, r, tail);
    underside(&mut pen, f, r, nose, tail);
    interior(&mut pen, f);
    for x in [f, r] {
        for side in [-1.0, 1.0] {
            wheel(&mut pen, [x, 0.0, TIRE_RADIUS], side, TIRE_RADIUS, RIM_RADIUS);
        }
    }
    pen
}

/// Parrilla de siete ranuras, faros redondos y parachoques.
fn front_end(pen: &mut Pen, f: f32, nose: f32) {
    let shape = [
        (-0.60, 0.70),
        (-0.64, 0.80),
        (-0.64, 0.96),
        (-0.60, 1.035),
        (-0.52, 1.065),
        (0.52, 1.065),
        (0.60, 1.035),
        (0.64, 0.96),
        (0.64, 0.80),
        (0.60, 0.70),
    ];
    let at = |x: f32| shape.map(|(y, z)| [x, y, z]);
    pen.weight(1.0).tone(Tone::Body).face(&at(nose));
    pen.closed(&at(nose));
    pen.skin(&at(nose), &at(nose - 0.07));
    for i in -3..=3 {
        let y = i as f32 * 0.088;
        let slot = [(-0.018, 0.775), (0.018, 0.775), (0.027, 0.80), (0.027, 0.995), (0.018, 1.02), (-0.018, 1.02), (-0.027, 0.995), (-0.027, 0.80)]
            .map(|(dy, z)| [nose + 0.004, y + dy, z]);
        pen.weight(0.7).tone(Tone::Dark).face(&slot);
        pen.closed(&slot);
    }
    for y in [-0.462, 0.462] {
        let center = [nose + 0.022, y, 0.925];
        pen.weight(1.0).tone(Tone::Lamp).disc(center, Axis::X, 0.094, 28);
        pen.ring(center, Axis::X, 0.104, 32);
        pen.weight(0.5).ring(center, Axis::X, 0.074, 26);
    }

    let (front, back) = (f + 0.74, f + 0.57);
    pen.weight(0.95).tone(Tone::Metal).block([back, -0.56, 0.45], [front, 0.56, 0.64]);
    for side in [-1.0, 1.0] {
        let (inner, outer) = (side * 0.56, side * 0.87);
        let near = [[front, inner, 0.45], [front, inner, 0.64], [front - 0.13, outer, 0.61], [front - 0.13, outer, 0.49]];
        let far = near.map(|[x, y, z]| [x.min(back) - 0.02, y, z]);
        pen.face(&near);
        pen.closed(&near);
        pen.face(&[near[1], near[2], far[2], far[1]]);
        pen.face(&[near[0], near[3], far[3], far[0]]);
        pen.face(&[near[2], near[3], far[3], far[2]]);
        pen.path(&[near[1], far[1], far[2], near[2]]);
        pen.path(&[far[2], far[3], near[3]]);
        // Neblinero y gancho.
        let fog = [front - 0.028, side * 0.655, 0.548];
        pen.weight(0.6).tone(Tone::Lamp).disc(fog, Axis::X, 0.042, 16);
        pen.ring(fog, Axis::X, 0.05, 18);
        pen.weight(0.95).tone(Tone::Metal);
        let hook = side * 0.40;
        pen.path(&[[front - 0.05, hook, 0.64], [front - 0.03, hook, 0.70], [front + 0.02, hook, 0.70], [front + 0.02, hook, 0.665]]);
    }
}

fn hood(pen: &mut Pen, f: f32, nose: f32, cowl: f32) {
    let sections = [
        crowned(nose - 0.005, 0.60, 1.03, 1.072),
        crowned(nose - 0.06, 0.605, 1.045, 1.105),
        crowned(f - 0.10, 0.655, 1.10, 1.165),
        crowned(cowl, 0.70, 1.15, 1.205),
    ];
    pen.tone(Tone::Body);
    for pair in sections.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    let along = |i: usize| sections.map(|s| s[i]);
    pen.weight(1.0);
    for i in [0, 6] {
        pen.path(&along(i));
    }
    pen.path(&sections[3]);
    pen.weight(0.8).path(&sections[1]);
    pen.weight(0.35);
    for i in [2, 4] {
        pen.path(&along(i)[1..]);
    }
    // Costado del vano del motor, entre el capó y el tapabarro.
    pen.faces_both(&[[nose - 0.02, 0.60, 1.03], [cowl, 0.70, 1.15], [cowl, 0.72, SILL], [nose - 0.02, 0.60, 0.70]]);
    pen.weight(0.8).both_sides(&[[cowl, 0.70, 1.15], [cowl, 0.72, SILL]]);
    // Broches del capó.
    pen.weight(0.6).both_sides(&[[f + 0.20, 0.632, 1.085], [f + 0.20, 0.645, 1.02], [f + 0.16, 0.648, 1.02], [f + 0.16, 0.636, 1.09]]);
}

/// Tapabarros planos y anchos.
fn fenders(pen: &mut Pen, f: f32, r: f32) {
    let front = [
        (f + 0.57, 0.72),
        (f + 0.53, 0.88),
        (f + 0.44, 0.985),
        (f - 0.36, 0.985),
        (f - 0.47, 0.93),
        (f - 0.67, 0.58),
    ];
    let front_arch =
        [(f + 0.50, 0.72), (f + 0.465, 0.85), (f + 0.40, 0.925), (f - 0.33, 0.925), (f - 0.41, 0.885), (f - 0.59, 0.58)];
    let rear = [(r + 0.63, 0.58), (r + 0.46, 0.91), (r + 0.36, 0.985), (r - 0.38, 0.985), (r - 0.49, 0.91), (r - 0.57, 0.72)];
    let rear_arch =
        [(r + 0.55, 0.58), (r + 0.40, 0.865), (r + 0.33, 0.925), (r - 0.35, 0.925), (r - 0.425, 0.865), (r - 0.49, 0.72)];
    const OUT: f32 = 0.925;
    for (outline, arch, inner) in [(front, front_arch, 0.62), (rear, rear_arch, 0.755)] {
        let at = |profile: [(f32, f32); 6], y: f32| profile.map(|(x, z)| [x, y, z]);
        pen.tone(Tone::Body).skin_both(&at(outline, OUT), &at(outline, inner));
        pen.skin_both(&at(outline, OUT), &at(arch, OUT));
        pen.tone(Tone::Dark).skin_both(&at(arch, OUT), &at(arch, 0.60));
        pen.faces_both(&at(arch, 0.60));
        pen.weight(1.0).both_sides(&at(outline, OUT));
        pen.weight(0.85).both_sides(&at(arch, OUT));
        pen.weight(0.7).both_sides(&at(outline, inner));
        for (i, p) in outline.into_iter().enumerate() {
            pen.weight(if i == 0 || i == 5 { 0.8 } else { 0.3 });
            pen.both_sides(&[[p.0, OUT, p.1], [p.0, inner, p.1]]);
        }
    }
    // Intermitente delantero.
    pen.weight(0.6).both_sides(&[
        [f + 0.545, 0.80, 0.80],
        [f + 0.545, 0.90, 0.80],
        [f + 0.525, 0.90, 0.88],
        [f + 0.525, 0.80, 0.88],
        [f + 0.545, 0.80, 0.80],
    ]);
}

/// La tina: costados bajo la línea de las ventanas.
fn tub(pen: &mut Pen, r: f32, cowl: f32, tail: f32) {
    pen.tone(Tone::Body);
    pen.faces_both(&[[cowl, 0.72, SILL], [r + 0.63, 0.755, SILL], [r + 0.63, 0.755, BELT], [cowl, 0.72, BELT - 0.02]]);
    pen.faces_both(&[[r + 0.63, 0.755, 0.88], [r - 0.57, 0.755, 0.88], [r - 0.57, 0.755, BELT], [r + 0.63, 0.755, BELT]]);
    pen.faces_both(&[[r - 0.57, 0.755, 0.66], [tail, 0.755, 0.66], [tail, 0.755, BELT], [r - 0.57, 0.755, BELT]]);
    pen.weight(1.0).both_sides(&[[cowl, 0.72, BELT - 0.02], [r + 0.63, 0.755, BELT], [tail, 0.755, BELT], [tail, 0.755, 0.66]]);
    pen.weight(0.9).both_sides(&[[cowl, 0.72, SILL], [r + 0.63, 0.755, SILL]]);
    pen.both_sides(&[[r - 0.53, 0.755, 0.66], [tail, 0.755, 0.66]]);
}

/// Parabrisas, puertas, ventanas y techo duro.
fn top(pen: &mut Pen, doors: Doors, f: f32, r: f32, cowl: f32, tail: f32) {
    let (base, brow, stern) = (cowl - 0.03, f - 1.00, r - 0.60);

    // Marco del parabrisas, y el vidrio dentro.
    let frame = [[base, -0.70, 1.165], [base, 0.70, 1.165], [brow, 0.635, EAVE], [brow, -0.635, EAVE]];
    let pane = [
        [base - 0.045, -0.625, 1.24],
        [base - 0.045, 0.625, 1.24],
        [brow + 0.035, 0.575, EAVE - 0.055],
        [brow + 0.035, -0.575, EAVE - 0.055],
    ];
    pen.tone(Tone::Body);
    for i in 0..4 {
        let next = (i + 1) % 4;
        pen.face(&[frame[i], frame[next], pane[next], pane[i]]);
    }
    pen.face(&[[cowl, -0.70, 1.15], [cowl, 0.70, 1.15], [base, 0.70, 1.165], [base, -0.70, 1.165]]);
    pen.weight(1.0).closed(&frame);
    pen.weight(0.75).tone(Tone::Glass).face(&pane);
    pen.closed(&pane);
    pen.weight(0.5);
    for y in [-0.42, 0.10] {
        pen.line([base - 0.02, y, 1.20], [base - 0.075, y + 0.40, 1.285]);
    }

    // Techo.
    let roof = [
        crowned(brow, 0.635, EAVE, EAVE + 0.012),
        crowned(brow - 0.10, 0.64, EAVE + 0.012, 1.80),
        crowned(stern + 0.12, 0.64, EAVE + 0.012, 1.80),
        crowned(stern, 0.635, EAVE - 0.01, 1.772),
    ];
    pen.tone(Tone::Body);
    for pair in roof.windows(2) {
        pen.skin(&pair[0], &pair[1]);
    }
    pen.weight(1.0);
    for i in [0, 6] {
        pen.path(&roof.map(|s| s[i]));
    }
    pen.path(&roof[0]);
    pen.path(&roof[3]);
    pen.weight(0.35).path(&roof[1]);
    pen.path(&crowned(f - 1.66, 0.64, EAVE + 0.012, 1.80));
    pen.line([brow - 0.10, 0.0, 1.80], [f - 1.66, 0.0, 1.80]);

    // Puertas: contorno, bisagras a la vista, manilla y ventana.
    let mut hinge = f - 0.76;
    let lengths: &[f32] = if doors == Doors::Two { &[0.92] } else { &[0.87, 0.74] };
    let mut window_front = hinge - 0.02;
    for (i, length) in lengths.iter().enumerate() {
        let end = hinge - length;
        let is_rear = i == 1;
        const Y: f32 = 0.768;
        let cut = if is_rear { 0.22 } else { 0.09 };
        let corner = if is_rear { 0.92 } else { 0.74 };
        pen.weight(0.9).both_sides(&[
            [hinge, Y - 0.02, BELT - 0.005],
            [hinge, Y - 0.02, 0.70],
            [hinge - 0.05, Y - 0.018, 0.645],
            [end + cut, Y - 0.004, 0.645],
            [end, Y, corner],
            [end, Y, BELT],
        ]);
        for z in [0.80, 1.03] {
            pen.weight(0.6).both_sides(&[
                [hinge + 0.06, Y - 0.01, z],
                [hinge - 0.05, Y, z],
                [hinge - 0.05, Y, z + 0.045],
                [hinge + 0.06, Y - 0.01, z + 0.045],
                [hinge + 0.06, Y - 0.01, z],
            ]);
        }
        pen.weight(0.7).both_sides(&[
            [end + 0.19, Y + 0.01, 1.055],
            [end + 0.07, Y + 0.01, 1.055],
            [end + 0.07, Y + 0.01, 1.09],
            [end + 0.19, Y + 0.01, 1.09],
            [end + 0.19, Y + 0.01, 1.055],
        ]);
        // La ventana delantera sigue la inclinación del parabrisas.
        let lean = if is_rear { 0.0 } else { 0.29 };
        let pane = [
            cabin(window_front - 0.045, 1.215),
            cabin(end + 0.05, 1.215),
            cabin(end + 0.05, EAVE - 0.055),
            cabin(window_front - 0.045 - lean, EAVE - 0.055),
        ];
        let outer =
            [cabin(window_front, BELT), cabin(end, BELT), cabin(end, EAVE), cabin(window_front - lean - 0.02, EAVE)];
        frame_window(pen, &outer, &pane);
        hinge = end - 0.035;
        window_front = hinge + 0.035;
    }
    // Triángulo entre el parabrisas y la puerta.
    let post = f - 0.78;
    pen.tone(Tone::Body).faces_both(&[[base, 0.70, 1.165], cabin(post, BELT), cabin(post - 0.31, EAVE), [brow, 0.635, EAVE]]);

    let quarter = [
        cabin(window_front - 0.07, 1.225),
        cabin(stern + 0.10, 1.225),
        cabin(stern + 0.16, EAVE - 0.07),
        cabin(window_front - 0.07, EAVE - 0.07),
    ];
    let outer = [cabin(window_front, BELT), cabin(tail + 0.02, BELT), cabin(stern, EAVE), cabin(window_front, EAVE)];
    frame_window(pen, &outer, &quarter);
    pen.weight(1.0).both_sides(&[outer[1], outer[2]]);

    // Portalón de vidrio.
    let hatch = [[tail + 0.02, -0.70, BELT], [tail + 0.02, 0.70, BELT], [stern, 0.62, EAVE], [stern, -0.62, EAVE]];
    let glass = [
        [tail + 0.022, -0.60, 1.235],
        [tail + 0.022, 0.60, 1.235],
        [stern + 0.002, 0.54, EAVE - 0.06],
        [stern + 0.002, -0.54, EAVE - 0.06],
    ];
    pen.tone(Tone::Body);
    for i in 0..4 {
        let next = (i + 1) % 4;
        pen.face(&[hatch[i], hatch[next], glass[next], glass[i]]);
    }
    pen.weight(0.7).tone(Tone::Glass).face(&glass);
    pen.closed(&glass);

    // Espejos.
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.80, side * 0.925);
        pen.weight(0.8).tone(Tone::Body).block([f - 0.90, a.min(b), 1.225], [f - 0.83, a.max(b), 1.375]);
        pen.line([f - 0.86, side * 0.76, 1.20], [f - 0.86, side * 0.83, 1.225]);
    }
    pen.weight(0.5).line([cowl + 0.10, -0.70, 1.13], [cowl + 0.02, -0.71, 1.70]);
}

/// Portalón, luces, parachoques trasero y rueda de repuesto.
fn back(pen: &mut Pen, r: f32, tail: f32) {
    pen.tone(Tone::Body).face(&[[tail, -0.755, 0.66], [tail, 0.755, 0.66], [tail, 0.755, BELT], [tail, -0.755, BELT]]);
    pen.weight(0.9).across(tail, 0.755, 0.66);
    pen.across(tail, 0.755, BELT);
    pen.weight(0.6).path(&[[tail, -0.58, BELT], [tail, -0.58, 0.69], [tail, 0.56, 0.69], [tail, 0.56, BELT]]);
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.62, side * 0.75);
        pen.weight(0.8).tone(Tone::Lamp).block([tail - 0.045, a.min(b), 0.86], [tail - 0.004, a.max(b), 1.07]);
    }
    pen.weight(0.9).tone(Tone::Metal).block([r - 0.80, -0.82, 0.46], [r - 0.66, 0.82, 0.61]);

    const SPARE: f32 = 0.37;
    let center = [r - 0.81, 0.0, 1.10];
    let profile = [(0.115, 0.33), (0.10, SPARE), (-0.09, SPARE), (-0.115, 0.335), (-0.10, 0.215)];
    pen.tone(Tone::Tire).turned(center, Axis::X, &profile, 32);
    pen.tone(Tone::Metal).disc([center[0] - 0.085, 0.0, center[2]], Axis::X, 0.215, 28);
    pen.drums.push(Drum { center: [center[0] + 0.005, 0.0, center[2]], lengthwise: true, radius: SPARE, half: 0.095 });
    for (x, radius, weight) in [(0.10, SPARE, 0.8), (-0.09, SPARE, 1.0), (-0.115, 0.335, 0.5), (-0.10, 0.215, 0.8), (-0.088, 0.06, 0.6)] {
        pen.weight(weight).ring([center[0] + x, 0.0, center[2]], Axis::X, radius, 36);
    }
    for i in 0..5 {
        let turn = i as f32 / 5.0 + 0.05;
        let hub = [center[0] - 0.088, 0.0, center[2]];
        for side in [-1.0, 1.0] {
            pen.weight(0.6).line(on_ring(hub, Axis::X, 0.06, turn + side * 0.045), on_ring(hub, Axis::X, 0.21, turn + side * 0.028));
        }
    }
}

/// Piso, chasis, ejes y cardanes.
fn underside(pen: &mut Pen, f: f32, r: f32, nose: f32, tail: f32) {
    pen.tone(Tone::Dark).face(&[[nose - 0.05, -0.60, 0.70], [nose - 0.05, 0.60, 0.70], [f - 0.62, 0.60, 0.60], [f - 0.62, -0.60, 0.60]]);
    pen.face(&[[f - 0.62, -0.72, SILL], [f - 0.62, 0.72, SILL], [tail, 0.75, 0.66], [tail, -0.75, 0.66]]);
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.36, side * 0.44);
        pen.weight(0.35).block([r - 0.66, a.min(b), 0.47], [f + 0.57, a.max(b), 0.57]);
    }
    for (x, y) in [(f, 0.20), (r, 0.0)] {
        pen.turned([x, 0.0, TIRE_RADIUS], Axis::Y, &[(-0.62, 0.042), (0.62, 0.042)], 12);
        pen.turned([x, y, TIRE_RADIUS], Axis::Y, &[(-0.12, 0.05), (-0.07, 0.12), (0.07, 0.12), (0.12, 0.05)], 16);
        pen.weight(0.45).ring([x, y, TIRE_RADIUS], Axis::X, 0.13, 20);
        pen.drums.push(Drum { center: [x, 0.0, TIRE_RADIUS], lengthwise: false, radius: 0.042, half: 0.62 });
    }
    let transfer = f - 1.40;
    pen.weight(0.35).cuboid([transfer + 0.10, -0.12, 0.50], [transfer - 0.10, 0.28, 0.76]);
    for offset in [-0.025, 0.025] {
        pen.line([transfer + 0.10, 0.20 + offset, 0.56], [f - 0.13, 0.20 + offset, 0.40]);
        pen.line([transfer - 0.10, offset, 0.62], [r + 0.13, offset, 0.40]);
    }
}

/// Lo que se alcanza a ver por las ventanas.
fn interior(pen: &mut Pen, f: f32) {
    let dash = f - 0.90;
    pen.weight(0.35).tone(Tone::Dark);
    let panel = [[dash, -0.66, 1.00], [dash, 0.66, 1.00], [dash, 0.66, 1.20], [dash, -0.66, 1.20]];
    pen.face(&panel);
    pen.closed(&panel);
    pen.face(&[[dash, -0.66, 1.20], [dash, 0.66, 1.20], [f - 0.68, 0.66, 1.19], [f - 0.68, -0.66, 1.19]]);
    for y in [-0.37, 0.37] {
        let back = |x: f32| {
            [(-0.22, 0.86), (0.22, 0.86), (0.20, 1.40), (0.14, 1.46), (-0.14, 1.46), (-0.20, 1.40)]
                .map(|(dy, z)| [x - (z - 0.86) * 0.28, y + dy, z])
        };
        let (front, rear) = (back(f - 1.62), back(f - 1.73));
        pen.weight(0.4).face(&front);
        pen.face(&rear);
        pen.skin(&front, &rear);
        pen.closed(&front);
        let head = [(-0.12, 1.49), (0.12, 1.49), (0.10, 1.61), (-0.10, 1.61)].map(|(dy, z)| [f - 1.82, y + dy, z]);
        pen.face(&head);
        pen.closed(&head);
    }
    // Barra antivuelco.
    pen.weight(0.4).both_sides(&[[f - 1.86, 0.62, BELT], [f - 1.86, 0.57, 1.64], [f - 1.86, 0.50, 1.70], [f - 1.86, 0.0, 1.70]]);
}

fn parts(f: f32, r: f32, wheels: &[Point; 4]) -> Vec<Part> {
    const DRIVETRAIN: View = View::degrees(-52.0, 20.0, 1.75);
    const ENGINE_BAY: View = View::degrees(-40.0, 34.0, 1.8);
    const CABIN: View = View::degrees(62.0, 26.0, 1.95);
    let dash = f - 0.90;
    let mut parts = Vec::new();
    let mut add = |module, anchor, view, draw: &dyn Fn(&mut Pen)| {
        let mut pen = Pen::new(0.9);
        draw(&mut pen);
        parts.push(Part { module, segments: pen.segments, anchor, view });
    };

    // La caja NAG1: campana, cuerpo con sus tres juegos de engranajes, cola y cárter.
    let gearbox = [
        (f - 0.38, 0.225),
        (f - 0.52, 0.19),
        (f - 0.60, 0.155),
        (f - 1.03, 0.145),
        (f - 1.12, 0.11),
        (f - 1.29, 0.08),
    ];
    add("TCM", [f - 0.80, -0.10, 0.80], DRIVETRAIN, &|pen| {
        pen.lathe(0.0, 0.66, &gearbox, 24);
        for x in [0.70, 0.82, 0.94] {
            pen.weight(0.6).ring([f - x, 0.0, 0.66], Axis::X, 0.09, 16);
            pen.ring([f - x, 0.0, 0.66], Axis::X, 0.04, 10);
        }
        pen.weight(0.9).cuboid([f - 0.62, -0.15, 0.45], [f - 1.03, 0.15, 0.52]);
    });

    // Motor de cuatro cilindros en línea.
    add("PCM", [f - 0.05, 0.0, 1.07], ENGINE_BAY, &|pen| {
        pen.cuboid([f + 0.22, -0.20, 0.62], [f - 0.36, 0.20, 0.96]);
        pen.cuboid([f + 0.20, -0.11, 0.96], [f - 0.34, 0.11, 1.04]);
        for i in 0..4 {
            let x = f + 0.13 - i as f32 * 0.135;
            pen.weight(0.7).ring([x, 0.0, 1.04], Axis::Z, 0.05, 14);
            pen.both_sides(&[[x, 0.20, 0.90], [x, 0.30, 0.86], [x, 0.30, 0.78]]);
        }
        pen.weight(0.5).both_sides(&[[f + 0.22, 0.20, 0.62], [f + 0.10, 0.12, 0.49], [f - 0.30, 0.12, 0.49], [f - 0.36, 0.20, 0.62]]);
        for (y, z, radius) in [(0.0, 0.68, 0.085), (0.14, 0.84, 0.055), (-0.14, 0.86, 0.055)] {
            pen.weight(0.8).ring([f + 0.25, y, z], Axis::X, radius, 18);
        }
    });

    // Bomba del ABS, discos de freno y cañerías.
    add("ABS", [f, -0.66, 0.56], View::degrees(-58.0, 12.0, 1.7), &|pen| {
        pen.cuboid([f - 0.30, 0.38, 0.84], [f - 0.46, 0.54, 0.98]);
        for wheel in wheels {
            let side = wheel[1].signum();
            let hub = [wheel[0], side * 0.66, wheel[2]];
            pen.weight(0.9).ring(hub, Axis::Y, 0.165, 24);
            pen.weight(0.5).ring(hub, Axis::Y, 0.09, 16);
            let line = [wheel[0] - 0.1, side * 0.44, 0.50];
            pen.path(&[hub, line, [f - 0.38, side * 0.44, 0.50], [f - 0.38, 0.46, 0.84]]);
        }
    });

    add("ESM", [f - 1.42, 0.0, 1.10], CABIN, &|pen| {
        let x = f - 1.42;
        pen.cuboid([x + 0.12, -0.07, 0.78], [x - 0.12, 0.07, 0.86]);
        pen.line([x, 0.0, 0.86], [x + 0.03, 0.0, 1.05]);
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            pen.ring([x + 0.03, 0.0, 1.08], axis, 0.036, 14);
        }
        pen.weight(0.5).line([x + 0.05, 0.10, 0.80], [x + 0.10, 0.10, 0.96]);
    });

    add("TIPM", [f - 0.26, -0.46, 1.01], ENGINE_BAY, &|pen| {
        pen.cuboid([f - 0.10, -0.36, 0.86], [f - 0.42, -0.56, 0.99]);
        pen.weight(0.5);
        for i in 1..5 {
            let x = f - 0.10 - i as f32 * 0.064;
            pen.line([x, -0.38, 0.99], [x, -0.54, 0.99]);
        }
        pen.line([f - 0.12, -0.46, 0.99], [f - 0.40, -0.46, 0.99]);
    });

    add("CCN", [dash - 0.02, 0.44, 1.27], CABIN, &|pen| {
        for y in [0.30, 0.46] {
            pen.ring([dash - 0.02, y, 1.19], Axis::X, 0.068, 20);
            pen.line([dash - 0.02, y, 1.19], [dash - 0.02, y + 0.03, 1.235]);
        }
        pen.path(&[
            [dash - 0.02, 0.19, 1.11],
            [dash - 0.02, 0.20, 1.24],
            [dash - 0.02, 0.29, 1.28],
            [dash - 0.02, 0.47, 1.28],
            [dash - 0.02, 0.56, 1.24],
            [dash - 0.02, 0.57, 1.11],
        ]);
    });

    // El volante, inclinado hacia el conductor.
    let steering = [dash - 0.24, 0.38, 1.13];
    let on_wheel = move |radius: f32, turn: f32| {
        let (sin, cos) = (turn * TAU).sin_cos();
        [steering[0] + radius * sin * 0.42, steering[1] + radius * cos, steering[2] + radius * sin * 0.90]
    };
    add("SAS", on_wheel(0.19, 0.25), CABIN, &|pen| {
        for radius in [0.19, 0.172] {
            let rim: Vec<Point> = (0..28).map(|i| on_wheel(radius, i as f32 / 28.0)).collect();
            pen.closed(&rim);
        }
        for turn in [0.0, 0.5, 0.75] {
            pen.line(on_wheel(0.06, turn), on_wheel(0.172, turn));
        }
        pen.weight(0.6).path(&[steering, [dash, 0.38, 1.02], [f - 0.30, 0.36, 0.62], [f - 0.05, 0.40, 0.46]]);
    });

    add("ORC", [f - 1.12, 0.0, 0.80], CABIN, &|pen| {
        pen.cuboid([f - 1.05, -0.06, 0.70], [f - 1.19, 0.06, 0.77]);
        let bag: Vec<Point> = (0..16).map(|i| on_wheel(0.055, i as f32 / 16.0)).collect();
        pen.closed(&bag);
        pen.closed(&[[dash, -0.56, 1.10], [dash, -0.30, 1.10], [dash, -0.30, 1.18], [dash, -0.56, 1.18]]);
    });

    add("TPM", [r, -TIRE_Y, 2.0 * TIRE_RADIUS], View::degrees(-20.0, 10.0, 1.5), &|pen| {
        for wheel in wheels {
            pen.ring(*wheel, Axis::Y, 0.30, 30);
            let valve = on_ring(*wheel, Axis::Y, 0.24, 0.125);
            pen.ring(valve, Axis::Y, 0.022, 10);
        }
    });

    // El JK tiene salidas de aire redondas.
    add("HVAC", [dash, -0.62, 1.20], CABIN, &|pen| {
        for y in [-0.62, -0.12, 0.12, 0.62] {
            pen.ring([dash, y, 1.155], Axis::X, 0.042, 16);
        }
        pen.weight(0.6).cuboid([dash + 0.08, -0.26, 0.90], [dash + 0.24, 0.08, 1.08]);
    });

    add("RADIO", [dash - 0.01, -0.02, 1.10], CABIN, &|pen| {
        pen.closed(&[
            [dash - 0.01, -0.10, 1.025],
            [dash - 0.01, 0.10, 1.025],
            [dash - 0.01, 0.10, 1.10],
            [dash - 0.01, -0.10, 1.10],
        ]);
        for y in [-0.08, 0.08] {
            pen.ring([dash - 0.01, y, 1.045], Axis::X, 0.012, 8);
        }
    });

    add("WCM", [dash - 0.02, 0.17, 1.04], CABIN, &|pen| {
        pen.ring([dash - 0.02, 0.17, 1.04], Axis::X, 0.024, 14);
        pen.line([dash - 0.02, 0.17, 1.04], [dash - 0.10, 0.17, 1.04]);
        pen.ring([dash - 0.13, 0.17, 1.04], Axis::Z, 0.03, 12);
    });
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::MODULES;

    #[test]
    fn every_module_has_a_part_and_every_part_a_module() {
        let jeep = draw(Doors::Two);
        for module in &MODULES {
            assert!(jeep.part(module).is_some(), "{} no está en el dibujo", module.short);
        }
        assert_eq!(jeep.parts.len(), MODULES.len());
    }

    #[test]
    fn the_drawing_has_the_size_of_the_real_car() {
        for (doors, length) in [(Doors::Two, 3.88..4.25), (Doors::Four, 4.40..4.80)] {
            let jeep = draw(doors);
            let all = || jeep.body.iter().flat_map(|s| [s.from, s.to]);
            let extent = |axis: usize| {
                let max = all().map(|p| p[axis]).fold(f32::MIN, f32::max);
                max - all().map(|p| p[axis]).fold(f32::MAX, f32::min)
            };
            assert!(length.contains(&extent(0)), "largo {}", extent(0));
            assert!((1.75..1.90).contains(&extent(1)), "ancho {}", extent(1));
            assert!((1.75..1.90).contains(&extent(2)), "alto {}", extent(2));
        }
    }
}
