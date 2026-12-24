//! The blueprint with the car: drawing, rotating with the mouse and selecting parts.
//!
//! The body has volume: a shaded image with the visible lines on top. It is only recomputed when the camera
//! moves.

use std::rc::Rc;

use rust_glass::ImageId;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use rust_glass::text::TextLayout;

use super::hover::{Zone, nearest};
use super::look::{self, BODY, FAINT, HAIRLINE, ICE, INK, RAISED};
use super::{Activity, OpenObdApp, Status, title_block};
use crate::dtc;
use crate::shape::{Body, Camera, HOME, Point, Segment, Shape, View};
use crate::raster::{Canvas, Trace, outline};
use crate::vehicle::Module;

/// Blueprint paper background for the whole window.
pub fn blueprint(ctx: &mut Context) {
    let sheet = ctx.screen.expand(64.0);
    let glow = Rect::from_center_size(ctx.screen.center() - vec2(70.0, 40.0), ctx.screen.size() * 0.42);
    let mut p = ctx.background();
    p.gradient(sheet, 0.0, look::BACKDROP_TOP, look::BACKDROP_BOTTOM, vec2(0.25, 1.0));
    p.shadow(glow, 200.0, 240.0, Color::hex(0x2B78C4).alpha(0.20));
    const CELL: f32 = 28.0;
    let columns = (sheet.width() / CELL) as i32 + 1;
    let rows = (sheet.height() / CELL) as i32 + 1;
    let ink = |i: i32| ICE.alpha(if i % 5 == 0 { 0.055 } else { 0.022 });
    for i in 0..columns {
        let x = sheet.min.x + i as f32 * CELL;
        p.line(vec2(x, sheet.min.y), vec2(x, sheet.max.y), 1.0, ink(i));
    }
    for i in 0..rows {
        let y = sheet.min.y + i as f32 * CELL;
        p.line(vec2(sheet.min.x, y), vec2(sheet.max.x, y), 1.0, ink(i));
    }
}

/// The last drawing of the body, good for as long as the viewpoint does not change.
#[derive(Default)]
pub struct Drawing {
    key: Option<(Camera, Rect, Body)>,
    crisp: bool,
    canvas: Option<Canvas>,
    image: Option<ImageId>,
    body: Vec<Trace>,
    floor: Vec<(Trace, f32)>,
}

impl Drawing {
    fn is_moving(&self, camera: &Camera) -> bool {
        self.key.as_ref().is_some_and(|(drawn, ..)| drawn != camera)
    }

    fn refresh(&mut self, ctx: &mut Context, shape: &Shape, body: Body, camera: &Camera, area: Rect) {
        let key = Some((*camera, area, body));
        let moved = self.key != key;
        if !moved && self.crisp {
            return;
        }
        // While moving, one image point per point is enough; when still, full resolution.
        let scale = if moved { 1.0 } else { ctx.pixels_per_point.max(2.0) };
        let canvas = Canvas::render(camera, area, scale, &shape.faces);
        let (width, height, pixels) = canvas.image();
        if let Some(old) = self.image.replace(ctx.add_image(width, height, pixels)) {
            ctx.remove_image(old);
        }
        self.body.clear();
        for segment in shape.body.iter().chain(&shape.drums.iter().flat_map(|d| outline(camera, d)).collect::<Vec<_>>()) {
            canvas.trace(camera, segment, &mut self.body);
        }
        self.floor.clear();
        for (segment, strength) in floor() {
            let mut parts = Vec::new();
            canvas.trace(camera, &segment, &mut parts);
            self.floor.extend(parts.into_iter().filter(|t| t.visible).map(|t| (t, strength)));
        }
        self.canvas = Some(canvas);
        self.key = key;
        self.crisp = !moved;
        if moved {
            ctx.request_repaint();
        }
    }
}

/// Ground grid, which fades away from the car.
fn floor() -> Vec<(Segment, f32)> {
    let mut lines = Vec::new();
    let mut line = |from: Point, to: Point| {
        let middle = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
        let distance = ((middle[0] / 3.4).powi(2) + (middle[1] / 2.5).powi(2)).sqrt();
        let strength = 0.17 * (1.0 - distance).max(0.0);
        if strength > 0.006 {
            lines.push((Segment { from, to, weight: 1.0 }, strength));
        }
    };
    for i in -6..=6 {
        for j in -10..10 {
            let (across, along) = (i as f32 * 0.5, j as f32 * 0.35);
            line([along, across, 0.0], [along + 0.35, across, 0.0]);
            line([across, along, 0.0], [across, along + 0.35, 0.0]);
        }
    }
    lines
}

pub fn car(app: &mut OpenObdApp, ctx: &mut Context, area: Rect) {
    region(ctx, "stage", area, |ui| {
        ui.clip = area;
        let id = ui.make_id("auto");
        let response = ui.interact(id, area, Sense::Drag);
        steer(app, ui, id, area, &response);

        let camera = animated_camera(app, ui.ctx, id, area);
        let zones = zones(&app.shape, &camera, app.modules());
        if response.held || app.drawing.is_moving(&camera) {
            // While the car rotates, the parts pass under a mouse that is not pointing at anything.
            app.hover.clear();
        } else {
            app.hover.update(&zones, response.pointer.filter(|_| response.hovered), ui.ctx.time);
        }
        if app.hover.is_waiting() {
            ui.ctx.request_repaint();
        }
        if response.hovered && app.hover.current().is_some() {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let moved = ui.ctx.input.press_origin - ui.ctx.pointer_or(ui.ctx.input.press_origin);
        if response.double_clicked {
            app.select(None);
        } else if response.clicked && moved.length() < 5.0 {
            // What is lit up opens; if the click was too quick, whatever is there.
            let there = || response.pointer.and_then(|p| nearest(&zones, p)).map(|(module, _)| module);
            if let Some(module) = app.hover.current().or_else(there) {
                app.select(Some(module));
            }
        }

        app.drawing.refresh(ui.ctx, &app.shape, app.body, &camera, area);
        paint(app, ui, id, &camera, area);
        failed_lamps(app, ui, area, &camera);
        wheelbase_mark(app, ui, &camera);
        drivetrain_marks(app, ui, area, &camera);
        callouts(app, ui, id, area, &camera);
        title_block::show(app, ui, area);
        hint(app, ui, area);
    });
}

fn steer(app: &mut OpenObdApp, ui: &mut Ui, id: Id, area: Rect, response: &Response) {
    if response.held {
        app.view.yaw += response.delta.x * 0.008;
        app.view.pitch = (app.view.pitch + response.delta.y * 0.006).clamp(-0.05, 1.35);
    }
    let wheel = ui.scroll_wheel(id, area, false, true).y;
    if wheel != 0.0 {
        app.view.zoom = (app.view.zoom * (wheel * 0.004).exp()).clamp(0.7, 3.5);
    }
}

fn animated_camera(app: &OpenObdApp, ctx: &mut Context, id: Id, area: Rect) -> Camera {
    const FLIGHT: Tuning = Tuning::new(0.5, 0.95);
    let (_, focus) = app.framing();
    let mut follow = |name: &str, target: f32| ctx.animate(id.with(name), target, FLIGHT);
    let view = View {
        yaw: follow("yaw", app.view.yaw),
        pitch: follow("pitch", app.view.pitch),
        zoom: follow("zoom", app.view.zoom),
    };
    let focus = [follow("x", focus[0]), follow("y", focus[1]), follow("z", focus[2])];
    // The car sits slightly low, to leave room at the top for the labels.
    let room = Rect { min: area.min + vec2(16.0, 80.0), max: area.max - vec2(16.0, 84.0) };
    Camera::new(view, focus, room, app.shape.wheelbase)
}

/// The space each part takes on screen, to know which one the mouse points at.
pub fn zones(shape: &Shape, camera: &Camera, modules: &[Module]) -> Vec<Zone> {
    let on_screen = |p: Point| camera.project(p).0;
    modules
        .iter()
        .enumerate()
        .filter_map(|(i, module)| {
            let part = shape.part(module)?;
            let points = part.segments.iter().flat_map(|s| [s.from, s.to]).map(on_screen);
            Some(Zone::new(i, on_screen(part.anchor), points))
        })
        .collect()
}

fn paint(app: &OpenObdApp, ui: &mut Ui, id: Id, camera: &Camera, area: Rect) {
    // With a part selected, the body becomes almost transparent.
    let opened = ui.ctx.animate_bool(id.with("open"), app.selected.is_some(), Tuning::SMOOTH).clamp(0.0, 1.0);

    // A sweep of light from front to back while the car is being read.
    let reading = matches!(app.activity, Activity::Reading { .. });
    let sweep = reading.then(|| {
        ui.ctx.request_repaint();
        let phase = (ui.ctx.time * 0.4).rem_euclid(2.0) as f32;
        let along = if phase < 1.0 { phase } else { 2.0 - phase };
        2.4 - along * 4.8
    });
    let light = |x: f32| sweep.map_or(0.0, |at| (-((x - at) / 0.15).powi(2)).exp());

    let spokes: Vec<Trace> = {
        let mut out = Vec::new();
        if let Some(canvas) = &app.drawing.canvas {
            for spoke in app.shape.spokes(app.wheel_angle) {
                canvas.trace(camera, &spoke, &mut out);
            }
        }
        out
    };

    // The parts light up and fade out gradually.
    let glow: Vec<f32> = (0..app.modules().len()).map(|i| part_glow(app, ui.ctx, id, i)).collect();

    // Slightly shorter, so two translucent strokes do not add up to a dot where they meet.
    let trim = |from: Vec2, to: Vec2, width: f32| {
        let length = (to - from).length().max(0.001);
        let cut = (width * 0.42).min(length * 0.25) / length;
        (from.lerp(to, cut), to.lerp(from, cut))
    };

    let mut p = ui.painter();
    if let Some(image) = app.drawing.image {
        let whole = Rect { min: vec2(0.0, 0.0), max: vec2(1.0, 1.0) };
        p.image(area, 0.0, image, whole, Color::white(1.0 - 0.80 * opened));
    }
    for (t, strength) in &app.drawing.floor {
        p.line(t.from, t.to, 1.0, ICE.alpha(*strength));
    }
    for t in app.drawing.body.iter().chain(&spokes) {
        let near = 1.0 - 0.45 * t.depth;
        let light = light(t.along);
        let strength = if t.visible {
            t.weight * near * (0.88 - 0.60 * opened) + light * 0.6
        } else {
            t.weight * near * 0.055 * opened + light * 0.10
        };
        if strength > 0.01 {
            let color = ICE.lerp(Color::WHITE, light * 0.8);
            let width = 0.8 + 0.45 * t.weight;
            let (from, to) = trim(t.from, t.to, width);
            p.line(from, to, width, color.alpha(strength.min(1.0)));
        }
    }

    // The parts are inside: they are seen through the body only if they matter.
    for (i, module) in app.modules().iter().enumerate() {
        let Some(part) = app.shape.part(module) else { continue };
        let status = app.status(i);
        let faulty = matches!(status, Status::Faults(_));
        let color = if faulty { look::CRITICAL } else { Color::hex(0xD6ECFF) };
        let glow = glow[i];
        let resting = if faulty { 0.62 - 0.36 * opened } else { 0.07 * opened };
        let strength = resting + (1.0 - resting) * glow;
        for s in &part.segments {
            let lit = light((s.from[0] + s.to[0]) / 2.0);
            let alpha = (s.weight * (strength + lit * 0.7)).min(1.0);
            if alpha < 0.01 {
                continue;
            }
            let (from, to) = (camera.project(s.from).0, camera.project(s.to).0);
            if glow > 0.02 {
                let (from, to) = trim(from, to, 6.0);
                p.line(from, to, 6.0, color.alpha(0.13 * s.weight * glow));
            }
            let width = 1.2 + 0.5 * glow;
            let (from, to) = trim(from, to, width);
            p.line(from, to, width, color.alpha(alpha));
        }
    }
}

/// A faulty light is shown lit in red, where it is on the car.
fn failed_lamps(app: &OpenObdApp, ui: &mut Ui, area: Rect, camera: &Camera) {
    let tipm = app.modules().iter().position(|m| m.short == "TIPM");
    let named = tipm.is_some() && (app.selected == tipm || app.hover.current() == tipm);
    for (code, lamp, left) in app.failed_lamps() {
        let (segments, center) = app.shape.lamp(lamp, left);
        let mut p = ui.painter();
        for (width, alpha) in [(6.0, 0.14), (1.8, 0.95)] {
            for s in &segments {
                p.line(camera.project(s.from).0, camera.project(s.to).0, width, look::CRITICAL.alpha(alpha));
            }
        }
        if named {
            let name = dtc::explain(code).split(':').next().unwrap_or_default();
            let text = ui.layout_text(name, &TextStyle::new(BODY).weight(Weight::Medium));
            chip(ui, area, camera.project(center).0 + vec2(0.0, 24.0), &text, 1.0);
        }
    }
}

/// A loose label, centred below a point and kept inside the drawing.
fn chip(ui: &mut Ui, area: Rect, top: Vec2, text: &Rc<TextLayout>, glow: f32) {
    let size = vec2(text.size.x + 24.0, 28.0);
    let left = (top.x - size.x / 2.0).clamp(area.min.x + 12.0, (area.max.x - 12.0 - size.x).max(area.min.x + 12.0));
    let place = rect(left, top.y, size.x, size.y);
    let mut p = ui.painter();
    p.fill(place, 8.0, look::SELECTED.alpha(0.96 * glow));
    p.stroke(place, 8.0, 1.0, ICE.alpha(0.45 * glow));
    p.text(vec2(place.min.x + 12.0, place.center().y - text.size.y / 2.0), text, INK.alpha(glow));
}

fn part_glow(app: &OpenObdApp, ctx: &mut Context, id: Id, module: usize) -> f32 {
    let hot = app.selected == Some(module) || app.hover.current() == Some(module);
    ctx.animate_bool(id.with(("part", module)), hot, Tuning::new(0.18, 1.0)).clamp(0.0, 1.0)
}

/// The wheelbase dimension, as in a real blueprint.
fn wheelbase_mark(app: &OpenObdApp, ui: &mut Ui, camera: &Camera) {
    if app.selected.is_some() {
        return;
    }
    if app.body == Body::Other {
        let text = ui.layout_text(t!("reference drawing", "dibujo de referencia"), &TextStyle::new(11.5).mono());
        let at = camera.project([0.0, -1.30, 0.0]).0;
        ui.painter().text(at - vec2(text.size.x / 2.0, 0.0), &text, ICE.alpha(0.5));
        return;
    }
    let half = app.shape.wheelbase / 2.0;
    let y = -1.30;
    let millimeters = (app.shape.wheelbase * 1000.0).round() as u32;
    let text = tf!("{} mm wheelbase", "{} mm entre ejes", crate::lang::thousands(millimeters));
    let label = ui.layout_text(&text, &TextStyle::new(11.5).mono());
    let (rear, front) = (camera.project([-half, y, 0.0]).0, camera.project([half, y, 0.0]).0);
    let ink = ICE.alpha(0.6);
    let mut p = ui.painter();
    p.line(rear, front, 1.0, ink);
    for x in [-half, half] {
        p.line(camera.project([x, y - 0.09, 0.0]).0, camera.project([x, y + 0.09, 0.0]).0, 1.0, ink);
    }
    // On the lower side of the line, depending on which way it falls.
    let falls_right = (front.x - rear.x) * (front.y - rear.y) >= 0.0;
    let side = if falls_right { -label.size.x - 10.0 } else { 10.0 };
    p.text(rear.lerp(front, 0.5) + vec2(side, 6.0), &label, ink);
}

/// The wheel height and the axle ratio the car has configured, dimensioned in place. It is what the car
/// believes, not a measurement: that is why it says "according to the car".
fn drivetrain_marks(app: &OpenObdApp, ui: &mut Ui, area: Rect, camera: &Camera) {
    if app.selected.is_some() {
        return;
    }
    let Some(d) = app.drivetrain() else { return };
    let decimal = |v: f64, places: usize| crate::lang::decimal(&format!("{v:.places$}"));
    let style = TextStyle::new(11.5).mono();
    let half = app.shape.wheelbase / 2.0;
    let ink = ICE.alpha(0.6);
    let inside = |at: Vec2, size: Vec2| {
        let most = (area.max.x - 12.0 - size.x).max(area.min.x + 12.0);
        vec2(at.x.clamp(area.min.x + 12.0, most), at.y)
    };

    // Right next to the outer face of the front wheel, with one reference line from the highest point and
    // another from where it touches the ground.
    let (x, y, top) = (half + app.shape.tire + 0.25, -1.02, 2.0 * app.shape.tire);
    let (low, high) = (camera.project([x, y, 0.0]).0, camera.project([x, y, top]).0);
    let tall = ui.layout_text(&tf!("{} cm wheel", "{} cm de rueda", decimal(d.height(), 1)), &style);
    let source = ui.layout_text(t!("according to the car", "según el auto"), &style);
    let mut p = ui.painter();
    p.line(low, high, 1.0, ink);
    for z in [0.0, top] {
        p.line(camera.project([half, y, z]).0, camera.project([x + 0.05, y, z]).0, 1.0, ICE.alpha(0.4));
    }
    let at = inside(low + vec2(8.0, 4.0), tall.size);
    p.text(at, &tall, ink);
    p.text(at + vec2(0.0, tall.size.y + 1.0), &source, ICE.alpha(0.4));

    // The rear axle: a dot on the hub and a line to its text.
    let hub = camera.project([-half, -0.98, app.shape.tire]).0;
    let ground = camera.project([-half, -1.30, 0.0]).0;
    // On two lines, so it does not cross the wheelbase dimension.
    let name = ui.layout_text(t!("axle ratio", "diferencial"), &style);
    let ratio = ui.layout_text(&decimal(f64::from(d.axle) / 1000.0, 2), &style);
    let at = inside(vec2(ground.x - name.size.x - 12.0, ground.y + 2.0), name.size);
    let mut p = ui.painter();
    p.fill(Rect::from_center_size(hub, vec2(5.0, 5.0)), Corner::Capsule, ink);
    let bend = vec2(at.x + name.size.x * 0.5, at.y - 3.0);
    p.line(hub, bend, 1.0, ICE.alpha(0.4));
    p.text(at, &name, ink);
    p.text(at + vec2(0.0, name.size.y + 1.0), &ratio, ink);
}

/// Labels at the top, joined to their part by a line: those with codes, or the selected one. The label of
/// the part under the mouse goes next to it, without moving the others.
fn callouts(app: &mut OpenObdApp, ui: &mut Ui, id: Id, area: Rect, camera: &Camera) {
    const HEIGHT: f32 = 32.0;
    struct Callout {
        module: usize,
        anchor: Vec2,
        text: Rc<TextLayout>,
        width: f32,
        left: f32,
    }
    let label = |ui: &mut Ui, text: &str| {
        let layout = ui.layout_text(text, &TextStyle::new(BODY).weight(Weight::Medium));
        let width = layout.size.x + 38.0;
        (layout, width)
    };
    let style = TextStyle::new(BODY).weight(Weight::Medium);
    let mut shown = Vec::new();
    let mut hints = Vec::new();
    for (i, module) in app.modules().iter().enumerate() {
        let Some(part) = app.shape.part(module) else { continue };
        let anchor = camera.project(part.anchor).0;
        let faults = matches!(app.status(i), Status::Faults(_));
        // With a part selected, the other labels only get in the way.
        let wanted = if app.selected.is_some() { false } else { faults };
        // Of those a model may not have, the ones that answered are marked.
        let absent = !app.is_wrangler() && app.status(i) == Status::Silent;
        if absent && app.selected != Some(i) {
            continue;
        }
        if wanted || app.selected == Some(i) {
            let (text, width) = label(ui, &callout_text(app, i));
            shown.push(Callout { module: i, anchor, text, width, left: 0.0 });
        } else {
            let color = if faults { look::CRITICAL } else { INK };
            let glow = part_glow(app, ui.ctx, id, i);
            if glow > 0.02 {
                hints.push((i, anchor, glow));
            }
            let ring = Rect::from_center_size(anchor, vec2(11.0, 11.0) * (1.0 + 0.5 * glow));
            let mut p = ui.painter();
            p.fill(ring, Corner::Capsule, look::BACKDROP_BOTTOM.alpha(0.55));
            p.fill(ring.shrink(3.0), Corner::Capsule, color.alpha(0.9));
        }
    }

    // With many faults the full names do not fit: only the short ones remain.
    if shown.iter().map(|c| c.width + 10.0).sum::<f32>() > area.width() - 22.0 {
        for c in &mut shown {
            let count = app.reports[c.module].as_ref().map_or(0, |r| r.codes.len());
            (c.text, c.width) = label(ui, &format!("{}: {count}", app.modules()[c.module].short));
        }
    }
    for c in &mut shown {
        c.left = c.anchor.x - c.width / 2.0;
    }

    // Ordered like their parts, so the lines do not cross.
    shown.sort_by(|a, b| a.anchor.x.total_cmp(&b.anchor.x));
    let mut edge = area.min.x + 16.0;
    for c in &mut shown {
        c.left = c.left.max(edge);
        edge = c.left + c.width + 10.0;
    }
    let mut limit = area.max.x - 16.0;
    for c in shown.iter_mut().rev() {
        c.left = c.left.min(limit - c.width);
        limit = c.left - 10.0;
    }

    // Just above the roof, or stuck to the top if zooming takes it out of view.
    let roof = [[-1.0, 0.63, 1.8], [-1.0, -0.63, 1.8], [0.3, 0.63, 1.8], [0.3, -0.63, 1.8]];
    let roof = roof.map(|p| camera.project(p).0.y).into_iter().fold(f32::MAX, f32::min);
    let highest = if title_block::is_shown(app) { title_block::bottom(app) + 12.0 } else { 64.0_f32.max(app.top + 24.0) };
    let top = (roof - 84.0).max(area.min.y + highest).min(area.max.y - 160.0);

    for c in shown {
        let id = ui.make_id(("label", c.module));
        // Relative to the edge, so it does not lag when the window size changes.
        let left = area.min.x + ui.ctx.animate(id.with("x"), c.left - area.min.x, Tuning::SMOOTH);
        let chip = rect(left, top, c.width, HEIGHT);
        let color = app.status(c.module).color();
        let hot = app.selected == Some(c.module) || app.hover.current() == Some(c.module);
        let response = ui.interact(id, chip, Sense::Click);

        let mark = Rect::from_center_size(c.anchor, vec2(9.0, 9.0));
        let dot = Rect::from_center_size(vec2(chip.min.x + 16.0, chip.center().y), vec2(8.0, 8.0));
        let mut p = ui.painter();
        p.line(vec2(chip.center().x, chip.max.y), c.anchor, 1.0, INK.alpha(if hot { 0.8 } else { 0.45 }));
        p.fill(mark, Corner::Capsule, color);
        p.stroke(mark.expand(3.5), Corner::Capsule, 1.2, INK.alpha(if hot { 0.9 } else { 0.5 }));
        p.fill(chip, 8.0, if response.hovered { look::SELECTED } else { RAISED });
        p.stroke(chip, 8.0, 1.0, if hot { ICE.alpha(0.5) } else { HAIRLINE.fade(1.8) });
        p.fill(dot, Corner::Capsule, color);
        p.text(vec2(chip.min.x + 27.0, chip.center().y - c.text.size.y / 2.0), &c.text, INK);

        if response.hovered {
            ui.ctx.cursor = Cursor::Pointer;
            app.hover.set(c.module);
        }
        if response.clicked {
            app.select(Some(c.module));
        }
    }

    for (module, anchor, glow) in hints {
        let text = ui.layout_text(&callout_text(app, module), &style);
        let above = anchor.y - 44.0;
        // Below the part, if above it would cover the fixed labels.
        let top = if above < top + HEIGHT + 8.0 { anchor.y + 16.0 } else { above };
        chip(ui, area, vec2(anchor.x, top), &text, glow);
    }
}

fn callout_text(app: &OpenObdApp, module: usize) -> String {
    format!("{}: {}", app.modules()[module].name, app.status(module).text())
}

/// A reminder of how it is used, only while nobody has moved anything.
fn hint(app: &OpenObdApp, ui: &mut Ui, area: Rect) {
    if app.view != HOME || app.selected.is_some() || app.is_connected() {
        return;
    }
    let text = ui.layout_text(t!("Drag to rotate. Touch a dot to see that part.", "Arrastra para girar. Toca un punto para ver esa pieza."), &TextStyle::new(BODY));
    let at = vec2(area.center().x - text.size.x / 2.0, area.max.y - 44.0);
    ui.painter().text(at, &text, FAINT.lerp(INK, 0.25));
}
