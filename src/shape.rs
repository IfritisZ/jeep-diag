//! El auto en líneas, dibujado en 3D: lo que comparten todas las formas.
//!
//! Medidas en metros. `x` apunta hacia adelante, `y` a la izquierda del conductor,
//! `z` hacia arriba, con el suelo en cero y el centro entre los dos ejes.

use std::f32::consts::{FRAC_PI_2, TAU};

use rust_glass::{Rect, Vec2, vec2};

use crate::vehicle::Module;
use crate::{jeep, sedan, suv};

pub type Point = [f32; 3];

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub from: Point,
    pub to: Point,
    /// 1 para los contornos principales, menos para el detalle.
    pub weight: f32,
}

/// De qué está hecha una cara; decide su color y si deja ver a través.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Body,
    Dark,
    Tire,
    Metal,
    Lamp,
    Glass,
}

/// Una cara plana y convexa.
#[derive(Clone, Debug)]
pub struct Face {
    pub points: Vec<Point>,
    pub tone: Tone,
}

/// Un cilindro cuyo contorno depende de dónde se mire.
#[derive(Clone, Copy, Debug)]
pub struct Drum {
    pub center: Point,
    /// Falso si su eje va de lado a lado; verdadero si va a lo largo.
    pub lengthwise: bool,
    pub radius: f32,
    pub half: f32,
}

/// Una pieza que se puede elegir. Corresponde a un módulo del auto, por su sigla o por su nombre.
pub struct Part {
    pub module: &'static str,
    pub segments: Vec<Segment>,
    /// Punto donde va su marca.
    pub anchor: Point,
    pub view: View,
}

/// Desde dónde se mira: giro e inclinación en radianes, y acercamiento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl View {
    pub(crate) const fn degrees(yaw: f32, pitch: f32, zoom: f32) -> Self {
        Self { yaw: yaw.to_radians(), pitch: pitch.to_radians(), zoom }
    }
}

pub const HOME: View = View::degrees(-36.0, 14.0, 1.0);
pub const CENTER: Point = [0.0, 0.0, 0.86];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doors {
    Two,
    Four,
}

impl Doors {
    /// Distancia entre ejes, según las especificaciones de Jeep.
    pub fn wheelbase(self) -> f32 {
        match self {
            Self::Two => 2.424,
            Self::Four => 2.947,
        }
    }
}

/// Qué auto se dibuja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Wrangler(Doors),
    Cx5,
    Accent,
    /// No se sabe su forma: se dibuja un auto cualquiera, sin medidas.
    Other,
}

pub struct Shape {
    pub body: Vec<Segment>,
    pub faces: Vec<Face>,
    pub drums: Vec<Drum>,
    pub parts: Vec<Part>,
    pub wheels: [Point; 4],
    pub wheelbase: f32,
    pub tire: f32,
    pub rim: f32,
}

impl Shape {
    pub fn new(body: Body) -> Self {
        match body {
            Body::Wrangler(doors) => jeep::draw(doors),
            Body::Cx5 => suv::draw(true),
            Body::Accent => sedan::draw(),
            Body::Other => suv::draw(false),
        }
    }

    pub fn part(&self, module: &Module) -> Option<&Part> {
        // Los repetidos llevan su dirección en el nombre: «Frenos ABS 7B0».
        let plain = module.name.strip_suffix(module.short).map_or(module.name, str::trim_end);
        self.parts.iter().find(|p| p.module == module.short || p.module == plain)
    }

    /// Los rayos de las llantas, girados un ángulo dado.
    pub fn spokes(&self, angle: f32) -> impl Iterator<Item = Segment> + '_ {
        self.wheels.iter().flat_map(move |&[x, y, z]| {
            // La cara de la llanta, un poco más adentro que el neumático.
            let face = [x, y.signum() * (y.abs() - 0.017), z];
            (0..10).map(move |i| {
                // Cada rayo son dos líneas que se abren hacia afuera.
                let middle = (i / 2) as f32 / 5.0 - angle / TAU;
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                Segment {
                    from: on_ring(face, Axis::Y, 0.062, middle + side * 0.045),
                    to: on_ring(face, Axis::Y, self.rim, middle + side * 0.028),
                    weight: 0.7,
                }
            })
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}

pub(crate) struct Pen {
    pub(crate) segments: Vec<Segment>,
    pub(crate) faces: Vec<Face>,
    pub(crate) drums: Vec<Drum>,
    weight: f32,
    tone: Tone,
}

impl Pen {
    pub(crate) fn new(weight: f32) -> Self {
        Self { segments: Vec::new(), faces: Vec::new(), drums: Vec::new(), weight, tone: Tone::Body }
    }

    pub(crate) fn weight(&mut self, weight: f32) -> &mut Self {
        self.weight = weight;
        self
    }

    pub(crate) fn tone(&mut self, tone: Tone) -> &mut Self {
        self.tone = tone;
        self
    }

    pub(crate) fn face(&mut self, points: &[Point]) {
        self.faces.push(Face { points: points.to_vec(), tone: self.tone });
    }

    pub(crate) fn faces_both(&mut self, points: &[Point]) {
        self.face(points);
        self.face(&mirror(points));
    }

    /// Caras entre dos perfiles con la misma cantidad de puntos.
    pub(crate) fn skin(&mut self, a: &[Point], b: &[Point]) {
        for (p, q) in a.windows(2).zip(b.windows(2)) {
            self.face(&[p[0], p[1], q[1], q[0]]);
        }
    }

    pub(crate) fn skin_both(&mut self, a: &[Point], b: &[Point]) {
        self.skin(a, b);
        self.skin(&mirror(a), &mirror(b));
    }

    /// Una caja con sus caras y sus aristas.
    pub(crate) fn block(&mut self, a: Point, b: Point) {
        for z in [a[2], b[2]] {
            self.face(&[[a[0], a[1], z], [b[0], a[1], z], [b[0], b[1], z], [a[0], b[1], z]]);
        }
        for x in [a[0], b[0]] {
            self.face(&[[x, a[1], a[2]], [x, b[1], a[2]], [x, b[1], b[2]], [x, a[1], b[2]]]);
        }
        for y in [a[1], b[1]] {
            self.face(&[[a[0], y, a[2]], [b[0], y, a[2]], [b[0], y, b[2]], [a[0], y, b[2]]]);
        }
        self.cuboid(a, b);
    }

    pub(crate) fn disc(&mut self, center: Point, axis: Axis, radius: f32, steps: usize) {
        let points: Vec<Point> = (0..steps).map(|i| on_ring(center, axis, radius, i as f32 / steps as f32)).collect();
        self.face(&points);
    }

    /// Superficie torneada: `(posición en el eje, radio)` por cada anillo.
    pub(crate) fn turned(&mut self, center: Point, axis: Axis, profile: &[(f32, f32)], steps: usize) {
        let ring = |&(offset, radius): &(f32, f32)| -> Vec<Point> {
            let mut c = center;
            match axis {
                Axis::X => c[0] += offset,
                Axis::Y => c[1] += offset,
                Axis::Z => c[2] += offset,
            }
            (0..=steps).map(|i| on_ring(c, axis, radius, i as f32 / steps as f32)).collect()
        };
        for pair in profile.windows(2) {
            self.skin(&ring(&pair[0]), &ring(&pair[1]));
        }
    }

    pub(crate) fn line(&mut self, from: Point, to: Point) {
        self.segments.push(Segment { from, to, weight: self.weight });
    }

    pub(crate) fn path(&mut self, points: &[Point]) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1]);
        }
    }

    pub(crate) fn closed(&mut self, points: &[Point]) {
        self.path(points);
        if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
            self.line(last, first);
        }
    }

    /// El mismo trazo a ambos lados del auto.
    pub(crate) fn both_sides(&mut self, points: &[Point]) {
        self.path(points);
        self.path(&mirror(points));
    }

    /// De lado a lado.
    pub(crate) fn across(&mut self, x: f32, y: f32, z: f32) {
        self.line([x, -y, z], [x, y, z]);
    }

    pub(crate) fn ring(&mut self, center: Point, axis: Axis, radius: f32, steps: usize) {
        let points: Vec<Point> = (0..steps).map(|i| on_ring(center, axis, radius, i as f32 / steps as f32)).collect();
        self.closed(&points);
    }

    pub(crate) fn cuboid(&mut self, a: Point, b: Point) {
        for z in [a[2], b[2]] {
            self.closed(&[[a[0], a[1], z], [b[0], a[1], z], [b[0], b[1], z], [a[0], b[1], z]]);
        }
        for (x, y) in [(a[0], a[1]), (b[0], a[1]), (b[0], b[1]), (a[0], b[1])] {
            self.line([x, y, a[2]], [x, y, b[2]]);
        }
    }

    /// Un cuerpo torneado a lo largo del auto: `(x, radio)` por cada anillo.
    pub(crate) fn lathe(&mut self, y: f32, z: f32, profile: &[(f32, f32)], steps: usize) {
        for &(x, radius) in profile {
            self.ring([x, y, z], Axis::X, radius, steps);
        }
        let detail = self.weight;
        self.weight = detail * 0.55;
        for i in (0..steps).step_by(3) {
            let turn = i as f32 / steps as f32;
            let edge: Vec<Point> = profile.iter().map(|&(x, r)| on_ring([x, y, z], Axis::X, r, turn)).collect();
            self.path(&edge);
        }
        self.weight = detail;
    }
}

pub(crate) fn mirror(points: &[Point]) -> Vec<Point> {
    points.iter().map(|p| [p[0], -p[1], p[2]]).collect()
}

pub(crate) fn on_ring(c: Point, axis: Axis, radius: f32, turn: f32) -> Point {
    let (sin, cos) = (turn * TAU).sin_cos();
    let (a, b) = (radius * cos, radius * sin);
    match axis {
        Axis::X => [c[0], c[1] + a, c[2] + b],
        Axis::Y => [c[0] + a, c[1], c[2] + b],
        Axis::Z => [c[0] + a, c[1] + b, c[2]],
    }
}

const RIM_Y: f32 = 0.868;

/// Perfil de lado a lado de una superficie abombada (capó o techo).
pub(crate) fn crowned(x: f32, half: f32, edge: f32, crown: f32) -> [Point; 7] {
    [(-1.0, 0.0), (-0.88, 0.72), (-0.45, 0.97), (0.0, 1.0), (0.45, 0.97), (0.88, 0.72), (1.0, 0.0)]
        .map(|(side, rise)| [x, side * half, edge + (crown - edge) * rise])
}

/// El borde pintado de una ventana, y su vidrio, a ambos lados del auto.
pub(crate) fn frame_window(pen: &mut Pen, outer: &[Point; 4], pane: &[Point; 4]) {
    pen.tone(Tone::Body);
    for i in 0..4 {
        let next = (i + 1) % 4;
        pen.faces_both(&[outer[i], outer[next], pane[next], pane[i]]);
    }
    pen.tone(Tone::Glass).faces_both(pane);
    pen.weight(0.75).both_sides(&[pane[0], pane[1], pane[2], pane[3], pane[0]]);
}

/// Un neumático con su llanta. `side` es -1 a la derecha y 1 a la izquierda.
pub(crate) fn wheel(pen: &mut Pen, center: Point, side: f32, r: f32, rim: f32) {
    let at = |y: f32| [center[0], side * y, center[2]];
    let profile = [(0.655, r * 0.872), (0.675, r), (0.885, r), (0.912, r * 0.903), (0.905, rim + 0.018), (0.885, rim + 0.008)]
        .map(|(y, radius)| (side * y, radius));
    pen.tone(Tone::Tire).turned(center, Axis::Y, &profile, 36);
    pen.tone(Tone::Metal).disc(at(RIM_Y - 0.012), Axis::Y, rim + 0.013, 32);
    pen.drums.push(Drum { center: at(0.78), lengthwise: false, radius: r, half: 0.105 });
    for (y, radius, weight) in
        [(0.885, r, 1.0), (0.675, r, 0.6), (0.912, r * 0.903, 0.45), (0.905, rim + 0.018, 0.9), (RIM_Y, rim, 0.5), (RIM_Y, 0.062, 0.7), (RIM_Y, 0.034, 0.5)]
    {
        pen.weight(weight).ring(at(y), Axis::Y, radius, 40);
    }
    pen.weight(0.32);
    for i in 0..30 {
        let turn = i as f32 / 30.0;
        pen.path(&[
            on_ring(at(0.885), Axis::Y, r, turn),
            on_ring(at(0.80), Axis::Y, r, turn + 0.008),
            on_ring(at(0.76), Axis::Y, r, turn - 0.008),
            on_ring(at(0.675), Axis::Y, r, turn),
        ]);
    }
}

/// Convierte puntos del auto en puntos de la pantalla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    focus: Point,
    yaw: (f32, f32),
    pitch: (f32, f32),
    scale: f32,
    middle: Vec2,
    pub wheelbase: f32,
}

impl Camera {
    const DISTANCE: f32 = 8.5;

    pub fn new(view: View, focus: Point, stage: Rect, wheelbase: f32) -> Self {
        let fit = (stage.width() / (wheelbase + 2.1)).min(stage.height() / 2.8);
        Self {
            focus,
            yaw: view.yaw.sin_cos(),
            pitch: view.pitch.clamp(-0.1, FRAC_PI_2).sin_cos(),
            scale: fit * view.zoom,
            middle: stage.center(),
            wheelbase,
        }
    }

    /// Posición en pantalla, y cercanía: crece al acercarse, y en la pantalla
    /// cambia de forma pareja a lo largo de una línea recta.
    pub fn place(&self, p: Point) -> (Vec2, f32) {
        let (at, depth) = self.project(p);
        (at, Self::DISTANCE / (Self::DISTANCE + depth).max(0.5))
    }

    /// Punto del suelo que se ve en ese lugar de la pantalla.
    pub fn ground(&self, at: Vec2) -> Option<(f32, f32)> {
        let ((sin_yaw, cos_yaw), (sin_pitch, cos_pitch)) = (self.yaw, self.pitch);
        let (u, v) = ((at.x - self.middle.x) / self.scale, (self.middle.y - at.y) / self.scale);
        let ahead = [sin_yaw * cos_pitch, cos_yaw * cos_pitch, -sin_pitch];
        let right = [cos_yaw, -sin_yaw, 0.0];
        let up = [sin_yaw * sin_pitch, cos_yaw * sin_pitch, cos_pitch];
        let eye = [0, 1, 2].map(|i| self.focus[i] - ahead[i] * Self::DISTANCE);
        let ray = [0, 1, 2].map(|i| right[i] * u + up[i] * v + ahead[i] * Self::DISTANCE);
        let t = -eye[2] / ray[2];
        (ray[2] < -1e-4 && t > 0.0).then(|| (eye[0] + ray[0] * t, eye[1] + ray[1] * t))
    }

    /// Dirección desde el ojo hacia un punto.
    pub fn toward(&self, p: Point) -> Point {
        let ((sin_yaw, cos_yaw), (sin_pitch, cos_pitch)) = (self.yaw, self.pitch);
        let ahead = [sin_yaw * cos_pitch, cos_yaw * cos_pitch, -sin_pitch];
        [0, 1, 2].map(|i| p[i] - (self.focus[i] - ahead[i] * Self::DISTANCE))
    }

    /// Posición en pantalla, y profundidad: negativa si está más cerca que el foco.
    pub fn project(&self, p: Point) -> (Vec2, f32) {
        let [x, y, z] = [p[0] - self.focus[0], p[1] - self.focus[1], p[2] - self.focus[2]];
        let ((sin_yaw, cos_yaw), (sin_pitch, cos_pitch)) = (self.yaw, self.pitch);
        let right = x * cos_yaw - y * sin_yaw;
        let away = x * sin_yaw + y * cos_yaw;
        let up = z * cos_pitch + away * sin_pitch;
        let depth = away * cos_pitch - z * sin_pitch;
        let perspective = Self::DISTANCE / (Self::DISTANCE + depth).max(0.5);
        (self.middle + vec2(right, -up) * (perspective * self.scale), depth)
    }
}

/// Distancia de un punto a un trazo, en pantalla.
pub fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = b - a;
    let length = along.dot(along);
    let t = if length > 0.0 { ((p - a).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
    (p - a.lerp(b, t)).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_view_faces_front_and_fits() {
        let stage = Rect { min: vec2(0.0, 0.0), max: vec2(700.0, 600.0) };
        let [_, (camera, jeep)] = [Doors::Two, Doors::Four].map(|doors| {
            let jeep = Shape::new(Body::Wrangler(doors));
            let camera = Camera::new(HOME, CENTER, stage, jeep.wheelbase);
            for segment in &jeep.body {
                assert!(stage.contains(camera.project(segment.from).0), "{doors:?} no cabe");
            }
            (camera, jeep)
        });
        let (front, front_depth) = camera.project([jeep.wheelbase / 2.0, 0.0, 0.5]);
        let (rear, rear_depth) = camera.project([-jeep.wheelbase / 2.0, 0.0, 0.5]);
        assert!(front.x > rear.x && front_depth < rear_depth);
        // Ida y vuelta: del suelo a la pantalla y de regreso.
        let (x, y) = camera.ground(camera.project([0.7, -0.4, 0.0]).0).unwrap();
        assert!((x - 0.7).abs() < 1e-3 && (y + 0.4).abs() < 1e-3, "{x} {y}");
    }
}
