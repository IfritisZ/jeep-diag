//! The drawing's volume: paints the car's faces and remembers how close each point is, to know which lines
//! are hidden.

use rust_glass::{Rect, Vec2, vec2};

use crate::shape::{Camera, Drum, Face, Point, Segment, Tone};

pub struct Canvas {
    area: Rect,
    scale: f32,
    width: usize,
    height: usize,
    near: Vec<f32>,
    /// Red, green, blue and opacity.
    color: Vec<[u8; 4]>,
}

/// A stretch of line already projected, visible or hidden.
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    pub from: Vec2,
    pub to: Vec2,
    pub weight: f32,
    /// 0 for the closest, 1 for the farthest.
    pub depth: f32,
    /// Position along the car, in metres.
    pub along: f32,
    pub visible: bool,
}

const LIGHT: Point = [0.42, -0.50, 0.76];

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: Point) -> Point {
    let length = dot(v, v).sqrt().max(1e-6);
    v.map(|c| c / length)
}

/// The image points a stretch covers, without leaving the image.
fn limit(low: f32, high: f32, size: usize) -> (usize, usize) {
    (low.floor().max(0.0) as usize, (high.ceil().max(0.0) as usize).min(size))
}

/// Colour in shade, colour in light, and opacity.
fn paint(tone: Tone) -> ([f32; 3], [f32; 3], f32) {
    let rgb = |hex: u32| [hex >> 16 & 0xFF, hex >> 8 & 0xFF, hex & 0xFF].map(|c| c as f32);
    match tone {
        Tone::Body => (rgb(0x0F3A66), rgb(0x3F83C4), 1.0),
        Tone::Metal => (rgb(0x0C2D50), rgb(0x2B6199), 1.0),
        Tone::Tire => (rgb(0x071A30), rgb(0x173F6A), 1.0),
        Tone::Dark => (rgb(0x06172B), rgb(0x0D2C4D), 1.0),
        Tone::Lamp => (rgb(0x7FB6E6), rgb(0xDDF0FF), 1.0),
        Tone::Glass => (rgb(0x5DA0DA), rgb(0xA8D4FA), 0.16),
    }
}

impl Canvas {
    /// Paints the faces inside `area`, with `scale` image points per screen point.
    pub fn render(camera: &Camera, area: Rect, scale: f32, faces: &[Face]) -> Self {
        let width = ((area.width() * scale) as usize).max(1);
        let height = ((area.height() * scale) as usize).max(1);
        let mut canvas = Self {
            area,
            scale,
            width,
            height,
            near: vec![0.0; width * height],
            color: vec![[0; 4]; width * height],
        };
        canvas.shadow(camera);
        // Glass goes last, because it lets what is already painted show through.
        for glass in [false, true] {
            for face in faces.iter().filter(|f| (f.tone == Tone::Glass) == glass) {
                canvas.face(camera, face);
            }
        }
        canvas
    }

    /// The car's shadow on the ground; without it, it seems to float.
    fn shadow(&mut self, camera: &Camera) {
        let (long, wide) = (camera.wheelbase / 2.0 + 0.45, 0.72);
        // Only the piece of screen where it falls.
        let reach = 0.55;
        let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .map(|(x, y)| camera.project([x * (long + reach), y * (wide + reach), 0.0]).0)
            .map(|p| (p - self.area.min) * self.scale);
        let span = |values: [f32; 4], size: usize| {
            let (low, high) = values.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            limit(low, high, size)
        };
        let (left, right) = span(corners.map(|c| c.x), self.width);
        let (top, bottom) = span(corners.map(|c| c.y), self.height);
        for y in top..bottom {
            for x in left..right {
                let at = self.area.min + vec2(x as f32 + 0.5, y as f32 + 0.5) / self.scale;
                let Some((along, across)) = camera.ground(at) else { continue };
                let (dx, dy) = ((along.abs() - long).max(0.0), (across.abs() - wide).max(0.0));
                let fade = 1.0 - (dx * dx + dy * dy).sqrt() / reach;
                if fade > 0.0 {
                    self.color[y * self.width + x] = [2, 9, 18, (158.0 * fade * fade) as u8];
                }
            }
        }
    }

    fn face(&mut self, camera: &Camera, face: &Face) {
        let [a, b, c, ..] = face.points[..] else { return };
        let normal = unit(cross(minus(b, a), minus(c, a)));
        // Faces have no back: the side being looked at is lit.
        let normal = if dot(normal, camera.toward(a)) > 0.0 { normal.map(|v| -v) } else { normal };
        let light = 0.16 + 0.84 * dot(normal, unit(LIGHT)).max(0.0);
        let (shade, lit, alpha) = paint(face.tone);
        let color = [0, 1, 2].map(|i| shade[i] + (lit[i] - shade[i]) * light);
        let placed: Vec<(Vec2, f32)> = face
            .points
            .iter()
            .map(|p| camera.place(*p))
            .map(|(at, near)| ((at - self.area.min) * self.scale, near))
            .collect();
        for i in 1..placed.len() - 1 {
            self.triangle([placed[0], placed[i], placed[i + 1]], color, alpha);
        }
    }

    fn triangle(&mut self, corners: [(Vec2, f32); 3], color: [f32; 3], alpha: f32) {
        let [(a, _), (b, _), (c, _)] = corners;
        let turn = |p: Vec2, q: Vec2, r: Vec2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
        let area = turn(a, b, c);
        if area.abs() < 1e-3 {
            return;
        }
        let (left, right) = limit(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), self.width);
        let (top, bottom) = limit(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), self.height);
        // How much each corner weighs at a point, and how much that changes one step to the right.
        let step = [(b, c), (c, a), (a, b)].map(|(p, q)| -(q.y - p.y) / area);
        let solid = color.map(|c| c as u8);
        for y in top..bottom {
            let p = vec2(left as f32 + 0.5, y as f32 + 0.5);
            let start = [turn(b, c, p) / area, turn(c, a, p) / area, turn(a, b, p) / area];
            for x in left..right {
                let along = (x - left) as f32;
                let [u, v, w] = [0, 1, 2].map(|k| start[k] + step[k] * along);
                if u < 0.0 || v < 0.0 || w < 0.0 {
                    continue;
                }
                let near = u * corners[0].1 + v * corners[1].1 + w * corners[2].1;
                let i = y * self.width + x;
                if near <= self.near[i] {
                    continue;
                }
                if alpha >= 1.0 {
                    self.near[i] = near;
                    self.color[i] = [solid[0], solid[1], solid[2], 255];
                } else {
                    let old = self.color[i].map(f32::from);
                    let old = [old[0], old[1], old[2], old[3] / 255.0];
                    let total = alpha + old[3] * (1.0 - alpha);
                    let mix = |k: usize| (color[k] * alpha + old[k] * old[3] * (1.0 - alpha)) / total;
                    self.color[i] = [mix(0) as u8, mix(1) as u8, mix(2) as u8, (total * 255.0) as u8];
                }
            }
        }
    }

    /// Image size and colours, in red, green, blue and opacity.
    pub fn image(&self) -> (u32, u32, Vec<u8>) {
        (self.width as u32, self.height as u32, self.color.as_flattened().to_vec())
    }

    /// Is there something in front of this point? It also looks at the neighbours, so the lines on a face's
    /// edge do not hide themselves.
    fn hides(&self, at: Vec2, near: f32) -> bool {
        const MARGIN: f32 = 1.0045;
        let p = (at - self.area.min) * self.scale;
        let mut farthest = f32::MAX;
        for (dx, dy) in [(0.0, 0.0), (1.2, 0.0), (-1.2, 0.0), (0.0, 1.2), (0.0, -1.2)] {
            let (x, y) = (p.x + dx, p.y + dy);
            if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
                return false;
            }
            farthest = farthest.min(self.near[y as usize * self.width + x as usize]);
        }
        farthest > near * MARGIN
    }

    /// Splits a line into its visible and hidden stretches.
    pub fn trace(&self, camera: &Camera, segment: &Segment, out: &mut Vec<Trace>) {
        let ((from, near_from), (to, near_to)) = (camera.place(segment.from), camera.place(segment.to));
        let steps = (((to - from).length() / 5.0) as usize).clamp(1, 160);
        let middle = |i: usize| (i as f32 + 0.5) / steps as f32;
        let seen = |i: usize| {
            let t = middle(i);
            !self.hides(from.lerp(to, t), near_from + (near_to - near_from) * t)
        };
        let near = (near_from + near_to) / 2.0;
        let along = (segment.from[0] + segment.to[0]) / 2.0;
        let depth = ((1.32 - near) / 0.5).clamp(0.0, 1.0);
        let mut start = 0;
        let mut visible = seen(0);
        for i in 1..=steps {
            let next = i < steps && seen(i);
            if i == steps || next != visible {
                let (a, b) = (start as f32 / steps as f32, i as f32 / steps as f32);
                out.push(Trace { from: from.lerp(to, a), to: from.lerp(to, b), weight: segment.weight, depth, along, visible });
                start = i;
                visible = next;
            }
        }
    }
}

/// The two outline lines of a cylinder, which change depending on where it is seen from.
pub fn outline(camera: &Camera, drum: &Drum) -> [Segment; 2] {
    let eye = camera.toward(drum.center);
    // The two axes perpendicular to the cylinder's are the vertical and the remaining horizontal.
    let sideways = usize::from(drum.lengthwise);
    let along = 1 - sideways;
    let turn = (-eye[sideways]).atan2(eye[2]);
    [turn, turn + std::f32::consts::PI].map(|angle| {
        let at = |offset: f32| {
            let mut p = drum.center;
            p[sideways] += drum.radius * angle.cos();
            p[2] += drum.radius * angle.sin();
            p[along] += offset;
            p
        };
        Segment { from: at(-drum.half), to: at(drum.half), weight: 1.0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Body, CENTER, Doors, HOME, Shape};

    fn home() -> (Shape, Camera, Canvas) {
        let area = Rect { min: vec2(0.0, 0.0), max: vec2(700.0, 600.0) };
        let jeep = Shape::new(Body::Wrangler(Doors::Two));
        let camera = Camera::new(HOME, CENTER, area, jeep.wheelbase);
        let canvas = Canvas::render(&camera, area, 1.0, &jeep.faces);
        (jeep, camera, canvas)
    }

    #[test]
    fn the_near_side_hides_the_far_side() {
        let (_, camera, canvas) = home();
        let visible = |from, to| {
            let mut out = Vec::new();
            canvas.trace(&camera, &Segment { from, to, weight: 1.0 }, &mut out);
            out.iter().all(|t| t.visible)
        };
        // A line on this side's door is visible; on the other side's, it is not.
        assert!(visible([0.0, -0.775, 0.90], [0.2, -0.775, 0.90]));
        assert!(!visible([0.0, 0.775, 0.90], [0.2, 0.775, 0.90]));
        // The engine ends up under the hood.
        assert!(!visible([1.1, 0.0, 0.90], [1.0, 0.0, 0.90]));
    }

    #[test]
    fn traces_cover_the_whole_line() {
        let (jeep, camera, canvas) = home();
        for segment in jeep.body.iter().take(400) {
            let mut out = Vec::new();
            canvas.trace(&camera, segment, &mut out);
            let total: f32 = out.iter().map(|t| (t.to - t.from).length()).sum();
            let whole = (camera.place(segment.to).0 - camera.place(segment.from).0).length();
            assert!((total - whole).abs() < 0.05, "{total} de {whole}");
        }
    }

    #[test]
    fn every_face_is_flat_enough_to_shade() {
        for doors in [Doors::Two, Doors::Four] {
            for face in &Shape::new(Body::Wrangler(doors)).faces {
                assert!(face.points.len() >= 3);
                assert!(face.points.iter().flatten().all(|c| c.is_finite()));
            }
        }
    }
}
