//! Live charts: three measurements, each with its own axis, over the same time.

use crate::lang::Text;
use std::collections::VecDeque;

use rust_glass::prelude::*;

use super::OpenObdApp;
use super::inspector::{gearbox_values, numbered};
use super::look::{self, CURVE, INK, SOFT, SURFACE};
use crate::checks::clock;
use crate::live::{CHANNELS, GEAR, LIMP, RATIO, RPM, SPEED, Sample};
use crate::pids::number;

struct Chart {
    channel: usize,
    title: Text,
    /// Minimum top of the axis, so a still car does not look restless.
    at_least: f64,
}

const CHARTS: [Chart; 3] = [
    Chart { channel: RPM, title: Text::new("Engine speed (RPM)", "Revoluciones (RPM)"), at_least: 3000.0 },
    Chart { channel: SPEED, title: Text::new("Speed (km/h)", "Velocidad (km/h)"), at_least: 60.0 },
    Chart { channel: RATIO, title: Text::new("RPM per km/h", "RPM por cada km/h"), at_least: 60.0 },
];

const WINDOWS: [Text; 3] = [Text::same("1 min"), Text::same("5 min"), Text::new("All", "Todo")];
const GUTTER: f32 = 46.0;
/// Longer than this without data is drawn as a gap, not as a straight line.
const BREAK_SECONDS: f64 = 1.5;

pub fn show(app: &mut OpenObdApp, ctx: &mut Context, area: Rect) {
    region(ctx, "live", area, |ui| {
        ui.spacing = 6.0;
        look::title(ui, t!("Live", "En vivo"));
        if app.samples.is_empty() {
            empty(app, ui);
            return;
        }
        let place = rect(area.max.x - 240.0, area.min.y, 240.0, 32.0);
        ui.in_rect("window", place, |ui| look::tabs(ui, "window", &mut app.chart_window, &WINDOWS.map(Text::get)));
        const SIDE: f32 = 288.0;
        let top = area.min.y + 48.0;
        let charts = Rect { min: vec2(area.min.x, top), max: vec2(area.max.x - SIDE - 24.0, area.max.y) };
        let side = Rect { min: vec2(charts.max.x + 24.0, top), max: area.max };
        draw_charts(app, ui, charts);
        ui.in_rect("values", side, |ui| values(app, ui));
    });
}

fn empty(app: &OpenObdApp, ui: &mut Ui) {
    look::note(ui, t!("Records engine speed, road speed and gearbox data while someone drives.", "Graba las revoluciones, la velocidad y los datos de la caja mientras alguien maneja."));
    let place = Rect { min: ui.next_pos() + vec2(0.0, 10.0), max: ui.max_rect.max };
    let place = Rect { max: vec2(place.max.x.min(place.min.x + 640.0), place.max.y), ..place };
    ui.in_rect("help", place, |ui| {
        look::card(ui, "how", |ui| {
            ui.spacing = 8.0;
            look::heading(ui, t!("How to use it", "Cómo usarlo"));
            numbered(
                ui,
                &[
                    t!("One person drives and another watches the screen.", "Una persona maneja y otra mira la pantalla."),
                    t!("When you feel the fault, press the space bar: the exact second gets marked.", "Al sentir la falla, aprieta la barra espaciadora: queda marcado el segundo exacto."),
                    t!("Watch \"RPM per km/h\". It stays level in each gear; if it rises by itself, the gearbox is slipping or let go of the gear.", "Mira «RPM por cada km/h». En cada marcha se mantiene parejo; si sube solo, la caja está patinando o soltó la marcha."),
                ],
            );
            if !app.is_connected() {
                look::small(ui, t!("First connect the car or open the simulator, in Summary.", "Primero conecta el auto o abre el simulador, en Resumen."));
            }
        });
    });
}

fn values(app: &OpenObdApp, ui: &mut Ui) {
    ScrollArea::new().id("values").fade(0.0, 18.0).insets(0.0, 16.0).show(ui, |ui| {
        ui.spacing = 6.0;
        match app.flares.len() {
            0 => {}
            1 => look::status_line(ui, Icon::Warning, look::WARNING, t!("1 possible slip", "1 posible patinaje"), look::BODY),
            n => look::status_line(ui, Icon::Warning, look::WARNING, &tf!("{n} possible slips", "{n} posibles patinajes"), look::BODY),
        }
        let limp = app.samples.back().and_then(|s| s.get(LIMP)).is_some_and(|v| v > 0.0);
        if limp {
            let gear = app.samples.back().and_then(|s| s.get(GEAR)).map(number).unwrap_or_default();
            let text = tf!("Limp mode, gear {gear} (unconfirmed)", "Modo de emergencia, marcha {gear} (sin confirmar)");
            look::status_line(ui, Icon::Warning, look::CRITICAL, &text, look::BODY);
        }
        look::section(ui, t!("Engine", "Motor"));
        for (i, channel) in CHANNELS.iter().enumerate().filter(|(_, c)| c.confirmed) {
            if let Some(value) = latest(&app.samples, i) {
                look::row(ui, &channel.label, format!("{} {}", number(value), channel.unit).trim_end());
            }
        }
        if !app.live_names.is_empty() {
            look::section(ui, t!("Named by you", "Con nombre tuyo"));
        }
        for (i, named) in app.live_names.iter().enumerate() {
            let value = app.live_name(i).map_or(t!("no data", "sin dato").into(), |v| format!("{} {}", number(v), named.unit));
            look::row(ui, crate::odometer::display(&named.name), value.trim_end());
        }
        if !app.is_wrangler() {
            look::small(ui, t!("The gear and the internal gearbox data are only known for the Wrangler JK.", "La marcha y los datos internos de la caja solo se conocen para el Wrangler JK."));
            return;
        }
        look::section(ui, t!("Gearbox", "Caja"));
        if app.gearbox_live {
            gearbox_values(app, ui);
        } else {
            look::note(ui, t!("It does not return live data the way the app requests it. The charts come from the engine and are just as useful.", "No entrega datos en vivo de la forma en que se los pide la app. Los gráficos salen del motor y sirven igual."));
        }
    });
}

/// The last value of something that is read in turns.
fn latest(samples: &VecDeque<Sample>, channel: usize) -> Option<f64> {
    samples.iter().rev().take(60).find_map(|s| s.get(channel))
}

fn draw_charts(app: &OpenObdApp, ui: &mut Ui, area: Rect) {
    let last = app.samples.back().map_or(0.0, |s| s.seconds);
    let first = app.samples.front().map_or(0.0, |s| s.seconds);
    let start = match app.chart_window {
        0 => (last - 60.0).max(first),
        1 => (last - 300.0).max(first),
        _ => first,
    };
    let range = (start, last.max(start + 10.0));
    let from = app.samples.partition_point(|s| s.seconds < range.0);

    let id = ui.make_id("charts");
    let hover = ui.interact(id, area, Sense::Hover);
    let plot_x = (area.min.x + GUTTER + 14.0, area.max.x - 16.0);
    let hovered_time = hover.pointer.filter(|p| hover.hovered && p.x >= plot_x.0 && p.x <= plot_x.1).map(|p| {
        range.0 + f64::from((p.x - plot_x.0) / (plot_x.1 - plot_x.0)) * (range.1 - range.0)
    });

    let gap = 12.0;
    let height = (area.height() - gap * (CHARTS.len() - 1) as f32) / CHARTS.len() as f32;
    for (i, chart) in CHARTS.iter().enumerate() {
        let card = rect(area.min.x, area.min.y + i as f32 * (height + gap), area.width(), height);
        draw_chart(ui, card, plot_x, range, chart, app, from, hovered_time, i == 0);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_chart(
    ui: &mut Ui,
    card: Rect,
    plot_x: (f32, f32),
    range: (f64, f64),
    chart: &Chart,
    app: &OpenObdApp,
    from: usize,
    hovered_time: Option<f64>,
    labels: bool,
) {
    let visible = || app.samples.range(from..);
    let highest = visible().filter_map(|s| s.get(chart.channel)).fold(chart.at_least, f64::max);
    let step = tidy_step(highest / 3.0);
    let ticks = (highest / step).ceil();
    let top = step * ticks;

    let plot = Rect { min: vec2(plot_x.0, card.min.y + 52.0), max: vec2(plot_x.1, card.max.y - 26.0) };
    let x = |t: f64| plot.min.x + ((t - range.0) / (range.1 - range.0)) as f32 * plot.width();
    let y = |v: f64| plot.max.y - (v / top) as f32 * plot.height();

    let title = ui.layout_text(&chart.title, &TextStyle::new(13.0).weight(Weight::Medium));
    let small = TextStyle::new(11.0);
    let axis: Vec<_> = (0..=ticks as u32)
        .map(|i| f64::from(i) * step)
        .map(|v| (y(v), ui.layout_text(&number(v), &small)))
        .collect();
    let ages: Vec<_> = (0..=4)
        .map(|i| range.0 + (range.1 - range.0) * f64::from(i) / 4.0)
        .map(|t| (x(t), ui.layout_text(&clock(t), &small)))
        .collect();
    let mark_label = ui.layout_text(t!("You marked", "Marcaste"), &small);
    let pointed = hovered_time.and_then(|t| nearest(&app.samples, chart.channel, t));
    let reading = pointed.map(|(t, v)| ui.layout_text(&tf!("{}  at {}", "{}  en {}", number(v), clock(t)), &TextStyle::new(13.0).weight(Weight::Semibold)));

    let slip_label = ui.layout_text(t!("Possible slip", "Posible patinaje"), &small);

    look::well(ui, card);
    let mut p = ui.painter();
    p.text(vec2(card.min.x + 16.0, card.min.y + 12.0), &title, INK);
    for flare in app.flares.iter().filter(|f| f.seconds >= range.0) {
        let (left, right) = (x(flare.seconds - 0.9).max(plot.min.x), x(flare.seconds + 0.9).min(plot.max.x));
        p.fill(Rect { min: vec2(left, plot.min.y), max: vec2(right, plot.max.y) }, 3.0, look::WARNING.alpha(0.16));
        // The names appear only once, at the top, where no curve covers them.
        if labels {
            let at = left.min(plot.max.x - slip_label.size.x);
            p.text(vec2(at, plot.min.y - 16.0), &slip_label, look::WARNING);
        }
    }
    if let Some(reading) = &reading {
        p.text(vec2(card.max.x - 16.0 - reading.size.x, card.min.y + 12.0), reading, INK);
    }
    for (at, label) in &axis {
        p.line(vec2(plot.min.x, *at), vec2(plot.max.x, *at), 1.0, look::HAIRLINE);
        p.text(vec2(plot.min.x - 8.0 - label.size.x, at - label.size.y / 2.0), label, SOFT);
    }
    for (at, label) in &ages {
        let left = (at - label.size.x / 2.0).clamp(plot.min.x, plot.max.x - label.size.x);
        p.text(vec2(left, plot.max.y + 7.0), label, SOFT);
    }
    for mark in visible().filter(|s| s.marked) {
        let at = x(mark.seconds);
        p.line(vec2(at, plot.min.y), vec2(at, plot.max.y), 1.5, look::CRITICAL);
        if labels {
            let left = at.min(plot.max.x - mark_label.size.x);
            p.text(vec2(left, plot.min.y - 16.0), &mark_label, look::CRITICAL);
        }
    }

    let mut previous: Option<(f64, Vec2)> = None;
    for sample in visible() {
        let Some(value) = sample.get(chart.channel) else {
            previous = None;
            continue;
        };
        let point = vec2(x(sample.seconds), y(value));
        if let Some((t, before)) = previous
            && sample.seconds - t < BREAK_SECONDS
        {
            p.line(before, point, 2.0, CURVE);
        }
        previous = Some((sample.seconds, point));
    }
    if let Some((t, v)) = pointed {
        let at = vec2(x(t), y(v));
        p.line(vec2(at.x, plot.min.y), vec2(at.x, plot.max.y), 1.0, INK.alpha(0.4));
        p.fill(Rect::from_center_size(at, vec2(13.0, 13.0)), Corner::Capsule, SURFACE);
        p.fill(Rect::from_center_size(at, vec2(9.0, 9.0)), Corner::Capsule, CURVE);
    }
}

fn nearest(samples: &VecDeque<Sample>, channel: usize, time: f64) -> Option<(f64, f64)> {
    let middle = samples.partition_point(|s| s.seconds < time);
    let around = samples.range(middle.saturating_sub(4)..(middle + 4).min(samples.len()));
    around
        .filter_map(|s| Some((s.seconds, s.get(channel)?)))
        .filter(|(t, _)| (t - time).abs() < BREAK_SECONDS)
        .min_by(|a, b| (a.0 - time).abs().total_cmp(&(b.0 - time).abs()))
}

/// Rounds up to the next 1, 2 or 5 followed by zeros, so the axis has round numbers.
fn tidy_step(raw: f64) -> f64 {
    let base = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * base).find(|s| *s >= raw - 1e-9).unwrap_or(base * 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_steps_are_round_numbers() {
        for (raw, step) in [(1000.0, 1000.0), (1100.0, 2000.0), (20.0, 20.0), (31.0, 50.0), (0.7, 1.0)] {
            assert!((tidy_step(raw) - step).abs() < 1e-9, "{raw} → {}", tidy_step(raw));
        }
    }

    #[test]
    fn hovering_a_gap_shows_nothing() {
        let sample = |seconds, value| {
            let mut values = vec![None; CHANNELS.len()];
            values[RPM] = value;
            Sample { seconds, values, raw_blocks: [None, None, None], named: Vec::new(), marked: false }
        };
        let samples = VecDeque::from([sample(0.0, Some(800.0)), sample(1.0, None), sample(9.0, Some(900.0))]);
        assert_eq!(nearest(&samples, RPM, 0.3), Some((0.0, 800.0)));
        assert_eq!(nearest(&samples, RPM, 5.0), None);
    }
}
