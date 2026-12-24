//! Which part the mouse points at, without jumping from one to another.
//!
//! The parts overlap on screen, so picking the closest line changes the winner at every pixel. Here each one
//! has a filled area, the one with the closest marker wins, and taking over from the current one requires
//! getting clearly closer to another.

use rust_glass::prelude::*;

/// The space a part takes up on screen.
pub struct Zone {
    pub module: usize,
    pub anchor: Vec2,
    outline: Vec<Vec2>,
}

impl Zone {
    pub fn new(module: usize, anchor: Vec2, points: impl Iterator<Item = Vec2>) -> Self {
        Self { module, anchor, outline: hull(points.collect()) }
    }

    /// Distance from the mouse to the marker, if it is inside the area or within `margin` of it.
    fn reach(&self, pointer: Vec2, margin: f32) -> Option<f32> {
        const MARK: f32 = 18.0;
        let to_mark = (pointer - self.anchor).length();
        (to_mark <= MARK + margin || distance_to_shape(&self.outline, pointer) <= margin).then_some(to_mark)
    }
}

#[derive(Default)]
pub struct Hover {
    current: Option<usize>,
    /// What wants to replace the current one, and since when.
    next: Option<(Option<usize>, f64)>,
}

impl Hover {
    /// How much closer another part must be to win over the current one.
    const ADVANTAGE: f32 = 18.0;
    const ENTER: f64 = 0.07;
    const LEAVE: f64 = 0.16;

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// It is about to change: drawing must go on even if the mouse does not move.
    pub fn is_waiting(&self) -> bool {
        self.next.is_some()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Pointed at beyond doubt, from its label.
    pub fn set(&mut self, module: usize) {
        *self = Self { current: Some(module), next: None };
    }

    pub fn update(&mut self, zones: &[Zone], pointer: Option<Vec2>, now: f64) {
        let wanted = pointer.and_then(|p| self.wanted(zones, p));
        if wanted == self.current {
            self.next = None;
            return;
        }
        let since = match self.next {
            Some((next, since)) if next == wanted => since,
            _ => now,
        };
        let patience = if wanted.is_some() { Self::ENTER } else { Self::LEAVE };
        if now - since >= patience {
            *self = Self { current: wanted, next: None };
        } else {
            self.next = Some((wanted, since));
        }
    }

    fn wanted(&self, zones: &[Zone], pointer: Vec2) -> Option<usize> {
        let best = nearest(zones, pointer);
        let held = zones.iter().find(|z| Some(z.module) == self.current).and_then(|z| z.reach(pointer, 16.0));
        match (held, best) {
            (Some(held), Some((_, distance))) if distance + Self::ADVANTAGE > held => self.current,
            (Some(_), None) => self.current,
            _ => best.map(|(module, _)| module),
        }
    }
}

/// The part at this point, without memory: useful for an immediate click.
pub fn nearest(zones: &[Zone], pointer: Vec2) -> Option<(usize, f32)> {
    zones
        .iter()
        .filter_map(|z| Some((z.module, z.reach(pointer, 5.0)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn turn(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// The outline that encloses all the points, like a rubber band.
fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut chain: Vec<Vec2> = Vec::new();
        for p in points {
            while chain.len() >= 2 && turn(chain[chain.len() - 2], chain[chain.len() - 1], p) <= 0.0 {
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let lower = half(&mut points.iter().copied());
    let upper = half(&mut points.iter().rev().copied());
    [lower, upper].concat()
}

/// Zero if the point is inside.
fn distance_to_shape(outline: &[Vec2], p: Vec2) -> f32 {
    let edges = || outline.iter().zip(outline.iter().cycle().skip(1));
    if outline.len() >= 3 && edges().all(|(a, b)| turn(*a, *b, p) >= 0.0) {
        return 0.0;
    }
    edges().map(|(a, b)| crate::shape::distance_to_segment(p, *a, *b)).fold(f32::MAX, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Body, CENTER, Camera, Doors, HOME, Shape};
    use crate::vehicle::MODULES;

    fn car() -> Vec<Zone> {
        let stage = Rect { min: vec2(0.0, 0.0), max: vec2(700.0, 760.0) };
        let jeep = Shape::new(Body::Wrangler(Doors::Two));
        let camera = Camera::new(HOME, CENTER, stage, jeep.wheelbase);
        super::super::stage::zones(&jeep, &camera, &MODULES)
    }

    /// A shaky hand: three pixels to each side, different on every frame.
    fn shake(frame: usize) -> Vec2 {
        let t = frame as f32;
        vec2(3.0 * (t * 2.1).sin(), 3.0 * (t * 3.7).cos())
    }

    #[test]
    fn an_unsteady_hand_never_makes_it_flicker() {
        let zones = car();
        let mut seen = std::collections::BTreeSet::new();
        for x in (0..700).step_by(7) {
            for y in (0..760).step_by(7) {
                let mut hover = Hover::default();
                let mut changes = 0;
                for frame in 0..90 {
                    let before = hover.current();
                    hover.update(&zones, Some(vec2(x as f32, y as f32) + shake(frame)), frame as f64 / 60.0);
                    changes += usize::from(hover.current() != before);
                }
                assert!(changes <= 1, "{changes} changes at ({x}, {y})");
                seen.extend(hover.current());
            }
        }
        assert_eq!(seen.len(), MODULES.len(), "every part can be pointed at");
    }

    #[test]
    fn no_part_lights_up_for_just_an_instant() {
        let zones = car();
        for y in (300..560).step_by(20) {
            let mut hover = Hover::default();
            let mut shown_since = 0;
            for frame in 0..360 {
                let before = hover.current();
                hover.update(&zones, Some(vec2(frame as f32 * 2.0, y as f32) + shake(frame)), frame as f64 / 60.0);
                if hover.current() != before {
                    let stay = frame - shown_since;
                    assert!(before.is_none() || stay >= 6, "part {before:?} lasted {stay} frames at y={y}");
                    shown_since = frame;
                }
            }
        }
    }

    #[test]
    fn it_lets_go_when_the_mouse_leaves() {
        let zones = car();
        let mut hover = Hover::default();
        hover.set(0);
        hover.update(&zones, None, 1.0);
        assert!(hover.current() == Some(0) && hover.is_waiting());
        hover.update(&zones, None, 1.2);
        assert!(hover.current().is_none() && !hover.is_waiting());
    }
}
